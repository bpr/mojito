//! The canonicalizing constructor of a parameter operator.
//!
//! [`get`] is upstream's `ParamOperatorAttr::get`: it checks the operands'
//! domains, folds what is constant, and returns the normal form, which may
//! be a constant or one of the operands. [`Uniqued::new`] is the raw
//! builder.
//!
//! `mojito_types::param_expr::ParamContext` holds the check's copy of these
//! rules, over expressions, and a change to one goes in both.
//!
//! The integer operators are here: `+`, `*`, `-`, `<<` by a constant, and a
//! cast fold over the canonical polynomial ([`Polynomial`]), and the rest
//! fold constants. The other operands' operators fold in `ParamContext`
//! alone, and [`get`] and [`rebuild`] answer `None` for them.

use pliron::context::Context;
use pliron::printable::Printable;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_common::literal::IntLiteral;
use mojito_types::ct::MLIR_VALUE_FIELD;
use mojito_types::param_expr::domain::IntDomain;
use mojito_types::param_expr::{ParamError, ParamOp};
use mojito_types::types::{Ty, kgen_simd_ty};

use super::polynomial::{Polynomial, ZeroTerms, int_domain, int_literal_slot};
use super::value::{PayloadValue, float_literal, int_literal};
use super::{ParamKey, ParamPayload, PayloadNode, PayloadOp, export_meta, order, scalar};
use crate::kgen::types::SimdType;
use crate::lit::types::StructType;
use crate::pop::types::{FloatLiteralType, IntLiteralType};
use crate::types::{ExportContext, PayloadTyArg, import_type, isa};

/// The canonical `op` over `operands`, or `None` for operands whose fold is
/// `ParamContext::op`'s alone.
pub fn get(
    ctx: &Context,
    op: ParamOp,
    operands: &[ParamKey],
) -> Result<Option<ParamKey>, ParamError> {
    check_arity(op, operands)?;
    if is_pop_literal_operation(ctx, op, operands) {
        return pop_literal(ctx, op, operands).map(Some);
    }
    match op {
        ParamOp::Add | ParamOp::Mul => ring(ctx, op, operands, ZeroTerms::Drop),
        ParamOp::Sub => difference(ctx, operands),
        ParamOp::Shl => shift(ctx, operands),
        ParamOp::CastToBuiltin | ParamOp::CastFromBuiltin => cast(ctx, op, operands[0]),
        ParamOp::Neg
        | ParamOp::Div
        | ParamOp::FloorDiv
        | ParamOp::Mod
        | ParamOp::Pow
        | ParamOp::Shr
        | ParamOp::BitAnd
        | ParamOp::BitOr
        | ParamOp::BitXor => opaque(ctx, op, operands),
        _ => Ok(None),
    }
}

/// Rebuild `op` over `operands` as the canonical constructors kept it.
///
/// An unfolded call ([`ParamOp::is_unfolded_call`]) stays a node even over
/// constants, and a product by a constant zero keeps a monomial holding a
/// partial atom. Every other operator is [`get`]. A canonical node is a
/// fixed point.
pub fn rebuild(
    ctx: &Context,
    op: ParamOp,
    operands: &[ParamKey],
) -> Result<Option<ParamKey>, ParamError> {
    check_arity(op, operands)?;
    match op {
        _ if is_pop_literal_operation(ctx, op, operands) => {
            pop_literal(ctx, op, operands).map(Some)
        }
        ParamOp::Add | ParamOp::Mul => ring(ctx, op, operands, ZeroTerms::Keep),
        _ if op.is_unfolded_call() => {
            Ok(result_type(ctx, op, operands)?.map(|ty| node(ctx, ty, op, operands.to_vec())))
        }
        _ => get(ctx, op, operands),
    }
}

fn check_arity(op: ParamOp, operands: &[ParamKey]) -> Result<(), ParamError> {
    if op.accepts_arity(operands.len()) {
        Ok(())
    } else {
        Err(ParamError::Arity {
            operation: op.name().to_string(),
            found: operands.len(),
        })
    }
}

fn node(ctx: &Context, ty: TypeHandle, op: ParamOp, operands: Vec<ParamKey>) -> ParamKey {
    let node = PayloadNode::Op {
        op: PayloadOp(op),
        operands,
    };
    Uniqued::new(ctx, ParamPayload { ty, node })
}

