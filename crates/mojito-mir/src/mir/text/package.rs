//! The compiled package container, one file per package.
//!
//! It holds its one module table, which holds the record its importer's link reads for each of its source
//! modules, one record per library declaration (both
//! `mojito_checked::package`), and each of its bodies as the check left
//! it: one record per lowering unit (`mojito_checked::unit::CheckedUnit`),
//! a declaration's checked syntax and the facts the check recorded for it.
//! An importer maps the file and decodes its header eagerly; it reads the declaration directory in place, a declaration's record the
//! first time one of its phases looks one of its names up (as upstream's
//! importer resolves a declaration from bytecode on first lookup), a
//! module's link record when its link reaches the module, and a unit only
//! when the elaborator first reaches one of its functions: it lowers the
//! unit then (HIR region tree, MIR), and the reached body's finish
//! elaborates its drops. Each
//! unit's lowering and each body's finish read the package's declarations
//! through a view of their own, so a record one of them reaches that does
//! not decode is that body's verdict, never another's. Upstream's
//! precompiled package likewise holds each body's IR as its parser wrote it
//! and its semantic checks validated it, and its importer lowers its
//! semantic control flow and runs its lifetime pass on each body it
//! materializes (`docs/notes/upstream-package-contents.md`). A body's
//! finish may make a `_REMOVED_ARG` clone of it, as upstream's
//! `RemoveUnusedParams` clones a generator the module materialized: the
//! clone's declaration joins the package's declarations, and its body,
//! held beside its generator's, is finished on first use of its name.
//!
//! The container is a header followed by records:
//!
//! ```text
//! <PACKAGE_FORMAT, the line "mojito-package N">
//! <the header's length, 8 bytes little-endian>
//! <the header, as bytecode>
//! <the payload: every record, as bytecode, then the type section>
//! ```
//!
//! The type section holds every type the records hold once, and a record
//! refers to a type by its index there, as MLIR bytecode's attribute and
//! type section holds each type once per file; an importer decodes an
//! entry the first time a record refers to it
//! (`mojito_types::type_section`).
//!
//! The header names the package and the compiler that built it, and holds
//! the payload ranges of the type section and of the declaration directory
//! (`mojito_checked::package::DeclarationDirectory`). That directory holds
//! every name once, in one string section, and places every module's link
//! record, every declaration's record, and every function's unit: one row
//! per function names it once and holds its declaration, its runtime
//! parameter count, its reference parameter mask, and the range of the
//! unit it lowers from, as an MLIR function op names its symbol once and
//! holds its region. Every record is postcard bytecode; a link module
//! record and a declaration's checker residue are opaque here, since the
//! linker and the checker that read them sit above MIR. No part of a
//! package is MIR.

use crate::mir::{MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration, MirProgram};
pub use mojito_checked::package::{
    DeclarationRecords, LibraryRoot, PackageBytes, PackageDeclarations,
};
use mojito_checked::package::{
    LoweredDeclaration, PackageScope, PackagedBody, Payload, ProgramConstants, ProgramOverloads,
    ReachedFailures,
};
use mojito_checked::unit::{CheckedUnit, UnitProgram};
use mojito_common::timing;
use mojito_hir::hir::VarId;
use mojito_types::param_expr::ParamId;
use mojito_types::type_section::encoding_types;
use std::collections::HashMap;
use std::fmt;
use std::ops::Range;
use std::sync::{Arc, Mutex, OnceLock};

/// The container format this compiler writes and reads.
pub const PACKAGE_FORMAT: &str = "mojito-package 361";

/// Who built a package from what: an importer refuses a package another
/// compiler built, whose identity covers the library's sources.
///
/// It names no library root: a package names each file relative to its
/// library's root ([`LibraryRoot`]), and its importer joins its own.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PackageHeader {
    /// The package's name (`std`).
    pub package: String,
    /// The identity of the compiler build that wrote it.
    pub compiler: String,
}

/// A read package: its header, and its modules,
/// declarations, and bodies, each decoded on demand.
#[derive(Debug)]
pub struct Package {
    pub header: PackageHeader,
    /// Its module table and declaration records.
    pub declarations: Arc<PackageDeclarations>,
    pub bodies: PackageBodies,
}

