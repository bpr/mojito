//! Which compile-time parameters a function's body and signature never
//! read: the census upstream's `RemoveUnusedParams` takes of a generator
//! by walking every attribute and type its ops hold.
//!
//! Each op is read by the parts of its attributes ([`held_parts`])
//! and each value by its type, by the walk of [`ParameterReads`].
//! Every value an op holds and every type a value has is read by its
//! lowered layout, as upstream's walk reads the structural types `LowerLIT`
//! left; an op that may run a member of a type it names reads its
//! attributes and its values' types whole, as do a constant, a compile-time
//! condition or sequence, a declared callee's parameter arguments, and
//! everything an `hlcf.match` nests. A copy or move reads what its
//! lifecycle member reads of the value's type, a call of a copy or move
//! constructor or a destructor the struct's member table records reads as
//! the copy, move, or drop it lowers, and a drop or a destroy witness reads
//! the `__deinit__` of every struct its value reaches. A binder whose read
//! takes a slot is read when an op takes the address of the allocation
//! named after it.
//!
//! The body is read as upstream's walk callees first leaves it
//! ([`ReducedBody`]): without the arguments the function removed and the
//! operands each call passes for its callee's removed arguments
//! ([`Body::view`]), its signature with those arguments gone, and without
//! the arguments each call passes for its callee's removed parameters
//! ([`DirectCall`]), each op that only computed one erased
//! ([`Body::erase_forward_chains`]). A member call, a lifecycle member,
//! and a nested or lifted body read only what their
//! removals kept, when those are at hand. A self-recursive call is assumed
//! to remove the parameters it passes as themselves, narrowed until that
//! holds (`isRecursive`).

use std::collections::{BTreeSet, HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::location::Location;
use pliron::op::op_cast;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::{DefiningEntity, Value};

use crate::attr_type_walker::{HeldPart, held_parts};
use crate::call_bindings::passes_receiver;
use crate::export::{ScalarForm, defined_values, scalar_form, value_register};
use crate::hlcf::ops::{ComptimeForOp, ComptimeIfOp, IfOp, LoopOp, MatchOp};
use crate::kgen::aggregate::StructCreateOp;
use crate::kgen::call::{CallOp, RaiseEdgeInterface};
use crate::kgen::comptime::RebindOp;
use crate::kgen::constant::ParamConstantOp;
use crate::kgen::memory::StructGepOp;
use crate::kgen::module::Callee;
use crate::kgen::types::{GeneratorType, PointerType};
use crate::lifecycle_rules::destroyed_by;
use crate::lit::ops::TryOp;
use crate::lit::pointer::RefToPointerOp;
use crate::mojito::PayloadErrorSlot;
use crate::mojito::aggregate::FieldGetOp;
use crate::mojito::call::{CallMethodOp, PayloadParamArg};
use crate::mojito::lifecycle::{DropRegOp, ValueCopyOp, ValueMoveOp};
use crate::mojito::memory::PointerConvertOp;
use crate::mojito::scalar::OperatorCallOp;
use crate::mojito::slot::referent;
use crate::parameter_reads::{
    CallParts, LiftedBodies, ParameterReads, drop_arguments, drop_receiver_arguments,
    without_parameters,
};
use crate::parameter_rules::{
    ForwardedParameters, RecursiveCall, Removals, UnreadParameters, is_view_cast,
};
use crate::pop::atomic::is_atomic_access;
use crate::pop::memory::{
    LoadOp, PointerBitcastOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp,
    StackAllocationOp, StoreOp,
};
use crate::pop::variant::{VariantBitcastOp, VariantDiscrGepOp};
use crate::rewriter::region_blocks;
use crate::struct_reads::StructReads;
use crate::transforms::callee_reads::{
    LifecycleRuns, call_target, direct_callee, function_value, op_values,
};
use crate::transforms::forward_view::{Body, View};
use crate::transforms::lifecycle_calls::destroy_witness;
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::{PayloadTyArg, dyn_cast};
use mojito_types::param_expr::ParamId;

/// A function op's body read without the arguments the function removed
/// and those each of its calls passes for its callee's.
pub struct ReducedBody<'b> {
    body: &'b Body<'b>,
    entry: Ptr<BasicBlock>,
    /// The arguments the function removed.
    removed_args: Vec<u32>,
    viewed: ViewedBody,
    /// The entry arguments the function removed that nothing reads, whose
    /// types the body no longer holds.
    retired: HashSet<Value>,
    /// The callees whose calls dropped an operand.
    argument_callees: BTreeSet<String>,
}

