//! Pass tests in the shape of MLIR's `mlir-opt` golden tests: each case
//! under `tests/mir_passes/<pass>/` is a canonical MIR artifact, `<case>.mir`,
//! run through the pass its directory names; the printed `functions:`
//! section is compared with `<case>.expected` (`UPDATE_EXPECT=1` rewrites
//! it). A case with a `<case>.error` file instead expects `opt` to fail with that
//! report, after `mlir-opt -verify-diagnostics`.
//!
//! Each `lower-lit` case that expects output also runs as
//! `<case>::dialect_ops`: its op phase on the dialects, its type phase on
//! MIR, and the same `<case>.expected`; and as `<case>::dialect_lit`: the
//! whole pass on the dialects. Each `elaborate-drops` case that expects
//! output also runs as `<case>::dialect_drops`: its destructor insertion
//! and copy elision on the dialects, the steps after them on MIR, and the
//! same `<case>.expected`.
//!
//! Only the passes that run on MIR are here: drop elaboration and
//! `lower-lit`. Every pass after `lower-lit` runs on the dialects, and its
//! cases are dialect text under `tests/dialect_passes`
//! (`tests/dialect_pass_test.rs`). See `tests/mir_passes/README.md`.

use libtest_mimic::{Arguments, Failed, Trial};
use mojito::analysis::{Pass, opt, pass_named};
use mojito::dialect;
use mojito::dialect::pliron::context::Context;
use mojito::dialect::pliron::op::Op;
use mojito::dialect::pliron::operation::verify_operation;
use mojito::dialect::pliron::printable::Printable;
use mojito::mir::text::disassemble_functions;
use std::path::{Path, PathBuf};

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/mir_passes");
    let cases = cases(&root);
    let count = cases.len();
    let mut trials = vec![Trial::test("mir_pass::guard", move || {
        if count == 0 {
            return Err(Failed::from("no MIR pass cases under tests/mir_passes"));
        }
        Ok(())
    })];
    for (pass, path) in cases {
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        if pass == "lower-lit" && !path.with_extension("error").exists() {
            let ops = path.clone();
            trials.push(Trial::test(
                format!("mir_pass::{pass}::{stem}::dialect_ops"),
                move || run_dialect_ops_case(&ops),
            ));
            let lit = path.clone();
            trials.push(Trial::test(
                format!("mir_pass::{pass}::{stem}::dialect_lit"),
                move || run_dialect_lit_case(&lit),
            ));
        }
        if pass == "elaborate-drops" && !path.with_extension("error").exists() {
            let drops = path.clone();
            trials.push(Trial::test(
                format!("mir_pass::{pass}::{stem}::dialect_drops"),
                move || run_dialect_drops_case(&drops),
            ));
        }
        trials.push(Trial::test(
            format!("mir_pass::{pass}::{stem}"),
            move || run_case(&pass, &path),
        ));
    }
    libtest_mimic::run(&Arguments::from_args(), trials).exit();
}

/// Every `<pass>/<case>.mir` under `root`, sorted.
fn cases(root: &Path) -> Vec<(String, PathBuf)> {
    let mut cases = Vec::new();
    for directory in std::fs::read_dir(root).expect("read tests/mir_passes") {
        let directory = directory.expect("read tests/mir_passes entry").path();
        if !directory.is_dir() {
            continue;
        }
        let pass = directory
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        for file in std::fs::read_dir(&directory).expect("read a pass directory") {
            let file = file.expect("read a pass directory entry").path();
            if file.extension().is_some_and(|extension| extension == "mir") {
                cases.push((pass.clone(), file));
            }
        }
    }
    cases.sort();
    cases
}

