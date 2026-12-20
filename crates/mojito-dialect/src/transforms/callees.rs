//! The functions a module's calls may name, each with its declaration, and
//! the call graph a pre-elaboration pass walks over them.
//!
//! A callee resolves as MLIR's `SymbolTable` resolves one for the pass
//! asking ([`Callees`]); the graph is [`ProgramGraph`].

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{Analysis, AnalysisManager};
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_mir::mir::call_graph::{BottomUp, bottom_up, followed_callees};
use mojito_mir::mir::{MirDeclarations, MirFunctionDeclaration, MirProgram};

use crate::export::{export_function_declaration, export_program};
use crate::kgen::decl::import_declaration;
use crate::kgen::ops::{ExternGeneratorOp, FuncOp, GeneratorOp, Signature};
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
    pub declaration: MirFunctionDeclaration,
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
/// them, MIR's `CallGraphWalk` over the program's own bodies.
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
    pub declarations: MirDeclarations,
}

impl ProgramGraph {
    /// The graph of `module` for the pass `pass`, following each function
    /// `follows` accepts, read by `read` when given, and by the module's
    /// own declarations otherwise.
    ///
    /// # Errors
    ///
    /// A body or declaration that does not export, and a function the
    /// program exports that no op of the module defines.
    pub fn build(
        ctx: &Context,
        (module, pass): (ModuleOp, &str),
        params: &ExportContext,
        read: Option<MirDeclarations>,
        follows: impl Fn(&MirFunctionDeclaration, &MirDeclarations) -> bool,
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
    declarations: &MirDeclarations,
    symbol: &str,
) -> Result<Option<TypeHandle>> {
    declarations
        .function(symbol)
        .map(|declaration| {
            import_declaration(ctx, declaration).map(|(signature, _)| signature.func_type_generator)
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
