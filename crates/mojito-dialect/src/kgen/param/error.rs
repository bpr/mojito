//! Why a parameter expression has no value or cannot be built.

use std::fmt;

/// A structured expression error. It is never `false`, `None`, or an
/// arbitrary constant; the owning phase maps it to its source diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParamError {
    TypeMismatch {
        operation: String,
        expected: String,
        found: String,
    },
    Arity {
        operation: String,
        found: usize,
    },
    /// An evaluation that has no value: division by zero, an overflowing
    /// literal power, a negative literal exponent.
    Arithmetic(String),
    /// An operator the compile-time surface does not define.
    Unsupported(String),
    /// A constant was required and a parameter, hole, or query remains.
    NotConstant(String),
    /// The canonical polynomial would exceed
    /// [`MAX_MONOMIALS`](super::polynomial::MAX_MONOMIALS).
    Budget {
        limit: usize,
    },
    /// A reflection query over a closed subject that has no answer.
    Reflect(ReflectError),
    /// A builtin application whose callee's `comptime assert` fails at its
    /// arguments.
    Constraint(String),
}

impl fmt::Display for ParamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TypeMismatch {
                operation,
                expected,
                found,
            } => write!(
                f,
                "parameter expression '{operation}' expects {expected}, found {found}"
            ),
            Self::Arity { operation, found } => write!(
                f,
                "parameter expression '{operation}' does not take {found} operands"
            ),
            Self::Arithmetic(message) | Self::Unsupported(message) => write!(f, "{message}"),
            Self::NotConstant(what) => {
                write!(f, "'{what}' is not a compile-time constant here")
            }
            Self::Budget { limit } => write!(
                f,
                "parameter expression exceeds the canonicalization budget of {limit} terms"
            ),
            Self::Reflect(error) => write!(f, "{error}"),
            Self::Constraint(text) => write!(f, "constraint failed: {text}"),
        }
    }
}

impl std::error::Error for ParamError {}

/// Why a reflection query over a closed subject has no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReflectError {
    /// `field_index[name]()` or `field[name]` of a field the struct lacks.
    NoField { owner: String, field: String },
    /// A field query of a type that is not a struct.
    NotStruct { subject: String, query: String },
}

impl fmt::Display for ReflectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoField { owner, field } => {
                write!(f, "struct '{owner}' has no field named '{field}'")
            }
            Self::NotStruct { subject, query } => {
                write!(f, "reflect[{subject}].{query} requires a struct type")
            }
        }
    }
}
