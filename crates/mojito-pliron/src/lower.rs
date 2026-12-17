//! Per-function lowering of scalar MIR to pliron's LLVM dialect.
//!
//! The body is `LoweredMir`: registers map to SSA values, each parameter's
//! entry register binds its incoming argument, and each
//! `pop.stack_allocation` is an entry-block alloca that `pop.load` and
//! `pop.store` access through GEPs (pliron's mem2reg pass rebuilds SSA
//! afterwards). Region ops lower as upstream's
//! `LowerControlFlow` lowers `hlcf`: each region's block becomes an LLVM
//! block, and each value a region terminator carries becomes an argument of
//! the block it enters (`regions.rs`). Integer and float literals fold through their
//! `MaterializeLiteral` into single constants with the VM's exact wrapping
//! semantics; `FloorDiv`/`Mod` expand to branch-free select sequences matching
//! the VM's `floor_div`/`floor_mod` behind a division-by-zero trap guard, and
//! shift amounts are masked to the VM's `wrapping_shl`/`wrapping_shr`
//! semantics. Checked scalar traps branch to per-category blocks that call
//! the runtime's `mjrt_trap` with the [`TrapCategory`] code (the runtime
//! reports on stderr and exits `64 + code`). Everything outside the scalar
//! subset produces a contextual [`PlironError`].

use std::collections::{HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::{
    FPDoubleAttr, FPHalfAttr, FPSingleAttr, IntegerAttr, StringAttr,
};
use pliron::builtin::op_interfaces::{
    CallOpCallable, OneResultInterface, SingleBlockRegionInterface,
};
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::types::{FP16Type, FP32Type, FP64Type, IntegerType, Signedness};
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::{TypeHandle, Typed, TypedHandle};
use pliron::utils::apint::{APInt, bw};
use pliron::value::Value;
use pliron_llvm::attributes::{
    BytesAttr, FCmpPredicateAttr, FastmathFlagsAttr, ICmpPredicateAttr, IntegerOverflowFlagsAttr,
    LinkageAttr,
};
use pliron_llvm::op_interfaces::{
    AlignableOpInterface, BinArithOp, CastOpInterface, CastOpWithNNegInterface, FastMathFlags,
    FloatBinArithOpWithFastMathFlags, IntBinArithOpWithOverflowFlag,
};
use pliron_llvm::ops::{
    AShrOp, AddOp, AddrSpaceCastOp, AddressOfOp, AllocaOp, AndOp, BitcastOp, BrOp, CallIntrinsicOp,
    CallOp, CondBrOp, ConstantOp, ExtractElementOp, FAddOp, FCmpOp, FDivOp, FMulOp, FNegOp,
    FPExtOp, FPToSIOp, FPTruncOp, FRemOp, FSubOp, FuncOp, GepIndex, GetElementPtrOp, GlobalOp,
    ICmpOp, InsertElementOp, LShrOp, LoadOp, MulOp, OrOp, PoisonOp, PtrToIntOp, ReturnOp, SDivOp,
    SExtOp, SIToFPOp, SRemOp, SelectOp, ShlOp, ShuffleVectorOp, StoreOp, SubOp, TruncOp, UDivOp,
    UIToFPOp, URemOp, UndefOp, UnreachableOp, XorOp, ZExtOp, ZeroOp,
};
use pliron_llvm::types::{ArrayType, FuncType, PointerType, VectorType, VectorTypeKind, VoidType};

use mojito_ast::ast::{ArgConvention, Dtype, InfixOp, PrefixOp};
use mojito_ast::call::LayoutSlot;
use mojito_checked::checked::CheckedConst;
use mojito_common::literal::FloatLiteral;
use mojito_common::token::{LineIndex, SourceSpan};
use mojito_mir::mir::{
    Const as MirConst, ErrorSlot, MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration,
    MirHandler, MirInstr, MirStructDeclaration, MirTerm, ParameterBinding, Raises, Reg,
    RegionFrame, TryLabel,
};
use mojito_types::types::{Ty, canonical_simd_ty, scalar_simd_dtype};
use mojito_vm::runtime::ExactNum;

use mojito_native::native::layout::{Layout, LayoutCx, LayoutError};
use mojito_native::native::mangle;

use super::{PlironError, PlironErrorKind, RetKind, TrapCategory};

/// The callable identity of one reachable function: its mangled symbol,
/// LLVM-dialect function type, and lowered parameter/result kinds. Built by
/// [`native_signature`], consumed by call lowering. An aggregate-returning
/// function takes a prepended sret out-pointer and returns `void`; aggregate
/// parameters pass by pointer (the shared ABI's by-reference rule).
#[derive(Clone)]
pub struct FnSignature {
    pub mangled: String,
    pub func_ty: TypedHandle<FuncType>,
    pub returns_value: bool,
    pub params: Vec<LowerTy>,
    pub ret: RetKind,
    /// The layout of the aggregate return, when the function returns one
    /// through a prepended out-pointer.
    pub sret: Option<Layout>,
    /// The tagged-outcome ABI of a `raises` function, which returns through a
    /// prepended outcome out-pointer instead of a plain sret (the ok payload
    /// lives inline in the outcome; a function never receives both).
    pub outcome: Option<OutcomeAbi>,
    /// Whether each parameter is consuming — the callee takes ownership and
    /// destroys the value, so passing an owned register transfers it.
    pub owned_params: Vec<bool>,
    /// Whether each parameter is a `mut`/`ref` reference: it passes as a
    /// pointer to the caller's storage and the callee's slot aliases it
    /// (write-through), so the final value is visible to the caller.
    pub ref_params: Vec<bool>,
    /// How the body binds each parameter slot
    /// ([`mojito_mir::mir::parameter_bindings`]).
    pub bindings: Vec<ParameterBinding>,
    /// Whether the receiver (parameter 0) is a `deinit` destructor receiver —
    /// its final state writes back to the caller's receiver place, exactly
    /// like a `mut` receiver.
    pub deinit_receiver: bool,
    /// Whether the last parameter is the caller's result storage, upstream's
    /// `byref_result` input ([`mojito_mir::mir::Signature::result_slot`]):
    /// a function value of the function returns through that slot.
    pub byref_result: bool,
    /// Whether the result is the value itself or a reference to it.
    pub result_form: ResultForm,
}

/// What a compiled function hands back: its result value, or one pointer to
/// caller-owned storage holding it (`func.returns_reference`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ResultForm {
    Value,
    Reference,
}

