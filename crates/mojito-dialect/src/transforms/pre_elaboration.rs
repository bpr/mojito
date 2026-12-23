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
//! materialized ([`finish_package_body`]), in a context of its own, since
//! the package's bodies outlive any one compile's context: the body is a
//! module's one generator, its call-graph passes read its package callees
//! as their own finishes staged them, and each stage a caller's pass reads
//! by the same index is exported back to MIR's form, which the package
//! holds.
//!
//! Each seam imports the MIR lowering's bodies keeping their slots and
//! runs [`lower_lit_pipeline`], upstream's `buildLowerLITPipeline`, their
//! drop elaboration then `lower-lit`, before the list runs on the same
//! module: the program seam in `Compiler`'s driver, a package body at the
//! start of its finish ([`lower_package_body`] when the pipeline is off).

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::irbuild::IRStatus;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::operation::verify_operation;
use pliron::pass::{AnalysisManager, Pass};
use pliron::printable::Printable;
use pliron::result::Result;

use super::callee_reads::followed_callees;
use super::callees::{PackageCallee, PackageGenerators, PackageSeam, SeamCaller};
use super::eliminate_dead_symbols::{self, EliminateDeadSymbolsPass};
use super::inline_parametric::{self, inline_parametric};
use super::pass_named;
use super::remove_unused_params::{self, remove_unused_params};
use crate::export::{body_removals, export_body, export_program};
use crate::import;
use crate::kgen::call::verify_symbol_uses;
use crate::kgen::module::linked_package;
use crate::kgen::ops::{GeneratorOp, Signature};
use crate::location::Locate;
use crate::types::ExportContext;
use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::Declarations;
use mojito_ir::parameter_rules::has_parameters;
use mojito_mir::mir::text::package::{FinishedPipeline, PackageBodies, Removals};
use mojito_mir::mir::{MirFunction, MirProgram, trim_registers};
use mojito_types::param_expr::ParamId;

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
    /// The bodies of the package the module links, as the package seam
    /// finishes them, and the callees a package cycle walk follows.
    pub package: Option<PackageInputs<'a>>,
}

/// The package seam [`run_pipeline`]'s call-graph passes read across.
#[derive(Clone, Copy)]
pub struct PackageInputs<'a> {
    pub bodies: &'a PackageBodies,
    /// The callees of a package body's drop-elaborated body, read after
    /// `lower-lit`, a package cycle walk follows: those some pipeline
    /// call-graph pass follows ([`package_successors`]), which keys the
    /// package's cycle memo alike whoever asks.
    pub successors: &'a dyn Fn(&str, &MirFunction, &Declarations) -> Vec<String>,
    /// Where a package body's sites are placed, as the package's
    /// `kgen.source_loc` ops report them wherever they are imported.
    pub locate: Locate<'a>,
}

/// The callees of a package body that a package cycle walk follows
/// (`PackageBodies::on_cycle`).
///
/// They are read from `function`, the body as the MIR lowering left it,
/// after its drop elaboration and `lower-lit` ([`lower_lit_pipeline`]), as
/// upstream's call graph is read on the module `LowerLIT` left: a
/// destructor a death calls is an edge, and a lifecycle member `lower-lit`
/// forwards or folds away is none.
///
/// They are those a call-graph pass of [`PIPELINE`] follows, a callee with
/// parameters for `remove-unused-params` and an always-inline one for
/// `inline-parametric`. A body the pipeline refuses answers with none,
/// and its finish reports the refusal.
///
/// The package's cycle memo is keyed by it, so every seam asks alike.
pub fn package_successors(
    caller: &str,
    function: &MirFunction,
    declarations: &Declarations,
) -> Vec<String> {
    let ctx = &mut Context::new();
    let lowered = crate::register(ctx)
        .and_then(|()| lit_lowered_body(ctx, (caller, function), declarations, &|_| None))
        .ok()
        .and_then(std::result::Result::ok)
        .and_then(|module| generator(ctx, module, caller).ok());
    let followed = |callee: &str| {
        declarations.function(callee).is_some_and(|declaration| {
            has_parameters(declaration, declarations)
                || inline_parametric::follows(declaration, declarations)
        })
    };
    lowered
        .and_then(|op| {
            let params = ExportContext::default();
            followed_callees(ctx, &params, (caller, op), declarations, followed).ok()
        })
        .unwrap_or_default()
}

