//! The pre-elaboration pipeline: passes over parametric MIR whose drops are
//! inserted, run before the elaborator instantiates it, as upstream runs its
//! pre-elaboration pass pipeline on parametric IR after destructor
//! insertion.
//!
//! It runs at two seams: over a program's own bodies
//! ([`pre_elaborate_program`]), where a [`ProgramPass`] or a
//! [`BodiesPass`] runs once over the whole program, a [`BodyPass`] over
//! each body, and a [`CallGraphPass`]
//! over each body callees first, and over each imported package body as it
//! is finished ([`finish_package_drops`], then [`finish_package_body`]),
//! where the body and call-graph passes run. Never per instance.

use super::automatic_inline::{ALWAYS_INLINE, AUTOMATIC_INLINE};
use super::canonicalize::CANONICALIZE;
use super::cse::CSE;
use super::dead_arguments::DEAD_ARGUMENT_ELIMINATION;
use super::dead_symbols::{ELIMINATE_DEAD_CONCRETE_SYMBOLS, ELIMINATE_DEAD_SYMBOLS};
use super::duplicate_functions::ELIMINATE_DUPLICATE_FUNCTIONS;
use super::elaborate_drops_function;
use super::hoist_trivial_invariants::HOIST_TRIVIAL_INVARIANTS;
use super::inline_parametric::INLINE_PARAMETRIC;
use super::lower_lit::{LOWER_LIT, LOWER_MEMORY, lower_lit_function};
use super::mem2reg::{LOWER_ARG_CONVENTIONS, MEM_2_REG};
use super::sccp::SCCP;
use super::simplify_cf::SIMPLIFY_CF;
use super::sroa::SROA;
use super::stack_reuse::STACK_REUSE;
use super::unused_params::REMOVE_UNUSED_PARAMS;
use mojito_common::timing;
use mojito_hir::hir::VarId;
use mojito_mir::mir::text::package::{FinishedPipeline, PackageBodies, Removals};
use mojito_mir::mir::{
    Const, MirDeclarations, MirFunction, MirFunctionDeclaration, MirInstr, MirProgram,
    instruction_regions, retire_unnamed_registers, trim_registers,
};
use mojito_types::param_expr::ParamId;
use std::collections::{HashMap, HashSet};

/// One pre-elaboration pass over a parametric body whose drops are
/// inserted.
pub struct BodyPass {
    /// The pass's name, as the verifier's findings after it spell it.
    pub name: &'static str,
    /// Rewrite the body, and say whether it changed: `false` is MLIR's
    /// `markAllAnalysesPreserved`, so a caller need not verify the body
    /// again.
    pub run: fn(&str, &mut MirFunction, &MirDeclarations) -> bool,
}

impl BodyPass {
    /// Run the pass over the body `name`, and say whether it changed. A
    /// changed body loses the types and spans of the registers the pass
    /// erased ([`retire_unnamed_registers`]), as MLIR erases them with
    /// the op.
    pub fn apply(
        &self,
        name: &str,
        function: &mut MirFunction,
        declarations: &MirDeclarations,
    ) -> bool {
        let changed = (self.run)(name, function, declarations);
        if changed {
            retire_unnamed_registers(function);
        }
        changed
    }
}

/// One pre-elaboration pass over a whole program, which may remove its
/// functions: upstream's module passes, such as `EliminateDeadSymbols`.
pub struct ProgramPass {
    /// The pass's name, as the verifier's findings after it spell it.
    pub name: &'static str,
    /// Rewrite the program, given the symbols it exports beside its entry
    /// roots.
    pub run: fn(&mut MirProgram, &[String]),
}

/// One pass over every body of a program at once, which removes none.
///
/// It reads every body before it rewrites any, as upstream's `LowerLIT`
/// rewrites its module: `lower-memory` reads each callee's parameter
/// bindings before it lowers a call.
pub struct BodiesPass {
    /// The pass's name, as the verifier's findings after it spell it.
    pub name: &'static str,
    /// Rewrite the bodies, and return the index of each body changed,
    /// ascending.
    pub run: BodiesRewrite,
}

impl BodiesPass {
    /// Run the pass over `functions`, and return the index of each body
    /// changed, ascending, each having lost the types and spans of the
    /// registers the pass erased, as [`BodyPass::apply`] retires them.
    pub fn apply(
        &self,
        functions: &mut [(String, MirFunction)],
        declarations: &MirDeclarations,
    ) -> Vec<usize> {
        let changed = (self.run)(functions, declarations);
        for &row in &changed {
            retire_unnamed_registers(&mut functions[row].1);
        }
        changed
    }
}

/// A [`BodiesPass`]'s rewrite of a program's named bodies, given its
/// declarations.
pub type BodiesRewrite = fn(&mut [(String, MirFunction)], &MirDeclarations) -> Vec<usize>;

