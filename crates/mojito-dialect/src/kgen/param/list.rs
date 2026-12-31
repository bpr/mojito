//! The canonicalizing constructors of a parameter list and of what reads one.
//!
//! Each class of a list expression has its folding `get` here, as upstream's
//! `ParamListAttr`, `ParamListSizeAttr`, `ParamListGetAttr`,
//! `ParamListTabulateAttr`, and `ParamListConcatAttr` have theirs in
//! `KGENAttrs.cpp`. The other functions build a list of types or of values,
//! read its elements, or derive one list from another, and the array of a list
//! is upstream's `VariadicToArrayAttr::get`.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_common::literal::IntLiteral;

use super::attrs::{
    CastToBuiltinAttr, ParamIndexRefAttr, ParamListAttr, ParamListConcatAttr, ParamListGetAttr,
    ParamListSizeAttr, ParamListTabulateAttr,
};
use super::domain::{
    IntDomain, int_domain, is_function, is_simd_length, is_trait, is_type, is_type_list,
    is_unresolved_struct, spelled,
};
use super::error::ParamError;
use super::operator::{closed_value, get};
use super::param_op::ParamOp;
use super::struct_value::{apply, field, int_of_index, struct_value};
use super::type_value::{as_type, resolve, type_expr, type_shape};
use super::value::{
    PayloadValue, constant, constant_of, is_symbolic, nested_type, spelled_constant,
};
use super::{ParamKey, order, spelled_param};
use crate::kgen::parameter_evaluation_context::Evaluation;
use crate::kgen::parameter_evaluator::{ParameterEvaluator, raised};
use crate::kgen::types::{ParamListType, PointerType, TypeType};
use crate::kgen::utils::is_parametric;
use crate::library_names::MLIR_VALUE_FIELD;
use crate::lit::attrs::PayloadField;
use crate::mojito::IndexType;
use crate::named_types;
use crate::pop::attrs::VariadicToArrayAttr;
use crate::pop::types::{ArraySizeSlot, ArrayType};
use crate::types::{PayloadAddressSpace, dyn_cast, isa};

impl ParamListAttr {
    /// The list of `values`, each of the type `element`: the constant list
    /// once every value is constant.
    ///
    /// # Errors
    ///
    /// A constant no type describes.
    pub fn get(
        ctx: &Context,
        values: Vec<ParamKey>,
        element: TypeHandle,
    ) -> Result<ParamKey, ParamError> {
        if !values.iter().all(|value| value.is_constant(ctx)) {
            return Ok(Self::open(ctx, values, element));
        }
        let list = Self::constant(ctx, &values, element);
        if is_symbolic(ctx, list, false) {
            return Err(ParamError::NotConstant(spelled_constant(ctx, list)));
        }
        Ok(list)
    }

    /// The constant list of the constants `values`, each of the type `element`,
    /// one that names a parameter among them.
    pub fn constant(ctx: &Context, values: &[ParamKey], element: TypeHandle) -> ParamKey {
        let values = values
            .iter()
            .map(|value| element_at(ctx, *value, element))
            .collect();
        let ty = ParamListType::get(ctx, element).into();
        constant(ctx, ty, PayloadValue::Tuple(values))
    }

    /// The constant list of the types `types`, closed or not, each a value of
    /// the type `kind`.
    pub fn of_types(ctx: &Context, types: &[TypeHandle], kind: TypeHandle) -> ParamKey {
        let types: Vec<_> = types.iter().map(|ty| nested_type(ctx, *ty)).collect();
        Self::constant(ctx, &types, kind)
    }

    /// The list of `values`, of which one at least is no constant.
    fn open(ctx: &Context, values: Vec<ParamKey>, element: TypeHandle) -> ParamKey {
        let ty = ParamListType::get(ctx, element).into();
        ParamKey::new(ctx, Self { values, ty })
    }
}

