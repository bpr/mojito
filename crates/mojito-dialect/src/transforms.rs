//! The passes over the dialects: upstream's `Mojo/lib/Transforms`, its
//! `LowerSemanticCF`, and the MLIR passes its pipelines name.
//!
//! Each is a Pliron pass on its `builtin.module`, over the
//! `kgen.generator` ops before elaboration, the concrete program's
//! `kgen.func` ops after it, or both.
//!
//! Each is registered under its name ([`pass_named`]), which `mojito opt
//! --pass` and the golden cases under `tests/dialect_passes`
//! (`tests/dialect_pass_test.rs`) give it. The lowering through the
//! dialects runs them between the elaborator and `LowerToLLVMPipeline`
//! (`docs/notes/dialect-lowering.md`).
//!
//! A pass upstream nests on a function runs on each `kgen.generator` and
//! `kgen.func` alike ([`on_each_function`]).

pub mod automatic_inline;
pub mod callee_reads;
pub mod callees;
pub mod canonicalize;
pub mod check_lifetimes;
pub mod control_flow_utils;
pub mod cse;
pub mod dead_argument_elimination;
pub mod eliminate_dead_symbols;
pub mod eliminate_duplicate_functions;
pub mod ensure_no_parameters;
pub mod finish;
pub mod fold_utils;
pub(crate) mod forward_view;
mod generator_liveness;
pub mod hoist_trivial_invariants;
pub mod initializers;
pub mod inline_cost;
pub mod inline_parametric;
pub mod inlining_utils;
pub mod instantiation;
pub mod kgen_verifier;
pub mod lifecycle_calls;
pub mod list_displays;
pub mod lower_arg_conventions;
pub mod lower_lit;
pub mod lower_lit_ops;
pub mod lower_lit_types;
pub mod lower_semantic_cf;
pub mod mem_2_reg;
pub mod method_calls;
pub mod pack_spreads;
pub mod pointer_uses;
pub mod pre_elaboration;
pub mod rebinds;
pub mod remove_unused_params;
pub mod sccp;
pub mod simplify_cf;
pub mod spliced_lifecycles;
pub mod sroa;
pub mod stack_reuse;
pub mod storage_parts;
pub mod translation_check;
pub mod trivial_types;
pub mod unused_arguments;
pub mod unused_parameters;
pub mod verify_parameters;
pub mod witness_folds;

mod symbol_uses;

use mojito_symbol::symbol::MODULE_INITIALIZER;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::op::op_impls;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Guard, GuardedPass, NestedOpsPass, Pass, PassResult};
use pliron::result::Result;

use crate::kgen::ops::{FunctionLikeInterface, Signature};

use automatic_inline::AutomaticInlinePass;
use callees::Callees;
use canonicalize::CanonicalizePass;
use check_lifetimes::CheckLifetimesPass;
use cse::CsePass;
use dead_argument_elimination::DeadArgumentEliminationPass;
use eliminate_dead_symbols::EliminateDeadSymbolsPass;
use eliminate_duplicate_functions::EliminateDuplicateFunctionsPass;
use ensure_no_parameters::EnsureNoParametersPass;
use hoist_trivial_invariants::HoistTrivialInvariantsPass;
use inline_parametric::InlineParametricPass;
use kgen_verifier::KgenVerifierPass;
use lower_arg_conventions::LowerArgConventionsPass;
use lower_lit::LowerLitPass;
use lower_semantic_cf::LowerSemanticCfPass;
use mem_2_reg::Mem2RegPass;
use remove_unused_params::RemoveUnusedParamsPass;
use sccp::SccpPass;
use simplify_cf::SimplifyCfPass;
use sroa::SroaPass;
use stack_reuse::StackReusePass;
use trivial_types::TrivialTypes;
use verify_parameters::VerifyParametersPass;

/// A pass over a program's module, under the name `mojito opt --pass` gives
/// it.
pub struct RegisteredPass {
    pub name: &'static str,
    /// The pass over a module exporting the given symbols beside its entry
    /// roots.
    pub build: fn(&[String]) -> Box<dyn Pass>,
    /// Whether the pass runs over a module's `kgen.generator`s, as one
    /// upstream nests on both does or one of its pre-elaboration pipeline.
    pub generators: bool,
    /// Whether the pass runs over a module's `kgen.func`s, the elaborator's
    /// output, which no pass of upstream's pre-elaboration pipeline reads.
    pub concrete: bool,
}

/// The pass registered under `name`.
pub fn pass_named(name: &str) -> Option<&'static RegisteredPass> {
    REGISTERED.iter().find(|pass| pass.name == name)
}

/// Every registered pass's name.
pub fn pass_names() -> impl Iterator<Item = &'static str> {
    REGISTERED.iter().map(|pass| pass.name)
}

/// `pass` run on each `kgen.generator` and `kgen.func` of a module, as
/// upstream's pipelines nest one on either (`addNestedPass`).
///
/// The module initializer is left as it is: the VM reads its variables
/// once the program ends.
pub fn on_each_function(pass: impl Pass + 'static) -> NestedOpsPass {
    NestedOpsPass::new(GuardedPass::new(OptimizedFunction, pass))
}

