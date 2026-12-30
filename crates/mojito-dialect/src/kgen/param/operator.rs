//! The canonicalizing constructor of a parameter operator.
//!
//! [`get`] is upstream's `ParamOperatorAttr::get`: it checks the operands'
//! domains, folds what is constant, and returns the normal form, which may
//! be a constant or one of the operands. [`Uniqued::new`] is the raw
//! builder.
//!
//! The integer operators are here: `+`, `*`, `-`, `<<` by a constant, and a
//! cast fold over the canonical polynomial ([`Polynomial`]), and the rest
//! fold constants. [`boolean`], [`comparison`], [`literal`], [`dtype`],
//! [`string`], [`target`], [`memory`], and [`list`] hold the others' rules.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::{Dtype, InfixOp};
use mojito_ast::lang_items::LangItem;
use mojito_common::literal::IntLiteral;

use super::attrs::ParamOperatorAttr;
use super::domain::{
    IntDomain, held_vector, int_domain, is_list_of, is_numeric_literal, is_scalar, is_type_list,
    spelled, storage, value_type,
};
use super::error::ParamError;
use super::literal::literal_at;
use super::param_op::ParamOp;
use super::polynomial::{Polynomial, ZeroTerms};
use super::struct_value::{apply, function_symbol};
use super::value::{PayloadValue, constant, constant_of, int_literal, typed_constant};
use super::{ParamKey, PayloadOp, boolean, comparison, memory, order, scalar, string, target};
use crate::kgen::types::SimdType;
use crate::mojito::IndexType;
use crate::named_types;
use crate::pop::attrs::{SIMDNegAttr, SIMDSubAttr};
use crate::types::isa;

/// The canonical `op` over `operands`, whose types decide its own.
///
/// # Errors
///
/// An operator they do not type ([`ParamOp::is_typed_apart`]), for which
/// [`get_typed`] takes the type, and a fold that has no value.
pub fn get(ctx: &Context, op: ParamOp, operands: &[ParamKey]) -> Result<ParamKey, ParamError> {
    check_arity(op, operands)?;
    match (op, operands) {
        (ParamOp::BoolAnd | ParamOp::BoolOr, _) => boolean::connective(ctx, op, operands),
        (ParamOp::Cond, [condition, then_value, else_value]) => {
            boolean::cond(ctx, [*condition, *then_value, *else_value])
        }
        (ParamOp::Eq | ParamOp::Lt | ParamOp::Le, [left, right]) => {
            if operands
                .iter()
                .all(|operand| storage(ctx, operand.ty(ctx)).is_some())
            {
                comparison::lane_compare(ctx, op, *left, *right)
            } else {
                comparison::comparison(ctx, op, *left, *right)
            }
        }
        (
            ParamOp::Add
            | ParamOp::Mul
            | ParamOp::Div
            | ParamOp::FloorDiv
            | ParamOp::Mod
            | ParamOp::Shl
            | ParamOp::Shr
            | ParamOp::BitAnd
            | ParamOp::BitOr
            | ParamOp::BitXor,
            _,
        ) => arithmetic(ctx, op, operands),
        (ParamOp::StringAddress, [string]) => string::string_address(ctx, *string),
        (ParamOp::DataToStr, [left, right]) => string::data_to_str(ctx, *left, *right),
        (ParamOp::TargetGetField | ParamOp::TargetHasFeature, [target, name]) => {
            target::target_read(ctx, op, *target, *name)
        }
        (ParamOp::LoadFromMem, [reference]) => memory::load_from_mem(ctx, *reference),
        _ => Err(arity(op, operands)),
    }
}

/// The canonical `op` over `operands`, of the type `ty` where they do not
/// decide it.
///
/// # Errors
///
/// A fold that has no value.
pub fn get_typed(
    ctx: &Context,
    op: ParamOp,
    operands: &[ParamKey],
    ty: TypeHandle,
) -> Result<ParamKey, ParamError> {
    match (op, operands) {
        (ParamOp::Rebind, [operand]) => Ok(rebind(ctx, *operand, ty)),
        (ParamOp::GetEnv, [name]) => target::get_env(ctx, *name, ty),
        (ParamOp::Apply, [callee, args @ ..]) => match function_symbol(ctx, *callee) {
            Some(function) => Ok(apply(ctx, function, args.to_vec(), ty)),
            None => Ok(node(ctx, ty, op, operands.to_vec())),
        },
        _ if op.is_elaborated() => {
            check_arity(op, operands)?;
            Ok(node(ctx, ty, op, operands.to_vec()))
        }
        _ => get(ctx, op, operands),
    }
}

