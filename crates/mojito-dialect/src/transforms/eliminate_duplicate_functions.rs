//! `eliminate-duplicate-functions`, upstream's
//! `EliminateDuplicateFunctions`, over the elaborator's output.
//!
//! Each set of `kgen.func`s identical but for their names keeps its first
//! member, and every reference to the others names it instead.
//!
//! Two functions are identical when their bodies are by Pliron's
//! [`region_eq`], MLIR's `isRegionEquivalentTo`, locations included but not
//! value names, which MLIR's IR does not hold, and their ops carry the same
//! location and attributes but their symbol. A function's references to itself are spelled alike for
//! the comparison, so a recursive function matches its duplicate. Merging
//! a set rewrites its callers, which may make them match in turn, so the
//! pass repeats until no set merges.

use mojito_symbol::symbol::MODULE_INITIALIZER;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use pliron::attribute::{AttrObj, AttributeDict};
use pliron::builtin::attributes::GivenNamesAttr;
use pliron::builtin::op_interfaces::{ATTR_KEY_SYM_NAME, OneRegionInterface};
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::irbuild::cloning::IrMapping;
use pliron::irbuild::equivalence::{EqResult, IgnoreConfig, region_eq, region_hash};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;

use mojito_common::timing;

use super::symbol_uses::{ModuleSymbols, SymbolUses, replace_symbol_uses};
use crate::kgen::ops::FuncOp;
use crate::lit::structs::{StructDeclOp, export_struct};
use crate::lit::traits::export_trait;
use crate::mojito::{ATTR_KEY_MOJITO_STRUCT_DECL, ATTR_KEY_MOJITO_SYMBOL, StructDeclAttr};

/// The pass's name, upstream's.
pub const PASS_NAME: &str = "eliminate-duplicate-functions";

/// `eliminate-duplicate-functions` over a `builtin.module`.
///
/// In each set of identical `kgen.func`s, its first function something
/// pins, else its first, stands for the unpinned others, which are erased;
/// every reference [`replace_symbol_uses`] rewrites and every struct's
/// member table entry naming one of them names its survivor instead, as
/// upstream's `replaceAllSymbolUses` redirects a witness. The rest keep
/// their order.
///
/// A function is pinned when something names it other than such a
/// reference or a member table entry: it is `main`, the module
/// initializer, or exported, or a type, a compile-time value, or a
/// declaration names it ([`SymbolUses::named`]). A pinned function can
/// still absorb its duplicates.
#[derive(Debug, Default, Clone)]
pub struct EliminateDuplicateFunctionsPass {
    exports: Vec<String>,
}

impl EliminateDuplicateFunctionsPass {
    /// The pass over a module exporting `exports` beside its entry roots.
    pub fn new(exports: &[String]) -> Self {
        Self {
            exports: exports.to_vec(),
        }
    }
}

impl Pass for EliminateDuplicateFunctionsPass {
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
        let pinned = pinned(ctx, &symbols, &self.exports)?;
        let ModuleSymbols {
            mut functions,
            structs,
            ..
        } = symbols;
        for (name, func) in &functions {
            spell_self(ctx, *func, name, SELF);
        }
        let mut identities: HashMap<String, u64> = HashMap::new();
        let mut merged = 0;
        loop {
            for (name, func) in &functions {
                if !identities.contains_key(name) {
                    identities.insert(name.clone(), identity(ctx, *func));
                }
            }
            let replaced = duplicates(ctx, &functions, &pinned, &identities);
            if replaced.is_empty() {
                break;
            }
            let (erased, kept) = functions
                .into_iter()
                .partition(|(name, _)| replaced.contains_key(name));
            functions = kept;
            for (name, func) in erased {
                identities.remove(&name);
                Operation::erase(func.get_operation(), ctx);
                merged += 1;
            }
            for (_, structure) in &structs {
                redirect_members(ctx, *structure, &replaced);
            }
            for (name, func) in &functions {
                let changed = replace_symbol_uses(ctx, func.get_operation(), &mut |symbol| {
                    let survivor = replaced.get(symbol)?;
                    Some(if survivor == name { SELF } else { survivor }.to_string())
                });
                if changed {
                    identities.remove(name);
                }
            }
        }
        for (name, func) in &functions {
            spell_self(ctx, *func, SELF, name);
        }
        timing::count("duplicate_functions", merged);
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::from(merged > 0);
        Ok(result)
    }
}

/// How a function spells a reference to itself while the pass compares
/// it, as no symbol is spelled.
const SELF: &str = "";

/// The functions of `symbols` that must keep their own names: `main`, the
/// module initializer, `exports`, and each function something names other
/// than through a reference [`replace_symbol_uses`] rewrites.
fn pinned(ctx: &Context, symbols: &ModuleSymbols, exports: &[String]) -> Result<HashSet<String>> {
    let names = symbols.functions.iter().map(|(name, _)| name.as_str());
    let mut uses = SymbolUses::new(ctx, names);
    for (_, func) in &symbols.functions {
        uses.function(*func)?;
    }
    for (_, structure) in &symbols.structs {
        let declaration = export_struct(ctx, &uses.params, *structure)?;
        uses.structure(*structure, &declaration)?;
    }
    for declaration in &symbols.traits {
        let declaration = export_trait(ctx, &uses.params, *declaration)?;
        uses.trait_declaration(&declaration);
    }
    Ok(["main", MODULE_INITIALIZER]
        .into_iter()
        .chain(exports.iter().map(String::as_str))
        .chain(uses.named.iter().copied())
        .map(str::to_string)
        .collect())
}