/// The `{ tag: u32, ok: T, err: MjError }` outcome of a raising function,
/// laid out by the ordinary aggregate rules (`native::layout::outcome_layout`;
/// the tag sits at offset 0).
#[derive(Clone)]
pub struct OutcomeAbi {
    pub layout: Layout,
    pub ok_offset: u64,
    pub err_offset: u64,
    /// The lowered ok payload (`ZeroSized` for a `None` return).
    pub ok: LowerTy,
    /// Whether the ok payload is a place pointer rather than the value — the
    /// shape of every raising reference-returning callee, called directly
    /// or through a callable value. A raising call defines its destination
    /// as that handle.
    pub ok_is_reference: bool,
}

/// The physical ABI of an indirect call, derived from the callee register's
/// checked `TyKind::Func` contract by the same classification rules
/// [`declare_function`] applies to a compiled callee. The `invoke` thunk a
/// callable value carries has exactly this signature with the environment
/// pointer prepended after the out-pointer: `[outcome*|sret*], env*,
/// params...` (never both an sret and an outcome — the inherited invariant).
pub struct ContractAbi {
    /// The `invoke` call type, including the `env*` parameter.
    pub func_ty: TypedHandle<FuncType>,
    pub returns_value: bool,
    /// Whether the contract returns the referent's address (`ref_return`),
    /// as a compiled reference-returning callee does.
    pub returns_reference: bool,
    pub params: Vec<LowerTy>,
    pub sret: Option<Layout>,
    pub outcome: Option<OutcomeAbi>,
    /// Whether each contract parameter is consuming (`var`/`deinit`).
    pub owned_params: Vec<bool>,
    /// Whether each contract parameter is a `mut`/`ref`/`out` reference.
    pub ref_params: Vec<bool>,
    /// The keyword collector's parameter index, which the call passes last.
    pub kw_pack_index: Option<usize>,
}

