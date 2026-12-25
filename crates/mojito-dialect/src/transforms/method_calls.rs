//! A call through a receiver made the call of the member it binds.
//!
//! Upstream's elaborator concretizes a `kgen.call_param` of
//! `#kgen.get_witness` once its receiver's type is closed
//! (`CallParamOp::concretizeCallee`, `KGENOps.cpp:769`: the `kgen.call` of
//! the member over the same operands and result types).
//!
//! The elaborator binds the member and names its instance; each function
//! here rewrites one op once it has:
//!
//! - a `kgen.call_param` with a receiver, a `mojito.call_method`, or a
//!   binary operator on a struct, which upstream spells
//!   `kgen.call_param` too, is the `kgen.call` of the member, the receiver
//!   its operand 0 ([`concretize_callee`]);
//! - a dispatched `copy()` of a builtin receiver is no call: the read of a
//!   receiver passed by address, or the copy of one passed by value
//!   ([`builtin_copy`]);
//! - a `__next__` whose result adapter copies the element out of the
//!   reference the member returns calls for that reference, then reads and
//!   copies it after the error region that decides it defined
//!   ([`read_reference_result`], placed by [`postlude_placement`]).
//!
//! Before elaboration, a resolved `mojito.call_method` is the `kgen.call`
//! of its member that upstream emits for it, the receiver operand 0, which
//! `inline-parametric` splices as any other call ([`method_as_call`]).
//! After a splice, every resolved method call of the caller is that call
//! ([`call_resolved_method`]): it binds the compile-time arguments the
//! method call binds, a `ref self` receiver it does not write through is
//! lent immutably ([`lend_immutably`]), and a result adapter reads and
//! copies the reference its member returns.
//!
//! Every op made sits at the call's location, and each value it mints is
//! named after a fresh register, in the order the ops are made.

use pliron::common_traits::Named;
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_ast::ast::ArgConvention;
use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::Declarations;
use mojito_ir::GetWitness;
use mojito_ir::call_bindings::passes_receiver;
use mojito_ir::call_contract::{calls_bound_callee, method_witness};
use mojito_symbol::symbol::is_trait_dispatch_symbol;
use mojito_types::origin::Mutability;
use mojito_types::types::{Ty, TyKind};

use crate::hlcf::ops::IfOp;
use crate::kgen::call::{
    CallOp, CallOpInterface, CallParamOp, FuncSymbolAttr, GetWitnessAttr, RaiseEdgeInterface,
};
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::mojito::OptionalName;
use crate::mojito::call::{
    CallAttr, CallMethodOp, CallParamAttr, OptionalBound, PayloadResultAdapter, captures, name_of,
    set_captures,
};
use crate::mojito::constant::SourceSitesAttr;
use crate::mojito::lifecycle::ValueCopyOp;
use crate::pop::memory::LoadOp;
use crate::rewriter::{PatternRewriter, operands, ops_after, replace_results, results};
use crate::transforms::callees::witness_signature;
use crate::transforms::lifecycle_calls::{immutable_reference, plain_gap};
use crate::types::{ExportContext, export_type, import_type};

/// Where the postlude of a call's result adapter goes
/// ([`postlude_placement`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// Right after this op: the call, or the `hlcf.if` on its raise flag
    /// that decides its result defined.
    After(Ptr<Operation>),
    /// Into the `else` of the `hlcf.if` on the flag, which reads the
    /// result: a region handing the result on.
    Orelse,
    /// Inside an `hlcf.if` of its own on the flag, the block's terminator
    /// carrying the flag.
    NormalArm,
}

/// The `kgen.call` of `callee` over `arguments` in place of `op`.
///
/// The arguments are the receiver first, then the run-time arguments, then
/// the error slot of a raising call, as upstream's `concretizeCallee`
/// replaces a `kgen.call_param` with the call of its witness's member: its results
/// are `op`'s, with their types, names, readers, and spans, at `op`'s
/// location. Its gap holds no receiver or compile-time argument, and
/// `spread` names the argument it passes a pack in whole, if any.
pub fn concretize_callee(
    ctx: &mut Context,
    op: Ptr<Operation>,
    callee: FuncSymbolAttr,
    arguments: Vec<Value>,
    spread: OptionalNumber,
) -> CallOp {
    let gap = CallAttr {
        spread,
        ..plain_gap()
    };
    let call = call_like(ctx, op, callee, gap, arguments);
    let made = call.get_operation();
    let made_results: Vec<Value> = made.deref(ctx).results().collect();
    let results: Vec<Value> = op.deref(ctx).results().collect();
    for (old, new) in results.into_iter().zip(made_results) {
        old.replace_all_uses_with(ctx, &new);
    }
    made.insert_before(ctx, op);
    Operation::erase(op, ctx);
    call
}

