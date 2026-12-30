//! The scalar and lane folds of the parameter operators over constant
//! payloads, upstream's folds over `#kgen.int`, `index`, `#pop.simd`, and
//! `#pop` literal attributes.
//!
//! The arithmetic is [`arithmetic`](super::arithmetic)'s. Only the choice of a rule by the
//! operands' forms is stated here, over [`PayloadValue`]. A form no rule here takes is refused.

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
use super::order;
use super::param_op::ParamOp;
use super::value::{PayloadLane, PayloadValue, float_literal, int_literal};
use crate::display::{KGEN_DEFERRED_TYPE_SPELLING, KGEN_STRING_TYPE_SPELLING};
use crate::mlir::{SimdReduction, cast_lane, unary_lane};
use crate::types::PayloadDtype;

/// Fold `left op right` over two constants.
///
/// A literal beside a machine scalar takes its type, and beside a vector it
/// splats. A comparison is a `Bool`, or the mask of its lanes. Two `#pop`
/// literal attributes fold as `#pop<int_literal_bin>` does, a zero divisor
/// of `floordiv` and `mod` giving `0`.
pub fn fold_infix(
    ctx: &Context,
    op: InfixOp,
    left: &PayloadValue,
    right: &PayloadValue,
) -> Result<PayloadValue, ParamError> {
    use InfixOp::{Eq, Ge, Gt, Le, Lt, Ne};
    use PayloadValue::{
        Bool, Float, Index, Int, KgenString, MlirAttr, PopFloatLiteral, PopIntLiteral, Simd, Str,
        Type, UInt,
    };
    let folds_to_zero = matches!(op, InfixOp::FloorDiv | InfixOp::Mod);
    match (left, right) {
        (KgenString(_), _) | (_, KgenString(_)) => {
            return Err(unimplemented_by(KGEN_STRING_TYPE_SPELLING, op));
        }
        (MlirAttr(_), _) | (_, MlirAttr(_)) => {
            return Err(unimplemented_by(KGEN_DEFERRED_TYPE_SPELLING, op));
        }
        (Type(a), Type(b)) => {
            let equal = order::same_template(ctx, *a, *b);
            return match op {
                Eq => Ok(Bool(equal)),
                Ne => Ok(Bool(!equal)),
                _ => Err(unsupported(
                    "only == and != are defined for compile-time types",
                )),
            };
        }
        (Str(a), Str(b)) => {
            return match op {
                InfixOp::Add => Ok(Str(format!("{a}{b}"))),
                Eq => Ok(Bool(a == b)),
                Ne => Ok(Bool(a != b)),
                _ => Err(unsupported("unsupported compile-time String operator")),
            };
        }
        (Bool(a), Bool(b)) => {
            return match op {
                Eq => Ok(Bool(a == b)),
                Ne | InfixOp::BitXor => Ok(Bool(a != b)),
                InfixOp::And | InfixOp::BitAnd => Ok(Bool(*a && *b)),
                InfixOp::Or | InfixOp::BitOr => Ok(Bool(*a || *b)),
                _ => Err(unsupported("unsupported compile-time Bool operator")),
            };
        }
        (Simd { .. }, _) | (_, Simd { .. }) => return fold_lanes(op, left, right),
        (PopIntLiteral(_), PopIntLiteral(b)) if folds_to_zero && literal(b)?.is_zero() => {
            return Ok(PopIntLiteral("0".to_string()));
        }
        (PopIntLiteral(a), PopIntLiteral(b)) => {
            let (a, b) = (a.clone(), b.clone());
            let (a, b) = (PayloadValue::IntLiteral(a), PayloadValue::IntLiteral(b));
            return fold_infix(ctx, op, &a, &b).map(literal_attribute);
        }
        (PopFloatLiteral(a), PopFloatLiteral(b)) => {
            let (a, b) = (a.clone(), b.clone());
            let (a, b) = (PayloadValue::FloatLiteral(a), PayloadValue::FloatLiteral(b));
            return fold_infix(ctx, op, &a, &b).map(literal_attribute);
        }
        _ => {}
    }
    if matches!(op, Eq | Ne | Lt | Gt | Le | Ge) {
        return compare(op, left, right).map(Bool);
    }
    let exact_float = |value: FloatLiteral| PayloadValue::FloatLiteral(value.to_string());
    let machine = |value: f64| Float(value.to_bits());
    match (left, right) {
        (Int(a), Int(b)) => fold_int(op, *a, *b).map(Int),
        (UInt(a), UInt(b)) => fold_uint(op, *a, *b).map(UInt),
        (Index(a), Index(b)) => fold_int(op, *a, *b).map(Index),
        (Float(a), Float(b)) => fold_float(op, f64::from_bits(*a), f64::from_bits(*b)).map(machine),
        (PayloadValue::IntLiteral(a), PayloadValue::IntLiteral(b)) => {
            match fold_int_literal(op, &literal(a)?, &literal(b)?)? {
                ExactNumber::Int(value) => Ok(PayloadValue::IntLiteral(value.to_string())),
                ExactNumber::Float(value) => Ok(exact_float(value)),
            }
        }
        (PayloadValue::FloatLiteral(a), PayloadValue::FloatLiteral(b)) => {
            fold_float_literal(op, &rational(a)?, &rational(b)?).map(exact_float)
        }
        (Int(a), PayloadValue::IntLiteral(b)) => {
            fold_int(op, *a, machine_int(&literal(b)?)?).map(Int)
        }
        (PayloadValue::IntLiteral(a), Int(b)) => {
            fold_int(op, machine_int(&literal(a)?)?, *b).map(Int)
        }
        (UInt(a), PayloadValue::IntLiteral(b)) => {
            fold_uint(op, *a, machine_uint(&literal(b)?)?).map(UInt)
        }
        (PayloadValue::IntLiteral(a), UInt(b)) => {
            fold_uint(op, machine_uint(&literal(a)?)?, *b).map(UInt)
        }
        (Index(a), PayloadValue::IntLiteral(b)) => {
            fold_int(op, *a, machine_int(&literal(b)?)?).map(Index)
        }
        (PayloadValue::IntLiteral(a), Index(b)) => {
            fold_int(op, machine_int(&literal(a)?)?, *b).map(Index)
        }
        (PayloadValue::FloatLiteral(a), PayloadValue::IntLiteral(b)) => {
            let b = FloatLiteral::from_int(&literal(b)?);
            fold_float_literal(op, &rational(a)?, &b).map(exact_float)
        }
        (PayloadValue::IntLiteral(a), PayloadValue::FloatLiteral(b))
            if matches!(
                op,
                InfixOp::Add | InfixOp::Sub | InfixOp::Mul | InfixOp::Div
            ) =>
        {
            let a = FloatLiteral::from_int(&literal(a)?);
            fold_float_literal(op, &a, &rational(b)?).map(exact_float)
        }
        (Float(a), literal @ (PayloadValue::IntLiteral(_) | PayloadValue::FloatLiteral(_))) => {
            fold_float(op, f64::from_bits(*a), machine_literal(literal)?).map(machine)
        }
        (literal @ (PayloadValue::IntLiteral(_) | PayloadValue::FloatLiteral(_)), Float(b)) => {
            fold_float(op, machine_literal(literal)?, f64::from_bits(*b)).map(machine)
        }
        _ => Err(unsupported("unsupported compile-time operands")),
    }
}