/// Module-level lowering state shared by every function: the module itself
/// plus the lazily declared runtime-contract symbols (trap blocks call
/// `mjrt_trap`) and the interned per-target `invoke` thunks of retained
/// callables (`mjthunk_<n>`). The `mjrt_` and `mjthunk_` prefixes, like
/// `main`, are outside the injective `mj_` mangle image (see `mangle`).
pub struct ModuleShared {
    module: ModuleOp,
    rt_types: HashMap<&'static str, TypedHandle<FuncType>>,
    /// The libc callees `external_call` has declared so far (see
    /// `externs.rs`); like `rt_types`, declared once per module on demand.
    extern_types: HashMap<&'static str, TypedHandle<FuncType>>,
    strings: HashMap<Vec<u8>, Identifier>,
    /// Interned callable thunks, keyed by (mangled target, count of
    /// leading capture parameters).
    thunks: HashMap<(String, usize), Identifier>,
    /// Interned constant images (`mjconst_<n>`), keyed by their bytes,
    /// their symbol relocations, and their alignment.
    images: HashMap<ImageKey, Identifier>,
    /// How many compile-time memory globals (`mjcomptime_<n>`) exist.
    comptime_images: usize,
}

mod abi;
mod arith;
mod atomics;
mod binops;
mod calls;
mod closures;
mod consts;
mod ctors;
mod drops;
mod emit;
mod errors;
mod externs;
mod instr;
mod methods;
mod module_env;
mod places;
mod pointers;
mod print;
mod regions;
mod release;
mod simd;
mod support;
mod term;
mod try_flow;
mod types;
mod variants;

#[cfg(feature = "dialect")]
pub use atomics::{
    atomic_element, closed_ordering, llvm_ordering, rmw_kind, scalar_bytes, sync_scope,
};
#[cfg(feature = "dialect")]
pub use calls::contract_target_disagreement;
#[cfg(feature = "dialect")]
pub use externs::{c_function_type, c_result_signed};
pub use module_env::*;
pub use support::*;
pub use types::*;

use regions::{Carrier, RegionEnd, RegionTarget};

/// The module-wide read-only lowering environment shared by every function
/// body: compiled signatures, call-binding declarations, and the span
/// locator.
pub struct LowerEnv<'a> {
    pub signatures: &'a HashMap<String, FnSignature>,
    pub declarations: &'a HashMap<String, MirFunctionDeclaration>,
    pub struct_decls: &'a HashMap<&'a str, &'a MirStructDeclaration>,
    /// The program's MIR declarations, which answer whether a copy of a
    /// value is the value ([`MirDeclarations::copy_is_identity`]).
    pub mir_declarations: &'a MirDeclarations,
    pub layout: LayoutCx<'a>,
    pub locator: &'a Locator,
    /// Emit `mjrt_trace` lifecycle events (test lane only).
    pub trace_lifecycle: bool,
}