/// The `kgen.call` upstream emits for the resolved method call `call`.
///
/// It calls the member `call` names, typed `signature`, over the receiver
/// and then the call's other operands, in order, unlinked and read by
/// nothing. It binds the method's compile-time arguments the call binds,
/// and its spread follows the receiver; its results are the call's types
/// and names, at its location and call site. `None` for an unresolved call
/// and one adapting the reference its method returns, which upstream reads
/// and copies past the call.
pub fn method_as_call(
    ctx: &mut Context,
    call: CallMethodOp,
    signature: TypeHandle,
) -> Option<CallOp> {
    let gap = call.gap(ctx)?;
    if gap.result_adapter != PayloadResultAdapter::Absent {
        return None;
    }
    resolved_call(ctx, call, signature)
}

/// Make the resolved method call `call` the `kgen.call` of its member after
/// a splice, the member typed `signature` and declared `declaration`.
///
/// In order: a `ref self` receiver the call does not write through is lent
/// immutably ([`lend_immutably`]); the call made binds what the method call
/// binds ([`method_as_call`]'s call), stands in its place, and takes its
/// results; and a result adapter of a member returning a reference reads
/// and copies it past the error region that decides it defined
/// ([`read_reference_result`]), naming the reference and its read from
/// `rewriter`'s next register. A result adapter of a member returning a
/// value goes. Answers the call made; `None` for an unresolved call, which
/// stays.
///
/// # Errors
///
/// A type that does not export or import, and a result adapter whose
/// postlude goes anywhere but after an op, which no program reaches.
pub fn call_resolved_method(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    params: &ExportContext,
    (call, signature): (CallMethodOp, TypeHandle),
    declaration: &FunctionDeclaration,
) -> Result<Option<CallOp>> {
    let Some(gap) = call.gap(ctx) else {
        return Ok(None);
    };
    let Some(made) = resolved_call(ctx, call, signature) else {
        return Ok(None);
    };
    let op = call.get_operation();
    if !gap.recv_writes && declaration.receiver_convention == Some(ArgConvention::Ref) {
        let receiver = op.deref(ctx).get_operand(0);
        lend_immutably(ctx, params, receiver)?;
    }
    made.get_operation().insert_before(ctx, op);
    replace_results(ctx, op, &results(ctx, made.get_operation()));
    Operation::erase(op, ctx);
    let adapted = gap.result_adapter != PayloadResultAdapter::Absent;
    let value = made.value_result(ctx);
    let Some(value) = value.filter(|_| adapted && declaration.returns_reference) else {
        return Ok(Some(made));
    };
    let referent = export_type(ctx, params, value.get_type(ctx))?;
    let after = match postlude_placement(ctx, made) {
        Placement::After(after) => after,
        placement => {
            return input_err_noloc!("a result adapter's postlude placed {placement:?}");
        }
    };
    let (made, _) = read_reference_result(ctx, rewriter, made, &referent, after)?;
    Ok(Some(made))
}

/// The witness the `mojito.call_method` `call` through a trait bound
/// calls ([`method_witness`]); `None` for any other call, a `def(...)`
/// bound's `__call__` among them.
///
/// # Errors
///
/// A receiver whose type does not export.
pub fn method_call_witness(
    ctx: &Context,
    params: &ExportContext,
    call: CallMethodOp,
    declarations: &Declarations,
) -> Result<Option<GetWitness>> {
    let Some(gap) = call.gap(ctx) else {
        return Ok(None);
    };
    let OptionalName::Some(dispatch) = &gap.resolved else {
        return Ok(None);
    };
    let receiver = call.get_operation().deref(ctx).get_operand(0);
    let bound = match &gap.refined_bound {
        OptionalBound::Some(bound) => Some(bound.traits.as_slice()),
        OptionalBound::Absent => None,
    };
    Ok(method_witness(
        &export_type(ctx, params, receiver.get_type(ctx))?,
        (&gap.method, dispatch),
        bound,
        declarations,
    ))
}

