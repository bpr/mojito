//! The canonicalizing constructors of the propositions over parameters.
//!
//! They are whether two parameters are one (upstream's
//! `ParamIdenticalAttr::get`), whether a type conforms to a trait
//! (`TypeConformsToTraitAttr::get`), and whether a lifecycle member of a type
//! does nothing.

use pliron::context::Context;

use super::attrs::ParamIdenticalAttr;
use super::boolean::bool_constant;
use super::domain::{BoolDomain, is_list, is_type, lists_types, spelled};
use super::error::ParamError;
use super::list::known_types;
use super::param_op::ParamOp;
use super::type_attrs::TypeConformsToTraitAttr;
use super::type_value::type_shape;
use super::value::{PayloadValue, constant_of};
use super::{ParamKey, operator, order};
use crate::conformance::TrivialLifecycle;
use crate::kgen::parameter_evaluation_context::Evaluation;
use crate::kgen::types::TypeType;
use crate::mojito::param::TypeIsTrivialAttr;

/// Whether `left` and `right` are one parameter value, a `Bool`. Two
/// constants compare by value, whatever types them. This is not the numeric
/// `==`, since types, arguments, and float bits compare here.
pub fn identical(ctx: &Context, left: ParamKey, right: ParamKey) -> ParamKey {
    let decided = |value| bool_constant(ctx, BoolDomain::Bool, value);
    if order::same(ctx, left, right) {
        return decided(true);
    }
    let constant = |key: ParamKey| key.value(ctx);
    if let (Some(left), Some(right)) = (constant(left), constant(right)) {
        return decided(order::same_value(ctx, left, right));
    }
    let (left, right) = order::ordered(ctx, left, right);
    let operands = vec![left, right];
    ParamKey::new(ctx, ParamIdenticalAttr { operands })
}

/// `conforms_to(subject, trait_name)` over a type or a list of types, a `Bool`
/// the elaborator answers.
///
/// A list whose types are known in `context` is the `and` of one test per
/// type, `True` for none.
///
/// # Errors
///
/// A subject that is neither.
pub fn conforms(
    ctx: &Context,
    subject: ParamKey,
    trait_name: &str,
    context: Evaluation<'_>,
) -> Result<ParamKey, ParamError> {
    let trait_type = constant_of(ctx, PayloadValue::Trait(vec![trait_name.to_string()]))?;
    conforms_to(ctx, subject, trait_type, context)
}

/// [`conforms`] of the trait the parameter `trait_type` is.
///
/// # Errors
///
/// As [`conforms`].
pub fn conforms_to(
    ctx: &Context,
    subject: ParamKey,
    trait_type: ParamKey,
    context: Evaluation<'_>,
) -> Result<ParamKey, ParamError> {
    let test = |type_value: ParamKey| {
        ParamKey::new(
            ctx,
            TypeConformsToTraitAttr {
                type_value,
                trait_type,
            },
        )
    };
    let ty = subject.ty(ctx);
    let known = is_list(ctx, ty).then(|| known_types(ctx, subject, context));
    let Some(types) = known.flatten() else {
        if !lists_types(ctx, ty) {
            require_type(ctx, "conforms_to", subject)?;
        }
        return Ok(test(subject));
    };
    let kind = TypeType::get(ctx).into();
    (types.iter())
        .map(|ty| Ok(test(type_shape(ctx, *ty, kind))))
        .reduce(|left, right| operator::get(ctx, ParamOp::BoolAnd, &[left?, right?]))
        .unwrap_or_else(|| Ok(bool_constant(ctx, BoolDomain::Bool, true)))
}

/// The type, or the list of types, the test `key` asks of, and the trait it asks
/// for. `None` for any other parameter.
pub fn conformance(ctx: &Context, key: ParamKey) -> Option<(ParamKey, &str)> {
    let asked = key.dyn_cast::<TypeConformsToTraitAttr>(ctx)?;
    Some((asked.type_value, asked.trait_name(ctx)?))
}

/// `IsTrivially{Movable,Copyable,Deinitable}[subject]` over a type, a `Bool`
/// the elaborator answers.
pub fn trivial(
    ctx: &Context,
    lifecycle: TrivialLifecycle,
    subject: ParamKey,
) -> Result<ParamKey, ParamError> {
    require_type(ctx, "IsTrivially*", subject)?;
    let type_value = subject;
    Ok(ParamKey::new(
        ctx,
        TypeIsTrivialAttr {
            lifecycle,
            type_value,
        },
    ))
}

fn require_type(ctx: &Context, operation: &str, subject: ParamKey) -> Result<(), ParamError> {
    let ty = subject.ty(ctx);
    if is_type(ctx, ty) {
        Ok(())
    } else {
        Err(ParamError::TypeMismatch {
            operation: operation.to_string(),
            expected: "a type".to_string(),
            found: spelled(ctx, ty),
        })
    }
}
