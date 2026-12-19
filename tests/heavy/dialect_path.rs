//! The parity manifest through the lowering through the dialects
//! (`docs/notes/dialect-lowering.md`, the differential path).
//!
//! Every fixture with an `exe-differential` or `error-differential` row in
//! `conformance/pliron-parity.tsv` compiles under
//! [`NativeLowering::Dialects`]. A program the pipeline lowers runs as an
//! `O0` executable, which must run as its row pins the MIR path's: the VM's
//! stdout and stderr and exit 0, or the VM's trap category and stderr. A
//! program the pipeline refuses, or one that does not elaborate, must be
//! refused for a cause [`REFUSALS`] names. The program is the elaborator's
//! `kgen.func` ops (`CompiledProgram::elaborate_generators`), as the CLI
//! compiles it. A program that runs other than
//! its row pins must be one [`DIVERGENCES`] names. Step 3's exit criteria 1
//! and 2 are met when both lists are empty and [`DIALECT_RUNS`] counts
//! every row.

use std::path::Path;

use mojito::Compiler;
use mojito::backend::pliron::{
    self as native, CompileOptions, DebugInfo, NativeLowering, OptLevel, StagedProgram,
};

use crate::support::{fixture_stdin, host_target, parallel_map, run_executable};
use crate::{vm_run, vm_trap};

/// The fixtures whose run through the dialects matches their parity row.
/// A fixture that starts to lower bumps it.
const DIALECT_RUNS: usize = 2_172;

/// Each cause the pipeline refuses a parity fixture for, as a text its
/// refusal holds, with the open roadmap entry that owns it. A cause no
/// fixture is refused for any more fails the sweep until its row is
/// deleted.
const REFUSALS: &[(&str, &str)] = &[
    // The fixtures that do not elaborate, which no native path lowers.
    ("passes no result slot", "R3180"),
    ("_DictEntryIter", "R3204"),
    ("Span$mono$Vtrue", "R3205"),
    // A call bound from a call through a `def` value passes the value's
    // references where the callee's lowered signature takes otherwise.
    (
        "whose type converts to other than the one the call passes",
        "R3330",
    ),
];

/// Each fixture that lowers but runs other than its parity row pins, with
/// the open roadmap entry that owns the difference. A fixture that runs as
/// its row pins fails the sweep until its row is deleted.
const DIVERGENCES: &[(&str, &str)] = &[
    // Neither native path checks a dereference no `pop.offset` computes.
    (
        "assets/runtime_error/allocation_use_after_dealloc.mojo",
        "R2896",
    ),
];

#[test]
fn the_parity_manifest_runs_through_the_dialects() {
    let outcomes = parallel_map(parity_rows(), |(rel, status)| {
        let outcome = run_through_dialects(&rel, &status);
        (rel, outcome)
    });
    let focused = std::env::var_os("MOJITO_PARITY_ONLY").is_some();
    let mut problems = Vec::new();
    let mut causes = vec![false; REFUSALS.len()];
    let mut runs = 0;
    for (rel, outcome) in &outcomes {
        let diverges = DIVERGENCES.iter().find(|(fixture, _)| fixture == rel);
        match outcome {
            Outcome::Ran => {
                runs += 1;
                if let Some((_, owner)) = diverges {
                    problems.push(format!(
                        "{rel} runs as its row pins ({owner}); delete its `DIVERGENCES` row"
                    ));
                }
            }
            Outcome::Diverged(_) if diverges.is_some() => {}
            Outcome::Diverged(detail) => {
                problems.push(format!(
                    "{rel}: the run through the dialects diverges: {detail}"
                ));
            }
            Outcome::Refused(refusal) => {
                match REFUSALS
                    .iter()
                    .position(|(cause, _)| refusal.contains(cause))
                {
                    Some(index) => causes[index] = true,
                    None => problems.push(format!("{rel}: refused for no listed cause: {refusal}")),
                }
            }
        }
    }
    if !focused {
        for ((cause, owner), seen) in REFUSALS.iter().zip(&causes) {
            if !*seen {
                problems.push(format!(
                    "no fixture is refused for `{cause}` ({owner}) any more; delete its `REFUSALS` row"
                ));
            }
        }
        if runs != DIALECT_RUNS {
            problems.push(format!(
                "{runs} of {} parity fixtures run through the dialects, where `DIALECT_RUNS` is {DIALECT_RUNS}",
                outcomes.len()
            ));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// How one fixture's compile and run through the dialects went.
enum Outcome {
    /// It ran as its parity row pins.
    Ran,
    /// It lowered, but did not run as its row pins.
    Diverged(String),
    /// The pipeline refused it, or it did not elaborate, with this
    /// diagnostic.
    Refused(String),
}

/// Each fixture whose parity row is an `exe-differential` or an
/// `error-differential`, with that status, narrowed by
/// `MOJITO_PARITY_ONLY` as the other sweeps narrow theirs.
fn parity_rows() -> Vec<(String, String)> {
    let manifest = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/pliron-parity.tsv"),
    )
    .expect("the parity manifest reads");
    let only = std::env::var("MOJITO_PARITY_ONLY").ok();
    manifest
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let rel = fields.next()?;
            let status = fields.nth(1)?;
            matches!(status, "exe-differential" | "error-differential")
                .then(|| (rel.to_string(), status.to_string()))
        })
        .filter(|(rel, _)| {
            only.as_deref().is_none_or(|only| {
                only.split(',')
                    .filter(|part| !part.is_empty())
                    .any(|part| rel.contains(part))
            })
        })
        .collect()
}

