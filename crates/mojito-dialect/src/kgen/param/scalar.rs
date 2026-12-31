//! The scalar and lane folds of the parameter operators over constants,
//! upstream's folds over `#kgen.simd`, `index`, and `#pop` literal attributes.
//!
//! A fold reads its operands' values, whatever types them, and gives a constant
//! typed by its value alone ([`type_of`](super::value::type_of)), which its caller types. The
//! arithmetic is [`arithmetic`](super::arithmetic)'s. Only the choice of a rule
//! by the operands' kinds is stated here. A kind no rule here takes is refused.

use pliron::context::Context;

use mojito_ast::ast::{Dtype, InfixOp, PrefixOp};
use mojito_common::literal::{FloatLiteral, IntLiteral};

use super::arithmetic::{
    ExactNumber, fold_float, fold_float_literal, fold_int, fold_int_literal, fold_lane_pairs,
    fold_uint, machine_float, machine_int, machine_uint, neg_lane,
};
use super::domain::dtype_value;
use super::error::ParamError;
use super::lane::{CtLane, lane_compare};
use super::param_op::ParamOp;
use super::value::{LiteralValue, PayloadValue, ScalarValue};
use super::{ParamKey, order};
use crate::display::{KGEN_DEFERRED_TYPE_SPELLING, KGEN_STRING_TYPE_SPELLING};
use crate::mlir::{SimdReduction, cast_lane, unary_lane};

/// Fold `left op right` over two constants.
///
/// A literal beside a machine scalar takes its type, and beside a vector it
/// splats. A comparison is a `Bool`, or the mask of its lanes.
pub fn fold_infix(
    ctx: &Context,
    op: InfixOp,
    left: ParamKey,
    right: ParamKey,
) -> Result<ParamKey, ParamError> {
    use InfixOp::{Eq, Ge, Gt, Le, Lt, Ne};
    if let Some(folded) = fold_held(ctx, op, left, right) {
        return folded;
    }
    if let (Some(ScalarValue::Bool(a)), Some(ScalarValue::Bool(b))) =
        (left.as_scalar(ctx), right.as_scalar(ctx))
        && left.as_vector(ctx).is_none()
        && right.as_vector(ctx).is_none()
    {
        let value = match op {
            Eq => a == b,
            Ne | InfixOp::BitXor => a != b,
            InfixOp::And | InfixOp::BitAnd => a && b,
            InfixOp::Or | InfixOp::BitOr => a || b,
            _ => return Err(unsupported("unsupported compile-time Bool operator")),
        };
        return Ok(ParamKey::boolean(ctx, value));
    }
    if left.as_vector(ctx).is_some() || right.as_vector(ctx).is_some() {
        return fold_lanes(ctx, op, left, right);
    }
    if matches!(op, Eq | Ne | Lt | Gt | Le | Ge) {
        return compare(ctx, op, left, right).map(|holds| ParamKey::boolean(ctx, holds));
    }
    let (Some(left), Some(right)) = (Number::of(ctx, left), Number::of(ctx, right)) else {
        return Err(unsupported("unsupported compile-time operands"));
    };
    fold_numbers(ctx, op, &left, &right)
}

/// Fold unary `-`. A `bool` lane negates to its inversion, as the pin folds
/// `pop.neg` over a mask.
pub fn fold_neg(ctx: &Context, value: ParamKey) -> Result<ParamKey, ParamError> {
    if let Some((dtype, lanes)) = value.as_vector(ctx) {
        return lanes
            .iter()
            .map(|lane| neg_lane(dtype, lane))
            .collect::<Option<Vec<_>>>()
            .map(|lanes| ParamKey::vector(ctx, dtype, &lanes))
            .ok_or_else(|| unsupported("unary '-' expects numeric or bool SIMD lanes"));
    }
    match Number::of(ctx, value) {
        Some(Number::Int(value)) => Ok(ParamKey::int(ctx, value.wrapping_neg())),
        Some(Number::Float(value)) => neg_lane(Dtype::Float64, &CtLane::Float(value.to_bits()))
            .map(|lane| ParamKey::vector(ctx, Dtype::Float64, &[lane]))
            .ok_or_else(|| unsupported("unary '-' expects a comptime numeric value")),
        Some(Number::IntLiteral(value)) => Ok(ParamKey::int_literal(ctx, &value.neg())),
        Some(Number::FloatLiteral(value)) => Ok(ParamKey::float_literal(ctx, &value.neg())),
        _ => Err(unsupported("unary '-' expects a comptime numeric value")),
    }
}

