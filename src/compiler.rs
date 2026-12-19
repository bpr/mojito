//! The authoritative whole-program compiler pipeline.

use crate::analysis::ConcretePipeline;
use crate::backend::BackendKind;
use crate::checked::CheckedProgram;
use crate::checker::{CheckContext, InstalledInterfaces};
use crate::comptime::{ComptimeError, elaborate_prepared, prepare_importing};
use crate::ct::CtValue;
use crate::error::{OwnershipError, ParseError, TypeError};
use crate::mir::MirProgram;
use crate::mir::text::disassemble;
use crate::module::{
    LinkOptions, LinkedProgram, ModuleError, inject_prelude, inject_prelude_with_package,
    link_source_with_options, link_source_with_package, link_with_options, link_with_package,
};
use crate::native::mono::{MonoError, SpecializedProgram};
use crate::param_expr::fold::{CompileTimeDefines, with_compile_time_defines};
use crate::runtime::RuntimeError;
use crate::timing;
use crate::{Stmt, ast::StmtKind, parse};
use std::fmt;

use crate::locations::SourceTexts;
use crate::package::ImportedPackage;
use std::path::Path;
use std::sync::{Arc, OnceLock};
/// A program that has passed linking, comptime elaboration, semantic checking,
/// and ownership analysis and is therefore ready for any backend.
///
/// It holds the three MIR phases apart: parametric MIR ([`Self::mir`]),
/// drop-elaborated MIR ([`Self::drop_elaborated_mir`], drops inserted,
/// lifetime-only markers erased, and the pre-elaboration pipeline run), and concrete MIR
/// ([`Self::concrete_mir`]). The last two are computed once, on first use.
#[derive(Debug, Clone)]
pub struct CompiledProgram {
    checked: CheckedProgram,
    mir: MirProgram,
    elaborated: OnceLock<MirProgram>,
    /// With an imported package, the elaborated program with every package
    /// body joined to it.
    complete: OnceLock<MirProgram>,
    /// With an imported package, the elaborated program with the package
    /// bodies its elaboration reached joined to it.
    artifact: OnceLock<MirProgram>,
    concrete: OnceLock<Result<SpecializedProgram, MonoError>>,
    /// The concrete program before its final passes, when a consumer runs
    /// those itself.
    staged: OnceLock<Result<SpecializedProgram, MonoError>>,
    /// The native target the elaborator answers layout queries for.
    target: Option<crate::native::target::NativeTarget>,
    /// The compile-time defines the elaborator's `get_env` folds read.
    defines: CompileTimeDefines,
    /// The compiled package the program imports, whose bodies were checked
    /// and lowered when it was built.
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