impl ParamListSizeAttr {
    /// The length of the parameter list `list`, an `Int`.
    ///
    /// It is a constant or an open list's count, a tabulation's count, or the
    /// sum of a concatenation's, and the class for any other list.
    ///
    /// # Errors
    ///
    /// An operand that is no list, or a constant list too long to count.
    pub fn get(ctx: &Context, list: ParamKey) -> Result<ParamKey, ParamError> {
        let count = |count: usize| {
            let count = i64::try_from(count).map_err(|_| {
                ParamError::Arithmetic("parameter list is too long to count".to_string())
            })?;
            Ok(ParamKey::int(ctx, count))
        };
        if let Some(elements) = held_elements(ctx, list) {
            return count(elements.len());
        }
        if let Some(open) = list.dyn_cast::<ParamListAttr>(ctx) {
            return count(open.values.len());
        }
        if let Some(tabulation) = list.dyn_cast::<ParamListTabulateAttr>(ctx) {
            return Ok(tabulation.count);
        }
        if let Some(rebound) = rebound_list(ctx, list) {
            return Self::get(ctx, rebound);
        }
        if let Some(lists) = concatenated(ctx, list) {
            let lengths = lists
                .iter()
                .map(|list| Self::get(ctx, *list))
                .collect::<Result<Vec<_>, _>>()?;
            return self::get(ctx, ParamOp::Add, &lengths);
        }
        if isa::<ParamListType>(ctx, list.ty(ctx)) {
            return Ok(ParamKey::new(ctx, Self { param_list: list }));
        }
        Err(ParamError::TypeMismatch {
            operation: "parameter list length".to_string(),
            expected: "a parameter list".to_string(),
            found: spelled(ctx, list.ty(ctx)),
        })
    }
}

impl ParamListGetAttr {
    /// The element at `index` of the parameter list `list`, `declared` being the
    /// element type the read names, if any.
    ///
    /// A list of types gives a type of the list's trait, or else of the declared
    /// one. A constant index gives the element of a list whose elements are
    /// known, and any index the element a tabulation builds there. A
    /// `SIMDLength` index is read as its lane count.
    pub fn get(
        ctx: &Context,
        list: ParamKey,
        index: ParamKey,
        declared: Option<TypeHandle>,
        context: Evaluation<'_>,
    ) -> Result<ParamKey, ParamError> {
        if is_simd_length(ctx, index.ty(ctx)) {
            return Self::get(ctx, list, lane_count(ctx, index)?, declared, context);
        }
        let own = dyn_cast::<ParamListType>(ctx, list.ty(ctx)).map(|list| list.0);
        let declared = own.filter(|own| is_trait(ctx, *own)).or(declared);
        if let Some(types) = held_types(ctx, list) {
            let kind = declared.unwrap_or_else(|| TypeType::get(ctx).into());
            return select(ctx, &types, index, kind);
        }
        let position = index.as_integer(ctx);
        let outside = |position: &IntLiteral, count: &dyn std::fmt::Display| {
            ParamError::Arithmetic(format!(
                "parameter list index {position} is out of range for {count} element(s)"
            ))
        };
        if let Some(values) = held_elements(ctx, list)
            && let Some(position) = &position
        {
            let value = *at(&values, position).ok_or_else(|| outside(position, &values.len()))?;
            return Ok(value);
        }
        if let Some(rebound) = rebound_list(ctx, list) {
            return Self::get(ctx, rebound, index, declared, context);
        }
        if let Some(open) = list.dyn_cast::<ParamListAttr>(ctx) {
            if let Some(position) = &position {
                return at(&open.values, position)
                    .map(|element| typed_element(ctx, *element, declared))
                    .ok_or_else(|| outside(position, &open.values.len()));
            }
            if is_index(ctx, index)
                && let Some(types) = listed(ctx, list)
                && let Some(own) = own
            {
                let kind = declared.filter(|kind| is_type(ctx, *kind)).unwrap_or(own);
                return Ok(open_select(ctx, &types, index, kind));
            }
        }
        if let Some(tabulation) = list.dyn_cast::<ParamListTabulateAttr>(ctx) {
            if let (Some(position), Some(count)) = (&position, tabulation.count.as_integer(ctx))
                && (position.is_negative() || *position >= count)
            {
                return Err(outside(position, &count));
            }
            let element = tabulated(ctx, tabulation.element, index, context)?;
            return Ok(typed_element(ctx, element, declared));
        }
        // A constant index is an element of the list it falls in, while every
        // list before it has a known length.
        if let Some(lists) = concatenated(ctx, list) {
            let mut offset = position.as_ref().and_then(IntLiteral::to_i64);
            for part in lists {
                let length = ParamListSizeAttr::get(ctx, *part)?
                    .as_integer(ctx)
                    .and_then(|length| length.to_i64());
                let (Some(position), Some(length)) = (offset, length) else {
                    break;
                };
                if position < length {
                    let index = ParamKey::int(ctx, position);
                    return Self::get(ctx, *part, index, declared, context);
                }
                offset = Some(position - length);
            }
        }
        let mismatch = |expected: &str, found| ParamError::TypeMismatch {
            operation: "parameter list element".to_string(),
            expected: expected.to_string(),
            found: spelled(ctx, found),
        };
        let element = element_type(ctx, list.ty(ctx))
            .ok_or_else(|| mismatch("a parameter list", list.ty(ctx)))?;
        if !is_index(ctx, index) {
            return Err(mismatch("an Int parameter list index", index.ty(ctx)));
        }
        if let Some(position) = position.filter(IntLiteral::is_negative) {
            return Err(ParamError::Arithmetic(format!(
                "parameter list index {position} is negative"
            )));
        }
        let ty = declared
            .filter(|declared| is_type(ctx, *declared) && is_type(ctx, element))
            .unwrap_or(element);
        let param_list = if list.is_constant(ctx) {
            list.retyped(ctx, ParamListType::get(ctx, ty).into())
        } else {
            list
        };
        Ok(ParamKey::new(
            ctx,
            Self {
                param_list,
                index,
                ty,
            },
        ))
    }
}

