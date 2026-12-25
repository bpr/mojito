//! The loan generations and access rules the check of loans of places
//! reads.
//!
//! A reference slot holds the loan generations its `mojito.loans_establish`
//! markers installed ([`LoanGenerationState`]); an access to a place performs
//! a [`LoanAccess`] its form or its callee's declaration says
//! ([`CalleeRefParams`]); and an access conflicts with a live reference by
//! [`reborrow_conflict`] and [`access_conflict`]. Places are slot indices and
//! key paths ([`LoanPlace`]), as the move lattice's are, with nothing of the
//! IR they are read from beyond [`LoanPlace::of`]. The dialects' check
//! (`mojito-dialect`'s `check_lifetimes`) reads them.
//!
//! Upstream has no persistent-loan check: a live reference keeps its
//! origin alive inside `CheckLifetimes`, and argument exclusivity is
//! checked at the call.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use mojito_ast::ast::ArgConvention;
use mojito_ast::call::LayoutSlot;
use mojito_common::error::OwnershipError;
use mojito_common::token::SourceSpan;
use mojito_types::origin::{Mutability, OriginSeg};
use mojito_types::types::{Ty, TyKind};

use crate::move_lattice::{Key, keys_overlap, place_display, place_path};
use crate::place::Place;
use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::ImportedDeclarations;
use mojito_checked::declarations::{Declarations, addressed_receiver};
use mojito_hir::hir::VarId;

/// How an access touches the place it names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LoanAccess {
    Read,
    /// A write that leaves the storage holding a value: a store, a `mut`
    /// argument, an in-place initialization.
    Write,
    /// An access that ends the value in its storage and leaves it
    /// uninitialized: a move out, a consuming (`var`/`deinit`) argument, a
    /// destruction.
    End,
    /// A retained call place whose callee convention the IR does not
    /// record (a trait-dispatched or unresolved method, a keyword slot, an
    /// untyped indirect callee). A place reached through a reference is not
    /// a write through it: the checker bound that reference to the
    /// parameter, so an immutable one reaches only a reading slot.
    Unclassified,
}

/// The access a retained place bound by `convention` performs: a write
/// through a `mut` or result slot, an end through an owned one, a read
/// through a borrowed one.
pub const fn convention_access(convention: Option<ArgConvention>) -> LoanAccess {
    match convention {
        Some(ArgConvention::Mut | ArgConvention::Ref | ArgConvention::Out) => LoanAccess::Write,
        Some(ArgConvention::Var | ArgConvention::Deinit) => LoanAccess::End,
        _ => LoanAccess::Read,
    }
}

/// The access a retained place at a slot the declaration says `writes`
/// (`FunctionDeclaration::writes`) performs; a slot the declaration does
/// not list is unclassified.
pub const fn writes_access(writes: Option<bool>) -> LoanAccess {
    match writes {
        Some(false) => LoanAccess::Read,
        Some(true) => LoanAccess::Write,
        None => LoanAccess::Unclassified,
    }
}

/// The access a call of the method `declaration` performs through the
/// place its receiver operand, of type `receiver`, addresses.
///
/// It writes through a `mut`, `var`, or `deinit` receiver, or a `ref` one
/// the operand lends mutably, as upstream reads a `ref self`'s access off
/// the `!lit.ref` it passes; it reads through any other.
pub fn receiver_access(declaration: &FunctionDeclaration, receiver: Option<&Ty>) -> LoanAccess {
    let writes = match declaration.receiver_convention {
        Some(ArgConvention::Mut | ArgConvention::Var | ArgConvention::Deinit) => true,
        Some(ArgConvention::Ref) => receiver
            .and_then(addressed_receiver)
            .is_some_and(|reference| reference.mutability == Mutability::Mutable),
        _ => false,
    };
    if writes {
        LoanAccess::Write
    } else {
        LoanAccess::Read
    }
}

/// Whether `ty`, through any references, is a closure's storage struct.
pub fn is_closure_storage(ty: &Ty) -> bool {
    let mut ty = ty;
    while let TyKind::Ref(reference) = ty.kind() {
        ty = &reference.referent;
    }
    ty.kind()
        .as_non_simd_struct()
        .is_some_and(|(name, _)| mojito_symbol::symbol::is_closure_storage_name(name))
}

