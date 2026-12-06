//! The generated native capability matrix (roadmap: native backend, Stage 5).
//!
//! Renders `conformance/pliron-capability.tsv`: one row per textual-MIR
//! instruction mnemonic, one per checked-type constructor spelling, and one
//! per exported runtime symbol. The instruction and type tables are
//! maintained here and mechanically pinned against the canonical schema
//! vocabulary ([`mojito_mir::mir::text::INSTRUCTION_MNEMONICS`],
//! [`mojito_mir::mir::text::TYPE_SPELLINGS`]) — a new MIR instruction or type
//! constructor fails the pin until it receives an explicit capability
//! decision — while the runtime section derives directly from the `rt_abi`
//! contract tables, `since` versions included.

use mojito_native::native::rt_abi::{MJRT_ABI_VERSION, RT_DATA_SYMBOLS, RT_SYMBOLS};
use mojito_types::types::ScalarKind;

/// Render the complete capability matrix in its canonical TSV form.
pub fn matrix() -> String {
    let mut out = String::from(
        "# Pliron native capability matrix (generated; schema-version 1).\n\
         # One row per capability subject:\n\
         #   section <TAB> subject <TAB> status <TAB> note\n\
         # section: instruction (textual-MIR mnemonic) |\n\
         #          type (checked-type constructor spelling) |\n\
         #          runtime (exported mojito-runtime symbol)\n\
         # status: supported | partial (the note states the lowered condition) |\n\
         #         unsupported (contextual rejection; the note names the gap)\n\
         # Regenerate: UPDATE_EXPECT=1 CARGO_WORKSPACE_DIR=$PWD \\\n\
         #   cargo nextest run --features backend-pliron capability_matrix\n",
    );
    for (subject, status, note) in INSTR_CAPABILITIES {
        push_row(&mut out, "instruction", subject, *status, note);
    }
    for (subject, status, note) in TYPE_CAPABILITIES {
        push_row(&mut out, "type", subject, *status, note);
    }
    for sig in RT_SYMBOLS {
        push_row(
            &mut out,
            "runtime",
            sig.symbol,
            CapabilityStatus::Supported,
            &format!("since=v{}", sig.since),
        );
    }
    for (symbol, _) in RT_DATA_SYMBOLS {
        push_row(
            &mut out,
            "runtime",
            symbol,
            CapabilityStatus::Supported,
            &format!("data symbol; current version {MJRT_ABI_VERSION}"),
        );
    }
    out
}

/// How completely the backend lowers one subject of the matrix.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CapabilityStatus {
    Supported,
    Partial,
    Unsupported,
}

impl CapabilityStatus {
    pub const fn spelling(self) -> &'static str {
        match self {
            Self::Supported => "supported",
            Self::Partial => "partial",
            Self::Unsupported => "unsupported",
        }
    }
}

