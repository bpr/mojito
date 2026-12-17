//! The lowering through the dialects, upstream's `LowerToLLVMPipeline`.
//!
//! `Mojo/lib/Compiler/ObjectCompiler/KGENToLLVMPipeline.cpp` runs as Pliron
//! passes from the concrete program's `kgen.func` ops to Pliron's `llvm`
//! dialect, a second lowering below the MIR waist beside [`crate::lower`]
//! (`docs/notes/dialect-lowering.md`). [`crate::compile`] takes it in
//! place of [`crate::lower`] under [`crate::NativeLowering::Dialects`]
//! ([`compile_native`]).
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
//!    pointer, aggregate, or function value `kgen.param_constant`.
//! 4. `lower-pop-to-llvm` ([`lower_pop_to_llvm`]): the scalar `pop` ops,
//!    MLIR's `index` ops, the `mojito.not` gap, the scalar and zero-sized
//!    constants, the memory, address, and `pop.array` ops,
//!    `pop.variant_bitcast`, and the
//!    `pop.simd` ops and the lane ops over multi-lane lanes as LLVM
//!    vectors, the atomic ops, `pop.external_call`, and
//!    `pop.call_llvm_intrinsic`.
//! 5. `lower-control-flow` ([`lower_control_flow`]): the structured
//!    `hlcf` region ops and `lit.try`, with their branching terminators,
//!    to blocks and branches.
//! 6. `reconcile-unrealized-casts`
//!    ([`mojito_dialect::reconcile_unrealized_casts`]).
//! 7. `convert-debuginfo-to-llvm` ([`debug_info_to_llvm`]): each op's
//!    location, to the one its debug information comes from.
//!
//! Before them, `locate-ops` ([`locate_ops`]) gives each op the one
//! location upstream's has from its source, which every conversion gives
//! the ops it writes, and `guard-pointer-offsets` ([`guard_pointer_offsets`]) checks
//! each address a `pop.offset` derives before its first use, as the MIR
//! lowering's pointer guards do; upstream has no such check.
//!
//! The legality check ([`legality`]) allows only `llvm` and `builtin` ops,
//! types, and attributes: the first other op is refused by name, as an op
//! no pass converted. Its ops are checked where the passes left out would
//! run, before `reconcile-unrealized-casts`, and the whole module after it.
//! The module verifies once, after the check, as [`crate::compile`]
//! verifies its module: the IR between the passes is mixed.

pub mod constants;
pub mod debug_info_to_llvm;
pub mod guard_pointer_offsets;
pub mod legality;
pub mod llvm_lowering_utils;
pub mod locate_ops;
pub mod lower_control_flow;
pub mod lower_global_pop_to_llvm;
pub mod lower_kgen_to_llvm;
pub mod lower_pop_to_llvm;
pub mod thunks;
pub mod type_converter;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use pliron::builtin::op_interfaces::{SingleBlockRegionInterface, SymbolOpInterface};
use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::linked_list::ContainsLinkedList;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, Passes};
use pliron_llvm::ops::FuncOp;

use mojito_common::token::{SourceSpan, line_column};
use mojito_dialect::dialect_legality::{DialectLegalityErr, LegalityCheckPass};
use mojito_dialect::import::import_concrete_program;
use mojito_dialect::location::{Locate, location_span};
use mojito_dialect::reconcile_unrealized_casts::ReconcileUnrealizedCastsPass;
use mojito_mir::mir::{LoweredMir, MirProgram, Signature, SourcePoint, struct_field_index};
use mojito_native::native::layout::LayoutCx;
use mojito_native::native::mono::SpecializedProgram;
use mojito_native::native::target::NativeTarget;

use crate::{CompileOptions, FnMeta, NativeModule, PlironError, PlironErrorKind, verify_module};
use debug_info_to_llvm::DebugInfoToLlvmPass;
use guard_pointer_offsets::GuardPointerOffsetsPass;
use legality::{LlvmLegality, LlvmOps};
use locate_ops::LocateOpsPass;
use lower_control_flow::LowerControlFlowPass;
use lower_global_pop_to_llvm::LowerGlobalPopToLlvmPass;
use lower_kgen_to_llvm::LowerKgenToLlvmPass;
use lower_pop_to_llvm::LowerPopToLlvmPass;
use thunks::Thunks;
use type_converter::TypeConverter;

/// Lower `module`, a concrete program's `builtin.module` of `kgen.func`
/// ops, to the `llvm` dialect for `target`.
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
    let converter = TypeConverter::from_module(ctx, module, target)
        .map(Rc::new)
        .map_err(|error| refusal(ctx, error))?;
    let thunks = Rc::new(RefCell::new(Thunks::default()));
    let mut passes = Passes::default();
    passes.add_pass(LocateOpsPass);
    passes.add_pass(GuardPointerOffsetsPass::new(Rc::clone(&converter)));
    passes.add_pass(LowerKgenToLlvmPass::new(
        Rc::clone(&converter),
        exported.iter().map(ToString::to_string).collect(),
        Rc::clone(&thunks),
    ));
    passes.add_pass(LowerGlobalPopToLlvmPass::new(Rc::clone(&converter), thunks));
    passes.add_pass(LowerPopToLlvmPass::new(Rc::clone(&converter)));
    passes.add_pass(LowerControlFlowPass::nested(converter));
    passes.add_pass(LegalityCheckPass::new(legality::OPS_PASS_NAME, LlvmOps));
    passes.add_pass(ReconcileUnrealizedCastsPass);
    passes.add_pass(DebugInfoToLlvmPass);
    passes.add_pass(LegalityCheckPass::new(legality::PASS_NAME, LlvmLegality));
    passes
        .run(module.get_operation(), ctx, &mut AnalysisManager::default())
        .map_err(|error| refusal(ctx, error))?;
    verify_module(ctx, module)
}

