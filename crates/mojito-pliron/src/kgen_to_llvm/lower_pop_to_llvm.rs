//! `lower-pop-to-llvm`, upstream's fourth pass of the lowering to LLVM: the
//! scalar, memory, and array `pop` ops and MLIR's `index` ops to `llvm`
//! ops.
//!
//! It runs on the module after `lower-kgen-to-llvm`, before
//! `lower-control-flow`, as upstream's pipeline orders them. Each op's
//! operands are cast to the types the module's type converter gives them,
//! and its result is the `llvm` value it computes, cast back for the ops
//! that read it, so `reconcile-unrealized-casts` folds every pair. A value
//! lowers as the MIR lowering lowers the MIR form the op stands for, by
//! the [`ScalarTy`] of its operands, so both lowerings compute the same
//! lanes ([`arith`]):
//!
//! - the lane ops, `pop.cmp`, and the `index` ops, MIR's `binary`,
//!   `unary -`, and `pop` forms, as `lower/binops.rs`, `lower/arith.rs`,
//!   and the scalar `pop` lowering compute them, under the fast-math flags
//!   a `pop.add`, `pop.sub`, `pop.mul`, or `pop.fma` carries;
//! - `mojito.not`, the condition `xor` true, as MIR's `unary not`;
//! - `pop.cast`, a lane converted as MIR's `simd.cast` converts it;
//! - the `pop.simd` ops, `pop.bitcast`, and a lane op, `pop.cmp`,
//!   `pop.neg`, `mojito.not`, or `pop.cast` over a multi-lane
//!   `!kgen.simd` ([`simd`]), each as `lower/simd.rs` lowers the MIR form
//!   it stands for: a multi-lane value is its storage's address, so its
//!   lanes load as an LLVM vector, compute, and store into fresh storage;
//! - `pop.select`, an `llvm.select` of two scalars, or of two aggregates'
//!   addresses whose chosen bytes are copied into fresh storage, as
//!   `lower/pointers.rs` selects them;
//! - `pop.cast_to_builtin`, `pop.cast_from_builtin`, `pop.dtype_to_ui8`,
//!   and `pop.dtype_from_ui8`, each its operand, of one LLVM type;
//! - `pop.string_size` and `pop.string_address`, the fields of a
//!   `!kgen.string`'s `MjStrDesc` descriptor;
//! - a `kgen.param_constant` the native ABI holds as a scalar, the
//!   `llvm.constant` of its value's image ([`constants`](super::constants)),
//!   or an `llvm.undef` for `#interp.uninitmem`; one of a zero-sized type
//!   an `llvm.undef` empty struct; and
//!   `kgen.is_run_in_comptime_interpreter`, false. A pointer or aggregate
//!   constant is `lower-global-pop-to-llvm`'s;
//! - the memory, address, and `pop.array` ops ([`memory`]), each as the
//!   MIR lowering lowers the MIR form it stands for;
//! - the atomic ops ([`atomics`]), `pop.atomic_rmw`, `pop.atomic_cmpxchg`,
//!   `pop.fence`, and an atomic `pop.load` or `pop.store`, LLVM's atomics
//!   through the element's address as `lower/atomics.rs` builds them;
//! - `pop.external_call` ([`externs`]), a C call of its libc callee, each
//!   operand and the result resized to its C kind as `lower/externs.rs`
//!   resizes them, against an `llvm.func` declared once in the module;
//! - `pop.call_llvm_intrinsic` ([`simd`]), the intrinsic called as
//!   `lower_llvm_intrinsic` calls it, its name mangled by its overloaded
//!   operands' and result's vector or lane types.
//!
//! An integer division or remainder that the VM traps on a zero divisor
//! traps in an `hlcf.if` on that divisor, whose `then` region calls
//! `mjrt_trap`, as the MIR lowering's trap block does; `lower-control-flow`
//! turns it into blocks. `mjrt_trap` is declared once in the module.
//!
//! A `mojito.operator_call`, an operator through a trait bound that
//! elaboration resolves to a call, is refused as an elaboration bug.

mod arith;
mod atomics;
mod externs;
mod memory;
mod simd;

use std::collections::BTreeMap;
use std::rc::Rc;

use pliron::builtin::op_interfaces::CallOpCallable;
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::irbuild::dialect_conversion::{
    DialectConversion, DialectConversionRewriter, OperandsInfo, apply_dialect_conversion,
};
use pliron::irbuild::inserter::{Inserter, OpInsertionPoint};
use pliron::irbuild::rewriter::Rewriter;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed, TypedHandle};
use pliron::value::Value;
use pliron_llvm::attributes::FastmathFlagsAttr;
use pliron_llvm::op_interfaces::BinArithOp;
use pliron_llvm::ops::{CallOp, LoadOp, SelectOp, UndefOp, XorOp};
use pliron_llvm::types::FuncType;