fn constant(ctx: &Context, ty: TypeHandle, value: PayloadValue) -> ParamKey {
    let node = PayloadNode::Constant(value);
    Uniqued::new(ctx, ParamPayload { ty, node })
}

/// A type that holds no parameter, in `ctx`.
fn closed_type(ctx: &Context, ty: &Ty) -> TypeHandle {
    import_type(ctx, ty).expect("a closed scalar type has a Pliron type")
}

/// The domain of `key`'s type.
fn domain_of(ctx: &Context, key: ParamKey) -> Option<IntDomain> {
    int_domain(ctx, key.get(ctx).ty)
}

/// `ty` as a diagnostic spells it.
fn spelled(ctx: &Context, ty: TypeHandle) -> String {
    export_meta(ctx, &ExportContext::default(), ty)
        .map_or_else(|_| ty.disp(ctx).to_string(), |meta| meta.to_string())
}

/// The type of a value of a machine domain.
fn machine_type(ctx: &Context, domain: IntDomain) -> TypeHandle {
    closed_type(ctx, &domain.ty().unwrap_or_else(Ty::int))
}

/// The constant of the domain `domain` that `value` reduces to.
fn integer(ctx: &Context, domain: IntDomain, value: &IntLiteral) -> ParamKey {
    let signed = || value.wrapping_signed(64).unwrap_or_default();
    let payload = match domain {
        IntDomain::Int | IntDomain::IntStorage => PayloadValue::Int(signed()),
        IntDomain::Index => PayloadValue::Index(signed()),
        IntDomain::UInt | IntDomain::UIntStorage => {
            PayloadValue::UInt(value.wrapping_unsigned(64).unwrap_or_default())
        }
        IntDomain::Literal => PayloadValue::IntLiteral(value.to_string()),
    };
    let ty = domain.ty().unwrap_or_else(|| Ty::int_literal_of(value));
    constant(ctx, closed_type(ctx, &ty), payload)
}

/// The integer domain `op`'s operands share, after converting literal
/// constants to a machine operand's type; `None` outside the integers.
fn arithmetic_domain(
    ctx: &Context,
    op: ParamOp,
    operands: &[ParamKey],
) -> Result<Option<IntDomain>, ParamError> {
    let Some(domains) = operands
        .iter()
        .map(|operand| domain_of(ctx, *operand))
        .collect::<Option<Vec<_>>>()
    else {
        return Ok(None);
    };
    let Some(machine) = domains
        .iter()
        .copied()
        .find(|domain| *domain != IntDomain::Literal)
    else {
        return Ok(Some(IntDomain::Literal));
    };
    for (operand, domain) in operands.iter().zip(domains) {
        let converts =
            domain == IntDomain::Literal && operand.get(ctx).node.as_constant().is_some();
        if domain != machine && !converts {
            return Err(ParamError::TypeMismatch {
                operation: op.name().to_string(),
                expected: machine.name(),
                found: domain.name(),
            });
        }
    }
    Ok(Some(machine))
}

/// `+` and `*` over one integer domain: a sum of products with collected
/// coefficients.
fn ring(
    ctx: &Context,
    op: ParamOp,
    operands: &[ParamKey],
    zeros: ZeroTerms,
) -> Result<Option<ParamKey>, ParamError> {
    let Some(domain) = arithmetic_domain(ctx, op, operands)? else {
        return Ok(None);
    };
    let polynomial = if op == ParamOp::Add {
        Polynomial::sum(ctx, domain, operands, zeros)?
    } else {
        Polynomial::product(ctx, domain, operands, zeros)?
    };
    Ok(Some(polynomial_node(ctx, &polynomial)))
}

