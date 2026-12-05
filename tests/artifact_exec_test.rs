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

/// Variables, a `mut` argument's address, references, the heap, and an
/// initializer's `out self` run alike on both engines: `bump` writes
/// through its caller's slot, the sum is stored through an offset heap
/// pointer and read back, `Pair.__init__` stores its fields into its
/// caller's result, and the division traps only when the sum reads 8 and
/// the field `b` reads 40. Read after `mjrt_free`, the element is a use
/// after deallocation on both.
#[test]
fn byte_engine_runs_memory_ops_as_the_vm_does() {
    const MEMORY_OPS: &[u8] = include_bytes!("snapshots/mir/vm_bytes_memory_ops.mir");
    let text = String::from_utf8_lossy(MEMORY_OPS);
    let off_by_one = text.replace("dest: %r13, value: int(8)", "dest: %r13, value: int(9)");
    let read = "              ref.read { dest: %r11, reference: %r10 },\n";
    let free = "              external_call { dest: %r12, symbol: mjrt_free, args: [%r7] },\n";
    let after_free = text.replace(&format!("{read}{free}"), &format!("{free}{read}"));
    assert_ne!(after_free, text);
    for backend in [BackendKind::Vm, BackendKind::VmBytes] {
        let trap = |source: &str, name: &str| match run_artifact(source.as_bytes(), name, backend) {
            Err(ArtifactRunError::Runtime(error)) => error.to_string(),
            other => panic!("{backend:?}: expected a trap, got {other:?}"),
        };
        assert_eq!(
            trap(&text, "vm_bytes_memory_ops.mir"),
            "Type error: integer division or modulo by zero",
            "{backend:?}"
        );
        run_artifact(off_by_one.as_bytes(), "off_by_one.mir", backend)
            .unwrap_or_else(|error| panic!("{backend:?}: {error:?}"));
        let freed = trap(&after_free, "after_free.mir");
        assert!(
            freed.contains("use after Pointer deallocation"),
            "{backend:?}: {freed}"
        );
    }
}

/// Aggregates run alike on both engines: a struct built of fields and read
/// by value and through a reference, a tuple element, an array built,
/// copied, replaced, repeated, and indexed, and `Variant`s made, tested,
/// read, copied through `__copyinit__`, made through `__moveinit__`, and
/// taken. The division traps only when the parts sum to 310, and reading
/// alternative 0 of a `Variant` holding a `Pair` is a tag mismatch, on
/// both engines. An array element built of `#interp.uninitmem` keeps no
/// value through the call and the copy, so the byte engine's typed read of
/// it traps; the VM's `Value::Uninit` reads as a value.
#[test]
fn byte_engine_runs_aggregate_ops_as_the_vm_does() {
    const AGGREGATE_OPS: &[u8] = include_bytes!("snapshots/mir/vm_bytes_aggregate_ops.mir");
    let text = String::from_utf8_lossy(AGGREGATE_OPS);
    let mutated = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        text.replace(from, to)
    };
    let off_by_one = mutated("value: int(310) }", "value: int(311) }");
    let unset = mutated(
        "array.get { dest: %r15, array: %r13, index: int(2) }",
        "array.get { dest: %r15, array: %r13, index: int(0) }",
    );
    let mismatch = mutated(
        "variant.get { dest: %r31, variant: %r29, index: 0 }",
        "variant.get { dest: %r31, variant: %r18, index: 0 }",
    );
    for backend in [BackendKind::Vm, BackendKind::VmBytes] {
        let trap = |source: &str, name: &str| match run_artifact(source.as_bytes(), name, backend) {
            Err(ArtifactRunError::Runtime(error)) => error.to_string(),
            other => panic!("{backend:?}: expected a trap, got {other:?}"),
        };
        assert_eq!(
            trap(&text, "vm_bytes_aggregate_ops.mir"),
            "Type error: integer division or modulo by zero",
            "{backend:?}"
        );
        run_artifact(off_by_one.as_bytes(), "off_by_one.mir", backend)
            .unwrap_or_else(|error| panic!("{backend:?}: {error:?}"));
        if backend == BackendKind::VmBytes {
            assert_eq!(
                trap(&unset, "unset.mir"),
                "Type error: vm: read of uninitialized memory",
            );
        }
        assert!(
            trap(&mismatch, "mismatch.mir").starts_with("Type error: Variant holds 'Pair', not "),
            "{backend:?}"
        );
    }
}