/// One pre-elaboration pass over a body that reads the finished bodies of
/// its callees, as MLIR's inliner walks the call graph.
///
/// Upstream's `InlineParametric` is one, and so is its `RemoveUnusedParams`,
/// which walks its own call graph callees first.
///
/// A seam runs it over each body after every callee the body calls through
/// a callee it `follows`, so the callee arrives already rewritten. A callee
/// on a cycle of such calls has no body to read ([`Callees::body`]), or,
/// by its [`Cycles`], none from a caller on the same cycle, or none when it
/// only reaches such a cycle.
pub struct CallGraphPass {
    /// The pass's name, as the verifier's findings after it spell it.
    pub name: &'static str,
    /// Whether the pass reads the body of a callee so declared: the calls
    /// to one are the edges of the call graph it walks.
    pub follows: fn(&MirFunctionDeclaration, &MirDeclarations) -> bool,
    /// Which program callees on a cycle of followed calls have no body.
    pub cycles: Cycles,
    /// Whether the pass reads its callees' bodies whole, as an inliner
    /// splices them, rather than only their removals
    /// ([`Callees::unit_removals`]): the package seam then keeps a package
    /// body as its own run of the pass left it, for a caller's run to read.
    pub reads_bodies: bool,
    /// Whether a run that removed a function's arguments replaces the
    /// function, for every direct call, with its clone without them, as
    /// upstream's `RemoveUnusedParams` does: at the program seam
    /// ([`super::unused_params::clone_generator`]) and at the package seam
    /// ([`super::unused_params::package_clone`]), where each body's run
    /// first rewrites its calls of the package's clones
    /// ([`super::unused_params::rewrite_package_calls`]).
    pub clones: bool,
    /// Rewrite the body, and say whether it changed, as [`BodyPass::run`].
    pub run: fn(&str, &mut MirFunction, &MirDeclarations, &Callees<'_>) -> bool,
}

impl CallGraphPass {
    /// Run the pass over the body `name`, reading `callees`, and say
    /// whether it changed, retiring what it erased as [`BodyPass::apply`]
    /// does, so a caller's run reads a clean callee.
    pub fn apply(
        &self,
        name: &str,
        function: &mut MirFunction,
        declarations: &MirDeclarations,
        callees: &Callees<'_>,
    ) -> bool {
        let changed = (self.run)(name, function, declarations, callees);
        if changed {
            retire_unnamed_registers(function);
        }
        changed
    }
}

/// Which program callees on a cycle of followed calls a [`CallGraphPass`]
/// reads no body of.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cycles {
    /// Every one, as upstream's `RemoveUnusedParams` reads none.
    Refused,
    /// Every one, and every callee that reaches one along followed calls,
    /// as upstream's `InlineParametric` reads none: a callee whose body
    /// still calls into a cycle stays a call.
    Reached,
    /// Only one in the caller's own strongly connected component, as
    /// upstream's `AutomaticInline` (`canInlineCallee`) inlines a recursive
    /// callee into a caller outside its cycle.
    CallerComponent,
}

/// The callee bodies a [`CallGraphPass`] reads: the program's own, at the
/// program seam, and the imported package's.
pub struct Callees<'a> {
    /// The name of the body the pass is rewriting.
    caller: &'a str,
    /// Whether that body is a package body whose run made its clone
    /// ([`Self::cloned`]).
    cloned_caller: bool,
    program: Option<ProgramCallees<'a>>,
    /// The imported package, and the [`PIPELINE`] index of the running
    /// pass, whose own run over a package callee left the body read.
    package: Option<(&'a PackageBodies, usize)>,
    declarations: &'a MirDeclarations,
    follows: fn(&MirFunctionDeclaration, &MirDeclarations) -> bool,
    /// The pass's name, which keys the package's memo of the bodies that
    /// reach a cycle along the pass's own calls.
    pass: &'static str,
    cycles: Cycles,
}