/// Run [`PIPELINE`] over the package body `name`, `function`, from the
/// pass at index `from`.
///
/// `from` is zero for a body, as the MIR lowering left it, which
/// [`lower_lit_pipeline`] elaborates and lowers first; and one past the
/// run that made it for a `_REMOVED_ARG` clone, whose seed that run's
/// module had lowered.
/// The body is the one generator of a module of its own, declared by the
/// package's `declarations`.
///
/// It records the stages the package seam reads, by pass index: the
/// body after each `inline-parametric` when a pass changed it since the
/// last stage, with the records of the run's splices into it and MIR's
/// count of its registers; its removals after each `remove-unused-params`;
/// and the clone the first run removing one of its arguments made, which
/// that run hands over ([`SeamCaller::PackageBody`]). A last stage no
/// later pass changed is the finished body. `eliminate-dead-symbols` has
/// nothing to do: a body is finished only when a caller reaches it.
///
/// In debug builds the module is verified after each pass. A refusal of the
/// import, a pass, or the export, and a verifier finding, go to `findings`,
/// naming the stage, and the body is left as it came.
pub fn finish_package_body(
    (name, function): (&str, MirFunction),
    declarations: &Declarations,
    package: PackageInputs<'_>,
    from: usize,
    findings: &mut Vec<String>,
) -> FinishedPipeline {
    let ctx = &mut Context::new();
    let finished = crate::register(ctx)
        .and_then(|()| finish(ctx, (name, &function), declarations, (package, from)));
    match finished {
        Ok(Finish::Done(finished)) => *finished,
        Ok(Finish::Found(finding)) => {
            findings.push(finding);
            unfinished(function)
        }
        Err(error) => {
            findings.push(format!(
                "the package body's pre-elaboration refused: {}",
                error.disp(ctx)
            ));
            unfinished(function)
        }
    }
}

/// The package seam's finish when the pre-elaboration pipeline is off.
///
/// It elaborates the drops of the package body `name`, `function`, as the
/// MIR lowering left it, and lowers it with `lower-lit`
/// ([`lower_lit_pipeline`]), running no pipeline pass.
///
/// A refusal of the import, the drop elaboration, `lower-lit`, or the
/// export, and a verifier finding, go to `findings`, and the body is left
/// as it came.
pub fn lower_package_body(
    (name, function): (&str, MirFunction),
    declarations: &Declarations,
    locate: Locate<'_>,
    findings: &mut Vec<String>,
) -> FinishedPipeline {
    let ctx = &mut Context::new();
    let lowered = crate::register(ctx)
        .and_then(|()| lit_lowered_body(ctx, (name, &function), declarations, locate));
    match lowered {
        Ok(Ok(module)) => match exported(ctx, module, (name, declarations)) {
            Ok(mut lowered) => {
                trim_registers(&mut lowered);
                FinishedPipeline {
                    function: lowered,
                    ..FinishedPipeline::default()
                }
            }
            Err(error) => {
                findings.push(format!(
                    "the package body's `lower-lit` export refused: {}",
                    error.disp(ctx)
                ));
                unfinished(function)
            }
        },
        Ok(Err(finding)) => {
            findings.push(finding);
            unfinished(function)
        }
        Err(error) => {
            findings.push(format!(
                "the package body's `lower-lit` refused: {}",
                error.disp(ctx)
            ));
            unfinished(function)
        }
    }
}

/// Upstream's `buildLowerLITPipeline` over the generators of `module`.
///
/// The parametric import ([`import::import_parametric_program`]) made them
/// from the MIR lowering's bodies, declared by `declarations`, whose
/// ownership the compile has checked. So far the pipeline is
/// `LowerSemanticCF`'s copy of each `finally`
/// ([`crate::transforms::lower_semantic_cf`]), timed as
/// `lower-semantic-cf`, then `CheckLifetimes`' drop elaboration
/// ([`crate::transforms::check_lifetimes::elaborate_drops`]), timed as
/// `drops.elaborate`, then its `LowerLIT` ([`lower_lit_module`]). The rest
/// of `LowerSemanticCF` has no work here, since the import builds `hlcf`
/// regions. [`PIPELINE`] then runs on the module it leaves.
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
    {
        let _lower = mojito_common::timing::span("lower-semantic-cf");
        crate::transforms::lower_semantic_cf::lower_semantic_cf(ctx, module);
    }
    let findings = verified(ctx, module, crate::transforms::lower_semantic_cf::PASS_NAME);
    if !findings.is_empty() {
        return Ok(findings);
    }
    {
        let _drops = mojito_common::timing::span("drops.elaborate");
        crate::transforms::check_lifetimes::elaborate_drops(ctx, module, declarations)?;
    }
    let findings = verified(ctx, module, crate::transforms::check_lifetimes::PASS_NAME);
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
    Ok(verified(
        ctx,
        module,
        crate::transforms::lower_lit::PASS_NAME,
    ))
}

