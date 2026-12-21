//! MIR's reading of the values drop elaboration tracks: the layout of a
//! body's variables and owned registers ([`mojito_mir::mir::value_set`],
//! upstream's `ValueSet`), keyed by MIR's places, registers, and
//! instructions, which drop liveness ([`elaborate_drops`]) carries.
//!
//! The owned registers are [`mojito_mir::mir::RegisterEnds`]'s, in
//! register order.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_mir::mir::OwnedStep;
use mojito_mir::mir::value_set::{RootRules, StoredParts, ValueDeath, ValueSet, holds_droppable};
use std::ops::Deref;

pub(super) use mojito_mir::mir::value_set::{ValueRef, overlap};

/// The layout of a MIR body's variables and owned registers
/// ([`ValueSet`]), with the registers, places, and handles drop
/// elaboration reads it by.
pub(super) struct DropValues {
    set: ValueSet,
    /// The owned registers, in root order.
    registers: Vec<Reg>,
    /// Each owned register's root.
    register_roots: HashMap<u32, VarId>,
    /// The parameters a whole write through their own reference redefines
    /// ([`rewritten_parameters`]), each with the place those writes name.
    rewritten: HashMap<VarId, MirPlace>,
    /// The handle each of those writes goes through, by register, beside
    /// its parameter.
    write_handles: HashMap<u32, VarId>,
}

impl Deref for DropValues {
    type Target = ValueSet;

    fn deref(&self) -> &ValueSet {
        &self.set
    }
}

impl DropValues {
    /// The layout of `f`'s variables and its `owned` registers: a root
    /// `rules` splits is split along the owned parts its body stores a
    /// value that needs destroying into, and a `deinit` parameter along
    /// each of its fields too; a register is one bit.
    pub(super) fn new(
        f: &MirFunction,
        signature: Signature,
        declarations: &MirDeclarations,
        owned: &[Reg],
        rules: &RootRules<'_>,
    ) -> Self {
        let mut parts = StoredParts::default();
        for var in (0..f.n_vars as VarId).filter(|v| rules.splittable(*v) && rules.fielded(*v)) {
            if let Some(ty) = f.var_tys.get(&var) {
                parts.fielded(var, ty, declarations);
            }
        }
        for_each_instr_deep(&f.body, &mut |instr| {
            let MirInstr::Store { place, .. } = instr else {
                return;
            };
            if !rules.splittable(place.root) || !place.ty.as_ref().is_some_and(holds_droppable) {
                return;
            }
            let Some(path) = place.owned_path() else {
                return;
            };
            let root_ty = place
                .root_ty
                .as_ref()
                .or_else(|| f.var_tys.get(&place.root));
            parts.stored(place.root, root_ty, path);
        });
        let anchors = register_anchors(f, owned);
        let set = ValueSet::new(f.n_vars, parts, owned.len(), anchors, declarations);
        let register_roots = owned
            .iter()
            .enumerate()
            .map(|(index, reg)| (reg.0, set.register_root(index)))
            .collect();
        let (rewritten, write_handles) = rewritten_parameters(f, signature);
        Self {
            set,
            registers: owned.to_vec(),
            register_roots,
            rewritten,
            write_handles,
        }
    }

    /// Whether `v` is a parameter a whole write through its own reference
    /// redefines, which dies at its last use before that write.
    pub(super) fn is_rewritten(&self, v: VarId) -> bool {
        self.rewritten.contains_key(&v)
    }

