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
//! The body is read as the pipeline leaves it after `lower-lit`, with each
//! callee's removals at hand, as upstream's walk callees first rewrote
//! each call of a generator it removed an argument from before it reached
//! the caller: an operand a call passes for a callee's removed argument is
//! no use, through a `kgen.call`, a resolved `mojito.call_method`, and a
//! resolved `mojito.operator_call`, a removed receiver included. Nor is
//! anything that only computed such an operand: the view erases each op
//! whose results nothing reads once those operands are gone, each
//! allocation only stored to, and each `hlcf.if` or `hlcf.loop` result
//! nothing reads with the values its arms yield or its breaks carry for
//! it, a left-out default's evaluation among them, as MIR's
//! `without_removed_argument_forwards` erases them. A self-recursive call
//! is assumed to remove the arguments it passes back at their own
//! position, and the assumption narrows to those found unused until none
//! drops out (`isRecursive`). A subscript read or store, which MIR reaches
//! through its accessor or setter, holds no op here: the import refuses
//! it.

use std::collections::{HashMap, HashSet};

use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::{Use, Value};

use crate::export::{
    ScalarForm, binary_operator, export_function_declaration, scalar_form, value_register,
};
use crate::hlcf::interfaces::parent_node;
use crate::hlcf::ops::{BreakOp, IfOp, LoopOp, YieldOp};
use crate::kgen::call::{CallOp, CallOpInterface, RaiseEdgeInterface};
use crate::kgen::ops::{FuncOp, GeneratorOp, Signature};
use crate::kgen::pog::OptionalNumber;
use crate::kgen::variant::VariantCreateOp;
use crate::lit::pointer::RefToPointerOp;
use crate::mojito::call::{CallMethodOp, name_of};
use crate::mojito::lifecycle::{ValueCopyOp, ValueMoveOp};
use crate::mojito::memory::PointerConvertOp;
use crate::mojito::scalar::OperatorCallOp;
use crate::mojito::variant::VariantCopyOp;
use crate::pop::atomic::is_atomic_access;
use crate::pop::memory::{
    LoadOp, PointerBitcastOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp,
    StackAllocationOp, StoreOp,
};
use crate::rewriter::{error_slots, nested_ops};
use crate::transforms::callees::Callees;
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::export_type;
use mojito_mir::mir::{
    MirFunctionDeclaration, argument_candidates, entry_parameter_ty, has_no_destructor,
    operator_method, passes_receiver, removed_argument_operands, removed_call_operands,
};

/// The parameter slots of the `kgen.generator` or `kgen.func` `op` that
/// nothing in its body uses, ascending: the arguments upstream's
/// `RemoveUnusedParams` removes from the generator a direct call names.
///
/// Each direct call of another callee passes no operand for the arguments
/// `removals(callee)` names, the callee's declaration read from `callees`,
/// and a copy whose type `types` says is its bits only computes its
/// result. A function MIR does not declare, such as the module
/// initializer, has none.
///
/// # Errors
///
/// An op that is no function op, or whose declaration, entry types, or
/// callees' declarations do not export.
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
    let mut entries = Vec::with_capacity(arguments.len());
    for argument in &arguments {
        entries.push(export_type(ctx, types.params(), argument.get_type(ctx))?);
    }
    let candidates =
        argument_candidates(&signature.symbol, arguments.len(), &declaration, |slot| {
            entries.get(slot).map(|ty| entry_parameter_ty(ty).clone())
        });
    let body = Body {
        ctx,
        function: op,
        ops: nested_ops(ctx, op),
        symbol: &signature.symbol,
        declaration: &declaration,
        callees,
        types,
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

/// A function's body, as the census reads it.
struct Body<'b> {
    ctx: &'b Context,
    function: Ptr<Operation>,
    /// Every op of the body, each before those in its regions.
    ops: Vec<Ptr<Operation>>,
    symbol: &'b str,
    declaration: &'b MirFunctionDeclaration,
    callees: &'b Callees,
    types: &'b TrivialTypes,
}

