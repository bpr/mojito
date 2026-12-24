//! An imported package's function bodies, as `kgen.generator` ops in one
//! context of the package's own.
//!
//! An importer emits a unit of the package when something first reaches one
//! of its functions, and finishes the reached body in place, as upstream's
//! importer lowers and runs its lifetime pass on each body it materializes
//! (`docs/notes/upstream-package-contents.md`):
//!
//! 1. The unit is decoded and emitted ([`UnitEmission`]), a detached
//!    generator per function.
//! 2. The body is defined in a module of its own and lowered
//!    ([`lower_lit_pipeline`]). The package's cycle walks and the body's
//!    finish read this one lowering.
//! 3. Its finish ([`BodyFinish`]) runs the pre-elaboration pipeline over the
//!    module, keeping the body as each pass a caller's run reads it at left
//!    it, and the generator is taken out of the module.
//!
//! A finish may make a `_REMOVED_ARG` clone of its body, as upstream's
//! `RemoveUnusedParams` clones a generator the module materialized: the
//! clone's declaration joins the package's, and the clone, held beside its
//! generator, is finished on first use of its name.
//!
//! A program takes a body by a clone of its generator into the program's own
//! context ([`PackageBodies::clone_into`]), and a call-graph pass a callee by
//! a clone of its stage ([`PackageBodies::generators_at`]).
//!
//! Each unit's emission and each body's finish read the package's
//! declarations through a view of their own, so a record one of them reaches
//! that does not decode is that body's verdict, never another's.
//!
//! The package outlives every compile, so its context sits behind a lock.
//! A finish runs under it and reads the package's other bodies through
//! [`HeldBodies`], which takes no lock.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::irbuild::cloning::{IrMapping, clone_operation, clone_operation_into_context};
use pliron::irbuild::listener::DummyListener;
use pliron::irbuild::rewriter::IRRewriter;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::value::Value;

use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::Declarations;
use mojito_checked::package::{Package, PackageUnit, PackageView};
use mojito_checked::unit::UnitProgram;
use mojito_common::timing;
use mojito_ir::inline_cost::FreshSplice;
use mojito_mir::mir::{MirFunction, trim_registers};
use mojito_symbol::symbol::{removed_argument_generator, removed_argument_symbol};
use mojito_types::param_expr::ParamId;

use crate::export::{body_removals, export_body};
use crate::header::GeneratorHeader;
use crate::import::{GeneratorModule, STD_PACKAGE};
use crate::kgen::module::{load_package, loaded_package};
use crate::rewriter::named_register_bound;
use crate::transforms::callees::{PackageCallee, PackageGenerators, define_callee};
use crate::transforms::pre_elaboration::{generator, lower_lit_pipeline, package_successors};
use crate::types::ExportContext;

/// A package's function bodies, each emitted with its unit the first time
/// something asks for it, then finished as its importer finishes a body it
/// emits itself.
pub struct PackageBodies {
    package: Package,
    /// How a decoded unit is emitted.
    emit: UnitEmission,
    finish: BodyFinish,
    held: Mutex<PackageModule>,
    /// Every finished body, exported ([`Self::all`]).
    exported: OnceLock<std::result::Result<ExportedBodies, Vec<String>>>,
}

/// How an importer emits a decoded unit: a detached generator for each
/// function it places, by name.
///
/// The unit is read against the package's own declarations. This is a plain
/// function, since the emitter sits above the dialects.
///
/// It fails with what made the unit impossible to emit, in words.
pub type UnitEmission = fn(
    &mut Context,
    &UnitProgram,
    &Declarations,
) -> std::result::Result<Vec<(String, Ptr<Operation>)>, String>;

/// What an importer runs over a lowered body before using it: the
/// pre-elaboration pipeline, when it is on
/// ([`crate::transforms::pre_elaboration::finish_package_body`]).
///
/// It is given the body's name and the module whose one generator it is,
/// which links the package as the context has it loaded, and the package's
/// other bodies, whose callees a pass may read. It leaves the finished generator in the module, or pushes
/// why it could not to the findings and gives `None`.
///
/// The `usize` is the pipeline index to start from: zero for a body, and one
/// past the pass that made it for a `_REMOVED_ARG` clone
/// ([`FinishedPipeline::clone`]), which earlier passes already ran over.
pub type BodyFinish = fn(
    &mut Context,
    (&str, ModuleOp),
    HeldBodies<'_>,
    usize,
    &mut Vec<String>,
) -> Option<FinishedPipeline>;

/// What a [`BodyFinish`] recorded beside the finished generator: the body as
/// each pipeline pass a caller's run of the same pass reads it at left it.
#[derive(Default)]
pub struct FinishedPipeline {
    /// The body after each pipeline pass that splices its callees' bodies,
    /// by ascending pipeline index: one answers each such pass from its own
    /// up to the next one's, and `None` is the finished body.
    pub bodies: Vec<(usize, Option<StagedBody>)>,
    /// The body's removed arguments and parameters after each pipeline
    /// pass that reads its callees' removals, by ascending pipeline index.
    pub removals: Vec<(usize, Removals)>,
    /// The clone without its unused arguments the body's run made, as
    /// upstream's `RemoveUnusedParams` adds `_REMOVED_ARG`: the pipeline
    /// index of the run that made it, and its detached generator as that run
    /// left it, which the remaining passes finish on first use of its name.
    pub clone: Option<(usize, Ptr<Operation>)>,
}

