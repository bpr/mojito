//! The functions a module's calls may name, each with its declaration, and
//! the call graph a pre-elaboration pass walks over them.
//!
//! A callee resolves as MLIR's `SymbolTable` resolves one for the pass
//! asking ([`Callees`]); the graph is [`ProgramGraph`]. A callee the module
//! does not define is read across the package seam ([`PackageSeam`]) as
//! its own finish staged it, imported into the module when a pass first
//! reaches it, as upstream materializes a package's generator on its first
//! use.

use mojito_symbol::symbol::removed_argument_generator;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use pliron::builtin::op_interfaces::{SingleBlockRegionInterface, SymbolOpInterface};
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::identifier::{Identifier, Legaliser};
use pliron::input_err;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::{Op, op_cast};
use pliron::operation::Operation;
use pliron::pass::{Analysis, AnalysisManager};
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_ast::ast::ArgConvention;
use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::Declarations;
use mojito_ir::MirWitness;
use mojito_ir::call_bindings::passes_receiver;
use mojito_ir::call_order::{BottomUp, bottom_up};
use mojito_ir::inline_cost::FreshSplice;
use mojito_mir::mir::call_graph::followed_callees;
use mojito_mir::mir::text::package::PackageBodies;
use mojito_mir::mir::{MirFunction, MirProgram};
use mojito_types::param_expr::ParamId;

use crate::export::{export_function_declaration, export_program};
use crate::fold::FoldAdaptor;
use crate::import::import_package_callee;
use crate::kgen::call::{CallOp, CallOpInterface, CallParamOp, RaiseEdgeInterface};
use crate::kgen::decl::import_declaration;
use crate::kgen::ops::{ExternGeneratorOp, FuncOp, GeneratorOp, Signature};
use crate::lit::traits::requirement_declaration;
use crate::location::Locate;
use crate::mojito::call::{CallMethodOp, OptionalConvention};
use crate::mojito::memory::passes_address_at;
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
    /// a function op already answers it: a package callee a pass imported
    /// into the module ([`PackageCallees::body`]).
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
    /// The module as MIR's program, its bodies exported.
    pub program: MirProgram,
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
    /// The graph of `module` for the pass `pass`, following each function
    /// `follows` accepts, read by `read` when given, and by the module's
    /// own declarations otherwise, beside the package it links as the
    /// context has loaded it ([`linked_package`](crate::kgen::module::linked_package)).
    ///
    /// # Errors
    ///
    /// A body or declaration that does not export, and a function the
    /// program exports that no op of the module defines.
    pub fn build(
        ctx: &Context,
        (module, pass): (ModuleOp, &str),
        params: &ExportContext,
        read: Option<Declarations>,
        follows: impl Fn(&FunctionDeclaration, &Declarations) -> bool,
    ) -> Result<Self> {
        let imported = read
            .as_ref()
            .and_then(|declarations| declarations.imported.clone());
        let program = export_program(ctx, params, module, &|_| imported.clone())?;
        let ops: HashMap<String, Ptr<Operation>> = function_ops(ctx, module)?.into_iter().collect();
        let mut functions = Vec::with_capacity(program.functions.len());
        for (name, _) in &program.functions {
            let Some(&op) = ops.get(name) else {
                return input_err!(
                    module.loc(ctx),
                    "`{pass}` finds no function op for `{name}`"
                );
            };
            functions.push((name.clone(), op));
        }
        let rows: HashMap<String, usize> = functions
            .iter()
            .enumerate()
            .map(|(row, (name, _))| (name.clone(), row))
            .collect();
        let declarations = read.unwrap_or_else(|| program.declarations.clone());
        let followed: HashSet<usize> = declarations
            .functions
            .iter()
            .filter(|declaration| follows(declaration, &declarations))
            .filter_map(|declaration| rows.get(&declaration.lowered_name).copied())
            .collect();
        let edges: Vec<Vec<usize>> = program
            .functions
            .iter()
            .map(|(name, function)| {
                followed_callees(name, function, &declarations, |callee| {
                    rows.get(callee).is_some_and(|row| followed.contains(row))
                })
                .iter()
                .map(|callee| rows[callee])
                .collect()
            })
            .collect();
        let walk = bottom_up(&edges, &followed);
        Ok(Self {
            program,
            functions,
            rows,
            followed,
            walk,
            declarations,
        })
    }
}

/// The package seam a pre-elaboration call-graph pass reads a callee the
/// module does not define across: the package's bodies, each staged by its
/// own finish.
#[derive(Clone, Copy)]
pub struct PackageSeam<'a> {
    pub bodies: &'a PackageBodies,
    /// Whose bodies the module holds: a program's, or the one package body
    /// a finish runs the pipeline over.
    pub caller: SeamCaller,
    /// The running pass's `PIPELINE` index, whose own run over a package
    /// callee left the body read (`PackageBodies::staged`).
    pub stage: usize,
    /// The callees of a package body's drop-elaborated body, read after
    /// `lower-lit`, a package cycle walk follows: those some pipeline
    /// call-graph pass follows (`package_successors`), which keys the package's cycle memo alike
    /// whoever asks.
    pub successors: &'a dyn Fn(&str, &MirFunction, &Declarations) -> Vec<String>,
    /// Where a package body's sites are placed, as the package's
    /// `kgen.source_loc` ops report them wherever they are imported.
    pub locate: Locate<'a>,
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

