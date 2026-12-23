//! The rules a binding of a callee's compile-time parameters reads at each
//! call of the callee's instance.
//!
//! Upstream's call through a bound is a `kgen.call_param` of
//! `#kgen.get_witness`, which names its trait whatever its receiver's type,
//! and substitution folds the witness once the type closes. A
//! `mojito.call_method` or a `mojito.operator_call` names the dispatch
//! symbol instead, so the binding of [`crate::transforms::instantiation`]
//! reads three rules around its replacement:
//!
//! - before it, the bound each call's receiver spells is recorded on the
//!   call ([`record_selecting_bounds`]);
//! - after it, each lookup whose receiver became a struct folds to the
//!   member that struct's conformance records ([`fold_witnesses`]);
//! - last, a recorded bound that no longer selects anything is forgotten,
//!   and a call of a callable the binding made generic takes that
//!   callable's binders ([`settle_contracts`]).

use pliron::attribute::Attribute;
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::input_err_noloc;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};

use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::{Declarations, receiver_value_ty};
use mojito_ir::call_contract::calls_bound_callee;
use mojito_ir::consumes::is_destroy_requirement;
use mojito_ir::instantiation::witness_instantiation;
use mojito_ir::{MirRefinedBound, witness_arguments};
use mojito_symbol::symbol::{
    inflated_callee, is_callable_contract_dispatch, is_trait_dispatch_symbol, requirement_method,
};
use mojito_types::types::{ParamDecl, Ty, TyArg, TyKind, callable_contract_ty};

use crate::export::{binary_operator, mir_ordered_ops};
use crate::kgen::call::{CallIndirectOp, CallOp, CallParamOp, FuncSymbolAttr};
use crate::kgen::func::{export_generator, import_generator};
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::kgen::types::{GeneratorType, NoneType};
use crate::mojito::OptionalName;
use crate::mojito::call::{
    ATTR_KEY_MOJITO_METHOD_CALL, CallAttr, CallMethodOp, MethodCallAttr, OptionalBound,
    OptionalConvention, PayloadParamArg, PayloadResultAdapter, export_param_args,
    import_param_args,
};
use crate::mojito::scalar::{ATTR_KEY_MOJITO_OPERATOR_CALL, OperatorCallAttr, OperatorCallOp};
use crate::rewriter::{nested_ops, operands};
use crate::transforms::callees::declared_signature;
use crate::transforms::method_calls::{replace_call, result_types};
use crate::types::{ExportContext, export_ty_args, export_type, import_ty_args, read};

/// Record on each call `instance` makes through a bound its receiver's type
/// parameter spells the bound itself, as its `refined_bound`.
///
/// A receiver the substitution makes a pack element (`Ts[i]`), a
/// conditional type, or any other type spelling no bound still binds the
/// requirement through the bound recorded. [`settle_contracts`] drops it
/// again where the substituted receiver's own bounds bind the requirement.
///
/// # Errors
///
/// A receiver whose type does not export.
pub fn record_selecting_bounds(
    ctx: &Context,
    instance: Ptr<Operation>,
    params: &ExportContext,
    declarations: &Declarations,
) -> Result<()> {
    for op in nested_ops(ctx, instance) {
        let Some((target, OptionalBound::Absent)) = selection(ctx, op) else {
            continue;
        };
        let receiver = operand_ty(ctx, params, op, 0)?;
        if declarations
            .call_requirement(&target, Some(&receiver), None)
            .is_some()
            && let TyKind::Param { bounds, .. } = receiver_value_ty(&receiver).kind()
        {
            let bound = MirRefinedBound::boxed(bounds.clone());
            set_refined_bound(ctx, op, &OptionalBound::import(Some(&bound)));
        }
    }
    Ok(())
}