/// A body as one pass left it.
pub struct StagedBody {
    /// Its detached generator.
    pub op: Ptr<Operation>,
    /// MIR's count of its registers, which the pass's splices left past the
    /// registers it names ([`PackageCallee::registers`]).
    pub registers: u32,
    /// The records of the splices the pass made, over the generator's
    /// values ([`PackageCallee::fresh`]).
    pub fresh: Vec<FreshSplice<Value>>,
}

/// The arguments, by slot, and the compile-time parameters a body removed.
pub type Removals = (Vec<u32>, Vec<ParamId>);

impl PackageBodies {
    /// The bodies of `package`, its units emitted by `emit` and each body
    /// finished by `finish`.
    ///
    /// # Errors
    ///
    /// The dialects do not register in the package's context, in words.
    pub fn new(
        package: Package,
        emit: UnitEmission,
        finish: BodyFinish,
    ) -> std::result::Result<Self, String> {
        let mut ctx = Context::new();
        crate::register(&mut ctx).map_err(|error| error.disp(&ctx).to_string())?;
        Ok(Self {
            package,
            emit,
            finish,
            held: Mutex::new(PackageModule {
                ctx,
                table: RefCell::default(),
            }),
            exported: OnceLock::new(),
        })
    }

    /// The package they are of, whose units they are emitted from.
    pub const fn package(&self) -> &Package {
        &self.package
    }

    /// A clone of the finished generator of `name` in `ctx`, detached,
    /// finishing it on first use; `None` when the package has no such
    /// function or its unit is not emitted (a failure [`Self::findings`]
    /// reports).
    ///
    /// A `_REMOVED_ARG` clone a body's finish made answers too
    /// ([`FinishedPipeline::clone`]): its generator is finished first, then
    /// the clone through the passes after the one that made it.
    ///
    /// Its unit's decode and emission, and its finish, report as the
    /// `package.unit.*` and `package.body.*` `--timings` spans of the thread
    /// that first asks for it.
    ///
    /// # Errors
    ///
    /// A type, an attribute, or a location that does not clone.
    pub fn clone_into(&self, ctx: &mut Context, name: &str) -> Result<Option<Ptr<Operation>>> {
        self.locked(|held, bodies| {
            bodies
                .finished_generator(held, name)
                .map(|op| copy_into(held, op, ctx, &mut IrMapping::new()))
                .transpose()
        })
    }

    /// The header of the finished generator of `name`, finishing it on first
    /// use; `None` when the package holds none.
    ///
    /// # Errors
    ///
    /// As [`GeneratorHeader::of`].
    pub fn header(&self, name: &str) -> Result<Option<GeneratorHeader>> {
        self.locked(|held, bodies| {
            bodies
                .finished_generator(held, name)
                .map_or(Ok(None), |op| {
                    GeneratorHeader::of(held, &ExportContext::default(), op)
                })
        })
    }

    /// The package's generators as a program's run of the pipeline pass at
    /// `stage` reads them across the package seam, each cloned into the
    /// program's context.
    ///
    /// Upstream's pass manager runs each pre-elaboration pass over every
    /// generator of the module before it runs the next, so a caller's
    /// pass reads its callee as the callee's own run of the same pass left
    /// it. A package body calls no program body, so finishing the callee
    /// whole first runs the same passes in the same order.
    pub const fn generators_at(&self, stage: usize) -> impl PackageGenerators + '_ {
        ProgramGenerators {
            bodies: self,
            stage,
        }
    }

    /// What made the body of `name` unusable, finishing it on first use:
    /// why each package declaration its unit's emission or its finish
    /// reached does not decode, then why its unit is not emitted, or its
    /// finish's and the verifier's findings. Empty when it verified or
    /// the package has no such function.
    pub fn findings(&self, name: &str) -> Vec<String> {
        self.locked(|held, bodies| bodies.read(held, name, |body| body.findings.clone()))
            .unwrap_or_default()
    }

    /// Why each package declaration the body of `name` reached does not
    /// decode, finishing it on first use: its unit's emission's, then its
    /// finish's.
    pub fn reached(&self, name: &str) -> Vec<String> {
        self.locked(|held, bodies| bodies.read(held, name, |body| body.reached.clone()))
            .unwrap_or_default()
    }

    /// Whether the package has a function `name`: a row of its own, or a
    /// `_REMOVED_ARG` clone its generator's finish made, which this
    /// finishes the generator to answer.
    pub fn contains(&self, name: &str) -> bool {
        if removed_argument_generator(name) == name {
            return self.package.declarations.body_row(name).is_some();
        }
        self.locked(|held, bodies| bodies.contains(held, name))
    }

    /// The name and runtime parameter count of every function whose name
    /// starts with `prefix`, in name order, emitting nothing.
    pub fn functions_prefixed<'s>(
        &'s self,
        prefix: &str,
    ) -> impl Iterator<Item = (&'s str, usize)> + use<'s> {
        self.package.declarations.functions_prefixed(prefix)
    }

    /// The row in package order of the function `name`: a clone's is its
    /// generator's, when [`Self::contains`] answers it.
    pub fn row(&self, name: &str) -> Option<usize> {
        let generator = removed_argument_generator(name);
        self.package
            .declarations
            .body_row(generator)
            .filter(|_| generator == name || self.contains(name))
    }

    /// How many bodies have been finished so far.
    pub fn materialized(&self) -> usize {
        self.locked(|_, bodies| {
            let table = bodies.table.borrow();
            table
                .finished
                .keys()
                .filter(|(_, depth)| *depth == 0)
                .count()
        })
    }

    /// How many units have been emitted so far.
    pub fn units_lowered(&self) -> usize {
        self.locked(|_, bodies| bodies.table.borrow().units.len())
    }

    /// The finished body of `name` as MIR, for a consumer that inspects it,
    /// finishing it on first use; `None` as [`Self::clone_into`].
    ///
    /// # Errors
    ///
    /// The body does not export, in words.
    pub fn export(&self, name: &str) -> std::result::Result<Option<MirFunction>, String> {
        self.locked(|held, bodies| bodies.export(held, name))
    }

    /// Every body, finished and exported to MIR once per process, in package
    /// order, each followed by the `_REMOVED_ARG` clones its finish made,
    /// finished too.
    ///
    /// # Errors
    ///
    /// Each body that does not export, in words.
    pub fn all(&self) -> std::result::Result<&[(String, MirFunction)], &[String]> {
        self.exported
            .get_or_init(|| {
                let (mut all, mut errors) = (Vec::new(), Vec::new());
                self.locked(|held, bodies| {
                    for (name, _) in self.package.declarations.bodies() {
                        let mut level = name.to_string();
                        loop {
                            match bodies.export(held, &level) {
                                Ok(Some(function)) => all.push((level.clone(), function)),
                                Ok(None) => break,
                                Err(error) => {
                                    errors.push(error);
                                    break;
                                }
                            }
                            level = removed_argument_symbol(&level);
                        }
                    }
                });
                if errors.is_empty() {
                    Ok(all)
                } else {
                    Err(errors)
                }
            })
            .as_deref()
            .map_err(Vec::as_slice)
    }

    /// The findings of every body finished so far, in this process, in
    /// package order: not one compilation's verdict, since a package is
    /// shared by every compilation that imports it.
    ///
    /// A finished clone's follow its generator's.
    pub fn failures(&self) -> Vec<String> {
        self.locked(|_, bodies| {
            bodies
                .table
                .borrow()
                .finished
                .values()
                .filter(|finished| !finished.findings.is_empty())
                .map(|finished| finished.findings.join("; "))
                .collect()
        })
    }

    /// Run `read` with the package's context, under its lock.
    ///
    /// No finish is running when the lock is free, so one a panic cut short
    /// is forgotten here: its body starts again from its unit.
    fn locked<R>(&self, read: impl FnOnce(&mut Context, HeldBodies<'_>) -> R) -> R {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let PackageModule { ctx, table } = &mut *held;
        table.get_mut().finishing.clear();
        let answer = read(
            ctx,
            HeldBodies {
                package: &self.package,
                emit: self.emit,
                finish: self.finish,
                table,
            },
        );
        drop(held);
        answer
    }
}

impl fmt::Debug for PackageBodies {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PackageBodies")
            .field("package", &self.package)
            .finish_non_exhaustive()
    }
}