/// Fold unary `-`. A `bool` lane negates to its inversion, as the pin folds
/// `pop.neg` over a mask.
pub fn fold_neg(value: &PayloadValue) -> Result<PayloadValue, ParamError> {
    match value {
        PayloadValue::Int(value) => Ok(PayloadValue::Int(value.wrapping_neg())),
        PayloadValue::IntLiteral(digits) => {
            Ok(PayloadValue::IntLiteral(literal(digits)?.neg().to_string()))
        }
        PayloadValue::FloatLiteral(text) => Ok(PayloadValue::FloatLiteral(
            rational(text)?.neg().to_string(),
        )),
        PayloadValue::Float(bits) => match neg_lane(Dtype::Float64, &CtLane::Float(*bits)) {
            Some(CtLane::Float(bits)) => Ok(PayloadValue::Float(bits)),
            _ => Err(unsupported("unary '-' expects a comptime numeric value")),
        },
        PayloadValue::Simd { dtype, lanes } => lanes
            .iter()
            .map(|lane| neg_lane(dtype.0, &lane.lane()))
            .collect::<Option<Vec<_>>>()
            .map(|lanes| vector(dtype.0, &lanes))
            .ok_or_else(|| unsupported("unary '-' expects numeric or bool SIMD lanes")),
        _ => Err(unsupported("unary '-' expects a comptime numeric value")),
    }
}

