//! The operators and applications that read the compilation.
//!
//! A target's fields and features fold as `simplifyTargetGetField` and
//! `simplifyHasFeature` do in upstream's `ParamOperatorAttr::get`. `get_env`
//! reads the compile-time defines. The target itself and a type's layout
//! under one are applications the elaborator answers.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_types::ct::{CtValue, KgenTarget};
use mojito_types::param_expr::fold::compile_time_define;
use mojito_types::param_expr::{CURRENT_TARGET_FUNCTION, LayoutQuery, ParamError, ParamOp};
use mojito_types::types::Ty;

use super::ParamKey;
use super::domain::{closed_type, lane_type, spelled, spelled_type, value_type};
use super::operator::node;
use super::scalar::unsupported;
use super::struct_value::apply;
use super::value::{PayloadValue, constant_of, typed_constant};
use crate::kgen::types::{StringType, TargetType};
use crate::mojito::IndexType;
use crate::types::isa;

/// `op`, `target_get_field` or `target_has_feature` over a target and a
/// `!kgen.string` name: the field's value or the feature's presence once
/// both are constant, and otherwise the node.
///
/// A field is a `!kgen.string` or an `index` by its name, which must be
/// constant.
pub fn target_read(
    ctx: &Context,
    op: ParamOp,
    target: ParamKey,
    name: ParamKey,
) -> Result<ParamKey, ParamError> {
    let field = name.get(ctx).node.as_constant();
    if let (Some(target), Some(name)) = (target.get(ctx).node.as_constant(), field) {
        return constant_of(ctx, fold_target_read(op, target, name)?);
    }
    let ty: TypeHandle = match (op, field) {
        (ParamOp::TargetHasFeature, _) => closed_type(ctx, &Ty::bool()),
        (_, Some(PayloadValue::KgenString(name))) if KgenTarget::is_index_field(name) => {
            IndexType::get(ctx).into()
        }
        (_, Some(PayloadValue::KgenString(_))) => StringType::get(ctx).into(),
        _ => {
            return Err(ParamError::TypeMismatch {
                operation: op.name().to_string(),
                expected: "a constant '!kgen.string' field name".to_string(),
                found: spelled(ctx, name.get(ctx).ty),
            });
        }
    };
    Ok(node(ctx, ty, op, vec![target, name]))
}

/// `get_env` at the type `result` names over a `!kgen.string` name: the
/// define's presence or value once the name is constant, and otherwise the
/// node, of that type.
pub fn get_env(ctx: &Context, result: ParamKey, name: ParamKey) -> Result<ParamKey, ParamError> {
    let op = ParamOp::GetEnv;
    let payload = name.get(ctx);
    if !isa::<StringType>(ctx, payload.ty) {
        return Err(ParamError::TypeMismatch {
            operation: op.name().to_string(),
            expected: "a '!kgen.string' define name".to_string(),
            found: spelled(ctx, payload.ty),
        });
    }
    let ty = lane_type(ctx, op, result)?;
    let closed = result.get(ctx).node.as_constant().is_some();
    match payload.node.as_constant() {
        Some(PayloadValue::KgenString(name)) if closed => {
            typed_constant(ctx, fold_get_env(ctx, ty, name)?, ty)
        }
        _ => Ok(node(ctx, value_type(ctx, ty), op, vec![result, name])),
    }
}

/// The compilation's target, KGEN's `current_target`: the application of
/// [`CURRENT_TARGET_FUNCTION`] to nothing.
pub fn current_target(ctx: &Context) -> ParamKey {
    let ty = TargetType::get(ctx).into();
    apply(ctx, CURRENT_TARGET_FUNCTION, Vec::new(), ty)
}

/// The size or the alignment of the type `ty` under `target`, KGEN's
/// `get_sizeof` and `get_alignof`: the application of `query`'s function, an
/// `index`.
pub fn layout_query(ctx: &Context, query: LayoutQuery, ty: ParamKey, target: ParamKey) -> ParamKey {
    let index = IndexType::get(ctx).into();
    apply(ctx, query.function(), vec![ty, target], index)
}

fn fold_target_read(
    op: ParamOp,
    target: &PayloadValue,
    name: &PayloadValue,
) -> Result<PayloadValue, ParamError> {
    let (PayloadValue::KgenTarget(target), PayloadValue::KgenString(name)) = (target, name) else {
        return Err(unsupported(&format!(
            "'{}' expects a '!kgen.target' and a '!kgen.string' name",
            op.name()
        )));
    };
    let target = target.target();
    if op == ParamOp::TargetHasFeature {
        return Ok(PayloadValue::Bool(target.has_feature(name)));
    }
    match target.field(name) {
        Some(CtValue::KgenString(text)) => Ok(PayloadValue::KgenString(text)),
        Some(CtValue::Index(value)) => Ok(PayloadValue::Index(value)),
        _ => Err(unsupported(&format!(
            "'target_get_field' reads no field '{name}'"
        ))),
    }
}

/// Whether the define `name` exists, a `Bool`, or its value as a
/// `!kgen.string` or an `index`, by the type `ty`. The value of an undefined
/// name is an error, as at the pin.
fn fold_get_env(ctx: &Context, ty: TypeHandle, name: &str) -> Result<PayloadValue, ParamError> {
    let value = compile_time_define(name);
    if ty == closed_type(ctx, &Ty::bool()) {
        return Ok(PayloadValue::Bool(value.is_some()));
    }
    let value = value.ok_or_else(|| {
        ParamError::Constraint(format!(
            "define '{name}' does not exist, please provide it via -D"
        ))
    })?;
    if isa::<StringType>(ctx, ty) {
        Ok(PayloadValue::KgenString(value))
    } else if isa::<IndexType>(ctx, ty) {
        value
            .parse()
            .map(PayloadValue::Index)
            .map_err(|_| ParamError::Constraint(format!("define '{name}' is not an integer")))
    } else {
        Err(ParamError::TypeMismatch {
            operation: ParamOp::GetEnv.name().to_string(),
            expected: "an 'i1', '!kgen.string', or 'index' result".to_string(),
            found: spelled_type(ctx, ty),
        })
    }
}
