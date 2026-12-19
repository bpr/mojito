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
//! No callee's or nested body's removals are at hand: a member call, a
//! nested body, and a lifted body each read what keeping every parameter
//! would.

use std::collections::{HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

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
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::export_type;
use mojito_checked::checked::ComptimeSequence;
use mojito_mir::mir::{
    MirDeclarations, MirInstr, ParameterReads, Removals, StructReads, UnreadParameters,
    is_destroy_witness, is_view_cast, passes_receiver, receiver_value_ty,
};
use mojito_types::types::{ParamDecl, Ty};

/// The compile-time parameters of the `kgen.generator` or `kgen.func` `op`
/// that nothing in its body or its declaration's signature reads.
///
/// They are sorted by owner and slot, as MIR's census answers them of the
/// body `op` stands for with no callee's removals at hand
/// ([`mojito_mir::mir::unread_parameters_of`]).
///
/// The candidates and the signature are the declaration's, and the
/// structs, traits, and other functions the walk reads are those of
/// `types`. A function MIR does not declare, such as the module
/// initializer, has none.
///
/// # Errors
///
/// An op that is no function op, or whose declaration, ops, or types do
/// not export.
pub fn identify_unused_parameters(
    ctx: &Context,
    op: Ptr<Operation>,
    types: &TrivialTypes,
) -> Result<UnreadParameters> {
    let Some(block) = Operation::get_op::<GeneratorOp>(op, ctx)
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
        return Ok(UnreadParameters::default());
    };
    let declarations = types.declarations();
    let none: &Removals<'_> = &|_| None;
    let structs = StructReads::with_members(declarations, none);
    let Some(reads) = ParameterReads::new(
        &signature.symbol,
        &declaration,
        declarations,
        &structs,
        none,
        none,
    ) else {
        return Ok(UnreadParameters::default());
    };
    let mut census = Census {
        ctx,
        types,
        symbol: &signature.symbol,
        declarations,
        slot_binders: reads.slot_binders(),
        reads,
        exported: HashMap::new(),
        destroyed: Vec::new(),
        allocations: Vec::new(),
        error_slots: HashSet::new(),
    };
    let mut values: Vec<Value> = block.deref(ctx).arguments().collect();
    values.extend(defined_values(ctx, block));
    for value in values {
        let ty = census.value_ty(value)?;
        census.reads.layout_ty(&ty);
    }
    census.block(block, false)?;
    let Census {
        mut reads,
        destroyed,
        ..
    } = census;
    reads.destroyed(destroyed);
    let slot_reads = census_slot_reads(ctx, &census.allocations, &census.error_slots)?;
    Ok(reads.finish(&slot_reads))
}

/// One census in progress over a function op's body.
struct Census<'c, 'd, 'a> {
    ctx: &'c Context,
    types: &'c TrivialTypes,
    symbol: &'c str,
    declarations: &'d MirDeclarations,
    reads: ParameterReads<'d, 'a>,
    /// The candidates whose read takes a slot, by name.
    slot_binders: HashSet<&'d str>,
    /// The MIR type each value type read so far stands for.
    exported: HashMap<TypeHandle, Ty>,
    /// The type of each value a drop or a destroy witness tears down
    /// whole.
    destroyed: Vec<(Ty, bool)>,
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
        let ctx = self.ctx;
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
        let Some((_, body)) = ops.split_last() else {
            return Ok(());
        };
        for &op in body {
            self.op(op, in_match)?;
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
                let ty = self.value_ty(value)?;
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
        let instruction = export_instruction(ctx, self.types.params(), self.symbol, op)?;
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
                let dying = self.value_ty(op.deref(ctx).get_operand(0))?;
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
                let value = self.value_ty(op.deref(ctx).get_result(0))?;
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
            } if Operation::is_op::<CallMethodOp>(op, ctx) => {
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
            let to = self.value_ty(op.deref(ctx).get_result(0))?;
            let from = self.value_ty(op.deref(ctx).get_operand(0))?;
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
        let values: Vec<Value> = operation.operands().chain(operation.results()).collect();
        drop(operation);
        for value in values {
            let ty = self.value_ty(value)?;
            self.reads.whole_ty(&ty);
        }
        Ok(())
    }

    /// The type of the operand or result of `op` named after `register`.
    fn register_ty(&mut self, op: Ptr<Operation>, register: u32) -> Result<Option<Ty>> {
        let ctx = self.ctx;
        let operation = op.deref(ctx);
        let named = operation
            .operands()
            .chain(operation.results())
            .find(|value| value_register(ctx, *value).is_ok_and(|named| named == register));
        drop(operation);
        named.map(|value| self.value_ty(value)).transpose()
    }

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
}

/// The names of the `allocations` some op takes the address of, but a
/// lifetime marker, which reads nothing of it, and a terminator, which
/// only passes it on: a lowered body's read of the slot named after a
/// binder. A `lit.try` handler naming one among `error_slots` reads it
/// too.
fn census_slot_reads(
    ctx: &Context,
    allocations: &[(String, Value)],
    error_slots: &HashSet<u32>,
) -> Result<HashSet<String>> {
    let mut reads = HashSet::new();
    for (name, address) in allocations {
        let taken = address.uses(ctx).iter().any(|using| {
            let user = using.user_op();
            !Operation::is_op::<StackAllocLifetimeStartOp>(user, ctx)
                && !Operation::is_op::<StackAllocLifetimeEndOp>(user, ctx)
                && user.deref(ctx).get_next().is_some()
        });
        if taken || error_slots.contains(&value_register(ctx, *address)?) {
            reads.insert(name.clone());
        }
    }
    Ok(reads)
}