impl Callees<'_> {
    /// The body of the callee `name` as its own run of this pass left it,
    /// when the pass follows it and it lies on no cycle of followed calls.
    ///
    /// A program callee comes rewritten, since the seam runs callees first;
    /// one on a cycle has none, or, under [`Cycles::CallerComponent`], none
    /// when the cycle holds the caller, or, under [`Cycles::Reached`], none
    /// when it reaches a cycle either.
    /// A package callee is finished on first use, which runs the pipeline
    /// over it in turn, and is read as that run's pass at the running
    /// pass's index left it ([`PackageBodies::staged`]), as upstream's pass
    /// manager runs each pass over every generator before the next; a
    /// package body never calls a program body, so no cycle crosses the
    /// seam. Finishing a body runs every call-graph pass, so a
    /// package callee's cycle is one of the calls any of them follows
    /// ([`followed_by_a_call_graph_pass`]): a cycle that mixes the passes'
    /// edges would otherwise reach the body being finished, and the
    /// package's cycle memo, by row, would answer one pass for another. A
    /// callee whose finish is under way on this thread lies on a cycle too,
    /// one a pass's rewrite closed ([`PackageBodies::finishing_body`]).
    pub fn body(&self, name: &str) -> Option<&MirFunction> {
        if self.defines(name) {
            self.program_body(name)
        } else {
            self.package_callee(name)
                .and_then(|(package, stage)| package.staged(name, stage))
        }
    }

    /// The removed arguments and parameters of a callee compiled in the
    /// caller's own unit, as [`Self::body`] finds it: the program's at the
    /// program seam, never a package's; the package's at the package seam,
    /// as its own run of this pass left them
    /// ([`PackageBodies::staged_removals`]). A program's call of a package
    /// callee that removed arguments names the callee's clone instead
    /// ([`Self::package_clone_removals`]).
    pub fn unit_removals(&self, name: &str) -> Option<(&[VarId], &[ParamId])> {
        if self.program.is_some() {
            self.program_body(name)
                .map(|body| (&body.removed_args[..], &body.removed_params[..]))
        } else {
            self.package_callee(name)
                .and_then(|(package, stage)| package.staged_removals(name, stage))
        }
    }

    /// Whether the unit holds the clone of `name` without its unused
    /// arguments ([`CallGraphPass::clones`]), which every direct call of
    /// `name` names: the program's, at the program seam, and at the package
    /// seam the running body's own once its run made it, or a package
    /// callee's whose calls [`Self::package_clone_removals`] rewrites.
    pub fn cloned(&self, name: &str) -> bool {
        if self.program.is_some() {
            self.defines(&mojito_symbol::symbol::removed_argument_symbol(name))
        } else if name == self.caller {
            self.cloned_caller
        } else {
            self.package_clone_removals(name).is_some()
        }
    }

    /// The arguments the package callee `name` removed, whose clone a
    /// direct call of it names instead, passing no operand for them, as
    /// upstream's `RemoveUnusedParams` rewrites a call of any generator the
    /// module materialized (`ignores_REMOVED_ARG` for a package's
    /// `ignores`): its removals as its own run of the pass at the running
    /// pass's index left them ([`PackageBodies::staged_removals`]), when
    /// they hold an argument.
    ///
    /// `None` for a callee the program defines, one of the running body's
    /// own clone family, whose self-calls the clone step rewrites, one the
    /// pass does not follow, one on a cycle through another body (a
    /// self-recursive callee's calls are rewritten, as upstream's `hanoi`'s
    /// are, and a longer cycle's not, as its `with_cycle_2`'s), and one
    /// this thread is finishing.
    pub fn package_clone_removals(&self, name: &str) -> Option<&[VarId]> {
        let generator = mojito_symbol::symbol::removed_argument_generator;
        if self.defines(name) || generator(name) == generator(self.caller) {
            return None;
        }
        let (package, stage) = self.package?;
        if package.finishing_body(name)
            || !package.contains(name)
            || !self
                .declarations
                .function(name)
                .is_some_and(|declaration| (self.follows)(declaration, self.declarations))
            || package.on_cycle_through_another(name, &package_successors)
        {
            return None;
        }
        package
            .staged_removals(name, stage)
            .map(|(args, _)| args)
            .filter(|args| !args.is_empty())
    }

    /// Whether the program defines `name`, at the program seam.
    fn defines(&self, name: &str) -> bool {
        self.program
            .as_ref()
            .is_some_and(|program| program.rows.contains_key(name))
    }

    /// The program's own body of `name`, as [`Self::body`] reads it.
    fn program_body(&self, name: &str) -> Option<&MirFunction> {
        let program = self.program.as_ref()?;
        let &row = program.rows.get(name)?;
        let readable = match program.cycles {
            Cycles::Refused => !program.cyclic.contains(&row),
            Cycles::Reached => !program.reaching.contains(&row),
            Cycles::CallerComponent => {
                program.components[row] != program.components[program.caller]
            }
        };
        (program.followed.contains(&row) && readable).then(|| &program.functions[row].1)
    }

    /// The imported package and the running pass's index, when the pass
    /// reads the package's body of `name` ([`Self::body`]).
    fn package_callee(&self, name: &str) -> Option<(&PackageBodies, usize)> {
        let (package, stage) = self.package?;
        // A clone of a body this thread is finishing has no body yet.
        if package.finishing_body(name)
            || !package.contains(name)
            || !self
                .declarations
                .function(name)
                .is_some_and(|declaration| (self.follows)(declaration, self.declarations))
        {
            return None;
        }
        let refused = match self.cycles {
            Cycles::Reached => {
                package.reaches_cycle(name, self.pass, &package_successors, &|callee| {
                    self.declarations
                        .function(callee)
                        .is_some_and(|declaration| (self.follows)(declaration, self.declarations))
                })
            }
            Cycles::Refused | Cycles::CallerComponent => {
                package.on_cycle(name, &package_successors)
            }
        };
        (!refused).then_some((package, stage))
    }
}

/// A registered pass, by the unit it rewrites.
pub enum Pass {
    Program(ProgramPass),
    Bodies(BodiesPass),
    Body(BodyPass),
    CallGraph(CallGraphPass),
}

impl Pass {
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Program(pass) => pass.name,
            Self::Bodies(pass) => pass.name,
            Self::Body(pass) => pass.name,
            Self::CallGraph(pass) => pass.name,
        }
    }
}

/// The pre-elaboration pipeline, in order: upstream's pass rounds
/// (`docs/pre-elaboration-optimization-plan.md`) as Mojito adopts them.
///
/// Upstream runs four rounds, each opening with `RemoveUnusedParams` and
/// `EliminateDeadSymbols` (the second after an `InlineParametric`), then a
/// generator pipeline: `SROA`, `Mem2Reg`, and `Canonicalizer` in the first;
/// the same with `SCCP` before the `Canonicalizer` in the second; an
/// `InlineParametric`, then `SROA`, `Mem2Reg`, and `Canonicalizer` in the
/// third; and `CSEPass` in the fourth. Mojito runs each of them, as `sroa`,
/// `mem-2-reg`, `sccp`, `canonicalize`, and `cse`. `lower-lit` has already
/// stored each by-value argument into an allocation of its own, which
/// `mem-2-reg` promotes to the one value upstream's parser passes it as.
pub const PIPELINE: &[Pass] = &[
    Pass::CallGraph(REMOVE_UNUSED_PARAMS),
    Pass::Program(ELIMINATE_DEAD_SYMBOLS),
    Pass::Body(SROA),
    Pass::Body(MEM_2_REG),
    Pass::Body(CANONICALIZE),
    Pass::CallGraph(INLINE_PARAMETRIC),
    Pass::CallGraph(REMOVE_UNUSED_PARAMS),
    Pass::Program(ELIMINATE_DEAD_SYMBOLS),
    Pass::Body(SROA),
    Pass::Body(MEM_2_REG),
    Pass::Body(SCCP),
    Pass::Body(CANONICALIZE),
    Pass::CallGraph(REMOVE_UNUSED_PARAMS),
    Pass::Program(ELIMINATE_DEAD_SYMBOLS),
    Pass::CallGraph(INLINE_PARAMETRIC),
    Pass::Body(SROA),
    Pass::Body(MEM_2_REG),
    Pass::Body(CANONICALIZE),
    Pass::CallGraph(REMOVE_UNUSED_PARAMS),
    Pass::Program(ELIMINATE_DEAD_SYMBOLS),
    Pass::Body(CSE),
];

