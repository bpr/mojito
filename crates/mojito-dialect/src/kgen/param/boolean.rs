//! The operators over `Bool`s and their `!kgen.scalar<bool>` storages, the
//! conditional, and the casts to and from a builtin `i1`.
//!
//! One canonical form serves both [`BoolDomain`]s: `Bool`'s builtin operators
//! apply `pop.simd.and`, `or`, and `xor` to the storages and create the
//! `Bool` back, and [`image`] maps a node of one domain into the other.

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use mojito_ast::ast::{Dtype, is_ref_mutability_binder};
use mojito_ast::lang_items::LangItem;
use mojito_types::ct::{CtLane, MLIR_VALUE_FIELD};
use mojito_types::param_expr::domain::BoolDomain;
use mojito_types::param_expr::{ParamError, ParamOp, SCALAR_FROM_STORAGE_FUNCTION};

use super::domain::{bool_domain, erased, same_kind, spelled};
use super::operator::node;
use super::struct_value::{apply, creation, one_field, read};
use super::value::{PayloadLane, PayloadValue, constant};
use super::{ParamKey, ParamPayload, PayloadBinder, PayloadNode, order};
use crate::kgen::types::SimdType;
use crate::named_types;
use crate::types::PayloadDtype;

/// `and` or `or`: flattened, constants folded, duplicates dropped, and
/// sorted. The dominating constant wins only once every operand is known to
/// be a `Bool`.
pub fn connective(
    ctx: &Context,
    op: ParamOp,
    operands: &[ParamKey],
) -> Result<ParamKey, ParamError> {
    let dominating = op == ParamOp::BoolOr;
    let mut flat = Vec::new();
    for operand in operands {
        require_bool(ctx, op, *operand)?;
        match nested(ctx, op, *operand) {
            Some(operands) => flat.extend(operands),
            None => flat.push(*operand),
        }
    }
    if flat.iter().any(|key| truth(ctx, *key) == Some(dominating)) {
        return Ok(bool_constant(ctx, BoolDomain::Bool, dominating));
    }
    flat.retain(|key| truth(ctx, *key).is_none());
    sort_distinct(ctx, &mut flat);
    Ok(joined(ctx, op, BoolDomain::Bool, flat, !dominating))
}

/// Exclusive-or over `Bool`s or their storages, which also carries negation
/// (`~b` and `not b` are `b ^ True`).
///
/// Nested ones flatten and constants fold into one parity bit. A repeated
/// operand does not cancel: the pin keeps `b ^ b`.
pub fn xor(ctx: &Context, operands: &[ParamKey]) -> Result<ParamKey, ParamError> {
    let domain = require_shared_domain(ctx, ParamOp::BoolXor, operands)?;
    let mut parity = false;
    let mut flat = Vec::new();
    let mut pending = operands.to_vec();
    while let Some(operand) = pending.pop() {
        if let Some(value) = truth(ctx, operand) {
            parity ^= value;
        } else if let Some(operands) = nested(ctx, ParamOp::BoolXor, operand) {
            pending.extend(operands);
        } else {
            flat.push(operand);
        }
    }
    flat.sort_by(|left, right| order::compare(ctx, *left, *right));
    if parity {
        flat.push(bool_constant(ctx, domain, true));
    }
    Ok(joined(ctx, ParamOp::BoolXor, domain, flat, false))
}

/// `not operand`, which is exclusive-or with `True`.
pub fn not(ctx: &Context, operand: ParamKey) -> Result<ParamKey, ParamError> {
    let one = bool_constant(ctx, BoolDomain::Bool, true);
    xor(ctx, &[operand, one])
}

