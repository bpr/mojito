//! The rest of the concrete pipeline over the elaborator's `kgen.func` ops.
//!
//! The driver runs it over the concrete MIR after the elaborator, and both
//! the lowering to LLVM and the VM read the module after it.
//!
//! The passes are the elaborator's symbol passes, upstream's
//! `EliminateDuplicateFunctions` and `EliminateDeadSymbols`, the
//! pipeline's body passes after `lower-memory`, each as the dialects hold
//! it ([`pass_named`]), and the pipeline's symbol passes: the optimizing
//! one's `DeadArgumentElimination` and `EliminateDeadSymbols`, then, as the
//! driver ends the optimizing pipeline, `check-llvm-translation`
//! ([`TranslationCheckPass`]); the mandatory one's `EliminateDeadSymbols`
//! alone. Each pass is timed as one phase of the `--timings` report.

use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassManager, PassResult, Passes};

use super::dead_argument_elimination::{self, DeadArgumentEliminationPass};
use super::eliminate_dead_symbols::{self, EliminateDeadSymbolsPass};
use super::eliminate_duplicate_functions::{self, EliminateDuplicateFunctionsPass};
use super::pass_named;
use super::translation_check::{self, TranslationCheckPass};

/// What the rest of a concrete pipeline runs: its body passes after
/// `lower-memory`, by the names the dialects register them under, and
/// whether it is the optimizing pipeline.
#[derive(Debug, Clone)]
pub struct FinishPlan<'a> {
    pub body: Vec<&'a str>,
    pub optimizing: bool,
}

/// A failure of [`finish_concrete`].
#[derive(Debug)]
pub enum FinishError {
    /// A body pass of the plan the dialects do not hold, by name.
    Unheld(String),
    /// A pass's refusal: what LLVM translation rejects is carried as
    /// [`translation_check::Untranslatable`].
    Failed(pliron::result::Error),
}

/// Run the rest of the pipeline `plan` names over the `kgen.func` ops of
/// `module`, rooted at `roots`, the compilation's exports and each entry's
/// instance.
///
/// # Errors
///
/// A body pass the dialects do not hold, before any pass runs, and the
/// first refusal of a pass.
pub fn finish_concrete(
    ctx: &mut Context,
    module: ModuleOp,
    plan: &FinishPlan<'_>,
    roots: &[String],
) -> Result<(), FinishError> {
    let mut passes = Passes::default();
    passes.add_pass(timed(
        eliminate_duplicate_functions::PASS_NAME,
        EliminateDuplicateFunctionsPass::new(roots),
    ));
    passes.add_pass(timed(
        eliminate_dead_symbols::PASS_NAME,
        EliminateDeadSymbolsPass::new(roots),
    ));
    add_named(&mut passes, &plan.body, roots)?;
    if plan.optimizing {
        passes.add_pass(timed(
            dead_argument_elimination::PASS_NAME,
            DeadArgumentEliminationPass::new(roots),
        ));
    }
    passes.add_pass(timed(
        eliminate_dead_symbols::PASS_NAME,
        EliminateDeadSymbolsPass::new(roots),
    ));
    if plan.optimizing {
        passes.add_pass(timed(translation_check::PASS_NAME, TranslationCheckPass));
    }
    passes
        .run(module.get_operation(), ctx, &mut AnalysisManager::default())
        .map(|_| ())
        .map_err(FinishError::Failed)
}

/// Run the passes registered under `names` over `module`, in order, each
/// timed as [`finish_concrete`] times it, rooted at `roots`.
///
/// # Errors
///
/// A pass the dialects do not hold, before any pass runs, and the first
/// refusal of a pass.
pub fn run_named(
    ctx: &mut Context,
    module: ModuleOp,
    names: &[&str],
    roots: &[String],
) -> Result<(), FinishError> {
    let mut passes = Passes::default();
    add_named(&mut passes, names, roots)?;
    passes
        .run(module.get_operation(), ctx, &mut AnalysisManager::default())
        .map(|_| ())
        .map_err(FinishError::Failed)
}

/// A pass run as one phase of the `--timings` report, named as the pass: a
/// nested pass's runs sum to one line.
pub struct Timed(pub &'static str, pub Box<dyn Pass>);

/// `pass` as the phase `name` of the `--timings` report.
pub fn timed(name: &'static str, pass: impl Pass + 'static) -> Timed {
    Timed(name, Box::new(pass))
}

impl Pass for Timed {
    fn name(&self) -> &str {
        self.0
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        analyses: &mut AnalysisManager,
    ) -> pliron::result::Result<PassResult> {
        let _span = mojito_common::timing::span(self.0);
        <Self as PassManager>::run_pass(&mut *self.1, op, ctx, analyses)
    }

    fn as_pass_manager(&mut self) -> Option<&mut dyn PassManager> {
        Some(self)
    }
}

impl PassManager for Timed {}

/// Add the passes registered under `names` to `passes`, in order.
fn add_named(passes: &mut Passes, names: &[&str], roots: &[String]) -> Result<(), FinishError> {
    for name in names {
        let registered = pass_named(name).ok_or_else(|| FinishError::Unheld(name.to_string()))?;
        passes.add_pass(Timed(registered.name, (registered.build)(roots)));
    }
    Ok(())
}