impl<'b> ReducedBody<'b> {
    /// The body of `body`, whose entry block is `entry`, without the
    /// arguments `removed_args` and each call's operands for its callee's
    /// removed arguments, `arguments(callee)`.
    ///
    /// # Errors
    ///
    /// An attribute or a type of no kind the walk lists, or a declaration that
    /// does not read.
    pub fn of<'a>(
        body: &'b Body<'b>,
        entry: Ptr<BasicBlock>,
        removed_args: &[u32],
        arguments: &dyn Fn(&str) -> Option<&'a [u32]>,
    ) -> Result<Self> {
        let ctx = body.ctx;
        let own = |callee: &str| {
            if callee == body.symbol {
                Some(removed_args)
            } else {
                arguments(callee)
            }
        };
        let mut view = body.view(&own)?;
        let erased = !view.dropped.is_empty();
        let argument_callees = view
            .dropped
            .iter()
            .filter_map(|&(op, _)| direct_callee(ctx, op))
            .collect();
        let arguments: Vec<Value> = entry.deref(ctx).arguments().collect();
        for &slot in removed_args {
            let Some(&argument) = arguments.get(slot as usize) else {
                continue;
            };
            for using in argument.uses(ctx) {
                if view.counts(ctx, &using) && view.is_dead_spill(ctx, &using) {
                    let store = using.user_op();
                    let allocation = store.deref(ctx).get_operand(1).defining_op();
                    view.dead.insert(store);
                    view.dead.extend(allocation);
                }
            }
        }
        let retired = removed_args
            .iter()
            .filter_map(|&slot| arguments.get(slot as usize).copied())
            .filter(|&argument| !view.read(ctx, argument))
            .collect();
        let ops = live_ops(ctx, entry, &view.dead);
        let mut calls = HashMap::new();
        for &op in &ops {
            if let Some(call) = DirectCall::of(body, &view, op)? {
                calls.insert(op, call);
            }
        }
        Ok(Self {
            body,
            entry,
            removed_args: removed_args.to_vec(),
            viewed: ViewedBody {
                view,
                erased,
                live: ops.iter().copied().collect(),
                ops,
                calls,
            },
            retired,
            argument_callees,
        })
    }

    /// The callees whose calls pass no operand for an argument they
    /// removed.
    pub const fn argument_callees(&self) -> &BTreeSet<String> {
        &self.argument_callees
    }

    /// What the body names that its census reads through, `function` its own
    /// declaration.
    ///
    /// # Errors
    ///
    /// An attribute or a type of no kind the walk lists, or a declaration that
    /// does not read.
    pub fn named_bodies(&self, function: Option<&Callee>) -> Result<NamedBodies> {
        let ctx = self.body.ctx;
        let nested = |name: &str| -> Result<bool> {
            let declaration = self.body.types.module().declaration(ctx, name)?;
            Ok(declaration.is_some_and(|declaration| declaration.enclosing.is_some()))
        };
        let ops = &self.viewed.ops;
        let module = self.body.types.module();
        let mut named = NamedBodies {
            targets: LifecycleRuns::of(ctx, ops.iter().copied()).callees(ctx, module),
            ..NamedBodies::default()
        };
        let lifted = LiftedBodies::new(ctx);
        if let Some(function) = function {
            lifted.signature(function)?;
        }
        for value in self.entry.deref(ctx).arguments() {
            lifted.ty(value.get_type(ctx))?;
        }
        for &op in ops {
            let target = call_target(ctx, op);
            if Operation::is_op::<CallOp>(op, ctx)
                && let Some(name) = &target
                && nested(name)?
            {
                named.called.insert(name.clone());
            }
            named.targets.extend(target);
            if let Some(name) = function_value(ctx, op)
                && nested(&name)?
            {
                named.valued.insert(name);
            }
            for part in self.viewed.parts(ctx, op)? {
                lifted.part(&part)?;
            }
            for value in op_values(ctx, op) {
                lifted.ty(value.get_type(ctx))?;
            }
        }
        named.lifted = lifted.finish();
        Ok(named)
    }

    /// The compile-time parameters of the function that nothing in its body
    /// or signature reads, beside the callees that relied on.
    ///
    /// Each call passes nothing for its callee's removed `parameters`, and
    /// a member call and a lifecycle member read only what those left; a
    /// nested or lifted body reads what its removals, `nested`, left. Each
    /// is `None` when not at hand.
    ///
    /// # Errors
    ///
    /// An attribute or a type of no kind the walk lists, or a declaration that
    /// does not read.
    pub fn unread_parameters(
        &self,
        parameters: &Removals<'_>,
        nested: &Removals<'_>,
    ) -> Result<ForwardedParameters> {
        let symbol = self.body.symbol;
        let mut recursive = self.self_forwarded_parameters()?;
        loop {
            let callee_removals = |callee: &str| {
                if callee == symbol && !recursive.is_empty() {
                    Some(recursive.as_slice())
                } else {
                    parameters(callee)
                }
            };
            let nested = |name: &str| nested(name);
            let (viewed, forwarded) = self.without_removed_forwards(&callee_removals)?;
            let unread = self.census(&viewed, (&nested, &callee_removals))?;
            let removed = |callee: &str| callee_removals(callee).unwrap_or_default().to_vec();
            let discounted: Vec<(String, Vec<ParamId>)> = forwarded
                .union(&unread.member_callees)
                .map(|callee| (callee.clone(), removed(callee)))
                .collect();
            let unread = unread.params;
            let kept = recursive.len();
            recursive.retain(|id| unread.contains(id));
            if recursive.len() == kept {
                return Ok(ForwardedParameters { unread, discounted });
            }
        }
    }

    /// The compile-time parameters every call of the function itself
    /// passes as themselves ([`RecursiveCall`]); none when it never calls
    /// itself.
    fn self_forwarded_parameters(&self) -> Result<Vec<ParamId>> {
        let symbol = self.body.symbol;
        let mut forwarded: Option<Vec<ParamId>> = None;
        for op in &self.viewed.ops {
            let Some(call) = self
                .viewed
                .calls
                .get(op)
                .filter(|_| direct_callee(self.body.ctx, *op).as_deref() == Some(symbol))
            else {
                continue;
            };
            let Some(itself) =
                call.forwarded_parameters((self.body.ctx, self.body.types), symbol)?
            else {
                continue;
            };
            match &mut forwarded {
                Some(ids) => ids.retain(|id| itself.contains(id)),
                None => forwarded = Some(itself),
            }
        }
        Ok(forwarded.unwrap_or_default())
    }

    /// The body read with each call passing no argument for its callee's
    /// `removed` parameters, and with what only computed one erased, beside
    /// the callees whose calls dropped one.
    fn without_removed_forwards(
        &self,
        removed: &Removals<'_>,
    ) -> Result<(ViewedBody, BTreeSet<String>)> {
        let ctx = self.body.ctx;
        let types = self.body.types;
        let mut view = self.viewed.view.clone();
        let mut calls = self.viewed.calls.clone();
        let mut forwarded = BTreeSet::new();
        for op in &self.viewed.ops {
            if let Some(call) = calls.get_mut(op) {
                forwarded.extend(call.drop_removed_parameters((ctx, types), removed)?);
            }
        }
        let erased = !forwarded.is_empty();
        if erased {
            self.body.erase_forward_chains(&mut view)?;
        }
        let ops = live_ops(ctx, self.entry, &view.dead);
        let viewed = ViewedBody {
            view,
            erased: erased || self.viewed.erased,
            live: ops.iter().copied().collect(),
            ops,
            calls,
        };
        Ok((viewed, forwarded))
    }

    /// Whether the body as `viewed` reads it still defines `value`: no
    /// retired argument, no result or region argument of an erased op, and
    /// no region result a view pruned.
    fn defines(&self, viewed: &ViewedBody, value: Value) -> bool {
        let ctx = self.body.ctx;
        match value.defining_entity() {
            DefiningEntity::Op(op) => {
                viewed.live.contains(&op)
                    && !(viewed.erased
                        && (Operation::is_op::<IfOp>(op, ctx)
                            || Operation::is_op::<LoopOp>(op, ctx))
                        && !viewed.view.read(ctx, value))
            }
            DefiningEntity::Block(block) if block == self.entry => !self.retired.contains(&value),
            DefiningEntity::Block(block) => block
                .deref(ctx)
                .get_parent_op(ctx)
                .is_some_and(|op| viewed.live.contains(&op)),
        }
    }

    /// Take the census of the function over the body `viewed`, a nested or
    /// lifted body reading what `nested` answers it kept and a member call
    /// what `callees` answers its member kept.
    fn census<'a>(
        &self,
        viewed: &ViewedBody,
        (nested, callees): (&Removals<'a>, &Removals<'a>),
    ) -> Result<UnreadParameters> {
        let ctx = self.body.ctx;
        let symbol = self.body.symbol;
        let module = self.body.types.module();
        let Some(function) = module.callee(ctx, symbol)? else {
            return Ok(UnreadParameters::default());
        };
        let structs = StructReads::with_members(ctx, module, callees);
        let function = (function, self.removed_args.as_slice());
        let Some(reads) = ParameterReads::new(symbol, function, &structs, nested, callees)? else {
            return Ok(UnreadParameters::default());
        };
        let mut census = Census {
            body: self.body,
            slot_binders: reads.slot_binders(),
            reads,
            viewed,
            destroyed: Vec::new(),
            allocations: Vec::new(),
            error_slots: HashSet::new(),
        };
        let mut defined: Vec<Value> = self.entry.deref(ctx).arguments().collect();
        defined.extend(defined_values(ctx, self.entry));
        for value in defined {
            if self.defines(viewed, value) {
                census.reads.layout_ty(value.get_type(ctx))?;
            }
        }
        // The type of a receiver a kept call passes none of still spells
        // its struct's parameters.
        for op in &viewed.ops {
            if let Some(dropped) = viewed.calls.get(op).and_then(|call| call.dropped) {
                census.reads.layout_ty(dropped)?;
            }
        }
        census.block(self.entry, false)?;
        let Census {
            reads,
            destroyed,
            allocations,
            error_slots,
            ..
        } = census;
        reads.destroyed(&destroyed_by(ctx, destroyed, module).structs)?;
        let slot_reads = census_slot_reads(ctx, &viewed.view, &allocations, &error_slots)?;
        Ok(reads.finish(&slot_reads))
    }
}