fn run_case(pass_name: &str, path: &Path) -> Result<(), Failed> {
    let pass = pass_named(pass_name)
        .ok_or_else(|| format!("directory `{pass_name}` names no registered pass"))?;
    let input = std::fs::read(path).map_err(|error| format!("read case: {error}"))?;
    let label = format!(
        "{pass_name}/{}",
        path.file_name().unwrap_or_default().to_string_lossy()
    );
    let error_file = path.with_extension("error");
    if error_file.exists() {
        let error = opt(&input, &label, &[pass])
            .err()
            .ok_or("the case has an `.error` file but `opt` accepts it")?;
        expect_test::expect_file![error_file].assert_eq(&format!("{error}\n"));
        return Ok(());
    }
    let loaded = opt(&input, &label, &[]).map_err(|error| error.to_string())?;
    let canonical = disassemble_functions(&loaded).map_err(|error| error.to_string())?;
    if functions_section(&input) != Some(canonical.as_str()) {
        return Err(Failed::from(
            "input is not canonical: pass it through `mojito opt` first",
        ));
    }
    let passes = case_passes(pass_name, &input, pass)?;
    let program = opt(&input, &label, &passes).map_err(|error| error.to_string())?;
    if let Some((name, _)) = program
        .functions
        .iter()
        .find(|(_, function)| runs_after_lower_lit(pass_name) && !function.is_lowered())
    {
        return Err(Failed::from(format!(
            "`{name}` keeps its slots past `lower-lit`, which lowers every body"
        )));
    }
    let printed = disassemble_functions(&program).map_err(|error| error.to_string())?;
    expect_test::expect_file![path.with_extension("expected")].assert_eq(&printed);
    Ok(())
}

/// The `lower-lit` case at `path` with its op phase run on the dialects
/// (`dialect::transforms::lower_lit_ops`) and its type phase on MIR
/// (`mir::lower_lit_types`): the printed `functions:` section must be
/// `<case>.expected`, as the whole pass on MIR prints it.
fn run_dialect_ops_case(path: &Path) -> Result<(), Failed> {
    let input = std::fs::read(path).map_err(|error| format!("read case: {error}"))?;
    let label = format!(
        "lower-lit/{}",
        path.file_name().unwrap_or_default().to_string_lossy()
    );
    let mut program = opt(&input, &label, &[]).map_err(|error| error.to_string())?;
    for (_, function) in &mut program.functions {
        mojito::mir::trim_registers(function);
    }
    let mut ctx = Context::new();
    let shown = |ctx: &Context, error: dialect::pliron::result::Error| {
        format!("{}: {}", error.disp(ctx), error.err)
    };
    dialect::register(&mut ctx).map_err(|error| shown(&ctx, error))?;
    let module = dialect::import::import_parametric_program(&mut ctx, &program, &|_| None)
        .map_err(|error| shown(&ctx, error))?;
    dialect::transforms::lower_lit_ops::lower_lit_ops(&mut ctx, module, &program.declarations)
        .map_err(|error| shown(&ctx, error))?;
    verify_operation(module.get_operation(), &ctx).map_err(|error| shown(&ctx, error))?;
    let mut lowered = dialect::export::export_program(
        &ctx,
        &dialect::types::ExportContext::default(),
        module,
        &|_| None,
    )
    .map_err(|error| shown(&ctx, error))?;
    mojito::mir::lower_lit_types(&mut lowered.functions, &lowered.declarations);
    let findings = mojito::mir::verify::verify(&lowered);
    if !findings.is_empty() {
        return Err(Failed::from(findings.join("\n")));
    }
    let printed = disassemble_functions(&lowered).map_err(|error| error.to_string())?;
    let expected = std::fs::read_to_string(path.with_extension("expected"))
        .map_err(|error| format!("read the expected output: {error}"))?;
    if printed != expected {
        return Err(Failed::from(format!(
            "the op phase on the dialects prints\n{printed}\nwhere MIR's prints\n{expected}"
        )));
    }
    Ok(())
}

