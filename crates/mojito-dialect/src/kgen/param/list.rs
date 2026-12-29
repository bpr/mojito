//! The canonicalizing constructors of a parameter list and of what reads one.
//!
//! A length is upstream's `ParamListSizeAttr::get`, an element its
//! `ParamListGetAttr::get`, a tabulation its `ParamListTabulateAttr::get`, a
//! concatenation its `ParamListConcatAttr::get`, and the array of a list its `VariadicToArrayAttr::get`.
//!
//! `mojito_types::param_expr::ParamContext` holds the check's copies, and a
//! change to one goes in both.

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use mojito_common::literal::IntLiteral;
use mojito_types::ct::MLIR_VALUE_FIELD;
use mojito_types::param_expr::domain::{BoolDomain, IntDomain};
use mojito_types::param_expr::{LIST_LENGTH_FUNCTION, ParamError, ParamOp};
use mojito_types::types::{Ty, simd_length_ty};

use super::boolean::bool_constant;
use super::domain::{
    LiteralKind, closed_type, holds_value, int_domain, is_function, is_list_of, is_simd_length,
    is_trait, is_type, is_type_list, literal_slot, named_type, spelled,
};
use super::operator::{closed_value, get, node};
use super::proposition::conforms;
use super::scalar::integer_value;
use super::struct_value::{apply, field, int_of_index, struct_value};
use super::type_value::{resolve, type_expr, type_shape};
use super::value::{PayloadValue, constant, constant_of, type_of};
use super::{
    ParamAttr, ParamKey, ParamPayload, PayloadField, PayloadNode, PayloadPackQuery, order,
    spelled_param,
};
use crate::kgen::parameter_evaluation_context::Evaluation;
use crate::kgen::parameter_evaluator::{ParameterEvaluator, raised};
use crate::kgen::types::{ParamListType, PointerType, TypeType};
use crate::kgen::utils::is_parametric;
use crate::mojito::{IndexType, MetaListType, MetaTupleType};
use crate::pop::types::{ArraySizeSlot, ArrayType};
use crate::types::{PayloadAddressSpace, dyn_cast, isa};