impl ParamListTabulateAttr {
    /// The list of `count` elements, upstream's `ParamListTabulateAttr::get`: each
    /// is `element` with its scope's index bound to the position.
    ///
    /// `tabulate(length(L), L[i])` is `L`, and a constant count of constants the
    /// constant list.
    pub fn get(
        ctx: &Context,
        count: ParamKey,
        element: ParamKey,
        context: Evaluation<'_>,
    ) -> Result<ParamKey, ParamError> {
        if !is_index(ctx, count) {
            return Err(ParamError::TypeMismatch {
                operation: "parameter list tabulation".to_string(),
                expected: "an Int element count".to_string(),
                found: spelled(ctx, count.ty(ctx)),
            });
        }
        if let Some(read) = element.dyn_cast::<ParamListGetAttr>(ctx)
            && let list = read.param_list
            && order::same(ctx, read.index, tabulate_index(ctx))
            && raised(ctx, list, 1).is_ok_and(|raised| raised == list)
            && ParamListSizeAttr::get(ctx, list).is_ok_and(|size| order::same(ctx, size, count))
        {
            return Ok(list);
        }
        let list = tabulation(ctx, count, element);
        match elements(ctx, list, context)? {
            Some(values) if values.iter().all(|value| value.is_constant(ctx)) => {
                ParamListAttr::get(ctx, values, element.ty(ctx))
            }
            _ => Ok(list),
        }
    }
}

impl ParamListConcatAttr {
    /// The elements of `lists` in order.
    ///
    /// Nested concatenations flatten, empty constants drop, and adjacent
    /// constants merge, so one list or none is that list or the empty constant.
    ///
    /// # Errors
    ///
    /// An operand that is no list, and lists of two types.
    pub fn get(ctx: &Context, lists: &[ParamKey]) -> Result<ParamKey, ParamError> {
        let ty = joined_type(ctx, lists)?;
        let element = ty.0;
        let mut flat: Vec<ParamKey> = Vec::new();
        let mut pending: Vec<ParamKey> = lists.iter().rev().copied().collect();
        while let Some(list) = pending.pop() {
            if let Some(lists) = concatenated(ctx, list) {
                pending.extend(lists.iter().rev());
                continue;
            }
            if let Some(PayloadValue::Tuple(values)) = list.value(ctx) {
                if values.is_empty() {
                    continue;
                }
                let previous = flat.last().and_then(|list| list.value(ctx));
                let joined = if let Some(PayloadValue::Tuple(previous)) = previous {
                    let merged: Vec<_> = previous.iter().chain(values).copied().collect();
                    flat.pop();
                    ParamListAttr::constant(ctx, &merged, element)
                } else {
                    list
                };
                flat.push(joined);
                continue;
            }
            flat.push(list);
        }
        if flat.len() < 2 {
            let none = || ParamListAttr::constant(ctx, &[], element);
            return Ok(flat.pop().unwrap_or_else(none));
        }
        let ty = ParamListType::get(ctx, element).into();
        let param_lists = ParamListAttr::open(ctx, flat, ty);
        Ok(ParamKey::new(ctx, Self { param_lists, ty }))
    }

