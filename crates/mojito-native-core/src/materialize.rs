//! The one constant materializer: a closed compile-time value at a type,
//! turned into the bytes a value of that type holds at the native layout,
//! plus the relocations its addresses need.
//!
//! Upstream's elaborator materializes a parameter-domain value out as
//! bytes (`materialize_into`), and its LLVM lowering emits the same image as
//! a constant. Both of Mojito's backends take constants from here: the
//! byte engine writes the image into a register and resolves each
//! relocation over its address space, and Pliron stores it
//! (`docs/vm-memory-plan.md`, "One materializer").
//!
//! A relocation names what an address points at: interned read-only text
//! (a string literal's bytes, which take a trailing NUL), a function's code
//! (a function value's `invoke`), fresh memory written from a nested image
//! (a frozen pointer's allocation, which the program owns and may free), or
//! compile-time memory (`#lit.store_to_mem`, never freed). Padding and a
//! frozen allocation's slot that was never written hold no value, which the
//! image's init mask records.

use crate::layout::{LayoutCx, lane_layout};
use mojito_ast::ast::Dtype;
use mojito_types::ct::{CtLane, CtValue};
use mojito_types::origin::Origin;
use mojito_types::types::{Ty, TyArg, TyKind};

/// The bytes of a materialized value and the addresses they still need.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Image {
    pub bytes: Vec<u8>,
    /// Which bytes hold a value: padding and unwritten slots do not.
    pub init: Vec<bool>,
    pub relocations: Vec<Relocation>,
}

impl Image {
    /// An image of `size` bytes, none holding a value yet.
    fn sized(size: u64) -> Self {
        let size = size as usize;
        Self {
            bytes: vec![0; size],
            init: vec![false; size],
            relocations: Vec::new(),
        }
    }

    /// Write `bytes` at `offset`, each holding a value.
    fn put(&mut self, offset: u64, bytes: &[u8]) -> Result<(), MaterializeError> {
        let start = offset as usize;
        let end = start + bytes.len();
        if end > self.bytes.len() {
            return Err(MaterializeError(format!(
                "a {}-byte part at offset {offset} past a {}-byte value",
                bytes.len(),
                self.bytes.len()
            )));
        }
        self.bytes[start..end].copy_from_slice(bytes);
        self.init[start..end].fill(true);
        Ok(())
    }

    /// The pointer at `offset` addresses `target`, `addend` bytes in.
    fn relocate(
        &mut self,
        offset: u64,
        target: Target,
        addend: i64,
        cx: LayoutCx<'_>,
    ) -> Result<(), MaterializeError> {
        let size = cx.target.triple.pointer_size();
        self.put(offset, &vec![0; size as usize])?;
        self.relocations.push(Relocation {
            offset,
            target,
            addend,
        });
        Ok(())
    }

