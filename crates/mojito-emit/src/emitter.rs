//! The emitter's state and a body's frame, the counterpart of upstream's
//! `IREmitter`: the block being built, the location the ops it builds
//! take, the next value's number, and the body's slots.
//!
//! A frame is a body's generator: its signature, its entry block binding
//! the parameter slots, a `lit.var.decl` for every other slot at the entry
//! block's head in slot order, then the body's ops, as the import builds a
//! body that keeps its slots. A body with no slot binds nothing. A slot the
//! walk adds (a `try`'s error slot, a `comptime` binding's) is declared
//! after the others when the walk first names it, and every declared slot
//! takes the type the walk gave it once the body is built, as the MIR
//! lowering types a slot where a binding stores into it.

use std::collections::{HashMap, HashSet};
use std::fmt;

use pliron::basic_block::BasicBlock;
use pliron::builtin::types::FunctionType;
use pliron::context::{Context, Ptr};
use pliron::identifier::{Identifier, Legaliser};
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::value::{DefiningEntity, Value};

use mojito_ast::ast::{ArgConvention, DeclaredParam, ParamKind};
use mojito_checked::checked::{
    CheckedDef, CheckedNodeId, CheckedProgram, CheckedRaiseRoute, CheckedSignature, CheckedStmtId,
    CheckedStmtOp, CheckedTables,
};
use mojito_checked::declarations::{Declarations, Signature as BodySignature};
use mojito_checked::package::ProgramOverloads;
use mojito_checked::unit::{LoweringUnit, MemberOwner};
use mojito_common::token::SourceSpan;
use mojito_dialect::import::register_name;
use mojito_dialect::kgen::decl::{import_declaration, undeclared_signature};
use mojito_dialect::kgen::ops::GeneratorOp;
use mojito_dialect::lit::var::VarDeclOp;
use mojito_dialect::location::{Locate, RegSpan, arguments_location, locate_op};
use mojito_dialect::mojito::slot::{
    ATTR_KEY_MOJITO_SLOTS, ATTR_KEY_MOJITO_VAR, PayloadVar, VarAttr, declare_slots, slot_type,
};
use mojito_dialect::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_FN_DECL, BodyAttr, PayloadErrorSlot,
};
use mojito_dialect::types::import_type;
use mojito_hir::hir::{Cfg, HirInstr, VarId};
use mojito_ir::binders::{EnclosingBinders, value_and_type_binders};
use mojito_ir::call_bindings::lends_parameter_immutably;
use mojito_ir::declare::body_parameter_ty;
use mojito_ir::origin_loans::TransferDomains;
use mojito_ir::slots::{BINDING_SLOT_TAG, CALL_RESULT_SLOT};
use mojito_ir::{LoopLabel, MirLoan, MirLoc, TryLabel};
use mojito_symbol::symbol::MODULE_INITIALIZER;
use mojito_types::origin::{Mutability, OwnerId};
use mojito_types::types::Ty;

use crate::calls::AwaitedSetup;
use crate::closures::ClosureScope;
use crate::write_backs::PendingWriteBack;

/// What a body's ops are emitted from: the checked program, the
/// program's declarations, and where a span's start is placed.
pub struct EmitInput<'a> {
    pub checked: &'a CheckedProgram,
    pub declarations: &'a Declarations,
    pub locate: Locate<'a>,
}

/// Why a body was not emitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmitError {
    /// The body holds a construct the emitter does not build yet, named by
    /// a stable label: `frame.*` for a frame, `stmt.<kind>` and `hir.*`
    /// for a statement, `term.*` for a terminator, and `expr.*` for an
    /// expression.
    Refused { body: String, construct: String },
    /// A builder refused what the emitter handed it.
    Failed { body: String, message: String },
}

impl EmitError {
    /// The label of the construct refused, if this is a refusal.
    pub fn construct(&self) -> Option<&str> {
        match self {
            Self::Refused { construct, .. } => Some(construct),
            Self::Failed { .. } => None,
        }
    }
}

impl fmt::Display for EmitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused { body, construct } => {
                write!(formatter, "`{body}`: {construct} is not emitted yet")
            }
            Self::Failed { body, message } => write!(formatter, "`{body}`: {message}"),
        }
    }
}

impl std::error::Error for EmitError {}

/// The `kgen.generator` of lowering unit `unit`'s own body, detached.
///
/// It is built as the import makes it of the MIR lowering's body: a
/// top-level `def`'s, a struct's method's, the wrapper of a trait default
/// a struct inherits, or a trait default's, its trait's member.
///
/// # Errors
///
/// A unit whose body the compiler synthesizes (`frame.synthesized`), a
/// compile-time thunk's unit (`frame.thunk`), a frame or a construct of
/// the body the emitter does not build ([`EmitError::Refused`]), or a
/// builder's failure.
pub fn emit_unit(
    ctx: &mut Context,
    input: &EmitInput<'_>,
    unit: LoweringUnit<'_>,
) -> Result<Ptr<Operation>, EmitError> {
    emit_unit_with_closures(ctx, input, unit).body
}

/// [`emit_unit`]'s generator, with the generator of each closure its walk
/// reached ([`EmittedUnit::closures`]).
pub fn emit_unit_with_closures(
    ctx: &mut Context,
    input: &EmitInput<'_>,
    unit: LoweringUnit<'_>,
) -> EmittedUnit {
    unit_frame(ctx, input, unit).unwrap_or_else(EmittedUnit::refused)
}

/// A body's `kgen.generator`, or why it was not emitted, and those of the
/// closures it declares, as upstream's `ClosureEmitter` emits each where
/// its declaration stands.
pub struct EmittedUnit {
    pub body: Result<Ptr<Operation>, EmitError>,
    /// Each closure the body declares, by the symbol of its lifted body:
    /// its generator, or why it was not emitted, in the order the walk
    /// reached their declarations, each closure's own after it, then
    /// those the walk did not reach ([`Emitter::emit_unreached_closures`]).
    /// A closure's refusal never refuses the body declaring it, nor does
    /// the body's refusal refuse its closures.
    pub closures: Vec<(String, Result<Ptr<Operation>, EmitError>)>,
}

impl EmittedUnit {
    /// A body refused or failed before its walk began, with no closure.
    pub const fn refused(error: EmitError) -> Self {
        Self {
            body: Err(error),
            closures: Vec::new(),
        }
    }
}

/// The module initializer's `kgen.generator`, detached: the program's
/// top-level statements but its declarations, as the import makes it.
///
/// # Errors
///
/// A construct of the body the emitter does not build
/// ([`EmitError::Refused`]), or a builder's failure.
pub fn emit_module_initializer(
    ctx: &mut Context,
    input: &EmitInput<'_>,
) -> Result<Ptr<Operation>, EmitError> {
    emit_module_initializer_with_closures(ctx, input).body
}

