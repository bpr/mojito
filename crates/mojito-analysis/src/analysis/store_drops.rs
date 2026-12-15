//! Store-overwrite destruction for the writes drop liveness does not
//! follow: a write into an initialized droppable place destroys the value it
//! replaces first, as Mojo's assignment does. A whole variable's
//! reassignment, a store into a part of a root the walk lays out
//! (`DropValues`), and a whole write through a `mut` or `ref` parameter's
//! own reference (`DropValues::is_rewritten`, upstream's argument memory)
//! need no instruction of their own: the old value dies at its last use
//! before the redefinition. Two writes have no such definition and so get a
//! `DropPlace`: a field of a root the walk keeps whole (an initializer's
//! `out self`, a `deinit` parameter, `__toplevel__`'s, which has no walk),
//! right before the store, and a whole place written *through a reference*
//! whose old value lives in another slot (a `ref` binding's, a place
//! pointer's), as upstream's indirect `checkDef` destroys it at the write:
//! before the initializer that fills the stored value in place, after its
//! operands, or before the write when a temporary holds the value.
//! Each is emitted only where the move scan's replay says the replaced value
//! is initialized on every path, so every drop it places is decided, as
//! upstream's `DestructorInsertion` places it. A write through a runtime
//! handle that names no place (a reassigned pointer's, a `__getitem__`
//! reference's) carries its own `pointer.destroy` from MIR lowering.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_mir::mir::{
    MirDeclarations, MirOp, OperandAddresses, instruction_regions, instruction_regions_mut,
    operand_addresses,
};
use mojito_types::types::{Ty, TyKind};

/// Splice a `DropPlace` for every write in function `name` that overwrites
/// an initialized droppable place, unless `walked` says drop liveness
/// follows that write: a `Store` into a
/// field or constant-index element, and a whole-place write through a
/// reference handle ([`in_place_initializer`] says where). Parameters
/// arrive initialized and every other slot starts uninitialized, except an
/// initializer's `out self` receiver: its storage exists but each declared
/// field is uninitialized until its first store, so a constructor's first
/// store into a field destroys nothing and a second one destroys the first.
pub(super) fn elaborate_store_drops(
    f: &mut MirFunction,
    name: &str,
    declarations: &MirDeclarations,
    walked: &dyn Fn(&MirInstr, &MirPlace) -> bool,
) {
    let entry = entry_move_states(f, initializer_receiver_entry(f, name, declarations));
    let handles = make_ref_places(&f.body);
    let signature = declarations.signature(name);
    let mut overwrites: HashMap<*const MirInstr, MirPlace> = HashMap::new();
    let observed = observe_move_states(f, signature, declarations, entry, &mut |state, instr| {
        if let Some(place) = replaced_place(instr, state, f, signature, &handles)
            && !walked(instr, place)
        {
            overwrites.insert(std::ptr::from_ref(instr), place.clone());
        }
    });
    if observed.is_ok() && !overwrites.is_empty() {
        let points = drop_points(f, declarations, &overwrites);
        splice_blocks(&mut f.body, &points);
    }
}

/// The first store in the module-scope body `f` that refills a droppable
/// static field or element only some paths to it have moved out, as a
/// conditional-move error.
///
/// Such a store replaces a value initialized on some paths only, which no
/// decided drop can destroy, and module scope has no drop walk to destroy it
/// on the paths that hold it. Upstream rejects every executable statement at
/// file scope.
pub(super) fn module_scope_maybe_moved_refill(
    f: &MirFunction,
    declarations: &MirDeclarations,
) -> Result<(), OwnershipError> {
    let mut refill = None;
    observe_move_states(
        f,
        Signature::undeclared(),
        declarations,
        entry_move_states(f, None),
        &mut |state, instr| {
            if let MirInstr::Store { place, src } = instr
                && refill.is_none()
                && refills_maybe_moved(state, place)
            {
                refill = Some(OwnershipError::ConditionallyMoved {
                    var: place_display(&f.var_names[place.root as usize], &place_path(place)),
                    span: use_span(f, *src),
                });
            }
        },
    )?;
    refill.map_or(Ok(()), Err)
}