    /// The lists it joins, when each is known.
    pub fn lists<'c>(&self, ctx: &'c Context) -> Option<&'c [ParamKey]> {
        let lists = self.param_lists.dyn_cast::<ParamListAttr>(ctx)?;
        Some(&lists.values)
    }
}

impl VariadicToArrayAttr {
    /// The array of the values of the list `variadic`, each of the type
    /// `element`: the closed `!pop.array` once both are closed, and otherwise
    /// the node, a `!pop.array` as long as the list.
    ///
    /// # Errors
    ///
    /// A `variadic` that is no list.
    pub fn get(
        ctx: &Context,
        variadic: ParamKey,
        element: TypeHandle,
    ) -> Result<ParamKey, ParamError> {
        if !is_parametric(ctx, element)
            && let Some(elements) = held_elements(ctx, variadic)
        {
            return constant_of(ctx, PayloadValue::PopArray { element, elements });
        }
        let size = CastToBuiltinAttr::get(ctx, ParamListSizeAttr::get(ctx, variadic)?)?;
        let ty = ArrayType::get(ctx, array_size(ctx, size)?, element).into();
        Ok(ParamKey::new(ctx, Self { variadic, ty }))
    }
}

/// The type at `index` of a finite sequence of types, a parameter of the
/// type `kind`, `!kgen.type` or the trait of the sequence's list.
///
/// A constant index selects its type, and any index into a sequence of one
/// repeated type that type. A constant index outside the sequence is an
/// error.
pub fn select(
    ctx: &Context,
    elements: &[TypeHandle],
    index: ParamKey,
    kind: TypeHandle,
) -> Result<ParamKey, ParamError> {
    if !is_index(ctx, index) {
        return Err(ParamError::TypeMismatch {
            operation: "type selection".to_string(),
            expected: "an Int dependent type index".to_string(),
            found: spelled(ctx, index.ty(ctx)),
        });
    }
    let Some(position) = index.as_integer(ctx) else {
        return Ok(open_select(ctx, elements, index, kind));
    };
    if position.is_negative() {
        return Err(ParamError::Arithmetic(format!(
            "dependent type index {position} is negative"
        )));
    }
    at(elements, &position)
        .map(|ty| type_shape(ctx, *ty, kind))
        .ok_or_else(|| {
            ParamError::Arithmetic(format!(
                "dependent type index {position} is out of range for {} element(s)",
                elements.len()
            ))
        })
}

/// `list` bound where a list of the type `declared` is expected.
///
/// A list of plain types at a list of a trait's types is typed by that trait,
/// as upstream types an attribute by the slot it binds. Any other list is
/// itself.
pub fn list_at(ctx: &Context, list: ParamKey, declared: TypeHandle) -> ParamKey {
    let plain =
        element_type(ctx, list.ty(ctx)).is_some_and(|element| isa::<TypeType>(ctx, element));
    let Some(kind) = element_type(ctx, declared).filter(|kind| plain && is_trait(ctx, *kind))
    else {
        return list;
    };
    if let Some(types) = listed(ctx, list) {
        return type_list_at(ctx, &types, kind);
    }
    match list.dyn_cast::<ParamListTabulateAttr>(ctx) {
        Some(held) if is_type(ctx, held.element.ty(ctx)) => {
            tabulation(ctx, held.count, held.element.retyped(ctx, kind))
        }
        _ => list.retyped(ctx, declared),
    }
}

