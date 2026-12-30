//! The operators over `Bool`s and their `!kgen.scalar<bool>` storages, the
//! conditional, and the casts to and from a builtin `i1`.
//!
//! One canonical form serves both [`BoolDomain`]s: `Bool`'s builtin operators
//! apply `pop.simd.and`, `or`, and `xor` to the storages and create the
//! `Bool` back, and [`image`] maps a node of one domain into the other.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::{Dtype, is_ref_mutability_binder};
use mojito_ast::lang_items::LangItem;

use super::builtin_cast::BuiltinCast;
use super::comparison::lane_comparison;
use super::domain::{BoolDomain, bool_domain, erased, same_kind, spelled};
use super::error::ParamError;
use super::lane::CtLane;
use super::operator::node;
use super::param_op::ParamOp;
use super::struct_value::{
    SCALAR_FROM_STORAGE_FUNCTION, apply, creation, one_field, read, struct_value,
};
use super::value::{PayloadLane, PayloadValue, constant};
use super::{ParamKey, PayloadBinder, PayloadNode, order};
use crate::kgen::param::attrs::ParamDeclRefAttr;
use crate::kgen::types::SimdType;
use crate::library_names::MLIR_VALUE_FIELD;
use crate::mlir::CmpPredicate;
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
    let domain = require_shared_domain(ctx, ParamOp::BitXor, operands)?;
    let mut parity = false;
    let mut flat = Vec::new();
    let mut pending = operands.to_vec();
    while let Some(operand) = pending.pop() {
        if let Some(value) = truth(ctx, operand) {
            parity ^= value;
        } else if let Some(operands) = nested(ctx, ParamOp::BitXor, operand) {
            pending.extend(operands);
        } else {
            flat.push(operand);
        }
    }
    flat.sort_by(|left, right| order::compare(ctx, *left, *right));
    if parity {
        flat.push(bool_constant(ctx, domain, true));
    }
    Ok(joined(ctx, ParamOp::BitXor, domain, flat, false))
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
    let complemented = |operand: &ParamKey| match nested(ctx, ParamOp::BitXor, *operand) {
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
    let (then_type, else_type) = (then_value.ty(ctx), else_value.ty(ctx));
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
pub fn cast(
    ctx: &Context,
    cast: BuiltinCast,
    operand: ParamKey,
) -> Result<Option<ParamKey>, ParamError> {
    let i1 = named_types::i1(ctx);
    let storage = domain_type(ctx, BoolDomain::Storage);
    let ty = operand.ty(ctx);
    let (operand, to) = match cast {
        BuiltinCast::ToBuiltin => {
            let operand = match bool_domain(ctx, ty) {
                Some(BoolDomain::Bool) => image(ctx, BoolDomain::Bool, operand, None)?,
                Some(BoolDomain::Storage) => operand,
                None => return Ok(None),
            };
            (operand, i1)
        }
        BuiltinCast::FromBuiltin if ty == i1 => (operand, storage),
        BuiltinCast::FromBuiltin => return Ok(None),
    };
    if let Some(value) = truth(ctx, operand) {
        return Ok(Some(if to == i1 {
            constant(ctx, i1, PayloadValue::Bool(value))
        } else {
            bool_constant(ctx, BoolDomain::Storage, value)
        }));
    }
    Ok(Some(
        (cast.inverse().operand(ctx, operand))
            .filter(|inner| inner.ty(ctx) == to)
            .unwrap_or_else(|| cast.node(ctx, operand, to)),
    ))
}

/// `key`, a value of the `Bool` domain `from`, mapped node by node into the
/// other: a `Bool`'s `_mlir_value` (`struct.extract`), or the `Bool` created
/// from a storage (`struct.create`).
///
/// `&`, `|`, `^`, and a conditional's arms map to the same operator over the
/// images. A `Bool` created from a storage maps to that storage, and a
/// `Bool`'s field to that `Bool`. Any other node is one atom: its field, or
/// the `Bool` created from it, spelled `spelling` when it is the whole
/// storage. A lane compare's `!=` is written as one atom too, so it keeps its
/// spelling ([`unequal_lanes`]).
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
    let whole = |key: ParamKey| bool_domain(ctx, key.ty(ctx)) == Some(to);
    let created = |storage: ParamKey| {
        let ty = domain_type(ctx, to);
        apply(ctx, SCALAR_FROM_STORAGE_FUNCTION, vec![storage], ty)
    };
    match key.node(ctx) {
        None if from == BoolDomain::Storage
            && let Some((CmpPredicate::Ne, _, _)) = lane_comparison(ctx, key)
            && let Some((_, [equal, _])) = key.operator(ctx) =>
        {
            unequal_lanes(ctx, *equal, spelling.unwrap_or_else(|| created(key)))
        }
        None if let Some((ParamOp::BitXor, operands)) = key.operator(ctx) => {
            let operands = operands
                .iter()
                .map(|key| mapped(*key))
                .collect::<Result<Vec<_>, _>>();
            xor(ctx, &operands?)
        }
        None if let Some((op @ (ParamOp::BitAnd | ParamOp::BitOr), operands)) =
            key.operator(ctx) =>
        {
            let operands = operands
                .iter()
                .map(|key| mapped(*key))
                .collect::<Result<Vec<_>, _>>();
            Ok(lattice(ctx, op, to, &operands?))
        }
        None if let Some((ParamOp::Cond, [condition, then_value, else_value])) =
            key.operator(ctx) =>
        {
            cond(
                ctx,
                [*condition, mapped(*then_value)?, mapped(*else_value)?],
            )
        }
        Some(PayloadNode::StructValue { fields, .. })
            if from == BoolDomain::Bool
                && let Some(storage) = one_field(fields)
                && whole(storage) =>
        {
            Ok(storage)
        }
        Some(PayloadNode::Field { base, name })
            if from == BoolDomain::Storage && name == MLIR_VALUE_FIELD && whole(*base) =>
        {
            Ok(*base)
        }
        _ => {
            let ty = domain_type(ctx, to);
            Ok(match from {
                BoolDomain::Bool => read(ctx, ty, key, MLIR_VALUE_FIELD),
                BoolDomain::Storage => {
                    let spelling = spelling.unwrap_or_else(|| created(key));
                    creation(ctx, ty, key, spelling)
                }
            })
        }
    }
}

