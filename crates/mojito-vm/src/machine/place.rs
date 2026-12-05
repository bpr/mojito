//! Places at load: a `place.*` or `ref.make` operand resolved, when its
//! function loads, to a base slot and the byte steps from it, as upstream's
//! `LowerLIT` turns a place into `kgen.struct.gep`s of a
//! `pop.stack_allocation`. The rule is Pliron's `place_address`
//! (`crates/mojito-pliron/src/lower/places.rs`), so the engine and the
//! native backend address one place alike: a field or a constant element
//! is a byte offset from `LayoutCx`, a subscript of a pointer loads the
//! pointer and strides by its element, a subscript of pack storage strides
//! under a bounds guard, and a `Variant` payload is reached past a tag
//! guard.

use super::load::{Binding, Loader, Slot};
use mojito_hir::hir::VarId;
use mojito_mir::mir::{MirPlace, Proj, Reg};
use mojito_types::types::{Ty, TyKind};
use std::collections::HashMap;

/// A place, loaded: where its address starts, and the steps from there.
#[derive(Debug)]
pub(super) struct Place {
    pub(super) base: Base,
    pub(super) steps: Vec<Step>,
}

/// Where a place's address starts.
#[derive(Debug, Clone, Copy)]
pub(super) enum Base {
    /// The variable slot's storage.
    Slot(VarId),
    /// The address the variable slot's storage holds: a reference
    /// binding's, or a pointer's read through itself.
    Handle(VarId),
}

/// One step of a place's address.
#[derive(Debug, Clone, Copy)]
pub(super) enum Step {
    /// Advance this many bytes.
    Offset(u64),
    /// Continue at the address stored at the address so far.
    Deref,
    /// Advance `stride` bytes per element of the signed index the register
    /// holds, which a pack's storage bounds by its `len` elements.
    Index {
        index: Slot,
        stride: u64,
        len: Option<usize>,
    },
    /// Continue at the payload of a `Variant` whose tag must be `tag`.
    Variant { tag: u32, payload_offset: u64 },
}

/// The places a function's references address, recorded as loading meets
/// them in program order: each `ref.make`'s, by its register, and each
/// reference binding's, by its slot, when it binds a made reference.
#[derive(Default)]
pub(super) struct RefPlaces {
    made: HashMap<u32, MirPlace>,
    bound: HashMap<VarId, MirPlace>,
}