/// Compile the fixture `rel` through the dialects and, if the pipeline
/// lowers it, run it against the run its parity row's `status` pins.
fn run_through_dialects(rel: &str, status: &str) -> Outcome {
    let source = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel))
        .unwrap_or_else(|error| panic!("{rel}: reads: {error}"));
    let compiler = Compiler::default().with_target(host_target());
    let compiled = match compiler.compile_source(&source, Path::new(rel)) {
        Ok(compiled) => compiled,
        Err(error) => return Outcome::Refused(format!("does not compile: {error}")),
    };
    let mut context = mojito::dialect::pliron::context::Context::new();
    mojito::dialect::register(&mut context).expect("the dialects register");
    let elaborated = match compiled.elaborate_generators(&mut context) {
        Ok(elaborated) => elaborated,
        Err(error) => return Outcome::Refused(format!("does not elaborate: {error}")),
    };
    let entries = ["main", "__toplevel__"]
        .into_iter()
        .filter(|entry| elaborated.entries.contains_key(*entry))
        .map(ToString::to_string)
        .collect();
    let options = CompileOptions {
        entries,
        sources: vec![(rel.to_string(), source)],
        target: host_target(),
        trace_lifecycle: false,
        lowering: NativeLowering::Dialects,
    };
    let staged = StagedProgram {
        context,
        module: elaborated.module,
        entries: elaborated.entries,
        pipeline: compiled.concrete_pipeline(),
        exports: compiled.exports(),
        locate: &|span| compiled.source_point(span),
    };
    let mut module = match native::compile_staged(staged, &options) {
        Ok(module) => module,
        Err(error) => return Outcome::Refused(error.display_with_sources(&options.sources)),
    };
    let dir = tempfile::tempdir().expect("tempdir");
    let exe = dir.path().join("dialects-O0");
    if let Err(error) = module.write_executable(&exe, OptLevel::O0, DebugInfo::Lines) {
        return Outcome::Diverged(format!("emission: {error}"));
    }
    let run = run_executable(&exe, fixture_stdin(rel), &[]);
    let (code, stdout, stderr) = if status == "exe-differential" {
        let (stdout, stderr) = vm_run(rel, &compiler, &compiled);
        (0, Some(stdout), stderr)
    } else {
        let (category, stderr) = vm_trap(rel, &compiler, &compiled);
        (i32::from(category.exit_code()), None, stderr)
    };
    let ran_stdout = String::from_utf8_lossy(&run.stdout);
    let ran_stderr = String::from_utf8_lossy(&run.stderr);
    if run.status.code() != Some(code) {
        return Outcome::Diverged(format!(
            "exit {:?}, where the row pins {code}\nstderr:\n{ran_stderr}",
            run.status
        ));
    }
    if stdout.is_some_and(|stdout| stdout != ran_stdout) {
        return Outcome::Diverged(format!("stdout diverges from the VM:\n{ran_stdout}"));
    }
    if stderr != ran_stderr {
        return Outcome::Diverged(format!("stderr diverges from the VM:\n{ran_stderr}"));
    }
    Outcome::Ran
}
