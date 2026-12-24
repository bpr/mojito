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
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use pliron::builtin::op_interfaces::{SingleBlockRegionInterface, SymbolOpInterface};
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::identifier::{Identifier, Legaliser};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::{Op, op_cast};
use pliron::operation::Operation;
use pliron::pass::{Analysis, AnalysisManager};
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::{input_err, input_err_noloc};

use mojito_ast::ast::ArgConvention;
use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::Declarations;
use mojito_ir::MirWitness;
use mojito_ir::call_bindings::passes_receiver;
use mojito_ir::call_order::{BottomUp, bottom_up};
use mojito_ir::inline_cost::FreshSplice;

use crate::export::{export_declarations, export_function_declaration};
use crate::fold::FoldAdaptor;
use crate::kgen::call::{CallOp, CallOpInterface, CallParamOp, RaiseEdgeInterface};
use crate::kgen::decl::import_declaration;
use crate::kgen::ops::{ExternGeneratorOp, FuncOp, GeneratorOp, Signature};
use crate::lit::traits::requirement_declaration;
use crate::mojito::call::{CallMethodOp, OptionalConvention};
use crate::mojito::memory::passes_address_at;
use crate::package::Removals;
use crate::transforms::callee_reads::followed_callees;
use crate::transforms::trivial_types::TrivialTypes;
use crate::types::ExportContext;

/// The analysis of a `builtin.module`, which reads a function's declaration
/// when a pass first asks for it.
///
/// A function of the module's imported package, which only a generator's
/// module has, is not among them, nor is one MIR does not declare. The
/// default names no function.
#[derive(Default)]
pub struct Callees {
    functions: HashMap<String, (Ptr<Operation>, OnceCell<Option<Callee>>)>,
    params: ExportContext,
}

/// A function a call may name.
pub struct Callee {
    /// The `!kgen.generator` a call of it types its callee by.
    pub signature: TypeHandle,
    pub declaration: FunctionDeclaration,
}

impl Callees {
    /// The function `symbol` names.
    pub fn callee(&self, ctx: &Context, symbol: &str) -> Result<Option<&Callee>> {
        let Some((op, callee)) = self.functions.get(symbol) else {
            return Ok(None);
        };
        if let Some(callee) = callee.get() {
            return Ok(callee.as_ref());
        }
        let read = self.read(ctx, *op)?;
        Ok(callee.get_or_init(|| read).as_ref())
    }

    /// Answer the function op `op` too, by the MIR symbol it carries, unless
    /// a function op already answers it: a package callee a pass added
    /// to the module ([`PackageCallees::body`]).
    ///
    /// # Errors
    ///
    /// An op whose symbol does not read.
    pub fn insert(&mut self, ctx: &Context, op: Ptr<Operation>) -> Result<()> {
        let symbol = Signature::of(ctx, op)?.symbol;
        self.functions
            .entry(symbol)
            .or_insert_with(|| (op, OnceCell::new()));
        Ok(())
    }

    /// The analysis of `module`, each callee read on first use.
    ///
    /// # Errors
    ///
    /// A function op whose symbol does not read.
    pub fn of_module(ctx: &Context, module: ModuleOp) -> Result<Self> {
        Self::compute(module.get_operation(), ctx, &mut AnalysisManager::default())
    }

