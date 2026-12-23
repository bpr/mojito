//! The collector a call builds for its callee's positional `*args`, the
//! rules MIR's argument fill and the emitter share.
//!
//! Upstream's call emission gathers the operands a callee's `*args`
//! collects past its regular parameters (`emitRemainingPosOperands`):
//! a heterogeneous `*args: *Ts` takes a `VariadicPack` over a
//! `!lit.ref.pack` of references to them, and a homogeneous `*xs: T` a
//! `VariadicList` over their references. Which operands the collector
//! takes ([`CollectedOperands`]), its type ([`collector_type`]) and kind
//! ([`CollectorKind`]), the type of each element reference
//! ([`element_lit_ref_type`]), what a list's constructor takes
//! ([`list_array_type`], [`array_lit_ref_type`],
//! [`list_constructor_args`]), and the order the places it borrows are
//! kept live after the call ([`kept_order`]) are decided here; the fill
//! (`mojito_mir`'s `variadics`) and the emitter each build the ops.

use crate::call_defaults::{DefaultBindings, close_parameter_type};
use crate::call_shape::CallShape;
use crate::place::MirPlace;
use mojito_ast::call::{ArgSlot, CallSlots};
use mojito_hir::hir::VarId;
use mojito_types::ct::CtValue;
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::types::{
    AddressSpaceSlot, ArraySize, ParamDecl, Ty, TyArg, TyKind, names_binder, pack_spread,
};

/// The operands a call passes its callee's regular parameters and its
/// positional collector, by the slots the call binds
/// ([`CollectedOperands::of`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CollectedOperands {
    /// Each regular parameter before the keyword-only ones, in order: the
    /// positional or keyword operand it binds.
    pub regular: Vec<Bound>,
    /// The positional operands the collector gathers, in order.
    pub overflow: Vec<usize>,
}

impl CollectedOperands {
    /// The operands `matched`, the slots a call binds against `shape` past
    /// its first `leading` parameters, passes the regular parameters ahead
    /// of the collector and the collector itself, as upstream's call
    /// passes each regular parameter's operand, then the collector of the
    /// rest. `None` when a regular parameter is left to its default, whose
    /// call keeps its operands.
    pub fn of(matched: &CallSlots, shape: &CallShape<'_>, leading: usize) -> Option<Self> {
        let names = shape.param_names.get(leading..).unwrap_or_default().len();
        let limit = shape
            .keyword_only
            .and_then(|limit| limit.checked_sub(leading))
            .unwrap_or(names)
            .min(names);
        let regular = matched
            .slots
            .get(..limit)?
            .iter()
            .map(|slot| match *slot {
                ArgSlot::Positional(index) => Some(Bound::Positional(index)),
                ArgSlot::Keyword(index) => Some(Bound::Keyword(index)),
                ArgSlot::Default => None,
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            regular,
            overflow: matched.positional_overflow.clone(),
        })
    }

    /// The keyword operands that bind a regular parameter, which the call
    /// passes at its position rather than by name.
    pub fn moved(&self) -> Vec<usize> {
        self.regular
            .iter()
            .filter_map(|slot| match slot {
                Bound::Keyword(index) => Some(*index),
                Bound::Positional(_) => None,
            })
            .collect()
    }
}

/// The operand a regular parameter binds: the call's positional operand,
/// or its keyword operand, by index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    Positional(usize),
    Keyword(usize),
}

/// What a collector of type `VariadicPack(…)` is, once closed
/// ([`collector_type`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CollectorKind {
    /// A homogeneous `*xs: T`'s `VariadicList` of `T`s.
    List(Ty),
    /// A heterogeneous `*args: *Ts`'s `VariadicPack` of these elements.
    Pack(Vec<Ty>),
}

impl CollectorKind {
    /// The kind of collector `ty` is; `None` for a type that is neither,
    /// whose call keeps its operands.
    pub fn of(ty: &Ty) -> Option<Self> {
        match ty.kind() {
            TyKind::VariadicPack(element)
                if pack_spread(std::slice::from_ref(element)).is_none() =>
            {
                Some(Self::List(element.clone()))
            }
            TyKind::Tuple(elements) => Some(Self::Pack(elements.clone())),
            _ => None,
        }
    }
}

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
        address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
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

