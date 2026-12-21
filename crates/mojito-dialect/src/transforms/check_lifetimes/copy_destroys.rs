//! Copy elision at a dying source, upstream's `optimizeCopyDestroys`
//! (`LowerLIT/CheckLifetimes.cpp`), which MIR's `analysis::copy_elision`
//! is the oracle of, over the body the destructor insertion left.
//!
//! A copy whose source dies right at it becomes the source's move: a copy
//! construction (a `kgen.call` of a struct's `__copyinit__` or a
//! `mojito.value_copy`) of a whole slot loaded just before it, whose
//! `mojito.destroy` follows it or its binding in the run of deaths, and a
//! slot's `lit.ref_load` copy whose slot dies there, become a
//! `lit.load_consume` of the slot, and the death goes. A copy an owned
//! parameter takes at its call's setup becomes the slot's forwarding; one
//! bound to the call-result slot of an owned parameter hands the call the
//! source itself, and one bound to the call-result slot of a read
//! parameter lends it: the call's load re-roots at the source, whose span
//! names the source as its origin, and the slot's deaths become the
//! source's. A copy or a constant whose one use is its `mojito.drop_reg`
//! goes with it. A register-passable copy read through a fresh
//! `mojito.ref_make` of a whole slot reads the slot's place instead.
//! The rules and their limits are MIR's, documented there; the two copies
//! share [`mojito_mir::mir::destructor_rules`].
//!
//! The rewrite is a peephole over MIR's instruction positions: a block's
//! ops other than a place's steps, a slot's `lit.var_decl`, and its
//! terminator. Every fact is read before the first edit, as MIR reads its
//! facts of the function once, into a view of the body the rewrite then
//! edits as MIR edits its instructions; the edits to the ops are made
//! last ([`apply`]). A lent slot's deaths renamed are its whole
//! `mojito.destroy`s, as MIR renames its `DropVar`s.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::OneOpdInterface;
use pliron::common_traits::Named;
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::{Op, op_cast};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_ast::ast::ArgConvention;
use mojito_mir::mir::destructor_rules::{copy_elidable, is_call_result_slot, is_copy_initializer};
use mojito_mir::mir::{MirDeclarations, UseMode, passes_receiver};
use mojito_types::types::Ty;

use super::destructors::stores::slot_type;
use super::facts::{Body, VarId, place_step, through};
use super::loans::LoanFacts;
use super::register_ends::RegisterEnds;
use crate::export::mir_ordered_ops;
use crate::kgen::call::{CallOp, CallOpInterface, RaiseEdgeInterface};
use crate::kgen::constant::ParamConstantOp;
use crate::kgen::pog::OptionalNumber;
use crate::lit::ops::TryOp;
use crate::lit::var::{Access, LoadConsumeOp, RefLoadOp, RefStoreOp, VarDeclOp};
use crate::location::set_result_origin;
use crate::mojito::OptionalName;
use crate::mojito::call::{CallMethodOp, name_of};
use crate::mojito::lifecycle::{DestroyOp, DropRegOp, ValueCopyOp};
use crate::mojito::slot::{PayloadUseMode, RefMakeOp, VarDeclareOp, VarStoreAttr, VarUseAttr};
use crate::rewriter::{nested_ops, region_blocks};

/// The edits copy elision makes to one body, in the order it decided
/// them.
pub(super) struct CopyDestroys {
    edits: Vec<Edit>,
    lent: Vec<Loan>,
    /// Each slot value, by its slot.
    slots: Vec<Value>,
}

/// Decide the copy elision of the generator `function`, read through
/// `body`, its owned values' ends `ends`, and its slots' reads `loans`.
///
/// # Errors
///
/// A place, slot, or type the readers do not read.
pub(super) fn plan(
    ctx: &Context,
    function: Ptr<Operation>,
    body: &Body<'_>,
    ends: &RegisterEnds,
    loans: &LoanFacts,
) -> Result<CopyDestroys> {
    let slots = body.slots;
    let declarations = body.reader.types.declarations();
    let mut mentions: HashMap<VarId, usize> = HashMap::new();
    let mut forwarded = HashSet::new();
    for op in mir_ordered_ops(ctx, function) {
        forwarded.extend(ends.forwarded(op).iter().copied());
        let named = loans
            .uses(op)
            .iter()
            .copied()
            .chain(body.defined_slot(op)?)
            .chain(body.moved_slots(op)?);
        for var in named {
            *mentions.entry(var).or_default() += 1;
        }
    }
    let mut values = vec![None; slots.names.len()];
    for (value, slot) in &slots.values {
        values[*slot as usize] = Some(*value);
    }
    let values: Vec<Value> = values
        .into_iter()
        .map(|value| value.map_or_else(|| body.shape(), Ok))
        .collect::<Result<_>>()?;
    let mut slot_tys = Vec::with_capacity(values.len());
    for slot in 0..values.len() {
        slot_tys.push(slot_type(ctx, body, slot as VarId)?);
    }
    let reading = Reading {
        ctx,
        body,
        loans,
        declarations,
    };
    let mut units = reading.block(slots.entry)?;
    let elision = Elision {
        ctx,
        names: &slots.names,
        declarations,
        slot_tys,
        mentions,
        forwarded,
    };
    let mut rewrite = Rewrite {
        elision: &elision,
        edits: Vec::new(),
        lent: Vec::new(),
    };
    rewrite.blocks(&mut units);
    Ok(CopyDestroys {
        edits: rewrite.edits,
        lent: rewrite.lent,
        slots: values,
    })
}

