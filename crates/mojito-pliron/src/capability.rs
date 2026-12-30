//! The generated native capability matrix (roadmap: native backend, Stage 5).
//!
//! Renders `conformance/pliron-capability.tsv`: one row per op the dialects
//! register, one per checked-type constructor spelling, and one per exported
//! runtime symbol. The op and type tables are maintained here, the first
//! pinned against the dialects' op registry
//! ([`mojito_dialect::inventory::DIALECT_OPS`]) — a new op fails the pin
//! until it receives an explicit capability decision — while the runtime
//! section derives directly from the `rt_abi` contract tables, `since`
//! versions included.

use mojito_dialect::named_types::ScalarKind;
use mojito_native::native::rt_abi::{MJRT_ABI_VERSION, RT_DATA_SYMBOLS, RT_SYMBOLS};

/// Render the complete capability matrix in its canonical TSV form.
pub fn matrix() -> String {
    let mut out = String::from(
        "# Pliron native capability matrix (generated; schema-version 2).\n\
         # One row per capability subject:\n\
         #   section <TAB> subject <TAB> status <TAB> note\n\
         # section: op (registered dialect op) |\n\
         #          type (checked-type constructor spelling) |\n\
         #          runtime (exported mojito-runtime symbol)\n\
         # status: supported | partial (the note states the lowered condition) |\n\
         #         unsupported (contextual rejection; the note names the gap)\n\
         # Regenerate: UPDATE_EXPECT=1 CARGO_WORKSPACE_DIR=$PWD \\\n\
         #   cargo nextest run --features backend-pliron capability_matrix\n",
    );
    for (subject, status, note) in OP_CAPABILITIES {
        push_row(&mut out, "op", subject, *status, note);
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

/// Per-op capability: one row per op the dialects register, in the order of
/// [`mojito_dialect::inventory::DIALECT_OPS`] (pinned by the module tests).
///
/// `partial` rows state the lowered condition; a `supported` row may still
/// reject a malformed module, a verifier-level anomaly and no capability gap.
pub const OP_CAPABILITIES: &[(&str, CapabilityStatus, &str)] = &[
    (
        "builtin.module",
        CapabilityStatus::Supported,
        "the module itself, which stays",
    ),
    ("kgen.generator", CapabilityStatus::Unsupported, ELABORATED),
    (
        "kgen.func",
        CapabilityStatus::Supported,
        "an `llvm.func` by the function's native signature",
    ),
    (
        "kgen.extern_generator",
        CapabilityStatus::Unsupported,
        ELABORATED,
    ),
    (
        "hlcf.return",
        CapabilityStatus::Supported,
        "the native return: a scalar, an sret or outcome store, or nothing",
    ),
    ("lit.trait_decl", CapabilityStatus::Supported, TYPE_SYMBOL),
    ("lit.fn", CapabilityStatus::Supported, TYPE_SYMBOL),
    ("lit.struct_decl", CapabilityStatus::Supported, TYPE_SYMBOL),
    ("lit.struct_field", CapabilityStatus::Supported, TYPE_SYMBOL),
    ("lit.alias_decl", CapabilityStatus::Supported, TYPE_SYMBOL),
    ("kgen.conformance", CapabilityStatus::Supported, TYPE_SYMBOL),
    ("kgen.witness", CapabilityStatus::Supported, TYPE_SYMBOL),
    (
        "hlcf.if",
        CapabilityStatus::Supported,
        "a conditional branch into its regions, its results arguments of the block after it",
    ),
    (
        "hlcf.if_elifcond_yield",
        CapabilityStatus::Supported,
        "a conditional branch to its arm or to the next condition",
    ),
    ("hlcf.yield", CapabilityStatus::Supported, BRANCH),
    (
        "hlcf.loop",
        CapabilityStatus::Supported,
        "a branch into its body, its arguments and results block arguments",
    ),
    ("hlcf.break", CapabilityStatus::Supported, BRANCH),
    ("hlcf.continue", CapabilityStatus::Supported, BRANCH),
    (
        "hlcf.match",
        CapabilityStatus::Supported,
        "a branch into its first case, each case a block entered with its arguments",
    ),
    ("hlcf.match_next", CapabilityStatus::Supported, BRANCH),
    ("hlcf.match_complete", CapabilityStatus::Supported, BRANCH),
    (
        "hlcf.comptime_if",
        CapabilityStatus::Unsupported,
        ELABORATED,
    ),
    (
        "hlcf.comptime_yield",
        CapabilityStatus::Unsupported,
        ELABORATED,
    ),
    (
        "hlcf.comptime_for",
        CapabilityStatus::Unsupported,
        ELABORATED,
    ),
    (
        "hlcf.comptime_for_break",
        CapabilityStatus::Unsupported,
        ELABORATED,
    ),
    (
        "hlcf.comptime_for_continue",
        CapabilityStatus::Unsupported,
        ELABORATED,
    ),
    (
        "hlcf.unreachable",
        CapabilityStatus::Supported,
        "`llvm.trap` then `llvm.unreachable`",
    ),
    (
        "lit.try",
        CapabilityStatus::Supported,
        "a branch into its body, each handler a block its raises enter",
    ),
    ("lit.try_yield", CapabilityStatus::Supported, BRANCH),
    ("lit.try_raise", CapabilityStatus::Supported, BRANCH),
    (
        "lit.error_return",
        CapabilityStatus::Partial,
        "the function's error slot returned through its tagged outcome; a typed error with fields rejects (R2093)",
    ),
    (
        "kgen.call",
        CapabilityStatus::Partial,
        "a direct `llvm.call` by its callee's native signature, a raising one's outcome branched on; a callee the module does not define, and a raise edge into the slot of a typed error with fields (R2093), reject",
    ),
    (
        "kgen.call_indirect",
        CapabilityStatus::Partial,
        "an `llvm.call` through the `{invoke, env}` value by its contract; a generic callable value rejects",
    ),
    ("kgen.call_param", CapabilityStatus::Unsupported, ELABORATED),
    (
        "mojito.call_method",
        CapabilityStatus::Unsupported,
        ELABORATED,
    ),
    (
        "kgen.param_constant",
        CapabilityStatus::Partial,
        "scalars, `DType`s, strings, pointers, aggregates, and function references; a zero-sized value, a numeric literal included, is an `llvm.undef` empty struct; an open value rejects",
    ),
    (
        "mojito.literal_materialize",
        CapabilityStatus::Unsupported,
        "canonicalization folds it over the literal its type carries; one that survives rejects",
    ),
    (
        "mojito.store_to_mem",
        CapabilityStatus::Unsupported,
        "compile-time memory has no run-time form; only a lifted compile-time evaluation holds one",
    ),
    (
        "kgen.is_run_in_comptime_interpreter",
        CapabilityStatus::Supported,
        "the constant `false`: compiled code never runs in the comptime interpreter",
    ),
    (
        "kgen.source_loc",
        CapabilityStatus::Supported,
        "the constants of the site its inline count names, or of the outermost",
    ),
    (
        "pop.stack_allocation",
        CapabilityStatus::Partial,
        "entry storage for one value of its element; storage outside the generic address space rejects",
    ),
    (
        "pop.stack_alloc_lifetime_start",
        CapabilityStatus::Partial,
        LIFETIME_MARKER,
    ),
    (
        "pop.stack_alloc_lifetime_end",
        CapabilityStatus::Partial,
        LIFETIME_MARKER,
    ),
    (
        "pop.load",
        CapabilityStatus::Partial,
        "a scalar loaded or an aggregate's bytes copied, atomic when it carries an ordering; an atomic element that is no integer, float, or pointer rejects",
    ),
    (
        "pop.store",
        CapabilityStatus::Partial,
        "a scalar stored or an aggregate's bytes copied, atomic when it carries an ordering; an atomic element that is no integer, float, or pointer rejects",
    ),
    (
        "kgen.struct_gep",
        CapabilityStatus::Supported,
        "the field's address at its offset in the struct's normative layout; no load",
    ),
    (
        "pop.array_gep",
        CapabilityStatus::Supported,
        "the element's address at its stride from the array's `ptr`; no load, no bound check",
    ),
    ("pop.pointer_bitcast", CapabilityStatus::Supported, RETYPED),
    (
        "pop.global_constant",
        CapabilityStatus::Supported,
        "the address of a read-only global holding its value's image",
    ),
    (
        "pop.variant_bitcast",
        CapabilityStatus::Supported,
        "the payload's address at the normative Variant layout's payload offset; no tag check",
    ),
    (
        "pop.variant_discr_gep",
        CapabilityStatus::Unsupported,
        "no concrete program holds one; one that survives rejects",
    ),
    (
        "mojito.variant_tag",
        CapabilityStatus::Supported,
        "the active alternative's discriminant widened to `Int`",
    ),
    (
        "kgen.variant_create",
        CapabilityStatus::Partial,
        "tagged storage over the normative Variant layout; a payload moved by a raising constructor rejects",
    ),
    (
        "kgen.variant_is",
        CapabilityStatus::Supported,
        "one tag comparison",
    ),
    (
        "kgen.variant_get",
        CapabilityStatus::Supported,
        "the payload read behind a tag check that traps",
    ),
    (
        "mojito.variant_take",
        CapabilityStatus::Supported,
        "the payload read whatever the tag",
    ),
    (
        "mojito.variant_copy",
        CapabilityStatus::Partial,
        "fresh storage holding the alternative, its payload copied by the `__copyinit__` named, or bytewise where none is; a raising or undefined constructor rejects",
    ),
    ("lit.ref_to_pointer", CapabilityStatus::Supported, RETYPED),
    (
        "mojito.pointer_convert",
        CapabilityStatus::Supported,
        RETYPED,
    ),
    (
        "kgen.struct_create",
        CapabilityStatus::Supported,
        "the struct's storage built from its field values; a register-passable struct of one field is that field",
    ),
    (
        "kgen.struct_extract",
        CapabilityStatus::Supported,
        "the element read at its offset in the literal struct",
    ),
    (
        "kgen.struct_concat",
        CapabilityStatus::Unsupported,
        ELABORATED,
    ),
    (
        "kgen.struct_load_indirect",
        CapabilityStatus::Unsupported,
        ELABORATED,
    ),
    (
        "mojito.field_get",
        CapabilityStatus::Supported,
        "the named field read at its offset in the struct's normative layout",
    ),
    (
        "mojito.closure_make",
        CapabilityStatus::Supported,
        "a two-word `{invoke, env}` value over its per-target thunk, its environment a frame-local record of the captured addresses",
    ),
    ("pop.add", CapabilityStatus::Partial, LANES),
    ("pop.sub", CapabilityStatus::Partial, LANES),
    ("pop.mul", CapabilityStatus::Partial, LANES),
    ("pop.div", CapabilityStatus::Partial, LANES),
    ("pop.floordiv", CapabilityStatus::Partial, LANES),
    ("pop.shl", CapabilityStatus::Partial, SHIFT_LANES),
    ("pop.shr", CapabilityStatus::Partial, SHIFT_LANES),
    ("pop.simd_and", CapabilityStatus::Partial, INTEGER_LANES),
    ("pop.simd_or", CapabilityStatus::Partial, INTEGER_LANES),
    ("pop.simd_xor", CapabilityStatus::Partial, INTEGER_LANES),
    (
        "pop.cmp",
        CapabilityStatus::Partial,
        "one `icmp` or `fcmp`, a vector of flags over multi-lane lanes; an ordering of `DType`s or addresses rejects",
    ),
    (
        "pop.neg",
        CapabilityStatus::Partial,
        "signed integer and float lanes; other lanes reject",
    ),
    ("pop.rem", CapabilityStatus::Partial, LANE_FUNCTION),
    ("pop.abs", CapabilityStatus::Partial, LANE_FUNCTION),
    ("pop.round", CapabilityStatus::Partial, LANE_FUNCTION),
    ("pop.floor", CapabilityStatus::Partial, LANE_FUNCTION),
    ("pop.ceil", CapabilityStatus::Partial, LANE_FUNCTION),
    ("pop.trunc", CapabilityStatus::Partial, LANE_FUNCTION),
    ("pop.fma", CapabilityStatus::Partial, LANE_FUNCTION),
    ("pop.max", CapabilityStatus::Partial, LANE_ORDER),
    ("pop.min", CapabilityStatus::Partial, LANE_ORDER),
    ("pop.string_size", CapabilityStatus::Supported, STRING_FIELD),
    (
        "pop.string_address",
        CapabilityStatus::Supported,
        STRING_FIELD,
    ),
    ("pop.dtype_to_ui8", CapabilityStatus::Supported, IDENTITY),
    ("pop.dtype_from_ui8", CapabilityStatus::Supported, IDENTITY),
    (
        "pop.pointer_to_index",
        CapabilityStatus::Supported,
        "the address as an `i64`",
    ),
    (
        "pop.offset",
        CapabilityStatus::Supported,
        "the address `index` elements on, checked before its first use by `guard-pointer-offsets`",
    ),
    ("pop.cast_to_builtin", CapabilityStatus::Supported, IDENTITY),
    (
        "pop.cast_from_builtin",
        CapabilityStatus::Supported,
        IDENTITY,
    ),
    (
        "pop.select",
        CapabilityStatus::Supported,
        "one `select` of two scalars, or of two aggregates' addresses whose chosen bytes are copied",
    ),
    ("index.add", CapabilityStatus::Supported, INDEX),
    ("index.sub", CapabilityStatus::Supported, INDEX),
    ("index.mul", CapabilityStatus::Supported, INDEX),
    (
        "index.divs",
        CapabilityStatus::Supported,
        "the signless `i64` op behind a zero-divisor trap",
    ),
    (
        "index.floordivs",
        CapabilityStatus::Supported,
        "the signless `i64` floor division behind a zero-divisor trap",
    ),
    ("index.and", CapabilityStatus::Supported, INDEX),
    ("index.shrs", CapabilityStatus::Supported, INDEX),
    ("index.cmp", CapabilityStatus::Supported, INDEX),
    (
        "mojito.not",
        CapabilityStatus::Supported,
        "the condition `xor` true",
    ),
    (
        "mojito.operator_call",
        CapabilityStatus::Unsupported,
        ELABORATED,
    ),
    (
        "mojito.scalar_truth",
        CapabilityStatus::Unsupported,
        LIT_LOWERED,
    ),
    (
        "mojito.value_copy",
        CapabilityStatus::Unsupported,
        ELABORATED,
    ),
    (
        "mojito.value_move",
        CapabilityStatus::Unsupported,
        ELABORATED,
    ),
    ("mojito.drop_reg", CapabilityStatus::Unsupported, ELABORATED),
    (
        "pop.array_create",
        CapabilityStatus::Supported,
        "the `!pop.array` storage built from its element values",
    ),
    (
        "pop.array_repeat",
        CapabilityStatus::Supported,
        "fresh `!pop.array` storage holding the value at every element's stride",
    ),
    (
        "pop.array_get",
        CapabilityStatus::Supported,
        "the element read at its stride",
    ),
    (
        "pop.array_replace",
        CapabilityStatus::Supported,
        "a fresh copy of the storage with the element stored at its stride",
    ),
    (
        "kgen.rebind",
        CapabilityStatus::Unsupported,
        "the elaborator judges and erases it; one that survives rejects",
    ),
    (
        "kgen.param_assert",
        CapabilityStatus::Unsupported,
        "the elaborator judges and erases it; one that survives rejects",
    ),
    (
        "pop.simd_splat",
        CapabilityStatus::Supported,
        "the lane itself at width one, else every lane of a fixed vector stored lane-aligned",
    ),
    (
        "pop.cast",
        CapabilityStatus::Partial,
        "integer lanes resized, float ones converted through `f64`, and a float to an integer truncated, saturating at `i128`; address lanes reject",
    ),
    (
        "pop.bitcast",
        CapabilityStatus::Supported,
        "the operand's bits as the result type of the same total width",
    ),
    (
        "pop.simd_shuffle",
        CapabilityStatus::Supported,
        "one shufflevector per compile-time mask (a one-lane mask extracts the scalar)",
    ),
    (
        "pop.simd_select",
        CapabilityStatus::Supported,
        "one `select` over the `<N x i1>` mask, or the `i1` of a width-one mask",
    ),
    (
        "pop.simd_extractelement",
        CapabilityStatus::Supported,
        "one `extractelement` behind the lane-index guard (a width-one vector is its lane)",
    ),
    (
        "pop.simd_insertelement",
        CapabilityStatus::Supported,
        "one `insertelement` behind the lane-index guard (a width-one vector is the new lane)",
    ),
    (
        "pop.simd_reduce_and",
        CapabilityStatus::Supported,
        REDUCTION,
    ),
    ("pop.simd_reduce_or", CapabilityStatus::Supported, REDUCTION),
    ("pop.atomic_rmw", CapabilityStatus::Partial, ATOMIC),
    ("pop.atomic_cmpxchg", CapabilityStatus::Partial, ATOMIC),
    ("pop.fence", CapabilityStatus::Supported, "LLVM's own"),
    (
        "pop.external_call",
        CapabilityStatus::Partial,
        "a C call of an allowlisted libc callee (`mojito_dialect::ffi::CALLEES`), integer operands and results resized to their C widths; another callee or argument count rejects",
    ),
    (
        "pop.call_llvm_intrinsic",
        CapabilityStatus::Partial,
        "a call of the LLVM intrinsic itself for the `LlvmIntrinsic` subset; a name outside it rejects",
    ),
    (
        "mojito.unrealized_conversion_cast",
        CapabilityStatus::Supported,
        "`reconcile-unrealized-casts` erases it, once every reader has converted",
    ),
    (
        "mojito.trap_if",
        CapabilityStatus::Supported,
        "a conditional branch to the function's `mjrt_trap` block for its category",
    ),
    ("lit.var_decl", CapabilityStatus::Unsupported, LIT_LOWERED),
    (
        "mojito.var_declare",
        CapabilityStatus::Unsupported,
        LIT_LOWERED,
    ),
    ("lit.ref_load", CapabilityStatus::Unsupported, LIT_LOWERED),
    (
        "lit.load_consume",
        CapabilityStatus::Unsupported,
        LIT_LOWERED,
    ),
    ("lit.ref_store", CapabilityStatus::Unsupported, LIT_LOWERED),
    (
        "lit.ref_struct_ger",
        CapabilityStatus::Unsupported,
        LIT_LOWERED,
    ),
    (
        "mojito.ref_project",
        CapabilityStatus::Unsupported,
        LIT_LOWERED,
    ),
    (
        "mojito.storage_get",
        CapabilityStatus::Unsupported,
        LIT_LOWERED,
    ),
    (
        "mojito.ref_make",
        CapabilityStatus::Unsupported,
        LIT_LOWERED,
    ),
    (
        "lit.ownership_use",
        CapabilityStatus::Unsupported,
        LIT_LOWERED,
    ),
    (
        "lit.ref_pack_create",
        CapabilityStatus::Unsupported,
        LIT_LOWERED,
    ),
    (
        "lit.ref_pack_concat",
        CapabilityStatus::Unsupported,
        LIT_LOWERED,
    ),
    (
        "lit.ownership_mark_initialized",
        CapabilityStatus::Unsupported,
        LIT_LOWERED,
    ),
    (
        "lit.ownership_mark_destroyed",
        CapabilityStatus::Unsupported,
        LIT_LOWERED,
    ),
    ("mojito.destroy", CapabilityStatus::Unsupported, LIT_LOWERED),
    (
        "mojito.pointer_take",
        CapabilityStatus::Unsupported,
        LIT_LOWERED,
    ),
    (
        "mojito.pointer_destroy",
        CapabilityStatus::Unsupported,
        LIT_LOWERED,
    ),
    (
        "mojito.loans_establish",
        CapabilityStatus::Unsupported,
        LIT_LOWERED,
    ),
    (
        "mojito.interiors_invalidate",
        CapabilityStatus::Unsupported,
        LIT_LOWERED,
    ),
];

/// Per-type-constructor capability.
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
        "checker-internal; no op holds it",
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

// The notes more than one op shares.
const ELABORATED: &str =
    "the elaborator replaces it before the lowering; one that survives rejects";
const LIT_LOWERED: &str =
    "`lower-lit` lowers or erases it before elaboration; one that survives rejects";
const TYPE_SYMBOL: &str = "the type converter reads it as a declaration, and `erase-type-symbols` erases it with its struct or trait";
const LANES: &str = "one LLVM op per scalar, or per fixed vector of a multi-lane `!kgen.simd`, VM-exact per lane; an operator the lane's type does not define, as arithmetic over `bool` lanes, rejects";
const INTEGER_LANES: &str = "one LLVM op per integer or `bool` lane; float lanes reject";
const SHIFT_LANES: &str = "integer lanes, the count masked to the lane width; other lanes reject";
const LANE_FUNCTION: &str =
    "integer and float lanes, a float one by its LLVM intrinsic; other lanes reject";
const LANE_ORDER: &str =
    "integer, float, and `bool` lanes, a float one by its LLVM intrinsic; other lanes reject";
const INDEX: &str = "the signless `i64` op";
const IDENTITY: &str = "its operand, of the same LLVM type";
const RETYPED: &str = "one `ptr` within its address space, or an `addrspacecast` between two";
const BRANCH: &str = "`lower-control-flow` makes it a branch to the target its region op resolves";
const REDUCTION: &str =
    "`llvm.vector.reduce.and`/`or` over integer or `bool` lanes (a width-one vector is its lane)";
const ATOMIC: &str =
    "LLVM's own over an integer, float, or pointer element; an element of another type rejects";
const LIFETIME_MARKER: &str = "nothing: the alloca lives its whole frame, where upstream emits the `llvm.lifetime` intrinsic (R3143)";
const STRING_FIELD: &str = "one load from the `!kgen.string`'s `MjStrDesc` descriptor";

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
    use mojito_dialect::inventory::DIALECT_OPS;

    /// A new op must receive an explicit capability decision.
    #[test]
    fn pliron_op_capabilities_cover_the_registered_ops() {
        let subjects: Vec<&str> = OP_CAPABILITIES
            .iter()
            .map(|(subject, _, _)| *subject)
            .collect();
        let registered: Vec<&str> = DIALECT_OPS.iter().map(|op| op.name).collect();
        assert_eq!(
            subjects, registered,
            "op capability rows must match the dialects' op inventory exactly \
             (same members, same order)"
        );
    }
}
