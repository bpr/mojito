//! Execute verified artifacts end-to-end: the reader's gate, observable
//! output, and equivalence with the direct VM run. The frozen artifacts
//! under `tests/snapshots/artifacts` are hand-made programs that hold an op
//! each, which a compile's artifact need not.

use mojito::dialect;
use mojito::dialect::pliron::context::Context;
use mojito::dialect::print::{canonical_text, parse_module};
use mojito::{ArtifactRunError, BackendKind, Compiler, run_artifact};
use std::path::Path;

const MINIMAL: &[u8] = include_bytes!("snapshots/artifacts/minimal.mlir");
const CONTROL_FLOW: &[u8] = include_bytes!("snapshots/artifacts/control_flow.mlir");
const METADATA: &[u8] = include_bytes!("snapshots/artifacts/metadata.mlir");
const SIMD_DECLARATION: &[u8] = include_bytes!("snapshots/artifacts/simd_declaration.mlir");
const EXEC_PRINT: &[u8] = include_bytes!("snapshots/artifacts/exec_print.mlir");

/// The canonical inspection snapshots define neither `__toplevel__` nor
/// `main`; executing them is a successful no-op.
#[test]
fn canonical_snapshots_execute_to_empty_output() {
    for (name, source) in [
        ("minimal.mlir", MINIMAL),
        ("control_flow.mlir", CONTROL_FLOW),
        ("metadata.mlir", METADATA),
        ("simd_declaration.mlir", SIMD_DECLARATION),
    ] {
        let execution = run_artifact(source, name, BackendKind::Vm).expect("execute artifact");
        assert_eq!(execution.output, "", "{name}");
        assert!(execution.bindings.is_empty(), "{name}");
    }
}