/// What a body names that its census reads through.
#[derive(Default)]
pub struct NamedBodies {
    /// The callee of each call and witness call, and each declared
    /// lifecycle member a drop, copy, or move runs.
    pub targets: BTreeSet<String>,
    /// The nested bodies a `kgen.call` names.
    pub called: BTreeSet<String>,
    /// The nested bodies a closure or function value names.
    pub valued: BTreeSet<String>,
    /// The lifted bodies the body or its signature names.
    pub lifted: BTreeSet<String>,
}

/// A body as a view leaves it.
struct ViewedBody {
    view: View,
    /// Whether the view erased what only computed a dropped operand,
    /// pruning the region results nothing reads.
    erased: bool,
    /// The ops the view keeps, each before those it nests.
    ops: Vec<Ptr<Operation>>,
    /// [`Self::ops`].
    live: HashSet<Ptr<Operation>>,
    /// Each direct call the view keeps, passing what it still does.
    calls: HashMap<Ptr<Operation>, DirectCall>,
}

impl ViewedBody {
    /// The parts of the attributes of `op`, a direct call's as it still
    /// passes them.
    fn parts(&self, ctx: &Context, op: Ptr<Operation>) -> Result<Vec<HeldPart>> {
        self.calls
            .get(&op)
            .map_or_else(|| held_parts(ctx, op), |call| Ok(call.parts()))
    }
}

