//! The values drop elaboration tracks, upstream's `ValueSet`: one range of
//! bits per variable, which drop liveness carries, whichever reader lays a
//! body's variables and owned values out.
//!
//! A variable is one bit, except a root whose owned parts the body stores
//! into, a `deinit` parameter, and an initializer's `out self`. That root is
//! laid out as upstream lays out a value: at each struct or tuple level a
//! stored path enters, every field in declaration order gets its own range (a
//! further level where a stored path continues, one bit otherwise), and the
//! level's whole-object bit comes last; every field of a `deinit` parameter
//! or an `out self` enters its first level. A store into a laid-out part then
//! defines that part alone, so the value it replaces dies at its own last use
//! rather than at the store, and a `deinit` parameter's fields die one by
//! one, each at its own last use.
//!
//! An `out self` enters its body with its whole-object bit live and no field
//! built, upstream's `isFullObjectLiveOnEntry`: it dies whole only where all
//! of it does, and otherwise field by field.
//!
//! Every owned register is one bit after the variables', as upstream's
//! `ValueSet::addValue` numbers an owned SSA value: the `k`-th owned
//! register is root `n_vars + k`.
//!
//! One bit past every value's is upstream's sentinel slot: set where a
//! path reaches an exit, so a live set without it is unreached, which a
//! join takes the other side over.
//!
//! The rules here read no op: the dialects' `CheckLifetimes` reads its bodies'
//! stores, roots, and owned values ([`StoredParts`], [`RootRules`]) and lays
//! them out through one [`ValueSet`].

use mojito_checked::declarations::{Declarations, Signature};
use mojito_common::slot::VarId;
use mojito_types::types::{Ty, TyKind};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

use crate::move_lattice::field_needs_drop;
use crate::place::OwnedStep;
use crate::slots::{out_self_slot_of, owned_pack_slot};

/// Every variable's bits, each owned register's, and the layout of each
/// root split into parts.
pub struct ValueSet {
    /// Root `v`'s bits are `starts[v]..starts[v + 1]`; the last start is
    /// the sentinel bit, set where a path reaches an exit.
    starts: Vec<u32>,
    layouts: HashMap<VarId, Level>,
    /// The number of variables: roots from here on are registers.
    vars: VarId,
    /// The number of owned registers.
    registers: u32,
    /// For each register root, one past the highest variable defined or
    /// declared before its definition, upstream's discovery order.
    anchors: Vec<u32>,
    /// An initializer's `out self`, upstream's `isFullObjectLiveOnEntry`.
    receiver: Option<VarId>,
    /// The number of arguments ([`RootRules::arguments`]).
    arguments: VarId,
}

impl ValueSet {
    /// The layout of `vars` variables, split along the parts `parts`
    /// records, and `registers` owned registers, each one bit, whose
    /// anchors ([`Self::rank`]) are `anchors`. A root is split when every
    /// level on the way has fields the declarations list.
    pub fn new(
        vars: usize,
        parts: StoredParts,
        registers: usize,
        anchors: Vec<u32>,
        declarations: &Declarations,
    ) -> Self {
        let StoredParts {
            stored,
            unsplit,
            receiver,
            arguments,
        } = parts;
        let mut starts = Vec::with_capacity(vars + registers + 1);
        let mut layouts = HashMap::new();
        let mut next = 0;
        for var in 0..vars {
            let var = var as VarId;
            starts.push(next);
            let layout = stored
                .get(&var)
                .filter(|_| !unsplit.contains(&var))
                .and_then(|(ty, paths)| {
                    let paths: Vec<&[OwnedStep]> = paths.iter().map(Vec::as_slice).collect();
                    let root = Part {
                        root_ty: ty.clone(),
                        steps: Vec::new(),
                    };
                    let mut bit = next;
                    Level::new(ty, &root, &paths, &mut bit, declarations).map(|level| (level, bit))
                });
            match layout {
                Some((level, end)) => {
                    next = end;
                    layouts.insert(var, level);
                }
                None => next += 1,
            }
        }
        for _ in 0..registers {
            starts.push(next);
            next += 1;
        }
        starts.push(next);
        Self {
            starts,
            layouts,
            vars: vars as VarId,
            registers: registers as u32,
            anchors,
            receiver,
            arguments,
        }
    }

    /// The root of the `index`-th owned register.
    pub const fn register_root(&self, index: usize) -> VarId {
        self.vars + index as VarId
    }

    /// The index among the owned registers of the register whose root
    /// `root` is.
    pub fn root_register(&self, root: VarId) -> Option<usize> {
        root.checked_sub(self.vars)
            .filter(|index| *index < self.registers)
            .map(|index| index as usize)
    }

    /// Whether `root` is an owned register's.
    pub const fn is_register_root(&self, root: VarId) -> bool {
        root >= self.vars
    }

    /// The first register root: roots below it are variables'.
    pub const fn first_register(&self) -> VarId {
        self.vars
    }