/// Make the `mojito.call_method` `call` the `kgen.call_param` of
/// `witness`, the witness it calls ([`method_call_witness`]), over the same
/// operands.
///
/// # Errors
///
/// A witness whose type does not import, or whose trait declares no such
/// requirement.
pub fn call_witness(
    ctx: &mut Context,
    call: CallMethodOp,
    witness: &GetWitness,
    declarations: &Declarations,
) -> Result<()> {
    let op = call.get_operation();
    let (Some(gap), Some(signature)) = (
        call.gap(ctx),
        witness_signature(ctx, declarations, witness)?,
    ) else {
        return input_err_noloc!(
            "`{}` declares no `{}` for a call through it",
            witness.trait_name,
            witness.requirement
        );
    };
    let callee = GetWitnessAttr {
        type_value: import_type(ctx, &witness.ty)?,
        trait_symbol: witness.trait_name.clone(),
        witness_name: witness.requirement.to_string(),
        signature,
    };
    let gap = CallParamAttr {
        receiver: true,
        refresult: gap.refresult,
        result_adapter: gap.result_adapter,
        recv_writes: gap.recv_writes,
        receiver_convention: gap.receiver_convention,
        param_decls: gap.param_decls,
        instantiated_args: gap.instantiated_args,
        spread: gap.spread,
        param_args: gap.param_args,
    };
    let (operands, types) = (operands(ctx, op), result_types(ctx, op));
    let made = CallParamOp::new(ctx, callee, gap, operands, types);
    replace_call(ctx, op, made.get_operation());
    Ok(())
}

/// The declaration of the method the `mojito.call_method` `call` names,
/// when it names a declared method taking its receiver and is not a
/// `def(...)` bound's `__call__`: a call [`call_resolved_method`] makes
/// direct.
///
/// # Errors
///
/// A receiver whose type does not export.
pub fn directly_called_method<'d>(
    ctx: &Context,
    params: &ExportContext,
    call: CallMethodOp,
    declarations: &'d Declarations,
) -> Result<Option<&'d FunctionDeclaration>> {
    let Some(gap) = call.gap(ctx) else {
        return Ok(None);
    };
    let OptionalName::Some(callee) = &gap.resolved else {
        return Ok(None);
    };
    let receiver = call.get_operation().deref(ctx).get_operand(0);
    if is_trait_dispatch_symbol(callee)
        || calls_bound_callee(
            &export_type(ctx, params, receiver.get_type(ctx))?,
            &gap.method,
            callee,
        )
    {
        return Ok(None);
    }
    Ok(declarations
        .function(callee)
        .filter(|declaration| passes_receiver(declaration)))
}

/// Put `made`, a call standing for the call `op`, in its place: its results
/// take `op`'s names and readers, at `op`'s location and call site, with the
/// accesses `op` records, and `op` is erased.
pub fn replace_call(ctx: &mut Context, op: Ptr<Operation>, made: Ptr<Operation>) {
    let location = op.deref(ctx).loc().clone();
    made.deref_mut(ctx).set_loc(location);
    SourceSitesAttr::pass_call_site(ctx, op, made);
    if let Some(captures) = captures(ctx, op) {
        set_captures(ctx, made, captures);
    }
    for (old, new) in results(ctx, op).into_iter().zip(results(ctx, made)) {
        new.set_name(ctx, old.given_name(ctx));
        old.replace_all_uses_with(ctx, &new);
    }
    made.insert_before(ctx, op);
    Operation::erase(op, ctx);
}

/// The types of `op`'s results.
pub fn result_types(ctx: &Context, op: Ptr<Operation>) -> Vec<TypeHandle> {
    op.deref(ctx)
        .results()
        .map(|result| result.get_type(ctx))
        .collect()
}

