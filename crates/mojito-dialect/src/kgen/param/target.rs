//! The operators and applications that read the compilation.
//!
//! A target's fields and features fold as `simplifyTargetGetField` and
//! `simplifyHasFeature` do in upstream's `ParamOperatorAttr::get`. `get_env`
//! reads the compile-time defines. The target itself and a type's layout
//! under one are applications the elaborator answers.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_native_core::kgen_target::TargetField;

use super::ParamKey;
use super::domain::{lane_type, spelled, spelled_type, value_type};
use super::error::ParamError;
use super::operator::node;
use super::param_op::ParamOp;
use super::scalar::unsupported;
use super::struct_value::apply;
use super::value::{PayloadValue, constant_of, typed_constant};
use crate::kgen::types::{StringType, TargetType};
use crate::mojito::IndexType;
use crate::named_types;
use crate::types::isa;

pub use mojito_native_core::kgen_target::KgenTarget;

/// The callable symbol of KGEN's `get_sizeof` ([`layout_query`]).
pub const GET_SIZEOF_FUNCTION: &str = "kgen.get_sizeof";

/// The callable symbol of KGEN's `get_alignof` ([`layout_query`]).
pub const GET_ALIGNOF_FUNCTION: &str = "kgen.get_alignof";

/// The layout KGEN's `get_sizeof` or `get_alignof` reads of a type
/// ([`layout_query`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutQuery {
    Size,
    Align,
}

impl LayoutQuery {
    /// The query a layout application's callable symbol names.
    pub fn of_function(function: &str) -> Option<Self> {
        match function {
            GET_SIZEOF_FUNCTION => Some(Self::Size),
            GET_ALIGNOF_FUNCTION => Some(Self::Align),
            _ => None,
        }
    }

    /// The callable symbol of the query's application.
    pub const fn function(self) -> &'static str {
        match self {
            Self::Size => GET_SIZEOF_FUNCTION,
            Self::Align => GET_ALIGNOF_FUNCTION,
        }
    }
}

/// The callable symbol of the compilation target the elaborator answers
/// ([`current_target`]).
pub const CURRENT_TARGET_FUNCTION: &str = "kgen.current_target";

/// The compile-time defines of one compilation (`mojo -D name=value`), by
/// name. A `-D name` that gives no value defines `name` as the empty
/// string, as at the pin.
pub type CompileTimeDefines = Arc<BTreeMap<String, String>>;

/// Run `run` with `defines` as the compilation's compile-time defines.
///
/// Every `get_env` fold reads the table ([`compile_time_define`]), and the
/// enclosing table is restored afterwards. The table is per thread: a phase
/// that moves its work to another thread reinstalls
/// [`compile_time_defines`] there.
pub fn with_compile_time_defines<R>(defines: &CompileTimeDefines, run: impl FnOnce() -> R) -> R {
    struct Restore(Option<CompileTimeDefines>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(enclosing) = self.0.take() {
                DEFINES.with(|table| table.replace(enclosing));
            }
        }
    }
    let _restore = Restore(Some(
        DEFINES.with(|table| table.replace(Arc::clone(defines))),
    ));
    run()
}

/// The compile-time defines installed on this thread.
pub fn compile_time_defines() -> CompileTimeDefines {
    DEFINES.with(|table| Arc::clone(&table.borrow()))
}

/// The value of the compile-time define `name` (`mojo -D name=value`),
/// if it is defined.
pub fn compile_time_define(name: &str) -> Option<String> {
    DEFINES.with(|table| table.borrow().get(name).cloned())
}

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
        (ParamOp::TargetHasFeature, _) => named_types::bool(ctx),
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
        Some(TargetField::Text(text)) => Ok(PayloadValue::KgenString(text)),
        Some(TargetField::Index(value)) => Ok(PayloadValue::Index(value)),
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
    if ty == named_types::bool(ctx) {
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

thread_local! {
    static DEFINES: RefCell<CompileTimeDefines> = RefCell::default();
}