/// A package's function bodies, each lowered from its unit the first time
/// it is asked for, then finished as its importer finishes a body it
/// lowers itself.
#[derive(Debug)]
pub struct PackageBodies {
    payload: Payload,
    /// The library root its importer reads its units' files under.
    root: LibraryRoot,
    /// The package's declarations, whose function table places each
    /// function's unit.
    package: Arc<PackageDeclarations>,
    /// Every module of the package, which a unit's lowering reaches, as
    /// its build's did.
    modules: Arc<[bool]>,
    /// Each unit lowered so far, by where its record starts.
    units: Mutex<HashMap<usize, Arc<OnceLock<LoweredUnit>>>>,
    /// Each function table row's body, once finished.
    decoded: Vec<OnceLock<FinishedBody>>,
    /// Whether each row's function lies on a cycle of the calls
    /// [`Self::on_cycle`] was asked about, once answered.
    cycles: Mutex<HashMap<usize, bool>>,
    /// Whether each row's function lies on such a cycle through another
    /// body ([`Self::on_cycle_through_another`]), once answered.
    longer_cycles: Mutex<HashMap<usize, bool>>,
    /// Whether each row's function reaches a cycle along the calls a pass,
    /// by its name, follows ([`Self::reaches_cycle`]), once answered: keyed
    /// by the pass, since each pass follows its own subset of the calls
    /// [`Self::cycles`] answers over.
    reaching: Mutex<HashMap<(usize, &'static str), bool>>,
    /// Each row's callees [`Self::on_cycle`] follows, which `successors`
    /// reads from its lowered body, once listed.
    edges: Mutex<HashMap<usize, Arc<[String]>>>,
    finish: Option<BodyFinish>,
    /// How a decoded unit lowers to its functions.
    lower: UnitLowering,
}

/// How an importer lowers a decoded unit, read against the package's own
/// declarations, to the functions it places: a plain function, since the
/// emitter sits above MIR.
///
/// It fails with what made the unit impossible to lower, in words.
pub type UnitLowering =
    fn(&UnitProgram, &MirDeclarations) -> Result<Vec<(String, MirFunction)>, String>;

/// What an importer does to a lowered body before using it.
///
/// It elaborates the body's drops, as upstream's importer runs its lifetime
/// pass on every body it materializes, and runs `lower-lit`, which erases
/// its lifetime-only markers and lowers its memory, then the
/// pre-elaboration pipeline when it is on.
///
/// It is given the body's name, the package's declarations, and the
/// package's bodies, whose callees a pass may read, and pushes the
/// findings of its own verification to the vector. A plain function, since
/// the phases it runs sit above MIR.
///
/// The `usize` is the [`FinishedPipeline`] index to start from: zero for a
/// body, and one past the pass that made it for a `_REMOVED_ARG` clone
/// ([`FinishedPipeline::clone`]), whose seed earlier passes already ran
/// over.
pub type BodyFinish = fn(
    &str,
    MirFunction,
    &MirDeclarations,
    &PackageBodies,
    usize,
    &mut Vec<String>,
) -> FinishedPipeline;

/// A body as [`BodyFinish`] left it: finished, and as each pipeline pass
/// a caller's run of the same pass reads it at left it
/// ([`PackageBodies::staged`], [`PackageBodies::staged_removals`]).
#[derive(Debug, Default)]
pub struct FinishedPipeline {
    pub function: MirFunction,
    /// The body after each pipeline pass that splices its callees' bodies,
    /// by ascending pipeline index: one answers each such pass from its own
    /// up to the next one's, and `None` is the finished body.
    pub bodies: Vec<(usize, Option<MirFunction>)>,
    /// The body's removed arguments and parameters after each pipeline
    /// pass that reads its callees' removals, by ascending pipeline index.
    pub removals: Vec<(usize, Removals)>,
    /// The clone without its unused arguments the body's run made, as
    /// upstream's `RemoveUnusedParams` adds `_REMOVED_ARG`: the pipeline
    /// index of the run that made it, and its body as that run left it,
    /// which the remaining passes finish on first use
    /// ([`PackageBodies::get`] of its name).
    pub clone: Option<(usize, MirFunction)>,
}

/// A body's `removed_args` and `removed_params` as one pass left them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Removals {
    pub args: Vec<VarId>,
    pub params: Vec<ParamId>,
}

impl PackageBodies {
    /// The body of `name`, lowered and finished on first use, whether or
    /// not it verified; `None` when the package has no such function or its
    /// unit does not lower (a failure [`Self::findings`] reports).
    ///
    /// A `_REMOVED_ARG` clone a body's finish made answers too
    /// ([`FinishedPipeline::clone`]): its generator is finished first, then
    /// the clone through the passes after the one that made it.
    ///
    /// Its unit's decode and lowering, and its finish and verify, report as
    /// the `package.unit.*` and `package.body.*` `--timings` spans of the
    /// thread that first asks for it.
    pub fn get(&self, name: &str) -> Option<&MirFunction> {
        self.finished(name)?.function.as_ref()
    }

    /// The body of `name` as its own run of the pipeline pass at `stage`
    /// left it, finishing it on first use as [`Self::get`] does; the
    /// finished body when its finish recorded no such stage.
    ///
    /// Upstream's pass manager runs each pre-elaboration pass over every
    /// generator of the module before it runs the next, so a caller's
    /// pass reads its callee as the callee's own run of the same pass left
    /// it. A package body calls no program body, so finishing the callee
    /// whole first runs the same passes in the same order.
    pub fn staged(&self, name: &str, stage: usize) -> Option<&MirFunction> {
        let finished = self.finished(name)?;
        finished
            .bodies
            .iter()
            .rev()
            .find(|(at, _)| *at <= stage)
            .and_then(|(_, function)| function.as_ref())
            .or(finished.function.as_ref())
    }

    /// The removed arguments and parameters of `name` as its own run of
    /// the pipeline pass at `stage` left them, finishing it on first use as
    /// [`Self::staged`] does; the finished body's when its finish recorded
    /// no stage up to `stage`, or `None` when its unit does not lower.
    pub fn staged_removals(&self, name: &str, stage: usize) -> Option<(&[VarId], &[ParamId])> {
        let finished = self.finished(name)?;
        let function = finished.function.as_ref()?;
        Some(
            finished
                .removals
                .iter()
                .rev()
                .find(|(at, _)| *at <= stage)
                .map_or(
                    (&function.removed_args[..], &function.removed_params[..]),
                    |(_, removals)| (&removals.args[..], &removals.params[..]),
                ),
        )
    }

