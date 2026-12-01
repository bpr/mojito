//! Declarations registered on demand, as upstream emits a declaration's
//! signature when a use first needs it (`Signatures.cpp`), whatever the
//! phase the use is typed in.
//!
//! Every struct of the module is pending until its shell registers, every
//! method a struct declares from the moment its struct's shell registers
//! until its signatures do ([`super::MethodTable`]), and so is every module
//! `def` until its signature binds, every trait until its requirements
//! register, every module `comptime` until its alias registers or its value
//! is found no type ([`super::DeclarationTable`]), and each `comptime`
//! member a struct declares, and the struct's fields, until they register,
//! which an item may demand from the shells phase on
//! ([`super::struct_types`]). A lookup that
//! misses a pending declaration records a [`Demand`]. A declaration item
//! typed through [`Checker::with_demands`] that recorded one forgets its
//! attempt, has the demanded declarations registered first, and is typed
//! again. A demand reaching a declaration
//! whose registration is under way is the pin's recursive reference, except
//! a read of a struct's fields while they register.

use super::{Checker, StructDeclaration};
use mojito_ast::ast::{Stmt, StmtKind};
use mojito_common::error::TypeError;
use std::collections::{BTreeSet, HashMap, HashSet};

/// A declaration a declaration item read before it registered.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Demand {
    /// Every overload of method `group` of struct `owner`.
    Methods { owner: String, group: String },
    /// Every overload of the module `def` linked as this name.
    Function(String),
    /// The module `comptime` linked as this name.
    Alias(String),
    /// The module trait linked as this name.
    Trait(String),
    /// The shell (name and parameters) of module struct `owner`.
    Shell(String),
    /// The `comptime` member `name` of struct `owner`, which registers
    /// alone, as upstream emits a member when a use first needs it.
    Member { owner: String, name: String },
    /// The typed fields of struct `owner`.
    Fields(String),
    /// The header of struct `owner`: its conformance conditions and `where`
    /// clauses, which its members and fields register under. No read
    /// demands it; its registration is under way while it compiles.
    Header(String),
    /// The folded body of the builtin callable whose binders this owner
    /// names ([`super::builtin_fold::BuiltinFolds`]).
    Fold(String),
}

impl Demand {
    /// The pin's error for a demand reaching this declaration while its
    /// registration is under way.
    pub(super) fn recursive_reference(&self) -> TypeError {
        TypeError::RecursiveReference(match self {
            Self::Methods { owner, group } | Self::Member { owner, name: group } => {
                format!("{owner}.{group}")
            }
            Self::Function(name)
            | Self::Alias(name)
            | Self::Trait(name)
            | Self::Shell(name)
            | Self::Fields(name)
            | Self::Header(name)
            | Self::Fold(name) => name.clone(),
        })
    }
}

/// The module's declarations a demand may register, and the registrations
/// under way.
///
/// A demanded registration that fails is *unservable*: it is forgotten,
/// stays pending for its own phase, and the demanding item keeps its
/// attempt, unless its owner is *hard*, a struct whose own method
/// registration is under way, whose failure is the error.
pub(super) struct DemandDriver<'s> {
    stmts: &'s [Stmt],
    structs: HashMap<&'s str, usize>,
    functions: HashMap<&'s str, Vec<usize>>,
    aliases: HashMap<&'s str, usize>,
    traits: HashMap<&'s str, usize>,
    in_progress: Vec<Demand>,
    unservable: HashSet<Demand>,
    hard: HashSet<String>,
    types_open: bool,
    typed: HashSet<String>,
    headed: HashSet<String>,
    fielded: HashSet<String>,
    shelled: HashSet<usize>,
}

impl<'s> DemandDriver<'s> {
    /// The driver over module `stmts`: their structs, module `def`s (each
    /// name's overloads in source order), `comptime`s, and traits.
    pub(super) fn new(stmts: &'s [Stmt]) -> Self {
        let mut structs = HashMap::new();
        let mut functions: HashMap<&str, Vec<usize>> = HashMap::new();
        let mut aliases = HashMap::new();
        let mut traits = HashMap::new();
        for (index, statement) in stmts.iter().enumerate() {
            match &statement.kind {
                StmtKind::Struct { name, .. } => {
                    structs.insert(name.as_str(), index);
                }
                StmtKind::Def { name, .. } => functions.entry(name).or_default().push(index),
                StmtKind::Comptime { name, .. } => {
                    aliases.insert(name.as_str(), index);
                }
                StmtKind::Trait { name, .. } => {
                    traits.insert(name.as_str(), index);
                }
                _ => {}
            }
        }
        Self {
            stmts,
            structs,
            functions,
            aliases,
            traits,
            in_progress: Vec::new(),
            unservable: HashSet::new(),
            hard: HashSet::new(),
            types_open: false,
            typed: HashSet::new(),
            headed: HashSet::new(),
            fielded: HashSet::new(),
            shelled: HashSet::new(),
        }
    }