    /// Write `value` of `ty` at `offset`.
    fn write(
        &mut self,
        cx: LayoutCx<'_>,
        value: &CtValue,
        ty: &Ty,
        offset: u64,
    ) -> Result<(), MaterializeError> {
        let layout = cx.layout_of(ty)?;
        // A zero-sized value holds nothing: a literal's value, a
        // `NoneType`'s, or a pack's list is its type's.
        if layout.size == 0 {
            return Ok(());
        }
        if let Some((dtype, width)) = lane_shape(ty) {
            return self.write_lanes(value, ty, dtype, width, offset);
        }
        let unsupported =
            || MaterializeError(format!("the value `{value}` at `{ty}` has no native image"));
        match (value, ty.kind()) {
            (CtValue::Dtype(dtype), TyKind::KgenDtype) => self.put(offset, &[dtype.code()]),
            (CtValue::KgenString(text) | CtValue::Str(text), TyKind::KgenString) => {
                self.relocate(offset, Target::Text(text.as_bytes().to_vec()), 0, cx)?;
                let len = cx.target.triple.pointer_size();
                self.put(offset + len, &(text.len() as u64).to_le_bytes())
            }
            // A function's symbol is the callable a bare function value is:
            // its code, then a null environment.
            (CtValue::FuncSymbol(function), TyKind::Func(_) | TyKind::GenericFunc(_))
                if function.is_bare() =>
            {
                self.relocate(offset, Target::Function(function.symbol.to_string()), 0, cx)?;
                let pointer = cx.target.triple.pointer_size();
                self.put(offset + pointer, &vec![0; pointer as usize])
            }
            (CtValue::Pointer { memory, offset: at }, kind)
                if let Some((element, _)) = kind.address_parts() =>
            {
                let Some(slots) = memory else {
                    let pointer = cx.target.triple.pointer_size();
                    return self.put(offset, &vec![0; pointer as usize]);
                };
                let element_layout = cx.layout_of(element)?;
                let mut memory = Self::sized(element_layout.size * slots.len() as u64);
                for (index, slot) in slots.iter().enumerate() {
                    if let Some(slot) = slot {
                        memory.write(cx, slot, element, element_layout.size * index as u64)?;
                    }
                }
                self.relocate(
                    offset,
                    Target::Memory {
                        image: memory,
                        align: element_layout.align,
                        borrowed: borrows(kind),
                    },
                    at.wrapping_mul(element_layout.size as i64),
                    cx,
                )
            }
            (CtValue::StoreToMem(referent), kind)
                if let Some((element, _)) = kind.address_parts() =>
            {
                let element_layout = cx.layout_of(element)?;
                let mut memory = Self::sized(element_layout.size);
                memory.write(cx, referent, element, 0)?;
                self.relocate(
                    offset,
                    Target::Comptime {
                        image: memory,
                        align: element_layout.align,
                    },
                    0,
                    cx,
                )
            }
            (CtValue::Variant { index, payload, .. }, TyKind::Variant(alternatives)) => {
                let variant = cx.variant_layout(alternatives)?;
                let tag = u32::try_from(*index).map_err(|_| unsupported())?;
                self.put(offset, &tag.to_le_bytes())?;
                match (payload, alternatives.get(*index)) {
                    (Some(payload), Some(payload_ty)) => {
                        self.write(cx, payload, payload_ty, offset + variant.payload_offset)
                    }
                    (None, _) => Ok(()),
                    (Some(_), None) => Err(unsupported()),
                }
            }
            (CtValue::Tuple(elements), TyKind::Tuple(types) | TyKind::RuntimePack(types)) => {
                self.write_fields(cx, elements.iter(), types, offset)
            }
            // A pack of references, as a call builds the `VariadicPack` it
            // passes a `*args: *Ts` collector: each element in fresh
            // compile-time memory, and the pack its addresses.
            (
                CtValue::Tuple(elements),
                TyKind::LitRefPack {
                    elements: types, ..
                },
            ) => {
                let references: Vec<CtValue> = elements
                    .iter()
                    .map(|element| CtValue::StoreToMem(Box::new(element.clone())))
                    .collect();
                let pointers: Vec<Ty> = types
                    .iter()
                    .map(|element| {
                        Ty::new(TyKind::KgenPointer {
                            element: element.clone(),
                            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
                        })
                    })
                    .collect();
                self.write_fields(cx, references.iter(), &pointers, offset)
            }
            // The list a call builds for a `*xs` collector: each element in
            // fresh compile-time memory, the array of their addresses, and
            // the `Span` over it its one field holds.
            (CtValue::Tuple(elements), kind @ TyKind::Struct(list, _))
                if mojito_types::types::variadic_list_element(kind).is_some()
                    && let Some([span]) = cx.structs.get(list) =>
            {
                let TyKind::Struct(span_name, _) = span.kind() else {
                    return Err(unsupported());
                };
                let fields = cx.structs.get(span_name).ok_or_else(unsupported)?;
                let addresses = CtValue::Pointer {
                    memory: Some(
                        elements
                            .iter()
                            .map(|element| Some(CtValue::StoreToMem(Box::new(element.clone()))))
                            .collect(),
                    ),
                    offset: 0,
                };
                let length = CtValue::Int(elements.len() as i64);
                let values: Vec<CtValue> = fields
                    .iter()
                    .map(|field| {
                        if field.kind().address_parts().is_some() {
                            addresses.clone()
                        } else {
                            length.clone()
                        }
                    })
                    .collect();
                self.write_fields(cx, values.iter(), fields, offset)
            }
            (
                CtValue::PopArray { elements, .. } | CtValue::Tuple(elements),
                TyKind::PopArray { element, .. },
            ) => {
                let stride = cx.layout_of(element)?.size;
                elements.iter().enumerate().try_for_each(|(index, item)| {
                    self.write(cx, item, element, offset + stride * index as u64)
                })
            }
            // A static `String` over the interned text: its data, its
            // length, and a capacity with no flag, as the library's literal
            // constructor builds one.
            (CtValue::Str(text), TyKind::Struct(name, _))
                if mojito_types::types::is_stdlib_string_struct(name) =>
            {
                let pointer = cx.target.triple.pointer_size();
                self.relocate(offset, Target::Text(text.as_bytes().to_vec()), 0, cx)?;
                self.put(offset + pointer, &(text.len() as u64).to_le_bytes())?;
                self.put(offset + pointer + 8, &0u64.to_le_bytes())
            }
            (_, TyKind::Struct(name, _)) => {
                let fields = cx.structs.get(name).ok_or_else(unsupported)?;
                match (value, fields) {
                    (CtValue::Struct { fields: values, .. }, _) if values.len() == fields.len() => {
                        self.write_fields(cx, values.iter().map(|(_, value)| value), fields, offset)
                    }
                    // A struct of one field holds a value of that field's
                    // type at its own offset: a `Tuple`'s pack storage, a
                    // `DType`'s code, a held scalar.
                    (_, [field]) => self.write(cx, value, field, offset),
                    _ => Err(unsupported()),
                }
            }
            _ => Err(unsupported()),
        }
    }