/// A package callee imported into a module ([`import_package_callee`]).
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
        }
    }

    /// The index of the package callee `name`'s import, which the module does
    /// not define, when the pass reads its body at the program seam: one this
    /// thread is not finishing, the package holds, the pass follows, and its
    /// cycle rule admits, its body as its own run of the pass at the running
    /// pass's index left it, lowered. It is imported at `module`'s end the
    /// first time it is asked for.
    ///
    /// # Errors
    ///
    /// A staged body that does not import.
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
        let read = match self.staged(declarations, name) {
            Some(staged) => {
                let callee = import_package_callee(
                    ctx,
                    module,
                    declarations,
                    (name, staged),
                    seam_locate(self.seam),
                )?;
                self.imported.push(callee);
                Some(self.imported.len() - 1)
            }
            None => None,
        };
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
    pub(crate) fn bodies(&self) -> Option<&'a PackageBodies> {
        self.seam.map(|seam| seam.bodies)
    }

    /// The removed arguments and parameters of the package callee `name`,
    /// which the module does not define, as its own run of the pass at the
    /// running pass's index left them, when the pass reads it
    /// ([`Self::body`]'s rule).
    pub(crate) fn staged_removals(
        &self,
        declarations: &Declarations,
        name: &str,
    ) -> Option<(Vec<u32>, Vec<ParamId>)> {
        let seam = self.readable(declarations, name)?;
        seam.bodies
            .staged_removals(name, seam.stage)
            .map(|(args, params)| (args.to_vec(), params.to_vec()))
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
    /// `None` for one of `caller`'s own clone family, one this thread is
    /// finishing, one the package does not hold, one the pass does not
    /// follow, and one on a cycle through another body.
    pub(crate) fn clone_removals(
        &self,
        declarations: &Declarations,
        caller: &str,
        name: &str,
    ) -> Option<Vec<u32>> {
        let seam = self.seam?;
        let package = seam.bodies;
        if removed_argument_generator(name) == removed_argument_generator(caller)
            || package.finishing_body(name)
            || !package.contains(name)
            || !declarations
                .function(name)
                .is_some_and(|declaration| (self.follows)(declaration, declarations))
            || package.on_cycle_through_another(name, seam.successors)
        {
            return None;
        }
        package
            .staged_removals(name, seam.stage)
            .map(|(args, _)| args.to_vec())
            .filter(|args| !args.is_empty())
    }

    /// Erase every package callee the run imported.
    pub(crate) fn erase(self, ctx: &mut Context) {
        for callee in self.imported {
            Operation::erase(callee.op, ctx);
        }
    }

    /// The body of the package callee `name` the pass reads, as
    /// `PackageBodies::staged` holds it, lowered.
    fn staged(&self, declarations: &Declarations, name: &str) -> Option<&'a MirFunction> {
        let seam = self.readable(declarations, name)?;
        seam.bodies
            .staged(name, seam.stage)
            .filter(|staged| staged.is_lowered())
    }

    /// The seam, when the pass reads the package callee `name`: one this
    /// thread is not finishing, the package holds, the pass follows, and
    /// its cycle rule admits.
    fn readable(&self, declarations: &Declarations, name: &str) -> Option<PackageSeam<'a>> {
        let seam = self.seam?;
        let package = seam.bodies;
        let follows = |callee: &str| {
            declarations
                .function(callee)
                .is_some_and(|declaration| (self.follows)(declaration, declarations))
        };
        if package.finishing_body(name) || !package.contains(name) || !follows(name) {
            return None;
        }
        let refused = match self.cycles {
            PackageCycles::Reached => {
                package.reaches_cycle(name, self.pass, seam.successors, &follows)
            }
            PackageCycles::Refused => package.on_cycle(name, seam.successors),
        };
        (!refused).then_some(seam)
    }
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
fn function_ops(ctx: &Context, module: ModuleOp) -> Result<Vec<(String, Ptr<Operation>)>> {
    let mut ops = Vec::new();
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        if Operation::is_op::<GeneratorOp>(op, ctx) || Operation::is_op::<FuncOp>(op, ctx) {
            ops.push((Signature::of(ctx, op)?.symbol, op));
        }
    }
    Ok(ops)
}

/// Where `seam` places a package body's sites; nowhere without one.
fn seam_locate(seam: Option<PackageSeam<'_>>) -> Locate<'_> {
    seam.map_or(&unplaced, |seam| seam.locate)
}

/// No site is placed.
const fn unplaced(_: &mojito_common::token::SourceSpan) -> Option<mojito_ir::SourcePoint> {
    None
}
