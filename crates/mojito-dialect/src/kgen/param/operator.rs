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
//! fold constants. [`boolean`], [`comparison`], [`literal`], [`dtype`],
//! [`string`], [`target`], [`memory`], and [`list`] hold the others' rules.

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use mojito_ast::ast::{Dtype, InfixOp};
use mojito_ast::lang_items::LangItem;
use mojito_common::literal::IntLiteral;
use mojito_types::param_expr::domain::IntDomain;
use mojito_types::param_expr::{ParamError, ParamOp};

use super::domain::{
    int_domain, int_literal_slot, is_list_of, is_numeric_literal, is_scalar, is_type_list,
    named_type, spelled, storage, value_type,
};
use super::literal::{literal_at, literal_convert};
use super::polynomial::{Polynomial, ZeroTerms};
use super::struct_value::extract;
use super::value::{PayloadValue, constant, constant_of, int_literal, type_of, typed_constant};
use super::{
    ParamKey, ParamPayload, PayloadNode, PayloadOp, boolean, comparison, dtype, list, literal,
    memory, order, scalar, string, target,
};
use crate::kgen::types::SimdType;
use crate::lit::types::StructType;
use crate::mojito::IndexType;
use crate::named_types;
use crate::pop::types::{FloatLiteralType, IntLiteralType};
use crate::types::{PayloadTyArg, isa};

/// The canonical `op` over `operands`.
pub fn get(ctx: &Context, op: ParamOp, operands: &[ParamKey]) -> Result<ParamKey, ParamError> {
    check_arity(op, operands)?;
    if is_pop_literal_operation(ctx, op, operands) {
        return pop_literal(ctx, op, operands);
    }
    match (op, operands) {
        (ParamOp::BoolAnd | ParamOp::BoolOr, _) => boolean::connective(ctx, op, operands),
        (ParamOp::BoolXor, _) => boolean::xor(ctx, operands),
        (ParamOp::Cond, [condition, then_value, else_value]) => {
            boolean::cond(ctx, [*condition, *then_value, *else_value])
        }
        (ParamOp::Eq | ParamOp::Lt | ParamOp::Le, [left, right]) => {
            comparison::comparison(ctx, op, *left, *right)
        }
        (
            ParamOp::SimdCmpEq | ParamOp::SimdCmpNe | ParamOp::SimdCmpLt | ParamOp::SimdCmpLe,
            [left, right],
        ) => comparison::lane_compare(ctx, op, *left, *right),
        (ParamOp::SimdReduceAnd | ParamOp::SimdReduceOr, [mask]) => {
            comparison::reduction(ctx, op, *mask)
        }
        (ParamOp::CastToBuiltin | ParamOp::CastFromBuiltin, [operand]) => cast(ctx, op, *operand),
        (ParamOp::IntLiteralConvert | ParamOp::FloatLiteralConvert, [result, literal]) => {
            literal_convert(ctx, op, *result, *literal)
        }
        (
            ParamOp::Add
            | ParamOp::Mul
            | ParamOp::Sub
            | ParamOp::Neg
            | ParamOp::Div
            | ParamOp::FloorDiv
            | ParamOp::Mod
            | ParamOp::Pow
            | ParamOp::Shl
            | ParamOp::Shr
            | ParamOp::BitAnd
            | ParamOp::BitOr
            | ParamOp::BitXor,
            _,
        ) => arithmetic(ctx, op, operands),
        (ParamOp::DtypeToUi8 | ParamOp::DtypeFromUi8, [operand]) => {
            dtype::dtype_conversion(ctx, op, *operand)
        }
        (ParamOp::StringSize | ParamOp::StringAddress, [string]) => {
            string::string_read(ctx, op, *string)
        }
        (ParamOp::StringConcat | ParamOp::DataToStr, [left, right]) => {
            string::joined_text(ctx, op, *left, *right)
        }
        (ParamOp::SimdSplat | ParamOp::Cast, [result, value]) => {
            literal::lane_op(ctx, op, *result, *value)
        }
        (ParamOp::Rebind, [result, operand]) => rebind(ctx, *result, *operand),
        (ParamOp::TargetGetField | ParamOp::TargetHasFeature, [target, name]) => {
            target::target_read(ctx, op, *target, *name)
        }
        (ParamOp::GetEnv, [result, name]) => target::get_env(ctx, *result, *name),
        (ParamOp::StoreToMem, [operand]) => memory::store_to_mem(ctx, *operand),
        (ParamOp::LoadFromMem, [reference]) => memory::load_from_mem(ctx, *reference),
        (ParamOp::VariadicToArray, [element, list]) => {
            list::variadic_to_array(ctx, *element, *list)
        }
        (
            ParamOp::IntToFloatLiteral
            | ParamOp::FloatToIntLiteral
            | ParamOp::FloatLiteralIsNan
            | ParamOp::FloatLiteralIsNegZero
            | ParamOp::FloatLiteralIsNormal,
            [literal],
        ) => literal::literal_attribute(ctx, op, *literal),
        _ => Err(arity(op, operands)),
    }
}