    /// What made the body of `name` unusable, finishing it on first use:
    /// why each package declaration its unit's lowering, its finish, or its
    /// verify reached does not decode, then why its unit does not lower, or
    /// its finish's and the verifier's findings. Empty when it verified or
    /// the package has no such function.
    pub fn findings(&self, name: &str) -> &[String] {
        self.finished(name)
            .map_or(&[], |finished| finished.findings.as_slice())
    }

    /// Why each package declaration the body of `name` reached does not
    /// decode, finishing it on first use: its unit's lowering's, its
    /// finish's, and its verify's, in package order.
    pub fn reached(&self, name: &str) -> &[String] {
        self.finished(name)
            .map_or(&[], |finished| finished.reached.as_slice())
    }

    /// Whether this thread is finishing the body of `name`: a pass reading
    /// it from inside that finish reached it again around a cycle that no
    /// unfinished body holds, closed by a call a pass's rewrite added (a
    /// folded witness, a spliced callee's own rewrite), which the
    /// bodies [`Self::on_cycle`] walks do not show. Where
    /// MLIR's inliner refreshes its components for such a call, the lazy
    /// package seam answers the reentry as a cycle.
    ///
    /// A clone is being finished while it, or a generator it was cloned
    /// from, is.
    pub fn finishing_body(&self, name: &str) -> bool {
        let (generator, depth) = clone_depth(name);
        self.package.body_row(generator).is_some_and(|row| {
            let identity = self.identity();
            FINISHING.with(|finishing| {
                finishing
                    .borrow()
                    .iter()
                    .any(|&(held, at, level)| held == identity && at == row && level <= depth)
            })
        })
    }

    /// Register the declaration of a `_REMOVED_ARG` clone a body's finish
    /// made ([`PackageDeclarations::register_clone`]), which the package's
    /// declarations then answer for every importer.
    pub fn register_clone(&self, declaration: MirFunctionDeclaration) {
        self.package.register_clone(declaration);
    }

    /// The body of `name` as its unit lowers to it, before it is finished.
    ///
    /// # Errors
    ///
    /// When the package has no such function, or its unit does not decode
    /// or lower, or lowers to no such function, or its lowering reached a
    /// package declaration that does not decode.
    pub fn lowered(&self, name: &str) -> Result<MirFunction, String> {
        let (function, reached) = self.unit_body(name);
        if reached.is_empty() {
            function
        } else {
            Err(reached.join("; "))
        }
    }

    /// Finish every body with `finish` as it is lowered, and verify it.
    #[must_use]
    pub fn finishing(mut self, finish: BodyFinish) -> Self {
        self.finish = Some(finish);
        self
    }

    /// Whether the function `name` reaches itself through the calls
    /// `successors` lists of each body by its name and the package's
    /// declarations, and so lies on a cycle of them; memoized by row, and
    /// each body's list too.
    ///
    /// It hands `successors` bodies as the emitter left them, which
    /// the driver's reads after their drop elaboration and `lower-lit`, as
    /// the program seam's components are read, so a cycle a destructor call
    /// closes is one; and never finished
    /// ones, so the answer is the same whichever body finishes first, and a
    /// finishing hook may ask it of a callee before finishing that callee: a
    /// callee on no cycle never reaches the body being finished. A body's
    /// walk notes no declaration it reached: its own finish reports those.
    ///
    /// A `_REMOVED_ARG` clone answers as its generator, whose calls it
    /// makes.
    pub fn on_cycle(
        &self,
        name: &str,
        successors: &dyn Fn(&str, &MirFunction, &MirDeclarations) -> Vec<String>,
    ) -> bool {
        self.cycle_walk(name, successors, &self.cycles, false)
    }

    /// Whether the function `name` lies on a cycle of the calls
    /// `successors` lists that passes through another body: [`Self::on_cycle`]
    /// without the cycle a self-recursive call alone closes. Memoized by
    /// row.
    ///
    /// Upstream's `RemoveUnusedParams` rewrites a call of a self-recursive
    /// generator to name its clone (`hanoi_REMOVED_ARG`), and a call of a
    /// member of a longer cycle not (`with_cycle_2`).
    pub fn on_cycle_through_another(
        &self,
        name: &str,
        successors: &dyn Fn(&str, &MirFunction, &MirDeclarations) -> Vec<String>,
    ) -> bool {
        self.cycle_walk(name, successors, &self.longer_cycles, true)
    }

