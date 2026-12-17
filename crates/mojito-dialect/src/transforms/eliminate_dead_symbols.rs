//! `eliminate-dead-symbols`, upstream's `EliminateDeadSymbols`, over the
//! elaborator's output: every `kgen.func` and `lit.struct_decl` no live
//! symbol names goes.
//!
//! Upstream follows the symbol uses of each live symbol from the exported
//! ones (`getUsedSymbols`), which [`SymbolUses`] finds.
//!
//! Only the run after elaboration is here.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;

use mojito_checked::declaration::StructDeclaration;
use mojito_common::timing;
use mojito_mir::mir::{MODULE_INITIALIZER, relocated_types};

use super::symbol_uses::{ModuleSymbols, SymbolUses};
use crate::kgen::ops::FuncOp;
use crate::lit::structs::{StructDeclOp, export_struct};
use crate::mojito::{ATTR_KEY_MOJITO_STRUCT_DECL, StructDeclAttr};
use crate::types::ExportContext;

/// The pass's name, upstream's.
pub const PASS_NAME: &str = "eliminate-dead-symbols";

/// `eliminate-dead-symbols` over a `builtin.module`.
///
/// It erases each `kgen.func` and `lit.struct_decl` that neither `main`,
/// the module initializer, nor an exported symbol reaches, and each live
/// struct's member table entry for one of them. The rest keep their order.
///
/// A live function makes live every symbol its ops, its values' types, and
/// its declaration name, and the copy constructor of every struct it may
/// copy with no call naming it. A live struct makes live every symbol its
/// declaration names but its own members.
#[derive(Debug, Default, Clone)]
pub struct EliminateDeadSymbolsPass {
    exports: Vec<String>,
}

impl EliminateDeadSymbolsPass {
    /// The pass over a module exporting `exports` beside its entry roots.
    pub fn new(exports: &[String]) -> Self {
        Self {
            exports: exports.to_vec(),
        }
    }
}

impl Pass for EliminateDeadSymbolsPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a `builtin.module`"
            );
        };
        let symbols = ModuleSymbols::of(ctx, module)?;
        let live = Walk::new(ctx, &symbols).live(&self.exports)?;
        let is_live = |name: &str| live.contains(name);
        let dead: HashSet<&str> = symbols
            .functions
            .iter()
            .map(|(name, _)| name.as_str())
            .filter(|name| !is_live(name))
            .collect();
        let mut erased: Vec<Ptr<Operation>> = symbols
            .functions
            .iter()
            .filter(|(name, _)| !is_live(name))
            .map(|(_, func)| func.get_operation())
            .collect();
        timing::count("dead_functions", erased.len() as u64);
        for (name, structure) in &symbols.structs {
            if is_live(name) {
                drop_members(ctx, *structure, &dead);
            } else {
                erased.push(structure.get_operation());
            }
        }
        timing::count("dead_structs", (erased.len() - dead.len()) as u64);
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::from(!erased.is_empty());
        for op in erased {
            Operation::erase(op, ctx);
        }
        Ok(result)
    }
}

/// The liveness walk over a module's symbols.
struct Walk<'s, 'c> {
    ctx: &'c Context,
    functions: HashMap<&'s str, FuncOp>,
    structs: HashMap<&'s str, DeclaredStruct>,
    uses: SymbolUses<'s, 'c>,
}

impl<'s, 'c> Walk<'s, 'c> {
    fn new(ctx: &'c Context, symbols: &'s ModuleSymbols) -> Self {
        let functions: HashMap<_, _> = symbols
            .functions
            .iter()
            .map(|(name, func)| (name.as_str(), *func))
            .collect();
        let structs: HashMap<_, _> = symbols
            .structs
            .iter()
            .map(|(name, op)| {
                let structure = DeclaredStruct {
                    op: *op,
                    declaration: OnceCell::new(),
                };
                (name.as_str(), structure)
            })
            .collect();
        let uses = SymbolUses::new(ctx, functions.keys().chain(structs.keys()).copied());
        Self {
            ctx,
            functions,
            structs,
            uses,
        }
    }

    /// The live functions and structs: the entry roots, `exports`, and
    /// everything they reach.
    fn live(mut self, exports: &[String]) -> Result<HashSet<&'s str>> {
        let mut pending: Vec<&'s str> = ["main", MODULE_INITIALIZER]
            .into_iter()
            .chain(exports.iter().map(String::as_str))
            .filter_map(|root| self.functions.get_key_value(root))
            .map(|(&name, _)| name)
            .collect();
        let mut live = HashSet::new();
        while let Some(name) = pending.pop() {
            if !live.insert(name) {
                continue;
            }
            if let Some(&func) = self.functions.get(name) {
                self.uses.function(func)?;
                self.name_copy_constructors();
            }
            if let Some(structure) = self.structs.get(name) {
                let declaration = structure.declaration(self.ctx, &self.uses.params)?;
                self.uses.structure(declaration);
            }
            pending.append(&mut self.uses.named);
            pending.extend(self.uses.calls.drain(..).map(|(callee, _)| callee));
        }
        Ok(live)
    }

    /// Name the copy constructor of every struct the values read since the
    /// last call copy with no call naming it.
    fn name_copy_constructors(&mut self) {
        let copied = std::mem::take(&mut self.uses.copied);
        if copied.is_empty() {
            return;
        }
        // A copied value's type names its struct, which is live by it, so
        // an export that fails here is reported where that struct is
        // walked.
        let (ctx, params, structs) = (self.ctx, &self.uses.params, &self.structs);
        let declaration = |name: &str| structs.get(name)?.declaration(ctx, params).ok();
        let (reached, _) = relocated_types(copied, "__copyinit__", &declaration);
        let constructors: Vec<_> = reached
            .iter()
            .filter_map(|ty| ty.kind().as_non_simd_struct())
            .filter_map(|(name, _)| declaration(name.as_str())?.member("__copyinit__"))
            .filter_map(|constructor| self.uses.lookup(constructor))
            .collect();
        self.uses.named.extend(constructors);
    }
}

/// A struct's op, and the MIR declaration it stands for once the walk
/// reads it.
struct DeclaredStruct {
    op: StructDeclOp,
    declaration: OnceCell<StructDeclaration>,
}

impl DeclaredStruct {
    fn declaration(&self, ctx: &Context, params: &ExportContext) -> Result<&StructDeclaration> {
        if let Some(declaration) = self.declaration.get() {
            return Ok(declaration);
        }
        let declaration = export_struct(ctx, params, self.op)?;
        Ok(self.declaration.get_or_init(|| declaration))
    }
}

/// Drop from the member table of `structure` each entry naming a function
/// of `dead`.
fn drop_members(ctx: &Context, structure: StructDeclOp, dead: &HashSet<&str>) {
    let op = structure.get_operation();
    let mut held = op.deref_mut(ctx);
    let Some(extra) = held
        .attributes
        .get::<StructDeclAttr>(&ATTR_KEY_MOJITO_STRUCT_DECL)
    else {
        return;
    };
    let is_dead = |symbol: &str| dead.contains(symbol);
    if !extra.members.iter().any(|entry| is_dead(&entry.symbol)) {
        return;
    }
    let mut extra = extra.clone();
    extra.members.retain(|entry| !is_dead(&entry.symbol));
    held.attributes
        .set(ATTR_KEY_MOJITO_STRUCT_DECL.clone(), extra);
}
