//! The functions a module's calls may name, each with its declaration, and
//! the call graph a pre-elaboration pass walks over them.
//!
//! A callee resolves as MLIR's `SymbolTable` resolves one for the pass
//! asking ([`Callees`]); the graph is [`ProgramGraph`]. A callee the module
//! does not define is read across the package seam ([`PackageSeam`]) as
//! its own finish staged it ([`PackageGenerators`]), its generator added to
//! the module when a pass first reaches it, as upstream materializes a
//! package's generator on its first use.

use mojito_symbol::symbol::removed_argument_generator;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use pliron::builtin::op_interfaces::{SingleBlockRegionInterface, SymbolOpInterface};
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::identifier::{Identifier, Legaliser};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::op_cast;
use pliron::operation::Operation;
use pliron::pass::{Analysis, AnalysisManager};
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;
use pliron::{input_err, input_err_noloc};

use mojito_ast::ast::ArgConvention;
use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::Declarations;

use crate::call_bindings::passes_receiver;
use crate::call_order::{BottomUp, bottom_up};
use crate::export::export_declarations;
use crate::fold::FoldAdaptor;
use crate::inline_cost::FreshSplice;
use crate::kgen::call::{CallOp, CallOpInterface, CallParamOp, RaiseEdgeInterface};
use crate::kgen::module::{Callee, FunctionTable, KgenModule};
use crate::kgen::ops::{ExternGeneratorOp, FuncOp, GeneratorOp, Signature};
use crate::mojito::call::{CallMethodOp, OptionalConvention};
use crate::mojito::memory::passes_address_at;
use crate::package::Removals;
use crate::transforms::callee_reads::followed_callees;
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::ExportContext;

/// The functions of a `builtin.module`, as a fold reads the callee of a
/// call.
///
/// They are the module's own, shared with its [`KgenModule`]: a function of
/// the module's imported package, which only a generator's module has, is not
/// among them, nor is an undeclared one. The default names no function.
#[derive(Default)]
pub struct Callees(Arc<FunctionTable>);

impl Callees {
    /// The functions `module` itself holds.
    pub fn of(module: &KgenModule) -> Self {
        Self(Arc::clone(module.functions()))
    }

    /// The function `symbol` names.
    ///
    /// # Errors
    ///
    /// A declaration that does not export.
    pub fn callee(&self, ctx: &Context, symbol: &str) -> Result<Option<&Callee>> {
        self.0.callee(ctx, symbol)
    }
}

/// A module's function ops as a pre-elaboration call-graph pass walks
/// them, the program's own bodies alone.
///
/// It holds a row per function op with a body, in the order the module
/// exports them, the rows the pass follows, and its walk callees first
/// along their calls (`followed_callees`).
pub struct ProgramGraph {
    /// Each function op with a body, by row.
    pub functions: Vec<(String, Ptr<Operation>)>,
    pub rows: HashMap<String, usize>,
    /// The rows of the functions the pass follows.
    pub followed: HashSet<usize>,
    pub walk: BottomUp,
    /// The module's symbols, and the declarations read, or its own.
    pub types: TrivialTypes,
}

impl ProgramGraph {
    /// The graph of `module`, following each function `follows` accepts, read by `read` when given, and by the module's
    /// own declarations otherwise, beside the package it links as the
    /// context has loaded it ([`linked_package`](crate::kgen::module::linked_package)).
    ///
    /// # Errors
    ///
    /// A declaration, type, or attribute that does not export.
    pub fn build(
        ctx: &Context,
        module: ModuleOp,
        params: &ExportContext,
        read: Option<Declarations>,
        follows: FollowsCallee,
    ) -> Result<Self> {
        let functions = function_ops(ctx, module)?;
        let rows: HashMap<String, usize> = functions
            .iter()
            .enumerate()
            .map(|(row, (name, _))| (name.clone(), row))
            .collect();
        let declarations = match read {
            Some(declarations) => declarations,
            None => export_declarations(ctx, params, module, &|_| None)?,
        };
        let types = TrivialTypes::of_module(ctx, module, declarations)?;
        let mut followed = HashSet::new();
        for (row, (name, _)) in functions.iter().enumerate() {
            if follows_function(ctx, types.module(), follows, name)? {
                followed.insert(row);
            }
        }
        let mut edges = Vec::with_capacity(functions.len());
        for (name, function) in &functions {
            let callees = followed_callees(ctx, (name, *function), types.module(), |callee| {
                Ok(rows.get(callee).is_some_and(|row| followed.contains(row)))
            })?;
            edges.push(callees.iter().map(|callee| rows[callee]).collect());
        }
        let walk = bottom_up(&edges, &followed);
        Ok(Self {
            functions,
            rows,
            followed,
            walk,
            types,
        })
    }
}