/// [`emit_module_initializer`]'s generator, with the generator of each
/// closure its walk reached ([`EmittedUnit::closures`]).
pub fn emit_module_initializer_with_closures(
    ctx: &mut Context,
    input: &EmitInput<'_>,
) -> EmittedUnit {
    let tables = input.checked.tables();
    let statements: Vec<CheckedStmtId> = tables
        .roots()
        .iter()
        .copied()
        .filter(|root| {
            tables.statement(*root).is_some_and(|statement| {
                !matches!(
                    statement.op,
                    CheckedStmtOp::Def(_)
                        | CheckedStmtOp::Struct(_)
                        | CheckedStmtOp::Trait(_)
                        | CheckedStmtOp::Comptime { .. }
                )
            })
        })
        .collect();
    let scope = match ClosureScope::of_unit(input.checked, &statements, EnclosingBinders::default())
    {
        Ok(scope) => scope,
        Err(message) => {
            return EmittedUnit::refused(EmitError::Failed {
                body: MODULE_INITIALIZER.to_string(),
                message,
            });
        }
    };
    let frame = Frame {
        name: MODULE_INITIALIZER.to_string(),
        cfg: Cfg::build_checked_fn(input.checked, &[], &statements),
        params: Vec::new(),
        scope,
        error: None,
        reference_params: HashSet::new(),
        read_params: HashSet::new(),
        handle_binders: HashMap::new(),
        named_result: None,
        returns_reference: false,
    };
    frame.emit(ctx, input)
}

/// Each lowering unit of `checked` whose own body [`emit_unit`] frames.
///
/// Each is listed by the symbol it lowers to, in the order the program
/// lowers them: every available top-level `def`, every method a struct
/// spells, every wrapper of a trait default a struct inherits, and every
/// trait default.
pub fn unit_bodies(checked: &CheckedProgram) -> Vec<(String, LoweringUnit<'_>)> {
    checked
        .lowering_units()
        .into_iter()
        .filter_map(|unit| Some((unit_symbol(checked, &unit)?, unit)))
        .collect()
}

/// The generator of the closure without storage `def`, whose lifted body
/// is `symbol`, framed in `scope`, and those of the closures it declares
/// ([`crate::closures`]): the caller's parameters, then its named
/// result, as `lower_nested_node` frames a body without storage.
pub fn emit_closure_body(
    ctx: &mut Context,
    input: &EmitInput<'_>,
    (symbol, def): (&str, &CheckedDef),
    scope: ClosureScope,
) -> EmittedUnit {
    Callable {
        symbol,
        signature: &def.signature,
        params: &def.params,
        receiver: None,
        owner: None,
        statements: &def.body,
        captures: false,
        scope: Some(scope),
    }
    .emit(ctx, input)
}

/// The builder's state over one body.
pub struct Emitter<'a> {
    pub name: &'a str,
    pub tables: &'a CheckedTables,
    pub cfg: &'a Cfg,
    pub declarations: &'a Declarations,
    pub locate: Locate<'a>,
    /// The program's overload sets, which tell a function's name read as
    /// a value from an unbound name.
    pub overloads: &'a ProgramOverloads,
    /// The binders in scope: the declaration's, then the `comptime for`
    /// indices entered.
    pub binders: EnclosingBinders,
    /// The program, whose closures the walk emits where their
    /// declarations stand ([`Self::emit_closure`]).
    pub program: &'a CheckedProgram,
    /// The closures in scope and those of the body's own not emitted yet.
    pub scope: ClosureScope,
    /// The generator of each closure the walk emitted, or why it was not
    /// emitted ([`EmittedUnit::closures`]).
    pub closures: Vec<(String, Result<Ptr<Operation>, EmitError>)>,
    /// Each slot's name, by its `VarId`: HIR's, then the error slot's,
    /// then each slot the walk interns ([`Self::intern_slot`]).
    pub vars: Vec<String>,
    /// Each slot's reference, by its `VarId`.
    slots: Vec<Value>,
    /// The last `lit.var.decl` of the entry block, after which a slot the
    /// walk interns is declared; `None` while there is none.
    last_decl: Option<Ptr<Operation>>,
    /// The entry block, which declares the slots.
    entry: Ptr<BasicBlock>,
    /// Each slot's type, by its `VarId`, as the walk has typed it: the
    /// entry's and the declarations' before it, then each binding's.
    pub slot_tys: HashMap<VarId, Ty>,
    /// The slots holding a reference a read or a write goes through: the
    /// reference parameters.
    pub runtime_aliases: HashSet<VarId>,
    /// The `read` parameters, whose storage lends only an immutable
    /// reference.
    pub read_params: HashSet<VarId>,
    /// The mutability of each `ref` parameter's origin binder, which a
    /// reference to a place rooted at it takes.
    pub handle_binders: HashMap<VarId, Mutability>,
    /// The place each `ref` binding over a place aliases, as the loan its
    /// declaration establishes: a read or a write of the binding goes to
    /// that place through it.
    pub aliases: HashMap<VarId, MirLoan>,
    /// The loans each slot's value holds, which a copy of it carries.
    pub aggregate_loans: HashMap<VarId, Vec<MirLoan>>,
    /// The loans the body's calls transferred into each interior
    /// destination domain, which a later transfer into it extends.
    pub transfer_domain_loans: TransferDomains,
    /// The loans each conversion of a materialized temporary holds on the
    /// slot the temporary was stored in, by the conversion's node.
    pub conversion_view_loans: HashMap<CheckedNodeId, Vec<MirLoan>>,
    /// The body's `ref` bindings: the slot of each `ref` declaration.
    pub ref_bindings: HashSet<VarId>,
    /// Whether the body returns a reference, so a `return` returns its
    /// value's place's reference.
    pub returns_reference: bool,
    /// The slot each checked binding names, as the walk binds it.
    pub owner_slots: HashMap<OwnerId, VarId>,
    /// The type of each value the lowering types as it builds it, a
    /// literal's, a copy's, or a reference's; any other value is typed
    /// only once its body is built.
    pub value_tys: HashMap<Value, Ty>,
    /// The place each read of a place loaded or each reference to one
    /// addresses, as the read or the reference was built: where a chained
    /// comparison's middle operand lies, which its next link reads again.
    pub value_places: HashMap<Value, mojito_ir::MirPlace>,
    /// The span of each value, which a re-raising handler's caught error
    /// takes from the first store into its `try`'s slot.
    pub value_spans: HashMap<Value, RegSpan>,
    /// The register each value the walk defined is numbered, which names
    /// the call-result slot holding it.
    pub value_regs: HashMap<Value, u32>,
    /// The span of the value first stored into each error slot.
    pub first_stores: HashMap<VarId, RegSpan>,
    /// The frame's error slot, which a raise outside every `try` leaves
    /// through.
    pub error_slot: Option<VarId>,
    /// The next `try`'s number.
    pub next_try: u32,
    /// The label of the next loop the walk adds, after HIR's.
    next_label: u32,
    /// The `try` whose body is being built, which a raise enters.
    pub raise_target: Option<TryTarget>,
    /// How many `try`s a part being built is inside, where a frame's exits
    /// stay as they are.
    pub try_depth: u32,
    /// The slot of an initializer's `out self`, which a `return value`
    /// stores into.
    pub receiver_result: Option<VarId>,
    /// The slot of a named result the body returns, and its type: every
    /// exit returning nothing else forwards it.
    pub returned_result: Option<(VarId, Ty)>,
    /// The values each exit forwards the returned result into, in the
    /// order the walk reaches them, which are numbered after the body's.
    pub pending_exits: Vec<Value>,
    /// The values a copy construction reads its source through, in the
    /// order the walk reaches them, numbered after the exits' and the
    /// argument fill's, as `name_constructors` numbers them after the
    /// lowering.
    pub pending_reads: Vec<Value>,
    /// The results of the setter calls subscript stores make, in the
    /// order the walk reaches them, numbered after every other value, as
    /// `call_subscript_accessors` numbers each store's call once the fill
    /// and `name_constructors` have run ([`Self::define_late`]).
    pending_stores: Vec<Value>,
    /// The values the argument fill's defaults define, by reservation
    /// ([`Self::reserve_filled`]), in the order the fill allocates their
    /// registers, numbered after the exits' and before the copy reads', as
    /// the lowering's fill numbers them once the body is lowered.
    pending_fill: Vec<Option<Value>>,
    /// The slots the argument fill binds its defaults to, declared after
    /// every other slot ([`Self::filled_slot`]).
    pending_slots: Vec<PendingSlot>,
    /// Whether the call whose operands are being built anchors a
    /// loan-carrying temporary argument, as the lowering's
    /// `allow_argument_anchors` decides: not a construction of its own
    /// type's, nor a call whose recorded `ref` arguments carry the loans.
    pub anchors_allowed: bool,
    /// The `$arg_loan_r<N>` slots anchored since the last flush, each kept
    /// alive when the construct consuming it ends, as the lowering's
    /// `pending_argument_anchors`.
    pub pending_anchors: Vec<VarId>,
    /// The reference result the operand or receiver being built is read
    /// as, at its consumer's setup: a direct call's from its call's setup
    /// on, an accessor's or a method's from after its slot's loans.
    pub awaited_setup: Option<AwaitedSetup>,
    /// The written-back subscripts whose stores await the end of the
    /// operation using them ([`Self::with_write_backs`]).
    pub pending_write_backs: Vec<PendingWriteBack<'a>>,
    /// The calls whose interior invalidations are made, by node.
    pub called: HashSet<CheckedNodeId>,
    /// The locations of the calls whose interior invalidations are made.
    pub call_sites: HashSet<SourceSpan>,
    /// The accessor calls subscripts made, whose results the lowering,
    /// building them as `index.get` until after its `produced_in_place`,
    /// never produces in place, where a method call's are (a divergence
    /// on `docs/roadmap.md`'s `mojo-shape` track).
    pub subscript_calls: HashSet<Ptr<Operation>>,
    /// The last op of the postlude following each call passing a
    /// collector ([`crate::collectors`]), past which the call still
    /// produces its result in place.
    pub postludes: HashMap<Ptr<Operation>, Ptr<Operation>>,
    /// The values `copy=` constructions copy, which the lowering builds as
    /// calls until after its argument fill, as `name_constructors` makes
    /// them copies once it has run.
    pub constructed_copies: HashSet<Value>,
    /// The place each borrowed iteration source's slot borrows, which its
    /// `__iter__` call is made on, as the lowering's `iteration_sources`.
    pub iteration_sources: HashMap<VarId, mojito_ir::MirPlace>,
    next_reg: u32,
    /// The location of the construct being emitted, which an op without a
    /// result takes.
    loc: Option<SourceSpan>,
    /// The block ops are appended to.
    block: Ptr<BasicBlock>,
}