    /// Makes `owners` the structs whose demanded registration's failure is
    /// the error, returning the previous ones.
    pub(super) const fn replace_hard(&mut self, owners: HashSet<String>) -> HashSet<String> {
        std::mem::replace(&mut self.hard, owners)
    }

    /// Makes `owner` hard, returning whether it was not already.
    pub(super) fn harden(&mut self, owner: &str) -> bool {
        self.hard.insert(owner.to_string())
    }

    /// Makes `owner` soft again.
    pub(super) fn soften(&mut self, owner: &str) {
        self.hard.remove(owner);
    }

    /// Whether a demanded registration of `owner` that fails is the error.
    pub(super) fn is_hard(&self, owner: &str) -> bool {
        self.hard.contains(owner)
    }

    /// Starts registering `demand`, returning `false` when its registration
    /// is already under way.
    pub(super) fn begin(&mut self, demand: Demand) -> bool {
        if self.in_progress.contains(&demand) {
            return false;
        }
        self.in_progress.push(demand);
        true
    }

    /// Ends the innermost registration [`Self::begin`] started.
    pub(super) fn end(&mut self) {
        self.in_progress.pop();
    }

    /// Records that `demand`'s registration failed: it waits for its own
    /// phase, and no item of this phase demands it again.
    pub(super) fn give_up(&mut self, demand: Demand) {
        self.unservable.insert(demand);
    }

    /// Starts a declaration phase, in which a registration an earlier one
    /// gave up on may succeed.
    pub(super) fn next_phase(&mut self) {
        self.unservable.clear();
    }

    /// Lets an item demand a struct's types from here on: before the shells
    /// phase, no struct's shell is pending, so none may register. A member
    /// applying a builtin whose body has not folded demands the fold
    /// ([`Demand::Fold`]).
    pub(super) const fn open_struct_types(&mut self) {
        self.types_open = true;
    }

    /// Records that struct `owner`'s types registered: its header, every
    /// member, and its fields.
    pub(super) fn types_registered(&mut self, owner: &str) {
        self.typed.insert(owner.to_string());
    }

    /// Whether struct `owner`'s types have registered.
    pub(super) fn typed(&self, owner: &str) -> bool {
        self.typed.contains(owner)
    }

    /// Records that struct `owner`'s header registered.
    pub(super) fn header_registered(&mut self, owner: &str) {
        self.headed.insert(owner.to_string());
    }

    /// Whether struct `owner`'s header has registered.
    pub(super) fn headed(&self, owner: &str) -> bool {
        self.headed.contains(owner)
    }

    /// Records that struct `owner`'s fields registered.
    pub(super) fn fields_registered(&mut self, owner: &str) {
        self.fielded.insert(owner.to_string());
    }

    /// Whether struct `owner`'s fields have registered.
    pub(super) fn fielded(&self, owner: &str) -> bool {
        self.fielded.contains(owner)
    }

    /// Records that struct `name`'s shell registered on demand.
    pub(super) fn shell_served(&mut self, name: &str) {
        self.shelled.extend(self.structs.get(name));
    }

    /// Whether the struct statement at `index` registered its shell on
    /// demand, so its own phase has nothing left to register.
    pub(super) fn shelled(&self, index: usize) -> bool {
        self.shelled.contains(&index)
    }

    /// The module statements the driver serves.
    pub(super) const fn stmts(&self) -> &'s [Stmt] {
        self.stmts
    }

    /// The declaration of module struct `name`.
    pub(super) fn struct_declaration(&self, name: &str) -> Option<StructDeclaration<'s>> {
        let stmts = self.stmts;
        self.structs
            .get(name)
            .and_then(|&index| super::overload_support::struct_declaration(&stmts[index]))
    }

    /// The statements of module `def` `name`'s overloads, in source order.
    pub(super) fn function_overloads(&self, name: &str) -> Vec<usize> {
        self.functions.get(name).cloned().unwrap_or_default()
    }

    /// The statement declaring module `comptime` `name`.
    pub(super) fn alias_statement(&self, name: &str) -> Option<&'s Stmt> {
        let stmts = self.stmts;
        self.aliases.get(name).map(|&index| &stmts[index])
    }

    /// The statement declaring module trait `name`.
    pub(super) fn trait_statement(&self, name: &str) -> Option<&'s Stmt> {
        let stmts = self.stmts;
        self.traits.get(name).map(|&index| &stmts[index])
    }

    /// Whether an item's `demand` is left unserved: its registration failed
    /// this phase, and its owner is not hard.
    fn skips(&self, demand: &Demand) -> bool {
        self.unservable.contains(demand)
            && !matches!(demand, Demand::Methods { owner, .. } if self.hard.contains(owner))
    }
}

/// The lifted applications an attempt may add, restored before it is typed
/// again.
pub(super) struct LiftSnapshot {
    lifted: usize,
    counts: HashMap<String, usize>,
}