/// The program-wide callee declarations the loan check classifies
/// retained call places against.
///
/// A call carries no conventions of its own: as upstream reads an
/// operand's convention off its callee's type, a retained place is an
/// exclusive write only where the callee's declaration says the parameter
/// it binds writes through it (`FunctionDeclaration::writes`: `mut`, or a
/// `ref` whose `!lit.ref` type is mutable); a place lent to any other slot
/// — a read convention, or an immutable, parametric, or bare `ref` (a
/// borrowing-view constructor, `Named`) — is a shared read. A callee
/// without a declaration falls back to its function's `ref_params` mask
/// (receiver at slot zero), and an unknown callee's access is unclassified
/// ([`LoanAccess::Unclassified`]). A construction calls its `__init__`,
/// whose declaration it names. `ref_params` and `declarations` cover the
/// program's own functions and declarations; a name they miss is looked up
/// in the package it imports.
#[derive(Default)]
pub struct CalleeRefParams<'a> {
    pub ref_params: HashMap<&'a str, &'a [bool]>,
    pub declarations: HashMap<&'a str, &'a FunctionDeclaration>,
    pub imported: Option<&'a ImportedDeclarations>,
}

impl<'a> CalleeRefParams<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    /// The table of `declarations`, each function's `ref_params` mask
    /// among `masks`.
    pub fn of(declarations: &'a Declarations, masks: &'a [(String, Vec<bool>)]) -> Self {
        Self {
            ref_params: masks
                .iter()
                .map(|(name, mask)| (name.as_str(), mask.as_slice()))
                .collect(),
            declarations: declarations
                .functions
                .iter()
                .map(|declaration| (declaration.lowered_name.as_str(), declaration))
                .collect(),
            imported: declarations.imported.as_ref(),
        }
    }

    /// The access a retained place at positional operand `argument` of
    /// `callee` performs, by the declared parameter the operand binds;
    /// `spread` is the operand the callee's positional collector takes
    /// whole. `receiver` says the callee is a method whose function-level
    /// `ref_params` mask carries `self` at slot zero.
    pub fn positional_access(
        &self,
        callee: &str,
        argument: usize,
        receiver: bool,
        spread: Option<usize>,
    ) -> LoanAccess {
        if let Some(declaration) = self.declaration(callee) {
            if spread == Some(argument) {
                return convention_access(declaration.variadic_convention);
            }
            return match declaration.call_layout().slot(argument) {
                Some(LayoutSlot::Regular(slot)) => writes_access(Some(declaration.writes(slot))),
                Some(LayoutSlot::Variadic) => convention_access(declaration.variadic_convention),
                Some(LayoutSlot::KwVariadic) => {
                    convention_access(declaration.kw_variadic_convention)
                }
                None => LoanAccess::Unclassified,
            };
        }
        let slot = if receiver { argument + 1 } else { argument };
        let reference = self.ref_params.get(callee).map_or_else(
            || self.imported?.package().ref_param(callee, slot),
            |mask| mask.get(slot).copied(),
        );
        writes_access(reference)
    }

    /// The declaration of `callee`, the program's own or its package's.
    pub fn declaration(&self, callee: &str) -> Option<&FunctionDeclaration> {
        self.declarations
            .get(callee)
            .copied()
            .or_else(|| self.imported?.function(callee))
    }
}

/// A place an access or a loan names: its root slot, its key path, and the
/// reference slot it is reached through.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LoanPlace {
    pub root: VarId,
    pub path: Vec<Key>,
    pub through: Option<VarId>,
}

impl LoanPlace {
    /// The place `place` names.
    pub fn of(place: &Place) -> Self {
        Self {
            root: place.root,
            path: place_path(place),
            through: place.through,
        }
    }

    /// The whole slot `root`, reached through `through`.
    pub const fn root(root: VarId, through: Option<VarId>) -> Self {
        Self {
            root,
            path: Vec::new(),
            through,
        }
    }
}

/// Whether two places may name overlapping storage: the same root, and
/// every step they share overlapping.
pub fn places_overlap(left: &LoanPlace, right: &LoanPlace) -> bool {
    left.root == right.root
        && left
            .path
            .iter()
            .zip(&right.path)
            .all(|(a, b)| keys_overlap(a, b))
}

/// One loan of a generation: the place it names, whether it lends
/// mutably, what it lends, whether its place is a shared alias, and
/// whether it is a call's setup loan.
#[derive(Clone, Debug)]
pub struct Loan {
    pub place: LoanPlace,
    pub mutable: bool,
    pub lends: Lends,
    pub shared: bool,
    pub setup: bool,
}

/// What a loan lends: its place's storage, or an interior origin's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lends {
    Place,
    InteriorOrigin,
}

