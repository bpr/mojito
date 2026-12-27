//! Initializer witness calls: a `kgen.call_param` of an initializer's
//! witness, which takes no receiver (`T()`, `Ts[i]()`, `T(copy=x)`), folded
//! into the bound type's construction once a binding closes its type.
//!
//! Upstream folds the witness wherever substitution closes it. Before
//! elaboration that is `inlineGeneratorCall`'s instance, which
//! `inline-parametric` builds ([`construct_initializers`]); the elaborator
//! folds an instance's under its own bindings, reading each call as
//! [`fold_site`] does. The construction is
//! [`crate::construction::initializer_construction`]'s: a scalar's
//! zero, the `kgen.call` of the member the conformance records, or a value
//! copy, reading an addressed source first, which [`construct`] builds in
//! the call's place.

use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_types::types::Ty;

use crate::call_bindings::addressed_operand;
use crate::construction::{InitializerConstruction, initializer_construction};
use crate::consumes::is_destroy_requirement;
use crate::export::{ordered_ops, value_register};
use crate::fold::FoldAdaptor;
use crate::kgen::call::{CallOp, CallParamOp, FuncSymbolAttr, RaiseEdgeInterface};
use crate::kgen::constant::{ParamConstantOp, import_constant};
use crate::kgen::module::KgenModule;
use crate::lifecycle_rules::initializer_arguments;
use crate::mojito::lifecycle::ValueCopyOp;
use crate::pop::memory::LoadOp;
use crate::rewriter::PatternRewriter;
use crate::transforms::callees::Callees;
use crate::transforms::lifecycle_calls::plain_gap;
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::{ExportContext, export_type, import_type};
use crate::value::{GetWitness, Reg};

/// An initializer witness call as a fold reads it, its registers and types
/// as the body holds them ([`fold_site`]).
pub struct FoldSite {
    pub witness: GetWitness,
    /// The result's register and type.
    pub dest: (Reg, Ty),
    /// Each operand's register and type.
    pub args: Vec<(Reg, Ty)>,
    pub result: Value,
}

/// The `kgen.call_param` of an initializer's witness `op` is, which takes
/// no receiver; `None` for any other op.
pub fn initializer_witness(ctx: &Context, op: Ptr<Operation>) -> Option<CallParamOp> {
    Operation::get_op::<CallParamOp>(op, ctx).filter(|call| {
        call.gap(ctx).is_some_and(|gap| !gap.receiver)
            && call
                .callee(ctx)
                .is_some_and(|witness| !is_destroy_requirement(&witness.witness_name))
    })
}

/// The witness the initializer witness `call` calls.
///
/// # Errors
///
/// A call without its witness, or one that does not export.
pub fn called_witness(
    ctx: &Context,
    params: &ExportContext,
    call: CallParamOp,
) -> Result<GetWitness> {
    let Some(witness) = call.callee(ctx) else {
        return input_err_noloc!("an initializer witness call without its witness");
    };
    witness.export(ctx, params)
}

/// What a fold reads of the initializer witness `call`, as its body holds
/// it.
///
/// # Errors
///
/// A call without its witness or result, or a value that is not named
/// after its register or whose type does not export.
pub fn fold_site(ctx: &Context, params: &ExportContext, call: CallParamOp) -> Result<FoldSite> {
    let witness = called_witness(ctx, params, call)?;
    let typed = |value: Value| -> Result<(Reg, Ty)> {
        Ok((
            Reg(value_register(ctx, value)?),
            export_type(ctx, params, value.get_type(ctx))?,
        ))
    };
    let Some(result) = call.value_result(ctx) else {
        return input_err_noloc!("an initializer witness call without its result");
    };
    let args = call_arguments(ctx, call)
        .into_iter()
        .map(typed)
        .collect::<Result<_>>()?;
    Ok(FoldSite {
        witness,
        dest: typed(result)?,
        args,
        result,
    })
}

