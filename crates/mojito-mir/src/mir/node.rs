//! The node handle MIR lowering reads a checked expression through: HIR's
//! tree for it and its checked node, whose op names its operands and whose
//! attributes are its facts ([`super::facts`]).

use mojito_checked::checked::{
    CheckedExpr, CheckedNodeId, CheckedOp, CheckedParamArg, CheckedTables, ImplicitOp,
    MaterializedTemporary,
};
use mojito_common::token::SourceSpan;
use mojito_hir::hir::HirExpr;

/// One checked expression as MIR lowers it: HIR's tree for it (its operands'
/// trees and the storage it denotes) and its checked node. Operand `i` is
/// `hir.children[i]`, in [`CheckedOp::operands`] order.
///
/// A temporary held in a slot ([`ImplicitOp::MaterializeTemporary`]) is its
/// operand's handle holding the slot (`temporary`): the slot holds the
/// operand's value at its type, and the borrow that needs it, its consumer,
/// stores the value there ([`Node::materialized`]).
#[derive(Clone, Copy)]
pub(super) struct Node<'a> {
    pub(super) hir: &'a HirExpr,
    pub(super) checked: &'a CheckedExpr,
    tables: &'a CheckedTables,
    temporary: Option<MaterializedTemporary>,
}

impl<'a> Node<'a> {
    /// The handle of HIR expression `hir`, whose node `tables` holds.
    pub(super) fn new(hir: &'a HirExpr, tables: &'a CheckedTables) -> Self {
        let checked = tables
            .expression(hir.node)
            .expect("a HIR expression names a node of its tables");
        if let CheckedOp::Implicit {
            op: ImplicitOp::MaterializeTemporary(temporary),
            ..
        } = &checked.op
            && let Some(operand) = hir.children.first()
        {
            return Self {
                temporary: Some(*temporary),
                ..Self::new(operand, tables)
            };
        }
        debug_assert_eq!(
            hir.children
                .iter()
                .map(|child| child.node)
                .collect::<Vec<_>>(),
            checked.op.operands(),
            "a HIR expression's children are its node's operands"
        );
        Self {
            hir,
            checked,
            tables,
            temporary: None,
        }
    }

    pub(super) const fn id(self) -> CheckedNodeId {
        self.checked.id
    }

    /// The HIR expression's address, which keys per-occurrence lowering
    /// state for as long as the function's CFG lives.
    pub(super) fn address(self) -> usize {
        std::ptr::from_ref::<HirExpr>(self.hir) as usize
    }