/// The generators of a linked package, each as its own finish staged it at
/// the running pass's place in the pipeline.
///
/// Each question may emit or finish a body to answer, which a finish does in
/// the context its pass runs in, `ctx`. A program's pass runs in another
/// context than the package's, which it only adds a generator to.
pub trait PackageGenerators {
    /// Whether the package holds the function `name` and no running finish
    /// is finishing it.
    fn holds(&self, ctx: &mut Context, name: &str) -> bool;

    /// Whether `name` lies on a cycle of the package's calls.
    fn on_cycle(&self, ctx: &mut Context, name: &str) -> bool;

    /// Whether `name` lies on a cycle of the package's calls through
    /// another body.
    fn on_cycle_through_another(&self, ctx: &mut Context, name: &str) -> bool;

    /// Whether `name` lies on a cycle or reaches one through the callees
    /// `follows` accepts, those of the pass `pass`, asked in `ctx`.
    ///
    /// # Errors
    ///
    /// `follows`'.
    fn reaches_cycle(
        &self,
        ctx: &mut Context,
        name: &str,
        pass: &'static str,
        follows: &Follows<'_>,
    ) -> Result<bool>;

    /// The arguments and compile-time parameters `name` removed; `None`
    /// when its unit is not emitted.
    fn removals(&self, ctx: &mut Context, name: &str) -> Option<Removals>;

    /// Add the generator of `name`, so `symbols`, those of `module`, declare
    /// it, at the end of `module`; `None` when the package holds no lowered
    /// body for it.
    ///
    /// # Errors
    ///
    /// A staged body that does not clone, or that `symbols` do not declare.
    fn materialize(
        &self,
        ctx: &mut Context,
        module: ModuleOp,
        symbols: &KgenModule,
        name: &str,
    ) -> Result<Option<PackageCallee>>;

    /// Declare the `_REMOVED_ARG` clone a body's finish made, in the package
    /// and in `ctx`, the context the finish runs in.
    ///
    /// # Errors
    ///
    /// A declaration that does not import.
    fn declare_clone(&self, ctx: &mut Context, declaration: FunctionDeclaration) -> Result<()>;

    /// Declare in `ctx` the `_REMOVED_ARG` clone `name` the package holds
    /// ([`Self::declare_clone`]), which the pass names; nothing when it
    /// holds none.
    ///
    /// # Errors
    ///
    /// A declaration that does not import.
    fn import_clone(&self, ctx: &mut Context, name: &str) -> Result<()>;
}

/// Whether a call-graph pass follows the calls of a function so declared, a
/// function of the module's.
pub type FollowsCallee = fn(&Context, &Callee, &KgenModule) -> Result<bool>;

/// Whether a pass follows the callee of a name, by its declaration in the
/// context it is asked in.
pub type Follows<'f> = dyn Fn(&Context, &str) -> Result<bool> + 'f;

/// The package seam a pre-elaboration call-graph pass reads a callee the
/// module does not define across.
#[derive(Clone, Copy)]
pub struct PackageSeam<'a> {
    pub generators: &'a dyn PackageGenerators,
    /// Whose bodies the module holds: a program's, or the one package body
    /// a finish runs the pipeline over.
    pub caller: SeamCaller,
}