    /// Write each of `values` at its field's offset in a C struct of
    /// `types` at `offset`.
    fn write_fields<'v>(
        &mut self,
        cx: LayoutCx<'_>,
        values: impl ExactSizeIterator<Item = &'v CtValue>,
        types: &[Ty],
        offset: u64,
    ) -> Result<(), MaterializeError> {
        if values.len() != types.len() {
            return Err(MaterializeError(format!(
                "{} values for {} fields",
                values.len(),
                types.len()
            )));
        }
        let layout = cx.struct_layout(types)?;
        values
            .zip(types)
            .zip(&layout.offsets)
            .try_for_each(|((value, ty), at)| self.write(cx, value, ty, offset + at))
    }

    /// Write `value`, of the lane type `ty`, as `width` lanes of `dtype`: a
    /// scalar splats to every lane, and a `bool` vector packs one bit per
    /// lane.
    fn write_lanes(
        &mut self,
        value: &CtValue,
        ty: &Ty,
        dtype: Dtype,
        width: usize,
        offset: u64,
    ) -> Result<(), MaterializeError> {
        let unsupported = || {
            MaterializeError(format!(
                "the value `{value}` at `{ty}` has no lanes of `{}`",
                dtype.name()
            ))
        };
        let lanes: Vec<CtLane> = match value {
            // A struct of one field over lanes (a `SIMD`'s storage) holds
            // the field's lanes.
            CtValue::Struct { fields, .. } if let [(_, field)] = fields.as_slice() => {
                return self.write_lanes(field, ty, dtype, width, offset);
            }
            CtValue::Simd { lanes, .. } if lanes.len() == width && width > 1 => lanes
                .iter()
                .map(|lane| fit_lane(lane, dtype))
                .collect::<Option<_>>()
                .ok_or_else(unsupported)?,
            CtValue::Index(index) => {
                vec![CtLane::from_value(&CtValue::Int(*index), dtype).ok_or_else(unsupported)?]
            }
            CtValue::Dtype(code) if width == 1 => vec![CtLane::Int(i128::from(code.code()))],
            value => vec![CtLane::from_value(value, dtype).ok_or_else(unsupported)?],
        };
        let lanes = match lanes.as_slice() {
            [lane] => vec![lane.clone(); width],
            _ => lanes,
        };
        let size = lane_layout(dtype).size as usize;
        let mut bytes = vec![
            0u8;
            if dtype == Dtype::Bool {
                width.div_ceil(8).max(1)
            } else {
                size * width
            }
        ];
        for (index, lane) in lanes.iter().enumerate() {
            let bits = lane_bits(dtype, lane);
            if dtype == Dtype::Bool {
                if bits & 1 == 1 {
                    bytes[index / 8] |= 1 << (index % 8);
                }
            } else {
                bytes[index * size..(index + 1) * size]
                    .copy_from_slice(&bits.to_le_bytes()[..size]);
            }
        }
        self.put(offset, &bytes)
    }
}