use mojito_ast::ast::InfixOp;
use mojito_dialect::hlcf::interfaces::op_name;
use mojito_dialect::hlcf::ops::IfOp;
use mojito_dialect::index::PayloadIndexPred;
use mojito_dialect::index::{
    AddOp as IndexAddOp, AndOp as IndexAndOp, CmpOp as IndexCmpOp, DivSOp as IndexDivSOp,
    MulOp as IndexMulOp, ShrSOp as IndexShrSOp, SubOp as IndexSubOp,
};
use mojito_dialect::kgen::constant::{
    IsRunInComptimeInterpreterOp, ParamConstantOp, export_constant,
};
use mojito_dialect::lit::pointer::RefToPointerOp;
use mojito_dialect::mojito::memory::PointerConvertOp;
use mojito_dialect::mojito::scalar::{NotOp, OperatorCallOp};
use mojito_dialect::pop::array::{ArrayCreateOp, ArrayGetOp, ArrayRepeatOp, ArrayReplaceOp};
use mojito_dialect::pop::atomic::{
    AtomicCmpxchgOp as PopAtomicCmpxchgOp, AtomicRmwOp as PopAtomicRmwOp, FenceOp as PopFenceOp,
    is_atomic_access,
};
use mojito_dialect::pop::call::{CallLlvmIntrinsicOp, ExternalCallOp};
use mojito_dialect::pop::memory::{
    ArrayGepOp, LoadOp as PopLoadOp, PointerBitcastOp, StackAllocLifetimeEndOp,
    StackAllocLifetimeStartOp, StackAllocationOp, StoreOp as PopStoreOp,
};
use mojito_dialect::pop::scalar::PayloadCmpPred;
use mojito_dialect::pop::scalar::{
    AbsOp, AddOp, CastFromBuiltinOp, CastToBuiltinOp, CeilOp, CmpOp, DTypeFromUi8Op, DTypeToUi8Op,
    DivOp, FloorDivOp, FloorOp, FmaOp, MaxOp, MinOp, MulOp, NegOp, OffsetOp, PointerToIndexOp,
    RemOp, RoundOp, SelectOp as PopSelectOp, ShlOp, ShrOp, SimdAndOp, SimdOrOp, SimdXorOp,
    StringAddressOp, StringSizeOp, SubOp, TruncOp, fastmath,
};
use mojito_dialect::pop::simd::{
    BitcastOp, CastOp, ExtractElementOp, InsertElementOp, ReduceAndOp, ReduceOrOp, ShuffleOp,
    SimdSelectOp, SplatOp,
};
use mojito_types::mlir::{CmpPredicate, PopOp};

use super::carried;
use super::constants::{ConstantData, lowers_to_data, materialized, scalar_constant};
use super::llvm_lowering_utils::{
    byte_offset, cast, declare_function, declare_runtime, enclosing_function, entry_block,
    entry_storage, insert, integer, mem_copy, pointer, runtime_type, symbol_name, yielding_block,
};
use super::type_converter::TypeConverter;
use crate::lower::{LowerTy, ScalarTy, fastmath_attr};
use crate::{PlironError, PlironErrorKind, TrapCategory};

/// The pass's name, upstream's.
pub const PASS_NAME: &str = "lower-pop-to-llvm";

/// `lower-pop-to-llvm` by the module's type converter `converter`.
pub struct LowerPopToLlvmPass {
    converter: Rc<TypeConverter>,
}

impl LowerPopToLlvmPass {
    pub const fn new(converter: Rc<TypeConverter>) -> Self {
        Self { converter }
    }
}

impl Pass for LowerPopToLlvmPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a `builtin.module`"
            );
        };
        let mut conversion = PopToLlvm {
            converter: &self.converter,
            traps: false,
            externs: BTreeMap::new(),
        };
        let converted = apply_dialect_conversion(ctx, &mut conversion, op)?;
        let mut declared = conversion.traps && declare_runtime(ctx, module, TRAP)?;
        for (symbol, func_ty) in conversion.externs {
            declared |= declare_function(ctx, module, symbol, func_ty)?;
        }
        let mut result = PassResult::default();
        result.ir_changed = converted | IRStatus::from(declared);
        Ok(result)
    }
}

/// The runtime function a trap calls.
const TRAP: &str = "mjrt_trap";

