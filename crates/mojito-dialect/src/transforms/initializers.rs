//! Initializer witness calls: a `kgen.call_param` of an initializer's
//! witness, which takes no receiver (`T()`, `Ts[i]()`, `T(copy=x)`), folded
//! into the bound type's construction once a binding closes its type.
//!
//! Upstream folds the witness wherever substitution closes it. Before
//! elaboration that is `inlineGeneratorCall`'s instance, which
//! `inline-parametric` builds ([`construct_initializers`], MIR's
//! `construct_type_parameters` over ops); the elaborator folds an
//! instance's through its specializer, reading each call as
//! [`fold_site`] does. The construction is MIR's rule
//! (`mojito_mir::mir::construct_initializer`): a scalar's zero, the
//! `kgen.call` of the member the conformance records, or a value copy,
//! reading an addressed source first, imported in the call's place.

use std::collections::HashMap;

use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_mir::mir::{
    ConstructionTypes, MirDeclarations, MirFunction, MirOp, MirWitness, Reg, RegisterTable,
    construct_initializer, is_destroy_requirement,
};
use mojito_types::types::Ty;

use crate::export::{mir_ordered_ops, value_register};
use crate::import::import_instructions;
use crate::kgen::call::{CallParamOp, RaiseEdgeInterface};
use crate::location::locate_imported;
use crate::types::{ExportContext, export_type};

/// An initializer witness call as a fold reads it, its registers and types
/// as the body holds them ([`fold_site`]).
pub struct FoldSite {
    pub witness: MirWitness,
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

/// The witness the initializer witness `call` calls, as MIR holds it.
///
/// # Errors
///
/// A call without its witness, or one that does not export.
pub fn called_witness(
    ctx: &Context,
    params: &ExportContext,
    call: CallParamOp,
) -> Result<MirWitness> {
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

/// The operands `call` passes its initializer.
pub fn call_arguments(ctx: &Context, call: CallParamOp) -> Vec<Value> {
    call.call_operands(ctx)
        .map_or_else(Vec::new, |operands| operands.arguments)
}

/// Fold each initializer witness call `types` closes into its type's
/// construction, as MIR's `construct_type_parameters` folds an instance's.
///
/// The calls are those of the instance `instance`, of the generator
/// `name`, in MIR's order. Each construction is imported before its call at the call's location,
/// the value standing for the call's result keeping its span, and the call
/// is erased. The read of an addressed `copy=` source is named after the
/// register `next` counts, which it advances. Returns `false`, leaving the
/// instance part-folded, when a closed type cannot be constructed, which
/// keeps MIR's call.
///
/// # Errors
///
/// A call that does not export ([`fold_site`]), or a construction that
/// does not import.
pub fn construct_initializers<C: ConstructionTypes>(
    ctx: &mut Context,
    (name, instance): (&str, Ptr<Operation>),
    params: &ExportContext,
    (types, declarations): (&C, &MirDeclarations),
    next: &mut u32,
) -> Result<bool> {
    let calls: Vec<CallParamOp> = mir_ordered_ops(ctx, instance)
        .into_iter()
        .filter_map(|op| initializer_witness(ctx, op))
        .collect();
    for call in calls {
        let FoldSite {
            witness,
            dest,
            args,
            result,
        } = fold_site(ctx, params, call)?;
        let mut fragment = MirFunction {
            reg_types: args
                .iter()
                .map(|(reg, ty)| (reg.0, ty.clone()))
                .chain([(dest.0.0, dest.1.clone())])
                .collect(),
            ..MirFunction::default()
        };
        let regs: Vec<Reg> = args.iter().map(|(reg, _)| *reg).collect();
        let built = construct_initializer(
            dest.0,
            &witness,
            &regs,
            types,
            declarations,
            &mut RegisterTable {
                n_regs: next,
                reg_types: &mut fragment.reg_types,
                lowered: true,
            },
        );
        let instructions = match built {
            Ok(Some(instructions)) => instructions,
            Ok(None) => continue,
            Err(_) => return Ok(false),
        };
        fragment.body.instrs = instructions
            .into_iter()
            .map(|instruction| MirOp::new(instruction, None))
            .collect();
        let op = call.get_operation();
        let operands: HashMap<u32, Value> = regs
            .iter()
            .zip(call_arguments(ctx, call))
            .map(|(reg, value)| (reg.0, value))
            .collect();
        let imported = import_instructions(ctx, declarations, (name, &fragment), op, &operands)?;
        let Some(&value) = imported.values.get(&dest.0.0) else {
            return input_err_noloc!("a construction defines no `%r{}`", dest.0.0);
        };
        locate_imported(ctx, &imported.ops, op, Some((result, value)));
        result.replace_all_uses_with(ctx, &value);
        Operation::erase(op, ctx);
    }
    Ok(true)
}
