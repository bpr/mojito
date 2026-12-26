//! The canonical polynomial of the integer operators over parameter keys:
//! a sum of products with collected coefficients, as
//! `mojito_types::param_expr` builds it over expressions.
//!
//! A key orders only within its context, so the terms are a sorted list.
//! Every comparison is [`order`]'s, since two keys may be one parameter.

use std::cmp::Ordering;

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_common::literal::IntLiteral;
use mojito_types::param_expr::domain::IntDomain;
use mojito_types::param_expr::{MAX_MONOMIALS, ParamError, ParamOp};

use super::value::PayloadValue;
use super::{ParamKey, PayloadNode, order, scalar};
use crate::kgen::types::{SimdDtypeSlot, SimdType, SimdWidthSlot};
use crate::lit::types::StructType;
use crate::mojito::IndexType;
use crate::pop::types::IntLiteralType;
use crate::types::{PayloadTyArg, dyn_cast, isa};

/// The integer domain of a value of the type `ty`, as [`IntDomain::of`]
/// reads it off a meta-type.
pub fn int_domain(ctx: &Context, ty: TypeHandle) -> Option<IntDomain> {
    if isa::<IndexType>(ctx, ty) {
        return Some(IntDomain::Index);
    }
    if let Some(storage) = dyn_cast::<SimdType>(ctx, ty) {
        return match (&storage.width, &storage.dtype) {
            (SimdWidthSlot::Known(1), SimdDtypeSlot::Known(dtype)) => match dtype.0 {
                Dtype::Int => Some(IntDomain::IntStorage),
                Dtype::UInt => Some(IntDomain::UIntStorage),
                _ => None,
            },
            _ => None,
        };
    }
    if let Some(slot) = int_literal_slot(ctx, ty) {
        let payload = slot.get(ctx);
        let literal = payload.node.as_constant().map_or_else(
            || isa::<IntLiteralType>(ctx, payload.ty),
            |value| matches!(value, PayloadValue::PopIntLiteral(_)),
        );
        return literal.then_some(IntDomain::Literal);
    }
    let applied = dyn_cast::<StructType>(ctx, ty)?;
    let [PayloadTyArg::Val(dtype), PayloadTyArg::Val(length)] = applied.args.as_slice() else {
        return None;
    };
    if applied.symbol != LangItem::Simd.linked() {
        return None;
    }
    let (dtype, length) = (
        constant_field(ctx, *dtype, LangItem::DType)?,
        constant_field(ctx, *length, LangItem::SimdLength)?,
    );
    match (dtype, length) {
        (PayloadValue::Dtype(dtype), PayloadValue::Index(1)) => match dtype.0 {
            Dtype::Int => Some(IntDomain::Int),
            Dtype::UInt => Some(IntDomain::UInt),
            _ => None,
        },
        _ => None,
    }
}

/// The `value` argument of an `IntLiteral[value]` application.
pub fn int_literal_slot(ctx: &Context, ty: TypeHandle) -> Option<ParamKey> {
    let applied = dyn_cast::<StructType>(ctx, ty)?;
    match applied.args.as_slice() {
        [PayloadTyArg::Val(slot)] if applied.symbol == LangItem::IntLiteral.linked() => Some(*slot),
        _ => None,
    }
}

/// What a product by a constant zero does to a monomial holding a partial
/// atom.
///
/// An operator built from its source drops it, and one rebuilt from its
/// operands keeps it as a cancellation left it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ZeroTerms {
    Drop,
    Keep,
}

/// A canonical sum of products: each monomial, its atoms sorted and
/// repeated, with its coefficient, the monomials in order. The empty
/// monomial is the constant term.
#[derive(Clone)]
pub struct Polynomial<'c> {
    ctx: &'c Context,
    pub domain: IntDomain,
    pub terms: Vec<(Vec<ParamKey>, IntLiteral)>,
}

impl<'c> Polynomial<'c> {
    pub const fn zero(ctx: &'c Context, domain: IntDomain) -> Self {
        Self {
            ctx,
            domain,
            terms: Vec::new(),
        }
    }

    pub fn constant(ctx: &'c Context, domain: IntDomain, value: &IntLiteral) -> Self {
        let mut polynomial = Self::zero(ctx, domain);
        polynomial.insert(Vec::new(), value);
        polynomial
    }

    /// Decompose a canonical node. Its operands are canonical already, so
    /// `Add` and `Mul` decompose structurally and anything else is one atom.
    pub fn of(
        ctx: &'c Context,
        domain: IntDomain,
        key: ParamKey,
        zeros: ZeroTerms,
    ) -> Result<Self, ParamError> {
        let payload = key.get(ctx);
        if let Some(value) = payload.node.as_constant().and_then(scalar::integer_value) {
            return Ok(Self::constant(ctx, domain, &value));
        }
        match &payload.node {
            PayloadNode::Op { op, operands }
                if matches!(op.0, ParamOp::Add | ParamOp::Mul)
                    && int_domain(ctx, payload.ty).is_some() =>
            {
                if op.0 == ParamOp::Mul {
                    return Self::product(ctx, domain, operands, zeros);
                }
                Self::sum(ctx, domain, operands, zeros)
            }
            _ => {
                let mut atom = Self::zero(ctx, domain);
                atom.insert(vec![key], &IntLiteral::from(1_i64));
                Ok(atom)
            }
        }
    }