/// The external functions a conversion calls, each by its symbol, with
/// its type, which the module declares once after it.
type Externs = BTreeMap<&'static str, TypedHandle<FuncType>>;

/// The conversion of the `pop` ops, noting whether one traps and the
/// external functions they call.
struct PopToLlvm<'a> {
    converter: &'a TypeConverter,
    traps: bool,
    externs: Externs,
}

impl DialectConversion for PopToLlvm<'_> {
    /// A scalar, vector, memory, atomic, or foreign op in an `llvm.func`,
    /// but a constant whose data is a global.
    fn can_convert_op(&self, ctx: &Context, op: Ptr<Operation>) -> bool {
        let Some(func) = enclosing_function(ctx, op) else {
            return false;
        };
        Form::of(ctx, op).is_some_and(|form| match form {
            Form::Constant => !lowers_to_data(ctx, self.converter, &symbol_name(ctx, func), op),
            _ => true,
        })
    }

    fn rewrite(
        &mut self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        op: Ptr<Operation>,
        _operands_info: &OperandsInfo,
    ) -> Result<()> {
        let loc = op.deref(ctx).loc().clone();
        let Some(func) = enclosing_function(ctx, op) else {
            return input_err!(loc, "`{PASS_NAME}` converts the ops of an `llvm.func`");
        };
        let Some(form) = Form::of(ctx, op) else {
            return input_err!(loc, "`{PASS_NAME}` converts the scalar ops");
        };
        let mut site = Site {
            converter: self.converter,
            rewriter,
            loc,
            function: symbol_name(ctx, func),
            func,
            op,
            traps: &mut self.traps,
            externs: &mut self.externs,
            lanes: None,
        };
        let operands: Vec<Value> = op.deref(ctx).operands().collect();
        let value = match form {
            form if form.is_memory() => site.lower_memory(ctx, form, &operands)?,
            Form::Atomic => site.lower_atomic(ctx, &operands)?,
            Form::ExternalCall => site.lower_external_call(ctx, &operands)?,
            Form::LlvmIntrinsic => site.lower_llvm_intrinsic(ctx, &operands)?,
            form => Some(site.lower(ctx, form)?),
        };
        if let Some(value) = value {
            site.define(ctx, value)?;
        }
        site.rewriter.erase_operation(ctx, op);
        Ok(())
    }
}

/// What a scalar op computes, as the MIR form it stands for.
#[derive(Clone, Copy)]
enum Form {
    /// MIR's `binary` of the operator: a lane op or an `index` op.
    Binary(InfixOp),
    /// A compare under its predicate: `pop.cmp` or `index.cmp`.
    Compare,
    /// MIR's `pop` of the op.
    Lane(PopOp),
    /// `pop.neg`, MIR's `unary -`.
    Neg,
    /// `mojito.not`, MIR's `unary not`.
    Not,
    /// `pop.cast`, MIR's `simd.cast`.
    Cast,
    /// `pop.simd_splat`, MIR's `simd.make` of one element.
    Splat,
    /// `pop.bitcast`, MIR's `simd.bitcast`.
    Bitcast,
    /// `pop.simd_shuffle`, MIR's `simd.shuffle`.
    Shuffle,
    /// `pop.simd_select`, MIR's `simd.select`.
    SimdSelect,
    /// `pop.simd_extractelement`, MIR's `simd.extract`.
    Extract,
    /// `pop.simd_insertelement`, MIR's `simd.insert`.
    Insert,
    /// `pop.simd_reduce_and` or `_or`, MIR's `simd.reduce` of the
    /// bitwise operator.
    Reduce(InfixOp),
    Select,
    /// An op whose result is its operand, of one LLVM type.
    Identity,
    StringSize,
    StringAddress,
    OperatorCall,
    /// A scalar or zero-sized constant ([`constants`](super::constants)).
    Constant,
    StackAllocation,
    /// `pop.stack_alloc_lifetime_start` or `_end`.
    LifetimeMarker,
    /// A non-atomic `pop.load`.
    Load,
    /// A non-atomic `pop.store`.
    Store,
    ArrayGep,
    Offset,
    PointerToIndex,
    /// An address retyped: `pop.pointer_bitcast`, `lit.ref_to_pointer`,
    /// or `mojito.pointer_convert`.
    Retype,
    ArrayCreate,
    ArrayRepeat,
    ArrayGet,
    ArrayReplace,
    /// An atomic op: `pop.atomic_rmw`, `pop.atomic_cmpxchg`, `pop.fence`,
    /// or a `pop.load` or `pop.store` carrying an ordering.
    Atomic,
    ExternalCall,
    LlvmIntrinsic,
}

