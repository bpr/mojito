//! `CheckLifetimes` over a module keeping its bodies' slots.
//!
//! It is upstream's `LowerLIT/CheckLifetimes.cpp`, its
//! `UninitializedValueScan` over `hlcf` and `lit` and its
//! `DestructorInsertion`, the only ownership check and drop elaboration the
//! compiler runs. A program's module gets both in one pass, a function at a
//! time ([`check_and_elaborate`]), as upstream's `processFunction` runs
//! them. [`check_module`] and [`elaborate_drops`] are the halves alone.
//!
//! The check reads the `kgen.generator` module the emitter built, and drop
//! elaboration rewrites it before `lower-lit`. The check walks each body
//! forward through its regions ([`region_walk`]), carrying each slot's
//! move/init place tree ([`crate::move_lattice`]) and the interior-origin
//! generations its references carry ([`crate::interior_lattice`]) in one
//! walk, as upstream's `TrackedAndInteriorLiveness` carries both. It reports
//! the first use of a moved place or through a stale interior reference, the
//! first hole a whole destruction or an exit would destroy, and the first
//! reference parameter left moved on a way out, at the span of the value it
//! reads ([`moves`], [`interior`]). The language's rules stay in the scan,
//! never in an op's verifier.
//!
//! The check of loans of places ([`loans`]) walks the same bodies backward for
//! the liveness of their reference slots ([`region_walk::walk_backward`]) and
//! forward for the loan generations reaching each op, and reports the first
//! access a live reference's loans exclude, at the span of the value it reads
//! ([`crate::loan_lattice`]).

use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::location::Location;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::value::Value;

use crate::export::export_declarations;
use crate::fold::FoldAdaptor;
use crate::kgen::ops::{GeneratorOp, Signature as GeneratorSignature};
use crate::kgen::param::ParamAttr;
use crate::loan_lattice::CalleeRefParams;
use crate::location::{location_span, value_location};
use crate::rewriter::{PatternRewriter, named_values};
use crate::transforms::callees::Callees;
use crate::transforms::lower_lit_types::module_functions;
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::ExportContext;
use mojito_checked::declarations::{Declarations, Signature};
use mojito_common::error::OwnershipError;

mod constructor_calls;
mod copy_destroys;
mod destructor_calls;
mod destructors;
mod facts;
mod interior;
mod loans;
mod moves;
pub(crate) mod region_walk;
pub mod register_ends;
pub mod register_loans;
pub mod values;

/// The pass's name, upstream's `CheckLifetimes`'s argument.
pub const PASS_NAME: &str = "check-lifetimes";

/// Upstream's `CheckLifetimes` as a pass over a `builtin.module`:
/// [`check_and_elaborate`] over the declarations the module holds.
///
/// A package the module links is one its context has loaded.
pub struct CheckLifetimesPass;

impl Pass for CheckLifetimesPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a `builtin.module`"
            );
        };
        let declarations = export_declarations(ctx, &ExportContext::default(), module, &|_| None)?;
        if let Err(violation) = check_and_elaborate(ctx, module, &declarations)? {
            return input_err!(violation_location(ctx, op, &violation), "{violation}");
        }
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::Changed;
        Ok(result)
    }
}

/// The function whose body is a module's statements, which the
/// module-scope refill check reads.
pub const MODULE_INITIALIZER: &str = "__toplevel__";

/// The check of initialization, moves, interior origins, and loans of
/// places over the bodies of one program, whose declarations it reads.
pub struct LifetimeCheck {
    types: TrivialTypes,
    callees: Callees,
}

impl LifetimeCheck {
    /// The check of the bodies of `module`, which `declarations` declares.
    ///
    /// # Errors
    ///
    /// As [`TrivialTypes::of_module`].
    pub fn new(ctx: &Context, module: ModuleOp, declarations: &Declarations) -> Result<Self> {
        Ok(Self {
            types: TrivialTypes::of_module(ctx, module, declarations.clone())?,
            callees: Callees::default(),
        })
    }