/// Fold each witness lookup the substitution closed in `instance`, in MIR's
/// order.
///
/// A call through a bound whose receiver the substitution made a struct, a
/// `SIMD` application included, is respelled to the member that struct's
/// witness table records for the call's requirement, as upstream's
/// substitution folds the witness lookup: the call takes the member's own
/// compile-time parameter declarations, which its arguments bind by
/// position as they bound the requirement's, the implicit pair of a `ref`
/// argument by name ([`witness_instantiation`]). A witness call becomes the
/// method call of its member, an operator its dunder call, and a call on an
/// inflated function type the call of its callee.
///
/// A call whose result the checker adapts, or whose result ABI or
/// parameter count differs from the member's, keeps the dispatch, and so
/// does a call on an inflated function type whose callee is a nested body:
/// its leading arguments apply the body's generator to the instance it is
/// declared in, which the elaborator names wherever the call lands.
///
/// # Errors
///
/// A call that does not export, or a member no declaration types.
pub fn fold_witnesses(
    ctx: &mut Context,
    instance: Ptr<Operation>,
    params: &ExportContext,
    declarations: &Declarations,
) -> Result<()> {
    for op in mir_ordered_ops(ctx, instance) {
        if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
            fold_method_call(ctx, call, params, declarations)?;
        } else if let Some(call) = Operation::get_op::<CallParamOp>(op, ctx) {
            fold_witness_call(ctx, call, params, declarations)?;
        } else if let Some(call) = Operation::get_op::<OperatorCallOp>(op, ctx) {
            fold_operator_call(ctx, call, params, declarations)?;
        }
    }
    Ok(())
}

/// Settle each call contract of `instance` once its witnesses folded.
///
/// A `refined_bound` goes where the call names its witness's member, and
/// where its receiver's own type parameter bounds already answer it, as the
/// check records one only where it differs from what the receiver spells.
///
/// An indirect call whose callee the substitution made a generic callable,
/// or a `def[...]` bound's `__call__` whose receiver it made another
/// generic bound, takes the callee's own compile-time parameter
/// declarations. A call through a callable binder named the contract's,
/// which the call's arguments bind by position as they bind the callee's,
/// so each argument takes the name of the callee's declaration at its
/// position, as upstream's substitution of the binder's type respells the
/// call's parameter list.
///
/// # Errors
///
/// A call that does not export.
pub fn settle_contracts(
    ctx: &Context,
    instance: Ptr<Operation>,
    params: &ExportContext,
    declarations: &Declarations,
) -> Result<()> {
    for op in nested_ops(ctx, instance) {
        if let Some((target, OptionalBound::Some(_))) = selection(ctx, op) {
            let forgotten = !is_trait_dispatch_symbol(&target)
                || declarations
                    .call_requirement(&target, Some(&operand_ty(ctx, params, op, 0)?), None)
                    .is_some();
            if forgotten {
                set_refined_bound(ctx, op, &OptionalBound::Absent);
            }
        }
        adopt_callee_binders(ctx, op, params)?;
    }
    Ok(())
}

/// The dispatch or member symbol a method or operator call names, beside
/// the bound it was selected through; `None` for an unresolved call or any
/// other op.
fn selection(ctx: &Context, op: Ptr<Operation>) -> Option<(String, OptionalBound)> {
    if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
        let gap = call.gap(ctx)?;
        return match gap.resolved {
            OptionalName::Some(target) => Some((target, gap.refined_bound)),
            OptionalName::Absent => None,
        };
    }
    let gap = Operation::get_op::<OperatorCallOp>(op, ctx)?.gap(ctx)?;
    Some((gap.resolved, gap.refined_bound))
}

/// Set the bound the method or operator call `op` was selected through.
fn set_refined_bound(ctx: &Context, op: Ptr<Operation>, bound: &OptionalBound) {
    edit::<MethodCallAttr>(ctx, op, &ATTR_KEY_MOJITO_METHOD_CALL, |call| {
        call.refined_bound = bound.clone();
    });
    edit::<OperatorCallAttr>(ctx, op, &ATTR_KEY_MOJITO_OPERATOR_CALL, |call| {
        call.refined_bound = bound.clone();
    });
}

/// Change `op`'s attribute under `key`, when it holds one of kind `A`.
fn edit<A: Attribute>(
    ctx: &Context,
    op: Ptr<Operation>,
    key: &Identifier,
    change: impl FnOnce(&mut A),
) {
    let mut operation = op.deref_mut(ctx);
    if let Some(attribute) = operation
        .attributes
        .0
        .get_mut(key)
        .and_then(|attribute| attribute.downcast_mut::<A>())
    {
        change(attribute);
    }
}

/// The MIR type of `op`'s operand `index`.
fn operand_ty(
    ctx: &Context,
    params: &ExportContext,
    op: Ptr<Operation>,
    index: usize,
) -> Result<Ty> {
    export_type(ctx, params, op.deref(ctx).get_operand(index).get_type(ctx))
}

