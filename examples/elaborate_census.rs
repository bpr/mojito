//! The census of the elaborator over `kgen.generator` ops
//! (`mojito::native::elaborate`, slices W1.17 to W1.25 of
//! `docs/pliron-backend-pivot-plan.md`).
//!
//! ```text
//! cargo run --release --features pliron-dialect --example elaborate_census -- [--jobs N] [PATH...]
//! ```
//!
//! Each `.mojo` file under the given paths (by default `assets/ok`) is
//! compiled with `Compiler::default()`, and its `elaborated_mir` is
//! elaborated twice from its entry roots: by `mono`, and by the elaborator
//! over the generators `GeneratorModule` imports of it. Two columns are
//! counted.
//!
//! - **What blocks the elaborator.** Each accepted instance is exported
//!   and compared with `mono`'s by `same_body` and by its declaration's
//!   `Debug` text; a mismatch is counted with its first differing line.
//!   Each refusal is counted by its construct: the instances it refuses,
//!   the fixtures it refuses one in, and the fixtures it alone keeps from
//!   being whole. Each struct instance the elaborated module declares is
//!   compared with `mono`'s declaration of the same name by its `Debug`
//!   text: equal, lacking member rows `mono`'s has (rows an instance the
//!   elaborator refused demands), holding a row `mono`'s lacks, or
//!   differing otherwise, listed with its first differing field.
//! - **What the reach holds.** Every generator whose instances `mono`'s
//!   output holds is walked by the same rule, with no elaboration
//!   (`generator_constructs`): the ops each construct counts, the
//!   generators holding one, and the fixtures reaching one.
//!
//! A fixture `mono` fails is elaborated too, and counted by whether the
//! elaborator fails with the same words.
//!
//! The Markdown tables go to stdout. With `MOJITO_CENSUS_DETAIL` set, each
//! refusal and mismatch is also written to stderr with its detail, and with
//! `MOJITO_CENSUS_DUMP=DIR` each mismatched instance's two texts are
//! written to `DIR`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use mojito::Compiler;
use mojito::dialect::export::{ExportedItem, export_items};
use mojito::dialect::import::GeneratorModule;
use mojito::dialect::pliron::context::Context;
use mojito::dialect::types::ExportContext;
use mojito::mir::text::disassemble_functions;
use mojito::mir::text::package::same_body;
use mojito::mir::{
    MirDeclarations, MirFunction, MirProgram, MirStructDeclaration as StructDeclaration,
};
use mojito::native::elaborate::{Construct, ElaboratorOptions, elaborate, generator_constructs};
use mojito::native::target::NativeTarget;
use mojito::param_expr::ParamContext;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("elaborate_census: {error}");
            ExitCode::FAILURE
        }
    }
}

/// What one fixture came to.
enum Outcome {
    Counted(Box<Fixture>),
    Failed(String),
}

/// The counts of one fixture.
#[derive(Default)]
struct Fixture {
    accepted: usize,
    /// Accepted instances binding a parameter (`$mono` names).
    parametric: usize,
    /// Each mismatched instance, with its first differing line.
    mismatches: Vec<(String, String)>,
    /// The instances each construct refused.
    refused: BTreeMap<Construct, BTreeSet<String>>,
    /// The ops of the reached generators each construct counts, and the
    /// generators holding one.
    reach_ops: BTreeMap<Construct, usize>,
    reach_generators: BTreeMap<Construct, BTreeSet<String>>,
    /// Instances `mono` made.
    instances: usize,
    /// The detail of each refusal no slice owns.
    unowned: Vec<String>,
    /// The constructs refusing each instance a refusal names.
    per_instance: BTreeMap<String, BTreeSet<Construct>>,
    /// How the struct instances the elaborated module declares compare
    /// with `mono`'s.
    structs: StructCounts,
}

