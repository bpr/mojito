//! Execute verified textual MIR artifacts end-to-end: loading-gate
//! composition, observable output, and equivalence with the direct VM run.

use mojito::{ArtifactRunError, BackendKind, Compiler, run_artifact};
use std::path::Path;

const MINIMAL: &[u8] = include_bytes!("snapshots/mir/minimal.mir");
const CONTROL_FLOW: &[u8] = include_bytes!("snapshots/mir/control_flow.mir");
const METADATA: &[u8] = include_bytes!("snapshots/mir/metadata.mir");
const EXEC_PRINT: &[u8] = include_bytes!("snapshots/mir/exec_print.mir");

/// The canonical inspection snapshots define neither `__toplevel__` nor
/// `main`; executing them is a successful no-op.
#[test]
fn canonical_snapshots_execute_to_empty_output() {
    for (name, source) in [
        ("minimal.mir", MINIMAL),
        ("control_flow.mir", CONTROL_FLOW),
        ("metadata.mir", METADATA),
    ] {
        let execution = run_artifact(source, name, BackendKind::Vm).expect("execute artifact");
        assert_eq!(execution.output, "", "{name}");
        assert!(execution.bindings.is_empty(), "{name}");
    }
}

/// A frozen executable artifact runs without any Mojo source or recompile.
/// It holds no library `print`: it writes its bytes to stdout through the
/// libc `write` the VM answers.
#[test]
fn frozen_artifact_prints_through_the_vm() {
    let execution =
        run_artifact(EXEC_PRINT, "exec_print.mir", BackendKind::Vm).expect("execute artifact");
    assert_eq!(execution.output, "42\n");
}

/// Disassembling a compiled fixture and executing the artifact must observe
/// exactly what the direct VM run observes.
#[test]
fn artifact_execution_matches_direct_execution() {
    for fixture in [
        "add.mojo",
        "defines_main.mojo",
        "exceptions.mojo",
        "copyinit_moveinit.mojo",
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/ok")
            .join(fixture);
        let compiler = Compiler::default();
        let compiled = compiler.compile_path(&path).expect("compile fixture");
        let direct = compiler.execute(&compiled).expect("direct execution");
        let text = compiled.emit_mir().expect("emit compiled MIR");
        let via_artifact =
            run_artifact(text.as_bytes(), fixture, BackendKind::Vm).expect("execute artifact");
        assert_eq!(via_artifact.output, direct.output, "{fixture}");
        let display = |bindings: &[(String, mojito::runtime::Value)]| {
            bindings
                .iter()
                .map(|(name, value)| format!("{name} = {value}"))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            display(&via_artifact.bindings),
            display(&direct.bindings),
            "{fixture}"
        );
    }
}

#[test]
fn corrupted_artifacts_fail_the_loading_gate() {
    let mut corrupted = MINIMAL.to_vec();
    let position = corrupted
        .windows(4)
        .position(|window| window == b"%r0,")
        .expect("register spelling present");
    corrupted[position..position + 3].copy_from_slice(b"%r9");
    match run_artifact(&corrupted, "corrupted.mir", BackendKind::Vm) {
        Err(ArtifactRunError::Load(report)) => {
            assert!(!report.diagnostics.is_empty());
            assert!(
                report
                    .diagnostics
                    .iter()
                    .all(|diagnostic| diagnostic.span != (0, 0))
            );
        }
        other => panic!("expected a loading-gate failure, got {other:?}"),
    }
}

#[test]
fn non_vm_backends_refuse_artifact_execution() {
    match run_artifact(MINIMAL, "minimal.mir", BackendKind::Llvm) {
        Err(ArtifactRunError::Backend(message)) => {
            assert!(message.contains("not implemented"));
        }
        other => panic!("expected a backend refusal, got {other:?}"),
    }
}

/// The byte engine runs a call, a loop's region transfers, and `binary`,
/// `unary`, and `pop` over lanes as the VM does: the artifact sums the
/// squares below 100 in a callee and divides by the sum less 328350, so
/// the division traps only when the sum is right.
#[test]
fn byte_engine_runs_scalar_ops_as_the_vm_does() {
    const SCALAR_OPS: &[u8] = include_bytes!("snapshots/mir/vm_bytes_scalar_ops.mir");
    for backend in [BackendKind::Vm, BackendKind::VmBytes] {
        match run_artifact(SCALAR_OPS, "vm_bytes_scalar_ops.mir", backend) {
            Err(ArtifactRunError::Runtime(error)) => assert_eq!(
                error.to_string(),
                "Type error: integer division or modulo by zero",
                "{backend:?}"
            ),
            other => panic!("{backend:?}: expected the division trap, got {other:?}"),
        }
    }
    let off_by_one = String::from_utf8_lossy(SCALAR_OPS).replace("int(328350)", "int(328351)");
    for backend in [BackendKind::Vm, BackendKind::VmBytes] {
        run_artifact(off_by_one.as_bytes(), "off_by_one.mir", backend)
            .unwrap_or_else(|error| panic!("{backend:?}: {error:?}"));
    }
}

/// An op the byte engine does not run yet is an explicit refusal naming
/// it, never a guess: `print` reaches ops of later slices.
#[test]
fn byte_engine_refuses_an_op_it_does_not_run_yet() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/ok/add.mojo");
    let compiler = Compiler::new(mojito::LinkOptions::default(), BackendKind::VmBytes);
    let compiled = compiler.compile_path(&path).expect("compile fixture");
    match compiler.execute(&compiled) {
        Err(mojito::CompilerError::Runtime(mojito::runtime::RuntimeError::Unsupported(what))) => {
            assert!(what.starts_with("vm-bytes: "), "{what}");
        }
        other => panic!("expected a vm-bytes refusal, got {other:?}"),
    }
}
