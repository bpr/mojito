//! The authoritative whole-program compiler pipeline.

use crate::backend::BackendKind;
use crate::checked::CheckedProgram;
use crate::checker::{CheckContext, InstalledInterfaces};
use crate::comptime::{ComptimeError, elaborate_prepared, prepare_importing};
use crate::ct::CtValue;
use crate::dialect::lowering_detail::PlacementFor;
use crate::dialect::transforms::finish::ConcretePipeline;
use crate::dialect::transforms::verify_parameters;
use crate::emit::{Declared, EmittedProgram, declare_program};
use crate::error::{OwnershipError, ParseError, TypeError};
use crate::mir::{MirDeclarations, MirProgram};
use crate::module::{
    LinkOptions, LinkedProgram, ModuleError, inject_prelude, inject_prelude_with_package,
    link_source_with_options, link_source_with_package, link_with_options, link_with_package,
};
use crate::native::elaborate::{Elaborated, Placing};
use crate::native::mono::{ElaborationCounts, MonoError, MonoErrorKind};
use crate::param_expr::fold::{CompileTimeDefines, with_compile_time_defines};
use crate::runtime::RuntimeError;
use crate::timing;
use crate::{Stmt, ast::StmtKind, parse};
use mojito_dialect::pliron::builtin::ops::ModuleOp;
use mojito_dialect::pliron::context::Context;
use mojito_dialect::pliron::op::Op;
use mojito_dialect::pliron::operation::verify_operation;
use mojito_dialect::pliron::printable::Printable;
use std::collections::BTreeSet;
use std::fmt;

use crate::locations::SourceTexts;
use crate::package::ImportedPackage;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
/// A program that has passed linking, comptime elaboration, semantic checking,
/// and ownership analysis and is therefore ready for any backend.
///
/// It holds the program's one module, as the check of lifetimes left it, its
/// destructors inserted. The first elaboration takes the module and runs the
/// passes left before the elaborator, and the elaborator, on it in place, as
/// upstream's pass manager runs over one module. A second one emits the
/// program again.
///
/// The MIR it answers is what a consumer inspects, no backend's input, each
/// form exported once, on first use: parametric MIR ([`Self::mir`]),
/// drop-elaborated MIR ([`Self::drop_elaborated_mir`], drops inserted,
/// lifetime-only markers erased, and the pre-elaboration pipeline run), and
/// the concrete program the elaborator builds ([`Self::concrete_mir`]).
#[derive(Debug)]
pub struct CompiledProgram {
    checked: CheckedProgram,
    declarations: MirDeclarations,
    /// The functions the emitter defined, in the module's order.
    functions: Vec<String>,
    /// The functions of [`Self::functions`] each emission unit defined, in
    /// unit order.
    units: Vec<std::ops::Range<usize>>,
    /// The module `check-lifetimes` left, until a consumer takes it
    /// ([`Self::checked_module`]).
    module: Mutex<Option<ProgramModule>>,
    /// The emitted program, exported.
    mir: OnceLock<MirProgram>,
    /// The program after drop elaboration and `lower-lit`, exported.
    lit_lowered: OnceLock<MirProgram>,
    elaborated: OnceLock<MirProgram>,
    /// With an imported package, the elaborated program with every package
    /// body joined to it.
    complete: OnceLock<MirProgram>,
    /// With an imported package, the elaborated program with the package
    /// bodies its elaboration reached joined to it.
    artifact: OnceLock<MirProgram>,
    concrete: OnceLock<Result<FinishedProgram, ElaborationFailure>>,
    /// The elaborator's output before its final passes, exported.
    staged: OnceLock<Result<FinishedProgram, ElaborationFailure>>,
    /// The native target the elaborator answers layout queries for.
    target: Option<crate::native::target::NativeTarget>,
    /// The compile-time defines the elaborator's `get_env` folds read.
    defines: CompileTimeDefines,
    /// The compiled package the program imports, whose bodies were checked
    /// and emitted when it was built.
    package: Option<Arc<ImportedPackage>>,
    /// Run the pre-elaboration pipeline over the program's own bodies, and
    /// the post-elaboration pipeline over the concrete program.
    pre_elaboration: bool,
    /// The symbols the compilation exports beside its entry roots.
    exports: Vec<String>,
    /// The texts its `kgen.source_loc` sites are placed against.
    sources: Arc<SourceTexts>,
}
impl CompiledProgram {
    /// The semantically checked program carried by this ownership-verified
    /// pipeline result. An imported package's bodies are not in it.
    pub const fn checked(&self) -> &CheckedProgram {
        &self.checked
    }

    /// The nonfatal diagnostics the check recorded, in source order; the
    /// program compiles and runs with them. An imported package's bodies
    /// were checked when the package was built, so theirs are not here.
    pub fn warnings(&self) -> &[mojito_checked::checked::Warning] {
        self.checked.warnings()
    }

    /// The program's declarations: built from the checked program before
    /// any body ([`crate::emit::declare_program`]), what the emitter lifts as
    /// it emits (nested `def`s, closure storages, compile-time expression
    /// functions) among them, and linked with an imported package's.
    pub const fn declarations(&self) -> &MirDeclarations {
        &self.declarations
    }

    /// Parametric MIR: the emitted `kgen.generator`s exported, no drop
    /// inserted, whose generic bodies still name their parameters and whose
    /// control flow is still structured. With an imported package it holds
    /// the program's own functions and declarations, with the package's
    /// declarations attached, each resolved the first time a lookup names
    /// it; the package's bodies stay in the package.
    pub fn mir(&self) -> &MirProgram {
        self.mir.get_or_init(|| {
            crate::emission::exported_program(&self.checked, self.declarations.clone())
        })
    }

    /// The names of the functions each emission unit
    /// ([`CheckedProgram::lowering_units`]) defined, in unit order: a
    /// function two units lift is the first one's.
    pub(crate) fn unit_functions(&self) -> impl Iterator<Item = Vec<String>> {
        self.units
            .iter()
            .map(|range| self.functions[range.clone()].to_vec())
    }

    /// The compiled package the program imports, if any.
    pub fn imported_package(&self) -> Option<&ImportedPackage> {
        self.package.as_deref()
    }

    /// The line and column the pin reports for `span`, against the texts
    /// the compilation read (`SourceTexts::locate`); `None` when no text
    /// holds it.
    pub fn source_point(&self, span: &crate::token::SourceSpan) -> Option<crate::mir::SourcePoint> {
        self.sources.locate(span)
    }

    /// The program's own MIR as the pre-elaboration pipeline reads it: its
    /// module after drop elaboration and `lower-lit`, which erases the
    /// lifetime-only markers and lowers its memory, exported
    /// ([`Self::lit_lowered_module`]). Each body counts the registers it
    /// names and no more. A refusal of a pass or of the export, or a
    /// verifier finding after a pass, leaves [`Self::mir`] with the finding
    /// in `invariant_errors`.
    pub fn lit_lowered_mir(&self) -> &MirProgram {
        self.lit_lowered.get_or_init(|| {
            let lowered = self
                .lit_lowered_module()
                .and_then(|program| program.exported());
            match lowered {
                Ok(mut program) => {
                    for (_, function) in &mut program.functions {
                        crate::mir::trim_registers(function);
                    }
                    program
                }
                Err(findings) => with_findings(self.mir(), findings),
            }
        })
    }