/// Make the edits of `plan` to the generator `function`: each in the
/// order it was decided, the origin of each lent load, the renaming of
/// each lent slot's deaths, then the erasure of every op that went, each
/// once nothing reads it.
///
/// # Errors
///
/// An op that goes while an op that stays reads it.
pub(super) fn apply(ctx: &mut Context, function: Ptr<Operation>, plan: CopyDestroys) -> Result<()> {
    let slot = |var: VarId| plan.slots[var as usize];
    let mut replaced: HashMap<Ptr<Operation>, Ptr<Operation>> = HashMap::new();
    let mut erased = Vec::new();
    for edit in plan.edits {
        let resolve = |op: Ptr<Operation>| replaced.get(&op).copied().unwrap_or(op);
        match edit {
            Edit::Erase(op) => erased.push(resolve(op)),
            Edit::Consume {
                op,
                slot: var,
                mode,
            } => {
                let old = resolve(op);
                let result = old.deref(ctx).get_result(0);
                let ty = result.get_type(ctx);
                let access = Access::Use(VarUseAttr {
                    mode: PayloadUseMode::import(mode),
                    constructor: OptionalName::Absent,
                });
                let made = LoadConsumeOp::new(ctx, slot(var), access, ty).get_operation();
                let location = old.deref(ctx).loc().clone();
                made.deref_mut(ctx).set_loc(location);
                let new = made.deref(ctx).get_result(0);
                new.set_name(ctx, result.given_name(ctx));
                result.replace_all_uses_with(ctx, &new);
                made.insert_before(ctx, old);
                replaced.insert(op, made);
                erased.push(old);
            }
            Edit::NotInPlace(op) => {
                let op = resolve(op);
                if let [Access::Store(attr)] = &Access::carried(ctx, op)[..] {
                    Access::Store(VarStoreAttr {
                        in_place: false,
                        ..attr.clone()
                    })
                    .set(ctx, op);
                }
            }
            Edit::Reroot { op, slot: var } => {
                Operation::replace_operand(resolve(op), ctx, 0, slot(var));
            }
            Edit::Fold { read, make } => {
                let (read, make) = (resolve(read), resolve(make));
                let Some(made) = Operation::get_op::<RefMakeOp>(make, ctx) else {
                    return input_err_noloc!(
                        "copy elision folds a read through a `mojito.ref_make`"
                    );
                };
                let (place, root) = (made.place(ctx), made.get_operand(ctx));
                let Some(place) = place else {
                    return input_err_noloc!(
                        "a `mojito.ref_make` copy elision folds keeps its place"
                    );
                };
                Operation::replace_operand(read, ctx, 0, root);
                Access::Place(place).set(ctx, read);
                erased.push(make);
            }
        }
    }
    let resolve = |op: Ptr<Operation>| replaced.get(&op).copied().unwrap_or(op);
    for loan in &plan.lent {
        set_result_origin(
            ctx,
            resolve(loan.load),
            0,
            OptionalNumber::Some(loan.source),
        );
    }
    if !plan.lent.is_empty() {
        let sources: HashMap<Value, Value> = plan
            .lent
            .iter()
            .map(|loan| (slot(loan.slot), slot(loan.source)))
            .collect();
        for op in nested_ops(ctx, function) {
            let Some(destroy) = Operation::get_op::<DestroyOp>(op, ctx) else {
                continue;
            };
            if destroy.place(ctx).is_none()
                && let Some(source) = sources.get(&destroy.get_operand(ctx))
            {
                Operation::replace_operand(op, ctx, 0, *source);
            }
        }
    }
    erase_unread(ctx, erased)
}

/// One edit to a body, naming the ops it edits as the view read them.
enum Edit {
    /// The op goes.
    Erase(Ptr<Operation>),
    /// The op, a copy, becomes the `lit.load_consume` of `slot` in `mode`.
    Consume {
        op: Ptr<Operation>,
        slot: VarId,
        mode: UseMode,
    },
    /// The slot's definition no longer binds its value in place.
    NotInPlace(Ptr<Operation>),
    /// The access reaches the slot `slot` instead.
    Reroot { op: Ptr<Operation>, slot: VarId },
    /// The read through a fresh `mojito.ref_make` reads its place.
    Fold {
        read: Ptr<Operation>,
        make: Ptr<Operation>,
    },
}

/// A read call-result slot whose binding a lent source replaced, and the
/// load the call reads it through.
struct Loan {
    slot: VarId,
    source: VarId,
    load: Ptr<Operation>,
}

