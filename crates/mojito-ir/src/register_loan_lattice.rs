//! The register-loan facts drop elaboration reads: which owned parts each
//! SSA value keeps alive, and which of them each op uses.
//!
//! Upstream's `DestructorInsertion` keeps an origin's storage live while a
//! value whose type names that origin is. Mojito stands in for it with the
//! provenance a forward walk carries through registers: the loan roots of
//! the references an op reads ([`DropLoanGeneration`]), the parts a
//! handle or a shallow read reaches, and the parts a scalar read borrows
//! for one hop ([`RegisterLoanState`]). One op's transfer of that
//! provenance is a [`RegisterLoanStep`], and the facts drop liveness reads
//! of it are its [`RegisterUses`].
//!
//! Registers are keys of any type, slots are indices, and parts are
//! [`ValueRef`]s of the body's [`ValueSet`], with nothing of the IR they
//! are read from. The dialects' drop elaboration (`mojito-dialect`'s
//! `check_lifetimes::register_loans`) keys them by SSA value.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::Hash;

use mojito_ast::ast::ArgConvention;
use mojito_types::origin::{Origin, OriginParamId, OwnerId};
use mojito_types::types::{Ty, TyKind, named_origins};

use crate::call_contract::{ArgumentBinding, ParameterContract};
use crate::loan_lattice::{LoanGenerationState, join_loan_generation_states};
use crate::move_lattice::may_alias_owned_storage;
use crate::value_set::{ValueRef, ValueSet};
use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::Declarations;
use mojito_hir::hir::VarId;

/// The transient owner provenance registers carry at one program point.
#[derive(Clone, Debug)]
pub struct RegisterLoanState<K> {
    /// The parts each register keeps alive through every consumer and
    /// hands to the registers derived from it.
    owners: HashMap<K, BTreeSet<ValueRef>>,
    /// Parts a scalar read's result keeps alive through its consumers only:
    /// reported as uses at every op reading the register, but never
    /// inherited by that op's own results (`t.n + 1` borrows `t` for
    /// `__add__` alone; the sum owns its bits). A scalar place read borrows
    /// the part it reads, and a scalar read through a reference also
    /// borrows whatever that reference lends: `show(mk(1)[0])` loads the
    /// `Int` at call setup and the temporary dies before `show` runs.
    single_hop: HashMap<K, BTreeSet<ValueRef>>,
    /// Parts an aggregate place read's result aliases: its shallow read
    /// shares their storage, so they live through every consumer and pass
    /// to each derived register until a copy initializer gives the copy
    /// its own storage. The loans the value carries stay in `owners`.
    aliased: HashMap<K, BTreeSet<ValueRef>>,
}

impl<K: Eq + Hash> PartialEq for RegisterLoanState<K> {
    fn eq(&self, other: &Self) -> bool {
        self.owners == other.owners
            && self.single_hop == other.single_hop
            && self.aliased == other.aliased
    }
}

impl<K> Default for RegisterLoanState<K> {
    fn default() -> Self {
        Self {
            owners: HashMap::new(),
            single_hop: HashMap::new(),
            aliased: HashMap::new(),
        }
    }
}

impl<K: Copy + Eq + Hash> RegisterLoanState<K> {
    /// The state where `self` and `right` meet: each register carries
    /// what it carries on either path.
    #[must_use]
    pub fn join(mut self, right: &Self) -> Self {
        for (mine, theirs) in [
            (&mut self.owners, &right.owners),
            (&mut self.single_hop, &right.single_hop),
            (&mut self.aliased, &right.aliased),
        ] {
            for (register, parts) in theirs {
                mine.entry(*register).or_default().extend(parts);
            }
        }
        self
    }

    /// Every part any of `values` carries, owned, borrowed for one hop,
    /// or aliased: what a terminator yielding them keeps alive.
    pub fn provenance(&self, values: impl IntoIterator<Item = K>) -> BTreeSet<ValueRef> {
        let mut parts = BTreeSet::new();
        for value in values {
            for map in [&self.owners, &self.single_hop, &self.aliased] {
                parts.extend(map.get(&value).into_iter().flatten());
            }
        }
        parts
    }

