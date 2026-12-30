//! The parameter expressions that are attribute classes of their own, each
//! under upstream's name for it (`KGENAttrs.td`).
//!
//! A class holds its fields and the type of its value. It is built by its
//! folding `get`, and its handle is a [`ParamKey`].

use std::fmt;

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, attr_interface_impl, pliron_attr,
};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use super::error::ParamError;
use super::order::{Term, binder, number};
use super::{ParamKey, PayloadBinder};
use crate::display::PrinterContext;
use crate::kgen::attr_interfaces::{ParameterAttr, SubElementReplacer, replace_type};
use crate::kgen::types::ParamListType;
use crate::types::isa;

/// `#kgen.param.decl.ref`: a reference to a declared parameter.
///
/// The parameter is named by its declaration and its slot there, with its
/// source spelling, where upstream names it by the spelling alone.
#[pliron_attr(name = "kgen.param_decl_ref", format = "$binder ` : ` $ty")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamDeclRefAttr {
    pub binder: PayloadBinder,
    pub ty: TypeHandle,
}

impl ParamDeclRefAttr {
    /// The reference to the parameter `binder` of the type `ty`. One to a
    /// pack's list is spelled without the variadic star, so every reference
    /// to one binder prints alike whichever spelling built it.
    pub fn get(ctx: &Context, mut binder: PayloadBinder, ty: TypeHandle) -> ParamKey {
        if isa::<ParamListType>(ctx, ty)
            && let Some(name) = binder.name.strip_prefix('*')
        {
            binder.name = name.to_string();
        }
        ParamKey::new(ctx, Self { binder, ty })
    }
}

impl Verify for ParamDeclRefAttr {
    fn verify(&self, _: &Context) -> Result<()> {
        let PayloadBinder { owner, slot, name } = &self.binder;
        if owner.is_empty() {
            return input_err_noloc!("a reference to the parameter `{name}` names no declaration");
        }
        if name.is_empty() {
            return input_err_noloc!("a reference to parameter {slot} of `{owner}` names none");
        }
        Ok(())
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamDeclRefAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamDeclRefAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        let binder = self.binder.clone();
        ParamKey::new(ctx, Self { binder, ty })
    }

    fn is_closed(&self, _: &Context) -> bool {
        false
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        replace_type(ctx, key, walk)
    }

    fn rank(&self, _: &Context) -> u8 {
        1
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![binder(&self.binder)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        _: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        f.write_str(&self.binder.name)
    }
}

/// `#kgen.param.index.ref`: a reference to parameter `index` of the signature
/// `depth` out from the nearest one around it.
#[pliron_attr(
    name = "kgen.param_index_ref",
    format = "`<` $depth `, ` $index `> : ` $ty",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamIndexRefAttr {
    pub depth: u32,
    pub index: u32,
    pub ty: TypeHandle,
}

impl ParamIndexRefAttr {
    /// The reference to parameter `index` of the signature `depth` out.
    pub fn get(ctx: &Context, depth: u32, index: u32, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { depth, index, ty })
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamIndexRefAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamIndexRefAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        Self::get(ctx, self.depth, self.index, ty)
    }

    fn is_closed(&self, _: &Context) -> bool {
        false
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        replace_type(ctx, key, walk)
    }

    fn rank(&self, _: &Context) -> u8 {
        2
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![number(self.depth), number(self.index)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        _: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        write!(f, "${}.{}", self.depth, self.index)
    }
}

/// `#kgen.unknown`: a parameter inference has not solved.
#[pliron_attr(name = "kgen.unknown", format = "`: ` $ty", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct UnknownAttr {
    pub ty: TypeHandle,
}

impl UnknownAttr {
    /// The unknown value of the type `ty`, which a later argument decides.
    pub fn get(ctx: &Context, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { ty })
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for UnknownAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for UnknownAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        Self::get(ctx, ty)
    }

    fn is_closed(&self, _: &Context) -> bool {
        false
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        replace_type(ctx, key, walk)
    }

    fn rank(&self, _: &Context) -> u8 {
        22
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        Vec::new()
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        _: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        f.write_str("?")
    }
}
