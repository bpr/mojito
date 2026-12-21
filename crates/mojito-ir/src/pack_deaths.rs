//! A pack aggregate's death refined per element: upstream's
//! `VariadicPack.__deinit__` unrolling a `comptime for` of
//! `destroy_pointee` over the elements.
//!
//! A pack aggregate has no destructor of its own, so a `drop.var` or
//! `drop.place` of one names none. A `Tuple`'s private storage is
//! upstream's `!kgen.struct`, trivially destructible: its drop destroys
//! nothing, since `Tuple.__deinit__` destroys each element itself. The
//! owning heterogeneous collector (`var *args: *Ts`, the `owned_pack`
//! slot) and an elaborated `RuntimePack` destroy their elements, each in
//! its own step in which destructor insertion names that element's
//! `__del__`, the owning collector's last to first. Such a drop is one
//! death per element that runs code, then, for a whole slot, its end,
//! upstream's exit `mark_destroyed`, which destroys nothing more; a part
//! pack ends with its last element. A drop whose pack type is still
//! symbolic, the spread of a variadic parameter, is no element list yet.
//! The dialects' drop elaboration refines each pack's death by this rule
//! ([`pack_deaths`]).

use crate::place::{MirPlace, Proj};
use mojito_hir::hir::VarId;
use mojito_types::types::{Ty, TyKind};

/// One step of a pack aggregate's death ([`pack_deaths`]).
#[derive(Debug, Clone)]
pub enum PackDeath {
    /// The death of one element that runs code, its place.
    Element(MirPlace),
    /// The end of the whole slot holding the pack, upstream's exit
    /// `mark_destroyed`.
    End(VarId),
}

/// The deaths a drop of the pack aggregate `place` refines to; `None` when
/// `place` is no pack aggregate whose element list is known.
///
/// They are one per element that runs code (`runs_no_code` answering no),
/// each nested pack refined in turn, in the order its library destructor
/// destroys them, then the end of the pack's slot when `place` is a whole
/// slot. The owning collector `owned_pack`'s elements die last to first,
/// and any other `Tuple` storage destroys none.
pub fn pack_deaths(
    place: &MirPlace,
    owned_pack: Option<VarId>,
    runs_no_code: &dyn Fn(&Ty) -> bool,
) -> Option<Vec<PackDeath>> {
    place.ty.as_ref().and_then(pack_elements)?;
    let mut deaths = Vec::new();
    push_pack_deaths(place, owned_pack, runs_no_code, &mut deaths);
    Some(deaths)
}

/// Push the deaths of the pack `place` ([`pack_deaths`]) onto `out`.
fn push_pack_deaths(
    place: &MirPlace,
    owned_pack: Option<VarId>,
    runs_no_code: &dyn Fn(&Ty) -> bool,
    out: &mut Vec<PackDeath>,
) {
    let Some(elements) = place.ty.as_ref().and_then(pack_elements) else {
        return;
    };
    let owned = Some(place.root) == owned_pack;
    let tuple = place
        .ty
        .as_ref()
        .is_some_and(|ty| matches!(ty.kind(), TyKind::Tuple(_)));
    if owned || !tuple {
        let mut positions: Vec<usize> = (0..elements.len()).collect();
        if place.is_whole_root() && owned {
            positions.reverse();
        }
        for position in positions {
            let element = &elements[position];
            if runs_no_code(element) {
                continue;
            }
            let mut element_place = place.clone();
            element_place.project(Proj::ConstIndex(position), element.clone());
            if pack_elements(element).is_some() {
                push_pack_deaths(&element_place, owned_pack, runs_no_code, out);
            } else {
                out.push(PackDeath::Element(element_place));
            }
        }
    }
    if place.is_whole_root() {
        out.push(PackDeath::End(place.root));
    }
}

/// The element types of a pack aggregate whose element list is known: not
/// the spread of a variadic parameter (`__RuntimeTuple[*Ts]` in its
/// template), whose elements only the elaborator lists.
fn pack_elements(ty: &Ty) -> Option<&[Ty]> {
    match ty.kind() {
        TyKind::Tuple(elements) | TyKind::RuntimePack(elements)
            if !elements.iter().any(|element| {
                matches!(element.kind(), TyKind::Param { binder, .. } if binder.name.starts_with('*'))
            }) =>
        {
            Some(elements)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_types::param_expr::ParamRef;
    use mojito_types::symbol_ref::SymbolRef;

    fn noisy() -> Ty {
        TyKind::Struct(SymbolRef::new("Noisy"), Vec::new()).into()
    }

    /// The deaths of the slot `0`'s place `place`, each element's
    /// projection and how a whole slot ends; `None` for no pack.
    fn shape(place: &MirPlace, owned_pack: Option<VarId>) -> Option<Vec<String>> {
        let deaths = pack_deaths(place, owned_pack, &|ty: &Ty| ty.is_int())?;
        Some(
            deaths
                .into_iter()
                .map(|death| match death {
                    PackDeath::Element(place) => format!("drop {:?}", place.proj),
                    PackDeath::End(var) => format!("consume ${var}"),
                })
                .collect(),
        )
    }

    #[test]
    fn owned_collector_drops_its_elements_last_to_first() {
        let pack: Ty = TyKind::Tuple(vec![noisy(), Ty::int(), noisy()]).into();
        assert_eq!(
            shape(&MirPlace::root(0, Some(pack)), Some(0)).unwrap(),
            ["drop [ConstIndex(2)]", "drop [ConstIndex(0)]", "consume $0"]
        );
    }

    #[test]
    fn tuple_storage_drop_destroys_no_element() {
        let inner: Ty = TyKind::Tuple(vec![Ty::int(), noisy()]).into();
        let storage: Ty = TyKind::Tuple(vec![noisy(), inner]).into();
        let mut place = MirPlace::root(0, Some(noisy()));
        place.project(Proj::Field("storage".into()), storage.clone());
        assert!(shape(&place, None).unwrap().is_empty());
        assert_eq!(
            shape(&MirPlace::root(0, Some(storage)), None).unwrap(),
            ["consume $0"]
        );
    }

    #[test]
    fn runtime_pack_drops_its_elements_first_to_last() {
        let pack: Ty = TyKind::RuntimePack(vec![noisy(), Ty::int(), noisy()]).into();
        assert_eq!(
            shape(&MirPlace::root(0, Some(pack)), None).unwrap(),
            ["drop [ConstIndex(0)]", "drop [ConstIndex(2)]", "consume $0"]
        );
    }

    #[test]
    fn spread_of_a_variadic_parameter_waits_for_the_elaborator() {
        let spread: Ty = TyKind::Tuple(vec![
            TyKind::Param {
                binder: ParamRef::unbound("*Ts"),
                bounds: Vec::new(),
                callable_bound: None,
                trait_param: None,
            }
            .into(),
        ])
        .into();
        assert!(shape(&MirPlace::root(0, Some(spread)), Some(0)).is_none());
    }
}