    pub fn sum(
        ctx: &'c Context,
        domain: IntDomain,
        operands: &[ParamKey],
        zeros: ZeroTerms,
    ) -> Result<Self, ParamError> {
        let mut sum = Self::zero(ctx, domain);
        for operand in operands {
            sum.add(&Self::of(ctx, domain, *operand, zeros)?);
        }
        Ok(sum)
    }

    /// The product of `factors`. Keeping zero terms, the constant factors
    /// scale the product of the rest last, so a zero among them leaves a
    /// monomial that holds a partial atom at coefficient zero.
    pub fn product(
        ctx: &'c Context,
        domain: IntDomain,
        factors: &[ParamKey],
        zeros: ZeroTerms,
    ) -> Result<Self, ParamError> {
        let mut product = Self::constant(ctx, domain, &IntLiteral::from(1_i64));
        let mut scale = IntLiteral::from(1_i64);
        for factor in factors {
            let factor = Self::of(ctx, domain, *factor, zeros)?;
            match factor.as_constant().filter(|_| zeros == ZeroTerms::Keep) {
                Some(value) => scale = scale.mul(&value),
                None => product = product.mul(&factor)?,
            }
        }
        let mut scaled = Self::zero(ctx, domain);
        for (monomial, coefficient) in &product.terms {
            scaled.insert(monomial.clone(), &coefficient.mul(&scale));
        }
        Ok(scaled)
    }

    pub fn add(&mut self, other: &Self) {
        for (monomial, coefficient) in &other.terms {
            self.insert(monomial.clone(), coefficient);
        }
    }

    pub fn mul(&self, other: &Self) -> Result<Self, ParamError> {
        let mut product = Self::zero(self.ctx, self.domain);
        for (left, left_coefficient) in &self.terms {
            for (right, right_coefficient) in &other.terms {
                let mut monomial = left.clone();
                monomial.extend(right);
                monomial.sort_by(|left, right| order::compare(self.ctx, *left, *right));
                product.insert(monomial, &left_coefficient.mul(right_coefficient));
                if product.terms.len() > MAX_MONOMIALS {
                    return Err(ParamError::Budget {
                        limit: MAX_MONOMIALS,
                    });
                }
            }
        }
        Ok(product)
    }

    pub fn as_constant(&self) -> Option<IntLiteral> {
        match self.terms.as_slice() {
            [] => Some(IntLiteral::from(0_i64)),
            [(monomial, value)] if monomial.is_empty() => Some(value.clone()),
            _ => None,
        }
    }

    /// Add `coefficient` to `monomial`. A zero coefficient drops the term,
    /// unless the monomial holds a partial atom whose evaluation error a
    /// cancellation must not erase.
    fn insert(&mut self, monomial: Vec<ParamKey>, coefficient: &IntLiteral) {
        let total = monomial.iter().all(|atom| is_total(self.ctx, *atom));
        let found = self
            .terms
            .binary_search_by(|(held, _)| compare_monomials(self.ctx, held, &monomial));
        let updated = self.domain.reduce(&found.map_or_else(
            |_| coefficient.clone(),
            |at| self.terms[at].1.add(coefficient),
        ));
        let drops = updated.is_zero() && total;
        match found {
            Ok(at) if drops => {
                self.terms.remove(at);
            }
            Ok(at) => self.terms[at].1 = updated,
            Err(_) if drops => {}
            Err(at) => self.terms.insert(at, (monomial, updated)),
        }
    }
}

/// The value of the one field of a closed `item` struct value.
fn constant_field(ctx: &Context, key: ParamKey, item: LangItem) -> Option<&PayloadValue> {
    match key.get(ctx).node.as_constant()? {
        PayloadValue::Struct { name, fields } if name == item.linked() => match fields.as_slice() {
            [field] => Some(&field.value),
            _ => None,
        },
        _ => None,
    }
}

/// Atom by atom, a prefix first.
fn compare_monomials(ctx: &Context, left: &[ParamKey], right: &[ParamKey]) -> Ordering {
    left.iter()
        .zip(right)
        .map(|(left, right)| order::compare(ctx, *left, *right))
        .find(|ordering| ordering.is_ne())
        .unwrap_or_else(|| left.len().cmp(&right.len()))
}

/// Whether evaluation cannot fail once the parameters are bound: no
/// partial operator occurs below.
fn is_total(ctx: &Context, key: ParamKey) -> bool {
    let node = &key.get(ctx).node;
    !matches!(node, PayloadNode::Op { op, .. } if op.0.is_partial())
        && node
            .operands()
            .into_iter()
            .all(|operand| is_total(ctx, operand))
}