/// Import the lowered concrete `program`, its locations placed by
/// `locate`, into a fresh context, and lower it ([`lower_to_llvm`]).
///
/// # Errors
///
/// A form the import refuses is [`PlironErrorKind::Unsupported`], as is
/// every refusal of [`lower_to_llvm`].
pub fn lower_program_to_llvm(
    program: &LoweredMir,
    locate: Locate<'_>,
    target: &NativeTarget,
    exported: &[&str],
) -> Result<(Context, ModuleOp), PlironError> {
    let mut ctx = Context::new();
    mojito_dialect::register(&mut ctx).map_err(|error| refusal(&ctx, error))?;
    let module =
        import_concrete_program(&mut ctx, program, locate).map_err(|error| refusal(&ctx, error))?;
    lower_to_llvm(&mut ctx, module, target, exported)?;
    Ok((ctx, module))
}

/// Compile `lowered`, the lowered concrete program of `specialized`,
/// through the dialects, as [`crate::compile`] does under
/// [`crate::NativeLowering::Dialects`].
///
/// The whole program imports and lowers ([`lower_program_to_llvm`]), its
/// spans placed against `options.sources`, and the module then takes the
/// cleanup stage and the target attributes the MIR-to-LLVM lowering's
/// module takes. Every entry of `concrete_entries` is exported, as
/// upstream's `KGENCompiler` exports the function it compiles, but `main`
/// and `__toplevel__`, which the executable wrapper calls from the same
/// module.
///
/// # Errors
///
/// Every refusal of [`lower_program_to_llvm`], and an entry whose native
/// signature the MIR-to-LLVM lowering refuses.
pub(crate) fn compile_native(
    specialized: &SpecializedProgram,
    lowered: &LoweredMir,
    concrete_entries: &[String],
    options: &CompileOptions,
) -> Result<NativeModule, PlironError> {
    let wrapped: Vec<&str> = WRAPPED_ENTRIES
        .iter()
        .filter_map(|entry| specialized.entries.get(*entry).map(String::as_str))
        .collect();
    let exported: Vec<&str> = concrete_entries
        .iter()
        .map(String::as_str)
        .filter(|entry| !wrapped.contains(entry))
        .collect();
    let locate = |span: &SourceSpan| {
        let label = span.source.as_deref()?;
        let (_, text) = options.sources.iter().find(|(name, _)| name == label)?;
        let (line, column) = line_column(text, span.span.0)?;
        Some(SourcePoint {
            line: i64::try_from(line).ok()?,
            column: i64::try_from(column).ok()?,
            file: label.to_string(),
        })
    };
    let (mut context, module) =
        lower_program_to_llvm(lowered, &locate, &options.target, &exported)?;
    let functions = entry_facts(&context, lowered, concrete_entries, &options.target)?;
    crate::pipeline::timing("pliron-passes", || {
        crate::pipeline::Pipeline::run_pliron_passes(&mut context, module)
    })?;
    crate::lower::stamp_target_attributes(&context, module, &options.target);
    verify_module(&context, module)?;
    pliron::builtin::given_names::erase_given_names(&context, module.get_operation());
    let unhandled_error_declared = declares(&context, module, "mjrt_unhandled_error");
    Ok(NativeModule {
        context,
        module,
        functions,
        entries: specialized.entries.clone(),
        target: options.target.clone(),
        exe_wrapper_added: false,
        unhandled_error_declared,
    })
}

/// The entries the executable wrapper calls, in its module, so the
/// compile need not export them.
const WRAPPED_ENTRIES: [&str; 2] = ["main", "__toplevel__"];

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

/// The facts [`NativeModule`] keeps of each of `entries`, the functions
/// the JIT and the executable wrapper reach by name, by the native
/// signature both lowerings give a function
/// (`docs/notes/dialect-lowering.md`, decision 4).
fn entry_facts(
    ctx: &Context,
    program: &MirProgram,
    entries: &[String],
    target: &NativeTarget,
) -> Result<HashMap<String, FnMeta>, PlironError> {
    let structs = struct_field_index(&program.declarations);
    let layout = LayoutCx {
        target,
        structs: &structs,
    };
    entries
        .iter()
        .filter_map(|entry| program.functions.iter().find(|(name, _)| name == entry))
        .map(|(name, function)| {
            let declaration = program
                .declarations
                .functions
                .iter()
                .find(|declaration| declaration.lowered_name == *name);
            let signature = Signature::of(declaration);
            let slot_tys: Vec<_> = (0..signature.slot_count())
                .map(|slot| signature.param_ty(slot, function))
                .collect();
            let native = crate::lower::native_signature(
                ctx,
                name,
                signature,
                &slot_tys,
                &layout,
                &program.declarations,
            )?;
            Ok((name.clone(), FnMeta::of(&native, function)))
        })
        .collect()
}

/// Whether `module` holds a function named `symbol`.
fn declares(ctx: &Context, module: ModuleOp, symbol: &str) -> bool {
    module
        .get_body(ctx, 0)
        .deref(ctx)
        .iter(ctx)
        .filter_map(|op| Operation::get_op::<FuncOp>(op, ctx))
        .any(|func| func.get_symbol_name(ctx).to_string() == symbol)
}

#[cfg(test)]
mod tests;