/// `left op right` of a source operator.
///
/// The swapped and negated comparisons lower to the primitive set here, so no
/// operator of [`ParamOp`] is a `!=`, a `>`, or a `>=`.
///
/// # Errors
///
/// An operand `op` does not take, and a `//`, `%`, or `**` over `SIMD` values,
/// which is no operator but the application of the dunder
/// ([`applies_dunder`]). Over a vector's storage or an `index`, `//` and `%`
/// are operators.
pub fn infix(
    ctx: &Context,
    op: InfixOp,
    left: ParamKey,
    right: ParamKey,
) -> Result<ParamKey, ParamError> {
    let raw = |operand: ParamKey| {
        let ty = operand.ty(ctx);
        storage(ctx, ty).is_some() || isa::<IndexType>(ctx, ty)
    };
    if applies_dunder(op) && !(raw(left) && raw(right)) {
        return literal_dunder(ctx, op, left, right);
    }
    let op = match op {
        InfixOp::Add => ParamOp::Add,
        InfixOp::Sub => return SIMDSubAttr::get(ctx, left, right),
        InfixOp::Mul => ParamOp::Mul,
        InfixOp::Div => ParamOp::Div,
        InfixOp::FloorDiv => ParamOp::FloorDiv,
        InfixOp::Mod => ParamOp::Mod,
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
        InfixOp::Pow
        | InfixOp::MatMul
        | InfixOp::In
        | InfixOp::NotIn
        | InfixOp::Is
        | InfixOp::IsNot => {
            return Err(ParamError::Unsupported(
                "unsupported dependent parameter expression".to_string(),
            ));
        }
    };
    get(ctx, op, &[left, right])
}

/// Whether `op` over a `SIMD` value is a call the pin keeps.
///
/// `SIMD`'s `__floordiv__`, `__mod__`, and `__pow__` are not
/// `@always_inline("builtin")`, so a type argument or a `where` clause holds the
/// application of the dunder, where every other arithmetic dunder folds to its
/// operator.
pub const fn applies_dunder(op: InfixOp) -> bool {
    matches!(op, InfixOp::FloorDiv | InfixOp::Mod | InfixOp::Pow)
}

/// `-operand` as source spells it: the exact negation of a numeric literal
/// constant, and otherwise the negation of each lane ([`SIMDNegAttr`]).
///
/// # Errors
///
/// An operand that is no vector and no literal constant.
pub fn negation(ctx: &Context, operand: ParamKey) -> Result<ParamKey, ParamError> {
    match operand.value(ctx) {
        Some(value) if is_numeric_literal(ctx, operand.ty(ctx)) => {
            scalar::fold_neg(value).and_then(|value| constant_of(ctx, value))
        }
        _ => SIMDNegAttr::get(ctx, operand),
    }
}

impl SIMDNegAttr {
    /// The negation of each lane of `operand`: the constant once it is closed,
    /// and otherwise the node.
    ///
    /// # Errors
    ///
    /// An `operand` that is no vector and no vector's storage.
    pub fn get(ctx: &Context, operand: ParamKey) -> Result<ParamKey, ParamError> {
        let ty = operand.ty(ctx);
        if held_vector(ctx, ty).is_none() {
            return Err(ParamError::TypeMismatch {
                operation: "neg".to_string(),
                expected: "a scalar compile-time value".to_string(),
                found: spelled(ctx, ty),
            });
        }
        let folded = folded_at(ctx, ty, &[operand], |constants| {
            scalar::fold_neg(constants[0])
        })?;
        Ok(folded.unwrap_or_else(|| ParamKey::new(ctx, Self { operand })))
    }
}