/// Whether an operation is of one op.
type IsOp = fn(Ptr<Operation>, &Context) -> bool;

/// Each op the pass converts, with its form.
const FORMS: &[(IsOp, Form)] = &[
    (Operation::is_op::<AddOp>, Form::Binary(InfixOp::Add)),
    (Operation::is_op::<SubOp>, Form::Binary(InfixOp::Sub)),
    (Operation::is_op::<MulOp>, Form::Binary(InfixOp::Mul)),
    (Operation::is_op::<DivOp>, Form::Binary(InfixOp::Div)),
    (
        Operation::is_op::<FloorDivOp>,
        Form::Binary(InfixOp::FloorDiv),
    ),
    (Operation::is_op::<ShlOp>, Form::Binary(InfixOp::Shl)),
    (Operation::is_op::<ShrOp>, Form::Binary(InfixOp::Shr)),
    (Operation::is_op::<SimdAndOp>, Form::Binary(InfixOp::BitAnd)),
    (Operation::is_op::<SimdOrOp>, Form::Binary(InfixOp::BitOr)),
    (Operation::is_op::<SimdXorOp>, Form::Binary(InfixOp::BitXor)),
    (Operation::is_op::<IndexAddOp>, Form::Binary(InfixOp::Add)),
    (Operation::is_op::<IndexSubOp>, Form::Binary(InfixOp::Sub)),
    (Operation::is_op::<IndexMulOp>, Form::Binary(InfixOp::Mul)),
    (Operation::is_op::<IndexDivSOp>, Form::Binary(InfixOp::Div)),
    (
        Operation::is_op::<IndexAndOp>,
        Form::Binary(InfixOp::BitAnd),
    ),
    (Operation::is_op::<IndexShrSOp>, Form::Binary(InfixOp::Shr)),
    (Operation::is_op::<CmpOp>, Form::Compare),
    (Operation::is_op::<IndexCmpOp>, Form::Compare),
    (Operation::is_op::<RemOp>, Form::Lane(PopOp::Rem)),
    (Operation::is_op::<AbsOp>, Form::Lane(PopOp::Abs)),
    (Operation::is_op::<RoundOp>, Form::Lane(PopOp::Round)),
    (Operation::is_op::<FloorOp>, Form::Lane(PopOp::Floor)),
    (Operation::is_op::<CeilOp>, Form::Lane(PopOp::Ceil)),
    (Operation::is_op::<TruncOp>, Form::Lane(PopOp::Trunc)),
    (Operation::is_op::<FmaOp>, Form::Lane(PopOp::Fma)),
    (Operation::is_op::<MaxOp>, Form::Lane(PopOp::Max)),
    (Operation::is_op::<MinOp>, Form::Lane(PopOp::Min)),
    (Operation::is_op::<NegOp>, Form::Neg),
    (Operation::is_op::<NotOp>, Form::Not),
    (Operation::is_op::<CastOp>, Form::Cast),
    (Operation::is_op::<SplatOp>, Form::Splat),
    (Operation::is_op::<BitcastOp>, Form::Bitcast),
    (Operation::is_op::<ShuffleOp>, Form::Shuffle),
    (Operation::is_op::<SimdSelectOp>, Form::SimdSelect),
    (Operation::is_op::<ExtractElementOp>, Form::Extract),
    (Operation::is_op::<InsertElementOp>, Form::Insert),
    (
        Operation::is_op::<ReduceAndOp>,
        Form::Reduce(InfixOp::BitAnd),
    ),
    (Operation::is_op::<ReduceOrOp>, Form::Reduce(InfixOp::BitOr)),
    (Operation::is_op::<PopSelectOp>, Form::Select),
    (Operation::is_op::<CastToBuiltinOp>, Form::Identity),
    (Operation::is_op::<CastFromBuiltinOp>, Form::Identity),
    (Operation::is_op::<DTypeToUi8Op>, Form::Identity),
    (Operation::is_op::<DTypeFromUi8Op>, Form::Identity),
    (Operation::is_op::<StringSizeOp>, Form::StringSize),
    (Operation::is_op::<StringAddressOp>, Form::StringAddress),
    (Operation::is_op::<OperatorCallOp>, Form::OperatorCall),
    (Operation::is_op::<ParamConstantOp>, Form::Constant),
    (
        Operation::is_op::<IsRunInComptimeInterpreterOp>,
        Form::Constant,
    ),
    (Operation::is_op::<StackAllocationOp>, Form::StackAllocation),
    (
        Operation::is_op::<StackAllocLifetimeStartOp>,
        Form::LifetimeMarker,
    ),
    (
        Operation::is_op::<StackAllocLifetimeEndOp>,
        Form::LifetimeMarker,
    ),
    (Operation::is_op::<PopLoadOp>, Form::Load),
    (Operation::is_op::<PopStoreOp>, Form::Store),
    (Operation::is_op::<ArrayGepOp>, Form::ArrayGep),
    (Operation::is_op::<OffsetOp>, Form::Offset),
    (Operation::is_op::<PointerToIndexOp>, Form::PointerToIndex),
    (Operation::is_op::<PointerBitcastOp>, Form::Retype),
    (Operation::is_op::<RefToPointerOp>, Form::Retype),
    (Operation::is_op::<PointerConvertOp>, Form::Retype),
    (Operation::is_op::<ArrayCreateOp>, Form::ArrayCreate),
    (Operation::is_op::<ArrayRepeatOp>, Form::ArrayRepeat),
    (Operation::is_op::<ArrayGetOp>, Form::ArrayGet),
    (Operation::is_op::<ArrayReplaceOp>, Form::ArrayReplace),
    (Operation::is_op::<PopAtomicRmwOp>, Form::Atomic),
    (Operation::is_op::<PopAtomicCmpxchgOp>, Form::Atomic),
    (Operation::is_op::<PopFenceOp>, Form::Atomic),
    (Operation::is_op::<ExternalCallOp>, Form::ExternalCall),
    (Operation::is_op::<CallLlvmIntrinsicOp>, Form::LlvmIntrinsic),
];

