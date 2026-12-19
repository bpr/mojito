//! The lowering through the dialects, upstream's `LowerToLLVMPipeline`.
//!
//! `Mojo/lib/Compiler/ObjectCompiler/KGENToLLVMPipeline.cpp` runs as Pliron
//! passes from the concrete program's `kgen.func` ops to Pliron's `llvm`
//! dialect, a second lowering below the MIR waist beside [`crate::lower`]
//! (`docs/notes/dialect-lowering.md`). [`crate::compile_staged`] takes it
//! under [`crate::NativeLowering::Dialects`] ([`lower_native`]).
//!
//! The program is the elaborator's `kgen.func` ops, over which the rest of
//! its concrete pipeline runs ahead of the lowering ([`finish_staged`],
//! [`mojito_dialect::transforms`]).
//!
//! Upstream runs seven passes, in order; the pipeline runs those that have
//! content, and leaves each other out until the entry that gives it some.
//! They share one type converter ([`type_converter::TypeConverter`]),
//! built from the module's declarations before the first runs, and the
//! `invoke` thunks of the module's function values ([`thunks::Thunks`]):
//!
//! 1. `lower-kgen-to-llvm` ([`lower_kgen_to_llvm`]): functions, their
//!    signatures, their returns, and their calls; the `kgen.struct` ops,
//!    the `mojito.field_get` gap, and the `mojito.closure_make` gap; the
//!    `kgen` variant ops and the `mojito` variant gaps.
//! 2. `legalize-pop-operations`: left out, as no program needs a `pop` op
//!    rewritten through another type: the lane lowering computes a
//!    `Float16` lane at `f64` itself.
//! 3. `lower-global-pop-to-llvm` ([`lower_global_pop_to_llvm`]): the
//!    constants whose data is a global, `pop.global_constant` and a
//!    pointer, aggregate, or function value `kgen.param_constant`;
//!    `pop.external_call`, whose callee it declares in the module, and the
//!    declaration of `mjrt_trap` for the next pass's checks.
//! 4. `lower-pop-to-llvm` ([`lower_pop_to_llvm`]): the scalar `pop` ops,
//!    MLIR's `index` ops, the `mojito.not` gap, the scalar and zero-sized
//!    constants, the memory, address, and `pop.array` ops,
//!    `pop.variant_bitcast`, and the
//!    `pop.simd` ops and the lane ops over multi-lane lanes as LLVM
//!    vectors, the atomic ops, and `pop.call_llvm_intrinsic`.
//! 5. `lower-control-flow` ([`lower_control_flow`]): the structured
//!    `hlcf` region ops and `lit.try`, with their branching terminators,
//!    to blocks and branches.
//! 6. `reconcile-unrealized-casts`
//!    ([`mojito_dialect::reconcile_unrealized_casts`]).
//! 7. `convert-debuginfo-to-llvm` ([`debug_info_to_llvm`]): each op's
//!    location, to the one its debug information comes from.
//!
//! The fourth to the sixth are one group nested on each `llvm.func`
//! ([`on_each_function`]), as upstream's pipeline nests them, so a function
//! goes through all three before the next starts. None of them reads or
//! changes the module around its function.
//!
//! A value a conversion gives an op's result reaches its readers through
//! [`llvm_lowering_utils::replace_converted`]: one yet to convert reads a
//! cast of it, as MLIR's driver materializes one for a reader the
//! conversion leaves, and [`llvm_lowering_utils::erase_converted`] erases
//! that cast with its last reader. A value has one cast to each type, where
//! it is defined, and none of another cast
//! ([`llvm_lowering_utils::cast`]); a reader whose lowering needs only the
//! value's LLVM type or scalar reads it without one ([`operand_reads`]). So
//! a cast stands only between two passes, and `reconcile-unrealized-casts`
//! finds none unless a pass left a reader.
//!
//! Before them, `guard-pointer-offsets` ([`guard_pointer_offsets`])
//! checks each address a `pop.offset` derives before its first use, as the
//! MIR lowering's pointer guards do; upstream has no such check.
//!
//! Before the passes, each op is given the one location upstream's has from
//! its source ([`place_for_lowering`]), and every conversion gives it to
//! the ops it writes.
//!
//! The legality check ([`legality`]) allows only `llvm` and `builtin` ops,
//! types, and attributes: the first other op is refused by name, as an op
//! no pass converted. It walks the module once, before
//! `convert-debuginfo-to-llvm`, which changes locations alone, so a
//! refusal keeps its place in the source. A cast that survives
//! `reconcile-unrealized-casts` is refused there, as the op that left it
//! when there is one ([`legality::LeftoverOpFirst`]).
//! The module verifies once, after the last pass, as [`crate::compile`]
//! verifies its module: the IR between the passes is mixed.

