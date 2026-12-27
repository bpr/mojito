//! The rules of upstream's `DestructorInsertion` for the deaths a drop
//! walk does not place.
//!
//! They are of the old value a write replaces, destroyed at an indirect
//! `checkDef`.
//!
//! The dialects' `check_lifetimes::destructors::stores` reads its bodies and
//! decides by these rules, and so does their copy of upstream's
//! `optimizeCopyDestroys`, `check_lifetimes::copy_destroys`.

use pliron::context::Context;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_ast::lang_items::LangItem;
use mojito_common::slot::VarId;

use crate::kgen::module::KgenModule;
use crate::kgen::param::domain::{declared_struct, is_numeric_literal, is_struct, vector};
use crate::kgen::types::{ParamType, ParamTypeBody, StructType, VariantType};
use crate::kgen::utils::function;
use crate::lit::type_decl_info::{TypeDeclInfo, is_parametric_function};
use crate::lit::types as lit;
use crate::mojito::{ComptimeListType, RuntimePackType};
use crate::move_lattice::{Key, Node, Own};
use crate::pop::memory::holds_reference;
use crate::slots::CALL_RESULT_SLOT;
use crate::types::{dyn_cast, isa};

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
/// it is a struct `module`'s symbols name.
#[must_use]
pub fn receiver_fields(ctx: &Context, ty: TypeHandle, module: &KgenModule) -> Option<Vec<String>> {
    let applied = dyn_cast::<lit::StructType>(ctx, ty)?;
    let fields = module.lookup_struct(&applied.symbol)?.fields(ctx);
    Some(fields.into_iter().map(|(field, _)| field).collect())
}

/// The state an initializer's `out self` with the declared `fields` enters
/// its body in.
///
/// Every field is uninitialized, as upstream's `InitOutArg` enters with
/// its whole-object bit live. A receiver whose struct
/// declaration is unknown is wholly uninitialized, so none of its stores
/// destroys anything.
#[must_use]
pub fn receiver_entry(fields: Option<Vec<String>>) -> Node {
    fields.map_or_else(Node::moved, Node::with_uninitialized_fields)
}

/// Whether the destruction of a stored value of type `ty`, or of a field of
/// it, does work, so its replacement must destroy it.
///
/// That is a value that may alias owned storage
/// ([`may_alias_owned_storage`]) and a function value, whose captures it holds.
#[must_use]
pub fn droppable_store(ctx: &Context, ty: TypeHandle) -> bool {
    may_alias_owned_storage(ctx, ty)
        || (function(ctx, ty).is_some() && !is_parametric_function(ctx, ty))
}

/// Whether a shallowly read value of type `ty` can alias storage its source
/// place owns.
///
/// That is a declared struct but a pointer and a numeric literal, an unnamed
/// aggregate of values, and a type parameter or an associated type, a
/// requirement's abstract `Self` among them. A scalar, a compile-time value,
/// and a numeric literal own their bits, and a read of a bare `Pointer` aliases
/// by design: the `unsafe_*` vocabulary makes its lifetime the user's
/// obligation.
#[must_use]
pub fn may_alias_owned_storage(ctx: &Context, ty: TypeHandle) -> bool {
    let named = declared_struct(ctx, ty).is_some()
        && !holds_reference(ctx, ty)
        && !is_numeric_literal(ctx, ty);
    let parameter = dyn_cast::<ParamType>(ctx, ty)
        .is_some_and(|parameter| !matches!(parameter.0, ParamTypeBody::Expr(_)));
    named
        || parameter
        || isa::<StructType>(ctx, ty)
        || isa::<RuntimePackType>(ctx, ty)
        || isa::<VariantType>(ctx, ty)
        || isa::<ComptimeListType>(ctx, ty)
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
///
/// # Errors
///
/// As [`TypeDeclInfo::copy_runs_no_code`].
pub fn copy_elidable(ctx: &Context, ty: TypeHandle, types: &TypeDeclInfo) -> Result<bool> {
    Ok(!types.copy_runs_no_code(ctx, ty)? || types.drop_runs_no_code(ctx, ty)?)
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
pub fn owns_its_bits(ctx: &Context, ty: TypeHandle) -> bool {
    vector(ctx, ty).is_some() || is_struct(ctx, ty, LangItem::Bool)
}