/// The list `list` reversed, upstream's `TypeList.reverse`: a tabulation
/// whose element `i` is `list[length - 1 - i]`.
pub fn reverse(ctx: &Context, list: ParamKey) -> Result<ParamKey, ParamError> {
    let length = ParamListSizeAttr::get(ctx, list)?;
    let minus_one = ParamKey::int(ctx, -1);
    let backward = get(ctx, ParamOp::Mul, &[tabulate_index(ctx), minus_one])?;
    let last = raised(ctx, length, 1)?;
    let index = get(ctx, ParamOp::Add, &[last, minus_one, backward])?;
    let element = ParamListGetAttr::get(ctx, raised(ctx, list, 1)?, index, None, None)?;
    ParamListTabulateAttr::get(ctx, length, element, None)
}

/// KGEN's `variadic_ptr_map` at `address_space`: the list of `!kgen.pointer`s
/// to `list`'s types.
pub fn pointer_map(
    ctx: &Context,
    list: ParamKey,
    address_space: PayloadAddressSpace,
) -> Result<ParamKey, ParamError> {
    let length = ParamListSizeAttr::get(ctx, list)?;
    let element =
        ParamListGetAttr::get(ctx, raised(ctx, list, 1)?, tabulate_index(ctx), None, None)?;
    let pointer = PointerType::get(ctx, resolve(ctx, element), address_space).into();
    let pointer = type_shape(ctx, pointer, TypeType::get(ctx).into());
    ParamListTabulateAttr::get(ctx, length, pointer, None)
}

/// KGEN's `variadic_ptrremove_map`: the pointees of a list of
/// `!kgen.pointer` types, through the element of a tabulation of pointers, so
/// it undoes [`pointer_map`] while the list is still a parameter.
pub fn pointer_remove(ctx: &Context, list: ParamKey) -> Result<ParamKey, ParamError> {
    let not_pointers = || ParamError::TypeMismatch {
        operation: "variadic_ptrremove_map".to_string(),
        expected: "a list of `!kgen.pointer` types".to_string(),
        found: spelled_param(ctx, list),
    };
    if let Some(held) = list.dyn_cast::<ParamListTabulateAttr>(ctx) {
        let pointee = pointee(ctx, held.element).ok_or_else(not_pointers)?;
        return ParamListTabulateAttr::get(ctx, held.count, type_expr(ctx, pointee), None);
    }
    let pointees = elements(ctx, list, None)?
        .and_then(|elements| {
            elements
                .into_iter()
                .map(|element| pointee(ctx, element))
                .collect::<Option<Vec<_>>>()
        })
        .ok_or_else(not_pointers)?;
    Ok(type_list(ctx, &pointees))
}

/// The elements of `list` in order: those of a constant, of a list literal,
/// of a tabulation of a constant count, each evaluated in `context`, or of a
/// concatenation of such lists. `None` while a length is open.
pub fn elements(
    ctx: &Context,
    list: ParamKey,
    context: Evaluation<'_>,
) -> Result<Option<Vec<ParamKey>>, ParamError> {
    if let Some(values) = held_elements(ctx, list) {
        return Ok(Some(values));
    }
    if let Some(open) = list.dyn_cast::<ParamListAttr>(ctx) {
        return Ok(Some(open.values.clone()));
    }
    if let Some(held) = list.dyn_cast::<ParamListTabulateAttr>(ctx) {
        let Some(count) = held.count.as_integer(ctx) else {
            return Ok(None);
        };
        let count = count.to_i64().filter(|count| *count >= 0).ok_or_else(|| {
            ParamError::Arithmetic(format!("parameter list length {count} is negative"))
        })?;
        return (0..count)
            .map(|index| {
                let index = ParamKey::int(ctx, index);
                tabulated(ctx, held.element, index, context)
            })
            .collect::<Result<_, _>>()
            .map(Some);
    }
    if let Some(lists) = concatenated(ctx, list) {
        let mut joined = Vec::new();
        for list in lists {
            let Some(part) = elements(ctx, *list, context)? else {
                return Ok(None);
            };
            joined.extend(part);
        }
        return Ok(Some(joined));
    }
    rebound_list(ctx, list).map_or(Ok(None), |rebound| elements(ctx, rebound, context))
}

