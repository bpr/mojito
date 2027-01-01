//! The emitter's state and a body's frame, the counterpart of upstream's
//! `IREmitter`: the block being built, the location the ops it builds
//! take, the next value's number, and the body's slots.
//!
//! A frame is a body's generator: its signature, its entry block binding
//! the parameter slots, a `lit.var.decl` for each other slot the frame is
//! entered with, a named result's, each capture's, and the error's, then the
//! body's ops. Every other slot is made where its statement is emitted, as
//! upstream's `emitVarDecl` makes it: numbered, labeled, and declared after
//! the slots before it at the entry block's head ([`Emitter::declare_local`],
//! [`Emitter::synthesized_slot`]), and typed there or by the store that binds
//! it ([`Emitter::type_slot`]). A body with no slot binds nothing.

use mojito_checked::ast_type::AstType;
use mojito_dialect::call_contract::CalleeResults;
use mojito_dialect::declaration::TraitDeclaration;
use mojito_dialect::kgen::types::NoneType;
use mojito_dialect::lit::types::OriginMutSlot;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::ops::{Deref, DerefMut};

use pliron::basic_block::BasicBlock;
use pliron::builtin::types::FunctionType;
use pliron::context::{Context, Ptr};
use pliron::identifier::{Identifier, Legaliser};
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;
use pliron::value::{DefiningEntity, Value};

use mojito_ast::ast::{ArgConvention, DeclaredParam, ParamKind};
use mojito_checked::checked::{CheckedNodeId, CheckedSignature, CheckedStmtId, CheckedTables};
use mojito_checked::package::ProgramOverloads;
use mojito_checked::steps::Reach;
use mojito_checked::unit::{CheckedBody, LoweringUnit, MemberOwner};
use mojito_common::owner::OwnerId;
use mojito_common::slot::{SHADOW_SLOT_TAG, VarId};
use mojito_common::token::SourceSpan;
use mojito_dialect::call_bindings::lends_parameter_immutably;
use mojito_dialect::declarations::Declarations;
use mojito_dialect::import::register_name;
use mojito_dialect::kgen::decl::{function_parts, undeclared_signature};
use mojito_dialect::kgen::ops::{GeneratorOp, Signature, signature_func};
use mojito_dialect::lit::type_decl_info::TypeDeclInfo;
use mojito_dialect::lit::var::VarDeclOp;
use mojito_dialect::location::{Locate, OpLoc, RegSpan, arguments_location, locate_op};
use mojito_dialect::mojito::slot::{
    ATTR_KEY_MOJITO_SLOTS, ATTR_KEY_MOJITO_VAR, PayloadVar, SlotsAttr, VarAttr, declare_slots,
    slot_type,
};
use mojito_dialect::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_FN_DECL, BodyAttr, FnDeclAttr, PayloadErrorSlot,
};
use mojito_dialect::place::PlaceLoan;
use mojito_dialect::type_facts::replace_abstract_self;
use mojito_dialect::types::isa;
use mojito_symbol::symbol::MODULE_INITIALIZER;

use crate::binders::EnclosingBinders;
use crate::calls::AwaitedSetup;
use crate::closure_analysis::{BodyCapture, NestedCapture, def_of};
use crate::closure_storage::StorageReceiver;
use crate::closures::{ClosureScope, EmittedClosure};
use crate::comptime_thunks::ComptimeThunks;
use crate::control_flow::LoopTarget;
use crate::declare::{
    DefaultSite, StructMember, UnitFrame, body_parameter_ty, function_binders, member_binders,
    requirement_binders,
};
use crate::expr_tree::ExprTree;
use crate::storage_members::StorageCall;
use crate::suites::{BodyStep, OpenSuites, StepOf, body_steps};
use crate::synthesized::{SynthesizedBody, SynthesizedOwner, fieldwise_frame, lifecycle_frame};
use crate::thunks::{emit_defaults, emit_thunks};
use crate::try_stmt::RaiseContext;
use crate::walruses::WalrusYield;
use crate::write_backs::PendingWriteBack;

/// What a body's ops are emitted from: what the check says of it, the
/// program's declarations, those the module's symbols name, and where a
/// span's start is placed.
pub struct EmitInput<'a> {
    pub checked: CheckedBody<'a>,
    pub declarations: &'a Declarations,
    /// What the module the bodies are emitted beside declares, which answers
    /// a rule over a type.
    pub types: &'a TypeDeclInfo,
    pub locate: Locate<'a>,
}

/// Why a body was not emitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmitError {
    /// The body holds a construct the emitter does not build yet, named by
    /// a stable label: `frame.*` for a frame, `stmt.*` for a
    /// statement, `term.*` for a terminator, and `expr.*` for an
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

/// Whether `ty` is `None` (`!kgen.none`) or `NoneType`, the types of a body
/// that gives back nothing.
pub fn yields_nothing(ctx: &Context, ty: TypeHandle) -> bool {
    isa::<NoneType>(ctx, ty) || AstType(ty).is_none_type(ctx)
}

/// Every function lowering unit `unit` lowers to: its lifted functions beside
/// its own.
///
/// A body's come after those its compile-time expressions lift: each
/// evaluated default of its parameters, then each of its own
/// ([`crate::thunks`]). The closures it declares follow it, each with its
/// own likewise, in declaration order. A trait's requirement and a
/// module constant have no body, only the functions lifted from them, and a
/// member the compiler synthesizes is a body of its own
/// ([`crate::synthesized`]).
///
/// Each is built, or says why it was not: a construct the emitter does not
/// build ([`EmitError::Refused`]), or a builder's failure. One's refusal never
/// refuses another. A name the unit lifts twice is its first owner's.
pub fn emit_unit(ctx: &mut Context, input: &EmitInput<'_>, unit: LoweringUnit<'_>) -> Vec<Emitted> {
    let mut unit = open_unit(ctx, input, unit);
    while unit.advance(ctx, input) {}
    end_unit(ctx, input, unit)
}

/// Begin `unit`, none of whose body's steps is taken ([`emit_unit`]).
pub fn open_unit(ctx: &mut Context, input: &EmitInput<'_>, unit: LoweringUnit<'_>) -> OpenUnit {
    unit_functions(ctx, input, unit).unwrap_or_else(|| OpenUnit::whole(Vec::new()))
}

/// The functions of `unit`, each of whose steps is taken ([`emit_unit`]).
pub fn end_unit(ctx: &mut Context, input: &EmitInput<'_>, unit: OpenUnit) -> Vec<Emitted> {
    let mut names = HashSet::new();
    let mut functions = unit.finish(ctx, input);
    functions.retain(|(name, _)| names.insert(name.clone()));
    functions
}

/// Begin the module initializer, whose statements are `statements`, the
/// program's top-level ones but its declarations. Its functions are it, those
/// lifted from it, and the closures it declares, as [`emit_unit`] orders them.
pub fn open_module_initializer(
    ctx: &mut Context,
    input: &EmitInput<'_>,
    statements: &[CheckedStmtId],
) -> OpenUnit {
    let binders = EnclosingBinders::new(ctx);
    let scope = ClosureScope::new(binders, &HashMap::new());
    let frame = Frame {
        name: MODULE_INITIALIZER.to_string(),
        names: Vec::new(),
        statements: statements.to_vec(),
        params: Vec::new(),
        scope,
        error: None,
        reference_params: HashSet::new(),
        read_params: HashSet::new(),
        handle_binders: HashMap::new(),
        named_result: None,
        captures: Vec::new(),
        returns_reference: false,
        source: BodySource::Statements,
    };
    frame.start(ctx, input)
}

