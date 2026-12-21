//! Pack drops refined per element: upstream's `VariadicPack.__deinit__`
//! unrolling a `comptime for` of `destroy_pointee` over the elements.
//!
//! A pack aggregate has no destructor of its own, so a `drop.var` or
//! `drop.place` of one names none. A `Tuple`'s private storage is
//! upstream's `!kgen.struct`, trivially destructible: its drop destroys
//! nothing, since `Tuple.__deinit__` destroys each element itself. The
//! owning heterogeneous collector (`var *args: *Ts`, the `owned_pack`
//! slot) and an elaborated `RuntimePack` destroy their elements, each in
//! its own step in which destructor insertion names that element's
//! `__del__`, the owning collector's last to first. Here such a drop
//! becomes one `drop.place` per element that runs code, which naming then
//! gives its element's destructor, as a field's. Before `lower-lit`, a
//! whole slot ends after them with a `consume.var`, upstream's exit
//! `mark_destroyed`, which destroys nothing more and which `lower-lit`
//! erases once the lifetime check has read it; a part pack ends with its
//! last element. A drop whose pack type is still symbolic, the spread of a
//! variadic parameter, is no element list yet and stays as it is. The
//! dialects' copy of this step reads the same rule ([`pack_deaths`]).

use crate::mir::{MirBlock, MirFunction, MirInstr, MirOp, MirPlace, Proj, instruction_regions_mut};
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

/// Refine every drop of a concrete pack aggregate in `function` per element.
///
/// Each unnamed `drop.var` and `drop.place`, regions included, of a pack
/// aggregate becomes its [`pack_deaths`]: a `drop.place` per element, then
/// a whole slot's `consume.var`, which `lower-lit` erases.
pub fn refine_pack_drops(
    function: &mut MirFunction,
    owned_pack: Option<VarId>,
    runs_no_code: &dyn Fn(&Ty) -> bool,
) {
    let mut blocks = std::mem::take(&mut function.body);
    Refine {
        function: &*function,
        owned_pack,
        runs_no_code,
    }
    .block(&mut blocks);
    function.body = blocks;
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

struct Refine<'a> {
    function: &'a MirFunction,
    owned_pack: Option<VarId>,
    runs_no_code: &'a dyn Fn(&Ty) -> bool,
}

impl Refine<'_> {
    fn block(&self, block: &mut MirBlock) {
        let instrs = std::mem::take(&mut block.instrs);
        let mut refined = Vec::with_capacity(instrs.len());
        for MirOp { mut instr, loc } in instrs {
            for region in instruction_regions_mut(&mut instr) {
                self.block(region);
            }
            let mut ops = Vec::new();
            self.instruction(instr, &mut ops);
            refined.extend(
                ops.into_iter()
                    .map(|instr| MirOp::located(instr, loc.as_ref())),
            );
        }
        block.instrs = refined;
    }

    /// Push `instruction`, or the deaths refining it.
    fn instruction(&self, instruction: MirInstr, out: &mut Vec<MirInstr>) {
        let place = match &instruction {
            MirInstr::DropVar {
                var,
                destructor: None,
            } => self
                .function
                .var_tys
                .get(var)
                .map(|ty| MirPlace::root(*var, Some(ty.clone()))),
            MirInstr::DropPlace {
                place,
                destructor: None,
            } => Some(place.clone()),
            _ => None,
        };
        let Some(deaths) =
            place.and_then(|place| pack_deaths(&place, self.owned_pack, self.runs_no_code))
        else {
            out.push(instruction);
            return;
        };
        out.extend(deaths.into_iter().map(|death| match death {
            PackDeath::Element(place) => MirInstr::DropPlace {
                place,
                destructor: None,
            },
            PackDeath::End(var) => MirInstr::ConsumeVar { var },
        }));
    }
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
    use crate::mir::MirTerm;
    use mojito_types::param_expr::ParamRef;
    use mojito_types::symbol_ref::SymbolRef;
    use std::collections::HashMap;

    fn noisy() -> Ty {
        TyKind::Struct(SymbolRef::new("Noisy"), Vec::new()).into()
    }

    fn function(var_ty: Ty, instrs: Vec<MirInstr>) -> MirFunction {
        MirFunction {
            body: MirBlock {
                instrs: crate::mir::unlocated(instrs),
                term: MirTerm::Return(None),
            },
            n_vars: 1,
            n_params: 1,
            var_names: vec!["args".into()],
            var_tys: HashMap::from([(0, var_ty)]),
            ..MirFunction::default()
        }
    }

    /// The elements each `drop.place` of `function` drops, and how a
    /// whole slot's pack ends.
    fn shape(function: &MirFunction) -> Vec<String> {
        function
            .body
            .instrs
            .iter()
            .map(|instruction| match &**instruction {
                MirInstr::DropPlace { place, .. } => format!("drop {:?}", place.proj),
                MirInstr::ConsumeVar { var } => format!("consume ${var}"),
                MirInstr::DropVar { var, .. } => format!("drop ${var}"),
                other => format!("{other:?}"),
            })
            .collect()
    }

    fn runs_no_code(ty: &Ty) -> bool {
        ty.is_int()
    }

    #[test]
    fn owned_collector_drops_its_elements_last_to_first() {
        let pack: Ty = TyKind::Tuple(vec![noisy(), Ty::int(), noisy()]).into();
        let mut f = function(
            pack,
            vec![MirInstr::DropVar {
                var: 0,
                destructor: None,
            }],
        );
        refine_pack_drops(&mut f, Some(0), &runs_no_code);
        assert_eq!(
            shape(&f),
            ["drop [ConstIndex(2)]", "drop [ConstIndex(0)]", "consume $0"]
        );
    }

    #[test]
    fn tuple_storage_drop_destroys_no_element() {
        let inner: Ty = TyKind::Tuple(vec![Ty::int(), noisy()]).into();
        let storage: Ty = TyKind::Tuple(vec![noisy(), inner]).into();
        let mut place = MirPlace::root(0, Some(noisy()));
        place.project(Proj::Field("storage".into()), storage.clone());
        let mut f = function(
            noisy(),
            vec![MirInstr::DropPlace {
                place,
                destructor: None,
            }],
        );
        refine_pack_drops(&mut f, None, &runs_no_code);
        assert!(shape(&f).is_empty());
        let mut whole = function(
            storage,
            vec![MirInstr::DropVar {
                var: 0,
                destructor: None,
            }],
        );
        refine_pack_drops(&mut whole, None, &runs_no_code);
        assert_eq!(shape(&whole), ["consume $0"]);
    }

    #[test]
    fn runtime_pack_drops_its_elements_first_to_last() {
        let pack: Ty = TyKind::RuntimePack(vec![noisy(), Ty::int(), noisy()]).into();
        let mut f = function(
            pack,
            vec![MirInstr::DropVar {
                var: 0,
                destructor: None,
            }],
        );
        refine_pack_drops(&mut f, None, &runs_no_code);
        assert_eq!(
            shape(&f),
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
        let mut f = function(
            spread,
            vec![MirInstr::DropVar {
                var: 0,
                destructor: None,
            }],
        );
        refine_pack_drops(&mut f, Some(0), &runs_no_code);
        assert_eq!(shape(&f), ["drop $0"]);
    }
}