    /// Define `result`, a region op's owned result whose root is `root`,
    /// upstream's owned SSA result: it carries its own root, so the op
    /// taking it over keeps it live up to there, and the variable owners
    /// of the values `handed`, which its arms yield in its place.
    pub fn define_region_result(
        &mut self,
        result: K,
        root: ValueRef,
        handed: impl IntoIterator<Item = K>,
        first_register: VarId,
    ) {
        let mut owners: BTreeSet<ValueRef> = handed
            .into_iter()
            .flat_map(|value| self.owners.get(&value).into_iter().flatten())
            .filter(|part| part.root < first_register)
            .copied()
            .collect();
        owners.insert(root);
        self.owners.insert(result, owners);
    }
}

/// The owner parts one `mojito.loans_establish` generation carries.
///
/// A later establishment for the same aggregate replaces the old marker; keeping the marker as the key prevents historical
/// owners from becoming one permanent dependency of the variable slot.
#[derive(Clone, Debug, Default)]
pub struct DropLoanGeneration {
    /// The part each loan's place reaches ([`ValueSet::reach`] along its
    /// leading field and element steps). Every generation propagates
    /// through registers, a pointer variable's included: a pointer handed
    /// to a call reads its pointee inside the callee, after the variable's
    /// own last use.
    pub roots: Vec<ValueRef>,
}

impl DropLoanGeneration {
    /// Add the part one loan of the generation reaches.
    pub fn add(&mut self, part: ValueRef) {
        if !self.roots.contains(&part) {
            self.roots.push(part);
        }
    }
}

/// The parts the generations active in `references` lend, closed over
/// the references those parts are: a loan of a reference keeps what that
/// reference borrows alive too.
pub fn active_register_loan_roots(
    references: impl IntoIterator<Item = VarId>,
    state: &LoanGenerationState,
    generations: &BTreeMap<u32, DropLoanGeneration>,
) -> BTreeSet<ValueRef> {
    let mut roots = BTreeSet::new();
    let mut pending: Vec<VarId> = references.into_iter().collect();
    let mut visited = BTreeSet::new();
    while let Some(reference) = pending.pop() {
        if !visited.insert(reference) {
            continue;
        }
        let Some(active) = state.active.get(&reference) else {
            continue;
        };
        for generation in active.iter().filter_map(|marker| generations.get(marker)) {
            for part in &generation.roots {
                if roots.insert(*part) {
                    pending.push(part.root);
                }
            }
        }
    }
    roots
}

/// The parts every generation active anywhere in `state` lends.
pub fn active_drop_loan_roots(
    state: &LoanGenerationState,
    generations: &BTreeMap<u32, DropLoanGeneration>,
) -> BTreeSet<ValueRef> {
    state
        .active
        .values()
        .flatten()
        .filter_map(|generation| generations.get(generation))
        .flat_map(|generation| generation.roots.iter().copied())
        .collect()
}

/// Whether a shallow read of `ty` aliases owned storage, as drop
/// elaboration judges it.
///
/// It is [`may_alias_owned_storage`] less the trivially
/// register-passable types ([`Declarations::copy_is_identity`]), which
/// own no storage, so upstream loads a `read` of one at call setup.
pub fn aliases_owned_storage(ty: &Ty, declarations: &Declarations) -> bool {
    may_alias_owned_storage(ty) && !declarations.copy_is_identity(ty)
}

/// Whether a value of type `ty` owns its bits.
///
/// It aliases no owned storage and names no origin, so a read of it
/// borrows what it reads for one hop only. A value whose type names an origin (`Pointer[Int, origin_of(x)]`)
/// keeps the storage live while it is, as upstream does.
pub fn owns_bits(ty: Option<&Ty>, declarations: &Declarations) -> bool {
    ty.is_some_and(|ty| {
        !aliases_owned_storage(ty, declarations) && named_storage(Some(ty)).is_empty()
    })
}

/// Whether a value of type `ty` is a pointer whose provenance designates
/// checked storage (a loan-tracked origin), as opposed to an untracked or
/// unsafe-any pointer.
pub fn tracked_pointer(ty: Option<&Ty>) -> bool {
    ty.and_then(Ty::pointer_lit_ref)
        .is_some_and(|reference| reference.origin.pointer_loan_origin().is_some())
}