/// Whose bodies a module read across a [`PackageSeam`] holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeamCaller {
    /// A program's own: a pass reads none of a package callee's removals
    /// but those a direct call's rewrite to its clone reads.
    Program,
    /// The one package body being finished, which reads its package
    /// callees' removals as their own runs of the pass left them, and
    /// whose clone without its unused arguments its finish made when
    /// `cloned`.
    PackageBody { cloned: bool },
}

/// Which package callees on a cycle a pass reads no body of. A caller's
/// own component never arises at the package seam, since a package body
/// calls no program body.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PackageCycles {
    /// Every one on a cycle, as upstream's `RemoveUnusedParams` reads none.
    Refused,
    /// Every one on a cycle or reaching one along the pass's own calls, as
    /// upstream's `InlineParametric` reads none.
    Reached,
}

/// A package callee added to a module ([`PackageGenerators::materialize`]).
pub struct PackageCallee {
    /// Its `kgen.generator`, at the module's end.
    pub op: Ptr<Operation>,
    /// The count of its registers, which its own run left past the registers
    /// it names: a splice numbers the caller's values past it.
    pub registers: u32,
    /// The records of the splices its own run made, over its values, which its
    /// price reads.
    pub fresh: Vec<FreshSplice<Value>>,
}

/// The `deinit` receiver `op` passes, upstream's `DeinitMem` operand: a
/// `mojito.call_method`'s or `kgen.call_param`'s receiver when its
/// callee's receiver convention is `deinit`, or the first argument of a
/// `kgen.call` of a function `symbols` say takes a `deinit` receiver.
///
/// # Errors
///
/// As [`KgenModule::declaration`].
pub(crate) fn deinit_receiver(
    ctx: &Context,
    op: Ptr<Operation>,
    symbols: &KgenModule,
) -> Result<Option<Value>> {
    let declaration = match called_function(ctx, op) {
        Some(symbol) => symbols.declaration(ctx, &symbol)?,
        None => None,
    };
    Ok(passed_deinit_receiver(ctx, op, declaration))
}

/// [`deinit_receiver`] of `op`, `declaration` that of the function a
/// `kgen.call` names ([`called_function`]).
pub(crate) fn passed_deinit_receiver(
    ctx: &Context,
    op: Ptr<Operation>,
    declaration: Option<&FunctionDeclaration>,
) -> Option<Value> {
    let deinit = |convention: &OptionalConvention| {
        matches!(convention.export(), Ok(Some(ArgConvention::Deinit)))
    };
    let receiver = || op.deref(ctx).operands().next();
    if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
        return call
            .gap(ctx)
            .filter(|gap| deinit(&gap.receiver_convention))
            .and_then(|_| receiver());
    }
    if let Some(call) = Operation::get_op::<CallParamOp>(op, ctx) {
        return call
            .gap(ctx)
            .filter(|gap| gap.receiver && deinit(&gap.receiver_convention))
            .and_then(|_| receiver());
    }
    let call = Operation::get_op::<CallOp>(op, ctx)?;
    let declaration = declaration?;
    (passes_receiver(declaration) && declaration.receiver_convention == Some(ArgConvention::Deinit))
        .then(|| call.arguments(ctx).first().copied())
        .flatten()
}

/// The function `op` names when it is a `kgen.call`.
pub(crate) fn called_function(ctx: &Context, op: Ptr<Operation>) -> Option<String> {
    Operation::get_op::<CallOp>(op, ctx)?
        .callee(ctx)
        .map(|callee| callee.symbol)
}

/// Whether the calls reading `value` pass it by address: some call reads it,
/// and each passes the address of the value its parameter takes.
pub(crate) fn passed_by_address(ctx: &Context, value: Value, adaptor: &FoldAdaptor<'_>) -> bool {
    let ty = value.get_type(ctx);
    let mut called = false;
    for using in value.uses(ctx) {
        let op = using.user_op();
        let dynamic = Operation::get_op_dyn(op, ctx);
        if op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref()).is_none() {
            continue;
        }
        called = true;
        let index = using.find_index(ctx);
        if !passes_address_at(ctx, op, index, ty, adaptor) {
            return false;
        }
    }
    called
}

