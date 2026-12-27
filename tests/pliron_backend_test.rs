//! Differential and emission tests for the supported Pliron backend
//! (feature `backend-pliron`; requires LLVM 23.1 — see scripts/check-pliron).
//!
//! Targeted cases only. The whole-corpus sweeps behind the generated
//! manifests are memory-heavy and live in `tests/heavy/main.rs`.

#![cfg(feature = "backend-pliron")]

use std::path::Path;

use expect_test::expect;
use mojito::Compiler;
use mojito::backend::pliron as native;
use native::{CompileOptions, DebugInfo, JitValue, NativeModule, OptLevel, TrapCategory};

const FIXTURE_NAME: &str = "pliron_fixture.mojo";

#[path = "pliron_support/mod.rs"]
mod support;

use support::{compile_program, host_target, program_entries, runtime_jit_symbols};

/// The JIT mapping is the whole runtime function contract, in its order.
#[test]
fn runtime_jit_symbols_cover_the_contract() {
    let mapped: Vec<&str> = runtime_jit_symbols()
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    let contract: Vec<&str> = mojito::native::rt_abi::RT_SYMBOLS
        .iter()
        .map(|signature| signature.symbol)
        .collect();
    assert_eq!(mapped, contract);
}

/// Compile `src` natively through the production pipeline, exporting
/// `entries` and requesting them.
fn native_compile(src: &str, entries: &[&str]) -> NativeModule {
    let compiler = Compiler::default()
        .with_target(host_target())
        .with_exports(entries.iter().copied());
    let compiled = compiler
        .compile_source(src, Path::new(FIXTURE_NAME))
        .unwrap_or_else(|error| panic!("fixture must compile: {error}"));
    let options = CompileOptions {
        entries: entries.iter().map(ToString::to_string).collect(),
        sources: vec![(FIXTURE_NAME.to_string(), src.to_string())],
        target: host_target(),
        trace_lifecycle: false,
    };
    compile_program(&compiled, &options)
        .unwrap_or_else(|error| panic!("{}", error.display_with_sources(&options.sources)))
}

const FIB: &str = "\
def fib(n: Int) -> Int:
    if n < 2:
        return n
    return fib(n - 1) + fib(n - 2)

def compute() -> Int:
    return fib(10)
";

/// Every multi-lane SIMD form (construction, splat, elementwise, compare,
/// select, shuffle, lane access, casts, `to_bits`, reductions) — the
/// vector-typed pliron surface the canonical text must round-trip.
const SIMD_SURFACE: &str = "\
def compute() -> Int:
    var v = SIMD[DType.int32, 4](1, 2, 3, 4)
    var w = v * 3 + SIMD[DType.int32, 4](7)
    var m = w.gt(10)
    var picked = m.select(w, -v)
    var f = picked.cast[DType.float64]() / 2.0
    var g = f.shuffle[3, 2, 1, 0]()
    var b = g.cast[DType.int8]().to_bits[DType.uint16]()
    var i = 2
    b[i] = b[i - 1] << 3
    var flags = SIMD[DType.bool, 8](fill=True)
    var total: Int = SIMD[DType.int, 4](b[0].cast[DType.int](), 1, 2, 3).reduce_add()
    if m.reduce_and() and not flags.reduce_or():
        total += 1
    return total + Int(g.reduce_max()) + Int(w.reduce_mul()) + Int(f.reduce_add())
";

