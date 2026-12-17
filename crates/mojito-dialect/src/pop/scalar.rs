//! Upstream POP's scalar ops (`POPOps.td`).
//!
//! - The lane ops, over operands and a result of one `!kgen.simd` type
//!   (upstream's `SameOperandsAndResultType`): the arithmetic `pop.add`,
//!   `pop.sub`, `pop.mul`, `pop.div`, `pop.floordiv`, `pop.rem`,
//!   `pop.max`, `pop.min`, and `pop.fma`; the shifts `pop.shl` and
//!   `pop.shr`; the bitwise `pop.simd.and`, `pop.simd.or`, and
//!   `pop.simd.xor`; and the unary `pop.neg`, `pop.abs`, `pop.round`,
//!   `pop.floor`, `pop.ceil`, and `pop.trunc`. Each admits the lane
//!   dtypes its upstream type constraint names ([`LaneKinds`]).
//! - `pop.cmp`, a compare under its `#kgen.cmp_pred` into `bool` lanes.
//! - `pop.select` of one of two values of one type.
//! - `pop.cast_to_builtin` and `pop.cast_from_builtin`, between a
//!   `!kgen.scalar` and the MLIR builtin type it is.
//! - The reads of a `!kgen.string` (`pop.string.size`,
//!   `pop.string.address`), a `!kgen.dtype`'s `ui8` code
//!   (`pop.dtype.to_ui8`, `pop.dtype.from_ui8`), and the pointer ops
//!   `pop.pointer_to_index` and `pop.offset`.
//!
//! An inner `.` of an upstream mnemonic is `_`, as Pliron's op names are
//! identifiers: `pop.simd_and`, `pop.string_size`. Every op is `Pure` or
//! `NoMemoryEffect` upstream, so none is kept when nothing reads it; a
//! division or remainder may trap ([`ScalarEffects`]).
//!
//! As gaps (`docs/notes/hlcf-dialect.md` §Scalars), a compare also reads
//! and yields the `Bool` struct where upstream's lanes are
//! `!kgen.scalar<bool>` (R3079), `pop.string_address` yields a `Pointer`
//! of `ui8` where upstream's is a `!kgen.pointer` of `si8` (R3095), and a
//! `fastmathFlags` is a `kgen.param_expr` over the `#pop.fmf` text MIR's
//! constant holds, with its form gap.

use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
    SameOperandsAndResultType, SameOperandsType, SameResultsType,
};
use pliron::builtin::types::{IntegerType, Signedness};

use crate::mojito::IndexType;
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, format, op_interface,
    op_interface_impl, pliron_attr, pliron_op,
};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_ast::ast::Dtype;
use mojito_mir::mir::core::Effects;
use mojito_mir::mir::fold::{self as rules, Side};
use mojito_types::mlir::{CmpPredicate, LaneKinds};
use mojito_types::types::{SimdDtype, SimdWidth, Ty, TyKind, held_alike, storage_ty};

use crate::export::{ScalarForm, scalar_form};
use crate::fold::{FoldAdaptor, FoldInterface, FoldResult};
use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::{is_bool_scalar, new_op};
use crate::kgen::constant::{Constant, constant_of, set_constant};
use crate::kgen::types::{
    DTypeType, PointerType, SimdDtypeSlot, SimdType, SimdWidthSlot, StringType,
};
use crate::mojito::scalar::ATTR_KEY_MOJITO_FASTMATH_FORM;
use crate::pop::memory::pointer_struct;
use crate::types::{ExportContext, PayloadDtype, export_type, import_type, read};

pliron::dict_key!(
    /// The key of a compare's predicate ([`CmpPredAttr`], or
    /// [`crate::index::CmpPredicateAttr`]).
    ATTR_KEY_PRED,
    "pred"
);
pliron::dict_key!(
    /// The key of a `pop.add`'s, `pop.sub`'s, `pop.mul`'s, or `pop.fma`'s
    /// fast-math flags, a `kgen.param_expr` over the `#pop.fmf` text.
    ATTR_KEY_FASTMATH,
    "fastmathFlags"
);

