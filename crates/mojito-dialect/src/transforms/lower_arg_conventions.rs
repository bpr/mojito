//! `lower-arg-conventions`: upstream's `LowerArgConventions`
//! (`LowerArgConventions.cpp`), nested on each `kgen.func`.
//!
//! Upstream runs it straight after the elaborator's symbol passes. Its
//! callee half (`lowerFuncOp`) runs first, then its caller half, as
//! `LowerArgConventionsPass::runOnOperation` orders them.
//!
//! The callee half rebinds each entry block argument a body lowered before
//! the elaborator instantiated it binds as its generator did, not as the
//! instance does ([`entry_rebinding`]). An address the instance passes by
//! value becomes the value, which the entry stores into a fresh
//! `pop.stack_allocation` that stands for the old argument (upstream's
//! `applyPointerTransform`); a value the instance passes by address becomes
//! the address, which the entry loads the old argument from
//! (`applyValueTransform`). The function's `funcTypeGenerator` then types
//! its new arguments. Each prologue op sits at the location of the old
//! argument's first user that has one, as MIR places it
//! ([`mojito_mir::mir::rebind_entry_registers`]).
//!
//! At each `kgen.call` and `kgen.call_indirect`, an argument passing a
//! `!lit.ref` where the instance's callee takes the parameter by value
//! (upstream's `imm_mem` lowered to `imm`, a `read x: T` at `T = Int`) is
//! loaded through with a `pop.load`, as is a `deinit` receiver the instance
//! makes register-passable. Then each owned argument of a type kept in
//! memory is stored into a temporary of its own, whose address it passes,
//! and whose lifetime ends after the call (upstream's `owned_in_mem`).
//!
//! Which arguments are MIR's rule, read from the arguments' types and, at
//! a `kgen.call`, the callee's declaration ([`loaded_call_operands`] and
//! [`spilled_call_operands`]), at a `kgen.call_indirect` that spreads no
//! pack, the callee value's function type
//! ([`loaded_indirect_call_operands`] and
//! [`spilled_indirect_call_operands`]). A call through a function value
//! keeps the template's form of each argument after elaboration, a `read`
//! of a type parameter passed by reference, which a later fold carries to
//! the direct call of a known callee. Every rebound argument comes before
//! every load, and every load before every temporary, function wide, in
//! the order of the calls, as MIR's walks mint their registers. Every op
//! made at a call is at the call's location, and each value it makes has
//! the span of the argument it stands in for.
//!
//! A method op or a witness call is never left after elaboration, so only
//! the two call ops are read.

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::IsTerminatorInterface;
use pliron::context::{Context, Ptr};
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::location::Location;
use pliron::op::{Op, op_impls};
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_mir::mir::{
    EntryRebinding, entry_parameter_ty, entry_rebinding, loaded_call_operands,
    loaded_indirect_call_operands, parameter_bindings_of, spilled_call_operands,
    spilled_indirect_call_operands,
};
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind};

use super::callees::Callees;
use super::run_folding;
use super::trivial_types::TrivialTypes;
use crate::fold::FoldAdaptor;
use crate::hlcf::ops::IfOp;
use crate::kgen::call::{
    CallIndirectOp, CallOp, CallOpInterface, CallOperands, FuncSymbolAttr, RaiseEdgeInterface,
};
use crate::kgen::decl::passes_byref_result;
use crate::kgen::ops::{FuncOp, Signature};
use crate::kgen::pog::OptionalType;
use crate::kgen::types::NoneType;
use crate::mojito::call::{CallAttr, spread_position};
use crate::mojito::constant::SourceSitesAttr;
use crate::mojito::memory::PointerConvertOp;
use crate::pop::memory::{
    LoadOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp, StackAllocationOp, StoreOp,
    address_element,
};
use crate::rewriter::{PatternRewriter, arguments, nested_ops, operands, remove_arguments};
use crate::types::{import_type, read};

/// The pass's name, upstream's flag spelling.
pub const PASS_NAME: &str = "lower-arg-conventions";

/// `lower-arg-conventions` over one function op of a `builtin.module`.
#[derive(Debug, Default, Clone, Copy)]
pub struct LowerArgConventionsPass;

impl Pass for LowerArgConventionsPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        run_folding(PASS_NAME, op, ctx, analyses, |ctx, types, callees| {
            lower(ctx, op, types, callees)
        })
    }
}

