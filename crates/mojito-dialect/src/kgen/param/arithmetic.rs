//! The arithmetic of the scalar folds, over host numbers and lanes.
//!
//! Arithmetic domains are explicit. Exact literals never narrow. Machine
//! `Int`/`UInt` addition, subtraction, and multiplication wrap at 64 bits, and
//! `//`/`%` floor toward the divisor's sign, as the pinned Mojo folds them
//! (`assets/ok/param_expr_arithmetic.mojo`,
//! `param_expr_overflow.mojo`). A literal beside a machine operand converts
//! to the machine type first.
//!
//! A machine scalar or SIMD lane is the `binary` or `unary` lane its
//! operator dunder's body computes, by the evaluator the VM runs
//! ([`binary_lane`], [`unary_lane`]), with what the dunder adds around the
//! op: an integer `//` or `%` by zero is the zero lane `SIMD.__floordiv__`
//! selects, and a shift outside the lane is refused, as the pin refuses the
//! poison. A comparison is `pop.cmp`, which gives a `bool` mask under its
//! predicates (a NaN lane is unequal to everything, and ordered under no other
//! predicate).

use mojito_ast::ast::{Dtype, InfixOp, PrefixOp};
use mojito_common::literal::{FloatLiteral, IntLiteral};

use super::error::ParamError;
use super::lane::CtLane;
use crate::mlir::{Lane, binary_lane, unary_lane};

/// Fold `a op b` over two machine `Int`s or `index`es, wrapping at 64 bits.
pub fn fold_int(op: InfixOp, a: i64, b: i64) -> Result<i64, ParamError> {
    match op {
        // `SIMD.__pow__`'s `_powi`, over the exponent cast to `Int32`.
        InfixOp::Pow => {
            return Ok(match b as i32 {
                exponent if exponent < 0 => match a {
                    1 => 1,
                    -1 if exponent % 2 == 0 => 1,
                    -1 => -1,
                    _ => 0,
                },
                exponent => a.wrapping_pow(exponent.unsigned_abs()),
            });
        }
        InfixOp::Div if b == 0 => return Err(zero_divisor(a, b)),
        InfixOp::Shl | InfixOp::Shr => {
            shift_amount(b)?;
        }
        _ => {}
    }
    match operator_lane(op, Dtype::Int, Lane::Int(a.into()), Lane::Int(b.into())) {
        Some(Lane::Int(lane)) => Ok(lane as i64),
        _ => Err(unsupported("unsupported compile-time operator")),
    }
}

/// Fold `a op b` over two machine `UInt`s, wrapping at 64 bits.
pub fn fold_uint(op: InfixOp, a: u64, b: u64) -> Result<u64, ParamError> {
    match op {
        // `SIMD.__pow__`'s `_powi`, over the exponent cast to `Int32`.
        InfixOp::Pow => {
            return Ok(match b as i32 {
                exponent if exponent < 0 => match a {
                    1 => 1,
                    u64::MAX if exponent % 2 == 0 => 1,
                    u64::MAX => u64::MAX,
                    _ => 0,
                },
                exponent => a.wrapping_pow(exponent.unsigned_abs()),
            });
        }
        InfixOp::Div if b == 0 => return Err(zero_divisor(a, b)),
        InfixOp::Shl | InfixOp::Shr => {
            shift_amount(i64::try_from(b).unwrap_or(-1))?;
        }
        _ => {}
    }
    match operator_lane(op, Dtype::UInt, Lane::Int(a.into()), Lane::Int(b.into())) {
        Some(Lane::Int(lane)) => Ok(lane as u64),
        _ => Err(unsupported("unsupported compile-time operator")),
    }
}

/// An exact number a fold of literals gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExactNumber {
    Int(IntLiteral),
    Float(FloatLiteral),
}

/// Fold `a op b` over two exact integers: an integer, or `/`'s exact
/// quotient.
pub fn fold_int_literal(
    op: InfixOp,
    a: &IntLiteral,
    b: &IntLiteral,
) -> Result<ExactNumber, ParamError> {
    let value = match op {
        InfixOp::Add => Some(ExactNumber::Int(a.add(b))),
        InfixOp::Sub => Some(ExactNumber::Int(a.sub(b))),
        InfixOp::Mul => Some(ExactNumber::Int(a.mul(b))),
        InfixOp::Div => FloatLiteral::from_int(a)
            .div(&FloatLiteral::from_int(b))
            .map(ExactNumber::Float),
        InfixOp::FloorDiv => a.floor_div(b).map(ExactNumber::Int),
        InfixOp::Mod => a.floor_mod(b).map(ExactNumber::Int),
        InfixOp::Pow => a.pow(b).map(ExactNumber::Int),
        InfixOp::Shl => a.shl(b).map(ExactNumber::Int),
        InfixOp::Shr => a.shr(b).map(ExactNumber::Int),
        InfixOp::BitAnd => Some(ExactNumber::Int(a.bitand(b))),
        InfixOp::BitOr => Some(ExactNumber::Int(a.bitor(b))),
        InfixOp::BitXor => Some(ExactNumber::Int(a.bitxor(b))),
        _ => return Err(unsupported("unsupported exact compile-time operator")),
    };
    value.ok_or_else(|| arithmetic("invalid exact compile-time arithmetic"))
}

