//! The per-instance checks of a template's lane gathers.
//!
//! A `pop.simd_shuffle`'s mask, or a width it is checked against, may be an
//! attribute a template's binders name (`_shuffle_list`'s `mask._array`),
//! and so may a `pop.array_get`'s or `pop.array_replace`'s index or array
//! size. Once the instance closes them, the elaborator runs that part of the
//! op's verifier, as the pin's pass manager does: a mask's lanes
//! ([`mask_lanes`]) against the operands' widths ([`verify_shuffle_lanes`]),
//! and an index against the array's size ([`verify_array_index`]). A
//! violated check fails the instance.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::constant::Constant;
use mojito_dialect::kgen::param::domain::{known_width, storage};
use mojito_dialect::pop::types::{ArraySizeSlot, ArrayType};

impl Specializer<'_> {
    pub(super) fn instantiation_failure(&self, template: &str, message: String) -> MonoError {
        MonoError {
            kind: MonoErrorKind::Instantiation,
            ..self.error(Some(template), message)
        }
    }
}

/// The lanes of a closed mask attribute `constant`, or the failure of one
/// that is no list of indices.
pub(super) fn mask_lanes(ctx: &Context, constant: &PayloadValue) -> Result<Vec<usize>, String> {
    constant
        .mask_lanes(ctx)
        .ok_or_else(|| "'pop.simd.shuffle' op expected mask to be a list of indices".to_string())
}

/// Upstream's `pop.array.get` and `pop.array.replace` bound check over an
/// instance's index and the size of its `array`, which the template's check
/// could not read.
pub(super) fn verify_array_index(
    ctx: &Context,
    op: &str,
    array: TypeHandle,
    index: &Constant,
) -> Result<(), String> {
    let size = dyn_cast::<ArrayType>(ctx, array).map(|array| array.size.clone());
    match (index.index(ctx), size) {
        (Some(index), Some(ArraySizeSlot::Known(size)))
            if u64::try_from(index).map_or(true, |index| index >= size) =>
        {
            Err(format!(
                "'pop.array.{op}' op array index out of bounds: {index}"
            ))
        }
        _ => Ok(()),
    }
}

/// Upstream's `pop.simd.shuffle` verifier over an instance's widths, which
/// the template's check could not read: the result, a `dest`, has a lane
/// per mask element, and every element indexes the lanes of the two
/// operands, each a `value`.
pub(super) fn verify_shuffle_lanes(
    ctx: &Context,
    (dest, value): (TypeHandle, TypeHandle),
    lanes: &[usize],
) -> Result<(), String> {
    let width = |ty| {
        storage(ctx, ty)
            .and_then(|vector| known_width(ctx, &vector))
            .and_then(|width| usize::try_from(width).ok())
    };
    if width(dest).is_some_and(|result| result != lanes.len()) {
        return Err(format!(
            "'pop.simd.shuffle' op expected result to be a vector of {} elements",
            lanes.len()
        ));
    }
    match width(value).and_then(|width| lanes.iter().find(|lane| **lane >= 2 * width)) {
        Some(lane) => Err(format!(
            "'pop.simd.shuffle' op mask element {lane} is out of bounds"
        )),
        None => Ok(()),
    }
}