    /// Check the generator `function`: its moves and interior origins, in
    /// one walk, then the holes its moves leave where its values die, and for
    /// the module initializer its module-scope refills. Its calls' places are
    /// classified by `callees`.
    ///
    /// The outer error is a shape the check cannot read; the inner one is
    /// the language's verdict.
    ///
    /// # Errors
    ///
    /// A body whose places, slots, or terminators the check does not read.
    pub fn check_function(
        &self,
        ctx: &Context,
        function: Ptr<Operation>,
        callees: &CalleeRefParams<'_>,
    ) -> Result<std::result::Result<(), OwnershipError>> {
        let constants = |_: &Context, _: Value| -> Option<ParamAttr> { None };
        let adaptor =
            FoldAdaptor::new(&self.types, &self.callees, &constants).with_declared_callees();
        let reader = facts::Reader {
            types: &self.types,
            adaptor: &adaptor,
        };
        let symbol = GeneratorSignature::of(ctx, function)?.symbol;
        let signature = self.types.module().signature(ctx, &symbol)?;
        let body = facts::MoveFacts::of(ctx, function, signature, &reader, facts::Reading::Check)?;
        let receiver = {
            let slots = facts::Slots::of(ctx, function)?;
            destructors::stores::receiver(ctx, &facts::Body::new(ctx, &slots, &reader))?
        };
        let moved = moves::check_lifetimes(ctx, &body, receiver);
        // A hole an exit finds may be one a later use names better.
        let judged = matches!(
            moved,
            Ok(()) | Err(OwnershipError::FieldDestroyedOutOfTheMiddle { .. })
        );
        if judged
            && symbol != MODULE_INITIALIZER
            && body.may_leave_a_hole()
            && let Some(error) = Self::check_holes(ctx, function, &reader, &body, callees)?
        {
            return Ok(Err(error));
        }
        if moved.is_err() || symbol != MODULE_INITIALIZER {
            return Ok(moved);
        }
        let undeclared = Signature::undeclared();
        let body =
            facts::MoveFacts::of(ctx, function, undeclared, &reader, facts::Reading::Refills)?;
        Ok(moves::check_module_scope_refills(ctx, &body))
    }

    /// The owned values of the generator `function` and the operands that
    /// end them ([`register_ends::RegisterEnds`]), with the layout of its
    /// slots and owned values ([`values::DropValues`]), upstream's
    /// `ValueSet`, which drop elaboration reads.
    ///
    /// # Errors
    ///
    /// A body whose slots, places, or types the readers do not read.
    pub fn owned_values(
        &self,
        ctx: &Context,
        function: Ptr<Operation>,
    ) -> Result<(register_ends::RegisterEnds, values::DropValues)> {
        let constants = |_: &Context, _: Value| -> Option<ParamAttr> { None };
        let adaptor =
            FoldAdaptor::new(&self.types, &self.callees, &constants).with_declared_callees();
        let reader = facts::Reader {
            types: &self.types,
            adaptor: &adaptor,
        };
        let slots = facts::Slots::of(ctx, function)?;
        let body = facts::Body::new(ctx, &slots, &reader);
        let ends = register_ends::RegisterEnds::of(ctx, function, &body)?;
        let values = values::DropValues::of(ctx, function, &body, &ends, false)?;
        Ok((ends, values))
    }

    /// Drop elaboration's register-loan facts of the generator `function`
    /// ([`register_loans::DropFacts`]), with its owned values and their
    /// layout ([`Self::owned_values`]), its calls' places classified by
    /// `callees`.
    ///
    /// # Errors
    ///
    /// A body whose slots, places, markers, or types the readers do not
    /// read.
    pub fn drop_facts(
        &self,
        ctx: &Context,
        function: Ptr<Operation>,
        callees: &CalleeRefParams<'_>,
    ) -> Result<(
        register_ends::RegisterEnds,
        values::DropValues,
        register_loans::DropFacts,
    )> {
        let constants = |_: &Context, _: Value| -> Option<ParamAttr> { None };
        let adaptor =
            FoldAdaptor::new(&self.types, &self.callees, &constants).with_declared_callees();
        let reader = facts::Reader {
            types: &self.types,
            adaptor: &adaptor,
        };
        let slots = facts::Slots::of(ctx, function)?;
        let body = facts::Body::new(ctx, &slots, &reader);
        let ends = register_ends::RegisterEnds::of(ctx, function, &body)?;
        let values = values::DropValues::of(ctx, function, &body, &ends, false)?;
        let loans = loans::LoanFacts::of(ctx, function, &reader, callees)?;
        let facts = register_loans::DropFacts::of(ctx, function, &body, &ends, &values, &loans)?;
        Ok((ends, values, facts))
    }