/// The instruction an op stands for, as far as the rewrite reads it.
enum Form {
    /// A copy construction, `dest` a copy of `operand`; `elidable` when
    /// its type may become its source's move ([`copy_elidable`]).
    Construction {
        dest: Value,
        operand: Value,
        elidable: bool,
    },
    /// A place's load; the slot when it is one whole, not through a
    /// reference.
    Load {
        dest: Value,
        whole: Option<VarId>,
    },
    /// A place's reference; the slot when it is one whole, not through a
    /// reference.
    MakeRef {
        dest: Value,
        whole: Option<VarId>,
    },
    /// A read through a reference that is no place's, typed `ty`.
    ReadRef {
        dest: Value,
        reference: Value,
        ty: Option<Ty>,
    },
    DefVar {
        slot: VarId,
        src: Value,
        in_place: bool,
    },
    UseVar {
        dest: Value,
        slot: VarId,
        mode: UseMode,
    },
    DropVar(VarId),
    Drop(Value),
    DropPlace,
    Const(Value),
    DeclareVar(VarId),
    /// A region op, its blocks in MIR's order.
    Region {
        try_op: bool,
        blocks: Vec<Vec<Unit>>,
    },
    Other,
}

/// One op standing for a MIR instruction, with what the rewrite reads of
/// it.
struct Unit {
    op: Ptr<Operation>,
    form: Form,
    /// The registers it reads, its place's indices included, MIR's
    /// `instruction_operand_regs`.
    operands: Vec<Value>,
    /// The slots it reads, MIR's `var_uses`; a `lit.try`'s are its
    /// regions'.
    uses: Vec<VarId>,
    /// The slot it defines whole.
    defines: Option<VarId>,
    /// The slots it ends by moving them.
    moved: Vec<VarId>,
    raises: bool,
    /// The slot a `deinit` receiver it consumes is rooted in.
    consumed: Option<VarId>,
    /// The roots of the places its by-address operands retain.
    retained: Vec<VarId>,
}

impl Unit {
    /// A slot's use `dest` in `mode`, the unit a copy rewritten into its
    /// source's move or forwarding is.
    fn use_var(op: Ptr<Operation>, dest: Value, slot: VarId, mode: UseMode) -> Self {
        Self {
            op,
            form: Form::UseVar { dest, slot, mode },
            operands: Vec::new(),
            uses: vec![slot],
            defines: None,
            moved: if mode.moves() { vec![slot] } else { Vec::new() },
            raises: false,
            consumed: None,
            retained: Vec::new(),
        }
    }
}

/// What the view is read through.
struct Reading<'a> {
    ctx: &'a Context,
    body: &'a Body<'a>,
    loans: &'a LoanFacts,
    declarations: &'a MirDeclarations,
}