impl Form {
    /// The form of `op`, if the pass converts it: a `pop.load` or
    /// `pop.store` carrying an ordering is an atomic one.
    fn of(ctx: &Context, op: Ptr<Operation>) -> Option<Self> {
        let form = FORMS
            .iter()
            .find(|(is, _)| is(op, ctx))
            .map(|(_, form)| *form);
        match form {
            Some(Self::Load | Self::Store) if is_atomic_access(ctx, op) => Some(Self::Atomic),
            form => form,
        }
    }

    /// Whether the form computes its operands' lanes, rather than moving
    /// a value whole.
    const fn computes_lanes(self) -> bool {
        matches!(
            self,
            Self::Binary(_) | Self::Compare | Self::Lane(_) | Self::Neg | Self::Not | Self::Cast
        )
    }

    /// Whether the form is a `pop.simd` op or `pop.bitcast` ([`simd`]).
    const fn is_vector(self) -> bool {
        matches!(
            self,
            Self::Splat
                | Self::Bitcast
                | Self::Shuffle
                | Self::SimdSelect
                | Self::Extract
                | Self::Insert
                | Self::Reduce(_)
        )
    }

    /// Whether the form moves values through memory or addresses
    /// ([`memory`]).
    const fn is_memory(self) -> bool {
        matches!(
            self,
            Self::StackAllocation
                | Self::LifetimeMarker
                | Self::Load
                | Self::Store
                | Self::ArrayGep
                | Self::Offset
                | Self::PointerToIndex
                | Self::Retype
                | Self::ArrayCreate
                | Self::ArrayRepeat
                | Self::ArrayGet
                | Self::ArrayReplace
        )
    }
}

/// One scalar op being converted, in the `llvm.func` `func` named
/// `function`, its `llvm` ops inserted before it at its location.
///
/// `lanes` is the width of the LLVM vectors a lane op over a multi-lane
/// `!kgen.simd` computes, `None` while it computes scalars: each constant
/// splats across it, and each intrinsic is named for it.
struct Site<'a, 'r> {
    converter: &'a TypeConverter,
    rewriter: &'r mut DialectConversionRewriter,
    loc: Location,
    function: String,
    func: Ptr<Operation>,
    op: Ptr<Operation>,
    traps: &'r mut bool,
    externs: &'r mut Externs,
    lanes: Option<u32>,
}