    /// Insert the deaths of the generator `function`'s values, upstream's
    /// `DestructorInsertion` ([`destructors`]), none naming its destructor.
    ///
    /// First the old value of each write drop liveness does not follow,
    /// before the write or its in-place initializer
    /// ([`destructors::stores`]); then, over the body those deaths are in, a
    /// `mojito.destroy` of a slot or an owned part of one, or a
    /// `mojito.drop_reg` of an owned value, where each dies, a `deinit`
    /// parameter's whole death its end, and an initializer's `out self` not
    /// yet built destroyed field by field. Its calls' places are classified
    /// by `callees`. The module initializer's values live to the program's
    /// end, so it gets the deaths at its writes alone.
    ///
    /// # Errors
    ///
    /// A body whose slots, places, markers, or types the readers do not
    /// read, or a death whose ops do not build.
    pub fn insert_destructors(
        &self,
        ctx: &mut Context,
        function: Ptr<Operation>,
        callees: &CalleeRefParams<'_>,
    ) -> Result<()> {
        let constants = |_: &Context, _: Value| -> Option<ParamAttr> { None };
        let adaptor =
            FoldAdaptor::new(&self.types, &self.callees, &constants).with_declared_callees();
        let reader = facts::Reader {
            types: &self.types,
            adaptor: &adaptor,
        };
        let (stores, exits, initializer) = {
            let ctx: &Context = ctx;
            let slots = facts::Slots::of(ctx, function)?;
            let body = facts::Body::new(ctx, &slots, &reader);
            let initializer = slots.symbol == MODULE_INITIALIZER;
            let values = if initializer {
                None
            } else {
                let ends = register_ends::RegisterEnds::of(ctx, function, &body)?;
                Some(values::DropValues::of(ctx, function, &body, &ends, false)?)
            };
            let loans = loans::LoanFacts::of(ctx, function, &reader, callees)?;
            let signature = self.types.module().signature(ctx, &slots.symbol)?;
            let moves =
                facts::MoveFacts::of(ctx, function, signature, &reader, facts::Reading::Replay)?;
            let stores =
                destructors::stores::plan(ctx, function, &body, values.as_ref(), &loans, &moves)?;
            let receiver = destructors::stores::receiver(ctx, &body)?;
            let trap = |block| destructors::ends_in_never_call(ctx, &body, block);
            let exits = moves::reached(ctx, &moves, receiver, &trap).unwrap_or_default();
            (stores, exits, initializer)
        };
        destructors::stores::apply(ctx, stores)?;
        if initializer {
            return Ok(());
        }
        let edits = {
            let ctx: &Context = ctx;
            let slots = facts::Slots::of(ctx, function)?;
            let body = facts::Body::new(ctx, &slots, &reader);
            let ends = register_ends::RegisterEnds::of(ctx, function, &body)?;
            let values = values::DropValues::of(ctx, function, &body, &ends, false)?;
            let loans = loans::LoanFacts::of(ctx, function, &reader, callees)?;
            let facts =
                register_loans::DropFacts::of(ctx, function, &body, &ends, &values, &loans)?;
            destructors::plan(ctx, function, &body, &values, &facts, exits)?
        };
        destructors::splice::apply(ctx, function, edits)
    }

    /// Elide the copies of the generator `function` whose sources die
    /// right at them, upstream's `optimizeCopyDestroys`
    /// (`CheckLifetimes.cpp:4270`), over the body
    /// [`Self::insert_destructors`] left ([`copy_destroys`]). A copy
    /// becomes its source's move, its forwarding to an owned parameter, or
    /// its loan to a read one, and a copy only its death reads goes with
    /// it. Its calls' places are classified by `callees`. The module
    /// initializer's values live to the program's end, so it has none.
    ///
    /// Upstream decides it at each op inside `emitDestructors`, before that
    /// op's deaths go in; this runs after the whole insertion.
    ///
    /// # Errors
    ///
    /// A body whose slots, places, or types the readers do not read, or an
    /// op the rewrite erases while one it keeps reads it.
    pub fn optimize_copy_destroys(
        &self,
        ctx: &mut Context,
        function: Ptr<Operation>,
        callees: &CalleeRefParams<'_>,
    ) -> Result<()> {
        let constants = |_: &Context, _: Value| -> Option<ParamAttr> { None };
        let adaptor =
            FoldAdaptor::new(&self.types, &self.callees, &constants).with_declared_callees();
        let reader = facts::Reader {
            types: &self.types,
            adaptor: &adaptor,
        };
        let plan = {
            let ctx: &Context = ctx;
            let slots = facts::Slots::of(ctx, function)?;
            if slots.symbol == MODULE_INITIALIZER {
                return Ok(());
            }
            let body = facts::Body::new(ctx, &slots, &reader);
            let ends = register_ends::RegisterEnds::of(ctx, function, &body)?;
            let loans = loans::LoanFacts::of(ctx, function, &reader, callees)?;
            copy_destroys::plan(ctx, function, &body, &ends, &loans)?
        };
        copy_destroys::apply(ctx, function, plan)
    }

