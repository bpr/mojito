//! Which compile-time parameters a function's body and signature never
//! read: the census upstream's `RemoveUnusedParams` takes of a generator
//! by walking every attribute and type its ops hold.
//!
//! Pliron has no walker over a type's or an attribute's parts, so each op
//! is read as the MIR instruction it stands for ([`export_instruction`]),
//! and each value type as the MIR type, by MIR's walk
//! ([`ParameterReads`]), which [`mojito_mir::mir::unread_parameters_of`]
//! drives over a MIR body. Every value an op holds and every type a value
//! has is read by its lowered layout, as upstream's walk reads the
//! structural types `LowerLIT` left; an op that may run a member of a type
//! it names reads its attributes and its values' types whole, as do a
//! constant, a compile-time condition or sequence, a declared callee's
//! parameter arguments, and everything an `hlcf.match` nests. A copy or
//! move reads what its lifecycle member reads of the value's type, a call
//! of a copy or move constructor or a destructor the struct's member table
//! records reads as the copy, move, or drop it lowers, and a drop or a
//! destroy witness reads the `__deinit__` of every struct its value
//! reaches. A binder whose read takes a slot is read when an op takes the
//! address of the allocation named after it.
//!
//! The body is read as upstream's walk callees first leaves it, as MIR's
//! `remove_unused_params` reads it: without the arguments the function
//! removed and the operands each call passes for its callee's removed
//! arguments ([`Body::view`]), its signature with those arguments gone,
//! and without the arguments each call passes for its callee's removed
//! parameters, each op that only computed one erased
//! ([`Body::erase_forward_chains`]). Each op so rewritten is read as MIR's
//! view rewrites the instruction it stands for
//! ([`mojito_mir::mir::drop_removed_argument_operands`],
//! [`mojito_mir::mir::drop_removed_parameter_arguments`]). A member call,
//! a lifecycle member, and a nested or lifted body read only what their
//! removals kept, when those are at hand. A self-recursive call is assumed
//! to remove the parameters it passes as themselves, narrowed until that
//! holds (`isRecursive`).