/// Whether `ty` is a reference of the empty origin (a converted
/// `!kgen.pointer`).
pub fn untracked_reference(ty: Option<&Ty>) -> bool {
    matches!(
        ty.map(Ty::kind),
        Some(TyKind::Ref(handle)) if matches!(handle.origin, Origin::Untracked { .. })
    )
}

/// Whether a read through a reference of type `reference` into a value of
/// type `dest` loads a register-passable value into a register.
///
/// Upstream's `pop.load` loads one: the read is a use of what the
/// reference lends, and its bits carry no loan of it. A `!lit.ref` naming
/// storage (an element's, a `ref` binding's) is no such address: a copy
/// out of it takes the reference, as upstream's `__copyinit__` does, so
/// the storage outlives the copy.
pub fn loads_bits(reference: Option<&Ty>, dest: Option<&Ty>, declarations: &Declarations) -> bool {
    untracked_reference(reference)
        && dest.is_some_and(|ty| {
            declarations.register_passable(ty) && named_storage(Some(ty)).is_empty()
        })
}

/// Whether a reference-or-pointer result of type `dest` names storage
/// an operand of type `operand` carries.
pub fn names_operand_storage(dest: &[NamedStorage], operand: Option<&Ty>) -> bool {
    named_storage(operand)
        .iter()
        .any(|storage| dest.contains(storage))
}

/// The storage identities the origins a value's type names designate: a
/// place's root, an origin parameter, or the receiver's origin, through
/// unions.
pub fn named_storage(ty: Option<&Ty>) -> Vec<NamedStorage> {
    fn flatten(origin: &Origin, out: &mut Vec<NamedStorage>) {
        match origin {
            Origin::Place(place) => out.push(NamedStorage::Root(place.root)),
            Origin::Param(id) | Origin::Of(id) => out.push(NamedStorage::Param(*id)),
            Origin::SelfParam => out.push(NamedStorage::SelfParam),
            Origin::Union(members) => members.iter().for_each(|member| flatten(member, out)),
            Origin::MutCast(inner, _) | Origin::Projected(inner, _) => flatten(inner, out),
            Origin::Static
            | Origin::Untracked { .. }
            | Origin::UnsafeAny { .. }
            | Origin::Unbound => {}
        }
    }
    let mut storage = Vec::new();
    for origin in ty.map_or_else(Vec::new, named_origins) {
        flatten(&origin, &mut storage);
    }
    storage
}

/// One storage identity an origin designates ([`named_storage`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamedStorage {
    Root(OwnerId),
    Param(OriginParamId),
    SelfParam,
}

/// Whether parameter `slot` of `contract` receives its argument by value: a
/// `read` or `var` convention over a trivially register-passable type
/// ([`aliases_owned_storage`]).
pub fn loads(declarations: &Declarations, contract: &ParameterContract, slot: usize) -> bool {
    contract
        .types
        .get(slot)
        .is_some_and(|ty| !aliases_owned_storage(ty, declarations))
        && matches!(
            contract.conventions.get(slot).copied().flatten(),
            None | Some(ArgConvention::Imm | ArgConvention::Var)
        )
}

/// Whether `declaration` takes a receiver of type `receiver` by value: a
/// `read` or `var` `self` of a trivially register-passable type
/// ([`aliases_owned_storage`]).
pub fn receiver_loads(
    declarations: &Declarations,
    declaration: &FunctionDeclaration,
    receiver: Option<&Ty>,
) -> bool {
    declaration.has_receiver
        && matches!(
            declaration.receiver_convention,
            None | Some(ArgConvention::Imm | ArgConvention::Var)
        )
        && receiver.is_some_and(|ty| !aliases_owned_storage(ty, declarations))
}

/// Push each argument of `arguments` that `contract` loads by value.
///
/// Each argument is a register, whether a caller place passes it, and the
/// parameter it binds; it ranks by its parameter slot after `offset`
/// receiver slots. A retained place, a spread pack, and a variadic element
/// are addressed.
pub fn arguments_by_value<K>(
    declarations: &Declarations,
    arguments: impl IntoIterator<Item = (K, bool, ArgumentBinding)>,
    contract: &ParameterContract,
    offset: usize,
    loaded: &mut Vec<(K, usize)>,
) {
    for (register, placed, binding) in arguments {
        if let (false, ArgumentBinding::Slot(slot)) = (placed, binding)
            && loads(declarations, contract, slot)
        {
            loaded.push((register, offset + slot));
        }
    }
}