impl Analysis for Callees {
    fn name(&self) -> &'static str {
        "callees"
    }

    fn compute(op: Ptr<Operation>, ctx: &Context, analyses: &mut AnalysisManager) -> Result<Self> {
        analyses.compute_analysis::<TrivialTypes>(op, ctx)?;
        analyses.try_get_analysis::<TrivialTypes>(op).map_or_else(
            || {
                input_err!(
                    op.deref(ctx).loc(),
                    "the callees are read through a module's `trivial-types`"
                )
            },
            |types| Ok(Self::of(types.module())),
        )
    }
}

/// The package callees one run of a call-graph pass reads at the program
/// seam, for a callee the program does not define: each read once,
/// imported into the module on first reach, and erased when the run ends
/// ([`Self::erase`]), so the program never holds them.
pub(crate) struct PackageCallees<'a> {
    seam: Option<PackageSeam<'a>>,
    /// The pass's name, which keys the package's memo of the bodies that
    /// reach a cycle along the pass's own calls.
    pass: &'static str,
    follows: FollowsCallee,
    cycles: PackageCycles,
    /// Each callee asked for, by symbol, with its import's index when the pass
    /// reads its body.
    read: HashMap<String, Option<usize>>,
    imported: Vec<PackageCallee>,
    /// The removals of each callee [`Self::prepare`] was asked for.
    staged: HashMap<String, Option<Removals>>,
    /// Whether each callee [`Self::prepare_clone`] was asked for is called
    /// by its clone.
    cloned: HashMap<String, bool>,
}

impl<'a> PackageCallees<'a> {
    /// The reader of `seam` for the pass `pass`, following the callees
    /// `follows` accepts and refusing those `cycles` says; no seam reads no
    /// package callee.
    pub(crate) fn new(
        seam: Option<PackageSeam<'a>>,
        pass: &'static str,
        follows: FollowsCallee,
        cycles: PackageCycles,
    ) -> Self {
        Self {
            seam,
            pass,
            follows,
            cycles,
            read: HashMap::new(),
            imported: Vec::new(),
            staged: HashMap::new(),
            cloned: HashMap::new(),
        }
    }

    /// The index of the package callee `name`'s import, which the module does
    /// not define, when the pass reads its body at the program seam: one no
    /// running finish is finishing, the package holds, the pass follows, and its
    /// cycle rule admits, its body as its own run of the pass at the running
    /// pass's index left it, lowered. It is imported at `module`'s end the
    /// first time it is asked for.
    ///
    /// # Errors
    ///
    /// As [`PackageGenerators::materialize`] and [`KgenModule::declaration`].
    pub(crate) fn body(
        &mut self,
        ctx: &mut Context,
        module: ModuleOp,
        types: &TrivialTypes,
        name: &str,
    ) -> Result<Option<usize>> {
        if let Some(&read) = self.read.get(name) {
            return Ok(read);
        }
        let callee = match self.readable(ctx, types, name)? {
            Some(generators) => generators.materialize(ctx, module, types.module(), name)?,
            None => None,
        };
        let read = callee.map(|callee| {
            self.imported.push(callee);
            self.imported.len() - 1
        });
        self.read.insert(name.to_string(), read);
        Ok(read)
    }

    /// Whether the run reads across a package seam at all.
    pub(crate) const fn crosses(&self) -> bool {
        self.seam.is_some()
    }

    /// Whose bodies the module holds; a program's without a seam.
    pub(crate) fn caller(&self) -> SeamCaller {
        self.seam.map_or(SeamCaller::Program, |seam| seam.caller)
    }