    /// The program's own drop-elaborated MIR, re-verified: its module after
    /// the pre-elaboration pipeline, exported ([`Self::elaborable_module`],
    /// [`Self::lit_lowered_mir`] with the pipeline off). It is the
    /// elaborator's input as a consumer inspects it, beside an imported
    /// package's bodies, which the same passes finish as each is
    /// materialized. Its bodies keep their structured control flow,
    /// as upstream's generators keep `hlcf`, through elaboration and the
    /// post-elaboration pipeline.
    /// Post-drop verification findings, a body's structured shape
    /// included, and a refusal of `lower-lit`, a pass of the pipeline, or
    /// the export, are folded into `invariant_errors`.
    pub fn elaborated_mir(&self) -> &MirProgram {
        self.elaborated.get_or_init(|| {
            let mut mir = if self.pre_elaboration {
                self.elaborable_module()
                    .and_then(|program| program.exported())
                    .unwrap_or_else(|findings| with_findings(self.mir(), findings))
            } else {
                self.lit_lowered_mir().clone()
            };
            let _verify = timing::span("mir.verify.post_drop");
            let findings = crate::mir::verify::verify(&mir);
            mir.invariant_errors.extend(findings);
            mir
        })
    }

    /// Drop-elaborated MIR: parametric MIR with drops inserted, the
    /// lifetime-only markers erased, and the pre-elaboration pipeline run,
    /// re-verified, its control flow still structured.
    /// It may still be generic. It is the whole program: an imported
    /// package's bodies, every one lowered, join [`Self::elaborated_mir`],
    /// so it serializes as one artifact.
    pub fn drop_elaborated_mir(&self) -> &MirProgram {
        let elaborated = self.elaborated_mir();
        let Some(package) = &self.package else {
            return elaborated;
        };
        self.complete.get_or_init(|| {
            let mut complete = elaborated.clone();
            match package.bodies.all() {
                Ok(bodies) => complete.functions.extend_from_slice(bodies),
                Err(errors) => complete.invariant_errors.extend_from_slice(errors),
            }
            // A `_REMOVED_ARG` clone a package body's finish made has no
            // record in the package: its declaration joins the program's.
            for (name, _) in &complete.functions[elaborated.functions.len()..] {
                if mojito_symbol::symbol::removed_argument_generator(name) != name
                    && let Some(declaration) = package.declarations.function(name)
                {
                    complete.declarations.functions.push(declaration.clone());
                }
            }
            complete.invariant_errors.extend(package.bodies.failures());
            // The artifact holds every body and materializes every
            // declaration, so its verdict is the whole package's.
            complete
                .invariant_errors
                .extend(package.declarations.failures());
            complete
        })
    }

    /// The concrete program as MIR: the elaborator's `kgen.func` ops,
    /// built from the entry roots ([`Self::elaborate_generators`]) and
    /// placed for the VM, with the rest of the pipeline run over them
    /// ([`finish_elaborated`]), exported. It is what `run` executes, read
    /// back as MIR for a consumer that inspects it; no backend reads it.
    ///
    /// # Errors
    ///
    /// A program whose own bodies failed verification is refused, and so is
    /// one whose elaboration reaches a package body that failed it, a
    /// package declaration that does not decode, or an instance the
    /// elaborator refuses.
    pub fn concrete_mir(&self) -> Result<&FinishedProgram, CompilerError> {
        self.concrete
            .get_or_init(|| {
                let finished = self.finished_program();
                self.count_elaboration(&finished);
                finished
            })
            .as_ref()
            .map_err(|failure| failure.clone().into())
    }

    /// The concrete program before the final passes of its pipeline
    /// ([`Self::concrete_pipeline`]): the elaborator's `kgen.func` ops as it
    /// builds them, unplaced, exported to MIR.
    ///
    /// It is the point between the two parts of the pipeline where the
    /// tests of each pass both MIR and the dialects hold compare the two
    /// copies.
    ///
    /// # Errors
    ///
    /// As [`Self::concrete_mir`].
    pub fn concrete_before_final_passes(&self) -> Result<&FinishedProgram, CompilerError> {
        self.staged
            .get_or_init(|| {
                let (ctx, elaborated) = self.elaborate_placed(None)?;
                Ok(exported(&ctx, elaborated)?)
            })
            .as_ref()
            .map_err(|failure| failure.clone().into())
    }

    /// The concrete program as `kgen.func` ops, with the context that holds
    /// them: the program's generators, elaborated in their own module from
    /// its entry roots as upstream's `ElaborateGenerators` elaborates them
    /// ([`crate::native::elaborate::elaborate_module`]), the package bodies
    /// it reaches imported as it reaches them.
    ///
    /// It is where the lowering through the dialects starts, and runs the
    /// rest of the pipeline ([`Self::concrete_pipeline`]) over the module
    /// itself.
    ///
    /// # Errors
    ///
    /// When a pass before the elaborator refuses the program's own bodies,
    /// and when it does not elaborate or the elaborator refuses an instance
    /// ([`crate::native::elaborate::Elaborated::whole`]).
    pub fn elaborate_generators(&self) -> Result<(Context, Elaborated), CompilerError> {
        Ok(self.elaborate_placed(None)?)
    }

    /// [`Self::elaborate_generators`], each generator placed for the
    /// lowering by `place` before it is elaborated: the lowering's own
    /// placement of a span, the compile's sources indexed
    /// (`backend::pliron::SourceLines`), so the lowering places only what
    /// elaboration made.
    ///
    /// # Errors
    ///
    /// As [`Self::elaborate_generators`].
    pub fn elaborate_generators_placed(
        &self,
        place: &Placing<'_>,
    ) -> Result<(Context, Elaborated), CompilerError> {
        Ok(self.elaborate_placed(Some((place, PlacementFor::Lowering)))?)
    }