use std::collections::{BTreeSet, HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::{DefiningEntity, Value};

use crate::export::{
    ScalarForm, defined_values, export_function_declaration, export_instruction, scalar_form,
    value_register,
};
use crate::hlcf::ops::{ComptimeForOp, ComptimeIfOp, IfOp, LoopOp, MatchOp};
use crate::kgen::aggregate::StructCreateOp;
use crate::kgen::call::CallOp;
use crate::kgen::comptime::RebindOp;
use crate::kgen::constant::{ParamConstantOp, export_const};
use crate::kgen::memory::StructGepOp;
use crate::kgen::ops::{FuncOp, GeneratorOp, Signature};
use crate::kgen::param::export_param;
use crate::kgen::pog::OptionalNumber;
use crate::lit::ops::TryOp;
use crate::lit::pointer::RefToPointerOp;
use crate::mojito::aggregate::FieldGetOp;
use crate::mojito::call::CallMethodOp;
use crate::mojito::lifecycle::{DropRegOp, ValueCopyOp};
use crate::mojito::memory::PointerConvertOp;
use crate::mojito::scalar::OperatorCallOp;
use crate::pop::atomic::is_atomic_access;
use crate::pop::memory::{
    LoadOp, PointerBitcastOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp,
    StackAllocationOp, StoreOp,
};
use crate::pop::variant::{VariantBitcastOp, VariantDiscrGepOp};
use crate::rewriter::{nested_ops, region_blocks};
use crate::transforms::callees::Callees;
use crate::transforms::forward_view::{Body, View};
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::export_type;
use mojito_checked::checked::ComptimeSequence;
use mojito_mir::mir::{
    ForwardedParameters, MirDeclarations, MirFunctionDeclaration, MirInstr, MirParamArg,
    ParameterReads, RecursiveReceiver, Removals, StructReads, UnreadParameters,
    declaration_without_arguments, direct_call_target, drop_removed_argument_operands,
    drop_removed_parameter_arguments, is_destroy_witness, is_view_cast, passes_receiver,
    receiver_value_ty, recursive_call,
};
use mojito_types::param_expr::ParamId;
use mojito_types::types::{ParamDecl, Ty};

/// The removals of the bodies a function's body names, which its census
/// reads through, each `None` when not at hand.
pub struct CalleeRemovals<'r, 'a> {
    /// Each direct callee's removed arguments, by slot.
    pub arguments: &'r dyn Fn(&str) -> Option<&'a [u32]>,
    /// Each callee's removed compile-time parameters: a direct callee's, a
    /// member's a call or a copy, move, or drop runs.
    pub parameters: &'r Removals<'a>,
    /// Each nested or lifted body's removed parameters.
    pub nested: &'r Removals<'a>,
}

/// The compile-time parameters of the `kgen.generator` or `kgen.func` `op`
/// that nothing in its body or signature reads, beside the callees that
/// relied on.
///
/// It is MIR's `unread_parameters_through_calls` over the body `op` stands
/// for.
///
/// The function removed the arguments `removed_args`, so its body and
/// signature are read without them, and each call passes nothing for its
/// callee's `removals`, the callee's declaration read from `callees`. The
/// candidates and the signature are the declaration's, and the structs,
/// traits, and other functions the walk reads are those of `types`. A
/// function MIR does not declare, such as the module initializer, has
/// none.
///
/// # Errors
///
/// An op that is no function op, or whose declaration, ops, or types do
/// not export.
pub fn identify_unused_parameters(
    ctx: &Context,
    op: Ptr<Operation>,
    callees: &Callees,
    types: &TrivialTypes,
    removed_args: &[u32],
    removals: &CalleeRemovals<'_, '_>,
) -> Result<ForwardedParameters> {
    let Some(entry) = Operation::get_op::<GeneratorOp>(op, ctx)
        .map(|generator| generator.body(ctx))
        .or_else(|| Operation::get_op::<FuncOp>(op, ctx).map(|func| func.body(ctx)))
    else {
        return input_err!(
            op.deref(ctx).loc(),
            "a parameter census reads a `kgen.generator` or a `kgen.func`"
        );
    };
    let signature = Signature::of(ctx, op)?;
    let Some(declaration) = export_function_declaration(ctx, types.params(), op, &signature)?
    else {
        return Ok(ForwardedParameters::default());
    };
    let symbol = signature.symbol.as_str();
    let body = Body {
        ctx,
        function: op,
        ops: nested_ops(ctx, op),
        symbol,
        declaration: &declaration,
        callees,
        types,
        destroy_indexes: &HashSet::new(),
    };
    let mut values = ValueTypes {
        ctx,
        types,
        exported: HashMap::new(),
    };
    let reduced = Reduced::of(&body, entry, removed_args, removals.arguments, &mut values)?;
    let declaration = if removed_args.is_empty() {
        declaration.clone()
    } else {
        declaration_without_arguments(&declaration, removed_args)
    };
    let mut recursive = reduced.self_forwarded_parameters(&mut values)?;
    loop {
        let callee_removals = |callee: &str| {
            if callee == symbol && !recursive.is_empty() {
                Some(recursive.as_slice())
            } else {
                (removals.parameters)(callee)
            }
        };
        let nested = |name: &str| (removals.nested)(name);
        let forwards = reduced.without_removed_forwards(&callee_removals)?;
        let unread = census(
            &reduced,
            &forwards,
            &declaration,
            (&nested, &callee_removals),
            &mut values,
        )?;
        let removed = |callee: &str| callee_removals(callee).unwrap_or_default().to_vec();
        let mut discounted: Vec<(String, Vec<ParamId>)> = forwards
            .discounted
            .iter()
            .map(|callee| (callee.clone(), removed(callee)))
            .collect();
        for callee in &unread.member_callees {
            if !discounted.iter().any(|(seen, _)| seen == callee) {
                discounted.push((callee.clone(), removed(callee)));
            }
        }
        let unread = unread.params;
        let kept = recursive.len();
        recursive.retain(|id| unread.contains(id));
        if recursive.len() == kept {
            discounted.sort();
            return Ok(ForwardedParameters { unread, discounted });
        }
    }
}

/// A function op's body read without the arguments it removed, as MIR's
/// `without_removed_arguments` leaves the body its argument view left.
struct Reduced<'b> {
    body: &'b Body<'b>,
    entry: Ptr<BasicBlock>,
    /// The body without each operand its calls pass for their callees'
    /// removed arguments, its own included, and without the spill of each
    /// argument it removed.
    view: View,
    /// Whether building the view erased what only computed a dropped
    /// operand, pruning the region results nothing reads.
    erased: bool,
    /// The entry arguments the function removed that nothing reads, whose
    /// types the body no longer holds.
    retired: HashSet<Value>,
    /// Each call op as the view rewrites the instruction it stands for.
    rewritten: HashMap<Ptr<Operation>, Rewritten>,
}

