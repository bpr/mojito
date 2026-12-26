//! The types of a `VariadicList` collector's parts, the rules the emitter's
//! collectors and the elaborator's list displays share.
//!
//! They are the type of each element reference ([`element_lit_ref_type`])
//! and its origin ([`element_origin`]), which a heterogeneous collector's
//! `!lit.ref.pack` holds too, the array a list gathers them in
//! ([`list_array_type`]), and what the list's `@implicit` constructor takes
//! ([`array_lit_ref_type`], [`list_constructor_args`]).

use mojito_types::ct::CtValue;
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::types::{AddressSpaceSlot, ArraySize, ParamDecl, Ty, TyArg, TyKind};

/// The type of one element reference of a list or pack of `element`s.
///
/// A list gathers it in its `!pop.array`, a pack in its
/// `lit.ref.pack.create`: upstream's
/// `Pointer[T, origin]._mlir_lit_ref`, its origin untracked,
/// mutable for an owned list. That origin is the list's or pack's own
/// `origin`, so the list's `_EltPointerType._mlir_lit_ref` is the array's
/// element type, as upstream's constructor argument check fixes it.
pub fn element_lit_ref_type(element: &Ty, owned: bool) -> Ty {
    Ty::lit_ref(RefTy {
        referent: element.clone(),
        origin: element_origin(owned),
        mutability: Mutability::of(owned),
        address_space: AddressSpaceSlot::GENERIC,
    })
}

/// The origin of a list's or pack's element references, and so of the
/// collector over them: untracked, mutable for an owned list or a `mut`
/// pack.
pub const fn element_origin(mutable: bool) -> Origin {
    Origin::Untracked { mutable }
}

/// The type of the `!pop.array` holding the `length` element references of
/// a list of `element`s.
///
/// # Panics
///
/// When `length` does not fit a `u64`.
pub fn list_array_type(element: &Ty, owned: bool, length: usize) -> Ty {
    TyKind::PopArray {
        size: ArraySize::Known(u64::try_from(length).expect("a call's argument count fits a u64")),
        element: element_lit_ref_type(element, owned),
    }
    .into()
}

/// The type of the reference to `array` a list's `@implicit` constructor
/// takes: immutable, its origin untracked.
pub fn array_lit_ref_type(array: &Ty) -> Ty {
    Ty::lit_ref(RefTy {
        referent: array.clone(),
        origin: Origin::Untracked { mutable: false },
        mutability: Mutability::Immutable,
        address_space: AddressSpaceSlot::GENERIC,
    })
}

/// The arguments a list of `length` `element`s calls its `@implicit`
/// constructor at, over `constructor`, that constructor's declared list.
///
/// They are the list's own, its `origin` the element references', then the
/// constructor's `size` and the array's `container_origin`.
///
/// # Panics
///
/// When `length` does not fit an `Int`.
pub fn list_constructor_args(
    constructor: &[ParamDecl],
    element: &Ty,
    owned: bool,
    length: usize,
) -> Vec<TyArg> {
    let length = i64::try_from(length).expect("a call's argument count fits an Int");
    ParamDecl::apply_named(
        constructor,
        &[
            ("elt_is_mutable", TyArg::value(CtValue::Bool(owned))),
            ("origin", TyArg::origin(element_origin(owned))),
            ("T", TyArg::Ty(element.clone())),
            ("is_owned", TyArg::value(CtValue::Bool(owned))),
            ("size", TyArg::value(CtValue::Index(length))),
            (
                "container_origin",
                TyArg::origin(Origin::Untracked { mutable: false }),
            ),
        ],
    )
}
