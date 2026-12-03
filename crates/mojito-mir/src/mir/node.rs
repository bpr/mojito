//! The node handle MIR lowering reads a checked expression through: HIR's
//! tree for it and its checked node, whose op names its operands and whose
//! attributes are its facts ([`super::facts`]).

use mojito_checked::checked::{
    CheckedExpr, CheckedNodeId, CheckedOp, CheckedParamArg, CheckedTables, ImplicitOp,
    MaterializedTemporary,
};
use mojito_common::token::SourceSpan;
use mojito_hir::hir::HirExpr;
use mojito_types::origin::RefTy;
use mojito_types::param_expr::ParamExpr;

/// One checked expression as MIR lowers it: HIR's tree for it (its operands'
/// trees and the storage it denotes) and its checked node. Operand `i` is
/// `hir.children[i]`, in [`CheckedOp::operands`] order.
///
/// A use of an operand's value where it lies ([`ImplicitOp::is_use`]) is
/// its operand's handle carrying the use, as the consumer that takes the
/// operand applies it: a temporary held in a slot
/// ([`ImplicitOp::MaterializeTemporary`]) holds the operand's value at its
/// type, and the borrow that needs it stores the value there
/// ([`Node::materialized`]); a borrow, a copy, or an uncopied load is how
/// the consumer reads the operand ([`Node::uses`]); a reference result's
/// referent ([`ImplicitOp::ReadReference`]) is its call's handle carrying
/// the reference, which a value consumer reads through and a reference
/// consumer keeps ([`Node::read_reference`]); an assertion ahead of the
/// operand's op ([`ImplicitOp::ParamAssert`]) is its operand's handle,
/// which emits it where it lowers its own op ([`Node::assertions`]); the
/// parameter constant of a lifted expression
/// ([`CheckedOp::ParamConstant`]'s `lifted`) is the expression's handle
/// carrying the application, which a compile-time position reads and an
/// ordinary operand position computes in place
/// ([`Node::lifted_application`]). An implicit operation's operand carries
/// the uses and the lift of the operations over it.
#[derive(Clone, Copy)]
pub(super) struct Node<'a> {
    pub(super) hir: &'a HirExpr,
    pub(super) checked: &'a CheckedExpr,
    tables: &'a CheckedTables,
    temporary: Option<MaterializedTemporary>,
    reference: Option<&'a RefTy>,
    /// The outermost of the assertions over this node's op.
    asserted: Option<&'a HirExpr>,
    /// The application of the parameter constant over this node.
    lifted: Option<&'a ParamExpr>,
    uses: Uses,
}

impl<'a> Node<'a> {
    /// The handle of HIR expression `hir`, whose node `tables` holds.
    pub(super) fn new(hir: &'a HirExpr, tables: &'a CheckedTables) -> Self {
        let checked = tables
            .expression(hir.node)
            .expect("a HIR expression names a node of its tables");
        if let CheckedOp::ParamConstant {
            value,
            lifted: Some(_),
            ..
        } = &checked.op
            && let Some(operand) = hir.children.first()
        {
            return Self {
                lifted: Some(value),
                ..Self::new(operand, tables)
            };
        }
        if let CheckedOp::Implicit { op, .. } = &checked.op
            && let Some(operand) = hir.children.first()
        {
            if let ImplicitOp::MaterializeTemporary(temporary) = op {
                return Self {
                    temporary: Some(*temporary),
                    ..Self::new(operand, tables)
                };
            }
            if let ImplicitOp::ReadReference { reference } = op {
                return Self {
                    reference: Some(reference),
                    ..Self::new(operand, tables)
                };
            }
            if let ImplicitOp::ParamAssert { .. } = op {
                return Self {
                    asserted: Some(hir),
                    ..Self::new(operand, tables)
                };
            }
            if let Some(uses) = Uses::of(op) {
                let held = Self::new(operand, tables);
                return Self {
                    uses: uses.or(held.uses),
                    ..held
                };
            }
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
            reference: None,
            asserted: None,
            lifted: None,
            uses: Uses::default(),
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
            CheckedOp::Implicit { op, .. } => {
                let operand = self.operand(0)?;
                Some((
                    op,
                    Self {
                        uses: self.uses.or(operand.uses),
                        lifted: self.lifted.or(operand.lifted),
                        ..operand
                    },
                ))
            }
            _ => None,
        }
    }