/// `#kgen.cmp_pred<p>`: upstream's `KGEN_CmpPredicateAttr`, a `pop.cmp`'s
/// predicate, whose ordering follows the lanes' signedness.
#[pliron_attr(name = "kgen.cmp_pred", format = "`<` $0 `>`", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct CmpPredAttr(pub PayloadCmpPred);

/// A `#kgen.cmp_pred`'s predicate.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadCmpPred {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl PayloadCmpPred {
    /// The predicate of `predicate`; `None` for an unsigned one, which is
    /// `index.cmp`'s alone.
    pub const fn import(predicate: CmpPredicate) -> Option<Self> {
        Some(match predicate {
            CmpPredicate::Eq => Self::Eq,
            CmpPredicate::Ne => Self::Ne,
            CmpPredicate::Lt => Self::Lt,
            CmpPredicate::Le => Self::Le,
            CmpPredicate::Gt => Self::Gt,
            CmpPredicate::Ge => Self::Ge,
            CmpPredicate::Ult | CmpPredicate::Ule | CmpPredicate::Ugt | CmpPredicate::Uge => {
                return None;
            }
        })
    }

    /// The predicate this payload stands for.
    pub const fn export(self) -> CmpPredicate {
        match self {
            Self::Eq => CmpPredicate::Eq,
            Self::Ne => CmpPredicate::Ne,
            Self::Lt => CmpPredicate::Lt,
            Self::Le => CmpPredicate::Le,
            Self::Gt => CmpPredicate::Gt,
            Self::Ge => CmpPredicate::Ge,
        }
    }
}

/// What a scalar op may do besides computing its result, as MIR's core
/// rows say: nothing, or, for a division or remainder, trap. Upstream
/// declares those `NoMemoryEffect` and the rest `Pure`.
#[op_interface]
pub trait ScalarEffects {
    /// The op's effects.
    fn effects(&self) -> Effects;

    fn verify(_op: &dyn Op, _ctx: &Context) -> Result<()>
    where
        Self: Sized,
    {
        Ok(())
    }
}

/// The fast-math flags `op` carries, and their form gap.
pub fn fastmath(ctx: &Context, op: Ptr<Operation>) -> Option<Constant> {
    constant_of(ctx, op, &ATTR_KEY_FASTMATH, &ATTR_KEY_MOJITO_FASTMATH_FORM)
}

/// Set `flags` on `op` as its fast-math flags.
pub fn set_fastmath(ctx: &Context, op: Ptr<Operation>, flags: Constant) {
    set_constant(
        ctx,
        op,
        &ATTR_KEY_FASTMATH,
        &ATTR_KEY_MOJITO_FASTMATH_FORM,
        flags,
    );
}

/// The lanes of a `!kgen.simd`: a dtype, KGEN's `address`, or a
/// parameter's dtype an instance closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lanes {
    Known(Dtype),
    Address,
    Unbound,
}

/// The width and lanes of `ty` when it is a `!kgen.simd`.
pub fn simd_lanes(ctx: &Context, ty: TypeHandle) -> Option<(SimdWidthSlot, Lanes)> {
    read::<SimdType>(ctx, ty).map(|simd| {
        let lanes = match simd.dtype {
            SimdDtypeSlot::Known(PayloadDtype(dtype)) => Lanes::Known(dtype),
            SimdDtypeSlot::Address => Lanes::Address,
            SimdDtypeSlot::Expr(_) => Lanes::Unbound,
        };
        (simd.width, lanes)
    })
}

/// The MLIR builtin type a width-one `!kgen.simd` of `dtype` is, as
/// MIR's `builtin.cast` pairs them: `index` for an `Int`'s storage, `i1`
/// for a `Bool`'s, and `ui8` for a `UInt8`'s.
pub fn builtin_of(ctx: &Context, dtype: Dtype) -> Option<TypeHandle> {
    Some(match dtype {
        Dtype::Int => IndexType::get(ctx).into(),
        Dtype::Bool => IntegerType::get(ctx, 1, Signedness::Signless).into(),
        Dtype::UInt8 => IntegerType::get(ctx, 8, Signedness::Unsigned).into(),
        _ => return None,
    })
}