/// The types of the list `list`, when each is known.
pub fn known_types(
    ctx: &Context,
    list: ParamKey,
    context: Evaluation<'_>,
) -> Option<Vec<TypeHandle>> {
    if !is_type_list(ctx, list.ty(ctx)) {
        return None;
    }
    if list.is_constant(ctx) {
        return held_types(ctx, list);
    }
    elements(ctx, list, context)
        .ok()??
        .into_iter()
        .map(|element| is_type(ctx, element.ty(ctx)).then(|| resolve(ctx, element)))
        .collect()
}

/// The types `list` lists, one by one: those of a constant list, or of a
/// [`ParamListAttr`] of types. `None` for any other list.
pub fn listed(ctx: &Context, list: ParamKey) -> Option<Vec<TypeHandle>> {
    if list.is_constant(ctx) {
        return held_types(ctx, list);
    }
    let open = list.dyn_cast::<ParamListAttr>(ctx)?;
    is_type_list(ctx, open.ty).then(|| open.values.iter().map(|ty| resolve(ctx, *ty)).collect())
}

/// The list and the index `key` reads an element of, when the list lists its
/// types ([`listed`]): the selection of one of them ([`select`]).
pub fn selection(ctx: &Context, key: ParamKey) -> Option<(Vec<TypeHandle>, ParamKey)> {
    let read = key.dyn_cast::<ParamListGetAttr>(ctx)?;
    Some((listed(ctx, read.param_list)?, read.index))
}

/// The parameter list of the types `elements`, a list of `!kgen.type`.
pub fn type_list(ctx: &Context, elements: &[TypeHandle]) -> ParamKey {
    type_list_at(ctx, elements, TypeType::get(ctx).into())
}

/// The parameter list of the types `elements`, each a parameter of the type
/// `kind`: the constant once each is closed.
pub fn type_list_at(ctx: &Context, elements: &[TypeHandle], kind: TypeHandle) -> ParamKey {
    if !elements.iter().any(|ty| is_parametric(ctx, *ty)) {
        return ParamListAttr::of_types(ctx, elements, kind);
    }
    let shapes = (elements.iter())
        .map(|ty| type_shape(ctx, *ty, kind))
        .collect();
    ParamListAttr::open(ctx, shapes, kind)
}

/// The parameter list of the types `elements`, each a parameter of the type
/// the elements of the list of types `list` are.
pub fn type_list_like(ctx: &Context, elements: &[TypeHandle], list: ParamKey) -> ParamKey {
    let kind = element_type(ctx, list.ty(ctx)).unwrap_or_else(|| TypeType::get(ctx).into());
    type_list_at(ctx, elements, kind)
}

/// The parameter list of a pack's `elements`, whose declaration gives each the
/// type `declared`: [`type_list`]'s list when each is a type, and otherwise the
/// list of their one type.
///
/// # Errors
///
/// Elements that differ in type.
pub fn value_list(
    ctx: &Context,
    elements: Vec<ParamKey>,
    declared: TypeHandle,
) -> Result<ParamKey, ParamError> {
    let elements: Vec<_> = (elements.into_iter())
        .map(|element| element_at(ctx, element, declared))
        .collect();
    let types: Vec<TypeHandle> = elements.iter().map(|key| key.ty(ctx)).collect();
    if is_type(ctx, declared) && types.iter().all(|ty| is_type(ctx, *ty)) {
        let denoted: Vec<_> = elements.iter().map(|key| resolve(ctx, *key)).collect();
        return Ok(type_list(ctx, &denoted));
    }
    if types.is_empty() {
        return ParamListAttr::get(ctx, elements, declared);
    }
    if let Some(element) = one_type(ctx, &types) {
        return ParamListAttr::get(ctx, elements, element);
    }
    let types: Vec<_> = types.iter().map(|ty| spelled(ctx, *ty)).collect();
    Err(ParamError::Unsupported(format!(
        "a parameter list whose elements have the types {}",
        types.join(", ")
    )))
}

