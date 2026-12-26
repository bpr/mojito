//! The liveness walk of `eliminate-dead-symbols` over a module of
//! `kgen.generator`s, before elaboration.
//!
//! It answers which functions and structs the entry roots and the exported
//! symbols reach, a generic body's calls resolving as the elaborator
//! resolves them, by overload family and by type.

use std::collections::{HashMap, HashSet};

use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::operation::Operation;
use pliron::result::Result;

use mojito_checked::declaration::{FunctionDeclaration, TraitDeclaration};
use mojito_checked::declarations::{Declarations, ImportedDeclarations};
use mojito_symbol::symbol::{MODULE_INITIALIZER, OV_SEP, split_method_symbol};
use mojito_types::types::Ty;

use super::callee_reads::LifecycleRuns;
use super::callees::function_ops;
use super::symbol_uses::SymbolUses;
use crate::export::export_declarations;
use crate::kgen::module::struct_decls;
use crate::lifecycle_rules::{close_over_fields, relocated_types};
use crate::lit::structs::DeclaredStruct;
use crate::rewriter::nested_ops;
use crate::struct_reads::LIFECYCLE_MEMBERS;
use crate::types::ExportContext;

/// The functions and structs of `module` that its entry roots and
/// `exports` reach, the package it links declared by `imported`.
///
/// A live function makes live every symbol its ops or declaration name,
/// every member of its overload family, every function nested in it and
/// the one it is nested in, and the lifecycle members its drops, copies,
/// and moves run with no op naming them. A live struct makes live every
/// symbol its declaration names, and its other methods. A trait, which the
/// pass keeps, makes live every symbol its declaration names.
///
/// # Errors
///
/// A declaration, type, or attribute that does not export.
pub fn live_symbols(
    ctx: &Context,
    module: ModuleOp,
    exports: &[String],
    imported: Option<&ImportedDeclarations>,
) -> Result<LiveSymbols> {
    let params = ExportContext::default();
    let functions = function_ops(ctx, module)?;
    let declarations = export_declarations(ctx, &params, module, &|_| imported.cloned())?;
    let owned = |names: HashSet<&str>| names.into_iter().map(str::to_string).collect();
    let structs: Vec<(String, DeclaredStruct)> = struct_decls(ctx, module)?
        .into_iter()
        .map(|(name, structure)| (name, DeclaredStruct::new(structure)))
        .collect();
    let symbols = Symbols::of(ctx, &functions, &structs, &declarations);
    let (functions, structs) = symbols.live(ctx, exports)?;
    Ok(LiveSymbols {
        functions: owned(functions),
        structs: owned(structs),
    })
}

/// The symbols [`live_symbols`] finds live.
pub struct LiveSymbols {
    pub functions: HashSet<String>,
    pub structs: HashSet<String>,
}

/// A module's own symbols, indexed for the liveness walk.
struct Symbols<'p> {
    functions: HashMap<&'p str, Ptr<Operation>>,
    declarations: HashMap<&'p str, &'p FunctionDeclaration>,
    structs: HashMap<&'p str, &'p DeclaredStruct>,
    traits: &'p [TraitDeclaration],
    /// Whether the module links a package, whose bodies the walk does not
    /// see.
    linked: bool,
    /// Each own struct's methods but its lifecycle members, which a live
    /// struct reaches before elaboration.
    methods: HashMap<&'p str, Vec<&'p str>>,
    /// Each own struct's destructor, copy, and move constructors, by the
    /// struct and the member's name, as its member table names them.
    lifecycle: HashMap<(&'p str, &'p str), &'p str>,
    /// Each overload family's members, by the family's base name.
    families: HashMap<&'p str, Vec<&'p str>>,
    /// The functions nested in each function.
    nested: HashMap<&'p str, Vec<&'p str>>,
}

impl<'p> Symbols<'p> {
    fn of(
        ctx: &Context,
        ops: &'p [(String, Ptr<Operation>)],
        structs: &'p [(String, DeclaredStruct)],
        declared: &'p Declarations,
    ) -> Self {
        let functions: HashMap<_, _> = ops.iter().map(|(name, op)| (name.as_str(), *op)).collect();
        let declarations: HashMap<_, _> = declared
            .functions
            .iter()
            .map(|declaration| (declaration.lowered_name.as_str(), declaration))
            .collect();
        let structs: HashMap<_, _> = structs
            .iter()
            .map(|(name, structure)| (name.as_str(), structure))
            .collect();
        let mut lifecycle = HashMap::new();
        for (&name, structure) in &structs {
            for member in LIFECYCLE_MEMBERS {
                if let Some(symbol) = structure.op().member(ctx, member)
                    && let Some((&symbol, _)) = functions.get_key_value(symbol.as_str())
                {
                    lifecycle.insert((name, member), symbol);
                }
            }
        }
        let members: HashSet<&str> = lifecycle.values().copied().collect();
        let mut methods: HashMap<_, Vec<_>> = HashMap::new();
        let mut families: HashMap<_, Vec<_>> = HashMap::new();
        let mut nested: HashMap<_, Vec<_>> = HashMap::new();
        for (name, _) in ops {
            let name = name.as_str();
            if let Some((owner, _)) = split_method_symbol(name)
                && structs.contains_key(owner)
                && !members.contains(name)
            {
                methods.entry(owner).or_default().push(name);
            }
            families.entry(family(name)).or_default().push(name);
            if let Some(enclosing) = declarations
                .get(name)
                .and_then(|declaration| declaration.enclosing.as_deref())
            {
                nested.entry(enclosing).or_default().push(name);
            }
        }
        Self {
            functions,
            declarations,
            structs,
            traits: &declared.traits,
            linked: declared.imported.is_some(),
            methods,
            lifecycle,
            families,
            nested,
        }
    }