/// Lower `func`'s body into the declared `func_op`.
pub fn lower_body(
    ctx: &mut Context,
    name: &str,
    func: &MirFunction,
    func_op: FuncOp,
    env: &LowerEnv<'_>,
    shared: &mut ModuleShared,
) -> Result<(), PlironError> {
    let mut lowering = FnLowering {
        name,
        func,
        signature: mojito_mir::mir::Signature::of(env.declarations.get(name)),
        signatures: env.signatures,
        declarations: env.declarations,
        struct_decls: env.struct_decls,
        mir_declarations: env.mir_declarations,
        layout: env.layout,
        locator: env.locator,
        shared,
        trace_lifecycle: env.trace_lifecycle,
        reg_values: HashMap::new(),
        int_consts: HashMap::new(),
        str_consts: HashMap::new(),
        str_runtime: HashMap::new(),
        mir_owned: mojito_mir::mir::RegisterEnds::new(func, env.mir_declarations)
            .owned_registers()
            .into_iter()
            .map(|reg| reg.0)
            .collect(),
        lazy_values: Vec::new(),
        offset_bases: HashMap::new(),
        offset_roots: HashMap::new(),
        checked_offsets: HashSet::new(),
        erased: HashSet::new(),
        addressed: mojito_mir::mir::addressed_registers(func, env.mir_declarations),
        storage_reads: HashSet::new(),
        carriers: Vec::new(),
        region_targets: Vec::new(),
        try_frames: Vec::new(),
        trap_blocks: HashMap::new(),
        region: None,
        entry: None,
        sret_ptr: None,
        outcome_ptr: None,
        err_slot: None,
        propagate_block: None,
        error_addresses: error_addresses(func),
        open_edge: None,
        op_loc: None,
        current: None,
    };
    lowering.run(ctx, func_op)
}

/// Resolves MIR source spans to pliron [`Location`]s against the compilation's
/// registered sources.
pub struct Locator {
    sources: Vec<(String, pliron::location::Source, LineIndex)>,
}

/// The scalar value types the backend lowers. `Int` and `UInt` share the
/// signless i64 representation and differ only in operator selection; `Ptr`
/// is one opaque target pointer in its address space (`ptr addrspace(N)`;
/// checked `Pointer` values, origins erased);
/// `Dtype` is a `DType` value's one-byte upstream code; `Sized` is a width-1
/// SIMD scalar alias at its lane width.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ScalarTy {
    Int,
    UInt,
    Float64,
    Bool,
    Ptr(u32),
    Dtype,
    /// A sized scalar alias (`Int8`…`Int64`, `UInt8`…`UInt64`, `Float16`,
    /// `Float32`).
    /// The `int`, `float64`, and `bool` dtypes canonicalize to the variants
    /// above through [`ScalarTy::of_dtype`] and never appear here.
    Sized(Dtype),
}

/// The backend lowering of one checked type: scalars stay SSA values,
/// aggregates are memory-resident — registers hold a pointer to storage laid
/// out by the shared `native::layout` engine — and zero-sized values (a
/// literal, `None`, an empty register-passable struct or tuple) have no
/// runtime representation: a by-value slot of one is no physical parameter,
/// though a by-address slot keeps its pointer. The aggregate's checked type
/// is boxed to keep the enum scalar-cheap.
#[derive(Clone)]
pub enum LowerTy {
    Scalar(ScalarTy),
    Aggregate { ty: Ty, layout: Layout },
    ZeroSized,
}

impl LowerTy {
    /// Whether a parameter of this lowering takes a physical argument: every
    /// by-address slot keeps its pointer, and only a by-value zero-sized
    /// value passes nothing, as upstream drops a by-value argument whose
    /// LLVM type holds no bits.
    pub(crate) const fn has_slot(&self, by_reference: bool) -> bool {
        by_reference || !matches!(self, Self::ZeroSized)
    }
}

// A string literal register is zero-sized and its text is its type's; a
// `!kgen.string` constant register carries its exact bytes (`str_consts`).
// Consumers intern either into the constant pool only on actual use, so
// fold-only strings never emit a global.

/// A register holding a runtime string as a `(data, len)` SSA pair — the
/// in-flight form of `MjStrDesc`. An `owned` descriptor carries a dedicated
/// `mjrt_alloc` allocation the consuming String constructor steals.
#[derive(Clone, Copy)]
struct RuntimeStr {
    data: Value,
    len: Value,
    owned: bool,
}