    /// Whether the function `name`, or a body it reaches through the calls
    /// `successors` lists whose callee `followed` accepts, lies on a cycle
    /// of the calls `successors` lists ([`Self::on_cycle`]); memoized by
    /// row and `pass`, the name of the pass whose calls `followed` keeps.
    ///
    /// Upstream's `InlineParametric` reads no body that still calls into
    /// a cycle, whether it lies on it or not.
    pub fn reaches_cycle(
        &self,
        name: &str,
        pass: &'static str,
        successors: &dyn Fn(&str, &MirFunction, &MirDeclarations) -> Vec<String>,
        followed: &dyn Fn(&str) -> bool,
    ) -> bool {
        let name = mojito_symbol::symbol::removed_argument_generator(name);
        let Some(row) = self.package.body_row(name) else {
            return false;
        };
        let memo = || {
            self.reaching
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        if let Some(&reaches) = memo().get(&(row, pass)) {
            return reaches;
        }
        let mut seen = std::collections::HashSet::from([name.to_string()]);
        let mut pending = vec![name.to_string()];
        let mut reaches = false;
        while let Some(next) = pending.pop() {
            if self.on_cycle(&next, successors) {
                reaches = true;
                break;
            }
            let Some(callees) = self.callees(&next, successors) else {
                continue;
            };
            pending.extend(
                callees
                    .iter()
                    .filter(|callee| {
                        self.contains(callee) && followed(callee) && seen.insert((*callee).clone())
                    })
                    .cloned(),
            );
        }
        memo().insert((row, pass), reaches);
        reaches
    }

    /// Whether the package has a function `name`: a row of its own, or a
    /// `_REMOVED_ARG` clone its generator's finish made, which this
    /// finishes the generator to answer. A clone of a body this thread is
    /// finishing is none yet.
    pub fn contains(&self, name: &str) -> bool {
        let (generator, depth) = clone_depth(name);
        if depth == 0 {
            return self.package.body_row(name).is_some();
        }
        self.package.body_row(generator).is_some()
            && !self.finishing_body(name)
            && self.finished(name).is_some()
    }

    /// The name and runtime parameter count of every function whose name
    /// starts with `prefix`, in name order, lowering nothing.
    pub fn functions_prefixed<'s>(
        &'s self,
        prefix: &str,
    ) -> impl Iterator<Item = (&'s str, usize)> + use<'s> {
        self.package.functions_prefixed(prefix)
    }

    /// The row in package order of the function `name`: a clone's is its
    /// generator's, when [`Self::contains`] answers it.
    pub fn row(&self, name: &str) -> Option<usize> {
        let generator = mojito_symbol::symbol::removed_argument_generator(name);
        self.package
            .body_row(generator)
            .filter(|_| generator == name || self.contains(name))
    }

    /// The unit placing the function at `row` of the package's function
    /// table, decoded through a view of the package of its own and not
    /// lowered: what [`Self::get`] lowers that function from.
    ///
    /// # Errors
    ///
    /// The package holds no unit for the row, or its record does not
    /// decode.
    pub fn unit(&self, row: usize) -> Result<PackageUnit, String> {
        let range = self
            .package
            .body_range(row)
            .ok_or_else(|| "the package holds no unit for it".to_string())?;
        self.decode(&range).map(|unit| self.unit_program(unit))
    }

    /// How many bodies have been finished so far.
    pub fn materialized(&self) -> usize {
        self.decoded
            .iter()
            .filter(|cell| cell.get().is_some())
            .count()
    }

    /// How many units have been lowered so far.
    pub fn units_lowered(&self) -> usize {
        self.units
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .values()
            .filter(|cell| cell.get().is_some())
            .count()
    }

    /// Every body, lowered and finished, in package order, each followed
    /// by the `_REMOVED_ARG` clones its finish made, finished too.
    pub fn all(&self) -> Vec<(String, MirFunction)> {
        let mut all = Vec::new();
        for (name, _) in self.package.bodies() {
            let mut level = name.to_string();
            while let Some(function) = self.get(&level) {
                all.push((level.clone(), function.clone()));
                level = mojito_symbol::symbol::removed_argument_symbol(&level);
            }
        }
        all
    }

    /// The findings of every body finished so far, in this process, in
    /// package order: not one compilation's verdict, since a package is
    /// shared by every compilation that imports it.
    ///
    /// A finished clone's follow its generator's.
    pub fn failures(&self) -> Vec<String> {
        self.decoded
            .iter()
            .filter_map(OnceLock::get)
            .flat_map(|finished| {
                std::iter::successors(Some(finished), |finished| {
                    finished.clone.as_ref()?.finished.get().map(Box::as_ref)
                })
            })
            .filter(|finished| !finished.findings.is_empty())
            .map(|finished| finished.findings.join("; "))
            .collect()
    }

    /// The finished body of `name`, finishing it on first use: a clone's
    /// after each generator it was cloned from.
    fn finished(&self, name: &str) -> Option<&FinishedBody> {
        let (generator, depth) = clone_depth(name);
        let row = self.package.body_row(generator)?;
        let mut finished = self
            .decoded
            .get(row)?
            .get_or_init(|| self.finishing_at((row, 0), || self.finish_body(generator)));
        let mut level = generator.to_string();
        for at in 1..=depth {
            level = mojito_symbol::symbol::removed_argument_symbol(&level);
            let clone = finished.clone.as_ref()?;
            finished = clone.finished.get_or_init(|| {
                Box::new(self.finishing_at((row, at), || self.finish_clone(&level, clone)))
            });
        }
        Some(finished)
    }

    /// Run `finish` with the body at `(row, depth)` noted as finishing on
    /// this thread ([`Self::finishing_body`]).
    fn finishing_at<T>(&self, (row, depth): (usize, usize), finish: impl FnOnce() -> T) -> T {
        let key = (self.identity(), row, depth);
        FINISHING.with(|finishing| finishing.borrow_mut().push(key));
        let finished = finish();
        FINISHING.with(|finishing| finishing.borrow_mut().retain(|held| *held != key));
        finished
    }

    /// Whether `name`, by its generator, lies on a cycle of the calls
    /// `successors` lists ([`Self::on_cycle`]), memoized in `memo` by row;
    /// with `through_another`, only on one that passes through another body.
    fn cycle_walk(
        &self,
        name: &str,
        successors: &dyn Fn(&str, &MirFunction, &MirDeclarations) -> Vec<String>,
        memo: &Mutex<HashMap<usize, bool>>,
        through_another: bool,
    ) -> bool {
        let name = mojito_symbol::symbol::removed_argument_generator(name);
        let Some(row) = self.package.body_row(name) else {
            return false;
        };
        if let Some(&cyclic) = memo
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&row)
        {
            return cyclic;
        }
        let mut seen = std::collections::HashSet::new();
        let mut pending = vec![name.to_string()];
        let mut cyclic = false;
        while let Some(next) = pending.pop() {
            let Some(callees) = self.callees(&next, successors) else {
                continue;
            };
            for callee in callees.iter() {
                if callee == name {
                    if through_another && next == name {
                        continue;
                    }
                    cyclic = true;
                    pending.clear();
                    break;
                }
                if self.contains(callee) && seen.insert(callee.clone()) {
                    pending.push(callee.clone());
                }
            }
        }
        memo.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(row, cyclic);
        cyclic
    }