/// The struct instances a module declares, compared with `mono`'s by name.
#[derive(Default)]
struct StructCounts {
    declared: usize,
    equal: usize,
    /// Differing in member rows alone, the elaborator's a subset of
    /// `mono`'s.
    rows_missing: usize,
    /// Differing in member rows alone, the elaborator holding one `mono`
    /// lacks.
    rows_extra: Vec<String>,
    /// Any other difference, with its first differing field.
    other: Vec<String>,
}

fn run() -> Result<(), String> {
    let mut jobs = std::thread::available_parallelism().map_or(1, usize::from);
    let mut roots = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--jobs" => {
                jobs = args
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or("--jobs takes a number")?;
            }
            _ => roots.push(PathBuf::from(arg)),
        }
    }
    if roots.is_empty() {
        roots.push(PathBuf::from("assets/ok"));
    }
    let mut paths = Vec::new();
    for root in &roots {
        collect(root, &mut paths).map_err(|error| format!("{}: {error}", root.display()))?;
    }
    paths.sort();
    let outcomes = census_all(&paths, jobs);
    report(&paths, &outcomes);
    Ok(())
}

fn collect(path: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if path.is_dir() {
        for entry in std::fs::read_dir(path)? {
            collect(&entry?.path(), out)?;
        }
    } else if path
        .extension()
        .is_some_and(|extension| extension == "mojo")
    {
        out.push(path.to_path_buf());
    }
    Ok(())
}

fn census_all(paths: &[PathBuf], jobs: usize) -> Vec<Outcome> {
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let outcomes: Mutex<Vec<Option<Outcome>>> =
        Mutex::new(std::iter::repeat_with(|| None).take(paths.len()).collect());
    std::thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            std::thread::Builder::new()
                .stack_size(256 << 20)
                .spawn_scoped(scope, || {
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(path) = paths.get(index) else { break };
                        let outcome = census_path(path);
                        outcomes.lock().expect("no worker panics holding the lock")[index] =
                            Some(outcome);
                        let finished = done.fetch_add(1, Ordering::Relaxed) + 1;
                        eprint!("\r\x1b[2K[{finished}/{}] {}", paths.len(), path.display());
                        let _ = std::io::stderr().flush();
                    }
                })
                .expect("spawn a census worker");
        }
    });
    eprintln!();
    outcomes
        .into_inner()
        .expect("every worker finished")
        .into_iter()
        .map(|outcome| outcome.unwrap_or_else(|| Outcome::Failed("not reached".into())))
        .collect()
}

fn census_path(path: &Path) -> Outcome {
    match catch_unwind(AssertUnwindSafe(|| census_fixture(path))) {
        Ok(Ok(fixture)) => Outcome::Counted(Box::new(fixture)),
        Ok(Err(error)) => Outcome::Failed(error),
        Err(_) => Outcome::Failed("panicked".into()),
    }
}

