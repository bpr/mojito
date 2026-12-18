//! Drops naming no destructor written as the destructor calls their type's
//! parts run.
//!
//! Upstream leaves no drop for a backend to interpret by type: destructor
//! insertion calls the `__del__` of each dying value, a struct's synthesized
//! one destroys its fields, `_DefaultVariantStorage.__deinit__` tests the
//! discriminant against each alternative and destroys the active payload
//! through its pointer, and a trivially destructible value gets no call. The
//! elaborator runs this on each instance once every drop of a struct with a
//! destructor names it: a drop still naming none is the drop of a value
//! whose type the backends used to walk. It becomes the drops of its parts,
//! each naming its own destructor, which `drop_calls.rs` then writes as the
//! calls: a struct with no destructor destroys its fields, compiler-private
//! tuple and pack storage its elements, and `Variant` storage, under a
//! `variant.is` test of each alternative whose destroy runs code, that
//! alternative's payload ([`Proj::Variant`]). Any other part runs no code,
//! so a drop of a value no part of which names a destructor is erased.

use super::{
    Const, MirBlock, MirFunction, MirInstr, MirPlace, MirTerm, Proj, Reg, VarId, fresh_register,
    instruction_regions_mut, unlocated,
};
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind, VariantIndex};
use std::collections::HashSet;

/// What [`expand_by_type_drops`] asks of the elaborator about a struct.
pub trait DropParts {
    /// Whether the struct instance `ty` is `IsTriviallyDeinitable`, so its
    /// destroy calls nothing, as upstream calls no destructor whose
    /// `__unsafe_is_trivially_deinitable` witness holds.
    fn trivially_deinitable(&mut self, ty: &Ty) -> bool;
    /// The destructor instance of the struct `ty`, demanded, or `None` when
    /// it has none.
    fn destructor(&mut self, ty: &Ty) -> Option<SymbolRef>;
    /// The fields of the struct `ty` at its arguments, in declaration
    /// order, or `None` when its layout is unknown.
    fn fields(&mut self, ty: &Ty) -> Option<Vec<(String, Ty)>>;
}

/// Replace every drop of `function` naming no destructor, in its regions
/// too, by the named drops of its parts.
///
/// A drop no part of which runs code is erased. One whose parts cannot be
/// named stays, and concrete verification refuses it.
pub fn expand_by_type_drops(function: &mut MirFunction, parts: &mut dyn DropParts) {
    let zero = super::pointer_consumes::zero_constants(&function.body);
    let mut body = std::mem::take(&mut function.body);
    expand_block(&mut body, function, parts, &zero);
    function.body = body;
}

/// The named drops destroying, part by part, the storage of type `element`
/// that the reference `pointer` addresses; `None` when a part cannot be
/// named.
///
/// It is how `expand_by_type_drops` writes an unnamed `pointer.destroy`: a
/// `pointer.convert` of the reference to a `!kgen.pointer`, then `Variant`
/// storage's tag tests, each destroying its payload as
/// `_DefaultVariantStorage.__deinit__` does. Every register is minted in
/// `function`, the address's first.
pub fn destroy_storage_by_parts(
    function: &mut MirFunction,
    pointer: Reg,
    element: &Ty,
    parts: &mut dyn DropParts,
) -> Option<Vec<MirInstr>> {
    let address = fresh_register(
        function,
        Ty::kgen_pointer(element.clone(), AddressSpaceSlot::GENERIC),
        None,
    );
    let mut expansion = vec![MirInstr::PointerConvert {
        dest: address,
        value: pointer,
    }];
    destroy(
        Target::Address(address),
        element,
        function,
        parts,
        &mut expansion,
    )
    .then_some(expansion)
}

/// What a drop destroys: a whole slot, a part of one, an owned register,
/// or the storage a `!kgen.pointer` addresses in a lowered body.
#[derive(Clone)]
enum Target {
    Var(VarId),
    Place(MirPlace),
    Reg(Reg),
    Address(Reg),
}