    /// The callees `successors` lists of the lowered body of `name` (the
    /// driver's read after its drop elaboration and `lower-lit`), memoized
    /// by row; `None` when it does not lower.
    fn callees(
        &self,
        name: &str,
        successors: &dyn Fn(&str, &MirFunction, &MirDeclarations) -> Vec<String>,
    ) -> Option<Arc<[String]>> {
        let row = self.package.body_row(name)?;
        let edges = || {
            self.edges
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        if let Some(callees) = edges().get(&row) {
            return Some(Arc::clone(callees));
        }
        let function = self.lowered(name).ok()?;
        let view = self.view();
        let callees: Arc<[String]> = successors(name, &function, &view.declarations).into();
        edges().insert(row, Arc::clone(&callees));
        Some(callees)
    }

    /// This package's address, which tells its rows from another's in
    /// [`FINISHING`].
    fn identity(&self) -> usize {
        std::ptr::from_ref(self) as usize
    }

    /// Lower the body of `name`, finish it, and verify it.
    fn finish_body(&self, name: &str) -> FinishedBody {
        let (function, mut reached) = self.unit_body(name);
        let function = match function {
            Ok(function) => function,
            Err(error) => {
                let findings =
                    std::iter::once(format!("package body `{name}` does not lower: {error}"))
                        .chain(reached.iter().cloned())
                        .collect();
                return FinishedBody {
                    function: None,
                    bodies: Vec::new(),
                    removals: Vec::new(),
                    reached,
                    findings,
                    clone: None,
                };
            }
        };
        let mut findings = Vec::new();
        let FinishedPipeline {
            function,
            bodies,
            removals,
            clone,
        } = match self.finish {
            None => FinishedPipeline {
                function,
                ..FinishedPipeline::default()
            },
            Some(finish) => {
                let view = self.view();
                let finished = {
                    let _finish = timing::span("package.body.finish");
                    finish(name, function, &view.declarations, self, 0, &mut findings)
                };
                let _verify = timing::span("package.body.verify");
                findings.extend(crate::mir::verify::verify_function_in(
                    name,
                    &finished.function,
                    &view.declarations,
                ));
                for message in view.reached.messages(&self.package) {
                    if !reached.contains(&message) {
                        reached.push(message);
                    }
                }
                finished
            }
        };
        FinishedBody {
            function: Some(function),
            bodies,
            removals,
            findings: reached.iter().cloned().chain(findings).collect(),
            reached,
            clone: clone.map(|(stage, seed)| ClonedBody {
                stage,
                seed,
                finished: OnceLock::new(),
            }),
        }
    }

    /// Finish the clone `name` from its seed through the pipeline passes
    /// after the one that made it, and verify it, as [`Self::finish_body`]
    /// does a body.
    fn finish_clone(&self, name: &str, clone: &ClonedBody) -> FinishedBody {
        let view = self.view();
        let mut findings = Vec::new();
        let FinishedPipeline {
            function,
            bodies,
            removals,
            clone,
        } = {
            let _finish = timing::span("package.body.finish");
            match self.finish {
                Some(finish) => finish(
                    name,
                    clone.seed.clone(),
                    &view.declarations,
                    self,
                    clone.stage + 1,
                    &mut findings,
                ),
                None => FinishedPipeline {
                    function: clone.seed.clone(),
                    ..FinishedPipeline::default()
                },
            }
        };
        {
            let _verify = timing::span("package.body.verify");
            findings.extend(crate::mir::verify::verify_function_in(
                name,
                &function,
                &view.declarations,
            ));
        }
        let reached = view.reached.messages(&self.package);
        FinishedBody {
            function: Some(function),
            bodies,
            removals,
            findings: reached.iter().cloned().chain(findings).collect(),
            reached,
            clone: clone.map(|(stage, seed)| ClonedBody {
                stage,
                seed,
                finished: OnceLock::new(),
            }),
        }
    }

    /// The body of `name` as its unit lowers to it, or why it does not,
    /// and why each package declaration the unit's lowering reached does
    /// not decode.
    fn unit_body(&self, name: &str) -> (Result<MirFunction, String>, Vec<String>) {
        let Some(range) = self
            .package
            .body_row(name)
            .map(|row| self.package.body_range(row))
        else {
            return (
                Err("the package has no such function".to_string()),
                Vec::new(),
            );
        };
        let Some(range) = range else {
            return (
                Err("the package holds no unit for it".to_string()),
                Vec::new(),
            );
        };
        let cell = Arc::clone(
            self.units
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .entry(range.start)
                .or_default(),
        );
        let unit = cell.get_or_init(|| self.lower(&range));
        let function = unit
            .functions
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|functions| {
                functions
                    .iter()
                    .find(|(lowered, _)| lowered == name)
                    .map(|(_, function)| function.clone())
                    .ok_or_else(|| "its unit does not lower to it".to_string())
            });
        (function, unit.reached.clone())
    }

