//! The origins upstream has no attribute class for. Each is built by its
//! constructor in [`lit::origin`](crate::lit::origin), as the classes that are
//! upstream's are.

use std::fmt;

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, attr_interface_impl, pliron_attr,
};
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use crate::display::{PrinterContext, print_origin};
use crate::kgen::attr_interfaces::{ParameterAttr, SubElementReplacer};
use crate::kgen::param::error::ParamError;
use crate::kgen::param::order::{ORIGIN_RANK, Term, origin_term};
use crate::kgen::param::{ParamKey, PayloadBinder};
use crate::lit::origin::replace_origin_parts;
use crate::lit::origin_attrs::{origin_attribute, verify_origin_type, verify_step};

/// A local value's storage, by its binding owner `owner`, where upstream refers
/// to the origin parameter the variable's declaration declares.
#[pliron_attr(name = "mojito.local_origin", format = "`<` $owner `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct LocalOriginAttr {
    pub owner: u32,
    pub ty: TypeHandle,
}

impl Verify for LocalOriginAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_origin_type(ctx, "mojito.local_origin", self.ty)
    }
}

origin_attribute!(LocalOriginAttr);

/// The receiver of an abstract signature, where upstream names the origin
/// parameter of its `self`.
#[pliron_attr(name = "mojito.self_origin", format = "` : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct SelfOriginAttr {
    pub ty: TypeHandle,
}

impl Verify for SelfOriginAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_origin_type(ctx, "mojito.self_origin", self.ty)
    }
}

origin_attribute!(SelfOriginAttr);

/// `origin_of(o)` over the origin parameter `binder`, which an abstract
/// associated application compares apart from `o` itself.
#[pliron_attr(name = "mojito.origin_of", format = "$binder ` : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct OriginOfAttr {
    pub binder: PayloadBinder,
    pub ty: TypeHandle,
}

impl Verify for OriginOfAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_origin_type(ctx, "mojito.origin_of", self.ty)
    }
}

origin_attribute!(OriginOfAttr);

/// An element of `base` at an index the origin does not say.
#[pliron_attr(name = "mojito.any_index_origin", format = "`<` $base `> : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct AnyIndexOriginAttr {
    pub base: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for AnyIndexOriginAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_step(ctx, "mojito.any_index_origin", self.base, self.ty)
    }
}

origin_attribute!(AnyIndexOriginAttr, |held| vec![held.base]);
