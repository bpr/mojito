//! VM call-slot materialization, defaults, variadics, and frame construction.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::call::{CallLayout, LayoutSlot};
use mojito_types::types::TyKind;

/// Const-fold a default-argument expression to a value of the slot type
/// `ty`. Handles the literal forms (and a unary minus over one) that
/// defaults use in practice: a numeric literal is the empty literal of a
/// literal-typed slot, and is converted at any other, as its parameter's
/// declared conversion converts it. A non-constant default folds to `None`
/// and errors only if that slot is actually taken.
pub(super) fn checked_const_value(
    value: &CheckedConst,
    ty: Option<&Ty>,
) -> Result<Value, RuntimeError> {
    let literal = |number: crate::runtime::ExactNum| match ty {
        Some(ty) if ty.is_numeric_literal() => crate::runtime::literal_value(ty)
            .ok_or_else(|| crate::runtime::literal_type_error(Some(ty))),
        Some(ty) => crate::runtime::materialize_literal(&number, peel_references(ty)),
        None => Err(crate::runtime::literal_type_error(None)),
    };
    Ok(match value {
        CheckedConst::Int(value) => literal(crate::runtime::ExactNum::Int(value.clone()))?,
        CheckedConst::Float(value) => literal(crate::runtime::ExactNum::Float(value.clone()))?,
        CheckedConst::Bool(value) => Value::Bool(*value),
        CheckedConst::String(value) => ty
            .filter(|ty| ty.is_string_literal())
            .and_then(crate::runtime::literal_value)
            .unwrap_or_else(|| Value::Str(value.clone())),
        CheckedConst::None => Value::None,
        // A `Construct` or `Evaluate` default runs code in interpreter
        // context (`bind_for_call`), so it never reaches this pure
        // value-folder.
        CheckedConst::Construct { .. } | CheckedConst::Evaluate { .. } => Value::None,
    })
}

/// Bind a call's operands to a function's parameter slots, producing the
/// ordered argument values the frame binds. A call passes one operand per
/// slot of the callee's layout ([`CallLayout`]), as upstream's call does:
/// each regular parameter's, coerced to its type, and the positional and
/// keyword collectors it builds, whole; a call through a function value
/// whose target lowering did not hold stops short of trailing defaults,
/// which `make_default` supplies.
pub(super) fn bind_args(
    name: &str,
    sig: &FnSig,
    argv: &[Value],
    kwargs: &[(String, Value)],
    mut make_default: impl FnMut(usize) -> Result<Value, RuntimeError>,
) -> Result<Vec<Value>, RuntimeError> {
    let layout = CallLayout::new(
        sig.param_names.len(),
        sig.variadic.as_ref().map(|_| sig.variadic_index),
        sig.kw_variadic.as_ref().map(|_| sig.kw_variadic_index),
    );
    let placed;
    let argv = if kwargs.is_empty() {
        argv
    } else {
        placed = subscript_keywords_placed(name, sig, layout, argv, kwargs)?;
        placed.as_slice()
    };
    let operands = layout
        .bind(&sig.param_names, &sig.required, argv.len())
        .map_err(|error| runtime_match_error(error, name))?;
    let mut out = Vec::with_capacity(layout.len());
    for index in 0..layout.len() {
        let value = match layout.slot(index) {
            Some(LayoutSlot::Regular(slot)) => {
                let value = match operands.regular[slot] {
                    Some(operand) => argv[operand].clone(),
                    None => make_default(slot)?,
                };
                crate::runtime::coerce_checked(value, &sig.param_types[slot])
            }
            // The call passes the collector it builds (an owned pack's
            // `tuple.make`, a `VariadicPack` or a `VariadicList`), as
            // upstream's call passes the pack.
            Some(LayoutSlot::Variadic) => {
                let collector = operands.variadic.map(|operand| &argv[operand]);
                match (collector, sig.variadic.as_ref().map(Ty::kind)) {
                    (Some(Value::Tuple(elements)), Some(TyKind::RuntimePack(element_types)))
                        if elements.len() != element_types.len() =>
                    {
                        return Err(RuntimeError::ArityMismatch {
                            name: name.to_string(),
                            expected: element_types.len(),
                            got: elements.len(),
                        });
                    }
                    // A `read` or `mut` collector is the `VariadicPack`
                    // over its elements' references.
                    (Some(collected @ (Value::Tuple(_) | Value::Struct { .. })), _) => {
                        collected.clone()
                    }
                    _ => return Err(no_collector(name)),
                }
            }
            // The keyword collector it builds (`StringDict[V]()` filled by
            // `_insert`), or the one it forwards (`**kwargs^`), as upstream's
            // call passes the dictionary.
            Some(LayoutSlot::KwVariadic) => operands
                .kw_variadic
                .map(|operand| argv[operand].clone())
                .ok_or_else(|| no_collector(name))?,
            None => return Err(no_collector(name)),
        };
        out.push(value);
    }
    Ok(out)
}

