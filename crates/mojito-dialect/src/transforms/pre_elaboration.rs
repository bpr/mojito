//! The pre-elaboration pipeline over a program's `kgen.generator` ops.
//!
//! Upstream builds it on the module right after `LowerLIT`
//! (`lib/Compiler/Pipeline/Pipeline.cpp`), so every pass reads the
//! program's generators. [`PIPELINE`] lists its passes, each under the
//! name the dialects register it by.
//!
//! [`run_pipeline`] is a loop over the list rather than a Pliron
//! `PassManager`: a call-graph pass reads the package's finished bodies
//! across a [`PackageSeam`] that borrows them, and a pass manager holds
//! `'static` passes.
//!
//! An imported package's body is finished by the same list as it is first
//! materialized ([`finish_package_body`]), in place in the package's one
//! context ([`crate::package`]), since the package's bodies outlive any one
//! compile's: the body is a module's one generator, its call-graph passes
//! read its package callees as their own finishes staged them, and each
//! stage a caller's pass reads by the same index is a clone of the
//! generator there.
//!
//! A program's module runs [`check_lit_pipeline`], upstream's
//! `buildCheckLITPipeline`, as `Compiler` compiles it, then `lower-lit`
//! ([`lower_lit_module`]) and the list, all in place on the module the
//! emitter built. A package body, checked when the library was built, runs
//! [`lower_lit_pipeline`] on the ops the emitter built it as, then its
//! finish ([`lower_package_body`] when the pipeline is off).

use std::collections::HashMap;

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::irbuild::IRStatus;
use pliron::irbuild::cloning::{IrMapping, clone_operation};
use pliron::irbuild::listener::DummyListener;
use pliron::irbuild::rewriter::IRRewriter;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::operation::verify_operation;
use pliron::pass::{AnalysisManager, Pass};
use pliron::printable::Printable;
use pliron::result::{Error, Result};
use pliron::value::Value;

use mojito_ir::Const;

use super::callee_reads::followed_callees;
use super::callees::{PackageSeam, SeamCaller};
use super::eliminate_dead_symbols::{self, EliminateDeadSymbolsPass};
use super::inline_parametric::{self, inline_parametric};
use super::pass_named;
use super::remove_unused_params::{self, remove_unused_params};
use super::verify_parameters::verify_parameters;
use crate::export::body_removals;
use crate::kgen::call::verify_symbol_uses;
use crate::kgen::comptime::ParamAssertOp;
use crate::kgen::constant::export_const;
use crate::kgen::module::linked_package;
use crate::kgen::ops::{GeneratorOp, Signature};
use crate::package::{FinishedPipeline, HeldBodies, PackageBodies, StagedBody};
use crate::rewriter::{named_register_bound, named_values, nested_ops};
use crate::types::ExportContext;
use mojito_checked::declarations::Declarations;
use mojito_common::error::OwnershipError;
use mojito_ir::inline_cost::FreshSplice;
use mojito_ir::parameter_rules::has_parameters;

/// One pass of [`PIPELINE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreElaborationPass {
    /// A pass nested on each generator, registered under its name
    /// ([`pass_named`]).
    Body(&'static str),
    /// `eliminate-dead-symbols` over the module, rooted at its exports.
    EliminateDeadSymbols,
    /// `remove-unused-params`, walking the call graph callees first.
    RemoveUnusedParams,
    /// `inline-parametric`, walking the call graph callees first.
    InlineParametric,
}

impl PreElaborationPass {
    /// The name the pass runs under.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Body(name) => name,
            Self::EliminateDeadSymbols => eliminate_dead_symbols::PASS_NAME,
            Self::RemoveUnusedParams => remove_unused_params::PASS_NAME,
            Self::InlineParametric => inline_parametric::PASS_NAME,
        }
    }
}

