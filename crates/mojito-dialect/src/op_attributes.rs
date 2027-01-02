//! Reading and writing one attribute of an op.

use pliron::attribute::Attribute;
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::operation::Operation;

/// The attribute `op` holds at `key`, when it holds one of class `A`.
pub fn op_attr<A: Attribute + Clone>(
    ctx: &Context,
    op: Ptr<Operation>,
    key: &Identifier,
) -> Option<A> {
    op.deref(ctx).attributes.get::<A>(key).cloned()
}

/// Whether `op` holds an attribute of class `A` at `key`.
pub fn has_op_attr<A: Attribute>(ctx: &Context, op: Ptr<Operation>, key: &Identifier) -> bool {
    op.deref(ctx).attributes.get::<A>(key).is_some()
}

/// Hold `attr` at `key` on `op`, in place of what it held there.
pub fn set_op_attr<A: Attribute>(ctx: &Context, op: Ptr<Operation>, key: &Identifier, attr: A) {
    op.deref_mut(ctx).attributes.set(key.clone(), attr);
}