impl Emitter<'_> {
    /// A refusal of `construct` in this body.
    pub fn refuse<T>(&self, construct: &str) -> Result<T, EmitError> {
        Err(refused(self.name, construct))
    }

    /// A builder's failure in this body.
    pub fn failed(&self, error: &pliron::result::Error) -> EmitError {
        EmitError::Failed {
            body: self.name.to_string(),
            message: error.err.to_string(),
        }
    }

    /// The reference slot `var` is: a slot the walk declared, or one the
    /// argument fill binds ([`Self::filled_slot`]).
    pub fn slot(&self, var: VarId) -> Result<Value, EmitError> {
        let declared = match var.checked_sub(PENDING_SLOT_BASE) {
            Some(pending) => self
                .pending_slots
                .get(pending as usize)
                .map(|slot| slot.value),
            None => self.slots.get(var as usize).copied(),
        };
        match declared {
            Some(value) => Ok(value),
            None => self.refuse("slot.undeclared"),
        }
    }

    /// The slot whose reference `value` is: a slot the walk declared, or
    /// one the argument fill binds.
    pub fn slot_var(&self, value: Value) -> Option<VarId> {
        self.slots
            .iter()
            .position(|slot| *slot == value)
            .map(|slot| slot as VarId)
            .or_else(|| {
                self.pending_slots
                    .iter()
                    .position(|slot| slot.value == value)
                    .map(|slot| PENDING_SLOT_BASE + slot as VarId)
            })
    }

    /// A slot the argument fill binds a default or a collected value to,
    /// typed `ty`, named once the body is numbered ([`SlotName`]):
    /// declared after every other slot, as the lowering's fill adds it once
    /// the body is lowered.
    pub fn filled_slot(
        &mut self,
        ctx: &mut Context,
        ty: &Ty,
        named_by: SlotName,
    ) -> Result<VarId, EmitError> {
        let handle = slot_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let payload = PayloadVar {
            name: CALL_RESULT_SLOT.to_string(),
            ref_binding: false,
        };
        let decl = VarDeclOp::new(ctx, VarAttr(payload), handle).get_operation();
        let head = self.entry.deref(ctx).get_head();
        match (self.pending_slots.last(), self.last_decl, head) {
            (Some(last), ..) => decl.insert_after(ctx, last.decl),
            (None, Some(last), _) => decl.insert_after(ctx, last),
            (None, None, Some(first)) => decl.insert_before(ctx, first),
            (None, None, None) => decl.insert_at_back(self.entry, ctx),
        }
        let slot = PENDING_SLOT_BASE + self.pending_slots.len() as VarId;
        self.pending_slots.push(PendingSlot {
            decl,
            value: decl.deref(ctx).get_result(0),
            ty: ty.clone(),
            named_by,
        });
        Ok(slot)
    }

    /// Reserve a value the argument fill defines at `span`, with no
    /// origin, numbered once the body is built ([`Self::pending_fill`]).
    pub fn reserve_filled(&mut self, span: &SourceSpan) -> (usize, RegSpan) {
        self.pending_fill.push(None);
        (
            self.pending_fill.len() - 1,
            (span.clone().without_syntax(), None),
        )
    }

    /// How many values the argument fill has reserved or numbered so far,
    /// a mark for [`Self::hoist_fill`].
    pub const fn fill_reserved(&self) -> usize {
        self.pending_fill.len()
    }

    /// Move the fill values reserved since `from` ahead of those reserved
    /// between `to` and `from`, renaming each call-result slot named after
    /// one of them, as the lowering's fill numbers a region op's values in
    /// region order, whatever order the walk builds the regions in: a
    /// `try`'s re-raising handler, its first handler region, is built
    /// after the `else` and the `finally`, as the lowering builds it.
    pub fn hoist_fill(&mut self, to: usize, from: usize) {
        let moved = self.pending_fill.split_off(from);
        let count = moved.len();
        let passed = self.pending_fill.split_off(to);
        self.pending_fill.extend(moved);
        self.pending_fill.extend(passed);
        for slot in &mut self.pending_slots {
            if let SlotName::CallResult(reservation) = &mut slot.named_by {
                if *reservation >= from {
                    *reservation -= from - to;
                } else if *reservation >= to {
                    *reservation += count;
                }
            }
        }
    }

    /// How many slots the argument fill has bound so far
    /// ([`Self::filled_slot`]).
    pub const fn filled_slots(&self) -> usize {
        self.pending_slots.len()
    }

    /// Number `value`, an op's result built already, with the argument
    /// fill's values, here in their order ([`Self::pending_fill`]), as the
    /// lowering's fill numbers a collector's element address it makes of a
    /// read the body built.
    pub fn number_late(&mut self, value: Value) {
        self.pending_fill.push(Some(value));
    }

    /// A result whose register [`Self::define_late`] numbers after every
    /// other value, at `span` with no origin.
    pub fn late(span: &SourceSpan) -> (u32, RegSpan) {
        (LATE_REG, (span.clone().without_syntax(), None))
    }

    /// Number `value`, the result of an op built at [`Self::late`]'s
    /// register, after every other value of the body
    /// ([`Self::pending_stores`]), the op located at the construct, as
    /// the store it stands for is, unless its raise flag, numbered where
    /// the call raises, comes first and locates it.
    pub fn define_late(&mut self, ctx: &Context, value: Value) {
        if let DefiningEntity::Op(op) = value.defining_entity()
            && op.deref(ctx).results().next() == Some(value)
        {
            self.locate_at_construct(ctx, op);
        }
        self.pending_stores.push(value);
    }

    /// Locate each op appended to the current block after `mark`, else
    /// every op of it, at the construct, its results keeping their spans,
    /// as the fill locates the ops it builds for a store at the store.
    pub fn locate_appended(&self, ctx: &Context, mark: Option<Ptr<Operation>>) {
        let mut next = match mark {
            Some(op) => op.deref(ctx).get_next(),
            None => self.block.deref(ctx).get_head(),
        };
        while let Some(op) = next {
            self.locate_at_construct(ctx, op);
            next = op.deref(ctx).get_next();
        }
    }

    /// The slot named `name`, declared after the body's other slots when
    /// the walk first names it, as the lowering interns a slot it adds
    /// (`$try_error<N>`, a `comptime` binding's): typed once its body is
    /// built.
    pub fn intern_slot(&mut self, ctx: &mut Context, name: &str) -> Result<VarId, EmitError> {
        if let Some(index) = self.vars.iter().position(|var| var == name) {
            return Ok(index as VarId);
        }
        let slot = self.vars.len() as VarId;
        let ty = slot_type(ctx, &Ty::none()).map_err(|error| self.failed(&error))?;
        let payload = PayloadVar {
            name: name.to_string(),
            ref_binding: false,
        };
        let decl = VarDeclOp::new(ctx, VarAttr(payload), ty).get_operation();
        let head = self.entry.deref(ctx).get_head();
        match (self.last_decl, head) {
            (Some(last), _) => decl.insert_after(ctx, last),
            (None, Some(first)) => decl.insert_before(ctx, first),
            (None, None) => decl.insert_at_back(self.entry, ctx),
        }
        self.last_decl = Some(decl);
        let value = decl.deref(ctx).get_result(0);
        let label =
            Identifier::try_from(format!("v{slot}")).map_err(|error| self.failed(&error))?;
        value.set_name(ctx, Some(label));
        self.vars.push(name.to_string());
        self.slots.push(value);
        Ok(slot)
    }

    /// A fresh synthetic slot, `$sc<N>` after the body's slot count, as
    /// the lowering's `fresh_var` names one holding a temporary or a
    /// conditional expression's result: declared typed `ty`, as
    /// upstream's `lit.var.decl` is.
    pub fn synthetic_slot(&mut self, ctx: &mut Context, ty: &Ty) -> Result<VarId, EmitError> {
        let name = format!("$sc{}", self.vars.len());
        self.typed_slot(ctx, &name, ty)
    }

    /// The slot named `name`, interned as [`Self::intern_slot`] interns
    /// it, declared typed `ty`.
    pub fn typed_slot(
        &mut self,
        ctx: &mut Context,
        name: &str,
        ty: &Ty,
    ) -> Result<VarId, EmitError> {
        let slot = self.intern_slot(ctx, name)?;
        let handle = slot_type(ctx, ty).map_err(|error| self.failed(&error))?;
        self.slot(slot)?.set_type(ctx, handle);
        self.slot_tys.insert(slot, ty.clone());
        Ok(slot)
    }

    /// Record slot `var` as a `ref` binding holding a run-time handle, as
    /// the lowering's `bind_reference` records it: marked as one
    /// ([`Self::mark_ref_binding`]), and every read or write of it going
    /// through the handle.
    pub fn bind_reference(&mut self, ctx: &Context, var: VarId) -> Result<(), EmitError> {
        self.mark_ref_binding(ctx, var)?;
        self.runtime_aliases.insert(var);
        Ok(())
    }

    /// Mark slot `var` a `ref` binding, its declaration marked as one, as
    /// the lowering's `ref_bindings` records a slot whose handle no read
    /// goes through: a borrowed iteration source, or a `__next__` result
    /// slot holding a reference.
    pub fn mark_ref_binding(&mut self, ctx: &Context, var: VarId) -> Result<(), EmitError> {
        if let DefiningEntity::Op(decl) = self.slot(var)?.defining_entity()
            && let Some(name) = self.vars.get(var as usize)
        {
            let payload = PayloadVar {
                name: name.clone(),
                ref_binding: true,
            };
            decl.deref_mut(ctx)
                .attributes
                .set(ATTR_KEY_MOJITO_VAR.clone(), VarAttr(payload));
        }
        self.ref_bindings.insert(var);
        Ok(())
    }

    /// A fresh label for a loop the walk adds, unique beside HIR's.
    pub const fn loop_label(&mut self) -> LoopLabel {
        self.next_label += 1;
        LoopLabel(self.next_label - 1)
    }

    /// The block ops are appended to.
    pub const fn block(&self) -> Ptr<BasicBlock> {
        self.block
    }

    /// The slot of checked binding `binding`, spelled `name`, declared by
    /// the statement binding it, as the lowering's `declare_binding_var`
    /// interns it: its own spelling, else one tagged with the binding
    /// when another slot takes the spelling.
    pub fn declare_binding_slot(
        &mut self,
        ctx: &mut Context,
        binding: OwnerId,
        name: &str,
    ) -> Result<VarId, EmitError> {
        if let Some(slot) = self.owner_slots.get(&binding) {
            return Ok(*slot);
        }
        let name = if self.vars.iter().any(|var| var == name) {
            format!("{name}{BINDING_SLOT_TAG}{}", binding.0)
        } else {
            name.to_string()
        };
        let slot = self.intern_slot(ctx, &name)?;
        self.owner_slots.insert(binding, slot);
        Ok(slot)
    }

    /// A fresh register and its span: `span` without its syntax, and the
    /// slot `origin` it originates in.
    pub fn fresh(&mut self, span: &SourceSpan, origin: Option<VarId>) -> (u32, RegSpan) {
        let reg = self.next_reg;
        self.next_reg += 1;
        (reg, (span.clone().without_syntax(), origin))
    }

    /// Append `op`, whose results define `results`, to the block: located
    /// by its results' spans, after its own location, which is its first
    /// result's span or else the construct's, each result named after its
    /// register, unless it is a [`Self::late`] one.
    pub fn define(&mut self, ctx: &Context, op: Ptr<Operation>, results: &[(u32, RegSpan)]) {
        for (index, (reg, _)) in results.iter().enumerate() {
            if *reg == LATE_REG {
                continue;
            }
            let result = op.deref(ctx).get_result(index);
            result.set_name(ctx, Some(register_name(*reg)));
            self.value_regs.insert(result, *reg);
        }
        let spans: Vec<&RegSpan> = results.iter().map(|(_, span)| span).collect();
        self.append_defined(ctx, op, &spans);
    }

    /// Append `op`, whose results define the values reserved as `results`
    /// ([`Self::reserve_filled`]), as [`Self::define`] appends it, each
    /// result named only once the body is built.
    pub fn define_filled(
        &mut self,
        ctx: &Context,
        op: Ptr<Operation>,
        results: &[(usize, RegSpan)],
    ) {
        for (index, (reservation, _)) in results.iter().enumerate() {
            self.pending_fill[*reservation] = Some(op.deref(ctx).get_result(index));
        }
        let spans: Vec<&RegSpan> = results.iter().map(|(_, span)| span).collect();
        self.append_defined(ctx, op, &spans);
    }

    /// Append `steps`, then `op`, whose results define `results`, as
    /// [`Self::define`] appends it: each step at the op's own location,
    /// as the import places the steps to an instruction's places before
    /// it.
    pub fn define_after_steps(
        &mut self,
        ctx: &Context,
        steps: Vec<Ptr<Operation>>,
        op: Ptr<Operation>,
        results: &[(u32, RegSpan)],
    ) {
        let own = self.own_location(results.first().map(|(_, span)| span));
        for step in steps {
            locate_op(ctx, self.locate, step, own.as_ref());
            step.insert_at_back(self.block, ctx);
        }
        self.define(ctx, op, results);
    }

    /// Append `op` to the block at no location, unlike [`Self::define`]
    /// never the construct's, as a frame's exit builds it: its one result,
    /// if it has one, at no span and named only once the body is built,
    /// after the body's values ([`Self::pending_exits`]).
    pub fn define_unlocated(&mut self, ctx: &Context, op: Ptr<Operation>) {
        let results = op.deref(ctx).get_num_results();
        let spans = vec![None; results];
        let location = arguments_location(ctx, self.locate, &spans);
        op.deref_mut(ctx).set_loc(location);
        locate_op(ctx, self.locate, op, None);
        if results > 0 {
            self.pending_exits.push(op.deref(ctx).get_result(0));
        }
        op.insert_at_back(self.block, ctx);
    }

    /// Append `op`, whose one result is numbered after the body's values
    /// and the exits' ([`Self::pending_reads`]) and has no span, at the
    /// construct's location.
    pub fn define_pending(&mut self, ctx: &Context, op: Ptr<Operation>) {
        let location = arguments_location(ctx, self.locate, &[None]);
        op.deref_mut(ctx).set_loc(location);
        let own = self.loc.clone().map(MirLoc::from);
        locate_op(ctx, self.locate, op, own.as_ref());
        self.pending_reads.push(op.deref(ctx).get_result(0));
        op.insert_at_back(self.block, ctx);
    }

    /// Append `op`, whose one result is register `reg` with no span, at
    /// the construct's location.
    pub fn define_unspanned(&mut self, ctx: &Context, op: Ptr<Operation>, reg: u32) {
        let location = arguments_location(ctx, self.locate, &[None]);
        op.deref_mut(ctx).set_loc(location);
        let result = op.deref(ctx).get_result(0);
        result.set_name(ctx, Some(register_name(reg)));
        self.value_regs.insert(result, reg);
        let own = self.loc.clone().map(MirLoc::from);
        locate_op(ctx, self.locate, op, own.as_ref());
        op.insert_at_back(self.block, ctx);
    }

    /// Append the terminator `op` to the block, at no location.
    pub fn terminate(&self, ctx: &Context, op: Ptr<Operation>) {
        op.insert_at_back(self.block, ctx);
    }

    /// Run `emit` with `location`, when there is one, as the construct's
    /// location.
    pub fn at<T>(&mut self, location: Option<SourceSpan>, emit: impl FnOnce(&mut Self) -> T) -> T {
        let saved = self.loc.clone();
        if let Some(location) = location {
            self.loc = Some(location.without_syntax());
        }
        let value = emit(self);
        self.loc = saved;
        value
    }

    /// Emit `emit` into a new block at the end of region `index` of `op`,
    /// a block with no arguments. The argument anchors pending outside it
    /// stay pending past it, as the lowering's `region` keeps them.
    pub fn in_region<T>(
        &mut self,
        ctx: &mut Context,
        (op, index): (Ptr<Operation>, usize),
        emit: impl FnOnce(&mut Self, &mut Context) -> T,
    ) -> T {
        let block = BasicBlock::new(ctx, None, Vec::new());
        block.deref_mut(ctx).set_loc(Location::Unknown);
        block.insert_at_back(op.deref(ctx).get_region(index), ctx);
        let outer = std::mem::replace(&mut self.block, block);
        let anchors = std::mem::take(&mut self.pending_anchors);
        let value = emit(self, ctx);
        self.pending_anchors = anchors;
        self.block = outer;
        value
    }

    /// Append `op`, whose results span `spans`, to the block: located by
    /// those spans, after its own location ([`Self::own_location`]).
    fn append_defined(&mut self, ctx: &Context, op: Ptr<Operation>, spans: &[&RegSpan]) {
        let located: Vec<Option<&RegSpan>> = spans.iter().copied().map(Some).collect();
        let location = arguments_location(ctx, self.locate, &located);
        op.deref_mut(ctx).set_loc(location);
        for (index, span) in spans.iter().enumerate() {
            let result = op.deref(ctx).get_result(index);
            self.value_spans.insert(result, (*span).clone());
        }
        let own = self.own_location(spans.first().copied());
        locate_op(ctx, self.locate, op, own.as_ref());
        op.insert_at_back(self.block, ctx);
    }

    /// Locate `op` at the construct, its results keeping their spans.
    fn locate_at_construct(&self, ctx: &Context, op: Ptr<Operation>) {
        let spans: Vec<Option<&RegSpan>> = op
            .deref(ctx)
            .results()
            .map(|result| self.value_spans.get(&result))
            .collect();
        let location = arguments_location(ctx, self.locate, &spans);
        op.deref_mut(ctx).set_loc(location);
        let own = self.loc.clone().map(MirLoc::from);
        locate_op(ctx, self.locate, op, own.as_ref());
    }

    /// The location an op whose first result spans `first` takes as its
    /// own: that span, else the construct's.
    fn own_location(&self, first: Option<&RegSpan>) -> Option<MirLoc> {
        first
            .map(|(span, _)| span.clone())
            .or_else(|| self.loc.clone())
            .map(MirLoc::from)
    }

    /// Number the values the walk left pending once the body is built,
    /// after the body's: the exits', the argument fill's, then the copy
    /// reads', as the lowering numbers them after its body; then declare
    /// the fill's slots after every other, each named after its value's
    /// register.
    fn number_pending(&mut self, ctx: &Context) -> Result<(), EmitError> {
        for value in std::mem::take(&mut self.pending_exits) {
            self.number(ctx, value);
        }
        let mut filled = Vec::with_capacity(self.pending_fill.len());
        for value in std::mem::take(&mut self.pending_fill) {
            let Some(value) = value else {
                return self.refuse("fill.undefined");
            };
            filled.push(self.number(ctx, value));
        }
        for value in std::mem::take(&mut self.pending_reads) {
            self.number(ctx, value);
        }
        for value in std::mem::take(&mut self.pending_stores) {
            self.number(ctx, value);
        }
        for pending in std::mem::take(&mut self.pending_slots) {
            let slot = self.vars.len() as VarId;
            let name = match pending.named_by {
                SlotName::CallResult(reservation) => {
                    format!("{CALL_RESULT_SLOT}{}", filled[reservation])
                }
                SlotName::Element { prefix, register } => format!("{prefix}{register}"),
            };
            let payload = PayloadVar {
                name: name.clone(),
                ref_binding: false,
            };
            pending
                .decl
                .deref_mut(ctx)
                .attributes
                .set(ATTR_KEY_MOJITO_VAR.clone(), VarAttr(payload));
            let label =
                Identifier::try_from(format!("v{slot}")).map_err(|error| self.failed(&error))?;
            pending.value.set_name(ctx, Some(label));
            self.vars.push(name);
            self.slots.push(pending.value);
            self.slot_tys.insert(slot, pending.ty);
        }
        Ok(())
    }

    /// Name `value` after the next register, and return that register.
    fn number(&mut self, ctx: &Context, value: Value) -> u32 {
        let reg = self.next_reg;
        self.next_reg += 1;
        value.set_name(ctx, Some(register_name(reg)));
        self.value_regs.insert(value, reg);
        reg
    }
}