    pub(super) const fn op(self) -> &'a CheckedOp {
        &self.checked.op
    }

    /// The implicit operation this node is, and the node whose value it
    /// applies to ([`CheckedOp::Implicit`]).
    pub(super) fn implicit(self) -> Option<(&'a ImplicitOp, Self)> {
        match self.op() {
            CheckedOp::Implicit { op, .. } => Some((op, self.operand(0)?)),
            _ => None,
        }
    }

    /// The slot this node's temporary is held in: its own, else that of
    /// the value an implicit operation on it applies to.
    pub(super) fn materialized(self) -> Option<MaterializedTemporary> {
        self.temporary.or_else(|| {
            self.implicit()
                .and_then(|(_, operand)| operand.materialized())
        })
    }

    /// The anonymous owner of the slot this node's temporary is held in
    /// ([`Self::materialized`]).
    pub(super) fn materialized_owner(self) -> Option<mojito_types::origin::OwnerId> {
        self.materialized().map(|temporary| temporary.owner)
    }

    /// The node this node's implicit operations apply to: itself when it
    /// is none.
    pub(super) fn core(self) -> Self {
        let mut node = self;
        while let Some((_, operand)) = node.implicit() {
            node = operand;
        }
        node
    }

    /// The occurrence this node was checked at.
    pub(super) fn location(self) -> SourceSpan {
        self.checked.location()
    }

    /// The operands' handles, in [`CheckedOp::operands`] order.
    pub(super) fn operands(self) -> impl Iterator<Item = Node<'a>> {
        self.hir
            .children
            .iter()
            .map(move |child| Self::new(child, self.tables))
    }

    pub(super) fn operand(self, index: usize) -> Option<Self> {
        self.hir
            .children
            .get(index)
            .map(|child| Self::new(child, self.tables))
    }

    /// The object of a member read, subscript, method call, or slice.
    pub(super) fn object(self) -> Option<Self> {
        match self.op() {
            CheckedOp::Member { object, .. }
            | CheckedOp::Index { object, .. }
            | CheckedOp::MethodCall { object, .. }
            | CheckedOp::Slice { object, .. }
            | CheckedOp::MultiIndex { object, .. } => self.operand_of(*object),
            _ => None,
        }
    }

    /// The run-time index of a subscript; a type-keyed subscript, whose
    /// key is its accessor's attribute, has none.
    pub(super) fn index(self) -> Option<Self> {
        match self.op() {
            CheckedOp::Index { index, .. } => self.param_value(index),
            _ => None,
        }
    }

    /// The callee of an invocation.
    pub(super) fn callee(self) -> Option<Self> {
        match self.op() {
            CheckedOp::Invoke { callee, .. } => self.operand_of(*callee),
            _ => None,
        }
    }

    /// The positional arguments of a call, invocation, or method call.
    pub(super) fn args(self) -> Vec<Self> {
        match self.op() {
            CheckedOp::Call { args, .. }
            | CheckedOp::Invoke { args, .. }
            | CheckedOp::MethodCall { args, .. } => args
                .iter()
                .filter_map(|argument| self.operand_of(*argument))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The keyword arguments of a call, invocation, or method call, with
    /// their names.
    pub(super) fn kwargs(self) -> Vec<(&'a str, Self)> {
        match self.op() {
            CheckedOp::Call { kwargs, .. }
            | CheckedOp::Invoke { kwargs, .. }
            | CheckedOp::MethodCall { kwargs, .. } => kwargs
                .iter()
                .filter_map(|kwarg| {
                    self.operand_of(kwarg.value)
                        .map(|value| (kwarg.name.as_str(), value))
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The argument a call binds from `source`: its positional or keyword
    /// argument at that index; `None` for a defaulted parameter.
    pub(super) fn argument_at(
        self,
        source: mojito_checked::checked::CheckedCallArgumentSource,
    ) -> Option<Self> {
        match source {
            mojito_checked::checked::CheckedCallArgumentSource::Positional(index) => {
                self.args().get(index).copied()
            }
            mojito_checked::checked::CheckedCallArgumentSource::Keyword(index) => {
                self.kwargs().get(index).map(|(_, value)| *value)
            }
            mojito_checked::checked::CheckedCallArgumentSource::Default => None,
        }
    }

    /// The place whose address a `Pointer(to=place)` or
    /// `__get_mvalue_as_litref(place)` takes: its `to=` keyword or its one
    /// positional argument.
    pub(super) fn place_address_operand(self) -> Option<Self> {
        self.kwargs()
            .first()
            .map(|(_, value)| *value)
            .or_else(|| self.args().first().copied())
    }

    /// The compile-time arguments of a call or invocation, in the order
    /// of the parameters they bind ([`mojito_checked::checked::CheckedParameter`]).
    pub(super) fn param_args(self) -> Vec<&'a CheckedParamArg> {
        match self.op() {
            CheckedOp::Call { param_args, .. } | CheckedOp::Invoke { param_args, .. } => {
                mojito_checked::checked::bracket_arguments(param_args).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The declared compile-time parameters of a call or invocation, each
    /// with the arguments bound to it.
    pub(super) fn parameters(self) -> &'a [mojito_checked::checked::CheckedParameter] {
        match self.op() {
            CheckedOp::Call { param_args, .. } | CheckedOp::Invoke { param_args, .. } => param_args,
            _ => &[],
        }
    }

    /// The value operand compile-time argument `argument` of this call
    /// passes, through its keyword; `None` for a type argument.
    pub(super) fn param_value(self, argument: &CheckedParamArg) -> Option<Self> {
        match argument {
            CheckedParamArg::Value(value) => self.operand_of(*value),
            CheckedParamArg::Named { value, .. } => self.param_value(value),
            CheckedParamArg::Attribute { .. } => None,
        }
    }

    /// The handle of operand node `id` of this node.
    pub(super) fn operand_of(self, id: CheckedNodeId) -> Option<Self> {
        self.hir
            .children
            .iter()
            .find(|child| child.node == id)
            .map(|child| Self::new(child, self.tables))
    }
}
