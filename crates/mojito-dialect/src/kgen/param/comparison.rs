//! The comparisons: `==`, `<`, and `<=` over two values of one type, the
//! lane compares of two `!kgen.simd` storages, and the reductions of a
//! `bool` mask, which the `SIMD` comparison dunders' bodies apply.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;

use super::attrs::SIMDSplatAttr;
use super::boolean::{bool_constant, domain_type, image, not, truth};
use super::domain::{BoolDomain, is_type, known_dtype, same_kind, spelled, storage};
use super::error::ParamError;
use super::literal::literal_at;
use super::operator::{arithmetic_domain, node, polynomial_node};
use super::param_op::ParamOp;
use super::polynomial::{Polynomial, ZeroTerms, is_total};
use super::struct_value::storage_owner;
use super::value::{PayloadLane, PayloadValue, constant_of, typed_constant};
use super::{ParamKey, operator, order, scalar};
use crate::kgen::types::{SimdDtypeSlot, SimdType, SimdWidthSlot};
use crate::mlir::{CmpPredicate, SimdReduction};
use crate::pop::attrs::{IntLiteralConvertAttr, SIMDReduceAndAttr, SIMDReduceOrAttr};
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
    let types = [left, right].map(|operand| operand.ty(ctx));
    if op != ParamOp::Eq && types.iter().any(|ty| is_type(ctx, *ty)) {
        return Err(ParamError::Unsupported(
            "only == and != are defined for compile-time types".to_string(),
        ));
    }
    if let (Some(a), Some(b)) = (left.value(ctx), right.value(ctx)) {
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
    let types = operands.map(|operand| operand.ty(ctx));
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
/// `gt` and `ge` are the `lt` and `le` of the swapped operands, and `ne` is
/// `xor(eq(left, right), true)`, the `true` in every lane, as upstream builds it.
/// The unsigned predicates, which only `index.cmp` names, are refused.
pub fn simd_cmp(
    ctx: &Context,
    predicate: CmpPredicate,
    left: ParamKey,
    right: ParamKey,
) -> Result<ParamKey, ParamError> {
    match predicate {
        CmpPredicate::Eq => lane_compare(ctx, ParamOp::Eq, left, right),
        CmpPredicate::Ne => {
            let equal = lane_compare(ctx, ParamOp::Eq, left, right)?;
            let one = bool_constant(ctx, BoolDomain::Storage, true);
            let ones = SIMDSplatAttr::get(ctx, one, equal.ty(ctx))?;
            operator::get(ctx, ParamOp::BitXor, &[equal, ones])
        }
        CmpPredicate::Lt => lane_compare(ctx, ParamOp::Lt, left, right),
        CmpPredicate::Le => lane_compare(ctx, ParamOp::Le, left, right),
        CmpPredicate::Gt => lane_compare(ctx, ParamOp::Lt, right, left),
        CmpPredicate::Ge => lane_compare(ctx, ParamOp::Le, right, left),
        CmpPredicate::Ult | CmpPredicate::Ule | CmpPredicate::Ugt | CmpPredicate::Uge => {
            Err(ParamError::Unsupported(
                "'pop.cmp' takes no unsigned 'index.cmp' predicate".to_string(),
            ))
        }
    }
}

/// `op`, one of `==`, `<`, and `<=`, over the lanes of two `!kgen.simd`
/// storages: the mask once both are closed, and otherwise the node, the operands
/// of an `==` ordered.
pub fn lane_compare(
    ctx: &Context,
    op: ParamOp,
    left: ParamKey,
    right: ParamKey,
) -> Result<ParamKey, ParamError> {
    let mask = mask_type(ctx, op, [left, right])?;
    if let (Some(a), Some(b)) = (left.value(ctx), right.value(ctx))
        && let Ok(value) = scalar::fold_lane_compare(ctx, op, a, b)
    {
        return typed_constant(ctx, value, mask);
    }
    let (left, right) = match op {
        ParamOp::Eq => order::ordered(ctx, left, right),
        _ => (left, right),
    };
    Ok(node(ctx, mask, op, vec![left, right]))
}

/// The lane compare `key` is: its predicate, `eq`, `ne`, `lt`, or `le`, and the
/// two storages it compares ([`simd_cmp`]). `None` for any other parameter, a
/// comparison of two values, which is a `Bool`, among them.
pub fn lane_comparison(ctx: &Context, key: ParamKey) -> Option<(CmpPredicate, ParamKey, ParamKey)> {
    storage(ctx, key.ty(ctx))?;
    let (predicate, left, right) = match key.operator(ctx)? {
        (ParamOp::Eq, [left, right]) => (CmpPredicate::Eq, left, right),
        (ParamOp::Lt, [left, right]) => (CmpPredicate::Lt, left, right),
        (ParamOp::Le, [left, right]) => (CmpPredicate::Le, left, right),
        (ParamOp::BitXor, [equal, ones]) if is_uniform_mask(ctx, *ones, true) => {
            match equal.operator(ctx)? {
                (ParamOp::Eq, [left, right]) => (CmpPredicate::Ne, left, right),
                _ => return None,
            }
        }
        _ => return None,
    };
    Some((predicate, *left, *right))
}

/// The type of `op` over the lanes of two `!kgen.simd` storages, the `bool` mask
/// at their lane count: a closed count where either operand's is, since a
/// substituted field read keeps its template's storage type.
///
/// # Errors
///
/// An operand that is no storage.
pub fn mask_type(
    ctx: &Context,
    op: ParamOp,
    operands: [ParamKey; 2],
) -> Result<TypeHandle, ParamError> {
    let mut widths = Vec::with_capacity(operands.len());
    for operand in operands {
        let ty = operand.ty(ctx);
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

impl SIMDReduceAndAttr {
    /// Whether every lane of the mask `vector` is set ([`simd_reduce`]).
    ///
    /// # Errors
    ///
    /// A `vector` that is no `bool` mask.
    pub fn get(ctx: &Context, vector: ParamKey) -> Result<ParamKey, ParamError> {
        simd_reduce(ctx, SimdReduction::And, vector)
    }
}

impl SIMDReduceOrAttr {
    /// Whether some lane of the mask `vector` is set ([`simd_reduce`]).
    ///
    /// # Errors
    ///
    /// A `vector` that is no `bool` mask.
    pub fn get(ctx: &Context, vector: ParamKey) -> Result<ParamKey, ParamError> {
        simd_reduce(ctx, SimdReduction::Or, vector)
    }
}

/// ``__mlir_op.`pop.simd.reduce_and`(mask)`` or `reduce_or`: the
/// reduction of a `bool` mask, a `!kgen.scalar<bool>`, as the pin's
/// simplifier folds the `SIMD` comparison dunders' bodies.
///
/// A closed mask reduces, and a source comparison is that `Bool`'s storage.
/// Any lane count's `reduce_and(x.eq(y))` is `x == y`, and its
/// `reduce_or(x.lt(y).ne(0))` is `x < y`, `le` likewise. Over one lane both
/// reductions read alike, so either over `x.eq(y)` is `x == y`, over a
/// truth-tested `x.lt(y)` is `x < y`, over any other `x.ne(y)` is
/// `not x == y`, and any other is `reduce_and`. A vector's other reductions
/// stay nodes.
pub fn simd_reduce(
    ctx: &Context,
    reduction: SimdReduction,
    mask: ParamKey,
) -> Result<ParamKey, ParamError> {
    let Some(held) = storage(ctx, mask.ty(ctx))
        .filter(|held| known_dtype(ctx, held).is_none_or(|dtype| dtype == Dtype::Bool))
    else {
        return Err(ParamError::TypeMismatch {
            operation: format!("simd_reduce_{}", reduction.mnemonic()),
            expected: "a 'bool' '!kgen.simd' mask".to_string(),
            found: spelled(ctx, mask.ty(ctx)),
        });
    };
    if let Some(value) = mask.value(ctx)
        && let Ok(value) = scalar::fold_mask_reduction(reduction, value)
    {
        return Ok(bool_constant(ctx, BoolDomain::Storage, value));
    }
    let one_lane = held.width == SimdWidthSlot::Known(1);
    if let Some(compared) = reduced_comparison(ctx, reduction, mask, one_lane)? {
        return image(ctx, BoolDomain::Bool, compared, None);
    }
    let (vector, ty) = (mask, domain_type(ctx, BoolDomain::Storage));
    Ok(match reduction {
        SimdReduction::Or if !one_lane => ParamKey::new(ctx, SIMDReduceOrAttr { vector, ty }),
        _ => ParamKey::new(ctx, SIMDReduceAndAttr { vector, ty }),
    })
}

/// The source comparison the `reduction` of `mask` is, or `None` when it
/// is none or a compared storage has no value to compare.
fn reduced_comparison(
    ctx: &Context,
    reduction: SimdReduction,
    mask: ParamKey,
    one_lane: bool,
) -> Result<Option<ParamKey>, ParamError> {
    let Some((predicate, left, right)) = lane_comparison(ctx, mask) else {
        return Ok(None);
    };
    let any = reduction == SimdReduction::Or || one_lane;
    let every = reduction == SimdReduction::And || one_lane;
    let (source, negated, left, right) = match (predicate, truth_tested_order(ctx, left, right)) {
        (CmpPredicate::Eq, _) if every => (ParamOp::Eq, false, left, right),
        (CmpPredicate::Ne, Some((ordering, left, right))) if any => (ordering, false, left, right),
        (CmpPredicate::Ne, _) if one_lane => (ParamOp::Eq, true, left, right),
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

/// The ordering compare `x.lt(y)` (or `le`) and its storages, when `left`
/// and `right`, a `ne` compare's operands, are it and the all-`False` mask:
/// `SIMD.__bool__`'s `self != 0` over a mask.
fn truth_tested_order(
    ctx: &Context,
    left: ParamKey,
    right: ParamKey,
) -> Option<(ParamOp, ParamKey, ParamKey)> {
    let tested = if is_uniform_mask(ctx, right, false) {
        left
    } else if is_uniform_mask(ctx, left, false) {
        right
    } else {
        return None;
    };
    match lane_comparison(ctx, tested)? {
        (CmpPredicate::Lt, x, y) => Some((ParamOp::Lt, x, y)),
        (CmpPredicate::Le, x, y) => Some((ParamOp::Le, x, y)),
        _ => None,
    }
}

/// Whether every lane of the mask `key` is `value`: a closed mask's, a splat's,
/// whose lane count may be open, or those of the literal `0` or another converted
/// into one (`Self(0)._mlir_value` in a `bool` `SIMD`'s body).
fn is_uniform_mask(ctx: &Context, key: ParamKey, value: bool) -> bool {
    match key.value(ctx) {
        Some(PayloadValue::Bool(held)) => *held == value,
        Some(PayloadValue::Simd { dtype, lanes }) if dtype.0 == Dtype::Bool => lanes
            .iter()
            .all(|lane| matches!(lane, PayloadLane::Bool(held) if *held == value)),
        Some(_) => false,
        None => {
            if let Some(splat) = key.dyn_cast::<SIMDSplatAttr>(ctx) {
                return truth(ctx, splat.arg) == Some(value);
            }
            let converted = key.dyn_cast::<IntLiteralConvertAttr>(ctx);
            matches!(
                converted.and_then(|converted| converted.input.value(ctx)),
                Some(PayloadValue::PopIntLiteral(digits)) if (digits != "0") == value
            )
        }
    }
}
