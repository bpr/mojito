//! The census of the elaborator over `kgen.generator` ops
//! (`mojito::native::elaborate`).
//!
//! ```text
//! cargo run --release --example elaborate_census -- [--jobs N] [PATH...]
//! ```
//!
//! Each `.mojo` file under the given paths (by default `assets/ok`) is
//! compiled with `Compiler::default()`, and the module the elaborator reads
//! of it is elaborated from its entry roots. Two columns are counted.
//!
//! - **What blocks the elaborator.** Each refusal is counted by its
//!   construct: the instances it refuses, the fixtures it refuses one in,
//!   and the fixtures it alone keeps from being whole. A fixture is whole
//!   when the elaborator refuses no instance of it.
//! - **What the reach holds.** Every generator the elaboration reached (the
//!   template of an instance it accepted or refused) is walked by the same
//!   rule, with no elaboration (`generator_constructs`): the ops each
//!   construct counts, the generators holding one, and the fixtures
//!   reaching one.
//!
//! A fixture that fails to compile or elaborate is counted as failed, with
//! its error's first line.
//!
//! The Markdown tables go to stdout. With `MOJITO_CENSUS_DETAIL` set, each
//! refusal and failure is also written to stderr with its detail.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use mojito::Compiler;
use mojito::compiler::ModuleStage;
use mojito::dialect::export::export_declarations;
use mojito::dialect::import::GeneratorModule;
use mojito::dialect::kgen::module::entry_roots;
use mojito::dialect::types::ExportContext;
use mojito::native::elaborate::{
    Construct, ElaboratorOptions, elaborate_module, generator_constructs,
};
use mojito::native::target::NativeTarget;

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
    /// The instances each construct refused.
    refused: BTreeMap<Construct, BTreeSet<String>>,
    /// The ops of the reached generators each construct counts, and the
    /// generators holding one.
    reach_ops: BTreeMap<Construct, usize>,
    reach_generators: BTreeMap<Construct, BTreeSet<String>>,
    /// The instances the elaborator demanded, accepted or refused.
    instances: usize,
    /// The detail of each refusal no slice owns.
    unowned: Vec<String>,
    /// The constructs refusing each instance a refusal names.
    per_instance: BTreeMap<String, BTreeSet<Construct>>,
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
    let elaborable = || {
        compiled
            .module_at(ModuleStage::Elaborable)
            .map_err(|error| format!("compile: {}", first_line(&error.to_string())))
    };
    let (mut ctx, module) = elaborable()?;
    let declarations = export_declarations(&ctx, &ExportContext::default(), module, &|_| None)
        .map_err(|error| format!("declarations: {}", first_line(&error.err.to_string())))?;
    let bodies = compiled.imported_package().map(|package| &package.bodies);
    let entries = entry_roots(&ctx, module);
    let target = NativeTarget::host();
    let locate = |span: &_| compiled.source_point(span);

    let elaborated = elaborate_module(
        &mut ctx,
        &locate,
        None,
        (module, &declarations),
        bodies,
        &entries,
        ElaboratorOptions {
            target: target.as_ref(),
            optimize_interpreter: false,
        },
    )
    .map_err(|error| format!("elaborate: {}", first_line(&error.to_string())))?;
    let mut fixture = Fixture {
        accepted: elaborated.instances.len(),
        parametric: elaborated
            .instances
            .iter()
            .filter(|(name, _)| name.contains("$mono"))
            .count(),
        ..Fixture::default()
    };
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
    fixture.instances = fixture.accepted + fixture.per_instance.len();

    let reached: BTreeSet<&str> = elaborated
        .instances
        .iter()
        .map(|(_, template)| template.as_str())
        .chain(
            elaborated
                .refusals
                .iter()
                .map(|refusal| refusal.template.as_str()),
        )
        .collect();
    let (mut reach, module) = elaborable()?;
    let mut generators =
        GeneratorModule::of_module(&mut reach, module, &declarations, &locate, None)
            .map_err(|error| format!("read: {}", first_line(&error.err.to_string())))?;
    for template in reached {
        let op = match bodies {
            Some(bodies) => generators.materialize(&mut reach, bodies, template),
            None => Ok(generators.function(template)),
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
                .insert(template.to_string());
        }
    }
    Ok(fixture)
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
    let mut refused: BTreeMap<Construct, (usize, usize, usize)> = BTreeMap::new();
    let mut reach: BTreeMap<Construct, (usize, BTreeSet<String>, usize)> = BTreeMap::new();
    let mut refused_instances = BTreeSet::new();
    let mut reduced = 0;
    let mut parametric = 0;
    let mut unowned: BTreeMap<String, usize> = BTreeMap::new();
    let mut combinations: BTreeMap<Vec<&'static str>, usize> = BTreeMap::new();
    let mut failed: Vec<String> = Vec::new();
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
        for detail in &fixture.unowned {
            *unowned.entry(detail.clone()).or_default() += 1;
        }
        instances += fixture.instances;
        accepted += fixture.accepted;
        for constructs in fixture.per_instance.values() {
            let key = constructs
                .iter()
                .map(|construct| construct.name())
                .collect();
            *combinations.entry(key).or_default() += 1;
        }
        if fixture.refused.is_empty() {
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
    println!("| Instances demanded, accepted or refused (summed) | {instances} |");
    println!("| Instances accepted (summed) | {accepted} |");
    println!("| Parametric instances accepted (summed) | {parametric} |");
    println!("| Fixtures whole (no refusal) | {} |", whole.len());
    println!(
        "| Distinct instance names refused | {} |",
        refused_instances.len()
    );
    println!(
        "| Instances refused of a generator without its unused arguments (summed) | {reduced} |"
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
    println!("\n## Refused instances by the constructs refusing them\n");
    println!("| Constructs | Instances (summed) |\n|---|---|");
    let mut rows: Vec<_> = combinations.into_iter().collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.1));
    for (constructs, count) in rows.into_iter().take(30) {
        println!("| {} | {count} |", constructs.join(", "));
    }
    if !unowned.is_empty() {
        println!("\n## Refusals no slice owns\n");
        let mut rows: Vec<_> = unowned.into_iter().collect();
        rows.sort_by_key(|row| std::cmp::Reverse(row.1));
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