/// Type the mutable reference `receiver` as an immutable one.
///
/// A call of a `ref self` method that does not write through its receiver
/// passes it so, its origin and address space kept: upstream's call of
/// such a method passes a `!lit.ref` that is not `mut`. Any other value
/// stays.
///
/// # Errors
///
/// A type that does not export or import.
pub fn lend_immutably(ctx: &mut Context, params: &ExportContext, receiver: Value) -> Result<()> {
    let ty = export_type(ctx, params, receiver.get_type(ctx))?;
    let TyKind::Ref(reference) = ty.kind() else {
        return Ok(());
    };
    if reference.mutability != Mutability::Mutable {
        return Ok(());
    }
    let mut reference = reference.clone();
    reference.mutability = Mutability::Immutable;
    let lent = import_type(ctx, &Ty::new(TyKind::Ref(reference)))?;
    receiver.set_type(ctx, lent);
    Ok(())
}

/// The copy a dispatched `copy()` of `receiver` is, in place of the call `op`.
///
/// A builtin receiver's copy reads its value: the `pop.load` of a
/// `receiver` passed by address (`by_reference`), else its
/// `mojito.value_copy`, whose member the instance names. Its result is the
/// call's, at the call's location.
pub fn builtin_copy(
    ctx: &mut Context,
    op: Ptr<Operation>,
    receiver: Value,
    by_reference: bool,
) -> Ptr<Operation> {
    let (result, location) = {
        let operation = op.deref(ctx);
        let result = operation.get_result(operation.get_num_results() - 1);
        (result, operation.loc().clone())
    };
    let ty = result.get_type(ctx);
    let made = if by_reference {
        LoadOp::new(ctx, receiver, ty).get_operation()
    } else {
        ValueCopyOp::new(ctx, receiver, ty).get_operation()
    };
    made.deref_mut(ctx).set_loc(location);
    let copied = made.deref(ctx).get_result(0);
    copied.set_name(ctx, result.given_name(ctx));
    result.replace_all_uses_with(ctx, &copied);
    made.insert_before(ctx, op);
    Operation::erase(op, ctx);
    made
}

/// Where the postlude of `call`'s result adapter goes.
///
/// A raising call's goes after the first later `hlcf.if` of its block on
/// its raise flag, which decides its result defined, or into that `if`'s
/// `else` where it reads the result; a raising call with no such `if`
/// whose block's terminator carries the flag, but not the result, in a
/// normal arm of its own; any other right after the call.
pub fn postlude_placement(ctx: &Context, call: CallOp) -> Placement {
    let site = call.get_operation();
    let Some(flag) = call.raise_flag(ctx) else {
        return Placement::After(site);
    };
    let value = call.value_result(ctx);
    let after = ops_after(ctx, site);
    let region = after.iter().copied().find(|&op| {
        Operation::is_op::<IfOp>(op, ctx) && op.deref(ctx).operands().next() == Some(flag)
    });
    if let Some(region) = region {
        let orelse = region.deref(ctx).regions().nth(1);
        let reads = value
            .zip(orelse)
            .is_some_and(|(value, orelse)| region_reads(ctx, orelse, value));
        return if reads {
            Placement::Orelse
        } else {
            Placement::After(region)
        };
    }
    let carried: Vec<Value> = after
        .last()
        .map_or_else(Vec::new, |term| term.deref(ctx).operands().collect());
    if carried.contains(&flag) && value.is_none_or(|value| !carried.contains(&value)) {
        Placement::NormalArm
    } else {
        Placement::After(site)
    }
}

