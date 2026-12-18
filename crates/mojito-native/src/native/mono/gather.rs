//! The per-instance closing of a template's lane gathers.
//!
//! A `shuffle`, `slice`, or `join` whose receiver width or own compile-time
//! arguments name a template's binders keeps its method's form of the mask
//! in MIR. Substitution closes the form's expressions; once the instance's
//! register types name the receiver's width, the elaborator checks the mask
//! against the method's constraints and folds it to its lane indices, as the
//! pin's `comptime assert`s run at instantiation. A violated constraint
//! fails the instance.
//!
//! A `pop.simd.shuffle` op's mask may be known in the template, or an
//! attribute it computes from its parameters (`_shuffle_list`'s
//! `mask._array`), which the instance lowers to its lanes; and a width
//! the mask is checked against may be a binder. The instance runs that part
//! of the op's verifier, as the pin's pass manager does. So does a `pop.array.get`
//! or `pop.array.replace` whose index or array size a binder names.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::types::LaneMask;
use mojito_types::types::TyKind;

impl Specializer<'_> {
    /// Fold every lane mask the instance `function` of `template` reaches to
    /// its indices; one the bindings leave open stays for the verifier's
    /// concrete mode to name.
    pub(super) fn close_lane_masks(
        &self,
        template: &str,
        function: &mut MirFunction,
    ) -> Result<(), MonoError> {
        close_blocks(&mut function.body, &function.reg_types)
            .map_err(|message| self.instantiation_failure(template, message))
    }

    pub(super) fn instantiation_failure(&self, template: &str, message: String) -> MonoError {
        MonoError {
            kind: MonoErrorKind::Instantiation,
            ..self.error(Some(template), message)
        }
    }
}

/// The lanes of a closed mask attribute `constant`, or the failure of one
/// that is no list of indices.
pub(super) fn mask_lanes(constant: &CtValue) -> Result<Vec<usize>, String> {
    LaneMask::attribute_lanes(constant)
        .ok_or_else(|| "'pop.simd.shuffle' op expected mask to be a list of indices".to_string())
}

/// Close the masks of one block list and the regions below it; the first
/// constraint a gather breaks is returned.
fn close_blocks(block: &mut MirBlock, reg_types: &HashMap<u32, Ty>) -> Result<(), String> {
    for instruction in &mut block.instrs {
        match &mut **instruction {
            MirInstr::SimdShuffle {
                dest,
                value,
                other,
                mask: mask @ LaneMask::Attribute(_),
            } => {
                let LaneMask::Attribute(attribute) = &*mask else {
                    continue;
                };
                let Some(constant) = attribute.as_constant() else {
                    continue;
                };
                let lanes = mask_lanes(constant)?;
                if other.is_some() {
                    verify_shuffle_lanes(reg_types.get(&dest.0), reg_types.get(&value.0), &lanes)?;
                }
                *mask = LaneMask::Known(lanes);
            }
            MirInstr::SimdShuffle {
                dest,
                value,
                other: Some(_),
                mask: LaneMask::Known(lanes),
            } => verify_shuffle_lanes(reg_types.get(&dest.0), reg_types.get(&value.0), lanes)?,
            MirInstr::ArrayGet { array, index, .. } => {
                verify_array_index("get", reg_types.get(&array.0), index)?;
            }
            MirInstr::ArrayReplace { array, index, .. } => {
                verify_array_index("replace", reg_types.get(&array.0), index)?;
            }
            instruction => {
                for region in mojito_mir::mir::instruction_regions_mut(instruction) {
                    close_blocks(region, reg_types)?;
                }
            }
        }
    }
    Ok(())
}

/// Upstream's `pop.array.get` and `pop.array.replace` bound check over an
/// instance's index and the size of its `array`, which the template's check
/// could not read.
pub(super) fn verify_array_index(
    op: &str,
    array: Option<&Ty>,
    index: &mojito_mir::mir::Const,
) -> Result<(), String> {
    let Some(TyKind::PopArray { size, .. }) = array.map(Ty::kind) else {
        return Ok(());
    };
    match (index.index_attribute(), size.known()) {
        (Some(index), Some(size)) if u64::try_from(index).map_or(true, |index| index >= size) => {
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
    dest: Option<&Ty>,
    value: Option<&Ty>,
    lanes: &[usize],
) -> Result<(), String> {
    let width = |ty: Option<&Ty>| {
        ty.and_then(|ty| mojito_types::types::kgen_simd_slots(ty.kind()))
            .and_then(|(_, width)| width.known())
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