/// `!kgen.scalar<index>`, upstream's `IndexScalar`: an `Int`'s storage.
pub fn index_scalar(ctx: &Context) -> Result<TypeHandle> {
    import_type(ctx, &storage_ty(&Ty::int()))
}

/// What the built-in operator `op` folds to (upstream's `pop.add`,
/// `pop.cmp`, `index.add`, and the rest, `POPOpsFolders.cpp`): the constant
/// it computes over constants, the answer of an integer compared with
/// itself, or the operand it leaves as it is.
pub(crate) fn fold_operator(
    ctx: &Context,
    op: Ptr<Operation>,
    adaptor: &FoldAdaptor<'_>,
) -> Option<FoldResult> {
    let operands: Vec<Value> = op.deref(ctx).operands().collect();
    let dest = op.deref(ctx).get_result(0);
    match (scalar_form(ctx, op)?, operands.as_slice()) {
        (ScalarForm::Binary(operator), &[lhs, rhs]) => {
            let (left, right) = (adaptor.held(ctx, lhs)?, adaptor.held(ctx, rhs)?);
            if lhs != rhs && left.constant.is_none() && right.constant.is_none() {
                return None;
            }
            let dest = adaptor.ty(ctx, dest)?;
            let (left, right) = (left.operand(), right.operand());
            let itself = (lhs == rhs)
                .then(|| rules::self_comparison(operator, left.ty, &dest))
                .flatten();
            if let Some(k) = itself.or_else(|| rules::binary(operator, &left, &right, &dest)) {
                return Some(FoldResult::Constant(k));
            }
            let kept = match rules::binary_operand(operator, &left, &right, &dest)? {
                Side::Left => lhs,
                Side::Right => rhs,
            };
            adaptor.forward(ctx, kept)
        }
        (ScalarForm::Unary(operator), &[operand]) => {
            let operand = adaptor.held(ctx, operand)?;
            rules::unary(operator, &operand.operand(), &adaptor.ty(ctx, dest)?)
                .map(FoldResult::Constant)
        }
        _ => None,
    }
}

/// Give each operator op its fold ([`fold_operator`]).
macro_rules! operator_folds {
    ($($op:ident),* $(,)?) => {
        $(
            #[op_interface_impl]
            impl FoldInterface for $op {
                fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
                    $crate::pop::scalar::fold_operator(ctx, self.get_operation(), adaptor)
                }
            }
        )*
    };
}
pub(crate) use operator_folds;

/// Declare a lane op: its struct, constructor, effects, and the lane
/// check of [`verify_lanes`].
macro_rules! lane_op {
    (
        $(#[$doc:meta])*
        $op:ident, $name:tt, $arity:tt, $lanes:expr, fastmath: $fastmath:tt, effects: $effects:expr
    ) => {
        $(#[$doc])*
        #[pliron_op(
            name = $name,
            format,
            interfaces = [
                NRegionsInterface<0>,
                NOpdsInterface<$arity>,
                NResultsInterface<1>,
                OneResultInterface,
                SameOperandsType,
                SameResultsType,
                SameOperandsAndResultType
            ]
        )]
        pub struct $op;

        impl $op {
            /// The op over `operands`, typed `result`.
            pub fn new(ctx: &mut Context, operands: Vec<Value>, result: TypeHandle) -> Self {
                new_op(ctx, vec![result], operands, 0)
            }
        }

        #[op_interface_impl]
        impl ScalarEffects for $op {
            fn effects(&self) -> Effects {
                $effects
            }
        }

        #[op_interface_impl]
        impl SideEffects for $op {
            fn has_side_effects(&self, _ctx: &Context) -> bool {
                false
            }
        }

        impl Verify for $op {
            fn verify(&self, ctx: &Context) -> Result<()> {
                verify_lanes(self, ctx, $lanes, $fastmath)
            }
        }
    };
}

