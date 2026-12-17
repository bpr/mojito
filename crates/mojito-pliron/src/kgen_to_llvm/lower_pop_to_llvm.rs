//! `lower-pop-to-llvm`, upstream's fourth pass of the lowering to LLVM: the
//! scalar `pop` ops and MLIR's `index` ops to `llvm` ops.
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
//! - `pop.select`, an `llvm.select` of two scalars, or of two aggregates'
//!   addresses whose chosen bytes are copied into fresh storage, as
//!   `lower/pointers.rs` selects them;
//! - `pop.cast_to_builtin`, `pop.cast_from_builtin`, `pop.dtype_to_ui8`,
//!   and `pop.dtype_from_ui8`, each its operand, of one LLVM type;
//! - `pop.string_size` and `pop.string_address`, the fields of a
//!   `!kgen.string`'s `MjStrDesc` descriptor.
//!
//! An integer division or remainder that the VM traps on a zero divisor
//! traps in an `hlcf.if` on that divisor, whose `then` region calls
//! `mjrt_trap`, as the MIR lowering's trap block does; `lower-control-flow`
//! turns it into blocks. `mjrt_trap` is declared once in the module.
//!
//! A lane op over a multi-lane `!kgen.simd`, whose value is its storage's
//! address, stays in the body for the legality check to name, as a
//! partial conversion leaves an op no pattern matches; R3194 owns its
//! vector lowering. A `mojito.operator_call`, an operator through a trait
//! bound that elaboration resolves to a call, is refused as an
//! elaboration bug.

mod arith;

use std::rc::Rc;

use pliron::builtin::op_interfaces::{
    CallOpCallable, SingleBlockRegionInterface, SymbolOpInterface,
};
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
use pliron::linked_list::ContainsLinkedList;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed, TypedHandle};
use pliron::value::Value;
use pliron_llvm::attributes::FastmathFlagsAttr;
use pliron_llvm::op_interfaces::BinArithOp;
use pliron_llvm::ops::{CallOp, FuncOp, LoadOp, SelectOp, UndefOp, XorOp};
use pliron_llvm::types::{FuncType, VoidType};

use mojito_ast::ast::InfixOp;
use mojito_dialect::hlcf::interfaces::op_name;
use mojito_dialect::hlcf::ops::IfOp;
use mojito_dialect::index::PayloadIndexPred;
use mojito_dialect::index::{
    AddOp as IndexAddOp, AndOp as IndexAndOp, CmpOp as IndexCmpOp, DivSOp as IndexDivSOp,
    MulOp as IndexMulOp, ShrSOp as IndexShrSOp, SubOp as IndexSubOp,
};
use mojito_dialect::kgen::constant::export_constant;
use mojito_dialect::kgen::types::SimdWidthSlot;
use mojito_dialect::mojito::scalar::{NotOp, OperatorCallOp};
use mojito_dialect::pop::scalar::PayloadCmpPred;
use mojito_dialect::pop::scalar::{
    AbsOp, AddOp, CastFromBuiltinOp, CastToBuiltinOp, CeilOp, CmpOp, DTypeFromUi8Op, DTypeToUi8Op,
    DivOp, FloorDivOp, FloorOp, FmaOp, MaxOp, MinOp, MulOp, NegOp, RemOp, RoundOp,
    SelectOp as PopSelectOp, ShlOp, ShrOp, SimdAndOp, SimdOrOp, SimdXorOp, StringAddressOp,
    StringSizeOp, SubOp, TruncOp, fastmath, simd_lanes,
};
use mojito_dialect::pop::simd::CastOp;
use mojito_native::native::rt_abi;
use mojito_types::mlir::{CmpPredicate, PopOp};

use super::carried;
use super::llvm_lowering_utils::{
    byte_offset, cast, entry_storage, insert, integer, mem_copy, pointer, yielding_block,
};
use super::type_converter::TypeConverter;
use crate::lower::{LowerTy, ScalarTy, c_abi_type, fastmath_attr};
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
        };
        let converted = apply_dialect_conversion(ctx, &mut conversion, op)?;
        let declared = conversion.traps && declare_runtime(ctx, module, TRAP)?;
        let mut result = PassResult::default();
        result.ir_changed = converted | IRStatus::from(declared);
        Ok(result)
    }
}