/// The length of the parameter list `list`, an `Int`.
///
/// It is a constant list's count, a pack's length query, a tabulation's count, the sum of a
/// concatenation's, or the builtin application [`LIST_LENGTH_FUNCTION`] to a
/// list the elaborator evaluates.
pub fn length(ctx: &Context, list: ParamKey) -> Result<ParamKey, ParamError> {
    let payload = list.get(ctx);
    let int = || closed_type(ctx, &Ty::int());
    let is_list = isa::<ParamListType>(ctx, payload.ty);
    let count = |count: usize| {
        let count = i64::try_from(count).map_err(|_| {
            ParamError::Arithmetic("parameter list is too long to count".to_string())
        })?;
        constant_of(ctx, PayloadValue::Int(count))
    };
    match &payload.node {
        PayloadNode::Constant(value) if let Some(elements) = value.iteration_elements() => {
            count(elements.len())
        }
        PayloadNode::DeclRef(_) if is_list => {
            let node = PayloadNode::PackQuery {
                pack: list,
                query: PayloadPackQuery::Length,
            };
            Ok(Uniqued::new(ctx, ParamPayload { ty: int(), node }))
        }
        PayloadNode::ListTabulate { count, .. } => Ok(*count),
        PayloadNode::ListLiteral { elements } => count(elements.len()),
        PayloadNode::Op { .. } if let Some(rebound) = rebound_list(ctx, list) => {
            length(ctx, rebound)
        }
        PayloadNode::ListConcat { lists } => {
            let lengths = lists
                .iter()
                .map(|list| length(ctx, *list))
                .collect::<Result<Vec<_>, _>>()?;
            get(ctx, ParamOp::Add, &lengths)
        }
        PayloadNode::Apply { .. } | PayloadNode::TypeMember { .. } if is_list => {
            Ok(apply(ctx, LIST_LENGTH_FUNCTION, vec![list], int()))
        }
        _ => Err(ParamError::TypeMismatch {
            operation: "parameter list length".to_string(),
            expected: "a parameter list".to_string(),
            found: spelled(ctx, payload.ty),
        }),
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
    if element.get(ctx).node.as_constant().is_some()
        && let Some(value) = list.get(ctx).node.as_constant()
        && let Some(elements) = value.iteration_elements()
    {
        let elements = elements.into_iter().cloned().collect();
        let element = ty;
        return constant_of(ctx, PayloadValue::PopArray { element, elements });
    }
    let size = get(ctx, ParamOp::CastToBuiltin, &[length(ctx, list)?])?;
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
            found: spelled(ctx, index.get(ctx).ty),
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

/// The element at `index` of the parameter list `list`, `declared` being the
/// element type the read names, if any.
///
/// A list of types gives a type of the list's trait, or else of the declared
/// one. A constant index gives the element of a list whose elements are
/// known, and any index the element a tabulation builds there. A
/// `SIMDLength` index is read as its lane count.
pub fn list_get(
    ctx: &Context,
    list: ParamKey,
    index: ParamKey,
    declared: Option<TypeHandle>,
    context: Evaluation<'_>,
) -> Result<ParamKey, ParamError> {
    if is_simd_length(ctx, index.get(ctx).ty) {
        return list_get(ctx, list, lane_count(ctx, index)?, declared, context);
    }
    let payload = list.get(ctx);
    let own = dyn_cast::<ParamListType>(ctx, payload.ty).map(|list| list.0);
    let declared = own.filter(|own| is_trait(ctx, *own)).or(declared);
    let constant = payload.node.as_constant();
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
            Some(function) => retyped(ctx, value, function),
            None => value,
        });
    }
    if let Some(rebound) = rebound_list(ctx, list) {
        return list_get(ctx, rebound, index, declared, context);
    }
    match &payload.node {
        PayloadNode::ListLiteral { elements } if let Some(position) = &position => {
            return at(elements, position)
                .map(|element| typed_element(ctx, *element, declared))
                .ok_or_else(|| outside(position, &elements.len()));
        }
        PayloadNode::ListTabulate { count, element } => {
            if let (Some(position), Some(count)) = (&position, known(ctx, *count))
                && (position.is_negative() || *position >= count)
            {
                return Err(outside(position, &count));
            }
            let element = tabulated(ctx, *element, index, context)?;
            return Ok(typed_element(ctx, element, declared));
        }
        // A constant index is an element of the list it falls in, while
        // every list before it has a known length.
        PayloadNode::ListConcat { lists } => {
            let mut offset = position.as_ref().and_then(IntLiteral::to_i64);
            for part in lists {
                let length = known(ctx, length(ctx, *part)?).and_then(|length| length.to_i64());
                let (Some(position), Some(length)) = (offset, length) else {
                    break;
                };
                if position < length {
                    let index = constant_of(ctx, PayloadValue::Int(position))?;
                    return list_get(ctx, *part, index, declared, context);
                }
                offset = Some(position - length);
            }
        }
        _ => {}
    }
    let mismatch = |expected: &str, found| ParamError::TypeMismatch {
        operation: "parameter list element".to_string(),
        expected: expected.to_string(),
        found: spelled(ctx, found),
    };
    let element =
        element_type(ctx, payload.ty).ok_or_else(|| mismatch("a parameter list", payload.ty))?;
    if !is_index(ctx, index) {
        return Err(mismatch("an Int parameter list index", index.get(ctx).ty));
    }
    if let Some(position) = position.filter(IntLiteral::is_negative) {
        return Err(ParamError::Arithmetic(format!(
            "parameter list index {position} is negative"
        )));
    }
    let ty = declared
        .filter(|declared| is_type(ctx, *declared) && is_type(ctx, element))
        .unwrap_or(element);
    let node = PayloadNode::ListGet { list, index };
    Ok(Uniqued::new(ctx, ParamPayload { ty, node }))
}