/// Per-instruction capability, in
/// [`mojito_mir::mir::text::INSTRUCTION_MNEMONICS`] order (pinned by the
/// module tests).
///
/// `partial` rows state the lowered condition; a `supported` row may still
/// reject a malformed artifact (untyped registers, missing blocks) — those are
/// verifier-level anomalies, not capability gaps.
pub const INSTR_CAPABILITIES: &[(&str, CapabilityStatus, &str)] = &[
    (
        "loans.establish",
        CapabilityStatus::Unsupported,
        "`lower-lit` erases every lifetime marker; one that survives rejects",
    ),
    (
        "interiors.invalidate",
        CapabilityStatus::Unsupported,
        "`lower-lit` erases every lifetime marker; one that survives rejects",
    ),
    (
        "ref.make",
        CapabilityStatus::Unsupported,
        "`lower-memory`, which runs first, lowers it to its place's address; one that survives rejects",
    ),
    (
        "ref.read",
        CapabilityStatus::Unsupported,
        "`lower-memory`, which runs first, lowers it to a `pop.load`; one that survives rejects",
    ),
    (
        "value.copy",
        CapabilityStatus::Partial,
        "compiled `__copyinit__` only; raising or uncompiled copy constructors reject",
    ),
    (
        "value.move",
        CapabilityStatus::Unsupported,
        "the elaborator calls or erases every register move; one that survives rejects",
    ),
    (
        "value.rebind",
        CapabilityStatus::Unsupported,
        "the elaborator judges and erases every rebind; one that survives rejects",
    ),
    (
        "ref.write",
        CapabilityStatus::Unsupported,
        "`lower-memory`, which runs first, lowers it to a `pop.store`; one that survives rejects",
    ),
    (
        "closure.make",
        CapabilityStatus::Partial,
        "two-word `{invoke, env}` values over per-target thunks with frame-local records of the captured addresses",
    ),
    (
        "lifetime.keep_alive",
        CapabilityStatus::Unsupported,
        "`lower-lit` erases every lifetime marker; one that survives rejects",
    ),
    (
        "const",
        CapabilityStatus::Partial,
        "Int/Float/Bool/Str/DType/None (a numeric literal is zero-sized) and function references as two-word callable values",
    ),
    (
        "param_list.address",
        CapabilityStatus::Supported,
        "the address of the interned constant element image (`mjconst_<n>`)",
    ),
    (
        "store_to_mem",
        CapabilityStatus::Unsupported,
        "compile-time memory has no run-time form; only a lifted compile-time evaluation holds one",
    ),
    (
        "type.construct",
        CapabilityStatus::Unsupported,
        "monomorphization leaves no type parameter to construct; one that survives rejects",
    ),
    (
        "type.construct_expr",
        CapabilityStatus::Unsupported,
        "monomorphization leaves no type expression to construct; one that survives rejects",
    ),
    (
        "literal.materialize",
        CapabilityStatus::Partial,
        "`!kgen.simd` storage targets of any width (wrapping, VM-exact; a vector splats the converted lane); a run-time literal value converts from its i64/f64 storage; a constant exceeding that storage rejects",
    ),
    (
        "scalar.cast",
        CapabilityStatus::Unsupported,
        "`lower-lit` and the elaborator write it as the `__bool__` body it stands for; one that survives rejects",
    ),
    (
        "pointer.convert",
        CapabilityStatus::Supported,
        "a `Pointer`, its `!kgen.pointer`, and a `!lit.ref` are one `ptr`; the copy is the identity",
    ),
    (
        "pop",
        CapabilityStatus::Partial,
        "upstream's `pop` lane ops over SIMD or `index` registers (VM-exact per lane), `!kgen.string` reads, and `!kgen.dtype` code conversions; a `pop` over another register type, or an op bool lanes do not define, rejects",
    ),
    (
        "llvm.intrinsic",
        CapabilityStatus::Partial,
        "a call of the LLVM intrinsic itself for the `LlvmIntrinsic` subset, over SIMD or Bool registers or a register pack's literal struct; a name outside the subset rejects",
    ),
    (
        "external_call",
        CapabilityStatus::Partial,
        "a C call of an allowlisted libc callee (`mojito_types::ffi::CALLEES`), integer operands and results resized to their C widths; another callee or argument count rejects",
    ),
    (
        "atomic",
        CapabilityStatus::Partial,
        "LLVM's atomic load, store, atomicrmw, cmpxchg, and fence over an integer, float, or pointer element; `unordered` lowers monotonic and a weak cmpxchg strong; an element of another type rejects",
    ),
    (
        "is_run_in_comptime_interpreter",
        CapabilityStatus::Supported,
        "the constant `false`: compiled code never runs in the comptime interpreter",
    ),
    (
        "kgen.source_loc",
        CapabilityStatus::Unsupported,
        "`source_locations` folds every site to its constants after inlining; one that survives rejects",
    ),
    (
        "var.use",
        CapabilityStatus::Unsupported,
        "`lower-memory`, which runs first, lowers it to a `pop.load`, the slot's address, or its constructor's call; one that survives rejects",
    ),
    (
        "var.declare",
        CapabilityStatus::Unsupported,
        "`lower-memory`, which runs first, lowers it to the slot's `pop.stack_allocation`; one that survives rejects",
    ),
    (
        "place.move",
        CapabilityStatus::Unsupported,
        "`lower-memory`, which runs first, lowers it to a `pop.load` of the place's address; one that survives rejects",
    ),
    (
        "var.store",
        CapabilityStatus::Unsupported,
        "`lower-memory`, which runs first, lowers it to a `pop.store`; one that survives rejects",
    ),
    (
        "unary",
        CapabilityStatus::Partial,
        "checked scalar operand types",
    ),
    (
        "binary",
        CapabilityStatus::Partial,
        "checked scalar operand types plus pointer `+` element arithmetic; nominal left operands monomorphize to operator-method calls; other forms reject",
    ),
    (
        "call",
        CapabilityStatus::Partial,
        "positional and keyword arguments (including `mut`/`ref` places) with constant defaults, plus conversion-dunder rewrites, and the `Pointer` allocation family; value param-args reject",
    ),
    (
        "call.indirect",
        CapabilityStatus::Partial,
        "contract-bound positional and keyword arguments through `{invoke, env}` values, raising contracts included; variadic/keyword-variadic contracts, defaulted arguments, reference returns, and generic callable values reject; a struct callee is a verifier error, its call being a `__call__` method call",
    ),
    (
        "call.method",
        CapabilityStatus::Partial,
        "positional and keyword contracts on compiled targets, the scalar `__floor__`/`__ceil__`/`__trunc__` intrinsics, the `Writer.write`/`write_to` display dispatches, and the String struct-to-literal bridge; a reference-returning `__next__`'s copy adapter copies the referent out by the `__copyinit__` it names, as a `for` loop's raising `__next__` call does",
    ),
    (
        "pointer.take",
        CapabilityStatus::Unsupported,
        "`lower-lit` makes it a `ref.read` through an untracked `!lit.ref`; one that survives rejects",
    ),
    (
        "pointer.destroy",
        CapabilityStatus::Unsupported,
        "`lower-lit` makes it a `ref.read` and its destructor's call; one that survives rejects",
    ),
    (
        "field.get",
        CapabilityStatus::Partial,
        "layoutable base aggregates",
    ),
    (
        "index.get",
        CapabilityStatus::Unsupported,
        "elaboration names every subscript as the call of its accessor, and a literal struct's element read is `struct.extract`; one that survives rejects",
    ),
    (
        "index.multi",
        CapabilityStatus::Supported,
        "variadic `__getitem__` dispatch with index actuals, a slice literal's constructed value among them, positional or keyword",
    ),
    (
        "index.multi_set",
        CapabilityStatus::Supported,
        "`__setitem__` dispatch with the keyword or trailing-positional value slot and `mut self` write-back",
    ),
    (
        "place.store",
        CapabilityStatus::Unsupported,
        "`lower-memory`, which runs first, lowers it to a `pop.store` to the place's address; one that survives rejects",
    ),
    (
        "place.store_ref",
        CapabilityStatus::Unsupported,
        "`lower-memory`, which runs first, lowers it to a `pop.store` of the reference; one that survives rejects",
    ),
    (
        "place.load",
        CapabilityStatus::Unsupported,
        "`lower-memory`, which runs first, lowers it to a `pop.load` of the place's address; one that survives rejects",
    ),
    (
        "tuple.make",
        CapabilityStatus::Supported,
        "typed element lists; variadic call sites build packs by relocation",
    ),
    (
        "struct.create",
        CapabilityStatus::Supported,
        "the struct's storage built from its field values; a literal struct's from its elements, a `!lit.ref.pack`'s one address per element, the `!kgen.struct` of pointers upstream lowers it to",
    ),
    (
        "array.create",
        CapabilityStatus::Supported,
        "the `!pop.array` storage built from its element values",
    ),
    (
        "lit.ref.pack.create",
        CapabilityStatus::Unsupported,
        "lower-lit makes it a `struct.create`; one that survives rejects",
    ),
    (
        "kgen.struct.load_indirect",
        CapabilityStatus::Unsupported,
        "the elaborator spreads every pack load; one that survives rejects",
    ),
    (
        "struct.extract",
        CapabilityStatus::Partial,
        "a closed constant index (the elaborator closes a parametric one), the element read at its composed offset; an unclosed index rejects",
    ),
    (
        "array.repeat",
        CapabilityStatus::Supported,
        "fresh `!pop.array` storage holding the value at every element's stride",
    ),
    (
        "array.get",
        CapabilityStatus::Partial,
        "a closed constant index (the elaborator closes a parametric one), the element read at its stride; an unclosed index rejects",
    ),
    (
        "array.replace",
        CapabilityStatus::Partial,
        "a closed constant index, a fresh copy of the storage with the element stored at its stride; an unclosed index rejects",
    ),
    (
        "array.gep",
        CapabilityStatus::Supported,
        "the element's address at its stride from the array's `ptr`; no load, no bound check",
    ),
    (
        "pop.stack_allocation",
        CapabilityStatus::Supported,
        "entry storage for one value of the pointee, hoisted to the function's entry",
    ),
    (
        "kgen.struct.gep",
        CapabilityStatus::Supported,
        "the field's address at its offset in the struct's normative layout; no load",
    ),
    (
        "pop.load",
        CapabilityStatus::Partial,
        "typed result registers; a by-address read of an aggregate copies its bytes",
    ),
    (
        "pop.store",
        CapabilityStatus::Partial,
        "typed value registers; a store through an error allocation's address stages the raise as an `MjError`",
    ),
    (
        "pop.variant.bitcast",
        CapabilityStatus::Supported,
        "the payload's address at the normative Variant layout's payload offset; no tag check",
    ),
    (
        "pop.variant.discr_gep",
        CapabilityStatus::Supported,
        "the `u32` tag's address at offset 0 of the normative Variant layout",
    ),
    (
        "variant.make",
        CapabilityStatus::Supported,
        "tagged aggregate construction over the normative Variant layout",
    ),
    (
        "variant.is",
        CapabilityStatus::Supported,
        "checked tag comparison",
    ),
    (
        "variant.tag",
        CapabilityStatus::Supported,
        "the active alternative's discriminant widened to `Int`",
    ),
    (
        "variant.get",
        CapabilityStatus::Supported,
        "checked payload projection",
    ),
    (
        "variant.take",
        CapabilityStatus::Supported,
        "consuming payload extraction, whatever the tag",
    ),
    (
        "variant.copy",
        CapabilityStatus::Supported,
        "fresh storage holding the alternative, its payload copied in place by the `__copyinit__` named, or bytewise where none is",
    ),
    (
        "simd.make",
        CapabilityStatus::Supported,
        "width-1 scalar aliases; multi-lane values assemble a fixed vector (insertelement/splat) with VM-exact lane conversion into lane-aligned storage",
    ),
    (
        "simd.cast",
        CapabilityStatus::Partial,
        "vector int rewrap and f64-mediated float conversion; float-to-int converts the whole vector inside the exactly-convertible range and saturates at i128 lane by lane outside it; bool casts reject in the checker",
    ),
    (
        "simd.bitcast",
        CapabilityStatus::Supported,
        "the operand's bits reinterpreted as the target type of the same total width, one LLVM `bitcast` over the compute types (a `bool` lane is an `i1`), so it matches the VM's `simd_bitcast` bit for bit",
    ),
    (
        "simd.shuffle",
        CapabilityStatus::Supported,
        "one shufflevector per compile-time mask (a one-lane mask extracts the scalar)",
    ),
    (
        "simd.select",
        CapabilityStatus::Supported,
        "one `select` over the `<N x i1>` mask, or the `i1` of a width-one mask",
    ),
    (
        "simd.extract",
        CapabilityStatus::Supported,
        "one `extractelement` behind the lane-index guard (a width-one vector is its lane)",
    ),
    (
        "simd.insert",
        CapabilityStatus::Supported,
        "one `insertelement` behind the lane-index guard (a width-one vector is the new lane)",
    ),
    (
        "simd.reduce",
        CapabilityStatus::Supported,
        "`llvm.vector.reduce.and`/`or` over integer or bool lanes (a width-one vector is its lane)",
    ),
    (
        "try",
        CapabilityStatus::Supported,
        "lowered to LLVM blocks as `LowerControlFlow` lowers `lit.try`, with cleanup drops and finally dispatch",
    ),
    (
        "if",
        CapabilityStatus::Supported,
        "lowered to LLVM blocks as `LowerControlFlow` lowers `hlcf.if`: a conditional branch into its regions, its results arguments of the block after it",
    ),
    (
        "loop",
        CapabilityStatus::Supported,
        "lowered to LLVM blocks as `LowerControlFlow` lowers `hlcf.loop`: its arguments and results block arguments, a break or continue crossing `finally` regions through the pending-outcome dispatch",
    ),
    (
        "comptime.if",
        CapabilityStatus::Unsupported,
        "the elaborator decides it; concrete MIR carries none",
    ),
    (
        "comptime.for",
        CapabilityStatus::Unsupported,
        "the elaborator decides it; concrete MIR carries none",
    ),
    (
        "comptime.assert",
        CapabilityStatus::Unsupported,
        "the elaborator judges it; concrete MIR carries none",
    ),
    (
        "match",
        CapabilityStatus::Supported,
        "lowered to LLVM blocks as `LowerControlFlow` lowers `hlcf.match`: each case a block entered with its arguments, its results arguments of the block after it",
    ),
    (
        "drop.reg",
        CapabilityStatus::Unsupported,
        "the elaborator writes every drop as its parts' destructor calls; concrete MIR carries none",
    ),
    (
        "drop.var",
        CapabilityStatus::Unsupported,
        "the elaborator writes every drop as its parts' destructor calls; concrete MIR carries none",
    ),
    (
        "consume.var",
        CapabilityStatus::Unsupported,
        "`lower-lit` erases every lifetime marker; one that survives rejects",
    ),
    (
        "drop.place",
        CapabilityStatus::Unsupported,
        "the elaborator writes every drop as its parts' destructor calls; concrete MIR carries none",
    ),
    (
        "ownership.mark_initialized",
        CapabilityStatus::Unsupported,
        "`lower-lit` erases every lifetime marker; one that survives rejects",
    ),
    (
        "ownership.mark_destroyed",
        CapabilityStatus::Unsupported,
        "`lower-lit` erases every lifetime marker; one that survives rejects",
    ),
    (
        "unsupported",
        CapabilityStatus::Unsupported,
        "explicit lowering marker; rejects by definition",
    ),
];