/// The `try` a raise enters: its label, its handlers' error slots, and
/// the handler each raised type routes to when the check routed them.
#[derive(Clone)]
pub struct TryTarget {
    pub label: TryLabel,
    pub slots: Vec<VarId>,
    pub routes: Vec<CheckedRaiseRoute>,
}

impl TryTarget {
    /// The handler a raise of `raised`, its type before conversion,
    /// enters, and that handler's slot; `None` for a raise of a type the
    /// routes do not name.
    pub fn handler(&self, raised: Option<&Ty>) -> Option<(u32, VarId)> {
        let handler = if self.routes.is_empty() {
            0
        } else {
            let raised = raised?;
            self.routes
                .iter()
                .find(|route| route.raised == *raised)?
                .handler
        };
        Some((handler, *self.slots.get(handler as usize)?))
    }
}

/// What names a slot the argument fill binds ([`Emitter::filled_slot`]).
#[derive(Clone, Copy)]
pub enum SlotName {
    /// A default's call-result slot, `$call_result_tmp_r<N>` after the
    /// register of the value reserved as this.
    CallResult(usize),
    /// A collected value's slot, `prefix` then the value's register
    /// (`$pack_element_r<N>`).
    Element { prefix: &'static str, register: u32 },
}

/// A slot the argument fill binds, declared by `decl`, whose reference is
/// `value`, typed `ty`, and named by `named_by` ([`Emitter::filled_slot`]).
struct PendingSlot {
    decl: Ptr<Operation>,
    value: Value,
    ty: Ty,
    named_by: SlotName,
}

/// The first `VarId` of the slots the argument fill binds, which are
/// numbered only once the body is built.
const PENDING_SLOT_BASE: VarId = 1 << 30;

/// The register a [`Emitter::late`] result holds until the body is
/// numbered.
const LATE_REG: u32 = u32::MAX;

/// The frame of one body: its symbol, its HIR, its entry slots' types,
/// its binders and closures, the error it raises, its `ref` parameters, its named
/// result, and whether it returns a reference.
struct Frame {
    name: String,
    cfg: Cfg,
    params: Vec<Ty>,
    scope: ClosureScope,
    error: Option<Ty>,
    reference_params: HashSet<VarId>,
    read_params: HashSet<VarId>,
    handle_binders: HashMap<VarId, Mutability>,
    named_result: Option<NamedResult>,
    returns_reference: bool,
}

/// A frame's named result: a declared `out` parameter or an initializer's
/// `out self`, the slot after the caller's parameters, typed as the
/// result.
struct NamedResult {
    slot: VarId,
    ty: Ty,
    /// Whether the result is passed in memory, its slot the trailing
    /// entry argument, which the body initializes; otherwise every exit
    /// returns its value.
    in_memory: bool,
    /// Whether it is an initializer's `out self`, which a `return value`
    /// stores into.
    receiver: bool,
}

/// A member's receiver `self`, by its convention.
#[derive(Clone, Copy)]
struct Receiver(Option<ArgConvention>);

/// What a body is framed from: its symbol, its checked signature and
/// declared parameters, its receiver's convention when it has `self`,
/// the struct or trait it is a member of, its statements, whether it
/// captures, and, for a closure, the scope its declaration frames it in.
struct Callable<'a, P> {
    symbol: &'a str,
    signature: &'a CheckedSignature,
    params: &'a [P],
    receiver: Option<Receiver>,
    owner: Option<MemberOwner<'a>>,
    statements: &'a [CheckedStmtId],
    captures: bool,
    scope: Option<ClosureScope>,
}