#[test]
fn fib_lowers_verifies_and_prints_canonically() {
    let module = native_compile(FIB, &["compute"]);
    assert_eq!(module.mangled_name("compute"), Some("mj_compute"));
    expect![[r#"
        builtin.module @main
        {
          ^block1v1():
            llvm.func @mj_fib: llvm.func <builtin.integer i64(builtin.integer i64) variadic = false>
              [llvm_function_linkage: llvm.linkage InternalLinkage]
            {
              ^block2v1(v0: builtin.integer i64):
                v2 = llvm.constant <builtin.integer <2: i64>> : builtin.integer i64 !0;
                v3 = llvm.constant <builtin.integer <1: i64>> : builtin.integer i64 !1;
                v4 = llvm.sub v0, v3 <{nsw=false,nuw=false}>: builtin.integer i64 !2;
                v5 = llvm.sub v0, v2 <{nsw=false,nuw=false}>: builtin.integer i64 !3;
                v6 = llvm.icmp v0 <SLT> v2 : builtin.integer i1 !4;
                llvm.cond_br if v6 ^block3v1() else ^block4v1() !5

              ^block3v1():
                llvm.br ^block5v1(v0) !6

              ^block4v1():
                v7 = llvm.call @mj_fib (v4) : llvm.func <builtin.integer i64(builtin.integer i64) variadic = false> !7;
                v8 = llvm.call @mj_fib (v5) : llvm.func <builtin.integer i64(builtin.integer i64) variadic = false> !8;
                v9 = llvm.add v7, v8 <{nsw=false,nuw=false}>: builtin.integer i64 !9;
                llvm.br ^block5v1(v9) !10

              ^block5v1(v1: builtin.integer i64):
                llvm.return v1 !11
            } !12;
            llvm.func @mj_compute: llvm.func <builtin.integer i64() variadic = false>
              [llvm_function_linkage: llvm.linkage ExternalLinkage]
            {
              ^block6v1():
                v10 = llvm.constant <builtin.integer <9: i64>> : builtin.integer i64 !13;
                v11 = llvm.constant <builtin.integer <8: i64>> : builtin.integer i64 !14;
                v12 = llvm.call @mj_fib (v10) : llvm.func <builtin.integer i64(builtin.integer i64) variadic = false> !15;
                v13 = llvm.call @mj_fib (v11) : llvm.func <builtin.integer i64(builtin.integer i64) variadic = false> !16;
                v14 = llvm.add v12, v13 <{nsw=false,nuw=false}>: builtin.integer i64 !17;
                llvm.return v14 !18
            } !19;
            llvm.func @mj__u_utoplevel_u_u: llvm.func <llvm.void () variadic = false>
              [llvm_function_linkage: llvm.linkage InternalLinkage]
            {
              ^block7v1():
                llvm.return
            } !20
        }

        outlined_attributes:
        !0 = @["pliron_fixture.mojo": line: 2, column: 8], []
        !1 = @["pliron_fixture.mojo": line: 4, column: 16], []
        !2 = @["pliron_fixture.mojo": line: 4, column: 16], []
        !3 = @["pliron_fixture.mojo": line: 4, column: 29], []
        !4 = @["pliron_fixture.mojo": line: 2, column: 8], []
        !5 = @["pliron_fixture.mojo": line: 2, column: 8], []
        !6 = @["pliron_fixture.mojo": line: 2, column: 8], []
        !7 = @["pliron_fixture.mojo": line: 4, column: 12], []
        !8 = @["pliron_fixture.mojo": line: 4, column: 25], []
        !9 = @["pliron_fixture.mojo": line: 4, column: 12], []
        !10 = @["pliron_fixture.mojo": line: 2, column: 8], []
        !11 = @["pliron_fixture.mojo": line: 3, column: 16], []
        !12 = [llvm_func_attrs = llvm.attributes ["target-cpu" = "x86-64", "target-features" = "+cmov,+cx8,+fxsr,+mmx,+sse,+sse2,+x87"]]
        !13 = @[callsite(name: "fib", loc: ("pliron_fixture.mojo": line: 4, column: 16) at "pliron_fixture.mojo": line: 7, column: 12)], []
        !14 = @[callsite(name: "fib", loc: ("pliron_fixture.mojo": line: 4, column: 29) at "pliron_fixture.mojo": line: 7, column: 12)], []
        !15 = @[callsite(name: "fib", loc: ("pliron_fixture.mojo": line: 4, column: 12) at "pliron_fixture.mojo": line: 7, column: 12)], []
        !16 = @[callsite(name: "fib", loc: ("pliron_fixture.mojo": line: 4, column: 25) at "pliron_fixture.mojo": line: 7, column: 12)], []
        !17 = @[callsite(name: "fib", loc: ("pliron_fixture.mojo": line: 4, column: 12) at "pliron_fixture.mojo": line: 7, column: 12)], []
        !18 = @["pliron_fixture.mojo": line: 7, column: 12], []
        !19 = [llvm_func_attrs = llvm.attributes ["target-cpu" = "x86-64", "target-features" = "+cmov,+cx8,+fxsr,+mmx,+sse,+sse2,+x87"]]
        !20 = [llvm_func_attrs = llvm.attributes ["target-cpu" = "x86-64", "target-features" = "+cmov,+cx8,+fxsr,+mmx,+sse,+sse2,+x87"]]"#]].assert_eq(&line_ends_trimmed(&canonical(&module)));
}

#[test]
fn backend_monomorphizes_one_generic_function_at_multiple_types() {
    // `@no_inline` keeps the instances: the elaborator's automatic inliner
    // would otherwise splice so small a body into both callers.
    let source = "@no_inline\ndef identity[T: Copyable & Movable](value: T) -> T:\n    return value.copy()\n\ndef int_value() -> Int:\n    return identity(42)\n\ndef bool_value() -> Bool:\n    return identity(True)\n";
    let module = native_compile(source, &["int_value", "bool_value"]);

    assert_eq!(module.jit_i64("int_value").unwrap(), 42);
    assert_eq!(
        module.jit_value("bool_value", OptLevel::O0).unwrap(),
        JitValue::Bool(true)
    );
    let text = canonical(&module);
    assert!(text.contains("identity_24mono_24TInt"), "{text}");
    assert!(text.contains("identity_24mono_24TBool"), "{text}");
}

/// Vector kernels over run-time values (constants would fold away), for
/// inspecting the code the release pipeline actually selects. Each kernel is
/// `@no_inline`, so it keeps a body of its own over its parameters rather
/// than folding into `compute`'s constants.
const SIMD_KERNELS: &str = "\
@no_inline
def scale(v: SIMD[DType.int32, 8], k: Int32) -> SIMD[DType.int32, 8]:
    return v * k + v

@no_inline
def total(v: SIMD[DType.int32, 8]) -> Int32:
    return (v << 1).reduce_add()

@no_inline
def mask_sum(v: SIMD[DType.float32, 8], limit: Float32) -> Float32:
    var m = v.gt(limit)
    return m.select(v, 0.0).reduce_add()

@no_inline
def prefix(v: SIMD[DType.int32, 8]) -> SIMD[DType.int32, 8]:
    var out = v
    for i in range(1, 8):
        out[i] = out[i] + out[i - 1]
    return out

@no_inline
def carry(v: SIMD[DType.int32, 8], k: Int32) -> SIMD[DType.int32, 8]:
    var a = v
    var b = a
    a = a + k
    return a + b

@no_inline
def truncate(v: SIMD[DType.float32, 8]) -> SIMD[DType.int32, 8]:
    return v.cast[DType.int32]()

def compute() -> Int:
    var v = SIMD[DType.int32, 8](1, 2, 3, 4, 5, 6, 7, 8)
    var acc = 0
    for i in range(3):
        acc += Int(total(scale(v, Int32(i))))
    var p = prefix(v)
    var f = v.cast[DType.float32]()
    return acc + Int(mask_sum(f, 3.5)) + Int(p.reduce_add()) + Int(carry(v, 2).reduce_add()) + Int(truncate(f).reduce_add())

def main():
    print(compute())
";

/// At `O0` a multi-lane slot is promoted: every access to it is a typed
/// whole-vector load or store, so mem2reg lifts it into vector SSA
/// (`prefix`'s lane-written `out` becomes a `phi <8 x i32>`), and a
/// whole-vector move is a typed load/store pair, not an `llvm.memcpy`, a
/// non-promotable use that would pin every slot it touches (`carry`, which
/// only moves whole vectors into its result, keeps no storage at all).
#[test]
#[ignore = "R3342: the lowering through the dialects moves a whole vector by `llvm.memcpy`, so its slots stay in memory at O0"]
fn simd_slots_promote_at_o0() {
    let module = native_compile(SIMD_KERNELS, &["compute", "main"]);
    let unoptimized = module.llvm_ir(OptLevel::O0).expect("LLVM conversion");
    let lane_writer = llvm_function(&unoptimized, "prefix");
    assert!(
        lane_writer.contains("phi <8 x i32>"),
        "a lane-written slot is not promoted:\n{lane_writer}"
    );
    let mover = llvm_function(&unoptimized, "carry");
    for needle in ["memcpy", "alloca"] {
        assert!(
            !mover.contains(needle),
            "a whole-vector move still emits `{needle}`:\n{mover}"
        );
    }
}

/// The vector lowering must survive the release pipeline *as vector code*:
/// legal vector IR proves nothing if LLVM scalarizes it. Release IR keeps
/// the `<8 x i32>` arithmetic and the `<8 x i1>` select; the library's
/// `reduce_add` rotate tree folds to `llvm.vector.reduce.add` over integer
/// lanes and stays a chain of whole-vector `fadd`s, each over the vector and
/// its rotation, over float lanes (float addition does not reassociate). The emitted object selects
/// packed SSE instructions for them (checked when the pinned toolchain's
/// `llvm-objdump` is present; the baseline x86-64 target has no SSE4.1, so
/// the i32 multiply is `pmuludq` pairs rather than `pmulld`).
///
/// A float→int cast is pinned in both arms: the release IR keeps the
/// whole-vector `fptosi` behind its range guard, and the object code selects
/// `cvttps2dq` for it.
///
/// Lane *writes* are pinned at `O0` instead: `insertelement` is what the
/// backend emits, and the release pipeline is free to fold an unrolled
/// insert chain into something else entirely.
#[test]
fn simd_lowering_emits_vector_code() {
    let mut module = native_compile(SIMD_KERNELS, &["compute", "main"]);
    let unoptimized = module.llvm_ir(OptLevel::O0).expect("LLVM conversion");
    let lane_writer = llvm_function(&unoptimized, "prefix");
    for needle in [
        "load <8 x i32>",
        "insertelement <8 x i32>",
        "store <8 x i32>",
    ] {
        assert!(
            lane_writer.contains(needle),
            "a lane write lowers to no `{needle}`:\n{lane_writer}"
        );
    }
    // `reduce_add` and the rotate tree it calls are `@inline(.always)`, so
    // `total` holds the tree itself even at `O0`, as at the pin.
    let reducer = llvm_function(&unoptimized, "total");
    assert!(
        !reducer.contains("@mj_SIMD_2ereduce"),
        "an always-inline reduction stays an out-of-line call:\n{reducer}"
    );
    // A float→int cast emits a range guard over the whole vector and, on
    // its fast path, one `fptosi`; the per-lane
    // `llvm.fptosi.sat.i128.f64` loop is the other arm of the branch,
    // reached only when a lane is out of range, infinite, or NaN.
    let caster = llvm_function(&unoptimized, "truncate");
    for needle in [
        "@llvm.fabs.v8f32(",
        "fcmp uge <8 x float>",
        "@llvm.vector.reduce.or.v8i1(",
        "fptosi <8 x float>",
        "@llvm.fptosi.sat.i128.f64(",
    ] {
        assert!(
            caster.contains(needle),
            "a float→int cast lacks `{needle}`:\n{caster}"
        );
    }
    let ir = module.llvm_ir(OptLevel::Release).expect("LLVM conversion");
    for needle in [
        "mul <8 x i32>",
        "shl <8 x i32>",
        // `reduce_add` is the pin's tree over the vector's rotations.
        "shufflevector <8 x i32>",
        "fcmp ogt <8 x float>",
        "select <8 x i1>",
        "fadd <8 x float>",
    ] {
        assert!(ir.contains(needle), "release IR lacks `{needle}`:\n{ir}");
    }
    // The cast's whole-vector conversion has to survive the release
    // pipeline as a vector; the guard's own shape is pinned at `O0` above,
    // where the optimizer has not yet rewritten the mask reduction.
    let caster = llvm_function(&ir, "truncate");
    assert!(
        caster.contains("fptosi <8 x float>"),
        "a float→int cast's fast path is no longer a whole-vector `fptosi`:\n{caster}"
    );
    let Some(objdump) = llvm_objdump() else {
        eprintln!("skipping object inspection: no llvm-objdump in the pinned toolchain");
        return;
    };
    let dir = tempfile::tempdir().expect("tempdir");
    let object = dir.path().join("simd_kernels.o");
    module
        .write_object(&object, OptLevel::Release, DebugInfo::Lines)
        .expect("object emission");
    let listing = std::process::Command::new(objdump)
        .arg("-d")
        .arg(&object)
        .output()
        .expect("llvm-objdump runs");
    let text = String::from_utf8_lossy(&listing.stdout);
    for mnemonic in ["paddd", "pslld", "cmpltps", "cvttps2dq"] {
        assert!(
            text.contains(mnemonic),
            "object code selects no `{mnemonic}`:\n{text}"
        );
    }
}

/// A one-field `TrivialRegisterPassable` struct lowers as its field, as
/// upstream's `LowerKGENToLLVM` unwraps it: `scaleone` passes and returns
/// an `i64` by value with no storage. A struct of two fields, or of one
/// field without `TrivialRegisterPassable`, stays a memory aggregate passed
/// by address and returned through an sret out-pointer.
#[test]
fn held_struct_lowers_as_its_field() {
    const HELD: &str = r"
@fieldwise_init
struct One(TrivialRegisterPassable):
    var v: Int

@fieldwise_init
struct Two(TrivialRegisterPassable):
    var v: Int
    var w: Int

@fieldwise_init
struct Boxed(Copyable):
    var v: Int

@no_inline
def scaleone(x: One) -> One:
    return One(x.v * 2)

@no_inline
def scaletwo(x: Two) -> Two:
    return Two(x.v * 2, x.w)

@no_inline
def scaleboxed(x: Boxed) -> Boxed:
    return Boxed(x.v * 2)

def main():
    print(scaleone(One(3)).v, scaletwo(Two(3, 4)).v, scaleboxed(Boxed(3)).v)
";
    let module = native_compile(HELD, &["main"]);
    let ir = module.llvm_ir(OptLevel::O0).expect("LLVM conversion");
    let held = llvm_function(&ir, "scaleone");
    assert!(
        held.lines()
            .next()
            .is_some_and(|line| line.contains(" i64 @") && line.contains("(i64 %0)")),
        "a held struct is not passed and returned as its field:\n{held}"
    );
    for needle in ["memcpy", "alloca"] {
        assert!(
            !held.contains(needle),
            "a held struct still emits `{needle}`:\n{held}"
        );
    }
    for name in ["scaletwo", "scaleboxed"] {
        let aggregate = llvm_function(&ir, name);
        assert!(
            aggregate
                .lines()
                .next()
                .is_some_and(|line| line.contains(" void @") && line.contains("(ptr %0, ptr %1)")),
            "`{name}` is no longer a by-address aggregate:\n{aggregate}"
        );
    }
}

/// A local slot a load or store accesses at a type other than its own stays
/// in memory, as LLVM's mem2reg keeps it: the `Int` slot upstream's
/// `Pointer(unsafe_from_address=)` reads as a pointer is loaded as one, and
/// a pointer stored through a `Pointer` view of an `Int` slot reads back as
/// that slot's `Int`, where forwarding the stored value would mistype both.
#[test]
fn punned_slot_access_reads_its_bytes() {
    const PUNNED: &str = r"
def main():
    print(Int(Pointer[Int, MutAnyOrigin](unsafe_from_address=4096)))
    var x = 7
    var q = Pointer(to=x)
    var slot = 0
    Pointer(to=slot).unsafe_bitcast[Pointer[Int, origin_of(x)]]()[] = q
    print(slot == Int(q))
";
    let module = native_compile(PUNNED, &["main"]);
    let ir = module.llvm_ir(OptLevel::O0).expect("LLVM conversion");
    let main = llvm_function(&ir, "@mj_main(");
    for needle in ["load ptr, ptr", "store ptr"] {
        assert!(
            main.contains(needle),
            "a punned slot access is no `{needle}`:\n{main}"
        );
    }
}

/// An empty register-passable value passed by value is no physical
/// parameter, and returned is `void`, as upstream lowers an empty
/// register-passable `!kgen.struct` to a type holding no bits. A memory-only
/// empty struct's slot and a `mut` one are pointers, which the pin keeps at
/// `-O0`; once each callee's inlined body stops reading them,
/// `dead-argument-elimination` removes them, as the pin's
/// `DeadArgumentElimination` does at its default level.
#[test]
fn zero_sized_register_passable_argument_has_no_slot() {
    const EMPTY: &str = r"
trait G:
    def tag(self) -> Int: ...
    def bump(mut self, x: Int) -> Int: ...

struct E(Copyable, G):
    def __init__(out self):
        pass
    def tag(self) -> Int:
        return 7
    def bump(mut self, x: Int) -> Int:
        return x + 1

struct R(TrivialRegisterPassable, G):
    def __init__(out self):
        pass
    def tag(self) -> Int:
        return 9
    def bump(mut self, x: Int) -> Int:
        return x + 2

struct D(RegisterPassable, Movable):
    @no_inline
    def __init__(out self):
        pass
    @no_inline
    def __deinit__(deinit self):
        print(1)

@no_inline
def take[T: G](e: T) -> Int:
    return e.tag()

@no_inline
def mg[T: G](mut t: T, x: Int) -> Int:
    return t.bump(x)

def dbl(x: Int) -> Int:
    return x * 2

@no_inline
def apply[F: def(Int) -> Int](f: F) -> Int:
    return f(21)

@no_inline
def ret_r(x: Int) -> R:
    return R()

def main():
    var r = R()
    var e = E()
    _ = ret_r(1)
    _ = D()
    print(take(E()), take(r), apply(dbl), mg(r, 1), mg(e, 1))
";
    let module = native_compile(EMPTY, &["main"]);
    let ir = module.llvm_ir(OptLevel::O0).expect("LLVM conversion");
    let define = |name: &str| {
        llvm_function(&ir, name)
            .lines()
            .next()
            .unwrap_or_default()
            .to_string()
    };
    for name in [
        "take_24mono_24TR(",
        "take_24mono_24TE(",
        "apply_24mono_24T_24inflated",
        "D_2e_u_udeinit_u_u(",
        "D_2e_u_uinit_u_u(",
    ] {
        let line = define(name);
        assert!(
            line.ends_with("() #0 {"),
            "`{name}` still takes a slot: {line}"
        );
    }
    let ret = define("ret_ur");
    assert!(
        ret.starts_with("define") && ret.contains(" void @") && !ret.contains("ptr"),
        "an empty register-passable result is not `void`: {ret}"
    );
    for name in ["mg_24mono_24TR(", "mg_24mono_24TE("] {
        let line = define(name);
        assert!(
            line.ends_with("(i64 %0) #0 {"),
            "`{name}` still takes its dead `mut` slot: {line}"
        );
    }
}

/// Runtime arguments distinguish lane insertion from constructor insertion,
/// while mutable parameters keep the ABI's lane-aligned memory observable.
#[test]
fn simd_lane_writes_use_insertelement_at_o0() {
    let module = native_compile(
        "\
def write_int(mut v: SIMD[DType.int32, 4], i: Int, x: Int32):
    v[i] = x

def write_float(mut v: SIMD[DType.float32, 4], i: Int, x: Float32):
    v[i] = x

def write_bool(mut v: SIMD[DType.bool, 4], i: Int, x: Bool):
    v[i] = x
",
        &["write_int", "write_float", "write_bool"],
    );
    let ir = module.llvm_ir(OptLevel::O0).expect("LLVM conversion");
    for (name, lane, alignment) in [
        ("write_int", "i32", 4),
        ("write_float", "float", 4),
        ("write_bool", "i1", 1),
    ] {
        let symbol = format!("@{}(", module.mangled_name(name).expect("entry symbol"));
        let body = llvm_function(&ir, &symbol);
        let insertion = format!("insertelement <4 x {lane}> %");
        let inserts: Vec<_> = body
            .lines()
            .filter(|line| line.contains("insertelement "))
            .collect();
        assert_eq!(inserts.len(), 1, "{name}: exactly one lane update:\n{body}");
        assert!(
            inserts[0].contains(&insertion)
                && inserts[0].contains(&format!(", {lane} %"))
                && inserts[0].contains(", i64 %"),
            "{name}: vector, value, and index must be runtime operands:\n{body}"
        );
        for operation in ["load", "store"] {
            let needle = format!("{operation} <4 x {lane}>");
            let accesses: Vec<_> = body.lines().filter(|line| line.contains(&needle)).collect();
            assert!(!accesses.is_empty(), "{name}: missing {needle}:\n{body}");
            let align = format!(", align {alignment}");
            assert!(
                accesses
                    .iter()
                    .all(|line| { line.ends_with(&align) || line.contains(&format!("{align},")) }),
                "{name}: vector memory must use lane alignment:\n{body}"
            );
        }
        assert!(
            !body.contains(&format!("store {lane} ")),
            "{name}: lane writes must store the updated vector:\n{body}"
        );
        assert!(
            !body.contains("x i8>"),
            "{name}: Bool masks rest in memory as their packed `<4 x i1>`, as the pin's do:\n{body}"
        );
    }
}

/// With the pre-elaboration pipeline off, `llvm_intrinsic`'s immediate
/// operand reaches LLVM as its constant, as at the pin's `-O0`: the
/// mandatory inliner inlines `SIMD.slice` and `Int64(offset)`, folds their
/// scopes, and the guaranteed `sroa`, `mem-2-reg`, and `canonicalize` take
/// the index out of the `VariadicPack` it was passed in (R2167).
#[test]
fn intrinsic_immediate_is_a_constant_without_the_pipeline() {
    let src = "\
def main():
    var v = SIMD[DType.int32, 4](1, 2, 3, 4)
    print(v.slice[2, offset=2](), v.insert[offset=2](SIMD[DType.int32, 2](7, 8)))
";
    let compiler = Compiler::default()
        .with_target(host_target())
        .with_pre_elaboration(false);
    let compiled = compiler
        .compile_source(src, Path::new(FIXTURE_NAME))
        .unwrap_or_else(|error| panic!("fixture must compile: {error}"));
    let options = CompileOptions {
        entries: vec!["main".to_string()],
        sources: vec![(FIXTURE_NAME.to_string(), src.to_string())],
        target: host_target(),
        trace_lifecycle: false,
    };
    let module = compile_program(&compiled, &options)
        .unwrap_or_else(|error| panic!("{}", error.display_with_sources(&options.sources)));
    let ir = module.llvm_ir(OptLevel::O0).expect("LLVM conversion");
    for intrinsic in ["@llvm.vector.extract.", "@llvm.vector.insert."] {
        let call = ir
            .lines()
            .find(|line| line.contains("call ") && line.contains(intrinsic))
            .unwrap_or_else(|| panic!("no call of {intrinsic}:\n{ir}"));
        assert!(call.ends_with(", i64 2)"), "{call}");
    }
}

/// A `Pointer` parameter in `AddressSpace.shared` is `ptr addrspace(3)`,
/// as upstream's `LowerKGENToLLVM` lowers it, even where the elaborated
/// program's one `Pointer` declaration was laid out from a generic
/// instance: with the pipeline off the promoted pointer reaches the call
/// directly, and a generic parameter would not take it.
#[test]
fn shared_pointer_parameter_keeps_its_space_without_the_pipeline() {
    let src = "\
from std.memory import AddressSpace


def space_of[a: AddressSpace](p: Pointer[Int, _, address_space=a]) -> Int:
    return Int(a)


def main():
    var x = 5
    var q = Pointer(to=x).unsafe_address_space_cast[AddressSpace.shared]()
    print(space_of(q))
";
    let compiler = Compiler::default()
        .with_target(host_target())
        .with_pre_elaboration(false);
    let compiled = compiler
        .compile_source(src, Path::new(FIXTURE_NAME))
        .unwrap_or_else(|error| panic!("fixture must compile: {error}"));
    let options = CompileOptions {
        entries: vec!["main".to_string()],
        sources: vec![(FIXTURE_NAME.to_string(), src.to_string())],
        target: host_target(),
        trace_lifecycle: false,
    };
    let module = compile_program(&compiled, &options)
        .unwrap_or_else(|error| panic!("{}", error.display_with_sources(&options.sources)));
    let ir = module.llvm_ir(OptLevel::O0).expect("LLVM conversion");
    let callee = llvm_function(&ir, "space_uof");
    let signature = callee.lines().next().unwrap_or_default();
    assert!(signature.contains("(ptr addrspace(3) "), "{signature}");
}

/// The body of the LLVM function whose name contains `name`, from `define`
/// to its closing brace.
fn llvm_function<'a>(ir: &'a str, name: &str) -> &'a str {
    let start = ir
        .match_indices("\ndefine ")
        .map(|(at, _)| at + 1)
        .find(|start| {
            ir[*start..]
                .lines()
                .next()
                .is_some_and(|line| line.contains(name))
        })
        .unwrap_or_else(|| panic!("no `define` for `{name}`:\n{ir}"));
    let end = ir[start..]
        .find("\n}")
        .map_or(ir.len(), |at| start + at + 2);
    &ir[start..end]
}