impl Reading<'_> {
    /// The units of `block`, in order.
    fn block(&self, block: Ptr<BasicBlock>) -> Result<Vec<Unit>> {
        let ctx = self.ctx;
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
        let Some((_, instructions)) = ops.split_last() else {
            return self.body.shape();
        };
        instructions
            .iter()
            .filter(|op| !place_step(ctx, **op) && !Operation::is_op::<VarDeclOp>(**op, ctx))
            .map(|op| self.unit(*op))
            .collect()
    }

    /// The unit `op` is.
    fn unit(&self, op: Ptr<Operation>) -> Result<Unit> {
        let ctx = self.ctx;
        let body = self.body;
        let mut operands = Vec::new();
        for operand in op.deref(ctx).operands() {
            if body.slots.values.contains_key(&operand) {
                continue;
            }
            if operand
                .defining_op()
                .is_some_and(|step| place_step(ctx, step))
            {
                operands.extend(body.index_operands(operand));
            } else {
                operands.push(operand);
            }
        }
        let dynamic = Operation::get_op_dyn(op, ctx);
        let call = op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref());
        let raises = call.is_some_and(|call| call.raises(ctx));
        let (consumed, retained) = if call.is_some() {
            self.call_places(op)?
        } else {
            (None, Vec::new())
        };
        Ok(Unit {
            op,
            form: self.form(op, raises)?,
            operands,
            uses: self.loans.uses(op).to_vec(),
            defines: body.defined_slot(op)?,
            moved: body.moved_slots(op)?,
            raises,
            consumed,
            retained,
        })
    }

    /// The instruction `op` stands for, `raises` when it raises.
    fn form(&self, op: Ptr<Operation>, raises: bool) -> Result<Form> {
        let ctx = self.ctx;
        let body = self.body;
        let result = || op.deref(ctx).get_result(0);
        let operand = || op.deref(ctx).get_operand(0);
        let whole = |reference: Value, place_through: Option<VarId>| {
            body.slots
                .values
                .get(&reference)
                .copied()
                .filter(|_| place_through.is_none())
        };
        if op.deref(ctx).num_regions() > 0 {
            let blocks = region_blocks(ctx, op)
                .into_iter()
                .map(|block| self.block(block))
                .collect::<Result<_>>()?;
            return Ok(Form::Region {
                try_op: Operation::is_op::<TryOp>(op, ctx),
                blocks,
            });
        }
        if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
            let arguments = call.arguments(ctx);
            return Ok(match (call.callee(ctx), arguments.as_slice()) {
                (Some(callee), [argument]) if !raises && is_copy_initializer(&callee.symbol) => {
                    self.construction(result(), *argument)?
                }
                _ => Form::Other,
            });
        }
        if Operation::is_op::<ValueCopyOp>(op, ctx) {
            return self.construction(result(), operand());
        }
        let consumes = Operation::is_op::<LoadConsumeOp>(op, ctx);
        if consumes || Operation::is_op::<RefLoadOp>(op, ctx) {
            return Ok(match (&Access::carried(ctx, op)[..], consumes) {
                ([Access::Use(attr)], _) => Form::UseVar {
                    dest: result(),
                    slot: body.slot(operand())?,
                    mode: attr.mode.export(),
                },
                ([Access::Place(place)], false) => Form::Load {
                    dest: result(),
                    whole: whole(operand(), through(place)),
                },
                ([], false) => Form::ReadRef {
                    dest: result(),
                    reference: operand(),
                    ty: Some(self.value_ty(result())?),
                },
                _ => Form::Other,
            });
        }
        if let Some(make) = Operation::get_op::<RefMakeOp>(op, ctx) {
            let place = make.place(ctx).map_or_else(|| body.shape(), Ok)?;
            return Ok(Form::MakeRef {
                dest: result(),
                whole: whole(operand(), through(&place)),
            });
        }
        if Operation::is_op::<RefStoreOp>(op, ctx) {
            return Ok(match &Access::carried(ctx, op)[..] {
                [Access::Store(attr)] => Form::DefVar {
                    slot: body.slot(op.deref(ctx).get_operand(1))?,
                    src: operand(),
                    in_place: attr.in_place,
                },
                _ => Form::Other,
            });
        }
        if let Some(destroy) = Operation::get_op::<DestroyOp>(op, ctx) {
            return Ok(match destroy.place(ctx) {
                Some(_) => Form::DropPlace,
                None => Form::DropVar(body.slot(operand())?),
            });
        }
        if Operation::is_op::<DropRegOp>(op, ctx) {
            return Ok(Form::Drop(operand()));
        }
        if Operation::is_op::<ParamConstantOp>(op, ctx) {
            return Ok(Form::Const(result()));
        }
        if Operation::is_op::<VarDeclareOp>(op, ctx) {
            return Ok(Form::DeclareVar(body.slot(operand())?));
        }
        Ok(Form::Other)
    }

    /// The copy construction `dest` of `operand`.
    fn construction(&self, dest: Value, operand: Value) -> Result<Form> {
        let ty = self.value_ty(dest)?;
        Ok(Form::Construction {
            dest,
            operand,
            elidable: copy_elidable(Some(&ty), self.declarations),
        })
    }

    /// The slot a call `op` consumes as its `deinit` receiver, and the
    /// roots of the places its by-address operands retain, as MIR's
    /// `retained_operand_places` reads them: a direct call's, and the
    /// receiver of a method whose declared receiver is `read`, a call's
    /// operand 0 among them; any other receiver, which a `ref self` binds,
    /// is not one.
    fn call_places(&self, op: Ptr<Operation>) -> Result<(Option<VarId>, Vec<VarId>)> {
        let ctx = self.ctx;
        let body = self.body;
        let declarations = self.declarations;
        let consumed = match crate::transforms::callees::deinit_receiver(ctx, op, declarations) {
            Some(receiver) => body.addressed(receiver)?.map(|place| place.root),
            None => None,
        };
        let read_receiver = |resolved: &str| {
            declarations.function(resolved).is_some_and(|declaration| {
                matches!(
                    declaration.receiver_convention,
                    None | Some(ArgConvention::Imm)
                )
            })
        };
        let addressed: Vec<Value> = if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
            let arguments = call.arguments(ctx);
            let skip = call.callee(ctx).is_some_and(|callee| {
                declarations
                    .function(&callee.symbol)
                    .is_some_and(passes_receiver)
                    && !read_receiver(&callee.symbol)
            });
            arguments.into_iter().skip(usize::from(skip)).collect()
        } else if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
            let resolved = call.gap(ctx).and_then(|gap| name_of(&gap.resolved));
            if resolved.is_some_and(|resolved| read_receiver(&resolved)) {
                op.deref(ctx).operands().next().into_iter().collect()
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        let mut retained = Vec::new();
        for operand in addressed {
            if let Some(place) = body.addressed(operand)? {
                retained.push(place.root);
            }
        }
        Ok((consumed, retained))
    }

    /// The MIR type of `value`.
    fn value_ty(&self, value: Value) -> Result<Ty> {
        self.body
            .reader
            .types
            .export(self.ctx, value.get_type(self.ctx))
    }
}