/// Declare an op whose verifier is `$verify`, a function of the op.
macro_rules! scalar_op {
    (
        $(#[$doc:meta])*
        $op:ident, $name:tt, [$($interface:ty),*], $verify:path
    ) => {
        $(#[$doc])*
        #[pliron_op(
            name = $name,
            format,
            interfaces = [NRegionsInterface<0>, NResultsInterface<1>, OneResultInterface $(, $interface)*]
        )]
        pub struct $op;

        impl $op {
            /// The op over `operands`, typed `result`.
            pub fn new(ctx: &mut Context, operands: Vec<Value>, result: TypeHandle) -> Self {
                new_op(ctx, vec![result], operands, 0)
            }
        }

        #[op_interface_impl]
        impl ScalarEffects for $op {
            fn effects(&self) -> Effects {
                Effects::PURE
            }
        }

        #[op_interface_impl]
        impl SideEffects for $op {
            fn has_side_effects(&self, _ctx: &Context) -> bool {
                false
            }
        }

        impl Verify for $op {
            fn verify(&self, ctx: &Context) -> Result<()> {
                $verify(*self, ctx)
            }
        }
    };
}

lane_op!(
    /// `pop.add`: the lanes' sum, under its `fastmathFlags`.
    AddOp, "pop.add", 2, LaneKinds::Numeric, fastmath: true, effects: Effects::PURE
);
lane_op!(
    /// `pop.sub`: the lanes' difference, under its `fastmathFlags`.
    SubOp, "pop.sub", 2, LaneKinds::Numeric, fastmath: true, effects: Effects::PURE
);
lane_op!(
    /// `pop.mul`: the lanes' product, under its `fastmathFlags`.
    MulOp, "pop.mul", 2, LaneKinds::Numeric, fastmath: true, effects: Effects::PURE
);
lane_op!(
    /// `pop.div`: the lanes' quotient, truncating integer lanes.
    DivOp, "pop.div", 2, LaneKinds::Numeric, fastmath: false, effects: Effects::MAY_TRAP
);
lane_op!(
    /// `pop.floordiv`: the lanes' quotient, rounded toward negative
    /// infinity.
    FloorDivOp, "pop.floordiv", 2, LaneKinds::Numeric, fastmath: false, effects: Effects::MAY_TRAP
);
lane_op!(
    /// `pop.rem`: the lanes' truncating remainder.
    RemOp, "pop.rem", 2, LaneKinds::Numeric, fastmath: false, effects: Effects::MAY_TRAP
);
lane_op!(
    /// `pop.max`: the lanes' maximum (`maxnum` of float lanes).
    MaxOp, "pop.max", 2, LaneKinds::NumericOrBool, fastmath: false, effects: Effects::PURE
);
lane_op!(
    /// `pop.min`: the lanes' minimum (`minnum` of float lanes).
    MinOp, "pop.min", 2, LaneKinds::NumericOrBool, fastmath: false, effects: Effects::PURE
);
lane_op!(
    /// `pop.shl`: the lanes shifted left.
    ShlOp, "pop.shl", 2, LaneKinds::Integral, fastmath: false, effects: Effects::PURE
);
lane_op!(
    /// `pop.shr`: the lanes shifted right, arithmetically for signed lanes.
    ShrOp, "pop.shr", 2, LaneKinds::Integral, fastmath: false, effects: Effects::PURE
);
lane_op!(
    /// `pop.simd.and`: the lanes' bitwise and.
    SimdAndOp, "pop.simd_and", 2, LaneKinds::IntegralOrBool, fastmath: false, effects: Effects::PURE
);
lane_op!(
    /// `pop.simd.or`: the lanes' bitwise or.
    SimdOrOp, "pop.simd_or", 2, LaneKinds::IntegralOrBool, fastmath: false, effects: Effects::PURE
);
lane_op!(
    /// `pop.simd.xor`: the lanes' bitwise exclusive or.
    SimdXorOp, "pop.simd_xor", 2, LaneKinds::IntegralOrBool, fastmath: false, effects: Effects::PURE
);
lane_op!(
    /// `pop.fma`: `a * b + c` per lane, under its `fastmathFlags`.
    FmaOp, "pop.fma", 3, LaneKinds::Numeric, fastmath: true, effects: Effects::PURE
);
lane_op!(
    /// `pop.neg`: the lanes negated.
    NegOp, "pop.neg", 1, LaneKinds::Numeric, fastmath: false, effects: Effects::PURE
);
lane_op!(
    /// `pop.abs`: the lanes' absolute values, wrapping a signed minimum.
    AbsOp, "pop.abs", 1, LaneKinds::NumericOrBool, fastmath: false, effects: Effects::PURE
);
lane_op!(
    /// `pop.round`: the lanes rounded half to even.
    RoundOp, "pop.round", 1, LaneKinds::NumericOrBool, fastmath: false, effects: Effects::PURE
);
lane_op!(
    /// `pop.floor`: the lanes rounded down.
    FloorOp, "pop.floor", 1, LaneKinds::NumericOrBool, fastmath: false, effects: Effects::PURE
);
lane_op!(
    /// `pop.ceil`: the lanes rounded up.
    CeilOp, "pop.ceil", 1, LaneKinds::NumericOrBool, fastmath: false, effects: Effects::PURE
);
lane_op!(
    /// `pop.trunc`: the lanes rounded toward zero.
    TruncOp, "pop.trunc", 1, LaneKinds::NumericOrBool, fastmath: false, effects: Effects::PURE
);