pub mod constants;
pub mod debug_info_to_llvm;
pub mod guard_pointer_offsets;
pub mod legality;
pub mod llvm_lowering_utils;
pub mod lower_control_flow;
pub mod lower_global_pop_to_llvm;
pub mod lower_kgen_to_llvm;
pub mod lower_pop_to_llvm;
pub mod thunks;
pub mod translation_check;
pub mod type_converter;

mod operand_reads;

use std::cell::RefCell;
use std::rc::Rc;

use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{
    AnalysisManager, NestedOpsPass, OpGuard, OpPass, Pass, PassManager, PassResult, Passes,
};
use pliron_llvm::ops::FuncOp;

use mojito_analysis::analysis::ConcretePipeline;
use mojito_dialect::dialect_legality::{DialectLegalityErr, LegalityCheckPass};
use mojito_dialect::location::{Locate, location_span};
use mojito_dialect::lowering_detail::place_for_lowering;
use mojito_dialect::reconcile_unrealized_casts::{self, ReconcileUnrealizedCastsPass};
use mojito_dialect::transforms::dead_argument_elimination::{self, DeadArgumentEliminationPass};
use mojito_dialect::transforms::eliminate_dead_symbols::{self, EliminateDeadSymbolsPass};
use mojito_dialect::transforms::eliminate_duplicate_functions::{
    self, EliminateDuplicateFunctionsPass,
};
use mojito_dialect::transforms::pass_named;
use mojito_native::native::target::NativeTarget;

use crate::pipeline::timing;
use crate::{
    CompileOptions, FnMeta, LoweredModule, PlironError, PlironErrorKind, SourceLines,
    StagedProgram, unsupported, verify_module,
};
use debug_info_to_llvm::DebugInfoToLlvmPass;
use guard_pointer_offsets::GuardPointerOffsetsPass;
use legality::{LeftoverOpFirst, LlvmLegality};
use llvm_lowering_utils::declares;
use lower_control_flow::LowerControlFlowPass;
use lower_global_pop_to_llvm::LowerGlobalPopToLlvmPass;
use lower_kgen_to_llvm::LowerKgenToLlvmPass;
use lower_pop_to_llvm::LowerPopToLlvmPass;
use thunks::Thunks;
use translation_check::TranslationCheckPass;
use type_converter::TypeConverter;

/// Lower `module`, a concrete program's `builtin.module` of `kgen.func`
/// ops at one location each ([`place_for_lowering`]), to the `llvm`
/// dialect for `target`.
///
/// The lowering then checks that nothing else remains and verifies the
/// module. `exported` names the MIR symbols the compile exports, which keep
/// external linkage.
///
/// # Errors
///
/// An op no pass converts, and a form a pass refuses, is
/// [`PlironErrorKind::Unsupported`], naming it; a module the verifier
/// refuses is [`PlironErrorKind::Verify`].
pub fn lower_to_llvm(
    ctx: &mut Context,
    module: ModuleOp,
    target: &NativeTarget,
    exported: &[&str],
) -> Result<(), PlironError> {
    lower_recording(ctx, module, target, exported, &Rc::default())
}

