//! The scalar folds of the integer operators over constant payloads,
//! upstream's folds over `#kgen.int`, `index`, and `#pop.int_literal`
//! attributes.
//!
//! The arithmetic is [`mojito_types::param_expr::fold`]'s, which the check
//! folds a `CtValue` by. Only the choice of a rule by the operands' forms is
//! stated here, over [`PayloadValue`]. A form no rule here takes is refused.

use mojito_ast::ast::InfixOp;
use mojito_common::literal::{FloatLiteral, IntLiteral};
use mojito_types::ct::CtValue;
use mojito_types::param_expr::ParamError;
use mojito_types::param_expr::fold::{
    fold_float_literal, fold_int, fold_int_literal, fold_uint, machine_int, machine_uint,
};

use super::value::{PayloadValue, float_literal, int_literal};

/// Fold `left op right` over two integers or two literals.
///
/// A literal beside a machine integer takes its type, and a comparison is a
/// `Bool`. Two `#pop` literal attributes fold as
/// `#pop<int_literal_bin>` does, a zero divisor of `floordiv` and `mod`
/// giving `0`.
pub fn fold_infix(
    op: InfixOp,
    left: &PayloadValue,
    right: &PayloadValue,
) -> Result<PayloadValue, ParamError> {
    use PayloadValue::{Index, Int, PopFloatLiteral, PopIntLiteral, UInt};
    let folds_to_zero = matches!(op, InfixOp::FloorDiv | InfixOp::Mod);
    match (left, right) {
        (PopIntLiteral(_), PopIntLiteral(b)) if folds_to_zero && literal(b)?.is_zero() => {
            return Ok(PopIntLiteral("0".to_string()));
        }
        (PopIntLiteral(a), PopIntLiteral(b)) => {
            return fold_infix(
                op,
                &PayloadValue::IntLiteral(a.clone()),
                &PayloadValue::IntLiteral(b.clone()),
            )
            .map(literal_attribute);
        }
        (PopFloatLiteral(a), PopFloatLiteral(b)) => {
            return fold_infix(
                op,
                &PayloadValue::FloatLiteral(a.clone()),
                &PayloadValue::FloatLiteral(b.clone()),
            )
            .map(literal_attribute);
        }
        _ => {}
    }
    if matches!(
        op,
        InfixOp::Eq | InfixOp::Ne | InfixOp::Lt | InfixOp::Gt | InfixOp::Le | InfixOp::Ge
    ) {
        return compare(op, left, right).map(PayloadValue::Bool);
    }
    match (left, right) {
        (Int(a), Int(b)) => fold_int(op, *a, *b).map(Int),
        (UInt(a), UInt(b)) => fold_uint(op, *a, *b).map(UInt),
        (Index(a), Index(b)) => fold_int(op, *a, *b).map(Index),
        (PayloadValue::IntLiteral(a), PayloadValue::IntLiteral(b)) => {
            match fold_int_literal(op, &literal(a)?, &literal(b)?)? {
                CtValue::IntLiteral(value) => Ok(PayloadValue::IntLiteral(value.to_string())),
                CtValue::FloatLiteral(value) => Ok(PayloadValue::FloatLiteral(value.to_string())),
                _ => Err(unsupported("unsupported exact compile-time operator")),
            }
        }
        (PayloadValue::FloatLiteral(a), PayloadValue::FloatLiteral(b)) => {
            fold_float_literal(op, &rational(a)?, &rational(b)?)
                .map(|value| PayloadValue::FloatLiteral(value.to_string()))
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
        _ => Err(unsupported("unsupported compile-time operands")),
    }
}

/// Fold unary `-` over an `Int` or an exact literal.
pub fn fold_neg(value: &PayloadValue) -> Result<PayloadValue, ParamError> {
    match value {
        PayloadValue::Int(value) => Ok(PayloadValue::Int(value.wrapping_neg())),
        PayloadValue::IntLiteral(digits) => {
            Ok(PayloadValue::IntLiteral(literal(digits)?.neg().to_string()))
        }
        _ => Err(unsupported("unary '-' expects a comptime numeric value")),
    }
}

/// Compare two integers or literals by their exact values.
pub fn compare(op: InfixOp, left: &PayloadValue, right: &PayloadValue) -> Result<bool, ParamError> {
    let (left, right) = (exact(left)?, exact(right)?);
    let ordering = left.as_rational().cmp(right.as_rational());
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

fn unsupported(message: &str) -> ParamError {
    ParamError::Unsupported(message.to_string())
}

fn literal(digits: &str) -> Result<IntLiteral, ParamError> {
    int_literal(digits).map_err(|error| ParamError::Unsupported(error.to_string()))
}

fn rational(text: &str) -> Result<FloatLiteral, ParamError> {
    float_literal(text).map_err(|error| ParamError::Unsupported(error.to_string()))
}

fn exact(value: &PayloadValue) -> Result<FloatLiteral, ParamError> {
    if let PayloadValue::FloatLiteral(text) = value {
        return rational(text);
    }
    integer_value(value)
        .map(|value| FloatLiteral::from_int(&value))
        .ok_or_else(|| unsupported("numeric comparison expects numeric operands"))
}

/// A literal as its `#pop` attribute; any other value itself.
fn literal_attribute(value: PayloadValue) -> PayloadValue {
    match value {
        PayloadValue::IntLiteral(digits) => PayloadValue::PopIntLiteral(digits),
        PayloadValue::FloatLiteral(text) => PayloadValue::PopFloatLiteral(text),
        value => value,
    }
}