    /// The parameters [`Self::is_rewritten`] admits.
    pub(super) fn rewritten(&self) -> impl Iterator<Item = VarId> + '_ {
        self.rewritten.keys().copied()
    }

    /// Whether `place` is a rewritten parameter's whole referent, which a
    /// move out of it ends whole.
    pub(super) fn rewrites_place(&self, place: &MirPlace) -> bool {
        whole_through_itself(place) && self.rewritten.contains_key(&place.root)
    }

    /// Whether `instr` makes the handle only a rewritten parameter's whole
    /// writes go through: it takes an address, and reads no value.
    pub(super) fn is_write_handle(&self, instr: &MirInstr) -> bool {
        matches!(instr, MirInstr::MakeRef { dest, .. } if self.write_handles.contains_key(&dest.0))
    }

    /// The rewritten parameter `instr` writes whole, as upstream's
    /// `checkDef` defines argument memory.
    pub(super) fn rewrite(&self, instr: &MirInstr) -> Option<VarId> {
        match instr {
            MirInstr::WriteRef { reference, .. } => self.write_handles.get(&reference.0).copied(),
            _ => None,
        }
    }

    /// The root of `reg`, when it is an owned register.
    pub(super) fn register_root(&self, reg: Reg) -> Option<VarId> {
        self.register_roots.get(&reg.0).copied()
    }

    /// The whole of each owned register of `regs`.
    pub(super) fn register_refs(&self, regs: impl IntoIterator<Item = Reg>) -> Vec<ValueRef> {
        regs.into_iter()
            .filter_map(|reg| self.register_root(reg))
            .map(|root| self.whole(root))
            .collect()
    }

    /// The part `place` reaches ([`ValueSet::reach`]) along its leading
    /// field and element steps. A `through` reference is the caller's to
    /// add.
    pub(super) fn access(&self, place: &MirPlace) -> ValueRef {
        let steps = place.proj.iter().map_while(|step| match step {
            Proj::Field(name) => Some(OwnedStep::Field(name.clone())),
            Proj::ConstIndex(index) => Some(OwnedStep::Element(*index)),
            _ => None,
        });
        self.set.reach(place.root, steps)
    }

    /// Whether a store into `place` defines a laid-out part.
    pub(super) fn defines_part(&self, place: &MirPlace) -> bool {
        place
            .owned_path()
            .is_some_and(|path| self.part(place.root, &path).is_some())
    }

    /// The deaths of `root` ([`ValueSet::deaths`]), each with the MIR
    /// place or register it destroys: a part's place, a rewritten
    /// parameter's whole referent, or the owned register.
    pub(super) fn deaths(
        &self,
        root: VarId,
        dying: &DenseSet,
        live: &DenseSet,
        whole: bool,
        out: &mut Vec<Death>,
    ) {
        let mut deaths = Vec::new();
        self.set.deaths(root, dying, live, whole, &mut deaths);
        out.extend(deaths.into_iter().map(|death| self.death(death)));
    }

    /// The MIR reading of `death`.
    fn death(&self, death: ValueDeath) -> Death {
        let place = match &death.part {
            Some(part) => {
                let mut place = MirPlace::root(death.root, Some(part.root_ty.clone()));
                for (step, ty) in &part.steps {
                    let projection = match step {
                        OwnedStep::Field(name) => Proj::Field(name.clone()),
                        OwnedStep::Element(index) => Proj::ConstIndex(*index),
                    };
                    place.project(projection, ty.clone());
                }
                Some(place)
            }
            None => self.rewritten.get(&death.root).cloned(),
        };
        Death {
            root: death.root,
            register: death
                .register
                .and_then(|index| self.registers.get(index).copied()),
            place,
            value: death,
        }
    }
}

/// One destruction drop elaboration places ([`ValueDeath`]), with the
/// MIR place or register it destroys.
#[derive(Clone)]
pub(super) struct Death {
    pub(super) root: VarId,
    value: ValueDeath,
    place: Option<MirPlace>,
    /// The register, when the root is an owned register's.
    register: Option<Reg>,
}

impl Death {
    /// Its bits.
    pub(super) fn bits(&self) -> std::ops::Range<u32> {
        self.value.bits()
    }

    /// The drop: a `DropVar`, a `DropPlace` of the part, or a `Drop` of the
    /// register, its destructor named later.
    pub(super) fn into_drop(self) -> MirInstr {
        match (self.register, self.place) {
            (Some(reg), _) => MirInstr::Drop {
                reg,
                destructor: None,
            },
            (None, None) => MirInstr::DropVar {
                var: self.root,
                destructor: None,
            },
            (None, Some(place)) => MirInstr::DropPlace {
                place,
                destructor: None,
            },
        }
    }

