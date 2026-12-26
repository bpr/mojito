//! A pack aggregate's death refined per element: upstream's
//! `VariadicPack.__deinit__` unrolling a `comptime for` of
//! `destroy_pointee` over the elements.
//!
//! A pack aggregate has no destructor of its own, so a `mojito.destroy`
//! of one names none. A `Tuple`'s private storage is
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

use mojito_common::slot::VarId;
use pliron::context::Context;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use crate::kgen::types::{ParamType, ParamTypeBody, StructType};
use crate::mojito::RuntimePackType;
use crate::place::{Place, Proj};
use crate::types::{dyn_cast, isa};

/// One step of a pack aggregate's death ([`pack_deaths`]).
#[derive(Debug, Clone)]
pub enum PackDeath {
    /// The death of one element that runs code, its place.
    Element(Place),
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
///
/// # Errors
///
/// An element type `runs_no_code` does not read.
pub fn pack_deaths(
    ctx: &Context,
    place: &Place,
    owned_pack: Option<VarId>,
    runs_no_code: &dyn Fn(TypeHandle) -> Result<bool>,
) -> Result<Option<Vec<PackDeath>>> {
    if place.ty.and_then(|ty| pack_elements(ctx, ty)).is_none() {
        return Ok(None);
    }
    let mut deaths = Vec::new();
    push_pack_deaths(ctx, place, owned_pack, runs_no_code, &mut deaths)?;
    Ok(Some(deaths))
}

/// Push the deaths of the pack `place` ([`pack_deaths`]) onto `out`.
fn push_pack_deaths(
    ctx: &Context,
    place: &Place,
    owned_pack: Option<VarId>,
    runs_no_code: &dyn Fn(TypeHandle) -> Result<bool>,
    out: &mut Vec<PackDeath>,
) -> Result<()> {
    let Some(elements) = place.ty.and_then(|ty| pack_elements(ctx, ty)) else {
        return Ok(());
    };
    let owned = Some(place.root) == owned_pack;
    let tuple = place.ty.is_some_and(|ty| isa::<StructType>(ctx, ty));
    if owned || !tuple {
        let mut positions: Vec<usize> = (0..elements.len()).collect();
        if place.is_whole_root() && owned {
            positions.reverse();
        }
        for position in positions {
            let element = elements[position];
            if runs_no_code(element)? {
                continue;
            }
            let mut element_place = place.clone();
            element_place.project(Proj::ConstIndex(position), element);
            if pack_elements(ctx, element).is_some() {
                push_pack_deaths(ctx, &element_place, owned_pack, runs_no_code, out)?;
            } else {
                out.push(PackDeath::Element(element_place));
            }
        }
    }
    if place.is_whole_root() {
        out.push(PackDeath::End(place.root));
    }
    Ok(())
}

/// The element types of a pack aggregate whose element list is known: not
/// the spread of a variadic parameter (`__RuntimeTuple[*Ts]` in its
/// template), whose elements only the elaborator lists.
fn pack_elements(ctx: &Context, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
    let elements = dyn_cast::<StructType>(ctx, ty)
        .map(|storage| storage.0.clone())
        .or_else(|| dyn_cast::<RuntimePackType>(ctx, ty).map(|pack| pack.0.clone()))?;
    let spreads = |element: &TypeHandle| {
        dyn_cast::<ParamType>(ctx, *element).is_some_and(|param| {
            matches!(&param.0, ParamTypeBody::Binder { binder, .. } if binder.name.starts_with('*'))
        })
    };
    (!elements.iter().any(spreads)).then_some(elements)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_types::param_expr::ParamRef;
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::{Ty, TyKind};

    use crate::types::import_type;

    fn context() -> Context {
        let mut ctx = Context::new();
        crate::register(&mut ctx).expect("registers");
        ctx
    }

    fn noisy() -> Ty {
        TyKind::Struct(SymbolRef::new("Noisy"), Vec::new()).into()
    }

    /// The slot `0`, of type `ty`.
    fn slot(ctx: &Context, ty: &Ty) -> Place {
        Place::root(0, Some(import_type(ctx, ty).expect("imports")))
    }

    /// The deaths of the slot `0`'s place `place`, each element's
    /// projection and how a whole slot ends; `None` for no pack.
    fn shape(ctx: &Context, place: &Place, owned_pack: Option<VarId>) -> Option<Vec<String>> {
        let int = import_type(ctx, &Ty::int()).expect("imports");
        let deaths = pack_deaths(ctx, place, owned_pack, &|ty| Ok(ty == int)).expect("reads")?;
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
        let ctx = context();
        let pack: Ty = TyKind::Tuple(vec![noisy(), Ty::int(), noisy()]).into();
        assert_eq!(
            shape(&ctx, &slot(&ctx, &pack), Some(0)).unwrap(),
            ["drop [ConstIndex(2)]", "drop [ConstIndex(0)]", "consume $0"]
        );
    }

    #[test]
    fn tuple_storage_drop_destroys_no_element() {
        let ctx = context();
        let inner: Ty = TyKind::Tuple(vec![Ty::int(), noisy()]).into();
        let storage: Ty = TyKind::Tuple(vec![noisy(), inner]).into();
        let mut place = slot(&ctx, &noisy());
        place.project(
            Proj::Field("storage".into()),
            import_type(&ctx, &storage).expect("imports"),
        );
        assert_eq!(
            shape(&ctx, &place, None).unwrap(),
            [] as [std::string::String; 0]
        );
        assert_eq!(
            shape(&ctx, &slot(&ctx, &storage), None).unwrap(),
            ["consume $0"]
        );
    }

    #[test]
    fn runtime_pack_drops_its_elements_first_to_last() {
        let ctx = context();
        let pack: Ty = TyKind::RuntimePack(vec![noisy(), Ty::int(), noisy()]).into();
        assert_eq!(
            shape(&ctx, &slot(&ctx, &pack), None).unwrap(),
            ["drop [ConstIndex(0)]", "drop [ConstIndex(2)]", "consume $0"]
        );
    }

    #[test]
    fn spread_of_a_variadic_parameter_waits_for_the_elaborator() {
        let ctx = context();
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
        assert!(shape(&ctx, &slot(&ctx, &spread), Some(0)).is_none());
    }
}