/// The pre-elaboration pipeline, in order: upstream's four pass rounds.
///
/// Each round opens with `RemoveUnusedParams` and `EliminateDeadSymbols`
/// (the second after an `InlineParametric`), then a generator pipeline:
/// `SROA`, `Mem2Reg`, and `Canonicalizer` in the first; the same with
/// `SCCP` before the `Canonicalizer` in the second; an `InlineParametric`,
/// then `SROA`, `Mem2Reg`, and `Canonicalizer` in the third; and `CSEPass`
/// in the fourth. `lower-lit` has already stored each by-value argument
/// into an allocation of its own, which `mem-2-reg` promotes to the one
/// value upstream's parser passes it as. A package body's stages are kept
/// by their index in this list.
pub const PIPELINE: &[PreElaborationPass] = &[
    PreElaborationPass::RemoveUnusedParams,
    PreElaborationPass::EliminateDeadSymbols,
    PreElaborationPass::Body(super::sroa::PASS_NAME),
    PreElaborationPass::Body(super::mem_2_reg::PASS_NAME),
    PreElaborationPass::Body(super::canonicalize::PASS_NAME),
    PreElaborationPass::InlineParametric,
    PreElaborationPass::RemoveUnusedParams,
    PreElaborationPass::EliminateDeadSymbols,
    PreElaborationPass::Body(super::sroa::PASS_NAME),
    PreElaborationPass::Body(super::mem_2_reg::PASS_NAME),
    PreElaborationPass::Body(super::sccp::PASS_NAME),
    PreElaborationPass::Body(super::canonicalize::PASS_NAME),
    PreElaborationPass::RemoveUnusedParams,
    PreElaborationPass::EliminateDeadSymbols,
    PreElaborationPass::InlineParametric,
    PreElaborationPass::Body(super::sroa::PASS_NAME),
    PreElaborationPass::Body(super::mem_2_reg::PASS_NAME),
    PreElaborationPass::Body(super::canonicalize::PASS_NAME),
    PreElaborationPass::RemoveUnusedParams,
    PreElaborationPass::EliminateDeadSymbols,
    PreElaborationPass::Body(super::cse::PASS_NAME),
];

/// What [`run_pipeline`] reads beside the module.
#[derive(Clone, Copy)]
pub struct PipelineInputs<'a> {
    /// The symbols the program exports beside its entry roots.
    pub exports: &'a [String],
    /// The bodies of the package the module links, whose callees the
    /// call-graph passes read across the package seam.
    pub package: Option<&'a PackageBodies>,
}

/// The callees a package cycle walk follows of the package body `caller`,
/// whose generator `function` [`lower_lit_pipeline`] left.
///
/// Upstream's call graph is read on the module `LowerLIT` left too: a
/// destructor a death calls is an edge, and a lifecycle member `lower-lit`
/// forwards or folds away is none.
///
/// They are those a call-graph pass of [`PIPELINE`] follows, a callee with
/// parameters for `remove-unused-params` and an always-inline one for
/// `inline-parametric`. A body whose declarations do not read answers with
/// none, and its finish reports the refusal.
pub fn package_successors(
    ctx: &Context,
    (caller, function): (&str, Ptr<Operation>),
    declarations: &Declarations,
) -> Vec<String> {
    let followed = |callee: &str| {
        declarations.function(callee).is_some_and(|declaration| {
            has_parameters(declaration, declarations)
                || inline_parametric::follows(declaration, declarations)
        })
    };
    let params = ExportContext::default();
    followed_callees(ctx, &params, (caller, function), declarations, followed)
        .map_or_else(|_| Vec::new(), |callees| callees.into_iter().collect())
}

/// Run [`PIPELINE`] over the package body `name`, the one generator of
/// `module`, from the pass at index `from`: the package's finish
/// ([`crate::package::BodyFinish`]).
///
/// `from` is zero for a body as [`lower_lit_pipeline`] left it, and one past
/// the run that made it for a `_REMOVED_ARG` clone. The module links the
/// package as the context has it loaded, and its call-graph passes read
/// `bodies`.
///
/// It records the stages the package seam reads, by pass index: the body after
/// each `inline-parametric` when a pass changed it since the last stage, with
/// the records of the run's splices into it and the count of its registers;
/// its removals after each `remove-unused-params`; and the clone the first run
/// removing one of its arguments made, which that run hands over
/// ([`SeamCaller::PackageBody`]). A last stage no later pass changed is the
/// finished body. `eliminate-dead-symbols` has nothing to do: a body is
/// finished only when a caller reaches it.
///
/// In debug builds the module is verified after each pass. A pass's refusal,
/// and a verifier finding, go to `findings`, naming the stage, and leave the
/// body unfinished.
pub fn finish_package_body(
    ctx: &mut Context,
    (name, module): (&str, ModuleOp),
    bodies: HeldBodies<'_>,
    from: usize,
    findings: &mut Vec<String>,
) -> Option<FinishedPipeline> {
    match finish(ctx, (name, module), (bodies, from)) {
        Ok(Finish::Done(finished)) => Some(*finished),
        Ok(Finish::Found(finding)) => {
            findings.push(finding);
            None
        }
        Err(error) => {
            findings.push(format!(
                "the package body's pre-elaboration refused: {}",
                error.disp(ctx)
            ));
            None
        }
    }
}