    /// Where `root` was discovered: an argument after every other value, an
    /// `out self` the last of them, a variable `v` at `(v + 1, 0)`, and a
    /// register after the variables declared before its definition and before
    /// those declared after it. The deaths at one point go in descending order
    /// of it, as upstream's do.
    pub fn rank(&self, root: VarId) -> (bool, u32, u32) {
        let (declared, register) = match root.checked_sub(self.vars) {
            Some(index) => (
                self.anchors
                    .get(index as usize)
                    .copied()
                    .unwrap_or_default(),
                index + 1,
            ),
            None => (root + 1, 0),
        };
        (root < self.arguments, declared, register)
    }

    /// Mark `live` as reached by a path to an exit, as upstream's
    /// `checkTerminatorOp` sets slot 0 at a `return` or a raise.
    pub fn mark_reached(&self, live: &mut DenseSet) {
        live.insert(self.reached());
    }

    /// Whether a path to an exit reaches `live` ([`Self::mark_reached`]).
    pub fn is_reached(&self, live: &DenseSet) -> bool {
        live.contains(self.reached())
    }

    /// Whether `bit` is a variable's, not the sentinel.
    pub fn is_value_bit(&self, bit: u32) -> bool {
        bit < self.reached()
    }

    /// The bits of variable `v`.
    pub fn range(&self, v: VarId) -> Range<u32> {
        let v = v as usize;
        match (self.starts.get(v), self.starts.get(v + 1)) {
            (Some(start), Some(end)) => *start..*end,
            _ => 0..0,
        }
    }

    /// The variable bit `bit` belongs to.
    pub fn owner(&self, bit: u32) -> VarId {
        (self.starts.partition_point(|start| *start <= bit) - 1) as VarId
    }

    /// Whether `v` is laid out in parts.
    pub fn is_split(&self, v: VarId) -> bool {
        self.layouts.contains_key(&v)
    }

    /// Whether any bit of `v` is in `live`.
    pub fn any_live(&self, live: &DenseSet, v: VarId) -> bool {
        self.range(v).any(|bit| live.contains(bit))
    }

    /// Add every bit of `v` to `live`.
    pub fn mark_all(&self, live: &mut DenseSet, v: VarId) {
        live.extend(self.range(v));
    }

    /// Remove every bit of `v` from `live`.
    pub fn clear_all(&self, live: &mut DenseSet, v: VarId) {
        for bit in self.range(v) {
            live.remove(bit);
        }
    }

    /// The whole of variable `v`.
    pub fn whole(&self, v: VarId) -> ValueRef {
        let bits = self.range(v);
        ValueRef {
            root: v,
            start: bits.start,
            end: bits.end,
        }
    }

    /// The part the leading owned `steps` into `root` reach, upstream's
    /// `getValueRefsForAccess`: the deepest laid-out part they name, the
    /// whole root when it is not laid out or the first step names no
    /// field.
    pub fn reach(&self, root: VarId, steps: impl Iterator<Item = OwnedStep>) -> ValueRef {
        let Some(level) = self.layouts.get(&root) else {
            return self.whole(root);
        };
        let bits = level.reached(steps);
        ValueRef {
            root,
            start: bits.start,
            end: bits.end,
        }
    }

    /// The bits a use of `part` makes live in `live`, as upstream's
    /// `scheduleNeededDtors` marks them: the walk drills into a level only
    /// while the level's whole-object bit is live, so the last use of any
    /// part of a value that dies whole marks it whole
    /// (`computeAccessPathForMaxUnconsumedField`).
    pub fn ref_bits(&self, live: &DenseSet, part: ValueRef) -> Range<u32> {
        match self.layouts.get(&part.root) {
            Some(level) => level.used(live, part.bits()),
            None => self.range(part.root),
        }
    }

    /// Make a use of `part` live ([`Self::ref_bits`]); returns the range
    /// marked.
    pub fn mark_ref(&self, live: &mut DenseSet, part: ValueRef) -> Range<u32> {
        let marked = self.ref_bits(live, part);
        live.extend(marked.clone());
        marked
    }

    /// Make the whole-object bit of `v` live alone, upstream's
    /// `memMarkDestroyed`: a later use of a part then drills to that part.
    /// An unsplit `v` is its one bit.
    pub fn mark_whole_bit(&self, live: &mut DenseSet, v: VarId) {
        match self.layouts.get(&v) {
            Some(level) => {
                live.insert(level.whole_bit());
            }
            None => self.mark_all(live, v),
        }
    }

    /// Remove the whole-object bit of a `v` split in parts from `live` where
    /// no part of it is live.
    pub fn clear_lone_whole_bit(&self, live: &mut DenseSet, v: VarId) {
        if let Some(level) = self.layouts.get(&v) {
            let whole = level.whole_bit();
            let mut parts = self.range(v).filter(|bit| *bit != whole).peekable();
            if parts.peek().is_some() && !parts.any(|bit| live.contains(bit)) {
                live.remove(whole);
            }
        }
    }

    /// The bits of the laid-out part of `root` at exactly `path`.
    pub fn part(&self, root: VarId, path: &[OwnedStep]) -> Option<Range<u32>> {
        self.layouts.get(&root)?.part(path)
    }