/// A package's bodies as a finish running under the package's lock reads
/// them, each in the package's one context, which the finish holds and
/// passes to each question that may emit or finish another body.
#[derive(Clone, Copy)]
pub struct HeldBodies<'a> {
    package: &'a Package,
    emit: UnitEmission,
    finish: BodyFinish,
    /// Borrowed only between passes, since a nested finish borrows it too.
    table: &'a RefCell<BodyTable>,
}

impl<'a> HeldBodies<'a> {
    /// The package's generators as a body's own run of the pipeline pass at
    /// `stage` reads them, each cloned within the package's context
    /// ([`PackageBodies::generators_at`]).
    pub const fn generators_at(self, stage: usize) -> impl PackageGenerators + 'a {
        StagedGenerators {
            bodies: self,
            stage,
        }
    }

    /// Whether the body of `name` is being finished: a pass reading it from
    /// inside that finish reached it again around a cycle that no
    /// unfinished body holds, closed by a call a pass's rewrite added (a
    /// folded witness, a spliced callee's own rewrite), which the
    /// bodies [`Self::on_cycle`] walks do not show. Where MLIR's inliner
    /// refreshes its components for such a call, the lazy package seam
    /// answers the reentry as a cycle.
    ///
    /// A clone is being finished while it, or a generator it was cloned
    /// from, is.
    fn finishing_body(self, name: &str) -> bool {
        let (generator, depth) = clone_depth(name);
        self.row(generator).is_some_and(|row| {
            self.table
                .borrow()
                .finishing
                .iter()
                .any(|&(at, level)| at == row && level <= depth)
        })
    }

    /// The row of the function `name`, no clone.
    fn row(self, name: &str) -> Option<usize> {
        self.package.declarations.body_row(name)
    }

    /// [`PackageBodies::contains`]. A clone of a body being finished is none
    /// yet.
    fn contains(self, ctx: &mut Context, name: &str) -> bool {
        let (generator, depth) = clone_depth(name);
        self.row(generator).is_some()
            && (depth == 0 || (!self.finishing_body(name) && self.finished(ctx, name).is_some()))
    }

    /// Whether the function `name` reaches itself through the calls
    /// [`package_successors`] lists, and so lies on a cycle of them;
    /// memoized by row.
    ///
    /// The walk reads bodies after their drop elaboration and `lower-lit`,
    /// as the program seam's components are read, so a cycle a destructor
    /// call closes is one; and never finished ones, so the answer is the
    /// same whichever body finishes first, and a finish may ask it of a
    /// callee before finishing that callee: a callee on no cycle never
    /// reaches the body being finished. A body's walk notes no declaration
    /// it reached: its own finish reports those.
    ///
    /// A `_REMOVED_ARG` clone answers as its generator, whose calls it
    /// makes.
    fn on_cycle(self, ctx: &mut Context, name: &str) -> bool {
        self.cycle_walk(ctx, name, false)
    }

    /// Whether the function `name` lies on a cycle that passes through
    /// another body: [`Self::on_cycle`] without the cycle a self-recursive
    /// call alone closes. Memoized by row.
    ///
    /// Upstream's `RemoveUnusedParams` rewrites a call of a self-recursive
    /// generator to name its clone (`hanoi_REMOVED_ARG`), and a call of a
    /// member of a longer cycle not (`with_cycle_2`).
    fn on_cycle_through_another(self, ctx: &mut Context, name: &str) -> bool {
        self.cycle_walk(ctx, name, true)
    }

    /// Whether the function `name`, or a body it reaches through the calls
    /// whose callee `followed` accepts, lies on a cycle
    /// ([`Self::on_cycle`]); memoized by row and `pass`, the name of the
    /// pass whose calls `followed` keeps.
    ///
    /// Upstream's `InlineParametric` reads no body that still calls into
    /// a cycle, whether it lies on it or not.
    fn reaches_cycle(
        self,
        ctx: &mut Context,
        name: &str,
        pass: &'static str,
        followed: &dyn Fn(&str) -> bool,
    ) -> bool {
        let name = removed_argument_generator(name);
        let Some(row) = self.row(name) else {
            return false;
        };
        if let Some(&reaches) = self.table.borrow().reaching.get(&(row, pass)) {
            return reaches;
        }
        let mut seen = HashSet::from([name.to_string()]);
        let mut pending = vec![name.to_string()];
        let mut reaches = false;
        while let Some(next) = pending.pop() {
            if self.on_cycle(ctx, &next) {
                reaches = true;
                break;
            }
            for callee in self.callees(ctx, &next).iter() {
                if self.contains(ctx, callee) && followed(callee) && seen.insert(callee.clone()) {
                    pending.push(callee.clone());
                }
            }
        }
        self.table
            .borrow_mut()
            .reaching
            .insert((row, pass), reaches);
        reaches
    }

    /// Whether `name`, by its generator, lies on a cycle, memoized by row;
    /// with `through_another`, only on one that passes through another body.
    fn cycle_walk(self, ctx: &mut Context, name: &str, through_another: bool) -> bool {
        let name = removed_argument_generator(name);
        let Some(row) = self.row(name) else {
            return false;
        };
        if let Some(&cyclic) = self.table.borrow().cycles.get(&(row, through_another)) {
            return cyclic;
        }
        let mut seen = HashSet::new();
        let mut pending = vec![name.to_string()];
        let mut cyclic = false;
        while let Some(next) = pending.pop() {
            for callee in self.callees(ctx, &next).iter() {
                if callee == name {
                    if through_another && next == name {
                        continue;
                    }
                    cyclic = true;
                    pending.clear();
                    break;
                }
                if self.contains(ctx, callee) && seen.insert(callee.clone()) {
                    pending.push(callee.clone());
                }
            }
        }
        self.table
            .borrow_mut()
            .cycles
            .insert((row, through_another), cyclic);
        cyclic
    }

    /// The callees a cycle walk follows of the body `name`
    /// ([`package_successors`]); none when its unit is not emitted.
    fn callees(self, ctx: &mut Context, name: &str) -> Arc<[String]> {
        let Some(row) = self.row(name) else {
            return Arc::default();
        };
        if !self.table.borrow().edges.contains_key(&row) && self.lower(ctx, row, name).is_err() {
            return Arc::default();
        }
        self.table
            .borrow()
            .edges
            .get(&row)
            .cloned()
            .unwrap_or_default()
    }

    /// The removed arguments and parameters of `name` as its own run of
    /// the pipeline pass at `stage` left them, finishing it on first use;
    /// the finished body's when its finish recorded no stage up to `stage`,
    /// or `None` when its unit is not emitted.
    fn removals(self, ctx: &mut Context, name: &str, stage: usize) -> Option<Removals> {
        let recorded = self.read(ctx, name, |body| {
            let mut stages = body.recorded.removals.iter().rev();
            let staged = stages.find(|(at, _)| *at <= stage);
            (body.generator, staged.map(|(_, removals)| removals.clone()))
        })?;
        match recorded {
            (_, Some(removals)) => Some(removals),
            (generator, None) => generator.map(|op| body_removals(ctx, op)),
        }
    }

    /// Read `name` as its own run of the pipeline pass at `stage` left it,
    /// finishing it on first use, or as it finished when its finish recorded
    /// no such stage; `None` when it was not lowered.
    fn staged<R>(
        self,
        ctx: &mut Context,
        name: &str,
        stage: usize,
        read: impl FnOnce(&mut Context, StagedView<'_>) -> R,
    ) -> Option<R> {
        let key = self.finished(ctx, name)?;
        let table = self.table.borrow();
        let body = table.finished.get(&key).filter(|body| body.lowered)?;
        let mut stages = body.recorded.bodies.iter().rev();
        let recorded = stages.find(|(at, _)| *at <= stage);
        let view = if let Some((_, Some(staged))) = recorded {
            StagedView {
                op: staged.op,
                registers: staged.registers,
                fresh: &staged.fresh,
            }
        } else {
            let op = body.generator?;
            StagedView {
                op,
                registers: named_register_bound(ctx, op).unwrap_or(0),
                fresh: &[],
            }
        };
        Some(read(ctx, view))
    }

    /// The finished generator of `name`, finishing it on first use.
    fn finished_generator(self, ctx: &mut Context, name: &str) -> Option<Ptr<Operation>> {
        self.read(ctx, name, |body| body.generator).flatten()
    }

    /// [`PackageBodies::export`].
    fn export(
        self,
        ctx: &mut Context,
        name: &str,
    ) -> std::result::Result<Option<MirFunction>, String> {
        self.finished_generator(ctx, name)
            .map(|op| export(ctx, name, op))
            .transpose()
    }

    /// `read` of the finished body of `name`, finishing it on first use.
    fn read<R>(
        self,
        ctx: &mut Context,
        name: &str,
        read: impl FnOnce(&FinishedBody) -> R,
    ) -> Option<R> {
        let key = self.finished(ctx, name)?;
        self.table.borrow().finished.get(&key).map(read)
    }

    /// The key of the finished body of `name`, finishing it on first use: a
    /// clone's after each generator it was cloned from. `None` when the
    /// package holds no such body.
    fn finished(self, ctx: &mut Context, name: &str) -> Option<BodyKey> {
        let (generator, depth) = clone_depth(name);
        let row = self.row(generator)?;
        if !self.table.borrow().finished.contains_key(&(row, 0)) {
            self.finishing_at((row, 0), || self.finish_body(ctx, row, generator));
        }
        let mut level = generator.to_string();
        for at in 1..=depth {
            level = removed_argument_symbol(&level);
            let (stage, seed) = self
                .table
                .borrow()
                .finished
                .get(&(row, at - 1))?
                .recorded
                .clone?;
            if !self.table.borrow().finished.contains_key(&(row, at)) {
                self.finishing_at((row, at), || self.finish_clone(ctx, &level, (stage, seed)));
            }
        }
        Some((row, depth))
    }

    /// Run `finish` with the body at `key` noted as finishing
    /// ([`Self::finishing_body`]), and keep what it made.
    fn finishing_at(self, key: BodyKey, finish: impl FnOnce() -> FinishedBody) {
        self.table.borrow_mut().finishing.push(key);
        let finished = finish();
        let mut table = self.table.borrow_mut();
        table.finishing.pop();
        table.finished.insert(key, finished);
    }

    /// Emit and lower the body `name` at `row`, finish it, and verify it.
    fn finish_body(self, ctx: &mut Context, row: usize, name: &str) -> FinishedBody {
        let _finish = timing::span("package.body.finish");
        let lowered = self.lower(ctx, row, name);
        let reached = self.unit_reached(row);
        let lowered = lowered.and_then(|()| {
            let lowered = self.table.borrow_mut().lowered.remove(&row);
            lowered.ok_or_else(|| "its lowering was taken".to_string())
        });
        let LoweredBody {
            module,
            view,
            finding,
        } = match lowered {
            Ok(lowered) => lowered,
            Err(error) => {
                let findings =
                    std::iter::once(format!("package body `{name}` does not lower: {error}"))
                        .chain(reached.iter().cloned())
                        .collect();
                return FinishedBody {
                    reached,
                    findings,
                    ..FinishedBody::default()
                };
            }
        };
        let mut findings: Vec<String> = finding.into_iter().collect();
        let finished = if findings.is_empty() {
            self.run_finish(ctx, (name, module), &view, 0, &mut findings)
        } else {
            Operation::erase(module.get_operation(), ctx);
            None
        };
        // A refused body is left as the emitter built it.
        let (generator, recorded) = match finished {
            Some((op, recorded)) => (Some(op), Some(recorded)),
            None => (self.emit_again(ctx, row, name), None),
        };
        self.verdict(ctx, (name, generator, recorded), &view, (reached, findings))
    }

    /// Finish the clone `name`, made by the pipeline pass at `stage` as
    /// `seed`, through the passes after it, and verify it, as
    /// [`Self::finish_body`] does a body.
    fn finish_clone(
        self,
        ctx: &mut Context,
        name: &str,
        (stage, seed): (usize, Ptr<Operation>),
    ) -> FinishedBody {
        let _finish = timing::span("package.body.finish");
        let view = self.package.view();
        let mut findings = Vec::new();
        // The finish runs on a copy, so a refused one leaves the seed.
        let op = copy(ctx, seed, &mut IrMapping::new());
        let finished = match viewed(ctx, &view, |ctx| {
            lone_module(ctx, (name, op), &view.declarations)
        }) {
            Ok(module) => self.run_finish(ctx, (name, module), &view, stage + 1, &mut findings),
            Err(error) => {
                findings.push(error.disp(ctx).to_string());
                None
            }
        };
        let (generator, recorded) = match finished {
            Some((op, recorded)) => (op, Some(recorded)),
            None => (seed, None),
        };
        self.verdict(
            ctx,
            (name, Some(generator), recorded),
            &view,
            (Vec::new(), findings),
        )
    }

    /// Run the package's [`BodyFinish`] over `module`, whose one generator
    /// is the lowered body `name`, from the pass at `from`, and take the
    /// finished generator out of it; `None` when it refused the body, why in
    /// `findings`.
    fn run_finish(
        self,
        ctx: &mut Context,
        (name, module): (&str, ModuleOp),
        view: &PackageView,
        from: usize,
        findings: &mut Vec<String>,
    ) -> Option<(Ptr<Operation>, FinishedPipeline)> {
        let finished = viewed(ctx, view, |ctx| {
            (self.finish)(ctx, (name, module), self, from, findings)
        });
        let taken = finished.and_then(|finished| match generator(ctx, module, name) {
            Ok(op) => {
                op.unlink(ctx);
                Some((op, finished))
            }
            Err(error) => {
                findings.push(error.disp(ctx).to_string());
                None
            }
        });
        Operation::erase(module.get_operation(), ctx);
        taken
    }

    /// The body `name`, left as `generator` with what its finish `recorded`
    /// (`None` when it refused the body), and its verdict: the records it
    /// reached that do not decode, `reached` and those `view` notes, then
    /// `findings` and, in debug builds, those of MIR's verifier, which holds
    /// rules no op's verifier does yet (R3524, R3525).
    fn verdict(
        self,
        ctx: &Context,
        (name, generator, recorded): (&str, Option<Ptr<Operation>>, Option<FinishedPipeline>),
        view: &PackageView,
        (mut reached, mut findings): (Vec<String>, Vec<String>),
    ) -> FinishedBody {
        if cfg!(debug_assertions)
            && let Some(op) = generator
        {
            let _verify = timing::span("package.body.verify");
            match export(ctx, name, op) {
                Ok(function) => findings.extend(mojito_mir::mir::verify::verify_function_in(
                    name,
                    &function,
                    &view.declarations,
                )),
                Err(error) => findings.push(error),
            }
        }
        // The elaborator reads the generator by its header first.
        if let Some(op) = generator
            && let Err(error) = GeneratorHeader::of(ctx, &ExportContext::default(), op)
        {
            findings.push(error.disp(ctx).to_string());
        }
        for message in view.reached.messages(&self.package.declarations) {
            if !reached.contains(&message) {
                reached.push(message);
            }
        }
        FinishedBody {
            generator,
            lowered: recorded.is_some(),
            recorded: recorded.unwrap_or_default(),
            findings: reached.iter().cloned().chain(findings).collect(),
            reached,
        }
    }

    /// Emit the body `name` at `row` and lower it in a module of its own
    /// ([`lower_lit_pipeline`]), unless it is lowered already, and list its
    /// callees a cycle walk follows.
    ///
    /// The view its lowering reads the package through is its finish's too.
    ///
    /// # Errors
    ///
    /// Why its unit is not emitted. A refusal of the lowering is the body's
    /// finding, which its finish reports, and lists no callee.
    fn lower(self, ctx: &mut Context, row: usize, name: &str) -> std::result::Result<(), String> {
        if self.table.borrow().lowered.contains_key(&row) {
            return Ok(());
        }
        let op = self.take_emitted(ctx, row, name)?;
        let view = self.package.view();
        let declarations = &view.declarations;
        let lowered = viewed(ctx, &view, |ctx| {
            let module = lone_module(ctx, (name, op), declarations)
                .map_err(|error| error.disp(ctx).to_string())?;
            let finding = match lower_lit_pipeline(ctx, module, declarations) {
                Ok(findings) => findings.into_iter().next(),
                Err(error) => Some(format!(
                    "the package body's `lower-lit` refused: {}",
                    error.disp(ctx)
                )),
            };
            Ok::<_, String>((module, finding))
        });
        let (module, finding) = lowered?;
        // A unit whose emission missed a declaration lists none: its calls
        // are not the library's.
        let edges = if finding.is_none() && self.unit_reached(row).is_empty() {
            let walk = self.package.view();
            viewed(ctx, &walk, |ctx| {
                package_successors(ctx, (name, op), &walk.declarations)
            })
        } else {
            Vec::new()
        };
        let mut table = self.table.borrow_mut();
        table.edges.insert(row, edges.into());
        table.lowered.insert(
            row,
            LoweredBody {
                module,
                view,
                finding,
            },
        );
        Ok(())
    }

    /// The detached generator of the body `name` at `row` as the emitter
    /// built it, emitting its unit on first use, for its lowering to
    /// consume.
    ///
    /// # Errors
    ///
    /// Why its unit is not emitted, or that it places no `name`.
    fn take_emitted(
        self,
        ctx: &mut Context,
        row: usize,
        name: &str,
    ) -> std::result::Result<Ptr<Operation>, String> {
        let start = self.unit_start(row)?;
        if !self.table.borrow().units.contains_key(&start) {
            let unit = self.emit_unit(ctx, row);
            self.table.borrow_mut().units.insert(start, unit);
        }
        let taken = {
            let mut table = self.table.borrow_mut();
            match table.units.get_mut(&start).map(|unit| &mut unit.functions) {
                Some(Ok(functions)) => functions.remove(name),
                Some(Err(error)) => return Err(error.clone()),
                None => None,
            }
        };
        // One a finish cut short by a panic took is emitted again.
        taken
            .or_else(|| self.emit_again(ctx, row, name))
            .ok_or_else(|| "its unit does not lower to it".to_string())
    }

    /// Emit the unit at `row` once more for its body `name` alone, as the
    /// emitter builds it.
    fn emit_again(self, ctx: &mut Context, row: usize, name: &str) -> Option<Ptr<Operation>> {
        let mut functions = self.emit_unit(ctx, row).functions.ok()?;
        let wanted = functions.remove(name);
        for op in functions.into_values() {
            Operation::erase(op, ctx);
        }
        wanted
    }

    /// Decode the unit placing the function at `row` and emit it, through a
    /// view of the package of its own.
    fn emit_unit(self, ctx: &mut Context, row: usize) -> EmittedUnit {
        let PackageUnit {
            program,
            declarations,
            reached,
        } = match self.package.unit(row) {
            Ok(unit) => unit,
            Err(error) => {
                return EmittedUnit {
                    functions: Err(error),
                    reached: Vec::new(),
                };
            }
        };
        let _emit = timing::span("package.unit.lower");
        let functions = (self.emit)(ctx, &program, &declarations)
            .map(|functions| functions.into_iter().collect());
        EmittedUnit {
            functions,
            reached: reached.messages(&self.package.declarations),
        }
    }

    /// Why each package declaration the emission of the unit at `row`
    /// reached does not decode.
    fn unit_reached(self, row: usize) -> Vec<String> {
        self.unit_start(row)
            .ok()
            .and_then(|start| {
                let table = self.table.borrow();
                table.units.get(&start).map(|unit| unit.reached.clone())
            })
            .unwrap_or_default()
    }

    /// Where the record of the unit placing the function at `row` starts,
    /// which tells it from the package's others.
    fn unit_start(self, row: usize) -> std::result::Result<usize, String> {
        self.package
            .declarations
            .body_range(row)
            .map(|range| range.start)
            .ok_or_else(|| "the package holds no unit for it".to_string())
    }
}

