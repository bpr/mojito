//! The lifecycle sites of a generator a splice binding a callee's
//! parameters made concrete, named and lowered.
//!
//! Upstream's copy/move and destructor insertion leaves a witness call at
//! each lifecycle site of a type parameter's value, which
//! `inlineGeneratorCall`'s substitution of the callee's parameter
//! application makes concrete: the witness folds to its member's
//! `kgen.call`, or to the value for a trivial type. A lowered body keeps
//! such a site as a lifecycle op ([`crate::mojito::lifecycle`]), which
//! names nothing, so after a splice each site of a type that now names its
//! member is named and lowered, in these steps, each a walk of the
//! function's ops in MIR's order:
//!
//! 1. each `kgen.variant_create` names the `__moveinit__` of its payload,
//!    and each `mojito.call_method`'s result adapter the `__copyinit__` of
//!    the value it copies, as `name_constructors` names them;
//! 2. each `mojito.drop_reg` whose type names a destructor is its call
//!    ([`lower_drop`]), as `name_destructors` lowers it;
//! 3. each destroy through `Deinitable.__deinit__`'s witness at a closed
//!    type is its destructor's call, on the reference or on the element
//!    read through it, or `none`, as `lower_pointer_consumes` lowers the
//!    destroy the binding folds the call to ([`lower_destroy`], decided by
//!    [`destroy_lowering`] outside an instance);
//! 4. each `mojito.value_copy` and `mojito.value_move` whose type names its
//!    `__copyinit__` or `__moveinit__` is that constructor's call, the
//!    struct arguments it restates its compile-time arguments
//!    ([`constructor_call_arguments`]), a copy passing the source read
//!    before any copy is lowered ([`copy_source`]), as
//!    `lower_copies_and_moves` calls a generator's;
//! 5. every `kgen.call` passes the result slot its callee takes
//!    ([`pass_result_slot`]), as `pass_result_slots` gives one;
//! 6. each copy or move left that runs no code in any instance is the
//!    value itself ([`forwards_trivially`]).
//!
//! A call naming a struct over its own value, which the naming makes the
//! struct's copy, names a callee no declaration declares, which no
//! generator holds.

use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::value::Value;

use mojito_mir::mir::{
    ConsumeJudge, DestroyLowering, LifecycleSite, MirDeclarations, constructor_call_arguments,
    destroy_lowering, forwards_trivially,
};
use mojito_types::types::{Ty, TyArg, is_symbolic};

use crate::export::mir_ordered_ops;
use crate::fold::FoldAdaptor;
use crate::kgen::call::{CallOp, CallOpInterface, FuncSymbolAttr, RaiseEdgeInterface};
use crate::kgen::memory::GepIndex;
use crate::kgen::variant::VariantCreateOp;
use crate::mojito::call::{
    ATTR_KEY_MOJITO_METHOD_CALL, CallMethodOp, PayloadResultAdapter, optional_name,
};
use crate::mojito::lifecycle::{DropRegOp, ValueCopyOp, ValueMoveOp};
use crate::mojito::variant::{constructor, set_constructor};
use crate::rewriter::{PatternRewriter, nested_ops};
use crate::transforms::callees::{Callees, declared_signature};
use crate::transforms::lifecycle_calls::{
    CopySource, Destroy, copy_source, destroy_witness, forward, lower_copy, lower_destroy,
    lower_drop, lower_move,
};
use crate::transforms::lower_arg_conventions::pass_result_slot;
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::import_ty_args;

/// Name and lower every lifecycle site of the generator `function` a splice
/// made concrete.
///
/// It runs after an inliner's splices before elaboration. The values it
/// makes are named from `next` on, which it leaves past the last.
///
/// # Errors
///
/// A member no declaration declares, a site naming a constructor that does
/// not take the one value it copies or moves, or a type that does not
/// import.
pub fn name_spliced_lifecycles(
    ctx: &mut Context,
    function: Ptr<Operation>,
    (types, callees): (&TrivialTypes, &Callees),
    next: &mut Option<u32>,
) -> Result<()> {
    let constants = |_: &Context, _: Value| None;
    let mut rewriter =
        PatternRewriter::numbered_from(FoldAdaptor::new(types, callees, &constants), *next);
    let declarations = types.declarations();
    name_constructors(ctx, &rewriter, function, declarations)?;
    lower_drops(ctx, &mut rewriter, function, declarations)?;
    lower_destroys(ctx, &mut rewriter, (function, types), declarations)?;
    lower_copies_and_moves(ctx, &mut rewriter, function, declarations, Naming::ByType)?;
    pass_result_slots(ctx, &mut rewriter, function)?;
    forward_trivial_lifecycles(ctx, &rewriter, function, declarations);
    *next = rewriter.next_register();
    Ok(())
}

