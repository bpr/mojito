//! A whole program's module, as upstream's parser leaves it: its
//! declarations, and the generator of every function its lowering units
//! and its module initializer lower to.

use std::collections::HashSet;
use std::ops::Range;

use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::printable::Printable;

use mojito_checked::checked::CheckedProgram;
use mojito_checked::unit::LoweringUnit;
use mojito_dialect::declarations::Declarations;
use mojito_dialect::import::GeneratorModule;
use mojito_dialect::lit::type_decl_info::TypeDeclInfo;
use mojito_dialect::location::Locate;
use mojito_symbol::symbol::MODULE_INITIALIZER;

use crate::emitter::{EmitInput, Emitted, emit_module_initializer, emit_unit};

/// A program's module as the emitter built it.
pub struct EmittedProgram {
    pub module: ModuleOp,
    /// The symbols of its generators, in the module's order.
    pub functions: Vec<String>,
    /// The functions each of the program's lowering units defined, as a
    /// range of [`Self::functions`], in unit order.
    pub units: Vec<Range<usize>>,
}

/// Emit `checked`, declared by `declarations`, into `ctx`, whose dialects are
/// registered, each site of it placed by `locate`.
///
/// The module holds the program's declarations, then each function its
/// lowering units lower to, in unit order, the functions the module
/// initializer lifts before the module constants', and the initializer
/// last. A function another unit lifts first is defined once.
///
/// # Errors
///
/// Every body that was not emitted, and a declaration that does not
/// import, each in words.
pub fn emit_program(
    ctx: &mut Context,
    checked: &CheckedProgram,
    declarations: &Declarations,
    locate: Locate<'_>,
) -> Result<EmittedProgram, Vec<String>> {
    let refused = |ctx: &Context, error: pliron::result::Error| vec![error.disp(ctx).to_string()];
    let mut module =
        GeneratorModule::declaring(ctx, declarations).map_err(|error| refused(ctx, error))?;
    let types = TypeDeclInfo::of(ctx, module.module()).map_err(|error| refused(ctx, error))?;
    let input = &EmitInput {
        checked,
        declarations,
        types: &types,
        locate,
    };
    let mut defined = HashSet::new();
    let mut functions = Vec::new();
    let mut errors = Vec::new();
    let mut define =
        |ctx: &mut Context, module: &mut GeneratorModule<'_>, emitted: Vec<Emitted>| {
            let start = functions.len();
            for (name, body) in emitted {
                match body {
                    Err(error) => errors.push(error.to_string()),
                    Ok(op) if defined.insert(name.clone()) => match module.define(ctx, &name, op) {
                        Ok(()) => functions.push(name),
                        Err(error) => errors.push(error.disp(ctx).to_string()),
                    },
                    Ok(op) => pliron::operation::Operation::erase(op, ctx),
                }
            }
            start..functions.len()
        };
    let units = checked.lowering_units();
    let constants = units
        .iter()
        .position(|unit| matches!(unit, LoweringUnit::Constant { .. }))
        .unwrap_or(units.len());
    let mut ranges = Vec::with_capacity(units.len());
    for unit in &units[..constants] {
        let emitted = emit_unit(ctx, input, *unit);
        ranges.push(define(ctx, &mut module, emitted));
    }
    let (initializer, lifted): (Vec<_>, Vec<_>) = emit_module_initializer(ctx, input)
        .into_iter()
        .partition(|(name, _)| name == MODULE_INITIALIZER);
    define(ctx, &mut module, lifted);
    for unit in &units[constants..] {
        let emitted = emit_unit(ctx, input, *unit);
        ranges.push(define(ctx, &mut module, emitted));
    }
    define(ctx, &mut module, initializer);
    if !errors.is_empty() {
        return Err(errors);
    }
    module
        .declare_bodiless(ctx, declarations)
        .map_err(|error| refused(ctx, error))?;
    Ok(EmittedProgram {
        module: module.module(),
        functions,
        units: ranges,
    })
}