/// The slot of an initializer's `out self` (a `Type.__init__`/
/// `__copyinit__`/`__moveinit__`, [`mojito_mir::mir::out_self_slot`]) and
/// its entry state: every declared field uninitialized, as upstream's
/// `InitOutArg` enters with its whole-object bit live. A result whose
/// struct declaration is unknown stays wholly uninitialized, so none of
/// its stores destroys anything.
pub(super) fn initializer_receiver_entry(
    f: &MirFunction,
    name: &str,
    declarations: &MirDeclarations,
) -> Option<(VarId, Node)> {
    let slot = mojito_mir::mir::out_self_slot(name, f, declarations)?;
    let fields = match f.var_tys.get(&slot).map(Ty::kind) {
        Some(struct_ty) if let Some((struct_name, _)) = struct_ty.as_non_simd_struct() => {
            declarations.structure(struct_name).map(|decl| {
                decl.fields
                    .iter()
                    .map(|(field, _)| field.clone())
                    .collect::<Vec<_>>()
            })
        }
        _ => None,
    };
    Some((
        slot,
        fields.map_or_else(Node::moved, Node::with_uninitialized_fields),
    ))
}

/// Every variable's state entering `f`: parameters initialized, other slots
/// not, and an initializer's `out self` as `receiver` has it.
pub(super) fn entry_move_states(f: &MirFunction, receiver: Option<(VarId, Node)>) -> Vec<Node> {
    let mut entry: Vec<Node> = (0..f.n_vars)
        .map(|var| {
            if var < f.n_params {
                Node::owned()
            } else {
                Node::moved()
            }
        })
        .collect();
    if let Some((slot, receiver)) = receiver
        && let Some(state) = entry.get_mut(slot as usize)
    {
        *state = receiver;
    }
    entry
}

/// The place an overwriting write destroys before replacing it, if any: a
/// `Store` into a field or element, a `Store` through a place pointer or a
/// whole-variable `ref` binding, or a `WriteRef` through a `mut` parameter or
/// `mut self` receiver — whose place is the one its `MakeRef` handle names,
/// since the instruction itself carries only the register.
fn replaced_place<'a>(
    instr: &'a MirInstr,
    state: &[Node],
    f: &MirFunction,
    signature: Signature,
    handles: &'a HashMap<u32, MirPlace>,
) -> Option<&'a MirPlace> {
    match instr {
        MirInstr::Store { place, .. } => (overwrites_initialized(state, place)
            || overwrites_through_reference(state, place, f, signature))
        .then_some(place),
        MirInstr::WriteRef { reference, .. } => handles
            .get(&reference.0)
            .filter(|place| overwrites_through_reference(state, place, f, signature)),
        _ => None,
    }
}

/// Whether a store into `place` replaces a value that must be destroyed: a
/// static field or element of droppable type whose whole subtree is
/// initialized on every path to it.
fn overwrites_initialized(state: &[Node], place: &MirPlace) -> bool {
    droppable_static_subplace(place)
        && state[place.root as usize].read(&place_path(place)).0 == Own::Owned
}

/// Whether a store into `place` refills a droppable static field or element
/// of a local root some paths to it have moved out, and others not.
fn refills_maybe_moved(state: &[Node], place: &MirPlace) -> bool {
    let path = place_path(place);
    let node = &state[place.root as usize];
    droppable_static_subplace(place)
        && place.through.is_none()
        && node.read(&path).0 == Own::MaybeMoved
        && node.base_at(&path).0 == Own::MaybeMoved
}

/// Whether `place` is a static field or element of droppable type.
fn droppable_static_subplace(place: &MirPlace) -> bool {
    let static_subplace = matches!(
        place.steps().next_back(),
        Some(Proj::Field(_) | Proj::ConstIndex(_))
    );
    let droppable = place
        .ty
        .as_ref()
        .is_some_and(|ty| !matches!(ty.kind(), TyKind::Ref(_)) && field_needs_drop(ty));
    static_subplace && droppable
}