/// `list` bound where a list of the type `declared` is expected.
///
/// An open list of plain types at a list of a trait's types is typed by that
/// trait, as upstream types an attribute by the slot it binds. Any other list
/// is itself.
pub fn list_at(ctx: &Context, list: ParamKey, declared: TypeHandle) -> ParamKey {
    let element = |ty| dyn_cast::<ParamListType>(ctx, ty).map(|list| list.0);
    let payload = list.get(ctx);
    let plain = element(payload.ty).is_some_and(|element| isa::<TypeType>(ctx, element));
    let Some(kind) = element(declared)
        .filter(|kind| plain && is_trait(ctx, *kind) && payload.node.as_constant().is_none())
    else {
        return list;
    };
    match &payload.node {
        PayloadNode::ListTabulate { count, element } if is_type(ctx, element.get(ctx).ty) => {
            tabulation(ctx, *count, retyped(ctx, *element, kind))
        }
        _ => retyped(ctx, list, declared),
    }
}

/// The list of `count` elements, upstream's `ParamListTabulateAttr::get`: each
/// is `element` with its scope's index bound to the position.
///
/// `tabulate(length(L), L[i])` is `L`, and a constant count of constants the
/// constant list.
pub fn tabulate(
    ctx: &Context,
    count: ParamKey,
    element: ParamKey,
    context: Evaluation<'_>,
) -> Result<ParamKey, ParamError> {
    if !is_index(ctx, count) {
        return Err(ParamError::TypeMismatch {
            operation: "parameter list tabulation".to_string(),
            expected: "an Int element count".to_string(),
            found: spelled(ctx, count.get(ctx).ty),
        });
    }
    if let PayloadNode::ListGet { list, index } = &element.get(ctx).node
        && order::same(ctx, *index, tabulate_index(ctx))
        && raised(ctx, *list, 1).is_ok_and(|raised| raised == *list)
        && length(ctx, *list).is_ok_and(|length| order::same(ctx, length, count))
    {
        return Ok(*list);
    }
    let list = tabulation(ctx, count, element);
    let constants = elements(ctx, list, context)?.and_then(|elements| {
        elements
            .iter()
            .map(|element| element.get(ctx).node.as_constant().cloned())
            .collect::<Option<Vec<_>>>()
    });
    constants.map_or(Ok(list), |values| {
        constant_of(ctx, PayloadValue::Tuple(values))
    })
}

/// The list `list` reversed, upstream's `TypeList.reverse`: a tabulation
/// whose element `i` is `list[length - 1 - i]`.
pub fn reverse(ctx: &Context, list: ParamKey) -> Result<ParamKey, ParamError> {
    let length = length(ctx, list)?;
    let minus_one = constant_of(ctx, PayloadValue::Int(-1))?;
    let backward = get(ctx, ParamOp::Mul, &[tabulate_index(ctx), minus_one])?;
    let last = raised(ctx, length, 1)?;
    let index = get(ctx, ParamOp::Add, &[last, minus_one, backward])?;
    let element = list_get(ctx, raised(ctx, list, 1)?, index, None, None)?;
    tabulate(ctx, length, element, None)
}