/// The pinned toolchain's `llvm-objdump`, if installed: beside an LLVM
/// prefix `scripts/llvm-prefix` searches, else a versioned or bare name on
/// `PATH`.
fn llvm_objdump() -> Option<std::path::PathBuf> {
    std::env::var_os("LLVM_SYS_231_PREFIX")
        .map(std::path::PathBuf::from)
        .into_iter()
        .chain(["/usr/lib/llvm-23", "/opt/llvm-23"].map(std::path::PathBuf::from))
        .map(|prefix| prefix.join("bin/llvm-objdump"))
        .chain([
            std::path::PathBuf::from("llvm-objdump-23"),
            std::path::PathBuf::from("llvm-objdump"),
        ])
        .find(|candidate| {
            std::process::Command::new(candidate)
                .arg("--version")
                .output()
                .is_ok_and(|output| output.status.success())
        })
}

#[test]
fn compilation_is_deterministic() {
    for program in [FIB, SIMD_SURFACE] {
        let first = native_compile(program, &["compute"]);
        let second = native_compile(program, &["compute"]);
        assert_eq!(canonical(&first), canonical(&second));
        assert_eq!(
            first.llvm_ir(OptLevel::O0).expect("LLVM conversion"),
            second.llvm_ir(OptLevel::O0).expect("LLVM conversion"),
            "repeated builds must produce byte-identical LLVM IR"
        );
    }
}

