//! The casts between a storage and the MLIR builtin type it holds, upstream's
//! `CastToBuiltinAttr::get` and `CastFromBuiltinAttr::get`.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;

use super::attrs::{CastFromBuiltinAttr, CastToBuiltinAttr};
use super::domain::{BoolDomain, IntDomain, bool_domain, int_domain, spelled};
use super::error::ParamError;
use super::operator::{domain_name, integer, machine_type, map_polynomial};
use super::struct_value::extract;
use super::value::{PayloadValue, int_literal, typed_constant};
use super::{ParamKey, boolean};
use crate::kgen::types::SimdType;
use crate::mojito::IndexType;
use crate::named_types;
use crate::types::isa;

/// Which way a cast goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinCast {
    ToBuiltin,
    FromBuiltin,
}

impl BuiltinCast {
    #[must_use]
    pub const fn inverse(self) -> Self {
        match self {
            Self::ToBuiltin => Self::FromBuiltin,
            Self::FromBuiltin => Self::ToBuiltin,
        }
    }

    /// The cast `operand`, unfolded, of the type `ty`.
    pub fn node(self, ctx: &Context, arg: ParamKey, ty: TypeHandle) -> ParamKey {
        match self {
            Self::ToBuiltin => ParamKey::new(ctx, CastToBuiltinAttr { arg, ty }),
            Self::FromBuiltin => ParamKey::new(ctx, CastFromBuiltinAttr { arg, ty }),
        }
    }

    /// The operand of `key`, when it is a cast this way.
    pub fn operand(self, ctx: &Context, key: ParamKey) -> Option<ParamKey> {
        match self {
            Self::ToBuiltin => (key.dyn_cast::<CastToBuiltinAttr>(ctx)).map(|cast| cast.arg),
            Self::FromBuiltin => (key.dyn_cast::<CastFromBuiltinAttr>(ctx)).map(|cast| cast.arg),
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::ToBuiltin => "cast_to_builtin",
            Self::FromBuiltin => "cast_from_builtin",
        }
    }
}

impl CastToBuiltinAttr {
    /// The storage `arg`, or the `Int`, `Bool`, or `IntLiteral` holding one, as
    /// the builtin value it holds.
    ///
    /// # Errors
    ///
    /// A storage no builtin type holds the value of.
    pub fn get(ctx: &Context, arg: ParamKey) -> Result<ParamKey, ParamError> {
        cast(ctx, BuiltinCast::ToBuiltin, arg)
    }
}

impl CastFromBuiltinAttr {
    /// The builtin value `arg` in the storage that holds it.
    ///
    /// # Errors
    ///
    /// A type no storage holds a value of.
    pub fn get(ctx: &Context, arg: ParamKey) -> Result<ParamKey, ParamError> {
        cast(ctx, BuiltinCast::FromBuiltin, arg)
    }
}

/// Whether a value of the `!kgen.simd` type `storage` is held as one of the
/// type `builtin`, upstream's `isConvertibleTo`. An `IntLiteral`, which folds
/// as the storage it converts to, is one too.
pub fn is_convertible(ctx: &Context, storage: TypeHandle, builtin: TypeHandle) -> bool {
    if isa::<IndexType>(ctx, builtin) {
        return matches!(
            int_domain(ctx, storage),
            Some(IntDomain::IntStorage | IntDomain::Literal)
        );
    }
    if builtin == named_types::i1(ctx) {
        return bool_domain(ctx, storage) == Some(BoolDomain::Storage);
    }
    builtin == named_types::ui8(ctx) && storage == SimdType::scalar(ctx, Dtype::UInt8)
}

/// A cast between a storage and the MLIR builtin type it holds.
///
/// Between `Int`'s `!kgen.scalar<index>` and `index` it maps the canonical
/// polynomial: each coefficient is kept and each atom maps to its cast, a
/// cast of the inverse cast being its operand. An `Int` operand casts its
/// storage, and a symbolic `IntLiteral` one casts from the literal domain.
/// [`boolean::cast`] and [`ui8_cast`] are the other pairs.
fn cast(ctx: &Context, cast: BuiltinCast, operand: ParamKey) -> Result<ParamKey, ParamError> {
    if let Some(folded) = boolean::cast(ctx, cast, operand)? {
        return Ok(folded);
    }
    if let Some(folded) = ui8_cast(ctx, cast, operand)? {
        return Ok(folded);
    }
    let held = int_domain(ctx, operand.ty(ctx));
    let closed = operand.value(ctx);
    let (from, to) = match cast {
        BuiltinCast::ToBuiltin if held == Some(IntDomain::Literal) && closed.is_none() => {
            (IntDomain::Literal, IntDomain::Index)
        }
        BuiltinCast::ToBuiltin => (IntDomain::IntStorage, IntDomain::Index),
        BuiltinCast::FromBuiltin => (IntDomain::Index, IntDomain::IntStorage),
    };
    let operand = match (closed, held) {
        (Some(PayloadValue::IntLiteral(digits)), _) if from == IntDomain::IntStorage => {
            let value =
                int_literal(digits).map_err(|error| ParamError::Unsupported(error.to_string()))?;
            integer(ctx, from, &value)
        }
        (_, Some(scalar @ IntDomain::Int)) if from == IntDomain::IntStorage => {
            extract(ctx, scalar, operand)?
        }
        _ => operand,
    };
    if int_domain(ctx, operand.ty(ctx)) != Some(from) {
        return Err(ParamError::TypeMismatch {
            operation: cast.name().to_string(),
            expected: domain_name(ctx, from),
            found: spelled(ctx, operand.ty(ctx)),
        });
    }
    let ty = machine_type(ctx, to);
    map_polynomial(ctx, from, to, operand, |atom| {
        (cast.inverse().operand(ctx, atom))
            .filter(|inner| int_domain(ctx, inner.ty(ctx)) == Some(to))
            .unwrap_or_else(|| cast.node(ctx, atom, ty))
    })
}

/// A cast between a `UInt8`'s `!kgen.scalar<ui8>` storage and the MLIR
/// builtin `ui8`: a constant retypes, and a cast of the inverse cast is its
/// operand. `None` when `operand` is in neither domain of the pair.
fn ui8_cast(
    ctx: &Context,
    cast: BuiltinCast,
    operand: ParamKey,
) -> Result<Option<ParamKey>, ParamError> {
    let ui8 = named_types::ui8(ctx);
    let storage = SimdType::scalar(ctx, Dtype::UInt8);
    let (from, to) = match cast {
        BuiltinCast::ToBuiltin => (storage, ui8),
        BuiltinCast::FromBuiltin => (ui8, storage),
    };
    if operand.ty(ctx) != from {
        return Ok(None);
    }
    if let Some(value) = operand.value(ctx) {
        return typed_constant(ctx, value.clone(), to).map(Some);
    }
    Ok(Some(
        (cast.inverse().operand(ctx, operand))
            .filter(|inner| inner.ty(ctx) == to)
            .unwrap_or_else(|| cast.node(ctx, operand, to)),
    ))
}