    /// How this node's consumer takes its value: the uses over it and
    /// those over the value its implicit operations apply to.
    pub(super) fn uses(self) -> Uses {
        self.implicit()
            .map_or(self.uses, |(_, operand)| self.uses.or(operand.uses()))
    }

    /// This handle with no copy over it: the value a consumer that copies
    /// the operand on its own takes.
    pub(super) const fn uncopied(self) -> Self {
        Self {
            uses: Uses {
                copy: false,
                ..self.uses
            },
            ..self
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

    /// The reference this node's call returns by its `ref` result
    /// convention, whose referent the node's value is
    /// ([`ImplicitOp::ReadReference`]): its own, else that of the value an
    /// implicit operation on it applies to.
    pub(super) fn read_reference(self) -> Option<&'a RefTy> {
        self.reference.or_else(|| {
            self.implicit()
                .and_then(|(_, operand)| operand.read_reference())
        })
    }

    /// The anonymous owner of the slot this node's temporary is held in
    /// ([`Self::materialized`]).
    pub(super) fn materialized_owner(self) -> Option<mojito_types::origin::OwnerId> {
        self.materialized().map(|temporary| temporary.owner)
    }

    /// The `kgen.param.assert`s ahead of this node's own op, innermost
    /// first, each its `Bool` parameter value and message
    /// ([`ImplicitOp::ParamAssert`]).
    pub(super) fn assertions(self) -> Vec<(&'a ParamExpr, &'a str)> {
        let mut assertions = Vec::new();
        let mut wrapper = self.asserted;
        while let Some(hir) = wrapper
            && let Some(CheckedExpr {
                op:
                    CheckedOp::Implicit {
                        op: ImplicitOp::ParamAssert { value, message },
                        ..
                    },
                ..
            }) = self.tables.expression(hir.node)
        {
            assertions.push((value, message.as_str()));
            wrapper = hir.children.first();
        }
        assertions.reverse();
        assertions
    }

    /// The application of the function the check lifted this node's
    /// expression to: the value of the parameter constant over it
    /// ([`CheckedOp::ParamConstant`]'s `lifted`), or over a node whose
    /// implicit operations apply to it.
    pub(super) const fn lifted_application(self) -> Option<&'a ParamExpr> {
        self.lifted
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

    /// The object of a member read, subscript, or method call, or the
    /// storage of a variant payload projection.
    pub(super) fn object(self) -> Option<Self> {
        match self.op() {
            CheckedOp::Member { object, .. }
            | CheckedOp::Index { object, .. }
            | CheckedOp::MethodCall { object, .. }
            | CheckedOp::MultiIndex { object, .. } => self.operand_of(*object),
            CheckedOp::Variant {
                op: mojito_checked::checked::VariantOp::Project { .. },
                operands,
                ..
            } => self.operand_of(*operands.first()?),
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

    /// Whether this is a slice literal ([`CheckedOp::SliceLiteral`]).
    pub(super) const fn is_slice_literal(self) -> bool {
        matches!(self.op(), CheckedOp::SliceLiteral { .. })
    }

    /// The slice literal a one-index subscript's index is, when it is one.
    pub(super) fn slice_index(self) -> Option<Self> {
        self.index().filter(|index| index.is_slice_literal())
    }

    /// The callee of an invocation.
    pub(super) fn callee(self) -> Option<Self> {
        match self.op() {
            CheckedOp::Invoke { callee, .. } => self.operand_of(*callee),
            _ => None,
        }
    }

    /// The positional arguments of a call, invocation, or method call, or
    /// the operands of a builtin MLIR op, an address builtin, or a variant
    /// storage op.
    pub(super) fn args(self) -> Vec<Self> {
        match self.op() {
            CheckedOp::Call { args, .. }
            | CheckedOp::Invoke { args, .. }
            | CheckedOp::MethodCall { args, .. }
            | CheckedOp::Mlir { operands: args, .. }
            | CheckedOp::Address { operands: args, .. }
            | CheckedOp::Variant { operands: args, .. } => args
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

    /// The place whose address `__get_mvalue_as_litref(place)` takes: its
    /// one operand.
    pub(super) fn place_address_operand(self) -> Option<Self> {
        self.args().first().copied()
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

/// How a node's consumer takes its value ([`ImplicitOp::Borrow`],
/// [`ImplicitOp::Copy`], [`ImplicitOp::LoadNoCopy`]), and how a call
/// passes it as an argument ([`ImplicitOp::Retain`], [`ImplicitOp::Read`],
/// [`ImplicitOp::Consume`]).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Uses {
    /// A borrow of the place, and whether it is mutable.
    pub(super) borrow: Option<bool>,
    /// An independent copy of the place.
    pub(super) copy: bool,
    /// An uncopied compile-time load.
    pub(super) load_no_copy: bool,
    /// A `mut` or `ref` argument kept at its caller place.
    pub(super) retain: bool,
    /// A `read` argument: whether its call reads its place in place, and
    /// whether it passes it by address.
    pub(super) read: Option<ReadPassing>,
    /// A `deinit` receiver, and whether its call consumes it by address.
    pub(super) consume: Option<bool>,
}

/// How a call passes a `read` argument ([`ImplicitOp::Read`]).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct ReadPassing {
    pub(super) in_place: bool,
    pub(super) by_address: bool,
}

impl Uses {
    /// Both `self`'s uses and `other`'s: a passing either answers by value
    /// or in place answers so.
    const fn or(self, other: Self) -> Self {
        Self {
            borrow: match self.borrow {
                Some(mutable) => Some(mutable),
                None => other.borrow,
            },
            copy: self.copy || other.copy,
            load_no_copy: self.load_no_copy || other.load_no_copy,
            retain: self.retain || other.retain,
            read: match (self.read, other.read) {
                (Some(read), Some(other)) => Some(ReadPassing {
                    in_place: read.in_place || other.in_place,
                    by_address: read.by_address && other.by_address,
                }),
                (Some(read), None) | (None, Some(read)) => Some(read),
                (None, None) => None,
            },
            consume: match (self.consume, other.consume) {
                (Some(by_address), Some(other)) => Some(by_address && other),
                (Some(by_address), None) | (None, Some(by_address)) => Some(by_address),
                (None, None) => None,
            },
        }
    }

    /// The use operation `op` is: `None` when it is no borrow, copy,
    /// uncopied load, or argument passing.
    const fn of(op: &ImplicitOp) -> Option<Self> {
        let none = Self {
            borrow: None,
            copy: false,
            load_no_copy: false,
            retain: false,
            read: None,
            consume: None,
        };
        match op {
            ImplicitOp::Borrow { mutable } => Some(Self {
                borrow: Some(*mutable),
                ..none
            }),
            ImplicitOp::Copy => Some(Self { copy: true, ..none }),
            ImplicitOp::LoadNoCopy => Some(Self {
                load_no_copy: true,
                ..none
            }),
            ImplicitOp::Retain => Some(Self {
                retain: true,
                ..none
            }),
            ImplicitOp::Read {
                in_place,
                by_address,
            } => Some(Self {
                read: Some(ReadPassing {
                    in_place: *in_place,
                    by_address: *by_address,
                }),
                ..none
            }),
            ImplicitOp::Consume { by_address } => Some(Self {
                consume: Some(*by_address),
                ..none
            }),
            _ => None,
        }
    }
}