/// `program`, a MIR text artifact `exec` runs, with its unlowered bodies
/// lowered by `lower-lit`.
///
/// A body not yet lowered ([`MirFunction::is_lowered`]) goes through
/// `lower-semantic-cf` ([`crate::transforms::lower_semantic_cf`]), then
/// [`lower_lit_module`], as a compile's seams lower theirs: an artifact's
/// bodies come with their drops elaborated.
///
/// The whole program is imported keeping its slots, as upstream's
/// `LowerLIT` runs on a whole module, and a body already lowered holds no
/// `lit` op for it to lower. Each body counts the registers it names and
/// no more ([`trim_registers`]) before the import, which numbers a
/// function's values as an op's are, and again after the export. A program
/// every body of which is lowered is left as it came, and so are its
/// `invariant_errors`.
///
/// # Errors
///
/// A refusal of the import, `lower-lit`, or the export, or the verifier's
/// finding after `lower-lit`, naming the stage; `program`'s bodies are
/// left as they came but for their register counts.
pub fn lower_lit_artifact(
    program: &mut MirProgram,
    locate: Locate<'_>,
) -> std::result::Result<(), String> {
    if program
        .functions
        .iter()
        .all(|(_, function)| function.is_lowered())
    {
        return Ok(());
    }
    for (_, function) in &mut program.functions {
        trim_registers(function);
    }
    let ctx = &mut Context::new();
    crate::register(ctx).map_err(|error| error.disp(ctx).to_string())?;
    let module = import::import_parametric_program(ctx, program, locate)
        .map_err(|error| format!("the `lower-lit` import refused: {}", error.disp(ctx)))?;
    lower_artifact_module(ctx, module, &program.declarations)?;
    let imported = program.declarations.imported.clone();
    let mut lowered = export_program(ctx, &ExportContext::default(), module, &|_| {
        imported.clone()
    })
    .map_err(|error| format!("the `lower-lit` export refused: {}", error.disp(ctx)))?;
    for (_, function) in &mut lowered.functions {
        trim_registers(function);
    }
    lowered.invariant_errors = std::mem::take(&mut program.invariant_errors);
    *program = lowered;
    Ok(())
}

/// Lower the bodies of the artifact module `module`, declared by
/// `declarations`, that keep their slots, as [`lower_lit_artifact`] lowers
/// a program's: a body already lowered holds nothing to lower.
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
/// its name, and return the findings of the verifier, which runs after
/// each pass in debug builds, each naming the pass.
///
/// # Errors
///
/// The first refusal of a pass, naming it.
pub fn run_pipeline(
    ctx: &mut Context,
    module: ModuleOp,
    inputs: &PipelineInputs<'_>,
) -> Result<Vec<String>> {
    let mut findings = Vec::new();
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
        if cfg!(debug_assertions) {
            let verified = verify_operation(module.get_operation(), ctx)
                .and_then(|()| verify_symbol_uses(ctx, module, &|_| None));
            if let Err(error) = verified {
                findings.push(format!(
                    "after pre-elaboration pass `{name}`: {}",
                    error.disp(ctx)
                ));
                break;
            }
        }
    }
    Ok(findings)
}

/// The package body `name`, `function`, as the MIR lowering left it,
/// imported as the one generator of a module of its own keeping its slots,
/// whose drops [`lower_lit_pipeline`] then elaborates and which it lowers;
/// a verifier finding after it is returned as the inner error.
fn lit_lowered_body(
    ctx: &mut Context,
    (name, function): (&str, &MirFunction),
    declarations: &Declarations,
    locate: Locate<'_>,
) -> Result<std::result::Result<ModuleOp, String>> {
    let mut input = function.clone();
    input.fresh_splices.clear();
    let program = MirProgram {
        functions: vec![(name.to_string(), input)],
        declarations: declarations.clone(),
        invariant_errors: Vec::new(),
    };
    let module = import::import_parametric_program(ctx, &program, locate)?;
    let mut findings = lower_lit_pipeline(ctx, module, declarations)?;
    Ok(if findings.is_empty() {
        Ok(module)
    } else {
        Err(findings.remove(0))
    })
}

