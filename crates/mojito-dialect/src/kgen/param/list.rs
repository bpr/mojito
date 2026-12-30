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
    ParamIndexRefAttr, ParamListAttr, ParamListConcatAttr, ParamListGetAttr, ParamListSizeAttr,
    ParamListTabulateAttr,
};
use super::domain::{
    IntDomain, LiteralKind, holds_value, int_domain, is_function, is_list_of, is_simd_length,
    is_trait, is_type, is_type_list, literal_slot, named_type, spelled,
};
use super::error::ParamError;
use super::operator::{closed_value, get, node};
use super::param_op::ParamOp;
use super::scalar::integer_value;
use super::struct_value::{apply, field, int_of_index, struct_value};
use super::type_value::{as_type, resolve, type_expr, type_shape};
use super::value::{PayloadValue, constant, constant_of};
use super::{ParamKey, PayloadField, PayloadNode, order, spelled_param};
use crate::kgen::parameter_evaluation_context::Evaluation;
use crate::kgen::parameter_evaluator::{ParameterEvaluator, raised};
use crate::kgen::types::{ParamListType, PointerType, TypeType};
use crate::kgen::utils::is_parametric;
use crate::library_names::MLIR_VALUE_FIELD;
use crate::mojito::{IndexType, MetaListType, MetaTupleType};
use crate::named_types;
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
        if let Some(values) = constants(ctx, &values) {
            return constant_of(ctx, PayloadValue::Tuple(values));
        }
        Ok(Self::open(ctx, values, element))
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
            constant_of(ctx, PayloadValue::Int(count))
        };
        if let Some(elements) = list.value(ctx).and_then(PayloadValue::iteration_elements) {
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
        let constant = list.value(ctx);
        if let Some(types) = constant.and_then(held_types) {
            let kind = declared.unwrap_or_else(|| TypeType::get(ctx).into());
            return select(ctx, &types, index, kind);
        }
        let position = known(ctx, index);
        let outside = |position: &IntLiteral, count: &dyn std::fmt::Display| {
            ParamError::Arithmetic(format!(
                "parameter list index {position} is out of range for {count} element(s)"
            ))
        };
        if let Some(values) = constant.and_then(PayloadValue::iteration_elements)
            && let Some(position) = &position
        {
            let value = *at(&values, position).ok_or_else(|| outside(position, &values.len()))?;
            let value = constant_of(ctx, value.clone())?;
            // A list of functions holds their symbols, each a value of the
            // list's function type.
            return Ok(match own.filter(|own| is_function(ctx, *own)) {
                Some(function) => value.retyped(ctx, function),
                None => value,
            });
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
            if let (Some(position), Some(count)) = (&position, known(ctx, tabulation.count))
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
                let length = known(ctx, ParamListSizeAttr::get(ctx, *part)?)
                    .and_then(|length| length.to_i64());
                let (Some(position), Some(length)) = (offset, length) else {
                    break;
                };
                if position < length {
                    let index = constant_of(ctx, PayloadValue::Int(position))?;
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
        let param_list = list;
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
        let constants = elements(ctx, list, context)?.and_then(|elements| {
            elements
                .iter()
                .map(|element| element.value(ctx).cloned())
                .collect::<Option<Vec<_>>>()
        });
        constants.map_or(Ok(list), |values| {
            constant_of(ctx, PayloadValue::Tuple(values))
        })
    }
}

impl ParamListConcatAttr {
    /// The elements of `lists` in order.
    ///
    /// Nested concatenations flatten, empty constants drop, and adjacent
    /// constants merge, so one list or none is that list or the empty constant.
    pub fn get(ctx: &Context, lists: &[ParamKey]) -> Result<ParamKey, ParamError> {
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
                    let merged = previous.iter().chain(values).cloned().collect();
                    flat.pop();
                    constant_of(ctx, PayloadValue::Tuple(merged))?
                } else {
                    list
                };
                flat.push(joined);
                continue;
            }
            if !isa::<ParamListType>(ctx, list.ty(ctx)) {
                return Err(ParamError::TypeMismatch {
                    operation: "parameter list concatenation".to_string(),
                    expected: "a parameter list".to_string(),
                    found: spelled(ctx, list.ty(ctx)),
                });
            }
            flat.push(list);
        }
        if flat.len() < 2 {
            return flat
                .pop()
                .map_or_else(|| constant_of(ctx, PayloadValue::Tuple(Vec::new())), Ok);
        }
        let element = flat
            .iter()
            .map(|list| list.ty(ctx))
            .find_map(|ty| match dyn_cast::<ParamListType>(ctx, ty) {
                Some(list) => Some(list.0),
                None => dyn_cast::<MetaTupleType>(ctx, ty)?.0.first().copied(),
            })
            .unwrap_or_else(|| TypeType::get(ctx).into());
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