impl SIMDSubAttr {
    /// `lhs - rhs`, where a numeric literal constant takes the other's type.
    ///
    /// Over a signed integer domain it is the sum `lhs + rhs * -1`, upstream's
    /// `getSub`, and over an unsigned one or any other vector the constant once
    /// both are closed, and otherwise the node.
    ///
    /// # Errors
    ///
    /// Operands of two types, and any that is no vector and no vector's storage.
    pub fn get(ctx: &Context, lhs: ParamKey, rhs: ParamKey) -> Result<ParamKey, ParamError> {
        let domain = arithmetic_domain(ctx, ParamOp::Add, &[lhs, rhs])?;
        if let Some(domain) = domain.filter(|domain| !domain.is_unsigned()) {
            let minus_one = integer(ctx, domain, &IntLiteral::from(-1_i64));
            let negated = ring(ctx, ParamOp::Mul, &[minus_one, rhs], ZeroTerms::Drop)?;
            return ring(ctx, ParamOp::Add, &[lhs, negated], ZeroTerms::Drop);
        }
        let operands = [lhs, rhs];
        let ty = result_type(ctx, ("sub", true), &operands)?;
        let operands = converted(ctx, &operands, ty);
        let folded = folded_at(ctx, ty, &operands, |constants| {
            scalar::fold_infix(ctx, InfixOp::Sub, constants[0], constants[1])
        })?;
        let (lhs, rhs) = (operands[0], operands[1]);
        Ok(folded.unwrap_or_else(|| ParamKey::new(ctx, Self { lhs, rhs })))
    }
}

/// Rebuild `op` over `operands` as the canonical constructors kept it, of the
/// type `ty` where they do not decide it.
///
/// A product by a constant zero keeps a monomial holding a partial atom. Every
/// other operator is [`get`]. A canonical node is a fixed point.
pub fn rebuild(
    ctx: &Context,
    op: ParamOp,
    operands: &[ParamKey],
    ty: TypeHandle,
) -> Result<ParamKey, ParamError> {
    check_arity(op, operands)?;
    match op {
        ParamOp::Add | ParamOp::Mul => ring(ctx, op, operands, ZeroTerms::Keep),
        _ => get_typed(ctx, op, operands, ty),
    }
}