impl Loader<'_> {
    /// `place` loaded, beside the type of the storage it designates.
    pub(super) fn place(
        &self,
        place: &MirPlace,
        registers: &[Option<Slot>],
    ) -> Result<(Place, Ty), String> {
        let function = self.function;
        let root_ty = function
            .var_tys
            .get(&place.root)
            .or(place.root_ty.as_ref())
            .cloned()
            .ok_or_else(|| format!(" of the untyped place root ${}", place.root))?;
        let through = place.through.unwrap_or(place.root);
        let through_ty = function
            .var_tys
            .get(&through)
            .cloned()
            .unwrap_or_else(|| root_ty.clone());
        let aliased = |var: VarId| self.bindings.get(var as usize) == Some(&Binding::Address);
        // A reference binding's place, when the binding's own place
        // prefixes this one: its handle already addresses that prefix.
        let recorded = place
            .through
            .filter(|through| *through != place.root)
            .and_then(|through| {
                let references = self.references.borrow();
                let recorded = references.bound.get(&through)?;
                (recorded.root == place.root
                    && recorded.proj.len() <= place.proj.len()
                    && recorded
                        .proj
                        .iter()
                        .zip(&place.proj)
                        .all(|(a, b)| projections_agree(a, b)))
                .then(|| recorded.ty.clone().map(|ty| (ty, recorded.proj.len())))
                .flatten()
            });
        // A pointer local read through itself designates its pointee.
        let designated = match root_ty.kind() {
            TyKind::Ref(reference) if function.binds_reference(place.root) => {
                reference.referent.clone()
            }
            pointer
                if place.through == Some(place.root)
                    && !aliased(place.root)
                    && let Some((element, _)) = pointer.pointer_layout() =>
            {
                element.clone()
            }
            _ => root_ty.clone(),
        };
        let (mut ty, base, projected) = if let Some((ty, projected)) = recorded {
            (ty, Base::Handle(through), projected)
        } else if place.through.is_some() || function.binds_reference(place.root) {
            if aliased(through) {
                (designated, Base::Slot(through), 0)
            } else if through_ty.kind().is_pointer_layout() || function.binds_reference(through) {
                (designated, Base::Handle(through), 0)
            } else {
                return Err(format!(" through the non-reference handle `{through_ty}`"));
            }
        } else {
            (root_ty, Base::Slot(place.root), 0)
        };
        let mut steps = Vec::new();
        let mut offset = 0;
        let flush = |steps: &mut Vec<Step>, offset: &mut u64| {
            if *offset != 0 {
                steps.push(Step::Offset(*offset));
                *offset = 0;
            }
        };
        let index_slot = |reg: &Reg| {
            registers
                .get(reg.0 as usize)
                .copied()
                .flatten()
                .ok_or_else(|| format!(" indexed by the untyped register %r{}", reg.0))
        };
        for (step, projection) in place.proj.iter().enumerate().skip(projected) {
            match projection {
                Proj::Field(field) => {
                    let (field_offset, field_ty) = self.field_offset(&ty, field)?;
                    offset += field_offset;
                    // An instance erasing an argument declares a pointer
                    // field's pointee as `None`; the place records the
                    // pointee a subscript through the field strides by.
                    ty = match (field_ty.kind(), place.projection_tys.get(step)) {
                        (field_kind, Some(recorded))
                            if field_kind.is_pointer_layout() && recorded.is_pointer_layout() =>
                        {
                            recorded.clone()
                        }
                        _ => field_ty,
                    };
                }
                Proj::ConstIndex(index) => {
                    let (element_offset, element) = self.element_offset(&ty, *index)?;
                    offset += element_offset;
                    ty = element;
                }
                Proj::Index(reg) => {
                    if let TyKind::Tuple(elements) | TyKind::RuntimePack(elements) = ty.kind() {
                        let elements = elements.clone();
                        if let Some(element) = self.constant_index(*reg, elements.len()) {
                            let (element_offset, element) = self.element_offset(&ty, element)?;
                            offset += element_offset;
                            ty = element;
                            continue;
                        }
                        flush(&mut steps, &mut offset);
                        // An empty pack's projection is never reached past
                        // its guard; it keeps the type the place records.
                        let element = match elements.first() {
                            Some(first) => first.clone(),
                            None => place
                                .projection_tys
                                .get(step)
                                .cloned()
                                .ok_or_else(|| " into an empty pack, untyped".to_string())?,
                        };
                        if elements.iter().any(|other| *other != element) {
                            return Err(" of a heterogeneous pack's element by a run-time index"
                                .to_string());
                        }
                        let stride = match elements.len() {
                            0 | 1 => 0,
                            _ => {
                                let offsets = self
                                    .layout
                                    .struct_layout(&elements)
                                    .map_err(|error| format!(" of a pack ({error:?})"))?
                                    .offsets;
                                offsets[1] - offsets[0]
                            }
                        };
                        steps.push(Step::Index {
                            index: index_slot(reg)?,
                            stride,
                            len: Some(elements.len()),
                        });
                        ty = element;
                        continue;
                    }
                    let Some((element, _)) = ty.pointer_layout() else {
                        return Err(format!(" subscripting `{ty}`"));
                    };
                    let element = element.clone();
                    let stride = self
                        .layout
                        .layout_of(&element)
                        .map_err(|error| format!(" of a `{element}` element ({error:?})"))?
                        .size;
                    flush(&mut steps, &mut offset);
                    steps.push(Step::Deref);
                    steps.push(Step::Index {
                        index: index_slot(reg)?,
                        stride,
                        len: None,
                    });
                    ty = element;
                }
                Proj::Variant(index) => {
                    let TyKind::Variant(alternatives) = ty.kind() else {
                        return Err(format!(" of a Variant payload of `{ty}`"));
                    };
                    let alternatives = alternatives.clone();
                    let tag = index
                        .known()
                        .ok_or_else(|| format!(" of the symbolic Variant alternative `{index}`"))?;
                    let selected = alternatives
                        .get(tag)
                        .cloned()
                        .ok_or_else(|| format!(" of the absent Variant alternative {tag}"))?;
                    let layout = self
                        .layout
                        .variant_layout(&alternatives)
                        .map_err(|error| format!(" of a Variant ({error:?})"))?;
                    flush(&mut steps, &mut offset);
                    steps.push(Step::Variant {
                        tag: u32::try_from(tag).map_err(|_| " of a Variant tag".to_string())?,
                        payload_offset: layout.payload_offset,
                    });
                    ty = selected;
                }
                Proj::Rebind | Proj::FieldAt(_) => {
                    return Err(" of a place step the elaborator erases".to_string());
                }
            }
        }
        flush(&mut steps, &mut offset);
        Ok((Place { base, steps }, ty))
    }

    /// Record `dest` as the register of a `ref.make` of `place`, whose
    /// handle designates storage of type `ty`.
    pub(super) fn record_made_reference(&self, dest: Reg, place: &MirPlace, ty: Ty) {
        self.references.borrow_mut().made.insert(
            dest.0,
            MirPlace {
                ty: Some(ty),
                ..place.clone()
            },
        );
    }

    /// Record the reference binding `var`'s place, when `src` is a made
    /// reference's register.
    pub(super) fn record_binding(&self, var: VarId, src: Reg) {
        if !self.function.binds_reference(var) {
            return;
        }
        let mut references = self.references.borrow_mut();
        if let Some(place) = references.made.get(&src.0).cloned() {
            references.bound.insert(var, place);
        }
    }

    /// The byte offset and type of the field `field` of a value of `ty`.
    pub(super) fn field_offset(&self, ty: &Ty, field: &str) -> Result<(u64, Ty), String> {
        // A `SIMD` value is its `!kgen.simd` storage, its one field.
        if let Some(storage) = mojito_types::types::simd_storage(ty) {
            return (field == "_mlir_value")
                .then_some((0, storage))
                .ok_or_else(|| format!(" of the field `{field}` of `{ty}`"));
        }
        let fields = self
            .mir
            .declarations
            .field_types(ty)
            .ok_or_else(|| format!(" of a field of `{ty}`, which declares none"))?;
        let position = fields
            .iter()
            .position(|(name, _)| name == field)
            .ok_or_else(|| format!(" of `{ty}`'s absent field `{field}`"))?;
        let types: Vec<Ty> = fields.iter().map(|(_, ty)| ty.clone()).collect();
        let layout = self
            .layout
            .struct_layout(&types)
            .map_err(|error| format!(" of a field of `{ty}` ({error:?})"))?;
        Ok((layout.offsets[position], types[position].clone()))
    }

    /// The byte offset and type of the element `index` of a `!pop.array`,
    /// tuple, or pack value of `ty`.
    fn element_offset(&self, ty: &Ty, index: usize) -> Result<(u64, Ty), String> {
        match ty.kind() {
            TyKind::PopArray { size, element } => {
                if size
                    .known()
                    .is_none_or(|size| u64::try_from(index).is_ok_and(|index| index >= size))
                {
                    return Err(format!(" of the element {index} of `{ty}`"));
                }
                let stride = self
                    .layout
                    .layout_of(element)
                    .map_err(|error| format!(" of an element of `{ty}` ({error:?})"))?
                    .size;
                Ok((stride * index as u64, element.clone()))
            }
            TyKind::Tuple(elements) | TyKind::RuntimePack(elements) => {
                let layout = self
                    .layout
                    .struct_layout(elements)
                    .map_err(|error| format!(" of an element of `{ty}` ({error:?})"))?;
                let offset = layout
                    .offsets
                    .get(index)
                    .copied()
                    .ok_or_else(|| format!(" of the element {index} of `{ty}`"))?;
                Ok((offset, elements[index].clone()))
            }
            _ => Err(format!(" of an element of `{ty}`")),
        }
    }

    /// The element of a `len`-element pack the constant `index` names.
    fn constant_index(&self, index: Reg, len: usize) -> Option<usize> {
        let value = self.int_consts.get(&index.0).copied()?;
        usize::try_from(value).ok().filter(|value| *value < len)
    }
}

/// Whether a reference binding's projection `recorded` is the place step
/// `used`.
fn projections_agree(recorded: &Proj, used: &Proj) -> bool {
    match (recorded, used) {
        (Proj::Field(a), Proj::Field(b)) => a == b,
        (Proj::Index(_), Proj::Index(_)) => true,
        (Proj::ConstIndex(a), Proj::ConstIndex(b)) => a == b,
        (Proj::Variant(a), Proj::Variant(b)) => a.may_equal(b),
        _ => false,
    }
}