/// Retype the `kgen.call` `call` by the `signature` of the instance it
/// calls, giving it the result slot that signature takes.
///
/// This is the caller's half of `LowerArgConventions` the elaborator runs
/// at each call, as MIR's `pass_result_slots` rewrites a call by its
/// concrete callee.
///
/// A call passing no slot to a callee that takes one passes a fresh
/// `pop.stack_allocation`, whose value it loads after the call, past the
/// `hlcf.if` deciding a raising call's flag, its value result `None`. A
/// call passing a slot to a callee returning its value stores the value
/// into the slot instead. The slot and the call's new value are named in
/// that order, after the registers `rewriter` mints, each with the span of
/// the value it stands beside; every op made is at the call's location.
///
/// # Errors
///
/// When a slot's type does not import.
pub fn pass_result_slot(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    call: CallOp,
    signature: TypeHandle,
) -> Result<()> {
    let (Some(mut callee), Some(gap), Some(operands)) =
        (call.callee(ctx), call.gap(ctx), call.call_operands(ctx))
    else {
        return Ok(());
    };
    callee.signature = signature;
    let value = call.value_result(ctx);
    let returns_none =
        value.is_none_or(|value| read::<NoneType>(ctx, value.get_type(ctx)).is_some());
    match (
        passes_byref_result(ctx, signature),
        operands.result_slot,
        value,
    ) {
        (true, None, Some(value)) if !returns_none => {
            pass_slot(ctx, rewriter, call, (callee, gap), operands, value)
        }
        (false, Some(slot), Some(value)) => {
            return_value(ctx, rewriter, call, (callee, gap), operands, (slot, value));
            Ok(())
        }
        _ => {
            call.set_callee(ctx, callee, gap);
            Ok(())
        }
    }
}

/// Rebind `function`'s entry arguments as its instance binds them, then
/// lower the arguments of each `kgen.call` and `kgen.call_indirect` of it;
/// returns whether any changed.
fn lower(
    ctx: &mut Context,
    function: Ptr<Operation>,
    types: &TrivialTypes,
    callees: &Callees,
) -> Result<bool> {
    let constants = |_: &Context, _: Value| None;
    let adaptor = FoldAdaptor::new(types, callees, &constants);
    let mut rewriter = PatternRewriter::new(ctx, function, adaptor);
    let mut changed = rebind_arguments(ctx, &mut rewriter, function, types)?;
    let calls: Vec<LoweredCall> = nested_ops(ctx, function)
        .into_iter()
        .filter_map(|op| LoweredCall::of(ctx, op))
        .collect();
    for &call in &calls {
        for operand in call.operands_by(ctx, &rewriter, types, Half::Load)? {
            changed |= load_argument(ctx, &mut rewriter, call.op(), operand);
        }
    }
    for &call in &calls {
        let spilled = call.operands_by(ctx, &rewriter, types, Half::Spill)?;
        if spilled.is_empty() {
            continue;
        }
        let op = call.op();
        let mut temporaries = Vec::with_capacity(spilled.len());
        for operand in spilled {
            temporaries.push(spill_argument(ctx, &mut rewriter, op, operand, types)?);
        }
        let end = StackAllocLifetimeEndOp::new(ctx, temporaries).get_operation();
        rewriter.locate_at(ctx, op, end);
        end.insert_after(ctx, op);
        changed = true;
    }
    Ok(changed)
}