/// The operands of a subscript (`index.multi`, `index.multi_set`), which
/// still passes keyword operands by name, in its accessor's `layout`, as
/// the shared call matcher binds them.
fn subscript_keywords_placed(
    name: &str,
    sig: &FnSig,
    layout: CallLayout,
    argv: &[Value],
    kwargs: &[(String, Value)],
) -> Result<Vec<Value>, RuntimeError> {
    let keywords: Vec<&str> = kwargs.iter().map(|(keyword, _)| keyword.as_str()).collect();
    let matched = match_call_slots(
        &sig.param_names,
        &sig.required,
        sig.positional_only,
        sig.keyword_only,
        argv.len(),
        &keywords,
        CallVariadics {
            positional: sig.variadic.is_some(),
            keyword: sig.kw_variadic.is_some(),
        },
    )
    .map_err(|error| runtime_match_error(error, name))?;
    let positional: Vec<usize> = (0..argv.len()).collect();
    let keyword: Vec<usize> = (argv.len()..argv.len() + kwargs.len()).collect();
    let operands = layout
        .place(&matched, &positional, &keyword)
        .ok_or_else(|| no_collector(name))?;
    Ok(operands
        .into_iter()
        .map(|index| {
            argv.get(index)
                .cloned()
                .unwrap_or_else(|| kwargs[index - argv.len()].1.clone())
        })
        .collect())
}

/// The struct value `name` of one value per field, in declaration order,
/// each coerced to its field type, running no constructor: a
/// `struct.create`. A held struct ([`StructDef::register_field`]) is its
/// one field's value.
pub(super) fn struct_value(
    def: &StructDef,
    name: &str,
    mut args: Vec<Value>,
) -> Result<Value, RuntimeError> {
    if def.fields.len() != args.len() {
        return Err(RuntimeError::ArityMismatch {
            name: name.to_string(),
            expected: def.fields.len(),
            got: args.len(),
        });
    }
    if def.register_field.is_some()
        && let [(_, ty)] = def.fields.as_slice()
        && let Some(value) = args.pop()
    {
        return Ok(crate::runtime::coerce_checked(value, ty));
    }
    let fields = def
        .fields
        .iter()
        .zip(args)
        .map(|((fname, fty), arg)| (fname.clone(), crate::runtime::coerce_checked(arg, fty)))
        .collect();
    Ok(Value::Struct {
        name: name.to_string(),
        fields,
    })
}

/// A call of `function`, which collects a positional pack, that passes no
/// collector: MIR lowering builds one at every call.
fn no_collector(function: &str) -> RuntimeError {
    RuntimeError::TypeError(format!(
        "a call of '{function}' passes no positional collector"
    ))
}

fn runtime_match_error(error: mojito_ast::call::MatchError, function: &str) -> RuntimeError {
    use mojito_ast::call::MatchError;
    match error {
        MatchError::TooManyPositional { expected, got } => RuntimeError::ArityMismatch {
            name: function.to_string(),
            expected,
            got,
        },
        MatchError::UnknownKeyword(keyword) => RuntimeError::TypeError(format!(
            "'{function}' got an unexpected keyword argument '{keyword}'"
        )),
        MatchError::PositionalOnly(keyword) => RuntimeError::TypeError(format!(
            "'{function}' got positional-only argument '{keyword}' passed as keyword"
        )),
        MatchError::Duplicate(keyword) => RuntimeError::TypeError(format!(
            "'{function}' got argument '{keyword}' more than once"
        )),
        MatchError::Missing(parameter) => RuntimeError::TypeError(format!(
            "'{function}' missing required argument '{parameter}'"
        )),
        // The checker rejects each of these shapes before a call reaches
        // the VM.
        spread @ (MatchError::RepeatedSpread
        | MatchError::PositionalAfterSpread
        | MatchError::SpreadOutsideVariadic
        | MatchError::KeywordsBesideForward) => {
            RuntimeError::TypeError(spread.into_type_error(function).to_string())
        }
    }
}