/// Canonical text parses back and reprints byte-identically.
#[test]
fn canonical_text_round_trips() {
    // The first parse attaches `<in-memory>` locations to ops that carried
    // none, so byte stability is asserted from the first reparse onward
    // (the same policy the Stage 0 spike pinned; see docs/notes).
    for program in [FIB, SIMD_SURFACE] {
        round_trip_module(&native_compile(program, &["compute"]));
    }
}

/// `module`'s canonical Pliron text.
fn canonical(module: &NativeModule) -> String {
    module.plir_text().expect("canonical Pliron text")
}

/// `text` with each line's trailing spaces, which Pliron's printer leaves
/// after a block's or region's header, removed, so a snapshot of it keeps
/// none.
fn line_ends_trimmed(text: &str) -> String {
    text.lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Parse `text` into a fresh context and print it canonically: with given
/// names erased, cloned into another fresh context.
fn reprint(text: &str) -> String {
    use pliron::irbuild::cloning::{IrMapping, clone_operation_into_context};
    use pliron::irbuild::listener::DummyListener;
    use pliron::irbuild::rewriter::IRRewriter;
    use pliron::irfmt::parsers::spaced;
    use pliron::operation::Operation;
    use pliron::parsable::parse_from_str;
    use pliron::printable::Printable;
    use pliron::result::ExpectOk;

    let parsed_ctx = &mut pliron::context::Context::new();
    let parsed = parse_from_str(spaced(Operation::top_level_parser()), parsed_ctx, text)
        .expect_ok(parsed_ctx);
    pliron::operation::verify_operation(parsed, parsed_ctx).expect_ok(parsed_ctx);
    pliron::builtin::given_names::erase_given_names(parsed_ctx, parsed);
    let fresh = &mut pliron::context::Context::new();
    let copy = clone_operation_into_context(
        parsed,
        parsed_ctx,
        fresh,
        &mut IRRewriter::<DummyListener>::default(),
        &mut IrMapping::new(),
    )
    .expect_ok(fresh);
    copy.disp(fresh).to_string()
}

fn round_trip_module(module: &NativeModule) {
    let round1_text = reprint(&canonical(module));
    let round2_text = reprint(&round1_text);
    assert_eq!(
        round1_text, round2_text,
        "canonical text must be a parse -> print fixpoint from the first reparse"
    );
}

/// A pure-scalar `main`: the emitted executable runs, exits 0, and prints
/// nothing — matching the VM run of the same program.
const EXE_MAIN: &str = "\
def fib(n: Int) -> Int:
    if n < 2:
        return n
    return fib(n - 1) + fib(n - 2)

def main():
    var r = fib(12)
";

#[test]
fn executable_and_object_emission() {
    let compiler = Compiler::default().with_target(host_target());
    let compiled = compiler
        .compile_source(EXE_MAIN, Path::new(FIXTURE_NAME))
        .expect("fixture compiles");
    let execution = compiler.execute(&compiled).expect("VM run succeeds");
    assert_eq!(execution.output, "", "VM run must print nothing");

    let options = CompileOptions {
        entries: vec!["main".to_string()],
        sources: vec![(FIXTURE_NAME.to_string(), EXE_MAIN.to_string())],
        target: host_target(),
        trace_lifecycle: false,
    };
    let mut module = compile_program(&compiled, &options)
        .unwrap_or_else(|error| panic!("{}", error.display_with_sources(&options.sources)));

    let dir = tempfile::tempdir().expect("tempdir");
    let object_path = dir.path().join("main.o");
    module
        .write_object(&object_path, OptLevel::O0, DebugInfo::Lines)
        .expect("object emission");
    let object_bytes = std::fs::read(&object_path).expect("object file exists");
    assert_eq!(&object_bytes[..4], b"\x7fELF", "object must be an ELF file");

    let exe_path = dir.path().join("main");
    module
        .write_executable(&exe_path, OptLevel::O0, DebugInfo::Lines)
        .expect("executable emission");
    let run = std::process::Command::new(&exe_path)
        .output()
        .expect("executable runs");
    assert_eq!(run.status.code(), Some(0), "executable must exit 0");
    assert!(run.stdout.is_empty(), "executable must print nothing");
}

/// Native executables compose the VM's exact bytes: for each print-capable
/// fixture — scalars, string literals, and the aggregate surface (fieldwise
/// and `__init__` construction, methods with `mut self` write-back, copies,
/// observable destructor order) — the emitted executable's stdout at `O0`
/// and `O1` equals the VM's execution output byte-for-byte, exiting 0 with
/// an empty stderr.
#[test]
fn print_fixture_exes_match_vm_output() {
    for fixture in [
        "assets/ok/pliron_print_scalars.mojo",
        "assets/ok/pliron_print_str_literal.mojo",
        "assets/ok/pliron_struct_fieldwise.mojo",
        "assets/ok/pliron_struct_init_method.mojo",
        "assets/ok/pliron_struct_drop_order.mojo",
        // Exercises the checked consuming Array-literal -> List parameter
        // conversion. O1 previously exposed the missing List `cap` field as
        // allocator corruption during the second Bank getter.
        "assets/ok/callable_element_call_dispatch.mojo",
    ] {
        let src = std::fs::read_to_string(fixture).expect("fixture exists");
        let compiler = Compiler::default().with_target(host_target());
        let compiled = compiler
            .compile_source(&src, Path::new(fixture))
            .unwrap_or_else(|error| panic!("{fixture}: must compile: {error}"));
        let execution = compiler
            .execute(&compiled)
            .unwrap_or_else(|error| panic!("{fixture}: must run on the VM: {error}"));
        let options = CompileOptions {
            entries: vec!["main".to_string()],
            sources: vec![(fixture.to_string(), src)],
            target: host_target(),
            trace_lifecycle: false,
        };
        let mut module = compile_program(&compiled, &options)
            .unwrap_or_else(|error| panic!("{}", error.display_with_sources(&options.sources)));
        let dir = tempfile::tempdir().expect("tempdir");
        for (level, opt) in [("O0", OptLevel::O0), ("release", OptLevel::Release)] {
            let exe = dir.path().join(format!("print-{level}"));
            module
                .write_executable(&exe, opt, DebugInfo::Lines)
                .unwrap_or_else(|error| panic!("{fixture}: exe emission at {level}: {error}"));
            let run = std::process::Command::new(&exe)
                .output()
                .expect("print executable runs");
            assert_eq!(run.status.code(), Some(0), "{fixture}: exit at {level}");
            assert_eq!(
                String::from_utf8_lossy(&run.stdout),
                execution.output,
                "{fixture}: stdout bytes diverge from the VM at {level}"
            );
            assert!(
                run.stderr.is_empty(),
                "{fixture}: stderr must be empty at {level}"
            );
        }
    }
}

/// `String(x)` over a live place copies the bytes rather than aliasing them.
///
/// The emitter types the stringify builtin's result as a fresh owned `String`
/// carrying no loans, so the ownership analysis reads the call as the place's
/// last use and drops it right after the builtin. `String` is the one
/// borrow-classified builtin (`lower::support::borrowed_operands`) whose
/// result outlives its call, so a result aliasing the place's buffer would
/// dangle.
///
/// Only a sanitized executable catches this: stdout is correct either way,
/// because the freed bytes are still intact when the result is read.
/// The whole-corpus `ASan` lane that first caught it (`tests/heavy/`) costs
/// 30-60 minutes and sits outside the overnight gate, so the shape is pinned
/// here too. `detect_leaks=1` keeps the copy from being the other bug.
#[test]
fn string_of_a_dropped_place_copies_its_bytes() {
    let src = "\
def main():
    var s = \"typed literal storage\"
    print(String(s))
    var t = String(\"h\") + \"llo\"
    print(String(t).byte_length())
";
    let mut module = native_compile(src, &["main"]);
    let dir = tempfile::tempdir().expect("tempdir");
    let exe = dir.path().join("string-place-asan");
    module
        .write_executable_sanitized(&exe, OptLevel::O0, DebugInfo::Lines)
        .unwrap_or_else(|error| panic!("sanitized emission: {error}"));
    let run = std::process::Command::new(&exe)
        .env("ASAN_OPTIONS", "detect_leaks=1")
        .output()
        .expect("sanitized executable runs");
    assert!(
        run.stderr.is_empty(),
        "sanitizer diagnosed a memory error:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.status.code(), Some(0), "sanitized run must succeed");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "typed literal storage\n4\n"
    );
}

/// A raise edge releases the owned temporaries of the blocks it leaves: a
/// tuple element computed before a raising call that the tuple reads after
/// it, whether the raise lands on a `try` inside the function, propagates
/// out of it, or leaves a loop on the way. `LeakSanitizer` misses these, so
/// the runtime's allocation log is balanced instead.
#[test]
fn raise_edge_releases_the_temporaries_it_leaves() {
    let src = "\
def may(x: Int) raises -> Int:
    if x > 0:
        raise Error(\"boom\")
    return x

def f(s: String, n: Int) raises -> Int:
    var t = (s + \"!\", may(n))
    return t[1]

def g(s: String) raises -> Int:
    var total = 0
    for i in range(3):
        try:
            var t = (s + \"?\", may(i))
            total += t[1]
        except e:
            var u = (s + \"#\", may(i - 1))
            total += u[1]
    return total

def main():
    try:
        print(f(String(\"ab\"), 1))
    except e:
        print(\"caught\", e)
    try:
        print(g(String(\"cd\")))
    except e:
        print(\"caught\", e)
";
    let mut module = native_compile(src, &["main"]);
    let dir = tempfile::tempdir().expect("tempdir");
    let exe = dir.path().join("raise-edge-temps");
    module
        .write_executable(&exe, OptLevel::O0, DebugInfo::Lines)
        .unwrap_or_else(|error| panic!("executable emission: {error}"));
    let run = std::process::Command::new(&exe)
        .env("MOJITO_RT_DBG_POINTERS", "1")
        .output()
        .expect("executable runs");
    assert_eq!(run.status.code(), Some(0), "executable must exit 0");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "caught boom\ncaught boom\n"
    );
    let log = String::from_utf8_lossy(&run.stderr);
    let count = |event: &str| log.lines().filter(|line| line.starts_with(event)).count();
    assert_eq!(
        count("mjrt alloc "),
        count("mjrt free "),
        "every allocation must be freed:\n{log}"
    );
}

/// The text a `StaticString` parameter views is one global, not a fresh
/// allocation at each read: `String(i)`'s digits come from one. The runtime
/// logs every allocation, so the log shows one without a loop long enough to
/// fill its allocation table.
#[test]
fn a_view_constant_allocates_nothing() {
    let src = "\
def main():
    var total = 0
    for i in range(200):
        total += String(i).byte_length()
    print(total)
";
    let mut module = native_compile(src, &["main"]);
    let dir = tempfile::tempdir().expect("tempdir");
    let exe = dir.path().join("view-constant");
    module
        .write_executable(&exe, OptLevel::O0, DebugInfo::Lines)
        .unwrap_or_else(|error| panic!("executable emission: {error}"));
    let run = std::process::Command::new(&exe)
        .env("MOJITO_RT_DBG_POINTERS", "1")
        .output()
        .expect("executable runs");
    let log = String::from_utf8_lossy(&run.stderr);
    assert_eq!(run.status.code(), Some(0), "executable must exit 0");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "490\n");
    assert!(!log.contains("mjrt alloc "), "{log}");
}

/// String literals intern into private `mjstr_<n>` constant-pool globals on
/// use — deduplicated by content in deterministic first-use order — and the
/// literal-only `+` folds at compile time (fold-only literals never emit a
/// global). `==` is `StringLiteral`'s library `__eq__`, which reads its
/// operands through `unsafe_ptr`: the elaborator freezes that pointer into
/// the literal's NUL-terminated compile-time bytes, a constant of its own.
#[test]
fn string_constant_pool_interns_and_dedups() {
    let src = "\
def main():
    print(\"hello\")
    print(\"hello\", \"a\" + \"b\")
    print(\"ab\" == \"a\" + \"b\")
";
    let module = native_compile(src, &["main"]);
    let text = canonical(&module);
    for needle in [
        "llvm.global @mjstr_0",
        "llvm.linkage PrivateLinkage",
        "llvm.addressof @mjstr_0",
        "llvm.call @write",
    ] {
        assert!(
            text.contains(needle),
            "canonical text lacks `{needle}`:\n{text}"
        );
    }
    // Pool contents in first-use order: "hello\0", " ", "\n", "ab\0" (the
    // frozen bytes `==` reads), "ab" (the folded concatenation), the
    // standard output descriptor's short-write message, "True", "False" —
    // the repeated "hello" and "ab" share entries, and the fold-only
    // "a"/"b" never intern.
    let globals = text.matches("llvm.global @mjstr_").count();
    assert_eq!(globals, 8, "constant pool size changed:\n{text}");
}

/// The aggregate memory model prints canonically: layout-engine offsets
/// realize as `i8` GEPs, aggregate copies as `llvm.memcpy` intrinsic calls,
/// and struct storage as aligned byte allocas. `grown` is `@no_inline`, so
/// its nested struct copies keep their storage rather than folding into
/// `main`'s scalars.
#[test]
fn aggregate_surface_prints_canonically() {
    let src = "\
@fieldwise_init
struct Inner(ImplicitlyCopyable, Movable):
    var a: Int
    var b: Bool

@fieldwise_init
struct Outer(ImplicitlyCopyable, Movable):
    var inner: Inner
    var scale: Float64

@no_inline
def grown(o: Outer, by: Float64) -> Outer:
    var p = o
    p.inner.a += 1
    p.scale += by
    return p

def main():
    var o = Outer(Inner(6, True), 2.5)
    var g = grown(o, 0.5)
    print(g.inner.a, g.inner.b, g.scale, o.inner.a)
";
    let module = native_compile(src, &["main"]);
    let text = canonical(&module);
    let start = text
        .find("llvm.func @mj_grown")
        .unwrap_or_else(|| panic!("no `grown` body:\n{text}"));
    let end = text[start..]
        .find("\n    } ")
        .map_or(text.len(), |at| start + at);
    let grown = &text[start..end];
    for needle in [
        "llvm.gep",
        "llvm.call_intrinsic",
        "llvm.memcpy.p0.p0.i64",
        "llvm.alloca",
        "[align : 8]",
    ] {
        assert!(
            grown.contains(needle),
            "`grown`'s canonical text lacks `{needle}`:\n{grown}"
        );
    }
}

/// The generated capability matrix pins the advertised support surface per
/// registered dialect op, checked-type constructor, and runtime symbol.
/// A module test pins the op rows against the dialects' registry, so a new
/// op forces a capability decision here.
#[test]
fn capability_matrix_is_current() {
    expect_test::expect_file!["../conformance/pliron-capability.tsv"]
        .assert_eq(&native::capability::matrix());
}

/// Compile a fixture expecting a backend diagnostic; return its rendering.
fn native_error(src: &str, entries: &[&str]) -> String {
    let compiler = Compiler::default()
        .with_target(host_target())
        .with_exports(entries.iter().copied());
    let compiled = compiler
        .compile_source(src, Path::new(FIXTURE_NAME))
        .unwrap_or_else(|error| panic!("fixture must reach the backend: {error}"));
    let options = CompileOptions {
        entries: entries.iter().map(ToString::to_string).collect(),
        sources: vec![(FIXTURE_NAME.to_string(), src.to_string())],
        target: host_target(),
        trace_lifecycle: false,
    };
    let error = compile_program(&compiled, &options)
        .err()
        .expect("the backend must reject this fixture");
    error.display_with_sources(&options.sources)
}

/// Every construct outside the currently advertised native subset produces a contextual
/// diagnostic naming the function and construct — no panics, no fallbacks.
#[test]
fn unsupported_constructs_produce_contextual_diagnostics() {
    // (source, entries, phrases the diagnostic must contain)
    let cases: &[(&str, &[&str], &[&str])] = &[
        // A `ref` argument in a non-generic space crosses a call boundary
        // whose op records no space; upstream passes `ptr addrspace(3)`
        // (R2432).
        (
            "from std.memory import AddressSpace\n\n@no_inline\ndef sp[a: AddressSpace](ref[_, a] x: Int) -> Int:\n    return Int(a) + x\n\ndef compute() -> Int:\n    var x = 3\n    var q = Pointer(to=x).unsafe_address_space_cast[AddressSpace.shared]()\n    return sp(q[])\n",
            &["compute"],
            &["AddressSpace.shared", "`ref` or `mut` argument", "R2432"],
        ),
    ];
    for (src, entries, phrases) in cases {
        let message = native_error(src, entries);
        for phrase in *phrases {
            assert!(
                message.contains(phrase),
                "diagnostic missing `{phrase}`:\n{message}\nfor source:\n{src}"
            );
        }
    }
}

/// Ordered lifecycle traces — destructor dispatches, consumes, raises,
/// catches — match between the VM's test-only event log and a
/// trace-instrumented native executable: the Stage 4 ordered
/// create/drop/error acceptance beyond stdout byte parity.
#[test]
#[ignore = "R3343: the lowering through the dialects emits no lifecycle trace events"]
fn lifecycle_event_traces_match_the_vm() {
    for fixture in [
        "assets/ok/exceptions.mojo",
        "assets/ok/deinit_param_destruction_timing.mojo",
        "assets/ok/deinit_body_field_last_use.mojo",
        "assets/ok/inplace_raises_try.mojo",
        "assets/ok/pliron_pointer_lifecycle.mojo",
        "assets/ok/try_return.mojo",
        "assets/ok/pliron_struct_drop_order.mojo",
        "assets/ok/pliron_iter_drop_order.mojo",
        "assets/ok/closure_storage_drop_order.mojo",
        "assets/ok/register_passable_one_field_lifecycle.mojo",
        // pliron_list_core stays out of this lane: generic-collection
        // copy/consume events differ structurally (compiled destructor
        // chains trace element drops the VM's arena never performs).
    ] {
        let src = std::fs::read_to_string(fixture).expect("fixture exists");
        let compiler = Compiler::default().with_target(host_target());
        let compiled = compiler
            .compile_source(&src, Path::new(fixture))
            .unwrap_or_else(|error| panic!("{fixture}: must compile: {error}"));
        let mut vm = mojito::backend::VmBackend::new();
        vm.enable_lifecycle_log();
        let mut backend = mojito::Backend::Vm(Box::new(vm));
        Compiler::execute_on(&compiled, &mut backend)
            .unwrap_or_else(|failure| panic!("{fixture}: must run on the VM: {}", failure.error));
        let mojito::Backend::Vm(vm) = &backend;
        let vm_events: Vec<String> = vm.lifecycle_log().expect("log enabled").to_vec();

        let options = CompileOptions {
            entries: program_entries(&compiled),
            sources: vec![(fixture.to_string(), src)],
            target: host_target(),
            trace_lifecycle: true,
        };
        let mut module = compile_program(&compiled, &options)
            .unwrap_or_else(|error| panic!("{}", error.display_with_sources(&options.sources)));
        let dir = tempfile::tempdir().expect("tempdir");
        let exe = dir.path().join("traced");
        module
            .write_executable(&exe, OptLevel::O0, DebugInfo::Lines)
            .unwrap_or_else(|error| panic!("{fixture}: exe emission: {error}"));
        let run = std::process::Command::new(&exe)
            .output()
            .expect("traced executable runs");
        assert_eq!(run.status.code(), Some(0), "{fixture}: exit");
        let native_events: Vec<String> = String::from_utf8_lossy(&run.stderr)
            .lines()
            .filter_map(|line| line.strip_prefix("mjtrace ").map(str::to_string))
            .collect();
        assert_eq!(
            native_events, vm_events,
            "{fixture}: ordered lifecycle traces diverge"
        );
    }
}

/// Missing entries are rejected by name.
#[test]
fn unknown_entry_is_rejected() {
    let message = native_error(FIB, &["nonexistent"]);
    assert!(
        message.contains("entry function `nonexistent`"),
        "{message}"
    );
}

/// One compact function per Stage 2 surface: float arithmetic and compares,
/// `UInt` operators, conversions, the div-by-zero trap block, `SIMD.__pow__`'s
/// inlined body (whose float arm calls `_modf_scalar`), and the shared
/// `mjrt_trap` scaffolding all print canonically.
const STAGE2_SURFACE: &str = "\
def mix(a: Int, b: UInt, x: Float64) -> Float64:
    var q = a // 3
    var p = a ** 2
    var u = b // UInt(3) + (b >> UInt(1))
    var f = x * 2.5 + Float64(a) + Float64(u)
    if f != f or x < 0.5:
        f = f ** 2.0
    return f + Float64(Int(x)) + Float64(Bool(a))

def compute() -> Float64:
    return mix(7, UInt(9), 1.25)
";

#[test]
fn stage2_surface_prints_canonically() {
    let module = native_compile(STAGE2_SURFACE, &["compute"]);
    let text = canonical(&module);
    // The full snapshot lives in the FIB test; here the load-bearing Stage 2
    // shapes are pinned structurally so unrelated numbering churn does not
    // invalidate the pin.
    for needle in [
        "llvm.func @mjrt_trap",
        "llvm.call @mjrt_trap",
        "llvm.call @mj__u_umodule_24std_24simd_24_umodf_uscalar",
        "llvm.call_intrinsic",
        "llvm.udiv",
        "llvm.lshr",
        "llvm.fadd",
        "llvm.fmul",
        "llvm.fcmp",
        "llvm.sitofp",
        "llvm.unreachable",
        "builtin.fp64",
    ] {
        assert!(
            text.contains(needle),
            "canonical text lacks `{needle}`:\n{text}"
        );
    }
    // The trap block passes its category code to `mjrt_trap`.
    let code = TrapCategory::DivModZero.code();
    assert!(
        text.contains(&format!("<{code}: i32>")),
        "canonical text lacks trap category code {code}:\n{text}"
    );
}

/// Source locations propagate into the canonical Pliron text as
/// file/line/column outlined attributes.
#[test]
fn locations_render_in_canonical_text() {
    let module = native_compile(FIB, &["compute"]);
    assert!(
        module
            .plir_text()
            .expect("canonical Pliron text")
            .contains("@[\"pliron_fixture.mojo\": line: 2, column: 8]"),
        "{}",
        canonical(&module)
    );
}

/// LLVM-side mechanical cross checks of the shared native ABI
/// (`mojito::native`): target-data layout agreement, the contract table's
/// LLVM declaration rendering, the pinned data-layout string against the
/// installed toolchain, and the runtime symbols of produced executables.
/// Nothing in this module executes generated code — these are the
/// "target-only cross checks" of the ABI milestone's acceptance.
mod native_abi_cross_checks {
    use mojito::symbol_ref::SymbolRef;
    use std::collections::HashMap;
    use std::ffi::{CStr, CString};
    use std::process::Command;

    use expect_test::expect;
    use llvm_sys::core::{
        LLVMArrayType2, LLVMBFloatTypeInContext, LLVMContextCreate, LLVMContextDispose,
        LLVMDisposeMessage, LLVMDoubleTypeInContext, LLVMFloatTypeInContext, LLVMHalfTypeInContext,
        LLVMInt1TypeInContext, LLVMInt8TypeInContext, LLVMInt16TypeInContext,
        LLVMInt32TypeInContext, LLVMInt64TypeInContext, LLVMInt128TypeInContext,
        LLVMIntTypeInContext, LLVMPointerTypeInContext, LLVMStructTypeInContext,
    };
    use llvm_sys::prelude::{LLVMContextRef, LLVMTypeRef};
    use llvm_sys::target::{
        LLVMABIAlignmentOfType, LLVMABISizeOfType, LLVMCreateTargetData, LLVMDisposeTargetData,
        LLVMOffsetOfElement, LLVMTargetDataRef,
    };
    use llvm_sys::target_machine::LLVMGetHostCPUName;
    use mojito::ast::Dtype;
    use mojito::dialect::kgen::module::struct_decls;
    use mojito::dialect::types::{ExportContext, export_type, import_type};
    use mojito::native::layout::{LayoutCx, StructFieldIndex, StructLayout};
    use mojito::native::rt_abi::{self, CAbiTy, RtFieldTy};
    use mojito::native::target::{NativeTarget, TargetCpu, Triple, host_cpu_name};
    use mojito::types::{Ty, TyKind, canonical_simd_ty, simd_shape};
    use mojito::{Compiler, ModuleStage};

    use super::{EXE_MAIN, FIXTURE_NAME, host_target};

    /// LLVM target data built from the pinned data-layout string alone — no
    /// module, no code generation, no execution.
    struct TargetData {
        ctx: LLVMContextRef,
        td: LLVMTargetDataRef,
    }

    impl TargetData {
        fn new(triple: Triple) -> Self {
            let layout = CString::new(triple.data_layout()).expect("no NUL in data layout");
            unsafe {
                Self {
                    ctx: LLVMContextCreate(),
                    td: LLVMCreateTargetData(layout.as_ptr()),
                }
            }
        }

        fn prim(&self, ty: CAbiTy) -> LLVMTypeRef {
            unsafe {
                match ty {
                    CAbiTy::U32 => LLVMInt32TypeInContext(self.ctx),
                    CAbiTy::U64 | CAbiTy::I64 => LLVMInt64TypeInContext(self.ctx),
                    CAbiTy::F64 => LLVMDoubleTypeInContext(self.ctx),
                    CAbiTy::PtrConstU8 | CAbiTy::PtrMutU8 => LLVMPointerTypeInContext(self.ctx, 0),
                }
            }
        }

        fn strukt(&self, fields: &[LLVMTypeRef]) -> LLVMTypeRef {
            let mut fields = fields.to_vec();
            unsafe {
                LLVMStructTypeInContext(self.ctx, fields.as_mut_ptr(), fields.len() as u32, 0)
            }
        }

        fn rt_type(&self, spec: &rt_abi::RtTypeSpec) -> LLVMTypeRef {
            let fields: Vec<LLVMTypeRef> = spec
                .fields
                .iter()
                .map(|field| match field.ty {
                    RtFieldTy::Prim(prim) => self.prim(prim),
                    RtFieldTy::Named(name) => {
                        self.rt_type(rt_abi::find_type(name).expect("known type"))
                    }
                })
                .collect();
            self.strukt(&fields)
        }

        /// The LLVM realization of a checked type under the shared layout
        /// rules (scalars, pointers, descriptor/error structs, tuples, and
        /// nominal structs; Variant's overlay is realized only in Stage 4).
        fn ty(&self, structs: &HashMap<String, Vec<Ty>>, ty: &Ty) -> LLVMTypeRef {
            unsafe {
                match ty.kind() {
                    kind if kind.is_int() || kind.is_uint() => LLVMInt64TypeInContext(self.ctx),
                    kind if kind.is_bool() => LLVMInt1TypeInContext(self.ctx),
                    kind if kind.is_float64() => LLVMDoubleTypeInContext(self.ctx),
                    TyKind::None => self.strukt(&[]),
                    TyKind::Ref(_) => LLVMPointerTypeInContext(self.ctx, 0),
                    pointer if pointer.is_pointer() => LLVMPointerTypeInContext(self.ctx, 0),
                    // Upstream's `StringLiteral[v]` has no fields: the text
                    // is its `value` parameter.
                    kind if kind.is_string_literal() => self.strukt(&[]),
                    TyKind::Tuple(elements) | TyKind::RuntimePack(elements) => {
                        let fields: Vec<LLVMTypeRef> = elements
                            .iter()
                            .map(|element| self.ty(structs, element))
                            .collect();
                        self.strukt(&fields)
                    }
                    // Multi-lane SIMD storage is sized and aligned as an
                    // *array* of lanes (lane alignment, a byte per Bool
                    // lane, whose values pack as bits into the leading
                    // bytes), never an LLVM vector type's own layout.
                    kind if kind.is_simd() => {
                        let (dtype, width) =
                            simd_shape(ty).expect("a layout test names a concrete SIMD type");
                        let lane = match dtype {
                            Dtype::Bool if width == 1 => LLVMInt1TypeInContext(self.ctx),
                            Dtype::Bool | Dtype::Int8 | Dtype::UInt8 => {
                                LLVMInt8TypeInContext(self.ctx)
                            }
                            Dtype::Int16 | Dtype::UInt16 => LLVMInt16TypeInContext(self.ctx),
                            Dtype::Float16 => LLVMHalfTypeInContext(self.ctx),
                            Dtype::Int32 | Dtype::UInt32 => LLVMInt32TypeInContext(self.ctx),
                            Dtype::Float32 => LLVMFloatTypeInContext(self.ctx),
                            Dtype::Int | Dtype::UInt | Dtype::Int64 | Dtype::UInt64 => {
                                LLVMInt64TypeInContext(self.ctx)
                            }
                            Dtype::Float64 => LLVMDoubleTypeInContext(self.ctx),
                            Dtype::BFloat16 => LLVMBFloatTypeInContext(self.ctx),
                            Dtype::Int128 | Dtype::UInt128 => LLVMInt128TypeInContext(self.ctx),
                            Dtype::Int256 | Dtype::UInt256 => LLVMIntTypeInContext(self.ctx, 256),
                            Dtype::UInt1
                            | Dtype::UInt2
                            | Dtype::UInt4
                            | Dtype::Float4E2M1Fn
                            | Dtype::Float6E2M3Fn
                            | Dtype::Float6E3M2Fn
                            | Dtype::Float8E8M0Fnu
                            | Dtype::Float8E3M4
                            | Dtype::Float8E4M3Fn
                            | Dtype::Float8E4M3Fnuz
                            | Dtype::Float8E5M2
                            | Dtype::Float8E5M2Fnuz => LLVMInt8TypeInContext(self.ctx),
                        };
                        if width == 1 {
                            lane
                        } else {
                            LLVMArrayType2(lane, width as u64)
                        }
                    }
                    TyKind::Struct(name, _) => {
                        let fields: Vec<LLVMTypeRef> = structs
                            .get(name.as_str())
                            .expect("struct in index")
                            .iter()
                            .map(|field| self.ty(structs, field))
                            .collect();
                        self.strukt(&fields)
                    }
                    other => panic!("no LLVM realization in this test for {other}"),
                }
            }
        }

        fn assert_agrees(&self, label: &str, llvm_ty: LLVMTypeRef, expected: &StructLayout) {
            unsafe {
                assert_eq!(
                    LLVMABISizeOfType(self.td, llvm_ty),
                    expected.layout.size,
                    "{label}: size"
                );
                assert_eq!(
                    u64::from(LLVMABIAlignmentOfType(self.td, llvm_ty)),
                    expected.layout.align,
                    "{label}: align"
                );
                for (index, offset) in expected.offsets.iter().enumerate() {
                    assert_eq!(
                        LLVMOffsetOfElement(self.td, llvm_ty, index as u32),
                        *offset,
                        "{label}: offset of field {index}"
                    );
                }
            }
        }
    }

    impl Drop for TargetData {
        fn drop(&mut self) {
            unsafe {
                LLVMDisposeTargetData(self.td);
                LLVMContextDispose(self.ctx);
            }
        }
    }

    /// Every exported runtime type and a representative checked-type matrix
    /// lay out identically under the shared layout engine and LLVM's own
    /// target data for the pinned data-layout string.
    #[test]
    fn pliron_layout_engine_agrees_with_llvm_target_data() {
        let triple = Triple::X86_64UnknownLinuxGnu;
        let target = NativeTarget::new(triple);
        let td = TargetData::new(triple);

        for spec in rt_abi::RT_TYPES {
            let expected = rt_abi::type_layout(spec, &target);
            td.assert_agrees(spec.name, td.rt_type(spec), &expected);
        }

        // The library structs (`Bool`, `Error`, ...) lay out from a
        // program's own declarations, as every native compilation's do.
        let program = r#"
def main() raises:
    var flag = True
    var error = Error("e")
    print(flag, error)
"#;
        let compiled = Compiler::default()
            .with_target(host_target())
            .compile_source(program, std::path::Path::new(FIXTURE_NAME))
            .expect("compiles");
        let (ctx, module) = compiled
            .module_at(ModuleStage::Concrete)
            .expect("elaborates");
        let mut structs: HashMap<String, Vec<Ty>> = HashMap::new();
        for (name, declaration) in struct_decls(&ctx, module).expect("the structs read") {
            let fields = declaration.fields(&ctx).into_iter().map(|(_, ty)| {
                export_type(&ctx, &ExportContext::default(), ty).expect("the field's type exports")
            });
            structs.insert(name, fields.collect());
        }
        structs.insert("Pair".to_string(), vec![Ty::int(), Ty::bool()]);
        structs.insert(
            "Outer".to_string(),
            vec![
                TyKind::Struct(SymbolRef::new("Pair"), vec![]).into(),
                Ty::bool(),
                Ty::float64(),
            ],
        );
        let mut index = StructFieldIndex::default();
        for (name, fields) in &structs {
            let fields = fields
                .iter()
                .map(|field| import_type(&ctx, field).expect("the field has a dialect type"));
            index.insert(name.clone(), fields.collect());
        }
        let cx = LayoutCx {
            target: &target,
            structs: &index,
        };
        let aggregate_cases: &[(&str, Vec<Ty>)] = &[
            ("bool_int_bool", vec![Ty::bool(), Ty::int(), Ty::bool()]),
            ("bool_bool_int", vec![Ty::bool(), Ty::bool(), Ty::int()]),
            ("empty", vec![]),
            (
                "mixed",
                vec![
                    Ty::float64(),
                    Ty::bool(),
                    Ty::string_literal_of("s"),
                    TyKind::Struct(SymbolRef::new("Outer"), vec![]).into(),
                ],
            ),
            (
                "simd_fields_lane_aligned",
                vec![
                    Ty::bool(),
                    canonical_simd_ty(Dtype::Int32, 4),
                    Ty::bool(),
                    canonical_simd_ty(Dtype::Float64, 2),
                    canonical_simd_ty(Dtype::Bool, 8),
                    canonical_simd_ty(Dtype::UInt8, 16),
                    canonical_simd_ty(Dtype::Int16, 1),
                ],
            ),
        ];
        for (label, fields) in aggregate_cases {
            let types = fields
                .iter()
                .map(|field| import_type(&ctx, field).expect("the field has a dialect type"))
                .collect::<Vec<_>>();
            let expected = cx.struct_layout(&ctx, &types).expect("layout");
            let llvm_ty = td.ty(&structs, &Ty::new(TyKind::Tuple(fields.clone())));
            td.assert_agrees(label, llvm_ty, &expected);
        }
        let scalar_cases = [
            canonical_simd_ty(Dtype::Int32, 4),
            canonical_simd_ty(Dtype::Bool, 8),
            canonical_simd_ty(Dtype::Float32, 16),
            canonical_simd_ty(Dtype::Int, 2),
            canonical_simd_ty(Dtype::Bool, 1),
            Ty::int(),
            Ty::uint(),
            Ty::bool(),
            Ty::float64(),
            Ty::string_literal_of("s"),
            Ty::error(),
            TyKind::Struct(SymbolRef::new("Outer"), vec![]).into(),
        ];
        for ty in scalar_cases {
            let imported = import_type(&ctx, &ty).expect("the type has a dialect type");
            let expected = cx.layout_of(&ctx, imported).expect("layout");
            let llvm_ty = td.ty(&structs, &ty);
            unsafe {
                assert_eq!(
                    LLVMABISizeOfType(td.td, llvm_ty),
                    expected.size,
                    "{ty}: size"
                );
                assert_eq!(
                    u64::from(LLVMABIAlignmentOfType(td.td, llvm_ty)),
                    expected.align,
                    "{ty}: align"
                );
            }
        }
    }

    /// The mechanical LLVM rendering of the runtime contract table.
    #[test]
    fn pliron_runtime_declarations_render_the_contract_table() {
        expect![[r"
            @mjrt_abi_version = external global i32
            declare i32 @mjrt_version()
            declare ptr @mjrt_alloc(i64, i64)
            declare void @mjrt_free(ptr)
            declare i32 @mjrt_pointer_status(ptr)
            declare void @mjrt_dealloc(ptr, i64, i64)
            declare void @mjrt_write_stdout(ptr, i64)
            declare i64 @mjrt_fmt_i64(i64, ptr)
            declare i64 @mjrt_fmt_u64(i64, ptr)
            declare i64 @mjrt_fmt_f64(double, ptr)
            declare i64 @mjrt_repr_string(ptr, i64, ptr)
            declare void @mjrt_trap(i32) noreturn
            declare void @mjrt_unhandled_error(ptr, i64) noreturn
            declare void @mjrt_abort(ptr, i64) noreturn
            declare void @mjrt_trace(i32, ptr, i64)
            declare void @mjrt_read_line(ptr)
        "]]
        .assert_eq(&mojito::backend::pliron::runtime_declarations());
    }

    /// The pinned data-layout string equals what the installed clang produces
    /// for the same triple, so `opt`, `clang`, and the layout engine agree.
    #[test]
    fn pliron_pinned_data_layout_matches_installed_clang() {
        let triple = Triple::X86_64UnknownLinuxGnu;
        let clang = ["clang-23", "clang"]
            .into_iter()
            .find(|candidate| {
                Command::new(candidate)
                    .arg("--version")
                    .output()
                    .is_ok_and(|out| out.status.success())
            })
            .expect("clang available (the pliron lane requires it)");
        let output = Command::new(clang)
            .args([
                &format!("--target={}", triple.name()),
                "-x",
                "c",
                "/dev/null",
                "-S",
                "-emit-llvm",
                "-o",
                "-",
            ])
            .output()
            .expect("clang runs");
        assert!(output.status.success());
        let text = String::from_utf8_lossy(&output.stdout);
        let line = text
            .lines()
            .find(|line| line.starts_with("target datalayout = "))
            .expect("clang output has a data-layout line");
        assert_eq!(
            line,
            format!("target datalayout = \"{}\"", triple.data_layout())
        );
    }

    /// The ported `sys::getHostCPUName` (`target/x86_host.rs`) names the
    /// host as the installed LLVM does, and the default CPU is that name
    /// when the pin's table has it.
    #[test]
    fn host_cpu_name_matches_installed_llvm() {
        // SAFETY: `LLVMGetHostCPUName` returns an owned C string, read once
        // and released with `LLVMDisposeMessage`.
        let llvm = unsafe {
            let message = LLVMGetHostCPUName();
            let name = CStr::from_ptr(message).to_string_lossy().into_owned();
            LLVMDisposeMessage(message);
            name
        };
        assert_eq!(host_cpu_name(), llvm);
        let expected = TargetCpu::parse(Some(&llvm), None).map_or("x86-64", |cpu| cpu.name());
        assert_eq!(TargetCpu::host().name(), expected);
    }

    /// Produced executables expose the inspectable ABI version symbol and no
    /// runtime symbols outside the contract table — checked over both a
    /// scalar executable and a Stage 3 executable that prints, allocates, and
    /// carries constant-pool strings (whose `mjstr_*` globals must stay
    /// private). Inspection only — the executables never run.
    #[test]
    fn pliron_executables_expose_only_specified_runtime_symbols() {
        const STAGE3_MAIN: &str = "\
def main():
    var s = \"symbols\"
    print(s, 42)
";
        for source in [EXE_MAIN, STAGE3_MAIN] {
            let compiler = Compiler::default().with_target(host_target());
            let compiled = compiler
                .compile_source(source, std::path::Path::new(FIXTURE_NAME))
                .expect("fixture compiles");
            let options = super::CompileOptions {
                entries: vec!["main".to_string()],
                sources: vec![(FIXTURE_NAME.to_string(), source.to_string())],
                target: host_target(),
                trace_lifecycle: false,
            };
            let mut module = super::compile_program(&compiled, &options)
                .unwrap_or_else(|error| panic!("{}", error.display_with_sources(&options.sources)));
            let dir = tempfile::tempdir().expect("tempdir");
            let exe = dir.path().join("abi_inspect");
            module
                .write_executable(&exe, super::OptLevel::O0, super::DebugInfo::Lines)
                .expect("exe emission");

            let nm = ["llvm-nm-23", "llvm-nm", "nm"]
                .into_iter()
                .find(|candidate| {
                    Command::new(candidate)
                        .arg("--version")
                        .output()
                        .is_ok_and(|out| out.status.success())
                })
                .expect("an nm tool available");
            let output = Command::new(nm).arg(&exe).output().expect("nm runs");
            assert!(output.status.success());
            let text = String::from_utf8_lossy(&output.stdout);
            let exported: Vec<(&str, &str)> = text
                .lines()
                .filter_map(|line| {
                    let mut parts = line.split_whitespace().rev();
                    let name = parts.next()?;
                    let kind = parts.next()?;
                    (kind.len() == 1 && kind.chars().all(|c| c.is_ascii_uppercase()))
                        .then_some((name, kind))
                })
                .collect();
            let globals: Vec<&str> = exported
                .iter()
                .filter(|(name, _)| name.starts_with("mjrt_"))
                .map(|(name, _)| *name)
                .collect();
            assert!(
                globals.contains(&rt_abi::ABI_VERSION_SYMBOL),
                "executable must expose {}: {globals:?}",
                rt_abi::ABI_VERSION_SYMBOL
            );
            assert!(globals.contains(&"mjrt_version"), "{globals:?}");
            let allowed: Vec<&str> = rt_abi::RT_SYMBOLS
                .iter()
                .map(|sig| sig.symbol)
                .chain(rt_abi::RT_DATA_SYMBOLS.iter().map(|(name, _)| *name))
                .collect();
            for symbol in &globals {
                assert!(
                    allowed.contains(symbol),
                    "unexpected runtime symbol {symbol} in the executable (contract table: {allowed:?})"
                );
            }
            // The constant pool is private linkage — never exported.
            for (name, _) in &exported {
                assert!(
                    !name.starts_with("mjstr_"),
                    "constant-pool global {name} leaked into the export surface"
                );
            }
        }
    }
}