impl Checker {
    /// Runs declaration item `item`, typed while `current`'s methods
    /// register when it is given, serving every demand it records before
    /// typing it again ([`DemandDriver`]). An item that fails after a
    /// demand reached a registration under way is the pin's recursive
    /// reference.
    pub(super) fn with_demands<R>(
        &mut self,
        driver: &mut DemandDriver<'_>,
        current: Option<&StructDeclaration<'_>>,
        mut item: impl FnMut(&mut Self) -> Result<R, TypeError>,
    ) -> Result<R, TypeError> {
        self.take_demands(driver, current);
        loop {
            let snapshot = self.lift_snapshot();
            let attempt = item(self);
            // A read of a struct's fields while they register reads none,
            // which is no recursive reference.
            let (recursive, demanded): (Vec<_>, Vec<_>) = self
                .take_demands(driver, current)
                .into_iter()
                .filter(|demand| !driver.skips(demand))
                .filter(|demand| {
                    !matches!(demand, Demand::Fields(_))
                        || driver.in_progress.last() != Some(demand)
                })
                .partition(|demand| driver.in_progress.contains(demand));
            if demanded.is_empty() {
                return attempt.map_err(|error| {
                    driver
                        .in_progress
                        .iter()
                        .find(|member| recursive.contains(member))
                        .map_or(error, Demand::recursive_reference)
                });
            }
            self.restore_lifts(snapshot);
            for demand in &demanded {
                match demand {
                    Demand::Methods { owner, group } => {
                        self.serve_method_group(driver, current, owner, group)?;
                    }
                    Demand::Function(name) => self.serve_module_function(driver, name),
                    Demand::Alias(name) => self.serve_alias(driver, name),
                    Demand::Trait(name) => self.serve_trait(driver, name)?,
                    Demand::Shell(name) => self.serve_shell(driver, name)?,
                    Demand::Member { owner, name } => {
                        self.serve_struct_member(driver, owner, name)?;
                    }
                    Demand::Fields(owner) => self.serve_struct_fields(driver, owner)?,
                    Demand::Header(_) => {}
                    Demand::Fold(owner) => self.serve_fold(driver, owner)?,
                }
            }
        }
    }

    /// Records a demand for module `def` `name` when it is pending: a
    /// lookup missed it.
    pub(super) fn demand_function(&self, name: &str) {
        if self.pending_functions.contains(name) {
            self.demanded_functions
                .borrow_mut()
                .insert(name.to_string());
        }
    }

    /// The lifted applications so far.
    pub(super) fn lift_snapshot(&self) -> LiftSnapshot {
        LiftSnapshot {
            lifted: self.lifted_applications.borrow().len(),
            counts: self.lifted_counts.borrow().clone(),
        }
    }

    /// Forgets the applications lifted since `snapshot`.
    pub(super) fn restore_lifts(&self, snapshot: LiftSnapshot) {
        self.lifted_applications
            .borrow_mut()
            .truncate(snapshot.lifted);
        *self.lifted_counts.borrow_mut() = snapshot.counts;
    }

    /// The pending declarations looked up since the last call: the methods,
    /// members, and fields of `current` and of every struct `driver`
    /// serves, the module `def`s, aliases, traits, and struct shells.
    fn take_demands(
        &self,
        driver: &DemandDriver<'_>,
        current: Option<&StructDeclaration<'_>>,
    ) -> BTreeSet<Demand> {
        let mut demands: BTreeSet<Demand> = current
            .map(|declaration| declaration.name)
            .into_iter()
            .chain(driver.structs.keys().copied())
            .filter_map(|owner| Some((owner, self.structs.own().get(owner)?)))
            .flat_map(|(owner, info)| {
                let members = info.take_member_demands();
                let fields = info.take_fields_demand();
                let types = driver
                    .types_open
                    .then(|| {
                        members
                            .into_iter()
                            .map(|name| Demand::Member {
                                owner: owner.to_string(),
                                name,
                            })
                            .chain(fields.then(|| Demand::Fields(owner.to_string())))
                    })
                    .into_iter()
                    .flatten();
                info.methods
                    .take_demands()
                    .into_iter()
                    .map(move |group| Demand::Methods {
                        owner: owner.to_string(),
                        group,
                    })
                    .chain(types)
            })
            .collect();
        demands.extend(
            std::mem::take(&mut *self.demanded_functions.borrow_mut())
                .into_iter()
                .map(Demand::Function),
        );
        demands.extend(
            self.comptime_aliases
                .take_demands()
                .into_iter()
                .map(Demand::Alias),
        );
        demands.extend(self.traits.take_demands().into_iter().map(Demand::Trait));
        demands.extend(self.structs.take_demands().into_iter().map(Demand::Shell));
        demands.extend(
            self.builtin_folds
                .take_demands()
                .into_iter()
                .map(Demand::Fold),
        );
        demands
    }
}
