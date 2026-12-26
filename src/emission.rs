//! The driver's use of the emitter ([`crate::emit`]).
//!
//! A checked program is emitted into a module of the dialects, which the
//! passes up to the elaborator run on in place.

use crate::checked::CheckedProgram;
use crate::checked_unit::UnitProgram;
use crate::dialect::location::Locate;
use crate::dialect::pliron::context::{Context, Ptr};
use crate::dialect::pliron::operation::Operation;
use crate::dialect::pliron::printable::Printable;
use crate::dialect::types::ExportContext;
use crate::emit::{EmitInput, EmittedProgram, emit_program, emit_unit};
use crate::timing;
use mojito_checked::declarations::Declarations;

/// Emit `checked`, declared by `declarations`, into `ctx`, registering the
/// dialects there: its module, each site of it placed by `locate`.
///
/// # Errors
///
/// Every body that was not emitted, and a declaration that does not import,
/// each in words.
pub fn emit_declared_program(
    ctx: &mut Context,
    checked: &CheckedProgram,
    declarations: &Declarations,
    locate: Locate<'_>,
) -> Result<EmittedProgram, Vec<String>> {
    crate::dialect::register(ctx).map_err(|error| vec![error.disp(ctx).to_string()])?;
    let _emit = timing::span("emit");
    emit_program(
        ctx,
        &EmitInput {
            checked,
            declarations,
            locate,
            exports: &ExportContext::default(),
        },
    )
}

/// Emit a package's checked `unit` alone into `ctx`, whose dialects are
/// registered: the detached generator of each function it places.
///
/// Its importer does so when it first reaches one of the unit's functions
/// ([`crate::dialect::package::UnitEmission`]). The unit is read against the
/// package's own `declarations`, its sites placed against the files on disk
/// ([`crate::locations::package_locate`]).
///
/// # Errors
///
/// Every body of the unit that was not emitted, in words.
pub fn emit_package_unit(
    ctx: &mut Context,
    unit: &UnitProgram,
    declarations: &Declarations,
) -> Result<Vec<(String, Ptr<Operation>)>, String> {
    let lowering = unit
        .unit()
        .ok_or_else(|| "the unit's nodes are not of its kind".to_string())?;
    let exports = ExportContext::default();
    let input = EmitInput {
        checked: unit.program(),
        declarations,
        locate: &crate::locations::package_locate,
        exports: &exports,
    };
    let mut functions = Vec::new();
    let mut errors = Vec::new();
    for (name, body) in emit_unit(ctx, &input, lowering) {
        match body {
            Ok(op) => functions.push((name, op)),
            Err(error) => errors.push(error.to_string()),
        }
    }
    if errors.is_empty() {
        Ok(functions)
    } else {
        for (_, op) in functions {
            Operation::erase(op, ctx);
        }
        Err(errors.join("; "))
    }
}