/// `left op right` of a source operator.
///
/// The swapped and negated comparisons lower to the primitive set here, so no
/// operator of [`ParamOp`] is a `!=`, a `>`, or a `>=`.
pub fn infix(
    ctx: &Context,
    op: InfixOp,
    left: ParamKey,
    right: ParamKey,
) -> Result<ParamKey, ParamError> {
    let op = match op {
        InfixOp::Add => ParamOp::Add,
        InfixOp::Sub => ParamOp::Sub,
        InfixOp::Mul => ParamOp::Mul,
        InfixOp::Div => ParamOp::Div,
        InfixOp::FloorDiv => ParamOp::FloorDiv,
        InfixOp::Mod => ParamOp::Mod,
        InfixOp::Pow => ParamOp::Pow,
        InfixOp::Shl => ParamOp::Shl,
        InfixOp::Shr => ParamOp::Shr,
        InfixOp::BitAnd => ParamOp::BitAnd,
        InfixOp::BitOr => ParamOp::BitOr,
        InfixOp::BitXor => ParamOp::BitXor,
        InfixOp::Eq => ParamOp::Eq,
        InfixOp::Ne => return boolean::not(ctx, get(ctx, ParamOp::Eq, &[left, right])?),
        InfixOp::Lt => ParamOp::Lt,
        InfixOp::Le => ParamOp::Le,
        InfixOp::Gt => return get(ctx, ParamOp::Lt, &[right, left]),
        InfixOp::Ge => return get(ctx, ParamOp::Le, &[right, left]),
        InfixOp::And => ParamOp::BoolAnd,
        InfixOp::Or => ParamOp::BoolOr,
        InfixOp::MatMul | InfixOp::In | InfixOp::NotIn | InfixOp::Is | InfixOp::IsNot => {
            return Err(ParamError::Unsupported(
                "unsupported dependent parameter expression".to_string(),
            ));
        }
    };
    get(ctx, op, &[left, right])
}

/// Rebuild `op` over `operands` as the canonical constructors kept it.
///
/// An unfolded call ([`ParamOp::is_unfolded_call`]) stays a node even over
/// constants, and a product by a constant zero keeps a monomial holding a
/// partial atom. Every other operator is [`get`]. A canonical node is a
/// fixed point.
pub fn rebuild(ctx: &Context, op: ParamOp, operands: &[ParamKey]) -> Result<ParamKey, ParamError> {
    check_arity(op, operands)?;
    match op {
        _ if is_pop_literal_operation(ctx, op, operands) => pop_literal(ctx, op, operands),
        ParamOp::Add | ParamOp::Mul => ring(ctx, op, operands, ZeroTerms::Keep),
        _ if op.is_unfolded_call() => {
            let ty = result_type(ctx, op, operands)?;
            Ok(node(ctx, ty, op, operands.to_vec()))
        }
        _ => get(ctx, op, operands),
    }
}