/// The parts of roots one op consumes through its operand registers, each
/// the part the register's source place reached.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegisterUses {
    /// Parts the op keeps alive through itself: owner provenance, and the
    /// owners of scalars it receives by address.
    pub retained: Vec<ValueRef>,
    /// The owners of scalars the op receives by value, each with the rank of
    /// the operand reading it, in the order the op loads them
    /// (parameter-slot order): each read is a load at call setup, so an
    /// owner whose last use it is dies before the op.
    pub loaded: Vec<(usize, ValueRef)>,
    /// The owned registers it defines, upstream's owned SSA results; none
    /// for a raising op, whose results its raise-edge `if` defines.
    pub defined: Vec<ValueRef>,
    /// The roots of the owned registers it takes ownership of, which their
    /// new owner ends.
    pub ended: Vec<VarId>,
}

impl RegisterUses {
    /// No use at all.
    pub const fn none() -> Self {
        Self {
            retained: Vec::new(),
            loaded: Vec::new(),
            defined: Vec::new(),
            ended: Vec::new(),
        }
    }

    /// An op's uses from the parts it retains and the per-operand parts its
    /// scalar reads borrow: a by-value operand's parts load in rank order,
    /// an addressed one's are retained, and a part also retained is not
    /// loaded.
    pub fn split<K: PartialEq>(
        mut retained: BTreeSet<ValueRef>,
        single_hop: Vec<(K, BTreeSet<ValueRef>)>,
        by_value: impl FnOnce() -> Vec<(K, usize)>,
    ) -> Self {
        let loaded = split_single_hop(&mut retained, single_hop, by_value);
        Self {
            retained: retained.into_iter().collect(),
            loaded,
            ..Self::none()
        }
    }
}

/// Split per-operand single-hop provenance by how the op receives each operand.
///
/// An addressed operand's items join `retained`, and a by-value one's are
/// returned with its load rank, in the order of it, less any also retained.
pub fn split_single_hop<K: PartialEq, T: Ord + Copy>(
    retained: &mut BTreeSet<T>,
    single_hop: Vec<(K, BTreeSet<T>)>,
    by_value: impl FnOnce() -> Vec<(K, usize)>,
) -> Vec<(usize, T)> {
    if single_hop.is_empty() {
        return Vec::new();
    }
    let by_value = by_value();
    let mut ranked = Vec::new();
    for (register, items) in single_hop {
        match by_value.iter().find(|(operand, _)| *operand == register) {
            Some((_, rank)) => ranked.extend(items.into_iter().map(|item| (*rank, item))),
            None => retained.extend(items),
        }
    }
    ranked.sort_by_key(|(rank, _)| *rank);
    let mut loaded: Vec<(usize, T)> = Vec::new();
    for (rank, item) in ranked {
        if !retained.contains(&item) && !loaded.iter().any(|(_, held)| *held == item) {
            loaded.push((rank, item));
        }
    }
    loaded
}