/// The runtime function a trap calls.
const TRAP: &str = "mjrt_trap";

/// The conversion of the scalar ops, noting whether one traps.
struct PopToLlvm<'a> {
    converter: &'a TypeConverter,
    traps: bool,
}

impl DialectConversion for PopToLlvm<'_> {
    /// A scalar op in an `llvm.func`, but a lane op over multi-lane
    /// lanes, which stays for the legality check to name.
    fn can_convert_op(&self, ctx: &Context, op: Ptr<Operation>) -> bool {
        Form::of(ctx, op).is_some_and(|form| !form.computes_lanes() || !holds_vector(ctx, op))
            && enclosing_function(ctx, op).is_some()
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
        };
        let value = site.lower(ctx, form)?;
        site.define(ctx, value)?;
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
    Select,
    /// An op whose result is its operand, of one LLVM type.
    Identity,
    StringSize,
    StringAddress,
    OperatorCall,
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
    (Operation::is_op::<PopSelectOp>, Form::Select),
    (Operation::is_op::<CastToBuiltinOp>, Form::Identity),
    (Operation::is_op::<CastFromBuiltinOp>, Form::Identity),
    (Operation::is_op::<DTypeToUi8Op>, Form::Identity),
    (Operation::is_op::<DTypeFromUi8Op>, Form::Identity),
    (Operation::is_op::<StringSizeOp>, Form::StringSize),
    (Operation::is_op::<StringAddressOp>, Form::StringAddress),
    (Operation::is_op::<OperatorCallOp>, Form::OperatorCall),
];

impl Form {
    /// The form of `op`, if the pass converts it.
    fn of(ctx: &Context, op: Ptr<Operation>) -> Option<Self> {
        FORMS
            .iter()
            .find(|(is, _)| is(op, ctx))
            .map(|(_, form)| *form)
    }

    /// Whether the form computes its operands' lanes, rather than moving
    /// a value whole.
    const fn computes_lanes(self) -> bool {
        matches!(
            self,
            Self::Binary(_) | Self::Compare | Self::Lane(_) | Self::Neg | Self::Not | Self::Cast
        )
    }
}

/// One scalar op being converted, in the `llvm.func` `func` named
/// `function`, its `llvm` ops inserted before it at its location.
struct Site<'a, 'r> {
    converter: &'a TypeConverter,
    rewriter: &'r mut DialectConversionRewriter,
    loc: Location,
    function: String,
    func: Ptr<Operation>,
    op: Ptr<Operation>,
    traps: &'r mut bool,
}