/// SIMD and the remaining scalar ops run alike on both engines: vectors
/// made, cast both ways, compared into a `bool` mask, selected, shuffled
/// across two sources, and read and written by lane; a `bool` vector
/// bitcast to a `UInt8` and back, and reduced; the `llvm.vector.reduce.smax`,
/// `ctpop`, `ctlz`, and `vector.deinterleave2` intrinsics; `builtin.cast`
/// through `index`; and `is_run_in_comptime_interpreter`. The division
/// traps only when the lanes sum to 237, and a lane index past the vector
/// traps alike on both.
#[test]
fn byte_engine_runs_simd_ops_as_the_vm_does() {
    const SIMD_OPS: &[u8] = include_bytes!("snapshots/mir/vm_bytes_simd_ops.mir");
    let text = String::from_utf8_lossy(SIMD_OPS);
    let mutated = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        text.replace(from, to)
    };
    let off_by_one = mutated("value: int(237) }", "value: int(238) }");
    let past = mutated("%r3, value: int(1) }", "%r3, value: int(9) }");
    for backend in [BackendKind::Vm, BackendKind::VmBytes] {
        let trap = |source: &str, name: &str| match run_artifact(source.as_bytes(), name, backend) {
            Err(ArtifactRunError::Runtime(error)) => error.to_string(),
            other => panic!("{backend:?}: expected a trap, got {other:?}"),
        };
        assert_eq!(
            trap(&text, "vm_bytes_simd_ops.mir"),
            "Type error: integer division or modulo by zero",
            "{backend:?}"
        );
        run_artifact(off_by_one.as_bytes(), "off_by_one.mir", backend)
            .unwrap_or_else(|error| panic!("{backend:?}: {error:?}"));
        assert_eq!(
            trap(&past, "past.mir"),
            "Type error: SIMD lane index 9 out of range 0..4",
            "{backend:?}"
        );
    }
}

/// Constants, strings, function values, and external calls run alike on
/// both engines: `print`'s `RawFileDescriptor` constant and its `write`
/// to the captured standard output, string literals' interned text, a
/// thin function value and a closure called through `call.indirect`, an
/// enum's case names through `param_list.address`, and the libc
/// environment calls.
#[test]
fn byte_engine_runs_constants_and_function_values_as_the_vm_does() {
    for fixture in [
        "assets/ok/add.mojo",
        "assets/ok/closures.mojo",
        "assets/ok/bracket_function_application.mojo",
        "assets/ok/env_roundtrip.mojo",
        "assets/extensions/ok/enum_like_callable_binder_cases.mojo",
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture);
        let compiled = Compiler::new(mojito::LinkOptions::default(), BackendKind::Vm)
            .compile_path(&path)
            .expect("compile fixture");
        let [vm, bytes] = [BackendKind::Vm, BackendKind::VmBytes].map(|backend| {
            Compiler::new(mojito::LinkOptions::default(), backend)
                .execute(&compiled)
                .unwrap_or_else(|error| panic!("{fixture} on {backend:?}: {error:?}"))
        });
        assert!(!vm.output.is_empty(), "{fixture}");
        assert_eq!(vm.output, bytes.output, "{fixture}");
        assert_eq!(vm.stderr, bytes.stderr, "{fixture}");
    }
}

/// Raising runs alike on both engines: `fail` raises a `Code` out of a
/// call's raise edge into the `try` around it, whose handler reads the
/// error's field, so the division traps only when the caught code reads
/// 5; past it, `stop` raises a field-less `Stop` out of `main`, reported
/// as `Stop()`. On the byte engine, a branch on a `Bool` holding no value
/// traps, as a branch on poison is undefined natively.
#[test]
fn byte_engine_runs_raises_as_the_vm_does() {
    const RAISE_OPS: &[u8] = include_bytes!("snapshots/mir/vm_bytes_raise_ops.mir");
    let text = String::from_utf8_lossy(RAISE_OPS);
    let mutated = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        text.replace(from, to)
    };
    let off_by_one = mutated("value: int(50) }", "value: int(51) }");
    let undefined = mutated(
        "var.declare { var: $v0 },\n",
        "var.declare { var: $v0 },\n              if { results: [], condition: %r17, then: \
         [bb0 { instructions: [], terminator: error_return {} }], elifs: [], \
         else_arguments: [], else: [bb0 { instructions: [], terminator: yield { values: [] } }] },\n",
    );
    for backend in [BackendKind::Vm, BackendKind::VmBytes] {
        let trap = |source: &str, name: &str| match run_artifact(source.as_bytes(), name, backend) {
            Err(ArtifactRunError::Runtime(error)) => error.to_string(),
            other => panic!("{backend:?}: expected a trap, got {other:?}"),
        };
        assert_eq!(
            trap(&text, "vm_bytes_raise_ops.mir"),
            "Type error: integer division or modulo by zero",
            "{backend:?}"
        );
        assert_eq!(
            trap(&off_by_one, "off_by_one.mir"),
            "unhandled error: Stop()",
            "{backend:?}"
        );
        if backend == BackendKind::VmBytes {
            assert_eq!(
                trap(&undefined, "undefined.mir"),
                "Type error: vm: read of uninitialized memory",
            );
        }
    }
}