/// One op's transfer of transient owner provenance.
///
/// Its fields do not depend on the state reaching it. The parts it uses are ordinary drop
/// liveness uses at this exact program point. Results inherit operand
/// provenance until a terminal op such as a slot's definition consumes
/// them, allowing `MakeRef -> ReadRef -> Call` to retain an owner through
/// the outer call without extending the source reference's generation to
/// function exit. A read whose value owns its bits ([`Self::owns_bits`])
/// is the exception: its provenance lasts one hop, so the owner outlives a
/// call taking the read by address and dies at setup of one loading it by
/// value.
#[derive(Clone, Debug)]
pub struct RegisterLoanStep<K> {
    /// The operand registers, in operand order.
    pub operands: Vec<K>,
    pub results: Vec<K>,
    /// The slots the op reads, whose active generations' loan roots it
    /// uses ([`active_register_loan_roots`]).
    pub uses: Vec<VarId>,
    /// The parts a handle the op makes retains: its place's part and the
    /// reference it is reached through.
    pub reached: BTreeSet<ValueRef>,
    /// The parts a callee-produced handle result carries.
    pub seeded: BTreeSet<ValueRef>,
    /// Whether the results are fresh values that inherit only `seeded` and
    /// `origin_operands`' provenance: a call-family result is a fresh
    /// independent value, a return running the copy or move lifecycle out
    /// of the callee frame.
    pub call_result: bool,
    /// Whether the op loads a register-passable value through a reference
    /// of the empty origin ([`loads_bits`]).
    pub loads_bits: bool,
    /// The operands whose types name the result's origin, whose provenance
    /// the result inherits, as upstream keeps an origin's memory live while
    /// a value whose type names it is.
    pub origin_operands: Vec<K>,
    /// The parts an aggregate place read's result aliases.
    pub aliased: BTreeSet<ValueRef>,
    /// Whether the op is a `mojito.value_copy` running a copy initializer,
    /// whose result inherits its operand's loans but none of its aliases.
    pub copies: bool,
    /// A scalar read's result register and the parts it borrows for one
    /// hop.
    pub single_hop: Option<(K, BTreeSet<ValueRef>)>,
    /// The result of a scalar read whose value owns its bits
    /// ([`owns_bits`]), which borrows everything its operands and reads
    /// carry for one hop only.
    pub owns_bits: Option<K>,
    /// The slots the op ends by moving them, and the roots of the owned
    /// registers it takes ownership of. An ended slot's storage backs no
    /// register: a by-value scalar already holds its bits, and a handle
    /// into the slot is dead (use after move is the check of moves'
    /// error); an ended register's alias is dead likewise.
    pub ended: Vec<VarId>,
    /// The owned registers among the results, each its own root: a fresh
    /// owned value carries its own root and its operands' variable owners,
    /// never their registers, so its readers keep it, not them, live.
    pub owned: Vec<(K, ValueRef)>,
    /// The first register root: roots below it are variables'.
    pub first_register: VarId,
}

impl<K: Copy + Eq + Hash> RegisterLoanStep<K> {
    /// The parts the op uses whatever its operands carry, under the
    /// generations `generations` reaching it: the active loan roots of the
    /// slots it reads, and the parts its handle retains or its
    /// callee-produced handle seeds.
    pub fn owners(
        &self,
        generations: &LoanGenerationState,
        loan_roots: &BTreeMap<u32, DropLoanGeneration>,
    ) -> BTreeSet<ValueRef> {
        let mut owners =
            active_register_loan_roots(self.uses.iter().copied(), generations, loan_roots);
        owners.extend(self.reached.iter().copied());
        owners.extend(self.seeded.iter().copied());
        owners
    }

    /// The parts the op retains: its own `owners` and its operands'
    /// provenance. Each operand's single-hop parts, which a scalar read
    /// borrows for this one hop, are pushed to `single_hop`.
    pub fn retained(
        &self,
        owners: &BTreeSet<ValueRef>,
        registers: &RegisterLoanState<K>,
        single_hop: &mut Vec<(K, BTreeSet<ValueRef>)>,
    ) -> BTreeSet<ValueRef> {
        let mut retained = owners.clone();
        retained.extend(&self.aliased);
        for operand in &self.operands {
            for map in [&registers.owners, &registers.aliased] {
                retained.extend(map.get(operand).into_iter().flatten());
            }
            if let Some(provenance) = registers.single_hop.get(operand) {
                single_hop.push((*operand, provenance.clone()));
            }
        }
        retained
    }

