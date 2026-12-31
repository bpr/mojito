//! The constants `kgen` has an attribute class for, each under upstream's name
//! for it (`KGENAttrs.td`): `None`, a dtype, a target, and an attribute with no
//! type of its own.

use std::fmt;

use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, format, pliron_attr,
};
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_native_core::kgen_target::KgenTarget;

use super::ParamKey;
use super::domain::is_struct;
use super::leaf::{LeafConstant, leaf_constants};
use super::order::{Term, form, number, text};
use super::value::{PayloadValue, PayloadValueField, constant};
use crate::kgen::types::{DTypeType, DeferredType, NoneType, TargetType};
use crate::library_names::NONE_VALUE_FIELD;
use crate::types::PayloadDtype;

/// `kgen.none`: the value of the `None` expression, of type `!kgen.none`.
#[pliron_attr(name = "kgen.none", format, verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct NoneAttr;

impl LeafConstant for NoneAttr {
    fn constant_type(&self, ctx: &Context) -> TypeHandle {
        NoneType::get(ctx).into()
    }

    /// The library's `NoneType` is a struct of the value.
    fn at_type(&self, ctx: &Context, key: ParamKey, ty: TypeHandle) -> ParamKey {
        if !is_struct(ctx, ty, LangItem::NoneType) {
            return key;
        }
        let field = PayloadValueField {
            name: NONE_VALUE_FIELD.to_string(),
            value: key,
        };
        let name = LangItem::NoneType.linked().to_string();
        let fields = vec![field];
        constant(ctx, ty, PayloadValue::Struct { name, fields })
    }

    fn term(&self, _: &Context) -> Term {
        form(4, [])
    }

    fn spell(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("None")
    }
}

/// `kgen.dtype_constant<int>`: a dtype, of type `!kgen.dtype`.
#[pliron_attr(
    name = "kgen.dtype_constant",
    format = "`<` $dtype `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct DTypeConstantAttr {
    pub dtype: PayloadDtype,
}

impl DTypeConstantAttr {
    pub fn get(ctx: &Context, dtype: Dtype) -> ParamKey {
        let dtype = PayloadDtype(dtype);
        ParamKey::new(ctx, Self { dtype })
    }
}

impl LeafConstant for DTypeConstantAttr {
    fn constant_type(&self, ctx: &Context) -> TypeHandle {
        DTypeType::get(ctx).into()
    }

    fn term(&self, _: &Context) -> Term {
        form(10, [number(self.dtype.0.code())])
    }

    fn spell(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mnemonic = self.dtype.0.kgen_mnemonic();
        write!(f, "#kgen.dtype.constant<{mnemonic}> : !kgen.dtype")
    }
}

/// `kgen.target<triple = "…", …>`: a compilation target, of type
/// `!kgen.target`.
#[pliron_attr(name = "kgen.target", format = "$target", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct TargetParamAttr {
    pub target: TargetInfo,
}

impl TargetParamAttr {
    pub fn get(ctx: &Context, target: &KgenTarget) -> ParamKey {
        let target = TargetInfo::import(target);
        ParamKey::new(ctx, Self { target })
    }
}

impl LeafConstant for TargetParamAttr {
    fn constant_type(&self, ctx: &Context) -> TypeHandle {
        TargetType::get(ctx).into()
    }

    fn term(&self, _: &Context) -> Term {
        let target = &self.target;
        form(
            22,
            [
                text(&target.triple),
                text(&target.stdlib_plugin),
                text(&target.arch),
                text(&target.features),
                text(&target.data_layout),
                number(target.index_bit_width),
                number(target.simd_bit_width),
            ],
        )
    }

    fn spell(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.target.target())
    }
}

/// `kgen.deferred<"#pop.fmf<fast>">`: an attribute with no type of its own, of
/// type `!kgen.deferred`.
///
/// Upstream's holds the attribute, and this one its text, as MLIR's
/// `OpaqueAttr` holds one of a dialect it does not know.
#[pliron_attr(name = "kgen.deferred", format = "`<` $attr `>`", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct DeferredAttr {
    pub attr: String,
}

impl DeferredAttr {
    pub fn get(ctx: &Context, attr: impl Into<String>) -> ParamKey {
        let attr = attr.into();
        ParamKey::new(ctx, Self { attr })
    }
}

impl LeafConstant for DeferredAttr {
    fn constant_type(&self, ctx: &Context) -> TypeHandle {
        DeferredType::get(ctx).into()
    }

    fn term(&self, _: &Context) -> Term {
        form(21, [text(&self.attr)])
    }

    fn spell(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.attr)
    }
}

leaf_constants! {
    NoneAttr,
    DTypeConstantAttr,
    TargetParamAttr,
    DeferredAttr,
}

/// A compilation target's fields ([`KgenTarget`]), upstream's
/// `TargetInfoAttr`.
#[format(
    "`<triple = ` $triple `, stdlib_plugin = ` $stdlib_plugin `, arch = ` $arch `, features = ` $features `, data_layout = ` $data_layout `, index_bit_width = ` $index_bit_width `, simd_bit_width = ` $simd_bit_width `>`"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct TargetInfo {
    pub triple: String,
    pub stdlib_plugin: String,
    pub arch: String,
    pub features: String,
    pub data_layout: String,
    pub index_bit_width: i64,
    pub simd_bit_width: i64,
}

impl TargetInfo {
    pub fn import(target: &KgenTarget) -> Self {
        Self {
            triple: target.triple.clone(),
            stdlib_plugin: target.stdlib_plugin.clone(),
            arch: target.arch.clone(),
            features: target.features.clone(),
            data_layout: target.data_layout.clone(),
            index_bit_width: target.index_bit_width,
            simd_bit_width: target.simd_bit_width,
        }
    }

    pub fn target(&self) -> KgenTarget {
        KgenTarget {
            triple: self.triple.clone(),
            stdlib_plugin: self.stdlib_plugin.clone(),
            arch: self.arch.clone(),
            features: self.features.clone(),
            data_layout: self.data_layout.clone(),
            index_bit_width: self.index_bit_width,
            simd_bit_width: self.simd_bit_width,
        }
    }
}