/// `a << k` with a constant in-range `k` is `a * 2**k`.
fn shift(ctx: &Context, operands: &[ParamKey]) -> Result<Option<ParamKey>, ParamError> {
    let [base, amount] = operands else {
        return Ok(None);
    };
    let amount = amount
        .get(ctx)
        .node
        .as_constant()
        .and_then(scalar::integer_value)
        .and_then(|amount| amount.to_i64())
        .filter(|amount| (0..63).contains(amount));
    match (domain_of(ctx, *base), amount) {
        (Some(domain), Some(amount)) if base.get(ctx).node.as_constant().is_none() => {
            let factor = integer(ctx, domain, &IntLiteral::from(1_i64 << amount));
            ring(ctx, ParamOp::Mul, &[*base, factor], ZeroTerms::Drop)
        }
        _ => opaque(ctx, ParamOp::Shl, operands),
    }
}

/// `a - b` over one integer domain, the sum `a + (-1) * b`.
fn difference(ctx: &Context, operands: &[ParamKey]) -> Result<Option<ParamKey>, ParamError> {
    let Some(domain) = arithmetic_domain(ctx, ParamOp::Add, operands)? else {
        return Ok(None);
    };
    let [left, right] = operands else {
        return Ok(None);
    };
    let minus_one = integer(ctx, domain, &IntLiteral::from(-1_i64));
    ring(ctx, ParamOp::Mul, &[minus_one, *right], ZeroTerms::Drop)?.map_or(Ok(None), |negated| {
        ring(ctx, ParamOp::Add, &[*left, negated], ZeroTerms::Drop)
    })
}

/// A cast between `Int`'s `!kgen.scalar<index>` storage and `index` over
/// the canonical polynomial: each coefficient is kept and each atom maps to
/// its cast, a cast of the inverse cast being its operand. An `Int` operand
/// casts its storage, and a symbolic `IntLiteral` one casts from the
/// literal domain.
fn cast(ctx: &Context, op: ParamOp, operand: ParamKey) -> Result<Option<ParamKey>, ParamError> {
    if let Some(cast) = ui8_cast(ctx, op, operand) {
        return Ok(Some(cast));
    }
    let Some(held) = domain_of(ctx, operand) else {
        return Ok(None);
    };
    let closed = operand.get(ctx).node.as_constant();
    let (from, to, inverse) = if op == ParamOp::CastToBuiltin {
        let from = if held == IntDomain::Literal && closed.is_none() {
            IntDomain::Literal
        } else {
            IntDomain::IntStorage
        };
        (from, IntDomain::Index, ParamOp::CastFromBuiltin)
    } else {
        (
            IntDomain::Index,
            IntDomain::IntStorage,
            ParamOp::CastToBuiltin,
        )
    };
    let operand = match (closed, held) {
        (Some(PayloadValue::IntLiteral(digits)), _) if from == IntDomain::IntStorage => {
            let value =
                int_literal(digits).map_err(|error| ParamError::Unsupported(error.to_string()))?;
            integer(ctx, from, &value)
        }
        (_, IntDomain::Int) if from == IntDomain::IntStorage => extract(ctx, held, from, operand)?,
        _ => operand,
    };
    if domain_of(ctx, operand) != Some(from) {
        return Err(ParamError::TypeMismatch {
            operation: op.name().to_string(),
            expected: from.name(),
            found: spelled(ctx, operand.get(ctx).ty),
        });
    }
    let ty = machine_type(ctx, to);
    map_polynomial(ctx, from, to, operand, |atom| {
        cast_operand(ctx, inverse, atom)
            .filter(|cast| domain_of(ctx, *cast) == Some(to))
            .unwrap_or_else(|| node(ctx, ty, op, vec![atom]))
    })
    .map(Some)
}

/// A cast between a `UInt8`'s `!kgen.scalar<ui8>` storage and the MLIR
/// builtin `ui8`: a constant retypes, and a cast of the inverse cast is its
/// operand. `None` when `operand` is in neither domain of the pair.
fn ui8_cast(ctx: &Context, op: ParamOp, operand: ParamKey) -> Option<ParamKey> {
    let ui8 = closed_type(ctx, &Ty::ui8());
    let storage = closed_type(ctx, &kgen_simd_ty(Dtype::UInt8, 1));
    let payload = operand.get(ctx);
    let (to, inverse) = match op {
        ParamOp::CastToBuiltin if payload.ty == storage => (ui8, ParamOp::CastFromBuiltin),
        ParamOp::CastFromBuiltin if payload.ty == ui8 => (storage, ParamOp::CastToBuiltin),
        _ => return None,
    };
    if let Some(value) = payload.node.as_constant() {
        return Some(constant(ctx, to, value.clone()));
    }
    Some(
        cast_operand(ctx, inverse, operand)
            .filter(|cast| cast.get(ctx).ty == to)
            .unwrap_or_else(|| node(ctx, to, op, vec![operand])),
    )
}

