//! The algebra of a `where` clause: its test of a trait, its canonical form,
//! its operands, and what a proof of it gives.
//!
//! Upstream's `#kgen.constraint` holds one `i1` parameter expression, a
//! location, and a message. A [`ConstraintPayload`] keeps the proposition's
//! structure, so what upstream asks of the expression is asked of it here.
//!
//! `mojito_types::types::GenericConstraint` holds the check's copy of these
//! rules, and a change to one goes in both.

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use super::param::list::{held_types, known_types};
use super::param::order::{compare_constraint, compare_operand};
use super::param::{ParamKey, PayloadBinder, boolean};
use super::pog::{ConstraintKey, ConstraintPayload, PayloadOperand};

/// The three-valued result of a proposition. Lack of proof is not falsehood,
/// and negating it is not a proof either.
#[derive(Debug, Clone, Copy)]
pub enum Verdict {
    Proven,
    Disproven,
    Residual(ParamKey),
}

impl Verdict {
    /// What `proposition`, a `Bool`, decides.
    pub fn of(ctx: &Context, proposition: ParamKey) -> Self {
        match boolean::truth(ctx, proposition) {
            Some(true) => Self::Proven,
            Some(false) => Self::Disproven,
            None => Self::Residual(proposition),
        }
    }

    pub const fn is_proven(&self) -> bool {
        matches!(self, Self::Proven)
    }

    pub const fn is_disproven(&self) -> bool {
        matches!(self, Self::Disproven)
    }
}

/// The clause's condition and its message, if it carries one.
pub fn condition_and_message(
    ctx: &Context,
    clause: ConstraintKey,
) -> (ConstraintKey, Option<&str>) {
    match clause.get(ctx) {
        ConstraintPayload::Located { clause, .. } => condition_and_message(ctx, *clause),
        ConstraintPayload::WithMessage { condition, message } => (*condition, Some(message)),
        _ => (clause, None),
    }
}

/// `conforms_to(operand, trait_name)`, normalized as upstream's
/// `TypeConformsToTraitAttr::get` normalizes it.
///
/// A type list of known elements is the `and` of one test per element, so an
/// empty list is `True` and a one-element list that element's own test.
pub fn conforms(ctx: &Context, operand: PayloadOperand, trait_name: &str) -> ConstraintKey {
    let single = |operand| {
        let trait_name = trait_name.to_string();
        Uniqued::new(
            ctx,
            ConstraintPayload::Conforms {
                operand,
                trait_name,
            },
        )
    };
    let Some(elements) = operand.list_elements(ctx) else {
        return single(operand);
    };
    elements
        .into_iter()
        .map(|ty| single(PayloadOperand::Type(ty)))
        .reduce(|left, right| Uniqued::new(ctx, ConstraintPayload::And(left, right)))
        .unwrap_or_else(|| Uniqued::new(ctx, ConstraintPayload::Bool(true)))
}

/// The conditions `clause` is the `and` of, or the `or` of unless `and`, in
/// source order. A clause that is not one is its own only operand.
pub fn flattened(ctx: &Context, clause: ConstraintKey, and: bool) -> Vec<ConstraintKey> {
    let mut operands = Vec::new();
    let mut pending = vec![clause];
    while let Some(clause) = pending.pop() {
        match clause.get(ctx) {
            ConstraintPayload::And(left, right) if and => pending.extend([*right, *left]),
            ConstraintPayload::Or(left, right) if !and => pending.extend([*right, *left]),
            _ => operands.push(clause),
        }
    }
    operands
}

/// `clause` in the form upstream compares two constraints by.
///
/// Its messages and its location are dropped, `<` and `<=` turned to `>` and
/// `>=` over swapped operands, and the operands of `==`, `!=`, `and`, and `or`
/// put in one order.
pub fn canonical(ctx: &Context, clause: ConstraintKey) -> ConstraintKey {
    let symmetric = |left: &PayloadOperand, right: &PayloadOperand| {
        if compare_operand(ctx, left, right).is_le() {
            (left.clone(), right.clone())
        } else {
            (right.clone(), left.clone())
        }
    };
    let node = match clause.get(ctx) {
        ConstraintPayload::WithMessage {
            condition: inner, ..
        }
        | ConstraintPayload::Located { clause: inner, .. } => return canonical(ctx, *inner),
        ConstraintPayload::Lt(left, right) => ConstraintPayload::Gt(right.clone(), left.clone()),
        ConstraintPayload::Le(left, right) => ConstraintPayload::Ge(right.clone(), left.clone()),
        ConstraintPayload::Eq(left, right) => {
            let (left, right) = symmetric(left, right);
            ConstraintPayload::Eq(left, right)
        }
        ConstraintPayload::Ne(left, right) => {
            let (left, right) = symmetric(left, right);
            ConstraintPayload::Ne(left, right)
        }
        joined @ (ConstraintPayload::And(..) | ConstraintPayload::Or(..)) => {
            let and = matches!(joined, ConstraintPayload::And(..));
            let mut operands: Vec<_> = flattened(ctx, clause, and)
                .into_iter()
                .map(|operand| canonical(ctx, operand))
                .collect();
            operands.sort_by(|left, right| compare_constraint(ctx, *left, *right));
            let rebuild = if and {
                ConstraintPayload::And
            } else {
                ConstraintPayload::Or
            };
            return operands
                .into_iter()
                .reduce(|left, right| Uniqued::new(ctx, rebuild(left, right)))
                .unwrap_or(clause);
        }
        ConstraintPayload::Not(inner) => ConstraintPayload::Not(canonical(ctx, *inner)),
        _ => return clause,
    };
    Uniqued::new(ctx, node)
}

