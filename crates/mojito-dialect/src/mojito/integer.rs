//! The integer attribute of an MLIR `index`.

use std::fmt;

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::context::Context;
use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr};
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;

use super::IndexType;
use crate::display::PrinterContext;
use crate::kgen::attr_interfaces::{ParameterAttr, SubElementReplacer};
use crate::kgen::param::ParamKey;
use crate::kgen::param::error::ParamError;
use crate::kgen::param::lane::CtLane;
use crate::kgen::param::order::{Term, integer};
use crate::kgen::param::simd::SIMDAttr;
use crate::registration::register_attr_interfaces;

/// `mojito.integer<3: index>`: MLIR's builtin `IntegerAttr` at `index`, a type
/// Pliron's holds none of.
#[pliron_attr(
    name = "mojito.integer",
    format = "`<` $value `: index>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct IntegerAttr {
    pub value: i64,
}

impl IntegerAttr {
    /// The `index` `value`, upstream's `Builder::getIndexAttr`.
    pub fn get(ctx: &Context, value: i64) -> ParamKey {
        ParamKey::new(ctx, Self { value })
    }
}

impl TypedAttrInterface for IntegerAttr {
    fn get_type(&self, ctx: &Context) -> TypeHandle {
        IndexType::get(ctx).into()
    }
}

impl ParameterAttr for IntegerAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, *self)
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        SIMDAttr::get(ctx, ty, Dtype::Int, &[CtLane::Int(self.value.into())])
    }

    fn is_constant(&self, _: &Context) -> bool {
        true
    }

    fn is_closed(&self, _: &Context) -> bool {
        true
    }

    fn replace_sub_elements(
        &self,
        _: &Context,
        key: ParamKey,
        _: &mut dyn SubElementReplacer,
    ) -> Result<ParamKey, ParamError> {
        Ok(key)
    }

    fn rank(&self, _: &Context) -> u8 {
        0
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![integer(self.value.into(), 2)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        _: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        write!(f, "{}", self.value)
    }
}

register_attr_interfaces! {
    TypedAttrInterface => [IntegerAttr],
    ParameterAttr => [IntegerAttr],
}