    /// Advance `registers` past the op, whose `owners` are those
    /// [`Self::owners`] gives.
    pub fn transfer(&self, owners: &BTreeSet<ValueRef>, registers: &mut RegisterLoanState<K>) {
        let inherit = |own: &BTreeSet<ValueRef>, map: &HashMap<K, BTreeSet<ValueRef>>| {
            let mut owners = own.clone();
            for operand in &self.operands {
                owners.extend(map.get(operand).into_iter().flatten());
            }
            owners
        };
        let fresh = self.call_result || self.loads_bits || self.results.is_empty();
        let inherited = if fresh {
            BTreeSet::new()
        } else {
            inherit(owners, &registers.owners)
        };
        let aliased = if fresh || self.copies {
            BTreeSet::new()
        } else {
            inherit(&self.aliased, &registers.aliased)
        };
        if let Some((dest, roots)) = &self.single_hop {
            registers.single_hop.insert(*dest, roots.clone());
        }
        let result_owners = if self.call_result {
            let mut owners = self.seeded.clone();
            for operand in &self.origin_operands {
                for map in [&registers.owners, &registers.aliased] {
                    owners.extend(map.get(operand).into_iter().flatten());
                }
            }
            owners
        } else {
            inherited
        };
        for result in &self.results {
            let owned = self.owned.iter().find(|(register, _)| register == result);
            let aliased: BTreeSet<ValueRef> = aliased
                .iter()
                .filter(|part| owned.is_none() || part.root < self.first_register)
                .copied()
                .collect();
            if aliased.is_empty() {
                registers.aliased.remove(result);
            } else {
                registers.aliased.insert(*result, aliased);
            }
            let owners = match owned {
                Some((_, root)) => {
                    let mut owners: BTreeSet<ValueRef> = result_owners
                        .iter()
                        .filter(|part| part.root < self.first_register)
                        .copied()
                        .collect();
                    owners.insert(*root);
                    owners
                }
                None => result_owners.clone(),
            };
            if self.owns_bits == Some(*result) {
                registers.owners.remove(result);
                if !owners.is_empty() {
                    registers
                        .single_hop
                        .entry(*result)
                        .or_default()
                        .extend(owners);
                }
            } else if owners.is_empty() {
                registers.owners.remove(result);
            } else {
                registers.owners.insert(*result, owners);
            }
        }
        if !self.ended.is_empty() {
            for map in [
                &mut registers.owners,
                &mut registers.single_hop,
                &mut registers.aliased,
            ] {
                for parts in map.values_mut() {
                    parts.retain(|part| !self.ended.contains(&part.root));
                }
                map.retain(|_, roots| !roots.is_empty());
            }
        }
    }

    /// What the op does to owned registers: the ones it defines, none when
    /// it `raises` (its raise-edge `if` defines them), and the registers it
    /// ends.
    pub fn register_effects(&self, raises: bool, set: &ValueSet) -> (Vec<ValueRef>, Vec<VarId>) {
        let defined = if raises {
            Vec::new()
        } else {
            self.owned.iter().map(|(_, root)| *root).collect()
        };
        let ended = self
            .ended
            .iter()
            .copied()
            .filter(|root| set.is_register_root(*root))
            .collect();
        (defined, ended)
    }
}

/// One program point of the drop-facts walk.
#[derive(Clone, Debug)]
pub struct DropFactsState<K> {
    pub generations: LoanGenerationState,
    pub registers: RegisterLoanState<K>,
    /// The tracked slots ended on every path here, upstream's
    /// `unusedMarkDestroyName` facts: an exit's `mark_destroyed` of one is
    /// no use.
    pub ended: BTreeSet<VarId>,
}

impl<K: Eq + Hash> PartialEq for DropFactsState<K> {
    fn eq(&self, other: &Self) -> bool {
        self.generations == other.generations
            && self.registers == other.registers
            && self.ended == other.ended
    }
}

impl<K> Default for DropFactsState<K> {
    fn default() -> Self {
        Self {
            generations: LoanGenerationState::default(),
            registers: RegisterLoanState::default(),
            ended: BTreeSet::new(),
        }
    }
}

impl<K: Copy + Eq + Hash> DropFactsState<K> {
    /// The state where `self` and `other` meet.
    #[must_use]
    pub fn join(&self, other: &Self) -> Self {
        Self {
            generations: join_loan_generation_states(self.generations.clone(), &other.generations),
            registers: self.registers.clone().join(&other.registers),
            ended: self.ended.intersection(&other.ended).copied().collect(),
        }
    }

    /// The state a raise hands its handler: the generations and no
    /// register, as no SSA handle survives into a region entered by raise.
    #[must_use]
    pub fn raise_seed(&self) -> Self {
        Self {
            generations: self.generations.clone(),
            registers: RegisterLoanState::default(),
            ended: self.ended.clone(),
        }
    }

    /// Track the ending of the `exits` slots past an op that defines the
    /// slot `defined` and ends the slots `ended`.
    pub fn track_exits(
        &mut self,
        exits: &[VarId],
        defined: Option<VarId>,
        ended: impl IntoIterator<Item = VarId>,
    ) {
        if exits.is_empty() {
            return;
        }
        if let Some(defined) = defined {
            self.ended.remove(&defined);
        }
        self.ended
            .extend(ended.into_iter().filter(|var| exits.contains(var)));
    }
}