/// What a `kgen.call`, a `mojito.call_method`, or a
/// `mojito.operator_call` passes its callee once it passes nothing for the
/// arguments and parameters the callee removed.
#[derive(Clone)]
struct DirectCall {
    callee: Option<String>,
    /// The callee, and the constructor its result adapter runs.
    symbols: Vec<HeldPart>,
    /// Operand 0: a `kgen.call`'s first argument, or the receiver.
    leading: Option<Value>,
    /// Whether [`Self::leading`] is the receiver by the op's own shape
    /// rather than by its callee's.
    method: bool,
    /// The spelled receiver of a static call.
    receiver: Option<TypeHandle>,
    /// The type of the receiver a method call no longer passes.
    dropped: Option<TypeHandle>,
    /// The type of the error it may raise.
    raises: Option<TypeHandle>,
    param_args: Vec<PayloadParamArg>,
    /// The `!kgen.generator` declaring a method call's parameters.
    param_decls: Option<TypeHandle>,
    instantiated_args: Vec<PayloadTyArg>,
}

impl DirectCall {
    /// The call `op` of `body` without the operands `view` drops; `None`
    /// for any other op.
    ///
    /// A `kgen.call` that passes no receiver to the method it calls spells
    /// the receiver's type, whose arguments its struct's parameters bind.
    fn of(body: &Body<'_>, view: &View, op: Ptr<Operation>) -> Result<Option<Self>> {
        let ctx = body.ctx;
        let method = Operation::is_op::<CallMethodOp>(op, ctx)
            || Operation::is_op::<OperatorCallOp>(op, ctx);
        if !method && !Operation::is_op::<CallOp>(op, ctx) {
            return Ok(None);
        }
        let operands: Vec<Value> = op.deref(ctx).operands().collect();
        let split = op_cast::<dyn RaiseEdgeInterface>(Operation::get_op_dyn(op, ctx).as_ref())
            .and_then(|edge| edge.call_operands(ctx));
        let raises = split
            .as_ref()
            .and_then(|split| split.error_slot)
            .and_then(|slot| dyn_cast::<PointerType>(ctx, slot.get_type(ctx)))
            .map(|pointer| pointer.element);
        let receiver_dropped = view.dropped.contains(&(op, 0));
        let leading = if method {
            operands.first().copied()
        } else {
            split
                .into_iter()
                .flat_map(|split| split.arguments)
                .enumerate()
                .find(|(index, _)| !view.dropped.contains(&(op, *index)))
                .map(|(_, argument)| argument)
        };
        let mut call = Self {
            callee: call_target(ctx, op),
            symbols: Vec::new(),
            leading,
            method,
            receiver: None,
            dropped: None,
            raises,
            param_args: Vec::new(),
            param_decls: None,
            instantiated_args: Vec::new(),
        };
        for part in held_parts(ctx, op)? {
            match part {
                HeldPart::Type(receiver) => call.receiver = Some(receiver),
                HeldPart::TypeArgs(arguments) => call.instantiated_args = arguments,
                HeldPart::ParamArgs(arguments) => call.param_args = arguments,
                HeldPart::ParamDecls(decls) => call.param_decls = Some(decls),
                other => call.symbols.push(other),
            }
        }
        if receiver_dropped && let Some(first) = operands.first() {
            let ty = first.get_type(ctx);
            if method {
                call.dropped = Some(ty);
            } else if call.receiver.is_none()
                && let Some(callee) = call.callee.as_deref()
                && let Some(declaration) = body.types.module().declaration(ctx, callee)?
                && passes_receiver(declaration)
            {
                call.receiver = Some(referent(ctx, ty).unwrap_or(ty));
            }
        }
        Ok(Some(call))
    }