/// `lower-lit`'s copies and moves of the generator `function`, after its
/// memory is lowered, as MIR's `forward_trivial_copies_and_moves` lowers
/// them: each `mojito.value_copy` and `mojito.value_move` naming its
/// constructor is that constructor's call (steps 4 to 6 above, a site
/// naming one that takes no one value it copies or moves staying), then
/// each `kgen.call` passes the result slot its callee takes, and each
/// copy or move naming none that runs no code is the value itself.
/// Returns whether any changed.
///
/// # Errors
///
/// A member no declaration declares, or a type that does not import.
pub(crate) fn forward_trivial_copies_and_moves(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    function: Ptr<Operation>,
    declarations: &MirDeclarations,
) -> Result<bool> {
    let called = lower_copies_and_moves(ctx, rewriter, function, declarations, Naming::Carried)?;
    let passed = pass_result_slots(ctx, rewriter, function)?;
    let forwarded = forward_trivial_lifecycles(ctx, rewriter, function, declarations);
    Ok(called || passed || forwarded)
}

/// Give each `kgen.call` of `function`, in MIR's order, the result slot
/// its callee takes ([`pass_result_slot`]): whether any call passed or
/// dropped one, which adds the slot's ops.
pub(crate) fn pass_result_slots(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    function: Ptr<Operation>,
) -> Result<bool> {
    let before = nested_ops(ctx, function).len();
    for call in sites::<CallOp>(ctx, function) {
        let Some(signature) = call.callee(ctx).map(|callee| callee.signature) else {
            continue;
        };
        pass_result_slot(ctx, rewriter, call, signature)?;
    }
    Ok(nested_ops(ctx, function).len() != before)
}

/// The ops of `function` that are `O`s, in MIR's order.
fn sites<O: Op>(ctx: &Context, function: Ptr<Operation>) -> Vec<O> {
    mir_ordered_ops(ctx, function)
        .into_iter()
        .filter_map(|op| Operation::get_op::<O>(op, ctx))
        .collect()
}

/// The member `symbol` as a call's callee, typed by its declaration and
/// passing `arguments`.
fn member(
    ctx: &Context,
    declarations: &MirDeclarations,
    symbol: &str,
    arguments: &[TyArg],
) -> Result<FuncSymbolAttr> {
    let Some(signature) = declared_signature(ctx, declarations, symbol)? else {
        return pliron::input_err_noloc!(
            "a lifecycle site names `{symbol}`, which no declaration declares"
        );
    };
    Ok(FuncSymbolAttr {
        symbol: symbol.to_string(),
        arguments: import_ty_args(ctx, arguments)?,
        signature,
    })
}

/// Name the `__moveinit__` each `kgen.variant_create` of a known
/// alternative moves its payload in by, and the `__copyinit__` each
/// `mojito.call_method`'s result adapter copies its element by, as MIR's
/// `name_constructors` names them.
fn name_constructors(
    ctx: &Context,
    rewriter: &PatternRewriter<'_>,
    function: Ptr<Operation>,
    declarations: &MirDeclarations,
) -> Result<()> {
    for create in sites::<VariantCreateOp>(ctx, function) {
        if !matches!(create.index(ctx), Some(GepIndex::Known(_))) {
            continue;
        }
        let payload = create.get_operation().deref(ctx).get_operand(0);
        let named = rewriter.adaptor.ty(ctx, payload).and_then(|ty| {
            declarations
                .struct_member(&ty, "__moveinit__")
                .map(str::to_string)
        });
        if let Some(symbol) = named {
            let moved_by = member(ctx, declarations, &symbol, &[])?;
            set_constructor(ctx, create.get_operation(), Some(moved_by));
        }
    }
    for call in sites::<CallMethodOp>(ctx, function) {
        let Some(mut gap) = call.gap(ctx) else {
            continue;
        };
        if gap.result_adapter == PayloadResultAdapter::Absent {
            continue;
        }
        let copied = call
            .value_result(ctx)
            .and_then(|value| rewriter.adaptor.ty(ctx, value))
            .and_then(|ty| {
                declarations
                    .struct_member(&ty, "__copyinit__")
                    .map(str::to_string)
            });
        gap.result_adapter =
            PayloadResultAdapter::CopyIteratorReference(optional_name(copied.as_deref()));
        call.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_METHOD_CALL.clone(), gap);
    }
    Ok(())
}

