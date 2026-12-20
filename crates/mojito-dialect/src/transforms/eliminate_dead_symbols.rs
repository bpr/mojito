//! `eliminate-dead-symbols`, upstream's `EliminateDeadSymbols`: every
//! function op and `lit.struct_decl` no live symbol names goes.
//!
//! Upstream follows the symbol uses of each live symbol from the exported
//! ones (`getUsedSymbols`). Over the elaborator's output [`SymbolUses`]
//! finds them on the `kgen.func`s, and the erase upstream's
//! `AutomaticInline` ends its walk with ([`erase_dead_functions`]) follows
//! the same uses.
//!
//! Over a module of `kgen.generator`s, before elaboration, the walk reads
//! the module as the MIR program it stands for, through the walk of
//! `mojito_mir::mir::symbol_liveness`: a generic body's calls resolve by
//! overload family and by type, so a live function keeps its family, its
//! nested bodies, and the one it is nested in, and a live struct its
//! methods.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;

use mojito_checked::declaration::StructDeclaration;
use mojito_common::timing;
use mojito_mir::mir::link::ImportedDeclarations;
use mojito_mir::mir::symbol_liveness::{Resolution, live_symbols};
use mojito_mir::mir::{MODULE_INITIALIZER, relocated_types};

use super::symbol_uses::{ModuleSymbols, SymbolUses};
use crate::export::export_program;
use crate::kgen::ops::{FuncOp, GeneratorOp, Signature};
use crate::lit::structs::{StructDeclOp, export_struct};
use crate::lit::traits::export_trait;
use crate::mojito::{ATTR_KEY_MOJITO_STRUCT_DECL, StructDeclAttr};
use crate::types::ExportContext;

/// The pass's name, upstream's.
pub const PASS_NAME: &str = "eliminate-dead-symbols";

/// `eliminate-dead-symbols` over a `builtin.module`.
///
/// It erases each function op and `lit.struct_decl` that neither `main`,
/// the module initializer, nor an exported symbol reaches, and each live
/// struct's member table entry for one of them. The rest keep their order.
///
/// Over `kgen.func`s, a live function makes live every symbol its ops, its
/// values' types, and its declaration name, and the copy constructor of
/// every struct it may copy with no call naming it, and a live struct makes
/// live every symbol its declaration names but its own members. Over
/// `kgen.generator`s, liveness is that of `symbol_liveness`'s generic walk
/// ([`Resolution::Generic`]).
#[derive(Debug, Default, Clone)]
pub struct EliminateDeadSymbolsPass {
    exports: Vec<String>,
    imported: Option<ImportedDeclarations>,
}

impl EliminateDeadSymbolsPass {
    /// The pass over a module exporting `exports` beside its entry roots.
    pub fn new(exports: &[String]) -> Self {
        Self {
            exports: exports.to_vec(),
            imported: None,
        }
    }