/// Fold each initializer witness call whose type is closed into that type's
/// construction ([`initializer_construction`]).
///
/// The calls are those of the instance `instance`, in source order, each
/// witness's type closed by the instance's own replacement. Each construction
/// stands before its call at the call's location, the value standing for the
/// call's result keeping its name and span, and the call is erased. The read
/// of an addressed `copy=` source is named after the register `next` counts,
/// which it advances. Returns `false`, leaving the instance part-folded, when
/// a closed type cannot be constructed, which keeps the call.
///
/// # Errors
///
/// A call that does not export ([`fold_site`]), or a construction that
/// does not import.
pub fn construct_initializers(
    ctx: &mut Context,
    instance: Ptr<Operation>,
    params: &ExportContext,
    types: &TrivialTypes,
    next: &mut u32,
) -> Result<bool> {
    let calls: Vec<CallParamOp> = ordered_ops(ctx, instance)
        .into_iter()
        .filter_map(|op| initializer_witness(ctx, op))
        .collect();
    let (unread, callees) = (TrivialTypes::default(), Callees::default());
    let constants = |_: &Context, _: Value| None;
    let mut rewriter = PatternRewriter::numbered_from(
        FoldAdaptor::new(&unread, &callees, &constants),
        Some(*next),
    );
    for call in calls {
        let site = fold_site(ctx, params, call)?;
        let Ok(construction) = initializer_construction(
            &site.witness.ty,
            &site.witness.requirement,
            site.args.len(),
            types.declarations(),
        ) else {
            return Ok(false);
        };
        if let Some(construction) = construction {
            construct(
                ctx,
                &mut rewriter,
                (call, &site),
                construction,
                types.module(),
            )?;
        }
    }
    *next = rewriter.next_register().unwrap_or(*next);
    Ok(true)
}

/// Build `construction` in place of the initializer witness `call`, which
/// `site` reads, and erase the call.
///
/// Gives the op whose result stands for the call's: the constant, the
/// member's call, or the value copy.
///
/// # Errors
///
/// When `symbols` name no such member, a copy has no source, or a type or
/// constant does not import.
pub fn construct(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    (call, site): (CallParamOp, &FoldSite),
    construction: InitializerConstruction<'_>,
    symbols: &KgenModule,
) -> Result<Ptr<Operation>> {
    let op = call.get_operation();
    let ty = site.result.get_type(ctx);
    let mut operands = call_arguments(ctx, call);
    let made = match construction {
        InitializerConstruction::Zero(k) => {
            let constant = import_constant(ctx, &k, ty)?;
            ParamConstantOp::new(ctx, constant, ty).get_operation()
        }
        InitializerConstruction::Call {
            initializer,
            ty: constructed,
        } => {
            let Some(signature) = symbols.function_type(ctx, initializer)? else {
                return input_err_noloc!(
                    "an initializer witness's member `{initializer}` is declared by nothing"
                );
            };
            let constructed = import_type(ctx, &constructed)?;
            let callee = FuncSymbolAttr {
                symbol: initializer.to_string(),
                arguments: initializer_arguments(ctx, constructed, signature),
                signature,
            };
            CallOp::new(ctx, callee, plain_gap(), operands, vec![ty]).get_operation()
        }
        InitializerConstruction::Copy => {
            let (Some(source), Some((_, source_ty))) = (operands.pop(), site.args.first()) else {
                return input_err_noloc!("a copy construction without its source");
            };
            let source = match addressed_operand(source_ty, &site.dest.1) {
                Some(reference) => {
                    let referent = import_type(ctx, &reference.referent)?;
                    let load = LoadOp::new(ctx, source, referent).get_operation();
                    let read = rewriter.define_unspanned(ctx, op, load);
                    load.insert_before(ctx, op);
                    read
                }
                None => source,
            };
            ValueCopyOp::new(ctx, source, ty).get_operation()
        }
    };
    rewriter.replace_result(ctx, op, site.result, made);
    made.insert_before(ctx, op);
    Operation::erase(op, ctx);
    Ok(made)
}

/// The operands `call` passes its initializer.
fn call_arguments(ctx: &Context, call: CallParamOp) -> Vec<Value> {
    call.call_operands(ctx)
        .map_or_else(Vec::new, |operands| operands.arguments)
}