/// The callee half: rebind each argument of `function`'s entry block that
/// does not hold its parameter as the instance binds it
/// ([`entry_rebinding`]), in order; returns whether one was.
///
/// The new argument takes the old one's position and a register of its
/// own, without a span. The op standing for the old argument takes its
/// name and span.
fn rebind_arguments(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    function: Ptr<Operation>,
    types: &TrivialTypes,
) -> Result<bool> {
    let Some(func) = Operation::get_op::<FuncOp>(function, ctx) else {
        return Ok(false);
    };
    let symbol = Signature::of(ctx, function)?.symbol;
    let Some(callee) = rewriter.adaptor.callee(ctx, &symbol)? else {
        return Ok(false);
    };
    let signature = mojito_mir::mir::Signature::of(Some(&callee.declaration));
    let block = func.body(ctx);
    let old = arguments(ctx, block);
    let entry_tys: Vec<Option<Ty>> = old
        .iter()
        .map(|argument| rewriter.adaptor.ty(ctx, *argument))
        .collect();
    let params: Vec<Option<Ty>> = (0..old.len())
        .map(|slot| {
            signature.param_ty_with(slot, |slot| {
                entry_tys
                    .get(slot)?
                    .as_ref()
                    .map(|ty| entry_parameter_ty(ty).clone())
            })
        })
        .collect();
    let bindings = parameter_bindings_of(signature, &params, types.declarations());
    let rebound: Vec<(usize, EntryRebinding, Location)> = bindings
        .into_iter()
        .enumerate()
        .filter_map(|(position, binding)| {
            let entry = entry_tys[position].as_ref()?;
            let rebinding = entry_rebinding(entry, params[position].as_ref()?, binding)?;
            let own = first_use_location(ctx, rewriter, function, old[position]);
            Some((position, rebinding, own))
        })
        .collect();
    if rebound.is_empty() {
        return Ok(false);
    }
    let Some(first) = block.deref(ctx).get_head() else {
        return Ok(false);
    };
    for (position, rebinding, own) in rebound {
        let argument = old[position];
        let made = match rebinding {
            EntryRebinding::Store { value } => {
                let value = import_type(ctx, &value)?;
                let new = new_argument(ctx, rewriter, block, position, value);
                let allocation =
                    StackAllocationOp::new(ctx, argument.get_type(ctx)).get_operation();
                let address = allocation.deref(ctx).get_result(0);
                let store = StoreOp::new(ctx, new, address).get_operation();
                rewriter.replace_value_at(ctx, &own, argument, allocation);
                rewriter.locate_own(ctx, &own, store);
                vec![allocation, store]
            }
            EntryRebinding::Load { pointer } => {
                let pointer = import_type(ctx, &pointer)?;
                let new = new_argument(ctx, rewriter, block, position, pointer);
                let load = LoadOp::new(ctx, new, argument.get_type(ctx)).get_operation();
                rewriter.replace_value_at(ctx, &own, argument, load);
                vec![load]
            }
        };
        for op in made {
            op.insert_before(ctx, first);
        }
        remove_arguments(ctx, block, &[position]);
    }
    func.retype_arguments(ctx)?;
    Ok(true)
}

/// A new argument of `ty` to `block`, after its argument `position`, named
/// as the rewriter names what it makes.
fn new_argument(
    ctx: &Context,
    rewriter: &mut PatternRewriter<'_>,
    block: Ptr<BasicBlock>,
    position: usize,
    ty: TypeHandle,
) -> Value {
    BasicBlock::insert_argument(block, ctx, position + 1, ty);
    let new = block.deref(ctx).get_argument(position + 1);
    rewriter.adopt_argument(ctx, new);
    new
}

/// The own location of the first op of `function`, in preorder, that reads
/// `value` and has one, as MIR places an entry's prologue op at its
/// register's first use; unknown when none does. A terminator, which MIR
/// holds apart from its ops, is not read.
fn first_use_location(
    ctx: &Context,
    rewriter: &PatternRewriter<'_>,
    function: Ptr<Operation>,
    value: Value,
) -> Location {
    nested_ops(ctx, function)
        .into_iter()
        .filter(|op| {
            !op_impls::<dyn IsTerminatorInterface>(&*Operation::get_op_dyn(*op, ctx))
                && operands(ctx, *op).contains(&value)
        })
        .map(|op| rewriter.own_location(ctx, op))
        .find(|own| *own != Location::Unknown)
        .unwrap_or(Location::Unknown)
}

/// Which half of the caller's rewrite a rule picks arguments for.
#[derive(Clone, Copy)]
enum Half {
    /// The arguments loaded through the reference they pass.
    Load,
    /// The owned arguments stored into a temporary of their own.
    Spill,
}

/// A call whose arguments the caller half rewrites: a `kgen.call`, by its
/// callee's declaration, or a `kgen.call_indirect`, by its callee value's
/// function type, as MIR's pass reads a `call` and a `call.indirect`.
#[derive(Clone, Copy)]
enum LoweredCall {
    Direct(CallOp),
    Indirect(CallIndirectOp),
}

impl LoweredCall {
    /// `op` as a call the caller half rewrites.
    fn of(ctx: &Context, op: Ptr<Operation>) -> Option<Self> {
        Operation::get_op::<CallOp>(op, ctx)
            .map(Self::Direct)
            .or_else(|| Operation::get_op::<CallIndirectOp>(op, ctx).map(Self::Indirect))
    }

    fn op(self) -> Ptr<Operation> {
        match self {
            Self::Direct(call) => call.get_operation(),
            Self::Indirect(call) => call.get_operation(),
        }
    }

