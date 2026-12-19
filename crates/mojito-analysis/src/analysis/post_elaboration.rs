//! The post-elaboration pipeline: passes over each concrete function the
//! elaborator emits, as upstream's first optimization pipeline runs after
//! `ElaborateGenerators`. Folding here sees what only an instance knows: a
//! compile-time parameter read is a constant once the elaborator answers it.
//!
//! The body passes are the pre-elaboration pipeline's own, but
//! `lower-arg-conventions`, which only the concrete program's pipelines run
//! (this one and [`MANDATORY_PIPELINE`]; the elaborator also runs its
//! caller half, `mojito_mir::mir::load_register_passable_operands`, over each
//! compile-time application's fragment), and its call-graph pass is
//! `automatic-inline`, which nests a function pipeline of its own and
//! erases each function its walk left dead. The lists name the passes the
//! dialects' `finish_concrete` runs over the elaborator's `kgen.func` ops
//! ([`ConcretePipeline::final_body_passes`]); the MIR passes of the same
//! names remain for `mojito opt` and the pass goldens.

use super::automatic_inline::{ALWAYS_INLINE, AUTOMATIC_INLINE};
use super::canonicalize::CANONICALIZE;
use super::cse::CSE;
use super::lower_lit::LOWER_MEMORY;
use super::mem2reg::{LOWER_ARG_CONVENTIONS, MEM_2_REG};
use super::pre_elaboration::Pass;
use super::sccp::SCCP;
use super::sroa::SROA;

/// The post-elaboration pipeline, in order. It holds no program pass that
/// removes a function: the symbol passes around it run separately.
///
/// It opens with `lower-memory`, the memory half of upstream's `LowerLIT`,
/// which Mojito runs after elaboration, so every pass after it reads
/// stack allocations, GEPs, loads, and stores, as upstream's do.
///
/// The rest is upstream's first optimization pipeline after elaboration as
/// Mojito adopts it: `LowerArgConventions` (its callee half, which stores each
/// register-passable argument into a temporary) and `Mem2Reg` on every
/// function, then `AutomaticInline` with its nested function pipeline
/// (`automatic-inline`), then the guaranteed `SROA`, `Mem2Reg`, and
/// `Canonicalizer`, and last `SROA`, `Mem2Reg`, `SCCP`, `Canonicalizer`, and
/// `CSEPass`. Upstream's `RaiseForLoops` and `LoopUnrolling` between those
/// two runs are not ported.
pub const POST_ELABORATION_PIPELINE: &[Pass] = &[
    Pass::Bodies(LOWER_MEMORY),
    Pass::Body(LOWER_ARG_CONVENTIONS),
    Pass::Body(MEM_2_REG),
    Pass::CallGraph(AUTOMATIC_INLINE),
    Pass::Body(SROA),
    Pass::Body(MEM_2_REG),
    Pass::Body(CANONICALIZE),
    Pass::Body(SROA),
    Pass::Body(MEM_2_REG),
    Pass::Body(SCCP),
    Pass::Body(CANONICALIZE),
    Pass::Body(CSE),
];

/// The pipeline the driver runs over the concrete program with the pre-
/// and post-elaboration pipelines off.
///
/// It opens with `lower-memory`, as [`POST_ELABORATION_PIPELINE`] does, then
/// runs upstream's first optimization pipeline as it holds at every
/// optimization level: `lower-arg-conventions` loads each by-address `read`
/// operand an instance proves register-passable (upstream's `imm_mem`
/// lowered to `imm`), and `Mem2Reg` promotes the temporaries it leaves,
/// then `always-inline` inlines each `@always_inline`
/// callee, folding each single-exit scope it leaves, as upstream's
/// `AutomaticInline` does at `-O0`, and last the guaranteed `SROA`,
/// `Mem2Reg`, and `Canonicalizer`, which leave an inlined intrinsic's
/// immediate operand (an `llvm_intrinsic` index) the constant it is.
pub const MANDATORY_PIPELINE: &[Pass] = &[
    Pass::Bodies(LOWER_MEMORY),
    Pass::Body(LOWER_ARG_CONVENTIONS),
    Pass::Body(MEM_2_REG),
    Pass::CallGraph(ALWAYS_INLINE),
    Pass::Body(SROA),
    Pass::Body(MEM_2_REG),
    Pass::Body(CANONICALIZE),
];

/// The pipeline the elaborator's output runs through, as upstream picks one
/// by its optimization level.
///
/// The body passes come in two parts: [`Self::final_body_passes`], every
/// pass after `lower-memory`, which the dialects run over the elaborator's
/// `kgen.func` ops, and `lower-memory`, which the program's MIR runs before
/// the elaborator imports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConcretePipeline {
    /// [`POST_ELABORATION_PIPELINE`], then upstream's
    /// `DeadArgumentElimination` and `EliminateDeadSymbols`.
    Optimizing,
    /// [`MANDATORY_PIPELINE`], then `EliminateDeadSymbols`, with the pre-
    /// and post-elaboration pipelines off.
    Mandatory,
}

impl ConcretePipeline {
    /// The passes over each body, in order.
    pub const fn body_passes(self) -> &'static [Pass] {
        match self {
            Self::Optimizing => POST_ELABORATION_PIPELINE,
            Self::Mandatory => MANDATORY_PIPELINE,
        }
    }

    /// The last of [`Self::body_passes`], in order, from the first after
    /// `lower-memory` on.
    pub const fn final_body_passes(self) -> &'static [Pass] {
        let (_, last) = self.body_passes().split_at(self.first_final_pass());
        last
    }

    /// The position of the first of [`Self::final_body_passes`]: the
    /// first pass after `lower-memory`, the pass over every body that opens
    /// the pipeline.
    const fn first_final_pass(self) -> usize {
        let passes = self.body_passes();
        let mut at = 0;
        while at < passes.len() && matches!(passes[at], Pass::Bodies(_)) {
            at += 1;
        }
        at
    }
}
