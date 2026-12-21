//! The rules of upstream's `DestructorInsertion` for the deaths a drop
//! walk does not place.
//!
//! They are the old value a write replaces, destroyed at an indirect
//! `checkDef`, and a partly built `self` at a raise, destroyed field by
//! field (`selfPartiallyInitializedAttrName`).
//!
//! MIR's `analysis::{store_drops, receiver_drops}` and the dialects'
//! `check_lifetimes::destructors::{stores, receiver}` read their bodies
//! each its own way and decide by these rules, so both copies agree; so do
//! the two copies of upstream's `optimizeCopyDestroys`, MIR's
//! `analysis::copy_elision` and the dialects' `check_lifetimes::copy_destroys`.

use crate::mir::move_lattice::{Key, Node, Own, field_needs_drop};
use crate::mir::{CALL_RESULT_SLOT, MirDeclarations, VarId};
use mojito_types::types::{Ty, TyKind};

/// How many definitions deep an in-place initializer's operands are
/// traced before they are taken to borrow the destination.
pub const INITIALIZER_OPERAND_DEPTH: usize = 8;

/// Every slot's state entering a body of `n_vars` slots, the first
/// `params` of them parameters: parameters initialized, other slots not,
/// and an initializer's `out self` as `receiver` has it.
#[must_use]
pub fn entry_states(n_vars: usize, params: usize, receiver: Option<(VarId, Node)>) -> Vec<Node> {
    let mut entry: Vec<Node> = (0..n_vars)
        .map(|var| {
            if var < params {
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

/// The declared fields of an initializer's `out self` of type `ty`, when
/// it is a struct `declarations` declares.
#[must_use]
pub fn receiver_fields(
    ty: Option<&Ty>,
    declarations: &MirDeclarations,
) -> Option<Vec<(String, Ty)>> {
    let (name, _) = ty?.kind().as_non_simd_struct()?;
    declarations
        .structure(name)
        .map(|declaration| declaration.fields.clone())
}

/// The state an initializer's `out self` with the declared `fields` enters
/// its body in.
///
/// Every field is uninitialized, as upstream's `InitOutArg` enters with
/// its whole-object bit live. A receiver whose struct
/// declaration is unknown is wholly uninitialized, so none of its stores
/// destroys anything.
#[must_use]
pub fn receiver_entry(fields: Option<&[(String, Ty)]>) -> Node {
    fields.map_or_else(Node::moved, |fields| {
        Node::with_uninitialized_fields(fields.iter().map(|(field, _)| field.clone()))
    })
}

/// What ends an initializer's `out self` where a path leaves without
/// returning it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReceiverEnd {
    /// Its whole destruction, which runs its destructor.
    Whole,
    /// The destruction of each of these declared fields, by index, in
    /// declaration order; none when it holds nothing that needs one.
    Fields(Vec<usize>),
}

/// What ends the receiver whose state is `node` and whose declared fields
/// are `fields`.
///
/// It is itself whole when every field is initialized, otherwise each
/// field it holds on every path whose type needs a destruction.
#[must_use]
pub fn receiver_end(node: &Node, fields: &[(String, Ty)]) -> ReceiverEnd {
    if node.whole().0 == Own::Owned {
        return ReceiverEnd::Whole;
    }
    ReceiverEnd::Fields(
        fields
            .iter()
            .enumerate()
            .filter(|(_, (field, ty))| {
                field_needs_drop(ty) && node.read(&[Key::Field(field.clone())]).0 == Own::Owned
            })
            .map(|(index, _)| index)
            .collect(),
    )
}

/// Whether a stored value of type `ty` is one whose replacement must be
/// destroyed: not a reference, and doing work when it dies.
#[must_use]
pub fn droppable_store(ty: Option<&Ty>) -> bool {
    ty.is_some_and(|ty| !matches!(ty.kind(), TyKind::Ref(_)) && field_needs_drop(ty))
}

/// Whether a store into the place at `path` of the slot whose state is
/// `node` replaces a value that must be destroyed.
///
/// The place is a static field or element (`static_subplace`) of droppable type (`droppable`) whose whole
/// subtree is initialized on every path to it.
#[must_use]
pub fn overwrites_initialized(
    node: &Node,
    path: &[Key],
    static_subplace: bool,
    droppable: bool,
) -> bool {
    static_subplace && droppable && node.read(path).0 == Own::Owned
}

/// Whether a store into the static field or element at `path` of a local
/// root whose state is `node` refills a droppable place some paths to it
/// have moved out, and others not.
#[must_use]
pub fn refills_maybe_moved(node: &Node, path: &[Key]) -> bool {
    node.read(path).0 == Own::MaybeMoved && node.base_at(path).0 == Own::MaybeMoved
}

/// Whether a whole-place write through a reference replaces a value that
/// must be destroyed.
///
/// Such a write has no redefining definition to end the
/// old value's live range: the value lives in the caller's storage (a
/// `mut` parameter or `mut self` receiver writes through its own handle)
/// or in another slot (a place pointer's pointee, a whole-variable `ref`
/// binding, a `ref` slot holding a call's returned reference), which
/// `reference_root` says. Only an intact subtree of droppable type
/// (`droppable`) qualifies: dropping a partially moved value whole would
/// free a hole, and no backend guards a drop at run time.
#[must_use]
pub fn overwrites_through_reference(node: &Node, reference_root: bool, droppable: bool) -> bool {
    reference_root && droppable && node.read(&[]).0 == Own::Owned
}

/// Whether a copy of type `ty` may become its dying source's move.
///
/// Not when the copy runs no initializer for upstream's lifetime check to
/// fold with the source's destruction, which then runs as its own
/// (`a < b < c` destroys `b` and its copy). A copy whose source's
/// destruction runs no code either may go, as nothing observes it.
#[must_use]
pub fn copy_elidable(ty: Option<&Ty>, declarations: &MirDeclarations) -> bool {
    !ty.is_some_and(|ty| declarations.copy_runs_no_code(ty) && !declarations.drop_runs_no_code(ty))
}

/// Whether the function `symbol` names is a struct's copy initializer,
/// `__copyinit__`, which a copy construction `Name(copy=v)` calls.
#[must_use]
pub fn is_copy_initializer(symbol: &str) -> bool {
    matches!(
        mojito_symbol::symbol::lifecycle_constructor(symbol),
        Some((_, "__copyinit__"))
    )
}

/// Whether the slot named `name` is a call-result slot
/// ([`CALL_RESULT_SLOT`]), the temporary an argument binds for its call.
#[must_use]
pub fn is_call_result_slot(name: &str) -> bool {
    name.starts_with(CALL_RESULT_SLOT)
}

/// Whether a value of type `ty` owns its bits, so it borrows no storage:
/// an integer, a boolean, or a SIMD vector.
#[must_use]
pub fn owns_its_bits(ty: &Ty) -> bool {
    ty.is_int() || ty.is_uint() || ty.is_bool() || ty.is_simd()
}
