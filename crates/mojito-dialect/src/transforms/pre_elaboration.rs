//! The pre-elaboration pipeline over a program's `kgen.generator` ops.
//!
//! Upstream builds it on the module right after `LowerLIT`
//! (`lib/Compiler/Pipeline/Pipeline.cpp`), so every pass reads the
//! program's generators. [`PIPELINE`] lists its passes in MIR's
//! `analysis::PIPELINE` order and under its names, each as the dialects
//! hold it.
//!
//! [`run_pipeline`] is a loop over the list rather than a Pliron
//! `PassManager`: a call-graph pass reads the package's finished bodies
//! across a [`PackageSeam`] that borrows them, and a pass manager holds
//! `'static` passes. A package body is finished by MIR's copy of the
//! pipeline at the package seam, whose stages a call-graph pass here reads
//! by the same index.

use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::input_err_noloc;
use pliron::op::Op;
use pliron::operation::verify_operation;
use pliron::pass::{AnalysisManager, Pass};
use pliron::printable::Printable;
use pliron::result::Result;

use mojito_mir::mir::text::package::PackageBodies;
use mojito_mir::mir::{MirDeclarations, MirFunction};

use super::callees::PackageSeam;
use super::eliminate_dead_symbols::{self, EliminateDeadSymbolsPass};
use super::inline_parametric::{self, inline_parametric};
use super::pass_named;
use super::remove_unused_params::{self, remove_unused_params};
use crate::kgen::call::verify_symbol_uses;
use crate::kgen::module::linked_package;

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
    /// The name MIR's copy of the pass runs under.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Body(name) => name,
            Self::EliminateDeadSymbols => eliminate_dead_symbols::PASS_NAME,
            Self::RemoveUnusedParams => remove_unused_params::PASS_NAME,
            Self::InlineParametric => inline_parametric::PASS_NAME,
        }
    }
}

/// The pre-elaboration pipeline, in order: upstream's four pass rounds, as
/// MIR's `analysis::PIPELINE` lists them, index for index.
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
    /// The bodies of the package the module links, as MIR's package seam
    /// finishes them, and the callees a package cycle walk follows
    /// ([`PackageSeam::successors`]).
    pub package: Option<PackageInputs<'a>>,
}

/// The package seam [`run_pipeline`]'s call-graph passes read across.
#[derive(Clone, Copy)]
pub struct PackageInputs<'a> {
    pub bodies: &'a PackageBodies,
    pub successors: &'a dyn Fn(&str, &MirFunction, &MirDeclarations) -> Vec<String>,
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

/// Run `pass`, the pipeline's pass at `stage`, over `module`.
fn run_pass(
    ctx: &mut Context,
    module: ModuleOp,
    inputs: &PipelineInputs<'_>,
    stage: usize,
    pass: PreElaborationPass,
) -> Result<()> {
    let seam = inputs.package.map(|package| PackageSeam {
        bodies: package.bodies,
        stage,
        successors: package.successors,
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
