//! Which arguments a function's body never uses: upstream's
//! `identifyUnusedArguments`.
//!
//! Upstream's `RemoveUnusedParams` runs it first, before it reads the
//! generator for unused compile-time parameters with those arguments gone.
//!
//! An argument is unused when its entry block argument has no use in the
//! body, its regions included, but the store that spills it into an
//! allocation nothing else reads: `lower-lit` spills each by-value argument
//! so, and the spill of one the body never reads is dead, as `mem-2-reg`
//! erases an allocation only stored to. Which arguments are candidates at
//! all is a question of the declaration alone
//! ([`mojito_mir::mir::argument_candidates`]), which MIR's
//! `unused_arguments` asks too.
//!
//! The body is read as the pipeline leaves it after `lower-lit`, with no
//! callee's removals at hand: an argument passed on to a callee's removed
//! argument is a use here.

use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::{Use, Value};

use mojito_mir::mir::{argument_candidates, entry_parameter_ty};

use crate::export::export_function_declaration;
use crate::kgen::ops::{FuncOp, GeneratorOp, Signature};
use crate::pop::memory::{
    StackAllocLifetimeEndOp, StackAllocLifetimeStartOp, StackAllocationOp, StoreOp,
};
use crate::types::{ExportContext, export_type};

/// The parameter slots of the `kgen.generator` or `kgen.func` `op` that
/// nothing in its body uses, ascending: the arguments upstream's
/// `RemoveUnusedParams` removes from the generator a direct call names.
///
/// A function MIR does not declare, such as the module initializer, has
/// none.
///
/// # Errors
///
/// An op that is no function op, or whose declaration or entry types do
/// not export.
pub fn identify_unused_arguments(
    ctx: &Context,
    params: &ExportContext,
    op: Ptr<Operation>,
) -> Result<Vec<u32>> {
    let Some(block) = Operation::get_op::<GeneratorOp>(op, ctx)
        .map(|generator| generator.body(ctx))
        .or_else(|| Operation::get_op::<FuncOp>(op, ctx).map(|func| func.body(ctx)))
    else {
        return input_err!(
            op.deref(ctx).loc(),
            "an argument census reads a `kgen.generator` or a `kgen.func`"
        );
    };
    let signature = Signature::of(ctx, op)?;
    let Some(declaration) = export_function_declaration(ctx, params, op, &signature)? else {
        return Ok(Vec::new());
    };
    let arguments: Vec<Value> = block.deref(ctx).arguments().collect();
    let mut entries = Vec::with_capacity(arguments.len());
    for argument in &arguments {
        entries.push(export_type(ctx, params, argument.get_type(ctx))?);
    }
    let candidates =
        argument_candidates(&signature.symbol, arguments.len(), &declaration, |slot| {
            entries.get(slot).map(|ty| entry_parameter_ty(ty).clone())
        });
    Ok(candidates
        .into_iter()
        .filter(|&slot| !is_used(ctx, arguments[slot as usize]))
        .collect())
}

/// Whether some use of the entry argument `argument` is no dead spill of
/// it ([`is_dead_spill`]).
fn is_used(ctx: &Context, argument: Value) -> bool {
    argument
        .uses(ctx)
        .into_iter()
        .any(|using| !is_dead_spill(ctx, &using))
}

/// Whether `using` is the value operand of a `pop.store` into a
/// `pop.stack_allocation` whose every other use is a lifetime marker.
fn is_dead_spill(ctx: &Context, using: &Use<Value>) -> bool {
    let store = using.user_op();
    if !Operation::is_op::<StoreOp>(store, ctx) || using.find_index(ctx) != 0 {
        return false;
    }
    let address = store.deref(ctx).get_operand(1);
    if !address
        .defining_op()
        .is_some_and(|allocation| Operation::is_op::<StackAllocationOp>(allocation, ctx))
    {
        return false;
    }
    let mut stores = 0;
    for reader in address.uses(ctx) {
        let user = reader.user_op();
        if user == store {
            stores += 1;
        } else if !Operation::is_op::<StackAllocLifetimeStartOp>(user, ctx)
            && !Operation::is_op::<StackAllocLifetimeEndOp>(user, ctx)
        {
            return false;
        }
    }
    stores == 1
}