/// One address an [`Image`] holds: the pointer-sized bytes at `offset` are
/// the address of `target`, `addend` bytes past its start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relocation {
    pub offset: u64,
    pub target: Target,
    pub addend: i64,
}

/// What a [`Relocation`] addresses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Interned read-only text, with a trailing NUL past its bytes.
    Text(Vec<u8>),
    /// The code of the function with this symbol.
    Function(String),
    /// Memory of `align` holding the image, a frozen pointer's: a fresh
    /// allocation the program owns and frees, or, when `borrowed`, memory
    /// it only views and never frees.
    Memory {
        image: Image,
        align: u64,
        borrowed: bool,
    },
    /// Fresh compile-time memory holding the image, of `align`: a frozen
    /// `#lit.store_to_mem` reference's referent, never freed.
    Comptime { image: Image, align: u64 },
}

/// A value the materializer has no image for at the type asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterializeError(pub String);

impl std::fmt::Display for MaterializeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<crate::layout::LayoutError> for MaterializeError {
    fn from(error: crate::layout::LayoutError) -> Self {
        Self(error.to_string())
    }
}

/// The image of `value` at `ty`.
///
/// A pointer whose frozen memory is all bytes (a string literal's address)
/// addresses those bytes interned as read-only text, as a constant global
/// holds them; a pointer nested in an aggregate addresses fresh memory,
/// which the aggregate owns.
pub fn materialize(cx: LayoutCx<'_>, value: &CtValue, ty: &Ty) -> Result<Image, MaterializeError> {
    if let CtValue::Pointer {
        memory: Some(slots),
        offset,
    } = value
        && ty.kind().address_parts().is_some()
        && let Some(bytes) = frozen_bytes(slots)
    {
        let mut image = Image::sized(cx.layout_of(ty)?.size);
        image.relocate(0, Target::Text(bytes), *offset, cx)?;
        return Ok(image);
    }
    let mut image = Image::sized(cx.layout_of(ty)?.size);
    image.write(cx, value, ty, 0)?;
    Ok(image)
}

/// The bytes of `lane` as a lane of `dtype`, little-endian at the lane's
/// width: an integer wrapped to it, a float in its IEEE format. A `bool`
/// lane is its low bit.
pub fn lane_bits(dtype: Dtype, lane: &CtLane) -> u128 {
    match (lane, dtype) {
        (CtLane::Float(bits), Dtype::Float16) => {
            u128::from(mojito_common::float::f16_lane_bits(f64::from_bits(*bits)))
        }
        (CtLane::Float(bits), Dtype::Float32) => {
            u128::from(mojito_common::float::f32_lane_bits(f64::from_bits(*bits)))
        }
        (CtLane::Float(bits), _) => u128::from(*bits),
        (CtLane::Int(value), _) => *value as u128,
        (CtLane::Bool(value), _) => u128::from(*value),
    }
}