/// A linked package's bodies as their own runs of the [`PIPELINE`] pass at
/// `stage` left them.
struct StagedGenerators<'a> {
    package: PackageInputs<'a>,
    stage: usize,
}

impl PackageGenerators for StagedGenerators<'_> {
    fn holds(&self, name: &str) -> bool {
        !self.package.bodies.finishing_body(name) && self.package.bodies.contains(name)
    }

    fn on_cycle(&self, name: &str) -> bool {
        self.package.bodies.on_cycle(name, self.package.successors)
    }

    fn on_cycle_through_another(&self, name: &str) -> bool {
        self.package
            .bodies
            .on_cycle_through_another(name, self.package.successors)
    }

    fn reaches_cycle(
        &self,
        name: &str,
        pass: &'static str,
        follows: &dyn Fn(&str) -> bool,
    ) -> bool {
        self.package
            .bodies
            .reaches_cycle(name, pass, self.package.successors, follows)
    }

    fn removals(&self, name: &str) -> Option<(Vec<u32>, Vec<ParamId>)> {
        self.package
            .bodies
            .staged_removals(name, self.stage)
            .map(|(args, params)| (args.to_vec(), params.to_vec()))
    }

    fn materialize(
        &self,
        ctx: &mut Context,
        module: ModuleOp,
        declarations: &Declarations,
        name: &str,
    ) -> Result<Option<PackageCallee>> {
        self.package
            .bodies
            .staged(name, self.stage)
            .filter(|staged| staged.is_lowered())
            .map(|staged| {
                import::import_package_callee(
                    ctx,
                    module,
                    declarations,
                    (name, staged),
                    self.package.locate,
                )
            })
            .transpose()
    }

    fn declare_clone(&self, declaration: FunctionDeclaration) {
        self.package.bodies.register_clone(declaration);
    }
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
    (name, function): (&str, &MirFunction),
    declarations: &Declarations,
    (package, from): (PackageInputs<'_>, usize),
) -> Result<Finish> {
    let (mut stages, mut removals) = (Vec::new(), Vec::new());
    if let Some(made) = from.checked_sub(1) {
        removals.push((
            made,
            Removals {
                args: function.removed_args.clone(),
                params: function.removed_params.clone(),
            },
        ));
    }
    let module = if from == 0 {
        match lit_lowered_body(ctx, (name, function), declarations, package.locate)? {
            Ok(module) => module,
            Err(finding) => return Ok(Finish::Found(finding)),
        }
    } else {
        // A clone's seed was exported after `lower-lit` ran on its
        // generator's module.
        let mut input = function.clone();
        // A seed's records of its generator's splices are read by no pass
        // before the next `mem-2-reg`, which drops them.
        input.fresh_splices.clear();
        trim_registers(&mut input);
        let program = MirProgram {
            functions: vec![(name.to_string(), input)],
            declarations: declarations.clone(),
            invariant_errors: Vec::new(),
        };
        import::import_program(ctx, &program, package.locate)?
    };
    let mut clone = None;
    // Whether a pass changed the body since the last stage recorded, and
    // whether that stage holds records of its splices, which the next
    // `mem-2-reg` drops, changing the body a caller reads.
    let (mut changed, mut recorded) = (true, false);
    for (stage, pass) in PIPELINE.iter().enumerate().skip(from) {
        let generators = StagedGenerators { package, stage };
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
                    let seed = export_body(ctx, &ExportContext::default(), made);
                    Operation::erase(made, ctx);
                    let (_, seed, _) = seed?;
                    clone = Some((stage, seed));
                }
                let (args, params) = body_removals(ctx, generator(ctx, module, name)?);
                removals.push((stage, Removals { args, params }));
            }
            PreElaborationPass::InlineParametric => {
                let mut run = inline_parametric(ctx, module, None, Some(seam))?;
                changed |= run.changed;
                if changed {
                    let mut body = exported(ctx, module, (name, declarations))?;
                    body.fresh_splices = run.fresh_registers.remove(name).unwrap_or_default();
                    recorded = !body.fresh_splices.is_empty();
                    if let Some(&count) = run.registers.get(name) {
                        body.n_regs = body.n_regs.max(count);
                    }
                    stages.push((stage, Some(body)));
                    changed = false;
                }
            }
        }
        if cfg!(debug_assertions) {
            let verified = verify_operation(module.get_operation(), ctx)
                .and_then(|()| verify_symbol_uses(ctx, module, &|_| None));
            if let Err(error) = verified {
                return Ok(Finish::Found(format!(
                    "after pre-elaboration pass `{}`: {}",
                    pass.name(),
                    error.disp(ctx)
                )));
            }
        }
    }
    if !changed && let Some((_, last)) = stages.last_mut() {
        *last = None;
    }
    let mut function = exported(ctx, module, (name, declarations))?;
    trim_registers(&mut function);
    Ok(Finish::Done(Box::new(FinishedPipeline {
        function,
        bodies: stages,
        removals,
        clone,
    })))
}