    /// The join of two live sets, upstream's `unifyConsumedSets`: the
    /// reached side when the other is unreached, else their union, except
    /// that a root whose whole-object bit is live on one side only, with any
    /// of its bits live, is live whole, so the side that does not keep it
    /// destroys it whole and the other side destroys the parts it redefines.
    /// An `out self` is only united: a side raising demands nothing of it,
    /// and the other may read it partly built.
    pub fn unify(&self, state: &mut DenseSet, other: &DenseSet) {
        if !other.contains(self.reached()) {
            return;
        }
        if !state.contains(self.reached()) {
            state.clone_from(other);
            return;
        }
        let whole: Vec<Range<u32>> = self
            .layouts
            .iter()
            .filter(|(root, level)| {
                self.receiver != Some(**root)
                    && !(state.contains(level.whole) && other.contains(level.whole))
                    && level
                        .range()
                        .any(|bit| state.contains(bit) || other.contains(bit))
            })
            .map(|(_, level)| level.range())
            .collect();
        state.union(other);
        for range in whole {
            state.extend(range);
        }
    }

    /// The deaths of `root` whose bits in `dying` die here, as
    /// `destroyValueIfNeeded` destroys them: the whole value when its
    /// whole-object bit dies (only when `whole` admits it, and for an
    /// `out self` only when every field dies with it), and otherwise each dying
    /// part, in declaration order, parts whose destruction runs no code
    /// skipped.
    pub fn deaths(&self, root: VarId, dying: &DenseSet, whole: bool, out: &mut Vec<ValueDeath>) {
        match self.layouts.get(&root) {
            Some(level) if self.dies_whole(root, level, dying) => {
                if whole {
                    out.push(self.death(root));
                }
            }
            Some(level) => level.part_deaths(&self.death(root), dying, out),
            None => {
                if whole && self.range(root).any(|bit| dying.contains(bit)) {
                    out.push(self.death(root));
                }
            }
        }
    }

    /// The part of `root` missing where the level holding it dies whole, its
    /// bits in `dying` dying: what `destroyValueIfNeeded` diagnoses, since no
    /// destructor runs on a value missing a part.
    pub fn hole(&self, root: VarId, dying: &DenseSet) -> Option<Vec<OwnedStep>> {
        let level = self.layouts.get(&root)?;
        if self.dies_whole(root, level, dying) {
            level.first_missing(dying)
        } else {
            level.field_hole(dying)
        }
    }

    /// The path of the laid-out part of `root` whose bits are `bits`.
    pub fn path(&self, root: VarId, bits: &Range<u32>) -> Option<Vec<OwnedStep>> {
        self.layouts.get(&root)?.path(bits)
    }

    /// Whether `root`, laid out as `level`, dies whole where the bits `dying`
    /// die.
    fn dies_whole(&self, root: VarId, level: &Level, dying: &DenseSet) -> bool {
        dying.contains(level.whole)
            && (self.receiver != Some(root) || level.range().all(|bit| dying.contains(bit)))
    }

    /// The death of `root` whole.
    fn death(&self, root: VarId) -> ValueDeath {
        ValueDeath {
            root,
            bits: self.range(root),
            part: None,
            register: self.root_register(root),
            rank: self.rank(root),
        }
    }

    /// The sentinel bit: set in a live set a path to an exit reaches.
    fn reached(&self) -> u32 {
        self.starts.last().copied().unwrap_or_default()
    }
}

/// The owned parts a body stores into, and for the check of holes those it
/// moves out, by root, which [`ValueSet::new`] splits its roots along.
#[derive(Default)]
pub struct StoredParts {
    stored: BTreeMap<VarId, (Ty, Vec<Vec<OwnedStep>>)>,
    /// The roots a store names with no known root type, left whole.
    unsplit: BTreeSet<VarId>,
    /// An initializer's `out self`.
    receiver: Option<VarId>,
    /// The number of arguments ([`RootRules::arguments`]).
    arguments: VarId,
}

impl StoredParts {
    /// No stored part yet, of the body `rules` describes.
    pub fn new(rules: &RootRules<'_>) -> Self {
        Self {
            receiver: rules.receiver,
            arguments: rules.arguments(),
            ..Self::default()
        }
    }

    /// Split `var`, a `deinit` parameter or an `out self` of type `ty`, along
    /// each of its fields, when the declarations list them.
    pub fn fielded(&mut self, var: VarId, ty: &Ty, declarations: &Declarations) {
        if let Some(fields) = level_fields(ty, declarations) {
            let paths = fields.into_iter().map(|(step, _)| vec![step]).collect();
            self.stored.insert(var, (ty.clone(), paths));
        }
    }

    /// A store of a value needing destruction ([`holds_droppable`]) into
    /// the owned part at `path` of `root`, whose type is `root_ty`; a root
    /// of no known type stays whole.
    pub fn stored(&mut self, root: VarId, root_ty: Option<&Ty>, path: Vec<OwnedStep>) {
        let Some(root_ty) = root_ty else {
            self.unsplit.insert(root);
            return;
        };
        self.stored
            .entry(root)
            .or_insert_with(|| (root_ty.clone(), Vec::new()))
            .1
            .push(path);
    }
}