/// Drop elaboration as a named pass, so a pass test can run it over MIR
/// text whose drops are not yet inserted.
///
/// The pipeline does not list it: every pipeline body already had its drops
/// inserted. Its output is structured, as every pipeline pass reads it.
pub const ELABORATE_DROPS: BodyPass = BodyPass {
    name: "elaborate-drops",
    run: |name, function, declarations| {
        *function = elaborate_drops_function(name, std::mem::take(function), declarations);
        true
    },
};

/// The pass registered under `name`: a [`PIPELINE`] pass, or one run only
/// on request (drop elaboration, `lower-lit`, `lower-memory`, and the
/// post-elaboration passes).
pub fn pass_named(name: &str) -> Option<&'static Pass> {
    PIPELINE
        .iter()
        .chain(REGISTERED)
        .find(|pass| pass.name() == name)
}

/// Every registered pass's name once, in the order the pipeline first runs
/// it, then the passes run only on request.
pub fn pass_names() -> impl Iterator<Item = &'static str> {
    let mut seen = std::collections::HashSet::new();
    PIPELINE
        .iter()
        .chain(REGISTERED)
        .map(Pass::name)
        .filter(move |name| seen.insert(*name))
}

/// Run [`PIPELINE`]'s body and call-graph passes over the body `name` of
/// the package `bodies`, recording its stages.
///
/// By pass index, it keeps the body after each call-graph pass that reads
/// bodies whole, and its removals after each other one, as
/// [`FinishedPipeline`] holds them: a body no pass changed since the last
/// one kept is left to that one.
///
/// Each call-graph pass reads a package callee at its own index
/// ([`Callees::body`]). Before a pass that [`CallGraphPass::clones`] runs,
/// each direct call of a package callee whose run removed an argument is
/// rewritten to name its clone ([`Callees::package_clone_removals`]); the
/// first such run that removes one of the body's own arguments makes the
/// body's clone ([`FinishedPipeline::clone`]), which the passes from the
/// next index finish on first use.
///
/// It runs [`PIPELINE`] from index `from`: zero for a body, and one past
/// the run that made it for a clone, whose removals as that run left them
/// are recorded at it.
///
/// In debug builds the body is verified after each pass, and each finding,
/// naming the pass, goes to `findings`.
///
/// A program pass has nothing to do here: a package body is finished only
/// when the elaborator first reaches it, so no finished body is dead.
pub fn run_pipeline(
    name: &str,
    mut function: MirFunction,
    declarations: &MirDeclarations,
    bodies: &PackageBodies,
    from: usize,
    findings: &mut Vec<String>,
) -> FinishedPipeline {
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
    let mut clone = None;
    // Whether a pass changed the body since the last one recorded.
    let mut changed = true;
    for (index, pass) in PIPELINE.iter().enumerate().skip(from) {
        match pass {
            Pass::Program(_) | Pass::Bodies(_) => {}
            Pass::Body(pass) => {
                changed |= run_body_pass(pass, name, &mut function, declarations, findings);
            }
            Pass::CallGraph(pass) => {
                let callees = Callees {
                    caller: name,
                    cloned_caller: clone.is_some(),
                    program: None,
                    package: Some((bodies, index)),
                    declarations,
                    follows: pass.follows,
                    pass: pass.name,
                    cycles: pass.cycles,
                };
                if pass.clones
                    && super::unused_params::rewrite_package_calls(
                        name,
                        &mut function,
                        declarations,
                        &callees,
                    )
                {
                    changed = true;
                    verify_after(pass.name, name, &function, declarations, findings);
                }
                if pass.apply(name, &mut function, declarations, &callees) {
                    changed = true;
                    verify_after(pass.name, name, &function, declarations, findings);
                }
                if pass.clones
                    && clone.is_none()
                    && let Some(seed) = super::unused_params::package_clone(
                        name,
                        &mut function,
                        declarations,
                        bodies,
                    )
                {
                    changed = true;
                    clone = Some((index, seed));
                }
                if pass.reads_bodies {
                    if changed {
                        stages.push((index, Some(function.clone())));
                        changed = false;
                    }
                } else {
                    removals.push((
                        index,
                        Removals {
                            args: function.removed_args.clone(),
                            params: function.removed_params.clone(),
                        },
                    ));
                }
            }
        }
    }
    // A body no later pass changed is the finished one.
    if !changed && let Some((_, last)) = stages.last_mut() {
        *last = None;
    }
    trim_registers(&mut function);
    FinishedPipeline {
        function,
        bodies: stages,
        removals,
        clone,
    }
}