impl<'b> Reduced<'b> {
    /// The body of `body`, whose entry block is `entry`, without the
    /// arguments `removed_args` and each call's operands for its callee's
    /// removed arguments, `arguments(callee)`.
    fn of<'a>(
        body: &'b Body<'b>,
        entry: Ptr<BasicBlock>,
        removed_args: &[u32],
        arguments: &dyn Fn(&str) -> Option<&'a [u32]>,
        values: &mut ValueTypes<'_>,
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
        let declarations = body.types.declarations();
        let mut rewritten = HashMap::new();
        let mut fresh_register = u32::MAX / 2;
        for op in live_ops(ctx, entry, &view.dead) {
            if !is_call(ctx, op) {
                continue;
            }
            let mut instruction = export_instruction(ctx, body.types.params(), body.symbol, op)?;
            if direct_call_target(&instruction)
                .and_then(own)
                .is_none_or(<[u32]>::is_empty)
            {
                continue;
            }
            let operands: Vec<Value> = op.deref(ctx).operands().collect();
            let mut operand_types = Vec::with_capacity(operands.len());
            for operand in operands {
                if let Ok(register) = value_register(ctx, operand) {
                    operand_types.push((register, values.value_ty(operand)?));
                }
            }
            if let Some((_, fresh)) = drop_removed_argument_operands(
                &mut instruction,
                operand_types,
                &mut fresh_register,
                declarations,
                &own,
            ) {
                let fresh = fresh.into_iter().collect();
                rewritten.insert(op, Rewritten { instruction, fresh });
            }
        }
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
        Ok(Self {
            body,
            entry,
            view,
            erased,
            retired,
            rewritten,
        })
    }

    /// The compile-time parameters every call of the function itself
    /// passes as themselves ([`mojito_mir::mir::RecursiveCall`]); none when
    /// it never calls itself.
    fn self_forwarded_parameters(&self, values: &mut ValueTypes<'_>) -> Result<Vec<ParamId>> {
        let ctx = self.body.ctx;
        let declarations = self.body.types.declarations();
        let symbol = self.body.symbol;
        let mut forwarded: Option<Vec<ParamId>> = None;
        for op in live_ops(ctx, self.entry, &self.view.dead) {
            if !is_call(ctx, op) {
                continue;
            }
            let rewritten = self.rewritten.get(&op);
            let exported;
            let instruction = if let Some(rewritten) = rewritten {
                &rewritten.instruction
            } else {
                exported = export_instruction(ctx, self.body.types.params(), symbol, op)?;
                &exported
            };
            let Some(call) = recursive_call(symbol, instruction, declarations) else {
                continue;
            };
            let fresh = rewritten.map(|rewritten| &rewritten.fresh);
            let receiver = match call.receiver {
                RecursiveReceiver::Spelled(ty) => Some(ty.clone()),
                RecursiveReceiver::Leading(register)
                | RecursiveReceiver::Receiver(register)
                | RecursiveReceiver::Operand(register) => {
                    values.register_ty(op, register.0, fresh)?
                }
                RecursiveReceiver::None => None,
            };
            let itself = call.forwarded_parameters(symbol, receiver.as_ref(), declarations);
            match &mut forwarded {
                Some(ids) => ids.retain(|id| itself.contains(id)),
                None => forwarded = Some(itself),
            }
        }
        Ok(forwarded.unwrap_or_default())
    }

    /// The body read with each call passing no argument for its callee's
    /// `removed` parameters, and with what only computed one erased, as
    /// MIR's `without_removed_forwards` views it.
    fn without_removed_forwards<'r>(
        &self,
        removed: &dyn Fn(&str) -> Option<&'r [ParamId]>,
    ) -> Result<Forwards> {
        let ctx = self.body.ctx;
        let declarations = self.body.types.declarations();
        let mut view = self.view.clone();
        let mut rewritten = self.rewritten.clone();
        let mut discounted = BTreeSet::new();
        for op in live_ops(ctx, self.entry, &self.view.dead) {
            if !Operation::is_op::<CallOp>(op, ctx) && !Operation::is_op::<CallMethodOp>(op, ctx) {
                continue;
            }
            let mut call = match rewritten.get(&op) {
                Some(call) => call.clone(),
                None => Rewritten {
                    instruction: export_instruction(
                        ctx,
                        self.body.types.params(),
                        self.body.symbol,
                        op,
                    )?,
                    fresh: HashMap::new(),
                },
            };
            let held: Vec<bool> = param_arguments(&call.instruction)
                .iter()
                .map(|argument| argument.value.is_some())
                .collect();
            let Some(callee) =
                drop_removed_parameter_arguments(&mut call.instruction, declarations, removed)
            else {
                continue;
            };
            discounted.insert(callee);
            // The compile-time arguments' registers are the call's last
            // operands, one per argument holding one.
            let operands = op.deref(ctx).get_num_operands();
            let first = operands - held.iter().filter(|held| **held).count();
            let kept = param_arguments(&call.instruction);
            let mut index = first;
            for (at, held) in held.iter().enumerate() {
                if *held {
                    if kept.get(at).is_none_or(|argument| argument.value.is_none()) {
                        view.dropped.insert((op, index));
                    }
                    index += 1;
                }
            }
            rewritten.insert(op, call);
        }
        let erased = !discounted.is_empty();
        if erased {
            self.body.erase_forward_chains(&mut view)?;
        }
        let live = live_ops(ctx, self.entry, &view.dead).into_iter().collect();
        Ok(Forwards {
            view,
            erased: erased || self.erased,
            rewritten,
            discounted,
            live,
        })
    }
}

