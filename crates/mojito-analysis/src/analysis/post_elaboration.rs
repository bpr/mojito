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
//! erases each function its walk left dead. Unlike that seam, no body is
//! verified after each pass: each pass reports whether it changed a body,
//! and the caller re-admits the program as concrete once, verifying only
//! the changed bodies (`mojito_mir::mir::ConcreteMir::rewrite_program`).

use super::automatic_inline::{ALWAYS_INLINE, AUTOMATIC_INLINE};
use super::canonicalize::CANONICALIZE;
use super::cse::CSE;
use super::dead_arguments::DEAD_ARGUMENT_ELIMINATION;
use super::dead_symbols::{
    ELIMINATE_DEAD_CONCRETE_SYMBOLS, called_functions, erase_dead_functions,
};
use super::duplicate_functions::ELIMINATE_DUPLICATE_FUNCTIONS;
use super::lower_lit::LOWER_MEMORY;
use super::mem2reg::{LOWER_ARG_CONVENTIONS, MEM_2_REG};
use super::pre_elaboration::{Pass, ProgramPass, run_call_graph_pass};
use super::sccp::SCCP;
use super::sroa::SROA;
use mojito_common::timing;
use mojito_mir::mir::MirProgram;

/// The post-elaboration pipeline, in order. It holds no program pass that
/// removes a function: the symbol passes around it run separately
/// ([`ELABORATED_SYMBOL_PASSES`]).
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

/// The symbol passes upstream runs over the elaborator's output before its
/// function pipeline, in order: `EliminateDuplicateFunctions`, then
/// `EliminateDeadSymbols`.
pub const ELABORATED_SYMBOL_PASSES: &[ProgramPass] = &[
    ELIMINATE_DUPLICATE_FUNCTIONS,
    ELIMINATE_DEAD_CONCRETE_SYMBOLS,
];

/// The symbol passes upstream's optimizing pipeline ends with, in order.
///
/// They run over the concrete program after [`POST_ELABORATION_PIPELINE`]:
/// `DeadArgumentElimination`, then `EliminateDeadSymbols`. The passes
/// upstream runs between the two (`ArgPromotion`, its later function
/// pipelines, and its closure and loop lowering) are not ported.
pub const FINAL_SYMBOL_PASSES: &[ProgramPass] =
    &[DEAD_ARGUMENT_ELIMINATION, ELIMINATE_DEAD_CONCRETE_SYMBOLS];

/// The symbol passes upstream's `-O0` pipeline ends with, in order.
///
/// They run over the concrete program after [`MANDATORY_PIPELINE`], whose
/// `always-inline` has already erased each callee it inlined at every
/// call: `EliminateDeadSymbols` alone.
pub const MANDATORY_SYMBOL_PASSES: &[ProgramPass] = &[ELIMINATE_DEAD_CONCRETE_SYMBOLS];