/// The list a `kgen.rebind` of one list of types to another retypes: the
/// same types, so its length is the operand's.
pub fn rebound_list(ctx: &Context, list: ParamKey) -> Option<ParamKey> {
    let Some((ParamOp::Rebind, [operand])) = list.operator(ctx) else {
        return None;
    };
    let ty = operand.ty(ctx);
    (is_type_list(ctx, list.ty(ctx)) && is_type_list(ctx, ty)).then_some(*operand)
}

/// The lane count a `SIMDLength` is, the `Int` of its one `index` field.
pub fn lane_count(ctx: &Context, length: ParamKey) -> Result<ParamKey, ParamError> {
    int_of_index(
        ctx,
        field(ctx, length, MLIR_VALUE_FIELD, IndexType::get(ctx).into())?,
    )
}

/// The `SIMDLength` upstream's implicit `SIMDLength.__init__(Int)`, the
/// overload `conversion`, converts the lane count `lanes` to: the struct
/// value of its one `index` field, spelled by that application.
pub fn length_of_lanes(
    ctx: &Context,
    conversion: &str,
    lanes: ParamKey,
) -> Result<ParamKey, ParamError> {
    let length = named_types::simd_length(ctx);
    let spelling = apply(ctx, conversion, vec![lanes], length);
    let field = PayloadField {
        name: MLIR_VALUE_FIELD.to_string(),
        value: CastToBuiltinAttr::get(ctx, lanes)?,
    };
    Ok(struct_value(ctx, &[field], spelling))
}

/// The size slot of a `!pop.array` holding the `index` `size`: a count once
/// it is closed.
pub fn array_size(ctx: &Context, size: ParamKey) -> Result<ArraySizeSlot, ParamError> {
    let known = closed_value(ctx, size).and_then(|closed| closed.as_integer(ctx));
    match known.and_then(|known| known.to_i64()) {
        Some(known) => u64::try_from(known)
            .map(ArraySizeSlot::Known)
            .map_err(|_| ParamError::NotConstant(format!("a negative array size {known}"))),
        None => Ok(ArraySizeSlot::Expr(size)),
    }
}

/// The constant `value` as an element of a list of the type `element`: a type
/// is one of the list's trait, a function's symbol a value of its function type,
/// and a struct named by its template alone the list's instance of it. Any other
/// value is itself.
fn element_at(ctx: &Context, value: ParamKey, element: TypeHandle) -> ParamKey {
    let retypes = match value.value(ctx) {
        Some(PayloadValue::Type(_)) => is_type(ctx, element),
        Some(PayloadValue::FuncSymbol { .. }) => is_function(ctx, element),
        Some(PayloadValue::Struct { .. }) => {
            value.as_literal(ctx).is_none() && is_unresolved_struct(ctx, value.ty(ctx), element)
        }
        _ => false,
    };
    if retypes {
        value.retyped(ctx, element)
    } else {
        value
    }
}

/// The one type `lists` have.
fn joined_type(ctx: &Context, lists: &[ParamKey]) -> Result<ParamListType, ParamError> {
    let Some(first) = lists.first().map(|list| list.ty(ctx)) else {
        return Ok(ParamListType(TypeType::get(ctx).into()));
    };
    let mismatch = |expected, found| ParamError::TypeMismatch {
        operation: "parameter list concatenation".to_string(),
        expected,
        found: spelled(ctx, found),
    };
    let ty = dyn_cast::<ParamListType>(ctx, first)
        .ok_or_else(|| mismatch("a parameter list".to_string(), first))?;
    (lists.iter().map(|list| list.ty(ctx)))
        .find(|found| !order::same_type(ctx, first, *found))
        .map_or_else(
            || Ok(ty.clone()),
            |found| Err(mismatch(spelled(ctx, first), found)),
        )
}

/// The elements of a constant `list`, as it holds them.
fn held_elements(ctx: &Context, list: ParamKey) -> Option<Vec<ParamKey>> {
    list.value(ctx)?.iteration_elements(ctx)
}

/// The item at `position`, `None` outside `items`.
fn at<'i, T>(items: &'i [T], position: &IntLiteral) -> Option<&'i T> {
    items.get(usize::try_from(position.to_i64()?).ok()?)
}

