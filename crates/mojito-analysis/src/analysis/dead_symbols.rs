//! `eliminate-dead-symbols`: upstream's `EliminateDeadSymbols`, the
//! symbol DCE its pre-elaboration pipeline runs after destructor insertion,
//! over a program's own MIR, and again over the elaborator's concrete
//! output.
//!
//! Upstream roots the walk at the `export` symbols and removes every other
//! symbol no live symbol refers to. Here the roots are the program's entry
//! roots and the symbols its compilation exports by name (a native entry
//! a caller compiles, such as a scalar `compute`): every function and
//! struct nothing reachable from them names goes, its declaration with it.
//!
//! The same uses decide which functions upstream's `AutomaticInline`
//! erases once its walk ends ([`erase_dead_functions`]).

use super::pre_elaboration::ProgramPass;
use mojito_common::timing;
use mojito_mir::mir::{
    LIFECYCLE_MEMBERS, MirBlock, MirFunction, MirFunctionDeclaration, MirInstr, MirProgram,
    MirStructDeclaration, SymbolTable, destroyed_structs, entry_roots, instruction_regions,
    relocated_structs,
};
use mojito_symbol::symbol::{OV_SEP, split_method_symbol};
use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;

/// The pass, under upstream's flag spelling.
pub const ELIMINATE_DEAD_SYMBOLS: ProgramPass = ProgramPass {
    name: "eliminate-dead-symbols",
    run: eliminate_dead_symbols,
};

/// The pass over a concrete program, under the same spelling.
pub const ELIMINATE_DEAD_CONCRETE_SYMBOLS: ProgramPass = ProgramPass {
    name: "eliminate-dead-symbols",
    run: eliminate_dead_concrete_symbols,
};

/// Remove `program`'s functions and structs that neither its entry roots
/// nor `exports` reach, with their declarations, keeping the rest in order.
///
/// A live function makes live every symbol its body or declaration names,
/// every member of its overload family, every function nested in it and
/// the one it is nested in, the
/// destructor of every struct its drops may tear down
/// ([`destroyed_structs`]), and the copy and move constructors of every
/// struct it may copy or move ([`relocated_structs`]), as upstream's
/// destructor and copy/move insertion leaves a call to each at its site. A
/// live struct makes live every symbol its declaration names and its other
/// methods: the elaborator reaches a struct's constructors, display, hash,
/// and trait-requirement methods from its type alone, as upstream nests a
/// struct's members under its symbol. A body that drops, copies, or moves a
/// value of a type only an instantiation resolves, or a program that
/// imports bodies the walk cannot see, keeps every live struct's
/// destructor, copy, and move constructors.
pub fn eliminate_dead_symbols(program: &mut MirProgram, exports: &[String]) {
    eliminate(program, exports, Resolution::Generic);
}

/// [`eliminate_dead_symbols`] over the elaborator's concrete output.
///
/// Every call there names its callee, so a method, a constructor, or an
/// overload nothing names goes, as upstream's `EliminateDeadSymbols` after
/// elaboration removes any symbol nothing references. A live struct keeps
/// only the lifecycle members its member table names that a live body's
/// drops, copies, and moves run with no call naming them, the one lookup
/// by type the backends make.
pub fn eliminate_dead_concrete_symbols(program: &mut MirProgram, exports: &[String]) {
    eliminate(program, exports, Resolution::Concrete);
}

/// The functions some `call` of `functions` names: those the walk of
/// upstream's `AutomaticInline` may leave dead, which
/// [`erase_dead_functions`] reads once it ends.
pub fn called_functions(functions: &[(String, MirFunction)]) -> HashSet<String> {
    let mut calls = HashMap::new();
    for (_, function) in functions {
        count_calls(&function.body, &mut calls);
    }
    calls.into_keys().map(str::to_string).collect()
}