    /// The package the seam reads, if any.
    pub(crate) fn generators(&self) -> Option<&'a dyn PackageGenerators> {
        self.seam.map(|seam| seam.generators)
    }

    /// Ask for the removals [`Self::staged_removals`] answers of the package
    /// callee `name`, which the module does not define: a reader holding its
    /// context shared cannot finish a body to answer.
    ///
    /// # Errors
    ///
    /// As [`KgenModule::declaration`].
    pub(crate) fn prepare(
        &mut self,
        ctx: &mut Context,
        types: &TrivialTypes,
        name: &str,
    ) -> Result<()> {
        if self.staged.contains_key(name) {
            return Ok(());
        }
        let removals = self
            .readable(ctx, types, name)?
            .and_then(|package| package.removals(ctx, name));
        self.staged.insert(name.to_string(), removals);
        Ok(())
    }

    /// Ask for what [`Self::calls_clone`] answers of the package callee
    /// `name` in `caller`, the one function of the module.
    ///
    /// # Errors
    ///
    /// As [`KgenModule::declaration`].
    pub(crate) fn prepare_clone(
        &mut self,
        ctx: &mut Context,
        types: &TrivialTypes,
        (caller, name): (&str, &str),
    ) -> Result<()> {
        if self.cloned.contains_key(name) {
            return Ok(());
        }
        let cloned = self.clone_removals(ctx, types, caller, name)?.is_some();
        self.cloned.insert(name.to_string(), cloned);
        Ok(())
    }

    /// Whether [`Self::prepare`] was asked for the package callee `name`.
    pub(crate) fn prepared(&self, name: &str) -> bool {
        self.staged.contains_key(name)
    }

    /// The removed arguments and parameters of the package callee `name`,
    /// which the module does not define, as its own run of the pass at the
    /// running pass's index left them, when the pass reads it
    /// ([`Self::body`]'s rule).
    ///
    /// # Errors
    ///
    /// A callee [`Self::prepare`] was not asked for: reading none of its
    /// removals would keep what the pass removes.
    pub(crate) fn staged_removals(&self, name: &str) -> Result<Option<&Removals>> {
        self.staged.get(name).map_or_else(
            || input_err_noloc!("`{}` reads the removals of `{name}` unprepared", self.pass),
            |removals| Ok(removals.as_ref()),
        )
    }

    /// Whether direct calls of the package callee `name` name its clone
    /// ([`Self::clone_removals`]).
    ///
    /// # Errors
    ///
    /// A callee [`Self::prepare_clone`] was not asked for.
    pub(crate) fn calls_clone(&self, name: &str) -> Result<bool> {
        self.cloned.get(name).copied().map_or_else(
            || input_err_noloc!("`{}` reads the clone of `{name}` unprepared", self.pass),
            Ok,
        )
    }

    /// The import at `at` ([`Self::body`]).
    pub(crate) fn callee(&self, at: usize) -> &PackageCallee {
        &self.imported[at]
    }

    /// The arguments the package callee `name`, which the module does not
    /// define, removed, whose clone a direct call of it made in `caller` names
    /// instead: its removals as its own run of the pass at the running pass's
    /// index left them, when they hold an argument.
    ///
    /// `None` for one of `caller`'s own clone family, one being finished,
    /// one the package does not hold, one the pass does not
    /// follow, and one on a cycle through another body.
    ///
    /// # Errors
    ///
    /// As [`KgenModule::declaration`].
    pub(crate) fn clone_removals(
        &self,
        ctx: &mut Context,
        types: &TrivialTypes,
        caller: &str,
        name: &str,
    ) -> Result<Option<Vec<u32>>> {
        let Some(package) = self.generators() else {
            return Ok(None);
        };
        if removed_argument_generator(name) == removed_argument_generator(caller)
            || !package.holds(ctx, name)
            || !self.follows(ctx, types, name)?
            || package.on_cycle_through_another(ctx, name)
        {
            return Ok(None);
        }
        Ok(package
            .removals(ctx, name)
            .map(|(args, _)| args)
            .filter(|args| !args.is_empty()))
    }

    /// Erase every package callee the run imported.
    pub(crate) fn erase(self, ctx: &mut Context) {
        for callee in self.imported {
            Operation::erase(callee.op, ctx);
        }
    }

    /// The package, when the pass reads its callee `name`: one no
    /// running finish is finishing, the package holds, the pass follows, and
    /// its cycle rule admits.
    fn readable(
        &self,
        ctx: &mut Context,
        types: &TrivialTypes,
        name: &str,
    ) -> Result<Option<&'a dyn PackageGenerators>> {
        let Some(package) = self.generators() else {
            return Ok(None);
        };
        if !package.holds(ctx, name) || !self.follows(ctx, types, name)? {
            return Ok(None);
        }
        let refused = match self.cycles {
            PackageCycles::Reached => {
                package.reaches_cycle(ctx, name, self.pass, &|ctx, callee| {
                    self.follows(ctx, types, callee)
                })?
            }
            PackageCycles::Refused => package.on_cycle(ctx, name),
        };
        Ok((!refused).then_some(package))
    }

    /// Whether the pass follows the function `name`, by its declaration.
    fn follows(&self, ctx: &Context, types: &TrivialTypes, name: &str) -> Result<bool> {
        follows_function(ctx, types.module(), self.follows, name)
    }
}

