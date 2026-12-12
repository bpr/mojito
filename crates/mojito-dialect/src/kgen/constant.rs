//! A compile-time test's MIR constant as a typed `kgen.param_expr`.
//!
//! An `hlcf.comptime_if` condition is upstream's `!kgen.scalar<bool>`
//! typed attribute. A closed [`Const::Bool`] crosses as upstream's
//! `#kgen.simd<b> : !kgen.scalar<bool>`, a constant node of that type; a
//! symbolic [`Const::Param`] crosses as its expression, typed by its
//! meta-type (`Bool`, a gap the note lists). Every other kind waits for
//! the constants' own ops (R3053).

use pliron::context::Context;
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use mojito_ast::ast::Dtype;
use mojito_mir::mir::Const;
use mojito_types::param_expr::ParamContext;

use super::param::value::PayloadValue;
use super::param::{ParamAttr, ParamPayload, PayloadNode, export_param, import_param};
use super::types::{SimdDtypeSlot, SimdType, SimdWidthSlot};
use crate::hlcf::ops::is_bool_scalar;
use crate::types::PayloadDtype;

/// The attribute standing for `value`. A `Const::Param` that is itself a
/// `!kgen.scalar<bool>` constant is refused, as export would read it back
/// as a `Const::Bool`.
pub fn import_const(ctx: &Context, value: &Const) -> Result<ParamAttr> {
    match value {
        Const::Bool(value) => Ok(ParamAttr(Uniqued::new(
            ctx,
            ParamPayload {
                ty: bool_scalar(ctx),
                node: PayloadNode::Constant(PayloadValue::Bool(*value)),
            },
        ))),
        Const::Param(expr) => {
            let attr = import_param(ctx, expr)?;
            if constant_bool(ctx, &attr).is_some() {
                return input_err_noloc!(
                    "a `!kgen.scalar<bool>` constant parameter `{expr}` is spelled `Const::Bool`"
                );
            }
            Ok(attr)
        }
        other => {
            let kind = format!("{other:?}");
            let kind = kind
                .split(['(', ' ', '{'])
                .next()
                .unwrap_or_default()
                .to_string();
            input_err_noloc!("the constant `{kind}` has no dialect attribute until R3053")
        }
    }
}

/// The constant `attr` stands for, the inverse of [`import_const`].
pub fn export_const(ctx: &Context, params: &ParamContext, attr: &ParamAttr) -> Result<Const> {
    match constant_bool(ctx, attr) {
        Some(value) => Ok(Const::Bool(value)),
        None => export_param(ctx, params, attr).map(Const::Param),
    }
}

/// The value of `attr` when it is a `!kgen.scalar<bool>` constant, as
/// upstream's `SIMDAttr::getAsBool` reads one.
pub fn constant_bool(ctx: &Context, attr: &ParamAttr) -> Option<bool> {
    let payload = attr.payload(ctx);
    match payload.node {
        PayloadNode::Constant(PayloadValue::Bool(value)) if is_bool_scalar(ctx, payload.ty) => {
            Some(value)
        }
        _ => None,
    }
}

/// `!kgen.scalar<bool>`.
pub fn bool_scalar(ctx: &Context) -> TypeHandle {
    SimdType::get(
        ctx,
        SimdWidthSlot::Known(1),
        SimdDtypeSlot::Known(PayloadDtype(Dtype::Bool)),
    )
    .into()
}