scalar_op!(
    /// `pop.cmp`: its two operands compared lane by lane under its `pred`,
    /// into `bool` lanes of their width.
    CmpOp, "pop.cmp", [NOpdsInterface<2>, SameOperandsType], verify_cmp
);

operator_folds!(
    AddOp, SubOp, MulOp, DivOp, FloorDivOp, ShlOp, ShrOp, SimdAndOp, SimdOrOp, SimdXorOp, NegOp,
    CmpOp
);

impl CmpOp {
    /// The compare of `lhs` and `rhs` under `predicate`, typed `result`.
    pub fn compare(
        ctx: &mut Context,
        predicate: PayloadCmpPred,
        lhs: Value,
        rhs: Value,
        result: TypeHandle,
    ) -> Self {
        let op = Self::new(ctx, vec![lhs, rhs], result);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_PRED.clone(), CmpPredAttr(predicate));
        op
    }

    /// The predicate.
    pub fn predicate(&self, ctx: &Context) -> Option<PayloadCmpPred> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<CmpPredAttr>(&ATTR_KEY_PRED)
            .map(|pred| pred.0)
    }
}

scalar_op!(
    /// `pop.select`: operand 1 where the `!kgen.scalar<bool>` operand 0 is
    /// set, else operand 2.
    SelectOp,
    "pop.select",
    [NOpdsInterface<3>],
    verify_select
);

/// `SelectOp::fold`: the case a constant condition picks, or the one both
/// cases are.
#[op_interface_impl]
impl FoldInterface for SelectOp {
    fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
        let op = self.get_operation().deref(ctx);
        let (condition, on_true, on_false) =
            (op.get_operand(0), op.get_operand(1), op.get_operand(2));
        let picked = if on_true == on_false
            || rules::select_condition(&adaptor.constant(ctx, condition)?)?
        {
            on_true
        } else {
            on_false
        };
        held_alike(
            &adaptor.ty(ctx, op.get_result(0))?,
            &adaptor.ty(ctx, picked)?,
        )
        .then(|| adaptor.forward(ctx, picked))
        .flatten()
    }
}