    /// The parts of the call's attributes.
    fn parts(&self) -> Vec<HeldPart> {
        let mut parts = self.symbols.clone();
        parts.extend(self.receiver.map(HeldPart::Type));
        parts.push(HeldPart::TypeArgs(self.instantiated_args.clone()));
        parts.push(HeldPart::ParamArgs(self.param_args.clone()));
        parts.extend(self.param_decls.map(HeldPart::ParamDecls));
        parts
    }

    /// The compile-time parameters of the function `symbol` this call of it
    /// passes as themselves; `None` when nothing declares it.
    fn forwarded_parameters(
        &self,
        (ctx, types): (&Context, &TrivialTypes),
        symbol: &str,
    ) -> Result<Option<Vec<ParamId>>> {
        let module = types.module();
        let callee = module.callee(ctx, symbol)?;
        let decls = if self.method {
            self.param_decls
        } else {
            callee.map(|callee| callee.signature)
        };
        let Some(decls) = decls.and_then(|decls| dyn_cast::<GeneratorType>(ctx, decls)) else {
            return Ok(None);
        };
        let passes =
            self.method || callee.is_some_and(|callee| passes_receiver(&callee.declaration));
        let leading = self.leading.filter(|_| passes);
        let receiver = self
            .receiver
            .or_else(|| leading.map(|leading| leading.get_type(ctx)));
        let call = RecursiveCall::new(&decls, &self.param_args, &self.instantiated_args);
        call.forwarded_parameters(ctx, symbol, receiver, module)
            .map(Some)
    }

