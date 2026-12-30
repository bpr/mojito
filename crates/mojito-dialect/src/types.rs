//! Types as Pliron types, each named after its upstream type.
//!
//! The types are in their dialects' modules (`kgen::types`, `lit::types`,
//! `pop::types`, and [`crate::mojito`] for those upstream does not have). A
//! type's parameter slots are `kgen.param_expr` keys ([`ParamKey`]), whose
//! identity keeps spellings, so Pliron's uniquing is exact identity.
//!
//! A reader asks a handle what it is with [`dyn_cast`] and [`isa`], as upstream
//! reads an `mlir::Type`, and matches on a parameter or an origin by its key's
//! `get`.

use std::cell::Ref;

use crate::mojito::IndexType;
use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::r#type::{Type, TypeHandle};

use mojito_ast::ast::Dtype;
use mojito_types::types::ApplicationArgument;

use crate::kgen::param::ParamKey;
use crate::kgen::types as kgen;
use crate::lit::origin::OriginKey;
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
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadTyArg {
    Ty(TypeHandle),
    Val(ParamKey),
    /// A `lit` origin attribute, with the kind of its type.
    #[format("`<` $origin `, ` $kind `>`")]
    Origin {
        origin: OriginKey,
        kind: PayloadOriginKind,
    },
}

impl ApplicationArgument for PayloadTyArg {
    fn is_origin_argument(&self) -> bool {
        matches!(self, Self::Origin { .. })
    }
}

/// The type of an origin argument: `!lit.origin` or `!lit.origin.set`. An
/// `!lit.origin`'s mutability is not kept here (R3068).
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadOriginKind {
    Origin,
    Set,
}

/// A [`Dtype`], spelled by its `DType.<name>`.
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy)]
pub struct PayloadDtype(pub Dtype);

spelled_leaf!(PayloadDtype, Dtype, "dtype", Dtype::name, Dtype::from_name);

/// An address-space slot ([`AddressSpaceSlot`]): upstream's `index`
/// parameter, a closed space or an `AddressSpace`-valued expression.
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