/// The construction the parameter `key` folded from: a struct value's
/// spelling, or that of the `Bool` of a lane compare's `!=`
/// ([`unequal_lanes`]). `None` for any other parameter.
pub fn construction_spelling(ctx: &Context, key: ParamKey) -> Option<ParamKey> {
    let spelled = |key: ParamKey| match key.node(ctx)? {
        PayloadNode::StructValue { spelling, .. } => Some(*spelling),
        _ => None,
    };
    spelled(key).or_else(|| negated(ctx, spelled(negated(ctx, key)?)?))
}

/// Whether `key` is a construction ([`construction_spelling`]). One spelled as a
/// negation (`not v.ne(w)`, held as the `Bool` of an `eq`) is that operator.
pub fn is_construction(ctx: &Context, key: ParamKey) -> bool {
    construction_spelling(ctx, key).is_some_and(|spelling| negated(ctx, spelling).is_none())
}

/// `key` spelled `spelling`, when it is a construction ([`is_construction`]),
/// and any other parameter as it is.
pub fn respelled(ctx: &Context, key: ParamKey, spelling: ParamKey) -> ParamKey {
    if !is_construction(ctx, key) {
        return key;
    }
    if let Some(PayloadNode::StructValue { fields, .. }) = key.node(ctx) {
        return struct_value(ctx, fields, spelling);
    }
    image(ctx, BoolDomain::Bool, key, None)
        .and_then(|storage| image(ctx, BoolDomain::Storage, storage, Some(spelling)))
        .unwrap_or(key)
}