impl Lends {
    /// What a loan naming the interior origin `interior`, if any, lends.
    #[must_use]
    pub const fn of<T>(interior: Option<&T>) -> Self {
        if interior.is_some() {
            Self::InteriorOrigin
        } else {
            Self::Place
        }
    }
}

/// The loan generation(s) a reference-bearing slot may currently contain.
///
/// Each `mojito.loans_establish` marker is a reaching definition: rebinding
/// replaces the previous generation on that path, while CFG joins retain every
/// possible incoming generation.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct LoanGenerationState {
    pub active: BTreeMap<VarId, BTreeSet<u32>>,
}

impl LoanGenerationState {
    /// Install the generation `marker` in `reference`, its destination's
    /// interior domain `dest` when it has one; `domain_of` gives each
    /// marker's domain.
    pub fn establish<'d>(
        &mut self,
        reference: VarId,
        marker: u32,
        dest: Option<&[OriginSeg]>,
        domain_of: impl Fn(u32) -> Option<&'d [OriginSeg]>,
    ) {
        let markers = self.active.entry(reference).or_default();
        match dest {
            // A root-domain generation replaces every prior generation:
            // rebinding the whole value resets its loan picture.
            None => *markers = BTreeSet::from([marker]),
            // An interior-domain generation replaces overlapping interior
            // domains; the root domain and disjoint sibling domains keep
            // their own generations.
            Some(domain) => {
                markers.retain(|existing| {
                    domain_of(*existing).is_none_or(|other| !origin_paths_overlap(domain, other))
                });
                markers.insert(marker);
            }
        }
    }

    /// Release the interior-domain generations of `root` a write of the
    /// place at `path` covers: the overwrite destroyed the stored aliases.
    /// A write of the whole slot releases none.
    pub fn release_covered<'d>(
        &mut self,
        root: VarId,
        path: &[Key],
        domain_of: impl Fn(u32) -> Option<&'d [OriginSeg]>,
    ) {
        if path.is_empty() {
            return;
        }
        if let Some(markers) = self.active.get_mut(&root) {
            markers.retain(|existing| {
                domain_of(*existing).is_none_or(|domain| !path_covers_domain(path, domain))
            });
        }
    }

    /// End every generation of `var`: a definition with no following
    /// `mojito.loans_establish` replaces a reference-bearing value with one
    /// carrying no owner dependency.
    pub fn end(&mut self, var: VarId) {
        self.active.remove(&var);
    }
}

/// The state where two paths meet: every generation either holds.
pub fn join_loan_generation_states(
    mut left: LoanGenerationState,
    right: &LoanGenerationState,
) -> LoanGenerationState {
    for (reference, generations) in &right.active {
        left.active
            .entry(*reference)
            .or_default()
            .extend(generations);
    }
    left
}

/// Two interior paths overlap when one is a prefix of the other.
pub fn origin_paths_overlap(left: &[OriginSeg], right: &[OriginSeg]) -> bool {
    left.iter().zip(right.iter()).all(|(a, b)| a == b)
}

/// A store's concrete field prefix covers a loan domain when it is a prefix
/// of the domain path (`t.a = ...` covers `[a]` and everything below it).
/// Non-field steps stay conservative (no release).
pub fn path_covers_domain(path: &[Key], domain: &[OriginSeg]) -> bool {
    path.len() <= domain.len()
        && path.iter().zip(domain.iter()).all(|(key, segment)| {
            matches!((key, segment), (Key::Field(field), OriginSeg::Field(name)) if field == name)
        })
}

/// The loans of every generation `reference` may hold in `state`.
pub fn reaching_loans<'a>(
    state: &LoanGenerationState,
    generations: &'a BTreeMap<u32, Vec<Loan>>,
    reference: VarId,
) -> Vec<&'a Loan> {
    state
        .active
        .get(&reference)
        .into_iter()
        .flatten()
        .filter_map(|generation| generations.get(generation))
        .flatten()
        .collect()
}

/// The live reference among `active` a loan of a generation `reference`
/// establishes conflicts with: a mutable reborrow through a live reference
/// that holds a shared loan.
///
/// A reborrow derives its permission from the
/// reference it goes through instead of competing with it; mutable
/// capability cannot be recovered from a shared source reference.
pub fn reborrow_conflict(
    state: &LoanGenerationState,
    generations: &BTreeMap<u32, Vec<Loan>>,
    active: &[VarId],
    reference: VarId,
    loan: &Loan,
) -> Option<VarId> {
    active
        .iter()
        .filter(|other| **other != reference)
        .find(|other| {
            loan.place.through == Some(**other)
                && loan.mutable
                && reaching_loans(state, generations, **other)
                    .iter()
                    .any(|source| !source.mutable)
        })
        .copied()
}

