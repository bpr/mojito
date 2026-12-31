//! The driver's use of the emitter ([`crate::emit`]).
//!
//! A checked program is emitted into a module of the dialects, which the
//! passes up to the elaborator run on in place.

use crate::checked::CheckedProgram;
use crate::checked_package::{Package, PackageUnit};
use crate::dialect::import::STD_PACKAGE;
use crate::dialect::kgen::module::{KgenModule, load_package, loaded_package};
use crate::dialect::lit::type_decl_info::TypeDeclInfo;
use crate::dialect::location::Locate;
use crate::dialect::package::{EmittedUnit, UnitFunctions};
use crate::dialect::pliron::context::Context;
use crate::dialect::pliron::operation::Operation;
use crate::dialect::pliron::printable::Printable;
use crate::dialect::pliron::result::Result as DialectResult;
use crate::emit::{EmitInput, EmittedProgram, ProgramEmitter, Signatures, emit_unit};
use crate::timing;
use mojito_dialect::declarations::Declarations;

/// Emit `checked`, whose signatures are `signatures`, into `ctx`, the context
/// it was checked in ([`crate::dialect::registered_context`]): its module, a
/// body at a time, each site of it placed by `locate`.
///
/// # Errors
///
/// Every body that was not emitted, and a declaration that was not made or
/// does not import, each in words.
pub fn emit_declared_program(
    ctx: &mut Context,
    checked: &CheckedProgram,
    signatures: Signatures,
    locate: Locate<'_>,
) -> Result<EmittedProgram, Vec<String>> {
    let _emit = timing::span("emit");
    let mut emitter = ProgramEmitter::new(ctx, signatures, locate)?;
    for (position, unit) in checked.lowering_units(ctx).into_iter().enumerate() {
        emitter.body(ctx, position, checked.body(), unit);
    }
    emitter.initializer(ctx, checked.body(), &checked.module_initializer());
    emitter.finish(ctx)
}

/// Decode the unit of `package` that places the function at `row` of its
/// function table, and emit it alone into `ctx`, whose dialects are
/// registered.
///
/// Its importer does so when it first reaches one of the unit's functions
/// ([`crate::dialect::package::UnitEmission`]). The unit is read against a
/// view of the package's declarations of its own, its sites placed against
/// the files on disk ([`crate::locations::package_locate`]).
pub fn emit_package_unit(ctx: &mut Context, package: &Package, row: usize) -> EmittedUnit {
    let PackageUnit {
        program,
        declarations,
        reached,
    } = match package.unit(ctx, row) {
        Ok(unit) => unit,
        Err(error) => {
            return EmittedUnit {
                functions: Err(error),
                reached: Vec::new(),
            };
        }
    };
    let _emit = timing::span("package.unit.lower");
    EmittedUnit {
        functions: unit_functions(ctx, &program, &declarations),
        reached: reached.messages(&package.declarations),
    }
}

/// The detached generator of each function `unit` places, by name.
///
/// # Errors
///
/// Every body of the unit that was not emitted, in words.
fn unit_functions(
    ctx: &mut Context,
    unit: &crate::checked_unit::UnitProgram,
    declarations: &Declarations,
) -> UnitFunctions {
    let lowering = unit
        .unit()
        .ok_or_else(|| "the unit's nodes are not of its kind".to_string())?;
    let mut functions = Vec::new();
    let mut errors = Vec::new();
    let emitted = with_package(ctx, declarations, |ctx, types| {
        let input = EmitInput {
            checked: unit.body(),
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
        Ok(functions.into_iter().collect())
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
