//! The length of a parameter list, upstream's `ParamListSizeAttr::get`, and
//! the array of one, its `VariadicToArrayAttr::get`.

use pliron::context::Context;
use pliron::uniqued_any::Uniqued;

use mojito_types::param_expr::{LIST_LENGTH_FUNCTION, ParamError, ParamOp};
use mojito_types::types::Ty;

use super::domain::{closed_type, is_list_of, is_type_list, named_type, spelled};
use super::operator::{closed_value, get, node};
use super::scalar::integer_value;
use super::struct_value::apply;
use super::value::{PayloadValue, constant_of};
use super::{ParamKey, ParamPayload, PayloadNode, PayloadPackQuery};
use crate::kgen::types::ParamListType;
use crate::pop::types::{ArraySizeSlot, ArrayType};
use crate::types::isa;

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
        PayloadNode::Op { .. } if let Some(rebound) = rebound(ctx, list) => length(ctx, rebound),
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

/// The list a `kgen.rebind` of one list of types to another retypes: the
/// same types, so its length is the operand's.
fn rebound(ctx: &Context, list: ParamKey) -> Option<ParamKey> {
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

/// The size slot of a `!pop.array` holding the `index` `size`: a count once
/// it is closed.
fn array_size(ctx: &Context, size: ParamKey) -> Result<ArraySizeSlot, ParamError> {
    let known = closed_value(ctx, size)
        .and_then(|closed| closed.get(ctx).node.as_constant().and_then(integer_value));
    match known.and_then(|known| known.to_i64()) {
        Some(known) => u64::try_from(known)
            .map(ArraySizeSlot::Known)
            .map_err(|_| ParamError::NotConstant(format!("a negative array size {known}"))),
        None => Ok(ArraySizeSlot::Expr(size)),
    }
}