/// Each finished body as MIR, by name.
type ExportedBodies = Vec<(String, MirFunction)>;

/// A body's place in the package: its row, and how many `_REMOVED_ARG`
/// clones deep it is ([`clone_depth`]).
type BodyKey = (usize, usize);

/// A package's one context, and the bodies it holds.
struct PackageModule {
    ctx: Context,
    /// Apart from `ctx`, so a pass holds the context while the bodies it
    /// reads are looked up.
    table: RefCell<BodyTable>,
}

/// What a package's context holds of its bodies.
#[derive(Default)]
struct BodyTable {
    /// Each unit emitted so far, by where its record starts.
    units: HashMap<usize, EmittedUnit>,
    /// Each body lowered and not finished, by row.
    lowered: HashMap<usize, LoweredBody>,
    /// Each finished body, in package order, a clone after its generator.
    finished: BTreeMap<BodyKey, FinishedBody>,
    /// The bodies being finished, outermost first.
    finishing: Vec<BodyKey>,
    /// Each lowered body's callees a cycle walk follows, by row.
    edges: HashMap<usize, Arc<[String]>>,
    /// Whether each row's function lies on a cycle
    /// ([`HeldBodies::on_cycle`]), or, by `true`, on one through another body
    /// ([`HeldBodies::on_cycle_through_another`]), once answered.
    cycles: HashMap<(usize, bool), bool>,
    /// Whether each row's function reaches a cycle along the calls a pass,
    /// by its name, follows ([`HeldBodies::reaches_cycle`]), once answered:
    /// keyed by the pass, since each pass follows its own subset of the calls
    /// [`Self::cycles`] answers over.
    reaching: HashMap<(usize, &'static str), bool>,
}

/// A unit as its importer emitted it.
struct EmittedUnit {
    /// Each function it places that no lowering took yet, or why it was not
    /// emitted.
    functions: std::result::Result<HashMap<String, Ptr<Operation>>, String>,
    /// Why each package declaration its emission reached does not decode,
    /// in package order.
    reached: Vec<String>,
}

/// A body `lower-lit` lowered.
struct LoweredBody {
    /// The module whose one generator it is.
    module: ModuleOp,
    /// The view of the package its lowering read, and its finish reads.
    view: PackageView,
    /// Why it was not lowered, or the verifier's finding after a step.
    finding: Option<String>,
}

/// A body as its importer finished it, and its verdict.
#[derive(Default)]
struct FinishedBody {
    /// Its detached generator; `None` when its unit is not emitted.
    generator: Option<Ptr<Operation>>,
    /// Whether its lowering and its finish ran: a refused body is left as
    /// the emitter, or the pass that cloned it, built it.
    lowered: bool,
    recorded: FinishedPipeline,
    /// Why each package declaration its unit's emission or its finish
    /// reached does not decode, in the order they were reached.
    reached: Vec<String>,
    /// Those, then why it does not lower, or its finish's and the
    /// verifier's findings.
    findings: Vec<String>,
}

/// A body as [`HeldBodies::staged`] reads it.
#[derive(Clone, Copy)]
struct StagedView<'t> {
    op: Ptr<Operation>,
    registers: u32,
    fresh: &'t [FreshSplice<Value>],
}