scalar_op!(
    /// `pop.cast_to_builtin`: a `!kgen.scalar` retyped as the MLIR builtin
    /// type it is.
    CastToBuiltinOp, "pop.cast_to_builtin", [NOpdsInterface<1>, OneOpdInterface], verify_cast_to_builtin
);
scalar_op!(
    /// `pop.cast_from_builtin`: an MLIR builtin value retyped as the
    /// `!kgen.scalar` it is.
    CastFromBuiltinOp, "pop.cast_from_builtin", [NOpdsInterface<1>, OneOpdInterface], verify_cast_from_builtin
);
scalar_op!(
    /// `pop.string.size`: a `!kgen.string`'s byte length, an `index`
    /// scalar.
    StringSizeOp, "pop.string_size", [NOpdsInterface<1>, OneOpdInterface], verify_string_size
);
scalar_op!(
    /// `pop.string.address`: the address of a `!kgen.string`'s first byte.
    StringAddressOp, "pop.string_address", [NOpdsInterface<1>, OneOpdInterface], verify_string_address
);
scalar_op!(
    /// `pop.dtype.to_ui8`: a `!kgen.dtype`'s `ui8` code.
    DTypeToUi8Op, "pop.dtype_to_ui8", [NOpdsInterface<1>, OneOpdInterface], verify_dtype_to_ui8
);
scalar_op!(
    /// `pop.dtype.from_ui8`: the `!kgen.dtype` of a `ui8` code.
    DTypeFromUi8Op, "pop.dtype_from_ui8", [NOpdsInterface<1>, OneOpdInterface], verify_dtype_from_ui8
);
scalar_op!(
    /// `pop.pointer_to_index`: a `!kgen.pointer`'s address, an `index`
    /// scalar.
    PointerToIndexOp, "pop.pointer_to_index", [NOpdsInterface<1>, OneOpdInterface], verify_pointer_to_index
);
scalar_op!(
    /// `pop.offset`: the pointer an `index` count of elements on from its
    /// pointer operand.
    OffsetOp,
    "pop.offset",
    [NOpdsInterface<2>],
    verify_offset
);

/// Upstream's lane op rules beyond `SameOperandsAndResultType`: the type
/// is a `!kgen.simd` (N2), of lanes the op admits, a parameter's dtype
/// judged by the instance that closes it (N3), and only `pop.add`,
/// `pop.sub`, `pop.mul`, and `pop.fma` carry `fastmathFlags` (N4).
fn verify_lanes(op: &dyn Op, ctx: &Context, kinds: LaneKinds, takes_fastmath: bool) -> Result<()> {
    let name = op_name(ctx, op.get_operation());
    let ty = op.get_operation().deref(ctx).get_result(0).get_type(ctx);
    let Some((_, lanes)) = simd_lanes(ctx, ty) else {
        return verify_err!(
            op.loc(ctx),
            "`{name}` computes `!kgen.simd` lanes, not {}",
            ty.disp(ctx)
        );
    };
    let admitted = match lanes {
        Lanes::Known(dtype) => kinds.admits(dtype),
        Lanes::Address => false,
        Lanes::Unbound => true,
    };
    if !admitted {
        return verify_err!(
            op.loc(ctx),
            "`{name}`'s lanes are {}, not {}",
            ty.disp(ctx),
            kinds.describe()
        );
    }
    if !takes_fastmath && fastmath(ctx, op.get_operation()).is_some() {
        return verify_err!(op.loc(ctx), "`{name}` takes no `fastmathFlags`");
    }
    Ok(())
}

/// Upstream's `pop.cmp`: it carries its `pred` (K1), its operands are
/// `!kgen.simd` lanes (K2), and its result the `bool` lanes of their width
/// (K3). As a gap, `Bool` operands and a `Bool` result of width-one lanes
/// stand for `!kgen.scalar<bool>` (R3079).
fn verify_cmp(op: CmpOp, ctx: &Context) -> Result<()> {
    if op.predicate(ctx).is_none() {
        return verify_err!(op.loc(ctx), "`pop.cmp` carries its `pred`");
    }
    let operand = op.get_operation().deref(ctx).get_operand(0).get_type(ctx);
    let result = op.result_type(ctx);
    let bool_struct = |ty| import_type(ctx, &Ty::bool()).is_ok_and(|b| b == ty);
    let width = match simd_lanes(ctx, operand) {
        Some((width, _)) => width,
        None if bool_struct(operand) => SimdWidthSlot::Known(1),
        None => {
            return verify_err!(
                op.loc(ctx),
                "`pop.cmp` compares `!kgen.simd` lanes, not {}",
                operand.disp(ctx)
            );
        }
    };
    let bool_lanes = matches!(
        simd_lanes(ctx, result),
        Some((result_width, Lanes::Known(Dtype::Bool))) if result_width == width
    );
    let scalar = width == SimdWidthSlot::Known(1);
    if !(bool_lanes || (scalar && bool_struct(result))) {
        return verify_err!(
            op.loc(ctx),
            "`pop.cmp` of {} yields its width's `bool` lanes, not {}",
            operand.disp(ctx),
            result.disp(ctx)
        );
    }
    Ok(())
}

