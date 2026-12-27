//! The driver's use of the emitter ([`crate::emit`]).
//!
//! A checked program is emitted into a module of the dialects, which the
//! passes up to the elaborator run on in place.

use crate::checked::CheckedProgram;
use crate::checked_unit::UnitProgram;
use crate::dialect::import::STD_PACKAGE;
use crate::dialect::kgen::module::{KgenModule, load_package, loaded_package};
use crate::dialect::lit::type_decl_info::TypeDeclInfo;
use crate::dialect::location::Locate;
use crate::dialect::pliron::context::{Context, Ptr};
use crate::dialect::pliron::operation::Operation;
use crate::dialect::pliron::printable::Printable;
use crate::dialect::pliron::result::Result as DialectResult;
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
    emit_program(ctx, checked, declarations, locate)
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
    let mut functions = Vec::new();
    let mut errors = Vec::new();
    let emitted = with_package(ctx, declarations, |ctx, types| {
        let input = EmitInput {
            checked: unit.program(),
            declarations,
            types,
            locate: &crate::locations::package_locate,
        };
        emit_unit(ctx, &input, lowering)
    })
    .map_err(|error| error.disp(ctx).to_string())?;
    for (name, body) in emitted {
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

/// Run `emit` over the types the package `declarations` import declares,
/// answered through that view of it, which notes each record reached that
/// does not decode; then answer through the view the context held before.
fn with_package<T>(
    ctx: &mut Context,
    declarations: &Declarations,
    emit: impl FnOnce(&mut Context, &TypeDeclInfo) -> T,
) -> DialectResult<T> {
    let Some(imported) = &declarations.imported else {
        return Ok(emit(ctx, &TypeDeclInfo::default()));
    };
    let outer = loaded_package(ctx, STD_PACKAGE);
    load_package(ctx, STD_PACKAGE, imported.clone())?;
    let types = TypeDeclInfo::new(KgenModule::of_package(ctx, STD_PACKAGE)?);
    let value = emit(ctx, &types);
    if let Some(outer) = outer {
        load_package(ctx, STD_PACKAGE, outer)?;
    }
    Ok(value)
}