/// A frozen executable artifact runs without any Mojo source or recompile.
/// It holds no library `print` or allocator: it writes its bytes into a
/// runtime `mjrt_alloc` buffer and to stdout through the libc `write` the
/// VM answers.
#[test]
fn frozen_artifact_prints_through_the_vm() {
    let execution =
        run_artifact(EXEC_PRINT, "exec_print.mlir", BackendKind::Vm).expect("execute artifact");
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
        let text = compiled.emit_mir().expect("emit the compiled artifact");
        let via_artifact =
            run_artifact(text.as_bytes(), fixture, BackendKind::Vm).expect("execute artifact");
        assert_eq!(via_artifact.output, direct.output, "{fixture}");
        let display = |bindings: &[(String, mojito::CtValue)]| {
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

/// MIR text, the format before the dialects' module, is refused by name.
#[test]
fn a_mir_text_artifact_is_refused() {
    let source = b"mojito-mir 1.291\nartifact {\n}\n";
    match run_artifact(source, "minimal.mir", BackendKind::Vm) {
        Err(ArtifactRunError::Read(message)) => {
            assert!(message.contains("MIR text (format 1)"), "{message}");
        }
        other => panic!("expected the reader to refuse MIR text, got {other:?}"),
    }
}

/// An artifact the reader refuses: one a value definition is
/// deleted from, and one without its version.
#[test]
fn corrupted_artifacts_fail_to_read() {
    let text = String::from_utf8_lossy(EXEC_PRINT);
    let lines: Vec<&str> = text.lines().collect();
    let definition = lines
        .iter()
        .position(|line| line.trim_start().starts_with("r") && line.contains(" = "))
        .expect("a value definition");
    let version = lines
        .iter()
        .position(|line| line.contains("mojito_artifact_version"))
        .expect("the version attribute");
    for (what, deleted) in [("definition", definition), ("version", version)] {
        let corrupted: String = lines
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != deleted)
            .map(|(_, line)| format!("{line}\n"))
            .collect();
        match run_artifact(corrupted.as_bytes(), "corrupted.mlir", BackendKind::Vm) {
            Err(ArtifactRunError::Read(_)) => {}
            other => panic!("expected the reader to refuse a deleted {what}, got {other:?}"),
        }
    }
}

#[test]
fn non_vm_backends_refuse_artifact_execution() {
    match run_artifact(MINIMAL, "minimal.mlir", BackendKind::Llvm) {
        Err(ArtifactRunError::Backend(message)) => {
            assert!(message.contains("not implemented"));
        }
        other => panic!("expected a backend refusal, got {other:?}"),
    }
}

/// A call, a loop's region transfers, and binary, unary, and `pop`
/// over lanes: the artifact sums the squares below 100 in a callee and
/// divides by the sum less 328350, so the division traps only when the sum
/// is right.
#[test]
fn vm_runs_scalar_ops() {
    const SCALAR_OPS: &[u8] = include_bytes!("snapshots/artifacts/vm_scalar_ops.mlir");
    match run_artifact(SCALAR_OPS, "vm_scalar_ops.mlir", BackendKind::Vm) {
        Err(ArtifactRunError::Runtime(error)) => assert_eq!(
            error.to_string(),
            "Type error: integer division or modulo by zero"
        ),
        other => panic!("expected the division trap, got {other:?}"),
    }
    let off_by_one = String::from_utf8_lossy(SCALAR_OPS).replace("Int(328350)", "Int(328351)");
    run_artifact(off_by_one.as_bytes(), "off_by_one.mlir", BackendKind::Vm)
        .unwrap_or_else(|error| panic!("{error:?}"));
}

/// The trap the artifact `source` ends in.
fn trap(source: &str, name: &str) -> String {
    match run_artifact(source.as_bytes(), name, BackendKind::Vm) {
        Err(ArtifactRunError::Runtime(error)) => error.to_string(),
        other => panic!("{name}: expected a trap, got {other:?}"),
    }
}

/// Variables, a `mut` argument's address, references, the heap, and an
/// initializer's `out self`: `bump` writes through its caller's slot, the
/// sum is stored through an offset heap pointer and read back,
/// `Pair.__init__` stores its fields into its caller's result, and the
/// division traps only when the sum reads 8 and the field `b` reads 40.
/// Read after `mjrt_free`, the element is a use after deallocation.
#[test]
fn vm_runs_memory_ops() {
    const MEMORY_OPS: &[u8] = include_bytes!("snapshots/artifacts/vm_memory_ops.mlir");
    let text = String::from_utf8_lossy(MEMORY_OPS);
    let eight = "r13_v28 = kgen.param_constant () [] [value: \
                 kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(8))>]";
    assert!(text.contains(eight));
    let off_by_one = text.replace(eight, &eight.replace("Int(8)", "Int(9)"));
    let mut lines: Vec<&str> = text.lines().collect();
    let read = lines
        .iter()
        .position(|line| line.contains("r11_v26 = lit.ref_load (r10_v25)"))
        .expect("the element's read");
    assert!(lines[read + 1].contains("mjrt_free"));
    lines.swap(read, read + 1);
    let after_free = lines.join("\n");
    assert_eq!(
        trap(&text, "vm_memory_ops.mlir"),
        "Type error: integer division or modulo by zero"
    );
    run_artifact(off_by_one.as_bytes(), "off_by_one.mlir", BackendKind::Vm)
        .unwrap_or_else(|error| panic!("{error:?}"));
    let freed = trap(&after_free, "after_free.mlir");
    assert!(freed.contains("use after Pointer deallocation"), "{freed}");
}

/// Lowered memory, as `lower-lit` leaves it: a stack allocated struct's
/// fields stored and loaded through `kgen.struct_gep`, and the whole struct
/// loaded; a stack allocated `Variant`'s tag stored through
/// `pop.variant_discr_gep` and its payload through `pop.variant_bitcast`,
/// then read by value. The division traps only when the parts sum to 48,
/// and a tag of 0 is a tag mismatch.
#[test]
fn vm_runs_lowered_memory_ops() {
    const LOWERED_MEMORY_OPS: &[u8] =
        include_bytes!("snapshots/artifacts/vm_lowered_memory_ops.mlir");
    let text = String::from_utf8_lossy(LOWERED_MEMORY_OPS);
    let mutated = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        text.replace(from, to)
    };
    let off_by_one = mutated("Constant(Int(48))", "Constant(Int(47))");
    let mismatch = mutated(
        r#"Constant(Simd<uint32 [Int("1")]>)"#,
        r#"Constant(Simd<uint32 [Int("0")]>)"#,
    );
    assert_eq!(
        trap(&text, "vm_lowered_memory_ops.mlir"),
        "Type error: integer division or modulo by zero"
    );
    run_artifact(off_by_one.as_bytes(), "off_by_one.mlir", BackendKind::Vm)
        .unwrap_or_else(|error| panic!("{error:?}"));
    let mismatched = trap(&mismatch, "mismatch.mlir");
    assert!(
        mismatched.starts_with("Type error: Variant holds "),
        "{mismatched}"
    );
}