/// Whether `index` has a type a list is indexed by: an `Int`, a `UInt`, or an
/// integer literal, and no MLIR `index` or storage.
pub(crate) fn is_index(ctx: &Context, index: ParamKey) -> bool {
    matches!(
        int_domain(ctx, index.ty(ctx)),
        Some(IntDomain::Int | IntDomain::UInt | IntDomain::Literal)
    )
}

/// The one type every one of `types` is.
fn one_type(ctx: &Context, types: &[TypeHandle]) -> Option<TypeHandle> {
    let (first, rest) = types.split_first()?;
    rest.iter()
        .all(|ty| order::same_type(ctx, *ty, *first))
        .then_some(*first)
}

/// The types a constant list holds, when it holds nothing else.
pub(crate) fn held_types(ctx: &Context, list: ParamKey) -> Option<Vec<TypeHandle>> {
    let PayloadValue::Tuple(values) = list.value(ctx)? else {
        return None;
    };
    values
        .iter()
        .map(|value| match value.value(ctx)? {
            PayloadValue::Type(ty) => Some(*ty),
            _ => None,
        })
        .collect()
}

/// The element `element` of a tabulation at `index`, evaluated in `context`.
fn tabulated(
    ctx: &Context,
    element: ParamKey,
    index: ParamKey,
    context: Evaluation<'_>,
) -> Result<ParamKey, ParamError> {
    let mut bindings = ParameterEvaluator::new();
    bindings.set_evaluation_context(context);
    bindings.append_index_binding(vec![Some(index)]);
    bindings.rebound_param(ctx, element)
}

/// The type the element `element` of a list of `!kgen.pointer`s points to.
fn pointee(ctx: &Context, element: ParamKey) -> Option<TypeHandle> {
    dyn_cast::<PointerType>(ctx, resolve(ctx, element)).map(|pointer| pointer.element)
}

/// The index of a tabulation's own scope, which its element is a function of.
fn tabulate_index(ctx: &Context) -> ParamKey {
    ParamIndexRefAttr::get(ctx, 0, 0, named_types::int(ctx))
}

/// The list of `count` elements, each `element` at its index, typed by the
/// element.
fn tabulation(ctx: &Context, count: ParamKey, element: ParamKey) -> ParamKey {
    let ty = ParamListType::get(ctx, element.ty(ctx)).into();
    ParamKey::new(ctx, ParamListTabulateAttr { count, element, ty })
}

/// The selection by an index that is no constant: the one type every element
/// is, and otherwise the node.
fn open_select(
    ctx: &Context,
    elements: &[TypeHandle],
    index: ParamKey,
    kind: TypeHandle,
) -> ParamKey {
    if let Some(element) = one_type(ctx, elements) {
        return type_shape(ctx, element, kind);
    }
    ParamKey::new(
        ctx,
        ParamListGetAttr {
            param_list: type_list_at(ctx, elements, kind),
            index,
            ty: kind,
        },
    )
}

/// `selected`, a list's element, typed by the trait the read declares when it
/// is a type, a shape, or a selection. Any other element keeps its own type.
fn typed_element(ctx: &Context, selected: ParamKey, declared: Option<TypeHandle>) -> ParamKey {
    let Some(kind) =
        declared.filter(|declared| is_trait(ctx, *declared) && is_type(ctx, selected.ty(ctx)))
    else {
        return selected;
    };
    if let Some((types, index)) = selection(ctx, selected) {
        return open_select(ctx, &types, index, kind);
    }
    if as_type(ctx, selected).is_some() {
        return selected.retyped(ctx, kind);
    }
    selected
}

/// The type of the elements of a list of the type `ty`.
fn element_type(ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
    dyn_cast::<ParamListType>(ctx, ty).map(|list| list.0)
}

/// The lists `list` concatenates, when it is a concatenation of known lists.
fn concatenated(ctx: &Context, list: ParamKey) -> Option<&[ParamKey]> {
    list.dyn_cast::<ParamListConcatAttr>(ctx)?.lists(ctx)
}