/// The package's finish when the pre-elaboration pipeline is off: a body is
/// finished as [`lower_lit_pipeline`] left it, running no pipeline pass.
///
/// A `_REMOVED_ARG` clone is made by the pipeline only, so `from` is zero.
pub fn lower_package_body(
    _ctx: &mut Context,
    _body: (&str, ModuleOp),
    _bodies: HeldBodies<'_>,
    _from: usize,
    _findings: &mut Vec<String>,
) -> Option<FinishedPipeline> {
    Some(FinishedPipeline::default())
}

/// Upstream's `buildCheckLITPipeline` over the generators of `module`, the
/// emitter's, declared by `declarations`.
///
/// It is `LowerSemanticCF`'s copy of each `finally`
/// ([`crate::transforms::lower_semantic_cf`]), timed as
/// `lower-semantic-cf`, then `CheckLifetimes`
/// ([`crate::transforms::check_lifetimes::check_and_elaborate`]), timed as
/// `check-lifetimes`. The rest of `LowerSemanticCF` has no work here, since
/// the emitter builds `hlcf` regions. [`lower_lit_module`] then runs on the
/// module it leaves, as upstream's `buildLowerLITPipeline` adds `LowerLIT`.
///
/// The inner error is the program's first ownership violation. In debug
/// builds the module is verified after each step, and the first finding, if
/// any, is returned, naming the step.
///
/// # Errors
///
/// A step's refusal.
pub fn check_lit_pipeline(
    ctx: &mut Context,
    module: ModuleOp,
    declarations: &Declarations,
) -> Result<std::result::Result<Vec<String>, OwnershipError>> {
    let findings = lower_semantic_cf_module(ctx, module);
    if !findings.is_empty() {
        return Ok(Ok(findings));
    }
    let checked = {
        let _check = mojito_common::timing::span(crate::transforms::check_lifetimes::PASS_NAME);
        crate::transforms::check_lifetimes::check_and_elaborate(ctx, module, declarations)?
    };
    let step = crate::transforms::check_lifetimes::PASS_NAME;
    Ok(checked.map(|()| verified(ctx, module, format_args!("`{step}`"), false)))
}

/// Upstream's `buildLowerLITPipeline` over the generators of `module`, a
/// package body's, whose ownership the library's build has checked.
///
/// They are as the emitter built them, declared by `declarations`. The pipeline is
/// [`check_lit_pipeline`] with no check: `lower-semantic-cf`, then
/// `CheckLifetimes`' drop elaboration
/// ([`crate::transforms::check_lifetimes::elaborate_drops`]), timed as
/// `drops.elaborate`, then its `LowerLIT` ([`lower_lit_module`]).
/// [`PIPELINE`] then runs on the module it leaves.
///
/// In debug builds the module is verified after each step, and the first
/// finding, if any, is returned, naming the step.
///
/// # Errors
///
/// A step's refusal.
pub fn lower_lit_pipeline(
    ctx: &mut Context,
    module: ModuleOp,
    declarations: &Declarations,
) -> Result<Vec<String>> {
    let findings = lower_semantic_cf_module(ctx, module);
    if !findings.is_empty() {
        return Ok(findings);
    }
    {
        let _drops = mojito_common::timing::span("drops.elaborate");
        crate::transforms::check_lifetimes::elaborate_drops(ctx, module, declarations)?;
    }
    let step = crate::transforms::check_lifetimes::PASS_NAME;
    let findings = verified(ctx, module, format_args!("`{step}`"), false);
    if !findings.is_empty() {
        return Ok(findings);
    }
    lower_lit_module(ctx, module, declarations)
}