    /// Pass nothing for the callee's `removed` parameters; the callee, when
    /// the call passed one.
    ///
    /// The rewritten method call's contract declares no removed parameter
    /// either: a self-recursive call's own declarations name the caller's
    /// binders. An operator call passes none.
    ///
    /// # Errors
    ///
    /// A callee whose declaration does not read.
    fn drop_removed_parameters(
        &mut self,
        (ctx, types): (&Context, &TrivialTypes),
        removed: &Removals<'_>,
    ) -> Result<Option<String>> {
        let Some(callee) = self.callee.clone() else {
            return Ok(None);
        };
        let Some(ids) = removed(&callee) else {
            return Ok(None);
        };
        let module = types.module();
        let decls = if self.method {
            self.param_decls
        } else {
            module.function_type(ctx, &callee)?
        };
        let Some(decls) = decls.and_then(|decls| dyn_cast::<GeneratorType>(ctx, decls)) else {
            return Ok(None);
        };
        let dropped = drop_arguments(
            ctx,
            &decls,
            ids,
            &mut self.param_args,
            &mut self.instantiated_args,
        )?;
        if self.method {
            if let Some(dropped) = &dropped {
                self.param_decls = Some(without_parameters(ctx, &decls, dropped));
            }
            return Ok(dropped.map(|_| callee));
        }
        let receiver = self
            .receiver
            .and_then(|receiver| drop_receiver_arguments(ctx, module, receiver, ids));
        self.receiver = receiver.or(self.receiver);
        Ok((receiver.is_some() || dropped.is_some()).then_some(callee))
    }
}

/// One census in progress over a function op's body.
struct Census<'c, 'd, 'a> {
    body: &'c Body<'c>,
    reads: ParameterReads<'d, 'a>,
    /// The candidates whose read takes a slot, by name.
    slot_binders: HashSet<String>,
    viewed: &'c ViewedBody,
    /// The type of each value a drop or a destroy witness tears down
    /// whole.
    destroyed: Vec<TypeHandle>,
    /// Each allocation named after a candidate in `slot_binders`, by its
    /// name.
    allocations: Vec<(String, Value)>,
    /// The error slots the body's `lit.try` handlers name, by register.
    error_slots: HashSet<u32>,
}

