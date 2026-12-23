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
use mojito_checked::declaration::TraitDeclaration;
use mojito_checked::declarations::{Declarations, Signature as BodySignature};
use mojito_checked::package::ProgramOverloads;
use mojito_checked::unit::{LoweringUnit, MemberOwner};
use mojito_common::token::SourceSpan;
use mojito_dialect::export::mir_ordered_ops;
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
use mojito_hir::hir::{Cfg, HirExpr, HirInstr, VarId};
use mojito_ir::binders::{EnclosingBinders, value_and_type_binders};
use mojito_ir::call_bindings::lends_parameter_immutably;
use mojito_ir::closures::CaptureSlots;
use mojito_ir::comptime_thunks::ComptimeThunks;
use mojito_ir::declare::{
    DefaultSite, StructMember, UnitFrame, body_parameter_ty, function_binders, member_binders,
    replace_abstract_self, requirement_binders,
};
use mojito_ir::origin_loans::TransferDomains;
use mojito_ir::slots::{BINDING_SLOT_TAG, CALL_RESULT_SLOT};
use mojito_ir::{LoopLabel, MirLoan, MirLoc, TryLabel};
use mojito_symbol::symbol::MODULE_INITIALIZER;
use mojito_types::origin::{Mutability, OwnerId};
use mojito_types::types::Ty;

use crate::calls::AwaitedSetup;
use crate::closure_storage::StorageReceiver;
use crate::closures::ClosureScope;
use crate::storage_members::StorageCall;
use crate::synthesized::{SynthesizedBody, SynthesizedOwner, fieldwise_frame, lifecycle_frame};
use crate::thunks::{emit_defaults, emit_thunks};
use crate::walruses::WalrusYield;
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

/// A function a lowering unit emits: its symbol, and its `kgen.generator`,
/// detached, or why it was not emitted.
pub type Emitted = (String, Result<Ptr<Operation>, EmitError>);

/// `body`, not emitted for the builder's failure `message`.
pub fn failed(body: &str, message: String) -> Emitted {
    let error = EmitError::Failed {
        body: body.to_string(),
        message,
    };
    (body.to_string(), Err(error))
}

/// A refusal of `construct` in the body `body`.
pub fn refused(body: &str, construct: &str) -> EmitError {
    EmitError::Refused {
        body: body.to_string(),
        construct: construct.to_string(),
    }
}

/// Every function lowering unit `unit` lowers to, in the order the lowering
/// builds them.
///
/// A body's come after those its compile-time expressions lift: each
/// evaluated default of its parameters, then each of its own
/// ([`crate::thunks`]). The closures it declares follow it, each with its
/// own likewise, first those the walk reached. A trait's requirement and a
/// module constant have no body, only the functions lifted from them, and a
/// member the compiler synthesizes is a body of its own
/// ([`crate::synthesized`]).
///
/// Each is built as the import makes it of the MIR lowering's, or says why
/// it was not: a construct the emitter does not build
/// ([`EmitError::Refused`]), or a builder's failure. One's refusal never
/// refuses another. A name the unit lifts twice is its first owner's.
pub fn emit_unit(ctx: &mut Context, input: &EmitInput<'_>, unit: LoweringUnit<'_>) -> Vec<Emitted> {
    let mut names = HashSet::new();
    let mut functions = unit_functions(ctx, input, unit).unwrap_or_default();
    functions.retain(|(name, _)| names.insert(name.clone()));
    functions
}

/// The module initializer, the program's top-level statements but its
/// declarations, with the functions lifted from it and the closures it
/// declares, as [`emit_unit`] orders them.
pub fn emit_module_initializer(ctx: &mut Context, input: &EmitInput<'_>) -> Vec<Emitted> {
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
            return vec![failed(MODULE_INITIALIZER, message)];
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
        captures: CaptureSlots::default(),
        returns_reference: false,
        source: BodySource::Statements,
    };
    frame.emit(ctx, input)
}

