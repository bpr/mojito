//! A chained comparison, `a < b < c`, the counterpart of upstream's
//! `ChainedCmpOpNode::emitIR` and `emitNextCmp` (`ExprNodes.cpp`): `a < b and
//! b < c` with `b` evaluated once.
//!
//! Each link is the call of its dunder, a later one in the then arm of an
//! `hlcf.if` on the one before it. A link writes its right operand, then
//! converts and loads both of its operands as any call does
//! ([`crate::arguments`]), a reflected link's receiver being the right one. An
//! end of the chain is its one link's argument. A middle is written once and
//! held unconverted for both of its links ([`Middle`]), each of which converts
//! it as its own check froze, and takes it where it lies. After the first link
//! the first middle becomes an owned temporary: a place is copied, and a
//! temporary, or what a `^` names, stays. Later middles stay as they were
//! written.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_ast::ast::{ArgConvention, InfixOp};
use mojito_checked::checked::{
    CheckedCallArgumentSource, CheckedCallContract, CheckedCallValueAdjustment, CheckedCompareLink,
    CheckedExpr, CheckedOp, ConversionSource,
};
use mojito_common::slot::VarId;
use mojito_dialect::hlcf::ops::{IfOp, YieldOp, new_op};
use mojito_dialect::lit::types::OriginMutSlot;
use mojito_dialect::place::Place;
use mojito_dialect::type_facts::owns_droppable_storage;

use crate::arguments::Argument;
use crate::calls::{CallInvalidation, CallTail, child};
use crate::emitter::{EmitError, Emitter};
use crate::expr_tree::ExprTree;
use crate::operand_bindings::{
    OperandBinding, lends_argument, lends_receiver, receiver_by_address,
};
use crate::pair_reads::{HeldRead, PairRead};
use crate::receivers::{Address, Receiver};
use crate::values::{AnyValue, MRValue, Uses};

impl<'a> Emitter<'a> {
    /// Chained comparison `node`, which `expression` evaluates. A raising
    /// chain, a membership link, and a link no dunder answers are refused.
    pub fn compare_chain(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        node: &CheckedExpr,
    ) -> Result<Value, EmitError> {
        let CheckedOp::Compare { first, rest, links } = &node.op else {
            return self.refuse("expr.Compare");
        };
        if node.effects.raises.is_some() {
            return self.refuse("operator.raises");
        }
        if (rest.iter()).any(|(op, _)| matches!(op, InfixOp::In | InfixOp::NotIn)) {
            return self.refuse("operator.compare_chain_contains");
        }
        if links.len() != rest.len() {
            return self.refuse("operator.compare_chain_builtin");
        }
        let (Some(first), Some(rest)) = (
            child(expression, *first),
            (rest.iter())
                .map(|(_, operand)| child(expression, *operand))
                .collect::<Option<Vec<_>>>(),
        ) else {
            return self.refuse("expr.Compare");
        };
        let links = (links.iter())
            .map(|link| self.link(link))
            .collect::<Result<Vec<_>, _>>()?;
        let Some(link) = links.first() else {
            return self.refuse("expr.Compare");
        };
        let chain = Chain {
            node,
            links: &links,
            operands: std::iter::once(first).chain(rest).collect(),
        };
        let left = self.write_end(ctx, link, first, false)?;
        self.chain_link(ctx, &chain, 0, Side::End(left))
    }

