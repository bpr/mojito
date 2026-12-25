//! The collectors a call builds for its callee's positional `*xs`: the
//! `VariadicList` of a homogeneous one and the `VariadicPack` of a
//! heterogeneous one, after upstream's `std/builtin/variadics.mojo`.
//!
//! Which operands a collector takes, its type, and the order its borrowed
//! places are kept live are the rules the emitter shares
//! ([`mojito_ir::collectors`]); this module builds the fill's instructions.
//!
//! For a homogeneous `*xs: T`, upstream's call addresses each element where
//! it lies, gathers the element references in a `!pop.array` in the
//! caller's frame, and passes the `VariadicList` its `@implicit`
//! constructor builds from that array's `!lit.ref`, a `Span[Pointer[
//! T, origin], ImmUntrackedOrigin]` over the array. The call
//! here does the same: a `!lit.ref` per element, their `!pop.array`
//! (`array.create`) stored in a slot of the caller's
//! (`__passed_varargs__`), and a `call` of the constructor on the slot's
//! `!lit.ref`. In a lowered body, which the elaborator extends, each such
//! slot is the `pop.stack_allocation` `lower-memory` makes of it.
//!
//! For a `read` or `mut` heterogeneous `*args: *Ts`, upstream's call
//! addresses each element and gathers the references in a
//! `!lit.ref.pack` (`lit.ref.pack.create`), which `VariadicPack.__init__`
//! wraps; the call here builds the pack and the `VariadicPack` over it, a
//! `struct.create` standing for that constructor ([`build_variadic_pack`]).
//!
//! A `read` collector's element is the caller's own place, borrowed, or a
//! value the call binds to a slot of its own; an owned (`var`) list's
//! every element is such a slot, whose value the list then owns: the slot
//! is marked destroyed once the list is built, which tells the lifetime
//! check that neither the caller's normal nor its raise path destroys it
//! again, and the callee's `VariadicList.__deinit__` destroys the element
//! through its pointer. A borrowed list's value slot is a temporary the
//! caller destroys after the call, as upstream's caller destroys an rvalue
//! element, unless its value was read out of storage its owner keeps, whose
//! slot is marked too. The marks are inputs to that check, which
//! `lower-lit` erases, so a list built below it leaves them out. A
//! `VariadicPack`'s value slots follow the same rule.

use crate::mir::{FuncRef, MirInstr, MirPlace, Reg};
use mojito_ast::lang_items::LangMethod;
pub use mojito_checked::declarations::ListDecls;
use mojito_hir::hir::VarId;
use mojito_ir::collectors::{array_lit_ref_type, list_array_type, list_constructor_args};
pub use mojito_ir::collectors::{element_lit_ref_type, element_origin};
use mojito_types::types::{AddressSpaceSlot, Ty, variadic_list_type};

/// One element of the list a call builds.
pub enum ListElement {
    /// A place of the caller's the element is, already addressed: `pointer`
    /// is its `ref.make`, typed [`element_lit_ref_type`] for a list and a
    /// pack alike, and `roots` the slots the place lies in, which outlive
    /// the call.
    Borrowed { pointer: Reg, roots: Vec<VarId> },
    /// A value the call holds, bound to a fresh slot of the caller's.
    Value(Reg),
}

/// The register and slot tables a list's construction extends.
pub trait FrameTables {
    /// A fresh register of type `ty`.
    fn fresh_register(&mut self, ty: Ty) -> Reg;
    /// A fresh slot named `name`, of type `ty`.
    fn fresh_slot(&mut self, name: String, ty: Ty) -> VarId;
    /// Whether the body is lowered MIR, which holds no slot: a value the
    /// construction binds lies in a `pop.stack_allocation` of its own
    /// ([`spill_to_allocation`]).
    fn lowered(&self) -> bool {
        false
    }
}

/// A built list, and what runs around the call passing it.
///
/// `before` runs ahead of the call, `list` is the register the call passes,
/// `ended` marks each slot holding a value the call does not own destroyed
/// once the list is built (only [`MirInstr::MarkDestroyed`]s), and `after`
/// follows the call, keeping the borrowed elements and the call's own
/// temporaries, last to first, and the array live through it (only [`MirInstr::KeepAlive`]s). Concrete MIR holds
/// neither kind of marker.
pub struct VariadicListConstruction {
    pub before: Vec<MirInstr>,
    pub list: Reg,
    pub ended: Vec<MirInstr>,
    pub after: Vec<MirInstr>,
}

