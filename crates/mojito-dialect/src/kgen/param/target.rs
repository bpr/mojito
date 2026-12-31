//! The operators and applications that read the compilation.
//!
//! A target's fields and features fold as `simplifyTargetGetField` and
//! `simplifyHasFeature` do in upstream's `ParamOperatorAttr::get`. `get_env`
//! reads the compile-time defines. The target itself and a type's layout
//! under one are operators the elaborator answers.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_native_core::kgen_target::TargetField;

use super::ParamKey;
use super::domain::{spelled, spelled_type, value_type};
use super::error::ParamError;
use super::operator::node;
use super::param_op::ParamOp;
use super::scalar::unsupported;
use super::value::{PayloadValue, constant_of, typed_constant};
use crate::kgen::types::{StringType, TargetType};
use crate::mojito::IndexType;
use crate::named_types;
use crate::types::isa;

pub use mojito_native_core::kgen_target::KgenTarget;

/// The layout KGEN's `get_sizeof` or `get_alignof` reads of a type
/// ([`layout_query`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutQuery {
    Size,
    Align,
}

impl LayoutQuery {
    /// The query the operator `op` asks.
    pub const fn of_operator(op: ParamOp) -> Option<Self> {
        match op {
            ParamOp::GetSizeOf => Some(Self::Size),
            ParamOp::GetAlignOf => Some(Self::Align),
            _ => None,
        }
    }

    /// The operator that asks the query.
    pub const fn operator(self) -> ParamOp {
        match self {
            Self::Size => ParamOp::GetSizeOf,
            Self::Align => ParamOp::GetAlignOf,
        }
    }
}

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
    if target.is_constant(ctx) && name.is_constant(ctx) {
        return fold_target_read(ctx, op, target, name);
    }
    let ty: TypeHandle = match (op, name.value(ctx)) {
        (ParamOp::TargetHasFeature, _) => named_types::bool(ctx),
        (_, Some(PayloadValue::KgenString(name))) if KgenTarget::is_index_field(name) => {
            IndexType::get(ctx).into()
        }
        (_, Some(PayloadValue::KgenString(_))) => StringType::get(ctx).into(),
        _ => {
            return Err(ParamError::TypeMismatch {
                operation: op.name().to_string(),
                expected: "a constant '!kgen.string' field name".to_string(),
                found: spelled(ctx, name.ty(ctx)),
            });
        }
    };
    Ok(node(ctx, ty, op, vec![target, name]))
}

/// `get_env` at the type `ty` over a `!kgen.string` name: the define's
/// presence or value once the name is constant, and otherwise the node.
pub fn get_env(ctx: &Context, name: ParamKey, ty: TypeHandle) -> Result<ParamKey, ParamError> {
    let op = ParamOp::GetEnv;
    if !isa::<StringType>(ctx, name.ty(ctx)) {
        return Err(ParamError::TypeMismatch {
            operation: op.name().to_string(),
            expected: "a '!kgen.string' define name".to_string(),
            found: spelled(ctx, name.ty(ctx)),
        });
    }
    match name.value(ctx) {
        Some(PayloadValue::KgenString(name)) => {
            typed_constant(ctx, fold_get_env(ctx, ty, name)?, ty)
        }
        _ => Ok(node(ctx, value_type(ctx, ty), op, vec![name])),
    }
}

/// The compilation's target, KGEN's `current_target`.
pub fn current_target(ctx: &Context) -> ParamKey {
    let ty = TargetType::get(ctx).into();
    node(ctx, ty, ParamOp::CurrentTarget, Vec::new())
}

/// The size or the alignment of the type `ty` under `target`, KGEN's
/// `get_sizeof` and `get_alignof`, an `index`.
pub fn layout_query(ctx: &Context, query: LayoutQuery, ty: ParamKey, target: ParamKey) -> ParamKey {
    let index = IndexType::get(ctx).into();
    node(ctx, index, query.operator(), vec![ty, target])
}

fn fold_target_read(
    ctx: &Context,
    op: ParamOp,
    target: ParamKey,
    name: ParamKey,
) -> Result<ParamKey, ParamError> {
    let (Some(PayloadValue::KgenTarget(target)), Some(PayloadValue::KgenString(name))) =
        (target.value(ctx), name.value(ctx))
    else {
        return Err(unsupported(&format!(
            "'{}' expects a '!kgen.target' and a '!kgen.string' name",
            op.name()
        )));
    };
    let target = target.target();
    if op == ParamOp::TargetHasFeature {
        return Ok(ParamKey::boolean(ctx, target.has_feature(name)));
    }
    match target.field(name) {
        Some(TargetField::Text(text)) => constant_of(ctx, PayloadValue::KgenString(text)),
        Some(TargetField::Index(value)) => Ok(ParamKey::index(ctx, value)),
        _ => Err(unsupported(&format!(
            "'target_get_field' reads no field '{name}'"
        ))),
    }
}

/// Whether the define `name` exists, a `Bool`, or its value as a
/// `!kgen.string` or an `index`, by the type `ty`. The value of an undefined
/// name is an error, as at the pin.
fn fold_get_env(ctx: &Context, ty: TypeHandle, name: &str) -> Result<ParamKey, ParamError> {
    let value = compile_time_define(name);
    if ty == named_types::bool(ctx) {
        return Ok(ParamKey::boolean(ctx, value.is_some()));
    }
    let value = value.ok_or_else(|| {
        ParamError::Constraint(format!(
            "define '{name}' does not exist, please provide it via -D"
        ))
    })?;
    if isa::<StringType>(ctx, ty) {
        constant_of(ctx, PayloadValue::KgenString(value))
    } else if isa::<IndexType>(ctx, ty) {
        value
            .parse()
            .map(|value| ParamKey::index(ctx, value))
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