    /// Emit the destructor calls of the generator `function`, upstream's
    /// `DestructorInserter::emitDestructorCall` (`CheckLifetimes.cpp:4102`),
    /// over the body [`Self::optimize_copy_destroys`] left
    /// ([`destructor_calls`]): each pack death refined per element, each
    /// dying memory-only value stored to a slot of its own, and every
    /// death naming its destructor and lowered to that destructor's call.
    /// The module initializer gets the naming and the calls alone.
    ///
    /// Each value made is named after a register from `next`, the count of the
    /// body's registers before copy elision erased any; `None` reads the
    /// body's own count, zero for a body naming no register yet, since a body
    /// keeping its slots names each value after its register. On return `next`
    /// is past the last register made.
    ///
    /// Upstream emits each death's call inside `emitDestructors`, at the
    /// death; this runs after the whole insertion and copy elision.
    ///
    /// # Errors
    ///
    /// A body whose slots, places, or types the readers do not read, or a
    /// destructor no declaration declares.
    pub fn emit_destructor_calls(
        &self,
        ctx: &mut Context,
        function: Ptr<Operation>,
        next: &mut Option<u32>,
    ) -> Result<()> {
        let constants = |_: &Context, _: Value| -> Option<ParamAttr> { None };
        let adaptor =
            FoldAdaptor::new(&self.types, &self.callees, &constants).with_declared_callees();
        let first = next
            .or_else(|| crate::rewriter::named_register_bound(ctx, function))
            .unwrap_or(0);
        let mut rewriter = PatternRewriter::numbered_from(adaptor, Some(first));
        destructor_calls::emit(ctx, function, &self.types, &mut rewriter)?;
        *next = rewriter.next_register();
        Ok(())
    }

    /// Name the constructors of the generator `function`'s copies and
    /// moves and lower each naming one to its call, over the body
    /// [`Self::emit_destructor_calls`] left ([`constructor_calls`]): a
    /// slot's copy
    /// passes a reference to the slot and its move forwards it, a value's
    /// copy passes what it was read through or loaded from, and a value's
    /// move passes the value. The module initializer gets the lowering
    /// alone.
    ///
    /// Each value made is named after a register from `next`, which
    /// [`Self::emit_destructor_calls`] left; `None` reads the body's own
    /// count. On return `next` is past the last register made.
    ///
    /// # Errors
    ///
    /// A body whose slots, places, or types the readers do not read, or a
    /// constructor no declaration declares.
    pub fn lower_copies_and_moves(
        &self,
        ctx: &mut Context,
        function: Ptr<Operation>,
        next: &mut Option<u32>,
    ) -> Result<()> {
        let constants = |_: &Context, _: Value| -> Option<ParamAttr> { None };
        let adaptor =
            FoldAdaptor::new(&self.types, &self.callees, &constants).with_declared_callees();
        let first = next
            .or_else(|| crate::rewriter::named_register_bound(ctx, function))
            .unwrap_or(0);
        let mut rewriter = PatternRewriter::numbered_from(adaptor, Some(first));
        constructor_calls::lower(ctx, function, &self.types, &mut rewriter)?;
        *next = rewriter.next_register();
        Ok(())
    }

    /// Check the loans of places of the generator `function`, its calls'
    /// places classified by `callees`.
    ///
    /// The outer error is a shape the check cannot read; the inner one is
    /// the language's verdict.
    ///
    /// # Errors
    ///
    /// A body whose places, slots, markers, or types the check does not
    /// read.
    pub fn check_loans(
        &self,
        ctx: &Context,
        function: Ptr<Operation>,
        callees: &CalleeRefParams<'_>,
    ) -> Result<std::result::Result<(), OwnershipError>> {
        let constants = |_: &Context, _: Value| -> Option<ParamAttr> { None };
        let adaptor =
            FoldAdaptor::new(&self.types, &self.callees, &constants).with_declared_callees();
        let reader = facts::Reader {
            types: &self.types,
            adaptor: &adaptor,
        };
        let facts = loans::LoanFacts::of(ctx, function, &reader, callees)?;
        Ok(loans::check_loans(ctx, &facts))
    }