impl Target {
    /// The place a part of this target is reached through, for a slot or a
    /// place; `None` for a register, whose parts are read out of it.
    fn place(&self, function: &MirFunction) -> Option<MirPlace> {
        match self {
            Self::Var(var) => Some(MirPlace::root(*var, function.var_tys.get(var).cloned())),
            Self::Place(place) => Some(place.clone()),
            Self::Reg(_) | Self::Address(_) => None,
        }
    }

    /// The drop of this target, of type `ty`, naming `destructor`, pushed
    /// to `out`. Storage at an address is destroyed through it
    /// (`pointer.destroy`), as upstream's destructor call consumes it.
    fn named_drop(
        self,
        ty: &Ty,
        destructor: SymbolRef,
        function: &mut MirFunction,
        out: &mut Vec<MirInstr>,
    ) {
        let destructor = Some(destructor);
        let drop = match self {
            Self::Var(var) => MirInstr::DropVar { var, destructor },
            Self::Place(place) => MirInstr::DropPlace { place, destructor },
            Self::Reg(reg) => MirInstr::Drop { reg, destructor },
            Self::Address(address) => {
                let pointer = fresh_register(function, mutable_reference(ty), None);
                out.push(MirInstr::PointerConvert {
                    dest: pointer,
                    value: address,
                });
                let index = fresh_register(function, Ty::int(), None);
                out.push(MirInstr::Const {
                    dest: index,
                    k: Const::Int(0),
                });
                MirInstr::PointerStorageDestroy {
                    dest: fresh_register(function, Ty::none(), None),
                    pointer,
                    index,
                    element: ty.clone(),
                    destructor,
                }
            }
        };
        out.push(drop);
    }
}

/// Expand the drops of `block` and of its regions.
fn expand_block(
    block: &mut MirBlock,
    function: &mut MirFunction,
    parts: &mut dyn DropParts,
    zero: &HashSet<u32>,
) {
    let instructions = std::mem::take(&mut block.instrs);
    block.instrs = Vec::with_capacity(instructions.len());
    for mut instruction in instructions {
        for region in instruction_regions_mut(&mut instruction) {
            expand_block(region, function, parts, zero);
        }
        let (target, ty) = match &*instruction {
            MirInstr::DropVar {
                var,
                destructor: None,
            } => (Target::Var(*var), function.var_tys.get(var).cloned()),
            MirInstr::DropPlace {
                place,
                destructor: None,
            } => (Target::Place(place.clone()), place.ty.clone()),
            MirInstr::Drop {
                reg,
                destructor: None,
            } => (Target::Reg(*reg), function.reg_types.get(&reg.0).cloned()),
            MirInstr::PointerStorageDestroy {
                pointer,
                index,
                element,
                destructor: None,
                ..
            } if zero.contains(&index.0) => {
                match destroy_storage_by_parts(function, *pointer, element, parts) {
                    Some(expansion) => block.instrs.extend(instruction.replacing(expansion)),
                    None => block.instrs.push(instruction),
                }
                continue;
            }
            _ => {
                block.instrs.push(instruction);
                continue;
            }
        };
        let mut expansion = Vec::new();
        match ty {
            Some(ty) if destroy(target, &ty, function, parts, &mut expansion) => {
                block.instrs.extend(instruction.replacing(expansion));
            }
            _ => block.instrs.push(instruction),
        }
    }
}

/// Whether destroying a value of `ty` runs code: a struct that is not
/// trivially deinitable and names a destructor, or a part that does. `None`
/// when a struct's layout is unknown.
fn runs_code(ty: &Ty, parts: &mut dyn DropParts) -> Option<bool> {
    match ty.kind() {
        struct_ty if struct_ty.as_non_simd_struct().is_some() => {
            if parts.trivially_deinitable(ty) {
                return Some(false);
            }
            if parts.destructor(ty).is_some() {
                return Some(true);
            }
            any_runs_code(parts.fields(ty)?.iter().map(|(_, field)| field), parts)
        }
        TyKind::Tuple(items) | TyKind::RuntimePack(items) | TyKind::Variant(items) => {
            any_runs_code(items.iter(), parts)
        }
        _ => Some(false),
    }
}

