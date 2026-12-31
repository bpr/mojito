//! The rules of memory lowering.
//!
//! The dialects' `lower-lit` and `lower-arg-conventions` read how an entry
//! register is rebound to the form an instance binds its parameter in
//! ([`entry_rebinding`]), and how a place's step addresses a field or an
//! element ([`field_index`], [`index_constant`], [`spreads_open_pack`],
//! [`projections_agree`]).

use crate::kgen::param::value::ScalarValue;
use pliron::context::Context;
use pliron::r#type::TypeHandle;

use crate::call_bindings::ParameterBinding;
use crate::kgen::constant::{Constant, ConstantAttr};
use crate::kgen::declared_params::is_spread;
use crate::kgen::memory::GepIndex;
use crate::kgen::param::domain::{spelled_type, vector};
use crate::kgen::param::order::{same, same_lowered};
use crate::kgen::types::PointerType;
use crate::library_names::MLIR_VALUE_FIELD;
use crate::lit::type_decl_info::TypeDeclInfo;
use crate::lit::types::RefType;
use crate::place::Proj;
use crate::types::{PayloadAddressSpace, dyn_cast, isa};

/// How an entry register of type `entry_ty`, for a parameter of type
/// `param` an instance binds as `binding`, is rebound.
///
/// The dialects' `lower-arg-conventions` rebinds it so; `None` when it
/// holds the parameter as the instance binds it.
#[must_use]
pub fn entry_rebinding(
    ctx: &Context,
    entry_ty: TypeHandle,
    param: TypeHandle,
    binding: ParameterBinding,
) -> Option<EntryRebinding> {
    let addresses = matches!(binding, ParameterBinding::Address | ParameterBinding::Out);
    let holds = same_lowered(ctx, entry_ty, param);
    let pointee = dyn_cast::<PointerType>(ctx, entry_ty).map(|pointer| pointer.element);
    match pointee {
        Some(element) if !addresses && !holds && same_lowered(ctx, element, param) => {
            Some(EntryRebinding::Store { value: element })
        }
        _ if addresses && holds && !isa::<RefType>(ctx, param) => Some(EntryRebinding::Load {
            pointer: PointerType::get(ctx, entry_ty, PayloadAddressSpace::Known(0)).into(),
        }),
        _ => None,
    }
}

/// How [`entry_rebinding`] rebinds one entry register: upstream's
/// `FuncTransform::applyPointerTransform` and `applyValueTransform`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryRebinding {
    /// The entry register addresses storage of the value the instance
    /// passes: the new entry register holds that value, of type `value`,
    /// which the entry stores into a fresh allocation the old one names.
    Store { value: TypeHandle },
    /// The entry register holds the value the instance passes by address:
    /// the new entry register is that address, of type `pointer`, which the
    /// entry loads the old one from.
    Load { pointer: TypeHandle },
}

/// The position and type of field `field` of a value of `ty`, as a place's
/// field step addresses it: a SIMD's `_mlir_value` is field 0 of its storage.
///
/// # Errors
///
/// The tail of `lower-memory`'s refusal: a field `ty` does not declare.
pub fn field_index(
    ctx: &Context,
    info: &TypeDeclInfo,
    ty: TypeHandle,
    field: &str,
) -> Result<(usize, TypeHandle), String> {
    let absent = || format!(" of the field `{field}` of `{}`", spelled_type(ctx, ty));
    if vector(ctx, ty).is_some() {
        return info
            .struct_gep_fields(ctx, ty)
            .filter(|_| field == MLIR_VALUE_FIELD)
            .and_then(|fields| Some((0, *fields.first()?)))
            .ok_or_else(absent);
    }
    let fields = info.field_types(ctx, ty).ok_or_else(|| {
        format!(
            " of a field of `{}`, which declares none",
            spelled_type(ctx, ty)
        )
    })?;
    fields
        .iter()
        .position(|(name, _)| name == field)
        .map(|position| (position, fields[position].1))
        .ok_or_else(|| format!(" of `{}`'s absent field `{field}`", spelled_type(ctx, ty)))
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
        Some(key) => match key.as_scalar(ctx)? {
            ScalarValue::Int(value) => u64::try_from(value).ok().map(GepIndex::Known),
            _ => None,
        },
        None => Some(GepIndex::of(ctx, *attr)),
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
        (Proj::FieldAt(a), Proj::FieldAt(b)) => same(ctx, *a, *b),
        (Proj::Rebind, Proj::Rebind) => true,
        _ => false,
    }
}

/// Whether a pack's `elements` spread a pack or list still open
/// (`[*Ts]`), so an element's position waits on its length, which only
/// elaboration closes.
pub fn spreads_open_pack(ctx: &Context, elements: &[TypeHandle]) -> bool {
    elements.iter().any(|element| is_spread(ctx, *element))
}