/// The declarations the call's `!kgen.generator` over `kgen.none` holds.
fn contract_decls(
    ctx: &Context,
    params: &ExportContext,
    handle: TypeHandle,
) -> Result<Vec<ParamDecl>> {
    let Some(generator) = read::<GeneratorType>(ctx, handle) else {
        return input_err_noloc!("a call's `param_decls` is a `!kgen.generator`");
    };
    export_generator(ctx, params, &generator)
}

/// `arguments`, named by the declarations of `contract`, named by those of
/// `decls` ([`witness_arguments`]).
fn renamed_arguments(
    ctx: &Context,
    params: &ExportContext,
    (contract, decls): (&[ParamDecl], &[ParamDecl]),
    arguments: &[PayloadParamArg],
) -> Result<Vec<PayloadParamArg>> {
    let mut exported = export_param_args(ctx, params, arguments, &[])?;
    witness_arguments(contract, decls, &mut exported);
    Ok(import_param_args(ctx, &exported)?.0)
}

/// Whether `receiver` is an inflated function type whose callee is a nested
/// body, whose call keeps the dispatch.
fn calls_nested_body(receiver: &Ty, declarations: &Declarations) -> bool {
    inflated_callee(receiver)
        .and_then(|callee| declarations.function(&callee.symbol))
        .is_some_and(|declaration| declaration.enclosing.is_some())
}

/// The member `receiver`'s witness table records for the dispatch symbol
/// `requirement`, beside its declaration; `None` for any other target.
///
/// A `def(...)` bound spelled over the callee's binders names its
/// requirement under a signature the struct's table never spells: its
/// conformance answers it.
fn witness_member<'d>(
    receiver: &Ty,
    requirement: &str,
    declarations: &'d Declarations,
) -> Option<(&'d str, &'d FunctionDeclaration)> {
    if !is_trait_dispatch_symbol(requirement) {
        return None;
    }
    let member = declarations.witness(receiver, requirement).or_else(|| {
        is_callable_contract_dispatch(requirement)
            .then(|| declarations.callable_witness(receiver))
            .flatten()
    })?;
    Some((member, declarations.function(member)?))
}

/// The gap of a call of `member`, so `declaration`, in place of the call
/// `gap` of the requirement it witnesses; `None` where the call's result or
/// compile-time arguments do not bind the member.
///
/// An iteration step copies its element out of a reference the member
/// returns: one that returns the element itself needs no adapter.
fn member_call(
    ctx: &Context,
    params: &ExportContext,
    gap: &MethodCallAttr,
    (member, declaration): (&str, &FunctionDeclaration),
) -> Result<Option<MethodCallAttr>> {
    let adapted = matches!(
        gap.result_adapter,
        PayloadResultAdapter::CopyIteratorReference(_)
    );
    let returns_alike = if adapted {
        !gap.refresult
    } else {
        declaration.returns_reference == gap.refresult
    };
    let contract = contract_decls(ctx, params, gap.param_decls)?;
    if !returns_alike
        || declaration.argument_view().len() != ParamDecl::argument_view(&contract).len()
    {
        return Ok(None);
    }
    let arguments: Vec<TyArg> = export_ty_args(ctx, params, &gap.instantiated_args)?;
    let Some(arguments) = witness_instantiation(&contract, &declaration.param_decls, &arguments)
    else {
        return Ok(None);
    };
    let mut call = MethodCallAttr {
        resolved: OptionalName::Some(member.to_string()),
        param_decls: import_generator(ctx, &declaration.param_decls, NoneType::get(ctx).into())?,
        instantiated_args: import_ty_args(ctx, &arguments)?,
        param_args: renamed_arguments(
            ctx,
            params,
            (&contract, &declaration.param_decls),
            &gap.param_args,
        )?,
        ..gap.clone()
    };
    if adapted {
        if !declaration.returns_reference {
            call.result_adapter = PayloadResultAdapter::Absent;
        }
        if call.receiver_convention == OptionalConvention::Absent {
            call.receiver_convention = OptionalConvention::import(declaration.receiver_convention);
        }
    }
    Ok(Some(call))
}