/// The program seam: [`PIPELINE`] over `program`, its findings folded into
/// `invariant_errors`.
///
/// Each program pass runs once, given `exports`, the symbols the
/// compilation exports beside its entry roots; each body pass over every
/// function but `__toplevel__`; and each call-graph pass over the same
/// functions callees first, reading callees the program does not define
/// from `package`. Each finished body, `__toplevel__`'s included, then
/// counts the registers it names and no more ([`trim_registers`]), as
/// [`run_pipeline`]'s does.
pub fn pre_elaborate_program(
    program: &mut MirProgram,
    package: Option<&PackageBodies>,
    exports: &[String],
) {
    for (index, pass) in PIPELINE.iter().enumerate() {
        match pass {
            Pass::Program(pass) => {
                let _pass = timing::span(pass.name);
                (pass.run)(program, exports);
            }
            Pass::Bodies(pass) => {
                let _pass = timing::span(pass.name);
                let MirProgram {
                    functions,
                    declarations,
                    invariant_errors,
                } = &mut *program;
                for row in pass.apply(functions, declarations) {
                    let (name, function) = &functions[row];
                    verify_after(pass.name, name, function, declarations, invariant_errors);
                }
            }
            Pass::CallGraph(pass) => {
                let _pass = timing::span(pass.name);
                let changed = run_program_call_graph_pass(
                    pass,
                    &mut program.functions,
                    &mut program.declarations,
                    package.map(|package| (package, index)),
                );
                for row in changed {
                    let MirProgram {
                        functions,
                        declarations,
                        invariant_errors,
                    } = &mut *program;
                    let (name, function) = &functions[row];
                    verify_after(pass.name, name, function, declarations, invariant_errors);
                }
            }
            Pass::Body(pass) => {
                let _pass = timing::span(pass.name);
                let MirProgram {
                    functions,
                    declarations,
                    invariant_errors,
                } = &mut *program;
                for (name, function) in functions.iter_mut() {
                    // Module-scope (`__toplevel__`) variables keep their final
                    // values for the CLI/`bindings()` global dump, so no pass
                    // rewrites them.
                    if name != "__toplevel__" {
                        run_body_pass(pass, name, function, declarations, invariant_errors);
                    }
                }
            }
        }
    }
    for (_, function) in &mut program.functions {
        trim_registers(function);
    }
}

/// The package seam's finishing hook: [`run_pipeline`] over a body
/// [`finish_package_drops`] made, with the stages it recorded.
///
/// The body keeps its structured control flow, which the elaborator
/// instantiates as it is.
pub fn finish_package_body(
    name: &str,
    function: MirFunction,
    declarations: &MirDeclarations,
    bodies: &PackageBodies,
    from: usize,
    findings: &mut Vec<String>,
) -> FinishedPipeline {
    run_pipeline(name, function, declarations, bodies, from, findings)
}

/// The package seam's drops hook: a lowered body's drops inserted, then
/// `lower-lit`, which erases its lifetime-only markers and lowers its
/// memory.
///
/// It runs [`elaborate_drops_function`], then [`lower_lit_function`], as
/// the program seam lowers its bodies before the pipeline, so the pipeline
/// runs on stack allocations, loads, and stores, as upstream's runs after
/// `LowerLIT`; the pipeline and [`PackageBodies::on_cycle`]'s walk both
/// read the body it makes.
pub fn finish_package_drops(
    name: &str,
    function: MirFunction,
    declarations: &MirDeclarations,
) -> MirFunction {
    let mut function = elaborate_drops_function(name, function, declarations);
    lower_lit_function(name, &mut function, declarations);
    function
}

/// A verifier finding after the pass `pass` ran, naming the pass.
pub(super) fn pass_finding(pass: &str, finding: &str) -> String {
    format!("after pre-elaboration pass `{pass}`: {finding}")
}

/// Run the call-graph pass `pass` over every function of `functions`, a
/// program declared by `declarations`, but `__toplevel__`, each after the
/// callees it follows, and return the rows of the functions it changed.
/// A callee the program does not define it reads from `package`, at the
/// given [`PIPELINE`] index ([`Callees::body`]).
///
/// The order is the call graph's strongly connected components bottom-up,
/// as MLIR's inliner walks them; a function in a component of more than
/// one, or calling itself, is no callee's body, or no body to a caller in
/// its component, and under [`Cycles::Reached`] neither is one whose
/// followed calls reach such a function ([`Callees::body`]).
///
/// A pass that [`CallGraphPass::clones`] runs through
/// [`run_program_call_graph_pass`] instead.
pub(super) fn run_call_graph_pass(
    pass: &CallGraphPass,
    functions: &mut [(String, MirFunction)],
    declarations: &MirDeclarations,
    package: Option<(&PackageBodies, usize)>,
) -> Vec<usize> {
    let walk = CallGraphWalk::new(pass, functions, declarations);
    let mut changed = Vec::new();
    for &row in &walk.order {
        if walk.run(pass, row, functions, declarations, package) {
            changed.push(row);
        }
    }
    changed.sort_unstable();
    changed
}

/// [`run_call_graph_pass`] over a program's own bodies, which a pass that
/// [`CallGraphPass::clones`] adds to: after each run that removed a
/// function's arguments, the function's clone without them joins
/// `functions` and `declarations`, and every direct call of the function
/// names it ([`super::unused_params::clone_generator`]). Before each body's
/// run, `__toplevel__`'s included, its calls of a package callee whose own
/// run removed an argument are rewritten to name the package's clone
/// ([`Callees::package_clone_removals`]), as upstream rewrites a program's
/// call of a package's `ignores` to `ignores_REMOVED_ARG`. The rows
/// changed include each clone's.
pub(super) fn run_program_call_graph_pass(
    pass: &CallGraphPass,
    functions: &mut Vec<(String, MirFunction)>,
    declarations: &mut MirDeclarations,
    package: Option<(&PackageBodies, usize)>,
) -> Vec<usize> {
    if !pass.clones {
        return run_call_graph_pass(pass, functions, declarations, package);
    }
    let mut walk = CallGraphWalk::new(pass, functions, declarations);
    let callers = direct_callers(functions);
    let mut changed = Vec::new();
    for row in walk.order.clone() {
        if walk.rewrite_package_calls(pass, row, functions, declarations, package) {
            changed.push(row);
        }
        if walk.run(pass, row, functions, declarations, package) {
            changed.push(row);
        }
        let Some(clone) = super::unused_params::clone_generator(
            row,
            &walk.rows,
            callers
                .get(functions[row].0.as_str())
                .map_or(&[], Vec::as_slice),
            functions,
            declarations,
        ) else {
            continue;
        };
        changed.extend(clone.rewritten);
        if clone.added {
            let at = functions.len() - 1;
            walk.rows.insert(clone.name, at);
            if declarations
                .functions
                .last()
                .is_some_and(|declaration| (pass.follows)(declaration, declarations))
            {
                walk.followed.insert(at);
            }
            if walk.bottom_up.cyclic.contains(&row) {
                walk.bottom_up.cyclic.insert(at);
            }
            if walk.bottom_up.reaching.contains(&row) {
                walk.bottom_up.reaching.insert(at);
            }
            let component = walk.bottom_up.components[row];
            walk.bottom_up.components.push(component);
            changed.push(at);
        }
    }
    changed.sort_unstable();
    changed.dedup();
    changed
}

