//! The canonicalizing constructors of the propositions over parameters.
//!
//! They are whether two parameters are one (upstream's
//! `ParamIdenticalAttr::get`), whether a type conforms to a trait
//! (`TypeConformsToTraitAttr::get`), and whether a lifecycle member of a type
//! does nothing.
//!
//! `mojito_types::param_expr::ParamContext::{identical, conforms, trivial}`
//! are the check's copies, and a change to one goes in both.

use pliron::context::Context;
use pliron::uniqued_any::Uniqued;

use mojito_types::param_expr::ParamError;
use mojito_types::param_expr::domain::BoolDomain;

use super::boolean::{bool_constant, domain_type};
use super::domain::{is_type, spelled};
use super::{ParamKey, ParamPayload, PayloadLifecycle, PayloadNode, order};

/// Whether `left` and `right` are one parameter value, a `Bool`. Two
/// constants compare by value, whatever types them. This is not the numeric
/// `==`, since types, arguments, and float bits compare here.
pub fn identical(ctx: &Context, left: ParamKey, right: ParamKey) -> ParamKey {
    let decided = |value| bool_constant(ctx, BoolDomain::Bool, value);
    if order::same(ctx, left, right) {
        return decided(true);
    }
    let constant = |key: ParamKey| key.get(ctx).node.as_constant();
    if let (Some(left), Some(right)) = (constant(left), constant(right)) {
        return decided(order::same_value(ctx, left, right));
    }
    let (left, right) = order::ordered(ctx, left, right);
    proposition(ctx, PayloadNode::Identical(left, right))
}

/// `conforms_to(subject, trait_name)` over a type, a `Bool` the elaborator
/// answers.
pub fn conforms(
    ctx: &Context,
    subject: ParamKey,
    trait_name: &str,
) -> Result<ParamKey, ParamError> {
    require_type(ctx, "conforms_to", subject)?;
    let node = PayloadNode::Conforms {
        subject,
        trait_name: trait_name.to_string(),
    };
    Ok(proposition(ctx, node))
}

/// `IsTrivially{Movable,Copyable,Deinitable}[subject]` over a type, a `Bool`
/// the elaborator answers.
pub fn trivial(
    ctx: &Context,
    lifecycle: PayloadLifecycle,
    subject: ParamKey,
) -> Result<ParamKey, ParamError> {
    require_type(ctx, "IsTrivially*", subject)?;
    Ok(proposition(
        ctx,
        PayloadNode::Trivial { lifecycle, subject },
    ))
}

fn proposition(ctx: &Context, node: PayloadNode) -> ParamKey {
    let ty = domain_type(ctx, BoolDomain::Bool);
    Uniqued::new(ctx, ParamPayload { ty, node })
}

fn require_type(ctx: &Context, operation: &str, subject: ParamKey) -> Result<(), ParamError> {
    let ty = subject.get(ctx).ty;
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
