//! The collectors a call builds for its callee's `*args` and `**kwargs`,
//! the rules the emitter's ops follow.
//!
//! Upstream's call emission gathers the operands a callee's `*args`
//! collects past its regular parameters (`emitRemainingPosOperands`):
//! a heterogeneous `*args: *Ts` takes a `VariadicPack` over a
//! `!lit.ref.pack` of references to them, and a homogeneous `*xs: T` a
//! `VariadicList` over their references. Which operands the collector
//! takes ([`CollectedOperands`]), its kind ([`collector_kind`]), the segments
//! a pack the call concatenates is made of ([`Concatenation`]), the type of
//! the references a pack holds ([`pack_value_type`]) and of an owned pack
//! rebuilt for its callee ([`converted_pack_type`]), and the order the places
//! it borrows are kept live after the call ([`kept_order`]) are decided here,
//! as are the keyword operands a `**kwargs` collector takes
//! ([`collected_keywords`]) and its type ([`keyword_collector_type`]). The
//! types of a list's and a pack's parts are
//! [`mojito_dialect::variadic_list`]'s.
//! [`crate::collectors`] and [`crate::keyword_collectors`] build the ops.

use mojito_dialect::kgen::param::attrs::ParamListConcatAttr;
use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::FORWARDED_KWARGS_NAME;
use mojito_ast::call::{ArgSlot, CallSlots};
use mojito_ast::lang_items::LangItem;
use mojito_common::slot::VarId;
use mojito_dialect::call_contract::CallShape;
use mojito_dialect::instantiation::default_literal;
use mojito_dialect::kgen::declared_params::{DeclaredParams, computed_spread};
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::param::list::known_types;
use mojito_dialect::kgen::param::order::same;
use mojito_dialect::kgen::param::value::PayloadValue;
use mojito_dialect::kgen::parameter_evaluator::parameter_references;
use mojito_dialect::kgen::parameter_replacer::spreads_pack;
use mojito_dialect::kgen::types::{self as kgen, ParamType, ParamTypeBody};
use mojito_dialect::lit::origin::{OriginKey, TypedOrigin};
use mojito_dialect::lit::types::{OriginMutSlot, OriginType, RefPackType, StructType};
use mojito_dialect::mojito::{RuntimePackType, VariadicPackType};
use mojito_dialect::place::Place;
use mojito_dialect::type_facts::names_abstract_self;
use mojito_dialect::types::{PayloadTyArg, dyn_cast, isa};
use mojito_dialect::variadic_list::{
    element_origin, pack_element_types, pack_owned, pack_spread, pack_trait, variadic_pack_type,
};

use crate::call_defaults::DefaultBindings;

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
    pub fn of(matched: &CallSlots, shape: &CallShape, leading: usize) -> Option<Self> {
        let names = shape.names.get(leading..).unwrap_or_default().len();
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
/// ([`collector_kind`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CollectorKind {
    /// A homogeneous `*xs: T`'s `VariadicList` of `T`s.
    List(TypeHandle),
    /// A heterogeneous `*args: *Ts`'s `VariadicPack` of these elements.
    Pack(Vec<TypeHandle>),
}

/// The kind of collector a call builds for a callee of `shape` collecting
/// `element`s, in the caller's binder scope.
///
/// It is `VariadicPack(element)`'s under the call's `bindings`: a bound type
/// pack makes it a pack of its elements, and a closed element a homogeneous
/// collector's list. `None` for a type that is neither.
///
/// A binder of the callee's own the call binds no argument for, or one of the
/// trait a requirement is spelled over, is read off the collected operands'
/// types instead (`operand_types`, each literal materialized), as the
/// elaborator infers it: a type pack is all of them, a homogeneous element the
/// first one.
pub fn collector_kind(
    ctx: &Context,
    (shape, element): (&CallShape, TypeHandle),
    bindings: &DefaultBindings,
    operand_types: impl FnOnce() -> Option<Vec<TypeHandle>>,
) -> Option<CollectorKind> {
    let slot = VariadicPackType::get(ctx, element).into();
    if let Some(closed) = bindings.close_type(ctx, slot)
        && !leaves_unbound(ctx, closed, shape, bindings)
    {
        return match dyn_cast::<VariadicPackType>(ctx, closed) {
            Some(held) => (!spreads_pack(ctx, held.0)).then_some(CollectorKind::List(held.0)),
            None => dyn_cast::<kgen::StructType>(ctx, closed)
                .map(|elements| CollectorKind::Pack(elements.0.clone())),
        };
    }
    let types = operand_types()?;
    if spreads_pack(ctx, element) {
        Some(CollectorKind::Pack(types))
    } else {
        types.into_iter().next().map(CollectorKind::List)
    }
}