impl<P: DeclaredParam> Callable<'_, P> {
    /// The body's generator, framed as `lower_struct_member` and
    /// `lower_function` frame it: the receiver `self` first, unless it is
    /// an initializer's `out self`, then the caller's parameters, a
    /// collector's slot typed as its body binds it (`body_parameter_ty`),
    /// then the named result; the owner's binders before the callable's.
    /// A handle binder is a regular parameter's, counted over regular
    /// parameters only. A closure's binders and closures are its
    /// declaration's scope's; any other body's are its owner's, then its
    /// own, and those of the closures it declares.
    fn emit(self, ctx: &mut Context, input: &EmitInput<'_>) -> EmittedUnit {
        match self.frame(input) {
            Ok(frame) => frame.emit(ctx, input),
            Err(error) => EmittedUnit::refused(error),
        }
    }

    /// The body's frame ([`Self::emit`]).
    fn frame(self, input: &EmitInput<'_>) -> Result<Frame, EmitError> {
        let Self {
            symbol,
            signature,
            params,
            receiver,
            owner,
            statements,
            captures,
            scope,
        } = self;
        let refuse = |construct: &str| Err(refused(symbol, construct));
        let Some(effect) = signature.effect.as_ref() else {
            return refuse("frame.unchecked");
        };
        if captures {
            return refuse("frame.captures");
        }
        let owner_binders = owner.map_or_else(Vec::new, |owner| owner.binders(input.checked));
        let convention = receiver.and_then(|Receiver(convention)| convention);
        let out_self = convention == Some(ArgConvention::Out);
        let receiver_ty = match (receiver, owner) {
            (None, _) => None,
            (Some(_), Some(owner)) => Some(
                signature
                    .receiver
                    .clone()
                    .unwrap_or_else(|| owner.self_type(&owner_binders)),
            ),
            (Some(_), None) => {
                return Err(EmitError::Failed {
                    body: symbol.to_string(),
                    message: "has a receiver but no owner".to_string(),
                });
            }
        };
        let mut names = Vec::new();
        let mut entry = Vec::new();
        let mut reference_params = HashSet::new();
        let mut read_params = HashSet::new();
        let mut handle_binders = HashMap::new();
        let handle_binder = |index: usize| {
            effect
                .ref_arguments
                .get(index)
                .cloned()
                .flatten()
                .map(|reference| reference.mutability)
        };
        let mut convention_of =
            |slot: VarId, convention: Option<ArgConvention>, index: Option<usize>| {
                if ArgConvention::is_reference(convention) {
                    reference_params.insert(slot);
                } else if lends_parameter_immutably(convention) {
                    read_params.insert(slot);
                }
                if let Some(mutability) = index.and_then(handle_binder) {
                    handle_binders.insert(slot, mutability);
                }
            };
        if let Some(self_ty) = receiver_ty.clone().filter(|_| !out_self) {
            convention_of(0, convention, Some(0));
            names.push("self".to_string());
            entry.push(self_ty);
        }
        let leading = usize::from(receiver.is_some());
        let mut position = 0;
        for (index, param) in params.iter().enumerate() {
            if param.is_named_result() {
                continue;
            }
            let Some(ty) = signature.param(index) else {
                return refuse("frame.unchecked");
            };
            let regular = param.kind() == ParamKind::Regular;
            convention_of(
                names.len() as VarId,
                param.convention(),
                regular.then_some(leading + position),
            );
            position += usize::from(regular);
            names.push(param.name().to_string());
            entry.push(body_parameter_ty(
                param,
                ty.clone(),
                input.declarations.collectors.decls(),
            ));
        }
        let result_name = params
            .iter()
            .find(DeclaredParam::is_named_result)
            .map(DeclaredParam::name)
            .or_else(|| out_self.then_some("self"));
        let named_result = match result_name {
            None => None,
            Some(result) => {
                let ty = match receiver_ty.filter(|_| out_self) {
                    Some(self_ty) => self_ty,
                    None => match &signature.result {
                        Some(ty) => ty.clone(),
                        None => return refuse("frame.unchecked"),
                    },
                };
                let in_memory = out_self
                    && owner.is_some_and(|owner| {
                        input
                            .declarations
                            .initializer_byref_result(owner.name(), effect.raises)
                    });
                let slot = names.len() as VarId;
                names.push(result.to_string());
                if in_memory {
                    entry.push(ty.clone());
                }
                Some(NamedResult {
                    slot,
                    ty,
                    in_memory,
                    receiver: out_self,
                })
            }
        };
        let scope = match scope {
            Some(scope) => scope,
            None => ClosureScope::of_unit(
                input.checked,
                statements,
                EnclosingBinders::of(
                    value_and_type_binders(&owner_binders)
                        .chain(value_and_type_binders(&signature.parameters)),
                ),
            )
            .map_err(|message| EmitError::Failed {
                body: symbol.to_string(),
                message,
            })?,
        };
        Ok(Frame {
            name: symbol.to_string(),
            cfg: Cfg::build_checked_fn(input.checked, &names, statements),
            params: entry,
            scope,
            error: effect
                .raises
                .then(|| effect.error.clone().unwrap_or_else(Ty::error)),
            reference_params,
            read_params,
            handle_binders,
            named_result,
            returns_reference: effect.returns_reference,
        })
    }
}

