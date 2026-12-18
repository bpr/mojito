//! The functions a module's calls may name, each with its declaration, as
//! MLIR's `SymbolTable` resolves a callee for the pass asking.

use std::cell::OnceCell;
use std::collections::HashMap;

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::linked_list::ContainsLinkedList;
use pliron::operation::Operation;
use pliron::pass::{Analysis, AnalysisManager};
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_mir::mir::MirFunctionDeclaration;

use crate::export::export_function_declaration;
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