/// Fold unary `~` over one constant: an integer's two's-complement inversion,
/// which an exact literal takes as `-value - 1`, or a `Bool`'s negation.
pub fn fold_invert(ctx: &Context, value: ParamKey) -> Result<ParamKey, ParamError> {
    if let Some(Number::IntLiteral(value)) = Number::of(ctx, value) {
        return Ok(ParamKey::int_literal(
            ctx,
            &value.neg().sub(&IntLiteral::from(1_i64)),
        ));
    }
    unary_constant(ctx, PrefixOp::Invert, value).ok_or_else(|| {
        unsupported(if value.as_vector(ctx).is_some() {
            "unary '~' expects integer or bool SIMD lanes"
        } else {
            "unary '~' expects a comptime integer value"
        })
    })
}

/// The operator `op` over a constant of a lane type, by its evaluator
/// ([`unary_lane`]); `None` where the evaluator
/// computes no lane.
pub fn unary_constant(ctx: &Context, op: PrefixOp, value: ParamKey) -> Option<ParamKey> {
    let (dtype, lanes) = value.lanes(ctx)?;
    let lanes = lanes
        .iter()
        .map(|lane| unary_lane(op, dtype, lane.lane()).ok())
        .map(|lane| lane.map(CtLane::of_lane))
        .collect::<Option<Vec<_>>>()?;
    Some(computed_lanes(ctx, value, dtype, &lanes))
}

/// The constant of the `lanes` computed over `operand`, whose own are of
/// `dtype`: a comparison's are of `bool`. A scalar's lane is a scalar.
pub fn computed_lanes(
    ctx: &Context,
    operand: ParamKey,
    dtype: Dtype,
    lanes: &[CtLane],
) -> ParamKey {
    let scalar = operand
        .as_scalar(ctx)
        .filter(|_| operand.as_vector(ctx).is_none());
    match (scalar, lanes) {
        (Some(ScalarValue::Index(_)), [CtLane::Int(lane)]) => ParamKey::index(ctx, *lane as i64),
        (Some(_), [CtLane::Bool(lane)]) => ParamKey::boolean(ctx, *lane),
        (_, [CtLane::Bool(_), ..]) => ParamKey::vector(ctx, Dtype::Bool, lanes),
        _ => ParamKey::vector(ctx, dtype, lanes),
    }
}

/// Fold the operator `left op right` as source spells it, a comparison to a
/// `Bool`.
///
/// [`fold_infix`] compares two vectors lane by lane, and the dunder reads
/// its mask as a `Bool`: `==` when every lane holds, and an ordered operator
/// when any lane does, as a folded call drops its `comptime assert` that the
/// operands be scalars. `!=` is `not ==` over every operand kind, so a NaN
/// makes it hold.
pub fn fold_source_operator(
    ctx: &Context,
    op: InfixOp,
    left: ParamKey,
    right: ParamKey,
) -> Result<ParamKey, ParamError> {
    use InfixOp::{Eq, Ge, Gt, Le, Lt, Ne};
    let reduction = match op {
        Ne => {
            return fold_source_operator(ctx, Eq, left, right)?
                .as_bool(ctx)
                .map(|equal| ParamKey::boolean(ctx, !equal))
                .ok_or_else(|| unsupported("a comparison expects a 'Bool'"));
        }
        Eq => SimdReduction::And,
        Lt | Gt | Le | Ge => SimdReduction::Or,
        _ => return fold_infix(ctx, op, left, right),
    };
    let folded = fold_infix(ctx, op, left, right)?;
    if folded.as_vector(ctx).is_none() {
        return Ok(folded);
    }
    fold_mask_reduction(ctx, reduction, folded).map(|holds| ParamKey::boolean(ctx, holds))
}

/// Fold the comparison `==`, `<`, or `<=` to a `Bool`
/// ([`fold_source_operator`]).
pub fn fold_comparison(
    ctx: &Context,
    op: ParamOp,
    left: ParamKey,
    right: ParamKey,
) -> Result<ParamKey, ParamError> {
    let infix = match op {
        ParamOp::Eq => InfixOp::Eq,
        ParamOp::Lt => InfixOp::Lt,
        ParamOp::Le => InfixOp::Le,
        _ => return Err(unsupported("unsupported compile-time comparison")),
    };
    fold_source_operator(ctx, infix, left, right)
}