/// Fold a method call through a bound: a `def(...)` bound's on an inflated
/// function type to the call of its callee, any other to its member's.
fn fold_method_call(
    ctx: &mut Context,
    call: CallMethodOp,
    params: &ExportContext,
    declarations: &Declarations,
) -> Result<()> {
    let op = call.get_operation();
    let Some(gap) = call.gap(ctx) else {
        return Ok(());
    };
    let OptionalName::Some(target) = &gap.resolved else {
        return Ok(());
    };
    if !is_trait_dispatch_symbol(target) {
        return Ok(());
    }
    let receiver = operand_ty(ctx, params, op, 0)?;
    if calls_nested_body(&receiver, declarations) {
        return Ok(());
    }
    if gap.method == "__call__"
        && is_callable_contract_dispatch(target)
        && let Some(callee) = inflated_callee(&receiver)
    {
        return call_inflated(
            ctx,
            call,
            &gap,
            (&callee.symbol, &callee.arguments),
            (params, declarations),
        );
    }
    if let Some(member) = witness_member(receiver_value_ty(&receiver), target, declarations)
        && let Some(folded) = member_call(ctx, params, &gap, member)?
    {
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_METHOD_CALL.clone(), folded);
    }
    Ok(())
}

/// Make the `__call__` requirement `call`, carrying `gap`, on an inflated
/// function type the direct call of its callee `symbol`.
///
/// Upstream's `#__CALL__#` is the inflated type's `__call__` witness: the
/// receiver, which has no field, is dropped, and the callee's own
/// compile-time `applied` arguments lead the call's.
fn call_inflated(
    ctx: &mut Context,
    call: CallMethodOp,
    gap: &MethodCallAttr,
    (symbol, applied): (&str, &[TyArg]),
    (params, declarations): (&ExportContext, &Declarations),
) -> Result<()> {
    let op = call.get_operation();
    let (Some(declaration), Some(signature)) = (
        declarations.function(symbol),
        declared_signature(ctx, declarations, symbol)?,
    ) else {
        return input_err_noloc!(
            "an inflated function type's callee `{symbol}` is declared by nothing"
        );
    };
    let contract = contract_decls(ctx, params, gap.param_decls)?;
    let mut arguments = import_ty_args(ctx, applied)?;
    arguments.extend(gap.instantiated_args.iter().cloned());
    let callee = FuncSymbolAttr {
        symbol: symbol.to_string(),
        arguments,
        signature,
    };
    let direct = CallAttr {
        receiver: OptionalType::Absent,
        spread: gap.spread.clone(),
        param_args: renamed_arguments(
            ctx,
            params,
            (&contract, &declaration.param_decls),
            &gap.param_args,
        )?,
    };
    let (arguments, types) = (operands(ctx, op).split_off(1), result_types(ctx, op));
    let made = CallOp::new(ctx, callee, direct, arguments, types);
    replace_call(ctx, op, made.get_operation());
    Ok(())
}

/// Fold a `kgen.call_param` of a requirement whose receiver's type closed at
/// a struct to the method call of its member, selected through the witness's
/// trait. An initializer's and a destroy's witness fold elsewhere.
fn fold_witness_call(
    ctx: &mut Context,
    call: CallParamOp,
    params: &ExportContext,
    declarations: &Declarations,
) -> Result<()> {
    let op = call.get_operation();
    let (Some(callee), Some(gap)) = (call.callee(ctx), call.gap(ctx)) else {
        return Ok(());
    };
    if !gap.receiver
        || is_destroy_requirement(&callee.witness_name)
        || calls_nested_body(&operand_ty(ctx, params, op, 0)?, declarations)
    {
        return Ok(());
    }
    let ty = export_type(ctx, params, callee.type_value)?;
    let Some(member) = witness_member(&ty, &callee.witness_name, declarations) else {
        return Ok(());
    };
    let requirement = MethodCallAttr {
        method: requirement_method(&callee.witness_name).to_string(),
        resolved: OptionalName::Some(callee.witness_name.clone()),
        refresult: gap.refresult,
        result_adapter: gap.result_adapter,
        recv_writes: gap.recv_writes,
        receiver_convention: gap.receiver_convention,
        param_decls: gap.param_decls,
        instantiated_args: gap.instantiated_args,
        spread: gap.spread,
        refined_bound: OptionalBound::import(Some(&MirRefinedBound::boxed(vec![
            callee.trait_symbol,
        ]))),
        param_args: gap.param_args,
    };
    if let Some(folded) = member_call(ctx, params, &requirement, member)? {
        let (operands, types) = (operands(ctx, op), result_types(ctx, op));
        let made = CallMethodOp::new(ctx, folded, operands, types);
        replace_call(ctx, op, made.get_operation());
    }
    Ok(())
}