/// Whether a whole-place write through a reference replaces a value that must
/// be destroyed. Such a write has no redefining `DefVar` to end the old
/// value's live range: the value lives in the caller's storage (a `mut`
/// parameter or `mut self` receiver writes through its own handle) or in
/// another slot (a place pointer's pointee, a whole-variable `ref` binding,
/// a `ref` slot holding a call's returned reference).
/// Only an intact subtree qualifies — dropping a partially moved value whole
/// would free a hole, and no backend guards a drop at run time.
fn overwrites_through_reference(
    state: &[Node],
    place: &MirPlace,
    f: &MirFunction,
    signature: Signature,
) -> bool {
    let Some(through) = place.through.filter(|_| place.is_whole_root()) else {
        return false;
    };
    let root = place.root as usize;
    let reference_root = through != place.root
        || (root < f.n_params && signature.is_ref(root))
        || f.binds_reference(place.root);
    reference_root
        && place
            .ty
            .as_ref()
            .is_some_and(|ty| !matches!(ty.kind(), TyKind::Ref(_)) && field_needs_drop(ty))
        && matches!(state[root].read(&[]).0, Own::Owned)
}

/// Every `MakeRef` handle's place, keyed by its destination register: a
/// `WriteRef` names only that register, so the place it writes is recovered
/// here. A register is defined once per function, so one map covers every
/// block, every region included.
fn make_ref_places(block: &MirBlock) -> HashMap<u32, MirPlace> {
    let mut handles = HashMap::new();
    for_each_instr_deep(block, &mut |instr| {
        if let MirInstr::MakeRef { dest, place } = instr {
            handles.insert(dest.0, place.clone());
        }
    });
    handles
}

/// The instruction each marked write's `DropPlace` goes before, with the
/// places dropped there: the write itself, or the initializer of the value
/// a whole place written through a reference receives
/// ([`in_place_initializer`]).
fn drop_points(
    f: &MirFunction,
    declarations: &MirDeclarations,
    overwrites: &HashMap<*const MirInstr, MirPlace>,
) -> HashMap<*const MirInstr, Vec<MirPlace>> {
    let addresses = operand_addresses(f, declarations);
    let mut definitions: HashMap<u32, &MirInstr> = HashMap::new();
    let mut results = Vec::new();
    for_each_block_deep(&f.body, &mut |block| {
        for instr in &block.instrs {
            results.clear();
            mojito_mir::mir::verify::instruction_result_regs(instr, &mut results);
            for reg in &results {
                definitions.insert(reg.0, instr);
            }
        }
    });
    let operands = InitializerOperands {
        f,
        addresses: &addresses,
        definitions: &definitions,
    };
    let mut points: HashMap<*const MirInstr, Vec<MirPlace>> = HashMap::new();
    for_each_block_deep(&f.body, &mut |block| {
        for (index, instr) in block.instrs.iter().enumerate() {
            if let Some(place) = overwrites.get(&std::ptr::from_ref(instr)) {
                let point = in_place_initializer(block, index, place, &operands).unwrap_or(instr);
                points
                    .entry(std::ptr::from_ref(point))
                    .or_default()
                    .push(place.clone());
            }
        }
    });
    points
}

/// The definitions and operand storage an initializer's operands are traced
/// through.
struct InitializerOperands<'a> {
    f: &'a MirFunction,
    addresses: &'a OperandAddresses,
    definitions: &'a HashMap<u32, &'a MirInstr>,
}

impl InitializerOperands<'_> {
    /// Whether `instr` reads a variable `storage` admits.
    fn touches(&self, instr: &MirInstr, storage: &dyn Fn(VarId) -> bool) -> bool {
        var_uses(instr, self.addresses)
            .iter()
            .any(|(var, _)| storage(*var))
    }

    /// Whether `reg` holds a value that borrows no storage `storage`
    /// admits: a scalar, which owns its bits, or a value whose definition
    /// reads no such storage and whose operands borrow none.
    fn independent(&self, reg: Reg, storage: &dyn Fn(VarId) -> bool, depth: usize) -> bool {
        if self
            .f
            .reg_types
            .get(&reg.0)
            .is_some_and(|ty| ty.is_int() || ty.is_uint() || ty.is_bool() || ty.is_simd())
        {
            return true;
        }
        let Some(definition) = self.definitions.get(&reg.0) else {
            return false;
        };
        depth > 0 && self.operands_independent(definition, storage, depth - 1)
    }

    /// Whether `instr` reads no storage `storage` admits, and none of its
    /// operands borrows any.
    fn operands_independent(
        &self,
        instr: &MirInstr,
        storage: &dyn Fn(VarId) -> bool,
        depth: usize,
    ) -> bool {
        if self.touches(instr, storage) || !instruction_regions(instr).is_empty() {
            return false;
        }
        let mut operands = Vec::new();
        mojito_mir::mir::verify::instruction_operand_regs(instr, &mut operands);
        operands
            .into_iter()
            .all(|reg| self.independent(reg, storage, depth))
    }
}

