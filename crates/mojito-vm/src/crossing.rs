//! The value crossing between compile-time values and the VM.
//!
//! A compile-time evaluation hands the VM its arguments as runtime values and
//! takes the result back as a compile-time value. Both directions admit the
//! same closed set: scalars and literals, `Bool`, `Str`, tuples,
//! compile-time lists, fieldwise structs, SIMD values, `DType`, a
//! function's symbol, and an untyped attribute, which the VM holds opaquely. A nominal
//! `String` lives in the VM's heap and is frozen by the VM that owns it
//! (`VmBackend::freeze`). The fuel every compile-time evaluation shares is
//! declared here too.

use crate::runtime::{RuntimeError, SimdLanes, Value};
use mojito_ast::lang_items::LangItem;
use mojito_types::ct::{CtLane, CtValue, FuncSymbolRef};

/// The quota of compile-time execution steps per compilation: elaboration
/// entries, instructions executed, frames entered. A hard bound, so
/// compile-time execution cannot hang the compiler.
pub const CTFE_FUEL: usize = 1_000_000;

/// A compile-time value as the runtime value the VM takes.
pub fn ct_to_vm(value: &CtValue) -> Result<Value, RuntimeError> {
    let lanes_of = |lanes: &[CtLane]| -> Result<SimdLanes, RuntimeError> {
        let mixed = || RuntimeError::Unsupported("mixed SIMD lane kinds".to_string());
        Ok(match lanes.first() {
            Some(CtLane::Float(_)) => SimdLanes::Float(
                lanes
                    .iter()
                    .map(|lane| match lane {
                        CtLane::Float(bits) => Some(f64::from_bits(*bits)),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(mixed)?,
            ),
            Some(CtLane::Bool(_)) => SimdLanes::Bool(
                lanes
                    .iter()
                    .map(|lane| match lane {
                        CtLane::Bool(value) => Some(*value),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(mixed)?,
            ),
            _ => SimdLanes::Int(
                lanes
                    .iter()
                    .map(|lane| match lane {
                        CtLane::Int(value) => Some(*value),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(mixed)?,
            ),
        })
    };
    match value {
        CtValue::Pointer { .. } => Err(RuntimeError::Unsupported(
            "frozen pointer memory requires a VM heap to thaw".to_string(),
        )),
        CtValue::StoreToMem(_) => Err(RuntimeError::Unsupported(
            "cannot materialize a reference into compile-time memory to a runtime value: \
             the type contains an origin referring to a compile-time value"
                .to_string(),
        )),
        CtValue::Int(n) | CtValue::Index(n) => Ok(Value::Int(*n)),
        CtValue::UInt(n) => Ok(Value::UInt(*n)),
        CtValue::Float(bits) => Ok(Value::Float64(f64::from_bits(*bits))),
        CtValue::IntLiteral(_) | CtValue::FloatLiteral(_) => {
            literal_ct_to_vm(value).ok_or_else(|| {
                RuntimeError::TypeError(format!("the literal `{value}` has no literal type"))
            })
        }
        CtValue::Bool(b) => Ok(Value::Bool(*b)),
        CtValue::None => Ok(Value::None),
        CtValue::Str(s) => Ok(Value::Str(s.clone())),
        CtValue::FuncSymbol(function) if function.is_bare() => {
            Ok(Value::Function(function.symbol.to_string()))
        }
        CtValue::FuncSymbol(function) => Err(RuntimeError::Unsupported(format!(
            "the specialization `{function}` reached the VM unnamed by the elaborator"
        ))),
        CtValue::Tuple(items)
        | CtValue::PopArray {
            elements: items, ..
        } => Ok(Value::Tuple(
            items.iter().map(ct_to_vm).collect::<Result<Vec<_>, _>>()?,
        )),
        CtValue::List(items) => Ok(Value::ComptimeList(
            items.iter().map(ct_to_vm).collect::<Result<Vec<_>, _>>()?,
        )),
        // A `DType` is held as its one `!kgen.dtype` field.
        CtValue::Struct { .. } if let Some(dtype) = mojito_types::types::dtype_of_value(value) => {
            Ok(Value::Dtype(dtype))
        }
        CtValue::Struct { name, fields } => Ok(Value::Struct {
            name: name.to_string(),
            fields: fields
                .iter()
                .map(|(field, value)| Ok::<_, RuntimeError>((field.clone(), ct_to_vm(value)?)))
                .collect::<Result<Vec<_>, _>>()?,
        }),
        CtValue::Variant {
            alternatives,
            index,
            payload,
        } => Ok(Value::Variant {
            alternatives: alternatives.clone(),
            index: *index,
            value: Box::new(thawed_payload(
                alternatives.get(*index),
                payload.as_deref().map_or(Ok(Value::None), ct_to_vm)?,
            )),
        }),
        CtValue::Simd { dtype, lanes } => Ok(Value::Simd {
            dtype: *dtype,
            lanes: lanes_of(lanes)?,
        }),
        CtValue::Dtype(dtype) => Ok(Value::Dtype(*dtype)),
        CtValue::MlirAttr(_)
        | CtValue::KgenString(_)
        | CtValue::PopIntLiteral(_)
        | CtValue::PopFloatLiteral(_)
        | CtValue::KgenTarget(_)
        | CtValue::Generator(_) => Ok(Value::Attribute(value.clone())),
        CtValue::Type(_)
        | CtValue::Trait(_)
        | CtValue::Expr(_)
        | CtValue::Deferred(_)
        | CtValue::RemovedArg => Err(RuntimeError::Unsupported(
            "type-valued or symbolic values cannot cross into VM CTFE".to_string(),
        )),
        // A collection crosses into VM CTFE only as its materialized display
        // in a synthesized entry, never as a runtime value.
        CtValue::Dict { .. } | CtValue::Set { .. } => Err(RuntimeError::Unsupported(
            "a compile-time collection crosses into VM CTFE only through a synthesized entry"
                .to_string(),
        )),
    }
}

/// The compile-time value of a literal register of the type `ty`.
///
/// The register holds the empty literal struct, so its number or text is
/// the type's `value` parameter. `None` when `ty` is no closed literal type.
pub fn literal_vm_to_ct(ty: &mojito_types::types::Ty) -> Option<CtValue> {
    if let Some(text) = ty.kind().string_literal_text() {
        return Some(CtValue::Str(text.to_string()));
    }
    Some(match crate::runtime::literal_of(ty)? {
        crate::runtime::ExactNum::Int(value) => CtValue::IntLiteral(value),
        crate::runtime::ExactNum::Float(value) => CtValue::FloatLiteral(value),
    })
}

/// A runtime value the VM produced as a compile-time value. A literal is
/// the empty struct its type carries the value of, so it
/// crosses through [`literal_vm_to_ct`] at its type instead.
pub fn vm_to_ct(value: Value) -> Result<CtValue, RuntimeError> {
    match value {
        Value::Int(n) => Ok(CtValue::Int(n)),
        Value::UInt(n) => Ok(CtValue::UInt(n)),
        Value::Float64(value) => Ok(CtValue::Float(value.to_bits())),
        Value::Bool(b) => Ok(CtValue::Bool(b)),
        Value::Str(s) => Ok(CtValue::Str(s)),
        Value::Tuple(items) => Ok(CtValue::Tuple(
            items
                .into_iter()
                .map(vm_to_ct)
                .collect::<Result<Vec<_>, _>>()?,
        )),
        Value::ComptimeList(items) => Ok(CtValue::List(
            items
                .into_iter()
                .map(vm_to_ct)
                .collect::<Result<Vec<_>, _>>()?,
        )),
        Value::Simd { dtype, lanes } => Ok(CtValue::Simd {
            dtype,
            lanes: match lanes {
                SimdLanes::Int(values) => values.into_iter().map(CtLane::Int).collect(),
                SimdLanes::Float(values) => values
                    .into_iter()
                    .map(|x| CtLane::Float(x.to_bits()))
                    .collect(),
                SimdLanes::Bool(values) => values.into_iter().map(CtLane::Bool).collect(),
            },
        }),
        Value::Dtype(dtype) => Ok(CtValue::Dtype(dtype)),
        Value::Attribute(value) => Ok(value),
        Value::None => Ok(CtValue::None),
        Value::Function(symbol) => Ok(CtValue::FuncSymbol(FuncSymbolRef::bare(symbol))),
        other => Err(RuntimeError::Unsupported(format!(
            "VM CTFE returned unsupported runtime value {other}"
        ))),
    }
}

/// The empty literal struct a compile-time numeric literal `value` is at
/// run time, its number moved to the register's `IntLiteral[v]` or
/// `FloatLiteral[v]` type. `None` when `value` is no numeric literal.
pub(crate) fn literal_ct_to_vm(value: &CtValue) -> Option<Value> {
    mojito_types::types::Ty::of_literal_value(value)
        .as_ref()
        .and_then(crate::runtime::literal_value)
}

/// A thawed variant payload at its alternative's type: a nominal `Tuple`
/// froze as its elements (`freeze_value`), which its storage field holds.
pub(crate) fn thawed_payload(alternative: Option<&mojito_types::types::Ty>, value: Value) -> Value {
    match (alternative.map(mojito_types::types::Ty::kind), value) {
        (Some(mojito_types::types::TyKind::Struct(name, _)), Value::Tuple(elements))
            if is_nominal_tuple(name) =>
        {
            Value::Struct {
                name: name.to_string(),
                fields: vec![("storage".to_string(), Value::Tuple(elements))],
            }
        }
        (_, value) => value,
    }
}

/// Whether the struct `name` is an instance of the nominal `Tuple`.
pub(crate) fn is_nominal_tuple(name: &str) -> bool {
    let template = name.split_once("$mono$").map_or(name, |(base, _)| base);
    template
        .strip_suffix(LangItem::Tuple.linked())
        .is_some_and(|module| module.is_empty() || module.ends_with('$'))
}