/// Whether destroying a value of any of `types` runs code
/// ([`runs_code`]).
fn any_runs_code<'t>(
    types: impl Iterator<Item = &'t Ty>,
    parts: &mut dyn DropParts,
) -> Option<bool> {
    let mut any = false;
    for ty in types {
        any |= runs_code(ty, parts)?;
    }
    Some(any)
}

/// Push to `out` the named drops destroying `target`, of type `ty`, part by
/// part; `false` when a part cannot be named, `out` then partial.
fn destroy(
    target: Target,
    ty: &Ty,
    function: &mut MirFunction,
    parts: &mut dyn DropParts,
    out: &mut Vec<MirInstr>,
) -> bool {
    match runs_code(ty, parts) {
        Some(false) => return true,
        None => return false,
        Some(true) => {}
    }
    match ty.kind() {
        struct_ty if struct_ty.as_non_simd_struct().is_some() => {
            if let Some(destructor) = parts.destructor(ty) {
                target.named_drop(ty, destructor, function, out);
                return true;
            }
            let Some(fields) = parts.fields(ty) else {
                return false;
            };
            fields
                .into_iter()
                .enumerate()
                .all(|(index, (name, field))| {
                    if runs_code(&field, parts) == Some(false) {
                        return true;
                    }
                    part(&target, Proj::Field(name), index, &field, function, out)
                        .is_some_and(|part| destroy(part, &field, function, parts, out))
                })
        }
        TyKind::Tuple(elements) | TyKind::RuntimePack(elements) => {
            elements.iter().enumerate().all(|(index, element)| {
                if runs_code(element, parts) == Some(false) {
                    return true;
                }
                part(
                    &target,
                    Proj::ConstIndex(index),
                    index,
                    element,
                    function,
                    out,
                )
                .is_some_and(|part| destroy(part, element, function, parts, out))
            })
        }
        TyKind::Variant(alternatives) => {
            destroy_variant(&target, ty, alternatives, function, parts, out)
        }
        _ => false,
    }
}

/// Push to `out` the tag tests destroying the active payload of the
/// `Variant` storage `target` of type `ty`, as
/// `_DefaultVariantStorage.__deinit__` does: the storage read once, then,
/// for each alternative whose destroy runs code, a `variant.is` test of it
/// and, under that, the destroy of the payload.
fn destroy_variant(
    target: &Target,
    ty: &Ty,
    alternatives: &[Ty],
    function: &mut MirFunction,
    parts: &mut dyn DropParts,
    out: &mut Vec<MirInstr>,
) -> bool {
    let place = target.place(function);
    let storage = match (target, &place) {
        (Target::Reg(reg), _) => *reg,
        (Target::Address(address), _) => {
            let storage = fresh_register(function, ty.clone(), None);
            out.push(MirInstr::PopLoad {
                dest: storage,
                pointer: *address,
            });
            storage
        }
        (_, Some(place)) => {
            let storage = fresh_register(function, ty.clone(), None);
            out.push(MirInstr::LoadPlace {
                dest: storage,
                place: place.clone(),
            });
            storage
        }
        (_, None) => return false,
    };
    for (index, alternative) in alternatives.iter().enumerate() {
        if runs_code(alternative, parts) == Some(false) {
            continue;
        }
        let index = VariantIndex::Known(index);
        let mut arm = Vec::new();
        let payload = if let Target::Address(address) = target {
            let payload = fresh_register(
                function,
                Ty::kgen_pointer(alternative.clone(), AddressSpaceSlot::GENERIC),
                None,
            );
            arm.push(MirInstr::VariantBitcast {
                dest: payload,
                variant: *address,
                index: index.clone(),
            });
            Target::Address(payload)
        } else if let Some(place) = &place {
            let mut payload = place.clone();
            payload.project(Proj::Variant(index.clone()), alternative.clone());
            Target::Place(payload)
        } else {
            let payload = fresh_register(function, alternative.clone(), None);
            arm.push(MirInstr::VariantTake {
                dest: payload,
                variant: storage,
                index: index.clone(),
            });
            Target::Reg(payload)
        };
        if !destroy(payload, alternative, function, parts, &mut arm) {
            return false;
        }
        let cond = fresh_register(function, Ty::bool(), None);
        out.push(MirInstr::VariantIs {
            dest: cond,
            variant: storage,
            index,
        });
        out.push(MirInstr::If {
            results: Vec::new(),
            cond,
            then: Box::new(MirBlock {
                instrs: unlocated(arm),
                term: MirTerm::Yield(Vec::new()),
            }),
            elifs: Vec::new(),
            else_args: Vec::new(),
            orelse: Box::new(MirBlock {
                instrs: Vec::new(),
                term: MirTerm::Yield(Vec::new()),
            }),
        });
    }
    true
}