    fn read(&self, ctx: &Context, op: Ptr<Operation>) -> Result<Option<Callee>> {
        let carried = Signature::of(ctx, op)?;
        let signature = match Operation::get_op::<FuncOp>(op, ctx) {
            Some(func) => func.declared(ctx),
            None => Some(carried.func_type_generator),
        };
        let declaration = export_function_declaration(ctx, &self.params, op, &carried)?;
        Ok(signature
            .zip(declaration)
            .map(|(signature, declaration)| Callee {
                signature,
                declaration,
            }))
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
    /// The declarations read, or the module's own.
    pub declarations: Declarations,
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
        follows: impl Fn(&FunctionDeclaration, &Declarations) -> bool,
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
        let followed: HashSet<usize> = declarations
            .functions
            .iter()
            .filter(|declaration| follows(declaration, &declarations))
            .filter_map(|declaration| rows.get(&declaration.lowered_name).copied())
            .collect();
        let mut edges = Vec::with_capacity(functions.len());
        for (name, function) in &functions {
            let callees =
                followed_callees(ctx, params, (name, *function), &declarations, |callee| {
                    rows.get(callee).is_some_and(|row| followed.contains(row))
                })?;
            edges.push(callees.iter().map(|callee| rows[callee]).collect());
        }
        let walk = bottom_up(&edges, &followed);
        Ok(Self {
            functions,
            rows,
            followed,
            walk,
            declarations,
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
    /// `follows` accepts, those of the pass `pass`.
    fn reaches_cycle(
        &self,
        ctx: &mut Context,
        name: &str,
        pass: &'static str,
        follows: &dyn Fn(&str) -> bool,
    ) -> bool;

    /// The arguments and compile-time parameters `name` removed; `None`
    /// when its unit is not emitted.
    fn removals(&self, ctx: &mut Context, name: &str) -> Option<Removals>;

    /// Add the generator of `name`, so `declarations` declare it, at the
    /// end of `module`; `None` when the package holds no lowered body for
    /// it.
    ///
    /// # Errors
    ///
    /// A staged body that does not clone, or that `declarations` do not
    /// declare.
    fn materialize(
        &self,
        ctx: &mut Context,
        module: ModuleOp,
        declarations: &Declarations,
        name: &str,
    ) -> Result<Option<PackageCallee>>;

    /// Declare the `_REMOVED_ARG` clone a body's finish made.
    fn declare_clone(&self, declaration: FunctionDeclaration);
}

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
    /// MIR's count of its registers, which its own run left past the
    /// registers it names: a splice numbers the caller's values past it.
    pub registers: u32,
    /// The records of the splices its own run made, over its values
    /// (`MirFunction::fresh_splices`), which its price reads.
    pub fresh: Vec<FreshSplice<Value>>,
}

/// The `!kgen.generator` a call of `symbol` types its callee by, as the
/// import types one.
///
/// It is the signature `declarations` declares it with, the program's own
/// function or its package's; `None` when nothing declares it.
///
/// # Errors
///
/// A declaration whose signature does not import.
pub fn declared_signature(
    ctx: &Context,
    declarations: &Declarations,
    symbol: &str,
) -> Result<Option<TypeHandle>> {
    declarations
        .function(symbol)
        .map(|declaration| {
            import_declaration(ctx, declaration).map(|(signature, _)| signature.func_type_generator)
        })
        .transpose()
}

/// The `deinit` receiver `op` passes, upstream's `DeinitMem` operand: a
/// `mojito.call_method`'s or `kgen.call_param`'s receiver when its
/// callee's receiver convention is `deinit`, or the first argument of a
/// `kgen.call` of a function `declarations` says takes a `deinit`
/// receiver.
pub(crate) fn deinit_receiver(
    ctx: &Context,
    op: Ptr<Operation>,
    declarations: &Declarations,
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
    let declaration = declarations.function(&call.callee(ctx)?.symbol)?;
    (passes_receiver(declaration) && declaration.receiver_convention == Some(ArgConvention::Deinit))
        .then(|| call.arguments(ctx).first().copied())
        .flatten()
}

/// Whether the calls reading `value` pass it by address, as MIR's
/// `addressed_registers_in` reads its register: some call reads it, and
/// each passes the address of the value its parameter takes.
///
/// # Errors
///
/// A type `types` cannot export.
pub(crate) fn passed_by_address(
    ctx: &Context,
    value: Value,
    types: &TrivialTypes,
    adaptor: &FoldAdaptor<'_>,
) -> Result<bool> {
    let ty = types.export(ctx, value.get_type(ctx))?;
    let mut called = false;
    for using in value.uses(ctx) {
        let op = using.user_op();
        let dynamic = Operation::get_op_dyn(op, ctx);
        if op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref()).is_none() {
            continue;
        }
        called = true;
        let index = using.find_index(ctx);
        if !passes_address_at(ctx, op, index, &ty, adaptor) {
            return Ok(false);
        }
    }
    Ok(called)
}

/// The signature of the requirement `witness` names, its trait's
/// declaration's as `declarations` give it; `None` when the trait declares
/// no such requirement.
///
/// # Errors
///
/// A requirement whose declaration does not import.
pub fn witness_signature(
    ctx: &Context,
    declarations: &Declarations,
    witness: &MirWitness,
) -> Result<Option<TypeHandle>> {
    declarations
        .witness_requirement(&witness.trait_name, &witness.requirement)
        .map(|requirement| {
            import_declaration(ctx, &requirement_declaration(requirement))
                .map(|(signature, _)| signature.func_type_generator)
        })
        .transpose()
}

impl Analysis for Callees {
    fn name(&self) -> &'static str {
        "callees"
    }