/// Each function of `functions` a function identical to it stands for:
/// in each set of identical functions, its first pinned member, else its
/// first, stands for the unpinned others.
///
/// `identities` holds each function's [`identity`], which groups the
/// functions [`identical`] compares.
fn duplicates(
    ctx: &Context,
    functions: &[(String, FuncOp)],
    pinned: &HashSet<String>,
    identities: &HashMap<String, u64>,
) -> HashMap<String, String> {
    let ordered = functions
        .iter()
        .filter(|(name, _)| pinned.contains(name))
        .chain(functions.iter().filter(|(name, _)| !pinned.contains(name)));
    let mut survivors: HashMap<u64, Vec<(&String, FuncOp)>> = HashMap::new();
    let mut replaced = HashMap::new();
    for (name, func) in ordered {
        let group = survivors.entry(identities[name]).or_default();
        match group
            .iter()
            .find(|(_, survivor)| identical(ctx, *survivor, *func))
        {
            Some((survivor, _)) => {
                if !pinned.contains(name) {
                    replaced.insert(name.clone(), (*survivor).clone());
                }
            }
            None => group.push((name, *func)),
        }
    }
    replaced
}

/// A hash of what [`identical`] compares of `func`.
fn identity(ctx: &Context, func: FuncOp) -> u64 {
    let op = func.get_operation();
    let mut hasher = DefaultHasher::new();
    compared_attributes(&op.deref(ctx).attributes).hash(&mut hasher);
    region_hash(ctx, func.get_region(ctx), &COMPARED).hash(&mut hasher);
    hasher.finish()
}

/// Whether `left` and `right` stand for each other: their ops carry the
/// same location and attributes but their symbol, and their bodies are
/// equivalent.
fn identical(ctx: &Context, left: FuncOp, right: FuncOp) -> bool {
    let (left_op, right_op) = (left.get_operation(), right.get_operation());
    {
        let (left_op, right_op) = (left_op.deref(ctx), right_op.deref(ctx));
        if left_op.loc() != right_op.loc()
            || compared_attributes(&left_op.attributes) != compared_attributes(&right_op.attributes)
        {
            return false;
        }
    }
    let mut mapping = IrMapping::new();
    let (left, right) = (left.get_region(ctx), right.get_region(ctx));
    region_eq(ctx, &mut mapping, left, right, &COMPARED) == EqResult::Eq
}

/// What [`identical`] compares of a body: everything but its value names,
/// its locations included.
const COMPARED: IgnoreConfig = IgnoreConfig {
    ignore_loc: false,
    ignore_attr: |_, attr| attr.is::<GivenNamesAttr>(),
};

/// A function op's `attributes` but its symbol, sorted by key.
fn compared_attributes(attributes: &AttributeDict) -> Vec<(&Identifier, &AttrObj)> {
    let mut compared: Vec<_> = attributes
        .0
        .iter()
        .filter(|(key, _)| **key != ATTR_KEY_MOJITO_SYMBOL && **key != ATTR_KEY_SYM_NAME)
        .collect();
    compared.sort_by_key(|(key, _)| *key);
    compared
}

/// Rewrite each reference [`replace_symbol_uses`] reaches in `func` that
/// spells `from` to spell `to`: its own name to [`SELF`], and back.
fn spell_self(ctx: &Context, func: FuncOp, from: &str, to: &str) {
    replace_symbol_uses(ctx, func.get_operation(), &mut |symbol| {
        (symbol == from).then(|| to.to_string())
    });
}

/// Point each entry of `structure`'s member table that names a function
/// of `replaced` at the one standing for it, keeping the table sorted and
/// each entry once.
fn redirect_members(ctx: &Context, structure: StructDeclOp, replaced: &HashMap<String, String>) {
    let op = structure.get_operation();
    let mut held = op.deref_mut(ctx);
    let Some(extra) = held
        .attributes
        .get::<StructDeclAttr>(&ATTR_KEY_MOJITO_STRUCT_DECL)
    else {
        return;
    };
    if !extra
        .members
        .iter()
        .any(|entry| replaced.contains_key(&entry.symbol))
    {
        return;
    }
    let mut extra = extra.clone();
    for entry in &mut extra.members {
        if let Some(survivor) = replaced.get(&entry.symbol) {
            entry.symbol.clone_from(survivor);
        }
    }
    extra
        .members
        .sort_by(|a, b| (&a.member, &a.symbol).cmp(&(&b.member, &b.symbol)));
    extra.members.dedup();
    held.attributes
        .set(ATTR_KEY_MOJITO_STRUCT_DECL.clone(), extra);
}
