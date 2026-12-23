//! `CheckLifetimes` over a module keeping its bodies' slots.
//!
//! It is upstream's `LowerLIT/CheckLifetimes.cpp`, its
//! `UninitializedValueScan` over `hlcf` and `lit` ([`check_module`]) and
//! its `DestructorInsertion` ([`elaborate_drops`]), the only ownership
//! check and drop elaboration the compiler runs.
//!
//! The check reads a `kgen.generator` module the parametric import made
//! ([`crate::import::import_parametric_program`]) of the MIR lowering's
//! output, and drop elaboration rewrites it before `lower-lit`.
//! It walks each body forward through its regions ([`region_walk`]),
//! carrying each slot's move/init place tree
//! ([`mojito_ir::move_lattice`]) and the interior-origin generations
//! its references carry ([`mojito_ir::interior_lattice`]) in one
//! walk, as upstream's `TrackedAndInteriorLiveness` carries both. It
//! reports the first use of a moved place or through a stale interior
//! reference, the first hole a whole destruction or an exit would
//! destroy, and the first reference parameter left moved on a way out,
//! with MIR's words at MIR's span ([`moves`], [`interior`]). The
//! language's rules stay in the scan, never in an op's verifier.
//!
//! The check of loans of places ([`loans`]) walks the same bodies backward
//! for the liveness of their reference slots ([`region_walk::walk_backward`])
//! and forward for the loan generations reaching each op, and reports the
//! first access a live reference's loans exclude, with MIR's words at
//! MIR's span ([`mojito_ir::loan_lattice`]).

use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::value::Value;