/// Which roots of one body [`ValueSet::new`] may split, as its signature
/// and its slots' names say.
pub struct RootRules<'a> {
    /// An initializer's `out self` ([`out_self_slot_of`]).
    receiver: Option<VarId>,
    /// The owned variadic pack ([`owned_pack_slot`]).
    pack: Option<VarId>,
    params: usize,
    names: &'a [String],
    signature: Signature<'a>,
}

impl<'a> RootRules<'a> {
    /// The rules of the body `symbol`, whose first `params` slots of those
    /// named `names` are its parameters.
    pub fn new(
        symbol: &str,
        params: usize,
        names: &'a [String],
        declarations: &'a Declarations,
    ) -> Self {
        let signature = declarations.signature(symbol);
        Self {
            receiver: out_self_slot_of(symbol, params, names, declarations),
            pack: signature.declaration().and_then(owned_pack_slot),
            params,
            names,
            signature,
        }
    }

    /// Whether a store into an owned part of `v` splits it: no owned pack, and
    /// an initializer's `out self`, a droppable root ([`droppable_root`]), or
    /// a `mut` or `ref` parameter.
    pub fn splittable(&self, v: VarId) -> bool {
        Some(v) != self.pack
            && (Some(v) == self.receiver
                || droppable_root(self.params, self.names, self.signature, v)
                || (self.parameter(v) && self.signature.is_ref(v as usize)))
    }

    /// Whether `v` is split along each of its fields: a `deinit` parameter,
    /// or an initializer's `out self`.
    pub fn fielded(&self, v: VarId) -> bool {
        Some(v) == self.receiver || (self.parameter(v) && self.signature.is_deinit(v as usize))
    }

    /// How many leading variables are the function's arguments, an `out self`
    /// returned by value the last of them: upstream discovers every argument
    /// after the values of the body.
    fn arguments(&self) -> VarId {
        let params = self.params as VarId;
        self.receiver.map_or(params, |slot| params.max(slot + 1))
    }

    const fn parameter(&self, v: VarId) -> bool {
        (v as usize) < self.params
    }
}

/// A reference to bits of one variable, upstream's `ValueRef`: the whole
/// variable ([`ValueSet::whole`]) or one laid-out part of it
/// ([`ValueSet::reach`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ValueRef {
    pub root: VarId,
    start: u32,
    end: u32,
}

impl ValueRef {
    /// Its bits.
    pub const fn bits(self) -> Range<u32> {
        self.start..self.end
    }

    /// Whether any of its bits is in `bits`.
    pub const fn overlaps(self, bits: &Range<u32>) -> bool {
        overlap(&self.bits(), bits)
    }
}

/// The owned part of a root a death destroys: the root's type and each
/// step of the path to the part, with the type it reaches.
#[derive(Clone, Debug)]
pub struct Part {
    pub root_ty: Ty,
    pub steps: Vec<(OwnedStep, Ty)>,
}

/// One destruction drop elaboration places: a variable whole, one owned
/// part of it, or an owned register.
#[derive(Clone, Debug)]
pub struct ValueDeath {
    pub root: VarId,
    /// Its bits: the variable's, or the part's, whose first bit orders a
    /// root's parts as their fields are declared.
    bits: Range<u32>,
    /// The part, when it is one.
    pub part: Option<Part>,
    /// The owned register's index, when the root is an owned register's.
    pub register: Option<usize>,
    /// Its place among the deaths at one point ([`ValueSet::rank`]).
    rank: (bool, u32, u32),
}

impl ValueDeath {
    /// Its bits.
    pub fn bits(&self) -> Range<u32> {
        self.bits.clone()
    }

    /// The sort key of drop order: reverse discovery order
    /// ([`ValueSet::rank`]), a root's parts in field order.
    pub const fn order(&self) -> (std::cmp::Reverse<(bool, u32, u32)>, u32) {
        (std::cmp::Reverse(self.rank), self.bits.start)
    }
}

/// A set of small dense indices (variables or registers) as a bit vector,
/// growing to the largest member: the liveness sets the drop analyses update
/// at every instruction.
#[derive(Clone, Default)]
pub struct DenseSet(Vec<u64>);

impl DenseSet {
    /// Add `index`; whether it was absent.
    pub fn insert(&mut self, index: u32) -> bool {
        let (word, bit) = Self::position(index);
        if word >= self.0.len() {
            self.0.resize(word + 1, 0);
        }
        let absent = self.0[word] & bit == 0;
        self.0[word] |= bit;
        absent
    }

    /// Remove `index`; whether it was present.
    pub fn remove(&mut self, index: u32) -> bool {
        let (word, bit) = Self::position(index);
        self.0.get_mut(word).is_some_and(|word| {
            let present = *word & bit != 0;
            *word &= !bit;
            present
        })
    }

    pub fn contains(&self, index: u32) -> bool {
        let (word, bit) = Self::position(index);
        self.0.get(word).is_some_and(|word| word & bit != 0)
    }