/// Aggregates: a struct built of fields and read by value and through a
/// reference, a tuple element, an array built, copied, replaced, repeated,
/// and indexed, and `Variant`s made, tested, read, copied by type through
/// `__copyinit__`, made through `__moveinit__`, and taken. The division
/// traps only when the parts sum to 310, and reading alternative 0 of a
/// `Variant` holding a `Pair` is a tag mismatch. An array element built of
/// `#interp.uninitmem` keeps no value through the call and the copy, so a
/// typed read of it traps.
#[test]
fn vm_runs_aggregate_ops() {
    const AGGREGATE_OPS: &[u8] = include_bytes!("snapshots/artifacts/vm_aggregate_ops.mlir");
    let text = String::from_utf8_lossy(AGGREGATE_OPS);
    let mutated = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        text.replace(from, to)
    };
    let off_by_one = mutated("Constant(Int(310))", "Constant(Int(311))");
    let unset = mutated(
        "pop.array_get (r13_v36) [] [index: kgen.param_expr <mojito.index  | Constant(Int(2))",
        "pop.array_get (r13_v36) [] [index: kgen.param_expr <mojito.index  | Constant(Int(0))",
    );
    let mismatch = mutated(
        "r31_v54 = kgen.variant_get (r29_v52)",
        "r31_v54 = kgen.variant_get (r18_v41)",
    );
    assert_eq!(
        trap(&text, "vm_aggregate_ops.mlir"),
        "Type error: integer division or modulo by zero"
    );
    run_artifact(off_by_one.as_bytes(), "off_by_one.mlir", BackendKind::Vm)
        .unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(
        trap(&unset, "unset.mlir"),
        "Type error: vm: read of uninitialized memory",
    );
    let mismatched = trap(&mismatch, "mismatch.mlir");
    assert!(
        mismatched.starts_with("Type error: Variant holds 'Pair', not "),
        "{mismatched}"
    );
}

/// SIMD and the remaining scalar ops: vectors made, cast both ways,
/// compared into a `bool` mask, selected, shuffled across two sources, and
/// read and written by lane; a `bool` vector bitcast to a `UInt8` and back,
/// and reduced; the `llvm.vector.reduce.smax`, `ctpop`, `ctlz`, and
/// `vector.deinterleave2` intrinsics; the casts through `index`; and
/// `is_run_in_comptime_interpreter`. The division traps only when the
/// lanes sum to 237, and a lane index past the vector traps.
#[test]
fn vm_runs_simd_ops() {
    const SIMD_OPS: &[u8] = include_bytes!("snapshots/artifacts/vm_simd_ops.mlir");
    let text = String::from_utf8_lossy(SIMD_OPS);
    let mutated = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        text.replace(from, to)
    };
    let off_by_one = mutated("Constant(Int(237))", "Constant(Int(238))");
    let lane = "r3_v3 = kgen.param_constant () [] [value: \
                kgen.param_expr <kgen.simd <Known(1), Known(int)> | Constant(Int(1))>]";
    let past = mutated(lane, &lane.replace("Int(1)", "Int(9)"));
    assert_eq!(
        trap(&text, "vm_simd_ops.mlir"),
        "Type error: integer division or modulo by zero"
    );
    run_artifact(off_by_one.as_bytes(), "off_by_one.mlir", BackendKind::Vm)
        .unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(
        trap(&past, "past.mlir"),
        "Type error: SIMD lane index 9 out of range 0..4"
    );
}

/// Constants, strings, function values, and external calls: `print`'s `stdout`
/// constant and its `write` to the captured standard output, string literals'
/// interned text, a thin function value and a closure called through
/// `kgen.call_indirect`, an enum's case names through `pop.global_constant`,
/// and the libc environment calls each run, and an artifact of the program
/// prints what the direct run prints.
#[test]
fn vm_runs_constants_and_function_values() {
    for fixture in [
        "assets/ok/add.mojo",
        "assets/ok/closures.mojo",
        "assets/ok/bracket_function_application.mojo",
        "assets/ok/env_roundtrip.mojo",
        "assets/extensions/ok/enum_like_callable_binder_cases.mojo",
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture);
        let compiler = Compiler::default();
        let compiled = compiler.compile_path(&path).expect("compile fixture");
        let direct = compiler
            .execute(&compiled)
            .unwrap_or_else(|error| panic!("{fixture}: {error:?}"));
        assert!(!direct.output.is_empty(), "{fixture}");
        let text = compiled.emit_mir().expect("emit the compiled artifact");
        let artifact = run_artifact(text.as_bytes(), fixture, BackendKind::Vm)
            .unwrap_or_else(|error| panic!("{fixture}: {error:?}"));
        assert_eq!(artifact.output, direct.output, "{fixture}");
        assert_eq!(artifact.stderr, direct.stderr, "{fixture}");
    }
}

