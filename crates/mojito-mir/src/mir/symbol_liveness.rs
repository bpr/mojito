//! The liveness walk of upstream's `EliminateDeadSymbols`, over a
//! program's MIR.
//!
//! It answers which functions and structs the entry roots and the exported
//! symbols reach.
//!
//! The dialects' `eliminate-dead-symbols` over `kgen.generator`s reads its
//! module as the MIR program it stands for through it.

use crate::mir::{
    LIFECYCLE_MEMBERS, MirFunction, MirFunctionDeclaration, MirProgram, MirStructDeclaration,
    SymbolTable, destroyed_structs, entry_roots, relocated_structs,
};
use mojito_symbol::symbol::{OV_SEP, split_method_symbol};
use std::collections::{HashMap, HashSet};

/// The functions and structs of `program` that its entry roots and
/// `exports` reach, calls resolving as the elaborator resolves a generic
/// body's, by overload family and by type.
///
/// A live function makes live every symbol its body or declaration names,
/// every member of its overload family, every function nested in it and
/// the one it is nested in, and the lifecycle members its drops, copies,
/// and moves run with no call naming them. A live struct makes live every
/// symbol its declaration names, and its other methods.
pub fn live_symbols(
    program: &MirProgram,
    exports: &[String],
) -> (HashSet<String>, HashSet<String>) {
    let (functions, structs) = Symbols::of(program).live(exports);
    let owned = |names: HashSet<&str>| -> HashSet<String> {
        names.into_iter().map(str::to_string).collect()
    };
    (owned(functions), owned(structs))
}

/// A program's own symbols, indexed for the liveness walk.
struct Symbols<'p> {
    program: &'p MirProgram,
    functions: HashMap<&'p str, &'p MirFunction>,
    declarations: HashMap<&'p str, &'p MirFunctionDeclaration>,
    structs: HashMap<&'p str, &'p MirStructDeclaration>,
    /// Every own function and struct name: what a use may name.
    table: SymbolTable<'p>,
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
    fn of(program: &'p MirProgram) -> Self {
        let functions: HashMap<_, _> = program
            .functions
            .iter()
            .map(|(name, function)| (name.as_str(), function))
            .collect();
        let declarations: HashMap<_, _> = program
            .declarations
            .functions
            .iter()
            .map(|declaration| (declaration.lowered_name.as_str(), declaration))
            .collect();
        let structs: HashMap<_, _> = program
            .declarations
            .structs
            .iter()
            .map(|declaration| (declaration.name.as_str(), declaration))
            .collect();
        let table = SymbolTable::new(functions.keys().chain(structs.keys()).copied());
        let mut lifecycle = HashMap::new();
        for declaration in &program.declarations.structs {
            for entry in &declaration.members {
                if let Some(member) = LIFECYCLE_MEMBERS
                    .into_iter()
                    .find(|member| *member == entry.member)
                    && let Some((&symbol, _)) = functions.get_key_value(entry.symbol.as_str())
                {
                    lifecycle.insert((declaration.name.as_str(), member), symbol);
                }
            }
        }
        let members: HashSet<&str> = lifecycle.values().copied().collect();
        let mut methods: HashMap<_, Vec<_>> = HashMap::new();
        let mut families: HashMap<_, Vec<_>> = HashMap::new();
        let mut nested: HashMap<_, Vec<_>> = HashMap::new();
        for (name, _) in &program.functions {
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
            program,
            functions,
            declarations,
            structs,
            table,
            methods,
            lifecycle,
            families,
            nested,
        }
    }

    /// The live functions and structs: the roots, the entry roots and
    /// `exports`, and everything they reach.
    fn live(mut self, exports: &[String]) -> (HashSet<&'p str>, HashSet<&'p str>) {
        let mut pending: Vec<&'p str> = entry_roots(self.program)
            .iter()
            .chain(exports)
            .filter_map(|root| self.functions.get_key_value(root.as_str()))
            .map(|(&name, _)| name)
            .collect();
        let mut live = HashSet::new();
        let mut live_structs: HashSet<&'p str> = HashSet::new();
        // Set once a live body drops, copies, or moves a value of a
        // symbolic type. A body the program imports is not walked, and may
        // do so to any value.
        let mut every_member = self.program.declarations.imported.is_some();
        while let Some(name) = pending.pop() {
            if let Some(function) = self.functions.get(name)
                && live.insert(name)
            {
                pending.extend(crate::mir::function_uses(&mut self.table, function));
                let run = self.run_members(function);
                if run.symbolic && !every_member {
                    every_member = true;
                    for &owner in &live_structs {
                        pending.extend(self.members(owner));
                    }
                }
                pending.extend(run.members);
                if let Some(declaration) = self.declarations.get(name) {
                    pending.extend(self.table.uses(*declaration));
                    // The enclosing declaration scopes a nested body's
                    // binders, which a clone of the enclosing function
                    // without its unused arguments names in its place.
                    pending.extend(declaration.enclosing.as_deref());
                }
                pending.extend(self.families.get(family(name)).into_iter().flatten());
                pending.extend(self.nested.get(name).into_iter().flatten());
            }
            if let Some(declaration) = self.structs.get(name)
                && live_structs.insert(name)
            {
                pending.extend(self.table.struct_uses(declaration));
                pending.extend(self.methods.get(name).into_iter().flatten());
                if every_member {
                    pending.extend(self.members(name));
                }
            }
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
        (live, live_structs)
    }

    /// The destructor and constructors `function`'s drops, copies, and
    /// moves run with no call naming them, as its structs' member tables
    /// name them.
    fn run_members(&self, function: &MirFunction) -> RunMembers<'p> {
        let structs = |name: &str| self.structs.get(name).copied();
        let fields = |name: &str| structs(name).map(|declaration| declaration.fields.as_slice());
        let destroyed = destroyed_structs(function, &fields);
        let relocated = relocated_structs(function, &structs);
        let mut members = Vec::new();
        for (member, structs) in [
            ("__deinit__", &destroyed.structs),
            ("__copyinit__", &relocated.copied),
            ("__moveinit__", &relocated.moved),
        ] {
            members.extend(structs.iter().filter_map(|ty| match ty.kind() {
                struct_ty if let Some((name, _)) = struct_ty.as_non_simd_struct() => {
                    self.lifecycle.get(&(name.as_str(), member)).copied()
                }
                _ => None,
            }));
        }
        RunMembers {
            members,
            symbolic: destroyed.symbolic || relocated.symbolic,
        }
    }

    /// The struct `owner`'s destructor, copy, and move constructors.
    fn members(&self, owner: &'p str) -> impl Iterator<Item = &'p str> + '_ {
        LIFECYCLE_MEMBERS
            .iter()
            .filter_map(move |&member| self.lifecycle.get(&(owner, member)).copied())
    }
}

/// The lifecycle members a body runs with no call naming them.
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