/// Lower each `mojito.drop_reg` whose value's type names a destructor to
/// that destructor's call, as MIR's `name_destructors` names and
/// `lower_drops` lowers a dying register: the call passes no compile-time
/// argument.
fn lower_drops(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    function: Ptr<Operation>,
    declarations: &MirDeclarations,
) -> Result<()> {
    for drop in sites::<DropRegOp>(ctx, function) {
        let value = drop.get_operation().deref(ctx).get_operand(0);
        let named = rewriter
            .adaptor
            .ty(ctx, value)
            .and_then(|ty| declarations.destructor(&ty).map(str::to_string));
        let Some(destructor) = named else {
            continue;
        };
        let callee = member(ctx, declarations, &destructor, &[])?;
        lower_drop(ctx, rewriter, drop, callee)?;
    }
    Ok(())
}

/// Lower each destroy through `Deinitable.__deinit__`'s witness at a closed
/// type, as MIR's `lower_pointer_consumes` lowers the destroy its binding
/// folds the call to, outside an instance: the destructor's call, the
/// element read through the reference when it is register-passable, or
/// `none` when destroying it runs no code ([`destroy_lowering`]).
///
/// No mark tells a destroy the binding folded from another: a closed
/// type's destroy witness call the binding did not fold was left by
/// `lower-lit`, or by an earlier splice, under the same judge, which leaves
/// exactly the destroys this one leaves.
fn lower_destroys(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    (function, types): (Ptr<Operation>, &TrivialTypes),
    declarations: &MirDeclarations,
) -> Result<()> {
    let judge = ConsumeJudge {
        register_passable: &|ty| declarations.register_passable(ty),
        runs_no_code: &|ty| declarations.drop_runs_no_code(ty),
        instance: false,
        lowered: true,
    };
    for op in mir_ordered_ops(ctx, function) {
        let Some(call) = destroy_witness(ctx, op) else {
            continue;
        };
        let Some(witness) = call.callee(ctx) else {
            continue;
        };
        let element = types.export(ctx, witness.type_value)?;
        if is_symbolic(&element) {
            continue;
        }
        let destructor = declarations.destructor(&element);
        let reading = match destroy_lowering(&judge, &element, destructor) {
            DestroyLowering::CallReading => Some(true),
            DestroyLowering::CallThroughReference => Some(false),
            DestroyLowering::Nothing => None,
            DestroyLowering::WitnessCall => continue,
            lowering @ (DestroyLowering::ReadAndDrop | DestroyLowering::Stays) => {
                return input_err!(
                    op.deref(ctx).loc(),
                    "a destroy of `{element}` outside an instance lowers as {lowering:?}"
                );
            }
        };
        let destroy = match (reading, destructor) {
            (Some(reading), Some(destructor)) => Destroy::Call {
                destructor: member(ctx, declarations, destructor, &[])?,
                reading,
            },
            _ => Destroy::Nothing,
        };
        lower_destroy(ctx, rewriter, call, destroy)?;
    }
    Ok(())
}

/// How [`lower_copies_and_moves`] finds the constructor a site calls.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Naming {
    /// The `__copyinit__` or `__moveinit__` its result's type names, as
    /// MIR's `name_constructors` names a splice's sites; a site naming one
    /// that takes no one value it copies or moves is refused.
    ByType,
    /// The constructor the site carries, as `lower-lit` reads the sites the
    /// frontend and the memory lowering named; a site whose constructor
    /// takes no one value it copies or moves stays.
    Carried,
}