/// `clause` with every operand, a parameter one included, replaced by `leaf`.
///
/// A test of a trait is rebuilt by [`conforms`], and the first failure is
/// returned. `leaf` replaces the list a [`PayloadOperand::PackLength`] measures, not the
/// length ([`PayloadOperand::try_map`]).
pub fn map_operands<E>(
    ctx: &Context,
    clause: ConstraintKey,
    leaf: &mut dyn FnMut(&PayloadOperand) -> Result<PayloadOperand, E>,
) -> Result<ConstraintKey, E> {
    let mut pair = |left: &PayloadOperand, right: &PayloadOperand| {
        Ok((left.try_map(leaf)?, right.try_map(leaf)?))
    };
    let node = match clause.get(ctx) {
        ConstraintPayload::WithMessage { condition, message } => ConstraintPayload::WithMessage {
            condition: map_operands(ctx, *condition, leaf)?,
            message: message.clone(),
        },
        ConstraintPayload::Located {
            clause,
            file,
            start,
            end,
        } => ConstraintPayload::Located {
            clause: map_operands(ctx, *clause, leaf)?,
            file: file.clone(),
            start: *start,
            end: *end,
        },
        ConstraintPayload::Conforms {
            operand,
            trait_name,
        } => return Ok(conforms(ctx, operand.try_map(leaf)?, trait_name)),
        ConstraintPayload::PackPredicate {
            operand,
            predicate,
            all,
        } => ConstraintPayload::PackPredicate {
            operand: operand.try_map(leaf)?,
            predicate: predicate.clone(),
            all: *all,
        },
        ConstraintPayload::PackContains { operand, element } => {
            let (operand, element) = pair(operand, element)?;
            ConstraintPayload::PackContains { operand, element }
        }
        ConstraintPayload::Trivial { lifecycle, operand } => ConstraintPayload::Trivial {
            lifecycle: *lifecycle,
            operand: operand.try_map(leaf)?,
        },
        ConstraintPayload::Eq(left, right) => {
            let (left, right) = pair(left, right)?;
            ConstraintPayload::Eq(left, right)
        }
        ConstraintPayload::Ne(left, right) => {
            let (left, right) = pair(left, right)?;
            ConstraintPayload::Ne(left, right)
        }
        ConstraintPayload::Lt(left, right) => {
            let (left, right) = pair(left, right)?;
            ConstraintPayload::Lt(left, right)
        }
        ConstraintPayload::Le(left, right) => {
            let (left, right) = pair(left, right)?;
            ConstraintPayload::Le(left, right)
        }
        ConstraintPayload::Gt(left, right) => {
            let (left, right) = pair(left, right)?;
            ConstraintPayload::Gt(left, right)
        }
        ConstraintPayload::Ge(left, right) => {
            let (left, right) = pair(left, right)?;
            ConstraintPayload::Ge(left, right)
        }
        ConstraintPayload::And(left, right) => ConstraintPayload::And(
            map_operands(ctx, *left, leaf)?,
            map_operands(ctx, *right, leaf)?,
        ),
        ConstraintPayload::Or(left, right) => ConstraintPayload::Or(
            map_operands(ctx, *left, leaf)?,
            map_operands(ctx, *right, leaf)?,
        ),
        ConstraintPayload::Not(inner) => ConstraintPayload::Not(map_operands(ctx, *inner, leaf)?),
        ConstraintPayload::Bool(_) => return Ok(clause),
    };
    Ok(Uniqued::new(ctx, node))
}

impl PayloadOperand {
    /// The list `list` names, a pack binder's or a bound one's.
    pub fn values(list: Self) -> Self {
        Self::Values(vec![list])
    }

    /// The length of the list `list` names.
    pub fn pack_length(list: Self) -> Self {
        Self::PackLength(vec![list])
    }

    /// This operand with every leaf replaced by `leaf`: the operand itself, or
    /// for a [`Self::PackLength`] or a [`Self::Values`] the list it reads.
    pub fn try_map<E>(&self, leaf: &mut dyn FnMut(&Self) -> Result<Self, E>) -> Result<Self, E> {
        let mut each = |lists: &[Self]| -> Result<Vec<Self>, E> {
            lists.iter().map(|list| list.try_map(leaf)).collect()
        };
        match self {
            Self::PackLength(lists) => each(lists).map(Self::PackLength),
            Self::Values(lists) => each(lists).map(Self::Values),
            other => leaf(other),
        }
    }

    /// The binder this operand names: a parameter, or the pack binder a
    /// [`Self::Values`] list names. `None` for any other operand.
    pub const fn binder(&self) -> Option<&PayloadBinder> {
        match self {
            Self::Param(binder) => Some(binder),
            Self::Values(lists) => match lists.as_slice() {
                [Self::Param(binder)] => Some(binder),
                _ => None,
            },
            _ => None,
        }
    }

    /// The element types of a [`Self::Values`] list whose elements are known:
    /// a closed list, or a residual one of known length. `None` for a pack
    /// binder, any other list, and any other operand.
    pub fn list_elements(&self, ctx: &Context) -> Option<Vec<TypeHandle>> {
        let Self::Values(lists) = self else {
            return None;
        };
        match lists.as_slice() {
            [Self::Value(value)] => held_types(value),
            [Self::Expr(key)] => known_types(ctx, *key, None),
            _ => None,
        }
    }
}