    /// [`Self::elaborate_generators`], each generator placed for the reader
    /// `place` names, when given.
    fn elaborate_placed(
        &self,
        place: Option<(&Placing<'_>, PlacementFor)>,
    ) -> Result<(Context, Elaborated), ElaborationFailure> {
        let ProgramModule { mut ctx, module } = self
            .elaborable_module()
            .map_err(ElaborationFailure::Verify)?;
        let findings = debug_verified(&ctx, module);
        if !findings.is_empty() {
            return Err(ElaborationFailure::Verify(findings));
        }
        let declarations = crate::dialect::export::export_declarations(
            &ctx,
            &crate::dialect::types::ExportContext::default(),
            module,
            &|_| None,
        )
        .map_err(|error| {
            ElaborationFailure::Verify(vec![format!(
                "the module's declarations do not read: {}",
                error.disp(&ctx)
            )])
        })?;
        let entries = crate::dialect::kgen::module::entry_roots(&ctx, module);
        let _elaborate = timing::span("elaborate");
        let elaborated = with_compile_time_defines(&self.defines, || {
            crate::native::elaborate::elaborate_module(
                &mut ctx,
                &|span| self.source_point(span),
                place,
                (module, &declarations),
                self.package.as_deref().map(|package| &package.bodies),
                &entries,
                crate::native::elaborate::ElaboratorOptions {
                    target: self.target.as_ref(),
                    optimize_interpreter: self.concrete_pipeline() == ConcretePipeline::Mandatory,
                },
            )
        })
        .and_then(Elaborated::whole)?;
        Ok((ctx, elaborated))
    }

    /// The program's module at `stage`, with the context that holds it: the
    /// ops a pass or a backend reads there, never exported. The module
    /// before the check of lifetimes is [`Compiler::import_source`]'s.
    ///
    /// # Errors
    ///
    /// A refusal of a pass up to `stage`, or the verifier's findings after
    /// one; at [`ModuleStage::Concrete`], as [`Self::concrete_mir`].
    pub fn module_at(&self, stage: ModuleStage) -> Result<(Context, ModuleOp), CompilerError> {
        let ProgramModule { ctx, module } = match stage {
            ModuleStage::Lifetimes => self.checked_module().map_err(CompilerError::Verify)?,
            ModuleStage::Elaborable => self.elaborable_module().map_err(CompilerError::Verify)?,
            ModuleStage::Concrete => {
                let (ctx, elaborated) = self.finished_module()?;
                ProgramModule {
                    ctx,
                    module: elaborated.module,
                }
            }
        };
        Ok((ctx, module))
    }

    /// The pipeline this program's concrete MIR runs through.
    pub const fn concrete_pipeline(&self) -> ConcretePipeline {
        if self.pre_elaboration {
            ConcretePipeline::Optimizing
        } else {
            ConcretePipeline::Mandatory
        }
    }

    /// The symbols the compilation exports beside its entry roots.
    pub fn exports(&self) -> &[String] {
        &self.exports
    }

    /// The program an artifact holds: [`Self::elaborated_mir`] with the
    /// imported package bodies its elaboration reached joined to it, as a
    /// linked executable holds only what its entry points reach. Elaborating
    /// it from its entry roots looks up no other package body
    /// ([`FinishedProgram::imported`]).
    ///
    /// # Errors
    ///
    /// When the program does not elaborate ([`Self::concrete_mir`]).
    pub fn artifact_mir(&self) -> Result<&MirProgram, CompilerError> {
        let concrete = self.concrete_mir()?;
        let Some(package) = &self.package else {
            return Ok(self.elaborated_mir());
        };
        Ok(self.artifact.get_or_init(|| {
            let mut artifact = self.elaborated_mir().clone();
            for name in &concrete.imported {
                match package.bodies.export(name) {
                    Ok(Some(function)) => artifact.functions.push((name.clone(), function)),
                    Ok(None) => {}
                    Err(error) => artifact.invariant_errors.push(error),
                }
                // A `_REMOVED_ARG` clone a package body's finish made has
                // no record in the package: its declaration goes with it.
                if mojito_symbol::symbol::removed_argument_generator(name) != name
                    && let Some(declaration) = package.declarations.function(name)
                {
                    artifact.declarations.functions.push(declaration.clone());
                }
                artifact
                    .invariant_errors
                    .extend(package.bodies.findings(name));
            }
            // An own body no entry reaches still names the clones it
            // calls, whose generators the elaboration never asked for.
            let called: BTreeSet<&str> = artifact
                .functions
                .iter()
                .flat_map(|(_, function)| crate::mir::nested_instructions(&function.body))
                .filter_map(crate::mir::direct_call_target)
                .filter(|name| {
                    mojito_symbol::symbol::removed_argument_generator(name) != *name
                        && !artifact
                            .declarations
                            .functions
                            .iter()
                            .any(|declaration| declaration.lowered_name == **name)
                })
                .collect();
            let clones: Vec<_> = called
                .into_iter()
                .filter_map(|name| package.declarations.function(name).cloned())
                .collect();
            artifact.declarations.functions.extend(clones);
            // The artifact materializes every declaration, so its verdict
            // is the whole package's.
            artifact
                .invariant_errors
                .extend(package.declarations.failures());
            artifact
        }))
    }

    /// Emit this program's artifact ([`Self::artifact_mir`]) as text: the
    /// dialects' module of its generators and declarations, which `exec`
    /// runs ([`crate::dialect::artifact::write_artifact`]).
    ///
    /// # Errors
    ///
    /// When the program does not elaborate, or its artifact does not
    /// verify or has no module.
    pub fn emit_mir(&self) -> Result<String, CompilerError> {
        let artifact = self.artifact_mir()?;
        if !artifact.invariant_errors.is_empty() {
            return Err(CompilerError::Verify(artifact.invariant_errors.clone()));
        }
        crate::dialect::artifact::write_artifact(artifact, &|span| self.source_point(span))
            .map_err(|error| CompilerError::Verify(vec![error.to_string()]))
    }

    /// This program as the emitter built it ([`Self::mir`]), as text: the
    /// dialects' module `lower-semantic-cf` and `check-lifetimes` read, its
    /// bodies keeping their slots, holding no drop, after upstream's
    /// `kgen-translate -import-mojo`. It is no artifact, so `exec` refuses
    /// it ([`crate::dialect::artifact::write_module`]).
    ///
    /// # Errors
    ///
    /// When the module does not import or verify.
    pub fn import_mojo(&self) -> Result<String, CompilerError> {
        crate::dialect::artifact::write_module(self.mir(), &|span| self.source_point(span))
            .map_err(|error| CompilerError::Verify(vec![error.to_string()]))
    }

    /// The program's module as `check-lifetimes` leaves it, its ownership
    /// checked and its destructors inserted: the one the compile checked,
    /// the first time, and the program emitted and checked again after.
    fn checked_module(&self) -> Result<ProgramModule, Vec<String>> {
        let held = self
            .module
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        held.map_or_else(
            || {
                emit_and_check(&self.checked, &self.declarations, &self.sources)
                    .map(|(program, _)| program)
                    .map_err(|error| match error {
                        CompilerError::Verify(findings) => findings,
                        error => vec![error.to_string()],
                    })
            },
            Ok,
        )
    }

    /// [`Self::checked_module`] after `lower-lit`
    /// ([`crate::dialect::transforms::pre_elaboration::lower_lit_module`]).
    ///
    /// # Errors
    ///
    /// Its refusal, or the verifier's finding after it.
    fn lit_lowered_module(&self) -> Result<ProgramModule, Vec<String>> {
        let ProgramModule { mut ctx, module } = self.checked_module()?;
        let findings = crate::dialect::transforms::pre_elaboration::lower_lit_module(
            &mut ctx,
            module,
            &self.declarations,
        )
        .map_err(|error| vec![format!("`lower-lit` refused: {}", error.disp(&ctx))])?;
        if findings.is_empty() {
            Ok(ProgramModule { ctx, module })
        } else {
            Err(findings)
        }
    }

    /// The program's module as the elaborator reads it: after the
    /// pre-elaboration pipeline, which runs on the module `lower-lit` left
    /// and reads a package callee's body across the package seam, or as
    /// `lower-lit` left it with the pipeline off.
    ///
    /// # Errors
    ///
    /// A refusal of `lower-lit` or of a pass, or the verifier's findings
    /// after one, naming it.
    fn elaborable_module(&self) -> Result<ProgramModule, Vec<String>> {
        use crate::dialect::transforms::pre_elaboration::{PipelineInputs, run_pipeline};
        let ProgramModule { mut ctx, module } = self.lit_lowered_module()?;
        if self.pre_elaboration {
            let _passes = timing::span("pre_elaboration");
            let inputs = PipelineInputs {
                exports: &self.exports,
                package: self.package.as_deref().map(|package| &package.bodies),
            };
            let findings = run_pipeline(&mut ctx, module, &inputs)
                .map_err(|error| vec![error.disp(&ctx).to_string()])?;
            if !findings.is_empty() {
                return Err(findings);
            }
        }
        Ok(ProgramModule { ctx, module })
    }

    /// The program elaborated as `run` runs it, its module finished.
    fn finished_module(&self) -> Result<(Context, Elaborated), ElaborationFailure> {
        let locate = |span: &crate::token::SourceSpan| self.source_point(span);
        let (mut ctx, elaborated) =
            self.elaborate_placed(Some((&locate, PlacementFor::Interpreter)))?;
        let roots: Vec<String> = self
            .exports
            .iter()
            .chain(elaborated.entries.values())
            .cloned()
            .collect();
        finish_elaborated(
            &mut ctx,
            elaborated.module,
            &roots,
            self.concrete_pipeline(),
            &locate,
        )?;
        Ok((ctx, elaborated))
    }

    /// [`Self::finished_module`], exported ([`Self::concrete_mir`]).
    fn finished_program(&self) -> Result<FinishedProgram, ElaborationFailure> {
        let (ctx, elaborated) = self.finished_module()?;
        Ok(exported(&ctx, elaborated)?)
    }

    /// Record what the elaboration of `concrete` multiplied and what it
    /// read from the imported package.
    fn count_elaboration(&self, concrete: &Result<FinishedProgram, ElaborationFailure>) {
        if let Ok(concrete) = concrete {
            timing::count(
                "concrete_functions",
                concrete.program.functions.len() as u64,
            );
            let counts = &concrete.counts;
            timing::count("concrete_instructions", counts.concrete_instructions as u64);
            timing::count("generators", counts.generators.len() as u64);
            timing::count("generator_instances", counts.generator_instances() as u64);
            timing::count(
                "generator_instructions",
                counts.generator_instructions() as u64,
            );
            timing::count(
                "generator_instance_instructions",
                counts.generator_instance_instructions() as u64,
            );
            timing::count("concrete_blocks", counts.concrete_blocks as u64);
            timing::count("generator_blocks", counts.generator_blocks() as u64);
            timing::count(
                "generator_instance_blocks",
                counts.generator_instance_blocks() as u64,
            );
            for row in &counts.generators {
                timing::note("generator", || {
                    format!(
                        "{} {} {} {}",
                        row.template,
                        row.instances,
                        row.template_instructions,
                        row.instance_instructions
                    )
                });
            }
        }
        if let Some(package) = &self.package {
            timing::count(
                "package_bodies_decoded",
                package.bodies.materialized() as u64,
            );
            timing::count(
                "package_units_lowered",
                package.bodies.units_lowered() as u64,
            );
            timing::count(
                "package_declarations_decoded",
                package.declarations.decoded() as u64,
            );
        }
    }
}

/// A point of the pipeline [`CompiledProgram::module_at`] answers the
/// program's module at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleStage {
    /// After `check-lifetimes`: ownership checked and destructors inserted,
    /// the bodies keeping their slots.
    Lifetimes,
    /// After `lower-lit` and the pre-elaboration pipeline, as the elaborator
    /// reads it.
    Elaborable,
    /// The elaborator's `kgen.func` ops, placed for the VM and finished, as
    /// `run` executes them.
    Concrete,
}