/// Whether the source comparison `left op right` holds, as [`fold_comparison`]
/// folds it.
///
/// `!=` is `not ==` over every operand kind, so a NaN makes it hold. `None`
/// when the folder refuses the operands or `op` compares nothing.
pub fn comparison_holds(
    ctx: &Context,
    op: InfixOp,
    left: ParamKey,
    right: ParamKey,
) -> Option<bool> {
    let (op, left, right) = match op {
        InfixOp::Eq => (ParamOp::Eq, left, right),
        InfixOp::Ne => return comparison_holds(ctx, InfixOp::Eq, left, right).map(|equal| !equal),
        InfixOp::Lt => (ParamOp::Lt, left, right),
        InfixOp::Le => (ParamOp::Le, left, right),
        InfixOp::Gt => (ParamOp::Lt, right, left),
        InfixOp::Ge => (ParamOp::Le, right, left),
        _ => return None,
    };
    fold_comparison(ctx, op, left, right).ok()?.as_bool(ctx)
}

/// The comparison `==`, `<`, or `<=` over two closed storages, `pop.cmp`: their
/// lanes' `bool` mask.
pub fn fold_lane_compare(
    ctx: &Context,
    op: ParamOp,
    left: ParamKey,
    right: ParamKey,
) -> Result<ParamKey, ParamError> {
    let infix = match op {
        ParamOp::Eq => InfixOp::Eq,
        ParamOp::Lt => InfixOp::Lt,
        ParamOp::Le => InfixOp::Le,
        _ => return Err(unsupported(&format!("'{}' is no lane compare", op.name()))),
    };
    match fold_infix(ctx, infix, left, right)?.lanes(ctx) {
        Some((Dtype::Bool, lanes)) => Ok(ParamKey::vector(ctx, Dtype::Bool, &lanes)),
        _ => Err(unsupported("a lane compare expects a mask")),
    }
}