/// The `lower-lit` case at `path` run whole on the dialects
/// (`dialect::transforms::lower_lit::lower_lit`): its op phase, then its
/// type phase, with no MIR phase after; the printed `functions:` section
/// must be `<case>.expected`, as the whole pass on MIR prints it.
fn run_dialect_lit_case(path: &Path) -> Result<(), Failed> {
    let input = std::fs::read(path).map_err(|error| format!("read case: {error}"))?;
    let label = format!(
        "lower-lit/{}",
        path.file_name().unwrap_or_default().to_string_lossy()
    );
    let mut program = opt(&input, &label, &[]).map_err(|error| error.to_string())?;
    for (_, function) in &mut program.functions {
        mojito::mir::trim_registers(function);
    }
    let mut ctx = Context::new();
    let shown = |ctx: &Context, error: dialect::pliron::result::Error| {
        format!("{}: {}", error.disp(ctx), error.err)
    };
    dialect::register(&mut ctx).map_err(|error| shown(&ctx, error))?;
    let module = dialect::import::import_parametric_program(&mut ctx, &program, &|_| None)
        .map_err(|error| shown(&ctx, error))?;
    dialect::transforms::lower_lit::lower_lit(&mut ctx, module, &program.declarations)
        .map_err(|error| shown(&ctx, error))?;
    verify_operation(module.get_operation(), &ctx).map_err(|error| shown(&ctx, error))?;
    let mut lowered = dialect::export::export_program(
        &ctx,
        &dialect::types::ExportContext::default(),
        module,
        &|_| None,
    )
    .map_err(|error| shown(&ctx, error))?;
    for (_, function) in &mut lowered.functions {
        mojito::mir::trim_registers(function);
    }
    let findings = mojito::mir::verify::verify(&lowered);
    if !findings.is_empty() {
        return Err(Failed::from(findings.join("\n")));
    }
    let printed = disassemble_functions(&lowered).map_err(|error| error.to_string())?;
    let expected = std::fs::read_to_string(path.with_extension("expected"))
        .map_err(|error| format!("read the expected output: {error}"))?;
    if printed != expected {
        return Err(Failed::from(format!(
            "`lower-lit` on the dialects prints\n{printed}\nwhere MIR's prints\n{expected}"
        )));
    }
    Ok(())
}