impl StagedView<'_> {
    /// The callee a copy of the body made as `op` through `map` is.
    fn copied(&self, op: Ptr<Operation>, map: &IrMapping) -> PackageCallee {
        PackageCallee {
            op,
            registers: self.registers,
            fresh: self
                .fresh
                .iter()
                .map(|record| record.filter_map_registers(|value| map.lookup_value(value)))
                .collect(),
        }
    }
}

/// [`HeldBodies::generators_at`].
struct StagedGenerators<'a> {
    bodies: HeldBodies<'a>,
    stage: usize,
}

impl PackageGenerators for StagedGenerators<'_> {
    fn holds(&self, ctx: &mut Context, name: &str) -> bool {
        !self.bodies.finishing_body(name) && self.bodies.contains(ctx, name)
    }

    fn on_cycle(&self, ctx: &mut Context, name: &str) -> bool {
        self.bodies.on_cycle(ctx, name)
    }

    fn on_cycle_through_another(&self, ctx: &mut Context, name: &str) -> bool {
        self.bodies.on_cycle_through_another(ctx, name)
    }

    fn reaches_cycle(
        &self,
        ctx: &mut Context,
        name: &str,
        pass: &'static str,
        follows: &dyn Fn(&str) -> bool,
    ) -> bool {
        self.bodies.reaches_cycle(ctx, name, pass, follows)
    }

    fn removals(&self, ctx: &mut Context, name: &str) -> Option<Removals> {
        self.bodies.removals(ctx, name, self.stage)
    }

    fn materialize(
        &self,
        ctx: &mut Context,
        module: ModuleOp,
        declarations: &Declarations,
        name: &str,
    ) -> Result<Option<PackageCallee>> {
        let callee = self.bodies.staged(ctx, name, self.stage, |ctx, staged| {
            let mut map = IrMapping::new();
            let op = copy(ctx, staged.op, &mut map);
            staged.copied(op, &map)
        });
        if let Some(callee) = &callee {
            define_callee(ctx, module, declarations, (name, callee.op))?;
        }
        Ok(callee)
    }

    fn declare_clone(&self, declaration: FunctionDeclaration) {
        self.bodies.package.declarations.register_clone(declaration);
    }
}

