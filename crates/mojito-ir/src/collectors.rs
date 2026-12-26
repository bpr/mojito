//! The collectors a call builds for its callee's `*args` and `**kwargs`,
//! the rules the emitter and the elaborator's list displays share.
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
//! [`list_constructor_args`]), the segments a pack the call concatenates
//! is made of ([`Concatenation`]), the type of the references a pack
//! holds ([`pack_value_type`]) and of an owned pack rebuilt for its
//! callee ([`converted_pack_type`]), and the order the places it borrows
//! are kept live after the call ([`kept_order`]) are decided here, as are
//! the keyword operands a `**kwargs` collector takes
//! ([`collected_keywords`]) and its type ([`keyword_collector_type`]).
//! `mojito-emit` and `mojito-dialect`'s `list_displays` build the ops.

use crate::call_defaults::{DefaultBindings, close_parameter_type};
use crate::call_shape::CallShape;
use crate::place::Place;
use mojito_ast::ast::{ArgConvention, FORWARDED_KWARGS_NAME};
use mojito_ast::call::{ArgSlot, CallSlots};
use mojito_ast::lang_items::LangItem;
use mojito_hir::hir::VarId;
use mojito_types::ct::CtValue;
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::param_expr::ParamKind;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    AddressSpaceSlot, ArraySize, CollectorDecls, ParamDecl, Ty, TyArg, TyKind,
    collector_pack_spread, default_literal, list_spread, list_spread_elements, names_binder,
    pack_spread, spread_variadic_pack_type, variadic_collector_type, variadic_pack_elements,
    variadic_pack_owned,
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
    if let Some(closed) = close_parameter_type(&slot, &bindings.bound)
        && !leaves_unbound(&closed, param_decls, bindings)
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

/// The type of the keyword collector a call of a callee collecting
/// `element`s in `**kwargs` builds, in the caller's binder scope.
///
/// It is `StringDict[element]` under the call's `bindings`, or, when they
/// leave the element open, over the first collected operand's type
/// (`first_type`), its literal materialized, as the elaborator infers it.
pub fn keyword_collector_type(
    param_decls: &[ParamDecl],
    element: &Ty,
    bindings: &DefaultBindings,
    first_type: impl FnOnce() -> Option<Ty>,
) -> Option<Ty> {
    let element = close_parameter_type(element, &bindings.bound)
        .filter(|closed| !leaves_unbound(closed, param_decls, bindings))
        .or_else(|| first_type().as_ref().map(default_literal))?;
    Some(Ty::new(TyKind::Struct(
        SymbolRef::from(LangItem::StringDict),
        vec![TyArg::Ty(element)],
    )))
}

/// The keyword operands the collector a call builds for its callee's
/// `**kwargs` gathers, by index among `keywords`' names.
///
/// They are those `matched`, the slots the call binds, leaves to no
/// parameter, in call order. `None` for a call forwarding a collector whole
/// (`**kwargs^`), which it passes as it is.
pub fn collected_keywords<'m>(matched: &'m CallSlots, keywords: &[&str]) -> Option<&'m [usize]> {
    let collected = &matched.keyword_overflow;
    (!collected
        .iter()
        .any(|&index| keywords[index] == FORWARDED_KWARGS_NAME))
    .then_some(collected)
}

/// The pack a call concatenates for its callee's `*args: *Ts` from plain
/// operands and unpacked packs (`show(0, *args, 9)`), as upstream's
/// `emitConcatenatedPack` reads its segments off the bound pack type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Concatenation {
    /// The spread of the lists' concatenation the call binds the callee's
    /// pack to.
    pub list: Ty,
    /// Its segments, in the operands' order.
    pub segments: Vec<Segment>,
}

/// One segment of a [`Concatenation`], its operands by index among those
/// the collector gathers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Segment {
    /// The pack an operand unpacks.
    Unpacked(usize),
    /// A run of plain operands, each with its element's type.
    Run(Vec<(usize, Ty)>),
}

impl Concatenation {
    /// The concatenation a collector of `element` makes under the call's
    /// `bindings`, `unpacked` telling of each operand it gathers whether it
    /// unpacks a pack. `None` when the call binds the callee's pack to no
    /// concatenation of as many lists, or to a run of another length.
    pub fn of(element: &Ty, bindings: &DefaultBindings, unpacked: &[bool]) -> Option<Self> {
        let TyKind::Param { binder, .. } = element.kind() else {
            return None;
        };
        let list = bindings
            .bound
            .iter()
            .find_map(|(decl, argument)| match argument {
                TyArg::Ty(ty) if decl.id() == &binder.id && list_spread(ty).is_some() => Some(ty),
                _ => None,
            })?;
        let ParamKind::ListConcat { lists } = list_spread(list)?.kind() else {
            return None;
        };
        let operands: Vec<(usize, bool)> = unpacked.iter().copied().enumerate().collect();
        let runs: Vec<&[(usize, bool)]> = operands
            .chunk_by(|(_, left), (_, right)| !left && !right)
            .collect();
        if runs.len() != lists.len() {
            return None;
        }
        let segments = runs
            .into_iter()
            .zip(lists.iter())
            .map(|(run, list)| {
                if let [(index, true)] = run {
                    return Some(Segment::Unpacked(*index));
                }
                let types = list_spread_elements(list).ok()?;
                (types.len() == run.len())
                    .then(|| Segment::Run(run.iter().map(|(index, _)| *index).zip(types).collect()))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            list: list.clone(),
            segments,
        })
    }

