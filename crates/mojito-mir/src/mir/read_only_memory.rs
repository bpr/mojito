//! Which array constants upstream's `StackReuse` (`StackReuse.cpp`)
//! promotes to a `pop.global_constant` (`optimizeReadOnlyMemory`).
//!
//! Both copies of `stack-reuse`, MIR's and the dialects', ask it of the
//! type of the one constant stored through an allocation before they make
//! the allocation the global.

use super::MirDeclarations;
use mojito_types::types::{ArraySize, Ty, TyKind};

/// The size in bytes from which a read-only array constant's allocation
/// becomes a global constant: upstream's
/// `kgen-stack-reuse-promote-to-global-threshold`, at its default.
pub const PROMOTE_TO_GLOBAL_THRESHOLD: u64 = 1024;

/// Whether an array constant of `ty` is promoted: a `!pop.array` of at
/// least [`PROMOTE_TO_GLOBAL_THRESHOLD`] bytes whose element type
/// upstream's `isSupportedType` admits.
pub fn promotable(ty: &Ty, declarations: &MirDeclarations) -> bool {
    let TyKind::PopArray {
        size: ArraySize::Known(count),
        element,
    } = ty.kind()
    else {
        return false;
    };
    supported_layout(element, declarations).is_some_and(|(size, align)| {
        size.next_multiple_of(align).saturating_mul(*count) >= PROMOTE_TO_GLOBAL_THRESHOLD
    })
}

/// The size and alignment of `ty` when upstream's `isSupportedType`
/// admits it into a `pop.global_constant`: a scalar (an integer, a float,
/// or a one-lane vector), or a struct of such types.
fn supported_layout(ty: &Ty, declarations: &MirDeclarations) -> Option<(u64, u64)> {
    let lane = |bits: u32| {
        let bytes = u64::from(bits.div_ceil(8)).next_power_of_two();
        (bytes, bytes)
    };
    match ty.kind() {
        TyKind::Index => Some((8, 8)),
        TyKind::I1 | TyKind::Ui8 => Some((1, 1)),
        TyKind::KgenSimd { dtype, width } => match (dtype.known(), width.known()) {
            (Some(dtype), Some(1)) => Some(lane(dtype.bit_width())),
            _ => None,
        },
        TyKind::Struct(..) => {
            let (mut size, mut align) = (0_u64, 1_u64);
            for field in declarations.struct_gep_fields(ty)? {
                let (field_size, field_align) = supported_layout(&field, declarations)?;
                size = size.next_multiple_of(field_align) + field_size;
                align = align.max(field_align);
            }
            Some((size.next_multiple_of(align), align))
        }
        _ => None,
    }
}