    /// The first hole a move of a part leaves where the body `moves` reads
    /// needs or destroys the rest of the value ([`destructors::holes`]).
    fn check_holes(
        ctx: &Context,
        function: Ptr<Operation>,
        reader: &facts::Reader<'_>,
        moves: &facts::MoveFacts,
        callees: &CalleeRefParams<'_>,
    ) -> Result<Option<OwnershipError>> {
        let slots = facts::Slots::of(ctx, function)?;
        let body = facts::Body::new(ctx, &slots, reader);
        let ends = register_ends::RegisterEnds::of(ctx, function, &body)?;
        let values = values::DropValues::of(ctx, function, &body, &ends, true)?;
        let loans = loans::LoanFacts::of(ctx, function, reader, callees)?;
        let facts = register_loans::DropFacts::of(ctx, function, &body, &ends, &values, &loans)?;
        let trap = |block| destructors::ends_in_never_call(ctx, &body, block);
        let receiver = destructors::stores::receiver(ctx, &body)?;
        let exits = match moves::reached(ctx, moves, receiver, &trap) {
            Ok(exits) => exits,
            Err(error) => return Ok(Some(error)),
        };
        let holes = destructors::holes(ctx, function, &body, &values, &facts, exits)?;
        Ok(moves::hole_error(moves, holes))
    }

    /// The whole check of the generator `function`:
    /// [`Self::check_function`], then [`Self::check_loans`].
    fn check(
        &self,
        ctx: &Context,
        function: Ptr<Operation>,
        callees: &CalleeRefParams<'_>,
    ) -> Result<std::result::Result<(), OwnershipError>> {
        match self.check_function(ctx, function, callees)? {
            Ok(()) => self.check_loans(ctx, function, callees),
            violation => Ok(violation),
        }
    }

    /// The whole drop elaboration of the generator `function`, checked:
    /// its deaths ([`Self::insert_destructors`]), its dying copies elided
    /// ([`Self::optimize_copy_destroys`]), its destructors called
    /// ([`Self::emit_destructor_calls`]), and its copies and moves lowered
    /// to their constructors' calls ([`Self::lower_copies_and_moves`]). A
    /// value those steps make is named past every register the body named
    /// before copy elision.
    fn elaborate(
        &self,
        ctx: &mut Context,
        function: Ptr<Operation>,
        callees: &CalleeRefParams<'_>,
    ) -> Result<()> {
        self.insert_destructors(ctx, function, callees)?;
        let mut next = crate::rewriter::named_register_bound(ctx, function);
        self.optimize_copy_destroys(ctx, function, callees)?;
        self.emit_destructor_calls(ctx, function, &mut next)?;
        self.lower_copies_and_moves(ctx, function, &mut next)
    }

    /// Each of `generators`' reference-parameter masks, by its declaration,
    /// which [`CalleeRefParams`] reads for a callee it declares no parameter
    /// of.
    fn reference_masks(
        &self,
        ctx: &Context,
        generators: &[(String, Ptr<Operation>)],
    ) -> Result<Vec<(String, Vec<bool>)>> {
        generators
            .iter()
            .map(|(symbol, _)| {
                let signature = self.types.module().signature(ctx, symbol)?;
                Ok((symbol.clone(), signature.ref_mask()))
            })
            .collect()
    }
}

/// Upstream's `CheckLifetimes` over the generators of `module`, declared
/// by `declarations`.
///
/// Each, in the module's order, is checked ([`check_module`]'s check) and
/// then gets its destructors ([`elaborate_drops`]'s), as upstream's
/// `processFunction` runs `UninitializedValueScan` and then
/// `DestructorInsertion` on a function. The first violation ends the pass
/// and is the inner error.
///
/// # Errors
///
/// A shape the check does not read, or a step's refusal.
pub fn check_and_elaborate(
    ctx: &mut Context,
    module: ModuleOp,
    declarations: &Declarations,
) -> Result<std::result::Result<(), OwnershipError>> {
    let check = LifetimeCheck::new(ctx, module, declarations)?;
    let generators = generators(ctx, module)?;
    let masks = check.reference_masks(ctx, &generators)?;
    let callees = CalleeRefParams::of(declarations, &masks);
    for (_, function) in generators {
        if let Err(violation) = check.check(ctx, function, &callees)? {
            return Ok(Err(violation));
        }
        check.elaborate(ctx, function, &callees)?;
    }
    Ok(Ok(()))
}