/// What the rewrite reads of the whole body, read before any edit.
struct Elision<'a> {
    ctx: &'a Context,
    /// Each slot's name.
    names: &'a [String],
    declarations: &'a MirDeclarations,
    /// Each slot's type.
    slot_tys: Vec<Option<Ty>>,
    /// Mentions of each slot outside its whole deaths.
    mentions: HashMap<VarId, usize>,
    /// The values an op hands its callee by storage
    /// ([`RegisterEnds::forwarded`]).
    forwarded: HashSet<Value>,
}

impl Elision<'_> {
    /// How many operands read `value`, before any edit.
    fn uses(&self, value: Value) -> usize {
        value.num_uses(self.ctx)
    }

    /// Whether a copy of the slot `slot` may become its move.
    fn slot_elidable(&self, slot: VarId) -> bool {
        copy_elidable(self.slot_ty(slot), self.declarations)
    }

    fn slot_ty(&self, slot: VarId) -> Option<&Ty> {
        self.slot_tys.get(slot as usize).and_then(Option::as_ref)
    }

    /// Whether the slot `slot` is a call-result slot.
    fn call_result(&self, slot: VarId) -> bool {
        self.names
            .get(slot as usize)
            .is_some_and(|name| is_call_result_slot(name))
    }
}

/// The rewrite of one body's view, with the edits it decides.
struct Rewrite<'a> {
    elision: &'a Elision<'a>,
    edits: Vec<Edit>,
    lent: Vec<Loan>,
}

/// A dying copy construction rewritten into a move.
#[derive(Clone, Copy)]
struct DyingCopy {
    var: VarId,
    drop_at: usize,
    binding_at: Option<usize>,
    /// The binding of the copy into a slot that is not in place, when it
    /// sits between the construction and the source's death.
    held_at: Option<usize>,
}

/// Where a read call takes the call-result slot the dying copy is bound
/// to.
#[derive(Clone, Copy)]
struct Lending {
    binding_at: usize,
    load_at: usize,
    slot: VarId,
}