/// The generator of the closure `def`, whose lifted body is `symbol`,
/// framed in `scope`, and those of the closures it declares
/// ([`crate::closures`]): the storage it is a method of (`storage`), then
/// the caller's parameters, its named result, and a slot for each capture
/// the storage holds, as `lower_nested_node` frames it.
pub fn emit_closure_body(
    ctx: &mut Context,
    input: &EmitInput<'_>,
    (symbol, def): (&str, &CheckedDef),
    storage: Option<StorageReceiver<'_>>,
    scope: ClosureScope,
) -> Vec<Emitted> {
    Callable {
        symbol,
        signature: &def.signature,
        params: &def.params,
        receiver: None,
        owner: None,
        statements: &def.body,
        captures: false,
        closure: Some((scope, storage)),
    }
    .emit(ctx, input)
}

/// The builder's state over one body.
pub struct Emitter<'a> {
    pub name: &'a str,
    pub tables: &'a CheckedTables,
    pub cfg: &'a Cfg,
    /// How many of the frame's leading slots are its parameters and its
    /// named result, those holding its captures aside.
    pub n_params: usize,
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
    /// emitted, returned beside the body's.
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
    /// What the body's local `comptime` bindings denote, and the functions
    /// it lifts.
    pub thunks: &'a ComptimeThunks,
    /// The type a function lifted for one expression returns it at, which
    /// its value converts to as it returns; `None` for any other body.
    pub thunk_result: Option<Ty>,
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
    /// The value of each storage subscript's index, by the register a
    /// place's index step names it with ([`Emitter::index_step`]).
    pub indexes: HashMap<u32, Value>,
    /// The place each walrus of the current statement stored into, which
    /// every later read of the walrus reads.
    pub walrus_destinations: HashMap<CheckedNodeId, mojito_ir::MirPlace>,
    /// The walrus whose setter's value is being built.
    pub walrus_yield: Option<WalrusYield>,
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
    /// The values the argument fill defines, by reservation
    /// ([`Self::reserve_filled`]), numbered after the exits' and before the
    /// copy reads', as the lowering's fill numbers them once the body is
    /// lowered: call by call in the order of the body's ops, and one call's
    /// in the order they are reserved ([`Self::begin_fill`]).
    pending_fill: Vec<FilledValue>,
    /// The part of the fill being built, one call's defaults, collector,
    /// or postlude ([`Self::begin_fill`]).
    fill_part: usize,
    /// The slots the argument fill binds its defaults and its collected
    /// values to, declared after every other slot in the order of the fill's
    /// values ([`Self::filled_slot`]).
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
    /// The value of each local display binding the walk reached, built in
    /// place where it crosses (`materialize[L]()`).
    pub display_values: HashMap<OwnerId, HirExpr>,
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
            part: self.fill_part,
        });
        Ok(slot)
    }

    /// Begin a part of the argument fill: what one call's fill reserves
    /// from now on is numbered together, where the part's last op lies in
    /// the body once it is built ([`Self::fill_places`]).
    pub const fn begin_fill(&mut self) {
        self.fill_part += 1;
    }

    /// Reserve a value the argument fill defines at `span`, with no
    /// origin, numbered once the body is built ([`Self::pending_fill`]).
    pub fn reserve_filled(&mut self, span: &SourceSpan) -> (usize, RegSpan) {
        self.pending_fill.push(FilledValue {
            value: None,
            part: self.fill_part,
        });
        (
            self.pending_fill.len() - 1,
            (span.clone().without_syntax(), None),
        )
    }

    /// Number `value`, an op's result built already, with the argument
    /// fill's values, here in their order ([`Self::pending_fill`]), as the
    /// lowering's fill numbers a collector's element address it makes of a
    /// read the body built.
    pub fn number_late(&mut self, value: Value) {
        self.pending_fill.push(FilledValue {
            value: Some(value),
            part: self.fill_part,
        });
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
            self.pending_fill[*reservation].value = Some(op.deref(ctx).get_result(index));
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

    /// Append `op`, whose results are the registers `regs` with no span, at
    /// the construct's location.
    pub fn define_unspanned(&mut self, ctx: &Context, op: Ptr<Operation>, regs: &[u32]) {
        let location = arguments_location(ctx, self.locate, &vec![None; regs.len()]);
        op.deref_mut(ctx).set_loc(location);
        for (index, reg) in regs.iter().enumerate() {
            let result = op.deref(ctx).get_result(index);
            result.set_name(ctx, Some(register_name(*reg)));
            self.value_regs.insert(result, *reg);
        }
        let own = self.loc.clone().map(MirLoc::from);
        locate_op(ctx, self.locate, op, own.as_ref());
        op.insert_at_back(self.block, ctx);
    }

    /// The next register, of a value with no span.
    pub const fn next_register(&mut self) -> u32 {
        let reg = self.next_reg;
        self.next_reg += 1;
        reg
    }

    /// Append `steps` at the construct's location.
    pub fn place_steps(&self, ctx: &Context, steps: Vec<Ptr<Operation>>) {
        let own = self.loc.clone().map(MirLoc::from);
        for step in steps {
            locate_op(ctx, self.locate, step, own.as_ref());
            step.insert_at_back(self.block, ctx);
        }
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
    fn number_pending(&mut self, ctx: &Context, op: Ptr<Operation>) -> Result<(), EmitError> {
        for value in std::mem::take(&mut self.pending_exits) {
            self.number(ctx, value);
        }
        let places = self.fill_places(ctx, op);
        let place = |part: &usize| places.get(part).copied();
        let fill = std::mem::take(&mut self.pending_fill);
        let mut order: Vec<usize> = (0..fill.len()).collect();
        order.sort_by_key(|reservation| place(&fill[*reservation].part));
        let mut filled = vec![0; fill.len()];
        for reservation in order {
            let Some(value) = fill[reservation].value else {
                return self.refuse("fill.undefined");
            };
            filled[reservation] = self.number(ctx, value);
        }
        for value in std::mem::take(&mut self.pending_reads) {
            self.number(ctx, value);
        }
        for value in std::mem::take(&mut self.pending_stores) {
            self.number(ctx, value);
        }
        let mut slots = std::mem::take(&mut self.pending_slots);
        slots.sort_by_key(|slot| place(&slot.part));
        for pending in slots {
            pending.decl.unlink(ctx);
            match self.last_decl {
                Some(last) => pending.decl.insert_after(ctx, last),
                None => pending.decl.insert_at_front(self.entry, ctx),
            }
            self.last_decl = Some(pending.decl);
            let slot = self.vars.len() as VarId;
            let name = match pending.named_by {
                SlotName::CallResult(reservation) => {
                    format!("{CALL_RESULT_SLOT}{}", filled[reservation])
                }
                SlotName::Element { prefix, register } => format!("{prefix}{register}"),
                SlotName::PassedVarargs => "__passed_varargs__".to_string(),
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

    /// Where each part of the argument fill lies in the body built as `op`,
    /// the position of its last op, in the order the lowering's fill visits
    /// the body's calls: a display built at its consumer's setup lies after
    /// the operands built past it, and a `try`'s re-raising handler ahead of
    /// its `else` and `finally`.
    fn fill_places(&self, ctx: &Context, op: Ptr<Operation>) -> HashMap<usize, usize> {
        let parts: HashMap<Ptr<Operation>, usize> = self
            .pending_fill
            .iter()
            .filter_map(|filled| match filled.value?.defining_entity() {
                DefiningEntity::Op(op) => Some((op, filled.part)),
                DefiningEntity::Block(_) => None,
            })
            .collect();
        if parts.is_empty() {
            return HashMap::new();
        }
        mir_ordered_ops(ctx, op)
            .into_iter()
            .enumerate()
            .filter_map(|(place, op)| Some((*parts.get(&op)?, place)))
            .collect()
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
    /// (`$pack_element_r<N>`, `$list_element_r<N>`).
    Element { prefix: &'static str, register: u32 },
    /// The slot of a list's element references, `__passed_varargs__` as
    /// upstream names it.
    PassedVarargs,
}

/// The frame of one body: its symbol, its HIR, its entry slots' types,
/// its binders and closures, the error it raises, its `ref` parameters, its
/// named result, the slots its captures bind, whether it returns a
/// reference, and what its body is built from.
pub struct Frame {
    pub name: String,
    pub cfg: Cfg,
    pub params: Vec<Ty>,
    pub scope: ClosureScope,
    pub error: Option<Ty>,
    pub reference_params: HashSet<VarId>,
    pub read_params: HashSet<VarId>,
    pub handle_binders: HashMap<VarId, Mutability>,
    pub named_result: Option<NamedResult>,
    pub captures: CaptureSlots,
    pub returns_reference: bool,
    pub source: BodySource,
}

impl Frame {
    /// The functions the body's compile-time expressions lift, its own
    /// generator, as `lower_cfg_nested` frames it and the import builds it,
    /// then those of the closures it declares.
    pub fn emit(self, ctx: &mut Context, input: &EmitInput<'_>) -> Vec<Emitted> {
        let name = self.name.clone();
        let thunks = match &self.source {
            BodySource::Expression(_) => Ok(ComptimeThunks::of_expression(&name)),
            BodySource::Statements | BodySource::Synthesized(_) | BodySource::StorageCall(_) => {
                ComptimeThunks::of(&self.cfg, &name, &self.scope.binders)
            }
        };
        let thunks = match thunks {
            Ok(thunks) => thunks,
            Err(message) => return vec![failed(&name, message)],
        };
        let mut functions = emit_thunks(ctx, input, &thunks, &self.scope.registry);
        let mut closures = Vec::new();
        let body = self.build(ctx, input, &thunks, &mut closures);
        functions.push((name, body));
        functions.append(&mut closures);
        functions
    }

    /// The body's generator ([`Self::emit`]), each closure its walk
    /// reached pushed onto `closures`.
    fn build(
        self,
        ctx: &mut Context,
        input: &EmitInput<'_>,
        thunks: &ComptimeThunks,
        closures: &mut Vec<Emitted>,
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
            captures,
            returns_reference,
            source,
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
                n_params: cfg.n_params - captures.locals(),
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
                thunks,
                thunk_result: match &source {
                    BodySource::Expression(ty) => Some(ty.clone()),
                    BodySource::Statements
                    | BodySource::Synthesized(_)
                    | BodySource::StorageCall(_) => None,
                },
                owner_slots: captures
                    .owners
                    .iter()
                    .copied()
                    .chain(cfg.aliases.iter().map(|(binding, slot)| (*binding, *slot)))
                    .collect(),
                value_tys: HashMap::new(),
                value_places: HashMap::new(),
                value_spans: HashMap::new(),
                value_regs: HashMap::new(),
                indexes: HashMap::new(),
                walrus_destinations: HashMap::new(),
                walrus_yield: None,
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
                fill_part: 0,
                pending_slots: Vec::new(),
                anchors_allowed: false,
                pending_anchors: Vec::new(),
                awaited_setup: None,
                display_values: HashMap::new(),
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
            let bound = captures.storage.as_ref().map_or(Ok(()), |storage| {
                emitter.capture_storage_prologue(ctx, storage)
            });
            let walked = bound.and_then(|()| match &source {
                BodySource::Synthesized(body) => {
                    emitter.synthesized_member(ctx, body, named_result.as_ref())
                }
                BodySource::StorageCall(call) => emitter.storage_call(ctx, call),
                BodySource::Statements | BodySource::Expression(_) => {
                    emitter.region(ctx, &cfg.root)
                }
            });
            emitter.emit_unreached_closures(ctx);
            closures.append(&mut emitter.closures);
            walked?;
            emitter.number_pending(ctx, op)?;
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

/// What a frame's body is built from.
pub enum BodySource {
    /// The walk of its HIR.
    Statements,
    /// The walk of its HIR, which returns one expression at this type: a
    /// function lifted for a compile-time expression or a default.
    Expression(Ty),
    /// The fields a member the compiler synthesizes initializes, with no
    /// HIR.
    Synthesized(SynthesizedBody),
    /// The forward of a closure storage's `__call__` witness to the
    /// storage's method, with no HIR.
    StorageCall(StorageCall),
}

/// A frame's named result: a declared `out` parameter or an initializer's
/// `out self`, the slot after the caller's parameters, typed as the
/// result.
pub struct NamedResult {
    pub slot: VarId,
    pub ty: Ty,
    /// Whether the result is passed in memory, its slot the trailing
    /// entry argument, which the body initializes; otherwise every exit
    /// returns its value.
    pub in_memory: bool,
    /// Whether it is an initializer's `out self`, which a `return value`
    /// stores into.
    pub receiver: bool,
}

/// A value the argument fill defines, once its op is built, and the part
/// of the fill reserving it ([`Emitter::begin_fill`]).
struct FilledValue {
    value: Option<Value>,
    part: usize,
}

/// A slot the argument fill binds, declared by `decl`, whose reference is
/// `value`, typed `ty`, named by `named_by`, and bound by the part `part`
/// of the fill ([`Emitter::filled_slot`]).
struct PendingSlot {
    decl: Ptr<Operation>,
    value: Value,
    ty: Ty,
    named_by: SlotName,
    part: usize,
}

/// The first `VarId` of the slots the argument fill binds, which are
/// numbered only once the body is built.
const PENDING_SLOT_BASE: VarId = 1 << 30;

/// The register a [`Emitter::late`] result holds until the body is
/// numbered.
const LATE_REG: u32 = u32::MAX;

/// A member's receiver `self`, by its convention.
#[derive(Clone, Copy)]
struct Receiver(Option<ArgConvention>);

/// What a body is framed from: its symbol, its checked signature and
/// declared parameters, its receiver's convention when it has `self`,
/// the struct or trait it is a member of, its statements, whether it
/// captures, and, for a closure, the scope its declaration frames it in and
/// the storage it is a method of.
struct Callable<'a, P> {
    symbol: &'a str,
    signature: &'a CheckedSignature,
    params: &'a [P],
    receiver: Option<Receiver>,
    owner: Option<MemberOwner<'a>>,
    statements: &'a [CheckedStmtId],
    captures: bool,
    closure: Option<(ClosureScope, Option<StorageReceiver<'a>>)>,
}

impl<P: DeclaredParam> Callable<'_, P> {
    /// The body's generator, framed as `lower_struct_member` and
    /// `lower_function` frame it: the receiver `self` first, unless it is
    /// an initializer's `out self`, then the caller's parameters, a
    /// collector's slot typed as its body binds it (`body_parameter_ty`),
    /// then the named result; the owner's binders before the callable's.
    /// A handle binder is a regular parameter's, counted over regular
    /// parameters only. A closure's storage is its leading `read`
    /// parameter, and its captures follow the named result. A closure's
    /// binders and closures are its declaration's scope's; any other body's
    /// are its owner's, then its own, and those of the closures it declares.
    fn emit(self, ctx: &mut Context, input: &EmitInput<'_>) -> Vec<Emitted> {
        let symbol = self.symbol.to_string();
        match self.frame(input) {
            Ok(frame) => frame.emit(ctx, input),
            Err(error) => vec![(symbol, Err(error))],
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
            closure,
        } = self;
        let (scope, storage) =
            closure.map_or((None, None), |(scope, storage)| (Some(scope), storage));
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
        if let Some(storage) = &storage {
            let (name, ty) = storage.parameter();
            convention_of(0, None, None);
            names.push(name);
            entry.push(ty);
        }
        // A closure's storage is no argument its contract counts.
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
                input.declarations.collector_decls(),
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
        let (captures, shadowed) = match storage {
            Some(storage) => {
                let captures = storage.capture_slots(names.len());
                names.extend(storage.captures.iter().map(|capture| capture.name.clone()));
                (captures, storage.shadowed)
            }
            None => (CaptureSlots::default(), HashSet::new()),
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
            cfg: Cfg::build_checked_fn_with_captures(input.checked, &names, shadowed, statements),
            params: entry,
            scope,
            error: effect
                .raises
                .then(|| effect.error.clone().unwrap_or_else(Ty::error)),
            reference_params,
            read_params,
            handle_binders,
            named_result,
            captures,
            returns_reference: effect.returns_reference,
            source: BodySource::Statements,
        })
    }
}

/// The functions of lowering unit `unit` ([`emit_unit`]); `None` when its
/// nodes are not of its kind.
fn unit_functions(
    ctx: &mut Context,
    input: &EmitInput<'_>,
    unit: LoweringUnit<'_>,
) -> Option<Vec<Emitted>> {
    let checked = input.checked;
    Some(match UnitFrame::of(unit, checked)? {
        UnitFrame::Function(def) => {
            let binders = function_binders(&def.signature);
            let sites = def
                .params
                .iter()
                .enumerate()
                .map(|(position, parameter)| DefaultSite {
                    checked,
                    owner: &def.symbol,
                    parameter: &parameter.name,
                    default: parameter.default,
                    binders: &binders,
                    ty: def.signature.default_param(position),
                });
            let mut functions = emit_defaults(ctx, input, sites);
            let callable = Callable {
                symbol: &def.symbol,
                signature: &def.signature,
                params: &def.params,
                receiver: None,
                owner: None,
                statements: &def.body,
                captures: !def.captures.is_empty(),
                closure: None,
            };
            functions.extend(callable.emit(ctx, input));
            functions
        }
        UnitFrame::Member(owner, member) => member_functions(ctx, input, owner, &member),
        UnitFrame::Wrapper(owner, member) => member_functions(ctx, input, owner, &member),
        UnitFrame::Requirement {
            trait_name, method, ..
        } => {
            let binders = requirement_binders(trait_name, method);
            // A requirement's defaults are typed at the trait's own `Self`.
            let self_type = TraitDeclaration::self_type(trait_name);
            let types: Vec<Option<Ty>> = (0..method.params.len())
                .map(|position| {
                    let ty = method.signature.default_param(position)?;
                    replace_abstract_self(ty, &self_type)
                })
                .collect();
            let sites = method
                .params
                .iter()
                .zip(&types)
                .map(|(parameter, ty)| DefaultSite {
                    checked,
                    owner: &method.symbol,
                    parameter: &parameter.name,
                    default: parameter.default,
                    binders: &binders,
                    ty: ty.as_ref(),
                });
            emit_defaults(ctx, input, sites)
        }
        UnitFrame::Fieldwise(structure) => {
            let parameters = structure.fieldwise_parameters();
            fieldwise_frame(input, &SynthesizedOwner::of(&structure), &parameters).emit(ctx, input)
        }
        UnitFrame::Lifecycle(structure, member) => {
            let owner = SynthesizedOwner::of(&structure);
            lifecycle_frame(input, &owner, &structure.fields(), member).emit(ctx, input)
        }
        UnitFrame::Constant(root) => {
            let cfg = Cfg::build_checked_fn(checked, &[], &[root]);
            match ComptimeThunks::of(&cfg, MODULE_INITIALIZER, &EnclosingBinders::default()) {
                Ok(thunks) => emit_thunks(ctx, input, &thunks, &HashMap::new()),
                Err(message) => vec![failed(MODULE_INITIALIZER, message)],
            }
        }
    })
}

/// The functions of `member` of `owner`: its defaults', then its body's.
fn member_functions<P: DeclaredParam>(
    ctx: &mut Context,
    input: &EmitInput<'_>,
    owner: MemberOwner<'_>,
    member: &StructMember<'_, P>,
) -> Vec<Emitted> {
    let binders = member_binders(&owner.binders(input.checked), member.signature);
    let sites = member
        .params
        .iter()
        .enumerate()
        .map(|(position, parameter)| DefaultSite {
            checked: input.checked,
            owner: member.lowered,
            parameter: parameter.name(),
            default: member.defaults.get(position).copied().flatten(),
            binders: &binders,
            ty: member.signature.default_param(position),
        });
    let mut functions = emit_defaults(ctx, input, sites);
    let callable = Callable {
        symbol: member.lowered,
        signature: member.signature,
        params: member.params,
        receiver: member.has_self.then_some(Receiver(member.self_convention)),
        owner: Some(owner),
        statements: member.statements,
        captures: false,
        closure: None,
    };
    functions.extend(callable.emit(ctx, input));
    functions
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
