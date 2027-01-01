//! A checked expression as the tree of its operands, and the place it denotes.

use mojito_checked::ast_type::AstType;
use mojito_checked::checked::{
    CheckedExpr, CheckedNodeId, CheckedOp, CheckedParamArg, CheckedTables, ImplicitOp, VariantOp,
};
use mojito_common::owner::OwnerId;

/// One checked expression as the emitter reads it: its node, which carries its
/// op and attributes, with its operands' trees and the storage it denotes.
#[derive(Debug, Clone)]
pub struct ExprTree {
    pub node: CheckedNodeId,
    /// The checked operands' trees, in [`CheckedOp::operands`] order.
    pub children: Vec<Self>,
    /// Fully checked place shape when this expression denotes storage. This is
    /// independent of runtime `VarId` assignment and survives name shadowing.
    pub place: Option<ExprPlace>,
}

impl ExprTree {
    /// Expression `id` of `tables`: the node, its operands' trees, and the
    /// place it denotes.
    ///
    /// # Panics
    ///
    /// When `id` is no node of `tables`.
    pub fn of(tables: &CheckedTables, id: CheckedNodeId) -> Self {
        let node = tables
            .expression(id)
            .expect("a checked operand names a node of its tables");
        Self {
            node: id,
            children: node
                .op
                .operands()
                .into_iter()
                .map(|operand| Self::of(tables, operand))
                .collect(),
            place: ExprPlace::of(tables, node),
        }
    }
}

/// The storage an expression denotes.
#[derive(Debug, Clone, Copy)]
pub struct ExprPlace {
    /// The checked binding it is rooted at.
    pub owner: OwnerId,
    /// Whether it is the whole of that binding's storage, and no part of it.
    pub whole: bool,
    pub ty: AstType,
}

impl ExprPlace {
    /// The place checked expression `node` of `tables` denotes.
    fn of(tables: &CheckedTables, node: &CheckedExpr) -> Option<Self> {
        match &node.op {
            CheckedOp::Identifier(..) => Some(Self {
                owner: node.binding?,
                whole: true,
                ty: node.place_ty?,
            }),
            CheckedOp::Member { object, .. } => Self::part_of(tables, *object, node),
            // A type-keyed accessor's key is an attribute: its place is
            // the accessor's reference result, never a part of its receiver.
            CheckedOp::Index {
                object,
                index: CheckedParamArg::Value(_),
                ..
            } => Self::part_of(tables, *object, node),
            // A storage's payload projection (`storage[T]` on a field,
            // `v[String]`) is the tagged payload place.
            CheckedOp::Variant {
                op: VariantOp::Project { .. },
                operands,
                ..
            } => Self::part_of(tables, *operands.first()?, node),
            // A `rebind` of a place denotes the place's storage; the emitter
            // retypes it to the rebind's target. A use of its operand's value
            // where it lies (a borrow, a copy, an uncopied load, a temporary's
            // slot) denotes the place its operand denotes.
            CheckedOp::Implicit { op, operand }
                if op.is_use() || matches!(op, ImplicitOp::Rebind { .. }) =>
            {
                Self::of(tables, tables.expression(*operand)?)
            }
            _ => None,
        }
    }

    /// The place `node` denotes as a part of the place `base` denotes.
    fn part_of(tables: &CheckedTables, base: CheckedNodeId, node: &CheckedExpr) -> Option<Self> {
        let base = Self::of(tables, tables.expression(base)?)?;
        Some(Self {
            owner: base.owner,
            whole: false,
            ty: node.place_ty?,
        })
    }
}