    /// The type of the pack, for a callee collecting `element`s, its
    /// references `mutable` for a `mut *args`.
    pub fn pack_type(&self, decls: CollectorDecls<'_>, element: &Ty, mutable: bool) -> Ty {
        spread_variadic_pack_type(
            decls.pack,
            element,
            &self.list,
            mutable,
            element_origin(mutable),
        )
    }

    /// The type of the `lit.ref.pack.concat` the pack is made over.
    pub fn references_type(&self, mutable: bool) -> Ty {
        TyKind::LitRefPack {
            elements: vec![self.list.clone()],
            origin: element_origin(mutable),
            mutability: Mutability::of(mutable),
        }
        .into()
    }
}

/// The type of `pack`'s `_value`, the `!lit.ref.pack` it holds.
///
/// It is over the pack's own elements, or their open list, and its own
/// origin, at `mutability`. `None` for a type that is no `VariadicPack`.
pub fn pack_value_type(pack: &Ty, mutability: Mutability) -> Option<Ty> {
    let elements = variadic_pack_elements(pack.kind())
        .or_else(|| collector_pack_spread(pack).map(|list| vec![list.clone()]))?;
    let TyKind::Struct(_, arguments) = pack.kind() else {
        return None;
    };
    let origin = arguments.iter().find_map(|argument| match argument {
        TyArg::Origin(origin, ..) => Some(origin.clone()),
        _ => None,
    })?;
    Some(
        TyKind::LitRefPack {
            elements,
            origin,
            mutability,
        }
        .into(),
    )
}

/// The type an owned `pack` a call forwards whole (`take(*args^)`) is
/// rebuilt at for a callee collecting `element`s: `pack` at the callee's
/// trait. `None` when the callee takes `pack` as it is.
pub fn converted_pack_type(pack: &Ty, element: &Ty, decls: CollectorDecls<'_>) -> Option<Ty> {
    let trait_of = |ty: &Ty| match ty.kind() {
        TyKind::Struct(_, arguments) => arguments
            .iter()
            .position(|argument| matches!(argument.as_value(), Some(CtValue::Trait(_))))
            .map(|at| (at, arguments[at].clone())),
        _ => None,
    };
    if variadic_pack_owned(pack.kind()) != Some(true) {
        return None;
    }
    let callee = variadic_collector_type(decls, element.clone(), Some(ArgConvention::Var));
    let (at, own) = trait_of(pack)?;
    let (_, wanted) = trait_of(&callee)?;
    let TyKind::Struct(name, arguments) = pack.kind() else {
        return None;
    };
    (own != wanted).then(|| {
        let mut converted = arguments.clone();
        converted[at] = wanted;
        TyKind::Struct(name.clone(), converted).into()
    })
}

/// What keeps a pack's referents live through its call, in the order the
/// call's postlude keeps them.
///
/// They are each place among `kept` (where a borrowed element lies, or
/// the owner a value element was read out of) and each value slot among
/// `slots`, in the order values dying at one point die
/// ([`crate::value_set::ValueSet::rank`]): the function's `arguments` leading
/// slots first, then the others, the latest-declared root first in each. A
/// whole slot is kept alive (`None`), once per run of them; a part of one is
/// referenced again (`Some`), so its other parts die where they are last used.
pub fn kept_order(
    kept: Vec<Place>,
    slots: Vec<VarId>,
    arguments: usize,
) -> Vec<(VarId, Option<Place>)> {
    let mut lived: Vec<(VarId, Option<Place>)> = kept
        .into_iter()
        .map(|place| {
            let part = !place.proj.is_empty();
            (place.root, part.then_some(place))
        })
        .chain(slots.into_iter().map(|slot| (slot, None)))
        .collect();
    lived.sort_by_key(|(var, _)| std::cmp::Reverse(((*var as usize) < arguments, *var)));
    lived.dedup_by(|left, right| left.0 == right.0 && left.1.is_none() && right.1.is_none());
    lived
}