/// An op as a view rewrites the instruction it stands for.
#[derive(Clone)]
struct Rewritten {
    instruction: MirInstr,
    /// The type of each register the instruction names that no value of
    /// the body is: a receiver its call passes none of.
    fresh: HashMap<u32, Ty>,
}

/// The body a census reads: a [`Reduced`] body whose calls pass nothing
/// for their callees' removed parameters.
struct Forwards {
    view: View,
    /// Whether a view erased what only computed a dropped operand.
    erased: bool,
    rewritten: HashMap<Ptr<Operation>, Rewritten>,
    /// The callees whose calls dropped an argument.
    discounted: BTreeSet<String>,
    /// The ops of the body the view keeps, those nested in a kept op
    /// included.
    live: HashSet<Ptr<Operation>>,
}

impl Forwards {
    /// Whether the body the census reads still defines `value`, a value of
    /// `reduced`: no retired argument, no result or region argument of an
    /// erased op, and no region result a view pruned.
    fn defines(&self, ctx: &Context, reduced: &Reduced<'_>, value: Value) -> bool {
        match value.defining_entity() {
            DefiningEntity::Op(op) => {
                self.live.contains(&op)
                    && !(self.erased
                        && (Operation::is_op::<IfOp>(op, ctx)
                            || Operation::is_op::<LoopOp>(op, ctx))
                        && !self.view.read(ctx, value))
            }
            DefiningEntity::Block(block) if block == reduced.entry => {
                !reduced.retired.contains(&value)
            }
            DefiningEntity::Block(block) => block
                .deref(ctx)
                .get_parent_op(ctx)
                .is_some_and(|op| self.live.contains(&op)),
        }
    }
}

