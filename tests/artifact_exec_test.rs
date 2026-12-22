//! Execute verified artifacts end-to-end: the reader's gate, observable
//! output, equivalence with the direct VM run, and the frozen MIR text
//! artifacts and their module forms running alike.

use mojito::dialect::artifact::{ReadArtifact, read_artifact, write_artifact};
use mojito::mir::text::disassemble;
use mojito::mir::trim_registers;
use mojito::{ArtifactRunError, BackendKind, Compiler, run_artifact};
use std::path::Path;

#[path = "lowered_memory/mod.rs"]
mod lowered_memory;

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
/// It holds no library `print` or allocator: it writes its bytes into a
/// runtime `mjrt_alloc` buffer and to stdout through the libc `write` the
/// VM answers.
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

/// Every frozen MIR text artifact, written at minors 1.0 to 1.291: the
/// inspection snapshots, the VM op artifacts, and three real compiles
/// trimmed to the bodies their entries reach.
const FROZEN: &[(&str, &[u8])] = &[
    ("minimal.mir", MINIMAL),
    ("control_flow.mir", CONTROL_FLOW),
    ("metadata.mir", METADATA),
    ("exec_print.mir", EXEC_PRINT),
    (
        "simd_declaration.mir",
        include_bytes!("snapshots/mir/simd_declaration.mir"),
    ),
    (
        "vm_scalar_ops.mir",
        include_bytes!("snapshots/mir/vm_scalar_ops.mir"),
    ),
    (
        "vm_memory_ops.mir",
        include_bytes!("snapshots/mir/vm_memory_ops.mir"),
    ),
    (
        "vm_aggregate_ops.mir",
        include_bytes!("snapshots/mir/vm_aggregate_ops.mir"),
    ),
    (
        "vm_simd_ops.mir",
        include_bytes!("snapshots/mir/vm_simd_ops.mir"),
    ),
    (
        "vm_raise_ops.mir",
        include_bytes!("snapshots/mir/vm_raise_ops.mir"),
    ),
    (
        "frozen_hello_world.mir",
        include_bytes!("snapshots/mir/frozen_hello_world.mir"),
    ),
    (
        "frozen_walrus.mir",
        include_bytes!("snapshots/mir/frozen_walrus.mir"),
    ),
    (
        "frozen_pointer_double_free.mir",
        include_bytes!("snapshots/mir/frozen_pointer_double_free.mir"),
    ),
];

/// A frozen MIR text artifact and its module form, which `mojito opt`
/// writes from it, hold the same program, each body counting the
/// registers it names, so the elaborator imports the
/// same generators from both, and they run to the same output or error.
#[test]
fn frozen_artifacts_and_their_new_forms_run_alike() {
    for (name, frozen) in FROZEN {
        let read = read_artifact(frozen, *name).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(matches!(read, ReadArtifact::MirText(_)), "{name}");
        let mut old = read.program();
        for (_, function) in &mut old.functions {
            trim_registers(function);
        }
        let text =
            write_artifact(&old, &|_| None).unwrap_or_else(|error| panic!("{name}: {error}"));
        let read =
            read_artifact(text.as_bytes(), *name).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(matches!(read, ReadArtifact::Module(_)), "{name}");
        let new = read.program();
        assert_eq!(
            disassemble(&new).unwrap_or_else(|error| panic!("{name}: {error}")),
            disassemble(&old).unwrap_or_else(|error| panic!("{name}: {error}")),
            "{name}"
        );
        let run = |input: &[u8]| {
            run_artifact(input, *name, BackendKind::Vm)
                .map(|execution| execution.output)
                .map_err(|error| error.to_string())
        };
        assert_eq!(run(text.as_bytes()), run(frozen), "{name}");
    }
}

/// A module artifact the reader refuses: one a value definition is
/// deleted from, and one without its version.
#[test]
fn corrupted_new_artifacts_fail_to_read() {
    let program = read_artifact(EXEC_PRINT, "exec_print.mir")
        .expect("read the frozen artifact")
        .program();
    let text = write_artifact(&program, &|_| None).expect("write its module form");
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
    match run_artifact(MINIMAL, "minimal.mir", BackendKind::Llvm) {
        Err(ArtifactRunError::Backend(message)) => {
            assert!(message.contains("not implemented"));
        }
        other => panic!("expected a backend refusal, got {other:?}"),
    }
}