/// Whether `closed`, a collector's type under a call's `bindings`, still
/// names one of the callee's own `param_decls` the call binds no argument
/// for, or the abstract `Self` of the trait a requirement is spelled over.
fn leaves_unbound(closed: &Ty, param_decls: &[ParamDecl], bindings: &DefaultBindings) -> bool {
    mojito_types::types::mentions(closed, &|ty| matches!(ty.kind(), TyKind::SelfType))
        || param_decls.iter().any(|decl| {
            !bindings.bound.iter().any(|(own, _)| own.id() == decl.id())
                && names_binder(closed, &decl.binder())
        })
}

#[cfg(test)]
mod tests {
    use super::{Bound, CollectedOperands, Concatenation, Segment, kept_order};
    use crate::call_defaults::DefaultBindings;
    use crate::call_shape::CallShape;
    use crate::place::{Place, Proj};
    use mojito_ast::call::CallLayout;
    use mojito_types::param_expr::{MetaTy, ParamContext, ParamExpr, ParamId, ParamRef};
    use mojito_types::types::{DependentType, ParamDecl, Ty, TyArg, TyKind};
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
        assert_eq!(collected.overflow, [] as [usize; 0]);
        assert_eq!(collected.moved(), vec![0]);
    }

    #[test]
    fn a_regular_parameter_left_to_its_default_keeps_the_operands() {
        let params = names(&["a", "b"]);
        assert_eq!(collected(&params, &[true, false], Some(2), (1, &[])), None);
    }

    /// The element `*Ts` of a collector, and bindings of `Ts` to the
    /// concatenation of `lists`.
    fn concatenating(lists: &[ParamExpr]) -> (Ty, DefaultBindings) {
        let id = ParamId::new("callee", 0);
        let element = Ty::from(TyKind::Param {
            binder: ParamRef {
                id: id.clone(),
                name: "*Ts".into(),
            },
            bounds: Vec::new(),
            callable_bound: None,
            trait_param: None,
        });
        let decl = ParamDecl::Type {
            id,
            name: "Ts".to_string(),
            bounds: Vec::new(),
            trait_param: None,
            callable_bound: None,
            default: None,
            infer_only: false,
            keyword_only: false,
            variadic: true,
            constraints: Vec::new(),
        };
        let list = ParamContext::detached()
            .list_concat(lists)
            .expect("the lists concatenate");
        let list = Ty::from(TyKind::Dependent(DependentType::Parameter(list)));
        let bindings = DefaultBindings {
            bound: vec![(decl, TyArg::Ty(list))],
            self_type: None,
        };
        (element, bindings)
    }

    fn open_pack(owner: &str) -> ParamExpr {
        ParamContext::detached().decl_ref(ParamId::new(owner, 0), "Us", MetaTy::type_list())
    }

    fn known(types: &[Ty]) -> ParamExpr {
        ParamContext::detached().type_list(types.to_vec())
    }

    #[test]
    fn each_run_between_unpacks_is_one_segment() {
        let (element, bindings) = concatenating(&[
            known(&[Ty::int(), Ty::bool()]),
            open_pack("caller"),
            open_pack("other"),
            known(&[Ty::float64()]),
        ]);
        let concatenation =
            Concatenation::of(&element, &bindings, &[false, false, true, true, false])
                .expect("the call concatenates");
        assert_eq!(
            concatenation.segments,
            vec![
                Segment::Run(vec![(0, Ty::int()), (1, Ty::bool())]),
                Segment::Unpacked(2),
                Segment::Unpacked(3),
                Segment::Run(vec![(4, Ty::float64())]),
            ]
        );
    }

    #[test]
    fn a_binding_of_other_segments_is_no_concatenation() {
        let (element, bindings) = concatenating(&[known(&[Ty::int()]), open_pack("caller")]);
        let of = |unpacked: &[bool]| Concatenation::of(&element, &bindings, unpacked);
        assert!(of(&[false, true]).is_some());
        assert_eq!(of(&[false, false, true]), None);
        assert_eq!(of(&[false, true, true]), None);
        assert_eq!(of(&[true]), None);
    }

    #[test]
    fn whole_slots_are_kept_arguments_then_latest_first_once_and_parts_each_time() {
        let part = |root| {
            let mut place = Place::root(root, Some(Ty::int()));
            place.project(Proj::Field("x".into()), Ty::int());
            place
        };
        let kept = vec![
            Place::root(1, Some(Ty::int())),
            part(4),
            Place::root(4, Some(Ty::int())),
            part(4),
        ];
        let order: Vec<(u32, bool)> = kept_order(kept, vec![7, 1, 0], 1)
            .into_iter()
            .map(|(var, place)| (var, place.is_some()))
            .collect();
        assert_eq!(
            order,
            vec![
                (0, false),
                (7, false),
                (4, true),
                (4, false),
                (4, true),
                (1, false)
            ]
        );
    }
}