/// `&` or `|` over values of the one `Bool` domain `domain`: nested ones of
/// the same operator flatten, the dominating constant wins, the identity
/// drops, and the operands sort without repeats.
///
/// An `&` holding an operand and its inversion is `False`. The pin finds no
/// such complement under `|`, so `b | ~b` stays a node.
pub fn lattice(ctx: &Context, op: ParamOp, domain: BoolDomain, operands: &[ParamKey]) -> ParamKey {
    let dominating = op == ParamOp::BitOr;
    let mut flat = Vec::new();
    let mut pending = operands.to_vec();
    while let Some(operand) = pending.pop() {
        match truth(ctx, operand) {
            Some(value) if value == dominating => return bool_constant(ctx, domain, dominating),
            Some(_) => {}
            None => match nested(ctx, op, operand) {
                Some(operands) => pending.extend(operands),
                None => flat.push(operand),
            },
        }
    }
    sort_distinct(ctx, &mut flat);
    let complemented = |operand: &ParamKey| match nested(ctx, ParamOp::BoolXor, *operand) {
        Some([inverted, one]) => {
            truth(ctx, *one) == Some(true)
                && flat.iter().any(|held| order::same(ctx, *held, *inverted))
        }
        _ => false,
    };
    if op == ParamOp::BitAnd && flat.iter().any(complemented) {
        return bool_constant(ctx, domain, false);
    }
    joined(ctx, op, domain, flat, !dominating)
}

/// The conditional `[condition, then, else]`, which stays lazy: only a
/// constant condition selects.
pub fn cond(ctx: &Context, operands: [ParamKey; 3]) -> Result<ParamKey, ParamError> {
    let [condition, then_value, else_value] = operands;
    require_bool(ctx, ParamOp::Cond, condition)?;
    let (then_type, else_type) = (then_value.get(ctx).ty, else_value.get(ctx).ty);
    if !same_kind(ctx, then_type, else_type) {
        return Err(ParamError::TypeMismatch {
            operation: ParamOp::Cond.name().to_string(),
            expected: spelled(ctx, then_type),
            found: spelled(ctx, else_type),
        });
    }
    Ok(match truth(ctx, condition) {
        Some(true) => then_value,
        Some(false) => else_value,
        None => {
            let ty = if order::same_type(ctx, then_type, else_type) {
                then_type
            } else {
                erased(ctx, then_type)
            };
            node(ctx, ty, ParamOp::Cond, operands.to_vec())
        }
    })
}

/// `left and right` (`and`) or `left or right` over two `Bool` values, as
/// upstream folds the operator to `POC::Cond` on `left`: `and` selects `right`
/// when `left` holds and `left` otherwise, `or` the reverse.
///
/// A conditional keeps its operand order, so the right operand is reached only
/// where the left one does not decide.
pub fn short_circuit(
    ctx: &Context,
    and: bool,
    left: ParamKey,
    right: ParamKey,
) -> Result<ParamKey, ParamError> {
    let arms = if and {
        [left, right, left]
    } else {
        [left, left, right]
    };
    cond(ctx, arms)
}

/// A cast between a `Bool`'s storage and the MLIR builtin `i1`, `None` when
/// `operand` is in neither domain of the pair.
///
/// A constant casts to the other domain's constant, a cast of the inverse
/// cast is its operand, and any other operand is one atom. A `Bool` operand
/// casts its storage.
pub fn cast(ctx: &Context, op: ParamOp, operand: ParamKey) -> Result<Option<ParamKey>, ParamError> {
    let i1 = named_types::i1(ctx);
    let storage = domain_type(ctx, BoolDomain::Storage);
    let ty = operand.get(ctx).ty;
    let (operand, to, inverse) = match op {
        ParamOp::CastToBuiltin => {
            let operand = match bool_domain(ctx, ty) {
                Some(BoolDomain::Bool) => image(ctx, BoolDomain::Bool, operand, None)?,
                Some(BoolDomain::Storage) => operand,
                None => return Ok(None),
            };
            (operand, i1, ParamOp::CastFromBuiltin)
        }
        _ if ty == i1 => (operand, storage, ParamOp::CastToBuiltin),
        _ => return Ok(None),
    };
    if let Some(value) = truth(ctx, operand) {
        return Ok(Some(if to == i1 {
            constant(ctx, i1, PayloadValue::Bool(value))
        } else {
            bool_constant(ctx, BoolDomain::Storage, value)
        }));
    }
    Ok(Some(match nested(ctx, inverse, operand) {
        Some([inner]) if inner.get(ctx).ty == to => *inner,
        _ => node(ctx, to, op, vec![operand]),
    }))
}

