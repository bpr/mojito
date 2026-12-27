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
//! ([`crate::parameter_rules::argument_candidates`]).
//!
//! The body is read as the pipeline leaves it after `lower-lit`, with each
//! callee's removals at hand, as upstream's walk callees first rewrote each
//! call of a generator it removed an argument from before it reached the
//! caller: an operand a call passes for a callee's removed argument is no use,
//! through a `kgen.call`, a resolved `mojito.call_method`, and a resolved
//! `mojito.operator_call`, a removed receiver included. Nor is anything that
//! only computed such an operand: the view erases each op whose results
//! nothing reads once those operands are gone, each allocation only stored to,
//! and each `hlcf.if` or `hlcf.loop` result nothing reads with the values its
//! arms yield or its breaks carry for it, a left-out default's evaluation
//! among them. A self-recursive call is assumed to remove the arguments it
//! passes back at their own position, and the assumption narrows to those
//! found unused until none drops out (`isRecursive`). A subscript read or
//! store, which the emitter makes a call of its accessor or setter, holds no
//! op here.

use std::collections::HashSet;

use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use crate::export::export_function_declaration;
use crate::kgen::ops::{FuncOp, GeneratorOp, Signature};
use crate::kgen::types::PointerType;
use crate::parameter_rules::argument_candidates;
use crate::rewriter::nested_ops;
use crate::transforms::callees::Callees;
use crate::transforms::forward_view::Body;
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::dyn_cast;

/// The parameter slots of the `kgen.generator` or `kgen.func` `op` that
/// nothing in its body uses, ascending: the arguments upstream's
/// `RemoveUnusedParams` removes from the generator a direct call names.
///
/// Each direct call of another callee passes no operand for the arguments
/// `removals(callee)` names, the callee's declaration read from `callees`, and
/// a copy whose type `types` says is its bits only computes its result. An
/// undeclared function, such as the module initializer, has none.
///
/// # Errors
///
/// An op that is no function op, or whose declaration or callees'
/// declarations do not export.
pub fn identify_unused_arguments<'a>(
    ctx: &Context,
    op: Ptr<Operation>,
    callees: &Callees,
    types: &TrivialTypes,
    removals: &dyn Fn(&str) -> Option<&'a [u32]>,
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
    let Some(declaration) = export_function_declaration(ctx, types.params(), op, &signature)?
    else {
        return Ok(Vec::new());
    };
    let arguments: Vec<Value> = block.deref(ctx).arguments().collect();
    // An entry block argument passed by address is the pointer to the value
    // its parameter takes.
    let entries: Vec<TypeHandle> = arguments
        .iter()
        .map(|argument| {
            let ty = argument.get_type(ctx);
            dyn_cast::<PointerType>(ctx, ty).map_or(ty, |pointer| pointer.element)
        })
        .collect();
    let candidates = argument_candidates(
        ctx,
        &signature.symbol,
        (signature.func_type_generator, &declaration),
        &entries,
    );
    let body = Body {
        ctx,
        function: op,
        ops: nested_ops(ctx, op),
        symbol: &signature.symbol,
        declaration: &declaration,
        callees,
        types,
        destroy_indexes: &HashSet::new(),
    };
    let mut recursive = body.self_forwarded_arguments(&arguments);
    loop {
        let callee_removals = |callee: &str| {
            if callee == body.symbol {
                (!recursive.is_empty()).then_some(recursive.as_slice())
            } else {
                removals(callee)
            }
        };
        let view = body.view(&callee_removals)?;
        let unused: Vec<u32> = candidates
            .iter()
            .copied()
            .filter(|&slot| !view.uses(ctx, arguments[slot as usize]))
            .collect();
        let kept = recursive.len();
        recursive.retain(|slot| unused.contains(slot));
        if recursive.len() == kept {
            return Ok(unused);
        }
    }
}