/// Fold unary `~` over one constant: an integer's two's-complement inversion,
/// which an exact literal takes as `-value - 1`, or a `Bool`'s negation.
pub fn fold_invert(value: &PayloadValue) -> Result<PayloadValue, ParamError> {
    match value {
        PayloadValue::IntLiteral(digits) => {
            let inverted = literal(digits)?.neg().sub(&IntLiteral::from(1_i64));
            Ok(PayloadValue::IntLiteral(inverted.to_string()))
        }
        value => unary_constant(PrefixOp::Invert, value).ok_or_else(|| {
            unsupported(match value {
                PayloadValue::Simd { .. } => "unary '~' expects integer or bool SIMD lanes",
                _ => "unary '~' expects a comptime integer value",
            })
        }),
    }
}

/// The operator `op` over a constant of a lane type, by its evaluator
/// ([`unary_lane`]); `None` where the evaluator
/// computes no lane.
pub fn unary_constant(op: PrefixOp, value: &PayloadValue) -> Option<PayloadValue> {
    let (dtype, lanes) = value.lanes()?;
    let lanes = lanes
        .iter()
        .map(|lane| unary_lane(op, dtype, lane.lane()).ok())
        .map(|lane| lane.map(CtLane::of_lane))
        .collect::<Option<Vec<_>>>()?;
    lanes_constant(value, dtype, &lanes)
}

/// The constant `lanes` computed over operands shaped as `operand` is.
///
/// It is a vector of them, its dtype `dtype` or, for a comparison's `bool`
/// lanes, `bool`, or the host scalar of `operand`'s kind holding the one lane,
/// a comparison's a `Bool`.
pub fn lanes_constant(
    operand: &PayloadValue,
    dtype: Dtype,
    lanes: &[CtLane],
) -> Option<PayloadValue> {
    let dtype = match lanes.first() {
        Some(CtLane::Bool(_)) => Dtype::Bool,
        _ => dtype,
    };
    if matches!(operand, PayloadValue::Simd { .. }) {
        return Some(vector(dtype, lanes));
    }
    Some(match (operand, lanes) {
        (_, [CtLane::Bool(lane)]) => PayloadValue::Bool(*lane),
        (PayloadValue::Int(_), [CtLane::Int(lane)]) => PayloadValue::Int(*lane as i64),
        (PayloadValue::Index(_), [CtLane::Int(lane)]) => PayloadValue::Index(*lane as i64),
        (PayloadValue::UInt(_), [CtLane::Int(lane)]) => PayloadValue::UInt(*lane as u64),
        (PayloadValue::Float(_), [CtLane::Float(bits)]) => PayloadValue::Float(*bits),
        _ => return None,
    })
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
    left: &PayloadValue,
    right: &PayloadValue,
) -> Result<PayloadValue, ParamError> {
    use InfixOp::{Eq, Ge, Gt, Le, Lt, Ne};
    let reduction = match op {
        Ne => {
            return match fold_source_operator(ctx, Eq, left, right)? {
                PayloadValue::Bool(equal) => Ok(PayloadValue::Bool(!equal)),
                _ => Err(unsupported("a comparison expects a 'Bool'")),
            };
        }
        Eq => SimdReduction::And,
        Lt | Gt | Le | Ge => SimdReduction::Or,
        _ => return fold_infix(ctx, op, left, right),
    };
    match fold_infix(ctx, op, left, right)? {
        mask @ PayloadValue::Simd { .. } => {
            fold_mask_reduction(reduction, &mask).map(PayloadValue::Bool)
        }
        value => Ok(value),
    }
}

/// Fold the comparison `==`, `<`, or `<=` to a `Bool`
/// ([`fold_source_operator`]).
pub fn fold_comparison(
    ctx: &Context,
    op: ParamOp,
    left: &PayloadValue,
    right: &PayloadValue,
) -> Result<PayloadValue, ParamError> {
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
    left: &PayloadValue,
    right: &PayloadValue,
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
    fold_comparison(ctx, op, left, right).ok()?.as_bool()
}