/// `key`, a value of the `Bool` domain `from`, mapped node by node into the
/// other: a `Bool`'s `_mlir_value` (`struct.extract`), or the `Bool` created
/// from a storage (`struct.create`).
///
/// `&`, `|`, `^`, and a conditional's arms map to the same operator over the
/// images. A `Bool` created from a storage maps to that storage, and a
/// `Bool`'s field to that `Bool`. Any other node is one atom: its field, or
/// the `Bool` created from it, spelled `spelling` when it is the whole
/// storage.
pub fn image(
    ctx: &Context,
    from: BoolDomain,
    key: ParamKey,
    spelling: Option<ParamKey>,
) -> Result<ParamKey, ParamError> {
    let to = from.image();
    if let Some(value) = truth(ctx, key) {
        return Ok(bool_constant(ctx, to, value));
    }
    let mapped = |operand: ParamKey| image(ctx, from, operand, None);
    let whole = |key: ParamKey| bool_domain(ctx, key.get(ctx).ty) == Some(to);
    match &key.get(ctx).node {
        PayloadNode::Op { op, operands } if op.0 == ParamOp::BoolXor => {
            let operands = operands
                .iter()
                .map(|key| mapped(*key))
                .collect::<Result<Vec<_>, _>>();
            xor(ctx, &operands?)
        }
        PayloadNode::Op { op, operands } if matches!(op.0, ParamOp::BitAnd | ParamOp::BitOr) => {
            let operands = operands
                .iter()
                .map(|key| mapped(*key))
                .collect::<Result<Vec<_>, _>>();
            Ok(lattice(ctx, op.0, to, &operands?))
        }
        PayloadNode::Op { op, operands }
            if op.0 == ParamOp::Cond
                && let [condition, then_value, else_value] = operands.as_slice() =>
        {
            cond(
                ctx,
                [*condition, mapped(*then_value)?, mapped(*else_value)?],
            )
        }
        PayloadNode::StructValue { fields, .. }
            if from == BoolDomain::Bool
                && let Some(storage) = one_field(fields)
                && whole(storage) =>
        {
            Ok(storage)
        }
        PayloadNode::Field { base, name }
            if from == BoolDomain::Storage && name == MLIR_VALUE_FIELD && whole(*base) =>
        {
            Ok(*base)
        }
        _ => {
            let ty = domain_type(ctx, to);
            Ok(match from {
                BoolDomain::Bool => read(ctx, ty, key, MLIR_VALUE_FIELD),
                BoolDomain::Storage => {
                    let spelling = spelling
                        .unwrap_or_else(|| apply(ctx, SCALAR_FROM_STORAGE_FUNCTION, vec![key], ty));
                    creation(ctx, ty, key, spelling)
                }
            })
        }
    }
}

/// The truth a closed value of either domain holds.
pub fn truth(ctx: &Context, key: ParamKey) -> Option<bool> {
    key.get(ctx).node.as_constant()?.as_bool()
}

/// `key` as a `Bool`: the one a `!kgen.scalar<bool>` storage creates, any
/// other value as it is.
pub fn as_bool(ctx: &Context, key: ParamKey) -> ParamKey {
    match bool_domain(ctx, key.get(ctx).ty) {
        Some(BoolDomain::Storage) => image(ctx, BoolDomain::Storage, key, None).unwrap_or(key),
        _ => key,
    }
}

/// Whether `key` reads exactly one declared parameter ([`read_binder`]).
pub fn reads_binder(ctx: &Context, key: ParamKey) -> bool {
    read_binder(ctx, key).is_some()
}

/// The declared parameter `key` reads, when it is exactly one: its read, or
/// the `Bool` a storage binder's read creates, which upstream prints as the
/// binder.
pub fn read_binder(ctx: &Context, key: ParamKey) -> Option<&PayloadBinder> {
    let payload = key.get(ctx);
    let read = match &payload.node {
        PayloadNode::StructValue { fields, .. }
            if bool_domain(ctx, payload.ty) == Some(BoolDomain::Bool) =>
        {
            one_field(fields)
                .filter(|held| bool_domain(ctx, held.get(ctx).ty) == Some(BoolDomain::Storage))
        }
        _ => Some(key),
    };
    match &read?.get(ctx).node {
        PayloadNode::DeclRef(binder) => Some(binder),
        _ => None,
    }
}