    /// Link `index` of `chain`, its left operand `left` already written, and
    /// every link after it, in the `hlcf.if` this one's result selects.
    fn chain_link<'e>(
        &mut self,
        ctx: &mut Context,
        chain: &Chain<'_, 'e>,
        index: usize,
        left: Side<'e>,
    ) -> Result<Value, EmitError>
    where
        'a: 'e,
    {
        let link = &chain.links[index];
        let (left_operand, operand) = (chain.operands[index], chain.operands[index + 1]);
        let last = index + 1 == chain.links.len();
        let (right, middle) = if last {
            (Side::End(self.write_end(ctx, link, operand, true)?), None)
        } else {
            let middle = match self.hold_pair_read(ctx, operand)? {
                Some(read) => Middle::Read(read),
                None => self.write_middle(ctx, operand)?,
            };
            (Side::Middle(middle.clone()), Some(middle))
        };
        let sides = [(left_operand, left, false), (operand, right, true)];
        let compared = self.compare(ctx, chain.node, link, sides)?;
        let Some(middle) = middle else {
            return Ok(compared);
        };
        let middle = if index == 0 {
            self.owned_middle(ctx, operand, middle)?
        } else {
            middle
        };
        let result_ty = link.contract.result_ty.0;
        let built = IfOp::new(ctx, compared, vec![result_ty], 0).get_operation();
        self.in_region(ctx, (built, 0), |this, ctx| {
            let value = this.chain_link(ctx, chain, index + 1, Side::Middle(middle))?;
            this.flush_anchors(ctx)?;
            this.yield_link(ctx, value);
            Ok::<_, EmitError>(())
        })?;
        self.in_region(ctx, (built, 1), |this, ctx| this.yield_link(ctx, compared));
        let result = self.fresh(&chain.node.location(), None);
        self.define(ctx, built, &[result]);
        let value = built.deref(ctx).get_result(0);
        self.value_tys.insert(value, result_ty);
        Ok(value)
    }

    /// The call of `link`'s dunder, in chain `node`, on `sides`, its left and
    /// its right operand, each with whether it is the right one: both
    /// converted, then both loaded, the receiver first.
    fn compare<'e>(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        link: &Link<'_>,
        mut sides: [(&'e ExprTree, Side<'e>, bool); 2],
    ) -> Result<Value, EmitError>
    where
        'a: 'e,
    {
        let location = node.location();
        let contract = link.contract;
        if link.checked.reflected {
            sides.reverse();
        }
        let argument = sides[1].0;
        let mut converted = Vec::with_capacity(sides.len());
        for (operand, side, right) in sides {
            converted.push(match side {
                Side::End(argument) => argument,
                Side::Middle(middle) => {
                    self.middle_argument(ctx, link, (operand, middle), right)?
                }
            });
        }
        let (operands, write_backs) = self.arguments_as_written(ctx, converted)?;
        let callee = self.method_callee(link.target)?;
        let invalidations = std::iter::once(CallInvalidation {
            facts: link.checked.interior_invalidations.clone(),
            site: location.clone(),
        })
        .chain(
            lends_argument(contract)
                .then(|| self.evaluation_invalidation(argument))
                .flatten(),
        )
        .collect();
        let result_ty = contract.result_ty.0;
        let target = self.method_call_target(
            ctx,
            (contract, &link.checked.instantiated_args),
            callee,
            (operands[0], 1, None),
            result_ty,
        )?;
        let dest = self.fresh(&location, None);
        self.call_op(
            ctx,
            target,
            operands,
            (dest, result_ty),
            CallTail {
                invalidations,
                write_backs,
                ..CallTail::default()
            },
        )
    }

    /// The end `operand` of a chain, `link`'s right operand when `right`, as
    /// that link's dunder binds it.
    fn write_end<'e>(
        &mut self,
        ctx: &mut Context,
        link: &Link<'_>,
        operand: &'e ExprTree,
        right: bool,
    ) -> Result<Argument<'e>, EmitError>
    where
        'a: 'e,
    {
        if right == link.checked.reflected {
            let passing = (link.checked.receiver_by_value, link.lends_immutably);
            return self.write_receiver_as(ctx, link.contract, operand, passing);
        }
        let source = CheckedCallArgumentSource::Positional(0);
        let binding = OperandBinding::of_argument(link.contract, source);
        self.write_argument(ctx, operand, binding)
    }

    /// Middle `operand`, the read `read` of an accessor pair, `link`'s right
    /// operand when `right`, as that link's dunder binds it.
    fn read_end<'e>(
        &mut self,
        ctx: &mut Context,
        link: &Link<'_>,
        (operand, read): (&'e ExprTree, HeldRead<'e>),
        right: bool,
    ) -> Result<Argument<'e>, EmitError>
    where
        'a: 'e,
    {
        let read = PairRead::Held(read);
        if right == link.checked.reflected {
            let passing = (link.checked.receiver_by_value, link.lends_immutably);
            let receiver = (operand, Some(read));
            return self.write_receiver_read(ctx, link.contract, receiver, passing);
        }
        let source = CheckedCallArgumentSource::Positional(0);
        let binding = OperandBinding::of_argument(link.contract, source);
        Ok(self.read_argument(operand, binding, read))
    }

    /// Middle `operand`, held as `middle`, its getter called when it is the read
    /// of an accessor pair ([`Self::write_middle`]).
    fn read_pair_middle<'e>(
        &mut self,
        ctx: &mut Context,
        operand: &ExprTree,
        middle: Middle<'e>,
    ) -> Result<Middle<'e>, EmitError> {
        match middle {
            Middle::Read(read) => self.load_pair_read(ctx, PairRead::Held(read), |this, ctx| {
                this.write_middle(ctx, operand)
            }),
            middle => Ok(middle),
        }
    }

    /// Middle `operand`, written where it is spelled, and held for both of its
    /// links by the class of its value: a place, or what a reference a call
    /// returned refers to, where it lies; what a `^` names, and a temporary, in
    /// the storage that owns it; any other value in its register.
    fn write_middle(
        &mut self,
        ctx: &mut Context,
        operand: &ExprTree,
    ) -> Result<Middle<'static>, EmitError> {
        let operand = self.untransferred(operand);
        let refers = self.read_reference(operand).is_some();
        if self.takes_ops(operand) || (self.reaches_reference_result(operand) && !refers) {
            return Ok(Middle::Lent(self.lvalue(ctx, operand)?));
        }
        let handled = self.handled(operand);
        if !refers && let Some(slot) = self.own_result_slot(ctx, handled)? {
            return Ok(Middle::Owned(self.slot_root(slot)));
        }
        let written = if refers {
            self.uncopied_reference(ctx, operand)?
        } else {
            self.write_value(ctx, operand)?
        };
        if let Some(place) = written.value.borrowed_place() {
            return Ok(Middle::Lent(place.clone()));
        }
        match written.value {
            AnyValue::Memory(MRValue::Slot { slot, .. } | MRValue::View { slot, .. }) => {
                Ok(Middle::Owned(self.slot_root(slot)))
            }
            AnyValue::Memory(MRValue::Place(place)) => Ok(Middle::Owned(place)),
            _ => {
                let value = self.load_written(ctx, operand, written, Uses::default())?;
                if let Some(slot) = self.result_storage(ctx, handled, value)? {
                    return Ok(Middle::Owned(self.slot_root(slot)));
                }
                self.held_middle(ctx, operand, value)
            }
        }
    }

    /// `value`, middle `operand`, held for a later link: in a hidden
    /// `$chain_middle_r<N>` slot when it owns droppable storage, which ends
    /// with the chain, else in its register.
    fn held_middle(
        &mut self,
        ctx: &mut Context,
        operand: &ExprTree,
        value: Value,
    ) -> Result<Middle<'static>, EmitError> {
        let Some(ty) = (self.value_or_node_ty(value, self.tables.held(operand.node)))
            .filter(|ty| owns_droppable_storage(ctx, *ty))
        else {
            return Ok(Middle::Value(value));
        };
        let slot = self.middle_slot(ctx, value, ty)?;
        Ok(Middle::Owned(self.slot_root(slot)))
    }

    /// First middle `operand`, held as `middle`, once the first link has read
    /// it: an owned temporary, a place's being its copy.
    fn owned_middle<'e>(
        &mut self,
        ctx: &mut Context,
        operand: &ExprTree,
        middle: Middle<'e>,
    ) -> Result<Middle<'e>, EmitError> {
        let place = match self.read_pair_middle(ctx, operand, middle)? {
            Middle::Lent(place) => place,
            middle => return Ok(middle),
        };
        let read = self.read_middle(ctx, operand, &place)?;
        match self.value_tys.get(&read).copied() {
            Some(ty) if owns_droppable_storage(ctx, ty) => {
                let Some(node) = self.tables.expression(self.tables.held(operand.node)) else {
                    return self.refuse("expr.unchecked");
                };
                let copied = self.copy_read(ctx, read, ty, (&node.location(), None))?;
                self.held_middle(ctx, operand, copied)
            }
            _ => Ok(Middle::Value(read)),
        }
    }

    /// Middle `operand` of chain link `link`, its right operand when `right`,
    /// held as `middle`, as the dunder takes it: converted as the link's check
    /// froze, or a place the dunder owns copied; then in the storage the dunder
    /// takes by address, or consumes.
    fn middle_argument<'e>(
        &mut self,
        ctx: &mut Context,
        link: &Link<'_>,
        (operand, middle): (&'e ExprTree, Middle<'e>),
        right: bool,
    ) -> Result<Argument<'e>, EmitError>
    where
        'a: 'e,
    {
        let middle = match middle {
            Middle::Read(read) if link.adjustments(right).is_empty() => {
                return self.read_end(ctx, link, (operand, read), right);
            }
            middle => self.read_pair_middle(ctx, operand, middle)?,
        };
        let taken = link.taken(right);
        let adjustments = link.adjustments(right);
        let middle = match middle {
            middle if !adjustments.is_empty() => {
                let converted = self.converted_middle(ctx, link, (operand, middle), right)?;
                Middle::Value(converted)
            }
            Middle::Lent(place) if taken.consumed => {
                let read = self.read_middle(ctx, operand, &place)?;
                let (Some(ty), Some(node)) = (
                    self.value_tys.get(&read).copied(),
                    self.tables.expression(operand.node),
                ) else {
                    return self.refuse("expr.untyped");
                };
                Middle::Value(self.copy_read(ctx, read, ty, (&node.location(), None))?)
            }
            middle => middle,
        };
        let place = match middle {
            Middle::Owned(place) | Middle::Lent(place) => place,
            Middle::Read(_) => return self.refuse("operator.unread_pair"),
            Middle::Value(value) => match &taken.address {
                Some(_) if self.is_reference(ctx, value) => {
                    return Ok(Argument::built(operand, value));
                }
                Some(address) => {
                    let held = self.tables.held(operand.node);
                    let Some(ty) = self.value_or_node_ty(value, held) else {
                        return self.refuse("expr.untyped");
                    };
                    if address.mutability == OriginMutSlot::Known(false) {
                        let reference = self.materialize_in_slot(ctx, operand, value, ty)?;
                        return Ok(Argument::built(operand, reference));
                    }
                    if !taken.consumed {
                        return self.refuse("operator.compare_chain_mut_value");
                    }
                    let slot = self.middle_slot(ctx, value, ty)?;
                    self.slot_root(slot)
                }
                None => return Ok(Argument::built(operand, value)),
            },
        };
        let receiver = Receiver::at(
            (operand, self.handled(operand)),
            place,
            (taken.address, taken.consumed),
        );
        Ok(Argument::received(operand, receiver))
    }

    /// Middle `operand`, held as `middle`, through the adaptations `link`'s
    /// check froze of its right operand when `right`: read by address where it
    /// lies when its conversion's constructor does so, else by value.
    fn converted_middle(
        &mut self,
        ctx: &mut Context,
        link: &Link<'_>,
        (operand, middle): (&ExprTree, Middle<'_>),
        right: bool,
    ) -> Result<Value, EmitError> {
        let Some(node) = self.tables.expression(self.tables.held(operand.node)) else {
            return self.refuse("expr.unchecked");
        };
        let location = node.location();
        let adjustments = link.adjustments(right);
        let by_address = matches!(
            adjustments.first(),
            Some(CheckedCallValueAdjustment::ImplicitConversion(conversion))
                if conversion.source != ConversionSource::Owned
        );
        let source = match middle {
            Middle::Read(_) => return self.refuse("operator.unread_pair"),
            Middle::Owned(place) | Middle::Lent(place) => {
                let wanted = by_address.then_some(OriginMutSlot::Known(false));
                self.receiver_of_place(ctx, &place, (&location, node), wanted)?
            }
            Middle::Value(value) => match self.value_or_node_ty(value, node.id) {
                Some(ty) if by_address => self.materialize_in_slot(ctx, operand, value, ty)?,
                _ => value,
            },
        };
        self.value_adjustments(ctx, adjustments, (source, &location))
    }

    /// The value middle `operand` has at `place`.
    fn read_middle(
        &mut self,
        ctx: &mut Context,
        operand: &ExprTree,
        place: &Place,
    ) -> Result<Value, EmitError> {
        let Some(node) = self.tables.expression(self.tables.held(operand.node)) else {
            return self.refuse("expr.unchecked");
        };
        self.receiver_of_place(ctx, place, (&node.location(), node), None)
    }

    /// The hidden `$chain_middle_r<N>` slot holding `owned`, register `N`, of
    /// type `ty`.
    fn middle_slot(
        &mut self,
        ctx: &mut Context,
        owned: Value,
        ty: TypeHandle,
    ) -> Result<VarId, EmitError> {
        let Some(reg) = self.value_regs.get(&owned).copied() else {
            return self.refuse("expr.unnumbered");
        };
        self.hidden_slot(ctx, owned, (&format!("$chain_middle_r{reg}"), ty))
    }

    /// The link the check recorded as `checked`, refused when no dunder
    /// answers it.
    fn link<'e>(&self, checked: &'e CheckedCompareLink) -> Result<Link<'e>, EmitError> {
        let (Some(contract), Some(target)) = (checked.call.as_deref(), checked.target.as_deref())
        else {
            return self.refuse("operator.compare_chain_builtin");
        };
        let callee = self.method_callee(target)?;
        Ok(Link {
            checked,
            contract,
            target,
            lends_immutably: self.method_lends(&callee, contract, (1, false))?,
        })
    }

    /// The end of an arm yielding `value`.
    fn yield_link(&self, ctx: &mut Context, value: Value) {
        let yielded: Ptr<Operation> =
            new_op::<YieldOp>(ctx, Vec::new(), vec![value], 0).get_operation();
        self.terminate(ctx, yielded);
    }
}