/// Per-type-constructor capability, in [`mojito_mir::mir::text::TYPE_SPELLINGS`]
/// order (pinned by the module tests).
pub const TYPE_CAPABILITIES: &[(&str, CapabilityStatus, &str)] = &[
    (
        ScalarKind::Int.name(),
        CapabilityStatus::Supported,
        "signless i64",
    ),
    (
        ScalarKind::UInt.name(),
        CapabilityStatus::Supported,
        "signless i64; unsigned operator selection",
    ),
    (ScalarKind::Bool.name(), CapabilityStatus::Supported, "i1"),
    (
        ScalarKind::StringLiteral.name(),
        CapabilityStatus::Supported,
        "zero-sized; its readers intern the text its type carries",
    ),
    (
        ScalarKind::Float64.name(),
        CapabilityStatus::Supported,
        "f64",
    ),
    ("None", CapabilityStatus::Supported, "zero-sized"),
    (
        "Never",
        CapabilityStatus::Unsupported,
        "uninhabited; no lowering",
    ),
    (
        ScalarKind::IntLiteral.name(),
        CapabilityStatus::Supported,
        "zero-sized; its readers convert the number its type carries",
    ),
    (
        ScalarKind::FloatLiteral.name(),
        CapabilityStatus::Supported,
        "zero-sized; its readers convert the number its type carries",
    ),
    (
        "Infer",
        CapabilityStatus::Unsupported,
        "checker-internal; must not reach verified MIR",
    ),
    (
        "func",
        CapabilityStatus::Partial,
        "two-word `{invoke, env}` value; the environment record is frame-local",
    ),
    (
        "generic_func",
        CapabilityStatus::Unsupported,
        "semantic-only; Stage 5 monomorphization target",
    ),
    ("overload", CapabilityStatus::Unsupported, "semantic-only"),
    (
        "param",
        CapabilityStatus::Unsupported,
        "monomorphization substitutes receiver-bound instances; a residual parameter is a contextual rejection",
    ),
    (
        "assoc",
        CapabilityStatus::Unsupported,
        "semantic-only; Stage 5 monomorphization target",
    ),
    (
        "dependent_parameter",
        CapabilityStatus::Unsupported,
        "semantic-only; Stage 5 monomorphization target",
    ),
    ("Self", CapabilityStatus::Unsupported, "semantic-only"),
    (
        "struct_type",
        CapabilityStatus::Partial,
        "concrete field layouts only",
    ),
    (
        "simd",
        CapabilityStatus::Supported,
        "width-1 scalar aliases; multi-lane values compute as LLVM fixed vectors (arithmetic, masked shifts, floor div/mod, comparisons, select, casts, to_bits, shuffle, extract, llvm.vector.reduce.and/or reductions) over lane-aligned aggregate storage with Bool lanes packed as bits; lane writes and formatting go lane-wise",
    ),
    (
        "comptime_list",
        CapabilityStatus::Unsupported,
        "CTFE bridge; no runtime values",
    ),
    (
        "tuple",
        CapabilityStatus::Partial,
        "concrete element layouts only",
    ),
    (
        "pop_array",
        CapabilityStatus::Partial,
        "concrete element layouts only",
    ),
    (
        "runtime_pack",
        CapabilityStatus::Partial,
        "concrete element layouts only",
    ),
    (
        "variadic_pack",
        CapabilityStatus::Partial,
        "monomorphization reifies call-site arities into concrete runtime packs; unspecialized packs never reach lowering",
    ),
    (
        "variant",
        CapabilityStatus::Supported,
        "normative tag/payload layout with dynamic active-payload destruction",
    ),
    (
        "pointer",
        CapabilityStatus::Supported,
        "one opaque pointer; element layouts checked at use sites",
    ),
    (
        "kgen_pointer",
        CapabilityStatus::Supported,
        "one opaque pointer, the address a `Pointer` wraps",
    ),
    (
        "ref",
        CapabilityStatus::Supported,
        "one opaque address: a place's, or the one a `Pointer` is built from",
    ),
];

