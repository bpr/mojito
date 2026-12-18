//! `automatic-inline`: upstream's `AutomaticInline`
//! (`lib/Transforms/AutomaticInline.cpp`), which its first optimization
//! pipeline after elaboration runs over the concrete program.
//!
//! It walks the call graph's strongly connected components bottom-up. Each
//! function first takes the bodies of its callees, which arrive already
//! rewritten, then runs [`AUTOMATIC_INLINE_PIPELINE`], as upstream's
//! `completeFunctionProcessing` runs its nested function pipeline over
//! every function, inlined into or not. A callee is inlined when it lies
//! outside the caller's component (`canInlineCallee`), so a recursive
//! callee inlines once into a caller outside its cycle, and when
//! `shouldInlineCallee` admits it: an always-inline callee at any size, an
//! undecorated one whose [`inline_cost`] is below
//! [`AUTOMATIC_INLINE_SIZE_BOUND`], and never a `@no_inline` one
//! ([`Admission::Automatic`]). The splice is `inline-parametric`'s, over
//! callees with no binders left; what it keeps a call there, it keeps here.
//!
//! The pass names registers as a function op's values are numbered: each
//! body counts only the registers it names ([`settle_registers`]) before
//! the splices and before each nested pass, so a splice numbers its callee
//! from the caller's highest register, and a pass's new values follow the
//! highest the body names at its start. After elaboration the splice takes
//! a direct `call` alone, as upstream's call graph holds no other edge,
//! and adds nothing upstream's `inlineRegion` does not: what a splice
//! leaves unread stays for the nested pipeline's `canonicalize`, so `sroa`
//! and `mem-2-reg` see it as upstream's do.
//!
//! Once the walk ends, each function it left dead goes, as upstream's
//! `runOnOperation` erases each its `isFunctionDead` finds: no root,
//! called when the walk began, named by nothing but a direct call, and
//! called by no function that stays
//! ([`super::dead_symbols::erase_dead_functions`]). A body pass cannot
//! remove a function, so the seam that runs the walk over the whole
//! program erases them ([`CallGraphPass::erases_dead`]).
//!
//! [`inline_cost`]: super::inline_parametric::inline_cost

use super::canonicalize::CANONICALIZE;
use super::cse::CSE;
use super::hoist_trivial_invariants::HOIST_TRIVIAL_INVARIANTS;
use super::inline_parametric::{Admission, inline_calls, is_inlined_before_elaboration};
use super::mem2reg::MEM_2_REG;
use super::pre_elaboration::{BodyPass, CallGraphPass, Callees, Cycles};
use super::simplify_cf::SIMPLIFY_CF;
use super::sroa::SROA;
use super::stack_reuse::STACK_REUSE;
pub use mojito_mir::mir::inline_cost::AUTOMATIC_INLINE_SIZE_BOUND;
use mojito_mir::mir::inline_cost::{OPTIMIZING_LEVEL, automatic_inline_threshold};
use mojito_mir::mir::{MirDeclarations, MirFunction, settle_registers};

pub const AUTOMATIC_INLINE: CallGraphPass = CallGraphPass {
    name: "automatic-inline",
    follows: |_, _| true,
    cycles: Cycles::CallerComponent,
    reads_bodies: true,
    clones: false,
    erases_dead: true,
    run: automatic_inline,
};

/// `always-inline`: [`AUTOMATIC_INLINE`] at upstream's `-O0`, the
/// mandatory inliner.
///
/// It inlines every call to an `@always_inline` callee of any flavor into
/// a concrete body, callees first, and nothing else, as upstream's
/// `AutomaticInline` does at optimization level 0, where
/// `getInlineThreshold` is 0 and the nested function pipeline is empty. It
/// is the one inlining the driver runs with the pre- and post-elaboration
/// pipelines off, so a `kgen.source_loc` in an always-inline body still
/// reports its caller's site, and a builtin constructor of a zero-size
/// result never reaches a backend as a call. It follows only the calls of
/// always-inline callees, which give the same splices as upstream's whole
/// call graph does for a program the pin accepts, since the pin rejects a
/// cycle of always-inline calls.
pub const ALWAYS_INLINE: CallGraphPass = CallGraphPass {
    name: "always-inline",
    follows: |declaration, _| is_inlined_before_elaboration(declaration),
    cycles: Cycles::CallerComponent,
    reads_bodies: true,
    clones: false,
    erases_dead: true,
    run: |name, function, declarations, callees| {
        run_automatic_inline(0, name, function, declarations, callees)
    },
};

/// The function pipeline upstream's `AutomaticInline` nests, in order, as
/// Mojito adopts it.
///
/// It is `SimplifyCF`, `SROA`, `Mem2Reg`, `Canonicalizer`, `CSEPass`,
/// `HoistTrivialInvariants`, `Canonicalizer`, `SimplifyCF`, `SROA`,
/// `Mem2Reg`, `StackReuse`, `CSEPass`, and `Canonicalizer`.
pub const AUTOMATIC_INLINE_PIPELINE: &[BodyPass] = &[
    SIMPLIFY_CF,
    SROA,
    MEM_2_REG,
    CANONICALIZE,
    CSE,
    HOIST_TRIVIAL_INVARIANTS,
    CANONICALIZE,
    SIMPLIFY_CF,
    SROA,
    MEM_2_REG,
    STACK_REUSE,
    CSE,
    CANONICALIZE,
];

/// Inline into `function` the callees [`AUTOMATIC_INLINE`] admits, then run
/// [`AUTOMATIC_INLINE_PIPELINE`] over it; returns whether either changed
/// it.
pub fn automatic_inline(
    name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    callees: &Callees<'_>,
) -> bool {
    run_automatic_inline(OPTIMIZING_LEVEL, name, function, declarations, callees)
}

/// Upstream's `AutomaticInline` at `optimization_level` over `function`:
/// the callees its threshold admits ([`automatic_inline_threshold`]), then
/// [`AUTOMATIC_INLINE_PIPELINE`] from level 1, as upstream's builder adds
/// no nested pass below it; returns whether either changed it.
fn run_automatic_inline(
    optimization_level: u8,
    name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    callees: &Callees<'_>,
) -> bool {
    let admission = Admission::Automatic {
        bound: automatic_inline_threshold(optimization_level),
    };
    settle_registers(function);
    let inlined = inline_calls(name, function, declarations, callees, admission);
    let pipeline = if optimization_level < 1 {
        &[][..]
    } else {
        AUTOMATIC_INLINE_PIPELINE
    };
    let changed = pipeline.iter().fold(inlined, |changed, pass| {
        settle_registers(function);
        pass.apply(name, function, declarations) | changed
    });
    settle_registers(function);
    changed
}