/// The type of the collector a call builds for a callee collecting
/// `element`s, in the caller's binder scope.
///
/// It is `VariadicPack(element)` under the call's `bindings`, which a
/// bound type pack turns into its elements' tuple, and whose closed
/// element is a homogeneous collector's `VariadicList`'s.
///
/// A binder of the callee's own `param_decls` the call binds no argument
/// for, or one of the trait a requirement is spelled over, is read off the
/// collected operands' types instead (`operand_types`, each literal
/// materialized), as the elaborator infers it: a type pack is the tuple of
/// them, a homogeneous element the first one.
pub fn collector_type(
    param_decls: &[ParamDecl],
    element: &Ty,
    bindings: &DefaultBindings,
    operand_types: impl FnOnce() -> Option<Vec<Ty>>,
) -> Option<Ty> {
    let slot = Ty::new(TyKind::VariadicPack(element.clone()));
    let unbound = |closed: &Ty| {
        mojito_types::types::mentions(closed, &|ty| matches!(ty.kind(), TyKind::SelfType))
            || param_decls.iter().any(|decl| {
                !bindings.bound.iter().any(|(own, _)| own.id() == decl.id())
                    && names_binder(closed, &decl.binder())
            })
    };
    if let Some(closed) = close_parameter_type(&slot, &bindings.bound)
        && !unbound(&closed)
    {
        return Some(closed);
    }
    let types = operand_types()?;
    if pack_spread(std::slice::from_ref(element)).is_some() {
        Some(Ty::new(TyKind::Tuple(types)))
    } else {
        types
            .into_iter()
            .next()
            .map(|first| Ty::new(TyKind::VariadicPack(first)))
    }
}

/// What keeps a pack's referents live through its call, in the order the
/// call's postlude keeps them.
///
/// They are each place among `kept` (where a borrowed element lies, or
/// the owner a value element was read out of) and each value slot among
/// `slots`, the latest-declared root first. A whole slot
/// is kept alive (`None`), once per run of them; a part of one is
/// referenced again (`Some`), so its other parts die where they are last
/// used.
pub fn kept_order(kept: Vec<MirPlace>, slots: Vec<VarId>) -> Vec<(VarId, Option<MirPlace>)> {
    let mut lived: Vec<(VarId, Option<MirPlace>)> = kept
        .into_iter()
        .map(|place| {
            let part = !place.proj.is_empty();
            (place.root, part.then_some(place))
        })
        .chain(slots.into_iter().map(|slot| (slot, None)))
        .collect();
    lived.sort_by_key(|(var, _)| std::cmp::Reverse(*var));
    lived.dedup_by(|left, right| left.0 == right.0 && left.1.is_none() && right.1.is_none());
    lived
}

#[cfg(test)]
mod tests {
    use super::{Bound, CollectedOperands, kept_order};
    use crate::call_shape::CallShape;
    use crate::place::{MirPlace, Proj};
    use mojito_ast::call::CallLayout;
    use mojito_types::types::Ty;
    use std::borrow::Cow;

    fn shape<'a>(
        names: &'a [String],
        required: &'a [bool],
        keyword_only: Option<usize>,
    ) -> CallShape<'a> {
        CallShape {
            param_names: names,
            required,
            positional_only: None,
            keyword_only,
            variadic: None,
            variadic_convention: None,
            kw_variadic: None,
            param_decls: Cow::Borrowed(&[]),
            layout: CallLayout::new(names.len(), Some(keyword_only), false),
        }
    }

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_string()).collect()
    }

    fn collected(
        names: &[String],
        required: &[bool],
        keyword_only: Option<usize>,
        (positional, keywords): (usize, &[&str]),
    ) -> Option<CollectedOperands> {
        let ty = Ty::int();
        let mut shape = shape(names, required, keyword_only);
        shape.variadic = Some(&ty);
        let matched = shape.match_slots(0, positional, keywords).ok()?;
        CollectedOperands::of(&matched, &shape, 0)
    }

    #[test]
    fn the_overflow_past_the_regular_parameters_is_collected() {
        let params = names(&["a", "sep"]);
        let collected = collected(&params, &[true, false], Some(1), (3, &["sep"]));
        assert_eq!(
            collected,
            Some(CollectedOperands {
                regular: vec![Bound::Positional(0)],
                overflow: vec![1, 2],
            })
        );
    }

    #[test]
    fn a_keyword_filling_a_regular_parameter_moves_ahead_of_the_collector() {
        let params = names(&["a", "b"]);
        let collected =
            collected(&params, &[true, true], Some(2), (1, &["b"])).expect("the call binds");
        assert_eq!(
            collected.regular,
            vec![Bound::Positional(0), Bound::Keyword(0)]
        );
        assert!(collected.overflow.is_empty());
        assert_eq!(collected.moved(), vec![0]);
    }

    #[test]
    fn a_regular_parameter_left_to_its_default_keeps_the_operands() {
        let params = names(&["a", "b"]);
        assert_eq!(collected(&params, &[true, false], Some(2), (1, &[])), None);
    }

    #[test]
    fn whole_slots_are_kept_latest_first_once_and_parts_each_time() {
        let part = |root| {
            let mut place = MirPlace::root(root, Some(Ty::int()));
            place.project(Proj::Field("x".into()), Ty::int());
            place
        };
        let kept = vec![
            MirPlace::root(1, Some(Ty::int())),
            part(4),
            MirPlace::root(4, Some(Ty::int())),
            part(4),
        ];
        let order: Vec<(u32, bool)> = kept_order(kept, vec![7, 1])
            .into_iter()
            .map(|(var, place)| (var, place.is_some()))
            .collect();
        assert_eq!(
            order,
            vec![(7, false), (4, true), (4, false), (4, true), (1, false)]
        );
    }
}