/// An untracked mutable reference to a `ty`, which `pointer.destroy`
/// destroys its pointee through.
fn mutable_reference(ty: &Ty) -> Ty {
    TyKind::Ref(RefTy {
        referent: ty.clone(),
        origin: Origin::Untracked { mutable: true },
        mutability: Mutability::Mutable,
        address_space: AddressSpaceSlot::GENERIC,
    })
    .into()
}

/// The part of `target` the projection `projection` of type `ty`, the
/// aggregate's element `index`, selects: a place for a slot or a place,
/// for a register a `field.get` of it, and for an address its
/// `kgen.struct.gep`, pushed to `out`. `None` for a register's projection
/// no op reads.
fn part(
    target: &Target,
    projection: Proj,
    index: usize,
    ty: &Ty,
    function: &mut MirFunction,
    out: &mut Vec<MirInstr>,
) -> Option<Target> {
    match (target, projection) {
        (Target::Address(container), _) => {
            let dest = fresh_register(
                function,
                Ty::kgen_pointer(ty.clone(), AddressSpaceSlot::GENERIC),
                None,
            );
            out.push(MirInstr::StructGep {
                dest,
                container: *container,
                index: mojito_types::types::FieldIndex::Known(index),
            });
            Some(Target::Address(dest))
        }
        (Target::Reg(base), Proj::Field(field)) => {
            let dest = fresh_register(function, ty.clone(), None);
            out.push(MirInstr::GetField {
                dest,
                base: *base,
                field,
            });
            Some(Target::Reg(dest))
        }
        (Target::Reg(_), _) => None,
        (target, projection) => {
            let mut place = target.place(function)?;
            place.project(projection, ty.clone());
            Some(Target::Place(place))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::MirOp;
    use std::collections::HashMap;

    /// `Noisy` names a destructor, `Plain` holds a `Noisy` field and none,
    /// and `Empty` is trivially deinitable though it names one.
    struct Parts;

    impl DropParts for Parts {
        fn trivially_deinitable(&mut self, ty: &Ty) -> bool {
            named(ty) == Some("Empty")
        }

        fn destructor(&mut self, ty: &Ty) -> Option<SymbolRef> {
            named(ty)
                .filter(|name| matches!(*name, "Noisy" | "Empty"))
                .map(|name| SymbolRef::new(format!("{name}.__deinit__")))
        }

        fn fields(&mut self, ty: &Ty) -> Option<Vec<(String, Ty)>> {
            match named(ty)? {
                "Plain" => Some(vec![
                    ("count".to_string(), Ty::int()),
                    ("noisy".to_string(), structure("Noisy")),
                ]),
                _ => Some(Vec::new()),
            }
        }
    }

    fn named(ty: &Ty) -> Option<&str> {
        ty.kind()
            .as_non_simd_struct()
            .map(|(name, _)| name.as_str())
    }

    fn structure(name: &str) -> Ty {
        Ty::new(TyKind::Struct(SymbolRef::new(name), Vec::new()))
    }

    /// The body of a function dropping its one slot, of type `ty`, after
    /// the expansion.
    fn expanded(ty: Ty) -> Vec<MirOp> {
        let mut function = MirFunction {
            body: MirBlock {
                instrs: vec![
                    MirInstr::DropVar {
                        var: 0,
                        destructor: None,
                    }
                    .into(),
                ],
                term: MirTerm::Return(None),
            },
            n_vars: 1,
            var_tys: HashMap::from([(0, ty)]),
            ..MirFunction::default()
        };
        expand_by_type_drops(&mut function, &mut Parts);
        function.body.instrs
    }

    fn destructors(instructions: &[MirOp]) -> Vec<String> {
        let mut named = Vec::new();
        for instruction in instructions {
            match &instruction.instr {
                MirInstr::DropVar {
                    destructor: Some(destructor),
                    ..
                }
                | MirInstr::DropPlace {
                    destructor: Some(destructor),
                    ..
                } => named.push(destructor.to_string()),
                MirInstr::If { then, .. } => named.extend(destructors(&then.instrs)),
                _ => {}
            }
        }
        named
    }

    #[test]
    fn a_drop_running_no_code_is_erased() {
        for ty in [
            Ty::int(),
            Ty::new(TyKind::KgenString),
            structure("Empty"),
            TyKind::Variant(vec![Ty::int(), structure("Empty")]).into(),
        ] {
            assert!(expanded(ty).is_empty());
        }
    }

    #[test]
    fn a_struct_without_a_destructor_drops_its_fields() {
        let instructions = expanded(structure("Plain"));
        assert_eq!(destructors(&instructions), ["Noisy.__deinit__"]);
        let [MirInstr::DropPlace { place, .. }] = instructions
            .iter()
            .map(|op| &op.instr)
            .collect::<Vec<_>>()
            .as_slice()
        else {
            panic!("one field drop: {instructions:?}");
        };
        assert!(matches!(place.proj.as_slice(), [Proj::Field(field)] if field == "noisy"));
    }

    #[test]
    fn storage_through_a_reference_drops_its_payload_under_its_tag() {
        let element: Ty = TyKind::Variant(vec![Ty::int(), structure("Noisy")]).into();
        let mut function = MirFunction {
            n_regs: 1,
            reg_types: HashMap::from([(0, mutable_reference(&element))]),
            ..MirFunction::default()
        };
        let expansion = destroy_storage_by_parts(&mut function, Reg(0), &element, &mut Parts)
            .expect("every part is named");
        let [
            MirInstr::PointerConvert { .. },
            MirInstr::PopLoad { .. },
            MirInstr::VariantIs { index, .. },
            MirInstr::If { then, .. },
        ] = expansion.as_slice()
        else {
            panic!("a read, one tag test and its arm: {expansion:?}");
        };
        assert_eq!(index.known(), Some(1));
        let [
            MirInstr::VariantBitcast { .. },
            MirInstr::PointerConvert { .. },
            MirInstr::Const {
                k: Const::Int(0), ..
            },
            MirInstr::PointerStorageDestroy {
                destructor: Some(destructor),
                ..
            },
        ] = then
            .instrs
            .iter()
            .map(|op| &op.instr)
            .collect::<Vec<_>>()
            .as_slice()
        else {
            panic!("the payload's destroy: {then:?}");
        };
        assert_eq!(destructor.as_str(), "Noisy.__deinit__");
        assert_eq!(function.n_regs, 8);
    }

    #[test]
    fn variant_storage_drops_its_payload_under_its_tag() {
        let instructions = expanded(
            TyKind::Variant(vec![Ty::int(), structure("Noisy"), structure("Plain")]).into(),
        );
        let tested: Vec<_> = instructions
            .iter()
            .filter_map(|instruction| match &**instruction {
                MirInstr::VariantIs { index, .. } => index.known(),
                _ => None,
            })
            .collect();
        assert_eq!(tested, [1, 2]);
        assert!(matches!(instructions[0].instr, MirInstr::LoadPlace { .. }));
        assert_eq!(
            destructors(&instructions),
            ["Noisy.__deinit__", "Noisy.__deinit__"]
        );
    }
}
