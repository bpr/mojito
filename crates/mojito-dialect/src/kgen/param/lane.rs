//! One lane of a constant SIMD value, and what converts and compares one.

use mojito_ast::ast::{Dtype, InfixOp};
use mojito_common::literal::{FloatLiteral, IntLiteral};

use crate::mlir::Lane;

/// One lane of a compile-time SIMD value: integer lanes hold the post-wrap
/// mathematical value (an unsigned lane is non-negative), float lanes their
/// IEEE bits (so equality is structural).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CtLane {
    Int(i128),
    Float(u64),
    Bool(bool),
}

impl CtLane {
    /// The lane of `dtype` this lane of a host scalar converts to: a `Bool`
    /// or an integer wraps into an integer lane, a number rounds into a float
    /// lane, and a `Bool` alone is a `bool` lane.
    pub fn converted(&self, dtype: Dtype) -> Option<Self> {
        let rounded = |value| Some(Self::Float(dtype.round_lane(value).to_bits()));
        let wrapped = |value| Some(Self::Int(wrap_lane(dtype, value)));
        match (dtype, self) {
            (Dtype::Bool, Self::Bool(value)) => Some(Self::Bool(*value)),
            (Dtype::Bool, _) => None,
            (Dtype::Float16 | Dtype::Float32 | Dtype::Float64, lane) => match lane {
                Self::Float(bits) => rounded(f64::from_bits(*bits)),
                Self::Int(value) => rounded(*value as f64),
                Self::Bool(_) => None,
            },
            (_, Self::Int(value)) => wrapped(*value),
            (_, Self::Bool(value)) => wrapped(i128::from(*value)),
            (_, Self::Float(_)) => None,
        }
    }

    /// This lane as the pure core ops' evaluators read it
    /// ([`Lane`]).
    pub const fn lane(&self) -> Lane {
        match self {
            Self::Int(n) => Lane::Int(*n),
            Self::Float(bits) => Lane::Float(f64::from_bits(*bits)),
            Self::Bool(b) => Lane::Bool(*b),
        }
    }

    /// The lane an evaluator computed.
    pub const fn of_lane(lane: Lane) -> Self {
        match lane {
            Lane::Int(n) => Self::Int(n),
            Lane::Float(x) => Self::Float(x.to_bits()),
            Lane::Bool(b) => Self::Bool(b),
        }
    }

    /// Materialize an exact integer literal into one lane of `dtype`, as
    /// upstream's `SIMD.__init__(IntLiteral)` does: an integer lane wraps at
    /// the dtype's width, a float lane rounds the exact literal once, and a
    /// `bool` lane is whether the literal is nonzero, as the pin's
    /// `#pop.int_literal_convert` is.
    pub fn of_int_literal(literal: &IntLiteral, dtype: Dtype) -> Option<Self> {
        if dtype.is_float() {
            return Self::of_float_literal(&FloatLiteral::from_int(literal), dtype);
        }
        if dtype == Dtype::Bool {
            return Some(Self::Bool(!literal.is_zero()));
        }
        let bits = dtype.bit_width();
        match dtype {
            _ if dtype.is_unsigned() => literal.wrapping_unsigned(bits).map(i128::from),
            _ => literal.wrapping_signed(bits).map(i128::from),
        }
        .map(Self::Int)
    }

    /// Materialize an exact float literal into one lane of a float `dtype`,
    /// correctly rounded once; `None` for an integer or `bool` lane.
    pub fn of_float_literal(literal: &FloatLiteral, dtype: Dtype) -> Option<Self> {
        dtype
            .is_float()
            .then(|| dtype.float_literal_lane(literal))
            .flatten()
            .map(|lane| Self::Float(lane.to_bits()))
    }

    /// One lane of a `#kgen.simd<…>` attribute of `dtype`, spelled as the
    /// pin reads it: `true` or `false` for a `bool` lane, a decimal integer
    /// for an integer lane, and a quoted decimal float, `"inf"`, `"-inf"`,
    /// or `"nan"` for a float lane. `None` for any other spelling.
    pub fn parse_attribute(text: &str, dtype: Dtype) -> Option<Self> {
        let text = text.trim();
        if dtype == Dtype::Bool {
            return match text {
                "true" => Some(Self::Bool(true)),
                "false" => Some(Self::Bool(false)),
                _ => None,
            };
        }
        if dtype.is_float() {
            let text = text.strip_prefix('"')?.strip_suffix('"')?;
            let (negative, magnitude) = text
                .strip_prefix('-')
                .map_or((false, text), |magnitude| (true, magnitude));
            return match FloatLiteral::parse_decimal(magnitude) {
                Some(literal) => {
                    Self::of_float_literal(&if negative { literal.neg() } else { literal }, dtype)
                }
                None => matches!(magnitude, "inf" | "nan")
                    .then(|| text.parse::<f64>().ok())
                    .flatten()
                    .map(|value| Self::Float(dtype.round_lane(value).to_bits())),
            };
        }
        let (negative, magnitude) = text
            .strip_prefix('-')
            .map_or((false, text), |magnitude| (true, magnitude));
        let literal = IntLiteral::parse_radix(magnitude, 10)?;
        Self::of_int_literal(&if negative { literal.neg() } else { literal }, dtype)
    }
}