/// The type of the keyword collector a call of a callee of `shape` collecting
/// `element`s in `**kwargs` builds, in the caller's binder scope.
///
/// It is `StringDict[element]` under the call's `bindings`, or, when they
/// leave the element open, over the first collected operand's type
/// (`first_type`), its literal materialized, as the elaborator infers it.
pub fn keyword_collector_type(
    ctx: &Context,
    (shape, element): (&CallShape, TypeHandle),
    bindings: &DefaultBindings,
    first_type: impl FnOnce() -> Option<TypeHandle>,
) -> Option<TypeHandle> {
    let element = bindings
        .close_type(ctx, element)
        .filter(|closed| !leaves_unbound(ctx, *closed, shape, bindings))
        .or_else(|| first_type().map(|ty| default_literal(ctx, ty)))?;
    let symbol = LangItem::StringDict.linked().to_string();
    Some(StructType::get(ctx, symbol, vec![PayloadTyArg::Ty(element)]).into())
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
    pub list: TypeHandle,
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
    Run(Vec<(usize, TypeHandle)>),
}

impl Concatenation {
    /// The concatenation a collector of `element` makes under the call's
    /// `bindings`, `unpacked` telling of each operand it gathers whether it
    /// unpacks a pack. `None` when the call binds the callee's pack to no
    /// concatenation of as many lists, or to a run of another length.
    pub fn of(
        ctx: &Context,
        element: TypeHandle,
        bindings: &DefaultBindings,
        unpacked: &[bool],
    ) -> Option<Self> {
        let pack = dyn_cast::<ParamType>(ctx, element)?;
        let ParamTypeBody::Binder { binder, .. } = &pack.0 else {
            return None;
        };
        let (list, spread) = bindings
            .bound
            .iter()
            .find_map(|bound| match bound.argument {
                PayloadTyArg::Ty(ty) if bound.is((&binder.owner, binder.slot)) => {
                    Some((ty, computed_spread(ctx, ty)?))
                }
                _ => None,
            })?;
        let lists = spread.dyn_cast::<ParamListConcatAttr>(ctx)?.lists(ctx)?;
        let operands: Vec<(usize, bool)> = unpacked.iter().copied().enumerate().collect();
        let runs: Vec<&[(usize, bool)]> = operands
            .chunk_by(|(_, left), (_, right)| !left && !right)
            .collect();
        if runs.len() != lists.len() {
            return None;
        }
        let segments = runs
            .into_iter()
            .zip(lists)
            .map(|(run, list)| {
                if let [(index, true)] = run {
                    return Some(Segment::Unpacked(*index));
                }
                let types = known_types(ctx, *list, None).unwrap_or_else(|| {
                    vec![ParamType::get(ctx, ParamTypeBody::Expr(*list)).into()]
                });
                (types.len() == run.len())
                    .then(|| Segment::Run(run.iter().map(|(index, _)| *index).zip(types).collect()))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self { list, segments })
    }

    /// The type of the pack, over `pack`, the parameters `VariadicPack`
    /// declares, for a callee collecting `element`s, its references `mutable`
    /// for a `mut *args`.
    pub fn pack_type(
        &self,
        ctx: &Context,
        pack: &DeclaredParams<'_>,
        element: TypeHandle,
        mutable: bool,
    ) -> TypeHandle {
        let list = PayloadTyArg::Ty(self.list);
        variadic_pack_type(ctx, pack, (element, list), (mutable, false))
    }
}

/// The type of `pack`'s `_value`, the `!lit.ref.pack` it holds.
///
/// It is over the pack's own elements, or their open list, and its own
/// origin, its references `mutable` or not. `None` for a type that is no
/// `VariadicPack`.
pub fn pack_value_type(ctx: &Context, pack: TypeHandle, mutable: bool) -> Option<TypeHandle> {
    let elements =
        pack_element_types(ctx, pack).or_else(|| pack_spread(ctx, pack).map(|list| vec![list]))?;
    let origin =
        dyn_cast::<StructType>(ctx, pack)?
            .args
            .iter()
            .find_map(|argument| match argument {
                PayloadTyArg::Origin { origin, .. } => Some(*origin),
                _ => None,
            })?;
    Some(reference_pack_at(ctx, elements, origin, mutable))
}

/// The type an owned `pack` a call forwards whole (`take(*args^)`) is
/// rebuilt at for a callee collecting `element`s: `pack` at the callee's
/// trait. `None` when the callee takes `pack` as it is.
pub fn converted_pack_type(
    ctx: &Context,
    pack: TypeHandle,
    element: TypeHandle,
) -> Option<TypeHandle> {
    let heterogeneous = isa::<RuntimePackType>(ctx, element) || spreads_pack(ctx, element);
    if pack_owned(ctx, pack) != Some(true) || !heterogeneous {
        return None;
    }
    let held = dyn_cast::<StructType>(ctx, pack)?;
    let (at, own) = held
        .args
        .iter()
        .enumerate()
        .find_map(|(at, argument)| Some((at, trait_value(ctx, argument)?)))?;
    let wanted = pack_trait(ctx, element);
    if trait_value(ctx, &wanted).is_some_and(|wanted| same(ctx, own, wanted)) {
        return None;
    }
    let mut converted = held.args.clone();
    converted[at] = wanted;
    Some(StructType::get(ctx, held.symbol.clone(), converted).into())
}

/// The type of the `!lit.ref.pack` of references to `elements`, `mutable` or
/// not, its origin the pack's own ([`element_origin`]).
pub fn reference_pack_type(ctx: &Context, elements: Vec<TypeHandle>, mutable: bool) -> TypeHandle {
    reference_pack_at(ctx, elements, element_origin(ctx, mutable), mutable)
}

/// What keeps a pack's referents live through its call, in the order the
/// call's postlude keeps them.
///
/// They are each place among `kept` (where a borrowed element lies, or
/// the owner a value element was read out of) and each value slot among
/// `slots`, in the order values dying at one point die
/// ([`mojito_dialect::value_set::ValueSet::rank`]): the function's `arguments` leading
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

/// The type of the `!lit.ref.pack` of references to `elements` under `origin`,
/// `mutable` or not.
fn reference_pack_at(
    ctx: &Context,
    elements: Vec<TypeHandle>,
    origin: OriginKey,
    mutable: bool,
) -> TypeHandle {
    let ty = OriginType::get(ctx, OriginMutSlot::Known(mutable)).into();
    RefPackType::get(ctx, elements, TypedOrigin { origin, ty }).into()
}

/// The trait or composition `argument` is, when it is one.
fn trait_value(ctx: &Context, argument: &PayloadTyArg) -> Option<ParamKey> {
    match argument {
        PayloadTyArg::Val(key) if matches!(key.value(ctx), Some(PayloadValue::Trait(_))) => {
            Some(*key)
        }
        _ => None,
    }
}

/// Whether `closed`, a collector's type under a call's `bindings`, still
/// names one of the own parameters of the callee of `shape` the call binds no
/// argument for, or the abstract `Self` of the trait a requirement is spelled
/// over.
fn leaves_unbound(
    ctx: &Context,
    closed: TypeHandle,
    shape: &CallShape,
    bindings: &DefaultBindings,
) -> bool {
    if names_abstract_self(ctx, closed) {
        return true;
    }
    let Some(params) = &shape.params else {
        return false;
    };
    let Ok(named) = parameter_references(ctx, &PayloadTyArg::Ty(closed)) else {
        return true;
    };
    DeclaredParams::new(ctx, params)
        .arguments_params()
        .any(|param| {
            !bindings.bound.iter().any(|bound| bound.is(param.id()))
                && named.iter().any(|binder| param.is(binder))
        })
}

#[cfg(test)]
mod tests {
    use super::{Bound, CollectedOperands, Concatenation, Segment, kept_order};
    use mojito_dialect::kgen::param::attrs::{ParamDeclRefAttr, ParamListConcatAttr};
    use mojito_dialect::kgen::param::binder::{ParamId, ParamRef};
    use mojito_dialect::kgen::param::list::type_list;
    use mojito_dialect::kgen::param::{ParamKey, PayloadBinder};
    use mojito_dialect::kgen::types::{ParamListType, ParamType, ParamTypeBody};
    use mojito_dialect::lit::types::TraitType;
    use mojito_dialect::named_types;
    use mojito_dialect::place::{Place, Proj};
    use mojito_dialect::types::PayloadTyArg;
    use pliron::context::Context;
    use pliron::r#type::TypeHandle;