impl Rewrite<'_> {
    /// Rewrite `units` and the blocks of its region ops, those first, as
    /// MIR's `rewrite_blocks` does.
    fn blocks(&mut self, units: &mut Vec<Unit>) {
        for unit in units.iter_mut() {
            if let Form::Region { blocks, .. } = &mut unit.form {
                for block in blocks {
                    self.blocks(block);
                }
            }
        }
        self.delete_dead_copies(units);
        self.move_dying_slot_copies(units);
        let mut at = 1;
        while at < units.len() {
            if self.load_through_fresh_ref(units, at) {
                at -= 1;
            }
            let Some(source) = self.dying_copy(units, at) else {
                at += 1;
                continue;
            };
            if let Some(forward_at) = self.forwarding_use(units, source) {
                self.forward(units, at, source, forward_at);
            } else if let Some(lending) = self.lending_use(units, at, source) {
                self.lend(units, at, source, lending);
            } else {
                self.elide(units, at, source);
            }
        }
    }

    /// The source slot and its death of the copy construction at `at`,
    /// when the construction copies a whole slot loaded just before it and
    /// that slot's death follows it (or its in-place binding) in the run of
    /// deaths.
    fn dying_copy(&self, units: &[Unit], at: usize) -> Option<DyingCopy> {
        let Form::Construction {
            dest,
            operand,
            elidable: true,
        } = units[at].form
        else {
            return None;
        };
        let (Form::Load {
            dest: loaded,
            whole: Some(var),
        }
        | Form::MakeRef {
            dest: loaded,
            whole: Some(var),
        }) = units[at - 1].form
        else {
            return None;
        };
        if loaded != operand || self.elision.uses(operand) != 1 {
            return None;
        }
        let (binding_at, held_at) = match units.get(at + 1).map(|unit| &unit.form) {
            Some(Form::DefVar { src, in_place, .. }) if *src == dest => {
                if *in_place {
                    (Some(at + 1), None)
                } else {
                    (None, Some(at + 1))
                }
            }
            _ => (None, None),
        };
        let after = binding_at.or(held_at).unwrap_or(at);
        let drop_at = units[after + 1..]
            .iter()
            .take_while(|unit| is_drop(unit))
            .position(|unit| matches!(unit.form, Form::DropVar(dying) if dying == var))?
            + after
            + 1;
        Some(DyingCopy {
            var,
            drop_at,
            binding_at,
            held_at,
        })
    }

    /// Fold a register-passable copy's source, a read through a fresh
    /// reference to a whole slot of the copied type that nothing else
    /// reads, into the slot's load: the read sees what the load does.
    /// Returns whether it folded, removing the reference before `at`.
    fn load_through_fresh_ref(&mut self, units: &mut Vec<Unit>, at: usize) -> bool {
        let Form::Construction { operand, .. } = units[at].form else {
            return false;
        };
        let Some(made) = at.checked_sub(2) else {
            return false;
        };
        let (
            Form::MakeRef {
                dest: handle,
                whole: Some(root),
            },
            Form::ReadRef {
                dest,
                reference,
                ty,
            },
        ) = (&units[made].form, &units[at - 1].form)
        else {
            return false;
        };
        let (handle, root, dest) = (*handle, *root, *dest);
        // A slot holding a reference is read through, not loaded: only a
        // slot of the copied type holds the value the read sees.
        if dest != operand
            || *reference != handle
            || self.elision.uses(handle) != 1
            || self.elision.slot_ty(root).is_none()
            || self.elision.slot_ty(root) != ty.as_ref()
        {
            return false;
        }
        self.edits.push(Edit::Fold {
            read: units[at - 1].op,
            make: units[made].op,
        });
        let read = &mut units[at - 1];
        read.form = Form::Load {
            dest,
            whole: Some(root),
        };
        read.operands.clear();
        read.uses = vec![root];
        units.remove(made);
        true
    }

    /// Where the call takes the call-result slot the dying copy is bound
    /// to: the slot's one forwarding use later in the block, or the
    /// reference to it a `deinit` receiver call consumes, before any region
    /// op, when nothing past the source's death up to the call that
    /// consumes the slot can raise, names the source, or names the slot.
    fn forwarding_use(&self, units: &[Unit], source: DyingCopy) -> Option<usize> {
        let Form::DefVar { slot, .. } = units[source.binding_at.or(source.held_at)?].form else {
            return None;
        };
        if !self.elision.call_result(slot) {
            return None;
        }
        let end = segment_end(units, source.drop_at + 1);
        let (forward_at, forwarded, made) = units[..end]
            .iter()
            .enumerate()
            .skip(source.drop_at + 1)
            .find_map(|(at, unit)| match unit.form {
                Form::UseVar {
                    dest,
                    slot: used,
                    mode: UseMode::Forward,
                } if used == slot => Some((at, dest, false)),
                Form::MakeRef {
                    dest,
                    whole: Some(root),
                } if root == slot => Some((at, dest, true)),
                _ => None,
            })?;
        let consumer_at = first_reader(units, forward_at + 1..end, forwarded)?;
        if made && units[consumer_at].consumed != Some(slot) {
            return None;
        }
        (source.drop_at + 1..consumer_at)
            .all(|at| {
                let unit = &units[at];
                quiet(unit, source.var) && (at == forward_at || !names(unit, slot))
            })
            .then_some(forward_at)
    }

    /// Hand the dying source to the call that takes the call-result slot:
    /// the load, the construction, the slot's binding, and the source's
    /// death go, and the slot's forwarding use forwards, or its reference
    /// addresses, the source instead.
    fn forward(&mut self, units: &mut Vec<Unit>, at: usize, source: DyingCopy, forward_at: usize) {
        self.edits.push(Edit::Reroot {
            op: units[forward_at].op,
            slot: source.var,
        });
        reroot(&mut units[forward_at], source.var);
        let mut removed = vec![source.drop_at];
        removed.extend(source.binding_at.or(source.held_at));
        removed.extend([at, at - 1]);
        for index in removed {
            self.edits.push(Edit::Erase(units.remove(index).op));
        }
    }

    /// The call-result slot the dying copy at `at` binds right past the run
    /// of deaths holding its source's, when the source can stand in for it:
    /// only the binding, one whole load, and that load's reader (when a
    /// direct call retains the slot as a by-address operand's place) name
    /// the slot, that load's one use is a later op of the block before any
    /// region op, nothing from the binding to that use can raise, and
    /// nothing from the binding to the slot's last death in the block names
    /// the source.
    fn lending_use(&self, units: &[Unit], at: usize, source: DyingCopy) -> Option<Lending> {
        let Form::Construction { dest, .. } = units[at].form else {
            return None;
        };
        let binding_at = match source.binding_at.or(source.held_at) {
            Some(binding_at) => binding_at,
            None => (source.drop_at + 1..units.len()).find(|&at| !is_drop(&units[at]))?,
        };
        let Form::DefVar { slot, src, .. } = units[binding_at].form else {
            return None;
        };
        if src != dest || !self.elision.call_result(slot) {
            return None;
        }
        let end = segment_end(units, binding_at + 1);
        let (load_at, load) = units[..end]
            .iter()
            .enumerate()
            .skip(binding_at + 1)
            .find_map(|(load_at, unit)| match unit.form {
                Form::Load {
                    dest,
                    whole: Some(root),
                }
                | Form::MakeRef {
                    dest,
                    whole: Some(root),
                } if root == slot => Some((load_at, dest)),
                _ => None,
            })?;
        if self.elision.uses(load) != 1 {
            return None;
        }
        let consumer_at = first_reader(units, load_at + 1..end, load)?;
        let retained = units[consumer_at]
            .retained
            .iter()
            .filter(|root| **root == slot)
            .count();
        if self.elision.mentions.get(&slot) != Some(&(2 + retained)) {
            return None;
        }
        let last_death = units[..end]
            .iter()
            .rposition(|unit| matches!(unit.form, Form::DropVar(var) if var == slot))
            .filter(|&death| death > consumer_at)?;
        let silent = units[binding_at + 1..consumer_at].iter().all(cannot_raise);
        let untouched =
            !units[binding_at + 1..=last_death]
                .iter()
                .enumerate()
                .any(|(offset, unit)| {
                    binding_at + 1 + offset != source.drop_at && names(unit, source.var)
                });
        (silent && untouched).then_some(Lending {
            binding_at,
            load_at,
            slot,
        })
    }

    /// Lend the dying source to the read call that takes the call-result
    /// slot: the load, the construction, the source's death, and the slot's
    /// binding go, and the slot's load, the call's operand, reads the
    /// source instead. The slot's deaths become the source's once the
    /// whole body is rewritten.
    fn lend(&mut self, units: &mut Vec<Unit>, at: usize, source: DyingCopy, lending: Lending) {
        let load = units[lending.load_at].op;
        self.edits.push(Edit::Reroot {
            op: load,
            slot: source.var,
        });
        reroot(&mut units[lending.load_at], source.var);
        let mut removed = [lending.binding_at, source.drop_at, at, at - 1];
        removed.sort_unstable_by(|left, right| right.cmp(left));
        for index in removed {
            self.edits.push(Edit::Erase(units.remove(index).op));
        }
        self.lent.push(Loan {
            slot: lending.slot,
            source: source.var,
            load,
        });
    }

    /// Replace the construction at `at` with its source's move: the
    /// source's death and the dead load go, and the binding is no longer in
    /// place. An unbound copy a callee takes at its setup
    /// ([`Self::taken_at_setup`]) becomes the source's forwarding instead.
    fn elide(&mut self, units: &mut Vec<Unit>, at: usize, source: DyingCopy) {
        self.edits
            .push(Edit::Erase(units.remove(source.drop_at).op));
        if let Some(binding) = source.binding_at.and_then(|binding| units.get_mut(binding))
            && let Form::DefVar { in_place, .. } = &mut binding.form
        {
            *in_place = false;
            self.edits.push(Edit::NotInPlace(binding.op));
        }
        let Form::Construction { dest, .. } = units[at].form else {
            return;
        };
        let unbound = source.binding_at.is_none() && source.held_at.is_none();
        let mode = if unbound && self.taken_at_setup(units, at, dest, source.var) {
            UseMode::Forward
        } else {
            UseMode::Move
        };
        let op = units[at].op;
        self.edits.push(Edit::Consume {
            op,
            slot: source.var,
            mode,
        });
        units[at] = Unit::use_var(op, dest, source.var, mode);
        self.edits.push(Edit::Erase(units.remove(at - 1).op));
    }

    /// Delete each copy or constant of `units` whose one use is the
    /// `mojito.drop_reg` in the run of deaths right after it, with that
    /// death: nothing reads the value, so neither it nor its destruction is
    /// observable.
    fn delete_dead_copies(&mut self, units: &mut Vec<Unit>) {
        let mut at = 0;
        while at < units.len() {
            let dead = dead_value(&units[at])
                .filter(|dest| self.elision.uses(*dest) == 1)
                .and_then(|dest| {
                    units[at + 1..]
                        .iter()
                        .take_while(|unit| is_drop(unit))
                        .position(|unit| matches!(unit.form, Form::Drop(value) if value == dest))
                });
            match dead {
                Some(offset) => {
                    self.edits
                        .push(Edit::Erase(units.remove(at + 1 + offset).op));
                    self.edits.push(Edit::Erase(units.remove(at).op));
                }
                None => at += 1,
            }
        }
    }

    /// Turn each slot's copy of `units` whose slot's death follows it, or
    /// its binding, in the run of deaths into the slot's move, dropping
    /// that death. An unbound copy a callee takes at its setup
    /// ([`Self::taken_at_setup`]) becomes the slot's forwarding instead.
    fn move_dying_slot_copies(&mut self, units: &mut Vec<Unit>) {
        let mut at = 0;
        while at < units.len() {
            let Form::UseVar {
                dest,
                slot: var,
                mode: UseMode::Copy,
            } = units[at].form
            else {
                at += 1;
                continue;
            };
            if !self.elision.slot_elidable(var) {
                at += 1;
                continue;
            }
            let after = match units.get(at + 1).map(|unit| &unit.form) {
                Some(Form::DefVar { src, .. }) if *src == dest => at + 1,
                _ => at,
            };
            let death = units[after + 1..]
                .iter()
                .take_while(|unit| is_drop(unit))
                .position(|unit| matches!(unit.form, Form::DropVar(dying) if dying == var));
            if let Some(offset) = death {
                self.edits
                    .push(Edit::Erase(units.remove(after + 1 + offset).op));
                let mode = if after == at && self.taken_at_setup(units, at, dest, var) {
                    UseMode::Forward
                } else {
                    UseMode::Move
                };
                let op = units[at].op;
                self.edits.push(Edit::Consume {
                    op,
                    slot: var,
                    mode,
                });
                units[at] = Unit::use_var(op, dest, var, mode);
            }
            at += 1;
        }
    }

    /// Whether the unbound copy `dest` at `at` of the dying `source` is one
    /// the first op reading it hands its callee by storage, with nothing
    /// between that can raise or names `source`.
    fn taken_at_setup(&self, units: &[Unit], at: usize, dest: Value, source: VarId) -> bool {
        if !self.elision.forwarded.contains(&dest) || self.elision.uses(dest) != 1 {
            return false;
        }
        let end = segment_end(units, at + 1);
        first_reader(units, at + 1..end, dest).is_some_and(|consumer_at| {
            units[at + 1..consumer_at]
                .iter()
                .all(|unit| quiet(unit, source))
        })
    }
}