/// One enclosing `try` body during lowering: its label, which a raise
/// naming it carries, and per handler the landing carrier a raise naming
/// that handler enters with its arguments.
struct TryFrame {
    label: TryLabel,
    landings: Vec<usize>,
}

struct FnLowering<'a> {
    name: &'a str,
    func: &'a MirFunction,
    /// The function's signature, its declaration's.
    signature: mojito_mir::mir::Signature<'a>,
    signatures: &'a HashMap<String, FnSignature>,
    declarations: &'a HashMap<String, MirFunctionDeclaration>,
    struct_decls: &'a HashMap<&'a str, &'a MirStructDeclaration>,
    /// The program's MIR declarations, which answer whether a value is
    /// register-passable trivial ([`MirDeclarations::copy_is_identity`]).
    mir_declarations: &'a MirDeclarations,
    layout: LayoutCx<'a>,
    locator: &'a Locator,
    shared: &'a mut ModuleShared,
    /// Emit `mjrt_trace` lifecycle events (test lane only).
    trace_lifecycle: bool,
    /// Materialized SSA value of each register.
    reg_values: HashMap<u32, Value>,
    /// Registers holding an `Int` constant: an index the elaborator folded
    /// (an unrolled `comptime for`'s), which projects pack storage
    /// statically as a literal does.
    int_consts: HashMap<u32, i64>,
    /// Registers holding a `!kgen.string` constant (its exact bytes).
    str_consts: HashMap<u32, Vec<u8>>,
    /// Registers holding a runtime string as a `(data, len)` SSA pair.
    str_runtime: HashMap<u32, RuntimeStr>,
    /// The registers MIR owns ([`mojito_mir::mir::RegisterEnds`]): drop
    /// elaboration destroys each with a `drop.reg` where nothing takes it,
    /// and the operand that takes it ends it otherwise.
    mir_owned: HashSet<u32>,
    /// Registers whose value a read materialized on demand (a pending
    /// literal, a string descriptor) at the position being lowered, in
    /// order, each with the value it replaced: a region's own revert when
    /// it ends, since its block does not dominate its siblings.
    lazy_values: Vec<(u32, Option<Value>)>,
    /// Each `pop.offset` register over an element with a size, with the
    /// pointer it offsets: the instructions that use an address derived
    /// from it, other than speculatable ones, first check that pointer for
    /// a dangling or freed address ([`FnLowering::guard_offset_operands`]),
    /// as the VM checks an access and not the address arithmetic.
    offset_bases: HashMap<u32, Value>,
    /// The `pop.offset` registers ([`Self::offset_bases`]) each register
    /// that may hold an address derives from through speculatable
    /// instructions (conversions, geps, struct construction and reads).
    offset_roots: HashMap<u32, Vec<u32>>,
    /// The offsets whose pointer a guard has checked in the block being
    /// lowered since its last call, which alone may free it.
    checked_offsets: HashSet<u32>,
    /// Registers written by semantically erased instructions (analysis
    /// markers, void call results). Reading one is an internal invariant
    /// violation surfaced as a diagnostic, never a silent miscompile.
    erased: HashSet<u32>,
    /// The registers this function's calls pass as a reference to the value
    /// a parameter or receiver takes ([`mojito_mir::mir::addressed_registers`]),
    /// the `!lit.ref` operands a call passes as their pointer.
    addressed: HashSet<u32>,
    /// Aggregate registers read out of storage (a load, a field, an
    /// element, a payload): byte snapshots sharing their storage's buffers,
    /// which the storage's drop may free while the register is still read.
    storage_reads: HashSet<u32>,
    /// The blocks region values enter (arena — region targets and region
    /// ends refer by index).
    carriers: Vec<Carrier>,
    /// The region ops enclosing the block being lowered that a `break`,
    /// `continue`, `match.next`, or `match.complete` may leave, innermost
    /// last.
    region_targets: Vec<RegionTarget>,
    /// Enclosing `try` bodies, innermost last: a raise naming one jumps to
    /// its landing block.
    try_frames: Vec<TryFrame>,
    /// Lazily created per-category trap blocks of this function.
    trap_blocks: HashMap<u8, Ptr<BasicBlock>>,
    /// The function's body region (for appending guard/trap blocks).
    region: Option<Ptr<pliron::region::Region>>,
    /// The function's entry block (for prepending lazily created storage).
    entry: Option<Ptr<BasicBlock>>,
    /// The aggregate-return out-pointer (argument 0), when the function has
    /// one.
    sret_ptr: Option<Value>,
    /// The tagged-outcome out-pointer (argument 0) of a raising function.
    outcome_ptr: Option<Value>,
    /// The entry-block `MjError` staging slot: a `raise` writes the
    /// in-flight error here before jumping to its `try`'s landing block or
    /// the propagate block. Created lazily.
    err_slot: Option<Value>,
    /// The per-function propagate block of a raising function: copies the
    /// staged error into the outcome's error slot, tags it, releases the
    /// heap buffers of still-initialized releasable locals (no user
    /// destructor — the VM abandons raising frames), and returns. Created
    /// lazily.
    propagate_block: Option<Ptr<BasicBlock>>,
    /// The registers addressing an error allocation, the function's or a
    /// `try`'s, or a retyped view of one, each with the allocation's
    /// register: a store through one is a raise's, staging the error as
    /// an `MjError` when the allocation holds an `Error`
    /// ([`FnLowering::stage_error`]).
    error_addresses: HashMap<u32, ErrorAddress>,
    /// The raise edge of the instruction being lowered ([`OpenEdge`]).
    open_edge: Option<OpenEdge>,
    /// The location of the MIR op being lowered, which every op its
    /// lowering appends takes, as a rewrite pattern's ops take the location
    /// of the op they replace.
    op_loc: Option<mojito_mir::mir::MirLoc>,
    current: Option<Ptr<BasicBlock>>,
}