/// The dtype and lane count of a lane type: a `SIMD`, its `!kgen.simd`
/// storage, `Bool` or `i1`, `index`, or `ui8`, of a dtype a lane exists
/// of. `None` for any other type.
pub fn lane_shape(ty: &Ty) -> Option<(Dtype, usize)> {
    let kind = ty.kind();
    let (dtype, width) = match kind {
        TyKind::Index => (Dtype::Int, 1),
        TyKind::Ui8 => (Dtype::UInt8, 1),
        _ => {
            let (dtype, width) = kind
                .as_simd()
                .or_else(|| mojito_types::types::kgen_simd_slots(kind))
                .or_else(|| mojito_types::types::lane_scalar_slots(kind))?;
            (dtype.known()?, usize::try_from(width.known()?).ok()?)
        }
    };
    dtype.has_lane().then_some((dtype, width))
}

/// `lane` as a lane of `dtype`, when it is one of its kind: an integer
/// wraps to the dtype's width, a float rounds to its format.
fn fit_lane(lane: &CtLane, dtype: Dtype) -> Option<CtLane> {
    match lane {
        CtLane::Int(value) if dtype == Dtype::Bool => Some(CtLane::Bool(*value != 0)),
        CtLane::Int(value) if !dtype.is_float() => {
            Some(CtLane::Int(mojito_types::ct::wrap_lane(dtype, *value)))
        }
        CtLane::Float(bits) if dtype.is_float() => Some(CtLane::Float(
            dtype.round_lane(f64::from_bits(*bits)).to_bits(),
        )),
        CtLane::Bool(value) if dtype == Dtype::Bool => Some(CtLane::Bool(*value)),
        _ => None,
    }
}

/// Whether a pointer of type `kind` views memory another value owns: a
/// `Pointer` whose origin names that value's storage, as a `StringSpan`'s or
/// a `Span`'s does. A container's own storage pointer is untracked.
const fn borrows(kind: &TyKind) -> bool {
    match kind {
        TyKind::Struct(_, args) => match args.as_slice() {
            [_, _, TyArg::Origin(origin, _), ..] => !matches!(
                origin,
                Origin::Untracked { .. } | Origin::UnsafeAny { .. } | Origin::Unbound
            ),
            _ => false,
        },
        _ => false,
    }
}