/// The concrete program the elaborator builds and the rest of the pipeline
/// finishes, exported to MIR ([`CompiledProgram::concrete_mir`]), with the
/// concrete identity of every entry root.
#[derive(Debug, Clone)]
pub struct FinishedProgram {
    pub program: MirProgram,
    /// The instance each entry root names.
    pub entries: std::collections::HashMap<String, String>,
    /// What the elaboration multiplied, counted over [`Self::program`].
    pub counts: ElaborationCounts,
    /// Every imported package function the elaboration looked up, in
    /// package order.
    pub imported: Vec<String>,
    /// The standard output the elaboration's compile-time applications
    /// wrote, in the order they ran.
    pub compile_time_output: String,
    /// The standard error the compile-time applications wrote.
    pub compile_time_stderr: String,
}
/// A program checked against its imports and lowered no further, as
/// [`Compiler::check_source`] leaves it.
#[derive(Debug)]
pub struct CheckedSource {
    own: Vec<Stmt>,
    checked: CheckedProgram,
}
impl CheckedSource {
    /// The checked program.
    #[must_use]
    pub const fn checked(&self) -> &CheckedProgram {
        &self.checked
    }
    /// The checked program, by value.
    #[must_use]
    pub fn into_checked(self) -> CheckedProgram {
        self.checked
    }
    /// The program's own statements as the check saw them, elaborated; an
    /// imported package's declarations are not among them.
    #[must_use]
    pub fn statements(&self) -> &[Stmt] {
        &self.own
    }
}

#[derive(Debug, Clone)]
/// Observable result of executing a compiled program.
pub struct Execution {
    /// Captured standard output.
    pub output: String,
    /// Captured standard error.
    pub stderr: String,
    /// Final named module-scope values exposed by the backend for inspection.
    pub bindings: Vec<(String, CtValue)>,
    /// What the elaboration's compile-time applications wrote to standard
    /// output, which `mojo run` prints before the program's own.
    pub compile_time_output: String,
    /// What they wrote to standard error.
    pub compile_time_stderr: String,
}
/// A failed execution: the error, the standard output and standard error
/// the program wrote before it stopped, and what the elaboration's
/// compile-time applications wrote, when it got that far.
#[derive(Debug)]
pub struct ExecutionFailure {
    pub error: CompilerError,
    pub output: String,
    pub stderr: String,
    pub compile_time_output: String,
    pub compile_time_stderr: String,
}