/// Check the ownership of the program the emitter built as `module`,
/// declared by `declarations`, and rewrite nothing: [`check_module`] for a
/// caller that wants the verdict alone.
///
/// `lower-semantic-cf` ([`crate::transforms::lower_semantic_cf`]) first
/// copies each `finally`, as upstream's `buildCheckLITPipeline` runs
/// `LowerSemanticCF` ahead of the check.
///
/// # Errors
///
/// The first violation, function by function in program order; a body
/// the check cannot read is an [`OwnershipError::InvalidInput`] naming the
/// refusal.
pub fn check_emitted(
    ctx: &mut Context,
    module: ModuleOp,
    declarations: &Declarations,
) -> std::result::Result<(), OwnershipError> {
    {
        let _lower = mojito_common::timing::span("lower-semantic-cf");
        crate::transforms::lower_semantic_cf::lower_semantic_cf(ctx, module);
    }
    check_module(ctx, module, declarations).unwrap_or_else(|error| {
        Err(OwnershipError::InvalidInput(format!(
            "the check of lifetimes refused: {}",
            error.disp(ctx)
        )))
    })
}

/// Check every generator of `module`, in its order, against
/// `declarations`: its moves and interior origins, then its loans of
/// places; the first violation.
///
/// # Errors
///
/// As [`LifetimeCheck::check_function`] and [`LifetimeCheck::check_loans`].
pub fn check_module(
    ctx: &Context,
    module: ModuleOp,
    declarations: &Declarations,
) -> Result<std::result::Result<(), OwnershipError>> {
    let check = LifetimeCheck::new(ctx, module, declarations)?;
    let generators = generators(ctx, module)?;
    let masks = check.reference_masks(ctx, &generators)?;
    let callees = CalleeRefParams::of(declarations, &masks);
    for (_, function) in generators {
        if let Err(violation) = check.check(ctx, function, &callees)? {
            return Ok(Err(violation));
        }
    }
    Ok(Ok(()))
}

/// Drop elaboration alone over every generator of `module`, declared by
/// `declarations` and checked before.
///
/// It is upstream's `DestructorInsertion`, the half of `CheckLifetimes`
/// after its check. A package body gets it when it is finished, since the
/// library's build checked it. Each body gets its deaths ([`LifetimeCheck::insert_destructors`]), its
/// dying copies elided ([`LifetimeCheck::optimize_copy_destroys`]), its
/// destructors called ([`LifetimeCheck::emit_destructor_calls`]), and its
/// copies and moves lowered to their constructors' calls
/// ([`LifetimeCheck::lower_copies_and_moves`]).
///
/// # Errors
///
/// A step's refusal.
pub fn elaborate_drops(
    ctx: &mut Context,
    module: ModuleOp,
    declarations: &Declarations,
) -> Result<()> {
    let check = LifetimeCheck::new(ctx, module, declarations)?;
    let generators = generators(ctx, module)?;
    let masks = check.reference_masks(ctx, &generators)?;
    let callees = CalleeRefParams::of(declarations, &masks);
    for (_, function) in generators {
        check.elaborate(ctx, function, &callees)?;
    }
    Ok(())
}

/// The location in `module` of the value `violation` is reported at,
/// `module`'s own where no value has the violation's span.
fn violation_location(
    ctx: &Context,
    module: Ptr<Operation>,
    violation: &OwnershipError,
) -> Location {
    let reported = |location: &Location| {
        location_span(ctx, location).is_ok_and(|span| {
            span.is_some_and(|(span, _)| {
                span.span == violation.span() && span.source.as_deref() == violation.source()
            })
        })
    };
    named_values(ctx, module)
        .into_iter()
        .map(|(_, value)| value_location(ctx, value))
        .find(reported)
        .unwrap_or_else(|| module.deref(ctx).loc().clone())
}

/// The generators of `module`, in its order, each with its symbol.
fn generators(ctx: &Context, module: ModuleOp) -> Result<Vec<(String, Ptr<Operation>)>> {
    let mut generators = Vec::new();
    for function in module_functions(ctx, module) {
        if Operation::is_op::<GeneratorOp>(function, ctx) {
            generators.push((GeneratorSignature::of(ctx, function)?.symbol, function));
        }
    }
    Ok(generators)
}

#[cfg(test)]
mod tests;
