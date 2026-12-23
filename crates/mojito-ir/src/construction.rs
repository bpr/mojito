//! What an initializer's witness call constructs once its type closes.
//!
//! Upstream folds the `#kgen.get_witness` of a `T()`, `Ts[i]()`, `FT()`,
//! or `T(copy=x)` wherever substitution closes its type. MIR's elaboration
//! seam and the dialects' `inline-parametric` both fold it by
//! [`initializer_construction`]: a scalar's zero, a call of the member the
//! struct's conformance records, or a copy of the source's value.

use crate::lifecycle_rules::initializer_arguments;
use crate::value::Const;
use mojito_checked::declaration::TraitDeclaration;
use mojito_checked::declarations::Declarations;
use mojito_types::types::{Ty, TyArg, TyKind, builtin_copy_is_value_read, is_symbolic};
use std::fmt;

/// The construction an initializer's witness call is at a closed type.
#[derive(Clone, Debug, PartialEq)]
pub enum InitializerConstruction<'d> {
    /// A scalar's zero value.
    Zero(Const),
    /// A call of the struct's member `initializer` on the call's operands,
    /// the struct's arguments passed as `arguments`.
    Call {
        initializer: &'d str,
        arguments: Vec<TyArg>,
    },
    /// A copy of the one operand's value, read through a reference that
    /// passes it by address.
    Copy,
}

/// A construction its bound type cannot build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeConstructionError {
    /// A default construction of a type that has no default.
    NotAStruct(Ty),
}

impl fmt::Display for TypeConstructionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAStruct(ty) => write!(f, "default-constructing `{ty}`, which is no struct"),
        }
    }
}

impl std::error::Error for TypeConstructionError {}

/// The construction a call of the initializer `requirement`'s witness at
/// `ty`, passing `operands` operands, builds; `None` while the call stays.
///
/// A nullary initializer's is `ty`'s default construction: a scalar's zero
/// value, or a call of the member the struct's conformance records for the
/// requirement ([`Declarations::witness`]). `Copyable`'s copies its source
/// ([`copy_construction`]), a built-in's by the value read. A type still
/// symbolic, a struct recording no witness, and a copy at a type with no
/// copy initializer here keep the call.
///
/// # Errors
///
/// When the closed type cannot be default-constructed.
pub fn initializer_construction<'d>(
    ty: &Ty,
    requirement: &str,
    operands: usize,
    declarations: &'d Declarations,
) -> Result<Option<InitializerConstruction<'d>>, TypeConstructionError> {
    if requirement == TraitDeclaration::copy_initializer().dispatch {
        return Ok(match ty.kind() {
            _ if operands != 1 => None,
            kind if builtin_copy_is_value_read(kind) => Some(InitializerConstruction::Copy),
            TyKind::Struct(..) => Some(copy_construction(ty, declarations)),
            _ => None,
        });
    }
    if is_symbolic(ty) {
        return Ok(None);
    }
    let zero = match ty.kind() {
        kind if kind.is_int() || kind.is_uint() => Some(Const::Int(0)),
        kind if kind.is_bool() => Some(Const::Bool(false)),
        kind if kind.is_float64() => Some(Const::Float(0.0)),
        TyKind::None => Some(Const::None),
        _ => None,
    };
    if let Some(zero) = zero {
        return Ok(Some(InitializerConstruction::Zero(zero)));
    }
    match ty.kind() {
        TyKind::Struct(..) => Ok(declarations
            .witness(ty, requirement)
            .map(|initializer| initializer_call(ty, initializer, declarations))),
        _ => Err(TypeConstructionError::NotAStruct(ty.clone())),
    }
}

/// The copy construction (`S(copy=x)`) of the struct `ty`.
///
/// It is a call of the copy initializer the struct's member table records
/// ([`Declarations::copy_initializer`]), or the value's copy for a struct
/// whose copy is its trivial fieldwise copy, which records none.
pub fn copy_construction<'d>(
    ty: &Ty,
    declarations: &'d Declarations,
) -> InitializerConstruction<'d> {
    declarations
        .copy_initializer(ty)
        .map_or(InitializerConstruction::Copy, |initializer| {
            initializer_call(ty, initializer, declarations)
        })
}

fn initializer_call<'d>(
    ty: &Ty,
    initializer: &'d str,
    declarations: &Declarations,
) -> InitializerConstruction<'d> {
    InitializerConstruction::Call {
        initializer,
        arguments: initializer_arguments(ty, initializer, declarations),
    }
}