/// The constant a closed parameter is.
///
/// An operator over closed parameters is folded, one [`rebuild`] kept
/// unfolded among them. `None` for any other
/// parameter, and for an operator with no value (a division by zero).
pub fn closed_value(ctx: &Context, key: ParamKey) -> Option<ParamKey> {
    match &key.get(ctx).node {
        PayloadNode::Constant(_) => Some(key),
        PayloadNode::Op { op, operands } => {
            let operands = operands
                .iter()
                .map(|operand| closed_value(ctx, *operand))
                .collect::<Option<Vec<_>>>()?;
            get(ctx, op.0, &operands)
                .ok()
                .filter(|folded| folded.get(ctx).node.as_constant().is_some())
        }
        _ => None,
    }
}

/// The arithmetic operator `op`: over one integer domain the canonical
/// polynomial where it has an algebra, over one `Bool` domain the lattice,
/// and otherwise [`opaque`].
pub(super) fn arithmetic(
    ctx: &Context,
    op: ParamOp,
    operands: &[ParamKey],
) -> Result<ParamKey, ParamError> {
    match (op, operands) {
        (ParamOp::Add | ParamOp::Mul, _) => ring(ctx, op, operands, ZeroTerms::Drop),
        (ParamOp::Sub, [left, right]) => difference(ctx, *left, *right),
        (ParamOp::Shl, [base, amount]) => shift(ctx, *base, *amount),
        (ParamOp::BitAnd | ParamOp::BitOr | ParamOp::BitXor, _) => {
            match boolean::shared_domain(ctx, operands) {
                Some(_) if op == ParamOp::BitXor => boolean::xor(ctx, operands),
                Some(domain) => Ok(boolean::lattice(ctx, op, domain, operands)),
                None => opaque(ctx, op, operands),
            }
        }
        _ => opaque(ctx, op, operands),
    }
}

/// The unfolded node `op` over `operands`.
pub(super) fn node(
    ctx: &Context,
    ty: TypeHandle,
    op: ParamOp,
    operands: Vec<ParamKey>,
) -> ParamKey {
    let node = PayloadNode::Op {
        op: PayloadOp(op),
        operands,
    };
    Uniqued::new(ctx, ParamPayload { ty, node })
}

/// The type of a value of `domain`. The literal domain has no one type, each
/// of its values being of an `IntLiteral` of its own.
pub(super) fn domain_type(ctx: &Context, domain: IntDomain) -> Option<TypeHandle> {
    match domain {
        IntDomain::Int => Some(named_types::int(ctx)),
        IntDomain::UInt => Some(named_types::uint(ctx)),
        IntDomain::IntStorage => Some(SimdType::scalar(ctx, Dtype::Int)),
        IntDomain::UIntStorage => Some(SimdType::scalar(ctx, Dtype::UInt)),
        IntDomain::Index => Some(IndexType::get(ctx).into()),
        IntDomain::Literal => None,
    }
}

/// The type of a value of a machine domain.
pub(super) fn machine_type(ctx: &Context, domain: IntDomain) -> TypeHandle {
    domain_type(ctx, domain).unwrap_or_else(|| named_types::int(ctx))
}

/// `domain` as a diagnostic names it.
pub(super) fn domain_name(ctx: &Context, domain: IntDomain) -> String {
    domain_type(ctx, domain).map_or_else(
        || LangItem::IntLiteral.linked().to_string(),
        |ty| spelled(ctx, ty),
    )
}

/// The integer domain `op`'s operands share, after converting literal
/// constants to a machine operand's type; `None` outside the integers.
pub(super) fn arithmetic_domain(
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
                expected: domain_name(ctx, machine),
                found: domain_name(ctx, domain),
            });
        }
    }
    Ok(Some(machine))
}