/// KGEN's `variadic_ptr_map` at `address_space`: the list of `!kgen.pointer`s
/// to `list`'s types.
pub fn pointer_map(
    ctx: &Context,
    list: ParamKey,
    address_space: PayloadAddressSpace,
) -> Result<ParamKey, ParamError> {
    let length = length(ctx, list)?;
    let element = list_get(ctx, raised(ctx, list, 1)?, tabulate_index(ctx), None, None)?;
    let pointer = PointerType::get(ctx, resolve(ctx, element), address_space).into();
    let pointer = type_shape(ctx, pointer, TypeType::get(ctx).into());
    tabulate(ctx, length, pointer, None)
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
    if let PayloadNode::ListTabulate { count, element } = &list.get(ctx).node {
        let pointee = pointee(ctx, *element).ok_or_else(not_pointers)?;
        return tabulate(ctx, *count, type_expr(ctx, pointee), None);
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

/// The elements of `lists` in order.
///
/// Nested concatenations flatten, empty constants drop, and adjacent
/// constants merge, so one list or none is that list or the empty constant.
pub fn concat(ctx: &Context, lists: &[ParamKey]) -> Result<ParamKey, ParamError> {
    let mut flat: Vec<ParamKey> = Vec::new();
    let mut pending: Vec<ParamKey> = lists.iter().rev().copied().collect();
    while let Some(list) = pending.pop() {
        let payload = list.get(ctx);
        match &payload.node {
            PayloadNode::ListConcat { lists } => pending.extend(lists.iter().rev()),
            PayloadNode::Constant(PayloadValue::Tuple(values)) if values.is_empty() => {}
            PayloadNode::Constant(PayloadValue::Tuple(values)) => {
                let previous = flat
                    .last()
                    .and_then(|list| list.get(ctx).node.as_constant());
                let joined = if let Some(PayloadValue::Tuple(previous)) = previous {
                    let merged = previous.iter().chain(values).cloned().collect();
                    flat.pop();
                    constant_of(ctx, PayloadValue::Tuple(merged))?
                } else {
                    list
                };
                flat.push(joined);
            }
            PayloadNode::DeclRef(_)
            | PayloadNode::ListTabulate { .. }
            | PayloadNode::ListLiteral { .. } => flat.push(list),
            _ if rebound_list(ctx, list).is_some() => flat.push(list),
            _ => {
                return Err(ParamError::TypeMismatch {
                    operation: "parameter list concatenation".to_string(),
                    expected: "a parameter list".to_string(),
                    found: spelled(ctx, payload.ty),
                });
            }
        }
    }
    if flat.len() < 2 {
        return flat
            .pop()
            .map_or_else(|| constant_of(ctx, PayloadValue::Tuple(Vec::new())), Ok);
    }
    let element = flat
        .iter()
        .map(|list| list.get(ctx).ty)
        .find_map(|ty| match dyn_cast::<ParamListType>(ctx, ty) {
            Some(list) => Some(list.0),
            None => dyn_cast::<MetaTupleType>(ctx, ty)?.0.first().copied(),
        })
        .unwrap_or_else(|| TypeType::get(ctx).into());
    let ty = ParamListType::get(ctx, element).into();
    let node = PayloadNode::ListConcat { lists: flat };
    Ok(Uniqued::new(ctx, ParamPayload { ty, node }))
}

/// The elements of `list` in order: those of a constant, of a list literal,
/// of a tabulation of a constant count, each evaluated in `context`, or of a
/// concatenation of such lists. `None` while a length is open.
pub fn elements(
    ctx: &Context,
    list: ParamKey,
    context: Evaluation<'_>,
) -> Result<Option<Vec<ParamKey>>, ParamError> {
    match &list.get(ctx).node {
        PayloadNode::Constant(value) if let Some(values) = value.iteration_elements() => values
            .into_iter()
            .map(|value| constant_of(ctx, value.clone()))
            .collect::<Result<_, _>>()
            .map(Some),
        PayloadNode::ListTabulate { count, element } => {
            let Some(count) = known(ctx, *count) else {
                return Ok(None);
            };
            let count = count.to_i64().filter(|count| *count >= 0).ok_or_else(|| {
                ParamError::Arithmetic(format!("parameter list length {count} is negative"))
            })?;
            (0..count)
                .map(|index| {
                    let index = constant_of(ctx, PayloadValue::Int(index))?;
                    tabulated(ctx, *element, index, context)
                })
                .collect::<Result<_, _>>()
                .map(Some)
        }
        PayloadNode::ListLiteral { elements } => Ok(Some(elements.clone())),
        PayloadNode::ListConcat { lists } => {
            let mut joined = Vec::new();
            for list in lists {
                let Some(part) = elements(ctx, *list, context)? else {
                    return Ok(None);
                };
                joined.extend(part);
            }
            Ok(Some(joined))
        }
        _ => rebound_list(ctx, list).map_or(Ok(None), |rebound| elements(ctx, rebound, context)),
    }
}

/// The types of the list `list`, when each is known.
pub fn known_types(
    ctx: &Context,
    list: ParamKey,
    context: Evaluation<'_>,
) -> Option<Vec<TypeHandle>> {
    let payload = list.get(ctx);
    if let Some(value) = payload.node.as_constant() {
        return held_types(value);
    }
    if !is_type_list(ctx, payload.ty) {
        return None;
    }
    elements(ctx, list, context)
        .ok()??
        .into_iter()
        .map(|element| is_type(ctx, element.get(ctx).ty).then(|| resolve(ctx, element)))
        .collect()
}

/// The parameter list of the types `elements`: the constant once each is
/// closed, and otherwise the tabulation selecting among them, an open list's
/// one form.
pub fn type_list(ctx: &Context, elements: &[TypeHandle]) -> ParamKey {
    let kind: TypeHandle = TypeType::get(ctx).into();
    if !elements.iter().any(|ty| is_parametric(ctx, *ty)) {
        let ty = MetaTupleType::get(ctx, vec![kind; elements.len()]).into();
        let types = elements.iter().copied().map(PayloadValue::Type).collect();
        return constant(ctx, ty, PayloadValue::Tuple(types));
    }
    let int = closed_type(ctx, &Ty::int());
    let count = constant(ctx, int, PayloadValue::Int(elements.len() as i64));
    let element = open_select(ctx, elements, tabulate_index(ctx), kind);
    tabulation(ctx, count, element)
}

/// The parameter list of a value pack's `elements`, upstream's one
/// `#kgen.param_list<[…]>`: the constant when each is one, [`type_list`]'s
/// list when each is a type, and otherwise the literal listing them.
///
/// Its type is the list of its elements' one type, and the tuple of their
/// types when they differ, as a constant list of them has.
pub fn value_list(ctx: &Context, elements: Vec<ParamKey>) -> Result<ParamKey, ParamError> {
    let constants = elements
        .iter()
        .map(|element| element.get(ctx).node.as_constant().cloned())
        .collect::<Option<Vec<_>>>();
    if let Some(values) = constants {
        let tuple = PayloadValue::Tuple(values);
        let ty =
            type_of(ctx, &tuple).map_err(|error| ParamError::Unsupported(error.to_string()))?;
        return Ok(constant(ctx, ty, tuple));
    }
    let types: Vec<TypeHandle> = elements.iter().map(|key| key.get(ctx).ty).collect();
    if types.iter().all(|ty| is_type(ctx, *ty)) {
        let denoted: Vec<_> = elements.iter().map(|key| resolve(ctx, *key)).collect();
        return Ok(type_list(ctx, &denoted));
    }
    let ty = match one_type(ctx, &types) {
        Some(element) => ParamListType::get(ctx, element).into(),
        None => MetaTupleType::get(ctx, types).into(),
    };
    let node = PayloadNode::ListLiteral { elements };
    Ok(Uniqued::new(ctx, ParamPayload { ty, node }))
}

/// `query` over the list `pack`, which the elaborator answers. A conformance
/// test of a list of known types is the `and` of one test per type, as
/// upstream's `TypeConformsToTraitAttr::get` splits a type list.
pub fn pack_query(
    ctx: &Context,
    pack: ParamKey,
    query: PayloadPackQuery,
    context: Evaluation<'_>,
) -> ParamKey {
    if let PayloadPackQuery::Conforms(trait_name) = &query
        && let Some(types) = known_types(ctx, pack, context)
        && let Ok(split) = conforms_each(ctx, &types, trait_name)
    {
        return split;
    }
    let ty = match &query {
        PayloadPackQuery::Length | PayloadPackQuery::IndexOf(_) => Ty::int(),
        PayloadPackQuery::Conforms(_)
        | PayloadPackQuery::Predicate { .. }
        | PayloadPackQuery::Contains(_) => Ty::bool(),
    };
    let ty = closed_type(ctx, &ty);
    let node = PayloadNode::PackQuery { pack, query };
    Uniqued::new(ctx, ParamPayload { ty, node })
}

/// The list a `kgen.rebind` of one list of types to another retypes: the
/// same types, so its length is the operand's.
pub fn rebound_list(ctx: &Context, list: ParamKey) -> Option<ParamKey> {
    let payload = list.get(ctx);
    let PayloadNode::Op { op, operands } = &payload.node else {
        return None;
    };
    let [_, operand] = operands.as_slice() else {
        return None;
    };
    let ty = operand.get(ctx).ty;
    (op.0 == ParamOp::Rebind
        && is_type_list(ctx, payload.ty)
        && (is_type_list(ctx, ty) || is_list_of(ctx, ty, payload.ty)))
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
    let length = closed_type(ctx, &simd_length_ty());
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
    let known = closed_value(ctx, size)
        .and_then(|closed| closed.get(ctx).node.as_constant().and_then(integer_value));
    match known.and_then(|known| known.to_i64()) {
        Some(known) => u64::try_from(known)
            .map(ArraySizeSlot::Known)
            .map_err(|_| ParamError::NotConstant(format!("a negative array size {known}"))),
        None => Ok(ArraySizeSlot::Expr(size)),
    }
}

/// The integer the constant `key` is.
fn known(ctx: &Context, key: ParamKey) -> Option<IntLiteral> {
    key.get(ctx).node.as_constant().and_then(integer_value)
}

/// The item at `position`, `None` outside `items`.
fn at<'i, T>(items: &'i [T], position: &IntLiteral) -> Option<&'i T> {
    items.get(usize::try_from(position.to_i64()?).ok()?)
}