/// [`lower_to_llvm`], recording each function's native signature in
/// `thunks`.
fn lower_recording(
    ctx: &mut Context,
    module: ModuleOp,
    target: &NativeTarget,
    exported: &[&str],
    thunks: &Rc<RefCell<Thunks>>,
) -> Result<(), PlironError> {
    let converter = TypeConverter::from_module(ctx, module, target)
        .map(Rc::new)
        .map_err(|error| refusal(ctx, error))?;
    let mut passes = Passes::default();
    passes.add_pass(timed(
        guard_pointer_offsets::PASS_NAME,
        GuardPointerOffsetsPass::new(Rc::clone(&converter)),
    ));
    passes.add_pass(timed(
        lower_kgen_to_llvm::PASS_NAME,
        LowerKgenToLlvmPass::new(
            Rc::clone(&converter),
            exported.iter().map(ToString::to_string).collect(),
            Rc::clone(thunks),
        ),
    ));
    passes.add_pass(timed(
        lower_global_pop_to_llvm::PASS_NAME,
        LowerGlobalPopToLlvmPass::new(Rc::clone(&converter), Rc::clone(thunks)),
    ));
    let mut function_passes = Passes::default();
    function_passes.add_pass(timed(
        lower_pop_to_llvm::PASS_NAME,
        LowerPopToLlvmPass::new(Rc::clone(&converter)),
    ));
    function_passes.add_pass(timed(
        lower_control_flow::PASS_NAME,
        LowerControlFlowPass::new(converter),
    ));
    function_passes.add_pass(timed(
        reconcile_unrealized_casts::PASS_NAME,
        LeftoverOpFirst(ReconcileUnrealizedCastsPass),
    ));
    passes.add_pass(on_each_function(function_passes));
    passes.add_pass(timed(
        legality::PASS_NAME,
        LeftoverOpFirst(LegalityCheckPass::new(legality::PASS_NAME, LlvmLegality)),
    ));
    passes.add_pass(timed(debug_info_to_llvm::PASS_NAME, DebugInfoToLlvmPass));
    passes
        .run(module.get_operation(), ctx, &mut AnalysisManager::default())
        .map_err(|error| refusal(ctx, error))?;
    timing("verify-module", || verify_module(ctx, module))
}

/// `pass` run on each `llvm.func` of a module, as upstream's pipeline nests
/// one (`addNestedPass<LLVMFuncOp>`).
pub fn on_each_function(pass: impl Pass + 'static) -> NestedOpsPass {
    NestedOpsPass::new(OpPass::<FuncOp, _>::new(OpGuard::default(), pass))
}

/// Run the rest of the pipeline of `staged` over its `kgen.func` ops, as
/// the driver runs it over the concrete MIR after the elaborator.
///
/// First each op is given the one location the lowering reads
/// ([`place_for_lowering`]), placed by `locate`, a `kgen.source_loc`'s
/// sites by `staged.locate`. The passes are the elaborator's symbol
/// passes, upstream's `EliminateDuplicateFunctions` and
/// `EliminateDeadSymbols`
/// ([`mojito_analysis::analysis::ELABORATED_SYMBOL_PASSES`]), the
/// pipeline's body passes after `lower-memory`, which has nothing to do on
/// the elaborator's ops ([`ConcretePipeline::final_body_passes`]), each as
/// the dialects hold it ([`pass_named`]), the symbol passes of
/// [`ConcretePipeline::symbol_passes`], and, as the driver ends the
/// optimizing pipeline, `check-llvm-translation` ([`translation_check`]).
///
/// # Errors
///
/// A location the step does not read, and a pass the dialects do not
/// hold, is [`PlironErrorKind::Unsupported`], and what LLVM translation
/// rejects [`PlironErrorKind::Instantiation`].
pub fn finish_staged(
    staged: &mut StagedProgram<'_>,
    locate: Locate<'_>,
) -> Result<(), PlironError> {
    let ctx = &mut staged.context;
    let module = staged.module;
    let roots: Vec<String> = staged
        .exports
        .iter()
        .chain(staged.entries.values())
        .cloned()
        .collect();
    timing("place-for-lowering", || {
        place_for_lowering(ctx, module, locate, staged.locate)
    })
    .map_err(|error| refusal(ctx, error))?;
    let mut passes = Passes::default();
    passes.add_pass(timed(
        eliminate_duplicate_functions::PASS_NAME,
        EliminateDuplicateFunctionsPass::new(&roots),
    ));
    passes.add_pass(timed(
        eliminate_dead_symbols::PASS_NAME,
        EliminateDeadSymbolsPass::new(&roots),
    ));
    for pass in staged.pipeline.final_body_passes() {
        let Some(registered) = pass_named(pass.name()) else {
            return Err(unsupported(&format!(
                "`{}`, a final pass the dialects do not hold",
                pass.name()
            )));
        };
        passes.add_pass(Timed(registered.name, (registered.build)(&roots)));
    }
    let optimizing = staged.pipeline == ConcretePipeline::Optimizing;
    if optimizing {
        passes.add_pass(timed(
            dead_argument_elimination::PASS_NAME,
            DeadArgumentEliminationPass::new(&roots),
        ));
    }
    passes.add_pass(timed(
        eliminate_dead_symbols::PASS_NAME,
        EliminateDeadSymbolsPass::new(&roots),
    ));
    if optimizing {
        passes.add_pass(timed(translation_check::PASS_NAME, TranslationCheckPass));
    }
    passes
        .run(module.get_operation(), ctx, &mut AnalysisManager::default())
        .map(|_| ())
        .map_err(|error| refusal(ctx, error))
}