/// `pop.cmp` over two closed storages: their lanes' `bool` mask.
pub fn fold_lane_compare(
    ctx: &Context,
    op: ParamOp,
    left: &PayloadValue,
    right: &PayloadValue,
) -> Result<PayloadValue, ParamError> {
    let infix = match op {
        ParamOp::SimdCmpEq => InfixOp::Eq,
        ParamOp::SimdCmpNe => InfixOp::Ne,
        ParamOp::SimdCmpLt => InfixOp::Lt,
        ParamOp::SimdCmpLe => InfixOp::Le,
        _ => return Err(unsupported(&format!("'{}' is no lane compare", op.name()))),
    };
    match fold_infix(ctx, infix, left, right)? {
        PayloadValue::Simd { lanes, .. } => Ok(PayloadValue::Simd {
            dtype: PayloadDtype(Dtype::Bool),
            lanes,
        }),
        PayloadValue::Bool(value) => Ok(vector(Dtype::Bool, &[CtLane::Bool(value)])),
        _ => Err(unsupported("a lane compare expects a mask")),
    }
}

/// `pop.simd.reduce_and` or `reduce_or` over a closed `bool` mask: whether
/// every lane, or some lane, is set.
pub fn fold_mask_reduction(
    reduction: SimdReduction,
    mask: &PayloadValue,
) -> Result<bool, ParamError> {
    let lanes = match mask {
        PayloadValue::Bool(value) => vec![*value],
        PayloadValue::Simd { lanes, .. } => lanes
            .iter()
            .map(|lane| match lane {
                PayloadLane::Bool(value) => Ok(*value),
                _ => Err(unsupported("a mask reduction expects 'bool' lanes")),
            })
            .collect::<Result<_, _>>()?,
        _ => return Err(unsupported("a mask reduction expects a 'bool' mask")),
    };
    Ok(reduction.reduce_bools(lanes.into_iter()))
}

/// The `#pop` literal `literal` converted into each of `width` lanes of `dtype`
/// ([`splat_lane`]), as `#pop.int_literal_convert` and
/// `#pop<float_literal_convert>` do.
///
/// An integer lane wraps the exact integer as the pin does, a
/// float lane rounds the exact value once, and a `bool` lane is whether the
/// integer is nonzero. A float literal converts only into float lanes.
pub fn converted_lanes(literal: &PayloadValue, dtype: Dtype, width: i64) -> Option<PayloadValue> {
    let lane = match literal {
        PayloadValue::PopIntLiteral(digits) => {
            CtLane::of_int_literal(&int_literal(digits).ok()?, dtype)?
        }
        PayloadValue::PopFloatLiteral(text) => {
            CtLane::of_float_literal(&float_literal(text).ok()?, dtype)?
        }
        _ => return None,
    };
    splat_lane(lane, dtype, width)
}

/// The one-lane `value` in each of `width` lanes of `dtype` ([`splat_lane`]), as
/// `pop.simd.splat` and `pop.cast` give it.
///
/// An exact literal is converted as [`converted_lanes`] converts it, and a
/// scalar's lane as [`cast_lane`] does.
pub fn cast_lanes(value: &PayloadValue, dtype: Dtype, width: i64) -> Option<PayloadValue> {
    let lane = match value {
        PayloadValue::IntLiteral(digits) => {
            CtLane::of_int_literal(&int_literal(digits).ok()?, dtype)?
        }
        PayloadValue::FloatLiteral(text) => {
            CtLane::of_float_literal(&float_literal(text).ok()?, dtype)?
        }
        value => {
            let (source, lane) = scalar_lane(value)?;
            CtLane::of_lane(cast_lane(source, dtype, lane.lane()))
        }
    };
    splat_lane(lane, dtype, width)
}