impl Site<'_, '_> {
    /// The `llvm` value the op computes, by its form.
    fn lower(&mut self, ctx: &mut Context, form: Form) -> Result<Value> {
        let operands: Vec<Value> = self.op.deref(ctx).operands().collect();
        match (form, operands.as_slice()) {
            (Form::Binary(operator), [lhs, rhs]) => {
                let scalar = self.lane(ctx, *lhs)?;
                let flags = self.fastmath(ctx)?;
                let (lhs, rhs) = (
                    self.scalar(ctx, *lhs, scalar),
                    self.scalar(ctx, *rhs, scalar),
                );
                self.binary(ctx, operator, scalar, (lhs, rhs), flags)
            }
            (Form::Compare, [lhs, rhs]) => {
                let predicate = self.predicate(ctx)?;
                let scalar = self.lane(ctx, *lhs)?;
                let (lhs, rhs) = (
                    self.scalar(ctx, *lhs, scalar),
                    self.scalar(ctx, *rhs, scalar),
                );
                self.compare(ctx, predicate, scalar, lhs, rhs)
            }
            (Form::Lane(op), [first, ..]) => {
                let scalar = self.lane(ctx, *first)?;
                let flags = self.fastmath(ctx)?;
                let values = operands
                    .iter()
                    .map(|value| self.scalar(ctx, *value, scalar))
                    .collect();
                self.pop(ctx, op, scalar, values, flags)
            }
            (Form::Neg, [value]) => {
                let scalar = self.lane(ctx, *value)?;
                let value = self.scalar(ctx, *value, scalar);
                self.neg(ctx, scalar, value)
            }
            (Form::Not, [value]) => {
                let value = self.scalar(ctx, *value, ScalarTy::Bool);
                let one = integer(ctx, self.rewriter, &self.loc, 1, 1);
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
                let value = self.scalar(ctx, *value, source);
                self.numeric_cast(ctx, source, target, value)
            }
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
            (Form::OperatorCall, _) => Err(self.refuse(
                ctx,
                "an operator through a trait bound that elaboration resolves to a `kgen.call`",
            )),
            _ => Err(self.refuse(ctx, "whose operands its form does not take")),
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
    /// the op computes over.
    fn lane(&self, ctx: &Context, value: Value) -> Result<ScalarTy> {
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
                let entry = Operation::get_op::<FuncOp>(self.func, ctx)
                    .and_then(|func| func.get_entry_block(ctx));
                let Some(entry) = entry else {
                    return input_err!(self.loc.clone(), "an `llvm.func` has its entry block");
                };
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

    /// Trap with `category` when `condition` holds: an `hlcf.if` on it
    /// whose `then` region calls `mjrt_trap`, as the MIR lowering's trap
    /// block does.
    fn trap_if(
        &mut self,
        ctx: &mut Context,
        condition: Value,
        category: TrapCategory,
    ) -> Result<()> {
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

/// The `llvm.func` enclosing `op`, if any.
fn enclosing_function(ctx: &Context, op: Ptr<Operation>) -> Option<Ptr<Operation>> {
    std::iter::successors(op.deref(ctx).get_parent_op(ctx), |parent| {
        parent.deref(ctx).get_parent_op(ctx)
    })
    .find(|parent| Operation::is_op::<FuncOp>(*parent, ctx))
}

/// The LLVM type of the runtime function `symbol`, by its runtime
/// contract row.
fn runtime_type(ctx: &Context, symbol: &str) -> TypedHandle<FuncType> {
    let signature = rt_abi::find_symbol(symbol);
    let ret = signature
        .and_then(|signature| signature.ret)
        .map_or_else(|| VoidType::get(ctx).into(), |ty| c_abi_type(ctx, ty));
    let params = signature.map_or_default(|signature| {
        signature
            .params
            .iter()
            .map(|(_, ty)| c_abi_type(ctx, *ty))
            .collect()
    });
    FuncType::get(ctx, ret, params, false)
}

/// Declare the runtime function `symbol` in `module` unless the module
/// already holds a function of that name, and return whether it did.
fn declare_runtime(ctx: &mut Context, module: ModuleOp, symbol: &str) -> Result<bool> {
    let declared = module
        .get_body(ctx, 0)
        .deref(ctx)
        .iter(ctx)
        .filter_map(|op| Operation::get_op::<FuncOp>(op, ctx))
        .any(|func| func.get_symbol_name(ctx).to_string() == symbol);
    if declared {
        return Ok(false);
    }
    let name = Identifier::try_from(symbol)?;
    let func_ty = runtime_type(ctx, symbol);
    let func = FuncOp::new(ctx, name, func_ty);
    module.append_operation(ctx, func.get_operation(), 0);
    Ok(true)
}

/// Whether an operand or the result of `op` is a `!kgen.simd` of other
/// than one lane, which the native ABI holds as its storage's address.
fn holds_vector(ctx: &Context, op: Ptr<Operation>) -> bool {
    let operation = op.deref(ctx);
    operation
        .operands()
        .chain(operation.results())
        .any(|value| {
            simd_lanes(ctx, value.get_type(ctx))
                .is_some_and(|(width, _)| width != SimdWidthSlot::Known(1))
        })
}

/// The `i1` type, an `llvm` condition.
fn i1(ctx: &Context) -> TypeHandle {
    IntegerType::get(ctx, 1, Signedness::Signless).into()
}

/// The symbol name of the `llvm.func` `func`.
fn symbol_name(ctx: &Context, func: Ptr<Operation>) -> String {
    Operation::get_op::<FuncOp>(func, ctx)
        .map_or_default(|func| func.get_symbol_name(ctx).to_string())
}
