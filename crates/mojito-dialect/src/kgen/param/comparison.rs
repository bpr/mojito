//! The comparisons: `==`, `<`, and `<=` over two values of one type, the
//! lane compares of two `!kgen.simd` storages, and the reductions of a
//! `bool` mask, which the `SIMD` comparison dunders' bodies apply.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_types::mlir::{CmpPredicate, SimdReduction};
use mojito_types::param_expr::domain::BoolDomain;
use mojito_types::param_expr::{ParamError, ParamOp};

use super::boolean::{bool_constant, domain_type, image, not};
use super::domain::{is_type, known_dtype, same_kind, spelled, storage};
use super::literal::literal_at;
use super::operator::{arithmetic_domain, node, polynomial_node};
use super::polynomial::{Polynomial, ZeroTerms, is_total};
use super::struct_value::storage_owner;
use super::value::{PayloadLane, PayloadValue, constant_of, typed_constant};
use super::{ParamKey, PayloadNode, operator, order, scalar};
use crate::kgen::types::{SimdDtypeSlot, SimdType, SimdWidthSlot};
use crate::types::PayloadDtype;

/// `op`, one of `==`, `<`, and `<=`, over two values. Constants fold, one
/// parameter on both sides proves `==`, and an integer `==` whose difference
/// is a constant is decided by it.
///
/// Anything else, `n < n` and `n <= n` included, is a residual proposition,
/// as the pin's canonicalizer keeps it.
pub fn comparison(
    ctx: &Context,
    op: ParamOp,
    left: ParamKey,
    right: ParamKey,
) -> Result<ParamKey, ParamError> {
    let types = [left, right].map(|operand| operand.get(ctx).ty);
    if op != ParamOp::Eq && types.iter().any(|ty| is_type(ctx, *ty)) {
        return Err(ParamError::Unsupported(
            "only == and != are defined for compile-time types".to_string(),
        ));
    }
    if let (Some(a), Some(b)) = (
        left.get(ctx).node.as_constant(),
        right.get(ctx).node.as_constant(),
    ) {
        return scalar::fold_comparison(ctx, op, a, b).and_then(|value| constant_of(ctx, value));
    }
    // `x < 10` over a non-`Int` scalar is `SIMD.__lt__(self, rhs: Self)`,
    // whose implicit `SIMD.__init__(IntLiteral)` materializes the literal.
    let operands = [
        literal_at(ctx, left, types[1]),
        literal_at(ctx, right, types[0]),
    ];
    let domain = arithmetic_domain(ctx, op, &operands)?;
    let [left, right] = operands;
    let types = operands.map(|operand| operand.get(ctx).ty);
    if domain.is_none() && !same_kind(ctx, types[0], types[1]) {
        return Err(ParamError::TypeMismatch {
            operation: op.name().to_string(),
            expected: spelled(ctx, types[0]),
            found: spelled(ctx, types[1]),
        });
    }
    // A literal constant beside a machine operand takes its type, so
    // `n == 4` compares two `Int`s.
    let (left, right) = match domain {
        Some(domain) => {
            let left = Polynomial::of(ctx, domain, left, ZeroTerms::Drop)?;
            let mut right = Polynomial::of(ctx, domain, right, ZeroTerms::Drop)?;
            let nodes = (polynomial_node(ctx, &left), polynomial_node(ctx, &right));
            if op == ParamOp::Eq {
                right = right.negated();
                right.add(&left);
                if let Some(difference) = right.as_constant() {
                    let equal = difference.is_zero();
                    return Ok(bool_constant(ctx, BoolDomain::Bool, equal));
                }
            }
            nodes
        }
        None => (left, right),
    };
    let operands = if op == ParamOp::Eq {
        if order::same(ctx, left, right) && is_total(ctx, left) {
            return Ok(bool_constant(ctx, BoolDomain::Bool, true));
        }
        let (left, right) = order::ordered(ctx, left, right);
        vec![left, right]
    } else {
        vec![left, right]
    };
    Ok(node(ctx, domain_type(ctx, BoolDomain::Bool), op, operands))
}