    /// Decode the unit at `range` of the payload and lower it, through a
    /// view of the package of its own.
    fn lower(&self, range: &Range<usize>) -> LoweredUnit {
        let unit = match self.decode(range) {
            Ok(unit) => unit,
            Err(error) => {
                return LoweredUnit {
                    functions: Err(error),
                    reached: Vec::new(),
                };
            }
        };
        let _lower = timing::span("package.unit.lower");
        let unit = self.unit_program(unit);
        let functions = (self.lower)(&unit.program, &unit.declarations);
        LoweredUnit {
            functions,
            reached: unit.reached.messages(&self.package),
        }
    }

    /// The unit's record at `range` of the payload.
    fn decode(&self, range: &Range<usize>) -> Result<CheckedUnit, String> {
        let _decode = timing::span("package.unit.decode");
        self.payload
            .decoding(|| CheckedUnit::decode(self.payload.get(range), &self.root))
    }

    /// The checked program of `unit` alone, over a view of the package of
    /// its own.
    fn unit_program(&self, unit: CheckedUnit) -> PackageUnit {
        let PackageView {
            declarations,
            scope,
            reached,
        } = self.view();
        let program = unit.program(
            Arc::new(ProgramOverloads::importing(Some(scope.clone()))),
            Arc::new(ProgramConstants::importing(Some(scope))),
            &|name| {
                declarations
                    .structure(name)
                    .map(|declaration| declaration.param_decls.clone())
            },
        );
        PackageUnit {
            program,
            declarations,
            reached,
        }
    }

    /// A fresh view of the package's own declarations, for one unit's
    /// lowering or one body's finish: every lookup through it notes a
    /// record that does not decode in its own set.
    fn view(&self) -> PackageView {
        let reached = ReachedFailures::default();
        PackageView {
            declarations: MirDeclarations::of_package_noting(
                Arc::clone(&self.package),
                reached.clone(),
            ),
            scope: PackageScope::new(
                Arc::clone(&self.package),
                Arc::clone(&self.modules),
                reached.clone(),
            ),
            reached,
        }
    }
}

/// One unit of a package, decoded: the checked program its lowering
/// ([`UnitLowering`]) reads, and the
/// package's declarations it is read against.
#[derive(Debug)]
pub struct PackageUnit {
    pub program: UnitProgram,
    pub declarations: MirDeclarations,
    /// The declarations either lookup reached that do not decode.
    reached: ReachedFailures,
}

/// Why a package could not be written or read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageError(pub String);

impl fmt::Display for PackageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid package: {}", self.0)
    }
}

impl std::error::Error for PackageError {}