impl Census<'_, '_, '_> {
    /// Read the ops of `block` and of their regions, but its terminator,
    /// which names only values; `in_match` when an `hlcf.match` nests it.
    fn block(&mut self, block: Ptr<BasicBlock>, in_match: bool) -> Result<()> {
        let ops: Vec<Ptr<Operation>> = block.deref(self.body.ctx).iter(self.body.ctx).collect();
        let Some((_, body)) = ops.split_last() else {
            return Ok(());
        };
        for &op in body {
            if !self.viewed.view.dead.contains(&op) {
                self.op(op, in_match)?;
            }
        }
        Ok(())
    }

    /// Read `op` and the ops its regions nest.
    ///
    /// An `hlcf.if`, an `hlcf.loop`, and a `lit.try` hold no value; an
    /// `hlcf.match` reads its values' types whole and everything it nests;
    /// a compile-time `if` its conditions and a compile-time `for` its
    /// binder and sequence, each whole.
    fn op(&mut self, op: Ptr<Operation>, in_match: bool) -> Result<()> {
        let ctx = self.body.ctx;
        let mut nested = in_match;
        if let Some(try_op) = Operation::get_op::<TryOp>(op, ctx) {
            let slots = try_op
                .error_slots(ctx)
                .map_or_else(Vec::new, |slots| slots.0);
            self.error_slots
                .extend(slots.into_iter().filter_map(PayloadErrorSlot::register));
        } else if Operation::is_op::<MatchOp>(op, ctx) {
            nested = true;
            for value in op_values(ctx, op) {
                self.reads.whole_ty(value.get_type(ctx))?;
            }
        } else if Operation::is_op::<ComptimeIfOp>(op, ctx)
            || Operation::is_op::<ComptimeForOp>(op, ctx)
        {
            for part in self.viewed.parts(ctx, op)? {
                self.reads.layout(&part)?;
                self.reads.whole(&part)?;
            }
        } else if !Operation::is_op::<IfOp>(op, ctx) && !Operation::is_op::<LoopOp>(op, ctx) {
            self.leaf(op, in_match)?;
        }
        for block in region_blocks(ctx, op) {
            self.block(block, nested)?;
        }
        Ok(())
    }

    /// Read `op`, which holds no region: its attributes by their layout,
    /// and whole as its kind says.
    fn leaf(&mut self, op: Ptr<Operation>, in_match: bool) -> Result<()> {
        let ctx = self.body.ctx;
        let parts = self.viewed.parts(ctx, op)?;
        for part in &parts {
            self.reads.layout(part)?;
            if in_match {
                self.reads.whole(part)?;
            }
        }
        if Operation::is_op::<StackAllocationOp>(op, ctx) {
            if let Location::Named { name, .. } = op.deref(ctx).loc()
                && self.slot_binders.contains(name.as_str())
            {
                let address = op.deref(ctx).get_result(0);
                self.allocations.push((name.clone(), address));
            }
        } else if Operation::is_op::<DropRegOp>(op, ctx) {
            let dying = op.deref(ctx).get_operand(0).get_type(ctx);
            self.destroyed.push(dying);
        }
        let destroys = destroy_witness(ctx, op).and_then(|call| call.callee(ctx));
        self.destroyed
            .extend(destroys.map(|witness| witness.type_value));
        if reads_layout_alone(ctx, op) {
            return Ok(());
        }
        if Operation::is_op::<ParamConstantOp>(op, ctx) {
            return parts.iter().try_for_each(|part| self.reads.whole(part));
        }
        let copies = Operation::is_op::<ValueCopyOp>(op, ctx);
        if copies || Operation::is_op::<ValueMoveOp>(op, ctx) {
            let member = if copies {
                "__copyinit__"
            } else {
                "__moveinit__"
            };
            let value = op.deref(ctx).get_result(0).get_type(ctx);
            return self.reads.member(value, member);
        }
        match self.viewed.calls.get(&op) {
            Some(call) if self.call(op, call)? => Ok(()),
            _ => self.dispatching(op, &parts),
        }
    }

    /// Read `call`, the direct call `op`: whether its callee's declaration
    /// says what it reads.
    fn call(&self, op: Ptr<Operation>, call: &DirectCall) -> Result<bool> {
        let ctx = self.body.ctx;
        let Some(callee) = call.callee.as_deref() else {
            return Ok(false);
        };
        let parts = CallParts {
            raises: call.raises,
            param_args: &call.param_args,
            instantiated_args: &call.instantiated_args,
        };
        let receiver = call.leading.map(|leading| {
            let ty = leading.get_type(ctx);
            referent(ctx, ty).unwrap_or(ty)
        });
        if call.method {
            return self.reads.member_call(callee, receiver, parts);
        }
        let constructed = op.deref(ctx).results().last();
        let constructed = constructed.map(|result| result.get_type(ctx));
        if self.reads.constructor_call(callee, constructed, parts)?
            || self.reads.destructor_call(callee, receiver, parts)?
        {
            return Ok(true);
        }
        let Some(declaration) = self.body.types.module().declaration(ctx, callee)? else {
            return Ok(false);
        };
        let passes = passes_receiver(declaration);
        if passes && self.reads.member_call(callee, receiver, parts)? {
            return Ok(true);
        }
        self.reads.call_parts(parts)?;
        if let Some(spelled) = call.receiver {
            self.reads.whole_ty(spelled)?;
        }
        // A receiver operand 0 the call of a member its struct does
        // not declare passes (a trait's default) binds the callee's
        // `Self` whole, as upstream's call binds `_Self` to it.
        if let Some(value) = receiver.filter(|_| passes) {
            self.reads.whole_ty(value)?;
        }
        Ok(true)
    }

    /// Read `op`, which may run a member of a struct it names (a builtin
    /// such as `len` dispatches to its argument's `__len__`), whole: its
    /// attributes' `parts` and the type of each of its operands and
    /// results.
    fn dispatching(&self, op: Ptr<Operation>, parts: &[HeldPart]) -> Result<()> {
        let ctx = self.body.ctx;
        for part in parts {
            self.reads.whole(part)?;
        }
        let operation = op.deref(ctx);
        let dropped = &self.viewed.view.dropped;
        let values: Vec<Value> = operation
            .operands()
            .enumerate()
            .filter(|(index, _)| !dropped.contains(&(op, *index)))
            .map(|(_, value)| value)
            .chain(operation.results())
            .collect();
        drop(operation);
        for value in values {
            self.reads.whole_ty(value.get_type(ctx))?;
        }
        if let Some(dropped) = self.viewed.calls.get(&op).and_then(|call| call.dropped) {
            self.reads.whole_ty(dropped)?;
        }
        Ok(())
    }
}