    use crate::call_defaults::{BoundParam, DefaultBindings};
    use crate::call_shape::tests::{context, declaration, shape};

    fn collected(
        names: &[&str],
        required: &[bool],
        keyword_only: usize,
        (positional, keywords): (usize, &[&str]),
    ) -> Option<CollectedOperands> {
        let ctx = context();
        let declaration = declaration(&ctx, names, required, Some(keyword_only), true);
        let shape = shape(&ctx, &declaration);
        let matched = shape.match_slots(0, positional, keywords).ok()?;
        CollectedOperands::of(&matched, &shape, 0)
    }

    #[test]
    fn the_overflow_past_the_regular_parameters_is_collected() {
        let collected = collected(&["a", "sep"], &[true, false], 1, (3, &["sep"]));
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
        let collected =
            collected(&["a", "b"], &[true, true], 2, (1, &["b"])).expect("the call binds");
        assert_eq!(
            collected.regular,
            vec![Bound::Positional(0), Bound::Keyword(0)]
        );
        assert_eq!(collected.overflow, [] as [usize; 0]);
        assert_eq!(collected.moved(), vec![0]);
    }

    #[test]
    fn a_regular_parameter_left_to_its_default_keeps_the_operands() {
        assert_eq!(collected(&["a", "b"], &[true, false], 2, (1, &[])), None);
    }