#[allow(
    clippy::format_push_string,
    reason = "TODO: write! into the buffer instead"
)]
fn push_row(out: &mut String, section: &str, subject: &str, status: CapabilityStatus, note: &str) {
    out.push_str(&format!(
        "{section}\t{subject}\t{status}\t{note}\n",
        status = status.spelling()
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_mir::mir::text::{INSTRUCTION_MNEMONICS, TYPE_SPELLINGS};

    /// A new MIR instruction must receive an explicit capability decision.
    #[test]
    fn pliron_instr_capabilities_cover_the_instruction_vocabulary() {
        let subjects: Vec<&str> = INSTR_CAPABILITIES
            .iter()
            .map(|(subject, _, _)| *subject)
            .collect();
        assert_eq!(
            subjects, INSTRUCTION_MNEMONICS,
            "instruction capability rows must match the canonical mnemonic \
             inventory exactly (same members, same order)"
        );
    }

    /// A new checked-type constructor must receive an explicit capability
    /// decision.
    #[test]
    fn pliron_type_capabilities_cover_the_type_vocabulary() {
        let subjects: Vec<&str> = TYPE_CAPABILITIES
            .iter()
            .map(|(subject, _, _)| *subject)
            .collect();
        assert_eq!(
            subjects, TYPE_SPELLINGS,
            "type capability rows must match the canonical spelling \
             inventory exactly (same members, same order)"
        );
    }
}