/// Wrap an integer to the mathematical value of a `dtype` lane (two's
/// complement for signed lanes, modulo 2^bits for unsigned ones).
pub fn wrap_lane(dtype: Dtype, value: i128) -> i128 {
    match dtype {
        Dtype::Int | Dtype::Int64 => i128::from(value as i64),
        Dtype::Int8 => i128::from(value as i8),
        Dtype::Int16 => i128::from(value as i16),
        Dtype::Int32 => i128::from(value as i32),
        Dtype::UInt8 => i128::from(value as u8),
        Dtype::UInt16 => i128::from(value as u16),
        Dtype::UInt32 => i128::from(value as u32),
        Dtype::UInt | Dtype::UInt64 => i128::from(value as u64),
        Dtype::UInt1 => value & 0b1,
        Dtype::UInt2 => value & 0b11,
        Dtype::UInt4 => value & 0b1111,
        Dtype::Float16 | Dtype::Float32 | Dtype::Float64 | Dtype::Bool => value,
        // No lane of these dtypes exists (`Dtype::has_lane`), so no lane
        // arithmetic reaches them.
        Dtype::UInt128
        | Dtype::Int128
        | Dtype::UInt256
        | Dtype::Int256
        | Dtype::Float4E2M1Fn
        | Dtype::Float6E2M3Fn
        | Dtype::Float6E3M2Fn
        | Dtype::Float8E8M0Fnu
        | Dtype::Float8E3M4
        | Dtype::Float8E4M3Fn
        | Dtype::Float8E4M3Fnuz
        | Dtype::Float8E5M2
        | Dtype::Float8E5M2Fnuz
        | Dtype::BFloat16 => value,
    }
}

/// A lane comparison under `pop.cmp`'s predicates, or `None` for an
/// operator that is not one.
///
/// An unordered pair (a `NaN` lane) compares true only under `ne`, which
/// is unordered (`fcmp une`); every other predicate is ordered.
pub fn lane_compare<T: PartialOrd + Copy>(op: InfixOp, a: T, b: T) -> Option<bool> {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let order = a.partial_cmp(&b);
    Some(match op {
        InfixOp::Eq => order == Some(Equal),
        InfixOp::Ne => order != Some(Equal),
        InfixOp::Lt => order == Some(Less),
        InfixOp::Gt => order == Some(Greater),
        InfixOp::Le => matches!(order, Some(Less | Equal)),
        InfixOp::Ge => matches!(order, Some(Greater | Equal)),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_literal_materializes_at_its_lane() {
        let int = |value: i64, dtype| CtLane::of_int_literal(&IntLiteral::from(value), dtype);
        assert_eq!(int(300, Dtype::UInt8), Some(CtLane::Int(44)));
        assert_eq!(int(-1, Dtype::UInt8), Some(CtLane::Int(255)));
        assert_eq!(int(70000, Dtype::Int16), Some(CtLane::Int(4464)));
        assert_eq!(int(-2, Dtype::Int), Some(CtLane::Int(-2)));
        assert_eq!(int(2, Dtype::Bool), Some(CtLane::Bool(true)));
        assert_eq!(int(0, Dtype::Bool), Some(CtLane::Bool(false)));
        let float = |value: f32| Some(CtLane::Float(f64::from(value).to_bits()));
        let tenth = FloatLiteral::parse_decimal("0.1").expect("a decimal literal");
        let at = |dtype| CtLane::of_float_literal(&tenth, dtype);
        assert_eq!(at(Dtype::Float32), float(0.1));
        assert_eq!(at(Dtype::Int32), None);
        // 2^60 + 2^36 + 1 is just above the midpoint of two `float32`s; a
        // detour through `f64` lands on the midpoint and rounds to even.
        assert_eq!(
            int((1 << 60) + (1 << 36) + 1, Dtype::Float32),
            float(2f32.powi(60) + 2f32.powi(37))
        );
    }
}