/// Take the census of `reduced`'s function, so `declaration`, over the
/// body `forwards` leaves, a nested or lifted body reading what `nested`
/// answers it kept and a member call what `callees` answers its member
/// kept.
fn census<'a>(
    reduced: &Reduced<'_>,
    forwards: &Forwards,
    declaration: &MirFunctionDeclaration,
    (nested, callees): (&Removals<'a>, &Removals<'a>),
    values: &mut ValueTypes<'_>,
) -> Result<UnreadParameters> {
    let body = reduced.body;
    let ctx = body.ctx;
    let declarations = body.types.declarations();
    let structs = StructReads::with_members(declarations, callees);
    let Some(reads) = ParameterReads::new(
        body.symbol,
        declaration,
        declarations,
        &structs,
        nested,
        callees,
    ) else {
        return Ok(UnreadParameters::default());
    };
    let mut census = Census {
        ctx,
        types: body.types,
        symbol: body.symbol,
        declarations,
        slot_binders: reads.slot_binders(),
        reads,
        forwards,
        values,
        destroyed: Vec::new(),
        allocations: Vec::new(),
        error_slots: HashSet::new(),
    };
    let entry = reduced.entry;
    let mut defined: Vec<Value> = entry.deref(ctx).arguments().collect();
    defined.extend(defined_values(ctx, entry));
    for value in defined {
        if forwards.defines(ctx, reduced, value) {
            let ty = census.values.value_ty(value)?;
            census.reads.layout_ty(&ty);
        }
    }
    // A receiver a kept call passes none of is a register of its type.
    for (op, rewritten) in &forwards.rewritten {
        if forwards.live.contains(op) {
            for ty in rewritten.fresh.values() {
                census.reads.layout_ty(ty);
            }
        }
    }
    census.block(entry, false)?;
    let Census {
        mut reads,
        destroyed,
        allocations,
        error_slots,
        ..
    } = census;
    reads.destroyed(destroyed);
    let slot_reads = census_slot_reads(ctx, &forwards.view, &allocations, &error_slots)?;
    Ok(reads.finish(&slot_reads))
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

/// Whether `op` is a direct call a view rewrites: a `kgen.call`, a
/// `mojito.call_method`, or a `mojito.operator_call`.
fn is_call(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<CallOp>(op, ctx)
        || Operation::is_op::<CallMethodOp>(op, ctx)
        || Operation::is_op::<OperatorCallOp>(op, ctx)
}

/// The compile-time arguments of the call `instruction`, a direct or a
/// method call; none for any other instruction.
fn param_arguments(instruction: &MirInstr) -> &[MirParamArg] {
    match instruction {
        MirInstr::Call { param_arg_regs, .. } | MirInstr::MethodCall { param_arg_regs, .. } => {
            param_arg_regs
        }
        _ => &[],
    }
}

/// The MIR types of a body's values, each exported once.
struct ValueTypes<'c> {
    ctx: &'c Context,
    types: &'c TrivialTypes,
    /// The MIR type each value type read so far stands for.
    exported: HashMap<TypeHandle, Ty>,
}