/// Call for the reference the member `call` names returns, then read it
/// and copy the element out right after `after` ([`postlude_placement`]).
///
/// This is the result adapter of a `__next__` whose member returns a
/// reference to `referent`.
///
/// The call made in place of `call` keeps its raise flag, and its value is
/// an untracked immutable reference to `referent`, named after a fresh
/// register; the `pop.load` reading it is named after the next one; the
/// `mojito.value_copy` of the read, whose member the instance names, takes
/// the old value's name and readers. Every value has the old value's span.
/// Answers the call made and the copy.
///
/// # Errors
///
/// When the reference's type does not import.
pub fn read_reference_result(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    call: CallOp,
    referent: &Ty,
    after: Ptr<Operation>,
) -> Result<(CallOp, ValueCopyOp)> {
    let site = call.get_operation();
    let (Some(callee), Some(gap), Some(value)) =
        (call.callee(ctx), call.gap(ctx), call.value_result(ctx))
    else {
        return pliron::input_err_noloc!("a result adapter's call carries its callee and value");
    };
    let flag = call.raise_flag(ctx);
    let reference = import_type(ctx, &immutable_reference(referent.clone()))?;
    let value_ty = value.get_type(ctx);
    let operands: Vec<Value> = site.deref(ctx).operands().collect();
    let types = flag
        .map(|flag| flag.get_type(ctx))
        .into_iter()
        .chain(std::iter::once(reference))
        .collect();
    let made = CallOp::new(ctx, callee, gap, operands, types);
    SourceSitesAttr::pass_call_site(ctx, site, made.get_operation());
    let likes: Vec<(Value, bool)> = flag
        .map(|flag| (flag, true))
        .into_iter()
        .chain(std::iter::once((value, false)))
        .collect();
    let made_results = rewriter.define_standing(ctx, site, made.get_operation(), &likes);
    let Some(&made_value) = made_results.last() else {
        return pliron::input_err_noloc!("a result adapter's call returns its reference");
    };
    let load = LoadOp::new(ctx, made_value, value_ty).get_operation();
    let read = rewriter.define_like(ctx, site, load, value);
    let copy = ValueCopyOp::new(ctx, read, value_ty);
    rewriter.replace_result(ctx, site, value, copy.get_operation());
    made.get_operation().insert_before(ctx, site);
    let anchor = if after == site {
        made.get_operation()
    } else {
        after
    };
    load.insert_after(ctx, anchor);
    copy.get_operation().insert_after(ctx, load);
    Operation::erase(site, ctx);
    Ok((made, copy))
}

/// The `kgen.call` of the member the resolved method call `call` names,
/// typed `signature`, over the receiver and then the call's other operands,
/// whatever result adapter it carries ([`method_as_call`]); `None` for an
/// unresolved call.
fn resolved_call(ctx: &mut Context, call: CallMethodOp, signature: TypeHandle) -> Option<CallOp> {
    let gap = call.gap(ctx)?;
    let symbol = name_of(&gap.resolved)?;
    let op = call.get_operation();
    let operands: Vec<Value> = op.deref(ctx).operands().collect();
    let spread = match gap.spread {
        OptionalNumber::Some(position) => OptionalNumber::Some(position + 1),
        OptionalNumber::Absent => OptionalNumber::Absent,
    };
    let callee = FuncSymbolAttr {
        symbol,
        arguments: gap.instantiated_args,
        signature,
    };
    let gap = CallAttr {
        receiver: OptionalType::Absent,
        spread,
        param_args: gap.param_args,
    };
    Some(call_like(ctx, op, callee, gap, operands))
}

/// The `kgen.call` of `callee` over `arguments`, carrying `gap`, standing
/// for `op`, unlinked: its results are `op`'s types and names, at `op`'s
/// location and call site.
fn call_like(
    ctx: &mut Context,
    op: Ptr<Operation>,
    callee: FuncSymbolAttr,
    gap: CallAttr,
    arguments: Vec<Value>,
) -> CallOp {
    let (results, location) = {
        let operation = op.deref(ctx);
        let results: Vec<Value> = operation.results().collect();
        (results, operation.loc().clone())
    };
    let types = results.iter().map(|result| result.get_type(ctx)).collect();
    let call = CallOp::new(ctx, callee, gap, arguments, types);
    let made = call.get_operation();
    made.deref_mut(ctx).set_loc(location);
    SourceSitesAttr::pass_call_site(ctx, op, made);
    let made_results: Vec<Value> = made.deref(ctx).results().collect();
    for (old, new) in results.into_iter().zip(made_results) {
        new.set_name(ctx, old.given_name(ctx));
    }
    call
}

/// Whether an op `region` holds, at any depth, reads `value`.
fn region_reads(ctx: &Context, region: Ptr<pliron::region::Region>, value: Value) -> bool {
    let blocks: Vec<_> = region.deref(ctx).iter(ctx).collect();
    blocks.into_iter().any(|block| {
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
        ops.into_iter().any(|op| {
            op.deref(ctx).operands().any(|operand| operand == value) || {
                op.deref(ctx)
                    .regions()
                    .any(|inner| region_reads(ctx, inner, value))
            }
        })
    })
}