/// The live reference among `active` an `access` of `place` conflicts
/// with, given the loan generations `state` reaching it; `mutable_reference`
/// says a slot binds a mutable reference.
///
/// A loan names an origin and borrows nothing exclusively, as upstream's
/// references do: reads, stores, and mutating calls of the place it names
/// coexist with it, and so do other loans of the same storage. What a live
/// whole-place loan excludes is the end of the value it keeps alive — a
/// move out, a consuming argument, a destruction — which upstream reports
/// as a use of the uninitialized value. Through a reference, a write
/// needs a mutable loan.
pub fn access_conflict(
    state: &LoanGenerationState,
    generations: &BTreeMap<u32, Vec<Loan>>,
    active: &[VarId],
    (place, access): (&LoanPlace, LoanAccess),
    mutable_reference: impl Fn(VarId) -> bool,
) -> Option<VarId> {
    // An access through a shared pointer alias (a stable-pointer
    // dereference substitutes the owner place) never competes with another
    // shared alias of the same storage.
    let through_shared = place.through.is_some_and(|through| {
        let loans = reaching_loans(state, generations, through);
        !loans.is_empty() && loans.iter().all(|loan| loan.shared)
    });
    for &reference in active {
        let reference_loans = reaching_loans(state, generations, reference);
        if reference_loans.is_empty() {
            continue;
        }
        // A capture access reached through a reference reborrowing this
        // one's own storage (an element reference into a list of closures)
        // holds this reference's permission, as an access through it does.
        // A projection of the reborrowing reference itself reaches what
        // that reference's own loans name, not what this one holds, so it
        // is checked by overlap.
        let reborrowed = place.through.and_then(|through| {
            let loans = reaching_loans(state, generations, through);
            (through != reference
                && place.root != through
                && !loans.is_empty()
                && loans.iter().all(|loan| loan.place.root == reference))
            .then_some(loans)
        });
        if place.through == Some(reference) || reborrowed.is_some() {
            // A mutable reference's immutable setup loans only keep its
            // accessor's receiver alive (`p[]` keeps `p`): they lend no
            // permission, so they do not make a write through it a
            // conflict.
            let mutable = mutable_reference(reference);
            if matches!(access, LoanAccess::Write | LoanAccess::End)
                && reference_loans
                    .iter()
                    .chain(reborrowed.iter().flatten())
                    .any(|loan| !(loan.mutable || mutable && loan.setup))
            {
                return Some(reference);
            }
            continue;
        }
        if access == LoanAccess::End
            && reference_loans.iter().any(|loan| {
                loan.lends == Lends::Place
                    && places_overlap(place, &loan.place)
                    && if loan.setup {
                        // A setup loan grants no access, but a shared one
                        // keeps its storage live (a value whose type alone
                        // names it), so its owner's value cannot end.
                        loan.shared && place.through.is_none()
                    } else {
                        !(loan.shared && through_shared)
                    }
            })
        {
            return Some(reference);
        }
    }
    None
}

/// The conflict of an access of `place`, whose root slot is named `root`,
/// with the live reference named `reference`, at `span`.
pub fn loan_conflict(
    root: &str,
    reference: &str,
    place: &LoanPlace,
    span: SourceSpan,
) -> OwnershipError {
    OwnershipError::LoanConflict {
        place: place_display(root, &place.path),
        loan: reference.to_string(),
        span,
    }
}

/// Whether `ty` is a mutable reference, as a `ref` binding's slot holding
/// it says its reference may write.
pub fn mutable_reference_ty(ty: &Ty) -> bool {
    matches!(
        ty.kind(),
        TyKind::Ref(reference) if reference.mutability == Mutability::Mutable
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::{Place, Proj};
    use crate::value::Reg;

    fn place(projection: Proj) -> LoanPlace {
        let mut place = Place::root(0, None);
        place.proj.push(projection);
        LoanPlace::of(&place)
    }

    #[test]
    fn constant_tuple_indices_are_disjoint_but_dynamic_indices_overlap_them() {
        let first = place(Proj::ConstIndex(0));
        let second = place(Proj::ConstIndex(1));
        let dynamic = place(Proj::Index(Reg(0)));
        assert!(!places_overlap(&first, &second));
        assert!(places_overlap(&first, &dynamic));
        assert!(places_overlap(&dynamic, &second));
    }
}