/// [`PackageBodies::generators_at`]: each question takes the package's lock
/// and asks a [`StagedGenerators`] in the package's context, never the
/// program's.
struct ProgramGenerators<'a> {
    bodies: &'a PackageBodies,
    stage: usize,
}

impl ProgramGenerators<'_> {
    /// `ask` of the generators as the package's own context holds them.
    fn ask<R>(&self, ask: impl FnOnce(&mut Context, &StagedGenerators<'_>) -> R) -> R {
        self.bodies.locked(|held, bodies| {
            ask(
                held,
                &StagedGenerators {
                    bodies,
                    stage: self.stage,
                },
            )
        })
    }
}

impl PackageGenerators for ProgramGenerators<'_> {
    fn holds(&self, _: &mut Context, name: &str) -> bool {
        self.ask(|held, generators| generators.holds(held, name))
    }

    fn on_cycle(&self, _: &mut Context, name: &str) -> bool {
        self.ask(|held, generators| generators.on_cycle(held, name))
    }

    fn on_cycle_through_another(&self, _: &mut Context, name: &str) -> bool {
        self.ask(|held, generators| generators.on_cycle_through_another(held, name))
    }

    fn reaches_cycle(
        &self,
        _: &mut Context,
        name: &str,
        pass: &'static str,
        follows: &dyn Fn(&str) -> bool,
    ) -> bool {
        self.ask(|held, generators| generators.reaches_cycle(held, name, pass, follows))
    }

    fn removals(&self, _: &mut Context, name: &str) -> Option<Removals> {
        self.ask(|held, generators| generators.removals(held, name))
    }

    fn materialize(
        &self,
        ctx: &mut Context,
        module: ModuleOp,
        declarations: &Declarations,
        name: &str,
    ) -> Result<Option<PackageCallee>> {
        let callee = self.bodies.locked(|held, bodies| {
            bodies
                .staged(held, name, self.stage, |held, staged| {
                    let mut map = IrMapping::new();
                    copy_into(held, staged.op, ctx, &mut map).map(|op| staged.copied(op, &map))
                })
                .transpose()
        })?;
        if let Some(callee) = &callee {
            define_callee(ctx, module, declarations, (name, callee.op))?;
        }
        Ok(callee)
    }

    fn declare_clone(&self, declaration: FunctionDeclaration) {
        self.bodies.package.declarations.register_clone(declaration);
    }
}