/// Raising: `fail` raises a `Code` out of a call's raise edge into the
/// `try` around it, whose handler reads the error's field, so the division
/// traps only when the caught code reads 5; past it, `stop` raises a
/// field-less `Stop` out of `main`, reported as `Stop()`. A branch on a
/// `Bool` holding no value traps, as a branch on poison is undefined
/// natively.
#[test]
fn vm_runs_raises() {
    const RAISE_OPS: &[u8] = include_bytes!("snapshots/artifacts/vm_raise_ops.mlir");
    let text = String::from_utf8_lossy(RAISE_OPS);
    let mutated = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        text.replace(from, to)
    };
    let off_by_one = mutated("Constant(Int(50))", "Constant(Int(51))");
    let attempt = "        r7_v17 = lit.try () []";
    let branch = "        hlcf.if (r17_v16) [] []: <(lit.struct <\"Bool\" []>) -> ()>\n        \
                  {\n          ^undefined_then():\n            lit.error_return () [] []: <() -> ()>\n        \
                  }\n        {\n          ^undefined_else():\n            hlcf.yield () [] []: <() -> ()>\n        \
                  };\n";
    let undefined = mutated(attempt, &format!("{branch}{attempt}"));
    assert_eq!(
        trap(&text, "vm_raise_ops.mlir"),
        "Type error: integer division or modulo by zero"
    );
    assert_eq!(
        trap(&off_by_one, "off_by_one.mlir"),
        "unhandled error: Stop()"
    );
    assert_eq!(
        trap(&undefined, "undefined.mlir"),
        "Type error: vm: read of uninitialized memory",
    );
}

/// An `Error` raised out of `main` reports its message, read from the
/// `String` it holds; an uncaught error the VM cannot read a message from
/// (a struct with fields, which no fixture leaves uncaught) is an explicit
/// refusal, never a guess.
#[test]
fn vm_reports_an_uncaught_raise() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets/runtime_error/pliron_raise_error_value.mojo");
    let compiler = Compiler::default();
    let compiled = compiler.compile_path(&path).expect("compile fixture");
    match compiler.execute(&compiled) {
        Err(mojito::CompilerError::Runtime(error)) => {
            assert_eq!(error.to_string(), "unhandled error: boom from a var");
        }
        other => panic!("expected the unhandled error, got {other:?}"),
    }
    let source = "@fieldwise_init\n\
                  struct Code(ImplicitlyCopyable, Movable):\n    var value: Int\n\n\
                  def main() raises Code:\n    raise Code(7)\n";
    let compiled = compiler
        .compile_source(source, Path::new("code.mojo"))
        .expect("compile source");
    match compiler.execute(&compiled) {
        Err(mojito::CompilerError::Runtime(mojito::runtime::RuntimeError::Unsupported(what))) => {
            assert_eq!(
                what,
                "vm: an unhandled error, an error of type `Code` with fields"
            );
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// The elaborator runs each compile-time application on the VM, thawing
/// its arguments into compile-time memory and freezing its result from
/// typed bytes. An evaluation that never ends exhausts the elaborator's
/// fuel.
#[test]
fn vm_runs_compile_time_evaluation() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/ok/is_run_in_comptime_interpreter.mojo");
    let source = "def scaled[n: Int]():\n\
                  \x20   comptime for i in range(n):\n\
                  \x20       comptime for x in [i * n]:\n\
                  \x20           print(x)\n\n\
                  def main():\n    scaled[3]()\n";
    let spin = "def spin() -> Int:\n    var i = 0\n    while i >= 0:\n        i += 1\n    return i\n\n\
                def main():\n    comptime n = spin()\n    print(n)\n";
    let compiler = Compiler::default();
    let compiled = compiler.compile_path(&path).expect("compile fixture");
    assert!(
        !compiler
            .execute(&compiled)
            .expect("run fixture")
            .output
            .is_empty()
    );
    let compiled = compiler
        .compile_source(source, Path::new("scaled.mojo"))
        .expect("compile source");
    assert_eq!(
        compiler.execute(&compiled).expect("run source").output,
        "0\n3\n6\n"
    );
    let error = compiler
        .compile_source(spin, Path::new("spin.mojo"))
        .and_then(|compiled| compiler.execute(&compiled).map(|run| run.output))
        .expect_err("the evaluation never ends")
        .to_string();
    assert!(error.contains("exceeded the VM CTFE fuel quota"), "{error}");
}

/// A value's register rides in its given name, so a text with the names
/// erased is refused as it is read, not elaborated with registers missing.
#[test]
fn an_artifact_with_its_names_erased_is_refused() {
    let mut ctx = Context::new();
    dialect::register(&mut ctx).expect("the dialects register");
    let text = std::str::from_utf8(CONTROL_FLOW).expect("the artifact is text");
    let module = parse_module(&mut ctx, text).expect("the artifact parses");
    let erased = canonical_text(&ctx, module).expect("the artifact reprints");
    let error = run_artifact(erased.as_bytes(), "erased.mlir", BackendKind::Vm)
        .expect_err("the erased artifact is refused");
    assert!(matches!(error, ArtifactRunError::Read(_)), "{error}");
    assert!(
        error.to_string().contains("named after its register"),
        "{error}"
    );
}