/// A chained comparison being built: its node, its links, and its operands,
/// one more than its links.
struct Chain<'l, 'e> {
    node: &'e CheckedExpr,
    links: &'l [Link<'e>],
    operands: Vec<&'e ExprTree>,
}

/// A link of a chained comparison, and the dunder that answers it.
struct Link<'e> {
    checked: &'e CheckedCompareLink,
    contract: &'e CheckedCallContract,
    target: &'e str,
    /// Whether a `ref self` the call does not write through is lent immutably.
    lends_immutably: bool,
}

impl Link<'_> {
    /// The adaptations the link's check froze of its right operand when `right`,
    /// else of its left one.
    fn adjustments(&self, right: bool) -> &[CheckedCallValueAdjustment] {
        if right {
            &self.checked.right_adjustments
        } else {
            &self.checked.left_adjustments
        }
    }

    /// How the dunder takes the link's right operand when `right`, else its
    /// left one: as its receiver, or as its argument.
    fn taken(&self, right: bool) -> Taken {
        let contract = self.contract;
        if right == self.checked.reflected {
            let consumed = matches!(
                contract.receiver_convention,
                Some(ArgConvention::Var | ArgConvention::Deinit)
            );
            let by_value = self.checked.receiver_by_value;
            let mutability = if lends_receiver(contract)
                || (contract.receiver_convention == Some(ArgConvention::Deinit) && !by_value)
            {
                Some(OriginMutSlot::Known(true))
            } else {
                receiver_by_address(contract, by_value)
            };
            return Taken {
                address: mutability.map(|mutability| Address {
                    mutability,
                    lend_immutably: self.lends_immutably,
                }),
                consumed,
            };
        }
        let binding =
            OperandBinding::of_argument(contract, CheckedCallArgumentSource::Positional(0));
        let mutability = if lends_argument(contract) {
            Some(OriginMutSlot::Known(true))
        } else {
            (binding == Some(OperandBinding::Read { by_address: true }))
                .then_some(OriginMutSlot::Known(false))
        };
        Taken {
            address: mutability.map(|mutability| Address {
                mutability,
                lend_immutably: false,
            }),
            consumed: binding == Some(OperandBinding::Owned),
        }
    }
}