/// The stage at which the authoritative pipeline stopped.
#[derive(Debug)]
pub enum CompilerError {
    Module(ModuleError),
    Parse(ParseError),
    Comptime(ComptimeError),
    Type(TypeError),
    Ownership(OwnershipError),
    /// Typed-MIR semantic verification findings — compiler invariant
    /// violations, never user errors: the checker accepted the program, so an
    /// entry here means the emitter produced metadata the backend must refuse.
    Verify(Vec<String>),
    /// The elaborator refused to instantiate a body the entry roots reach.
    Elaborate(MonoError),
    Runtime(RuntimeError),
}
impl fmt::Display for CompilerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Module(error) => error.fmt(f),
            Self::Parse(error) => error.fmt(f),
            Self::Comptime(error) => error.fmt(f),
            Self::Type(error) => error.fmt(f),
            Self::Ownership(error) => error.fmt(f),
            Self::Verify(findings) => {
                write!(f, "invalid checked program: {}", findings.join("; "))
            }
            Self::Elaborate(error) => write!(f, "Elaboration error: {error}"),
            Self::Runtime(error) => error.fmt(f),
        }
    }
}
impl std::error::Error for CompilerError {}
/// Owns stage ordering and backend selection for normal whole-program use.
#[derive(Debug, Clone)]
pub struct Compiler {
    link_options: LinkOptions,
    backend: BackendKind,
    allow_executable_module_scope: bool,
    /// Carry an unchanged body's facts from one checker pass to the next
    /// instead of inferring it again. `None` defers to the
    /// `MOJITO_BODY_FACT_REUSE` environment variable (`0` disables).
    body_fact_reuse: Option<bool>,
    /// The native target the elaborator answers layout queries for: the
    /// `--target`/`--target-cpu`/`--target-features` of a native compile or
    /// a run, otherwise the host with the host CPU. `None` on a host
    /// with no native target, where a program that asks a layout fails.
    target: Option<crate::native::target::NativeTarget>,
    /// The compile-time defines (`-D NAME[=VALUE]`) every `get_env` fold
    /// reads, the checker's and the elaborator's alike. The bundled
    /// library's package is built without them, as upstream's
    /// `std.mojopkg` is, and its bodies fold them when elaborated.
    defines: CompileTimeDefines,
    /// Import the bundled library's compiled package instead of checking
    /// its bodies again. `None` defers to the `MOJITO_STD_PACKAGE`
    /// environment variable (`0` compiles the library from source, a
    /// development build's seam an installed compiler refuses).
    std_package: Option<bool>,
    /// Run the pre-elaboration pipeline between drop elaboration and the
    /// elaborator. `None` defers to the `MOJITO_PRE_ELABORATION`
    /// environment variable (`0` disables).
    pre_elaboration: Option<bool>,
    /// The functions the compilation exports by name beside its entry
    /// roots, which `eliminate-dead-symbols` keeps, as upstream keeps its
    /// `export` symbols: a native entry a caller compiles from
    /// [`CompiledProgram::drop_elaborated_mir`].
    exports: Vec<String>,
}
/// Reject runtime statements at module scope, matching Mojo's source rules.
/// Declarations, imports, compile-time constants, and `pass` are permitted.
pub fn validate_module_scope(stmts: &[Stmt]) -> Result<(), TypeError> {
    for stmt in stmts {
        let statement = match &stmt.kind {
            StmtKind::Def { .. }
            | StmtKind::Struct { .. }
            | StmtKind::Trait { .. }
            | StmtKind::Comptime { .. }
            | StmtKind::Import { .. }
            | StmtKind::FromImport { .. }
            | StmtKind::Pass => continue,
            StmtKind::Scope(body) => {
                validate_module_scope(body)?;
                continue;
            }
            StmtKind::VarDecl { .. } => "variable declaration",
            StmtKind::RefDecl { .. } => "reference declaration",
            StmtKind::Assign { .. } | StmtKind::SetPlace { .. } => "assignment",
            StmtKind::AugAssign { .. } => "augmented assignment",
            StmtKind::Destructure { .. } => "unpacking assignment",
            StmtKind::Match { .. } => "match statement",
            StmtKind::ComptimeIf { .. }
            | StmtKind::ComptimeFor { .. }
            | StmtKind::ComptimeAssert { .. }
            | StmtKind::ComptimeMatch { .. } => "unelaborated compile-time statement",
            StmtKind::If { .. } => "if statement",
            StmtKind::Guard { .. } => "guard statement",
            StmtKind::Unreachable { .. } => "unreachable marker",
            StmtKind::While { .. } => "while statement",
            StmtKind::For { .. } => "for statement",
            StmtKind::Return(_) => "return statement",
            StmtKind::Raise(_) => "raise statement",
            StmtKind::Assert { .. } => "assert statement",
            StmtKind::With { .. } => "with statement",
            StmtKind::Try { .. } => "try statement",
            StmtKind::Break => "break statement",
            StmtKind::Continue => "continue statement",
            StmtKind::Expr(_) => "expression statement",
        };
        return Err(TypeError::InvalidModuleScope(statement.to_string()));
    }
    Ok(())
}
impl Compiler {
    /// Construct a compiler with explicit module-link and backend policy.
    #[must_use]
    pub fn new(link_options: LinkOptions, backend: BackendKind) -> Self {
        Self {
            link_options,
            backend,
            allow_executable_module_scope: false,
            body_fact_reuse: None,
            std_package: None,
            pre_elaboration: None,
            exports: Vec::new(),
            target: crate::native::target::NativeTarget::host(),
            defines: CompileTimeDefines::default(),
        }
    }
    /// Elaborate for `target` instead of the host.
    #[must_use]
    pub fn with_target(mut self, target: crate::native::target::NativeTarget) -> Self {
        self.target = Some(target);
        self
    }
    /// Compile with the compile-time defines `defines` (`mojo -D
    /// NAME=VALUE`), each a name and its value; `-D NAME` alone defines
    /// `NAME` as the empty string. A later definition of a name replaces an
    /// earlier one.
    #[must_use]
    pub fn with_defines<N: Into<String>, V: Into<String>>(
        mut self,
        defines: impl IntoIterator<Item = (N, V)>,
    ) -> Self {
        let table = Arc::make_mut(&mut self.defines);
        table.extend(
            defines
                .into_iter()
                .map(|(name, value)| (name.into(), value.into())),
        );
        self
    }
    /// Turn body-fact carry-over on or off, whatever the environment says:
    /// off, every checker pass infers every body.
    #[must_use]
    pub const fn with_body_fact_reuse(mut self, reuse: bool) -> Self {
        self.body_fact_reuse = Some(reuse);
        self
    }
    /// Import the bundled library's compiled package, or compile the
    /// library from source, whatever the environment says; an installed
    /// compiler, which has no library source, refuses the second.
    #[must_use]
    pub const fn with_std_package(mut self, import: bool) -> Self {
        self.std_package = Some(import);
        self
    }
    /// Run the pre- and post-elaboration pipelines, or skip them, whatever
    /// the environment says: off, the elaborator reads bodies as drop
    /// elaboration leaves them, and the backends read its output as it
    /// emits it.
    #[must_use]
    pub const fn with_pre_elaboration(mut self, run: bool) -> Self {
        self.pre_elaboration = Some(run);
        self
    }
    /// Export the functions `names` beside the entry roots, so the
    /// pre-elaboration pipeline keeps them for a caller that compiles them
    /// by name.
    #[must_use]
    pub fn with_exports<S: Into<String>>(mut self, names: impl IntoIterator<Item = S>) -> Self {
        self.exports = names.into_iter().map(Into::into).collect();
        self
    }
    /// Permit executable module-scope statements for isolated compiler tests.
    /// This accepts a non-Mojo snippet dialect and must not be used by the CLI or
    /// by conformance tests.
    #[must_use]
    pub const fn with_snippet_module_scope(mut self) -> Self {
        self.allow_executable_module_scope = true;
        self
    }
    /// Link and compile a source entry path through ownership verification.
    pub fn compile_path(&self, entry: &Path) -> Result<CompiledProgram, CompilerError> {
        self.compile_linking(SourceTexts::default(), |package| match package {
            Some(package) => link_with_package(entry, self.link_options.clone(), &package.modules),
            None => link_with_options(entry, self.link_options.clone()).map(from_source),
        })
    }
    /// Link in-memory source as `entry` and compile it through ownership
    /// verification.
    pub fn compile_source(
        &self,
        source: &str,
        entry: &Path,
    ) -> Result<CompiledProgram, CompilerError> {
        let sources = SourceTexts::with_entry(entry.display().to_string(), source);
        self.compile_linking(sources, |package| match package {
            Some(package) => {
                link_source_with_package(source, entry, self.link_options.clone(), &package.modules)
            }
            None => {
                link_source_with_options(source, entry, self.link_options.clone()).map(from_source)
            }
        })
    }
    /// Compile source without a module base, as used for standard input.
    pub fn compile_unlinked(&self, source: &str) -> Result<CompiledProgram, CompilerError> {
        let parsed = parse(source).map_err(CompilerError::Parse)?;
        self.compile_linking(SourceTexts::default(), |package| match package {
            Some(package) => inject_prelude_with_package(
                parsed.clone(),
                LinkOptions::default(),
                &package.modules,
            ),
            None => inject_prelude(parsed.clone()).map(from_source),
        })
    }
    /// Link in-memory source as `entry` and check it, importing the bundled
    /// library's package when there is one: the program is checked against
    /// the package's installed declaration interfaces, as upstream checks a
    /// module against an imported package, and nothing is emitted.
    pub fn check_source(&self, source: &str, entry: &Path) -> Result<CheckedSource, CompilerError> {
        let FrontEnd { own, checked, .. } = self.check_linking(source, entry)?;
        Ok(CheckedSource { own, checked })
    }
    /// Link in-memory source as `entry`, check it as [`Self::check_source`]
    /// does, and emit it: the module `lower-semantic-cf` and
    /// `check-lifetimes` read, verified, with the context that holds it, as
    /// upstream's `kgen-translate -import-mojo` builds it. Its ownership is
    /// not checked, so a program the check refuses still has one.
    ///
    /// # Errors
    ///
    /// As [`Self::check_source`], and as [`CompilerError::Verify`] a
    /// declaration or a body that was not emitted, or the verifier's
    /// finding.
    pub fn import_source(
        &self,
        source: &str,
        entry: &Path,
    ) -> Result<(Context, ModuleOp), CompilerError> {
        let sources = SourceTexts::with_entry(entry.display().to_string(), source);
        let FrontEnd {
            checked, package, ..
        } = self.check_linking(source, entry)?;
        let declarations = declare_importing(&checked, package.as_deref())?;
        let mut ctx = Context::new();
        let EmittedProgram { module, .. } =
            crate::emission::emit_declared_program(&mut ctx, &checked, &declarations, &|span| {
                sources.locate(span)
            })
            .map_err(CompilerError::Verify)?;
        verify_operation(module.get_operation(), &ctx).map_err(|error| {
            CompilerError::Verify(vec![format!(
                "the emitted module does not verify: {}",
                error.disp(&ctx)
            )])
        })?;
        Ok((ctx, module))
    }
    /// Elaborate, check, verify, and ownership-verify an already linked
    /// statement set, whose one module, emitted and checked here, artifact
    /// emission and backend execution run on.
    ///
    /// `linked` is a source link, whose library declarations are as their
    /// source spells them, so the program compiles with the library from
    /// source: only a link that read the package's module records
    /// ([`Self::compile_path`] and its siblings) imports it.
    pub fn compile_linked(&self, linked: &[Stmt]) -> Result<CompiledProgram, CompilerError> {
        let sources = SourceTexts::default();
        self.compile_importing(linked, None, sources, &mut CheckContext::new())
    }