    /// Add every member of `other`.
    pub fn union(&mut self, other: &Self) {
        if other.0.len() > self.0.len() {
            self.0.resize(other.0.len(), 0);
        }
        for (word, other) in self.0.iter_mut().zip(&other.0) {
            *word |= other;
        }
    }

    /// The members in increasing order.
    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        self.0.iter().enumerate().flat_map(|(word, bits)| {
            let base = word as u32 * 64;
            (0..64)
                .filter(move |bit| bits & (1 << bit) != 0)
                .map(move |bit| base + bit)
        })
    }

    const fn position(index: u32) -> (usize, u64) {
        ((index / 64) as usize, 1 << (index % 64))
    }
}

impl PartialEq for DenseSet {
    /// Equal members, whatever trailing empty words either holds.
    fn eq(&self, other: &Self) -> bool {
        let (short, long) = if self.0.len() <= other.0.len() {
            (&self.0, &other.0)
        } else {
            (&other.0, &self.0)
        };
        short == &long[..short.len()] && long[short.len()..].iter().all(|word| *word == 0)
    }
}

impl Eq for DenseSet {}

impl FromIterator<u32> for DenseSet {
    fn from_iter<I: IntoIterator<Item = u32>>(members: I) -> Self {
        let mut set = Self::default();
        set.extend(members);
        set
    }
}

impl Extend<u32> for DenseSet {
    fn extend<I: IntoIterator<Item = u32>>(&mut self, members: I) {
        for member in members {
            self.insert(member);
        }
    }
}

/// Whether the value of a place typed `ty` needs destroying as a part of
/// its root: no reference, and a type whose destruction does work.
pub fn holds_droppable(ty: &Ty) -> bool {
    !matches!(ty.kind(), TyKind::Ref(_)) && field_needs_drop(ty)
}

/// Whether this body drops the value in variable `v`.
///
/// The body's first `params` slots, of those named `names`, are its
/// parameters, and `signature` is its. Locals are always dropped; a
/// consuming `var` or `deinit` parameter — receiver included — is, at its
/// last use in the body (Mojo destroys an unused `deinit self`'s fields at
/// the callee's entry); a borrowed parameter or a non-parameter `self`
/// never is (the caller owns a borrow; `self` is written back / would
/// recurse).
pub fn droppable_root(params: usize, names: &[String], signature: Signature, v: VarId) -> bool {
    let vi = v as usize;
    if vi < params {
        // A consuming `var` parameter is destroyed here; a `deinit` parameter
        // is *consumed* here (its teardown is rewritten to `ConsumeVar`).
        return signature.is_owned(vi) || signature.is_deinit(vi);
    }
    // A `self` outside the leading parameter range (generated/specialized
    // method CFGs whose stable binding slot is not leading) is caller-owned:
    // classifying such a receiver as a local makes drop elaboration
    // recursively destroy borrowed fields (and, for pointer-backed
    // collections, free the caller's allocation).
    names.get(vi).is_none_or(|name| name != "self")
}

/// The path `path` below `step`.
fn below(step: &OwnedStep, path: Vec<OwnedStep>) -> Vec<OwnedStep> {
    std::iter::once(step.clone()).chain(path).collect()
}

/// Whether two ranges of bits share one.
pub const fn overlap(a: &Range<u32>, b: &Range<u32>) -> bool {
    a.start < b.end && b.start < a.end
}

/// One struct or tuple level of a split root: its fields' ranges in
/// declaration order, then its whole-object bit.
struct Level {
    start: u32,
    fields: Vec<Field>,
    /// The whole-object bit.
    whole: u32,
}

/// One field of a [`Level`]: its step, its typed path, and its bits.
struct Field {
    step: OwnedStep,
    part: Part,
    /// Whether destroying it runs no code, so no drop of it is placed.
    trivial: bool,
    node: Node,
}

enum Node {
    Leaf(u32),
    Level(Level),
}

impl Level {
    /// The level of a value of type `ty` at `part`, laid out along `paths`
    /// from bit `*next` on; `None` when a level's fields are unknown or a
    /// path names no field.
    fn new(
        ty: &Ty,
        part: &Part,
        paths: &[&[OwnedStep]],
        next: &mut u32,
        declarations: &Declarations,
    ) -> Option<Self> {
        let fields = level_fields(ty, declarations)?;
        if paths
            .iter()
            .any(|path| !fields.iter().any(|(step, _)| path.first() == Some(step)))
        {
            return None;
        }
        let start = *next;
        let mut laid = Vec::with_capacity(fields.len());
        for (step, field_ty) in fields {
            let mut field_part = part.clone();
            field_part.steps.push((step.clone(), field_ty.clone()));
            let rest: Vec<&[OwnedStep]> = paths
                .iter()
                .filter(|path| path.first() == Some(&step) && path.len() > 1)
                .map(|path| &path[1..])
                .collect();
            let node = if rest.is_empty() {
                *next += 1;
                Node::Leaf(*next - 1)
            } else {
                Node::Level(Self::new(
                    &field_ty,
                    &field_part,
                    &rest,
                    next,
                    declarations,
                )?)
            };
            laid.push(Field {
                step,
                trivial: !field_needs_drop(&field_ty),
                part: field_part,
                node,
            });
        }
        *next += 1;
        Some(Self {
            start,
            fields: laid,
            whole: *next - 1,
        })
    }