/// The rows of `functions` that call each callee directly
/// ([`mojito_mir::mir::direct_call_target`]), in their regions too, each
/// row once, ascending.
fn direct_callers(functions: &[(String, MirFunction)]) -> HashMap<String, Vec<usize>> {
    fn walk(block: &mojito_mir::mir::MirBlock, row: usize, out: &mut HashMap<String, Vec<usize>>) {
        for instruction in &block.instrs {
            if let Some(callee) = mojito_mir::mir::direct_call_target(instruction) {
                let rows = out.entry(callee.to_string()).or_default();
                if rows.last() != Some(&row) {
                    rows.push(row);
                }
            }
            for region in instruction_regions(instruction) {
                walk(region, row, out);
            }
        }
    }
    let mut callers = HashMap::new();
    for (row, (_, function)) in functions.iter().enumerate() {
        walk(&function.body, row, &mut callers);
    }
    callers
}

/// A [`CallGraphPass`]'s walk of a program's own bodies, callees first.
struct CallGraphWalk {
    rows: HashMap<String, usize>,
    /// The rows of the functions the pass follows.
    followed: HashSet<usize>,
    bottom_up: BottomUp,
    /// The rows in the order the pass runs over them.
    order: Vec<usize>,
}

impl CallGraphWalk {
    fn new(
        pass: &CallGraphPass,
        functions: &[(String, MirFunction)],
        declarations: &MirDeclarations,
    ) -> Self {
        let rows: HashMap<String, usize> = functions
            .iter()
            .enumerate()
            .map(|(row, (name, _))| (name.clone(), row))
            .collect();
        let followed: HashSet<usize> = declarations
            .functions
            .iter()
            .filter(|declaration| (pass.follows)(declaration, declarations))
            .filter_map(|declaration| rows.get(&declaration.lowered_name).copied())
            .collect();
        let mut bottom_up = bottom_up_order(functions, declarations, &rows, &followed);
        let order = std::mem::take(&mut bottom_up.order);
        Self {
            rows,
            followed,
            bottom_up,
            order,
        }
    }

    /// Run `pass` over the function at `row`, but `__toplevel__`; returns
    /// whether it changed.
    fn run(
        &self,
        pass: &CallGraphPass,
        row: usize,
        functions: &mut [(String, MirFunction)],
        declarations: &MirDeclarations,
        package: Option<(&PackageBodies, usize)>,
    ) -> bool {
        if functions[row].0 == "__toplevel__" {
            return false;
        }
        let mut function = std::mem::take(&mut functions[row].1);
        let callees = self.callees(pass, row, functions, declarations, package);
        let changed = pass.apply(&functions[row].0, &mut function, declarations, &callees);
        functions[row].1 = function;
        changed
    }

    /// Rewrite each direct call of a package callee in the function at
    /// `row`, `__toplevel__` included, to name the callee's clone
    /// ([`super::unused_params::rewrite_package_calls`]); returns whether
    /// it rewrote one.
    fn rewrite_package_calls(
        &self,
        pass: &CallGraphPass,
        row: usize,
        functions: &mut [(String, MirFunction)],
        declarations: &MirDeclarations,
        package: Option<(&PackageBodies, usize)>,
    ) -> bool {
        if package.is_none() {
            return false;
        }
        let mut function = std::mem::take(&mut functions[row].1);
        let callees = self.callees(pass, row, functions, declarations, package);
        let changed = super::unused_params::rewrite_package_calls(
            &functions[row].0,
            &mut function,
            declarations,
            &callees,
        );
        functions[row].1 = function;
        changed
    }

    /// The callees the function at `row` reads, `functions` holding its
    /// body taken out.
    fn callees<'a>(
        &'a self,
        pass: &CallGraphPass,
        row: usize,
        functions: &'a [(String, MirFunction)],
        declarations: &'a MirDeclarations,
        package: Option<(&'a PackageBodies, usize)>,
    ) -> Callees<'a> {
        Callees {
            caller: &functions[row].0,
            cloned_caller: false,
            program: Some(ProgramCallees {
                functions,
                rows: &self.rows,
                followed: &self.followed,
                cyclic: &self.bottom_up.cyclic,
                reaching: &self.bottom_up.reaching,
                components: &self.bottom_up.components,
                caller: row,
                cycles: pass.cycles,
            }),
            package,
            declarations,
            follows: pass.follows,
            pass: pass.name,
            cycles: pass.cycles,
        }
    }
}