    /// The operands MIR's rule for `half` picks among the call's
    /// arguments, in its order, as indices among the op's operands; none
    /// for a callee the module does not declare, or an indirect call that
    /// spreads a pack.
    fn operands_by(
        self,
        ctx: &Context,
        rewriter: &PatternRewriter<'_>,
        types: &TrivialTypes,
        half: Half,
    ) -> Result<Vec<usize>> {
        let declarations = types.declarations();
        let argument_tys = |arguments: Vec<Value>| {
            arguments
                .into_iter()
                .map(|argument| rewriter.adaptor.ty(ctx, argument))
                .collect::<Option<Vec<Ty>>>()
        };
        match self {
            Self::Direct(call) => {
                let (Some(symbol), Some(gap)) = (call.callee(ctx), call.gap(ctx)) else {
                    return Ok(Vec::new());
                };
                let Some(callee) = rewriter.adaptor.callee(ctx, &symbol.symbol)? else {
                    return Ok(Vec::new());
                };
                let Some(operand_tys) = argument_tys(call.arguments(ctx)) else {
                    return Ok(Vec::new());
                };
                let rule = match half {
                    Half::Load => loaded_call_operands,
                    Half::Spill => spilled_call_operands,
                };
                let spread = spread_position(&gap.spread);
                Ok(rule(
                    &callee.declaration,
                    &operand_tys,
                    spread,
                    declarations,
                ))
            }
            Self::Indirect(call) => {
                let (Some(gap), Some(operands)) = (call.gap(ctx), call.call_operands(ctx)) else {
                    return Ok(Vec::new());
                };
                let contract = match gap.instantiated_contract {
                    OptionalType::Some(contract) => types.export(ctx, contract).ok(),
                    OptionalType::Absent => operands
                        .leading
                        .and_then(|callee| rewriter.adaptor.ty(ctx, callee)),
                };
                let (Some(contract), None) = (contract, spread_position(&gap.spread)) else {
                    return Ok(Vec::new());
                };
                let Some(operand_tys) = argument_tys(operands.arguments) else {
                    return Ok(Vec::new());
                };
                let rule = match half {
                    Half::Load => loaded_indirect_call_operands,
                    Half::Spill => spilled_indirect_call_operands,
                };
                let leading = call.leading_operands(ctx);
                Ok(rule(&contract, &operand_tys, declarations)
                    .into_iter()
                    .map(|position| leading + position)
                    .collect())
            }
        }
    }
}

/// Load the call `op`'s operand `position` through the reference it
/// passes, and pass the value loaded instead; returns whether it was a
/// reference.
fn load_argument(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    op: Ptr<Operation>,
    position: usize,
) -> bool {
    let reference = op.deref(ctx).get_operand(position);
    let Some(referent) = address_element(ctx, reference.get_type(ctx)) else {
        return false;
    };
    let made = LoadOp::new(ctx, reference, referent).get_operation();
    let loaded = rewriter.define_like(ctx, op, made, reference);
    made.insert_before(ctx, op);
    Operation::replace_operand(op, ctx, position, loaded);
    true
}

/// Store the call `op`'s operand `position` into a temporary of its own,
/// and pass a mutable reference to it instead; returns the temporary, whose
/// lifetime the call ends.
///
/// The reference is named before the temporary, as MIR mints its register
/// first.
fn spill_argument(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    op: Ptr<Operation>,
    position: usize,
    types: &TrivialTypes,
) -> Result<Value> {
    let value = op.deref(ctx).get_operand(position);
    let ty = types.export(ctx, value.get_type(ctx))?;
    let reference = Ty::from(TyKind::Ref(RefTy {
        referent: ty.clone(),
        origin: Origin::Untracked { mutable: true },
        mutability: Mutability::Mutable,
        address_space: AddressSpaceSlot::GENERIC,
    }));
    let reference = import_type(ctx, &reference)?;
    let pointer = import_type(ctx, &Ty::kgen_pointer(ty, AddressSpaceSlot::GENERIC))?;
    let allocation = StackAllocationOp::new(ctx, pointer).get_operation();
    let address = allocation.deref(ctx).get_result(0);
    let convert = PointerConvertOp::new(ctx, address, reference).get_operation();
    let passed = rewriter.define_like(ctx, op, convert, value);
    rewriter.define_like(ctx, op, allocation, value);
    let start = StackAllocLifetimeStartOp::new(ctx, vec![address]).get_operation();
    rewriter.locate_at(ctx, op, start);
    let store = StoreOp::new(ctx, value, address).get_operation();
    rewriter.locate_at(ctx, op, store);
    for made in [allocation, start, store, convert] {
        made.insert_before(ctx, op);
    }
    Operation::replace_operand(op, ctx, position, passed);
    Ok(address)
}