/// Erase each function of the concrete `program` that upstream's
/// `AutomaticInline` erases once its walk ends (`isFunctionDead`).
///
/// Its declaration and its member-table entries go with it, and the rest
/// keep their order. Returns, for each function `program` held, whether it
/// stays.
///
/// A function is dead when it is no entry root and no symbol of `roots`,
/// a `call` named it when the walk began (`called`), nothing but a direct
/// call names it (`collectNonCallReferencedSymbols`), and no call reaches
/// it from a function that stays: every call of it was inlined
/// (`isAllInlined`), or only dead functions keep one. A body's drops,
/// copies, and moves name the destructor and constructors they run with
/// no call naming them, as for [`eliminate_dead_concrete_symbols`], whose
/// later run over the same program removes each function erased here.
pub fn erase_dead_functions<S: BuildHasher>(
    program: &mut MirProgram,
    called: &HashSet<String, S>,
    roots: &[String],
) -> Vec<bool> {
    let dead: HashSet<String> = Symbols::of(program, Resolution::Concrete)
        .dead_after_inlining(called, roots)
        .into_iter()
        .map(str::to_string)
        .collect();
    let kept = program
        .functions
        .iter()
        .map(|(name, _)| !dead.contains(name))
        .collect();
    let instructions = remove_functions(program, &dead);
    timing::count("dead_inlined_functions", dead.len() as u64);
    timing::count("dead_inlined_instructions", instructions as u64);
    kept
}

/// How many times `program` names each symbol of `table`, in its bodies
/// and its function, struct, and trait declarations, and how many of
/// those names are the callee of a `call` in a function other than
/// `uncounted`: a symbol whose two counts differ is named otherwise than
/// by a direct call.
pub(super) fn symbol_use_counts<'p>(
    program: &'p MirProgram,
    table: &mut SymbolTable<'p>,
    uncounted: Option<&str>,
) -> (HashMap<&'p str, usize>, HashMap<&'p str, usize>) {
    let mut named = Vec::new();
    for (_, function) in &program.functions {
        named.extend(table.function_uses(function));
    }
    for declaration in &program.declarations.functions {
        named.extend(table.uses(declaration));
    }
    for declaration in &program.declarations.structs {
        named.extend(table.struct_uses(declaration));
    }
    named.extend(table.uses(&program.declarations.traits));
    let mut uses: HashMap<&str, usize> = HashMap::new();
    for name in named {
        *uses.entry(name).or_default() += 1;
    }
    let mut calls: HashMap<&str, usize> = HashMap::new();
    for (name, function) in &program.functions {
        if uncounted != Some(name.as_str()) {
            count_calls(&function.body, &mut calls);
        }
    }
    (uses, calls)
}

/// How a program's calls reach their callees.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Resolution {
    /// The elaborator resolves a generic body's calls by overload family
    /// and by type, so a live function keeps its family and a live struct
    /// its methods.
    Generic,
    /// Every call names its callee, so a live struct reaches no method.
    Concrete,
}

fn eliminate(program: &mut MirProgram, exports: &[String], resolution: Resolution) {
    let (live, live_structs) = {
        let (functions, structs) = Symbols::of(program, resolution).live(exports);
        let owned = |names: HashSet<&str>| -> HashSet<String> {
            names.into_iter().map(str::to_string).collect()
        };
        (owned(functions), owned(structs))
    };
    let dead: HashSet<String> = program
        .functions
        .iter()
        .map(|(name, _)| name)
        .filter(|name| !live.contains(*name))
        .cloned()
        .collect();
    let instructions = remove_functions(program, &dead);
    let declarations = &mut program.declarations;
    let structs = declarations.structs.len();
    declarations
        .structs
        .retain(|declaration| live_structs.contains(&declaration.name));
    timing::count("dead_functions", dead.len() as u64);
    timing::count("dead_instructions", instructions as u64);
    timing::count(
        "dead_structs",
        (structs - declarations.structs.len()) as u64,
    );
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
    resolution: Resolution,
}