impl Frame {
    /// The body's generator, as `lower_cfg_nested` frames it and the
    /// import builds it, and those of the closures its walk reached.
    fn emit(self, ctx: &mut Context, input: &EmitInput<'_>) -> EmittedUnit {
        let mut closures = Vec::new();
        let body = self.build(ctx, input, &mut closures);
        EmittedUnit { body, closures }
    }

    /// The body's generator ([`Self::emit`]), each closure its walk
    /// reached pushed onto `closures`.
    fn build(
        self,
        ctx: &mut Context,
        input: &EmitInput<'_>,
        closures: &mut Vec<(String, Result<Ptr<Operation>, EmitError>)>,
    ) -> Result<Ptr<Operation>, EmitError> {
        let Self {
            name,
            cfg,
            params,
            scope,
            error,
            reference_params,
            read_params,
            handle_binders,
            named_result,
            returns_reference,
        } = self;
        let failed = |error: pliron::result::Error| EmitError::Failed {
            body: name.clone(),
            message: error.err.to_string(),
        };
        let mut vars = cfg.vars.clone();
        let mut slot_tys: HashMap<VarId, Ty> = params
            .iter()
            .enumerate()
            .map(|(slot, ty)| (slot as VarId, ty.clone()))
            .collect();
        if let Some(result) = &named_result {
            slot_tys.insert(result.slot, result.ty.clone());
        }
        declared_types(&cfg, &mut slot_tys);
        let ref_bindings = ref_binding_slots(&cfg);
        let error_slot = error.map(|ty| {
            let slot = vars.len() as VarId;
            vars.push("$error".to_string());
            slot_tys.insert(slot, ty);
            slot
        });
        let declaration = input.declarations.function(&name);
        let (signature, extra) = match declaration {
            Some(declaration) => {
                let (signature, extra) = import_declaration(ctx, declaration).map_err(failed)?;
                (signature, Some(extra))
            }
            None => (undeclared_signature(ctx, &name).map_err(failed)?, None),
        };
        // A slot the walk types holds `None` until its body is built.
        let slots: Vec<(PayloadVar, Ty)> = vars
            .iter()
            .enumerate()
            .map(|(slot, var)| {
                let payload = PayloadVar {
                    name: var.clone(),
                    ref_binding: ref_bindings.contains(&(slot as VarId)),
                };
                let ty = slot_tys.get(&(slot as VarId)).cloned();
                (payload, ty.unwrap_or_else(Ty::none))
            })
            .collect();
        let entry_types = slots
            .iter()
            .take(params.len())
            .map(|(_, ty)| slot_type(ctx, ty))
            .collect::<pliron::result::Result<Vec<_>>>()
            .map_err(failed)?;
        let result = import_type(ctx, &BodySignature::of(declaration).ret_ty()).map_err(failed)?;
        let function_type = FunctionType::get(ctx, entry_types, vec![result]).into();
        let symbol = Legaliser::default().legalise(&name);
        let generator = GeneratorOp::new(ctx, symbol, &signature, function_type);
        let op = generator.get_operation();
        let block = generator.body(ctx);
        block.deref_mut(ctx).set_loc(Location::Unknown);
        let built = (|| {
            let slots: Vec<(PayloadVar, &Ty)> =
                slots.iter().map(|(var, ty)| (var.clone(), ty)).collect();
            let (values, params_attr) =
                declare_slots(ctx, block, &slots, params.len()).map_err(failed)?;
            let last_decl = values.iter().skip(params.len()).last().and_then(|value| {
                match value.defining_entity() {
                    DefiningEntity::Op(op) => Some(op),
                    DefiningEntity::Block(_) => None,
                }
            });
            let mut emitter = Emitter {
                name: &name,
                tables: &cfg.checked,
                cfg: &cfg,
                declarations: input.declarations,
                locate: input.locate,
                overloads: input.checked.overloads(),
                binders: scope.binders.clone(),
                program: input.checked,
                scope,
                closures: Vec::new(),
                vars,
                slots: values,
                last_decl,
                entry: block,
                slot_tys,
                runtime_aliases: reference_params,
                read_params,
                handle_binders,
                aliases: HashMap::new(),
                aggregate_loans: HashMap::new(),
                transfer_domain_loans: HashMap::new(),
                conversion_view_loans: HashMap::new(),
                ref_bindings,
                returns_reference,
                owner_slots: cfg.aliases.clone(),
                value_tys: HashMap::new(),
                value_places: HashMap::new(),
                value_spans: HashMap::new(),
                value_regs: HashMap::new(),
                first_stores: HashMap::new(),
                error_slot,
                next_try: 0,
                next_label: cfg.labels,
                raise_target: None,
                try_depth: 0,
                receiver_result: named_result
                    .as_ref()
                    .filter(|result| result.receiver)
                    .map(|result| result.slot),
                returned_result: named_result
                    .as_ref()
                    .filter(|result| !result.in_memory)
                    .map(|result| (result.slot, result.ty.clone())),
                pending_exits: Vec::new(),
                pending_reads: Vec::new(),
                pending_stores: Vec::new(),
                pending_fill: Vec::new(),
                pending_slots: Vec::new(),
                anchors_allowed: false,
                pending_anchors: Vec::new(),
                awaited_setup: None,
                pending_write_backs: Vec::new(),
                called: HashSet::new(),
                call_sites: HashSet::new(),
                subscript_calls: HashSet::new(),
                postludes: HashMap::new(),
                constructed_copies: HashSet::new(),
                iteration_sources: HashMap::new(),
                next_reg: 0,
                loc: None,
                block,
            };
            let walked = emitter.region(ctx, &cfg.root);
            emitter.emit_unreached_closures(ctx);
            closures.append(&mut emitter.closures);
            walked?;
            emitter.number_pending(ctx)?;
            for (slot, value) in emitter.slots.iter().enumerate().skip(params.len()) {
                let Some(ty) = emitter.slot_tys.get(&(slot as VarId)) else {
                    return emitter.refuse("slot.untyped");
                };
                value.set_type(ctx, slot_type(ctx, ty).map_err(failed)?);
            }
            let attributes = &mut op.deref_mut(ctx).attributes;
            if !emitter.vars.is_empty() {
                attributes.set(ATTR_KEY_MOJITO_SLOTS.clone(), params_attr);
            }
            attributes.set(
                ATTR_KEY_MOJITO_BODY.clone(),
                BodyAttr {
                    error_slot: error_slot.map_or(PayloadErrorSlot::Absent, PayloadErrorSlot::Var),
                    removed_params: Vec::new(),
                    callee_removed_params: Vec::new(),
                    removed_args: Vec::new(),
                    callee_removed_args: Vec::new(),
                },
            );
            if let Some(extra) = extra {
                attributes.set(ATTR_KEY_MOJITO_FN_DECL.clone(), extra);
            }
            Ok(())
        })();
        match built {
            Ok(()) => Ok(op),
            Err(error) => {
                Operation::erase(op, ctx);
                Err(error)
            }
        }
    }
}