/// The program's own bodies, as a [`CallGraphPass`] reads them.
struct ProgramCallees<'a> {
    functions: &'a [(String, MirFunction)],
    rows: &'a HashMap<String, usize>,
    /// The rows of the functions the pass follows.
    followed: &'a HashSet<usize>,
    /// The rows of the followed functions on a cycle of followed calls.
    cyclic: &'a HashSet<usize>,
    /// The rows of the followed functions whose followed calls reach a
    /// cycle of them, the cyclic rows included.
    reaching: &'a HashSet<usize>,
    /// The strongly connected component of each row.
    components: &'a [usize],
    /// The row of the function the pass is rewriting.
    caller: usize,
    cycles: Cycles,
}

/// Passes outside [`PIPELINE`] that [`pass_named`] still answers.
///
/// Upstream spells both runs of `EliminateDeadSymbols` alike, so the run
/// over the concrete program is registered under a name of its own.
const REGISTERED: &[Pass] = &[
    Pass::Body(ELABORATE_DROPS),
    Pass::Bodies(LOWER_LIT),
    Pass::Bodies(LOWER_MEMORY),
    Pass::Body(LOWER_ARG_CONVENTIONS),
    Pass::Body(SIMPLIFY_CF),
    Pass::Body(HOIST_TRIVIAL_INVARIANTS),
    Pass::Body(STACK_REUSE),
    Pass::CallGraph(AUTOMATIC_INLINE),
    Pass::CallGraph(ALWAYS_INLINE),
    Pass::Program(ELIMINATE_DUPLICATE_FUNCTIONS),
    Pass::Program(DEAD_ARGUMENT_ELIMINATION),
    Pass::Program(ProgramPass {
        name: "eliminate-dead-concrete-symbols",
        ..ELIMINATE_DEAD_CONCRETE_SYMBOLS
    }),
];

/// Run the body pass `pass` over the body `name`, verifying it after the
/// pass in debug builds when the pass changed it, and say whether it did.
fn run_body_pass(
    pass: &BodyPass,
    name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
    findings: &mut Vec<String>,
) -> bool {
    let changed = pass.apply(name, function, declarations);
    if changed {
        verify_after(pass.name, name, function, declarations, findings);
    }
    changed
}

/// In debug builds, verify the body `name` the pass `pass` changed, each
/// finding, naming the pass, going to `findings`.
fn verify_after(
    pass: &str,
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
    findings: &mut Vec<String>,
) {
    if cfg!(debug_assertions) {
        findings.extend(
            mojito_mir::mir::verify::verify_function_in(name, function, declarations)
                .into_iter()
                .map(|finding| pass_finding(pass, &finding)),
        );
    }
}

/// The callees `function`, the body of `name`, calls directly, by a call,
/// a resolved method call, a subscript call, a resolved operator, or an
/// iteration step, through a closure or a function value it makes, or as
/// the declared lifecycle member a drop, copy, or move runs
/// ([`mojito_mir::mir::lifecycle_callees`]), and the lifted bodies
/// it or its signature names
/// ([`mojito_mir::mir::named_lifted_bodies`]), that `followed` accepts,
/// each once, in its regions too.
fn followed_callees(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
    followed: impl Fn(&str) -> bool,
) -> Vec<String> {
    fn walk(block: &mojito_mir::mir::MirBlock, out: &mut Vec<String>) {
        for instruction in &block.instrs {
            match &**instruction {
                MirInstr::Call { func, .. } => out.push(func.0.to_string()),
                MirInstr::MethodCall {
                    resolved: Some(target),
                    ..
                }
                | MirInstr::BinOp {
                    resolved: Some(target),
                    ..
                } => out.push(target.to_string()),
                MirInstr::MakeClosure { function, .. }
                | MirInstr::Const {
                    k: Const::Function(function) | Const::FunctionInstance { function, .. },
                    ..
                } => out.push(function.to_string()),
                _ => out.extend(
                    mojito_mir::mir::instruction_subscript_call(instruction)
                        .map(|call| call.target.to_string()),
                ),
            }
            for region in instruction_regions(instruction) {
                walk(region, out);
            }
        }
    }
    let mut callees = Vec::new();
    walk(&function.body, &mut callees);
    callees.extend(mojito_mir::mir::lifecycle_callees(function, declarations));
    callees.extend(mojito_mir::mir::named_lifted_bodies(
        name,
        function,
        declarations,
    ));
    let mut seen = HashSet::new();
    callees.retain(|callee| followed(callee) && seen.insert(callee.clone()));
    callees
}