/// `pop.simd.reduce_and` or `reduce_or` over a closed `bool` mask: whether
/// every lane, or some lane, is set.
pub fn fold_mask_reduction(
    ctx: &Context,
    reduction: SimdReduction,
    mask: ParamKey,
) -> Result<bool, ParamError> {
    if let Some(value) = mask.as_bool(ctx) {
        return Ok(value);
    }
    let (_, lanes) = mask
        .as_vector(ctx)
        .ok_or_else(|| unsupported("a mask reduction expects a 'bool' mask"))?;
    let lanes = lanes
        .iter()
        .map(|lane| match lane {
            CtLane::Bool(value) => Ok(*value),
            _ => Err(unsupported("a mask reduction expects 'bool' lanes")),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(reduction.reduce_bools(lanes.into_iter()))
}

/// The `#pop` literal `literal` converted into each of `width` lanes of `dtype`
/// ([`splat_lane`]), as `#pop.int_literal_convert` and
/// `#pop<float_literal_convert>` do.
///
/// An integer lane wraps the exact integer as the pin does, a
/// float lane rounds the exact value once, and a `bool` lane is whether the
/// integer is nonzero. A float literal converts only into float lanes.
pub fn converted_lanes(
    ctx: &Context,
    literal: ParamKey,
    dtype: Dtype,
    width: i64,
) -> Option<ParamKey> {
    let lane = match literal.as_pop_int(ctx) {
        Some(value) => CtLane::of_int_literal(value, dtype)?,
        None => CtLane::of_float_literal(literal.as_pop_float(ctx)?, dtype)?,
    };
    splat_lane(ctx, lane, dtype, width)
}

/// The one-lane `value` in each of `width` lanes of `dtype` ([`splat_lane`]), as
/// `pop.simd.splat` and `pop.cast` give it.
///
/// An exact literal is converted as [`converted_lanes`] converts it, and a
/// scalar's lane as [`cast_lane`] does.
pub fn cast_lanes(ctx: &Context, value: ParamKey, dtype: Dtype, width: i64) -> Option<ParamKey> {
    let lane = if let Some((source, lanes)) = value.lanes(ctx) {
        let [lane] = lanes.as_slice() else {
            return None;
        };
        CtLane::of_lane(cast_lane(source, dtype, lane.lane()))
    } else {
        literal_lane(ctx, value, dtype)?
    };
    splat_lane(ctx, lane, dtype, width)
}

/// Compare two constants numerically, by their exact values across the
/// number forms, and two `DType`s for equality. A NaN or an infinity has no
/// exact value and compares as `pop.cmp`'s predicates do.
pub fn compare(
    ctx: &Context,
    op: InfixOp,
    left: ParamKey,
    right: ParamKey,
) -> Result<bool, ParamError> {
    let dtype_of = |key: ParamKey| dtype_value(ctx, key);
    if let (Some(left), Some(right)) = (dtype_of(left), dtype_of(right)) {
        return match op {
            InfixOp::Eq => Ok(left == right),
            InfixOp::Ne => Ok(left != right),
            _ => Err(unsupported(
                "'DType' supports only '==' and '!=' comparisons",
            )),
        };
    }
    let (left, right) = (Number::of(ctx, left), Number::of(ctx, right));
    let exact = |value: &Option<Number>| value.as_ref().and_then(Number::exact);
    let (Some(exact_left), Some(exact_right)) = (exact(&left), exact(&right)) else {
        let float = |value: Option<Number>| value.and_then(|value| value.float().ok());
        return float(left)
            .zip(float(right))
            .and_then(|(left, right)| lane_compare(op, left, right))
            .ok_or_else(|| unsupported("numeric comparison expects numeric operands"));
    };
    let ordering = exact_left.as_rational().cmp(exact_right.as_rational());
    Ok(match op {
        InfixOp::Eq => ordering.is_eq(),
        InfixOp::Ne => ordering.is_ne(),
        InfixOp::Lt => ordering.is_lt(),
        InfixOp::Gt => ordering.is_gt(),
        InfixOp::Le => ordering.is_le(),
        InfixOp::Ge => ordering.is_ge(),
        _ => return Err(unsupported("unsupported compile-time comparison")),
    })
}

/// The lane of `dtype` `value` converts to as the single argument of a
/// construction ([`CtLane::converted`]), or `None` when it does not fit the
/// lane.
pub fn converted_lane(ctx: &Context, value: ParamKey, dtype: Dtype) -> Option<CtLane> {
    if let Some((own, lanes)) = value.as_vector(ctx) {
        return match lanes.as_slice() {
            [lane] if own == dtype => Some(lane.clone()),
            _ => None,
        };
    }
    match value.as_scalar(ctx) {
        Some(ScalarValue::Int(value)) => CtLane::Int(value.into()).converted(dtype),
        Some(ScalarValue::UInt(value)) => CtLane::Int(value.into()).converted(dtype),
        Some(ScalarValue::Float(value)) => CtLane::Float(value.to_bits()).converted(dtype),
        Some(ScalarValue::Bool(value)) => CtLane::Bool(value).converted(dtype),
        Some(ScalarValue::Index(_)) => None,
        None => literal_lane(ctx, value, dtype),
    }
}

pub(super) fn unsupported(message: &str) -> ParamError {
    ParamError::Unsupported(message.to_string())
}

/// A number as a fold reads it.
#[derive(Debug, Clone)]
enum Number {
    Int(i64),
    UInt(u64),
    Index(i64),
    Float(f64),
    IntLiteral(IntLiteral),
    FloatLiteral(FloatLiteral),
}

impl Number {
    /// The number the constant `key` is; `None` for a value that is none.
    fn of(ctx: &Context, key: ParamKey) -> Option<Self> {
        match key.as_scalar(ctx) {
            Some(ScalarValue::Int(value)) => Some(Self::Int(value)),
            Some(ScalarValue::UInt(value)) => Some(Self::UInt(value)),
            Some(ScalarValue::Index(value)) => Some(Self::Index(value)),
            Some(ScalarValue::Float(value)) => Some(Self::Float(value)),
            Some(ScalarValue::Bool(_)) => None,
            None => match key.as_literal(ctx) {
                Some(LiteralValue::Int(value)) => Some(Self::IntLiteral(value.clone())),
                Some(LiteralValue::Float(value)) => Some(Self::FloatLiteral(value.clone())),
                Some(LiteralValue::String(_)) | None => None,
            },
        }
    }

    /// The exact value, `None` for a NaN and an infinity.
    fn exact(&self) -> Option<FloatLiteral> {
        match self {
            Self::Int(value) | Self::Index(value) => Some(FloatLiteral::from_int(&(*value).into())),
            Self::UInt(value) => Some(FloatLiteral::from_int(&(*value).into())),
            Self::Float(value) => FloatLiteral::from_f64(*value),
            Self::IntLiteral(value) => Some(FloatLiteral::from_int(value)),
            Self::FloatLiteral(value) => Some(value.clone()),
        }
    }

    /// The machine `Float64` it is, a literal beside one converted to it.
    fn float(&self) -> Result<f64, ParamError> {
        machine_float(match self {
            Self::Float(value) => return Ok(*value),
            Self::IntLiteral(value) => value.to_f64(),
            Self::FloatLiteral(value) => value.to_f64(),
            Self::Int(_) | Self::UInt(_) | Self::Index(_) => None,
        })
    }
}

/// Fold `left op right` over two strings, attributes, or types; `None` where an
/// operand is another value.
fn fold_held(
    ctx: &Context,
    op: InfixOp,
    left: ParamKey,
    right: ParamKey,
) -> Option<Result<ParamKey, ParamError>> {
    use InfixOp::{Eq, Ne};
    use PayloadValue::Type;
    let either = |holds: fn(ParamKey, &Context) -> bool| holds(left, ctx) || holds(right, ctx);
    if either(|key, ctx| key.as_kgen_string(ctx).is_some()) {
        return Some(Err(unimplemented_by(KGEN_STRING_TYPE_SPELLING, op)));
    }
    if either(|key, ctx| key.as_deferred(ctx).is_some()) {
        return Some(Err(unimplemented_by(KGEN_DEFERRED_TYPE_SPELLING, op)));
    }
    if let (Some(a), Some(b)) = (left.as_string(ctx), right.as_string(ctx)) {
        return Some(match op {
            InfixOp::Add => Ok(ParamKey::string_literal(ctx, format!("{a}{b}"))),
            Eq => Ok(ParamKey::boolean(ctx, a == b)),
            Ne => Ok(ParamKey::boolean(ctx, a != b)),
            _ => Err(unsupported("unsupported compile-time String operator")),
        });
    }
    Some(match (left.value(ctx)?, right.value(ctx)?) {
        (Type(a), Type(b)) => {
            let equal = order::same_template(ctx, *a, *b);
            match op {
                Eq => Ok(ParamKey::boolean(ctx, equal)),
                Ne => Ok(ParamKey::boolean(ctx, !equal)),
                _ => Err(unsupported(
                    "only == and != are defined for compile-time types",
                )),
            }
        }
        _ => return None,
    })
}

/// Fold the arithmetic `left op right` over two numbers, a literal beside a
/// machine scalar taking its type.
fn fold_numbers(
    ctx: &Context,
    op: InfixOp,
    left: &Number,
    right: &Number,
) -> Result<ParamKey, ParamError> {
    use Number::{Float, Index, Int, UInt};
    let int = |value| ParamKey::int(ctx, value);
    let uint = |value| ParamKey::uint(ctx, value);
    let index = |value| ParamKey::index(ctx, value);
    let float = |value| ParamKey::float64(ctx, value);
    match (left, right) {
        (Int(a), Int(b)) => fold_int(op, *a, *b).map(int),
        (UInt(a), UInt(b)) => fold_uint(op, *a, *b).map(uint),
        (Index(a), Index(b)) => fold_int(op, *a, *b).map(index),
        (Float(a), Float(b)) => fold_float(op, *a, *b).map(float),
        (Number::IntLiteral(a), Number::IntLiteral(b)) => match fold_int_literal(op, a, b)? {
            ExactNumber::Int(value) => Ok(ParamKey::int_literal(ctx, &value)),
            ExactNumber::Float(value) => Ok(ParamKey::float_literal(ctx, &value)),
        },
        (Number::FloatLiteral(a), Number::FloatLiteral(b)) => {
            Ok(ParamKey::float_literal(ctx, &fold_float_literal(op, a, b)?))
        }
        (Int(a), Number::IntLiteral(b)) => fold_int(op, *a, machine_int(b)?).map(int),
        (Number::IntLiteral(a), Int(b)) => fold_int(op, machine_int(a)?, *b).map(int),
        (UInt(a), Number::IntLiteral(b)) => fold_uint(op, *a, machine_uint(b)?).map(uint),
        (Number::IntLiteral(a), UInt(b)) => fold_uint(op, machine_uint(a)?, *b).map(uint),
        (Index(a), Number::IntLiteral(b)) => fold_int(op, *a, machine_int(b)?).map(index),
        (Number::IntLiteral(a), Index(b)) => fold_int(op, machine_int(a)?, *b).map(index),
        (Number::FloatLiteral(a), Number::IntLiteral(b)) => Ok(ParamKey::float_literal(
            ctx,
            &fold_float_literal(op, a, &FloatLiteral::from_int(b))?,
        )),
        (Number::IntLiteral(a), Number::FloatLiteral(b))
            if matches!(
                op,
                InfixOp::Add | InfixOp::Sub | InfixOp::Mul | InfixOp::Div
            ) =>
        {
            Ok(ParamKey::float_literal(
                ctx,
                &fold_float_literal(op, &FloatLiteral::from_int(a), b)?,
            ))
        }
        (Float(a), Number::IntLiteral(_) | Number::FloatLiteral(_)) => {
            fold_float(op, *a, right.float()?).map(float)
        }
        (Number::IntLiteral(_) | Number::FloatLiteral(_), Float(b)) => {
            fold_float(op, left.float()?, *b).map(float)
        }
        _ => Err(unsupported("unsupported compile-time operands")),
    }
}

/// Fold `left op right` over two constants one of which is a vector: a
/// width-1 vector or a literal splats to the other operand's shape.
fn fold_lanes(
    ctx: &Context,
    op: InfixOp,
    left: ParamKey,
    right: ParamKey,
) -> Result<ParamKey, ParamError> {
    let shape = |value: ParamKey| {
        value
            .as_vector(ctx)
            .map(|(dtype, lanes)| (dtype, lanes.len()))
    };
    let (dtype, width) = match (shape(left), shape(right)) {
        (Some((dtype, a)), Some((_, b))) => (dtype, a.max(b)),
        (Some(shape), None) | (None, Some(shape)) => shape,
        (None, None) => return Err(unsupported("SIMD folding expects a SIMD operand")),
    };
    splat(ctx, left, dtype, width)
        .zip(splat(ctx, right, dtype, width))
        .and_then(|(left, right)| fold_lane_pairs(op, dtype, &left, &right))
        .map(|(dtype, lanes)| ParamKey::vector(ctx, dtype, &lanes))
        .ok_or_else(|| unsupported("unsupported compile-time SIMD operator"))
}

/// `value` as `width` lanes of `dtype`: a vector of that shape is its
/// lanes, and a width-1 one, a literal, or a `Bool` into `bool` lanes
/// splats.
fn splat(ctx: &Context, value: ParamKey, dtype: Dtype, width: usize) -> Option<Vec<CtLane>> {
    let lane = match value.lanes(ctx) {
        Some((own, lanes)) if own == dtype => match lanes.as_slice() {
            _ if lanes.len() == width => return Some(lanes),
            [lane] => lane.clone(),
            _ => return None,
        },
        Some(_) => return None,
        None => literal_lane(ctx, value, dtype)?,
    };
    Some(vec![lane; width])
}

/// The lane of `dtype` the exact numeric literal `value` converts to, `None`
/// for any other value.
fn literal_lane(ctx: &Context, value: ParamKey, dtype: Dtype) -> Option<CtLane> {
    match Number::of(ctx, value)? {
        Number::IntLiteral(value) => CtLane::of_int_literal(&value, dtype),
        Number::FloatLiteral(value) => CtLane::of_float_literal(&value, dtype),
        _ => None,
    }
}

fn unimplemented_by(ty: &str, op: InfixOp) -> ParamError {
    unsupported(&format!(
        "'{ty}' does not implement the '{}' method",
        op.dunder().unwrap_or("operator")
    ))
}

/// The vector of `width` lanes, each `lane` of `dtype`.
fn splat_lane(ctx: &Context, lane: CtLane, dtype: Dtype, width: i64) -> Option<ParamKey> {
    let lanes = vec![lane; usize::try_from(width).ok()?];
    Some(ParamKey::vector(ctx, dtype, &lanes))
}
