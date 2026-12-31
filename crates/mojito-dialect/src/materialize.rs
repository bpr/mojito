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

use pliron::builtin::types::IntegerType;
use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;

use crate::display::source;
use crate::kgen::param::ParamKey;
use crate::kgen::param::attrs::UnknownAttr;
use crate::kgen::param::domain::{held_vector, is_bool_or_i1, is_function, is_string, known};
use crate::kgen::param::lane::CtLane;
use crate::kgen::param::scalar::converted_lane;
use crate::kgen::param::value::{
    PayloadCell, PayloadMemory, PayloadValue, PayloadValueField, nested, nested_key,
    spelled_constant,
};
use crate::kgen::types::{DTypeType, PointerType, StringType, StructType, VariantType};
use crate::layout::{LayoutCx, LayoutError, lane_layout};
use crate::lit::origin::is_untracked;
use crate::lit::types::{self as lit, RefPackType};
use crate::mojito::{IndexType, RuntimePackType};
use crate::pop::memory::{address_element, address_parts};
use crate::pop::types::ArrayType;
use crate::types::{PayloadAddressSpace, PayloadTyArg, dyn_cast, isa};
use crate::variadic_list::is_variadic_list;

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

    /// Write the constant `key` as a value of `ty` at `offset`.
    fn write(
        &mut self,
        ctx: &Context,
        cx: LayoutCx<'_>,
        key: ParamKey,
        ty: TypeHandle,
        offset: u64,
    ) -> Result<(), MaterializeError> {
        if !key.is_constant(ctx) {
            return Err(not_constant(ctx, key));
        }
        let layout = cx.layout_of(ctx, ty)?;
        // A zero-sized value holds nothing: a literal's value, a
        // `NoneType`'s, or a pack's list is its type's.
        if layout.size == 0 {
            return Ok(());
        }
        if let Some((dtype, width)) = lane_shape(ctx, ty) {
            return self.write_lanes(ctx, key, ty, (dtype, width), offset);
        }
        let pointer = cx.target.triple.pointer_size();
        if let Some(dtype) = key.as_dtype(ctx).filter(|_| isa::<DTypeType>(ctx, ty)) {
            return self.put(offset, &[dtype.code()]);
        }
        if let Some(text) = key.as_text(ctx) {
            let own = is_string(ctx, ty);
            if own || isa::<StringType>(ctx, ty) {
                self.relocate(offset, Target::Text(text.as_bytes().to_vec()), 0, cx)?;
                self.put(offset + pointer, &(text.len() as u64).to_le_bytes())?;
            }
            // A static `String` over the interned text: its data, its
            // length, and a capacity with no flag, as the library's literal
            // constructor builds one.
            if own {
                return self.put(offset + pointer + 8, &0u64.to_le_bytes());
            }
            if isa::<StringType>(ctx, ty) {
                return Ok(());
            }
        }
        let Some(value) = key.value(ctx) else {
            return self.write_struct(ctx, cx, key, ty, offset);
        };
        match value {
            // A function's symbol is the callable a bare function value is:
            // its code, then a null environment.
            PayloadValue::FuncSymbol { symbol, arguments }
                if arguments.is_empty() && is_function(ctx, ty) =>
            {
                self.relocate(offset, Target::Function(symbol.clone()), 0, cx)?;
                self.put(offset + pointer, &vec![0; pointer as usize])
            }
            PayloadValue::Pointer { memory, offset: at }
                if let Some((element, _)) = address_parts(ctx, ty) =>
            {
                let PayloadMemory::Slots(slots) = memory else {
                    return self.put(offset, &vec![0; pointer as usize]);
                };
                let element_layout = cx.layout_of(ctx, element)?;
                let mut memory = Self::sized(element_layout.size * slots.len() as u64);
                for (index, slot) in slots.iter().enumerate() {
                    if let Some(slot) = slot.written() {
                        let at = element_layout.size * index as u64;
                        memory.write(ctx, cx, slot, element, at)?;
                    }
                }
                self.relocate(
                    offset,
                    Target::Memory {
                        image: memory,
                        align: element_layout.align,
                        borrowed: borrows(ctx, ty),
                    },
                    at.wrapping_mul(element_layout.size as i64),
                    cx,
                )
            }
            PayloadValue::StoreToMem(referent)
                if let Some((element, _)) = address_parts(ctx, ty) =>
            {
                let element_layout = cx.layout_of(ctx, element)?;
                let mut memory = Self::sized(element_layout.size);
                memory.write(ctx, cx, *referent, element, 0)?;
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
            PayloadValue::Variant { index, payload, .. }
                if let Some(alternatives) = dyn_cast::<VariantType>(ctx, ty) =>
            {
                let alternatives = &alternatives.0;
                let variant = cx.variant_layout(ctx, alternatives)?;
                let tag = u32::try_from(*index).map_err(|_| no_image(ctx, key, ty))?;
                self.put(offset, &tag.to_le_bytes())?;
                match (payload.first(), alternatives.get(tag as usize)) {
                    (Some(payload), Some(payload_ty)) => {
                        let at = offset + variant.payload_offset;
                        self.write(ctx, cx, *payload, *payload_ty, at)
                    }
                    (None, _) => Ok(()),
                    (Some(_), None) => Err(no_image(ctx, key, ty)),
                }
            }
            PayloadValue::Tuple(elements) => self.write_elements(ctx, cx, elements, ty, offset),
            PayloadValue::PopArray { elements, .. }
                if let Some(array) = dyn_cast::<ArrayType>(ctx, ty) =>
            {
                self.write_array(ctx, cx, elements, array.element, offset)
            }
            _ => self.write_struct(ctx, cx, key, ty, offset),
        }
    }

    /// Write the tuple of `elements` as a value of `ty`: an aggregate, a
    /// collector's pack or list, or an array.
    fn write_elements(
        &mut self,
        ctx: &Context,
        cx: LayoutCx<'_>,
        elements: &[ParamKey],
        ty: TypeHandle,
        offset: u64,
    ) -> Result<(), MaterializeError> {
        let referenced = || {
            elements
                .iter()
                .map(|element| held(ctx, PayloadValue::StoreToMem(*element)))
        };
        let types = dyn_cast::<StructType>(ctx, ty)
            .map(|held| held.0.clone())
            .or_else(|| Some(dyn_cast::<RuntimePackType>(ctx, ty)?.0.clone()));
        if let Some(types) = types {
            return self.write_fields(ctx, cx, elements, &types, offset);
        }
        // A pack of references, as a call builds the `VariadicPack` it passes
        // a `*args: *Ts` collector: each element in fresh compile-time memory,
        // and the pack its addresses.
        if let Some(pack) = dyn_cast::<RefPackType>(ctx, ty) {
            let references = referenced().collect::<Result<Vec<_>, _>>()?;
            let pointers: Vec<TypeHandle> = pack
                .elements
                .iter()
                .map(|element| {
                    PointerType::get(ctx, *element, PayloadAddressSpace::Known(0)).into()
                })
                .collect();
            return self.write_fields(ctx, cx, &references, &pointers, offset);
        }
        if let Some(array) = dyn_cast::<ArrayType>(ctx, ty) {
            return self.write_array(ctx, cx, elements, array.element, offset);
        }
        // The list a call builds for a `*xs` collector: each element in fresh
        // compile-time memory, the array of their addresses, and the `Span`
        // over it its one field holds.
        if is_variadic_list(ctx, ty)
            && let Some([span]) = cx.structs.declared_fields(ctx, ty)?.as_deref()
        {
            let Some(fields) = cx.structs.declared_fields(ctx, *span)? else {
                let tuple = held(ctx, PayloadValue::Tuple(elements.to_vec()))?;
                return Err(no_image(ctx, tuple, ty));
            };
            let cells = referenced()
                .map(|reference| reference.map(PayloadCell::Written))
                .collect::<Result<_, _>>()?;
            let addresses = PayloadValue::Pointer {
                memory: PayloadMemory::Slots(cells),
                offset: 0,
            };
            let addresses = held(ctx, addresses)?;
            let length = ParamKey::int(ctx, elements.len() as i64);
            let values: Vec<ParamKey> = fields
                .iter()
                .map(|field| {
                    if address_element(ctx, *field).is_some() {
                        addresses
                    } else {
                        length
                    }
                })
                .collect();
            return self.write_fields(ctx, cx, &values, &fields, offset);
        }
        let tuple = held(ctx, PayloadValue::Tuple(elements.to_vec()))?;
        self.write_struct(ctx, cx, tuple, ty, offset)
    }

    /// Write `elements` one after another, each of `element`.
    fn write_array(
        &mut self,
        ctx: &Context,
        cx: LayoutCx<'_>,
        elements: &[ParamKey],
        element: TypeHandle,
        offset: u64,
    ) -> Result<(), MaterializeError> {
        let stride = cx.layout_of(ctx, element)?.size;
        elements.iter().enumerate().try_for_each(|(index, item)| {
            self.write(ctx, cx, *item, element, offset + stride * index as u64)
        })
    }

    /// Write the constant `key` as a value of the declared struct `ty`.
    fn write_struct(
        &mut self,
        ctx: &Context,
        cx: LayoutCx<'_>,
        key: ParamKey,
        ty: TypeHandle,
        offset: u64,
    ) -> Result<(), MaterializeError> {
        let fields = cx
            .structs
            .declared_fields(ctx, ty)?
            .ok_or_else(|| no_image(ctx, key, ty))?;
        match (key.value(ctx), &*fields) {
            (Some(PayloadValue::Struct { fields: values, .. }), _)
                if values.len() == fields.len() =>
            {
                let values: Vec<_> = values.iter().map(|field| field.value).collect();
                self.write_fields(ctx, cx, &values, &fields, offset)
            }
            // A struct of one field holds a value of that field's type at its
            // own offset: a `Tuple`'s pack storage, a `DType`'s code, a held
            // scalar.
            (_, [field]) => self.write(ctx, cx, key, *field, offset),
            _ => Err(no_image(ctx, key, ty)),
        }
    }

    /// Write each of `values` at its field's offset in a C struct of
    /// `types` at `offset`.
    fn write_fields(
        &mut self,
        ctx: &Context,
        cx: LayoutCx<'_>,
        values: &[ParamKey],
        types: &[TypeHandle],
        offset: u64,
    ) -> Result<(), MaterializeError> {
        if values.len() != types.len() {
            return Err(MaterializeError(format!(
                "{} values for {} fields",
                values.len(),
                types.len()
            )));
        }
        let layout = cx.struct_layout(ctx, types)?;
        values
            .iter()
            .zip(types)
            .zip(&layout.offsets)
            .try_for_each(|((value, ty), at)| self.write(ctx, cx, *value, *ty, offset + at))
    }

    /// Write the constant `key`, of the lane type `ty`, as the lanes of `shape`, a dtype
    /// and a width: a scalar splats to every lane, and a `bool` vector packs
    /// one bit per lane.
    fn write_lanes(
        &mut self,
        ctx: &Context,
        key: ParamKey,
        ty: TypeHandle,
        shape: (Dtype, usize),
        offset: u64,
    ) -> Result<(), MaterializeError> {
        let (dtype, width) = shape;
        let unsupported = || {
            MaterializeError(format!(
                "the value `{}` at `{}` has no lanes of `{}`",
                spelled_constant(ctx, key),
                source(ctx, ty),
                dtype.name()
            ))
        };
        let one = |key: ParamKey| converted_lane(ctx, key, dtype).ok_or_else(unsupported);
        if let Some((_, lanes)) = key.lanes(ctx).filter(|(_, lanes)| lanes.len() > 1) {
            let lanes = (lanes.iter().map(|lane| fit_lane(lane, dtype)))
                .collect::<Option<Vec<_>>>()
                .filter(|lanes| lanes.len() == width)
                .ok_or_else(unsupported)?;
            return self.write_lanes_of(lanes, shape, offset);
        }
        if let Some(dtype) = key.as_dtype(ctx).filter(|_| width == 1) {
            let lane = CtLane::Int(i128::from(dtype.code()));
            return self.write_lanes_of(vec![lane], shape, offset);
        }
        let Some(value) = key.value(ctx) else {
            let lane = match key.as_index(ctx) {
                Some(index) => one(ParamKey::int(ctx, index))?,
                None => one(key)?,
            };
            return self.write_lanes_of(vec![lane], shape, offset);
        };
        let lanes: Vec<CtLane> = match value {
            // A struct of one field over lanes (a `SIMD`'s storage) holds
            // the field's lanes.
            PayloadValue::Struct { fields, .. }
                if let [PayloadValueField { value, .. }] = fields.as_slice() =>
            {
                return self.write_lanes(ctx, *value, ty, shape, offset);
            }
            _ => vec![one(
                nested_key(ctx, key).ok_or_else(|| not_constant(ctx, key))?
            )?],
        };
        self.write_lanes_of(lanes, shape, offset)
    }

    fn write_lanes_of(
        &mut self,
        lanes: Vec<CtLane>,
        (dtype, width): (Dtype, usize),
        offset: u64,
    ) -> Result<(), MaterializeError> {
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

impl From<LayoutError> for MaterializeError {
    fn from(error: LayoutError) -> Self {
        Self(error.to_string())
    }
}

/// The image of the constant `key` at `ty`.
///
/// A pointer whose frozen memory is all bytes (a string literal's address)
/// addresses those bytes interned as read-only text, as a constant global
/// holds them; a pointer nested in an aggregate addresses fresh memory,
/// which the aggregate owns.
///
/// # Errors
///
/// An expression, a value no image of `ty` holds, and a type with no layout.
pub fn materialize(
    ctx: &Context,
    cx: LayoutCx<'_>,
    key: ParamKey,
    ty: TypeHandle,
) -> Result<Image, MaterializeError> {
    let mut image = Image::sized(cx.layout_of(ctx, ty)?.size);
    if let Some(PayloadValue::Pointer {
        memory: PayloadMemory::Slots(slots),
        offset,
    }) = key.value(ctx)
        && address_parts(ctx, ty).is_some()
        && let Some(bytes) = frozen_bytes(ctx, slots)
    {
        image.relocate(0, Target::Text(bytes), *offset, cx)?;
    } else {
        image.write(ctx, cx, key, ty, 0)?;
    }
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
pub fn lane_shape(ctx: &Context, ty: TypeHandle) -> Option<(Dtype, usize)> {
    let (dtype, width) = if isa::<IndexType>(ctx, ty) {
        (Dtype::Int, 1)
    } else if is_bool_or_i1(ctx, ty) {
        (Dtype::Bool, 1)
    } else if dyn_cast::<IntegerType>(ctx, ty).is_some_and(|integer| integer.width() == 8) {
        (Dtype::UInt8, 1)
    } else {
        known(ctx, &held_vector(ctx, ty)?)?
    };
    let width = usize::try_from(width).ok()?;
    dtype.has_lane().then_some((dtype, width))
}

/// `lane` as a lane of `dtype`, when it is one of its kind: an integer
/// wraps to the dtype's width, a float rounds to its format.
fn fit_lane(lane: &CtLane, dtype: Dtype) -> Option<CtLane> {
    match lane {
        CtLane::Int(value) if dtype == Dtype::Bool => Some(CtLane::Bool(*value != 0)),
        CtLane::Int(value) if !dtype.is_float() => Some(CtLane::Int(
            crate::kgen::param::lane::wrap_lane(dtype, *value),
        )),
        CtLane::Float(bits) if dtype.is_float() => Some(CtLane::Float(
            dtype.round_lane(f64::from_bits(*bits)).to_bits(),
        )),
        CtLane::Bool(value) if dtype == Dtype::Bool => Some(CtLane::Bool(*value)),
        _ => None,
    }
}

/// Whether a pointer of type `ty` views memory another value owns: a
/// `Pointer` whose origin names that value's storage, as a `StringSpan`'s or
/// a `Span`'s does. A container's own storage pointer is untracked.
fn borrows(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<lit::StructType>(ctx, ty).is_some_and(|applied| match applied.args.as_slice() {
        [_, _, PayloadTyArg::Origin(origin), ..] => {
            !is_untracked(ctx, *origin) && !origin.isa::<UnknownAttr>(ctx)
        }
        _ => false,
    })
}

/// The bytes a frozen pointer's memory holds when every slot is an
/// initialized `UInt8` lane, as a string literal's are.
fn frozen_bytes(ctx: &Context, slots: &[PayloadCell]) -> Option<Vec<u8>> {
    slots
        .iter()
        .map(|slot| match slot.written()?.as_vector(ctx)? {
            (Dtype::UInt8, lanes) => match lanes.as_slice() {
                [CtLane::Int(byte)] => u8::try_from(*byte).ok(),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The constant `value` as an aggregate holds it.
fn held(ctx: &Context, value: PayloadValue) -> Result<ParamKey, MaterializeError> {
    nested(ctx, value).map_err(|error| MaterializeError(error.to_string()))
}

/// The refusal of `key`, which an aggregate holds and is no constant.
fn not_constant(ctx: &Context, key: ParamKey) -> MaterializeError {
    MaterializeError(format!("`{}` is no constant", source(ctx, key)))
}

/// The refusal of the constant `key`, which no image of `ty` holds.
fn no_image(ctx: &Context, key: ParamKey, ty: TypeHandle) -> MaterializeError {
    MaterializeError(format!(
        "the value `{}` at `{}` has no native image",
        spelled_constant(ctx, key),
        source(ctx, ty)
    ))
}

#[cfg(test)]
mod tests;