/// An `Error` raised out of `main` reports its message on both engines,
/// read from the `String` it holds; an uncaught error the engine cannot
/// read a message from (a struct with fields, which no fixture leaves
/// uncaught) is an explicit refusal, never a guess.
#[test]
fn byte_engine_reports_an_uncaught_raise_as_the_vm_does() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets/runtime_error/pliron_raise_error_value.mojo");
    for backend in [BackendKind::Vm, BackendKind::VmBytes] {
        let compiler = Compiler::new(mojito::LinkOptions::default(), backend);
        let compiled = compiler.compile_path(&path).expect("compile fixture");
        match compiler.execute(&compiled) {
            Err(mojito::CompilerError::Runtime(error)) => {
                assert_eq!(error.to_string(), "unhandled error: boom from a var");
            }
            other => panic!("{backend:?}: expected the unhandled error, got {other:?}"),
        }
    }
    let source = "@fieldwise_init\n\
                  struct Code(ImplicitlyCopyable, Movable):\n    var value: Int\n\n\
                  def main() raises Code:\n    raise Code(7)\n";
    let compiler = Compiler::new(mojito::LinkOptions::default(), BackendKind::VmBytes);
    let compiled = compiler
        .compile_source(source, Path::new("code.mojo"))
        .expect("compile source");
    match compiler.execute(&compiled) {
        Err(mojito::CompilerError::Runtime(mojito::runtime::RuntimeError::Unsupported(what))) => {
            assert_eq!(
                what,
                "vm-bytes: an unhandled error, an error of type `Code` with fields"
            );
        }
        other => panic!("expected a vm-bytes refusal, got {other:?}"),
    }
}

/// Compile-time evaluation follows the backend: under
/// `BackendKind::VmBytes` the elaborator runs each application on the byte
/// engine, thawing its arguments into compile-time memory and freezing its
/// result from typed bytes, and a run of the program prints what the VM's
/// does. An evaluation that never ends exhausts the elaborator's fuel on
/// both engines alike.
#[test]
fn byte_engine_runs_compile_time_evaluation_as_the_vm_does() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/ok/is_run_in_comptime_interpreter.mojo");
    let source = "def scaled[n: Int]():\n\
                  \x20   comptime for i in range(n):\n\
                  \x20       comptime for x in [i * n]:\n\
                  \x20           print(x)\n\n\
                  def main():\n    scaled[3]()\n";
    let spin = "def spin() -> Int:\n    var i = 0\n    while i >= 0:\n        i += 1\n    return i\n\n\
                def main():\n    comptime n = spin()\n    print(n)\n";
    let [vm, bytes] = [BackendKind::Vm, BackendKind::VmBytes].map(|backend| {
        let compiler = Compiler::new(mojito::LinkOptions::default(), backend);
        let compiled = compiler.compile_path(&path).expect("compile fixture");
        let fixture = compiler.execute(&compiled).expect("run fixture").output;
        let compiled = compiler
            .compile_source(source, Path::new("scaled.mojo"))
            .expect("compile source");
        let scaled = compiler.execute(&compiled).expect("run source").output;
        let spun = compiler
            .compile_source(spin, Path::new("spin.mojo"))
            .and_then(|compiled| compiler.execute(&compiled).map(|run| run.output));
        let error = spun.expect_err("the evaluation never ends").to_string();
        assert!(
            error.contains("exceeded the VM CTFE fuel quota"),
            "{backend:?}: {error}"
        );
        (fixture, scaled)
    });
    assert_eq!(vm, bytes);
    assert_eq!(bytes.1, "0\n3\n6\n");
}