/// How a dunder takes an operand: the address it takes, when it takes one, and
/// whether it consumes it.
struct Taken {
    address: Option<Address>,
    consumed: bool,
}

/// A written operand of a link.
enum Side<'e> {
    /// An end of the chain, which its one link alone takes.
    End(Argument<'e>),
    Middle(Middle<'e>),
}

/// Where a middle is held for its links.
#[derive(Clone)]
enum Middle<'e> {
    /// The read of an accessor pair, whose getter each link calls.
    Read(HeldRead<'e>),
    /// A value with nothing to destroy, in its register.
    Value(Value),
    /// The storage of a temporary, or of what a `^` names, which a dunder may
    /// consume.
    Owned(Place),
    /// A place, which a dunder that consumes its operand copies.
    Lent(Place),
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_checked::ast_type::AstType;
    use mojito_checked::checked::{CheckedCallArgument, CheckedCallBoundary};
    use mojito_dialect::pliron::context::Context;
    use mojito_dialect::registered_context;

    /// A comparison dunder's contract, its receiver and its one argument
    /// bound by `receiver` and `argument`.
    fn contract(
        ctx: &Context,
        receiver: Option<ArgConvention>,
        argument: Option<ArgConvention>,
    ) -> CheckedCallContract {
        CheckedCallContract {
            target: "S.__lt__".to_string(),
            raises: None,
            result_ty: AstType::bool(ctx),
            result_adapter: None,
            receiver_requires_place: matches!(
                receiver,
                Some(ArgConvention::Mut | ArgConvention::Ref)
            ),
            receiver_elided: false,
            receiver_convention: receiver,
            arguments: vec![CheckedCallArgument {
                source: CheckedCallArgumentSource::Positional(0),
                parameter_ty: AstType::int(ctx),
                requires_place: matches!(argument, Some(ArgConvention::Mut | ArgConvention::Ref)),
                convention: argument,
                by_address: false,
                collected: false,
            }],
            captures: Vec::new(),
            reference_result: None,
            parameter_arguments: Vec::new(),
            param_decls: None,
            instantiated_args: Vec::new(),
            boundary: CheckedCallBoundary::default(),
            refined_bound: None,
            raise_conversion: None,
        }
    }

    fn checked(contract: CheckedCallContract, reflected: bool) -> CheckedCompareLink {
        CheckedCompareLink {
            target: Some(contract.target.clone()),
            call: Some(Box::new(contract)),
            instantiated_args: Vec::new(),
            reflected,
            receiver_by_value: true,
            left_adjustments: Vec::new(),
            right_adjustments: Vec::new(),
            interior_invalidations: Vec::new(),
        }
    }

    /// How the dunder answering `checked` takes the link's left operand, then
    /// its right one: the mutability of the address it takes, and whether it
    /// consumes the operand.
    fn taken(checked: &CheckedCompareLink) -> [(Option<OriginMutSlot>, bool); 2] {
        let link = Link {
            checked,
            contract: checked.call.as_deref().expect("a link's contract"),
            target: "S.__lt__",
            lends_immutably: false,
        };
        [false, true].map(|right| {
            let Taken { address, consumed } = link.taken(right);
            (address.map(|address| address.mutability), consumed)
        })
    }

    #[test]
    fn a_mut_argument_is_lent_the_operand_the_dunder_takes_it_from() {
        let ctx = registered_context();
        let contract = contract(&ctx, None, Some(ArgConvention::Mut));
        let lent = (Some(OriginMutSlot::Known(true)), false);
        assert_eq!(
            taken(&checked(contract.clone(), false)),
            [(None, false), lent.clone()]
        );
        assert_eq!(taken(&checked(contract, true)), [lent, (None, false)]);
    }

    #[test]
    fn a_receiver_is_read_by_address_only_when_memory_only() {
        let ctx = registered_context();
        let by_value = checked(contract(&ctx, None, None), true);
        assert_eq!(taken(&by_value), [(None, false), (None, false)]);
        let memory_only = CheckedCompareLink {
            receiver_by_value: false,
            ..by_value
        };
        assert_eq!(
            taken(&memory_only),
            [(None, false), (Some(OriginMutSlot::Known(false)), false)]
        );
    }

    #[test]
    fn a_var_receiver_or_argument_is_consumed() {
        let ctx = registered_context();
        let var = Some(ArgConvention::Var);
        let receiver = checked(contract(&ctx, var, None), false);
        assert_eq!(taken(&receiver), [(None, true), (None, false)]);
        let argument = checked(contract(&ctx, None, var), false);
        assert_eq!(taken(&argument), [(None, false), (None, true)]);
    }
}