    /// The live functions and structs: `main`, the module initializer,
    /// `exports`, what the traits name, and everything they reach.
    fn live(
        &self,
        ctx: &Context,
        exports: &[String],
    ) -> Result<(HashSet<&'p str>, HashSet<&'p str>)> {
        let mut uses = SymbolUses::new(
            ctx,
            self.functions.keys().chain(self.structs.keys()).copied(),
        );
        let mut pending: Vec<&'p str> = ["main", MODULE_INITIALIZER]
            .into_iter()
            .chain(exports.iter().map(String::as_str))
            .filter_map(|root| self.functions.get_key_value(root))
            .map(|(&name, _)| name)
            .collect();
        for declaration in self.traits {
            uses.trait_declaration(declaration);
        }
        pending.append(&mut uses.named);
        let mut live = HashSet::new();
        let mut live_structs: HashSet<&'p str> = HashSet::new();
        // Set once a live body drops, copies, or moves a value of a
        // symbolic type. A body of a linked package is not walked, and may
        // do so to any value.
        let mut every_member = self.linked;
        while let Some(name) = pending.pop() {
            if let Some(&op) = self.functions.get(name)
                && live.insert(name)
            {
                let declaration = self.declarations.get(name).copied();
                uses.generator(op, declaration)?;
                let runs = LifecycleRuns::of(ctx, &uses.params, nested_ops(ctx, op))?;
                let run = self.run_members(ctx, &uses.params, runs);
                if run.symbolic && !every_member {
                    every_member = true;
                    for &owner in &live_structs {
                        pending.extend(self.members(owner));
                    }
                }
                pending.extend(run.members);
                // The enclosing declaration scopes a nested body's
                // binders, which a clone of the enclosing function
                // without its unused arguments names in its place.
                pending
                    .extend(declaration.and_then(|declaration| declaration.enclosing.as_deref()));
                pending.extend(self.families.get(family(name)).into_iter().flatten());
                pending.extend(self.nested.get(name).into_iter().flatten());
            }
            if let Some(structure) = self.structs.get(name)
                && live_structs.insert(name)
            {
                let declaration = structure.declaration(ctx, &uses.params)?;
                uses.structure(declaration);
                pending.extend(self.methods.get(name).into_iter().flatten());
                if every_member {
                    pending.extend(self.members(name));
                }
            }
            pending.append(&mut uses.named);
        }
        // A live method's template struct declares the binders its body is
        // scoped by, though no type the program spells may name it: a `SIMD`
        // value is the compiler's vector type.
        let owners: Vec<&'p str> = live
            .iter()
            .filter_map(|name| split_method_symbol(name))
            .filter_map(|(owner, _)| self.structs.get_key_value(owner).map(|(&owner, _)| owner))
            .collect();
        live_structs.extend(owners);
        Ok((live, live_structs))
    }

    /// The destructor and constructors a body's `runs` reach with no op
    /// naming them, as its structs' member tables name them.
    fn run_members(
        &self,
        ctx: &Context,
        params: &ExportContext,
        runs: LifecycleRuns,
    ) -> RunMembers<'p> {
        // The type of a value a live body holds names its struct, which is
        // live by it, so an export that fails here is reported where that
        // struct is walked.
        let structs = |name: &str| self.structs.get(name)?.declaration(ctx, params).ok();
        let destroyed = close_over_fields(
            runs.destroyed.into_iter().map(|ty| (ty, true)).collect(),
            &|name| structs(name).map(|declaration| declaration.fields.as_slice()),
        );
        let mut copies = runs.copied;
        copies.extend(runs.adapted);
        let (copied, copied_symbolic) = relocated_types(copies, "__copyinit__", &structs);
        let (moved, moved_symbolic) = relocated_types(runs.moved, "__moveinit__", &structs);
        let named = |member: &'static str, types: &[Ty]| -> Vec<&'p str> {
            types
                .iter()
                .filter_map(|ty| ty.kind().as_non_simd_struct())
                .filter_map(|(name, _)| self.lifecycle.get(&(name.as_str(), member)).copied())
                .collect()
        };
        let mut members = named("__deinit__", &destroyed.structs);
        members.extend(named("__copyinit__", &copied));
        members.extend(named("__moveinit__", &moved));
        RunMembers {
            members,
            symbolic: destroyed.symbolic || copied_symbolic || moved_symbolic,
        }
    }

    /// The struct `owner`'s destructor, copy, and move constructors.
    fn members(&self, owner: &'p str) -> impl Iterator<Item = &'p str> + '_ {
        LIFECYCLE_MEMBERS
            .iter()
            .filter_map(move |&member| self.lifecycle.get(&(owner, member)).copied())
    }
}

/// The lifecycle members a body runs with no op naming them.
struct RunMembers<'p> {
    members: Vec<&'p str>,
    /// Whether it drops, copies, or moves a value of a type only an
    /// instantiation resolves, whose members no walk can name.
    symbolic: bool,
}

/// The overload family `name` belongs to: its spelling before the overload
/// qualifier.
fn family(name: &str) -> &str {
    name.split_once(OV_SEP).map_or(name, |(base, _)| base)
}