    /// Compile `linked` from source, with what a package built from it
    /// exports.
    pub(crate) fn compile_for_package(
        &self,
        linked: &[Stmt],
    ) -> Result<(CompiledProgram, crate::checker::InterfaceExport), CompilerError> {
        let mut context = CheckContext::new();
        context.record_interfaces();
        let program = self.compile_importing(linked, None, SourceTexts::default(), &mut context)?;
        let interfaces = context
            .take_interfaces()
            .map_err(|error| CompilerError::Verify(vec![error]))?;
        Ok((program, interfaces))
    }

    /// The bundled library's compiled package, when this compiler imports
    /// it; an installed compiler's missing or unreadable package is an
    /// error, as is an installed compiler told not to import it.
    fn std_package(&self) -> Result<Option<Arc<ImportedPackage>>, CompilerError> {
        let imports = self.std_package.unwrap_or_else(|| {
            std::env::var_os("MOJITO_STD_PACKAGE").is_none_or(|value| value != "0")
        });
        if !imports {
            return match crate::module::installed_prefix() {
                Some(prefix) => Err(CompilerError::Module(ModuleError::InstalledPackage {
                    path: crate::package::installed_package(&prefix),
                    reason: crate::package::NO_LIBRARY_SOURCE.to_string(),
                })),
                None => Ok(None),
            };
        }
        crate::package::bundled_std_package(self.pre_elaboration()).map_err(CompilerError::Module)
    }

    /// Whether the pre- and post-elaboration pipelines run.
    fn pre_elaboration(&self) -> bool {
        self.pre_elaboration.unwrap_or_else(|| {
            std::env::var_os("MOJITO_PRE_ELABORATION").is_none_or(|value| value != "0")
        })
    }

    /// Link with `link` and compile the result, its sites placed against
    /// `sources`, importing the bundled
    /// library's package when there is one, so the link reads each library
    /// module from its record, as upstream's importer reads `std.mojoc`: a
    /// program that cannot link against the package is an error, never a
    /// compile of the library's source.
    fn compile_linking(
        &self,
        sources: SourceTexts,
        link: impl Fn(Option<&ImportedPackage>) -> Result<LinkedProgram, ModuleError>,
    ) -> Result<CompiledProgram, CompilerError> {
        let (statements, package) = self.link_importing(link)?;
        self.compile_importing(&statements, package, sources, &mut CheckContext::new())
    }

    /// Link in-memory source as `entry` and check it, importing the bundled
    /// library's package when there is one.
    fn check_linking(&self, source: &str, entry: &Path) -> Result<FrontEnd, CompilerError> {
        let (statements, package) = self.link_importing(|package| match package {
            Some(package) => {
                link_source_with_package(source, entry, self.link_options.clone(), &package.modules)
            }
            None => {
                link_source_with_options(source, entry, self.link_options.clone()).map(from_source)
            }
        })?;
        self.check_importing(&statements, package, &mut CheckContext::new())
    }

    /// Link with `link`, importing the bundled library's package when there
    /// is one: the linked program's own statements, and the package with the
    /// declaration interfaces of the modules the link read from its records.
    fn link_importing(
        &self,
        link: impl Fn(Option<&ImportedPackage>) -> Result<LinkedProgram, ModuleError>,
    ) -> Result<LinkedImport, CompilerError> {
        let package = self.std_package()?;
        let linked = link(package.as_deref()).map_err(CompilerError::Module)?;
        Ok((
            linked.statements,
            package.map(|package| importing(package, &linked.packaged)),
        ))
    }

    /// Compile `linked`, importing `package` when there is one: the
    /// package's installed declaration interfaces are read beside the
    /// program's own statements, which are all `linked` holds, and only the
    /// program's own are prepared, elaborated, and checked. Its sites are
    /// placed against `sources`.
    fn compile_importing(
        &self,
        linked: &[Stmt],
        package: Option<(Arc<ImportedPackage>, InstalledInterfaces)>,
        sources: SourceTexts,
        context: &mut CheckContext,
    ) -> Result<CompiledProgram, CompilerError> {
        let _compile = timing::span("compile");
        let FrontEnd {
            checked, package, ..
        } = self.check_importing(linked, package, context)?;
        let declarations = declare_importing(&checked, package.as_deref())?;
        let (
            module,
            EmittedProgram {
                functions, units, ..
            },
        ) = emit_and_check(&checked, &declarations, &sources)?;
        timing::count("mir_functions", functions.len() as u64);
        let param_stats = context.param_context().stats();
        timing::count("param_expr.interned", param_stats.interned);
        timing::count("param_expr.intern_hits", param_stats.hits);
        timing::count("types.interned", param_stats.types_interned);
        timing::count("types.intern_hits", param_stats.type_hits);
        timing::count("param_expr.constant_folds", param_stats.constant_folds);
        timing::count("param_expr.replacements", param_stats.replacements);
        timing::count("param_expr.contexts", param_stats.contexts);
        if let Some(package) = &package {
            let shared: Vec<String> = functions
                .iter()
                .filter(|name| package.bodies.contains(name))
                .map(|name| format!("`{name}` is defined by the program and by its package"))
                .collect();
            if !shared.is_empty() {
                return Err(CompilerError::Verify(shared));
            }
        }
        Ok(CompiledProgram {
            checked,
            declarations,
            functions,
            units,
            module: Mutex::new(Some(module)),
            mir: OnceLock::new(),
            lit_lowered: OnceLock::new(),
            elaborated: OnceLock::new(),
            complete: OnceLock::new(),
            artifact: OnceLock::new(),
            concrete: OnceLock::new(),
            staged: OnceLock::new(),
            target: self.target.clone(),
            defines: Arc::clone(&self.defines),
            package,
            pre_elaboration: self.pre_elaboration(),
            exports: self.exports.clone(),
            sources: Arc::new(sources),
        })
    }

    /// Prepare, elaborate, and check `linked` against `package`'s installed
    /// declaration interfaces when there is one, as upstream checks a module
    /// against an imported package: the front half every package-importing
    /// entry point shares, which emits nothing.
    fn check_importing(
        &self,
        linked: &[Stmt],
        package: Option<(Arc<ImportedPackage>, InstalledInterfaces)>,
        context: &mut CheckContext,
    ) -> Result<FrontEnd, CompilerError> {
        with_compile_time_defines(&self.defines, || {
            self.check_importing_with_defines(linked, package, context)
        })
    }

