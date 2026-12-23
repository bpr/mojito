//! `lower-lit` over a module keeping its bodies' slots, upstream's
//! `LowerLIT` (`LITLowerer`).
//!
//! Its op phase ([`crate::transforms::lower_lit_ops`]) then its type phase
//! ([`crate::transforms::lower_lit_types`]) run on each function.
//!
//! Each function's type phase names what it makes from the register its
//! op phase left off at, as MIR's type phase mints from the register count
//! the op phase leaves.

use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;

use mojito_checked::declarations::Declarations;

use crate::export::export_declarations;
use crate::kgen::ops::Signature;
use crate::transforms::callees::Callees;
use crate::transforms::lower_lit_ops::lower_function_ops;
use crate::transforms::lower_lit_types::{
    function_bindings, lower_function_types, module_functions,
};
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::ExportContext;

/// The pass's name, upstream's `LowerLIT`'s argument.
pub const PASS_NAME: &str = "lower-lit";

/// [`lower_lit`] as a pass over a `builtin.module`, over the declarations
/// the module holds.
///
/// A package the module links is one its context has loaded.
pub struct LowerLitPass;

impl Pass for LowerLitPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a `builtin.module`"
            );
        };
        let declarations = export_declarations(ctx, &ExportContext::default(), module, &|_| None)?;
        let changed = lower_lit(ctx, module, &declarations)?;
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::from(!changed.is_empty());
        Ok(result)
    }
}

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
    declarations: &Declarations,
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