fn census_fixture(path: &Path) -> Result<Fixture, String> {
    let compiled = Compiler::default()
        .compile_path(path)
        .map_err(|error| format!("compile: {}", first_line(&error.to_string())))?;
    let program = compiled.elaborated_mir();
    if !program.invariant_errors.is_empty() {
        return Err("compile: the program does not verify".into());
    }
    let bodies = compiled.imported_package().map(|package| &package.bodies);
    let entries = mojito::mir::entry_roots(program);
    let target = NativeTarget::host();
    let locate = |span: &_| compiled.source_point(span);
    let mono = match mojito::native::mono::specialize_importing(
        program,
        bodies,
        &entries,
        target.as_ref(),
    ) {
        Ok(mono) => mono,
        Err(error) => return Err(failed_alike(&error.to_string(), program, bodies, &locate)),
    };
    let mut fixture = Fixture {
        instances: mono.program.functions.len(),
        ..Fixture::default()
    };

    let mut ctx = context()?;
    let elaborated = elaborate(
        &mut ctx,
        &locate,
        None,
        program,
        bodies,
        &entries,
        ElaboratorOptions {
            target: target.as_ref(),
            optimize_interpreter: false,
        },
    )
    .map_err(|error| format!("elaborate: {}", first_line(&error.to_string())))?;
    let detailed = std::env::var_os("MOJITO_CENSUS_DETAIL").is_some();
    for refusal in &elaborated.refusals {
        if detailed {
            eprintln!(
                "\nrefused {} `{}` ({}): {}",
                path.display(),
                refusal.instance,
                refusal.construct.name(),
                refusal.detail
            );
        }
        if refusal.construct.owner() == "none" {
            fixture.unowned.push(format!(
                "`{}` in `{}`: {}",
                refusal.construct.name(),
                refusal.instance,
                first_line(&refusal.detail)
            ));
        }
        fixture
            .refused
            .entry(refusal.construct)
            .or_default()
            .insert(refusal.instance.clone());
        fixture
            .per_instance
            .entry(refusal.instance.clone())
            .or_default()
            .insert(refusal.construct);
    }
    let params = ExportContext::from(ParamContext::new());
    let mut exported = Vec::new();
    let mut structs = Vec::new();
    export_items(&ctx, &params, elaborated.module, |item| match item {
        ExportedItem::Body {
            name,
            function,
            declaration,
        } => exported.push((name, function, declaration)),
        ExportedItem::Struct(declaration) => structs.push(declaration),
        ExportedItem::Declaration(_) | ExportedItem::Trait(_) => {}
    })
    .map_err(|error| format!("export: {}", first_line(&error.err.to_string())))?;
    fixture.structs = compare_structs(&structs, &mono.program.declarations);
    for (name, function, declaration) in exported {
        fixture.accepted += 1;
        if name.contains("$mono") {
            fixture.parametric += 1;
        }
        let expected = mono
            .program
            .functions
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, function)| function);
        let expected_declaration = mono.program.declarations.function(&name);
        let detail = match expected {
            None => Some("no instance of `mono`'s".to_string()),
            Some(expected) if !same_body(&function, expected) => Some(first_difference(
                &name,
                &function,
                expected,
                &mono.program.declarations,
            )),
            Some(_)
                if format!("{declaration:?}") != format!("{:?}", expected_declaration.cloned()) =>
            {
                Some("the declaration differs".to_string())
            }
            Some(_) => None,
        };
        if let Some(detail) = detail {
            if detailed {
                eprintln!("\nmismatch {} `{name}`: {detail}", path.display());
            }
            fixture.mismatches.push((name, detail));
        }
    }

    let mut reach = context()?;
    let mut generators = GeneratorModule::new(&mut reach, program, &locate)
        .map_err(|error| format!("import: {}", first_line(&error.err.to_string())))?;
    for row in &mono.counts.generators {
        if row.instances == 0 {
            continue;
        }
        let op = match bodies {
            Some(bodies) => generators.materialize(&mut reach, bodies, &row.template),
            None => Ok(generators.function(&row.template)),
        };
        let Ok(Some(op)) = op else {
            continue;
        };
        for (construct, _) in generator_constructs(&reach, op) {
            *fixture.reach_ops.entry(construct).or_default() += 1;
            fixture
                .reach_generators
                .entry(construct)
                .or_default()
                .insert(row.template.clone());
        }
    }
    Ok(fixture)
}