    const fn whole_bit(&self) -> u32 {
        self.whole
    }

    const fn range(&self) -> Range<u32> {
        self.start..self.whole + 1
    }

    fn field(&self, step: &OwnedStep) -> Option<&Field> {
        self.fields.iter().find(|field| &field.step == step)
    }

    /// The range a use of the part whose bits are `part` marks
    /// ([`ValueSet::ref_bits`]).
    fn used(&self, live: &DenseSet, part: Range<u32>) -> Range<u32> {
        if part == self.range() || !live.contains(self.whole) {
            return self.range();
        }
        let field = self.fields.iter().find(|field| match &field.node {
            Node::Leaf(bit) => part.start == *bit,
            Node::Level(level) => level.range().contains(&part.start),
        });
        match field.map(|field| &field.node) {
            Some(Node::Leaf(bit)) => *bit..*bit + 1,
            Some(Node::Level(level)) => level.used(live, part),
            None => self.range(),
        }
    }

    /// The bits of the deepest part `steps` reach: a leaf ends the walk, and
    /// a step that names no field stops it at the level it would enter.
    fn reached(&self, mut steps: impl Iterator<Item = OwnedStep>) -> Range<u32> {
        let Some(step) = steps.next() else {
            return self.range();
        };
        match self.field(&step).map(|field| &field.node) {
            Some(Node::Leaf(bit)) => *bit..*bit + 1,
            Some(Node::Level(level)) => level.reached(steps),
            None => self.range(),
        }
    }

    /// The bits of the part at exactly `path`.
    fn part(&self, path: &[OwnedStep]) -> Option<Range<u32>> {
        let (step, rest) = path.split_first()?;
        match (&self.field(step)?.node, rest) {
            (Node::Leaf(bit), []) => Some(*bit..*bit + 1),
            (Node::Level(level), []) => Some(level.range()),
            (Node::Level(level), rest) => level.part(rest),
            (Node::Leaf(_), _) => None,
        }
    }

    /// The hole [`ValueSet::hole`] finds in this level or one below it.
    fn hole(&self, dying: &DenseSet) -> Option<Vec<OwnedStep>> {
        if dying.contains(self.whole) {
            return self.first_missing(dying);
        }
        self.field_hole(dying)
    }

    /// The hole [`ValueSet::hole`] finds in a level below this one.
    fn field_hole(&self, dying: &DenseSet) -> Option<Vec<OwnedStep>> {
        self.fields.iter().find_map(|field| match &field.node {
            Node::Level(level) => Some(below(&field.step, level.hole(dying)?)),
            Node::Leaf(_) => None,
        })
    }

    /// The path of the first and largest part of this level none of which is
    /// in `dying`.
    fn first_missing(&self, dying: &DenseSet) -> Option<Vec<OwnedStep>> {
        self.fields.iter().find_map(|field| match &field.node {
            Node::Leaf(bit) => (!dying.contains(*bit)).then(|| vec![field.step.clone()]),
            Node::Level(level) if !level.range().any(|bit| dying.contains(bit)) => {
                Some(vec![field.step.clone()])
            }
            Node::Level(level) => Some(below(&field.step, level.first_missing(dying)?)),
        })
    }

    /// The path of the part whose bits are `bits`.
    fn path(&self, bits: &Range<u32>) -> Option<Vec<OwnedStep>> {
        self.fields.iter().find_map(|field| match &field.node {
            Node::Leaf(bit) => (*bits == (*bit..*bit + 1)).then(|| vec![field.step.clone()]),
            Node::Level(level) if level.range() == *bits => Some(vec![field.step.clone()]),
            Node::Level(level) => Some(below(&field.step, level.path(bits)?)),
        })
    }

    /// The deaths of the dying parts under this level, whose whole-object bit
    /// does not die, of the root whose own death is `whole`.
    fn part_deaths(&self, whole: &ValueDeath, dying: &DenseSet, out: &mut Vec<ValueDeath>) {
        for field in &self.fields {
            let death = || ValueDeath {
                bits: match &field.node {
                    Node::Leaf(bit) => *bit..*bit + 1,
                    Node::Level(level) => level.range(),
                },
                part: Some(field.part.clone()),
                ..whole.clone()
            };
            match &field.node {
                Node::Leaf(bit) => {
                    if dying.contains(*bit) && !field.trivial {
                        out.push(death());
                    }
                }
                Node::Level(level) if dying.contains(level.whole) => {
                    if !field.trivial {
                        out.push(death());
                    }
                }
                Node::Level(level) => level.part_deaths(whole, dying, out),
            }
        }
    }
}

