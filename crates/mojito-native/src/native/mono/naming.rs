//! The names an elaborated instance and a member table take, spelled from
//! type handles ([`mojito_dialect::mangling`]) as upstream's elaborator
//! mangles its parameter attributes.
//!
//! The specializer holds the types it closes as `Ty`s, so each is imported
//! here to be named. One with no handle is an error, never a spelling of its
//! own.

use std::fmt::Display;

use mojito_dialect::mangling;
use mojito_dialect::pliron::context::Context;
use mojito_dialect::pliron::printable::Printable;
use mojito_dialect::types::{import_ty_args, import_type};
use mojito_symbol::symbol::InstanceArg;
use mojito_types::types::{Ty, TyArg};

use super::{MonoError, MonoErrorKind};

/// The symbol of the instance of `template` that `arguments` apply.
pub(super) fn instance_name(
    ctx: &Context,
    template: &str,
    arguments: &[InstanceArg],
) -> Result<String, MonoError> {
    let arguments: Vec<TyArg> = arguments
        .iter()
        .map(|argument| match argument {
            InstanceArg::Ty(ty) => TyArg::Ty(ty.clone()),
            InstanceArg::Value(value) => TyArg::expr(value.clone()),
        })
        .collect();
    let arguments =
        import_ty_args(ctx, &arguments).map_err(|error| unnamed(ctx, template, &error))?;
    Ok(mangling::instance_symbol(ctx, template, &arguments))
}

/// The struct declaration whose member table a value of type `ty` is read
/// through ([`mangling::member_table_name`]).
pub(super) fn table_name(ctx: &Context, ty: &Ty) -> Result<Option<String>, MonoError> {
    let handle = import_type(ctx, ty).map_err(|error| unnamed(ctx, ty, &error))?;
    Ok(mangling::member_table_name(ctx, handle))
}

fn unnamed(
    ctx: &Context,
    named: impl Display,
    error: &mojito_dialect::pliron::result::Error,
) -> MonoError {
    MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: format!("naming `{named}`: {}", error.disp(ctx)),
    }
}
