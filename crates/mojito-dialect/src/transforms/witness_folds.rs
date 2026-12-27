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

use mojito_symbol::symbol::{
    is_callable_contract_dispatch, is_trait_dispatch_symbol, requirement_method,
};

use crate::call_contract::{
    bound_callee, calls_bound_callee, declared_binders, inflated_callee, no_binders,
};
use crate::consumes::is_destroy_requirement;
use crate::export::{binary_operator, ordered_ops};
use crate::instantiation::witness_instantiation;
use crate::kgen::call::{CallIndirectOp, CallOp, CallParamOp, FuncSymbolAttr};
use crate::kgen::declared_params::DeclaredParams;
use crate::kgen::module::Callee;
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::kgen::types::{FuncType, GeneratorType};
use crate::lit::type_decl_info::parameter_bounds;
use crate::mojito::OptionalName;
use crate::mojito::call::{
    ATTR_KEY_MOJITO_METHOD_CALL, CallAttr, CallMethodOp, MethodCallAttr, OptionalBound,
    OptionalConvention, PayloadParamArg, PayloadResultAdapter,
};
use crate::mojito::scalar::{ATTR_KEY_MOJITO_OPERATOR_CALL, OperatorCallAttr, OperatorCallOp};
use crate::mojito::slot::referent;
use crate::rewriter::{nested_ops, operands};
use crate::transforms::method_calls::{replace_call, result_types};
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::{PayloadTyArg, dyn_cast, isa};
use crate::value::RefinedBound;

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
/// A bound that does not read
/// ([`KgenModule::call_requirement`](crate::kgen::module::KgenModule::call_requirement)).
pub fn record_selecting_bounds(
    ctx: &Context,
    instance: Ptr<Operation>,
    types: &TrivialTypes,
) -> Result<()> {
    for op in nested_ops(ctx, instance) {
        let Some((target, OptionalBound::Absent)) = selection(ctx, op) else {
            continue;
        };
        let receiver = operand_type(ctx, op, 0);
        if types
            .module()
            .call_requirement(ctx, &target, Some(receiver), None)?
            .is_some()
            && let Some(bounds) = parameter_bounds(ctx, referent(ctx, receiver).unwrap_or(receiver))
        {
            let bound = RefinedBound::boxed(bounds);
            set_refined_bound(ctx, op, &OptionalBound::import(Some(&bound)));
        }
    }
    Ok(())
}