use crate::export::export_declarations;
use crate::fold::FoldAdaptor;
use crate::kgen::ops::{GeneratorOp, Signature as GeneratorSignature};
use crate::rewriter::PatternRewriter;
use crate::transforms::callees::Callees;
use crate::transforms::lower_lit_types::module_functions;
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::ExportContext;
use mojito_checked::declarations::{Declarations, Signature};
use mojito_common::error::OwnershipError;
use mojito_ir::Const;
use mojito_ir::loan_lattice::CalleeRefParams;
use mojito_mir::mir::MirProgram;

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
/// [`check_module`], then [`elaborate_drops`], over the declarations the
/// module holds.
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
        if let Err(violation) = check_module(ctx, module, &declarations)? {
            return input_err!(op.deref(ctx).loc(), "{violation}");
        }
        elaborate_drops(ctx, module, &declarations)?;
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
    /// The check of the bodies `declarations` declares.
    pub fn new(declarations: &Declarations) -> Self {
        Self {
            types: TrivialTypes::new(declarations.clone()),
            callees: Callees::default(),
        }
    }

    /// Check the generator `function`: its moves and interior origins, in
    /// one walk, and for the module initializer its module-scope refills.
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
    ) -> Result<std::result::Result<(), OwnershipError>> {
        let constants = |_: &Context, _: Value| -> Option<Const> { None };
        let adaptor =
            FoldAdaptor::new(&self.types, &self.callees, &constants).with_declared_callees();
        let reader = facts::Reader {
            types: &self.types,
            adaptor: &adaptor,
        };
        let symbol = GeneratorSignature::of(ctx, function)?.symbol;
        let declarations = self.types.declarations();
        let signature = declarations.signature(&symbol);
        let body = facts::MoveFacts::of(ctx, function, signature, &reader, facts::Reading::Check)?;
        if let Err(error) = moves::check_lifetimes(ctx, &body) {
            return Ok(Err(error));
        }
        if symbol != MODULE_INITIALIZER {
            return Ok(Ok(()));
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
        let constants = |_: &Context, _: Value| -> Option<Const> { None };
        let adaptor =
            FoldAdaptor::new(&self.types, &self.callees, &constants).with_declared_callees();
        let reader = facts::Reader {
            types: &self.types,
            adaptor: &adaptor,
        };
        let slots = facts::Slots::of(ctx, function)?;
        let body = facts::Body::new(ctx, &slots, &reader);
        let ends = register_ends::RegisterEnds::of(ctx, function, &body)?;
        let values = values::DropValues::of(ctx, function, &body, &ends)?;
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
        let constants = |_: &Context, _: Value| -> Option<Const> { None };
        let adaptor =
            FoldAdaptor::new(&self.types, &self.callees, &constants).with_declared_callees();
        let reader = facts::Reader {
            types: &self.types,
            adaptor: &adaptor,
        };
        let slots = facts::Slots::of(ctx, function)?;
        let body = facts::Body::new(ctx, &slots, &reader);
        let ends = register_ends::RegisterEnds::of(ctx, function, &body)?;
        let values = values::DropValues::of(ctx, function, &body, &ends)?;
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
    /// parameter's whole death its end; then each death of a partly built
    /// initializer's receiver becomes its fields' ([`destructors::receiver`]).
    /// Its calls' places are classified by `callees`. The module
    /// initializer's values live to the program's end, so it gets the
    /// deaths at its writes alone.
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
        let constants = |_: &Context, _: Value| -> Option<Const> { None };
        let adaptor =
            FoldAdaptor::new(&self.types, &self.callees, &constants).with_declared_callees();
        let reader = facts::Reader {
            types: &self.types,
            adaptor: &adaptor,
        };
        let declarations = self.types.declarations();
        let (stores, initializer) = {
            let ctx: &Context = ctx;
            let slots = facts::Slots::of(ctx, function)?;
            let body = facts::Body::new(ctx, &slots, &reader);
            let initializer = slots.symbol == MODULE_INITIALIZER;
            let values = if initializer {
                None
            } else {
                let ends = register_ends::RegisterEnds::of(ctx, function, &body)?;
                Some(values::DropValues::of(ctx, function, &body, &ends)?)
            };
            let loans = loans::LoanFacts::of(ctx, function, &reader, callees)?;
            let signature = declarations.signature(&slots.symbol);
            let moves =
                facts::MoveFacts::of(ctx, function, signature, &reader, facts::Reading::Replay)?;
            let stores =
                destructors::stores::plan(ctx, function, &body, values.as_ref(), &loans, &moves)?;
            (stores, initializer)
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
            let values = values::DropValues::of(ctx, function, &body, &ends)?;
            let loans = loans::LoanFacts::of(ctx, function, &reader, callees)?;
            let facts =
                register_loans::DropFacts::of(ctx, function, &body, &ends, &values, &loans)?;
            destructors::plan(ctx, function, &body, &values, &facts)?
        };
        destructors::splice::apply(ctx, function, edits)?;
        let receiver = {
            let ctx: &Context = ctx;
            let slots = facts::Slots::of(ctx, function)?;
            let body = facts::Body::new(ctx, &slots, &reader);
            let signature = declarations.signature(&slots.symbol);
            let moves =
                facts::MoveFacts::of(ctx, function, signature, &reader, facts::Reading::Replay)?;
            destructors::receiver::plan(ctx, function, &body, &moves)?
        };
        destructors::receiver::apply(ctx, receiver)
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
    /// Upstream decides it at each op inside `emitDestructors`, before
    /// that op's deaths go in; this runs after the whole insertion, as
    /// MIR's does.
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
        let constants = |_: &Context, _: Value| -> Option<Const> { None };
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
    /// Each value made is named after a register from `next`, MIR's count
    /// of the body's registers before copy elision erased any, as MIR
    /// numbers its fresh registers past the ones it erased; `None` reads
    /// the body's own count, zero for a body naming no register yet, since
    /// a body keeping its slots names each value after its register. On
    /// return `next` is past the last register made.
    ///
    /// Upstream emits each death's call inside `emitDestructors`, at the
    /// death; this runs after the whole insertion and copy elision, as
    /// MIR's does.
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
        let constants = |_: &Context, _: Value| -> Option<Const> { None };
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
    /// [`Self::emit_destructor_calls`] left, as MIR numbers on from its
    /// count; `None` reads the body's own count. On return `next` is past
    /// the last register made.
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
        let constants = |_: &Context, _: Value| -> Option<Const> { None };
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
        let constants = |_: &Context, _: Value| -> Option<Const> { None };
        let adaptor =
            FoldAdaptor::new(&self.types, &self.callees, &constants).with_declared_callees();
        let reader = facts::Reader {
            types: &self.types,
            adaptor: &adaptor,
        };
        let facts = loans::LoanFacts::of(ctx, function, &reader, callees)?;
        Ok(loans::check_loans(ctx, &facts))
    }
}