/// `LowerLIT` ([`crate::transforms::lower_lit::lower_lit`]) over the
/// generators of `module`, whose drops are elaborated, declared by
/// `declarations`, timed as `lower-lit`.
///
/// In debug builds the module is verified after it, and the finding, if
/// any, is returned, naming `lower-lit`.
///
/// # Errors
///
/// `lower-lit`'s refusal.
pub fn lower_lit_module(
    ctx: &mut Context,
    module: ModuleOp,
    declarations: &Declarations,
) -> Result<Vec<String>> {
    {
        let _lower = mojito_common::timing::span("lower-lit");
        crate::transforms::lower_lit::lower_lit(ctx, module, declarations)?;
    }
    let step = crate::transforms::lower_lit::PASS_NAME;
    Ok(verified(ctx, module, format_args!("`{step}`"), true))
}

/// Lower the bodies of the artifact module `module`, declared by
/// `declarations`, that keep their slots.
///
/// Their drops are elaborated already: `lower-semantic-cf` runs, then
/// [`lower_lit_module`]. A body already lowered holds nothing to lower.
///
/// # Errors
///
/// A refusal of `lower-lit`, or the verifier's finding after it, naming
/// the stage.
pub fn lower_artifact_module(
    ctx: &mut Context,
    module: ModuleOp,
    declarations: &Declarations,
) -> std::result::Result<(), String> {
    crate::transforms::lower_semantic_cf::lower_semantic_cf(ctx, module);
    let findings = lower_lit_module(ctx, module, declarations)
        .map_err(|error| format!("`lower-lit` refused: {}", error.disp(ctx)))?;
    findings.into_iter().next().map_or(Ok(()), Err)
}

/// Run [`PIPELINE`] over the generators of `module`, each pass timed under
/// its name, and return the first finding of the verifier.
///
/// The verifier runs after each pass in debug builds and names the pass,
/// `verify-parameters` with it after each `inline-parametric` and after the
/// last pass ([`verifies_parameters`]).
///
/// # Errors
///
/// The first refusal of a pass, naming it.
pub fn run_pipeline(
    ctx: &mut Context,
    module: ModuleOp,
    inputs: &PipelineInputs<'_>,
) -> Result<Vec<String>> {
    for (stage, pass) in PIPELINE.iter().enumerate() {
        let name = pass.name();
        {
            let _pass = mojito_common::timing::span(name);
            if let Err(error) = run_pass(ctx, module, inputs, stage, *pass) {
                return input_err_noloc!(
                    "pre-elaboration pass `{name}` refused: {}",
                    error.disp(ctx)
                );
            }
        }
        let step = format_args!("pre-elaboration pass `{name}`");
        let findings = verified(ctx, module, step, verifies_parameters(stage));
        if !findings.is_empty() {
            return Ok(findings);
        }
    }
    Ok(Vec::new())
}

/// The generator of the package body `name` in its `module`.
pub(crate) fn generator(ctx: &Context, module: ModuleOp, name: &str) -> Result<Ptr<Operation>> {
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        if Operation::is_op::<GeneratorOp>(op, ctx) && Signature::of(ctx, op)?.symbol == name {
            return Ok(op);
        }
    }
    input_err_noloc!("the package body's module holds no generator `{name}`")
}

/// How [`finish`] ended short of a refusal.
enum Finish {
    Done(Box<FinishedPipeline>),
    /// The verifier's finding after a pass, naming it.
    Found(String),
}