impl<'p> Symbols<'p> {
    fn of(program: &'p MirProgram, resolution: Resolution) -> Self {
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
            if resolution == Resolution::Generic
                && let Some((owner, _)) = split_method_symbol(name)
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
            resolution,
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
                pending.extend(self.table.function_uses(function));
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
                if self.resolution == Resolution::Generic {
                    pending.extend(self.families.get(family(name)).into_iter().flatten());
                }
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
        // value is the compiler's vector type. A concrete instance's struct
        // is reached by its type alone.
        if self.resolution == Resolution::Generic {
            let owners: Vec<&'p str> = live
                .iter()
                .filter_map(|name| split_method_symbol(name))
                .filter_map(|(owner, _)| self.structs.get_key_value(owner).map(|(&owner, _)| owner))
                .collect();
            live_structs.extend(owners);
        }
        (live, live_structs)
    }

    /// The functions upstream's `AutomaticInline` erases once its walk
    /// ends ([`erase_dead_functions`]), each of which a call of `called`
    /// named when the walk began.
    fn dead_after_inlining<S: BuildHasher>(
        mut self,
        called: &HashSet<String, S>,
        roots: &[String],
    ) -> HashSet<&'p str> {
        let (uses, calls) = symbol_use_counts(self.program, &mut self.table, None);
        let mut named: HashSet<&'p str> = uses
            .into_iter()
            .filter(|(name, count)| calls.get(name) != Some(count))
            .map(|(name, _)| name)
            .collect();
        let mut every_member = self.program.declarations.imported.is_some();
        for function in self.functions.values() {
            let run = self.run_members(function);
            every_member |= run.symbolic;
            named.extend(run.members);
        }
        if every_member {
            named.extend(self.lifecycle.values().copied());
        }
        let entries = entry_roots(self.program);
        let rooted: HashSet<&str> = entries.iter().chain(roots).map(String::as_str).collect();
        let candidates: HashSet<&'p str> = self
            .functions
            .keys()
            .copied()
            .filter(|name| {
                called.contains(*name) && !rooted.contains(name) && !named.contains(name)
            })
            .collect();
        let mut pending: Vec<&'p str> = self
            .functions
            .keys()
            .copied()
            .filter(|name| !candidates.contains(name))
            .collect();
        let mut reached = HashSet::new();
        while let Some(name) = pending.pop() {
            let mut callees = HashMap::new();
            count_calls(&self.functions[name].body, &mut callees);
            pending.extend(
                callees
                    .into_keys()
                    .filter(|callee| candidates.contains(callee) && reached.insert(*callee)),
            );
        }
        candidates.difference(&reached).copied().collect()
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

/// Count into `calls` each `call` in `block` and its regions, by callee.
fn count_calls<'p>(block: &'p MirBlock, calls: &mut HashMap<&'p str, usize>) {
    for instruction in &block.instrs {
        if let MirInstr::Call { func, .. } = &**instruction {
            *calls.entry(func.0.as_str()).or_default() += 1;
        }
        for region in instruction_regions(instruction) {
            count_calls(region, calls);
        }
    }
}

/// Remove from `program` each function of `dead`, its declaration, and
/// each member-table entry naming it; returns how many instructions the
/// removed bodies held.
fn remove_functions(program: &mut MirProgram, dead: &HashSet<String>) -> usize {
    let mut instructions = 0;
    program.functions.retain(|(name, function)| {
        let keep = !dead.contains(name);
        if !keep {
            instructions += function.instruction_count();
        }
        keep
    });
    let declarations = &mut program.declarations;
    declarations
        .functions
        .retain(|declaration| !dead.contains(&declaration.lowered_name));
    for declaration in &mut declarations.structs {
        declaration
            .members
            .retain(|entry| !dead.contains(&entry.symbol));
    }
    instructions
}

/// The overload family `name` belongs to: its spelling before the overload
/// qualifier.
fn family(name: &str) -> &str {
    name.split_once(OV_SEP).map_or(name, |(base, _)| base)
}