    /// [`Self::check_importing`] with the compilation's compile-time
    /// defines installed.
    fn check_importing_with_defines(
        &self,
        linked: &[Stmt],
        package: Option<(Arc<ImportedPackage>, InstalledInterfaces)>,
        context: &mut CheckContext,
    ) -> Result<FrontEnd, CompilerError> {
        if let Some((_, installed)) = &package {
            context.install(installed.clone());
        }
        let prepared = {
            let _prepare = timing::span("prepare");
            prepare_importing(
                linked.to_vec(),
                package.as_ref().map(|(_, installed)| installed),
            )
            .map_err(CompilerError::Comptime)?
        };
        context.set_body_fact_reuse(self.body_fact_reuse.unwrap_or_else(|| {
            std::env::var_os("MOJITO_BODY_FACT_REUSE").is_none_or(|value| value != "0")
        }));
        // One elaboration and one check: every body is checked once with
        // every `comptime if` arm and `comptime for` body open and its
        // binders symbolic, and the elaborator below MIR decides, unrolls,
        // and finds the instances the entries reach.
        let own = {
            let _elaborate = timing::span("elaborate");
            elaborate_prepared(&prepared).map_err(CompilerError::Comptime)?
        };
        if !self.allow_executable_module_scope {
            validate_module_scope(&own).map_err(CompilerError::Type)?;
        }
        let (package, installed): (Option<_>, Option<_>) = package.unzip();
        let checked = {
            let _check = timing::span("check");
            crate::checker::check_program_in(&own, context)
        };
        // A package declaration whose record does not decode is missing from
        // every lookup, so its failure outranks the check's verdict.
        if let Some(installed) = &installed {
            timing::count("package.interfaces_decoded", installed.decoded() as u64);
            let failures = installed.failures();
            if !failures.is_empty() {
                return Err(CompilerError::Verify(failures));
            }
        }
        let checked = checked.map_err(CompilerError::Type)?;
        Ok(FrontEnd {
            own,
            checked,
            package,
        })
    }

    /// Execute an ownership-verified program using the configured backend.
    pub fn execute(&self, program: &CompiledProgram) -> Result<Execution, CompilerError> {
        self.execute_keeping_output(program)
            .map_err(|failure| failure.error)
    }
    /// Execute as [`Self::execute`] does, but on failure also return the
    /// standard output and standard error the program wrote before it
    /// stopped, which `mojo run` shows ahead of a trap's report.
    pub fn execute_keeping_output(
        &self,
        program: &CompiledProgram,
    ) -> Result<Execution, Box<ExecutionFailure>> {
        let mut backend =
            self.backend
                .instantiate(self.target.clone())
                .map_err(|unimplemented| {
                    Ran::default().failed(CompilerError::Runtime(RuntimeError::Unsupported(
                        unimplemented,
                    )))
                })?;
        Self::execute_on(program, &mut backend)
    }

    /// Execute as [`Self::execute_keeping_output`] does, on `backend`, a
    /// backend the caller configured (a VM fed standard input, or logging
    /// lifecycle events), which it may read once the run returns.
    ///
    /// # Errors
    ///
    /// As [`Self::execute_keeping_output`].
    pub fn execute_on(
        program: &CompiledProgram,
        backend: &mut crate::backend::Backend,
    ) -> Result<Execution, Box<ExecutionFailure>> {
        let compile_time = Self::execute_through_dialects(program, backend)?;
        Ok(Execution {
            output: backend.output(),
            stderr: backend.stderr(),
            bindings: backend.bindings(),
            compile_time_output: compile_time.output,
            compile_time_stderr: compile_time.stderr,
        })
    }

    /// Run `program` on `backend` as the elaborator's `kgen.func` ops: its
    /// generators elaborated, each placed for the VM first,
    /// the rest of the pipeline run over them ([`finish_elaborated`]), and
    /// the module loaded and run: what its compile-time applications wrote.
    fn execute_through_dialects(
        program: &CompiledProgram,
        backend: &mut crate::backend::Backend,
    ) -> Result<Ran, Box<ExecutionFailure>> {
        let locate = |span: &crate::token::SourceSpan| program.source_point(span);
        let (mut ctx, elaborated) = {
            let _prepare = timing::span("prepare");
            program
                .elaborate_placed(Some((&locate, PlacementFor::Interpreter)))
                .map_err(|failure| Ran::default().failed(failure.into()))?
        };
        let compile_time = Ran {
            output: elaborated.compile_time_output,
            stderr: elaborated.compile_time_stderr,
        };
        let module = elaborated.module;
        let roots: Vec<String> = program
            .exports()
            .iter()
            .chain(elaborated.entries.values())
            .cloned()
            .collect();
        finish_elaborated(
            &mut ctx,
            module,
            &roots,
            program.concrete_pipeline(),
            &locate,
        )
        .map_err(|error| compile_time.failed(CompilerError::Elaborate(error)))?;
        {
            let _run = timing::span("vm");
            backend.run_module(&ctx, module, &elaborated.entries)
        }
        .map_err(|error| compile_time.ran(backend, error))?;
        Ok(compile_time)
    }

    /// Compile and execute an entry path.
    pub fn run_path(&self, entry: &Path) -> Result<Execution, CompilerError> {
        let program = self.compile_path(entry)?;
        self.execute(&program)
    }
}

/// Run the rest of `pipeline` over `module`, the elaborator's `kgen.func`
/// ops in `ctx`, placed for the VM.
///
/// What elaboration made is placed by `locate`
/// ([`crate::dialect::lowering_detail::place_for_interpreter`]), then the
/// passes after `lower-memory`, the resolution of each `kgen.source_loc`,
/// and the pipeline's symbol passes run, which keep `roots`
/// ([`crate::dialect::transforms::finish::finish_concrete`]).
///
/// # Errors
///
/// What LLVM translation rejects, as a failed instantiation, and any other
/// failure of a pass, as a construct the elaborator does not instantiate.
pub fn finish_elaborated(
    ctx: &mut crate::dialect::pliron::context::Context,
    module: crate::dialect::pliron::builtin::ops::ModuleOp,
    roots: &[String],
    pipeline: ConcretePipeline,
    locate: &Placing<'_>,
) -> Result<(), MonoError> {
    use crate::dialect::lowering_detail::place_for_interpreter;
    use crate::dialect::transforms::finish::{FinishError, finish_concrete};
    use crate::dialect::transforms::translation_check::Untranslatable;

    let plan = pipeline.plan();
    let _passes = timing::span("post_elaboration");
    place_for_interpreter(ctx, module, locate, locate).map_err(|error| refusal(error.disp(ctx)))?;
    finish_concrete(ctx, module, &plan, roots).map_err(|error| match error {
        FinishError::Unheld(name) => {
            refusal(format!("`{name}`, a final pass the dialects do not hold"))
        }
        FinishError::Failed(error) => match error.err.downcast::<Untranslatable>() {
            Ok(untranslatable) => MonoError {
                kind: MonoErrorKind::Instantiation,
                function: Some(untranslatable.function),
                construct: untranslatable.construct,
            },
            Err(other) => refusal(other),
        },
    })
}

/// A program's module, with the context that holds its ops.
struct ProgramModule {
    ctx: Context,
    module: ModuleOp,
}

impl ProgramModule {
    /// The program the module holds, exported to MIR.
    fn exported(&self) -> Result<MirProgram, Vec<String>> {
        let _export = timing::span("export");
        export_module(&self.ctx, self.module)
    }
}

impl fmt::Debug for ProgramModule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProgramModule").finish_non_exhaustive()
    }
}