    /// The pass over a module of `kgen.generator`s exporting `exports`, the
    /// package it links declared by `imported`. A program importing bodies
    /// the walk cannot see keeps every live struct's lifecycle members.
    pub fn linking(exports: &[String], imported: ImportedDeclarations) -> Self {
        Self {
            exports: exports.to_vec(),
            imported: Some(imported),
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
        if has_generators(ctx, module) {
            let erased =
                eliminate_dead_generators(ctx, module, &self.exports, self.imported.as_ref())?;
            let mut result = PassResult::default();
            result.ir_changed = IRStatus::from(erased);
            return Ok(result);
        }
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

/// Erase each `kgen.func` of `module` that upstream's `AutomaticInline`
/// erases once its walk ends (`isFunctionDead`), and each struct's member
/// table entry for one of them; returns how many it erased.
///
/// A function is dead when it is not `main`, the module initializer, or
/// one of `exports`, a `kgen.call` named it when the walk began
/// (`called`), nothing but a `kgen.call` names it
/// (`collectNonCallReferencedSymbols`), and no call reaches it from a
/// function that stays: every call of it was inlined (`isAllInlined`), or
/// only dead functions keep one. A value copied with no call naming its
/// constructor names that constructor, as for [`EliminateDeadSymbolsPass`],
/// whose later run over the same module erases each function erased here.
pub fn erase_dead_functions<S: BuildHasher>(
    ctx: &mut Context,
    module: ModuleOp,
    called: &HashSet<String, S>,
    exports: &[String],
) -> Result<usize> {
    let symbols = ModuleSymbols::of(ctx, module)?;
    let dead = Walk::new(ctx, &symbols).dead_after_inlining(&symbols, called, exports)?;
    for (_, structure) in &symbols.structs {
        drop_members(ctx, *structure, &dead);
    }
    let erased: Vec<Ptr<Operation>> = symbols
        .functions
        .iter()
        .filter(|(name, _)| dead.contains(name.as_str()))
        .map(|(_, func)| func.get_operation())
        .collect();
    timing::count("dead_inlined_functions", erased.len() as u64);
    let count = erased.len();
    for op in erased {
        Operation::erase(op, ctx);
    }
    Ok(count)
}

/// Whether `module` holds a `kgen.generator`: it is the program before
/// elaboration.
fn has_generators(ctx: &Context, module: ModuleOp) -> bool {
    module
        .get_body(ctx, 0)
        .deref(ctx)
        .iter(ctx)
        .any(|op| Operation::is_op::<GeneratorOp>(op, ctx))
}

/// Erase each function op and struct of the module of generators `module`
/// that `symbol_liveness`'s generic walk finds dead, and each live struct's
/// member table entry for a dead function; returns whether it erased one.
fn eliminate_dead_generators(
    ctx: &mut Context,
    module: ModuleOp,
    exports: &[String],
    imported: Option<&ImportedDeclarations>,
) -> Result<bool> {
    let program = export_program(ctx, &ExportContext::default(), module, &|_| {
        imported.cloned()
    })?;
    let (live, live_structs) = live_symbols(&program, exports, Resolution::Generic);
    let dead: HashSet<&str> = program
        .functions
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| !live.contains(*name))
        .collect();
    let mut erased = Vec::new();
    let mut functions = 0;
    let ops: Vec<Ptr<Operation>> = module.get_body(ctx, 0).deref(ctx).iter(ctx).collect();
    for op in ops {
        if Operation::is_op::<GeneratorOp>(op, ctx) || Operation::is_op::<FuncOp>(op, ctx) {
            if dead.contains(Signature::of(ctx, op)?.symbol.as_str()) {
                erased.push(op);
                functions += 1;
            }
        } else if let Some(structure) = Operation::get_op::<StructDeclOp>(op, ctx) {
            let Some(name) = structure.symbol(ctx) else {
                return input_err!(
                    structure.loc(ctx),
                    "a `lit.struct_decl` carries its MIR symbol"
                );
            };
            if live_structs.contains(&name) {
                drop_members(ctx, structure, &dead);
            } else {
                erased.push(op);
            }
        }
    }
    timing::count("dead_functions", functions);
    timing::count("dead_structs", erased.len() as u64 - functions);
    let changed = !erased.is_empty();
    for op in erased {
        Operation::erase(op, ctx);
    }
    Ok(changed)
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
            pending.append(&mut self.uses.referenced);
            pending.append(&mut self.uses.named);
            pending.extend(self.uses.calls.drain(..).map(|(callee, _)| callee));
        }
        Ok(live)
    }

    /// The functions [`erase_dead_functions`] erases, each of which a call
    /// of `called` named when the walk began.
    fn dead_after_inlining<S: BuildHasher>(
        mut self,
        symbols: &'s ModuleSymbols,
        called: &HashSet<String, S>,
        exports: &[String],
    ) -> Result<HashSet<&'s str>> {
        let mut callees: HashMap<&'s str, Vec<&'s str>> = HashMap::new();
        for (name, func) in &symbols.functions {
            self.uses.function(*func)?;
            self.name_copy_constructors();
            let calls = self.uses.calls.drain(..).map(|(callee, _)| callee);
            callees.insert(name.as_str(), calls.collect());
        }
        for (name, _) in &symbols.structs {
            let declaration =
                self.structs[name.as_str()].declaration(self.ctx, &self.uses.params)?;
            self.uses.structure(declaration);
        }
        for declaration in &symbols.traits {
            let declaration = export_trait(self.ctx, &self.uses.params, *declaration)?;
            self.uses.trait_declaration(&declaration);
        }
        let named: HashSet<&str> = self
            .uses
            .referenced
            .drain(..)
            .chain(self.uses.named.drain(..))
            .collect();
        let rooted: HashSet<&str> = ["main", MODULE_INITIALIZER]
            .into_iter()
            .chain(exports.iter().map(String::as_str))
            .collect();
        let candidates: HashSet<&'s str> = callees
            .keys()
            .copied()
            .filter(|name| {
                called.contains(*name) && !rooted.contains(name) && !named.contains(name)
            })
            .collect();
        let mut pending: Vec<&'s str> = callees
            .keys()
            .copied()
            .filter(|name| !candidates.contains(name))
            .collect();
        let mut reached = HashSet::new();
        while let Some(name) = pending.pop() {
            pending.extend(
                callees[name]
                    .iter()
                    .copied()
                    .filter(|callee| candidates.contains(callee) && reached.insert(*callee)),
            );
        }
        Ok(candidates.difference(&reached).copied().collect())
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