/// `operand`, of the domain `from`, mapped term by term into `to`: each
/// coefficient kept, each atom replaced by `image(atom)`. A cast or a
/// scalar's `struct.extract` is a ring isomorphism, so the image of a
/// canonical polynomial is canonical.
pub(super) fn map_polynomial(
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

/// The canonical node of `polynomial`.
pub(super) fn polynomial_node(ctx: &Context, polynomial: &Polynomial) -> ParamKey {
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

/// The first operand of `key`, when it is the operator `op`.
pub(super) fn cast_operand(ctx: &Context, op: ParamOp, key: ParamKey) -> Option<ParamKey> {
    match &key.get(ctx).node {
        PayloadNode::Op { op: held, operands } if held.0 == op => operands.first().copied(),
        _ => None,
    }
}

fn arity(op: ParamOp, operands: &[ParamKey]) -> ParamError {
    ParamError::Arity {
        operation: op.name().to_string(),
        found: operands.len(),
    }
}

fn check_arity(op: ParamOp, operands: &[ParamKey]) -> Result<(), ParamError> {
    if op.accepts_arity(operands.len()) {
        Ok(())
    } else {
        Err(arity(op, operands))
    }
}

/// The domain of `key`'s type.
fn domain_of(ctx: &Context, key: ParamKey) -> Option<IntDomain> {
    int_domain(ctx, key.get(ctx).ty)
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
    let ty = domain_type(ctx, domain).unwrap_or_else(|| named_types::int_literal(ctx, value));
    constant(ctx, ty, payload)
}

/// `+` and `*`: over one integer domain a sum of products with collected
/// coefficients.
fn ring(
    ctx: &Context,
    op: ParamOp,
    operands: &[ParamKey],
    zeros: ZeroTerms,
) -> Result<ParamKey, ParamError> {
    let Some(domain) = arithmetic_domain(ctx, op, operands)? else {
        return opaque(ctx, op, operands);
    };
    let polynomial = if op == ParamOp::Add {
        Polynomial::sum(ctx, domain, operands, zeros)?
    } else {
        Polynomial::product(ctx, domain, operands, zeros)?
    };
    Ok(polynomial_node(ctx, &polynomial))
}

/// `a << k` over an integer domain with a constant in-range `k` is
/// `a * 2**k`.
fn shift(ctx: &Context, base: ParamKey, amount: ParamKey) -> Result<ParamKey, ParamError> {
    let bits = amount
        .get(ctx)
        .node
        .as_constant()
        .and_then(scalar::integer_value)
        .and_then(|bits| bits.to_i64())
        .filter(|bits| (0..63).contains(bits));
    match (domain_of(ctx, base), bits) {
        (Some(domain), Some(bits)) if base.get(ctx).node.as_constant().is_none() => {
            let factor = integer(ctx, domain, &IntLiteral::from(1_i64 << bits));
            ring(ctx, ParamOp::Mul, &[base, factor], ZeroTerms::Drop)
        }
        _ => opaque(ctx, ParamOp::Shl, &[base, amount]),
    }
}

/// `a - b`: over one integer domain the sum `a + (-1) * b`.
fn difference(ctx: &Context, left: ParamKey, right: ParamKey) -> Result<ParamKey, ParamError> {
    let Some(domain) = arithmetic_domain(ctx, ParamOp::Add, &[left, right])? else {
        return opaque(ctx, ParamOp::Sub, &[left, right]);
    };
    let minus_one = integer(ctx, domain, &IntLiteral::from(-1_i64));
    let negated = ring(ctx, ParamOp::Mul, &[minus_one, right], ZeroTerms::Drop)?;
    ring(ctx, ParamOp::Add, &[left, negated], ZeroTerms::Drop)
}

/// A cast between a storage and the MLIR builtin type it holds.
///
/// Between `Int`'s `!kgen.scalar<index>` and `index` it maps the canonical
/// polynomial: each coefficient is kept and each atom maps to its cast, a
/// cast of the inverse cast being its operand. An `Int` operand casts its
/// storage, and a symbolic `IntLiteral` one casts from the literal domain.
/// [`boolean::cast`] and [`ui8_cast`] are the other pairs.
fn cast(ctx: &Context, op: ParamOp, operand: ParamKey) -> Result<ParamKey, ParamError> {
    if let Some(cast) = boolean::cast(ctx, op, operand)? {
        return Ok(cast);
    }
    if let Some(cast) = ui8_cast(ctx, op, operand)? {
        return Ok(cast);
    }
    let held = domain_of(ctx, operand);
    let closed = operand.get(ctx).node.as_constant();
    let (from, to, inverse) = if op == ParamOp::CastToBuiltin {
        let from = if held == Some(IntDomain::Literal) && closed.is_none() {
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
        (_, Some(scalar @ IntDomain::Int)) if from == IntDomain::IntStorage => {
            extract(ctx, scalar, operand)?
        }
        _ => operand,
    };
    if domain_of(ctx, operand) != Some(from) {
        return Err(ParamError::TypeMismatch {
            operation: op.name().to_string(),
            expected: domain_name(ctx, from),
            found: spelled(ctx, operand.get(ctx).ty),
        });
    }
    let ty = machine_type(ctx, to);
    map_polynomial(ctx, from, to, operand, |atom| {
        cast_operand(ctx, inverse, atom)
            .filter(|cast| domain_of(ctx, *cast) == Some(to))
            .unwrap_or_else(|| node(ctx, ty, op, vec![atom]))
    })
}

/// A cast between a `UInt8`'s `!kgen.scalar<ui8>` storage and the MLIR
/// builtin `ui8`: a constant retypes, and a cast of the inverse cast is its
/// operand. `None` when `operand` is in neither domain of the pair.
fn ui8_cast(ctx: &Context, op: ParamOp, operand: ParamKey) -> Result<Option<ParamKey>, ParamError> {
    let ui8 = named_types::ui8(ctx);
    let storage = SimdType::scalar(ctx, Dtype::UInt8);
    let payload = operand.get(ctx);
    let (to, inverse) = match op {
        ParamOp::CastToBuiltin if payload.ty == storage => (ui8, ParamOp::CastFromBuiltin),
        ParamOp::CastFromBuiltin if payload.ty == ui8 => (storage, ParamOp::CastToBuiltin),
        _ => return Ok(None),
    };
    if let Some(value) = payload.node.as_constant() {
        return typed_constant(ctx, value.clone(), to).map(Some);
    }
    Ok(Some(
        cast_operand(ctx, inverse, operand)
            .filter(|cast| cast.get(ctx).ty == to)
            .unwrap_or_else(|| node(ctx, to, op, vec![operand])),
    ))
}

/// `kgen.rebind` of `operand` to the type `result` names: the operand once it
/// is a value of that type, as upstream's `simplifyRebind` folds it, and
/// otherwise the node at that type. A closed mismatch stays a node too, for
/// the instance closing it to judge.
fn rebind(ctx: &Context, result: ParamKey, operand: ParamKey) -> Result<ParamKey, ParamError> {
    let ty = value_type(ctx, named_type(ctx, ParamOp::Rebind, result)?);
    let payload = operand.get(ctx);
    // A closed list of types is a list of any trait's types.
    let retyped_list = || {
        payload.node.as_constant().is_some()
            && is_type_list(ctx, ty)
            && is_list_of(ctx, payload.ty, ty)
    };
    if order::same_type(ctx, payload.ty, ty) || retyped_list() {
        return Ok(operand);
    }
    Ok(node(ctx, ty, ParamOp::Rebind, vec![result, operand]))
}

/// `op` over the canonical `operands` of `domain`, or the one operand
/// itself. A machine domain has one type; a literal's is
/// [`literal_type`]'s.
fn joined(ctx: &Context, domain: IntDomain, op: ParamOp, operands: Vec<ParamKey>) -> ParamKey {
    if let [operand] = operands.as_slice() {
        return *operand;
    }
    let ty = domain_type(ctx, domain).unwrap_or_else(|| literal_type(ctx, op, &operands));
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
            || named_types::int(ctx),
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
        named_types::bool(ctx)
    } else {
        literal
    };
    if let (Some(left), Some(right)) = (
        left.get(ctx).node.as_constant(),
        right.get(ctx).node.as_constant(),
    ) && let Ok(value) = scalar::fold_infix(ctx, infix, left, right)
        && type_of(ctx, &value).is_ok_and(|held| held == ty)
    {
        return Ok(constant(ctx, ty, value));
    }
    Ok(node(ctx, ty, op, operands.to_vec()))
}

/// An operator with no algebra: folded when every operand is constant and
/// the fold succeeds, and otherwise the node. A closed operator whose fold
/// fails (a division by zero) stays a node too, so an untaken branch retains
/// it unevaluated.
fn opaque(ctx: &Context, op: ParamOp, operands: &[ParamKey]) -> Result<ParamKey, ParamError> {
    let ty = result_type(ctx, op, operands)?;
    // A literal beside a `SIMD` operand converts as the dunder's
    // `rhs: Self` converts it.
    let operands = operands
        .iter()
        .map(|operand| literal_at(ctx, *operand, ty))
        .collect::<Vec<_>>();
    if let Some(constants) = operands
        .iter()
        .map(|operand| operand.get(ctx).node.as_constant())
        .collect::<Option<Vec<_>>>()
        && let Ok(value) = fold(ctx, op, &constants)
    {
        // A `pop` op over `!kgen.simd` storage yields that storage.
        return if storage(ctx, ty).is_some() {
            typed_constant(ctx, value, ty)
        } else {
            constant_of(ctx, value)
        };
    }
    Ok(node(ctx, ty, op, operands))
}

/// The type of an operator with no algebra: its operands' one type, a
/// numeric literal constant beside a machine operand taking the machine
/// type.
fn result_type(
    ctx: &Context,
    op: ParamOp,
    operands: &[ParamKey],
) -> Result<TypeHandle, ParamError> {
    let Some(first) = operands.first().map(|operand| operand.get(ctx).ty) else {
        return Err(arity(op, operands));
    };
    let mismatch = |expected: String, found: TypeHandle| ParamError::TypeMismatch {
        operation: op.name().to_string(),
        expected,
        found: spelled(ctx, found),
    };
    let stored = op.is_lane_arithmetic() && storage(ctx, first).is_some();
    if !stored && !is_scalar(ctx, first) {
        return Err(mismatch("a scalar compile-time value".to_string(), first));
    }
    let literal = |ty: TypeHandle| is_numeric_literal(ctx, ty);
    let machine = operands
        .iter()
        .map(|operand| operand.get(ctx).ty)
        .find(|ty| !literal(*ty))
        .unwrap_or(first);
    for operand in operands {
        let payload = operand.get(ctx);
        let converts = payload.node.as_constant().is_some() && literal(payload.ty);
        if !converts && !order::same_type(ctx, payload.ty, machine) {
            return Err(mismatch(spelled(ctx, first), payload.ty));
        }
    }
    Ok(machine)
}

/// Fold `op` over constants, left to right.
fn fold(
    ctx: &Context,
    op: ParamOp,
    operands: &[&PayloadValue],
) -> Result<PayloadValue, ParamError> {
    match (op, op.infix(), operands) {
        (ParamOp::Neg, _, [operand]) => scalar::fold_neg(operand),
        (_, Some(infix), [first, rest @ ..]) if !rest.is_empty() => {
            rest.iter().try_fold((*first).clone(), |left, right| {
                scalar::fold_infix(ctx, infix, &left, right)
            })
        }
        _ => Err(ParamError::Arity {
            operation: op.name().to_string(),
            found: operands.len(),
        }),
    }
}