/// The raise edge of a raising instruction while it lowers: its flag and
/// error slot, the storage the callee's error lands in before the error
/// path writes it to the slot, and, once its call has branched on the
/// callee's outcome, the block the error path continues in.
struct OpenEdge {
    raises: Raises,
    storage: Value,
    error_block: Option<Ptr<BasicBlock>>,
}

/// An interned image's identity: its bytes, the symbol at each relocated
/// offset, and its alignment.
type ImageKey = (Vec<u8>, Vec<(u64, Identifier)>, u64);

/// The allocation an error address designates, and whose it is.
#[derive(Clone, Copy)]
struct ErrorAddress {
    /// The register holding the allocation's address.
    allocation: Reg,
    /// Whether the allocation is a `try`'s, whose catch a landed error
    /// logs, rather than the function's own.
    caught: bool,
}

/// The error addresses of `function` ([`FnLowering::error_addresses`]):
/// its own error allocation's and each `try`'s at any depth, and every
/// register a `pop.pointer.bitcast` or `pointer.convert` retypes one to.
fn error_addresses(function: &MirFunction) -> HashMap<u32, ErrorAddress> {
    let mut addresses = HashMap::new();
    if let Some(allocation) = function.error_slot.and_then(ErrorSlot::address) {
        addresses.insert(
            allocation.0,
            ErrorAddress {
                allocation,
                caught: false,
            },
        );
    }
    let instructions = mojito_mir::mir::nested_instructions(&function.body);
    for instruction in &instructions {
        if let MirInstr::Try { handlers, .. } = instruction {
            for allocation in handlers
                .iter()
                .filter_map(|handler| handler.error.and_then(ErrorSlot::address))
            {
                addresses.entry(allocation.0).or_insert(ErrorAddress {
                    allocation,
                    caught: true,
                });
            }
        }
    }
    for instruction in instructions {
        if let MirInstr::PointerBitcast { dest, value } | MirInstr::PointerConvert { dest, value } =
            instruction
            && let Some(address) = addresses.get(&value.0).copied()
        {
            addresses.insert(dest.0, address);
        }
    }
    addresses
}
