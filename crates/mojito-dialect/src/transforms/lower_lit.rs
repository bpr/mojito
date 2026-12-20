//! `lower-lit` over a module keeping its bodies' slots, upstream's
//! `LowerLIT` (`LITLowerer`).
//!
//! Its op phase ([`crate::transforms::lower_lit_ops`]) then its type phase
//! ([`crate::transforms::lower_lit_types`]) run on each function, as MIR's
//! `analysis::lower_lit`, its oracle, runs them.
//!
//! Each function's type phase names what it makes from the register its
//! op phase left off at, as MIR's type phase mints from the register count
//! the op phase leaves.

use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::result::Result;

use mojito_mir::mir::MirDeclarations;

use crate::kgen::ops::Signature;
use crate::transforms::callees::Callees;
use crate::transforms::lower_lit_ops::lower_function_ops;
use crate::transforms::lower_lit_types::{
    function_bindings, lower_function_types, module_functions,
};
use crate::transforms::trivial_types::TrivialTypes;

/// `lower-lit` over each body of `module`, whose declarations are
/// `declarations`. Returns the symbol of each function it changed, in the
/// module's order.
///
/// Every function's parameter bindings are read before any is lowered,
/// as a use naming a constructor reads its callee's.
///
/// # Errors
///
/// Either phase's refusal ([`crate::transforms::lower_lit_ops::lower_lit_ops`],
/// [`crate::transforms::lower_lit_types::lower_lit_types`]).
pub fn lower_lit(
    ctx: &mut Context,
    module: ModuleOp,
    declarations: &MirDeclarations,
) -> Result<Vec<String>> {
    let types = TrivialTypes::new(declarations.clone());
    let callees = Callees::default();
    let functions = module_functions(ctx, module);
    let bindings = function_bindings(ctx, &functions, &types)?;
    let mut changed = Vec::new();
    for function in functions {
        let mut next = None;
        let ops = lower_function_ops(ctx, function, (&types, &callees), &mut next)?;
        let lowered =
            lower_function_types(ctx, function, (&types, &callees), &bindings, &mut next)?;
        if ops || lowered {
            changed.push(Signature::of(ctx, function)?.symbol);
        }
    }
    Ok(changed)
}