/// A refusal of `construct` in the body `body`.
fn refused(body: &str, construct: &str) -> EmitError {
    EmitError::Refused {
        body: body.to_string(),
        construct: construct.to_string(),
    }
}

/// Lowering unit `unit`'s own body, framed; `Err` for a unit
/// [`emit_unit`] does not frame.
fn unit_frame(
    ctx: &mut Context,
    input: &EmitInput<'_>,
    unit: LoweringUnit<'_>,
) -> Result<EmittedUnit, EmitError> {
    let checked = input.checked;
    let tables = checked.tables();
    let label = unit_label(checked, &unit);
    let failed = |message: &str| EmitError::Failed {
        body: label.clone(),
        message: message.to_string(),
    };
    let node = |root: CheckedStmtId| {
        tables
            .statement(root)
            .map(|node| &node.op)
            .ok_or_else(|| failed("names no statement"))
    };
    let owner = unit.owner(checked);
    match unit {
        LoweringUnit::Function { root } => {
            let CheckedStmtOp::Def(def) = node(root)? else {
                return Err(failed("is no `def`"));
            };
            Ok(Callable {
                symbol: &def.symbol,
                signature: &def.signature,
                params: &def.params,
                receiver: None,
                owner: None,
                statements: &def.body,
                captures: !def.captures.is_empty(),
                scope: None,
            }
            .emit(ctx, input))
        }
        LoweringUnit::Method { root, member, .. } => {
            let CheckedStmtOp::Struct(declaration) = node(root)? else {
                return Err(failed("is no `struct`"));
            };
            let method = declaration
                .methods
                .get(member)
                .ok_or_else(|| failed("names no method"))?;
            Ok(Callable {
                symbol: &method.symbol,
                signature: &method.signature,
                params: &method.params,
                receiver: method.has_self.then_some(Receiver(method.self_convention)),
                owner,
                statements: &method.body,
                captures: false,
                scope: None,
            }
            .emit(ctx, input))
        }
        LoweringUnit::Wrapper { wrapper, index, .. } => Ok(Callable {
            symbol: &wrapper.lowered_name,
            signature: &wrapper.signature,
            params: &wrapper.params,
            receiver: Some(Receiver(wrapper.self_convention)),
            owner,
            statements: tables.wrapper_roots(index),
            captures: false,
            scope: None,
        }
        .emit(ctx, input)),
        LoweringUnit::TraitMember { root, member, .. } => {
            let CheckedStmtOp::Trait(declaration) = node(root)? else {
                return Err(failed("is no `trait`"));
            };
            let method = declaration
                .methods
                .get(member)
                .ok_or_else(|| failed("names no method"))?;
            let Some(default) = &method.default else {
                return Err(refused(&label, "frame.thunk"));
            };
            Ok(Callable {
                symbol: &method.symbol,
                signature: &method.signature,
                params: &method.params,
                receiver: Some(Receiver(method.self_convention)),
                owner,
                statements: &default.body,
                captures: false,
                scope: None,
            }
            .emit(ctx, input))
        }
        LoweringUnit::Constant { .. } => Err(refused(&label, "frame.thunk")),
        LoweringUnit::FieldwiseConstructor { .. }
        | LoweringUnit::CopyConstructor { .. }
        | LoweringUnit::MoveConstructor { .. }
        | LoweringUnit::Destructor { .. } => Err(refused(&label, "frame.synthesized")),
    }
}

