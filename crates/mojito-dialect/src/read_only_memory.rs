//! Which array constants upstream's `StackReuse` (`StackReuse.cpp`)
//! promotes to a `pop.global_constant` (`optimizeReadOnlyMemory`).
//!
//! `stack-reuse` asks it of the type of the one constant stored through
//! an allocation before it makes the allocation the global.

use pliron::builtin::types::IntegerType;
use pliron::context::Context;
use pliron::r#type::TypeHandle;

use crate::kgen::param::domain::known;
use crate::kgen::types::SimdType;
use crate::lit::type_decl_info::TypeDeclInfo;
use crate::lit::types::StructType;
use crate::mojito::IndexType;
use crate::pop::types::{ArraySizeSlot, ArrayType};
use crate::types::{dyn_cast, isa};

/// Whether an array constant of `ty` is promoted: a `!pop.array` of at
/// least [`PROMOTE_TO_GLOBAL_THRESHOLD`] bytes whose element type
/// upstream's `isSupportedType` admits.
pub fn promotable(ctx: &Context, ty: TypeHandle, info: &TypeDeclInfo) -> bool {
    let Some(array) = dyn_cast::<ArrayType>(ctx, ty) else {
        return false;
    };
    let ArraySizeSlot::Known(count) = array.size else {
        return false;
    };
    supported_layout(ctx, array.element, info).is_some_and(|(size, align)| {
        size.next_multiple_of(align).saturating_mul(count) >= PROMOTE_TO_GLOBAL_THRESHOLD
    })
}

/// The size in bytes from which a read-only array constant's allocation
/// becomes a global constant: upstream's
/// `kgen-stack-reuse-promote-to-global-threshold`, at its default.
const PROMOTE_TO_GLOBAL_THRESHOLD: u64 = 1024;

/// The size and alignment of `ty` when upstream's `isSupportedType`
/// admits it into a `pop.global_constant`: a scalar (an integer, a float,
/// or a one-lane vector), or a struct of such types.
fn supported_layout(ctx: &Context, ty: TypeHandle, info: &TypeDeclInfo) -> Option<(u64, u64)> {
    let lane = |bits: u32| {
        let bytes = u64::from(bits.div_ceil(8)).next_power_of_two();
        (bytes, bytes)
    };
    if isa::<IndexType>(ctx, ty) {
        return Some((8, 8));
    }
    if isa::<IntegerType>(ctx, ty) {
        return Some((1, 1));
    }
    if let Some(storage) = dyn_cast::<SimdType>(ctx, ty) {
        return match known(ctx, &storage)? {
            (dtype, 1) => Some(lane(dtype.bit_width())),
            _ => None,
        };
    }
    if !isa::<StructType>(ctx, ty) {
        return None;
    }
    let (mut size, mut align) = (0_u64, 1_u64);
    for field in info.struct_gep_fields(ctx, ty)? {
        let (field_size, field_align) = supported_layout(ctx, field, info)?;
        size = size.next_multiple_of(field_align) + field_size;
        align = align.max(field_align);
    }
    Some((size.next_multiple_of(align), align))
}