/// A call, a loop's region transfers, and `binary`, `unary`, and `pop`
/// over lanes: the artifact sums the squares below 100 in a callee and
/// divides by the sum less 328350, so the division traps only when the sum
/// is right.
#[test]
fn vm_runs_scalar_ops() {
    const SCALAR_OPS: &[u8] = include_bytes!("snapshots/mir/vm_scalar_ops.mir");
    match run_artifact(SCALAR_OPS, "vm_scalar_ops.mir", BackendKind::Vm) {
        Err(ArtifactRunError::Runtime(error)) => assert_eq!(
            error.to_string(),
            "Type error: integer division or modulo by zero"
        ),
        other => panic!("expected the division trap, got {other:?}"),
    }
    let off_by_one = String::from_utf8_lossy(SCALAR_OPS).replace("int(328350)", "int(328351)");
    run_artifact(off_by_one.as_bytes(), "off_by_one.mir", BackendKind::Vm)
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
    const MEMORY_OPS: &[u8] = include_bytes!("snapshots/mir/vm_memory_ops.mir");
    let text = String::from_utf8_lossy(MEMORY_OPS);
    let off_by_one = text.replace("dest: %r13, value: int(8)", "dest: %r13, value: int(9)");
    let read = "              ref.read { dest: %r11, reference: %r10 },\n";
    let free = "              external_call { dest: %r12, symbol: mjrt_free, args: [%r7] },\n";
    let after_free = text.replace(&format!("{read}{free}"), &format!("{free}{read}"));
    assert_ne!(after_free, text);
    assert_eq!(
        trap(&text, "vm_memory_ops.mir"),
        "Type error: integer division or modulo by zero"
    );
    run_artifact(off_by_one.as_bytes(), "off_by_one.mir", BackendKind::Vm)
        .unwrap_or_else(|error| panic!("{error:?}"));
    let freed = trap(&after_free, "after_free.mir");
    assert!(freed.contains("use after Pointer deallocation"), "{freed}");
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
    const AGGREGATE_OPS: &[u8] = include_bytes!("snapshots/mir/vm_aggregate_ops.mir");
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
    assert_eq!(
        trap(&text, "vm_aggregate_ops.mir"),
        "Type error: integer division or modulo by zero"
    );
    run_artifact(off_by_one.as_bytes(), "off_by_one.mir", BackendKind::Vm)
        .unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(
        trap(&unset, "unset.mir"),
        "Type error: vm: read of uninitialized memory",
    );
    let mismatched = trap(&mismatch, "mismatch.mir");
    assert!(
        mismatched.starts_with("Type error: Variant holds 'Pair', not "),
        "{mismatched}"
    );
}

/// SIMD and the remaining scalar ops: vectors made, cast both ways,
/// compared into a `bool` mask, selected, shuffled across two sources, and
/// read and written by lane; a `bool` vector bitcast to a `UInt8` and back,
/// and reduced; the `llvm.vector.reduce.smax`, `ctpop`, `ctlz`, and
/// `vector.deinterleave2` intrinsics; `builtin.cast` through `index`; and
/// `is_run_in_comptime_interpreter`. The division traps only when the
/// lanes sum to 237, and a lane index past the vector traps.
#[test]
fn vm_runs_simd_ops() {
    const SIMD_OPS: &[u8] = include_bytes!("snapshots/mir/vm_simd_ops.mir");
    let text = String::from_utf8_lossy(SIMD_OPS);
    let mutated = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        text.replace(from, to)
    };
    let off_by_one = mutated("value: int(237) }", "value: int(238) }");
    let past = mutated("%r3, value: int(1) }", "%r3, value: int(9) }");
    assert_eq!(
        trap(&text, "vm_simd_ops.mir"),
        "Type error: integer division or modulo by zero"
    );
    run_artifact(off_by_one.as_bytes(), "off_by_one.mir", BackendKind::Vm)
        .unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(
        trap(&past, "past.mir"),
        "Type error: SIMD lane index 9 out of range 0..4"
    );
}

/// Constants, strings, function values, and external calls: `print`'s
/// `stdout` constant and its `write` to the captured standard output,
/// string literals' interned text, a thin function value and a closure
/// called through `call.indirect`, an enum's case names through
/// `pop.global_constant`, and the libc environment calls each run, and an
/// artifact of the program prints what the direct run prints.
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
        let text = compiled.emit_mir().expect("emit compiled MIR");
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
    const RAISE_OPS: &[u8] = include_bytes!("snapshots/mir/vm_raise_ops.mir");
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
    assert_eq!(
        trap(&text, "vm_raise_ops.mir"),
        "Type error: integer division or modulo by zero"
    );
    assert_eq!(
        trap(&off_by_one, "off_by_one.mir"),
        "unhandled error: Stop()"
    );
    assert_eq!(
        trap(&undefined, "undefined.mir"),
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

/// Upstream's lowered memory ops, which no lowering emits yet, run on the
/// VM through the artifact path: allocation, field and variant GEPs,
/// loads, and stores print what the source prints.
#[test]
fn lowered_memory_ops_execute_on_the_vm() {
    let compiled = Compiler::default()
        .compile_source(lowered_memory::SOURCE, Path::new("lowered_memory.mojo"))
        .expect("compiles");
    let program = lowered_memory::lowered(compiled.drop_elaborated_mir());
    let text = mojito::mir::text::disassemble(&program).expect("the lowered program disassembles");
    let execution = run_artifact(text.as_bytes(), "lowered_memory.mir", BackendKind::Vm)
        .expect("the lowered program runs");
    assert_eq!(execution.output, lowered_memory::OUTPUT);
}