/// Erase each of `erased`, every one of whose results nothing reads, until
/// none is left.
///
/// # Errors
///
/// An op that goes while an op that stays reads it.
fn erase_unread(ctx: &mut Context, erased: Vec<Ptr<Operation>>) -> Result<()> {
    let mut left: Vec<Ptr<Operation>> = Vec::with_capacity(erased.len());
    for op in erased {
        if !left.contains(&op) {
            left.push(op);
        }
    }
    while !left.is_empty() {
        let before = left.len();
        let mut kept = Vec::new();
        for op in left {
            if op
                .deref(ctx)
                .results()
                .any(|result| result.num_uses(ctx) > 0)
            {
                kept.push(op);
            } else {
                Operation::erase(op, ctx);
            }
        }
        if kept.len() == before {
            return input_err_noloc!(
                "copy elision erases a `{}` an op it keeps reads",
                Operation::get_opid(kept[0], ctx)
            );
        }
        left = kept;
    }
    Ok(())
}

/// Point the whole-slot access `unit` at the slot `slot`.
fn reroot(unit: &mut Unit, slot: VarId) {
    match &mut unit.form {
        Form::UseVar { slot: used, .. } => {
            *used = slot;
            unit.moved = vec![slot];
        }
        Form::Load { whole, .. } | Form::MakeRef { whole, .. } => *whole = Some(slot),
        _ => return,
    }
    unit.uses = vec![slot];
}