/// The callees of a package body's drop-elaborated body that a package
/// cycle walk follows ([`PackageBodies::on_cycle`]): those some call-graph
/// pass follows ([`followed_by_a_call_graph_pass`]).
fn package_successors(
    caller: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> Vec<String> {
    followed_callees(caller, function, declarations, |callee| {
        declarations
            .function(callee)
            .is_some_and(|declaration| followed_by_a_call_graph_pass(declaration, declarations))
    })
}

/// Whether some [`PIPELINE`] call-graph pass follows a callee so declared.
fn followed_by_a_call_graph_pass(
    declaration: &MirFunctionDeclaration,
    declarations: &MirDeclarations,
) -> bool {
    PIPELINE.iter().any(|pass| match pass {
        Pass::CallGraph(pass) => (pass.follows)(declaration, declarations),
        _ => false,
    })
}

/// The rows of a program callees first along the calls to followed rows.
struct BottomUp {
    order: Vec<usize>,
    /// The followed rows on a cycle of followed calls.
    cyclic: HashSet<usize>,
    /// The followed rows whose followed calls reach such a cycle, the
    /// cyclic rows included.
    reaching: HashSet<usize>,
    /// The strongly connected component of each row.
    components: Vec<usize>,
}

/// The rows of `functions` callees first along the calls to `followed`
/// rows (Tarjan's strongly connected components, which come out bottom-up),
/// the followed rows on a cycle of such calls, the followed rows reaching
/// one, and each row's component.
fn bottom_up_order(
    functions: &[(String, MirFunction)],
    declarations: &MirDeclarations,
    rows: &HashMap<String, usize>,
    followed: &HashSet<usize>,
) -> BottomUp {
    struct Tarjan<'a> {
        edges: Vec<Vec<usize>>,
        index: Vec<Option<usize>>,
        lowlink: Vec<usize>,
        on_stack: Vec<bool>,
        stack: Vec<usize>,
        next: usize,
        order: Vec<usize>,
        cyclic: HashSet<usize>,
        reaching: HashSet<usize>,
        components: Vec<usize>,
        followed: &'a HashSet<usize>,
    }
    impl Tarjan<'_> {
        fn visit(&mut self, row: usize) {
            self.index[row] = Some(self.next);
            self.lowlink[row] = self.next;
            self.next += 1;
            self.stack.push(row);
            self.on_stack[row] = true;
            for callee in self.edges[row].clone() {
                match self.index[callee] {
                    None => {
                        self.visit(callee);
                        self.lowlink[row] = self.lowlink[row].min(self.lowlink[callee]);
                    }
                    Some(index) if self.on_stack[callee] => {
                        self.lowlink[row] = self.lowlink[row].min(index);
                    }
                    Some(_) => {}
                }
            }
            if Some(self.lowlink[row]) == self.index[row] {
                let mut component = Vec::new();
                while let Some(member) = self.stack.pop() {
                    self.on_stack[member] = false;
                    self.components[member] = row;
                    component.push(member);
                    if member == row {
                        break;
                    }
                }
                let on_cycle = component.len() > 1 || self.edges[row].contains(&row);
                let followed: Vec<usize> = component
                    .iter()
                    .copied()
                    .filter(|member| self.followed.contains(member))
                    .collect();
                if on_cycle {
                    self.cyclic.extend(followed.iter().copied());
                }
                // Every callee outside the component popped first, so its
                // answer is final.
                if on_cycle
                    || component.iter().any(|member| {
                        self.edges[*member]
                            .iter()
                            .any(|callee| self.reaching.contains(callee))
                    })
                {
                    self.reaching.extend(followed);
                }
                self.order.extend(component);
            }
        }
    }
    let edges = functions
        .iter()
        .map(|(name, function)| {
            followed_callees(name, function, declarations, |callee| {
                rows.get(callee).is_some_and(|row| followed.contains(row))
            })
            .iter()
            .map(|callee| rows[callee])
            .collect()
        })
        .collect();
    let mut tarjan = Tarjan {
        edges,
        index: vec![None; functions.len()],
        lowlink: vec![0; functions.len()],
        on_stack: vec![false; functions.len()],
        stack: Vec::new(),
        next: 0,
        order: Vec::with_capacity(functions.len()),
        cyclic: HashSet::new(),
        reaching: HashSet::new(),
        components: vec![0; functions.len()],
        followed,
    };
    for row in 0..functions.len() {
        if tarjan.index[row].is_none() {
            tarjan.visit(row);
        }
    }
    BottomUp {
        order: tarjan.order,
        cyclic: tarjan.cyclic,
        reaching: tarjan.reaching,
        components: tarjan.components,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_registered_pass_resolves_by_a_unique_name() {
        let names: Vec<_> = pass_names().collect();
        let unique: std::collections::BTreeSet<_> = names.iter().collect();
        assert_eq!(unique.len(), names.len(), "{names:?}");
        for name in names {
            assert_eq!(pass_named(name).map(Pass::name), Some(name));
        }
        assert!(pass_named("elaborate-drops").is_some());
        assert!(pass_named("eliminate-dead-symbols").is_some());
        assert!(pass_named("canonicalize").is_some());
        assert!(pass_named("sccp").is_some());
        assert!(pass_named("remove-unused-params").is_some());
        assert!(pass_named("inline-parametric").is_some());
        assert!(pass_named("sroa").is_some());
        assert!(pass_named("mem-2-reg").is_some());
        assert!(pass_named("lower-arg-conventions").is_some());
        assert!(pass_named("lower-memory").is_some());
        assert!(pass_named("cse").is_some());
        assert!(pass_named("eliminate-duplicate-functions").is_some());
        assert!(pass_named("automatic-inline").is_some());
        assert!(pass_named("no-such-pass").is_none());
    }

    #[test]
    fn a_package_cycle_walk_follows_the_destructor_a_drop_runs() {
        let input = include_bytes!(
            "../../../../tests/mir_passes/elaborate-drops/destructor_closes_cycle.mir"
        );
        let program = mojito_mir::mir::text::load_artifact(input, "destructor_closes_cycle.mir")
            .expect("the case loads")
            .program;
        let declarations = &program.declarations;
        let lowered = |name: &str| {
            program
                .functions
                .iter()
                .find(|(function, _)| function == name)
                .map(|(_, function)| function.clone())
                .expect("the case holds the function")
        };
        let callees = |name: &str, function: &MirFunction| {
            followed_callees(name, function, declarations, |_| true)
        };
        // `touch`'s lowered body names no destructor: its drop of `s` does.
        assert!(!callees("touch", &lowered("touch")).contains(&"S.__deinit__".to_string()));
        let dropped = finish_package_drops("touch", lowered("touch"), declarations);
        assert!(callees("touch", &dropped).contains(&"S.__deinit__".to_string()));
        let destructor =
            finish_package_drops("S.__deinit__", lowered("S.__deinit__"), declarations);
        assert!(callees("S.__deinit__", &destructor).contains(&"touch".to_string()));
    }
}