/// The captures of a closure's body, in capture order, and the name its storage
/// is to have.
pub type NamedCaptures<'a> = (&'a str, &'a [NestedCapture]);

/// Begin the body of the closure statement `declaration` declares, framed in
/// `scope`, and the closures it declares ([`crate::closures`]). It takes the
/// steps of `statements`, then its end's, as it advances, past those it is given
/// ([`OpenUnit::take`]). One with `captures` leads with the argument its storage
/// is to be ([`OpenUnit::lift_into_method`]), then the caller's parameters, its
/// named result, and a slot for each capture its list names.
pub fn open_closure_body(
    ctx: &mut Context,
    input: &EmitInput<'_>,
    (declaration, statements): (CheckedStmtId, &[CheckedStmtId]),
    captures: Option<NamedCaptures<'_>>,
    scope: ClosureScope,
) -> OpenUnit {
    let def = def_of(input.checked, declaration);
    let callable = Callable {
        symbol: &def.lowered(),
        signature: &def.signature,
        params: &def.params,
        receiver: None,
        owner: None,
        statements,
        captures: false,
        closure: Some((scope, captures)),
    };
    let mut unit = callable.start(ctx, input);
    if let (Some(body), Some((storage, _))) = (&mut unit.body, captures) {
        body.closure = Some((declaration, storage.to_string()));
    }
    unit
}

/// A new block, with no arguments, at the end of region `index` of `op`.
pub fn region_block(ctx: &mut Context, (op, index): (Ptr<Operation>, usize)) -> Ptr<BasicBlock> {
    let block = BasicBlock::new(ctx, None, Vec::new());
    block.deref_mut(ctx).set_loc(Location::Unknown);
    block.insert_at_back(op.deref(ctx).get_region(index), ctx);
    block
}

/// What is emitted of one body so far, between two of its steps
/// ([`BodyStep`]).
///
/// It borrows nothing of the checked program, whose tables may take more
/// nodes before the next step: upstream's statement parser keeps its builder,
/// its scope, and its raise context so, and makes an `IREmitter` of them where
/// it emits ([`Self::emitter`]).
pub struct OpenBody {
    /// The body's generator.
    op: Ptr<Operation>,
    /// The attributes the generator takes once its body is built.
    params_attr: SlotsAttr,
    extra: Option<FnDeclAttr>,
    /// The steps not taken yet.
    steps: VecDeque<BodyStep>,
    /// What a step refused, after which none is taken.
    error: Option<EmitError>,
    /// The value a function lifted for one expression returns at its end.
    pub returned: Option<CheckedNodeId>,
    pub name: String,
    /// How many of the frame's leading slots are its parameters and its
    /// named result, those holding its captures aside.
    pub n_params: usize,
    /// The binders in scope: the declaration's, then the `comptime for`
    /// indices entered.
    pub binders: EnclosingBinders,
    /// The closures in scope and those of the body's own not emitted yet.
    pub scope: ClosureScope,
    /// The functions of each closure the walk emitted.
    pub closures: Vec<EmittedClosure>,
    /// Each slot's name, by its `VarId`: those the frame is entered with, then
    /// each the walk makes.
    pub vars: Vec<String>,
    /// Each slot's reference, by its `VarId`.
    slots: Vec<Value>,
    /// The last `lit.var.decl` of the entry block, after which the next slot
    /// the walk makes is declared; `None` while there is none.
    last_decl: Option<Ptr<Operation>>,
    /// The entry block, which declares the slots.
    entry: Ptr<BasicBlock>,
    /// Each slot's type, by its `VarId`: the entry's, then what the walk types
    /// each at ([`Emitter::type_slot`]).
    pub slot_tys: SlotTypes,
    /// The slots holding a reference a read or a write goes through: the
    /// reference parameters.
    pub runtime_aliases: HashSet<VarId>,
    /// The `read` parameters, whose storage lends only an immutable
    /// reference.
    pub read_params: HashSet<VarId>,
    /// The mutability of each `ref` parameter's origin binder, which a
    /// reference to a place rooted at it takes.
    pub handle_binders: HashMap<VarId, OriginMutSlot>,
    /// The place each `ref` binding over a place aliases, as the loan its
    /// declaration establishes: a read or a write of the binding goes to
    /// that place through it.
    pub aliases: HashMap<VarId, PlaceLoan>,
    /// The loans each slot's value holds, which a copy of it carries.
    pub aggregate_loans: HashMap<VarId, Vec<PlaceLoan>>,
    /// The loans each conversion of a materialized temporary holds on the
    /// slot the temporary was stored in, by the conversion's node.
    pub conversion_view_loans: HashMap<CheckedNodeId, Vec<PlaceLoan>>,
    /// The body's `ref` bindings ([`Emitter::mark_ref_binding`]).
    pub ref_bindings: HashSet<VarId>,
    /// What the body's local `comptime` bindings denote, and the functions
    /// it lifts, as far as the walk has reached.
    pub thunks: ComptimeThunks,
    /// The functions lifted for the body's compile-time expressions, each
    /// emitted where the walk reached its expression, which come before the
    /// body's own.
    pub lifted: Vec<Emitted>,
    /// The type a function lifted for one expression returns it at, which
    /// its value converts to as it returns; `None` for any other body.
    pub thunk_result: Option<TypeHandle>,
    /// Whether the body returns a reference, so a `return` returns its
    /// value's place's reference.
    pub returns_reference: bool,
    /// Whether the body returns a value other than `None`.
    pub returns_value: bool,
    /// The slot each checked binding names, as the walk binds it.
    pub owner_slots: HashMap<OwnerId, VarId>,
    /// A closure's captures, in capture order.
    pub captures: Vec<BodyCapture>,
    /// The declaration of a closure with storage, and the storage's name, which
    /// its captures are read again from as its body grows.
    pub closure: Option<(CheckedStmtId, String)>,
    /// The slots each enclosing loop's current element and iterator are in,
    /// innermost last, which a `return` keeps live until its value is read.
    pub loop_cleanups: Vec<Vec<VarId>>,
    /// The type of each value typed as it is built, a literal's, a copy's, or
    /// a reference's; any other value is typed only once its body is built.
    pub value_tys: HashMap<Value, TypeHandle>,
    /// The place each read of a place loaded or each reference to one
    /// addresses, as the read or the reference was built: where a chained
    /// comparison's middle operand lies, which its next link reads again.
    pub value_places: HashMap<Value, mojito_dialect::place::Place>,
    /// The span of each value, which the conversion of a raised one to its
    /// handler's type takes ([`RaiseContext`]).
    pub value_spans: HashMap<Value, RegSpan>,
    /// The register each value the walk defined is numbered, which names
    /// the call-result slot holding it.
    pub value_regs: HashMap<Value, u32>,
    /// The value of each storage subscript's index, by the register a
    /// place's index step names it with ([`Emitter::index_step`]).
    pub indexes: HashMap<u32, Value>,
    /// The place each walrus of the current statement stored into, which
    /// every later read of the walrus reads.
    pub walrus_destinations: HashMap<CheckedNodeId, mojito_dialect::place::Place>,
    /// The walrus whose setter's value is being built.
    pub walrus_yield: Option<WalrusYield>,
    /// The frame's error slot, which a raise outside every `try` leaves
    /// through.
    pub error_slot: Option<VarId>,
    /// The next `try`'s number.
    pub next_try: u32,
    /// The `try` whose body is being built, which takes its raises.
    pub raise_context: Option<RaiseContext>,
    /// The loops a statement being built is inside, innermost last.
    pub loops: Vec<LoopTarget>,
    /// The next loop's number.
    pub next_loop: u32,
    /// The compound statements open, outermost first.
    pub open: Vec<OpenSuites>,
    /// How the next statement of the suite being taken is reached.
    pub reach: Reach,
    /// The location of the statement being built.
    pub statement: Option<SourceSpan>,
    /// The slot of an initializer's `out self`, which a `return value`
    /// stores into.
    pub receiver_result: Option<VarId>,
    /// The slot of a named result the body returns, and its type: every
    /// exit returning nothing else forwards it.
    pub returned_result: Option<(VarId, TypeHandle)>,
    /// The values each exit forwards the returned result into, in the
    /// order the walk reaches them, which are numbered after the body's.
    pub pending_exits: Vec<Value>,
    /// The values a copy construction reads its source through, in the
    /// order the walk reaches them, numbered after the exits'.
    pub pending_reads: Vec<Value>,
    /// The results of the setter calls subscript stores make, in the order the
    /// walk reaches them, numbered after every other value
    /// ([`Emitter::define_late`]).
    pending_stores: Vec<Value>,
    /// Whether the call whose operands are being built anchors a loan-carrying
    /// temporary argument: not a construction of its own type's, nor a call
    /// whose recorded `ref` arguments carry the loans.
    pub anchors_allowed: bool,
    /// The `$arg_loan_r<N>` slots anchored since the last flush, each kept
    /// alive when the construct consuming it ends.
    pub pending_anchors: Vec<VarId>,
    /// The reference result the operand or receiver being built is read
    /// as, at its consumer's setup: a direct call's from its call's setup
    /// on, an accessor's or a method's from after its slot's loans.
    pub awaited_setup: Option<AwaitedSetup>,
    /// The op the setup of the subscript being called begins after, else the
    /// block's head ([`Emitter::locate_appended`]).
    pub appended_after: Option<Ptr<Operation>>,
    /// The value of each local display binding the walk reached, built in
    /// place where it crosses (`materialize[L]()`).
    pub display_values: HashMap<OwnerId, ExprTree>,
    /// The written-back subscripts whose stores await the end of the
    /// operation using them ([`Emitter::with_write_backs`]).
    pub pending_write_backs: Vec<PendingWriteBack>,
    /// The calls whose interior invalidations are made, by node.
    pub called: HashSet<CheckedNodeId>,
    /// The locations of the calls whose interior invalidations are made.
    pub call_sites: HashSet<SourceSpan>,
    /// The accessor calls subscripts made, whose results are never produced in
    /// place, where a method call's are (a divergence on `docs/roadmap.md`'s
    /// `mojo-shape` track).
    pub subscript_calls: HashSet<Ptr<Operation>>,
    /// The last op of the postlude following each call passing a
    /// collector ([`crate::collectors`]), past which the call still
    /// produces its result in place.
    pub postludes: HashMap<Ptr<Operation>, Ptr<Operation>>,
    /// The values `copy=` constructions copy, which a collector takes as a
    /// call's result and never addresses at the place they copy.
    pub constructed_copies: HashSet<Value>,
    /// The place each borrowed iteration source's slot borrows, which its
    /// `__iter__` call is made on.
    pub iteration_sources: HashMap<VarId, mojito_dialect::place::Place>,
    next_reg: u32,
    /// The location of the construct being emitted, which an op without a
    /// result takes.
    loc: Option<SourceSpan>,
    /// The block ops are appended to.
    block: Ptr<BasicBlock>,
}