/// Upstream's `pop.select`: the condition is a `!kgen.scalar<bool>` (SL1),
/// and both values are of the result's type (`AllTypesMatch`, SL2).
fn verify_select(op: SelectOp, ctx: &Context) -> Result<()> {
    let operation = op.get_operation().deref(ctx);
    let condition = operation.get_operand(0).get_type(ctx);
    let values = [
        operation.get_operand(1).get_type(ctx),
        operation.get_operand(2).get_type(ctx),
    ];
    drop(operation);
    if !is_bool_scalar(ctx, condition) {
        return verify_err!(
            op.loc(ctx),
            "`pop.select`'s condition is a `!kgen.scalar<bool>`, not {}",
            condition.disp(ctx)
        );
    }
    let result = op.result_type(ctx);
    if values.iter().any(|value| *value != result) {
        return verify_err!(
            op.loc(ctx),
            "`pop.select` chooses between values of its result type {}",
            result.disp(ctx)
        );
    }
    Ok(())
}

/// Upstream's `pop.cast_to_builtin`: the input is a `!kgen.simd`, and the
/// output the builtin type its storage is (CB1).
fn verify_cast_to_builtin(op: CastToBuiltinOp, ctx: &Context) -> Result<()> {
    let input = op.get_operand(ctx).get_type(ctx);
    verify_builtin_pair(&op, ctx, input, op.result_type(ctx))
}

/// Upstream's `pop.cast_from_builtin`: the output is a `!kgen.simd`, and
/// the input the builtin type its storage is (CB2).
fn verify_cast_from_builtin(op: CastFromBuiltinOp, ctx: &Context) -> Result<()> {
    let input = op.get_operand(ctx).get_type(ctx);
    verify_builtin_pair(&op, ctx, op.result_type(ctx), input)
}

/// `pop.string.size` reads a `!kgen.string` into an `index` scalar (ST1).
fn verify_string_size(op: StringSizeOp, ctx: &Context) -> Result<()> {
    verify_unary_types(
        &op,
        ctx,
        StringType::get(ctx).into(),
        index_scalar(ctx)?,
        "a `!kgen.string`",
        "a `!kgen.scalar<index>`",
    )
}

/// `pop.string.address` reads a `!kgen.string` into the address of a
/// byte (ST2): upstream's `!kgen.pointer` of `si8`, or, as a gap, a
/// `Pointer` or a pointer of `ui8` (R3095).
fn verify_string_address(op: StringAddressOp, ctx: &Context) -> Result<()> {
    let input = op.get_operand(ctx).get_type(ctx);
    if input != StringType::get(ctx).into() {
        return verify_err!(
            op.loc(ctx),
            "`pop.string_address` reads a `!kgen.string`, not {}",
            input.disp(ctx)
        );
    }
    let result = op.result_type(ctx);
    let element = read::<PointerType>(ctx, result)
        .map(|pointer| pointer.element)
        .or_else(|| pointer_struct(ctx, result).map(|pointer| pointer.element));
    let byte = element
        .and_then(|element| export_type(ctx, &ExportContext::default(), element).ok())
        .is_some_and(|element| {
            matches!(
                storage_ty(&element).kind(),
                TyKind::KgenSimd {
                    dtype: SimdDtype::Known(Dtype::Int8 | Dtype::UInt8),
                    width: SimdWidth::Known(1),
                }
            )
        });
    if !byte {
        return verify_err!(
            op.loc(ctx),
            "`pop.string_address` yields the address of a byte, not {}",
            result.disp(ctx)
        );
    }
    Ok(())
}

/// `pop.dtype.to_ui8` reads a `!kgen.dtype` into a `ui8` (DT1).
fn verify_dtype_to_ui8(op: DTypeToUi8Op, ctx: &Context) -> Result<()> {
    verify_unary_types(
        &op,
        ctx,
        DTypeType::get(ctx).into(),
        IntegerType::get(ctx, 8, Signedness::Unsigned).into(),
        "a `!kgen.dtype`",
        "a `ui8`",
    )
}