impl Site<'_, '_> {
    /// The `llvm` value the op computes, by its form.
    fn lower(&mut self, ctx: &mut Context, form: Form) -> Result<Value> {
        if form.is_vector() {
            return self.lower_vector(ctx, form);
        }
        if form.computes_lanes() && holds_vector(ctx, self.op) {
            return self.lower_lanes(ctx, form);
        }
        let operands: Vec<Value> = self.op.deref(ctx).operands().collect();
        match (form, operands.as_slice()) {
            (form, _) if form.computes_lanes() => self.compute(ctx, form, &operands),
            (Form::Select, [condition, yes, no]) => self.select(ctx, *condition, *yes, *no),
            (Form::Identity, [value]) => {
                let result = self.op.deref(ctx).get_result(0).get_type(ctx);
                let ty = self.convert(ctx, result)?;
                if self.convert(ctx, value.get_type(ctx))? != ty {
                    return Err(self.refuse(ctx, "whose operand converts to other than its result"));
                }
                Ok(cast(ctx, self.rewriter, &self.loc, *value, ty))
            }
            (Form::StringSize | Form::StringAddress, [string]) => {
                let descriptor = cast(ctx, self.rewriter, &self.loc, *string, pointer(ctx));
                let (offset, field) = match form {
                    Form::StringSize => (8, ScalarTy::Int.handle(ctx)),
                    _ => (0, pointer(ctx)),
                };
                let address = byte_offset(ctx, self.rewriter, &self.loc, descriptor, offset);
                Ok({
                    let op = LoadOp::new(ctx, address, field).get_operation();
                    self.push(ctx, op)
                })
            }
            (Form::Constant, []) => self.constant(ctx),
            (form, _) if form.is_memory() => self
                .lower_memory(ctx, form, &operands)?
                .map_or_else(|| Err(self.refuse(ctx, "which has no result")), Ok),
            (Form::OperatorCall, _) => Err(self.refuse(
                ctx,
                "an operator through a trait bound that elaboration resolves to a `kgen.call`",
            )),
            _ => Err(self.refuse(ctx, "whose operands its form does not take")),
        }
    }

    /// The lanes a lane op computes from `operands`, each of its lanes'
    /// [`ScalarTy`] as the native ABI holds it, or as an LLVM vector of
    /// [`Self::lanes`] of them ([`Self::lanes_of`]).
    fn compute(&mut self, ctx: &mut Context, form: Form, operands: &[Value]) -> Result<Value> {
        match (form, operands) {
            (Form::Binary(operator), [lhs, rhs]) => {
                let scalar = self.lane(ctx, *lhs)?;
                let flags = self.fastmath(ctx)?;
                let (lhs, rhs) = (
                    self.lanes_of(ctx, *lhs, scalar)?,
                    self.lanes_of(ctx, *rhs, scalar)?,
                );
                self.binary(ctx, operator, scalar, (lhs, rhs), flags)
            }
            (Form::Compare, [lhs, rhs]) => {
                let predicate = self.predicate(ctx)?;
                let scalar = self.lane(ctx, *lhs)?;
                let (lhs, rhs) = (
                    self.lanes_of(ctx, *lhs, scalar)?,
                    self.lanes_of(ctx, *rhs, scalar)?,
                );
                self.compare(ctx, predicate, scalar, lhs, rhs)
            }
            (Form::Lane(op), [first, ..]) => {
                let scalar = self.lane(ctx, *first)?;
                let flags = self.fastmath(ctx)?;
                let values = operands
                    .iter()
                    .map(|value| self.lanes_of(ctx, *value, scalar))
                    .collect::<Result<_>>()?;
                self.pop(ctx, op, scalar, values, flags)
            }
            (Form::Neg, [value]) => {
                let scalar = self.lane(ctx, *value)?;
                let value = self.lanes_of(ctx, *value, scalar)?;
                self.neg(ctx, scalar, value)
            }
            (Form::Not, [value]) => {
                let value = self.lanes_of(ctx, *value, ScalarTy::Bool)?;
                let one = self.lane_constant(ctx, ScalarTy::Bool, 1);
                Ok({
                    let op = XorOp::new(ctx, value, one).get_operation();
                    self.push(ctx, op)
                })
            }
            (Form::Cast, [value]) => {
                // Its fast-math flags are read and dropped: upstream's
                // LLVM lowering writes no flags on a cast.
                self.fastmath(ctx)?;
                let source = self.lane(ctx, *value)?;
                let result = self.op.deref(ctx).get_result(0);
                let target = self.lane(ctx, result)?;
                let value = self.lanes_of(ctx, *value, source)?;
                self.numeric_cast(ctx, source, target, value)
            }
            _ => Err(self.refuse(ctx, "whose operands its form does not take")),
        }
    }