/// The `elaborate-drops` case at `path` with its destructor insertion,
/// copy elision, and destructor calls run on the dialects
/// (`dialect::transforms::check_lifetimes::LifetimeCheck::insert_destructors`,
/// `optimize_copy_destroys`, and `emit_destructor_calls`) and the rest of
/// the pass on MIR: each body, imported keeping its slots, gets the drops
/// at its stores, its deaths, and its partly built receiver's drops, has
/// its dying copies elided and its deaths' destructors called, is
/// exported, and goes through the steps after them
/// (`analysis::finish_after_destructor_calls`). The module initializer
/// gets the drops at its stores and its destructor calls alone, then its
/// own last steps
/// (`analysis::finish_module_initializer_after_destructor_calls`). A body
/// counts the registers MIR's does, those copy elision erased included.
/// The printed `functions:` section must be `<case>.expected`.
fn run_dialect_drops_case(path: &Path) -> Result<(), Failed> {
    use mojito::dialect::transforms::check_lifetimes::{LifetimeCheck, MODULE_INITIALIZER};
    let input = std::fs::read(path).map_err(|error| format!("read case: {error}"))?;
    let label = format!(
        "elaborate-drops/{}",
        path.file_name().unwrap_or_default().to_string_lossy()
    );
    let pass = pass_named("elaborate-drops").ok_or("`elaborate-drops` is not registered")?;
    let elaborated = opt(&input, &label, &[pass]).map_err(|error| error.to_string())?;
    let program = opt(&input, &label, &[]).map_err(|error| error.to_string())?;
    let declarations = program.declarations.clone();
    let mut ctx = Context::new();
    let shown = |ctx: &Context, error: dialect::pliron::result::Error| {
        format!("{}: {}", error.disp(ctx), error.err)
    };
    dialect::register(&mut ctx).map_err(|error| shown(&ctx, error))?;
    let module = dialect::import::import_parametric_program(&mut ctx, &program, &|_| None)
        .map_err(|error| shown(&ctx, error))?;
    let check = LifetimeCheck::new(&declarations);
    let masks: Vec<(String, Vec<bool>)> = program
        .functions
        .iter()
        .map(|(name, _)| (name.clone(), declarations.signature(name).ref_mask()))
        .collect();
    let callees = mojito::mir::loan_lattice::CalleeRefParams::of(&declarations, &masks);
    let generators = dialect::transforms::lower_lit_types::module_functions(&ctx, module);
    let mut counts = std::collections::HashMap::new();
    for generator in generators {
        check
            .insert_destructors(&mut ctx, generator, &callees)
            .map_err(|error| shown(&ctx, error))?;
        let mut next = dialect::named_register_bound(&ctx, generator);
        check
            .optimize_copy_destroys(&mut ctx, generator, &callees)
            .map_err(|error| shown(&ctx, error))?;
        check
            .emit_destructor_calls(&mut ctx, generator, &mut next)
            .map_err(|error| shown(&ctx, error))?;
        let symbol = dialect::kgen::ops::Signature::of(&ctx, generator)
            .map_err(|error| shown(&ctx, error))?
            .symbol;
        counts.insert(symbol, next);
    }
    verify_operation(module.get_operation(), &ctx).map_err(|error| shown(&ctx, error))?;
    let exported = dialect::export::export_program(
        &ctx,
        &dialect::types::ExportContext::default(),
        module,
        &|_| None,
    )
    .map_err(|error| shown(&ctx, error))?;
    let mut finished = elaborated;
    for (name, mut function) in exported.functions {
        if let Some(Some(count)) = counts.get(&name) {
            function.n_regs = function.n_regs.max(*count);
        }
        let finish = if name == MODULE_INITIALIZER {
            mojito::analysis::finish_module_initializer_after_destructor_calls(
                function,
                &declarations,
            )
        } else {
            mojito::analysis::finish_after_destructor_calls(function, &declarations)
        };
        let slot = finished
            .functions
            .iter_mut()
            .find(|(finished, _)| *finished == name)
            .ok_or_else(|| format!("the export holds `{name}`, which the case does not"))?;
        slot.1 = finish;
    }
    let findings = mojito::mir::verify::verify(&finished);
    if !findings.is_empty() {
        return Err(Failed::from(findings.join("\n")));
    }
    let printed = disassemble_functions(&finished).map_err(|error| error.to_string())?;
    let expected = std::fs::read_to_string(path.with_extension("expected"))
        .map_err(|error| format!("read the expected output: {error}"))?;
    if printed != expected {
        return Err(Failed::from(format!(
            "the destructor insertion on the dialects prints\n{printed}\nwhere MIR's prints\n{expected}"
        )));
    }
    Ok(())
}

/// The passes the case `input` of the pass `pass`, named `name`, runs
/// through: `pass` last, behind `lower-lit` when a body holds slots the pass
/// does not read.
fn case_passes(
    name: &str,
    input: &[u8],
    pass: &'static Pass,
) -> Result<Vec<&'static Pass>, Failed> {
    let loaded = opt(input, name, &[]).map_err(|error| error.to_string())?;
    let lower_lit = pass_named("lower-lit").ok_or("`lower-lit` is not registered")?;
    let slots = loaded
        .functions
        .iter()
        .any(|(_, function)| !function.is_lowered());
    Ok(if slots && runs_after_lower_lit(name) {
        vec![lower_lit, pass]
    } else {
        vec![pass]
    })
}

/// Whether the pass `name` reads MIR past `lower-lit`, as every pass but
/// drop elaboration and `lower-lit` itself does: a case written in slot
/// form is lowered first, as the pipeline lowers each body before it.
fn runs_after_lower_lit(name: &str) -> bool {
    !matches!(name, "elaborate-drops" | "lower-lit")
}

/// The `functions: [ … ]` section of an artifact's text, as
/// [`disassemble_functions`] prints it: from its opening line through the
/// line before the artifact's closing brace.
fn functions_section(input: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(input).ok()?;
    let start = text.find("\n  functions: [\n")? + 1;
    text[start..].strip_suffix("}\n")
}
