//! What the lowering of `kgen.func` ops to the LLVM dialect
//! ([`crate::kgen_to_llvm`]) shares across its passes: a compiled
//! function's native signature ([`FnSignature`], `native_signature`) and a
//! function type's contract ABI ([`ContractAbi`], `contract_abi`), the
//! lowered type of a value ([`LowerTy`], [`ScalarTy`], `lower_ty`), the
//! callable-value thunks, the string and static-image globals, the atomic
//! ordering and foreign call helpers, the synthesized executable `main`,
//! and the target-attribute stamp.

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::{IntegerAttr, StringAttr};
use pliron::builtin::op_interfaces::{
    CallOpCallable, OneResultInterface, SingleBlockRegionInterface,
};
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::types::{FP16Type, FP32Type, FP64Type, IntegerType, Signedness};
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::{TypeHandle, Typed, TypedHandle};
use pliron::utils::apint::{APInt, bw};
use pliron::value::Value;
use pliron_llvm::attributes::{
    BytesAttr, FCmpPredicateAttr, FastmathFlagsAttr, ICmpPredicateAttr, IntegerOverflowFlagsAttr,
    LinkageAttr,
};
use pliron_llvm::op_interfaces::{AlignableOpInterface, BinArithOp};
use pliron_llvm::ops::{
    AllocaOp, AndOp, CallOp, CondBrOp, ConstantOp, FuncOp, GepIndex, GetElementPtrOp, GlobalOp,
    ICmpOp, LShrOp, LoadOp, ReturnOp, SelectOp, UnreachableOp,
};
use pliron_llvm::types::{ArrayType, FuncType, PointerType, VoidType};

use mojito_ast::ast::{ArgConvention, Dtype, InfixOp};
use mojito_checked::declarations::Declarations;
use mojito_common::token::SourceSpan;
use mojito_types::types::Ty;

use mojito_dialect::call_bindings::ParameterBinding;
use mojito_dialect::value::Const;
use mojito_native::native::layout::{Layout, LayoutCx, LayoutError};
use mojito_native::native::mangle;

use super::{PlironError, PlironErrorKind, RetKind};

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
    /// ([`mojito_dialect::call_bindings::parameter_bindings_of`]).
    pub bindings: Vec<ParameterBinding>,
    /// Whether the receiver (parameter 0) is a `deinit` destructor receiver —
    /// its final state writes back to the caller's receiver place, exactly
    /// like a `mut` receiver.
    pub deinit_receiver: bool,
    /// Whether the last parameter is the caller's result storage, upstream's
    /// `byref_result` input ([`mojito_checked::declarations::Signature::result_slot`]):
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
}

mod atomics;
mod calls;
mod externs;
mod module_env;
mod release;
mod support;
mod types;

pub use atomics::{
    atomic_element, closed_ordering, llvm_ordering, rmw_kind, scalar_bytes, sync_scope,
};
pub use calls::contract_target_disagreement;
pub use externs::{c_function_type, c_result_signed};
pub use module_env::*;
pub use support::*;
pub use types::*;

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