/// Fold `a op b` over two exact rationals.
pub fn fold_float_literal(
    op: InfixOp,
    a: &FloatLiteral,
    b: &FloatLiteral,
) -> Result<FloatLiteral, ParamError> {
    let value = match op {
        InfixOp::Add => Some(a.add(b)),
        InfixOp::Sub => Some(a.sub(b)),
        InfixOp::Mul => Some(a.mul(b)),
        InfixOp::Div => a.div(b),
        InfixOp::FloorDiv => a.floor_div(b),
        InfixOp::Mod => a.floor_mod(b),
        _ => {
            return Err(unsupported("unsupported exact compile-time float operator"));
        }
    };
    value.ok_or_else(|| arithmetic("invalid exact compile-time arithmetic"))
}

/// The machine `Int` a literal beside one converts to.
pub fn machine_int(value: &IntLiteral) -> Result<i64, ParamError> {
    value
        .wrapping_signed(64)
        .ok_or_else(|| arithmetic("compile-time integer overflow"))
}

/// The machine `UInt` a literal beside one converts to.
pub fn machine_uint(value: &IntLiteral) -> Result<u64, ParamError> {
    value
        .wrapping_unsigned(64)
        .ok_or_else(|| arithmetic("compile-time integer overflow"))
}

/// The machine `Float64` a literal beside one converts to: `nearest`, unless
/// the literal has none.
pub fn machine_float(nearest: Option<f64>) -> Result<f64, ParamError> {
    nearest.ok_or_else(|| arithmetic("invalid exact compile-time arithmetic"))
}

/// Fold `a op b` over two machine `Float64`s, whose arithmetic is IEEE and
/// is never reassociated; only the four field operations fold.
pub fn fold_float(op: InfixOp, a: f64, b: f64) -> Result<f64, ParamError> {
    let lane = match op {
        InfixOp::Add | InfixOp::Sub | InfixOp::Mul | InfixOp::Div => {
            binary_lane(op, Dtype::Float64, Lane::Float(a), Lane::Float(b)).ok()
        }
        _ => None,
    };
    match lane {
        Some(Lane::Float(value)) => Ok(value),
        _ => Err(unsupported("unsupported compile-time operands")),
    }
}

/// Fold `left op right` lane by lane ([`operator_lane`]) over two vectors of
/// `dtype` lanes and one shape, `None` for an operator with no value there.
///
/// A comparison gives a `bool` mask. A shift whose amount is outside the
/// lane width is refused, since the pinned Mojo rejects it as a constant.
pub fn fold_lane_pairs(
    op: InfixOp,
    dtype: Dtype,
    left: &[CtLane],
    right: &[CtLane],
) -> Option<(Dtype, Vec<CtLane>)> {
    use InfixOp::{Eq, Ge, Gt, Le, Lt, Ne, Shl, Shr};
    let in_width = |amount: &i128| (0..i128::from(dtype.bit_width())).contains(amount);
    let lanes = left
        .iter()
        .zip(right)
        .map(|pair| match pair {
            (CtLane::Int(_), CtLane::Int(b)) if matches!(op, Shl | Shr) && !in_width(b) => None,
            (a, b) => operator_lane(op, dtype, a.lane(), b.lane()).map(CtLane::of_lane),
        })
        .collect::<Option<_>>()?;
    let compares = matches!(op, Eq | Ne | Lt | Gt | Le | Ge);
    Some((if compares { Dtype::Bool } else { dtype }, lanes))
}

/// `pop.neg` of one lane of `dtype`: a `bool` lane negates to its inversion,
/// as the pin folds it over a mask.
pub fn neg_lane(dtype: Dtype, lane: &CtLane) -> Option<CtLane> {
    match lane {
        CtLane::Bool(value) => Some(CtLane::Bool(!value)),
        lane => unary_lane(PrefixOp::Neg, dtype, lane.lane())
            .ok()
            .map(CtLane::of_lane),
    }
}

fn arithmetic(message: &str) -> ParamError {
    ParamError::Arithmetic(message.to_string())
}

fn unsupported(message: &str) -> ParamError {
    ParamError::Unsupported(message.to_string())
}

/// One lane of the source operator `op` over two lanes of `dtype`, as the
/// pin folds `SIMD`'s operator dunder: the `binary` lane its body computes
/// ([`binary_lane`]), where an integer `//` or `%` by a zero lane is the
/// zero lane the dunder selects. A float `%`, which the dunder computes
/// from a truncated quotient, does not fold.
fn operator_lane(op: InfixOp, dtype: Dtype, a: Lane, b: Lane) -> Option<Lane> {
    match (op, a, b) {
        (InfixOp::FloorDiv | InfixOp::Mod, Lane::Int(_), Lane::Int(0)) => Some(Lane::Int(0)),
        (InfixOp::Mod, Lane::Float(_), _) => None,
        _ => binary_lane(op, dtype, a, b).ok(),
    }
}

fn shift_amount(amount: i64) -> Result<u32, ParamError> {
    u32::try_from(amount)
        .ok()
        .filter(|amount| *amount < 64)
        .ok_or_else(|| arithmetic("invalid or resource-limited compile-time shift"))
}

/// The pin's rejection of an integer `pop.div` by zero, which it cannot
/// simplify.
fn zero_divisor(a: impl std::fmt::Display, b: impl std::fmt::Display) -> ParamError {
    ParamError::Arithmetic(format!("could not simplify operator div({a}, {b})"))
}