/// The generator `name` is a `_REMOVED_ARG` clone of, and how many clones
/// deep it is: zero for a generator itself.
fn clone_depth(name: &str) -> (&str, usize) {
    let generator = removed_argument_generator(name);
    let suffix = removed_argument_symbol("").len();
    (generator, (name.len() - generator.len()) / suffix)
}

/// Run `read` with the package loaded in `ctx` through `view`, so a module
/// linking it resolves through that view alone, then load what was loaded
/// before it: a finish nested in another's pass notes no record in the
/// outer body's view, nor the outer one in its.
fn viewed<R>(ctx: &mut Context, view: &PackageView, read: impl FnOnce(&mut Context) -> R) -> R {
    let outer = loaded_package(ctx, STD_PACKAGE);
    if let Some(imported) = &view.declarations.imported {
        load_package(ctx, STD_PACKAGE, imported.clone());
    }
    let result = read(ctx);
    if let Some(outer) = outer {
        load_package(ctx, STD_PACKAGE, outer);
    }
    result
}

/// A module whose one generator is `op`, the detached body `name`, linking
/// the package `declarations` view.
fn lone_module(
    ctx: &mut Context,
    (name, op): (&str, Ptr<Operation>),
    declarations: &Declarations,
) -> Result<ModuleOp> {
    let mut module = GeneratorModule::declaring(ctx, declarations, &|_| None)?;
    module.define(ctx, name, op);
    Ok(module.module())
}

/// A detached copy of `op` within `ctx`, its values mapped in `map`.
fn copy(ctx: &mut Context, op: Ptr<Operation>, map: &mut IrMapping) -> Ptr<Operation> {
    clone_operation(op, ctx, &mut IRRewriter::<DummyListener>::default(), map)
}

/// A detached copy of `op`, an op of the package's context `held`, in `ctx`,
/// its values mapped in `map`.
fn copy_into(
    held: &Context,
    op: Ptr<Operation>,
    ctx: &mut Context,
    map: &mut IrMapping,
) -> Result<Ptr<Operation>> {
    clone_operation_into_context(
        op,
        held,
        ctx,
        &mut IRRewriter::<DummyListener>::default(),
        map,
    )
}

/// The generator `op` of the body `name` as MIR, counting the registers it
/// names and no more.
fn export(
    ctx: &Context,
    name: &str,
    op: Ptr<Operation>,
) -> std::result::Result<MirFunction, String> {
    export_body(ctx, &ExportContext::default(), op)
        .map(|(_, mut function, _)| {
            trim_registers(&mut function);
            function
        })
        .map_err(|error| {
            format!(
                "the package body `{name}` does not export: {}",
                error.disp(ctx)
            )
        })
}