/// Check `program`'s ownership, upstream's `CheckLifetimes` check
/// ([`check_module`]), over the module the parametric import makes of it.
///
/// `lower-semantic-cf` ([`crate::transforms::lower_semantic_cf`]) first
/// copies each `finally`, as upstream's `buildCheckLITPipeline` runs
/// `LowerSemanticCF` ahead of the check.
///
/// # Errors
///
/// The first violation, function by function in program order; a body
/// the import or the check cannot read is an
/// [`OwnershipError::InvalidInput`] naming the refusal.
pub fn check_program(program: &MirProgram) -> std::result::Result<(), OwnershipError> {
    let ctx = &mut Context::new();
    let refused = |ctx: &Context, error: pliron::result::Error| {
        OwnershipError::InvalidInput(format!(
            "the check of lifetimes refused: {}",
            error.disp(ctx)
        ))
    };
    crate::register(ctx).map_err(|error| refused(ctx, error))?;
    let module = {
        let _import = mojito_common::timing::span("import");
        crate::import::import_parametric_program(ctx, program, &|_| None)
            .map_err(|error| refused(ctx, error))?
    };
    {
        let _lower = mojito_common::timing::span("lower-semantic-cf");
        crate::transforms::lower_semantic_cf::lower_semantic_cf(ctx, module);
    }
    check_module(ctx, module, &program.declarations)
        .unwrap_or_else(|error| Err(refused(ctx, error)))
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
    let check = LifetimeCheck::new(declarations);
    let generators = generators(ctx, module)?;
    let masks = reference_masks(&generators, declarations);
    let callees = CalleeRefParams::of(declarations, &masks);
    for (_, function) in generators {
        if let Err(error) = check.check_function(ctx, function)? {
            return Ok(Err(error));
        }
        if let Err(error) = check.check_loans(ctx, function, &callees)? {
            return Ok(Err(error));
        }
    }
    Ok(Ok(()))
}

/// Drop elaboration over every generator of `module`, declared by
/// `declarations`, which [`check_module`] has checked: upstream's
/// `DestructorInsertion`, the half of `CheckLifetimes` after its check.
///
/// Each body gets its deaths ([`LifetimeCheck::insert_destructors`]), its
/// dying copies elided ([`LifetimeCheck::optimize_copy_destroys`]), its
/// destructors called ([`LifetimeCheck::emit_destructor_calls`]), and its
/// copies and moves lowered to their constructors' calls
/// ([`LifetimeCheck::lower_copies_and_moves`]). A value those steps make
/// is named past every register the body named before copy elision.
///
/// # Errors
///
/// A step's refusal.
pub fn elaborate_drops(
    ctx: &mut Context,
    module: ModuleOp,
    declarations: &Declarations,
) -> Result<()> {
    let check = LifetimeCheck::new(declarations);
    let generators = generators(ctx, module)?;
    let masks = reference_masks(&generators, declarations);
    let callees = CalleeRefParams::of(declarations, &masks);
    for (_, function) in generators {
        check.insert_destructors(ctx, function, &callees)?;
        let mut next = crate::rewriter::named_register_bound(ctx, function);
        check.optimize_copy_destroys(ctx, function, &callees)?;
        check.emit_destructor_calls(ctx, function, &mut next)?;
        check.lower_copies_and_moves(ctx, function, &mut next)?;
    }
    Ok(())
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

/// Each of `generators`' reference-parameter masks, by its declaration in
/// `declarations`, which [`CalleeRefParams`] reads for a callee it
/// declares no parameter of.
fn reference_masks(
    generators: &[(String, Ptr<Operation>)],
    declarations: &Declarations,
) -> Vec<(String, Vec<bool>)> {
    generators
        .iter()
        .map(|(symbol, _)| (symbol.clone(), declarations.signature(symbol).ref_mask()))
        .collect()
}

#[cfg(test)]
mod tests;