/// The truth a closed value of either domain holds.
pub fn truth(ctx: &Context, key: ParamKey) -> Option<bool> {
    key.value(ctx)?.as_bool()
}

/// `key` as a `Bool`: the one a `!kgen.scalar<bool>` storage creates, any
/// other value as it is.
pub fn as_bool(ctx: &Context, key: ParamKey) -> ParamKey {
    match bool_domain(ctx, key.ty(ctx)) {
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
    let read = match key.node(ctx) {
        Some(PayloadNode::StructValue { fields, .. })
            if bool_domain(ctx, key.ty(ctx)) == Some(BoolDomain::Bool) =>
        {
            one_field(fields)
                .filter(|held| bool_domain(ctx, held.ty(ctx)) == Some(BoolDomain::Storage))
        }
        _ => Some(key),
    };
    read?.decl_ref(ctx)
}

/// The `Bool` the declared parameter `binder` decides an origin's mutability
/// as: its read, or the `Bool` the storage a `ref` argument's own `mut`
/// parameter holds creates.
pub fn mutability_read(ctx: &Context, binder: &PayloadBinder) -> ParamKey {
    let domain = if is_ref_mutability_binder(&binder.name) {
        BoolDomain::Storage
    } else {
        BoolDomain::Bool
    };
    let ty = domain_type(ctx, domain);
    as_bool(ctx, ParamDeclRefAttr::get(ctx, binder.clone(), ty))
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
    let domain = bool_domain(ctx, operands.first()?.ty(ctx))?;
    operands
        .iter()
        .all(|operand| bool_domain(ctx, operand.ty(ctx)) == Some(domain))
        .then_some(domain)
}

/// The operands of `key`, when it is the operator `op`.
pub fn nested(ctx: &Context, op: ParamOp, key: ParamKey) -> Option<&[ParamKey]> {
    key.operator(ctx)
        .filter(|(held, _)| *held == op)
        .map(|(_, operands)| operands)
}

/// What a negation (`not x`, which is `x ^ True`) negates, `None` for any
/// other parameter.
pub fn negated(ctx: &Context, key: ParamKey) -> Option<ParamKey> {
    match nested(ctx, ParamOp::BitXor, key)? {
        [operand, constant] if truth(ctx, *constant) == Some(true) => Some(*operand),
        _ => None,
    }
}

/// The `Bool` spelled `spelling` whose storage is the negation of the lane
/// compare `equal`: `not` the `Bool` created from `equal`. That one is spelled
/// `not spelling`, which it equals, so the negation gives `spelling` back
/// ([`construction_spelling`]). A `spelling` that folded already stands for the
/// construction it folded from.
fn unequal_lanes(
    ctx: &Context,
    equal: ParamKey,
    spelling: ParamKey,
) -> Result<ParamKey, ParamError> {
    let ty = domain_type(ctx, BoolDomain::Bool);
    let spelling = construction_spelling(ctx, spelling).unwrap_or(spelling);
    let equal = creation(ctx, ty, equal, not(ctx, spelling)?);
    not(ctx, equal)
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
        .and_then(|first| bool_domain(ctx, first.ty(ctx)))
        .unwrap_or(BoolDomain::Bool);
    match operands
        .iter()
        .find(|operand| bool_domain(ctx, operand.ty(ctx)) != Some(domain))
    {
        None => Ok(domain),
        Some(operand) => Err(ParamError::TypeMismatch {
            operation: op.name().to_string(),
            expected: spelled(ctx, domain_type(ctx, domain)),
            found: spelled(ctx, operand.ty(ctx)),
        }),
    }
}

fn require_bool(ctx: &Context, op: ParamOp, operand: ParamKey) -> Result<(), ParamError> {
    let ty = operand.ty(ctx);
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