/// The `VariadicList[element, owned]` over `elements`, in order, its
/// `origin` the element references' ([`element_origin`]), spelled over
/// `decls`.
///
/// It is built as the call builds it ([`VariadicListConstruction`]): the
/// element references' `!pop.array<size, …>`, empty for an empty call, in
/// the `__passed_varargs__` slot, and the list's `@implicit` constructor
/// called on the slot's `!lit.ref`. `temporaries` are the value elements
/// the call owns and destroys after it: none of an owned list's, which the
/// list destroys, nor one read out of storage its owner keeps.
///
/// # Panics
///
/// When the elements outnumber an `Int`.
pub fn build_variadic_list(
    tables: &mut impl FrameTables,
    decls: ListDecls<'_>,
    element: &Ty,
    owned: bool,
    elements: Vec<ListElement>,
    temporaries: &[Reg],
) -> VariadicListConstruction {
    let reference_ty = element_lit_ref_type(element, owned);
    let mut before = Vec::new();
    let mut after = Vec::new();
    let mut references = Vec::with_capacity(elements.len());
    let mut ended = Vec::new();
    for value in elements {
        match value {
            ListElement::Borrowed { pointer, roots } => {
                references.push(pointer);
                after.extend(roots.into_iter().map(|var| MirInstr::KeepAlive { var }));
            }
            ListElement::Value(value) => {
                let (reference, slot) = bind_value(
                    tables,
                    format!("$list_element_r{}", value.0),
                    (value, element),
                    reference_ty.clone(),
                    &mut before,
                );
                references.push(reference);
                if temporaries.contains(&value) {
                    after.extend(slot.map(|var| MirInstr::KeepAlive { var }));
                } else {
                    ended.extend(slot);
                }
            }
        }
    }
    let length = references.len();
    let array_ty = list_array_type(element, owned, length);
    let array = tables.fresh_register(array_ty.clone());
    before.push(MirInstr::MakeArray {
        dest: array,
        elems: references,
    });
    let (array_reference, array_slot) = bind_value(
        tables,
        "__passed_varargs__".to_string(),
        (array, &array_ty),
        array_lit_ref_type(&array_ty),
        &mut before,
    );
    let list = tables.fresh_register(variadic_list_type(
        decls.list,
        element.clone(),
        owned,
        owned,
        element_origin(owned),
    ));
    before.push(MirInstr::Call {
        dest: list,
        func: FuncRef::named(LangMethod::VariadicListInit.symbol()),
        raises: None,
        args: vec![array_reference],
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        receiver: None,
        instantiated_args: list_constructor_args(decls.constructor, element, owned, length),
        spread: None,
        result: None,
    });
    let ended = ended
        .into_iter()
        .map(|slot| MirInstr::MarkDestroyed {
            place: MirPlace::root(slot, Some(element.clone())),
        })
        .collect();
    // The borrowed elements die last to first, as the pin destroys a call's
    // argument temporaries.
    after.reverse();
    after.extend(array_slot.map(|var| MirInstr::KeepAlive { var }));
    VariadicListConstruction {
        before,
        list,
        ended,
        after,
    }
}

/// One segment of a pack a call concatenates
/// ([`build_concatenated_pack`]).
pub enum PackSegment {
    /// A run of plain operands, each with its type.
    Run(Vec<(ListElement, Ty)>),
    /// The `!lit.ref.pack` an unpacked pack holds, already loaded.
    Unpacked(Reg),
}

/// Bind `value`, of type `ty`, to fresh storage of the frame, named `name`,
/// and address it by a fresh register of type `reference`, a `!lit.ref` to
/// `ty`, the instructions appended to `before`: a slot's `var.store` and
/// `ref.make`, or in a lowered body ([`FrameTables::lowered`]) the
/// allocation, store, and conversion `lower-memory` makes of them. The
/// reference, and the slot, which a lowered body has none of.
fn bind_value(
    tables: &mut impl FrameTables,
    name: String,
    (value, ty): (Reg, &Ty),
    reference: Ty,
    before: &mut Vec<MirInstr>,
) -> (Reg, Option<VarId>) {
    let pointer = tables.fresh_register(reference);
    if tables.lowered() {
        let (_, spill) =
            spill_to_allocation(value, ty, pointer, &mut |ty| tables.fresh_register(ty));
        before.extend(spill);
        return (pointer, None);
    }
    let slot = tables.fresh_slot(name, ty.clone());
    before.push(MirInstr::DefVar {
        var: slot,
        src: value,
        binding_ty: Some(ty.clone()),
        in_place: false,
    });
    before.push(MirInstr::MakeRef {
        dest: pointer,
        place: MirPlace::root(slot, Some(ty.clone())),
    });
    (pointer, Some(slot))
}

/// The lowered ops that spill `value`, of type `ty`, to fresh storage of
/// a lowered body, addressed as `reference`, a `!lit.ref` to `ty`, beside
/// that storage's address.
///
/// They are the storage's `pop.stack_allocation`, the start of the
/// value's lifetime there, the `pop.store` of `value`, and the
/// `pointer.convert` of its address, as `lower-memory` lowers a temporary
/// slot's `var.store` and `ref.make`. The caller ends the lifetime where
/// the value dies. `fresh` mints a register of a type.
fn spill_to_allocation(
    value: Reg,
    ty: &Ty,
    reference: Reg,
    fresh: &mut impl FnMut(Ty) -> Reg,
) -> (Reg, [MirInstr; 4]) {
    let allocation = fresh(Ty::kgen_pointer(ty.clone(), AddressSpaceSlot::GENERIC));
    (
        allocation,
        [
            MirInstr::StackAllocation {
                dest: allocation,
                name: None,
            },
            MirInstr::StackAllocLifetimeStart {
                values: vec![allocation],
            },
            MirInstr::PopStore {
                value,
                pointer: allocation,
            },
            MirInstr::PointerConvert {
                dest: reference,
                value: allocation,
            },
        ],
    )
}