/// What `key` casts, when it is the cast `op`.
fn cast_operand(ctx: &Context, op: ParamOp, key: ParamKey) -> Option<ParamKey> {
    match &key.get(ctx).node {
        PayloadNode::Op { op: held, operands } if held.0 == op => operands.first().copied(),
        _ => None,
    }
}

/// `operand`, of the domain `from`, mapped term by term into `to`: each
/// coefficient kept, each atom replaced by `image(atom)`. A cast or a
/// scalar's `struct.extract` is a ring isomorphism, so the image of a
/// canonical polynomial is canonical.
fn map_polynomial(
    ctx: &Context,
    from: IntDomain,
    to: IntDomain,
    operand: ParamKey,
    image: impl Fn(ParamKey) -> ParamKey,
) -> Result<ParamKey, ParamError> {
    let mut mapped = Polynomial::zero(ctx, to);
    for (monomial, coefficient) in &Polynomial::of(ctx, from, operand, ZeroTerms::Drop)?.terms {
        let mut term = Polynomial::constant(ctx, to, coefficient);
        for atom in monomial {
            term = term.mul(&Polynomial::of(ctx, to, image(*atom), ZeroTerms::Drop)?)?;
        }
        mapped.add(&term);
    }
    Ok(polynomial_node(ctx, &mapped))
}

/// A scalar's `_mlir_value` (`struct.extract`) over the canonical
/// polynomial of `base`: each atom's storage is its field, and a scalar
/// created from a storage gives that storage.
fn extract(
    ctx: &Context,
    scalar: IntDomain,
    storage: IntDomain,
    base: ParamKey,
) -> Result<ParamKey, ParamError> {
    let ty = machine_type(ctx, storage);
    map_polynomial(ctx, scalar, storage, base, |atom| {
        created_from(ctx, atom)
            .filter(|field| domain_of(ctx, *field) == Some(storage))
            .unwrap_or_else(|| {
                let node = PayloadNode::Field {
                    base: atom,
                    name: MLIR_VALUE_FIELD.to_string(),
                };
                Uniqued::new(ctx, ParamPayload { ty, node })
            })
    })
}

/// The storage a scalar's struct value was created from.
fn created_from(ctx: &Context, key: ParamKey) -> Option<ParamKey> {
    match &key.get(ctx).node {
        PayloadNode::StructValue { fields, .. } => match fields.as_slice() {
            [field] if field.name == MLIR_VALUE_FIELD => Some(field.value),
            _ => None,
        },
        _ => None,
    }
}

fn polynomial_node(ctx: &Context, polynomial: &Polynomial) -> ParamKey {
    let domain = polynomial.domain;
    let mut terms = Vec::new();
    let mut last = None;
    for (monomial, coefficient) in &polynomial.terms {
        if monomial.is_empty() {
            last = Some(integer(ctx, domain, coefficient));
            continue;
        }
        let mut factors = Vec::with_capacity(monomial.len() + 1);
        if *coefficient != IntLiteral::from(1_i64) {
            factors.push(integer(ctx, domain, coefficient));
        }
        factors.extend(monomial);
        terms.push(joined(ctx, domain, ParamOp::Mul, factors));
    }
    terms.extend(last);
    if terms.is_empty() {
        return integer(ctx, domain, &IntLiteral::from(0_i64));
    }
    joined(ctx, domain, ParamOp::Add, terms)
}

/// `op` over the canonical `operands` of `domain`, or the one operand
/// itself. A machine domain has one type; a literal's is
/// [`literal_type`]'s.
fn joined(ctx: &Context, domain: IntDomain, op: ParamOp, operands: Vec<ParamKey>) -> ParamKey {
    if let [operand] = operands.as_slice() {
        return *operand;
    }
    let ty = domain.ty().map_or_else(
        || literal_type(ctx, op, &operands),
        |ty| closed_type(ctx, &ty),
    );
    node(ctx, ty, op, operands)
}