    /// A scalar or zero-sized constant: the `llvm.constant` of its
    /// image's bytes, an `llvm.undef` scalar for `#interp.uninitmem`, and
    /// an `llvm.undef` empty struct for a zero-sized value, as the MIR
    /// lowering's `lower_const` erases its register.
    fn constant(&mut self, ctx: &mut Context) -> Result<Value> {
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        let data = ConstantData::of(ctx, self.converter, self.op)
            .map_err(|what| self.refuse(ctx, &what))?;
        match (self.converter.lower(ctx, &self.function, result)?, data) {
            (LowerTy::ZeroSized, _) => {
                let empty = self.convert(ctx, result)?;
                let undef = UndefOp::new(ctx, empty).get_operation();
                Ok(self.push(ctx, undef))
            }
            (LowerTy::Scalar(scalar), ConstantData::Uninit) => {
                let ty = scalar.handle(ctx);
                let undef = UndefOp::new(ctx, ty).get_operation();
                Ok(self.push(ctx, undef))
            }
            (LowerTy::Scalar(scalar), ConstantData::Value(value)) => {
                let ty = self.converter.ty(ctx, result)?;
                let image = materialized(self.converter, &value, &ty)
                    .map_err(|what| self.refuse(ctx, &what))?;
                if !image.relocations.is_empty() {
                    return Err(self.refuse(ctx, "whose scalar holds an address"));
                }
                scalar_constant(ctx, self.rewriter, &self.loc, scalar, &image.bytes)
                    .map_err(|what| self.refuse(ctx, &what))
            }
            (LowerTy::Aggregate { .. }, _) => {
                Err(self.refuse(ctx, "whose data `lower-global-pop-to-llvm` converts"))
            }
        }
    }

    /// Give the op's result the value `value` computes, cast to the
    /// result's type for the ops that read it.
    fn define(&mut self, ctx: &mut Context, value: Value) -> Result<()> {
        let result = self.op.deref(ctx).get_result(0);
        let ty = result.get_type(ctx);
        if self.convert(ctx, ty)? != value.get_type(ctx) {
            return Err(self.refuse(
                ctx,
                "whose result converts to other than the value it computes",
            ));
        }
        let defined = cast(ctx, self.rewriter, &self.loc, value, ty);
        self.rewriter.replace_value_uses_with(ctx, result, defined);
        Ok(())
    }

    /// The scalar type the native ABI holds `value` as, the operand type
    /// the op computes over; a multi-lane `!kgen.simd`'s lane
    /// ([`simd::vector_lane`]).
    fn lane(&self, ctx: &Context, value: Value) -> Result<ScalarTy> {
        let ty = value.get_type(ctx);
        if simd::is_multi_lane(ctx, ty) {
            let (dtype, _) = self.vector_shape(ctx, ty)?;
            return Ok(simd::vector_lane(dtype));
        }
        match self
            .converter
            .lower(ctx, &self.function, value.get_type(ctx))?
        {
            LowerTy::Scalar(scalar) => Ok(scalar),
            _ => Err(self.refuse(ctx, "over a value no scalar holds")),
        }
    }

    /// `value` cast to `scalar`'s LLVM type.
    fn scalar(&mut self, ctx: &mut Context, value: Value, scalar: ScalarTy) -> Value {
        let ty = scalar.handle(ctx);
        cast(ctx, self.rewriter, &self.loc, value, ty)
    }

    /// The LLVM type the converter gives the dialect type `ty`.
    fn convert(&self, ctx: &Context, ty: TypeHandle) -> Result<TypeHandle> {
        self.converter.convert(ctx, &self.function, ty)
    }

    /// The LLVM fast-math flags the op carries, none when it carries none.
    fn fastmath(&self, ctx: &Context) -> Result<FastmathFlagsAttr> {
        fastmath(ctx, self.op)
            .map(|flags| export_constant(ctx, self.converter.params(), &flags))
            .transpose()
            .map(|flags| fastmath_attr(flags.as_ref()))
    }

    /// The compare's predicate, `pop.cmp`'s or `index.cmp`'s.
    fn predicate(&self, ctx: &Context) -> Result<CmpPredicate> {
        let predicate = Operation::get_op::<CmpOp>(self.op, ctx)
            .and_then(|cmp| cmp.predicate(ctx))
            .map(PayloadCmpPred::export)
            .or_else(|| {
                Operation::get_op::<IndexCmpOp>(self.op, ctx)
                    .and_then(|cmp| cmp.predicate(ctx))
                    .map(PayloadIndexPred::export)
            });
        predicate.map_or_else(
            || input_err!(self.loc.clone(), "a compare carries its `pred`"),
            Ok,
        )
    }