/// Whether `op` runs no member and reads its values' types by their
/// layout alone: a built-in operator, a rebind, a field read, a struct
/// construction, a drop, an allocation and its lifetime markers, a
/// field address, a pointer conversion, a variant's payload or tag
/// address, a plain load or store, and a bitcast between views of one
/// layout ([`is_view_cast`]).
fn reads_layout_alone(ctx: &Context, op: Ptr<Operation>) -> bool {
    if Operation::is_op::<PointerBitcastOp>(op, ctx) {
        let to = op.deref(ctx).get_result(0).get_type(ctx);
        let from = op.deref(ctx).get_operand(0).get_type(ctx);
        return is_view_cast(ctx, to, from);
    }
    matches!(
        scalar_form(ctx, op),
        Some(ScalarForm::Binary(_) | ScalarForm::Unary(_))
    ) || Operation::is_op::<RebindOp>(op, ctx)
        || Operation::is_op::<FieldGetOp>(op, ctx)
        || Operation::is_op::<StructCreateOp>(op, ctx)
        || Operation::is_op::<DropRegOp>(op, ctx)
        || Operation::is_op::<StackAllocationOp>(op, ctx)
        || Operation::is_op::<StackAllocLifetimeStartOp>(op, ctx)
        || Operation::is_op::<StackAllocLifetimeEndOp>(op, ctx)
        || Operation::is_op::<StructGepOp>(op, ctx)
        || Operation::is_op::<PointerConvertOp>(op, ctx)
        || Operation::is_op::<RefToPointerOp>(op, ctx)
        || Operation::is_op::<VariantBitcastOp>(op, ctx)
        || Operation::is_op::<VariantDiscrGepOp>(op, ctx)
        || ((Operation::is_op::<LoadOp>(op, ctx) || Operation::is_op::<StoreOp>(op, ctx))
            && !is_atomic_access(ctx, op))
}

/// The ops of `block` and their regions, each before those it nests, but
/// those `dead` holds and everything they nest.
fn live_ops(
    ctx: &Context,
    block: Ptr<BasicBlock>,
    dead: &HashSet<Ptr<Operation>>,
) -> Vec<Ptr<Operation>> {
    let mut ops = Vec::new();
    let mut blocks = vec![block];
    while let Some(block) = blocks.pop() {
        for op in block.deref(ctx).iter(ctx) {
            if dead.contains(&op) {
                continue;
            }
            ops.push(op);
            blocks.extend(region_blocks(ctx, op));
        }
    }
    ops
}

/// The names of the `allocations` some op takes the address of, but a
/// lifetime marker, which reads nothing of it, and a terminator, which
/// only passes it on: a lowered body's read of the slot named after a
/// binder, of the uses `view` counts. A `lit.try` handler naming one among
/// `error_slots` reads it too.
fn census_slot_reads(
    ctx: &Context,
    view: &View,
    allocations: &[(String, Value)],
    error_slots: &HashSet<u32>,
) -> Result<HashSet<String>> {
    let mut reads = HashSet::new();
    for (name, address) in allocations {
        let taken = address.uses(ctx).iter().any(|using| {
            let user = using.user_op();
            view.counts(ctx, using)
                && !Operation::is_op::<StackAllocLifetimeStartOp>(user, ctx)
                && !Operation::is_op::<StackAllocLifetimeEndOp>(user, ctx)
                && user.deref(ctx).get_next().is_some()
        });
        if taken || error_slots.contains(&value_register(ctx, *address)?) {
            reads.insert(name.clone());
        }
    }
    Ok(reads)
}
