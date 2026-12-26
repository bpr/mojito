//! The rules of memory lowering.
//!
//! The dialects' `lower-lit` and `lower-arg-conventions` read how an entry
//! register is rebound to the form an instance binds its parameter in
//! ([`entry_rebinding`]), and how a place's step addresses a field or an
//! element ([`field_index`], [`index_constant`], [`spreads_open_pack`],
//! [`projections_agree`]).

use mojito_checked::declarations::Declarations;
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind, lit_lowered_type};
use pliron::context::Context;

use crate::call_bindings::ParameterBinding;
use crate::kgen::constant::{Constant, ConstantAttr};
use crate::kgen::memory::GepIndex;
use crate::kgen::param::order::same;
use crate::kgen::param::value::PayloadValue;
use crate::place::Proj;

/// How an entry register of type `entry_ty`, for a parameter of type
/// `param` an instance binds as `binding`, is rebound.
///
/// The dialects' `lower-arg-conventions` rebinds it so; `None` when it
/// holds the parameter as the instance binds it.
#[must_use]
pub fn entry_rebinding(
    entry_ty: &Ty,
    param: &Ty,
    binding: ParameterBinding,
) -> Option<EntryRebinding> {
    let same = |a: &Ty, b: &Ty| lit_lowered_type(a) == lit_lowered_type(b);
    let addresses = matches!(binding, ParameterBinding::Address | ParameterBinding::Out);
    match entry_ty.kind() {
        TyKind::KgenPointer { element, .. }
            if !addresses && !same(entry_ty, param) && same(element, param) =>
        {
            Some(EntryRebinding::Store {
                value: element.clone(),
            })
        }
        _ if addresses && same(entry_ty, param) && !matches!(param.kind(), TyKind::Ref(_)) => {
            Some(EntryRebinding::Load {
                pointer: Ty::kgen_pointer(entry_ty.clone(), AddressSpaceSlot::GENERIC),
            })
        }
        _ => None,
    }
}

/// How [`entry_rebinding`] rebinds one entry register: upstream's
/// `FuncTransform::applyPointerTransform` and `applyValueTransform`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryRebinding {
    /// The entry register addresses storage of the value the instance
    /// passes: the new entry register holds that value, of type `value`,
    /// which the entry stores into a fresh allocation the old one names.
    Store { value: Ty },
    /// The entry register holds the value the instance passes by address:
    /// the new entry register is that address, of type `pointer`, which the
    /// entry loads the old one from.
    Load { pointer: Ty },
}

/// The position and type of field `field` of a value of `ty`, whose
/// structs `declarations` declares, as a place's field step addresses it:
/// a SIMD's `_mlir_value` is field 0 of its storage.
///
/// # Errors
///
/// The tail of `lower-memory`'s refusal: a field `ty` does not declare.
pub fn field_index(
    declarations: &Declarations,
    ty: &Ty,
    field: &str,
) -> Result<(usize, Ty), String> {
    if let Some(storage) = mojito_types::types::simd_storage(ty) {
        return (field == mojito_types::ct::MLIR_VALUE_FIELD)
            .then_some((0, storage))
            .ok_or_else(|| format!(" of the field `{field}` of `{ty}`"));
    }
    let fields = declarations
        .field_types(ty)
        .ok_or_else(|| format!(" of a field of `{ty}`, which declares none"))?;
    fields
        .iter()
        .position(|(name, _)| name == field)
        .map(|position| (position, fields[position].1.clone()))
        .ok_or_else(|| format!(" of `{ty}`'s absent field `{field}`"))
}

/// The index attribute a register the constant `constant` defines holds.
///
/// A place's subscript reads a non-negative `Int`'s position, a
/// compile-time parameter's (a `comptime for` variable's) expression, or
/// its position where it folds to one.
pub fn index_constant(ctx: &Context, constant: &Constant) -> Option<GepIndex> {
    let ConstantAttr::Param(attr) = &constant.value else {
        return None;
    };
    match constant.closed(ctx) {
        Some(PayloadValue::Int(value)) => u64::try_from(*value).ok().map(GepIndex::Known),
        Some(_) => None,
        None => Some(GepIndex::of(ctx, attr)),
    }
}

/// Whether a reference binding's projection `recorded` is the place step
/// `used`.
#[must_use]
pub fn projections_agree(ctx: &Context, recorded: &Proj, used: &Proj) -> bool {
    match (recorded, used) {
        (Proj::Field(a), Proj::Field(b)) => a == b,
        (Proj::Index(_), Proj::Index(_)) => true,
        (Proj::ConstIndex(a), Proj::ConstIndex(b)) => a == b,
        (Proj::Variant(a), Proj::Variant(b)) => a.may_equal(b),
        (Proj::FieldAt(a), Proj::FieldAt(b)) => same(ctx, a.0, b.0),
        (Proj::Rebind, Proj::Rebind) => true,
        _ => false,
    }
}

/// Whether a pack's `elements` spread a pack or list still open
/// (`[*Ts]`), so an element's position waits on its length, which only
/// elaboration closes.
pub fn spreads_open_pack(elements: &[Ty]) -> bool {
    elements.iter().any(|element| {
        mojito_types::types::pack_spread(std::slice::from_ref(element)).is_some()
            || mojito_types::types::list_spread(element).is_some()
    })
}