/// The initializer of the value the write at `index` of `block` stores
/// into `place`, before which the old value is destroyed, as upstream's
/// indirect `checkDef` destroys it and the initializer then fills its `out`
/// result in place through the reference: a non-raising call or a variable
/// read defining the stored register in the same block, after its own
/// operands. Only a whole place written through a reference qualifies.
/// An initializer that reads the destination's storage, or whose operands
/// borrow it, fills a temporary the write moves in instead, as a raising
/// call does, so the drop stays at the write; so does one with any
/// instruction between it and the write that reads that storage, other
/// than the write's own handle. A destination reached through a reference
/// variable alone names no referent, so its initializer must read no
/// variable at all.
fn in_place_initializer<'a>(
    block: &'a MirBlock,
    index: usize,
    place: &MirPlace,
    operands: &InitializerOperands<'_>,
) -> Option<&'a MirInstr> {
    let through = place.through.filter(|_| place.is_whole_root())?;
    let (stored, handle) = match &*block.instrs[index] {
        MirInstr::Store { src, .. } => (*src, None),
        MirInstr::WriteRef { reference, value } => (*value, Some(*reference)),
        _ => return None,
    };
    let root = place.root;
    let named = root != through;
    let storage = |var: VarId| !named || var == root || var == through;
    let (at, initializer) = block.instrs[..index]
        .iter()
        .enumerate()
        .rfind(|(_, instr)| {
            let mut results = Vec::new();
            mojito_mir::mir::verify::instruction_result_regs(instr, &mut results);
            results.contains(&stored)
        })?;
    let initializes = matches!(
        &**initializer,
        MirInstr::Call { raises: None, .. }
            | MirInstr::CallIndirect { raises: None, .. }
            | MirInstr::MethodCall {
                raises: None,
                reference_result: None,
                ..
            }
            | MirInstr::CallParam {
                raises: None,
                reference_result: None,
                ..
            }
            | MirInstr::UseVar { .. }
    );
    let between_clear = block.instrs[at + 1..index].iter().all(|instr| {
        let own_handle =
            matches!(&**instr, MirInstr::MakeRef { dest, .. } if Some(*dest) == handle);
        own_handle || (instruction_regions(instr).is_empty() && !operands.touches(instr, &storage))
    });
    (initializes
        && between_clear
        && operands.operands_independent(initializer, &storage, INITIALIZER_OPERAND_DEPTH))
    .then_some(initializer)
}

/// How many definitions deep an initializer's operands are traced before
/// they are taken to borrow the destination.
const INITIALIZER_OPERAND_DEPTH: usize = 8;

/// Insert each marked point's `DropPlace`s before it in `blocks`, recursing
/// into every region op's regions. A point is looked up while it is still
/// in place, before its block is rebuilt.
fn splice_blocks(block: &mut MirBlock, overwrites: &HashMap<*const MirInstr, Vec<MirPlace>>) {
    let places: Vec<Vec<MirPlace>> = block
        .instrs
        .iter()
        .map(|instr| {
            overwrites
                .get(&std::ptr::from_ref(instr))
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    for instr in &mut block.instrs {
        for region in instruction_regions_mut(instr) {
            splice_blocks(region, overwrites);
        }
    }
    let instrs = std::mem::take(&mut block.instrs);
    block.instrs = instrs
        .into_iter()
        .zip(places)
        .flat_map(|(instr, places)| {
            let mut ops: Vec<MirOp> = instr
                .replacing(places.into_iter().map(|place| MirInstr::DropPlace {
                    place,
                    destructor: None,
                }))
                .collect();
            ops.push(instr);
            ops
        })
        .collect();
}