/// Fold each witness lookup the substitution closed in `instance`, in source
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
    types: &TrivialTypes,
) -> Result<()> {
    for op in ordered_ops(ctx, instance) {
        if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
            fold_method_call(ctx, call, types)?;
        } else if let Some(call) = Operation::get_op::<CallParamOp>(op, ctx) {
            fold_witness_call(ctx, call, types)?;
        } else if let Some(call) = Operation::get_op::<OperatorCallOp>(op, ctx) {
            fold_operator_call(ctx, call, types)?;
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
    types: &TrivialTypes,
) -> Result<()> {
    for op in nested_ops(ctx, instance) {
        if let Some((target, OptionalBound::Some(_))) = selection(ctx, op) {
            let receiver = operand_type(ctx, op, 0);
            let forgotten = !is_trait_dispatch_symbol(&target)
                || types
                    .module()
                    .call_requirement(ctx, &target, Some(receiver), None)?
                    .is_some();
            if forgotten {
                set_refined_bound(ctx, op, &OptionalBound::Absent);
            }
        }
        adopt_callee_binders(ctx, op)?;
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

/// The type of `op`'s operand `index`.
fn operand_type(ctx: &Context, op: Ptr<Operation>, index: usize) -> TypeHandle {
    op.deref(ctx).get_operand(index).get_type(ctx)
}

/// The `!kgen.generator` a call's `param_decls`, or a callee's signature,
/// is.
fn generator_of(ctx: &Context, handle: TypeHandle) -> Result<GeneratorType> {
    match dyn_cast::<GeneratorType>(ctx, handle) {
        Some(generator) => Ok(generator.clone()),
        None => input_err_noloc!("a call's parameter declarations are a `!kgen.generator`"),
    }
}

/// How many parameters `generator` declares a call binds by position.
fn argument_count(ctx: &Context, generator: &GeneratorType) -> usize {
    DeclaredParams::new(ctx, generator)
        .arguments_params()
        .count()
}

/// `arguments`, each naming a parameter of the requirement declaring
/// `contract`, named by the parameter of the callee declaring `decls` that
/// the call binds in its place.
///
/// The requirement's parameters are the callee's last ones: a member
/// declares its struct's before its own.
fn renamed_arguments(
    ctx: &Context,
    (contract, decls): (&GeneratorType, &GeneratorType),
    arguments: &[PayloadParamArg],
) -> Vec<PayloadParamArg> {
    let names = |generator: &GeneratorType| -> Vec<String> {
        DeclaredParams::new(ctx, generator)
            .arguments_params()
            .map(|param| param.pog.name.trim_start_matches('*').to_string())
            .collect()
    };
    let (contract, decls) = (names(contract), names(decls));
    let own = &decls[decls.len().saturating_sub(contract.len())..];
    let renamed = |name: &str| {
        let position = contract.iter().position(|declared| declared == name)?;
        own.get(position).cloned()
    };
    arguments
        .iter()
        .map(|argument| {
            let name = match &argument.name {
                OptionalName::Some(name) => renamed(name).map(OptionalName::Some),
                OptionalName::Absent => None,
            };
            PayloadParamArg {
                name: name.unwrap_or_else(|| argument.name.clone()),
                ..argument.clone()
            }
        })
        .collect()
}

/// Whether `receiver` is an inflated function type whose callee is a nested
/// body, whose call keeps the dispatch.
fn calls_nested_body(ctx: &Context, receiver: TypeHandle, types: &TrivialTypes) -> Result<bool> {
    let Some((callee, _)) = inflated_callee(ctx, receiver) else {
        return Ok(false);
    };
    let declaration = types.module().declaration(ctx, &callee)?;
    Ok(declaration.is_some_and(|declaration| declaration.enclosing.is_some()))
}

/// The member `receiver`'s witness table records for the dispatch symbol
/// `requirement`, as its symbol and the callee it names; `None` for any
/// other target.
///
/// A `def(...)` bound spelled over the callee's binders names its
/// requirement under a signature the struct's table never spells: its
/// conformance answers it.
fn witness_member<'d>(
    ctx: &Context,
    receiver: TypeHandle,
    requirement: &str,
    types: &'d TrivialTypes,
) -> Result<Option<(String, &'d Callee)>> {
    if !is_trait_dispatch_symbol(requirement) {
        return Ok(None);
    }
    let symbols = types.module();
    let member = symbols.witness(ctx, receiver, requirement).or_else(|| {
        is_callable_contract_dispatch(requirement)
            .then(|| symbols.callable_witness(ctx, receiver))
            .flatten()
    });
    let Some(member) = member else {
        return Ok(None);
    };
    let callee = symbols.callee(ctx, &member)?;
    Ok(callee.map(|callee| (member, callee)))
}

/// The gap of a call of `member`, so `callee`, in place of the call `gap` of the requirement it witnesses; `None` where the call's result or
/// compile-time arguments do not bind the member.
///
/// An iteration step copies its element out of a reference the member
/// returns: one that returns the element itself needs no adapter.
fn member_call(
    ctx: &Context,
    gap: &MethodCallAttr,
    (member, callee): (String, &Callee),
) -> Result<Option<MethodCallAttr>> {
    let declaration = &callee.declaration;
    let adapted = matches!(
        gap.result_adapter,
        PayloadResultAdapter::CopyIteratorReference(_)
    );
    let returns_alike = if adapted {
        !gap.refresult
    } else {
        declaration.returns_reference == gap.refresult
    };
    let contract = generator_of(ctx, gap.param_decls)?;
    let witness = generator_of(ctx, callee.signature)?;
    if !returns_alike || argument_count(ctx, &witness) != argument_count(ctx, &contract) {
        return Ok(None);
    }
    let Some(instantiated_args) =
        witness_instantiation(&contract, &witness, &gap.instantiated_args)
    else {
        return Ok(None);
    };
    let mut call = MethodCallAttr {
        resolved: OptionalName::Some(member),
        param_decls: declared_binders(ctx, &witness),
        instantiated_args,
        param_args: renamed_arguments(ctx, (&contract, &witness), &gap.param_args),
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
fn fold_method_call(ctx: &mut Context, call: CallMethodOp, types: &TrivialTypes) -> Result<()> {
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
    let receiver = operand_type(ctx, op, 0);
    if calls_nested_body(ctx, receiver, types)? {
        return Ok(());
    }
    if gap.method == "__call__"
        && is_callable_contract_dispatch(target)
        && let Some(callee) = inflated_callee(ctx, receiver)
    {
        return call_inflated(ctx, call, &gap, callee, types);
    }
    if let Some(member) = witness_member(ctx, receiver, target, types)?
        && let Some(folded) = member_call(ctx, &gap, member)?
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
    (symbol, applied): (String, Vec<PayloadTyArg>),
    types: &TrivialTypes,
) -> Result<()> {
    let op = call.get_operation();
    let Some(&Callee { signature, .. }) = types.module().callee(ctx, &symbol)? else {
        return input_err_noloc!(
            "an inflated function type's callee `{symbol}` is declared by nothing"
        );
    };
    let contract = generator_of(ctx, gap.param_decls)?;
    let declared = generator_of(ctx, signature)?;
    let mut arguments = applied;
    arguments.extend(gap.instantiated_args.iter().cloned());
    let callee = FuncSymbolAttr {
        symbol,
        arguments,
        signature,
    };
    let direct = CallAttr {
        receiver: OptionalType::Absent,
        spread: gap.spread.clone(),
        param_args: renamed_arguments(ctx, (&contract, &declared), &gap.param_args),
    };
    let (arguments, types) = (operands(ctx, op).split_off(1), result_types(ctx, op));
    let made = CallOp::new(ctx, callee, direct, arguments, types);
    replace_call(ctx, op, made.get_operation());
    Ok(())
}

/// Fold a `kgen.call_param` of a requirement whose receiver's type closed at
/// a struct to the method call of its member, selected through the witness's
/// trait. An initializer's and a destroy's witness fold elsewhere.
fn fold_witness_call(ctx: &mut Context, call: CallParamOp, types: &TrivialTypes) -> Result<()> {
    let op = call.get_operation();
    let (Some(callee), Some(gap)) = (call.callee(ctx), call.gap(ctx)) else {
        return Ok(());
    };
    if !gap.receiver
        || is_destroy_requirement(&callee.witness_name)
        || calls_nested_body(ctx, operand_type(ctx, op, 0), types)?
    {
        return Ok(());
    }
    let Some(member) = witness_member(ctx, callee.type_value, &callee.witness_name, types)? else {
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
        refined_bound: OptionalBound::import(Some(&RefinedBound::boxed(vec![callee.trait_symbol]))),
        param_args: gap.param_args,
    };
    if let Some(folded) = member_call(ctx, &requirement, member)? {
        let (operands, types) = (operands(ctx, op), result_types(ctx, op));
        let made = CallMethodOp::new(ctx, folded, operands, types);
        replace_call(ctx, op, made.get_operation());
    }
    Ok(())
}

/// Fold an operator through a bound to its member's dunder call, as a
/// struct's operator is one, when the member binds no compile-time
/// argument.
fn fold_operator_call(ctx: &mut Context, call: OperatorCallOp, types: &TrivialTypes) -> Result<()> {
    let op = call.get_operation();
    let Some(gap) = call.gap(ctx) else {
        return Ok(());
    };
    if !is_trait_dispatch_symbol(&gap.resolved) {
        return Ok(());
    }
    let Some((member, callee)) =
        witness_member(ctx, operand_type(ctx, op, 0), &gap.resolved, types)?
    else {
        return Ok(());
    };
    if argument_count(ctx, &generator_of(ctx, callee.signature)?) != 0 {
        return Ok(());
    }
    let Some(method) = binary_operator(ctx, op).and_then(mojito_ast::ast::InfixOp::operator_method)
    else {
        edit::<OperatorCallAttr>(ctx, op, &ATTR_KEY_MOJITO_OPERATOR_CALL, |call| {
            call.resolved = member;
        });
        return Ok(());
    };
    let dunder = MethodCallAttr {
        method: method.to_string(),
        resolved: OptionalName::Some(member),
        refresult: false,
        result_adapter: PayloadResultAdapter::Absent,
        recv_writes: false,
        receiver_convention: OptionalConvention::import(callee.declaration.receiver_convention),
        param_decls: no_binders(ctx),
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
fn adopt_callee_binders(ctx: &Context, op: Ptr<Operation>) -> Result<()> {
    if let Some(call) = Operation::get_op::<CallIndirectOp>(op, ctx) {
        let callee = operand_type(ctx, op, 0);
        if let Some(mut gap) = call.gap(ctx)
            && let Some((decls, arguments)) =
                adopted_binders(ctx, callee, (gap.param_decls, &gap.param_args))?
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
    let receiver = operand_type(ctx, op, 0);
    if !calls_bound_callee(ctx, receiver, &gap.method, target) {
        return Ok(());
    }
    if let Some(bound) = bound_callee(ctx, receiver)
        && let Some((decls, arguments)) =
            adopted_binders(ctx, bound, (gap.param_decls, &gap.param_args))?
    {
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
    callee: TypeHandle,
    (held, arguments): (TypeHandle, &[PayloadParamArg]),
) -> Result<Option<(TypeHandle, Vec<PayloadParamArg>)>> {
    let Some(generic) =
        dyn_cast::<GeneratorType>(ctx, callee).filter(|generic| isa::<FuncType>(ctx, generic.body))
    else {
        return Ok(None);
    };
    let contract = generator_of(ctx, held)?;
    Ok(
        (argument_count(ctx, &generic) == argument_count(ctx, &contract)).then(|| {
            (
                declared_binders(ctx, &generic),
                renamed_arguments(ctx, (&contract, &generic), arguments),
            )
        }),
    )
}