impl OpenBody {
    /// The emitter of one step of the body, which reads `input`.
    fn emitter<'a>(&'a mut self, input: &EmitInput<'a>) -> Emitter<'a> {
        Emitter {
            tables: input.checked.tables(),
            declarations: input.declarations,
            types: input.types,
            locate: input.locate,
            overloads: input.checked.overloads(),
            checked: input.checked,
            body: self,
        }
    }

    /// Take the next step; whether there was one.
    fn advance(&mut self, ctx: &mut Context, input: &EmitInput<'_>) -> bool {
        let next = self.steps.pop_front();
        next.is_some_and(|step| {
            self.take(ctx, input, step);
            true
        })
    }

    /// Take `step`, unless one was refused. What is open when one is refused is
    /// abandoned, and the steps left are dropped.
    fn take(&mut self, ctx: &mut Context, input: &EmitInput<'_>, step: BodyStep) {
        if self.error.is_some() {
            return;
        }
        match self
            .open
            .last_mut()
            .map_or(StepOf::Own, |open| open.step_of(step))
        {
            StepOf::Own => {}
            StepOf::Dead => return,
            StepOf::Closure(unit) => return unit.take(ctx, input, step),
        }
        let mut emitter = self.emitter(input);
        if let Err(error) = emitter.step(ctx, step) {
            emitter.abandon(ctx);
            self.steps.clear();
            self.error = Some(error);
        }
    }

    /// Push onto `functions` those the body's compile-time expressions lifted,
    /// its own generator, and those of the closures it declares, one the walk
    /// did not reach included. A refused body's generator is erased.
    fn finish(
        mut self: Box<Self>,
        ctx: &mut Context,
        input: &EmitInput<'_>,
        functions: &mut Vec<Emitted>,
    ) {
        self.emitter(input).emit_unreached_closures(ctx, 0);
        if self.error.is_none() {
            self.emitter(input).number_pending(ctx);
        }
        functions.append(&mut self.lifted);
        let op = self.op;
        let built = if let Some(error) = self.error {
            Operation::erase(op, ctx);
            Err(error)
        } else {
            let attributes = &mut op.deref_mut(ctx).attributes;
            if !self.vars.is_empty() {
                attributes.set(ATTR_KEY_MOJITO_SLOTS.clone(), self.params_attr);
            }
            let error_slot = self.error_slot;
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
            if let Some(extra) = self.extra {
                attributes.set(ATTR_KEY_MOJITO_FN_DECL.clone(), extra);
            }
            Ok(op)
        };
        functions.push((self.name, built));
        self.closures.sort_by_key(|closure| closure.place);
        functions.extend(
            self.closures
                .into_iter()
                .flat_map(|closure| closure.functions),
        );
    }
}

/// One step of a body's emission: the body's state, which it derefs to, and
/// what the step reads, borrowed for the step alone.
pub struct Emitter<'a> {
    pub tables: &'a CheckedTables,
    pub declarations: &'a Declarations,
    pub types: &'a TypeDeclInfo,
    pub locate: Locate<'a>,
    /// The program's overload sets, which tell a function's name read as
    /// a value from an unbound name.
    pub overloads: &'a ProgramOverloads,
    /// What the check says of the body, whose closures the walk emits where
    /// their declarations stand ([`Self::emit_closure`]).
    pub checked: CheckedBody<'a>,
    pub body: &'a mut OpenBody,
}