/// The fields of a value of type `ty` in declaration order, each with its
/// step and its type: a tuple's elements, or a struct's fields
/// (`Declarations::field_types`, or the declared ones of a struct's own
/// `Self`), the public `Tuple`'s `storage` included.
fn level_fields(ty: &Ty, declarations: &Declarations) -> Option<Vec<(OwnedStep, Ty)>> {
    if let TyKind::Tuple(items) = ty.kind() {
        return Some(
            items
                .iter()
                .enumerate()
                .map(|(index, item)| (OwnedStep::Element(index), item.clone()))
                .collect(),
        );
    }
    // A struct named without arguments in its own body is its `Self`, whose
    // fields are the declared ones, over its own parameters.
    let declared = || match ty.kind() {
        struct_ty
            if let Some((name, arguments)) = struct_ty.as_non_simd_struct()
                && arguments.is_empty() =>
        {
            declarations
                .structure(name)
                .map(|structure| std::borrow::Cow::Borrowed(structure.fields.as_slice()))
        }
        _ => None,
    };
    Some(
        declarations
            .field_types(ty)
            .or_else(declared)?
            .iter()
            .map(|(name, field_ty)| (OwnedStep::Field(name.clone()), field_ty.clone()))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_types::symbol_ref::SymbolRef;

    fn tuple(items: Vec<Ty>) -> Ty {
        Ty::new(TyKind::Tuple(items))
    }

    fn droppable() -> Ty {
        Ty::new(TyKind::Struct(SymbolRef::new("D"), Vec::new()))
    }

    fn element(index: usize) -> OwnedStep {
        OwnedStep::Element(index)
    }

    fn steps(path: &[usize]) -> impl Iterator<Item = OwnedStep> + '_ {
        path.iter().copied().map(element)
    }

    /// A body storing into `paths` of variable 0, of type `root`, beside an
    /// untouched variable 1.
    fn values(root: &Ty, paths: &[&[usize]]) -> ValueSet {
        let mut parts = StoredParts::default();
        for path in paths.iter().filter(|path| !path.is_empty()) {
            parts.stored(0, Some(root), steps(path).collect());
        }
        ValueSet::new(2, parts, 0, Vec::new(), &Declarations::default())
    }

    #[test]
    fn a_stored_element_gets_its_own_bit_before_the_whole_object_bit() {
        let pair = tuple(vec![droppable(), droppable()]);
        let values = values(&pair, &[&[0]]);
        assert!(values.is_split(0));
        assert_eq!(values.range(0), 0..3);
        assert_eq!(values.part(0, &[element(0)]), Some(0..1));
        assert_eq!(values.part(0, &[element(1)]), Some(1..2));
        assert_eq!(values.range(1), 3..4);
        assert_eq!(values.owner(2), 0);
        assert_eq!(values.owner(3), 1);
    }

    #[test]
    fn a_nested_store_lays_out_each_level_it_enters() {
        let inner = tuple(vec![droppable(), droppable()]);
        let outer = tuple(vec![inner, droppable()]);
        let values = values(&outer, &[&[0, 1]]);
        assert_eq!(values.range(0), 0..5);
        assert_eq!(values.part(0, &[element(0)]), Some(0..3));
        assert_eq!(values.part(0, &[element(0), element(1)]), Some(1..2));
        assert_eq!(values.part(0, &[element(1)]), Some(3..4));
    }

    #[test]
    fn a_use_drills_into_a_level_only_while_its_whole_object_bit_is_live() {
        let pair = tuple(vec![droppable(), droppable()]);
        let values = values(&pair, &[&[0]]);
        let mut live = DenseSet::default();
        let second = values.reach(0, steps(&[1]));
        assert_eq!(values.mark_ref(&mut live, second), 0..3);
        live.remove(0);
        let first = values.reach(0, steps(&[0]));
        assert_eq!(values.mark_ref(&mut live, first), 0..1);
    }

    #[test]
    fn an_access_reaches_the_deepest_laid_out_part() {
        let inner = tuple(vec![droppable(), droppable()]);
        let outer = tuple(vec![inner, droppable()]);
        let values = values(&outer, &[&[0, 1]]);
        assert_eq!(values.reach(0, steps(&[0, 1])).bits(), 1..2);
        assert_eq!(values.reach(0, steps(&[0])).bits(), 0..3);
        assert_eq!(values.reach(0, steps(&[1])).bits(), 3..4);
        assert_eq!(values.reach(0, steps(&[])), values.whole(0));
    }

    #[test]
    fn an_access_past_a_leaf_stops_at_the_leaf() {
        let inner = tuple(vec![droppable(), droppable()]);
        let outer = tuple(vec![inner, droppable()]);
        let values = values(&outer, &[&[1]]);
        assert_eq!(values.reach(0, steps(&[0, 1])).bits(), 0..1);
    }

    #[test]
    fn a_part_under_a_dead_whole_object_bit_marks_its_level() {
        let inner = tuple(vec![droppable(), droppable()]);
        let outer = tuple(vec![inner, droppable()]);
        let values = values(&outer, &[&[0, 1]]);
        let part = values.reach(0, steps(&[0, 1]));
        let mut live: DenseSet = std::iter::once(4).collect();
        assert_eq!(values.mark_ref(&mut live, part), 0..3);
        let mut live: DenseSet = [2, 4].into_iter().collect();
        assert_eq!(values.mark_ref(&mut live, part), 1..2);
    }

    #[test]
    fn a_part_dies_alone_under_a_live_whole_object_bit() {
        let pair = tuple(vec![droppable(), droppable()]);
        let values = values(&pair, &[&[0]]);
        let dying: DenseSet = std::iter::once(0).collect();
        let mut deaths = Vec::new();
        values.deaths(0, &dying, true, &mut deaths);
        assert!(matches!(
            deaths.as_slice(),
            [ValueDeath { root: 0, part: Some(part), .. }] if part.steps.len() == 1
        ));
        let mut deaths = Vec::new();
        values.deaths(0, &[0, 1, 2].into_iter().collect(), true, &mut deaths);
        assert!(matches!(
            deaths.as_slice(),
            [ValueDeath {
                root: 0,
                part: None,
                ..
            }]
        ));
    }

    #[test]
    fn unify_makes_a_level_live_whole_where_one_side_drops_it() {
        let pair = tuple(vec![droppable(), droppable()]);
        let values = values(&pair, &[&[0]]);
        let mut state: DenseSet = [1, 2, 4].into_iter().collect();
        values.unify(&mut state, &std::iter::once(4).collect());
        assert!(state == [0, 1, 2, 4].into_iter().collect());
    }

    #[test]
    fn unify_takes_the_reached_side_over_an_unreached_one() {
        let pair = tuple(vec![droppable(), droppable()]);
        let values = values(&pair, &[&[0]]);
        let reached: DenseSet = [1, 2, 4].into_iter().collect();
        let mut state = reached.clone();
        values.unify(&mut state, &DenseSet::default());
        assert!(state == reached);
        let mut state = DenseSet::default();
        values.unify(&mut state, &reached);
        assert!(state == reached);
    }

    #[test]
    fn a_whole_object_bit_live_alone_is_cleared() {
        let pair = tuple(vec![droppable(), droppable()]);
        let values = values(&pair, &[&[0]]);
        let mut live: DenseSet = std::iter::once(2).collect();
        values.clear_lone_whole_bit(&mut live, 0);
        assert!(!values.any_live(&live, 0));
        let mut live: DenseSet = [1, 2].into_iter().collect();
        values.clear_lone_whole_bit(&mut live, 0);
        assert!(live == [1, 2].into_iter().collect());
        let mut live: DenseSet = std::iter::once(3).collect();
        values.clear_lone_whole_bit(&mut live, 1);
        assert!(values.any_live(&live, 1));
    }

    #[test]
    fn a_receiver_dies_whole_only_with_every_field() {
        let pair = tuple(vec![droppable(), droppable()]);
        let mut values = values(&pair, &[&[0]]);
        let parts = |values: &ValueSet, dying: &[u32]| {
            let mut deaths = Vec::new();
            values.deaths(0, &dying.iter().copied().collect(), true, &mut deaths);
            deaths.iter().map(|death| death.part.is_some()).collect()
        };
        let whole: Vec<bool> = parts(&values, &[1, 2]);
        assert_eq!(whole, [false]);
        values.receiver = Some(0);
        let split: Vec<bool> = parts(&values, &[1, 2]);
        assert_eq!(split, [true]);
        let whole: Vec<bool> = parts(&values, &[0, 1, 2]);
        assert_eq!(whole, [false]);
    }

    #[test]
    fn arguments_are_discovered_after_locals() {
        let pair = tuple(vec![droppable(), droppable()]);
        let mut values = values(&pair, &[]);
        assert!(values.rank(0) < values.rank(1));
        values.arguments = 1;
        assert!(values.rank(0) > values.rank(1));
    }

    #[test]
    fn a_root_with_no_stored_part_is_one_bit() {
        let pair = tuple(vec![droppable(), droppable()]);
        let values = values(&pair, &[]);
        assert!(!values.is_split(0));
        assert_eq!(values.range(0), 0..1);
    }

    #[test]
    fn self_is_never_droppable_even_when_its_stable_slot_is_not_leading() {
        let names: Vec<String> = vec!["argument".into(), "self".into(), "local".into()];
        assert!(!droppable_root(1, &names, Signature::undeclared(), 1));
        assert!(droppable_root(1, &names, Signature::undeclared(), 2));
    }

    #[test]
    fn consuming_receivers_are_droppable_roots_of_the_callee() {
        use mojito_ast::ast::ArgConvention;
        use mojito_checked::declaration::FunctionDeclaration;
        let names: Vec<String> = vec!["self".into(), "other".into(), "local".into()];
        let mut declaration =
            FunctionDeclaration::positional("f", [("other".to_string(), Ty::int())], Ty::none());
        declaration.has_receiver = true;
        declaration.receiver_convention = Some(ArgConvention::Deinit);
        let droppable = |declaration: &FunctionDeclaration, slot| {
            droppable_root(2, &names, Signature::of(Some(declaration)), slot)
        };
        assert!(droppable(&declaration, 0));
        assert!(!droppable(&declaration, 1));

        declaration.receiver_convention = None;
        assert!(!droppable(&declaration, 0));
        declaration.receiver_convention = Some(ArgConvention::Var);
        assert!(droppable(&declaration, 0));
    }
}