/// The pipeline the elaborator's output runs through, as upstream picks one
/// by its optimization level: [`Self::run`] over the bodies, then
/// [`Self::eliminate_symbols`] over the program.
///
/// Between the two the driver resolves each `kgen.source_loc`, which
/// upstream folds once inlining has built its call-site chain.
///
/// The body passes come in two parts: [`Self::final_body_passes`], every
/// pass after `lower-memory`, which the lowering through the dialects runs
/// over its `kgen.func` ops, and `lower-memory`, which runs over MIR
/// alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConcretePipeline {
    /// [`POST_ELABORATION_PIPELINE`], then [`FINAL_SYMBOL_PASSES`].
    Optimizing,
    /// [`MANDATORY_PIPELINE`], then [`MANDATORY_SYMBOL_PASSES`], with the
    /// pre- and post-elaboration pipelines off.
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
    /// `lower-memory` on: those the dialects also hold, with none after them
    /// MIR alone has.
    pub const fn final_body_passes(self) -> &'static [Pass] {
        let (_, last) = self.body_passes().split_at(self.first_final_pass());
        last
    }

    /// The symbol passes the pipeline ends with, in order.
    pub const fn symbol_passes(self) -> &'static [ProgramPass] {
        match self {
            Self::Optimizing => FINAL_SYMBOL_PASSES,
            Self::Mandatory => MANDATORY_SYMBOL_PASSES,
        }
    }

    /// Run [`Self::body_passes`] over every concrete function of `program`
    /// but `__toplevel__`, the call-graph passes over them callees first,
    /// erasing each function the inliner's walk leaves dead, unless
    /// `roots` names it.
    ///
    /// Each pass runs under its own timing span. Returns the index of each
    /// function some pass changed, ascending, in the function list the
    /// passes leave.
    pub fn run(self, program: &mut MirProgram, roots: &[String]) -> Vec<usize> {
        run_concrete_pipeline(self.body_passes(), program, roots)
    }

    /// [`Self::run`] without [`Self::final_body_passes`].
    pub fn run_before_final(self, program: &mut MirProgram, roots: &[String]) -> Vec<usize> {
        let (first, _) = self.body_passes().split_at(self.first_final_pass());
        run_concrete_pipeline(first, program, roots)
    }

    /// [`Self::run`] of [`Self::final_body_passes`] alone, over bodies
    /// [`Self::run_before_final`] has left.
    pub fn run_final(self, program: &mut MirProgram, roots: &[String]) -> Vec<usize> {
        run_concrete_pipeline(self.final_body_passes(), program, roots)
    }

    /// Run [`Self::symbol_passes`] over the concrete program `program`
    /// ([`run_symbol_passes`]).
    pub fn eliminate_symbols(self, program: &mut MirProgram, exports: &[String]) {
        run_symbol_passes(self.symbol_passes(), program, exports);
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

/// Run [`ELABORATED_SYMBOL_PASSES`] over the concrete program `program`
/// ([`run_symbol_passes`]).
pub fn eliminate_elaborated_symbols(program: &mut MirProgram, exports: &[String]) {
    run_symbol_passes(ELABORATED_SYMBOL_PASSES, program, exports);
}

/// Run `passes` over the concrete program `program`, which exports
/// `exports` beside its entry roots, each pass under its own timing span.
pub fn run_symbol_passes(passes: &[ProgramPass], program: &mut MirProgram, exports: &[String]) {
    for pass in passes {
        let _pass = timing::span(pass.name);
        (pass.run)(program, exports);
    }
}

/// Run `pipeline` over every concrete function of `program` but
/// `__toplevel__`, the call-graph passes over them callees first, each
/// pass under its own timing span, and after a call-graph pass that
/// [`CallGraphPass::erases_dead`] erase each function its walk left dead
/// that `roots` does not name; returns the index of each function some
/// pass changed, ascending, in the function list the passes leave.
///
/// [`CallGraphPass::erases_dead`]: super::pre_elaboration::CallGraphPass::erases_dead
fn run_concrete_pipeline(
    pipeline: &[Pass],
    program: &mut MirProgram,
    roots: &[String],
) -> Vec<usize> {
    let mut changed = vec![false; program.functions.len()];
    for pass in pipeline {
        let _pass = timing::span(pass.name());
        let MirProgram {
            functions,
            declarations,
            ..
        } = &mut *program;
        match pass {
            Pass::Program(_) => {}
            Pass::Bodies(pass) => {
                for row in pass.apply(functions, declarations) {
                    changed[row] = true;
                }
            }
            Pass::Body(pass) => {
                for ((name, function), changed) in functions.iter_mut().zip(&mut changed) {
                    // Module-scope (`__toplevel__`) variables keep their
                    // final values for the CLI/`bindings()` global dump, so
                    // no pass rewrites them.
                    if name != "__toplevel__" {
                        *changed |= pass.apply(name, function, declarations);
                    }
                }
            }
            Pass::CallGraph(pass) => {
                let called = pass.erases_dead.then(|| called_functions(functions));
                for row in run_call_graph_pass(pass, functions, declarations, None) {
                    changed[row] = true;
                }
                if let Some(called) = called {
                    let kept = erase_dead_functions(program, &called, roots);
                    changed = changed
                        .into_iter()
                        .zip(kept)
                        .filter_map(|(changed, kept)| kept.then_some(changed))
                        .collect();
                }
            }
        }
    }
    timing::count(
        "unchanged_functions",
        changed.iter().filter(|changed| !**changed).count() as u64,
    );
    changed
        .into_iter()
        .enumerate()
        .filter_map(|(at, changed)| changed.then_some(at))
        .collect()
}