    /// `pop.select`: an `llvm.select` of two scalars, or of two aggregates'
    /// addresses, the chosen bytes copied into fresh storage, as the MIR
    /// lowering's `lower_select` does; an `llvm.undef` empty struct for a
    /// zero-sized result.
    fn select(
        &mut self,
        ctx: &mut Context,
        condition: Value,
        yes: Value,
        no: Value,
    ) -> Result<Value> {
        let condition = self.scalar(ctx, condition, ScalarTy::Bool);
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        match self.converter.lower(ctx, &self.function, result)? {
            LowerTy::Scalar(scalar) => {
                let (yes, no) = (self.scalar(ctx, yes, scalar), self.scalar(ctx, no, scalar));
                Ok({
                    let op = SelectOp::new(ctx, condition, yes, no).get_operation();
                    self.push(ctx, op)
                })
            }
            LowerTy::Aggregate { layout, .. } => {
                let ptr = pointer(ctx);
                let yes = cast(ctx, self.rewriter, &self.loc, yes, ptr);
                let no = cast(ctx, self.rewriter, &self.loc, no, ptr);
                let chosen = {
                    let op = SelectOp::new(ctx, condition, yes, no).get_operation();
                    self.push(ctx, op)
                };
                let entry = self.entry(ctx)?;
                let storage = entry_storage(ctx, self.rewriter, entry, &self.loc, layout);
                mem_copy(ctx, self.rewriter, &self.loc, storage, chosen, layout.size);
                Ok(storage)
            }
            LowerTy::ZeroSized => {
                let empty = self.convert(ctx, result)?;
                Ok({
                    let op = UndefOp::new(ctx, empty).get_operation();
                    self.push(ctx, op)
                })
            }
        }
    }

    /// Trap with `category` when `condition` holds, or when any lane of
    /// an `<N x i1>` `condition` does: an `hlcf.if` on it whose `then`
    /// region calls `mjrt_trap`, as the MIR lowering's trap block does.
    fn trap_if(
        &mut self,
        ctx: &mut Context,
        condition: Value,
        category: TrapCategory,
    ) -> Result<()> {
        let condition = if condition.get_type(ctx) == i1(ctx) {
            condition
        } else {
            self.any_lane(ctx, condition)?
        };
        let guard = IfOp::new(ctx, condition, Vec::new(), 0).get_operation();
        let then_yield = yielding_block(ctx, guard, 0, &self.loc);
        yielding_block(ctx, guard, 1, &self.loc);
        insert(ctx, self.rewriter, guard, &self.loc);
        self.rewriter
            .set_insertion_point(OpInsertionPoint::BeforeOperation(then_yield));
        let code = integer(
            ctx,
            self.rewriter,
            &self.loc,
            32,
            u64::from(category.code()),
        );
        let call = CallOp::new(
            ctx,
            CallOpCallable::Direct(Identifier::try_from(TRAP)?),
            runtime_type(ctx, TRAP),
            vec![code],
        );
        insert(ctx, self.rewriter, call.get_operation(), &self.loc);
        self.rewriter
            .set_insertion_point(OpInsertionPoint::BeforeOperation(self.op));
        *self.traps = true;
        Ok(())
    }

    /// The entry block of the op's function.
    fn entry(&self, ctx: &Context) -> Result<Ptr<pliron::basic_block::BasicBlock>> {
        entry_block(ctx, self.func).map_or_else(
            || input_err!(self.loc.clone(), "an `llvm.func` has its entry block"),
            Ok,
        )
    }

    /// Insert `op` and return its one result.
    fn push(&mut self, ctx: &Context, op: Ptr<Operation>) -> Value {
        insert(ctx, self.rewriter, op, &self.loc);
        op.deref(ctx).get_result(0)
    }

    /// The refusal of the op, `what` saying why.
    fn refuse(&self, ctx: &Context, what: &str) -> pliron::result::Error {
        let name = op_name(ctx, self.op);
        carried(
            self.loc.clone(),
            PlironError {
                function: Some(self.function.clone()),
                kind: PlironErrorKind::Unsupported {
                    construct: format!("`{name}` in `{}`, {what}", self.function),
                },
                location: None,
            },
        )
    }
}

/// Whether an operand or the result of `op` is a `!kgen.simd` of other
/// than one lane, which the native ABI holds as its storage's address.
fn holds_vector(ctx: &Context, op: Ptr<Operation>) -> bool {
    let operation = op.deref(ctx);
    operation
        .operands()
        .chain(operation.results())
        .any(|value| simd::is_multi_lane(ctx, value.get_type(ctx)))
}

/// The `i1` type, an `llvm` condition.
fn i1(ctx: &Context) -> TypeHandle {
    IntegerType::get(ctx, 1, Signedness::Signless).into()
}