impl ValueTypes<'_> {
    /// The MIR type of `value`.
    fn value_ty(&mut self, value: Value) -> Result<Ty> {
        let handle = value.get_type(self.ctx);
        if let Some(ty) = self.exported.get(&handle) {
            return Ok(ty.clone());
        }
        let ty = export_type(self.ctx, self.types.params(), handle)?;
        self.exported.insert(handle, ty.clone());
        Ok(ty)
    }

    /// The type of the register `register` the instruction `op` stands
    /// for names: a `fresh` one's, or that of the operand or result named
    /// after it.
    fn register_ty(
        &mut self,
        op: Ptr<Operation>,
        register: u32,
        fresh: Option<&HashMap<u32, Ty>>,
    ) -> Result<Option<Ty>> {
        if let Some(ty) = fresh.and_then(|fresh| fresh.get(&register)) {
            return Ok(Some(ty.clone()));
        }
        let ctx = self.ctx;
        let operation = op.deref(ctx);
        let named = operation
            .operands()
            .chain(operation.results())
            .find(|value| value_register(ctx, *value).is_ok_and(|named| named == register));
        drop(operation);
        named.map(|value| self.value_ty(value)).transpose()
    }
}

/// One census in progress over a function op's body.
struct Census<'c, 'd, 'a, 'v, 't> {
    ctx: &'c Context,
    types: &'c TrivialTypes,
    symbol: &'c str,
    declarations: &'d MirDeclarations,
    reads: ParameterReads<'d, 'a>,
    /// The candidates whose read takes a slot, by name.
    slot_binders: HashSet<&'d str>,
    /// The view of the body the census reads.
    forwards: &'c Forwards,
    values: &'v mut ValueTypes<'t>,
    /// The type of each value a drop or a destroy witness tears down
    /// whole.
    destroyed: Vec<(Ty, bool)>,
    /// Each allocation named after a candidate in `slot_binders`, by its
    /// name.
    allocations: Vec<(String, Value)>,
    /// The error slots the body's `lit.try` handlers name, by register.
    error_slots: HashSet<u32>,
}