/// [`pass_result_slot`]'s rewrite of a call passing no slot to a callee
/// taking one, whose value is `value`.
fn pass_slot(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    call: CallOp,
    (callee, gap): (FuncSymbolAttr, CallAttr),
    operands: CallOperands,
    value: Value,
) -> Result<()> {
    let op = call.get_operation();
    let value_ty = value.get_type(ctx);
    let Some(pointee) = rewriter.adaptor.ty(ctx, value) else {
        call.set_callee(ctx, callee, gap);
        return Ok(());
    };
    let pointer = import_type(ctx, &Ty::kgen_pointer(pointee, AddressSpaceSlot::GENERIC))?;
    let none = import_type(ctx, &Ty::none())?;
    let allocation = StackAllocationOp::new(ctx, pointer).get_operation();
    let slot = rewriter.define_like(ctx, op, allocation, value);
    let start = StackAllocLifetimeStartOp::new(ctx, vec![slot]).get_operation();
    rewriter.locate_at(ctx, op, start);
    let flag = call.raise_flag(ctx);
    let mut passed = operands.arguments;
    passed.extend(operands.error_slot);
    passed.push(slot);
    passed.extend(operands.registers);
    let results = flag
        .map(|flag| flag.get_type(ctx))
        .into_iter()
        .chain([none])
        .collect();
    let made = CallOp::new(ctx, callee, gap, passed, results).get_operation();
    SourceSitesAttr::pass_call_site(ctx, op, made);
    let likes: Vec<(Value, bool)> = flag
        .map(|flag| (flag, true))
        .into_iter()
        .chain([(value, false)])
        .collect();
    let made_results = rewriter.define_standing(ctx, op, made, &likes);
    let load = LoadOp::new(ctx, slot, value_ty).get_operation();
    rewriter.replace_result(ctx, op, value, load);
    let end = StackAllocLifetimeEndOp::new(ctx, vec![slot]).get_operation();
    rewriter.locate_at(ctx, op, end);
    for before in [allocation, start, made] {
        before.insert_before(ctx, op);
    }
    Operation::erase(op, ctx);
    let resumed = deciding_if(ctx, made, flag.and_then(|_| made_results.first().copied()));
    load.insert_after(ctx, resumed);
    end.insert_after(ctx, load);
    Ok(())
}

/// [`pass_result_slot`]'s rewrite of a call passing `slot` to a callee
/// returning its value, `none` being the call's value result.
fn return_value(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    call: CallOp,
    (callee, gap): (FuncSymbolAttr, CallAttr),
    operands: CallOperands,
    (slot, none): (Value, Value),
) {
    let op = call.get_operation();
    let Some(element) = address_element(ctx, slot.get_type(ctx)) else {
        call.set_callee(ctx, callee, gap);
        return;
    };
    let flag = call.raise_flag(ctx);
    let mut passed = operands.arguments;
    passed.extend(operands.error_slot);
    passed.extend(operands.registers);
    let results = flag
        .map(|flag| flag.get_type(ctx))
        .into_iter()
        .chain([element])
        .collect();
    let made = CallOp::new(ctx, callee, gap, passed, results).get_operation();
    SourceSitesAttr::pass_call_site(ctx, op, made);
    let likes: Vec<(Value, bool)> = flag
        .map(|flag| (flag, true))
        .into_iter()
        .chain([(none, false)])
        .collect();
    let made_results = rewriter.define_standing(ctx, op, made, &likes);
    let Some(&value) = made_results.last() else {
        return;
    };
    let store = StoreOp::new(ctx, value, slot).get_operation();
    rewriter.locate_at(ctx, op, store);
    made.insert_before(ctx, op);
    Operation::erase(op, ctx);
    let resumed = deciding_if(ctx, made, flag.and_then(|_| made_results.first().copied()));
    store.insert_after(ctx, resumed);
}

/// The `hlcf.if` after `call` in its block that decides on its raise
/// `flag`, or `call` itself for a call that does not raise or whose flag
/// no `hlcf.if` after it decides: what a slot's load follows.
fn deciding_if(ctx: &Context, call: Ptr<Operation>, flag: Option<Value>) -> Ptr<Operation> {
    let Some(flag) = flag else {
        return call;
    };
    let mut next = call.deref(ctx).get_next();
    while let Some(op) = next {
        if Operation::is_op::<IfOp>(op, ctx) && op.deref(ctx).get_operand(0) == flag {
            return op;
        }
        next = op.deref(ctx).get_next();
    }
    call
}