/// The bytes a frozen pointer's memory holds when every slot is an
/// initialized `UInt8` lane, as a string literal's are.
fn frozen_bytes(slots: &[Option<CtValue>]) -> Option<Vec<u8>> {
    slots
        .iter()
        .map(|slot| match slot {
            Some(CtValue::Simd {
                dtype: Dtype::UInt8,
                lanes,
            }) if let [CtLane::Int(byte)] = lanes.as_slice() => u8::try_from(*byte).ok(),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::StructFieldIndex;
    use crate::target::{NativeTarget, Triple};
    use mojito_types::origin::Mutability;
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::{AddressSpaceSlot, kgen_simd_ty};

    fn with_cx<R>(extra: &[(&str, Vec<Ty>)], run: impl FnOnce(LayoutCx<'_>) -> R) -> R {
        let mut structs = StructFieldIndex::default();
        structs.insert("Bool".to_string(), vec![kgen_simd_ty(Dtype::Bool, 1)]);
        for (name, fields) in extra {
            structs.insert((*name).to_string(), fields.clone());
        }
        let target = NativeTarget::new(Triple::X86_64UnknownLinuxGnu);
        run(LayoutCx {
            target: &target,
            structs: &structs,
        })
    }

    fn named(name: &str) -> Ty {
        Ty::new(TyKind::Struct(SymbolRef::new(name), vec![]))
    }

    #[test]
    fn a_struct_lays_its_fields_out_with_padding_holding_no_value() {
        with_cx(&[("P", vec![Ty::bool(), Ty::int()])], |cx| {
            let value = CtValue::Struct {
                name: SymbolRef::new("P"),
                fields: vec![
                    ("a".into(), CtValue::Bool(true)),
                    ("b".into(), CtValue::Int(-2)),
                ],
            };
            let image = materialize(cx, &value, &named("P")).unwrap();
            assert_eq!(image.bytes[0], 1);
            assert_eq!(&image.bytes[8..], &(-2i64).to_le_bytes());
            assert_eq!(
                &image.init[..8],
                &[true, false, false, false, false, false, false, false]
            );
            assert_eq!(image.relocations.len(), 0);
        });
    }

    #[test]
    fn a_kgen_string_is_a_descriptor_over_interned_text() {
        with_cx(&[], |cx| {
            let image = materialize(
                cx,
                &CtValue::KgenString("abc".into()),
                &Ty::new(TyKind::KgenString),
            )
            .unwrap();
            assert_eq!(image.bytes.len(), 16);
            assert_eq!(&image.bytes[8..], &3u64.to_le_bytes());
            assert_eq!(
                image.relocations,
                vec![Relocation {
                    offset: 0,
                    target: Target::Text(b"abc".to_vec()),
                    addend: 0,
                }]
            );
        });
    }

    #[test]
    fn a_frozen_pointer_addresses_fresh_memory_or_interned_bytes() {
        with_cx(&[("Box", vec![pointer(Ty::int())])], |cx| {
            let memory = vec![Some(CtValue::Int(4)), None];
            let boxed = CtValue::Struct {
                name: SymbolRef::new("Box"),
                fields: vec![(
                    "p".into(),
                    CtValue::Pointer {
                        memory: Some(memory),
                        offset: 1,
                    },
                )],
            };
            let image = materialize(cx, &boxed, &named("Box")).unwrap();
            let [relocation] = image.relocations.as_slice() else {
                panic!("one relocation");
            };
            assert_eq!(relocation.addend, 8);
            let Target::Memory {
                image: memory,
                align,
                borrowed,
            } = &relocation.target
            else {
                panic!("fresh memory");
            };
            assert_eq!(*align, 8);
            assert!(*borrowed);
            assert_eq!(&memory.bytes[..8], &4i64.to_le_bytes());
            assert!(!memory.init[8]);
            let byte = |b: u8| {
                Some(CtValue::Simd {
                    dtype: Dtype::UInt8,
                    lanes: vec![CtLane::Int(i128::from(b))],
                })
            };
            let literal = CtValue::Pointer {
                memory: Some(vec![byte(b'h'), byte(b'i')]),
                offset: 0,
            };
            let text = materialize(
                cx,
                &literal,
                &pointer(mojito_types::types::canonical_simd_ty(Dtype::UInt8, 1)),
            )
            .unwrap();
            assert_eq!(text.relocations[0].target, Target::Text(b"hi".to_vec()));
        });
    }

    #[test]
    fn an_untracked_pointer_owns_its_memory() {
        let owned = Ty::pointer(
            Ty::int(),
            Origin::Untracked { mutable: true },
            &Mutability::Mutable,
            AddressSpaceSlot::GENERIC,
        );
        with_cx(&[], |cx| {
            let storage = CtValue::Pointer {
                memory: Some(vec![Some(CtValue::Int(4))]),
                offset: 0,
            };
            let image = materialize(cx, &storage, &owned).unwrap();
            assert!(matches!(
                image.relocations[0].target,
                Target::Memory {
                    borrowed: false,
                    ..
                }
            ));
        });
    }

    #[test]
    fn a_variant_is_its_tag_and_payload() {
        with_cx(&[], |cx| {
            let ty = Ty::new(TyKind::Variant(vec![Ty::bool(), Ty::int()]));
            let value = CtValue::Variant {
                alternatives: vec![Ty::bool(), Ty::int()],
                index: 1,
                payload: Some(Box::new(CtValue::Int(7))),
            };
            let image = materialize(cx, &value, &ty).unwrap();
            assert_eq!(&image.bytes[..4], &1u32.to_le_bytes());
            assert_eq!(&image.bytes[8..], &7i64.to_le_bytes());
        });
    }

    fn pointer(element: Ty) -> Ty {
        Ty::pointer(
            element,
            Origin::Static,
            &Mutability::Immutable,
            AddressSpaceSlot::GENERIC,
        )
    }
}