/// The type of a literal-domain node `op` over `operands`: the
/// `IntLiteral` whose slot is the node's `!pop.int_literal` image, the
/// operands' slots joined left to right by `#pop<int_literal_bin<…>>`.
fn literal_type(ctx: &Context, op: ParamOp, operands: &[ParamKey]) -> TypeHandle {
    let slot = |operand: &ParamKey| {
        let payload = operand.get(ctx);
        match payload.node.as_constant() {
            Some(PayloadValue::IntLiteral(digits)) => Some(constant(
                ctx,
                IntLiteralType::get(ctx).into(),
                PayloadValue::PopIntLiteral(digits.clone()),
            )),
            _ => int_literal_slot(ctx, payload.ty),
        }
    };
    operands
        .iter()
        .map(slot)
        .collect::<Option<Vec<_>>>()
        .and_then(|slots| {
            slots
                .into_iter()
                .map(Some)
                .reduce(|joined, slot| pop_literal(ctx, op, &[joined?, slot?]).ok())
                .flatten()
        })
        .map_or_else(
            || closed_type(ctx, &Ty::int()),
            |image| {
                let symbol = LangItem::IntLiteral.linked().to_string();
                StructType::get(ctx, symbol, vec![PayloadTyArg::Val(image)]).into()
            },
        )
}

/// Whether `op` applies to `!pop.int_literal` or `!pop.float_literal`
/// operands, a `#pop<…_literal_bin>` or `…_cmp` attribute.
fn is_pop_literal_operation(ctx: &Context, op: ParamOp, operands: &[ParamKey]) -> bool {
    op.infix().is_some()
        && operands.first().is_some_and(|operand| {
            let ty = operand.get(ctx).ty;
            isa::<IntLiteralType>(ctx, ty) || isa::<FloatLiteralType>(ctx, ty)
        })
}

/// A `#pop<int_literal_bin>`, `#pop<float_literal_bin>`, or `…_cmp`
/// attribute: an arithmetic operator or a comparison over two literal
/// attributes of one type, folded exactly once both are constant. A closed
/// operator whose fold fails (a zero divisor) stays a node, and so does one
/// whose fold leaves the operands' kind (an integer power with a negative
/// exponent).
fn pop_literal(ctx: &Context, op: ParamOp, operands: &[ParamKey]) -> Result<ParamKey, ParamError> {
    let literal = operands[0].get(ctx).ty;
    if let Some(other) = operands
        .iter()
        .find(|operand| operand.get(ctx).ty != literal)
    {
        return Err(ParamError::TypeMismatch {
            operation: op.name().to_string(),
            expected: spelled(ctx, literal),
            found: spelled(ctx, other.get(ctx).ty),
        });
    }
    let float = isa::<FloatLiteralType>(ctx, literal);
    let compares = matches!(op, ParamOp::Eq | ParamOp::Lt | ParamOp::Le);
    let accepted = match op {
        ParamOp::Add | ParamOp::Sub | ParamOp::Mul | ParamOp::FloorDiv => true,
        ParamOp::Div => float,
        ParamOp::Mod
        | ParamOp::Pow
        | ParamOp::Shl
        | ParamOp::Shr
        | ParamOp::BitAnd
        | ParamOp::BitXor
        | ParamOp::BitOr => !float,
        _ => compares,
    };
    let (true, [left, right], Some(infix)) = (accepted, operands, op.infix()) else {
        return Err(ParamError::Unsupported(format!(
            "'{}' is not an operator of '{}'",
            op.name(),
            spelled(ctx, literal)
        )));
    };
    let ty = if compares {
        closed_type(ctx, &Ty::bool())
    } else {
        literal
    };
    if let (Some(left), Some(right)) = (
        left.get(ctx).node.as_constant(),
        right.get(ctx).node.as_constant(),
    ) && let Ok(value) = scalar::fold_infix(infix, left, right)
        && type_of(ctx, &value) == Some(ty)
    {
        return Ok(constant(ctx, ty, value));
    }
    Ok(node(ctx, ty, op, operands.to_vec()))
}