/// `#pop.variadic_to_array` of `list` at the element type `element` names:
/// the closed `!pop.array` once both are closed, and otherwise the node, a
/// `!pop.array` as long as the list.
pub fn variadic_to_array(
    ctx: &Context,
    element: ParamKey,
    list: ParamKey,
) -> Result<ParamKey, ParamError> {
    let op = ParamOp::VariadicToArray;
    let ty = named_type(ctx, op, element)?;
    if element.value(ctx).is_some()
        && let Some(value) = list.value(ctx)
        && let Some(elements) = value.iteration_elements()
    {
        let elements = elements.into_iter().cloned().collect();
        let element = ty;
        return constant_of(ctx, PayloadValue::PopArray { element, elements });
    }
    let size = get(
        ctx,
        ParamOp::CastToBuiltin,
        &[ParamListSizeAttr::get(ctx, list)?],
    )?;
    let array = ArrayType::get(ctx, array_size(ctx, size)?, ty).into();
    Ok(node(ctx, array, op, vec![element, list]))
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
    let Some(position) = known(ctx, index) else {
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
/// An open list of plain types at a list of a trait's types is typed by that
/// trait, as upstream types an attribute by the slot it binds. Any other list
/// is itself.
pub fn list_at(ctx: &Context, list: ParamKey, declared: TypeHandle) -> ParamKey {
    let element = |ty| dyn_cast::<ParamListType>(ctx, ty).map(|list| list.0);
    let plain = element(list.ty(ctx)).is_some_and(|element| isa::<TypeType>(ctx, element));
    let Some(kind) =
        element(declared).filter(|kind| plain && is_trait(ctx, *kind) && list.value(ctx).is_none())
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
    let minus_one = constant_of(ctx, PayloadValue::Int(-1))?;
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
    if let Some(values) = list.value(ctx).and_then(PayloadValue::iteration_elements) {
        return values
            .into_iter()
            .map(|value| constant_of(ctx, value.clone()))
            .collect::<Result<_, _>>()
            .map(Some);
    }
    if let Some(open) = list.dyn_cast::<ParamListAttr>(ctx) {
        return Ok(Some(open.values.clone()));
    }
    if let Some(held) = list.dyn_cast::<ParamListTabulateAttr>(ctx) {
        let Some(count) = known(ctx, held.count) else {
            return Ok(None);
        };
        let count = count.to_i64().filter(|count| *count >= 0).ok_or_else(|| {
            ParamError::Arithmetic(format!("parameter list length {count} is negative"))
        })?;
        return (0..count)
            .map(|index| {
                let index = constant_of(ctx, PayloadValue::Int(index))?;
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
    if let Some(value) = list.value(ctx) {
        return held_types(value);
    }
    if !is_type_list(ctx, list.ty(ctx)) {
        return None;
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
    if let Some(value) = list.value(ctx) {
        return held_types(value);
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
/// `kind`: the constant once each is closed, whose elements are of
/// `!kgen.type`.
pub fn type_list_at(ctx: &Context, elements: &[TypeHandle], kind: TypeHandle) -> ParamKey {
    if !elements.iter().any(|ty| is_parametric(ctx, *ty)) {
        let plain = TypeType::get(ctx).into();
        let ty = MetaTupleType::get(ctx, vec![plain; elements.len()]).into();
        let types = elements.iter().copied().map(PayloadValue::Type).collect();
        return constant(ctx, ty, PayloadValue::Tuple(types));
    }
    let shapes = (elements.iter())
        .map(|ty| type_shape(ctx, *ty, kind))
        .collect();
    ParamListAttr::open(ctx, shapes, kind)
}

/// The parameter list of a value pack's `elements`: the constant when each is
/// one, [`type_list`]'s list when each is a type, and otherwise the list of
/// their one type.
///
/// # Errors
///
/// Elements that differ in type, one of which is no constant.
pub fn value_list(ctx: &Context, elements: Vec<ParamKey>) -> Result<ParamKey, ParamError> {
    if let Some(values) = constants(ctx, &elements) {
        return constant_of(ctx, PayloadValue::Tuple(values));
    }
    let types: Vec<TypeHandle> = elements.iter().map(|key| key.ty(ctx)).collect();
    if types.iter().all(|ty| is_type(ctx, *ty)) {
        let denoted: Vec<_> = elements.iter().map(|key| resolve(ctx, *key)).collect();
        return Ok(type_list(ctx, &denoted));
    }
    if let Some(element) = one_type(ctx, &types) {
        return Ok(ParamListAttr::open(ctx, elements, element));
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
    let Some(PayloadNode::Op { op, operands }) = list.node(ctx) else {
        return None;
    };
    let [_, operand] = operands.as_slice() else {
        return None;
    };
    let ty = operand.ty(ctx);
    (op.0 == ParamOp::Rebind
        && is_type_list(ctx, list.ty(ctx))
        && (is_type_list(ctx, ty) || is_list_of(ctx, ty, list.ty(ctx))))
    .then_some(*operand)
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
        value: get(ctx, ParamOp::CastToBuiltin, &[lanes])?,
    };
    Ok(struct_value(ctx, &[field], spelling))
}

/// The size slot of a `!pop.array` holding the `index` `size`: a count once
/// it is closed.
pub fn array_size(ctx: &Context, size: ParamKey) -> Result<ArraySizeSlot, ParamError> {
    let known =
        closed_value(ctx, size).and_then(|closed| closed.value(ctx).and_then(integer_value));
    match known.and_then(|known| known.to_i64()) {
        Some(known) => u64::try_from(known)
            .map(ArraySizeSlot::Known)
            .map_err(|_| ParamError::NotConstant(format!("a negative array size {known}"))),
        None => Ok(ArraySizeSlot::Expr(size)),
    }
}

/// The integer the constant `key` is.
fn known(ctx: &Context, key: ParamKey) -> Option<IntLiteral> {
    key.value(ctx).and_then(integer_value)
}

/// The values `keys` are, when each is a constant.
fn constants(ctx: &Context, keys: &[ParamKey]) -> Option<Vec<PayloadValue>> {
    keys.iter().map(|key| key.value(ctx).cloned()).collect()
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
pub(crate) fn held_types(value: &PayloadValue) -> Option<Vec<TypeHandle>> {
    let PayloadValue::Tuple(values) = value else {
        return None;
    };
    values
        .iter()
        .map(|value| match value {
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

/// The type of the elements of a list of the type `ty`, when they have one.
/// Literals of one family that differ in value have its default type, as
/// upstream's `coerceTypesToEachOther` merges them.
fn element_type(ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
    if let Some(list) = dyn_cast::<ParamListType>(ctx, ty) {
        return Some(list.0);
    }
    let members = match dyn_cast::<MetaTupleType>(ctx, ty) {
        Some(members) => members.0.clone(),
        None => dyn_cast::<MetaListType>(ctx, ty)?.0.clone(),
    };
    let family = |ty: TypeHandle| match literal_slot(ctx, ty)?.0 {
        LiteralKind::Int => Some(named_types::int(ctx)),
        LiteralKind::Float => Some(named_types::float64(ctx)),
        LiteralKind::String => None,
    };
    let first = *members.first()?;
    if !holds_value(ctx, first) {
        return None;
    }
    one_type(ctx, &members).or_else(|| {
        let merged = family(first)?;
        members
            .iter()
            .all(|member| family(*member) == Some(merged))
            .then_some(merged)
    })
}

/// The lists `list` concatenates, when it is a concatenation of known lists.
fn concatenated(ctx: &Context, list: ParamKey) -> Option<&[ParamKey]> {
    list.dyn_cast::<ParamListConcatAttr>(ctx)?.lists(ctx)
}
