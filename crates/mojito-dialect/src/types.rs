//! Types as Pliron types, each named after its upstream type.
//!
//! The types are in their dialects' modules (`kgen::types`, `lit::types`,
//! `pop::types`, and [`crate::mojito`] for those upstream does not have). A
//! type's parameter slots are expression keys ([`ParamKey`]), whose
//! identity keeps spellings, so Pliron's uniquing is exact identity.
//!
//! A reader asks a handle what it is with [`dyn_cast`] and [`isa`], as upstream
//! reads an `mlir::Type`, and matches on a parameter or an origin by its key's
//! `get`.

use std::cell::Ref;
use std::fmt;

use crate::mojito::IndexType;
use pliron::combine::{Parser, between, token};
use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::identifier::Identifier;
use pliron::input_err;
use pliron::irfmt::parsers::spaced;
use pliron::parsable::{IntoParseResult, Parsable, ParseResult, StateStream, StreamLocation};
use pliron::printable::{self, Printable};
use pliron::r#type::{Type, TypeHandle};

use mojito_ast::ast::Dtype;

use crate::kgen::param::ParamKey;
use crate::kgen::types as kgen;
use crate::lit::origin::{OriginKey, TypedOrigin};
use crate::spelled::spelled_leaf;
use crate::{lit::types as lit, mojito, pop::types as pop};

/// `handle` as a `T`, when it is one: upstream's `dyn_cast<T>`.
///
/// The type is borrowed from the context, not copied.
pub fn dyn_cast<T: Type>(ctx: &Context, handle: TypeHandle) -> Option<Ref<'_, T>> {
    Ref::filter_map(handle.deref(ctx), <dyn Type>::downcast_ref::<T>).ok()
}

/// Whether `handle` is a `T`: upstream's `isa<T>`.
pub fn isa<T: Type>(ctx: &Context, handle: TypeHandle) -> bool {
    handle.deref(ctx).is::<T>()
}

/// One argument of a struct type or an associated-type application.
///
/// An origin's text spells its type as [`TypedOrigin`]'s does.
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadTyArg {
    Ty(TypeHandle),
    Val(ParamKey),
    /// A `lit` origin attribute, with the type of the parameter it is for:
    /// `!lit.origin<m>`, whose `m` is the one the arguments beside it give the
    /// parameter's, or `!lit.origin.set`.
    Origin {
        origin: OriginKey,
        ty: TypeHandle,
    },
}

impl Printable for PayloadTyArg {
    fn fmt(&self, ctx: &Context, _: &printable::State, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ty(ty) => write!(f, "Ty({})", ty.disp(ctx)),
            Self::Val(value) => write!(f, "Val({})", value.disp(ctx)),
            Self::Origin { origin, ty } => {
                let (origin, ty) = (*origin, *ty);
                write!(f, "Origin<{}>", TypedOrigin { origin, ty }.disp(ctx))
            }
        }
    }
}

impl Parsable for PayloadTyArg {
    type Arg = ();
    type Parsed = Self;

    fn parse<'a>(state_stream: &mut StateStream<'a>, (): ()) -> ParseResult<'a, Self> {
        let loc = state_stream.loc();
        let (form, _) = Identifier::parse(state_stream, ())?;
        match form.as_ref() {
            "Ty" => between(token('('), token(')'), spaced(TypeHandle::parser(())))
                .map(Self::Ty)
                .parse_stream(state_stream)
                .into_result(),
            "Val" => between(token('('), token(')'), spaced(ParamKey::parser(())))
                .map(Self::Val)
                .parse_stream(state_stream)
                .into_result(),
            "Origin" => between(token('<'), token('>'), spaced(TypedOrigin::parser(())))
                .map(|TypedOrigin { origin, ty }| Self::Origin { origin, ty })
                .parse_stream(state_stream)
                .into_result(),
            form => input_err!(loc, "`{form}` is no kind of argument").into_parse_result(),
        }
    }
}

/// A [`Dtype`], spelled by its `DType.<name>`.
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy)]
pub struct PayloadDtype(pub Dtype);

spelled_leaf!(PayloadDtype, Dtype, "dtype", Dtype::name, Dtype::from_name);

/// An address-space slot: upstream's `index` parameter, a closed space or an `AddressSpace`-valued expression.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadAddressSpace {
    Known(u32),
    Expr(ParamKey),
}

impl PayloadAddressSpace {
    /// The number of a closed address space.
    pub const fn known(&self) -> Option<u32> {
        match self {
            Self::Known(space) => Some(*space),
            Self::Expr(_) => None,
        }
    }
}

/// Whether `handle` is a type of the vocabulary that carries no data.
pub(crate) fn is_dataless(ctx: &Context, handle: TypeHandle) -> bool {
    let ty = handle.deref(ctx);
    ty.is::<kgen::NoneType>()
        || ty.is::<kgen::NeverType>()
        || ty.is::<kgen::StringType>()
        || ty.is::<kgen::DTypeType>()
        || ty.is::<kgen::DeferredType>()
        || ty.is::<kgen::TargetType>()
        || ty.is::<kgen::TypeType>()
        || ty.is::<pop::IntLiteralType>()
        || ty.is::<pop::FloatLiteralType>()
        || ty.is::<lit::OriginSetType>()
        || ty.is::<IndexType>()
        || ty.is::<mojito::InferType>()
}

#[cfg(test)]
pub(crate) mod tests;