/// The `Bool` the declared parameter `binder` decides an origin's mutability
/// as: its read, or the `Bool` the storage a `ref` argument's own `mut`
/// parameter holds creates.
///
/// `mojito_types::param_expr::ParamRef::mutability_read` is the check's copy.
pub fn mutability_read(ctx: &Context, binder: &PayloadBinder) -> ParamKey {
    let domain = if is_ref_mutability_binder(&binder.name) {
        BoolDomain::Storage
    } else {
        BoolDomain::Bool
    };
    let ty = domain_type(ctx, domain);
    let node = PayloadNode::DeclRef(binder.clone());
    as_bool(ctx, Uniqued::new(ctx, ParamPayload { ty, node }))
}

/// The constant `value` of `domain`.
pub fn bool_constant(ctx: &Context, domain: BoolDomain, value: bool) -> ParamKey {
    let payload = match domain {
        BoolDomain::Bool => PayloadValue::Bool(value),
        BoolDomain::Storage => PayloadValue::Simd {
            dtype: PayloadDtype(Dtype::Bool),
            lanes: vec![PayloadLane::import(&CtLane::Bool(value))],
        },
    };
    constant(ctx, domain_type(ctx, domain), payload)
}

/// The type of a value of `domain`.
pub fn domain_type(ctx: &Context, domain: BoolDomain) -> TypeHandle {
    match domain {
        BoolDomain::Bool => named_types::bool(ctx),
        BoolDomain::Storage => SimdType::scalar(ctx, Dtype::Bool),
    }
}

/// The one `Bool` domain every operand is in, if any.
pub fn shared_domain(ctx: &Context, operands: &[ParamKey]) -> Option<BoolDomain> {
    let domain = bool_domain(ctx, operands.first()?.get(ctx).ty)?;
    operands
        .iter()
        .all(|operand| bool_domain(ctx, operand.get(ctx).ty) == Some(domain))
        .then_some(domain)
}

/// The operands of `key`, when it is the operator `op`.
pub fn nested(ctx: &Context, op: ParamOp, key: ParamKey) -> Option<&[ParamKey]> {
    match &key.get(ctx).node {
        PayloadNode::Op { op: held, operands } if held.0 == op => Some(operands),
        _ => None,
    }
}

/// The one `Bool` domain every operand of `op` is in, a `Bool`'s where the
/// first is in neither.
fn require_shared_domain(
    ctx: &Context,
    op: ParamOp,
    operands: &[ParamKey],
) -> Result<BoolDomain, ParamError> {
    let domain = operands
        .first()
        .and_then(|first| bool_domain(ctx, first.get(ctx).ty))
        .unwrap_or(BoolDomain::Bool);
    match operands
        .iter()
        .find(|operand| bool_domain(ctx, operand.get(ctx).ty) != Some(domain))
    {
        None => Ok(domain),
        Some(operand) => Err(ParamError::TypeMismatch {
            operation: op.name().to_string(),
            expected: spelled(ctx, domain_type(ctx, domain)),
            found: spelled(ctx, operand.get(ctx).ty),
        }),
    }
}

fn require_bool(ctx: &Context, op: ParamOp, operand: ParamKey) -> Result<(), ParamError> {
    let ty = operand.get(ctx).ty;
    if bool_domain(ctx, ty) == Some(BoolDomain::Bool) {
        return Ok(());
    }
    Err(ParamError::TypeMismatch {
        operation: op.name().to_string(),
        expected: LangItem::Bool.name().to_string(),
        found: spelled(ctx, ty),
    })
}

fn sort_distinct(ctx: &Context, keys: &mut Vec<ParamKey>) {
    keys.sort_by(|left, right| order::compare(ctx, *left, *right));
    keys.dedup_by(|right, left| order::same(ctx, *right, *left));
}

/// `op` over the canonical `operands` of `domain`, the one operand itself,
/// or the constant `identity` for none.
fn joined(
    ctx: &Context,
    op: ParamOp,
    domain: BoolDomain,
    operands: Vec<ParamKey>,
    identity: bool,
) -> ParamKey {
    match operands.as_slice() {
        [] => bool_constant(ctx, domain, identity),
        [operand] => *operand,
        _ => node(ctx, domain_type(ctx, domain), op, operands),
    }
}