/// An integer operator with no algebra: folded when every operand is
/// constant and the fold succeeds, and otherwise the node. A closed operator
/// whose fold fails (a division by zero) stays a node too, so an untaken
/// branch retains it unevaluated.
fn opaque(
    ctx: &Context,
    op: ParamOp,
    operands: &[ParamKey],
) -> Result<Option<ParamKey>, ParamError> {
    let Some(ty) = result_type(ctx, op, operands)? else {
        return Ok(None);
    };
    if let Some(constants) = operands
        .iter()
        .map(|operand| operand.get(ctx).node.as_constant())
        .collect::<Option<Vec<_>>>()
        && let Ok(value) = fold(op, &constants)
        && let Some(held) = type_of(ctx, &value)
    {
        // A `pop` op over `!kgen.simd` storage yields that storage.
        let ty = if isa::<SimdType>(ctx, ty) { ty } else { held };
        return Ok(Some(constant(ctx, ty, value)));
    }
    Ok(Some(node(ctx, ty, op, operands.to_vec())))
}

/// The type of an operator with no algebra over these integers, `None` when
/// one of them is no integer.
fn result_type(
    ctx: &Context,
    op: ParamOp,
    operands: &[ParamKey],
) -> Result<Option<TypeHandle>, ParamError> {
    let Some(domains) = operands
        .iter()
        .map(|operand| domain_of(ctx, *operand))
        .collect::<Option<Vec<_>>>()
    else {
        return Ok(None);
    };
    let types = operands
        .iter()
        .map(|operand| operand.get(ctx).ty)
        .collect::<Vec<_>>();
    let mismatch = |expected: String, found: TypeHandle| ParamError::TypeMismatch {
        operation: op.name().to_string(),
        expected,
        found: spelled(ctx, found),
    };
    let stored = matches!(domains[0], IntDomain::IntStorage | IntDomain::UIntStorage);
    if stored && !op.is_lane_arithmetic() {
        return Err(mismatch(
            "a scalar compile-time value".to_string(),
            types[0],
        ));
    }
    // A literal constant beside a machine operand takes the machine type.
    let machine = types
        .iter()
        .zip(&domains)
        .find(|(_, domain)| **domain != IntDomain::Literal)
        .map_or(types[0], |(ty, _)| *ty);
    for ((operand, ty), domain) in operands.iter().zip(&types).zip(&domains) {
        let converts =
            *domain == IntDomain::Literal && operand.get(ctx).node.as_constant().is_some();
        if !converts && !order::same_type(ctx, *ty, machine) {
            return Err(mismatch(spelled(ctx, types[0]), *ty));
        }
    }
    Ok(Some(machine))
}

/// Fold `op` over constant integers, left to right.
fn fold(op: ParamOp, operands: &[&PayloadValue]) -> Result<PayloadValue, ParamError> {
    match (op, op.infix(), operands) {
        (ParamOp::Neg, _, [operand]) => scalar::fold_neg(operand),
        (_, Some(infix), [first, rest @ ..]) if !rest.is_empty() => {
            rest.iter().try_fold((*first).clone(), |left, right| {
                scalar::fold_infix(infix, &left, right)
            })
        }
        _ => Err(ParamError::Arity {
            operation: op.name().to_string(),
            found: operands.len(),
        }),
    }
}

/// The type of a value [`scalar`] folds to, `None` for any other.
fn type_of(ctx: &Context, value: &PayloadValue) -> Option<TypeHandle> {
    Some(match value {
        PayloadValue::PopIntLiteral(_) => IntLiteralType::get(ctx).into(),
        PayloadValue::PopFloatLiteral(_) => FloatLiteralType::get(ctx).into(),
        PayloadValue::Int(_) => closed_type(ctx, &Ty::int()),
        PayloadValue::UInt(_) => closed_type(ctx, &Ty::uint()),
        PayloadValue::Index(_) => closed_type(ctx, &Ty::index()),
        PayloadValue::Bool(_) => closed_type(ctx, &Ty::bool()),
        PayloadValue::IntLiteral(digits) => {
            closed_type(ctx, &Ty::int_literal_of(&int_literal(digits).ok()?))
        }
        PayloadValue::FloatLiteral(text) => {
            closed_type(ctx, &Ty::float_literal_of(&float_literal(text).ok()?))
        }
        _ => return None,
    })
}