/// Write a package of `program`, its verified, ownership-checked MIR, as
/// the checked `units` it was lowered from, naming every file relative to
/// the library `root`.
///
/// The package holds the declaration records `records` gives, which hold
/// its module table and every struct and function declaration of
/// `program`, and each of `units` with the names of the functions it
/// places: every function of `program`, each once. It holds every type
/// those records hold once, in its type section, which the records refer
/// to by index ([`mojito_types::type_section`]); `records` runs inside that
/// encoding, so the checker residues it encodes refer to the section too.
///
/// Verification runs first, so an error never leaves a partial package.
pub fn write_package(
    header: &PackageHeader,
    root: &LibraryRoot,
    program: &MirProgram,
    units: &[(CheckedUnit, Vec<String>)],
    records: impl FnOnce() -> Result<DeclarationRecords, String>,
) -> Result<Vec<u8>, PackageError> {
    let (written, section) = encoding_types(|| {
        let records = records().map_err(PackageError)?;
        let mut findings = program.invariant_errors.clone();
        findings.extend(crate::mir::verify::verify(program));
        findings.extend(super::write::schema_findings(program));
        let recorded = |names: fn(&LoweredDeclaration) -> Vec<&String>| {
            let mut recorded: Vec<&String> = records
                .declarations
                .values()
                .flat_map(|record| names(&record.lowered))
                .collect();
            recorded.sort();
            recorded
        };
        let mut structs: Vec<&String> = program
            .declarations
            .structs
            .iter()
            .map(|declaration| &declaration.name)
            .collect();
        structs.sort();
        let mut functions: Vec<&String> = program
            .declarations
            .functions
            .iter()
            .map(|declaration| &declaration.lowered_name)
            .collect();
        functions.sort();
        if recorded(|lowered| {
            lowered
                .structs
                .iter()
                .map(|declaration| &declaration.name)
                .collect()
        }) != structs
            || recorded(|lowered| {
                lowered
                    .functions
                    .iter()
                    .map(|declaration| &declaration.lowered_name)
                    .collect()
            }) != functions
        {
            findings
                .push("the declaration records hold other declarations than the program".into());
        }
        let mut declared: Vec<&String> = records
            .declarations
            .values()
            .flat_map(|record| &record.keys)
            .filter(|(table, _)| *table == mojito_checked::package::InterfaceTable::Traits)
            .map(|(_, key)| key)
            .collect();
        declared.sort();
        let mut traits: Vec<&String> = program
            .declarations
            .traits
            .iter()
            .map(|declaration| &declaration.name)
            .collect();
        traits.sort();
        if declared != traits {
            findings.push(format!(
                "the program declares the traits {traits:?}, its declarations {declared:?}"
            ));
        }
        if !findings.is_empty() {
            return Err(PackageError(findings.join("; ")));
        }
        let mut payload = Vec::new();
        let mut record = |bytes: &[u8]| {
            let start = payload.len();
            payload.extend_from_slice(bytes);
            start..payload.len()
        };
        let functions: HashMap<&str, &MirFunction> = program
            .functions
            .iter()
            .map(|(name, function)| (name.as_str(), function))
            .collect();
        let mut placed = 0;
        let mut bodies = Vec::with_capacity(program.functions.len());
        for (unit, names) in units {
            if names.is_empty() {
                continue;
            }
            let range = record(&unit.encode(root).map_err(|error| {
                PackageError(format!(
                    "the unit of `{}` does not encode: {error}",
                    names[0]
                ))
            })?);
            for name in names {
                let function = functions.get(name.as_str()).ok_or_else(|| {
                    PackageError(format!("a unit places `{name}`, which the program lacks"))
                })?;
                placed += 1;
                bodies.push(PackagedBody {
                    name: name.clone(),
                    n_params: function.n_params,
                    ref_params: program.declarations.signature(name).ref_mask(),
                    range: range.clone(),
                });
            }
        }
        if placed != program.functions.len() {
            return Err(PackageError(format!(
                "the units place {placed} functions, the program has {}",
                program.functions.len()
            )));
        }
        let declarations = records
            .encode(Some(bodies), Some(root), &mut record)
            .map_err(PackageError)?;
        Ok((payload, declarations))
    });
    let (mut payload, declarations) = written?;
    let types_start = payload.len();
    payload.extend_from_slice(&section);
    let directory = bytecode(&PackageDirectory {
        header: header.clone(),
        declarations,
        types: types_start..payload.len(),
        payload: payload.len(),
    })?;
    let mut output = format!("{PACKAGE_FORMAT}\n").into_bytes();
    output.extend_from_slice(&(directory.len() as u64).to_le_bytes());
    output.extend_from_slice(&directory);
    output.extend_from_slice(&payload);
    Ok(output)
}

/// Whether two lowerings of a body agree: in their encoding, and in each
/// register's source location as provenance.
pub fn same_body(left: &MirFunction, right: &MirFunction) -> bool {
    body_key(left) == body_key(right)
}

/// Read a package: its header now, and its directory of
/// modules, declarations, and bodies, which decode on demand, every file
/// it names under the library `root`, each unit lowered by `lower`.
pub fn read_package(
    bytes: PackageBytes,
    root: &LibraryRoot,
    lower: UnitLowering,
) -> Result<Package, PackageError> {
    let rest = bytes
        .strip_prefix(format!("{PACKAGE_FORMAT}\n").as_bytes())
        .ok_or_else(|| PackageError(format!("expected `{PACKAGE_FORMAT}`")))?;
    let (length, rest) = rest
        .split_first_chunk::<8>()
        .ok_or_else(|| PackageError("truncated package".to_string()))?;
    let length = usize::try_from(u64::from_le_bytes(*length))
        .ok()
        .filter(|length| *length <= rest.len())
        .ok_or_else(|| PackageError("truncated package".to_string()))?;
    let reading = mojito_common::timing::span("package.directory");
    let directory: PackageDirectory = from_bytecode(&rest[..length], "directory")?;
    let start = bytes.len() - rest.len() + length;
    if bytes.len() - start != directory.payload {
        return Err(PackageError(format!(
            "the payload is {} bytes, not {}",
            bytes.len() - start,
            directory.payload
        )));
    }
    directory.validate()?;
    drop(reading);
    let payload = Payload::new(bytes, start)
        .with_types(&directory.types)
        .map_err(PackageError)?;
    let declarations = Arc::new(
        PackageDeclarations::read(payload.clone(), &directory.declarations, Some(root))
            .map_err(PackageError)?,
    );
    let modules = vec![true; declarations.modules().len()].into();
    Ok(Package {
        header: directory.header,
        declarations: Arc::clone(&declarations),
        bodies: PackageBodies {
            payload,
            root: root.clone(),
            decoded: (0..declarations.body_count())
                .map(|_| OnceLock::new())
                .collect(),
            modules,
            units: Mutex::new(HashMap::new()),
            cycles: Mutex::new(HashMap::new()),
            longer_cycles: Mutex::new(HashMap::new()),
            reaching: Mutex::new(HashMap::new()),
            edges: Mutex::new(HashMap::new()),
            package: declarations,
            finish: None,
            lower,
        },
    })
}