    /// The sort key of drop order ([`ValueDeath::order`]).
    pub(super) fn order(
        &self,
        receiver: Option<VarId>,
    ) -> (bool, std::cmp::Reverse<(u32, u32)>, u32) {
        self.value.order(receiver)
    }
}

/// Each `mut` or `ref` parameter of `f` of a type needing destruction that
/// a whole write through its own reference redefines, with the place that
/// write names, and each handle such a write goes through: upstream's
/// argument memory, which `DestructorInsertion` tracks as it tracks a
/// local's, so the old value dies at its last use before the write rather
/// than at it. A handle qualifies when it feeds `ref.write`s alone; any
/// other handle to the place is a use, and a write through it destroys the
/// old value at the write.
fn rewritten_parameters(
    f: &MirFunction,
    signature: Signature,
) -> (HashMap<VarId, MirPlace>, HashMap<u32, VarId>) {
    let mut places: HashMap<VarId, MirPlace> = HashMap::new();
    let mut handles: HashMap<u32, VarId> = HashMap::new();
    for_each_instr_deep(&f.body, &mut |instr| {
        if let MirInstr::MakeRef { dest, place } = instr
            && whole_through_itself(place)
            && (place.root as usize) < f.n_params
            && signature.is_ref(place.root as usize)
            && place.ty.as_ref().is_some_and(holds_droppable)
        {
            places.entry(place.root).or_insert_with(|| place.clone());
            handles.insert(dest.0, place.root);
        }
    });
    if handles.is_empty() {
        return (HashMap::new(), HashMap::new());
    }
    let mut written = BTreeSet::new();
    let mut read = BTreeSet::new();
    let mut operands = Vec::new();
    for_each_block_deep(&f.body, &mut |block| {
        for instr in &block.instrs {
            if let MirInstr::WriteRef { reference, value } = &**instr {
                written.insert(reference.0);
                read.insert(value.0);
            } else {
                operands.clear();
                mojito_mir::mir::verify::instruction_operand_regs(instr, &mut operands);
                read.extend(operands.iter().map(|reg| reg.0));
            }
        }
        read.extend(
            mojito_mir::mir::terminator_regs(&block.term)
                .iter()
                .map(|reg| reg.0),
        );
    });
    handles.retain(|handle, _| written.contains(handle) && !read.contains(handle));
    places.retain(|root, _| handles.values().any(|written| written == root));
    (places, handles)
}

/// Whether `place` is a whole variable reached through the reference that
/// variable itself holds: a `mut` or `ref` parameter's referent.
fn whole_through_itself(place: &MirPlace) -> bool {
    place.is_whole_root() && place.through == Some(place.root)
}

/// For each of `owned`, one past the highest variable defined or declared
/// before its definition, in a pre-order walk of `f`'s body.
fn register_anchors(f: &MirFunction, owned: &[Reg]) -> Vec<u32> {
    let index: HashMap<u32, usize> = owned
        .iter()
        .enumerate()
        .map(|(index, reg)| (reg.0, index))
        .collect();
    let mut anchors = vec![f.n_params as u32; owned.len()];
    let mut seen = f.n_params as u32;
    let mut results = Vec::new();
    for_each_instr_deep(&f.body, &mut |instr| {
        if let Some(var) = var_def(instr).or(match instr {
            MirInstr::DeclareVar { var } => Some(*var),
            _ => None,
        }) {
            seen = seen.max(var + 1);
        }
        results.clear();
        mojito_mir::mir::verify::instruction_result_regs(instr, &mut results);
        results.extend(mojito_mir::mir::region_argument_regs(instr));
        for reg in &results {
            if let Some(&at) = index.get(&reg.0) {
                anchors[at] = seen;
            }
        }
    });
    anchors
}