/// ``__mlir_op.`pop.cmp`[pred=p](left, right)`` over two `!kgen.simd`
/// storages, a lane compare.
///
/// `gt` and `ge` are the `lt` and `le` of the swapped operands. The unsigned
/// predicates, which only `index.cmp` names, are refused.
pub fn simd_cmp(
    ctx: &Context,
    predicate: CmpPredicate,
    left: ParamKey,
    right: ParamKey,
) -> Result<ParamKey, ParamError> {
    let (op, operands) = match predicate {
        CmpPredicate::Eq => (ParamOp::SimdCmpEq, [left, right]),
        CmpPredicate::Ne => (ParamOp::SimdCmpNe, [left, right]),
        CmpPredicate::Lt => (ParamOp::SimdCmpLt, [left, right]),
        CmpPredicate::Le => (ParamOp::SimdCmpLe, [left, right]),
        CmpPredicate::Gt => (ParamOp::SimdCmpLt, [right, left]),
        CmpPredicate::Ge => (ParamOp::SimdCmpLe, [right, left]),
        CmpPredicate::Ult | CmpPredicate::Ule | CmpPredicate::Ugt | CmpPredicate::Uge => {
            return Err(ParamError::Unsupported(
                "'pop.cmp' takes no unsigned 'index.cmp' predicate".to_string(),
            ));
        }
    };
    operator::get(ctx, op, &operands)
}

/// ``__mlir_op.`pop.simd.reduce_and`(mask)`` or `reduce_or` over a `bool`
/// mask's storage.
pub fn simd_reduce(
    ctx: &Context,
    reduction: SimdReduction,
    mask: ParamKey,
) -> Result<ParamKey, ParamError> {
    let op = match reduction {
        SimdReduction::And => ParamOp::SimdReduceAnd,
        SimdReduction::Or => ParamOp::SimdReduceOr,
    };
    operator::get(ctx, op, &[mask])
}

/// A lane compare over two `!kgen.simd` storages: the mask once both are
/// closed, and otherwise the node, its `eq` and `ne` operands ordered.
pub fn lane_compare(
    ctx: &Context,
    op: ParamOp,
    left: ParamKey,
    right: ParamKey,
) -> Result<ParamKey, ParamError> {
    let mask = mask_type(ctx, op, [left, right])?;
    if let (Some(a), Some(b)) = (
        left.get(ctx).node.as_constant(),
        right.get(ctx).node.as_constant(),
    ) && let Ok(value) = scalar::fold_lane_compare(ctx, op, a, b)
    {
        return typed_constant(ctx, value, mask);
    }
    let (left, right) = match op {
        ParamOp::SimdCmpEq | ParamOp::SimdCmpNe => order::ordered(ctx, left, right),
        _ => (left, right),
    };
    Ok(node(ctx, mask, op, vec![left, right]))
}

/// A reduction of a `bool` mask, a `!kgen.scalar<bool>`, as the pin's
/// simplifier folds the `SIMD` comparison dunders' bodies.
///
/// A closed mask reduces, and a source comparison is that `Bool`'s storage.
/// Any lane count's `reduce_and(x.eq(y))` is `x == y`, and its
/// `reduce_or(x.lt(y).ne(0))` is `x < y`, `le` likewise. Over one lane both
/// reductions read alike, so either over `x.eq(y)` is `x == y`, over a
/// truth-tested `x.lt(y)` is `x < y`, over any other `x.ne(y)` is
/// `not x == y`, and any other is `reduce_and`. A vector's other reductions
/// stay nodes.
pub fn reduction(ctx: &Context, op: ParamOp, mask: ParamKey) -> Result<ParamKey, ParamError> {
    let payload = mask.get(ctx);
    let Some(held) = storage(ctx, payload.ty)
        .filter(|held| known_dtype(ctx, held).is_none_or(|dtype| dtype == Dtype::Bool))
    else {
        return Err(ParamError::TypeMismatch {
            operation: op.name().to_string(),
            expected: "a 'bool' '!kgen.simd' mask".to_string(),
            found: spelled(ctx, payload.ty),
        });
    };
    if let Some(value) = payload.node.as_constant()
        && let Ok(value) = scalar::fold_mask_reduction(op, value)
    {
        return Ok(bool_constant(ctx, BoolDomain::Storage, value));
    }
    let one_lane = held.width == SimdWidthSlot::Known(1);
    if let Some(compared) = reduced_comparison(ctx, op, mask, one_lane)? {
        return image(ctx, BoolDomain::Bool, compared, None);
    }
    let op = if one_lane { ParamOp::SimdReduceAnd } else { op };
    let ty = domain_type(ctx, BoolDomain::Storage);
    Ok(node(ctx, ty, op, vec![mask]))
}