impl Census<'_, '_, '_, '_, '_> {
    /// Read the ops of `block` and of their regions, but its terminator,
    /// which names only values; `in_match` when an `hlcf.match` nests it.
    fn block(&mut self, block: Ptr<BasicBlock>, in_match: bool) -> Result<()> {
        let ctx = self.ctx;
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
        let Some((_, body)) = ops.split_last() else {
            return Ok(());
        };
        for &op in body {
            if !self.forwards.view.dead.contains(&op) {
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
        let ctx = self.ctx;
        let params = self.types.params();
        let mut nested = in_match;
        if let Some(try_op) = Operation::get_op::<TryOp>(op, ctx) {
            let slots = try_op
                .error_slots(ctx)
                .map_or_else(Vec::new, |slots| slots.0);
            self.error_slots
                .extend(slots.into_iter().filter_map(|slot| match slot {
                    OptionalNumber::Some(register) => Some(register),
                    OptionalNumber::Absent => None,
                }));
        } else if Operation::is_op::<MatchOp>(op, ctx) {
            nested = true;
            let operation = op.deref(ctx);
            let mut values: Vec<Value> = operation.results().collect();
            for region in operation.regions() {
                for block in region.deref(ctx).iter(ctx) {
                    values.extend(block.deref(ctx).arguments());
                }
            }
            drop(operation);
            for value in values {
                let ty = self.values.value_ty(value)?;
                self.reads.whole_ty(&ty);
            }
        } else if let Some(comptime_if) = Operation::get_op::<ComptimeIfOp>(op, ctx) {
            let Some(conds) = comptime_if.conds(ctx) else {
                return input_err!(
                    op.deref(ctx).loc(),
                    "an `hlcf.comptime_if` carries its conditions"
                );
            };
            let values = conds
                .iter()
                .map(|cond| export_const(ctx, params, cond))
                .collect::<Result<Vec<_>>>()?;
            self.reads.layout(&values);
            self.reads.whole(&values);
        } else if let Some(comptime_for) = Operation::get_op::<ComptimeForOp>(op, ctx) {
            let sequence = comptime_for.sequence(ctx)?;
            let param = |attr| export_param(ctx, params, attr);
            let binder = sequence.param_decl.reference()?;
            let source = ComptimeSequence {
                initial: param(&sequence.initial)?,
                has_next: param(&sequence.has_next)?,
                next_iter: param(&sequence.get_next_iter)?,
                next_value: param(&sequence.next_value)?,
            };
            self.reads.layout(&binder);
            self.reads.layout(&source);
            self.reads.whole(&binder);
            self.reads.whole(&source);
        } else if !Operation::is_op::<IfOp>(op, ctx) && !Operation::is_op::<LoopOp>(op, ctx) {
            self.instruction(op, in_match)?;
        }
        let regions: Vec<_> = op.deref(ctx).regions().collect();
        for region in regions {
            let blocks: Vec<Ptr<BasicBlock>> = region.deref(ctx).iter(ctx).collect();
            for block in blocks {
                self.block(block, nested)?;
            }
        }
        Ok(())
    }

    /// Read the op `op`, which holds no region, as the instruction it
    /// stands for: by its layout, and whole as its kind says.
    fn instruction(&mut self, op: Ptr<Operation>, in_match: bool) -> Result<()> {
        let ctx = self.ctx;
        let instruction = match self.forwards.rewritten.get(&op) {
            Some(rewritten) => rewritten.instruction.clone(),
            None => export_instruction(ctx, self.types.params(), self.symbol, op)?,
        };
        self.reads.layout(&instruction);
        if in_match {
            self.reads.whole(&instruction);
        }
        match &instruction {
            MirInstr::StackAllocation {
                name: Some(name), ..
            } if self.slot_binders.contains(name.as_str()) => {
                let address = op.deref(ctx).get_result(0);
                self.allocations.push((name.clone(), address));
            }
            MirInstr::Drop { .. } => {
                let dying = self.values.value_ty(op.deref(ctx).get_operand(0))?;
                self.destroyed.push((dying, true));
            }
            MirInstr::CallParam { callee, .. } if is_destroy_witness(callee) => {
                self.destroyed.push((callee.ty.clone(), true));
            }
            _ => {}
        }
        if self.reads_layout_alone(op)? {
            return Ok(());
        }
        match &instruction {
            MirInstr::Const { k, .. } if Operation::is_op::<ParamConstantOp>(op, ctx) => {
                self.reads.whole(k);
            }
            MirInstr::CopyValue { .. } | MirInstr::MoveValue { .. } => {
                let member = if Operation::is_op::<ValueCopyOp>(op, ctx) {
                    "__copyinit__"
                } else {
                    "__moveinit__"
                };
                let value = self.values.value_ty(op.deref(ctx).get_result(0))?;
                self.reads.member(&value, member);
            }
            MirInstr::Call {
                func,
                dest,
                args,
                raises,
                receiver,
                param_arg_regs,
                instantiated_args,
                ..
            } if Operation::is_op::<CallOp>(op, ctx) => {
                let parts = (raises, param_arg_regs, instantiated_args);
                let own_recorded =
                    |own: &[&ParamDecl]| own.is_empty() || instantiated_args.len() >= own.len();
                let constructed = self.register_ty(op, dest.0)?;
                let receiver_value = args
                    .first()
                    .map(|argument| self.register_ty(op, argument.0))
                    .transpose()?
                    .flatten()
                    .map(|ty| receiver_value_ty(&ty).clone());
                if self
                    .reads
                    .constructor_call(&func.0, constructed.as_ref(), &parts, own_recorded)
                    || self.reads.destructor_call(
                        &func.0,
                        receiver_value.as_ref(),
                        &parts,
                        own_recorded,
                    )
                {
                    return Ok(());
                }
                let Some(declaration) = self.declarations.function(&func.0) else {
                    return self.dispatching(op, &instruction);
                };
                let passes = passes_receiver(declaration);
                if passes
                    && self.reads.member_call(
                        &func.0,
                        receiver_value.as_ref(),
                        &parts,
                        own_recorded,
                    )
                {
                    return Ok(());
                }
                self.reads.whole(raises);
                self.reads.whole(receiver);
                self.reads.whole(param_arg_regs);
                self.reads.whole(instantiated_args);
                // A receiver operand 0 the call of a member its struct does
                // not declare passes (a trait's default) binds the callee's
                // `Self` whole, as upstream's call binds `_Self` to it.
                if let Some(value) = receiver_value.filter(|_| passes) {
                    self.reads.whole(&value);
                }
            }
            MirInstr::MethodCall {
                recv,
                resolved: Some(callee),
                raises,
                param_arg_regs,
                instantiated_args,
                ..
            } if Operation::is_op::<CallMethodOp>(op, ctx)
                || Operation::is_op::<OperatorCallOp>(op, ctx) =>
            {
                let receiver = self.register_ty(op, recv.0)?;
                let receiver = receiver.as_ref().map(receiver_value_ty);
                let parts = (raises, param_arg_regs, instantiated_args);
                if !self.reads.member_call(callee, receiver, &parts, |own| {
                    own.is_empty() || instantiated_args.len() >= own.len()
                }) {
                    self.dispatching(op, &instruction)?;
                }
            }
            MirInstr::BinOp {
                a,
                resolved: Some(callee),
                raises,
                ..
            } if Operation::is_op::<OperatorCallOp>(op, ctx) => {
                let receiver = self.register_ty(op, a.0)?;
                let receiver = receiver.as_ref().map(receiver_value_ty);
                if !self
                    .reads
                    .member_call(callee, receiver, raises, |own| own.is_empty())
                {
                    self.dispatching(op, &instruction)?;
                }
            }
            _ => self.dispatching(op, &instruction)?,
        }
        Ok(())
    }

    /// Whether `op` runs no member and reads its values' types by their
    /// layout alone: a built-in operator, a rebind, a field read, a struct
    /// construction, a drop, an allocation and its lifetime markers, a
    /// field address, a pointer conversion, a variant's payload or tag
    /// address, a plain load or store, and a bitcast between views of one
    /// layout ([`is_view_cast`]).
    fn reads_layout_alone(&mut self, op: Ptr<Operation>) -> Result<bool> {
        let ctx = self.ctx;
        if Operation::is_op::<PointerBitcastOp>(op, ctx) {
            let to = self.values.value_ty(op.deref(ctx).get_result(0))?;
            let from = self.values.value_ty(op.deref(ctx).get_operand(0))?;
            return Ok(is_view_cast(&to, &from));
        }
        Ok(matches!(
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
                && !is_atomic_access(ctx, op)))
    }

    /// Read `op`, which may run a member of a struct it names (a builtin
    /// such as `len` dispatches to its argument's `__len__`), whole: the
    /// instruction it stands for and the type of each of its operands and
    /// results.
    fn dispatching(&mut self, op: Ptr<Operation>, instruction: &MirInstr) -> Result<()> {
        self.reads.whole(instruction);
        let operation = op.deref(self.ctx);
        let dropped = &self.forwards.view.dropped;
        let values: Vec<Value> = operation
            .operands()
            .enumerate()
            .filter(|(index, _)| !dropped.contains(&(op, *index)))
            .map(|(_, value)| value)
            .chain(operation.results())
            .collect();
        drop(operation);
        for value in values {
            let ty = self.values.value_ty(value)?;
            self.reads.whole_ty(&ty);
        }
        // A receiver a rewritten call passes none of is a register of its
        // type.
        if let Some(rewritten) = self.forwards.rewritten.get(&op) {
            for ty in rewritten.fresh.values() {
                self.reads.whole_ty(ty);
            }
        }
        Ok(())
    }

    /// The type of the register `register` the instruction `op` stands for
    /// names.
    fn register_ty(&mut self, op: Ptr<Operation>, register: u32) -> Result<Option<Ty>> {
        let fresh = self
            .forwards
            .rewritten
            .get(&op)
            .map(|rewritten| &rewritten.fresh);
        self.values.register_ty(op, register, fresh)
    }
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
