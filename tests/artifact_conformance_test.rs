//! Backend-independent artifact contracts for every shared runnable
//! conformance case.

use libtest_mimic::{Arguments, Failed, Trial};
use mojito::dialect::pliron::context::Context;
use mojito::dialect::pliron::printable::Printable;
use mojito::dialect::print::{named_text, parse_module};
use mojito::{BackendKind, Compiler, run_artifact};
use std::path::{Path, PathBuf};

fn main() {
    let mut trials = Vec::new();
    let cases = run_cases();
    let count = cases.len();
    for (name, path) in cases {
        trials.push(Trial::test(format!("artifact::{name}"), move || {
            artifact_contract(&path)
        }));
    }
    trials.push(Trial::test("artifact::guard_case_count", move || {
        if count < 100 {
            return Err(fail(format!(
                "runnable conformance artifact set unexpectedly small: {count}"
            )));
        }
        Ok(())
    }));
    libtest_mimic::run(&Arguments::from_args(), trials).exit();
}

fn run_cases() -> Vec<(String, PathBuf)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(root.join("conformance/cases.tsv"))
        .expect("read conformance cases");
    manifest
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with("id\t"))
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let name = fields.next()?;
            let mode = fields.next()?;
            let fixture = fields.next()?;
            (mode == "run" && !reads_stdin(fixture)).then(|| (name.to_string(), root.join(fixture)))
        })
        .collect()
}

/// `input()` fixtures read the test process's stdin, which `cargo test`
/// leaves on the terminal, so they wait for typing; the Pliron parity
/// harness runs them instead, piping fixed bytes to both backends.
fn reads_stdin(fixture: &str) -> bool {
    Path::new(fixture)
        .file_name()
        .is_some_and(|name| name == "input.mojo" || name == "pliron_input_echo.mojo")
}

fn artifact_contract(path: &Path) -> Result<(), Failed> {
    let compiler = Compiler::default();
    let compiled = compiler
        .compile_path(path)
        .map_err(|error| fail(format!("compile: {error}")))?;
    let direct = compiler
        .execute(&compiled)
        .map_err(|error| fail(format!("direct execution: {error}")))?;
    let text = compiled
        .emit_mir()
        .map_err(|error| fail(format!("emit the artifact: {error}")))?;
    let mut ctx = Context::new();
    mojito::dialect::register(&mut ctx).map_err(|error| fail(error.disp(&ctx).to_string()))?;
    let module = parse_module(&mut ctx, &text)
        .map_err(|error| fail(format!("parse the emitted artifact: {}", error.disp(&ctx))))?;
    let reprinted =
        named_text(&ctx, module).map_err(|error| fail(format!("reprint: {}", error.disp(&ctx))))?;
    if text != reprinted {
        return Err(fail("the emitted artifact is not byte-stable".to_string()));
    }
    let artifact = run_artifact(text.as_bytes(), path.display().to_string(), BackendKind::Vm)
        .map_err(|error| fail(format!("artifact execution: {error}")))?;
    if direct.output != artifact.output {
        return Err(fail(format!(
            "output mismatch: direct {:?}, artifact {:?}",
            direct.output, artifact.output
        )));
    }
    let display = |bindings: &[(String, mojito::CtValue)]| {
        bindings
            .iter()
            .map(|(name, value)| format!("{name} = {value}"))
            .collect::<Vec<_>>()
    };
    if display(&direct.bindings) != display(&artifact.bindings) {
        return Err(fail("final bindings differ".to_string()));
    }
    Ok(())
}

fn fail(message: String) -> Failed {
    Failed::from(message)
}