/// The constant a closed parameter is.
///
/// An operation over closed parameters is folded. `None` for any other
/// parameter, for one the elaborator answers, and for an operator with no value
/// (a division by zero).
pub fn closed_value(ctx: &Context, key: ParamKey) -> Option<ParamKey> {
    if key.value(ctx).is_some() {
        return Some(key);
    }
    let operation = key.operation(ctx)?;
    let operands = operation
        .operands(ctx)
        .iter()
        .map(|operand| closed_value(ctx, *operand))
        .collect::<Option<Vec<_>>>()?;
    operation
        .fold_over(ctx, &operands, key.ty(ctx))
        .ok()
        .filter(|folded| folded.value(ctx).is_some())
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
        (ParamOp::Shl, [base, amount]) => shift(ctx, *base, *amount),
        (ParamOp::FloorDiv | ParamOp::Mod, [dividend, divisor]) => {
            floor_division(ctx, op, *dividend, *divisor)
        }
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
    let opcode = PayloadOp(op);
    ParamKey::new(
        ctx,
        ParamOperatorAttr {
            opcode,
            operands,
            ty,
        },
    )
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
///
/// # Errors
///
/// Operands of two domains, and open literals ([`refuse_open_literals`]).
pub(super) fn arithmetic_domain(
    ctx: &Context,
    op: ParamOp,
    operands: &[ParamKey],
) -> Result<Option<IntDomain>, ParamError> {
    refuse_open_literals(ctx, op.name(), operands)?;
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
        let converts = domain == IntDomain::Literal && operand.value(ctx).is_some();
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

/// The constant of the domain `domain` that `value` reduces to.
pub(super) fn integer(ctx: &Context, domain: IntDomain, value: &IntLiteral) -> ParamKey {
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

/// `left op right` over two numeric literal constants, whose dunder is builtin.
fn literal_dunder(
    ctx: &Context,
    op: InfixOp,
    left: ParamKey,
    right: ParamKey,
) -> Result<ParamKey, ParamError> {
    let literal = |operand: ParamKey| {
        (operand.value(ctx)).filter(|_| is_numeric_literal(ctx, operand.ty(ctx)))
    };
    match (literal(left), literal(right)) {
        (Some(left), Some(right)) => {
            scalar::fold_infix(ctx, op, left, right).and_then(|value| constant_of(ctx, value))
        }
        _ => Err(ParamError::Unsupported(format!(
            "'{}' over a 'SIMD' value is a call of its dunder",
            op.symbol()
        ))),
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
    int_domain(ctx, key.ty(ctx))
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
        .value(ctx)
        .and_then(scalar::integer_value)
        .and_then(|bits| bits.to_i64())
        .filter(|bits| (0..63).contains(bits));
    match (domain_of(ctx, base), bits) {
        (Some(domain), Some(bits)) if base.value(ctx).is_none() => {
            let factor = integer(ctx, domain, &IntLiteral::from(1_i64 << bits));
            ring(ctx, ParamOp::Mul, &[base, factor], ZeroTerms::Drop)
        }
        _ => opaque(ctx, ParamOp::Shl, &[base, amount]),
    }
}

/// `dividend // divisor` or `dividend % divisor`, the opcode an `index` op's
/// body folds to: by one it is the dividend or zero, and by zero, which has no
/// value, the node, as upstream's `simplifyFloorDiv` and `simplifyMod` have it.
fn floor_division(
    ctx: &Context,
    op: ParamOp,
    dividend: ParamKey,
    divisor: ParamKey,
) -> Result<ParamKey, ParamError> {
    let operands = [dividend, divisor];
    let by = (divisor.value(ctx))
        .and_then(scalar::integer_value)
        .and_then(|by| by.to_i64());
    match (by, int_domain(ctx, dividend.ty(ctx))) {
        (Some(0), _) => {
            let (ty, operands) = same_typed(ctx, op, &operands)?;
            Ok(node(ctx, ty, op, operands))
        }
        (Some(1), Some(domain)) if domain != IntDomain::Literal => Ok(if op == ParamOp::Mod {
            integer(ctx, domain, &IntLiteral::from(0_i64))
        } else {
            dividend
        }),
        _ => opaque(ctx, op, &operands),
    }
}

/// `kgen.rebind` of `operand` to the type `ty`: the operand once it is a value
/// of that type, as upstream's `simplifyRebind` folds it, and otherwise the
/// node at that type. A closed mismatch stays a node too, for the instance
/// closing it to judge.
fn rebind(ctx: &Context, operand: ParamKey, ty: TypeHandle) -> ParamKey {
    let ty = value_type(ctx, ty);
    // A closed list of types is a list of any trait's types.
    let retyped_list = || {
        operand.value(ctx).is_some()
            && is_type_list(ctx, ty)
            && is_list_of(ctx, operand.ty(ctx), ty)
    };
    if order::same_type(ctx, operand.ty(ctx), ty) || retyped_list() {
        return operand;
    }
    node(ctx, ty, ParamOp::Rebind, vec![operand])
}

/// `op` over the canonical `operands` of the machine domain `domain`, or the
/// one operand itself. A polynomial over the literal domain is a constant.
fn joined(ctx: &Context, domain: IntDomain, op: ParamOp, operands: Vec<ParamKey>) -> ParamKey {
    if let [operand] = operands.as_slice() {
        return *operand;
    }
    node(ctx, machine_type(ctx, domain), op, operands)
}

/// Refuse numeric literals of which one is open.
///
/// Its operator is its struct's dunder, whose body is `pop.int_literal_bin` or
/// another class over its type's `value`.
fn refuse_open_literals(
    ctx: &Context,
    operation: &str,
    operands: &[ParamKey],
) -> Result<(), ParamError> {
    let is_literal = |operand: &ParamKey| is_numeric_literal(ctx, operand.ty(ctx));
    match operands.iter().find(|operand| operand.value(ctx).is_none()) {
        Some(open) if operands.iter().all(is_literal) => Err(ParamError::TypeMismatch {
            operation: operation.to_string(),
            expected: "a machine value".to_string(),
            found: spelled(ctx, open.ty(ctx)),
        }),
        _ => Ok(()),
    }
}

/// An operator with no algebra: folded when every operand is constant and
/// the fold succeeds, and otherwise the node. A closed operator whose fold
/// fails (a division by zero) stays a node too, so an untaken branch retains
/// it unevaluated.
fn opaque(ctx: &Context, op: ParamOp, operands: &[ParamKey]) -> Result<ParamKey, ParamError> {
    let (ty, operands) = same_typed(ctx, op, operands)?;
    let folded = folded_at(ctx, ty, &operands, |constants| fold(ctx, op, constants))?;
    Ok(folded.unwrap_or_else(|| node(ctx, ty, op, operands)))
}

/// The type `ty` of an operator with no algebra, and its operands at that type.
fn same_typed(
    ctx: &Context,
    op: ParamOp,
    operands: &[ParamKey],
) -> Result<(TypeHandle, Vec<ParamKey>), ParamError> {
    let ty = result_type(ctx, (op.name(), op.is_lane_arithmetic()), operands)?;
    Ok((ty, converted(ctx, operands, ty)))
}

/// The constant of the type `ty` that `fold` gives over `operands`, once each
/// is constant and the fold succeeds. A `pop` op over `!kgen.simd` storage
/// yields that storage.
fn folded_at(
    ctx: &Context,
    ty: TypeHandle,
    operands: &[ParamKey],
    fold: impl FnOnce(&[&PayloadValue]) -> Result<PayloadValue, ParamError>,
) -> Result<Option<ParamKey>, ParamError> {
    let constants: Option<Vec<_>> = operands.iter().map(|operand| operand.value(ctx)).collect();
    let Some(Ok(value)) = constants.map(|constants| fold(&constants)) else {
        return Ok(None);
    };
    if storage(ctx, ty).is_some() {
        typed_constant(ctx, value, ty)
    } else {
        constant_of(ctx, value)
    }
    .map(Some)
}

/// `operands` with each numeric literal constant among them at the type `ty` of
/// the others, as the dunder's `rhs: Self` converts it.
fn converted(ctx: &Context, operands: &[ParamKey], ty: TypeHandle) -> Vec<ParamKey> {
    let machine = int_domain(ctx, ty).filter(|domain| *domain != IntDomain::Literal);
    let convert = |operand: ParamKey| match (machine, operand.value(ctx)) {
        (Some(domain), Some(PayloadValue::IntLiteral(digits))) => {
            int_literal(digits).map_or(operand, |value| integer(ctx, domain, &value))
        }
        _ => literal_at(ctx, operand, ty),
    };
    operands.iter().map(|operand| convert(*operand)).collect()
}

/// The type of an operator with no algebra: its operands' one type, a
/// numeric literal constant beside a machine operand taking the machine
/// type. A lane-wise operation (`lane_wise`) also takes a vector's storage.
fn result_type(
    ctx: &Context,
    (operation, lane_wise): (&str, bool),
    operands: &[ParamKey],
) -> Result<TypeHandle, ParamError> {
    refuse_open_literals(ctx, operation, operands)?;
    let Some(first) = operands.first().map(|operand| operand.ty(ctx)) else {
        return Err(ParamError::Arity {
            operation: operation.to_string(),
            found: operands.len(),
        });
    };
    let mismatch = |expected: String, found: TypeHandle| ParamError::TypeMismatch {
        operation: operation.to_string(),
        expected,
        found: spelled(ctx, found),
    };
    let stored = lane_wise && storage(ctx, first).is_some();
    if !stored && !is_scalar(ctx, first) {
        return Err(mismatch("a scalar compile-time value".to_string(), first));
    }
    let literal = |ty: TypeHandle| is_numeric_literal(ctx, ty);
    let machine = operands
        .iter()
        .map(|operand| operand.ty(ctx))
        .find(|ty| !literal(*ty))
        .unwrap_or(first);
    for operand in operands {
        let converts = operand.value(ctx).is_some() && literal(operand.ty(ctx));
        if !converts && !order::same_type(ctx, operand.ty(ctx), machine) {
            return Err(mismatch(spelled(ctx, first), operand.ty(ctx)));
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
    match (op.infix(), operands) {
        (Some(infix), [first, rest @ ..]) if !rest.is_empty() => {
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