/// The body `name` of the package body's `module`, exported.
fn exported(
    ctx: &Context,
    module: ModuleOp,
    (name, declarations): (&str, &Declarations),
) -> Result<MirFunction> {
    let imported = declarations.imported.clone();
    let program = export_program(ctx, &ExportContext::default(), module, &|_| {
        imported.clone()
    })?;
    match program
        .functions
        .into_iter()
        .find(|(symbol, _)| symbol == name)
    {
        Some((_, function)) => Ok(function),
        None => input_err_noloc!("the package body's module exports no `{name}`"),
    }
}

/// The generator of the package body `name` in its `module`.
fn generator(ctx: &Context, module: ModuleOp, name: &str) -> Result<Ptr<Operation>> {
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        if Operation::is_op::<GeneratorOp>(op, ctx) && Signature::of(ctx, op)?.symbol == name {
            return Ok(op);
        }
    }
    input_err_noloc!("the package body's module holds no generator `{name}`")
}

/// The finding of the verifier over `module` after the step `step`, in
/// debug builds; none in release builds.
fn verified(ctx: &Context, module: ModuleOp, step: &str) -> Vec<String> {
    if !cfg!(debug_assertions) {
        return Vec::new();
    }
    verify_operation(module.get_operation(), ctx)
        .and_then(|()| verify_symbol_uses(ctx, module, &|_| None))
        .err()
        .map(|error| format!("after `{step}`: {}", error.disp(ctx)))
        .into_iter()
        .collect()
}

/// The body a refused finish leaves: as it came, with no stage.
fn unfinished(function: MirFunction) -> FinishedPipeline {
    FinishedPipeline {
        function,
        ..FinishedPipeline::default()
    }
}

/// Run `pass`, the pipeline's pass at `stage`, over `module`.
fn run_pass(
    ctx: &mut Context,
    module: ModuleOp,
    inputs: &PipelineInputs<'_>,
    stage: usize,
    pass: PreElaborationPass,
) -> Result<()> {
    let generators = inputs
        .package
        .map(|package| StagedGenerators { package, stage });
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

    #[test]
    fn a_package_cycle_walk_follows_the_destructor_a_drop_runs() {
        let input = include_str!(
            "../../../../tests/dialect_passes/check-lifetimes/destructor_closes_cycle.mlir"
        );
        let ctx = &mut Context::new();
        crate::register(ctx).expect("the dialects register");
        let module = crate::print::parse_module(ctx, input).expect("the case parses");
        let program = export_program(ctx, &ExportContext::default(), module, &|_| None)
            .expect("the case exports");
        let declarations = &program.declarations;
        let lowered = |name: &str| {
            program
                .functions
                .iter()
                .find(|(function, _)| function == name)
                .map(|(_, function)| function.clone())
                .expect("the case holds the function")
        };
        let deinit = "S.__deinit__".to_string();
        // `touch`'s lowered body names no destructor: its drop of `s` does.
        assert!(package_successors("touch", &lowered("touch"), declarations).contains(&deinit));
        assert!(
            package_successors(&deinit, &lowered(&deinit), declarations)
                .contains(&"touch".to_string())
        );
    }
}
