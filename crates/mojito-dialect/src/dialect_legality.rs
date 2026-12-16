//! Check IR for [`DialectLegality`]: Pliron's `dialect_legality` module
//! (pliron#337), which no Pliron release carries yet.
//!
//! The names, signatures, and messages are Pliron's, so R3199 swaps this
//! module for Pliron's own by changing the import alone.
//!
//! Entry points:
//! - [`check_dialect_legality`]: checks an operation and its nested IR for
//!   legality.
//! - [`LegalityCheckPass`]: [`check_dialect_legality`] as a [`Pass`].

use pliron::attribute::{Attribute, AttributeDict};
use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::graph::walkers::interruptible::immutable::walk_op;
use pliron::graph::walkers::interruptible::{WalkResult, walk_advance, walk_break};
use pliron::graph::walkers::{IRNode, WALKCONFIG_PREORDER_FORWARD};
use pliron::identifier::Identifier;
use pliron::input_error;
use pliron::location::Location;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::printable::Printable;
use pliron::result::{Error, Result};
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

/// Operation or block holding an attribute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttrContainer {
    Op(Ptr<Operation>),
    Block(Ptr<BasicBlock>),
}

/// Allowed operations, attributes and types.
pub trait DialectLegality {
    /// Is `op` allowed?
    fn is_op_legal(&self, ctx: &Context, op: Ptr<Operation>) -> bool;

    /// Are values of type `ty` allowed?
    fn is_type_legal(&self, _ctx: &Context, _ty: TypeHandle) -> bool {
        true
    }

    /// Is `(name, attr)` in `container` allowed?
    fn is_attr_legal(
        &self,
        _ctx: &Context,
        _container: AttrContainer,
        _name: &Identifier,
        _attr: &dyn Attribute,
    ) -> bool {
        true
    }
}

/// A report on disallowed operations, attributes or types.
#[derive(Debug, thiserror::Error)]
pub enum DialectLegalityErr {
    #[error("operation {0} is not allowed")]
    IllegalOp(String),
    #[error("value {value} has type {ty}, which is not allowed")]
    IllegalType { value: String, ty: String },
    #[error("attribute {name} = {attr} is not allowed")]
    IllegalAttr { name: String, attr: String },
}

/// Check [`legality`](DialectLegality) of `root` and its nested IR.
///
/// An error is reported on the first encounter of
/// - an illegal operation
/// - an illegal attribute of an operation or block
/// - an operation result or block argument with an illegal type
pub fn check_dialect_legality<L: DialectLegality + ?Sized>(
    ctx: &Context,
    legality: &L,
    root: Ptr<Operation>,
) -> Result<()> {
    let mut state = legality;
    let callback = |ctx: &Context, legality: &mut &L, node: IRNode| -> WalkResult<Error> {
        match node {
            IRNode::Operation(op) => {
                if !legality.is_op_legal(ctx, op) {
                    return walk_break(input_error!(
                        op.deref(ctx).loc().clone(),
                        DialectLegalityErr::IllegalOp(Operation::get_opid(op, ctx).to_string())
                    ));
                }
                let op_ref = op.deref(ctx);
                check_attributes(
                    ctx,
                    *legality,
                    AttrContainer::Op(op),
                    &op_ref.attributes,
                    op_ref.loc(),
                )?;
                check_values(ctx, *legality, op_ref.results())?;
            }
            IRNode::BasicBlock(block) => {
                let block_ref = block.deref(ctx);
                check_attributes(
                    ctx,
                    *legality,
                    AttrContainer::Block(block),
                    &block_ref.attributes,
                    block_ref.loc(),
                )?;
                check_values(ctx, *legality, block_ref.arguments())?;
            }
            IRNode::Region(_) => {}
        }
        walk_advance()
    };
    match walk_op(
        ctx,
        &mut state,
        &WALKCONFIG_PREORDER_FORWARD,
        root,
        callback,
    ) {
        WalkResult::Break(err) => Err(err),
        WalkResult::Continue(_) => Ok(()),
    }
}

/// Run [`check_dialect_legality`] as a [`Pass`].
pub struct LegalityCheckPass<L: DialectLegality> {
    name: &'static str,
    legality: L,
}

impl<L: DialectLegality> LegalityCheckPass<L> {
    pub const fn new(name: &'static str, legality: L) -> Self {
        Self { name, legality }
    }
}

impl<L: DialectLegality> Pass for LegalityCheckPass<L> {
    fn name(&self) -> &str {
        self.name
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        check_dialect_legality(ctx, &self.legality, op)?;
        Ok(PassResult::default())
    }
}

fn check_values<L: DialectLegality + ?Sized>(
    ctx: &Context,
    legality: &L,
    values: impl Iterator<Item = Value>,
) -> WalkResult<Error> {
    for value in values {
        let ty = value.get_type(ctx);
        if !legality.is_type_legal(ctx, ty) {
            return walk_break(input_error!(
                value.loc(ctx),
                DialectLegalityErr::IllegalType {
                    value: value.disp(ctx).to_string(),
                    ty: ty.disp(ctx).to_string(),
                }
            ));
        }
    }
    walk_advance()
}

fn check_attributes<L: DialectLegality + ?Sized>(
    ctx: &Context,
    legality: &L,
    container: AttrContainer,
    attributes: &AttributeDict,
    loc: &Location,
) -> WalkResult<Error> {
    for (name, attr) in &attributes.0 {
        if !legality.is_attr_legal(ctx, container, name, &**attr) {
            return walk_break(input_error!(
                loc.clone(),
                DialectLegalityErr::IllegalAttr {
                    name: name.to_string(),
                    attr: attr.disp(ctx).to_string(),
                }
            ));
        }
    }
    walk_advance()
}

#[cfg(test)]
mod tests;