impl Body<'_> {
    /// The body read with each direct call passing no operand for its
    /// callee's `removed` arguments, and with what only computed one
    /// erased; the body as it stands when no call drops one.
    fn view<'r>(&self, removed: &dyn Fn(&str) -> Option<&'r [u32]>) -> Result<View> {
        let mut view = View::default();
        for &op in &self.ops {
            for index in self.removed_operands(op, removed)? {
                view.dropped.insert((op, index));
            }
        }
        if !view.dropped.is_empty() {
            self.erase_forward_chains(&mut view)?;
        }
        Ok(view)
    }

    /// The operand indexes of `op` that bind its callee's `removed`
    /// arguments, when it is a direct call: a `kgen.call`'s, whose operand
    /// 0 is a method's receiver ([`passes_receiver`]); a resolved
    /// `mojito.call_method`'s, whose receiver leads; or a resolved
    /// `mojito.operator_call`'s, the call of the dunder its operator names
    /// on its left operand.
    fn removed_operands<'r>(
        &self,
        op: Ptr<Operation>,
        removed: &dyn Fn(&str) -> Option<&'r [u32]>,
    ) -> Result<Vec<usize>> {
        let ctx = self.ctx;
        if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
            let (Some(callee), Some(operands)) = (call.callee(ctx), call.call_operands(ctx)) else {
                return Ok(Vec::new());
            };
            return Ok(self.callee(&callee.symbol, removed)?.map_or_else(
                Vec::new,
                |(slots, declaration)| {
                    removed_call_operands(declaration, slots, operands.arguments.len())
                        .into_iter()
                        .collect()
                },
            ));
        }
        let (target, arguments) = if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
            let target = call.gap(ctx).and_then(|gap| name_of(&gap.resolved));
            let arguments = call
                .call_operands(ctx)
                .map_or(0, |operands| operands.arguments.len());
            (target, arguments)
        } else if let Some(gap) =
            Operation::get_op::<OperatorCallOp>(op, ctx).and_then(|call| call.gap(ctx))
        {
            let dunder = binary_operator(ctx, op).and_then(operator_method);
            (dunder.map(|_| gap.resolved), 1)
        } else {
            return Ok(Vec::new());
        };
        let Some(target) = target else {
            return Ok(Vec::new());
        };
        let Some((slots, declaration)) = self.callee(&target, removed)? else {
            return Ok(Vec::new());
        };
        // The receiver leads the operands.
        let receiver = (declaration.has_receiver && slots.contains(&0)).then_some(0);
        Ok(receiver
            .into_iter()
            .chain(
                removed_argument_operands(declaration, slots, arguments)
                    .into_iter()
                    .map(|position| position + 1),
            )
            .collect())
    }

    /// The `removed` arguments of the callee `target` and its declaration,
    /// when it removes any: the body's own for a call of itself.
    fn callee<'r>(
        &self,
        target: &str,
        removed: &dyn Fn(&str) -> Option<&'r [u32]>,
    ) -> Result<Option<(&'r [u32], &MirFunctionDeclaration)>> {
        let Some(slots) = removed(target).filter(|slots| !slots.is_empty()) else {
            return Ok(None);
        };
        if target == self.symbol {
            return Ok(Some((slots, self.declaration)));
        }
        Ok(self
            .callees
            .callee(self.ctx, target)?
            .map(|callee| (slots, &callee.declaration)))
    }

    /// Erase in `view` each op only its dropped operands read, as MIR's
    /// `erase_forward_chains` erases each instruction, allocation, and
    /// region result nothing reads, until none is left.
    ///
    /// An op goes when it only computes its results ([`Self::erasable`])
    /// and nothing reads them; an allocation goes with its stores when
    /// nothing but a store into it or a lifetime marker names it, unless an
    /// error slot names it; and an `hlcf.if` or `hlcf.loop` result nothing
    /// reads takes its arms' yielded values or its breaks' carried ones
    /// with it.
    fn erase_forward_chains(&self, view: &mut View) -> Result<()> {
        let ctx = self.ctx;
        let slots = error_slots(ctx, self.function);
        let mut exits: HashMap<Ptr<Operation>, Vec<Ptr<Operation>>> = HashMap::new();
        for &op in &self.ops {
            let yields = Operation::is_op::<YieldOp>(op, ctx);
            if (yields || Operation::is_op::<BreakOp>(op, ctx))
                && let Some(node) = parent_node(ctx, op)
                && (if yields {
                    Operation::is_op::<IfOp>(node, ctx)
                } else {
                    Operation::is_op::<LoopOp>(node, ctx)
                })
            {
                exits.entry(node).or_default().push(op);
            }
        }
        loop {
            let mut changed = false;
            for &op in self.ops.iter().rev() {
                if view.dead.contains(&op) {
                    continue;
                }
                let results: Vec<Value> = op.deref(ctx).results().collect();
                for exit in exits.get(&op).into_iter().flatten() {
                    for (index, result) in results.iter().enumerate() {
                        if !view.read(ctx, *result) {
                            changed |= view.dropped.insert((*exit, index));
                        }
                    }
                }
                if Operation::is_op::<StackAllocationOp>(op, ctx) {
                    let address = op.deref(ctx).get_result(0);
                    let named = value_register(ctx, address)
                        .is_ok_and(|register| slots.contains(&register));
                    if !named && let Some(stores) = view.stores_alone(ctx, address) {
                        view.dead.insert(op);
                        view.dead.extend(stores);
                        for using in address.uses(ctx) {
                            view.dropped
                                .insert((using.user_op(), using.find_index(ctx)));
                        }
                        changed = true;
                        continue;
                    }
                }
                if !results.is_empty()
                    && results.iter().all(|result| !view.read(ctx, *result))
                    && self.erasable(op)?
                {
                    view.dead.insert(op);
                    changed = true;
                }
            }
            if !changed {
                return Ok(());
            }
        }
    }

    /// Whether `op` only computes its results, as MIR's
    /// `erase_forward_chains` asks of an instruction: one that would be
    /// trivially dead but a move or a variant's construction or copy, a
    /// built-in operator over values with no destructor, which a division's
    /// trap does not keep, and a copy that is its value's bits
    /// ([`TrivialTypes::copy_is_identity`]).
    fn erasable(&self, op: Ptr<Operation>) -> Result<bool> {
        let ctx = self.ctx;
        // A copy runs the `__copyinit__` its instance's type decides, which
        // only a copy of the value's bits does not.
        if Operation::is_op::<ValueCopyOp>(op, ctx) {
            let copied = op.deref(ctx).get_operand(0).get_type(ctx);
            return self.types.copy_is_identity(ctx, copied);
        }
        // A move, and a variant's construction or copy, may run a
        // constructor an instance decides, which MIR's view keeps.
        if Operation::is_op::<ValueMoveOp>(op, ctx)
            || Operation::is_op::<VariantCreateOp>(op, ctx)
            || Operation::is_op::<VariantCopyOp>(op, ctx)
        {
            return Ok(false);
        }
        if crate::effects::would_be_trivially_dead(ctx, op) {
            return Ok(true);
        }
        if !matches!(
            scalar_form(ctx, op),
            Some(ScalarForm::Binary(_) | ScalarForm::Unary(_))
        ) {
            return Ok(false);
        }
        for operand in op.deref(ctx).operands() {
            if !has_no_destructor(&self.types.export(ctx, operand.get_type(ctx))?) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The arguments, by slot, of the body `arguments` enters that every
    /// call of the function itself passes back at their own position
    /// ([`SelfCall`]); none when it never calls itself, or calls itself
    /// through a spread, which binds as many arguments as its pack holds.
    ///
    /// An operand passes an argument back when it holds it as the body
    /// received it ([`Self::argument_views`]).
    fn self_forwarded_arguments(&self, arguments: &[Value]) -> Vec<u32> {
        let views = self.argument_views(arguments);
        let itself = |slot: u32, value: Value| views.get(&value) == Some(&slot);
        let declaration = self.declaration;
        let mut forwarded: Option<Vec<u32>> = None;
        for &op in &self.ops {
            let Some(call) = SelfCall::of(self.ctx, op, self.symbol, declaration) else {
                continue;
            };
            let passed: Vec<u32> = (0..arguments.len() as u32)
                .filter(|&slot| {
                    if call.spread {
                        return false;
                    }
                    if declaration.has_receiver && slot == 0 {
                        return call.receiver.is_some_and(|receiver| itself(slot, receiver));
                    }
                    let positional =
                        removed_argument_operands(declaration, &[slot], call.arguments.len());
                    positional.len() == 1
                        && positional
                            .iter()
                            .all(|&index| itself(slot, call.arguments[index]))
                })
                .collect();
            match &mut forwarded {
                Some(slots) => slots.retain(|slot| passed.contains(slot)),
                None => forwarded = Some(passed),
            }
        }
        forwarded.unwrap_or_default()
    }

    /// The argument, by slot, each value of the body holds as the body
    /// received it: its entry block argument among `arguments`, a pointer
    /// conversion or bitcast of one, or a load of the allocation it spills
    /// into ([`Self::argument_spills`]), as MIR's `parameter_views` reads
    /// the forwards upstream sees a self-recursive call pass back.
    fn argument_views(&self, arguments: &[Value]) -> HashMap<Value, u32> {
        let ctx = self.ctx;
        let mut views: HashMap<Value, u32> = arguments
            .iter()
            .enumerate()
            .map(|(slot, argument)| (*argument, slot as u32))
            .collect();
        let spills = self.argument_spills(&views);
        for &op in &self.ops {
            let source = if Operation::is_op::<PointerConvertOp>(op, ctx)
                || Operation::is_op::<RefToPointerOp>(op, ctx)
                || Operation::is_op::<PointerBitcastOp>(op, ctx)
            {
                views.get(&op.deref(ctx).get_operand(0)).copied()
            } else if Operation::is_op::<LoadOp>(op, ctx) && !is_atomic_access(ctx, op) {
                spills.get(&op.deref(ctx).get_operand(0)).copied()
            } else {
                None
            };
            if let Some(slot) = source {
                views.insert(op.deref(ctx).get_result(0), slot);
            }
        }
        views
    }

    /// Each allocation of the body that holds an entry argument among
    /// `entries` throughout: that argument's store is its one store, and
    /// every other use but a lifetime marker is a load.
    fn argument_spills(&self, entries: &HashMap<Value, u32>) -> HashMap<Value, u32> {
        let ctx = self.ctx;
        let mut spills = HashMap::new();
        for &op in &self.ops {
            if !Operation::is_op::<StackAllocationOp>(op, ctx) {
                continue;
            }
            let address = op.deref(ctx).get_result(0);
            let mut stored = Vec::new();
            let mut held = true;
            for using in address.uses(ctx) {
                let user = using.user_op();
                if is_lifetime_marker(ctx, user) {
                    continue;
                }
                let plain = !is_atomic_access(ctx, user);
                let index = using.find_index(ctx);
                if plain && index == 1 && Operation::is_op::<StoreOp>(user, ctx) {
                    stored.push(user.deref(ctx).get_operand(0));
                } else if !(plain && index == 0 && Operation::is_op::<LoadOp>(user, ctx)) {
                    held = false;
                }
            }
            if let ([value], true) = (stored.as_slice(), held)
                && let Some(&slot) = entries.get(value)
            {
                spills.insert(address, slot);
            }
        }
        spills
    }
}

/// The body a census reads: the operands its calls drop for their callees'
/// removed arguments, and the ops erased as only serving one.
#[derive(Default)]
struct View {
    /// Each use, as its op and operand index, the view no longer counts.
    dropped: HashSet<(Ptr<Operation>, usize)>,
    dead: HashSet<Ptr<Operation>>,
}

impl View {
    /// Whether the view still counts `using`.
    fn counts(&self, ctx: &Context, using: &Use<Value>) -> bool {
        let user = using.user_op();
        !self.dead.contains(&user) && !self.dropped.contains(&(user, using.find_index(ctx)))
    }

    /// Whether some use of `value` still counts.
    fn read(&self, ctx: &Context, value: Value) -> bool {
        value.uses(ctx).iter().any(|using| self.counts(ctx, using))
    }

    /// Whether some use of the entry argument `argument` counts and is no
    /// dead spill of it ([`Self::is_dead_spill`]).
    fn uses(&self, ctx: &Context, argument: Value) -> bool {
        argument
            .uses(ctx)
            .iter()
            .any(|using| self.counts(ctx, using) && !self.is_dead_spill(ctx, using))
    }

    /// Whether `using` is the value operand of a `pop.store` into a
    /// `pop.stack_allocation` whose every other counted use is a lifetime
    /// marker.
    fn is_dead_spill(&self, ctx: &Context, using: &Use<Value>) -> bool {
        let store = using.user_op();
        if !Operation::is_op::<StoreOp>(store, ctx)
            || is_atomic_access(ctx, store)
            || using.find_index(ctx) != 0
        {
            return false;
        }
        let address = store.deref(ctx).get_operand(1);
        address
            .defining_op()
            .is_some_and(|allocation| Operation::is_op::<StackAllocationOp>(allocation, ctx))
            && self
                .stores_alone(ctx, address)
                .is_some_and(|stores| stores == [store])
    }

    /// The stores into the allocation `address` when nothing else the view
    /// counts names it but a lifetime marker: none reads it.
    fn stores_alone(&self, ctx: &Context, address: Value) -> Option<Vec<Ptr<Operation>>> {
        let mut stores = Vec::new();
        for using in address.uses(ctx) {
            if !self.counts(ctx, &using) {
                continue;
            }
            let user = using.user_op();
            if Operation::is_op::<StoreOp>(user, ctx)
                && !is_atomic_access(ctx, user)
                && using.find_index(ctx) == 1
            {
                stores.push(user);
            } else if !is_lifetime_marker(ctx, user) {
                return None;
            }
        }
        Some(stores)
    }
}

/// The operands a call of the function itself passes it.
struct SelfCall {
    receiver: Option<Value>,
    arguments: Vec<Value>,
    /// Whether the call spreads a pack, which binds as many arguments as
    /// it holds.
    spread: bool,
}

impl SelfCall {
    /// The operands `op` passes `symbol`, so declared, if it calls it: a
    /// `kgen.call`, whose operand 0 is the receiver of a method
    /// ([`passes_receiver`]), a resolved `mojito.call_method`, or a
    /// resolved `mojito.operator_call`, whose left operand is the receiver.
    fn of(
        ctx: &Context,
        op: Ptr<Operation>,
        symbol: &str,
        declaration: &MirFunctionDeclaration,
    ) -> Option<Self> {
        if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
            if call.callee(ctx)?.symbol != symbol {
                return None;
            }
            let spread = call
                .gap(ctx)
                .is_some_and(|gap| gap.spread != OptionalNumber::Absent);
            let mut arguments = call.call_operands(ctx)?.arguments;
            let receiver = (passes_receiver(declaration) && !arguments.is_empty())
                .then(|| arguments.remove(0));
            return Some(Self {
                receiver,
                arguments,
                spread,
            });
        }
        if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
            let gap = call.gap(ctx)?;
            if name_of(&gap.resolved).as_deref() != Some(symbol) {
                return None;
            }
            let operands = call.call_operands(ctx)?;
            return Some(Self {
                receiver: operands.leading,
                arguments: operands.arguments,
                spread: gap.spread != OptionalNumber::Absent,
            });
        }
        let gap = Operation::get_op::<OperatorCallOp>(op, ctx)?.gap(ctx)?;
        if gap.resolved != symbol || binary_operator(ctx, op).and_then(operator_method).is_none() {
            return None;
        }
        let operation = op.deref(ctx);
        Some(Self {
            receiver: Some(operation.get_operand(0)),
            arguments: vec![operation.get_operand(1)],
            spread: false,
        })
    }
}

/// Whether `op` is a lifetime marker, which reads nothing of the
/// allocations it names.
fn is_lifetime_marker(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<StackAllocLifetimeStartOp>(op, ctx)
        || Operation::is_op::<StackAllocLifetimeEndOp>(op, ctx)
}