/// Add `op`, the detached generator of the package function `name`, at the
/// end of `module`, named apart from the module's symbols.
///
/// # Errors
///
/// When `symbols`, those of the module, through which its program reads the
/// package, declare no `name`.
pub(crate) fn define_callee(
    ctx: &mut Context,
    module: ModuleOp,
    symbols: &KgenModule,
    (name, op): (&str, Ptr<Operation>),
) -> Result<()> {
    if symbols.lookup_function(name)?.is_none() {
        return input_err_noloc!("the linked package declares no `{name}`");
    }
    let symbol = unique_identifier(ctx, module, name);
    if let Some(generator) = Operation::get_op::<GeneratorOp>(op, ctx) {
        generator.set_symbol_name(ctx, symbol);
    }
    op.insert_at_back(module.get_body(ctx, 0), ctx);
    Ok(())
}

/// An identifier for `symbol` no function op of `module` holds: a
/// generator a pass adds to a built module, a `_REMOVED_ARG` clone or an
/// imported package callee, named apart from the module's own.
pub(crate) fn unique_identifier(ctx: &Context, module: ModuleOp, symbol: &str) -> Identifier {
    let held: HashSet<String> = module
        .get_body(ctx, 0)
        .deref(ctx)
        .iter(ctx)
        .filter_map(|op| {
            Operation::get_op::<GeneratorOp>(op, ctx)
                .map(|generator| generator.get_symbol_name(ctx))
                .or_else(|| {
                    Operation::get_op::<FuncOp>(op, ctx).map(|func| func.get_symbol_name(ctx))
                })
                .or_else(|| {
                    Operation::get_op::<ExternGeneratorOp>(op, ctx)
                        .map(|generator| generator.get_symbol_name(ctx))
                })
        })
        .map(|name| name.to_string())
        .collect();
    let mut legaliser = Legaliser::default();
    let base = legaliser.legalise(symbol);
    let mut name = base.clone();
    let mut counter = 0;
    while held.contains(&name.to_string()) {
        name = legaliser.legalise(&format!("{base}_{counter}"));
        counter += 1;
    }
    name
}

/// The function ops of `module` with a body, by symbol.
pub(crate) fn function_ops(
    ctx: &Context,
    module: ModuleOp,
) -> Result<Vec<(String, Ptr<Operation>)>> {
    let mut ops = Vec::new();
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        if Operation::is_op::<GeneratorOp>(op, ctx) || Operation::is_op::<FuncOp>(op, ctx) {
            ops.push((Signature::of(ctx, op)?.symbol, op));
        }
    }
    Ok(ops)
}

/// Whether a pass following what `follows` accepts follows the function
/// `name` of `module`; an undeclared one none does.
fn follows_function(
    ctx: &Context,
    module: &KgenModule,
    follows: FollowsCallee,
    name: &str,
) -> Result<bool> {
    let callee = module.callee(ctx, name)?;
    callee.map_or(Ok(false), |callee| follows(ctx, callee, module))
}