/// `pop.dtype.from_ui8` reads a `ui8` into a `!kgen.dtype` (DT2).
fn verify_dtype_from_ui8(op: DTypeFromUi8Op, ctx: &Context) -> Result<()> {
    verify_unary_types(
        &op,
        ctx,
        IntegerType::get(ctx, 8, Signedness::Unsigned).into(),
        DTypeType::get(ctx).into(),
        "a `ui8`",
        "a `!kgen.dtype`",
    )
}

/// `pop.pointer_to_index` reads a `!kgen.pointer` into an `index` scalar
/// (PI1).
fn verify_pointer_to_index(op: PointerToIndexOp, ctx: &Context) -> Result<()> {
    let input = op.get_operand(ctx).get_type(ctx);
    if read::<PointerType>(ctx, input).is_none() {
        return verify_err!(
            op.loc(ctx),
            "`pop.pointer_to_index` reads a `!kgen.pointer`, not {}",
            input.disp(ctx)
        );
    }
    let result = op.result_type(ctx);
    if result != index_scalar(ctx)? {
        return verify_err!(
            op.loc(ctx),
            "`pop.pointer_to_index` yields a `!kgen.scalar<index>`, not {}",
            result.disp(ctx)
        );
    }
    Ok(())
}

/// Upstream's `pop.offset`: a `!kgen.pointer` (OF1) moved by an `index`
/// scalar (OF2) to a pointer of its own type (`AllTypesMatch`, OF3).
fn verify_offset(op: OffsetOp, ctx: &Context) -> Result<()> {
    let operation = op.get_operation().deref(ctx);
    let pointer = operation.get_operand(0).get_type(ctx);
    let index = operation.get_operand(1).get_type(ctx);
    drop(operation);
    if read::<PointerType>(ctx, pointer).is_none() {
        return verify_err!(
            op.loc(ctx),
            "`pop.offset` moves a `!kgen.pointer`, not {}",
            pointer.disp(ctx)
        );
    }
    if index != index_scalar(ctx)? {
        return verify_err!(
            op.loc(ctx),
            "`pop.offset`'s index is a `!kgen.scalar<index>`, not {}",
            index.disp(ctx)
        );
    }
    let result = op.result_type(ctx);
    if result != pointer {
        return verify_err!(
            op.loc(ctx),
            "`pop.offset` yields its pointer's type {}, not {}",
            pointer.disp(ctx),
            result.disp(ctx)
        );
    }
    Ok(())
}

/// `scalar` is a width-one `!kgen.simd` and `builtin` the MLIR builtin
/// type its storage is ([`builtin_of`]).
fn verify_builtin_pair(
    op: &dyn Op,
    ctx: &Context,
    scalar: TypeHandle,
    builtin: TypeHandle,
) -> Result<()> {
    let name = op_name(ctx, op.get_operation());
    let paired = match simd_lanes(ctx, scalar) {
        Some((SimdWidthSlot::Known(1), Lanes::Known(dtype))) => builtin_of(ctx, dtype),
        _ => None,
    };
    if paired != Some(builtin) {
        return verify_err!(
            op.loc(ctx),
            "`{name}` pairs a `!kgen.scalar` with the builtin type it is, not {} with {}",
            scalar.disp(ctx),
            builtin.disp(ctx)
        );
    }
    Ok(())
}

/// A one-operand op reads `input` and yields `output`.
fn verify_unary_types<T: Op + OneOpdInterface + OneResultInterface>(
    op: &T,
    ctx: &Context,
    input: TypeHandle,
    output: TypeHandle,
    input_what: &str,
    output_what: &str,
) -> Result<()> {
    let name = op_name(ctx, op.get_operation());
    let found = op.get_operand(ctx).get_type(ctx);
    if found != input {
        return verify_err!(
            op.loc(ctx),
            "`{name}` reads {input_what}, not {}",
            found.disp(ctx)
        );
    }
    let result = op.result_type(ctx);
    if result != output {
        return verify_err!(
            op.loc(ctx),
            "`{name}` yields {output_what}, not {}",
            result.disp(ctx)
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests;