thread_local! {
    /// The package bodies this thread is finishing, by package, row, and
    /// clone depth ([`clone_depth`]).
    static FINISHING: std::cell::RefCell<Vec<(usize, usize, usize)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The generator `name` is a `_REMOVED_ARG` clone of, and how many clones
/// deep it is: zero for a generator itself.
fn clone_depth(name: &str) -> (&str, usize) {
    let generator = mojito_symbol::symbol::removed_argument_generator(name);
    let suffix = mojito_symbol::symbol::removed_argument_symbol("").len();
    (generator, (name.len() - generator.len()) / suffix)
}

/// A package body as its importer finished it, and its verdict.
#[derive(Debug)]
struct FinishedBody {
    /// `None` when its unit does not lower.
    function: Option<MirFunction>,
    /// As [`FinishedPipeline::bodies`].
    bodies: Vec<(usize, Option<MirFunction>)>,
    /// As [`FinishedPipeline::removals`].
    removals: Vec<(usize, Removals)>,
    /// Why each package declaration its unit's lowering, its finish, or its
    /// verify reached does not decode, in the order they were reached.
    reached: Vec<String>,
    /// Those, then why it does not lower, or its finish's and the
    /// verifier's findings.
    findings: Vec<String>,
    /// The `_REMOVED_ARG` clone its finish made ([`FinishedPipeline::clone`]).
    clone: Option<ClonedBody>,
}

/// A `_REMOVED_ARG` clone a body's finish made, finished on first use.
#[derive(Debug)]
struct ClonedBody {
    /// The pipeline index of the run that made it.
    stage: usize,
    /// Its body as that run left it.
    seed: MirFunction,
    finished: OnceLock<Box<FinishedBody>>,
}

/// A unit as its importer lowered it.
#[derive(Debug)]
struct LoweredUnit {
    /// The functions it lowers to, or why it does not lower.
    functions: Result<Vec<(String, MirFunction)>, String>,
    /// Why each package declaration its lowering reached does not decode,
    /// in package order.
    reached: Vec<String>,
}

/// One view of a package's own declarations, its MIR lookups and its
/// checked ones noting into one set.
struct PackageView {
    declarations: MirDeclarations,
    scope: PackageScope,
    reached: ReachedFailures,
}

/// Where every record of a package lies in its payload.
#[derive(serde::Serialize, serde::Deserialize)]
struct PackageDirectory {
    header: PackageHeader,
    /// The declaration directory, which places every declaration record and
    /// every unit.
    declarations: Range<usize>,
    /// The type section, which every record's types refer to.
    types: Range<usize>,
    /// The payload's length.
    payload: usize,
}

impl PackageDirectory {
    /// Refuse a directory whose declaration directory or type section
    /// leaves the payload (the declaration directory's rows and the type
    /// section's offsets are checked as they are read).
    fn validate(&self) -> Result<(), PackageError> {
        for range in [&self.declarations, &self.types] {
            if range.start > range.end || !(..=self.payload).contains(&range.end) {
                return Err(PackageError("a record overruns the payload".to_string()));
            }
        }
        Ok(())
    }
}

fn bytecode<T: serde::Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, PackageError> {
    postcard::to_stdvec(value).map_err(|error| PackageError(error.to_string()))
}

fn from_bytecode<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
    label: &str,
) -> Result<T, PackageError> {
    postcard::from_bytes(bytes)
        .map_err(|error| PackageError(format!("the {label} record does not decode: {error}")))
}

/// Each register's source location, sorted by register, and each op's,
/// in body order.
type BodyLocations = (Vec<(u32, String)>, Vec<Option<String>>);

/// What [`same_body`] compares of a body.
fn body_key(function: &MirFunction) -> (Vec<u8>, BodyLocations) {
    let encoded =
        mojito_types::origin::encoding_packaged_owners(|| bytecode(function)).unwrap_or_default();
    (encoded, body_locations(function))
}

/// The source locations of `function`'s registers and ops.
fn body_locations(function: &MirFunction) -> BodyLocations {
    (register_locations(function), op_locations(&function.body))
}

/// Each register's source location in `function`, sorted by register.
fn register_locations(function: &MirFunction) -> Vec<(u32, String)> {
    let mut locations: Vec<(u32, String)> = function
        .spans
        .0
        .iter()
        .filter(|(reg, _)| **reg < function.n_regs)
        .map(|(reg, (span, origin))| {
            (
                *reg,
                format!("{:?} {:?} {origin:?}", span.source, span.span),
            )
        })
        .collect();
    locations.sort();
    locations
}

/// Each op's source location in `block`, its regions' ops after it.
fn op_locations(block: &MirBlock) -> Vec<Option<String>> {
    block
        .instrs
        .iter()
        .flat_map(|op| {
            let own = op.loc.as_ref().map(|loc| {
                let own = format!("{:?} {:?}", loc.span.source, loc.span.span);
                std::iter::successors(loc.inlined_at.as_deref(), |frame| {
                    frame.call.inlined_at.as_deref()
                })
                .fold(own, |mut text, frame| {
                    let call = &frame.call.span;
                    let _ = fmt::Write::write_fmt(
                        &mut text,
                        format_args!(" in {} at {:?} {:?}", frame.callee, call.source, call.span),
                    );
                    text
                })
            });
            std::iter::once(own).chain(
                crate::mir::instruction_regions(op)
                    .into_iter()
                    .flat_map(op_locations),
            )
        })
        .collect()
}