/// [`finish_package_body`]'s run, short of reporting a refusal.
fn finish(
    ctx: &mut Context,
    (name, module): (&str, ModuleOp),
    (bodies, from): (HeldBodies<'_>, usize),
) -> Result<Finish> {
    let (mut stages, mut removals) = (Vec::new(), Vec::new());
    if let Some(made) = from.checked_sub(1) {
        let seed = generator(ctx, module, name)?;
        removals.push((made, body_removals(ctx, seed)));
    }
    let mut clone = None;
    // Whether a pass changed the body since the last stage recorded, and
    // whether that stage holds records of its splices, which the next
    // `mem-2-reg` drops, changing the body a caller reads.
    let (mut changed, mut recorded) = (true, false);
    for (stage, pass) in PIPELINE.iter().enumerate().skip(from) {
        let generators = bodies.generators_at(stage);
        let seam = PackageSeam {
            generators: &generators,
            caller: SeamCaller::PackageBody {
                cloned: clone.is_some(),
            },
        };
        match pass {
            PreElaborationPass::EliminateDeadSymbols => continue,
            PreElaborationPass::Body(pass) => {
                let Some(registered) = pass_named(pass) else {
                    return input_err_noloc!("the dialects hold no pass `{pass}`");
                };
                let result = (registered.build)(&[]).run(
                    module.get_operation(),
                    ctx,
                    &mut AnalysisManager::default(),
                )?;
                changed |= matches!(result.ir_changed, IRStatus::Changed);
                if *pass == super::mem_2_reg::PASS_NAME {
                    changed |= std::mem::take(&mut recorded);
                }
            }
            PreElaborationPass::RemoveUnusedParams => {
                let run = remove_unused_params(ctx, module, None, Some(seam))?;
                changed |= run.changed;
                if let Some(made) = run.clone {
                    made.unlink(ctx);
                    clone = Some((stage, made));
                }
                let op = generator(ctx, module, name)?;
                removals.push((stage, body_removals(ctx, op)));
            }
            PreElaborationPass::InlineParametric => {
                let mut run = inline_parametric(ctx, module, None, Some(seam))?;
                changed |= run.changed;
                if changed {
                    let op = generator(ctx, module, name)?;
                    let staged = staged_body(
                        ctx,
                        op,
                        &run.fresh_registers.remove(name).unwrap_or_default(),
                        run.registers.get(name).copied(),
                    );
                    recorded = !staged.fresh.is_empty();
                    stages.push((stage, Some(staged)));
                    changed = false;
                }
            }
        }
        let name = pass.name();
        let step = format_args!("pre-elaboration pass `{name}`");
        let findings = verified(ctx, module, step, verifies_parameters(stage));
        if let Some(finding) = findings.into_iter().next() {
            return Ok(Finish::Found(finding));
        }
    }
    if !changed
        && let Some((_, last)) = stages.last_mut()
        && let Some(staged) = last.take()
    {
        Operation::erase(staged.op, ctx);
    }
    Ok(Finish::Done(Box::new(FinishedPipeline {
        bodies: stages,
        removals,
        clone,
    })))
}

/// The generator `op` as `inline-parametric` left it, copied, with the records
/// `fresh` of the run's splices into it, less the registers no value is named
/// after since, and the count of its registers: `registers`, the run's count
/// when it spliced, or that of the registers it names.
fn staged_body(
    ctx: &mut Context,
    op: Ptr<Operation>,
    fresh: &[FreshSplice],
    registers: Option<u32>,
) -> StagedBody {
    let staged = clone_operation(
        op,
        ctx,
        &mut IRRewriter::<DummyListener>::default(),
        &mut IrMapping::new(),
    );
    let values: HashMap<u32, Value> = named_values(ctx, staged).into_iter().collect();
    StagedBody {
        op: staged,
        registers: named_register_bound(ctx, staged)
            .max(registers)
            .unwrap_or(0),
        fresh: fresh
            .iter()
            .map(|record| record.filter_map_registers(|reg| values.get(&reg.0).copied()))
            .collect(),
    }
}

/// `lower-semantic-cf` ([`crate::transforms::lower_semantic_cf`]) over
/// `module`, timed under its name, with the verifier's finding after it
/// ([`verified`]).
fn lower_semantic_cf_module(ctx: &mut Context, module: ModuleOp) -> Vec<String> {
    use crate::transforms::lower_semantic_cf::{PASS_NAME, lower_semantic_cf};
    {
        let _lower = mojito_common::timing::span(PASS_NAME);
        lower_semantic_cf(ctx, module);
    }
    verified(ctx, module, format_args!("`{PASS_NAME}`"), true)
}

/// The finding of the verifier over `module` after `step`, in debug builds;
/// none in release builds.
///
/// With `parameters` that is `verify-parameters` too
/// ([`verify_parameters`]), which reads each symbol use itself.
///
/// Upstream's shipped compiler verifies an op after elaboration only
/// (`configurePassManager`), so a function whose assertion fails reports the
/// assertion: a finding beside one the elaborator has yet to judge is no
/// finding here ([`awaits_assertion`]).
fn verified(
    ctx: &Context,
    module: ModuleOp,
    step: std::fmt::Arguments<'_>,
    parameters: bool,
) -> Vec<String> {
    if !cfg!(debug_assertions) {
        return Vec::new();
    }
    verify_operation(module.get_operation(), ctx)
        .or_else(|error| verify_asserted(ctx, module, error))
        .and_then(|()| {
            if parameters {
                verify_parameters(ctx, module)
            } else {
                verify_symbol_uses(ctx, module, &|_| None)
            }
        })
        .err()
        .map(|error| format!("after {step}: {}", error.disp(ctx)))
        .into_iter()
        .collect()
}

/// The finding `error` of the verifier over `module`, unless each function it
/// refuses awaits an assertion ([`awaits_assertion`]).
fn verify_asserted(ctx: &Context, module: ModuleOp, error: Error) -> Result<()> {
    let mut asserted = false;
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        if let Err(finding) = verify_operation(op, ctx) {
            if !awaits_assertion(ctx, op) {
                return Err(finding);
            }
            asserted = true;
        }
    }
    if asserted { Ok(()) } else { Err(error) }
}