/// The host scalar that one `lane` of `dtype` is, an `Int`, a `UInt`, or a
/// `Float64`; `None` for a lane of any other dtype, which its vector holds.
pub fn host_scalar(dtype: Dtype, lane: &CtLane) -> Option<PayloadValue> {
    match (dtype, lane) {
        (Dtype::Float64, CtLane::Float(bits)) => Some(PayloadValue::Float(*bits)),
        (Dtype::Int, CtLane::Int(lane)) => i64::try_from(*lane).ok().map(PayloadValue::Int),
        (Dtype::UInt, CtLane::Int(lane)) => u64::try_from(*lane).ok().map(PayloadValue::UInt),
        _ => None,
    }
}

/// Compare two constants numerically, by their exact values across the
/// number forms, and two `DType`s for equality. A NaN or an infinity has no
/// exact value and compares as `pop.cmp`'s predicates do.
pub fn compare(op: InfixOp, left: &PayloadValue, right: &PayloadValue) -> Result<bool, ParamError> {
    if let (Some(left), Some(right)) = (dtype_value(left), dtype_value(right)) {
        return match op {
            InfixOp::Eq => Ok(left == right),
            InfixOp::Ne => Ok(left != right),
            _ => Err(unsupported(
                "'DType' supports only '==' and '!=' comparisons",
            )),
        };
    }
    let (Some(exact_left), Some(exact_right)) = (exact(left)?, exact(right)?) else {
        let float = |value: &PayloadValue| match value {
            PayloadValue::Float(bits) => Some(f64::from_bits(*bits)),
            _ => machine_literal(value).ok(),
        };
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

/// The integer a constant denotes, across the integer forms; a `#pop`
/// literal attribute denotes none.
pub fn integer_value(value: &PayloadValue) -> Option<IntLiteral> {
    match value {
        PayloadValue::Int(value) | PayloadValue::Index(value) => Some((*value).into()),
        PayloadValue::UInt(value) => Some((*value).into()),
        PayloadValue::IntLiteral(digits) => int_literal(digits).ok(),
        _ => None,
    }
}

/// The vector constant of `lanes` of `dtype`.
pub fn vector(dtype: Dtype, lanes: &[CtLane]) -> PayloadValue {
    PayloadValue::Simd {
        dtype: PayloadDtype(dtype),
        lanes: lanes.iter().map(PayloadLane::import).collect(),
    }
}

/// The lane of `dtype` `value` converts to as the single argument of a
/// construction ([`CtLane::converted`]), or `None` when it does not fit the
/// lane.
pub fn converted_lane(value: &PayloadValue, dtype: Dtype) -> Option<CtLane> {
    match value {
        PayloadValue::IntLiteral(digits) => {
            CtLane::of_int_literal(&int_literal(digits).ok()?, dtype)
        }
        PayloadValue::FloatLiteral(text) => {
            CtLane::of_float_literal(&float_literal(text).ok()?, dtype)
        }
        PayloadValue::Int(value) => CtLane::Int((*value).into()).converted(dtype),
        PayloadValue::UInt(value) => CtLane::Int((*value).into()).converted(dtype),
        PayloadValue::Float(bits) => CtLane::Float(*bits).converted(dtype),
        PayloadValue::Bool(value) => CtLane::Bool(*value).converted(dtype),
        PayloadValue::Simd { dtype: own, lanes } => match lanes.as_slice() {
            [lane] if own.0 == dtype => Some(lane.lane()),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn unsupported(message: &str) -> ParamError {
    ParamError::Unsupported(message.to_string())
}

/// Fold `left op right` over two constants one of which is a vector: a
/// width-1 vector or a literal splats to the other operand's shape.
fn fold_lanes(
    op: InfixOp,
    left: &PayloadValue,
    right: &PayloadValue,
) -> Result<PayloadValue, ParamError> {
    let shape = |value: &PayloadValue| match value {
        PayloadValue::Simd { dtype, lanes } => Some((dtype.0, lanes.len())),
        _ => None,
    };
    let (dtype, width) = match (shape(left), shape(right)) {
        (Some((dtype, a)), Some((_, b))) => (dtype, a.max(b)),
        (Some(shape), None) | (None, Some(shape)) => shape,
        (None, None) => return Err(unsupported("SIMD folding expects a SIMD operand")),
    };
    splat(left, dtype, width)
        .zip(splat(right, dtype, width))
        .and_then(|(left, right)| fold_lane_pairs(op, dtype, &left, &right))
        .map(|(dtype, lanes)| vector(dtype, &lanes))
        .ok_or_else(|| unsupported("unsupported compile-time SIMD operator"))
}

/// `value` as `width` lanes of `dtype`: a vector of that shape is its
/// lanes, and a width-1 one, a literal, or a `Bool` into `bool` lanes
/// splats.
fn splat(value: &PayloadValue, dtype: Dtype, width: usize) -> Option<Vec<CtLane>> {
    let lane = match value {
        PayloadValue::Simd { dtype: own, lanes } if own.0 == dtype => match lanes.as_slice() {
            lanes if lanes.len() == width => {
                return Some(lanes.iter().map(PayloadLane::lane).collect());
            }
            [lane] => lane.lane(),
            _ => return None,
        },
        PayloadValue::IntLiteral(digits) => {
            CtLane::of_int_literal(&int_literal(digits).ok()?, dtype)?
        }
        PayloadValue::FloatLiteral(text) => {
            CtLane::of_float_literal(&float_literal(text).ok()?, dtype)?
        }
        PayloadValue::Bool(value) if dtype == Dtype::Bool => CtLane::Bool(*value),
        _ => return None,
    };
    Some(vec![lane; width])
}

/// The one lane of a scalar and its dtype. `None` for any other value.
fn scalar_lane(value: &PayloadValue) -> Option<(Dtype, CtLane)> {
    Some(match value {
        PayloadValue::Int(value) => (Dtype::Int, CtLane::Int(i128::from(*value))),
        PayloadValue::UInt(value) => (Dtype::UInt, CtLane::Int(i128::from(*value))),
        PayloadValue::Float(bits) => (Dtype::Float64, CtLane::Float(*bits)),
        PayloadValue::Bool(value) => (Dtype::Bool, CtLane::Bool(*value)),
        PayloadValue::Simd { dtype, lanes } => match lanes.as_slice() {
            [lane] => (dtype.0, lane.lane()),
            _ => return None,
        },
        _ => return None,
    })
}

fn unimplemented_by(ty: &str, op: InfixOp) -> ParamError {
    unsupported(&format!(
        "'{ty}' does not implement the '{}' method",
        op.dunder().unwrap_or("operator")
    ))
}

fn literal(digits: &str) -> Result<IntLiteral, ParamError> {
    int_literal(digits).map_err(|error| ParamError::Unsupported(error.to_string()))
}

fn rational(text: &str) -> Result<FloatLiteral, ParamError> {
    float_literal(text).map_err(|error| ParamError::Unsupported(error.to_string()))
}

/// The machine `Float64` a literal beside one converts to.
fn machine_literal(value: &PayloadValue) -> Result<f64, ParamError> {
    machine_float(match value {
        PayloadValue::IntLiteral(digits) => literal(digits)?.to_f64(),
        PayloadValue::FloatLiteral(text) => rational(text)?.to_f64(),
        _ => None,
    })
}

/// The exact value of a number, `None` for a NaN, an infinity, and a value
/// that is no number.
fn exact(value: &PayloadValue) -> Result<Option<FloatLiteral>, ParamError> {
    Ok(match value {
        PayloadValue::Float(bits) => FloatLiteral::from_f64(f64::from_bits(*bits)),
        PayloadValue::FloatLiteral(text) => Some(rational(text)?),
        integer => integer_value(integer).map(|value| FloatLiteral::from_int(&value)),
    })
}

/// The vector of `width` lanes, each `lane` of `dtype`, in its host form: an
/// `Int`, a `UInt`, or a `Float64` is held as that scalar.
fn splat_lane(lane: CtLane, dtype: Dtype, width: i64) -> Option<PayloadValue> {
    let hosted = (width == 1).then(|| host_scalar(dtype, &lane)).flatten();
    let width = usize::try_from(width).ok()?;
    Some(hosted.unwrap_or_else(|| vector(dtype, &vec![lane; width])))
}

/// A literal as its `#pop` attribute; any other value itself.
fn literal_attribute(value: PayloadValue) -> PayloadValue {
    match value {
        PayloadValue::IntLiteral(digits) => PayloadValue::PopIntLiteral(digits),
        PayloadValue::FloatLiteral(text) => PayloadValue::PopFloatLiteral(text),
        value => value,
    }
}