/// The parameter `key` with its node typed `ty`.
fn retyped(ctx: &Context, key: ParamKey, ty: TypeHandle) -> ParamKey {
    ParamAttr(key).retyped(ctx, ty).0
}

/// Whether `index` has a type a list is indexed by: an `Int`, a `UInt`, or an
/// integer literal, and no MLIR `index` or storage.
fn is_index(ctx: &Context, index: ParamKey) -> bool {
    matches!(
        int_domain(ctx, index.get(ctx).ty),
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
    let ty = closed_type(ctx, &Ty::int());
    let node = PayloadNode::IndexRef { depth: 0, index: 0 };
    Uniqued::new(ctx, ParamPayload { ty, node })
}

/// The list of `count` elements, each `element` at its index, typed by the
/// element.
fn tabulation(ctx: &Context, count: ParamKey, element: ParamKey) -> ParamKey {
    let ty = ParamListType::get(ctx, element.get(ctx).ty).into();
    let node = PayloadNode::ListTabulate { count, element };
    Uniqued::new(ctx, ParamPayload { ty, node })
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
    let elements = elements.to_vec();
    let node = PayloadNode::Select { elements, index };
    Uniqued::new(ctx, ParamPayload { ty: kind, node })
}

/// `selected`, a list's element, typed by the trait the read declares when it
/// is a type, a shape, or a selection. Any other element keeps its own type.
fn typed_element(ctx: &Context, selected: ParamKey, declared: Option<TypeHandle>) -> ParamKey {
    let payload = selected.get(ctx);
    let names_type = matches!(
        payload.node,
        PayloadNode::Constant(PayloadValue::Type(_))
            | PayloadNode::TypeShape(_)
            | PayloadNode::Select { .. }
    ) && is_type(ctx, payload.ty);
    match declared.filter(|declared| names_type && is_trait(ctx, *declared)) {
        Some(declared) => retyped(ctx, selected, declared),
        None => selected,
    }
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
        LiteralKind::Int => Some(Ty::int()),
        LiteralKind::Float => Some(Ty::float64()),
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
            .all(|member| family(*member).as_ref() == Some(&merged))
            .then(|| closed_type(ctx, &merged))
    })
}

/// The `and` of `conforms_to(ty, trait_name)` over `types`, `True` for none.
fn conforms_each(
    ctx: &Context,
    types: &[TypeHandle],
    trait_name: &str,
) -> Result<ParamKey, ParamError> {
    let kind = TypeType::get(ctx).into();
    types
        .iter()
        .map(|ty| conforms(ctx, type_shape(ctx, *ty, kind), trait_name))
        .reduce(|left, right| get(ctx, ParamOp::BoolAnd, &[left?, right?]))
        .unwrap_or_else(|| Ok(bool_constant(ctx, BoolDomain::Bool, true)))
}