    fn compute(op: Ptr<Operation>, ctx: &Context, _analyses: &mut AnalysisManager) -> Result<Self> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "the callees are a `builtin.module`'s functions"
            );
        };
        let functions = module
            .get_body(ctx, 0)
            .deref(ctx)
            .iter(ctx)
            .filter(|op| {
                Operation::is_op::<FuncOp>(*op, ctx)
                    || Operation::is_op::<GeneratorOp>(*op, ctx)
                    || Operation::is_op::<ExternGeneratorOp>(*op, ctx)
            })
            .map(|op| Ok((Signature::of(ctx, op)?.symbol, (op, OnceCell::new()))))
            .collect::<Result<_>>()?;
        Ok(Self {
            functions,
            params: ExportContext::default(),
        })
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
    follows: fn(&FunctionDeclaration, &Declarations) -> bool,
    cycles: PackageCycles,
    /// Each callee asked for, by MIR symbol, with its import's index when
    /// the pass reads its body.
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
        follows: fn(&FunctionDeclaration, &Declarations) -> bool,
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
    /// As [`PackageGenerators::materialize`].
    pub(crate) fn body(
        &mut self,
        ctx: &mut Context,
        module: ModuleOp,
        declarations: &Declarations,
        name: &str,
    ) -> Result<Option<usize>> {
        if let Some(&read) = self.read.get(name) {
            return Ok(read);
        }
        let callee = match self.readable(ctx, declarations, name) {
            Some(generators) => generators.materialize(ctx, module, declarations, name)?,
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
    pub(crate) fn prepare(&mut self, ctx: &mut Context, declarations: &Declarations, name: &str) {
        if self.staged.contains_key(name) {
            return;
        }
        let removals = self
            .readable(ctx, declarations, name)
            .and_then(|package| package.removals(ctx, name));
        self.staged.insert(name.to_string(), removals);
    }

    /// Ask for what [`Self::calls_clone`] answers of the package callee
    /// `name` in `caller`, the one function of the module.
    pub(crate) fn prepare_clone(
        &mut self,
        ctx: &mut Context,
        declarations: &Declarations,
        (caller, name): (&str, &str),
    ) {
        if self.cloned.contains_key(name) {
            return;
        }
        let cloned = self
            .clone_removals(ctx, declarations, caller, name)
            .is_some();
        self.cloned.insert(name.to_string(), cloned);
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
    pub(crate) fn clone_removals(
        &self,
        ctx: &mut Context,
        declarations: &Declarations,
        caller: &str,
        name: &str,
    ) -> Option<Vec<u32>> {
        let package = self.generators()?;
        if removed_argument_generator(name) == removed_argument_generator(caller)
            || !package.holds(ctx, name)
            || !declarations
                .function(name)
                .is_some_and(|declaration| (self.follows)(declaration, declarations))
            || package.on_cycle_through_another(ctx, name)
        {
            return None;
        }
        package
            .removals(ctx, name)
            .map(|(args, _)| args)
            .filter(|args| !args.is_empty())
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
        declarations: &Declarations,
        name: &str,
    ) -> Option<&'a dyn PackageGenerators> {
        let package = self.generators()?;
        let follows = |callee: &str| {
            declarations
                .function(callee)
                .is_some_and(|declaration| (self.follows)(declaration, declarations))
        };
        if !package.holds(ctx, name) || !follows(name) {
            return None;
        }
        let refused = match self.cycles {
            PackageCycles::Reached => package.reaches_cycle(ctx, name, self.pass, &follows),
            PackageCycles::Refused => package.on_cycle(ctx, name),
        };
        (!refused).then_some(package)
    }
}

/// Add `op`, the detached generator of the package function `name`, at the
/// end of `module`, named apart from the module's symbols.
///
/// # Errors
///
/// When `declarations`, through which the module's program reads the
/// package, declare no `name`.
pub(crate) fn define_callee(
    ctx: &mut Context,
    module: ModuleOp,
    declarations: &Declarations,
    (name, op): (&str, Ptr<Operation>),
) -> Result<()> {
    if declarations.function(name).is_none() {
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