/// Whether `function` holds a `kgen.param_assert` whose condition is not known
/// to hold, which the elaborator judges.
fn awaits_assertion(ctx: &Context, function: Ptr<Operation>) -> bool {
    let params = ExportContext::default();
    nested_ops(ctx, function).into_iter().any(|op| {
        Operation::get_op::<ParamAssertOp>(op, ctx)
            .and_then(|assert| assert.cond(ctx))
            .and_then(|cond| export_const(ctx, &params, &cond).ok())
            .is_some_and(|cond| match cond {
                Const::Bool(holds) => !holds,
                Const::Param(cond) => cond.as_bool() != Some(true),
                _ => false,
            })
    })
}

/// Whether `verify-parameters` runs after the pass at `stage` of
/// [`PIPELINE`], as upstream runs it: after each `InlineParametric`, and
/// after the last pass.
fn verifies_parameters(stage: usize) -> bool {
    stage + 1 == PIPELINE.len() || PIPELINE[stage] == PreElaborationPass::InlineParametric
}

/// Run `pass`, the pipeline's pass at `stage`, over `module`.
fn run_pass(
    ctx: &mut Context,
    module: ModuleOp,
    inputs: &PipelineInputs<'_>,
    stage: usize,
    pass: PreElaborationPass,
) -> Result<()> {
    let generators = inputs.package.map(|package| package.generators_at(stage));
    let seam = generators.as_ref().map(|generators| PackageSeam {
        generators,
        caller: SeamCaller::Program,
    });
    match pass {
        PreElaborationPass::RemoveUnusedParams => {
            remove_unused_params(ctx, module, None, seam).map(|_| ())
        }
        PreElaborationPass::InlineParametric => {
            inline_parametric(ctx, module, None, seam).map(|_| ())
        }
        PreElaborationPass::EliminateDeadSymbols => {
            let mut symbols = match linked_package(ctx, module, &|_| None)? {
                Some(imported) => EliminateDeadSymbolsPass::linking(inputs.exports, imported),
                None => EliminateDeadSymbolsPass::new(inputs.exports),
            };
            symbols
                .run(module.get_operation(), ctx, &mut AnalysisManager::default())
                .map(|_| ())
        }
        PreElaborationPass::Body(name) => {
            let Some(registered) = pass_named(name) else {
                return input_err_noloc!("the dialects hold no pass `{name}`");
            };
            (registered.build)(inputs.exports)
                .run(module.get_operation(), ctx, &mut AnalysisManager::default())
                .map(|_| ())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::export_declarations;
    use crate::print::tests::pass_case;

    #[test]
    fn a_package_cycle_walk_follows_the_destructor_a_drop_runs() {
        let (mut ctx, module) = pass_case("check-lifetimes/destructor_closes_cycle");
        let ctx = &mut ctx;
        let declarations = &export_declarations(ctx, &ExportContext::default(), module, &|_| None)
            .expect("the case's declarations read");
        let findings = lower_lit_pipeline(ctx, module, declarations).expect("the case lowers");
        assert!(findings.is_empty(), "{findings:?}");
        let successors = |name: &str| {
            let op = generator(ctx, module, name).expect("the case holds the function");
            package_successors(ctx, (name, op), declarations)
        };
        let deinit = "S.__deinit__".to_string();
        // `touch`'s body names no destructor: its drop of `s` does.
        assert!(successors("touch").contains(&deinit));
        assert!(successors(&deinit).contains(&"touch".to_string()));
    }
}