impl Deref for Emitter<'_> {
    type Target = OpenBody;

    fn deref(&self) -> &OpenBody {
        self.body
    }
}

impl DerefMut for Emitter<'_> {
    fn deref_mut(&mut self) -> &mut OpenBody {
        self.body
    }
}

impl<'a> Emitter<'a> {
    /// What the functions lifted from this body are emitted from, as it is.
    pub const fn input(&self) -> EmitInput<'a> {
        EmitInput {
            checked: self.checked,
            declarations: self.declarations,
            types: self.types,
            locate: self.locate,
        }
    }
}

impl Emitter<'_> {
    /// A refusal of `construct` in this body.
    pub fn refuse<T>(&self, construct: &str) -> Result<T, EmitError> {
        Err(refused(&self.name, construct))
    }

    /// The failure `message` in this body.
    pub fn failure(&self, message: String) -> EmitError {
        EmitError::Failed {
            body: self.name.clone(),
            message,
        }
    }

    /// Whether the body is a function lifted for one expression, which lifts
    /// none of its own and declares only that expression's lambdas.
    pub fn lifted_for_expression(&self) -> bool {
        self.thunk_result.is_some()
    }

    /// A builder's failure in this body.
    pub fn failed(&self, error: &pliron::result::Error) -> EmitError {
        self.failure(error.err.to_string())
    }

    /// The reference slot `var` is.
    pub fn slot(&self, var: VarId) -> Result<Value, EmitError> {
        match self.slots.get(var as usize) {
            Some(value) => Ok(*value),
            None => self.refuse("slot.undeclared"),
        }
    }

    /// The slot whose reference `value` is.
    pub fn slot_var(&self, value: Value) -> Option<VarId> {
        self.slots
            .iter()
            .position(|slot| *slot == value)
            .map(|slot| slot as VarId)
    }

    /// Type slot `var` `ty`, and its declaration with it. A parameter's slot
    /// keeps its entry argument's type.
    pub fn type_slot(&mut self, ctx: &Context, var: VarId, ty: TypeHandle) {
        if let Some(value) = self.slots.get(var as usize)
            && matches!(value.defining_entity(), DefiningEntity::Op(_))
        {
            value.set_type(ctx, slot_type(ctx, ty));
        }
        self.slot_tys.0.insert(var, ty);
    }

    /// A result whose register [`Self::define_late`] numbers after every
    /// other value, at `span` with no origin.
    pub fn late(span: &SourceSpan) -> (u32, RegSpan) {
        (LATE_REG, (span.clone().without_syntax(), None))
    }

    /// Number `value`, the result of an op built at [`Self::late`]'s
    /// register, after every other value of the body
    /// ([`OpenBody::pending_stores`]), the op located at the construct, as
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

    /// The slot a declaration of `name` makes: spelled so, or tagged by its
    /// number when a slot already is.
    pub fn declare_local(&mut self, ctx: &mut Context, name: &str) -> Result<VarId, EmitError> {
        if self.vars.iter().any(|var| var == name) {
            return self.synthesized_slot(ctx, &format!("{name}{SHADOW_SLOT_TAG}"));
        }
        self.new_slot(ctx, name)
    }

    /// The slot of checked binding `binding`, written `name`, which the
    /// statement binding it declares ([`Self::declare_local`]) the first time.
    pub fn declare_binding_slot(
        &mut self,
        ctx: &mut Context,
        binding: OwnerId,
        name: &str,
    ) -> Result<VarId, EmitError> {
        if let Some(slot) = self.owner_slots.get(&binding) {
            return Ok(*slot);
        }
        let slot = self.declare_local(ctx, name)?;
        self.owner_slots.insert(binding, slot);
        Ok(slot)
    }

    /// The slot checked binding `binding`, written `name`, already has: the one
    /// its declaration made, else the parameter's its name spells, which its
    /// first use binds.
    pub fn bound_slot(&mut self, binding: Option<OwnerId>, name: &str) -> Option<VarId> {
        if let Some(slot) = binding.and_then(|binding| self.owner_slots.get(&binding)) {
            return Some(*slot);
        }
        let slot = self
            .vars
            .iter()
            .take(self.n_params)
            .position(|var| var == name)? as VarId;
        if self.owner_slots.values().any(|bound| *bound == slot) {
            return None;
        }
        self.owner_slots
            .extend(binding.map(|binding| (binding, slot)));
        Some(slot)
    }

    /// A fresh slot the compiler names `prefix` then the slot's number, typed
    /// by the store that binds it.
    pub fn synthesized_slot(
        &mut self,
        ctx: &mut Context,
        prefix: &str,
    ) -> Result<VarId, EmitError> {
        let name = format!("{prefix}{}", self.vars.len());
        self.new_slot(ctx, &name)
    }

    /// A fresh synthetic slot, `$sc<N>`, holding a temporary or a conditional
    /// expression's result: declared typed `ty`, as upstream's `lit.var.decl`
    /// is.
    pub fn synthetic_slot(
        &mut self,
        ctx: &mut Context,
        ty: TypeHandle,
    ) -> Result<VarId, EmitError> {
        let slot = self.synthesized_slot(ctx, "$sc")?;
        self.type_slot(ctx, slot, ty);
        Ok(slot)
    }

    /// A fresh slot of the compiler's named `name`, after the `try` or the value
    /// it is for, typed `ty`.
    pub fn typed_slot(
        &mut self,
        ctx: &mut Context,
        name: &str,
        ty: TypeHandle,
    ) -> Result<VarId, EmitError> {
        let slot = self.new_slot(ctx, name)?;
        self.type_slot(ctx, slot, ty);
        Ok(slot)
    }

    /// Record slot `var` as a `ref` binding holding a run-time handle: marked
    /// as one ([`Self::mark_ref_binding`]), and every read or write of it
    /// going through the handle.
    pub fn bind_reference(&mut self, ctx: &Context, var: VarId) -> Result<(), EmitError> {
        self.mark_ref_binding(ctx, var)?;
        self.runtime_aliases.insert(var);
        Ok(())
    }

    /// Mark slot `var` a `ref` binding, its declaration marked as one, whose
    /// handle no read goes through: a borrowed iteration source, or a
    /// `__next__` result slot holding a reference.
    pub fn mark_ref_binding(&mut self, ctx: &Context, var: VarId) -> Result<(), EmitError> {
        if let Some(name) = self.vars.get(var as usize) {
            self.describe_slot(ctx, var, (name.clone(), true))?;
        }
        self.ref_bindings.insert(var);
        Ok(())
    }

    /// Name slot `var`, a handler's, after the `name` its `except` binds the
    /// error to, as upstream's `parseTryStmt` renames the slot's declaration:
    /// tagged by its number when a slot already is, as a declaration of `name`
    /// is ([`Self::declare_local`]).
    pub fn rename_slot(&mut self, ctx: &Context, var: VarId, name: &str) -> Result<(), EmitError> {
        let name = if self.vars.iter().any(|known| known == name) {
            format!("{name}{SHADOW_SLOT_TAG}{var}")
        } else {
            name.to_string()
        };
        self.describe_slot(ctx, var, (name.clone(), false))?;
        if let Some(known) = self.vars.get_mut(var as usize) {
            *known = name;
        }
        Ok(())
    }

    /// Make slot 0, the body's leading argument, `name` of type `ty`, as its
    /// storage is once the body is lifted into its method.
    pub fn receive(&mut self, ctx: &Context, name: String, ty: AstType) {
        if let Some(argument) = self.slots.first() {
            argument.set_type(ctx, slot_type(ctx, ty.0));
        }
        self.slot_tys.0.insert(0, ty.0);
        if let Some(var) = self.params_attr.0.first_mut() {
            var.name.clone_from(&name);
        }
        if let Some(var) = self.vars.first_mut() {
            *var = name;
        }
    }

    /// Run `emit`, whose ops stand at no construct's location right after the
    /// declarations of the body's slots, before every op of a statement.
    pub fn at_head<T>(
        &mut self,
        ctx: &mut Context,
        emit: impl FnOnce(&mut Self, &mut Context) -> T,
    ) -> T {
        let head = BasicBlock::new(ctx, None, Vec::new());
        let (loc, statement) = (self.loc.take(), self.statement.take());
        let value = self.in_block(ctx, head, emit);
        (self.loc, self.statement) = (loc, statement);
        let ops: Vec<Ptr<Operation>> = head.deref(ctx).iter(ctx).collect();
        let mut last = self.last_decl;
        for op in ops {
            op.unlink(ctx);
            match last {
                Some(last) => op.insert_after(ctx, last),
                None => op.insert_at_front(self.entry, ctx),
            }
            last = Some(op);
        }
        BasicBlock::erase(head, ctx);
        value
    }

    /// The block ops are appended to.
    pub fn block(&self) -> Ptr<BasicBlock> {
        self.block
    }

    /// The location of the construct being built.
    pub fn location(&self) -> Option<SourceSpan> {
        self.loc.clone()
    }

    /// Set the location of the construct being emitted.
    pub fn set_location(&mut self, location: Option<SourceSpan>) {
        self.loc = location;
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
    /// after the body's values ([`OpenBody::pending_exits`]).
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
    /// and the exits' ([`OpenBody::pending_reads`]) and has no span, at the
    /// construct's location.
    pub fn define_pending(&mut self, ctx: &Context, op: Ptr<Operation>) {
        let location = arguments_location(ctx, self.locate, &[None]);
        op.deref_mut(ctx).set_loc(location);
        let own = self.loc.clone().map(OpLoc::from);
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
        let own = self.loc.clone().map(OpLoc::from);
        locate_op(ctx, self.locate, op, own.as_ref());
        op.insert_at_back(self.block, ctx);
    }

    /// Name `value` after the next register.
    pub fn number(&mut self, ctx: &Context, value: Value) {
        let reg = self.next_register();
        value.set_name(ctx, Some(register_name(reg)));
        self.value_regs.insert(value, reg);
    }

    /// The next register, of a value with no span.
    pub fn next_register(&mut self) -> u32 {
        let reg = self.next_reg;
        self.next_reg += 1;
        reg
    }

    /// Append `steps` at the construct's location.
    pub fn place_steps(&self, ctx: &Context, steps: Vec<Ptr<Operation>>) {
        let own = self.loc.clone().map(OpLoc::from);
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

    /// Emit `emit` into a new block at the end of region `index` of `op`
    /// ([`region_block`]).
    pub fn in_region<T>(
        &mut self,
        ctx: &mut Context,
        region: (Ptr<Operation>, usize),
        emit: impl FnOnce(&mut Self, &mut Context) -> T,
    ) -> T {
        let block = region_block(ctx, region);
        self.in_block(ctx, block, emit)
    }

    /// Emit `emit` at the end of `block` ([`Self::enter_block`]), then return to
    /// the block being built.
    pub fn in_block<T>(
        &mut self,
        ctx: &mut Context,
        block: Ptr<BasicBlock>,
        emit: impl FnOnce(&mut Self, &mut Context) -> T,
    ) -> T {
        let left = self.enter_block(block);
        let value = emit(self, ctx);
        self.leave_block(left);
        value
    }

    /// Build at the end of `block` from here on, until [`Self::leave_block`].
    /// The argument anchors pending outside it stay pending past it.
    pub fn enter_block(&mut self, block: Ptr<BasicBlock>) -> LeftBlock {
        LeftBlock {
            block: std::mem::replace(&mut self.block, block),
            anchors: std::mem::take(&mut self.pending_anchors),
        }
    }

    /// Build in a new block of region `index` of `op` ([`region_block`]) from
    /// here on, as [`Self::enter_block`] does.
    pub fn enter_region(
        &mut self,
        ctx: &mut Context,
        region: (Ptr<Operation>, usize),
    ) -> LeftBlock {
        let block = region_block(ctx, region);
        self.enter_block(block)
    }

    /// Return to the block `left` was entered from.
    pub fn leave_block(&mut self, left: LeftBlock) {
        self.pending_anchors = left.anchors;
        self.block = left.block;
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
        let own = self.loc.clone().map(OpLoc::from);
        locate_op(ctx, self.locate, op, own.as_ref());
    }

    /// Declare slot `var` as a variable `name`, a `ref` binding as
    /// `ref_binding`. A parameter's slot has no declaration.
    fn describe_slot(
        &self,
        ctx: &Context,
        var: VarId,
        (name, ref_binding): (String, bool),
    ) -> Result<(), EmitError> {
        if let DefiningEntity::Op(decl) = self.slot(var)?.defining_entity() {
            let payload = PayloadVar { name, ref_binding };
            decl.deref_mut(ctx)
                .attributes
                .set(ATTR_KEY_MOJITO_VAR.clone(), VarAttr(payload));
        }
        Ok(())
    }

    /// The location an op whose first result spans `first` takes as its
    /// own: that span, else the construct's.
    fn own_location(&self, first: Option<&RegSpan>) -> Option<OpLoc> {
        first
            .map(|(span, _)| span.clone())
            .or_else(|| self.loc.clone())
            .map(OpLoc::from)
    }

    /// The next slot, named `name` and labeled by its number: its `lit.var.decl`
    /// placed after the last one, typed `None` until the walk types it
    /// ([`Self::type_slot`]).
    fn new_slot(&mut self, ctx: &mut Context, name: &str) -> Result<VarId, EmitError> {
        let slot = self.vars.len() as VarId;
        let ty = slot_type(ctx, AstType::none(ctx).0);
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
            Identifier::try_from(format!("s{slot}")).map_err(|error| self.failed(&error))?;
        value.set_name(ctx, Some(label));
        self.vars.push(name.to_string());
        self.slots.push(value);
        Ok(slot)
    }

    /// Number the values the walk left pending once the body is built,
    /// after the body's: the exits', the copy reads', then the setter
    /// calls'.
    fn number_pending(&mut self, ctx: &Context) {
        let pending = std::mem::take(&mut self.pending_exits)
            .into_iter()
            .chain(std::mem::take(&mut self.pending_reads))
            .chain(std::mem::take(&mut self.pending_stores));
        for value in pending {
            self.number(ctx, value);
        }
    }
}

/// The block a region was entered from, and the anchors pending in it
/// ([`Emitter::enter_block`]).
pub struct LeftBlock {
    block: Ptr<BasicBlock>,
    anchors: Vec<VarId>,
}

/// Each slot's type, by its `VarId`: read anywhere, and set by
/// [`Emitter::type_slot`] alone, which types the declaration with it.
pub struct SlotTypes(HashMap<VarId, TypeHandle>);

impl Deref for SlotTypes {
    type Target = HashMap<VarId, TypeHandle>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// The frame of one body: its symbol, the names of the slots it is entered
/// with, its statements, its entry slots' types, its binders and closures, the
/// error it raises, its `ref` parameters, its named result, its captures,
/// whether it returns a reference, and what its body is built from.
pub struct Frame {
    pub name: String,
    /// The parameters' names, in declaration order, the named result's, then
    /// that of each capture a capture list names. The call ABI: a caller binds
    /// its arguments to the slots of the parameters.
    pub names: Vec<String>,
    pub statements: Vec<CheckedStmtId>,
    pub params: Vec<AstType>,
    pub scope: ClosureScope,
    pub error: Option<AstType>,
    pub reference_params: HashSet<VarId>,
    pub read_params: HashSet<VarId>,
    pub handle_binders: HashMap<VarId, OriginMutSlot>,
    pub named_result: Option<NamedResult>,
    /// A closure's captures, each with its slot when the frame is entered with
    /// it.
    pub captures: Vec<BodyCapture>,
    pub returns_reference: bool,
    pub source: BodySource,
}

impl Frame {
    /// The functions the body's compile-time expressions lift, its own
    /// generator, then those of the closures it declares.
    pub fn emit(self, ctx: &mut Context, input: &EmitInput<'_>) -> Vec<Emitted> {
        self.start(ctx, input).run(ctx, input)
    }

    /// Begin the body ([`Self::emit`]), none of whose steps is taken.
    pub fn start(self, ctx: &mut Context, input: &EmitInput<'_>) -> OpenUnit {
        let name = self.name.clone();
        match self.open(ctx, input) {
            Ok(body) => OpenUnit {
                functions: Vec::new(),
                body: Some(Box::new(body)),
            },
            Err(error) => OpenUnit::whole(vec![(name, Err(error))]),
        }
    }

    /// The body's generator, with its entry block's slots declared, and its
    /// steps. What is synthesized has none, and is built here.
    fn open(self, ctx: &mut Context, input: &EmitInput<'_>) -> Result<OpenBody, EmitError> {
        let Self {
            name,
            names,
            statements,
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
        let held = captures.iter().filter(|capture| capture.slot.is_some());
        let n_params = names.len() - held.count();
        let mut vars = names;
        let mut slot_tys: HashMap<VarId, TypeHandle> = params
            .iter()
            .enumerate()
            .map(|(slot, ty)| (slot as VarId, ty.0))
            .collect();
        let returned_ty = named_result.as_ref().map(|result| result.ty.0);
        if let (Some(result), Some(ty)) = (&named_result, returned_ty) {
            slot_tys.insert(result.slot, ty);
        }
        let error_slot = match error {
            Some(ty) => {
                let slot = vars.len() as VarId;
                vars.push("$error".to_string());
                slot_tys.insert(slot, ty.0);
                Some(slot)
            }
            None => None,
        };
        let thunk_result = match &source {
            BodySource::Expression(_, ty) => Some(ty.0),
            BodySource::Statements | BodySource::Synthesized(_) | BodySource::StorageCall(_) => {
                None
            }
        };
        let thunks = match &source {
            BodySource::Expression(..) => ComptimeThunks::of_expression(&name),
            BodySource::Statements | BodySource::Synthesized(_) | BodySource::StorageCall(_) => {
                ComptimeThunks::new(&name, &scope.binders)
            }
        };
        let declaring = input.types.module();
        let (signature, extra) = match declaring.lookup_function(&name).map_err(failed)? {
            Some(op) => {
                let signature = Signature::of(ctx, op).map_err(failed)?;
                (signature, FnDeclAttr::of(ctx, op))
            }
            None => (undeclared_signature(ctx, &name).map_err(failed)?, None),
        };
        // A slot the walk types holds `None` until it does.
        let slots: Vec<(PayloadVar, TypeHandle)> = vars
            .iter()
            .enumerate()
            .map(|(slot, var)| {
                let payload = PayloadVar {
                    name: var.clone(),
                    ref_binding: false,
                };
                let ty = slot_tys.get(&(slot as VarId)).copied();
                (payload, ty.unwrap_or_else(|| AstType::none(ctx).0))
            })
            .collect();
        let entry_types = slots
            .iter()
            .take(params.len())
            .map(|(_, ty)| slot_type(ctx, *ty))
            .collect();
        // A result passed in memory leaves `None` returned, as an undeclared
        // body, the module initializer's, returns it.
        let result = CalleeResults::of(ctx, signature.func_type_generator)
            .map_or_else(|| NoneType::get(ctx).into(), |results| results.returned);
        let (_, signed_results) = signature_func(ctx, signature.func_type_generator)
            .and_then(|func| function_parts(ctx, func.values))
            .map_err(failed)?;
        let function_type = FunctionType::get(ctx, entry_types, signed_results).into();
        let symbol = Legaliser::default().legalise(&name);
        let generator = GeneratorOp::new(ctx, symbol, &signature, function_type);
        let op = generator.get_operation();
        let block = generator.body(ctx);
        block.deref_mut(ctx).set_loc(Location::Unknown);
        let (values, params_attr) = match declare_slots(ctx, block, &slots, params.len()) {
            Ok(declared) => declared,
            Err(error) => {
                Operation::erase(op, ctx);
                return Err(failed(error));
            }
        };
        let last_decl = values.iter().skip(params.len()).last().and_then(|value| {
            match value.defining_entity() {
                DefiningEntity::Op(op) => Some(op),
                DefiningEntity::Block(_) => None,
            }
        });
        let mut open = OpenBody {
            op,
            params_attr,
            extra,
            steps: VecDeque::new(),
            error: None,
            returned: match &source {
                BodySource::Expression(value, _) => Some(*value),
                BodySource::Statements
                | BodySource::Synthesized(_)
                | BodySource::StorageCall(_) => None,
            },
            name: name.clone(),
            n_params,
            binders: scope.binders.clone(),
            scope,
            closures: Vec::new(),
            vars,
            slots: values,
            last_decl,
            entry: block,
            slot_tys: SlotTypes(slot_tys),
            runtime_aliases: reference_params,
            read_params,
            handle_binders,
            aliases: HashMap::new(),
            aggregate_loans: HashMap::new(),
            conversion_view_loans: HashMap::new(),
            ref_bindings: HashSet::new(),
            returns_reference,
            returns_value: !yields_nothing(ctx, result),
            thunks,
            lifted: Vec::new(),
            thunk_result,
            owner_slots: HashMap::new(),
            captures,
            closure: None,
            loop_cleanups: Vec::new(),
            value_tys: HashMap::new(),
            value_places: HashMap::new(),
            value_spans: HashMap::new(),
            value_regs: HashMap::new(),
            indexes: HashMap::new(),
            walrus_destinations: HashMap::new(),
            walrus_yield: None,
            error_slot,
            next_try: 0,
            raise_context: None,
            loops: Vec::new(),
            next_loop: 0,
            open: Vec::new(),
            reach: Reach::BODY,
            statement: None,
            receiver_result: named_result
                .as_ref()
                .filter(|result| result.receiver)
                .map(|result| result.slot),
            returned_result: named_result
                .as_ref()
                .filter(|result| !result.in_memory)
                .and_then(|result| Some((result.slot, returned_ty?))),
            pending_exits: Vec::new(),
            pending_reads: Vec::new(),
            pending_stores: Vec::new(),
            anchors_allowed: false,
            pending_anchors: Vec::new(),
            awaited_setup: None,
            appended_after: None,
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
        let mut emitter = open.emitter(input);
        let begun = (0..emitter.captures.len())
            .filter(|index| emitter.captures[*index].slot.is_some())
            .collect::<Vec<_>>()
            .into_iter()
            .try_for_each(|index| emitter.bind_capture(ctx, index))
            .and_then(|()| match &source {
                BodySource::Synthesized(body) => {
                    emitter.synthesized_member(ctx, body, named_result.as_ref())
                }
                BodySource::StorageCall(call) => emitter.storage_call(ctx, call),
                BodySource::Statements | BodySource::Expression(..) => {
                    emitter.steps = body_steps(emitter.tables, &statements).into();
                    Ok(())
                }
            });
        open.error = begun.err();
        Ok(open)
    }
}

/// The functions of a lowering unit ([`emit_unit`]), its body's steps taken
/// one at a time.
///
/// It borrows nothing of the program, as [`OpenBody`] does not:
/// any number may be open at once, and each step is taken over the checked
/// nodes there are then.
pub struct OpenUnit {
    /// The functions before the body's, each built whole.
    functions: Vec<Emitted>,
    /// `None` for a unit with no body, and for one refused before its first
    /// step.
    body: Option<Box<OpenBody>>,
}

impl OpenUnit {
    /// A unit whose functions are `functions`, with no step to take.
    pub const fn whole(functions: Vec<Emitted>) -> Self {
        Self {
            functions,
            body: None,
        }
    }

    /// The unit with `functions` before its own.
    #[must_use]
    pub fn after(self, mut functions: Vec<Emitted>) -> Self {
        functions.extend(self.functions);
        Self {
            functions,
            body: self.body,
        }
    }

    /// Take the next step; whether there was one. A step that is refused is the
    /// last.
    pub fn advance(&mut self, ctx: &mut Context, input: &EmitInput<'_>) -> bool {
        (self.body.as_mut()).is_some_and(|body| body.advance(ctx, input))
    }

    /// Take `step` before those left: one of a statement the body's declaration
    /// did not hold when the unit was begun. None is taken past a refused one.
    pub fn take(&mut self, ctx: &mut Context, input: &EmitInput<'_>, step: BodyStep) {
        if let Some(body) = &mut self.body {
            body.take(ctx, input, step);
        }
    }

    /// Make a closure's body, each of whose steps is taken, the method of its
    /// `storage` ([`Emitter::lift_into_method`]).
    pub fn lift_into_method(
        &mut self,
        ctx: &mut Context,
        input: &EmitInput<'_>,
        storage: &StorageReceiver<'_>,
    ) {
        if let Some(body) = (self.body.as_mut()).filter(|body| body.error.is_none()) {
            body.error = body.emitter(input).lift_into_method(ctx, storage).err();
        }
    }

    /// The functions of the nested `def` at statement `declaration`, which the
    /// innermost body open has closed. None for a dead one, or one past a step
    /// that was refused.
    pub fn closure_functions(&mut self, declaration: CheckedStmtId) -> Option<&mut [Emitted]> {
        let mut body = self.body.as_mut()?;
        while body
            .open
            .last_mut()
            .is_some_and(|open| open.closure().is_some())
        {
            body = body.open.last_mut()?.closure()?.body.as_mut()?;
        }
        (body.closures.iter_mut().rev())
            .find(|closure| closure.declaration == declaration)
            .map(|closure| &mut closure.functions[..])
    }

    /// Erase every function built so far.
    pub fn erase(self, ctx: &mut Context) {
        let mut functions = self.functions;
        if let Some(body) = self.body {
            functions.extend(body.lifted);
            for open in body.open {
                open.erase(ctx);
            }
            functions.extend(
                body.closures
                    .into_iter()
                    .flat_map(|closure| closure.functions),
            );
            Operation::erase(body.op, ctx);
        }
        for op in functions.into_iter().filter_map(|(_, built)| built.ok()) {
            Operation::erase(op, ctx);
        }
    }

    /// The unit's functions, once no step is left.
    pub fn finish(self, ctx: &mut Context, input: &EmitInput<'_>) -> Vec<Emitted> {
        let mut functions = self.functions;
        if let Some(body) = self.body {
            body.finish(ctx, input, &mut functions);
        }
        functions
    }

    /// Take every step left, then [`Self::finish`].
    pub fn run(mut self, ctx: &mut Context, input: &EmitInput<'_>) -> Vec<Emitted> {
        while self.advance(ctx, input) {}
        self.finish(ctx, input)
    }
}

/// What a frame's body is built from.
pub enum BodySource {
    /// The walk of its checked statements.
    Statements,
    /// The walk of its checked statements, then the return of one expression at
    /// this type: a function lifted for a compile-time expression or a default.
    Expression(CheckedNodeId, AstType),
    /// The fields a member the compiler synthesizes initializes, with no
    /// checked statement.
    Synthesized(SynthesizedBody),
    /// The forward of a closure storage's `__call__` witness to the
    /// storage's method, with no checked statement.
    StorageCall(StorageCall),
}

/// A frame's named result: a declared `out` parameter or an initializer's
/// `out self`, the slot after the caller's parameters, typed as the
/// result.
pub struct NamedResult {
    pub slot: VarId,
    pub ty: AstType,
    /// Whether the result is passed in memory, its slot the trailing
    /// entry argument, which the body initializes; otherwise every exit
    /// returns its value.
    pub in_memory: bool,
    /// Whether it is an initializer's `out self`, which a `return value`
    /// stores into.
    pub receiver: bool,
}

/// The name of a closure body's leading argument until its storage is declared,
/// which no capture has.
const AWAITED_STORAGE: &str = "$storage";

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
/// its captures.
struct Callable<'a, P> {
    symbol: &'a str,
    signature: &'a CheckedSignature,
    params: &'a [P],
    receiver: Option<Receiver>,
    owner: Option<MemberOwner<'a>>,
    statements: &'a [CheckedStmtId],
    captures: bool,
    closure: Option<(ClosureScope, Option<NamedCaptures<'a>>)>,
}

impl<P: DeclaredParam> Callable<'_, P> {
    /// The body's generator: the receiver `self` first, unless it is an
    /// initializer's `out self`, then the caller's parameters, a collector's
    /// slot typed as its body binds it (`body_parameter_ty`), then the named
    /// result; the owner's binders before the callable's. A handle binder is a
    /// regular parameter's, counted over regular parameters only. A capturing
    /// closure's storage is to be its leading `read` parameter, and the
    /// captures its list names follow the named result. A closure's binders and closures are its declaration's
    /// scope's; any other body's are its owner's, then its own, and those of
    /// the closures it declares.
    ///
    /// None of the body's steps is taken.
    fn start(self, ctx: &mut Context, input: &EmitInput<'_>) -> OpenUnit {
        let symbol = self.symbol.to_string();
        match self.frame(ctx, input) {
            Ok(frame) => frame.start(ctx, input),
            Err(error) => OpenUnit::whole(vec![(symbol, Err(error))]),
        }
    }

    /// The body's frame ([`Self::start`]).
    fn frame(self, ctx: &Context, input: &EmitInput<'_>) -> Result<Frame, EmitError> {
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
        let (scope, closure) =
            closure.map_or((None, None), |(scope, captures)| (Some(scope), captures));
        let refuse = |construct: &str| Err(refused(symbol, construct));
        let failed = |message: String| EmitError::Failed {
            body: symbol.to_string(),
            message,
        };
        let Some(effect) = signature.effect.as_ref() else {
            return refuse("frame.unchecked");
        };
        if captures {
            return refuse("frame.captures");
        }
        let owner_binders = owner.map(|owner| owner.binders(ctx, input.checked));
        let convention = receiver.and_then(|Receiver(convention)| convention);
        let out_self = convention == Some(ArgConvention::Out);
        let receiver_ty = match (receiver, owner) {
            (None, _) => None,
            (Some(_), Some(owner)) => signature.receiver.or_else(|| {
                let binders = owner_binders.as_ref()?;
                Some(owner.self_type(ctx, binders))
            }),
            (Some(_), None) => return Err(failed("has a receiver but no owner".to_string())),
        };
        let mut names = Vec::new();
        let mut entry = Vec::new();
        let mut reference_params = HashSet::new();
        let mut read_params = HashSet::new();
        let mut handle_binders = HashMap::new();
        let argument_mutability = (effect.ref_arguments.iter())
            .map(|reference| reference.as_ref()?.origin.mutability(ctx))
            .collect::<Vec<_>>();
        let mut convention_of =
            |slot: VarId, convention: Option<ArgConvention>, index: Option<usize>| {
                if ArgConvention::is_reference(convention) {
                    reference_params.insert(slot);
                } else if lends_parameter_immutably(convention) {
                    read_params.insert(slot);
                }
                let declared = index.filter(|_| convention == Some(ArgConvention::Ref));
                if let Some(mutability) =
                    declared.and_then(|index| argument_mutability.get(index).cloned().flatten())
                {
                    handle_binders.insert(slot, mutability);
                }
            };
        if let Some(self_ty) = receiver_ty.filter(|_| !out_self) {
            convention_of(0, convention, Some(0));
            names.push("self".to_string());
            entry.push(self_ty);
        }
        if closure.is_some() {
            convention_of(0, None, None);
            names.push(AWAITED_STORAGE.to_string());
            entry.push(AstType::none(ctx));
        }
        // A closure's storage is no argument its contract counts.
        let leading = usize::from(receiver.is_some());
        let mut position = 0;
        let own = signature.param_list(ctx);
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
                ctx,
                param,
                *ty,
                (&own.params(ctx), input.types),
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
                    None => match signature.result {
                        Some(ty) => ty,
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
                    entry.push(ty);
                }
                Some(NamedResult {
                    slot,
                    ty,
                    in_memory,
                    receiver: out_self,
                })
            }
        };
        let scope = if let Some(scope) = scope {
            scope
        } else {
            let enclosing = owner_binders.map_or_else(
                || EnclosingBinders::new(ctx),
                |list| EnclosingBinders::of(ctx, &list),
            );
            let binders = enclosing.with(ctx, &signature.param_list(ctx));
            ClosureScope::new(binders, &HashMap::new())
        };
        let mut captures = closure.map_or_default(|(storage, captures)| {
            BodyCapture::list(ctx, captures, storage, &scope.registry)
        });
        let listed = closure.map_or_default(|(_, captures)| captures);
        for (capture, _) in (captures.iter_mut().zip(listed)).filter(|(_, it)| it.listed) {
            capture.slot = Some(names.len() as VarId);
            names.push(capture.name.clone());
        }
        Ok(Frame {
            name: symbol.to_string(),
            names,
            statements: statements.to_vec(),
            params: entry,
            scope,
            error: effect
                .raises
                .then(|| effect.error.unwrap_or_else(|| AstType::error(ctx))),
            reference_params,
            read_params,
            handle_binders,
            named_result,
            captures,
            returns_reference: effect.ref_result.is_some(),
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
) -> Option<OpenUnit> {
    let checked = input.checked;
    Some(match UnitFrame::of(unit, checked)? {
        UnitFrame::Function(def) => {
            let binders = function_binders(ctx, &def.signature);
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
                    ty: def.signature.default_param(position).copied(),
                });
            let functions = emit_defaults(ctx, input, sites);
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
            callable.start(ctx, input).after(functions)
        }
        UnitFrame::Member(owner, member) => member_functions(ctx, input, owner, &member),
        UnitFrame::Wrapper(owner, member) => member_functions(ctx, input, owner, &member),
        UnitFrame::Requirement {
            trait_name, method, ..
        } => {
            let binders = requirement_binders(ctx, trait_name, method);
            // A requirement's defaults are typed at the trait's own `Self`.
            let self_type = TraitDeclaration::self_handle(ctx, trait_name);
            let sites: Vec<_> = method
                .params
                .iter()
                .enumerate()
                .map(|(position, parameter)| DefaultSite {
                    checked,
                    owner: &method.symbol,
                    parameter: &parameter.name,
                    default: parameter.default,
                    binders: &binders,
                    ty: method
                        .signature
                        .default_param(position)
                        .map(|ty| AstType(replace_abstract_self(ctx, ty.0, self_type))),
                })
                .collect();
            OpenUnit::whole(emit_defaults(ctx, input, sites.into_iter()))
        }
        UnitFrame::Fieldwise(structure) => {
            let parameters = structure.fieldwise_parameters();
            let owner = SynthesizedOwner::of(ctx, &structure);
            let frame = fieldwise_frame(ctx, input, &owner, &parameters);
            frame.start(ctx, input)
        }
        UnitFrame::Lifecycle(structure, member) => {
            let owner = SynthesizedOwner::of(ctx, &structure);
            let frame = lifecycle_frame(ctx, input, &owner, &structure.fields(), member);
            frame.start(ctx, input)
        }
        UnitFrame::Constant(root) => {
            let binders = EnclosingBinders::new(ctx);
            let mut thunks = ComptimeThunks::new(MODULE_INITIALIZER, &binders);
            let tables = (checked.tables().as_ref(), true);
            let taken = (checked.tables().statement(root)).map_or(Ok(()), |statement| {
                thunks.take_statement(ctx, tables, statement, &binders)
            });
            OpenUnit::whole(match taken {
                Ok(()) => emit_thunks(ctx, input, &thunks.take_requests(), &HashMap::new()),
                Err(message) => vec![failed(MODULE_INITIALIZER, message)],
            })
        }
    })
}

/// The functions of `member` of `owner`: its defaults', then its body's.
fn member_functions<P: DeclaredParam>(
    ctx: &mut Context,
    input: &EmitInput<'_>,
    owner: MemberOwner<'_>,
    member: &StructMember<'_, P>,
) -> OpenUnit {
    let binders = member_binders(ctx, input.checked, owner, member.signature);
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
            ty: member.signature.default_param(position).copied(),
        });
    let functions = emit_defaults(ctx, input, sites);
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
    callable.start(ctx, input).after(functions)
}