    /// The first parameter of `owner`, `name`.
    fn binder(owner: &str, name: &str) -> PayloadBinder {
        PayloadBinder::from_ref(&ParamRef {
            id: ParamId::new(owner, 0),
            name: name.into(),
        })
    }

    /// The element `*Ts` of a collector, and bindings of `Ts` to the
    /// concatenation of `lists`.
    fn concatenating(ctx: &Context, lists: &[ParamKey]) -> (TypeHandle, DefaultBindings) {
        let element = ParamTypeBody::Binder {
            binder: binder("callee", "*Ts"),
            bounds: Vec::new(),
            callable_bound: None,
            trait_param: None,
        };
        let list = ParamListConcatAttr::get(ctx, lists).expect("the lists concatenate");
        let list = ParamType::get(ctx, ParamTypeBody::Expr(list)).into();
        let bindings = DefaultBindings {
            bound: vec![BoundParam {
                owner: "callee".to_string(),
                slot: 0,
                origin: None,
                argument: PayloadTyArg::Ty(list),
                own: false,
            }],
            self_type: None,
        };
        (ParamType::get(ctx, element).into(), bindings)
    }

    fn open_pack(ctx: &Context, owner: &str) -> ParamKey {
        let any = TraitType::get(ctx, vec!["AnyType".to_string()]).into();
        let list = ParamListType::get(ctx, any).into();
        ParamDeclRefAttr::get(ctx, binder(owner, "Us"), list)
    }

    fn known(ctx: &Context, types: &[fn(&Context) -> TypeHandle]) -> ParamKey {
        let types: Vec<TypeHandle> = types.iter().map(|ty| ty(ctx)).collect();
        type_list(ctx, &types)
    }

    #[test]
    fn each_run_between_unpacks_is_one_segment() {
        let ctx = context();
        let (element, bindings) = concatenating(
            &ctx,
            &[
                known(&ctx, &[named_types::int, named_types::bool]),
                open_pack(&ctx, "caller"),
                open_pack(&ctx, "other"),
                known(&ctx, &[named_types::float64]),
            ],
        );
        let concatenation =
            Concatenation::of(&ctx, element, &bindings, &[false, false, true, true, false])
                .expect("the call concatenates");
        assert_eq!(
            concatenation.segments,
            vec![
                Segment::Run(vec![
                    (0, named_types::int(&ctx)),
                    (1, named_types::bool(&ctx))
                ]),
                Segment::Unpacked(2),
                Segment::Unpacked(3),
                Segment::Run(vec![(4, named_types::float64(&ctx))]),
            ]
        );
    }

    #[test]
    fn a_binding_of_other_segments_is_no_concatenation() {
        let ctx = context();
        let lists = [known(&ctx, &[named_types::int]), open_pack(&ctx, "caller")];
        let (element, bindings) = concatenating(&ctx, &lists);
        let of = |unpacked: &[bool]| Concatenation::of(&ctx, element, &bindings, unpacked);
        assert!(of(&[false, true]).is_some());
        assert_eq!(of(&[false, false, true]), None);
        assert_eq!(of(&[false, true, true]), None);
        assert_eq!(of(&[true]), None);
    }

    #[test]
    fn whole_slots_are_kept_arguments_then_latest_first_once_and_parts_each_time() {
        let ctx = Context::new();
        let int = named_types::int(&ctx);
        let part = |root| {
            let mut place = Place::root(root, Some(int));
            place.project(Proj::Field("x".into()), int);
            place
        };
        let kept = vec![
            Place::root(1, Some(int)),
            part(4),
            Place::root(4, Some(int)),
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