/// The index of the first region op other than a `lit.try` at or after
/// `from`, or the block's end: lowering would end the block there.
fn segment_end(units: &[Unit], from: usize) -> usize {
    units
        .iter()
        .skip(from)
        .position(|unit| matches!(unit.form, Form::Region { try_op: false, .. }))
        .map_or(units.len(), |offset| from + offset)
}

/// The index of the first unit in `within` that reads `value`.
fn first_reader(units: &[Unit], within: Range<usize>, value: Value) -> Option<usize> {
    within
        .into_iter()
        .find(|&at| units[at].operands.contains(&value))
}

/// Whether `unit` can sit between a dying source's copy and the call
/// taking it: a death, or an op that cannot raise, that does not name
/// `source`.
fn quiet(unit: &Unit, source: VarId) -> bool {
    (is_drop(unit) || cannot_raise(unit)) && !names(unit, source)
}

const fn is_drop(unit: &Unit) -> bool {
    matches!(
        unit.form,
        Form::DropVar(_) | Form::Drop(_) | Form::DropPlace
    )
}

/// Whether `unit` cannot raise: it holds no region and has no raise edge.
const fn cannot_raise(unit: &Unit) -> bool {
    !unit.raises && !matches!(unit.form, Form::Region { .. })
}

/// Whether `unit` reads, writes, moves, declares, or destroys `var`.
fn names(unit: &Unit, var: VarId) -> bool {
    matches!(unit.form, Form::DropVar(named) | Form::DeclareVar(named) if named == var)
        || unit.defines == Some(var)
        || unit.moved.contains(&var)
        || match &unit.form {
            Form::Region {
                try_op: true,
                blocks,
            } => blocks.iter().flatten().any(|inner| reads_deep(inner, var)),
            _ => unit.uses.contains(&var),
        }
}

/// Whether `unit` or a unit its regions hold, at any depth, reads `var`,
/// a `lit.try`'s reads being its regions'.
fn reads_deep(unit: &Unit, var: VarId) -> bool {
    match &unit.form {
        Form::Region { try_op, blocks } => {
            (!try_op && unit.uses.contains(&var))
                || blocks.iter().flatten().any(|inner| reads_deep(inner, var))
        }
        _ => unit.uses.contains(&var),
    }
}

/// The result of `unit` when it is a value whose deletion is unobservable
/// once nothing reads it: a copy construction, a slot's copy, or a
/// constant.
const fn dead_value(unit: &Unit) -> Option<Value> {
    match unit.form {
        Form::UseVar {
            dest,
            mode: UseMode::Copy,
            ..
        }
        | Form::Const(dest)
        | Form::Construction { dest, .. } => Some(dest),
        _ => None,
    }
}