/// The symbol unit `unit` of `checked` lowers its own body to, when
/// [`emit_unit`] frames that body.
fn unit_symbol(checked: &CheckedProgram, unit: &LoweringUnit<'_>) -> Option<String> {
    let op = |root: &CheckedStmtId| checked.tables().statement(*root).map(|node| &node.op);
    match unit {
        LoweringUnit::Function { root } => match op(root)? {
            CheckedStmtOp::Def(def) => Some(def.symbol.clone()),
            _ => None,
        },
        LoweringUnit::Method { root, member, .. } => match op(root)? {
            CheckedStmtOp::Struct(declaration) => {
                Some(declaration.methods.get(*member)?.symbol.clone())
            }
            _ => None,
        },
        LoweringUnit::Wrapper { wrapper, .. } => Some(wrapper.lowered_name.clone()),
        LoweringUnit::TraitMember { root, member, .. } => match op(root)? {
            CheckedStmtOp::Trait(declaration) => declaration
                .methods
                .get(*member)
                .filter(|method| method.default.is_some())
                .map(|method| method.symbol.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// The name a refusal of unit `unit` names: its body's symbol, or else
/// the declaration it belongs to.
fn unit_label(checked: &CheckedProgram, unit: &LoweringUnit<'_>) -> String {
    let declaration = |root: &CheckedStmtId| match &checked.tables().statement(*root)?.op {
        CheckedStmtOp::Struct(declaration) => Some(declaration.name.clone()),
        _ => None,
    };
    let declared = match unit {
        LoweringUnit::Destructor { root }
        | LoweringUnit::FieldwiseConstructor { root }
        | LoweringUnit::CopyConstructor { root }
        | LoweringUnit::MoveConstructor { root } => declaration(root),
        _ => unit.owner(checked).map(|owner| owner.name().to_string()),
    };
    unit_symbol(checked, unit)
        .or(declared)
        .unwrap_or_else(|| format!("{unit:?}"))
}

/// The slot of each `ref` declaration of `cfg`, a `ref` binding wherever
/// the walk reaches it, as the lowering records each one's.
fn ref_binding_slots(cfg: &Cfg) -> HashSet<VarId> {
    cfg.g
        .node_weights()
        .flat_map(|block| &block.instrs)
        .filter_map(|instruction| match instruction {
            HirInstr::Stmt(statement)
                if cfg
                    .checked
                    .statement(statement.node)
                    .is_some_and(|node| matches!(node.op, CheckedStmtOp::RefDecl { .. })) =>
            {
                statement.declared.first().copied()
            }
            _ => None,
        })
        .collect()
}

/// Type each slot a declaration without a value declares, as the MIR
/// lowering types it when it reaches the declaration.
fn declared_types(cfg: &Cfg, slot_tys: &mut HashMap<VarId, Ty>) {
    for block in cfg.g.node_weights() {
        for instruction in &block.instrs {
            if let HirInstr::Declare { dest, ty, .. } = instruction {
                slot_tys.insert(*dest, ty.clone());
            }
        }
    }
}
