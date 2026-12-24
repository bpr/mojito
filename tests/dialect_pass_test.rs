//! Pass tests in the shape of MLIR's `mlir-opt` golden tests: each case
//! under `tests/dialect_passes/<pass>/` is a module in dialect text,
//! `<case>.mlir`, run through the pass over the dialects its directory
//! names (`mojito::dialect::transforms::pass_named`); the printed module is
//! compared with `<case>.expected` (`UPDATE_EXPECT=1` rewrites it). A case
//! with a `<case>.error` file instead expects reading, verifying, or
//! running it to fail with that report, after `mlir-opt
//! -verify-diagnostics`. See `tests/dialect_passes/README.md`.
//!
//! Each case under `tests/dialect_verifier/<dialect>/` is a module read and
//! verified alone, in the shape of upstream's `kgen-verify-errors.mlir`: one
//! with a `<case>.error` file is refused with that report, and one without
//! verifies. See `tests/dialect_verifier/README.md`.

use libtest_mimic::{Arguments, Failed, Trial};
use mojito::dialect;
use mojito::dialect::kgen::call::verify_symbol_uses;
use mojito::dialect::pliron::builtin::ops::ModuleOp;
use mojito::dialect::pliron::context::Context;
use mojito::dialect::pliron::op::Op;
use mojito::dialect::pliron::operation::verify_operation;
use mojito::dialect::pliron::pass::AnalysisManager;
use mojito::dialect::pliron::printable::Printable;
use mojito::dialect::print::{named_text, parse_module};
use mojito::dialect::transforms::{self, RegisteredPass};
use std::path::{Path, PathBuf};

fn main() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let verified = cases(&tests.join("dialect_verifier"));
    let cases = cases(&tests.join("dialect_passes"));
    let passes: Vec<String> = cases.iter().map(|(pass, _)| pass.clone()).collect();
    let mut trials = vec![Trial::test("dialect_pass::guard", move || guard(&passes))];
    for (pass, path) in cases {
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        trials.push(Trial::test(
            format!("dialect_pass::{pass}::{stem}"),
            move || {
                let registered = transforms::pass_named(&pass)
                    .ok_or_else(|| format!("directory `{pass}` names no registered pass"))?;
                run_case(Some(registered), &path)
            },
        ));
    }
    for (dialect, path) in verified {
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        trials.push(Trial::test(
            format!("dialect_verifier::{dialect}::{stem}"),
            move || run_case(None, &path),
        ));
    }
    libtest_mimic::run(&Arguments::from_args(), trials).exit();
}

/// Every `<directory>/<case>.mlir` under `root`, sorted.
fn cases(root: &Path) -> Vec<(String, PathBuf)> {
    let mut cases = Vec::new();
    for directory in std::fs::read_dir(root).expect("read a case root") {
        let directory = directory.expect("read a case root entry").path();
        if !directory.is_dir() {
            continue;
        }
        let name = directory
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        for file in std::fs::read_dir(&directory).expect("read a case directory") {
            let file = file.expect("read a case directory entry").path();
            if file
                .extension()
                .is_some_and(|extension| extension == "mlir")
            {
                cases.push((name.clone(), file));
            }
        }
    }
    cases.sort();
    cases
}

/// Each directory names a registered pass, and each registered pass has a
/// case.
fn guard(passes: &[String]) -> Result<(), Failed> {
    if passes.is_empty() {
        return Err(Failed::from("no pass cases under tests/dialect_passes"));
    }
    if let Some(pass) = passes
        .iter()
        .find(|pass| transforms::pass_named(pass).is_none())
    {
        return Err(Failed::from(format!(
            "directory `{pass}` names no pass over the dialects"
        )));
    }
    match transforms::pass_names().find(|name| !passes.iter().any(|pass| pass == name)) {
        Some(name) => Err(Failed::from(format!("the pass `{name}` has no case"))),
        None => Ok(()),
    }
}

/// Read the case at `path`, check that it is canonical, run `pass` over it,
/// and compare the module it leaves with the case's `.expected`, or the
/// failure with its `.error`. Without a pass, the module only verifies.
fn run_case(pass: Option<&RegisteredPass>, path: &Path) -> Result<(), Failed> {
    let input = std::fs::read_to_string(path).map_err(|error| format!("read case: {error}"))?;
    let error_file = path.with_extension("error");
    if error_file.exists() {
        let error = run(pass, &input)
            .err()
            .ok_or("the case has an `.error` file but nothing refuses it")?;
        expect_test::expect_file![error_file].assert_eq(&format!("{error}\n"));
        return Ok(());
    }
    let ctx = &mut context()?;
    let module = parse_module(ctx, &input).map_err(|error| error.disp(ctx).to_string())?;
    let canonical = named_text(ctx, module).map_err(|error| error.disp(ctx).to_string())?;
    if canonical != input {
        return Err(Failed::from(
            "input is not canonical: pass it through `mojito opt` first",
        ));
    }
    let printed = run(pass, &input)?;
    if pass.is_none() {
        return Ok(());
    }
    expect_test::expect_file![path.with_extension("expected")].assert_eq(&printed);
    Ok(())
}

/// The module `input` spells, verified, run through `pass` if there is one,
/// verified again, and printed; a failure as its report.
fn run(pass: Option<&RegisteredPass>, input: &str) -> Result<String, String> {
    let ctx = &mut context()?;
    let module = parse_module(ctx, input).map_err(|error| error.disp(ctx).to_string())?;
    verify(ctx, module)?;
    if let Some(pass) = pass {
        (pass.build)(&[])
            .run(module.get_operation(), ctx, &mut AnalysisManager::default())
            .map_err(|error| error.disp(ctx).to_string())?;
        verify(ctx, module)?;
    }
    named_text(ctx, module).map_err(|error| error.disp(ctx).to_string())
}

fn context() -> Result<Context, String> {
    let mut ctx = Context::new();
    dialect::register(&mut ctx).map_err(|error| error.disp(&ctx).to_string())?;
    Ok(ctx)
}

fn verify(ctx: &Context, module: ModuleOp) -> Result<(), String> {
    verify_operation(module.get_operation(), ctx)
        .and_then(|()| verify_symbol_uses(ctx, module, &|_| None))
        .map_err(|error| error.disp(ctx).to_string())
}