    /// Parametric MIR: the ownership-verified, pre-drop MIR produced by the
    /// authoritative compiler pipeline, whose generic bodies still name their
    /// parameters and whose control flow is still structured. The later phases derive from it. With an imported
    /// package it holds the program's own functions and declarations, with
    /// the package's declarations attached, each resolved the first time a
    /// lookup names it; the package's bodies stay in the package.
    pub const fn mir(&self) -> &MirProgram {
        &self.mir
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

    /// The program's own drop-elaborated MIR, re-verified: [`Self::mir`]
    /// with drops inserted, then `lower-lit`, which erases the lifetime-only
    /// markers and lowers its memory, and the pre-elaboration
    /// pipeline run, as upstream runs that pipeline after `LowerLIT`. Its
    /// bodies keep their structured control flow, as upstream's generators
    /// keep `hlcf`, through elaboration and the post-elaboration pipeline;
    /// the VM runs it as it stands, and Pliron lowers it at its entry. It
    /// is the elaborator's input, beside an imported package's bodies, which are
    /// finished the same way as each is materialized.
    /// Post-drop verification findings, a body's structured shape
    /// included, are folded into `invariant_errors`; consumers refuse a
    /// non-empty list.
    pub fn elaborated_mir(&self) -> &MirProgram {
        self.elaborated.get_or_init(|| {
            let mut mir = {
                let _drops = timing::span("drops.elaborate");
                crate::analysis::elaborate_drops_program(self.mir.clone())
            };
            {
                let _lower = timing::span("lower-lit");
                crate::analysis::lower_lit_program(&mut mir);
            }
            if self.pre_elaboration {
                let _passes = timing::span("pre_elaboration");
                crate::analysis::pre_elaborate_program(
                    &mut mir,
                    self.package.as_deref().map(|package| &package.bodies),
                    &self.exports,
                );
            }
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
            complete.functions.extend(package.bodies.all());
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

    /// Concrete MIR: the drop-elaborated program elaborated by
    /// `native::mono` from its entry roots and verified concrete. Every
    /// backend consumes this one graph; no backend elaborates again. An
    /// imported package's body is lowered from its unit when the elaboration first
    /// reaches it.
    ///
    /// A program whose own bodies failed verification is refused, and so is
    /// one whose elaboration reaches a package body that failed it, or a
    /// package declaration that does not decode.
    pub fn concrete_mir(&self) -> Result<&SpecializedProgram, CompilerError> {
        self.refuse_unverified()?;
        self.concrete
            .get_or_init(|| {
                let concrete = self
                    .staged
                    .get()
                    .cloned()
                    .unwrap_or_else(|| self.body_optimized())
                    .and_then(|concrete| self.finished(concrete));
                self.count_elaboration(&concrete);
                concrete
            })
            .as_ref()
            .map_err(|error| CompilerError::Elaborate(error.clone()))
    }

    /// The concrete program before the final passes of its pipeline
    /// ([`Self::concrete_pipeline`]): the elaborator's output with its slots
    /// lowered (`lower-memory`), before the elaborated symbol passes
    /// ([`crate::analysis::ELABORATED_SYMBOL_PASSES`]), every body pass
    /// after `lower-memory` ([`ConcretePipeline::final_body_passes`]), the
    /// resolution of its `kgen.source_loc` ops, and the pipeline's symbol
    /// passes.
    ///
    /// It is the MIR path's point between the two parts of the pipeline,
    /// where the tests of each pass the dialects hold compare the two
    /// copies; the lowering through the dialects starts from the
    /// elaborator's own `kgen.func` ops instead
    /// (`Self::elaborate_generators`). [`Self::concrete_mir`] starts from
    /// it once it is computed.
    ///
    /// # Errors
    ///
    /// When the program does not elaborate, as [`Self::concrete_mir`].
    pub fn concrete_before_final_passes(&self) -> Result<&SpecializedProgram, CompilerError> {
        self.refuse_unverified()?;
        self.staged
            .get_or_init(|| self.body_optimized())
            .as_ref()
            .map_err(|error| CompilerError::Elaborate(error.clone()))
    }

    /// The concrete program as `kgen.func` ops in `ctx`, whose dialects are
    /// registered: the program's generators, imported into a module of
    /// the dialects, elaborated from its entry roots as upstream's
    /// `ElaborateGenerators` elaborates them
    /// ([`crate::native::elaborate::elaborate`]), the package bodies it
    /// reaches imported as it reaches them.
    ///
    /// It is where the lowering through the dialects starts, and runs the
    /// rest of the pipeline ([`Self::concrete_pipeline`]) over the module
    /// itself.
    ///
    /// # Errors
    ///
    /// When the program does not elaborate, as [`Self::concrete_mir`], and
    /// when the elaborator refuses an instance
    /// ([`crate::native::elaborate::Elaborated::whole`]).
    #[cfg(feature = "pliron-dialect")]
    pub fn elaborate_generators(
        &self,
        ctx: &mut crate::dialect::pliron::context::Context,
    ) -> Result<crate::native::elaborate::Elaborated, CompilerError> {
        self.elaborate_generators_placed(ctx, None)
    }

    /// [`Self::elaborate_generators`], each generator placed for the
    /// lowering by `place` as it is imported, when given: the lowering's
    /// own placement of a span, the compile's sources indexed
    /// (`backend::pliron::SourceLines`), so the lowering places only what
    /// elaboration made.
    ///
    /// # Errors
    ///
    /// As [`Self::elaborate_generators`].
    #[cfg(feature = "pliron-dialect")]
    pub fn elaborate_generators_placed(
        &self,
        ctx: &mut crate::dialect::pliron::context::Context,
        place: Option<&crate::native::elaborate::Placing<'_>>,
    ) -> Result<crate::native::elaborate::Elaborated, CompilerError> {
        self.elaborate_generators_for(
            ctx,
            place.map(|place| {
                (
                    place,
                    crate::dialect::lowering_detail::PlacementFor::Lowering,
                )
            }),
        )
    }

    /// [`Self::elaborate_generators`], each generator placed for the reader
    /// `place` names as it is imported, when given.
    #[cfg(feature = "pliron-dialect")]
    fn elaborate_generators_for(
        &self,
        ctx: &mut crate::dialect::pliron::context::Context,
        place: Option<(
            &crate::native::elaborate::Placing<'_>,
            crate::dialect::lowering_detail::PlacementFor,
        )>,
    ) -> Result<crate::native::elaborate::Elaborated, CompilerError> {
        self.refuse_unverified()?;
        let mir = self.elaborated_mir();
        let _elaborate = timing::span("elaborate");
        with_compile_time_defines(&self.defines, || {
            crate::native::elaborate::elaborate(
                ctx,
                &|span| self.source_point(span),
                place,
                mir,
                self.package.as_deref().map(|package| &package.bodies),
                &crate::mir::entry_roots(mir),
                crate::native::elaborate::ElaboratorOptions {
                    target: self.target.as_ref(),
                    optimize_interpreter: self.concrete_pipeline() == ConcretePipeline::Mandatory,
                },
            )
        })
        .and_then(crate::native::elaborate::Elaborated::whole)
        .map_err(CompilerError::Elaborate)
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
    /// ([`SpecializedProgram::imported`]).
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
                if let Some(function) = package.bodies.get(name) {
                    artifact.functions.push((name.clone(), function.clone()));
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
                    .extend_from_slice(package.bodies.findings(name));
            }
            // The artifact materializes every declaration, so its verdict
            // is the whole package's.
            artifact
                .invariant_errors
                .extend(package.declarations.failures());
            artifact
        }))
    }

    /// Emit this program's artifact ([`Self::artifact_mir`]) as canonical,
    /// executable Mojito MIR assembly.
    ///
    /// # Errors
    ///
    /// When the program does not elaborate, or its artifact does not verify
    /// or has no textual form.
    pub fn emit_mir(&self) -> Result<String, CompilerError> {
        disassemble(self.artifact_mir()?)
            .map_err(|error| CompilerError::Verify(error.findings().to_vec()))
    }

    /// Refuse a program whose own bodies failed verification.
    fn refuse_unverified(&self) -> Result<(), CompilerError> {
        let findings = &self.elaborated_mir().invariant_errors;
        if findings.is_empty() {
            Ok(())
        } else {
            Err(CompilerError::Verify(findings.clone()))
        }
    }

    /// Elaborate the program from its entry roots and lower its slots: the
    /// pipeline's body passes before the final ones (`lower-memory`).
    fn body_optimized(&self) -> Result<SpecializedProgram, MonoError> {
        let mir = self.elaborated_mir();
        let _elaborate = timing::span("elaborate");
        let concrete = with_compile_time_defines(&self.defines, || {
            crate::native::mono::specialize_importing(
                mir,
                self.package.as_deref().map(|package| &package.bodies),
                &crate::mir::entry_roots(mir),
                self.target.as_ref(),
            )
        })?;
        let _passes = self
            .pre_elaboration
            .then(|| timing::span("post_elaboration"));
        concrete.rewritten(&self.exports, |program, roots| {
            self.concrete_pipeline().run_before_final(program, roots)
        })
    }

    /// Run the final passes over `concrete`, as [`Self::body_optimized`]
    /// leaves it: the elaborated symbol passes, the pipeline's final body
    /// passes, the resolution of its `kgen.source_loc` ops, and the
    /// pipeline's symbol passes; the optimizing one then refuses what LLVM
    /// translation rejects.
    fn finished(&self, concrete: SpecializedProgram) -> Result<SpecializedProgram, MonoError> {
        let _elaborate = timing::span("elaborate");
        let _passes = self
            .pre_elaboration
            .then(|| timing::span("post_elaboration"));
        let pipeline = self.concrete_pipeline();
        let concrete = concrete
            .pruned(&self.exports, crate::analysis::eliminate_elaborated_symbols)?
            .rewritten(&self.exports, |program, roots| {
                let mut changed = pipeline.run_final(program, roots);
                changed.extend(self.sources.resolve(&mut program.functions));
                changed
            })?
            .pruned(&self.exports, |program, roots| {
                pipeline.eliminate_symbols(program, roots);
            })?;
        match pipeline {
            ConcretePipeline::Optimizing => concrete.translated(),
            ConcretePipeline::Mandatory => Ok(concrete),
        }
    }

    /// Record what the elaboration of `concrete` multiplied and what it
    /// read from the imported package.
    fn count_elaboration(&self, concrete: &Result<SpecializedProgram, MonoError>) {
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

/// Which form of the concrete program the VM runs (`--vm-input`).
///
/// The concrete MIR the driver finishes, or the elaborator's `kgen.func`
/// ops once the rest of the pipeline has run over them, which a build with
/// the `pliron-dialect` feature alone can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VmInput {
    #[default]
    Mir,
    Dialects,
}

impl VmInput {
    /// The input `--vm-input NAME` names.
    ///
    /// # Errors
    ///
    /// A name that is neither `mir` nor `dialects`.
    pub fn parse(name: &str) -> Result<Self, String> {
        match name {
            "mir" => Ok(Self::Mir),
            "dialects" => Ok(Self::Dialects),
            other => Err(format!(
                "unknown VM input '{other}' (expected: mir, dialects)"
            )),
        }
    }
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
    /// entry here means lowering produced metadata the backend must refuse.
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
    /// The form of the concrete program the VM runs.
    vm_input: VmInput,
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
            vm_input: VmInput::Mir,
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
    /// Run `input`, a form of the concrete program, on the VM.
    #[must_use]
    pub const fn with_vm_input(mut self, input: VmInput) -> Self {
        self.vm_input = input;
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
        self.compile_linking(|package| match package {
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
        let mut program = self.compile_linking(|package| match package {
            Some(package) => {
                link_source_with_package(source, entry, self.link_options.clone(), &package.modules)
            }
            None => {
                link_source_with_options(source, entry, self.link_options.clone()).map(from_source)
            }
        })?;
        program.sources = Arc::new(SourceTexts::with_entry(entry.display().to_string(), source));
        Ok(program)
    }
    /// Compile source without a module base, as used for standard input.
    pub fn compile_unlinked(&self, source: &str) -> Result<CompiledProgram, CompilerError> {
        let parsed = parse(source).map_err(CompilerError::Parse)?;
        self.compile_linking(|package| match package {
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
    /// module against an imported package, and nothing is lowered.
    pub fn check_source(&self, source: &str, entry: &Path) -> Result<CheckedSource, CompilerError> {
        let (statements, package) = self.link_importing(|package| match package {
            Some(package) => {
                link_source_with_package(source, entry, self.link_options.clone(), &package.modules)
            }
            None => {
                link_source_with_options(source, entry, self.link_options.clone()).map(from_source)
            }
        })?;
        let FrontEnd { own, checked, .. } =
            self.check_importing(&statements, package, &mut CheckContext::new())?;
        Ok(CheckedSource { own, checked })
    }
    /// Elaborate, check, verify, and ownership-verify an already linked
    /// statement set. Verification, ownership, artifact emission, and backend
    /// execution all consume the one cached `MirProgram` lowered here.
    ///
    /// `linked` is a source link, whose library declarations are as their
    /// source spells them, so the program compiles with the library from
    /// source: only a link that read the package's module records
    /// ([`Self::compile_path`] and its siblings) imports it.
    pub fn compile_linked(&self, linked: &[Stmt]) -> Result<CompiledProgram, CompilerError> {
        self.compile_importing(linked, None, &mut CheckContext::new())
    }

    /// Compile `linked` from source, with what a package built from it
    /// exports.
    pub(crate) fn compile_for_package(
        &self,
        linked: &[Stmt],
    ) -> Result<(CompiledProgram, crate::checker::InterfaceExport), CompilerError> {
        let mut context = CheckContext::new();
        context.record_interfaces();
        let program = self.compile_importing(linked, None, &mut context)?;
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

    /// Link with `link` and compile the result, importing the bundled
    /// library's package when there is one, so the link reads each library
    /// module from its record, as upstream's importer reads `std.mojoc`: a
    /// program that cannot link against the package is an error, never a
    /// compile of the library's source.
    fn compile_linking(
        &self,
        link: impl Fn(Option<&ImportedPackage>) -> Result<LinkedProgram, ModuleError>,
    ) -> Result<CompiledProgram, CompilerError> {
        let (statements, package) = self.link_importing(link)?;
        self.compile_importing(&statements, package, &mut CheckContext::new())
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
    /// program's own are prepared, elaborated, and checked.
    fn compile_importing(
        &self,
        linked: &[Stmt],
        package: Option<(Arc<ImportedPackage>, InstalledInterfaces)>,
        context: &mut CheckContext,
    ) -> Result<CompiledProgram, CompilerError> {
        let _compile = timing::span("compile");
        let FrontEnd {
            checked, package, ..
        } = self.check_importing(linked, package, context)?;
        let mir = {
            let _lower = timing::span("mir.lower");
            crate::mir::lower_checked_program_importing(
                &checked,
                package.as_deref().map(|package| &package.declarations),
            )
        };
        timing::count("mir_functions", mir.functions.len() as u64);
        let param_stats = context.param_context().stats();
        timing::count("param_expr.interned", param_stats.interned);
        timing::count("param_expr.intern_hits", param_stats.hits);
        timing::count("types.interned", param_stats.types_interned);
        timing::count("types.intern_hits", param_stats.type_hits);
        timing::count("param_expr.constant_folds", param_stats.constant_folds);
        timing::count("param_expr.replacements", param_stats.replacements);
        timing::count("param_expr.contexts", param_stats.contexts);
        if !mir.invariant_errors.is_empty() {
            return Err(CompilerError::Verify(mir.invariant_errors));
        }
        if let Some(package) = &package {
            let shared: Vec<String> = mir
                .functions
                .iter()
                .filter(|(name, _)| package.bodies.contains(name))
                .map(|(name, _)| format!("`{name}` is defined by the program and by its package"))
                .collect();
            if !shared.is_empty() {
                return Err(CompilerError::Verify(shared));
            }
        }
        {
            let _ownership = timing::span("ownership");
            crate::analysis::check_ownership_program(&mir).map_err(CompilerError::Ownership)?;
        }
        Ok(CompiledProgram {
            checked,
            mir,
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
            sources: Arc::default(),
        })
    }

    /// Prepare, elaborate, and check `linked` against `package`'s installed
    /// declaration interfaces when there is one, as upstream checks a module
    /// against an imported package: the front half every package-importing
    /// entry point shares, which lowers nothing.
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
        {
            let _prepare = timing::span("prepare");
            program.elaborated_mir();
        }
        let compile_time = match self.vm_input {
            VmInput::Mir => Self::execute_mir(program, &mut backend)?,
            VmInput::Dialects => Self::execute_through_dialects(program, &mut backend)?,
        };
        Ok(Execution {
            output: backend.output(),
            stderr: backend.stderr(),
            bindings: backend.bindings(),
            compile_time_output: compile_time.output,
            compile_time_stderr: compile_time.stderr,
        })
    }

    /// Run `program`'s concrete MIR on `backend`, after `lower-memory`:
    /// what its compile-time applications wrote.
    fn execute_mir(
        program: &CompiledProgram,
        backend: &mut crate::backend::Backend,
    ) -> Result<Ran, Box<ExecutionFailure>> {
        let (concrete, compile_time) = {
            let _prepare = timing::span("prepare");
            let concrete = program
                .concrete_mir()
                .map_err(|error| Ran::default().failed(error))?;
            let compile_time = Ran {
                output: concrete.compile_time_output.clone(),
                stderr: concrete.compile_time_stderr.clone(),
            };
            let _clone = timing::span("mir_clone");
            (concrete.program.clone(), compile_time)
        };
        let lowered = {
            let _lower = timing::span("lower_memory");
            crate::mir::lower_memory(concrete)
                .map_err(|findings| compile_time.failed(CompilerError::Verify(findings)))?
        };
        {
            let _run = timing::span("vm");
            backend.run_lowered(lowered)
        }
        .map_err(|error| compile_time.ran(backend, error))?;
        Ok(compile_time)
    }

    /// Run `program` on `backend` as the elaborator's `kgen.func` ops: its
    /// generators elaborated, each placed for the VM as it is imported,
    /// what elaboration made placed after it
    /// ([`crate::dialect::lowering_detail::place_for_interpreter`]), the
    /// rest of the pipeline run over them
    /// ([`crate::dialect::transforms::finish::finish_concrete`]), and the
    /// module loaded and run: what its compile-time applications wrote.
    #[cfg(feature = "pliron-dialect")]
    fn execute_through_dialects(
        program: &CompiledProgram,
        backend: &mut crate::backend::Backend,
    ) -> Result<Ran, Box<ExecutionFailure>> {
        use crate::dialect::lowering_detail::{PlacementFor, place_for_interpreter};
        use crate::dialect::pliron::printable::Printable;
        use crate::dialect::transforms::finish::{FinishError, FinishPlan, finish_concrete};
        use crate::dialect::transforms::translation_check::Untranslatable;
        use crate::native::mono::MonoErrorKind;

        let refused = |construct: String| {
            CompilerError::Elaborate(MonoError {
                kind: MonoErrorKind::Unsupported,
                function: None,
                construct,
            })
        };
        let mut ctx = crate::dialect::pliron::context::Context::new();
        crate::dialect::register(&mut ctx)
            .map_err(|error| Ran::default().failed(refused(error.disp(&ctx).to_string())))?;
        let locate = |span: &crate::token::SourceSpan| program.source_point(span);
        let elaborated = {
            let _prepare = timing::span("prepare");
            program
                .elaborate_generators_for(&mut ctx, Some((&locate, PlacementFor::Interpreter)))
                .map_err(|error| Ran::default().failed(error))?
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
        let pipeline = program.concrete_pipeline();
        let plan = FinishPlan {
            body: pipeline
                .final_body_passes()
                .iter()
                .map(crate::analysis::Pass::name)
                .collect(),
            optimizing: pipeline == ConcretePipeline::Optimizing,
        };
        {
            let _passes = timing::span("post_elaboration");
            place_for_interpreter(&ctx, module, &locate, &locate)
                .map_err(|error| refused(error.disp(&ctx).to_string()))
                .and_then(|()| {
                    finish_concrete(&mut ctx, module, &plan, &roots).map_err(|error| match error {
                        FinishError::Unheld(name) => {
                            refused(format!("`{name}`, a final pass the dialects do not hold"))
                        }
                        FinishError::Failed(error) => {
                            match error.err.downcast::<Untranslatable>() {
                                Ok(untranslatable) => CompilerError::Elaborate(MonoError {
                                    kind: MonoErrorKind::Instantiation,
                                    function: Some(untranslatable.function),
                                    construct: untranslatable.construct,
                                }),
                                Err(other) => refused(other.to_string()),
                            }
                        }
                    })
                })
                .map_err(|error| compile_time.failed(error))?;
        }
        {
            let _run = timing::span("vm");
            backend.run_module(&ctx, module, &elaborated.entries)
        }
        .map_err(|error| compile_time.ran(backend, error))?;
        Ok(compile_time)
    }

    /// A build without the dialects has no VM input over them, so it
    /// refuses one by name.
    #[cfg(not(feature = "pliron-dialect"))]
    fn execute_through_dialects(
        _program: &CompiledProgram,
        _backend: &mut crate::backend::Backend,
    ) -> Result<Ran, Box<ExecutionFailure>> {
        Err(
            Ran::default().failed(CompilerError::Runtime(RuntimeError::Unsupported(
                "running the dialects in a build without the `pliron-dialect` feature".to_string(),
            ))),
        )
    }

    /// Compile and execute an entry path.
    pub fn run_path(&self, entry: &Path) -> Result<Execution, CompilerError> {
        let program = self.compile_path(entry)?;
        self.execute(&program)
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