/// Lower each `mojito.value_copy` and `mojito.value_move` naming its
/// `__copyinit__` or `__moveinit__`, as `naming` finds it, to that
/// constructor's call, passing the struct arguments the constructor
/// restates, as MIR's `lower_copies_and_moves` lowers a generator's:
/// whether any was.
///
/// Each copy's source is read before any site is lowered, as MIR's walk
/// judges each copy by the instructions it was given.
fn lower_copies_and_moves(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    function: Ptr<Operation>,
    declarations: &MirDeclarations,
    naming: Naming,
) -> Result<bool> {
    let mut named = Vec::new();
    for op in mir_ordered_ops(ctx, function) {
        let name = if Operation::is_op::<ValueCopyOp>(op, ctx) {
            "__copyinit__"
        } else if Operation::is_op::<ValueMoveOp>(op, ctx) {
            "__moveinit__"
        } else {
            continue;
        };
        let (value, result) = operand_and_result(ctx, op);
        let constructor = match naming {
            Naming::ByType => rewriter
                .adaptor
                .ty(ctx, result)
                .and_then(|ty| declarations.struct_member(&ty, name).map(str::to_string)),
            Naming::Carried => constructor(ctx, op).map(|member| member.symbol),
        };
        let Some(constructor) = constructor else {
            continue;
        };
        let arguments = rewriter.adaptor.ty(ctx, value).and_then(|ty| {
            constructor_call_arguments(
                &constructor,
                &|symbol| declarations.function(symbol),
                &ty,
                true,
            )
        });
        let Some(arguments) = arguments else {
            if naming == Naming::Carried {
                continue;
            }
            return input_err!(
                op.deref(ctx).loc(),
                "`{}` names `{constructor}`, which takes no one value it copies or moves",
                Operation::get_opid(op, ctx)
            );
        };
        let callee = member(ctx, declarations, &constructor, &arguments)?;
        let site = match Operation::get_op::<ValueCopyOp>(op, ctx) {
            Some(copy) => Named::Copy(copy, copy_source(ctx, rewriter, copy)),
            None => match Operation::get_op::<ValueMoveOp>(op, ctx) {
                Some(moved) => Named::Move(moved),
                None => continue,
            },
        };
        named.push((site, callee));
    }
    let lowered = !named.is_empty();
    for (site, callee) in named {
        match site {
            Named::Copy(copy, source) => {
                lower_copy(ctx, rewriter, copy, callee, source)?;
            }
            Named::Move(moved) => {
                lower_move(ctx, rewriter, moved, callee);
            }
        }
    }
    Ok(lowered)
}

/// Forward each `mojito.value_copy` and `mojito.value_move` left naming
/// no constructor that runs no code in any instance of its type, as MIR's
/// `forward_trivial_lifecycles` does: whether any was.
fn forward_trivial_lifecycles(
    ctx: &mut Context,
    rewriter: &PatternRewriter<'_>,
    function: Ptr<Operation>,
    declarations: &MirDeclarations,
) -> bool {
    let forwarded: Vec<Ptr<Operation>> = mir_ordered_ops(ctx, function)
        .into_iter()
        .filter(|&op| {
            if constructor(ctx, op).is_some() {
                return false;
            }
            let site = if Operation::is_op::<ValueCopyOp>(op, ctx) {
                LifecycleSite::Copy
            } else if Operation::is_op::<ValueMoveOp>(op, ctx) {
                LifecycleSite::Move
            } else {
                return false;
            };
            let (value, result) = operand_and_result(ctx, op);
            let ty = |value: Value| -> Option<Ty> { rewriter.adaptor.ty(ctx, value) };
            ty(result).zip(ty(value)).is_some_and(|(dest, value)| {
                forwards_trivially(site, (&dest, &value), declarations)
            })
        })
        .collect();
    let any = !forwarded.is_empty();
    for op in forwarded {
        forward(ctx, op);
    }
    any
}

/// The one operand and the one result of the lifecycle op `op`.
fn operand_and_result(ctx: &Context, op: Ptr<Operation>) -> (Value, Value) {
    let operation = op.deref(ctx);
    (operation.get_operand(0), operation.get_result(0))
}

/// A copy or move [`lower_copies_and_moves`] lowers, with the source a
/// copy's call passes.
enum Named {
    Copy(ValueCopyOp, CopySource),
    Move(ValueMoveOp),
}