/// Why a program has no concrete program, kept beside the concrete
/// programs [`CompiledProgram`] holds.
#[derive(Debug, Clone)]
enum ElaborationFailure {
    /// A pass before the elaborator refused the program's own bodies, or a
    /// verifier found one ill-formed after it.
    Verify(Vec<String>),
    Elaborate(MonoError),
}

impl From<MonoError> for ElaborationFailure {
    fn from(error: MonoError) -> Self {
        Self::Elaborate(error)
    }
}

impl From<ElaborationFailure> for CompilerError {
    fn from(failure: ElaborationFailure) -> Self {
        match failure {
            ElaborationFailure::Verify(findings) => Self::Verify(findings),
            ElaborationFailure::Elaborate(error) => Self::Elaborate(error),
        }
    }
}

/// The declarations of `checked`, linked with `package`'s when it imports
/// one.
///
/// # Errors
///
/// As [`CompilerError::Verify`], each declaration that was not built.
fn declare_importing(
    checked: &CheckedProgram,
    package: Option<&ImportedPackage>,
) -> Result<MirDeclarations, CompilerError> {
    let _declare = timing::span("declare");
    let Declared {
        declarations,
        invariant_errors,
    } = declare_program(checked, package.map(|package| &package.declarations));
    if invariant_errors.is_empty() {
        Ok(declarations)
    } else {
        Err(CompilerError::Verify(invariant_errors))
    }
}

/// The module of `checked`, declared by `declarations`, emitted with its
/// sites placed against `sources`, its ownership checked, and its
/// destructors inserted
/// ([`crate::dialect::transforms::pre_elaboration::check_lit_pipeline`]),
/// with what the emitter defined in it.
///
/// # Errors
///
/// The program's first ownership violation, as
/// [`CompilerError::Ownership`]; and as [`CompilerError::Verify`] a body
/// that was not emitted, a pass's refusal, or a verifier's finding.
fn emit_and_check(
    checked: &CheckedProgram,
    declarations: &MirDeclarations,
    sources: &SourceTexts,
) -> Result<(ProgramModule, EmittedProgram), CompilerError> {
    let mut ctx = Context::new();
    let emitted =
        crate::emission::emit_declared_program(&mut ctx, checked, declarations, &|span| {
            sources.locate(span)
        })
        .map_err(CompilerError::Verify)?;
    let module = emitted.module;
    let mut findings = debug_verified(&ctx, module);
    if findings.is_empty() {
        let _ownership = timing::span("ownership");
        findings = crate::dialect::transforms::pre_elaboration::check_lit_pipeline(
            &mut ctx,
            module,
            declarations,
        )
        .map_err(|error| {
            CompilerError::Verify(vec![format!(
                "the check of lifetimes refused: {}",
                error.disp(&ctx)
            )])
        })?
        .map_err(CompilerError::Ownership)?;
    }
    if findings.is_empty() {
        Ok((ProgramModule { ctx, module }, emitted))
    } else {
        Err(CompilerError::Verify(findings))
    }
}

/// The finding of `verify-parameters` over `module`, in debug builds, else
/// those of MIR's verifier over its export; none in release builds.
///
/// Upstream's `kgen-translate` runs the first on the module it parsed. MIR's
/// verifier holds a rule no op's verifier does yet: that an owned register
/// ends once (R3525).
pub(crate) fn debug_verified(ctx: &Context, module: ModuleOp) -> Vec<String> {
    if !cfg!(debug_assertions) {
        return Vec::new();
    }
    {
        let _verify = timing::span(verify_parameters::PASS_NAME);
        if let Err(error) = verify_parameters::verify_parameters(ctx, module) {
            return vec![error.disp(ctx).to_string()];
        }
    }
    let _verify = timing::span("mir.verify");
    export_module(ctx, module).map_or_else(
        |findings| findings,
        |program| crate::mir::verify::verify(&program),
    )
}

/// The program `module` holds, exported to MIR, or the export's refusal.
fn export_module(ctx: &Context, module: ModuleOp) -> Result<MirProgram, Vec<String>> {
    crate::dialect::export::export_program(
        ctx,
        &crate::dialect::types::ExportContext::default(),
        module,
        &|_| None,
    )
    .map_err(|error| vec![format!("the module's export refused: {}", error.disp(ctx))])
}

/// `mir` with `findings` among its `invariant_errors`.
fn with_findings(mir: &MirProgram, findings: Vec<String>) -> MirProgram {
    let mut mir = mir.clone();
    mir.invariant_errors.extend(findings);
    mir
}

/// The concrete program `elaborated` holds in `ctx`, exported to MIR, its
/// counts recounted over it.
fn exported(
    ctx: &crate::dialect::pliron::context::Context,
    elaborated: Elaborated,
) -> Result<FinishedProgram, MonoError> {
    let params = crate::dialect::types::ExportContext::from(crate::param_expr::ParamContext::new());
    let program = crate::native::elaborate::concrete_program(ctx, &params, elaborated.module)?;
    let mut counts = elaborated.counts;
    counts.recount(&program);
    Ok(FinishedProgram {
        program,
        entries: elaborated.entries,
        counts,
        imported: elaborated.imported,
        compile_time_output: elaborated.compile_time_output,
        compile_time_stderr: elaborated.compile_time_stderr,
    })
}

/// The refusal of `construct`, which no function names.
fn refusal(construct: impl fmt::Display) -> MonoError {
    MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: construct.to_string(),
    }
}

/// What an execution's compile-time applications wrote, to standard
/// output and standard error.
#[derive(Default)]
struct Ran {
    output: String,
    stderr: String,
}

impl Ran {
    /// A failure by `error` before the program wrote anything.
    fn failed(&self, error: CompilerError) -> Box<ExecutionFailure> {
        Box::new(ExecutionFailure {
            error,
            output: String::new(),
            stderr: String::new(),
            compile_time_output: self.output.clone(),
            compile_time_stderr: self.stderr.clone(),
        })
    }

    /// The failure of a run on `backend` by `error`, with what the program
    /// wrote before it stopped.
    fn ran(&self, backend: &crate::backend::Backend, error: RuntimeError) -> Box<ExecutionFailure> {
        Box::new(ExecutionFailure {
            error: CompilerError::Runtime(error),
            output: backend.output(),
            stderr: backend.stderr(),
            compile_time_output: self.output.clone(),
            compile_time_stderr: self.stderr.clone(),
        })
    }
}

/// A link's own statements, and the package it imports with the
/// declaration interfaces of the modules it read from the package's records.
type LinkedImport = (
    Vec<Stmt>,
    Option<(Arc<ImportedPackage>, InstalledInterfaces)>,
);

/// What the front half leaves: the program's own elaborated statements, its
/// checked program, and the package it imports.
struct FrontEnd {
    own: Vec<Stmt>,
    checked: CheckedProgram,
    package: Option<Arc<ImportedPackage>>,
}

/// A source link, which read no package record.
const fn from_source(statements: Vec<Stmt>) -> LinkedProgram {
    LinkedProgram {
        statements,
        packaged: Vec::new(),
    }
}

/// `package` with the declaration interfaces of the modules `packaged`, the
/// link read from its records, each declaration's to decode on first
/// lookup.
fn importing(
    package: Arc<ImportedPackage>,
    packaged: &[u32],
) -> (Arc<ImportedPackage>, InstalledInterfaces) {
    let _decode = timing::span("package.interfaces");
    let installed = InstalledInterfaces::reaching(&package.checked, packaged.iter().copied());
    (package, installed)
}

impl Default for Compiler {
    fn default() -> Self {
        Self::new(LinkOptions::default(), BackendKind::Vm)
    }
}