/// Run `fold`, the body of the pass `name`, over the function `op` with what
/// a fold asks of its module, which the pass preserves; `fold` returns
/// whether it changed the function.
fn run_folding(
    name: &str,
    op: Ptr<Operation>,
    ctx: &mut Context,
    analyses: &mut AnalysisManager,
    fold: impl FnOnce(&mut Context, &TrivialTypes, &Callees) -> Result<bool>,
) -> Result<PassResult> {
    let Some(module) = op.deref(ctx).get_parent_op(ctx) else {
        return input_err!(
            op.deref(ctx).loc(),
            "`{name}` runs on a function of a `builtin.module`"
        );
    };
    analyses.compute_analysis::<TrivialTypes>(module, ctx)?;
    analyses.compute_analysis::<Callees>(module, ctx)?;
    let mut result = PassResult::default();
    if let (Some(types), Some(callees)) = (
        analyses.try_get_analysis::<TrivialTypes>(module),
        analyses.try_get_analysis::<Callees>(module),
    ) {
        result.ir_changed = IRStatus::from(fold(ctx, &types, &callees)?);
    }
    result.set_preserved::<TrivialTypes>();
    result.set_preserved::<Callees>();
    Ok(result)
}

/// Allows the functions [`on_each_function`] runs a pass on.
struct OptimizedFunction;

impl Guard for OptimizedFunction {
    fn is_allowed(&self, op: Ptr<Operation>, ctx: &Context) -> bool {
        op_impls::<dyn FunctionLikeInterface>(&*Operation::get_op_dyn(op, ctx))
            && Signature::of(ctx, op).is_ok_and(|signature| signature.symbol != MODULE_INITIALIZER)
    }
}

/// Upstream spells both of `eliminate-dead-symbols`' runs alike; the name
/// here says which of the two MIR registers it is.
const REGISTERED: &[RegisteredPass] = &[
    RegisteredPass {
        name: automatic_inline::ALWAYS_INLINE_PASS_NAME,
        build: |exports| Box::new(AutomaticInlinePass::at_level(0).exporting(exports)),
        generators: false,
        concrete: true,
    },
    RegisteredPass {
        name: automatic_inline::PASS_NAME,
        build: |exports| Box::new(AutomaticInlinePass::default().exporting(exports)),
        generators: false,
        concrete: true,
    },
    RegisteredPass {
        name: canonicalize::PASS_NAME,
        build: |_| Box::new(on_each_function(CanonicalizePass)),
        generators: true,
        concrete: true,
    },
    RegisteredPass {
        name: check_lifetimes::PASS_NAME,
        build: |_| Box::new(CheckLifetimesPass),
        generators: true,
        concrete: false,
    },
    RegisteredPass {
        name: cse::PASS_NAME,
        build: |_| Box::new(on_each_function(CsePass)),
        generators: true,
        concrete: true,
    },
    RegisteredPass {
        name: dead_argument_elimination::PASS_NAME,
        build: |exports| Box::new(DeadArgumentEliminationPass::new(exports)),
        generators: false,
        concrete: true,
    },
    RegisteredPass {
        name: "eliminate-dead-concrete-symbols",
        build: |exports| Box::new(EliminateDeadSymbolsPass::new(exports)),
        generators: false,
        concrete: true,
    },
    RegisteredPass {
        name: eliminate_dead_symbols::PASS_NAME,
        build: |exports| Box::new(EliminateDeadSymbolsPass::new(exports)),
        generators: true,
        concrete: false,
    },
    RegisteredPass {
        name: eliminate_duplicate_functions::PASS_NAME,
        build: |exports| Box::new(EliminateDuplicateFunctionsPass::new(exports)),
        generators: false,
        concrete: true,
    },
    RegisteredPass {
        name: ensure_no_parameters::PASS_NAME,
        build: |_| Box::new(EnsureNoParametersPass),
        generators: false,
        concrete: true,
    },
    RegisteredPass {
        name: hoist_trivial_invariants::PASS_NAME,
        build: |_| Box::new(on_each_function(HoistTrivialInvariantsPass)),
        generators: false,
        concrete: true,
    },
    RegisteredPass {
        name: inline_parametric::PASS_NAME,
        build: |_| Box::new(InlineParametricPass::default()),
        generators: true,
        concrete: false,
    },
    RegisteredPass {
        name: kgen_verifier::PASS_NAME,
        build: |_| Box::new(KgenVerifierPass),
        generators: false,
        concrete: true,
    },
    RegisteredPass {
        name: lower_arg_conventions::PASS_NAME,
        build: |_| Box::new(on_each_function(LowerArgConventionsPass)),
        generators: false,
        concrete: true,
    },
    RegisteredPass {
        name: lower_lit::PASS_NAME,
        build: |_| Box::new(LowerLitPass),
        generators: true,
        concrete: false,
    },
    RegisteredPass {
        name: lower_semantic_cf::PASS_NAME,
        build: |_| Box::new(LowerSemanticCfPass),
        generators: true,
        concrete: false,
    },
    RegisteredPass {
        name: mem_2_reg::PASS_NAME,
        build: |_| Box::new(on_each_function(Mem2RegPass)),
        generators: true,
        concrete: true,
    },
    RegisteredPass {
        name: remove_unused_params::PASS_NAME,
        build: |_| Box::new(RemoveUnusedParamsPass::default()),
        generators: true,
        concrete: false,
    },
    RegisteredPass {
        name: sccp::PASS_NAME,
        build: |_| Box::new(on_each_function(SccpPass)),
        generators: true,
        concrete: true,
    },
    RegisteredPass {
        name: simplify_cf::PASS_NAME,
        build: |_| Box::new(on_each_function(SimplifyCfPass)),
        generators: false,
        concrete: true,
    },
    RegisteredPass {
        name: sroa::PASS_NAME,
        build: |_| Box::new(on_each_function(SroaPass)),
        generators: true,
        concrete: true,
    },
    RegisteredPass {
        name: stack_reuse::PASS_NAME,
        build: |_| Box::new(on_each_function(StackReusePass)),
        generators: false,
        concrete: true,
    },
    RegisteredPass {
        name: verify_parameters::PASS_NAME,
        build: |_| Box::new(VerifyParametersPass),
        generators: true,
        concrete: false,
    },
];