/// Lower `staged` through the dialects, as [`crate::compile_staged`] does.
///
/// The rest of its pipeline runs over its ops ([`finish_staged`]), its
/// spans placed against `options.sources`, and it lowers
/// ([`lower_to_llvm`]). Every entry of `concrete_entries` is exported, as
/// upstream's `KGENCompiler` exports the function it compiles, but `main`
/// and `__toplevel__`, which the executable wrapper calls from the same
/// module. The facts kept of each entry are those of the native signature
/// `lower-kgen-to-llvm` gives it, the one both lowerings give a function
/// (`docs/notes/dialect-lowering.md`, decision 4).
///
/// # Errors
///
/// Every refusal of [`finish_staged`] and [`lower_to_llvm`].
pub(crate) fn lower_native(
    mut staged: StagedProgram<'_>,
    concrete_entries: &[String],
    options: &CompileOptions,
) -> Result<LoweredModule, PlironError> {
    let wrapped: Vec<&str> = WRAPPED_ENTRIES
        .iter()
        .filter_map(|entry| staged.entries.get(*entry).map(String::as_str))
        .collect();
    let exported: Vec<&str> = concrete_entries
        .iter()
        .map(String::as_str)
        .filter(|entry| !wrapped.contains(entry))
        .collect();
    let sources = SourceLines::new(&options.sources);
    finish_staged(&mut staged, &|span| sources.point(span))?;
    let StagedProgram {
        mut context,
        module,
        ..
    } = staged;
    let thunks = Rc::default();
    lower_recording(&mut context, module, &options.target, &exported, &thunks)?;
    let thunks = thunks.borrow();
    let functions = concrete_entries
        .iter()
        .filter_map(|entry| {
            let signature = thunks.signature(entry)?;
            Some((entry.clone(), FnMeta::of(signature, signature.params.len())))
        })
        .collect();
    let unhandled_error_declared = declares(&context, module, "mjrt_unhandled_error");
    Ok(LoweredModule {
        context,
        module,
        functions,
        unhandled_error_declared,
    })
}

/// The entries the executable wrapper calls, in its module, so the
/// compile need not export them.
const WRAPPED_ENTRIES: [&str; 2] = ["main", "__toplevel__"];

/// A pass run as one phase of the `--timings` report, named as the pass: a
/// nested pass's runs sum to one line.
struct Timed(&'static str, Box<dyn Pass>);

/// `pass` as the phase `name` of the `--timings` report.
fn timed(name: &'static str, pass: impl Pass + 'static) -> Timed {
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
        timing(self.0, || {
            <Self as PassManager>::run_pass(&mut *self.1, op, ctx, analyses)
        })
    }

    fn as_pass_manager(&mut self) -> Option<&mut dyn PassManager> {
        Some(self)
    }
}

impl PassManager for Timed {}

/// A [`PlironError`] carried through a Pliron pass at `loc`, which
/// [`refusal`] takes back out.
fn carried(loc: Location, error: PlironError) -> pliron::result::Error {
    pliron::input_error!(loc, error)
}

/// The [`PlironError`] a Pliron error stands for: the one a pass carried
/// ([`carried`]), the legality check's refusal of an op, a type, or an
/// attribute no pass converted, or any other refusal, each placed at the
/// error's location.
fn refusal(ctx: &Context, error: pliron::result::Error) -> PlironError {
    let location = location_span(ctx, &error.loc)
        .ok()
        .flatten()
        .map(|(span, _)| span);
    let construct = match error.err.downcast::<PlironError>() {
        Ok(carried) => {
            return PlironError {
                location: carried.location.or(location),
                ..*carried
            };
        }
        Err(other) => match other.downcast_ref::<DialectLegalityErr>() {
            Some(DialectLegalityErr::IllegalOp(op)) => {
                format!("`{op}`, which no pass of the lowering to LLVM converts")
            }
            Some(DialectLegalityErr::IllegalType { ty, .. }) => {
                format!("a value of type `{ty}`, which no pass of the lowering to LLVM converts")
            }
            Some(DialectLegalityErr::IllegalAttr { name, attr }) => format!(
                "attribute `{name}` = `{attr}`, which no pass of the lowering to LLVM converts"
            ),
            None => other.to_string(),
        },
    };
    PlironError {
        function: None,
        kind: PlironErrorKind::Unsupported { construct },
        location,
    }
}

#[cfg(test)]
mod tests;