/// Fold an operator through a bound to its member's dunder call, as a
/// struct's operator is one, when the member binds no compile-time
/// argument.
fn fold_operator_call(
    ctx: &mut Context,
    call: OperatorCallOp,
    params: &ExportContext,
    declarations: &Declarations,
) -> Result<()> {
    let op = call.get_operation();
    let Some(gap) = call.gap(ctx) else {
        return Ok(());
    };
    if !is_trait_dispatch_symbol(&gap.resolved) {
        return Ok(());
    }
    let receiver = operand_ty(ctx, params, op, 0)?;
    let Some((member, declaration)) =
        witness_member(receiver_value_ty(&receiver), &gap.resolved, declarations)
            .filter(|(_, declaration)| declaration.argument_binders().next().is_none())
    else {
        return Ok(());
    };
    let Some(method) = binary_operator(ctx, op).and_then(mojito_ast::ast::InfixOp::operator_method)
    else {
        edit::<OperatorCallAttr>(ctx, op, &ATTR_KEY_MOJITO_OPERATOR_CALL, |call| {
            call.resolved = member.to_string();
        });
        return Ok(());
    };
    let dunder = MethodCallAttr {
        method: method.to_string(),
        resolved: OptionalName::Some(member.to_string()),
        refresult: false,
        result_adapter: PayloadResultAdapter::Absent,
        recv_writes: false,
        receiver_convention: OptionalConvention::import(declaration.receiver_convention),
        param_decls: import_generator(ctx, &[], NoneType::get(ctx).into())?,
        instantiated_args: Vec::new(),
        spread: OptionalNumber::Absent,
        refined_bound: OptionalBound::Absent,
        param_args: Vec::new(),
    };
    let (operands, types) = (operands(ctx, op), result_types(ctx, op));
    let made = CallMethodOp::new(ctx, dunder, operands, types);
    replace_call(ctx, op, made.get_operation());
    Ok(())
}

/// Give the call `op` through a generic callable that callable's binders
/// ([`settle_contracts`]); any other op is left.
fn adopt_callee_binders(ctx: &Context, op: Ptr<Operation>, params: &ExportContext) -> Result<()> {
    if let Some(call) = Operation::get_op::<CallIndirectOp>(op, ctx) {
        let callee = operand_ty(ctx, params, op, 0)?;
        if let Some(mut gap) = call.gap(ctx)
            && let Some((decls, arguments)) = adopted_binders(
                ctx,
                params,
                Some(&callee),
                (gap.param_decls, &gap.param_args),
            )?
        {
            (gap.param_decls, gap.param_args) = (decls, arguments);
            call.set_gap(ctx, gap);
        }
        return Ok(());
    }
    let Some(gap) = Operation::get_op::<CallMethodOp>(op, ctx).and_then(|call| call.gap(ctx))
    else {
        return Ok(());
    };
    let OptionalName::Some(target) = &gap.resolved else {
        return Ok(());
    };
    let receiver = operand_ty(ctx, params, op, 0)?;
    if !calls_bound_callee(&receiver, &gap.method, target) {
        return Ok(());
    }
    if let Some((decls, arguments)) = adopted_binders(
        ctx,
        params,
        callable_contract_ty(receiver_value_ty(&receiver)),
        (gap.param_decls, &gap.param_args),
    )? {
        edit::<MethodCallAttr>(ctx, op, &ATTR_KEY_MOJITO_METHOD_CALL, |call| {
            (call.param_decls, call.param_args) = (decls, arguments);
        });
    }
    Ok(())
}

/// The binders of the generic callable `callee` and the call's `arguments`
/// named by them, in place of the contract `held` they are named by; `None`
/// for a callee that is no generic callable, or that binds another number of
/// arguments.
fn adopted_binders(
    ctx: &Context,
    params: &ExportContext,
    callee: Option<&Ty>,
    (held, arguments): (TypeHandle, &[PayloadParamArg]),
) -> Result<Option<(TypeHandle, Vec<PayloadParamArg>)>> {
    let Some(TyKind::GenericFunc(generic)) = callee.map(Ty::kind) else {
        return Ok(None);
    };
    let contract = contract_decls(ctx, params, held)?;
    if generic.argument_view().len() != ParamDecl::argument_view(&contract).len() {
        return Ok(None);
    }
    Ok(Some((
        import_generator(ctx, &generic.decls, NoneType::get(ctx).into())?,
        renamed_arguments(ctx, params, (&contract, &generic.decls), arguments)?,
    )))
}