/// The failure of a fixture `mono` fails with `expected`, its kind saying
/// whether the elaborator fails with the same words.
fn failed_alike(
    expected: &str,
    program: &MirProgram,
    bodies: Option<&mojito::mir::text::package::PackageBodies>,
    locate: &(dyn Fn(&mojito::token::SourceSpan) -> Option<mojito::mir::SourcePoint> + Sync),
) -> String {
    let entries = mojito::mir::entry_roots(program);
    let target = NativeTarget::host();
    let elaborated = context().and_then(|mut ctx| {
        elaborate(
            &mut ctx,
            locate,
            None,
            program,
            bodies,
            &entries,
            ElaboratorOptions {
                target: target.as_ref(),
                optimize_interpreter: false,
            },
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
    });
    match elaborated {
        Err(found) if found == expected => {
            format!("mono, the elaborator alike: {}", first_line(expected))
        }
        Err(found) => format!(
            "mono, the elaborator otherwise: {} / elaborator: {}",
            first_line(expected),
            first_line(&found)
        ),
        Ok(()) => format!("mono, the elaborator not: {}", first_line(expected)),
    }
}

/// How each struct instance of `structs` compares with `mono`'s
/// declaration of it in `declarations`.
fn compare_structs(structs: &[StructDeclaration], declarations: &MirDeclarations) -> StructCounts {
    let mut counts = StructCounts {
        declared: structs.len(),
        ..StructCounts::default()
    };
    for declaration in structs {
        let Some(expected) = declarations
            .structs
            .iter()
            .find(|known| known.name == declaration.name)
        else {
            counts
                .other
                .push(format!("`{}` is no struct of `mono`'s", declaration.name));
            continue;
        };
        // A map's `Debug` text follows its iteration order.
        let (declaration, expected) =
            if declaration.explicit_destructors == expected.explicit_destructors {
                let unmapped = |declaration: &StructDeclaration| StructDeclaration {
                    explicit_destructors: std::collections::HashMap::new(),
                    ..declaration.clone()
                };
                (&unmapped(declaration), &unmapped(expected))
            } else {
                (declaration, expected)
            };
        if format!("{declaration:?}") == format!("{expected:?}") {
            counts.equal += 1;
            continue;
        }
        let without_rows = |declaration: &StructDeclaration| {
            let mut declaration = declaration.clone();
            declaration.members.clear();
            declaration.witness_tables.clear();
            format!("{declaration:?}")
        };
        if without_rows(declaration) != without_rows(expected) {
            let field = first_field_difference(declaration, expected);
            counts
                .other
                .push(format!("`{}` differs in {field}", declaration.name));
            continue;
        }
        let rows = |declaration: &StructDeclaration| -> BTreeSet<String> {
            declaration
                .members
                .iter()
                .map(|member| format!("{member:?}"))
                .chain(
                    declaration
                        .witness_tables
                        .iter()
                        .map(|table| format!("{table:?}")),
                )
                .collect()
        };
        if rows(declaration).is_subset(&rows(expected)) {
            counts.rows_missing += 1;
        } else {
            counts.rows_extra.push(format!("`{}`", declaration.name));
        }
    }
    counts
}

/// The first top-level field of `left`'s `Debug` text that differs from
/// `right`'s, by its line.
fn first_field_difference(left: &StructDeclaration, right: &StructDeclaration) -> String {
    let (left, right) = (format!("{left:#?}"), format!("{right:#?}"));
    left.lines()
        .zip(right.lines())
        .find(|(left, right)| left != right)
        .map_or_else(
            || "its length".to_string(),
            |(left, right)| format!("`{}` / `mono`: `{}`", left.trim(), right.trim()),
        )
}

fn context() -> Result<Context, String> {
    let mut ctx = Context::new();
    mojito::dialect::register(&mut ctx).map_err(|error| format!("register: {}", error.err))?;
    Ok(ctx)
}

/// The first line on which `function`'s text and `expected`'s differ,
/// each printed as a one-function program under `declarations`.
fn first_difference(
    name: &str,
    function: &MirFunction,
    expected: &MirFunction,
    declarations: &MirDeclarations,
) -> String {
    let print = |function: &MirFunction| {
        disassemble_functions(&MirProgram {
            functions: vec![(name.to_string(), function.clone())],
            declarations: declarations.clone(),
            invariant_errors: Vec::new(),
        })
        .unwrap_or_default()
    };
    let (left, right) = (print(function), print(expected));
    if let Some(dump) = std::env::var_os("MOJITO_CENSUS_DUMP") {
        let dump = Path::new(&dump);
        let _ = std::fs::create_dir_all(dump);
        let _ = std::fs::write(dump.join(format!("{name}.elaborated.mir")), &left);
        let _ = std::fs::write(dump.join(format!("{name}.mono.mir")), &right);
    }
    left.lines()
        .zip(right.lines())
        .find(|(left, right)| left != right)
        .map_or_else(
            || "the bodies differ beyond their text".to_string(),
            |(left, right)| format!("`{}` / `mono`: `{}`", left.trim(), right.trim()),
        )
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or_default().to_string()
}

fn report(paths: &[PathBuf], outcomes: &[Outcome]) {
    let mut failures: BTreeMap<String, usize> = BTreeMap::new();
    let mut counted = 0;
    let mut whole = Vec::new();
    let mut instances = 0;
    let mut accepted = 0;
    let mut mismatches: BTreeMap<String, usize> = BTreeMap::new();
    let mut mismatched_fixtures = 0;
    let mut refused: BTreeMap<Construct, (usize, usize, usize)> = BTreeMap::new();
    let mut reach: BTreeMap<Construct, (usize, BTreeSet<String>, usize)> = BTreeMap::new();
    let mut refused_instances = BTreeSet::new();
    let mut reduced = 0;
    let mut parametric = 0;
    let mut unowned: BTreeMap<String, usize> = BTreeMap::new();
    let mut combinations: BTreeMap<Vec<&'static str>, usize> = BTreeMap::new();
    let mut mismatched: Vec<String> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    let mut structs = StructCounts::default();
    for (path, outcome) in paths.iter().zip(outcomes) {
        let fixture = match outcome {
            Outcome::Counted(fixture) => fixture,
            Outcome::Failed(error) => {
                let kind = error.split(':').next().unwrap_or_default().to_string();
                if std::env::var_os("MOJITO_CENSUS_DETAIL").is_some() {
                    eprintln!("\nfailed {}: {error}", path.display());
                }
                *failures.entry(kind).or_default() += 1;
                failed.push(format!("`{}`: {error}", path.display()));
                continue;
            }
        };
        counted += 1;
        structs.declared += fixture.structs.declared;
        structs.equal += fixture.structs.equal;
        structs.rows_missing += fixture.structs.rows_missing;
        for (rows, list) in [
            (&fixture.structs.rows_extra, &mut structs.rows_extra),
            (&fixture.structs.other, &mut structs.other),
        ] {
            list.extend(
                rows.iter()
                    .map(|row| format!("`{}`: {row}", path.display())),
            );
        }
        for detail in &fixture.unowned {
            *unowned.entry(detail.clone()).or_default() += 1;
        }
        instances += fixture.instances;
        accepted += fixture.accepted;
        if !fixture.mismatches.is_empty() {
            mismatched_fixtures += 1;
        }
        for (name, detail) in &fixture.mismatches {
            *mismatches.entry(detail.clone()).or_default() += 1;
            mismatched.push(format!("`{}` `{name}`", path.display()));
        }
        for constructs in fixture.per_instance.values() {
            let key = constructs
                .iter()
                .map(|construct| construct.name())
                .collect();
            *combinations.entry(key).or_default() += 1;
        }
        if fixture.refused.is_empty() && fixture.mismatches.is_empty() {
            whole.push(path.display().to_string());
        }
        for (construct, names) in &fixture.refused {
            let row = refused.entry(*construct).or_default();
            row.0 += names.len();
            row.1 += 1;
            if fixture.refused.len() == 1 {
                row.2 += 1;
            }
            refused_instances.extend(names.iter().cloned());
        }
        reduced += fixture
            .per_instance
            .keys()
            .filter(|name| name.contains("$REMOVED$ARG"))
            .count();
        parametric += fixture.parametric;
        for (construct, ops) in &fixture.reach_ops {
            let row = reach.entry(*construct).or_default();
            row.0 += ops;
            row.1
                .extend(fixture.reach_generators[construct].iter().cloned());
            row.2 += 1;
        }
    }
    println!("# Elaborator census\n");
    println!("| Measure | Count |\n|---|---|");
    println!("| Fixtures | {} |", paths.len());
    println!("| Fixtures counted | {counted} |");
    for (kind, count) in &failures {
        println!("| Fixtures failing at `{kind}` | {count} |");
    }
    println!("| Instances `mono` made (summed) | {instances} |");
    println!("| Instances accepted (summed) | {accepted} |");
    println!("| Parametric instances accepted (summed) | {parametric} |");
    println!("| Fixtures with a mismatched instance | {mismatched_fixtures} |");
    println!(
        "| Fixtures whole (no refusal, no mismatch) | {} |",
        whole.len()
    );
    println!(
        "| Distinct instance names refused | {} |",
        refused_instances.len()
    );
    println!(
        "| Instances refused of a generator without its unused arguments (summed) | {reduced} |"
    );
    println!(
        "| Struct instances declared (summed) | {} |",
        structs.declared
    );
    println!(
        "| Struct instances equal to `mono`'s (summed) | {} |",
        structs.equal
    );
    println!(
        "| Struct instances lacking member rows `mono` has (summed) | {} |",
        structs.rows_missing
    );
    println!(
        "| Struct instances holding a member row `mono` lacks (summed) | {} |",
        structs.rows_extra.len()
    );
    println!(
        "| Struct instances differing otherwise (summed) | {} |",
        structs.other.len()
    );
    println!("\n## What blocks the elaborator\n");
    println!(
        "| Refusal | Owner | Instances refused (summed) | Fixtures refusing one | Fixtures it alone blocks |"
    );
    println!("|---|---|---|---|---|");
    for (construct, (names, fixtures, alone)) in &refused {
        println!(
            "| `{}` | {} | {names} | {fixtures} | {alone} |",
            construct.name(),
            construct.owner()
        );
    }
    println!("\n## What the reach holds\n");
    println!(
        "| Construct | Owner | Ops (summed) | Generators holding one | Fixtures reaching one |"
    );
    println!("|---|---|---|---|---|");
    for (construct, (ops, generators, fixtures)) in &reach {
        println!(
            "| `{}` | {} | {ops} | {} | {fixtures} |",
            construct.name(),
            construct.owner(),
            generators.len()
        );
    }
    if !mismatches.is_empty() {
        println!("\n## Mismatches\n");
        let mut rows: Vec<_> = mismatches.into_iter().collect();
        rows.sort_by(|left, right| right.1.cmp(&left.1));
        for (detail, count) in rows.into_iter().take(40) {
            println!("- {count}: {detail}");
        }
    }
    println!("\n## Refused instances by the constructs refusing them\n");
    println!("| Constructs | Instances (summed) |\n|---|---|");
    let mut rows: Vec<_> = combinations.into_iter().collect();
    rows.sort_by(|left, right| right.1.cmp(&left.1));
    for (constructs, count) in rows.into_iter().take(30) {
        println!("| {} | {count} |", constructs.join(", "));
    }
    if !mismatched.is_empty() {
        println!("\n## Mismatched instances\n");
        for line in mismatched.iter().take(60) {
            println!("- {line}");
        }
    }
    if !structs.rows_extra.is_empty() || !structs.other.is_empty() {
        println!("\n## Struct instances differing from `mono`'s\n");
        for line in structs.rows_extra.iter().chain(&structs.other).take(60) {
            println!("- {line}");
        }
    }
    if !unowned.is_empty() {
        println!("\n## Refusals no slice owns\n");
        let mut rows: Vec<_> = unowned.into_iter().collect();
        rows.sort_by(|left, right| right.1.cmp(&left.1));
        for (detail, count) in rows.into_iter().take(40) {
            println!("- {count}: {detail}");
        }
    }
    if !failed.is_empty() {
        println!("\n## Failures\n");
        for line in failed.iter().take(40) {
            println!("- {line}");
        }
    }
    if !whole.is_empty() {
        println!("\n## Whole fixtures\n");
        for path in whole.iter().take(40) {
            println!("- `{path}`");
        }
    }
    println!();
}