/// The source comparison the reduction `op` of `mask` is, or `None` when it
/// is none or a compared storage has no value to compare.
fn reduced_comparison(
    ctx: &Context,
    op: ParamOp,
    mask: ParamKey,
    one_lane: bool,
) -> Result<Option<ParamKey>, ParamError> {
    let PayloadNode::Op {
        op: compare,
        operands,
    } = &mask.get(ctx).node
    else {
        return Ok(None);
    };
    let [left, right] = *operands.as_slice() else {
        return Ok(None);
    };
    let any = op == ParamOp::SimdReduceOr || one_lane;
    let every = op == ParamOp::SimdReduceAnd || one_lane;
    let (source, negated, left, right) = match (compare.0, truth_tested_order(ctx, left, right)) {
        (ParamOp::SimdCmpEq, _) if every => (ParamOp::Eq, false, left, right),
        (ParamOp::SimdCmpNe, Some((ordering, left, right))) if any => {
            (ordering, false, left, right)
        }
        (ParamOp::SimdCmpNe, _) if one_lane => (ParamOp::Eq, true, left, right),
        _ => return Ok(None),
    };
    let (Some(left), Some(right)) = (storage_owner(ctx, left), storage_owner(ctx, right)) else {
        return Ok(None);
    };
    let compared = comparison(ctx, source, left, right)?;
    Ok(Some(if negated {
        not(ctx, compared)?
    } else {
        compared
    }))
}

/// The `bool` mask type of the lane compare `op` over two `!kgen.simd`
/// storages, at their lane count: a closed count where either operand's is,
/// since a substituted field read keeps its template's storage type.
fn mask_type(
    ctx: &Context,
    op: ParamOp,
    operands: [ParamKey; 2],
) -> Result<TypeHandle, ParamError> {
    let mut widths = Vec::with_capacity(operands.len());
    for operand in operands {
        let ty = operand.get(ctx).ty;
        let held = storage(ctx, ty).ok_or_else(|| ParamError::TypeMismatch {
            operation: op.name().to_string(),
            expected: "a '!kgen.simd' storage".to_string(),
            found: spelled(ctx, ty),
        })?;
        widths.push(held.width);
    }
    let at = widths
        .iter()
        .position(|width| matches!(width, SimdWidthSlot::Known(_)))
        .unwrap_or(0);
    let dtype = SimdDtypeSlot::Known(PayloadDtype(Dtype::Bool));
    Ok(SimdType::get(ctx, widths.swap_remove(at), dtype).into())
}

/// The ordering compare `x.lt(y)` (or `le`) and its storages, when `left`
/// and `right`, a `ne` compare's operands, are it and the all-`False` mask:
/// `SIMD.__bool__`'s `self != 0` over a mask.
fn truth_tested_order(
    ctx: &Context,
    left: ParamKey,
    right: ParamKey,
) -> Option<(ParamOp, ParamKey, ParamKey)> {
    let tested = if is_false_mask(ctx, right) {
        left
    } else if is_false_mask(ctx, left) {
        right
    } else {
        return None;
    };
    let PayloadNode::Op { op, operands } = &tested.get(ctx).node else {
        return None;
    };
    let ordering = match op.0 {
        ParamOp::SimdCmpLt => ParamOp::Lt,
        ParamOp::SimdCmpLe => ParamOp::Le,
        _ => return None,
    };
    match operands.as_slice() {
        [x, y] => Some((ordering, *x, *y)),
        _ => None,
    }
}

/// Whether `key` is the all-`False` mask: a closed mask no lane of which is
/// set, or the conversion of the literal `0` into one whose lane count is
/// still open (`Self(0)._mlir_value` in a `bool` `SIMD`'s body).
fn is_false_mask(ctx: &Context, key: ParamKey) -> bool {
    match &key.get(ctx).node {
        PayloadNode::Constant(PayloadValue::Bool(value)) => !value,
        PayloadNode::Constant(PayloadValue::Simd { dtype, lanes }) if dtype.0 == Dtype::Bool => {
            lanes
                .iter()
                .all(|lane| matches!(lane, PayloadLane::Bool(false)))
        }
        PayloadNode::Op { op, operands } if op.0 == ParamOp::IntLiteralConvert => operands
            .get(1)
            .and_then(|literal| literal.get(ctx).node.as_constant())
            .is_some_and(
                |literal| matches!(literal, PayloadValue::PopIntLiteral(digits) if digits == "0"),
            ),
        _ => false,
    }
}
