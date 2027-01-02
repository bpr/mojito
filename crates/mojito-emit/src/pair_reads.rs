//! Reads of an accessor pair, the loads of upstream's `SubscriptDLValue`: a
//! subscript of a type that declares a `__setitem__` beside its `__getitem__`,
//! or a field of one, which nothing stores to.
//!
//! Such a subscript is an lvalue, whichever accessor its use needs. A consumer
//! that gives it no destination forms it where it is written
//! ([`Emitter::write_pair_read`]): its receiver and indexes are evaluated, and
//! its getter is not called. The consumer loads it once its other operands are
//! evaluated ([`Emitter::load_pair_read`]), and each load calls the getter. A
//! consumer that gives it a destination, such as the store of a declaration's
//! value, calls the getter where it is written, as it does that of a type with
//! no setter.
//!
//! A load emits the consumer's expression as any other is emitted, whose
//! accessor call then takes the operands evaluated already
//! ([`Emitter::getter_operands`]).

use std::rc::Rc;

use pliron::context::Context;
use pliron::value::Value;

use mojito_checked::checked::{
    CheckedCallContract, CheckedExpr, CheckedOp, CheckedPairIndexes, CheckedSubscriptLValue,
};

use crate::arguments::{Argument, SharedIndex};
use crate::calls::child;
use crate::emitter::{EmitError, Emitter};
use crate::expr_tree::ExprTree;
use crate::exprs::callable_value;
use crate::receivers::SharedReceiver;
use crate::subscripts::{AccessorShape, Written};

/// A read of an accessor pair, its operands evaluated and its getter not called.
pub enum PairRead<'e> {
    /// Loaded once, its operands written as the getter takes them.
    Once {
        subscript: Subscript<'e>,
        operands: Box<(AccessorShape, Vec<Argument<'e>>)>,
    },
    /// Loaded as often as its consumers need it.
    Held(HeldRead<'e>),
}

/// A read whose operands are held for each load of it.
#[derive(Clone)]
pub struct HeldRead<'e> {
    subscript: Subscript<'e>,
    operands: Rc<(SharedReceiver<'e>, Vec<SharedIndex<'e>>)>,
}

/// The subscript `target` a read reads, whose core is `node`, through `getter`.
#[derive(Clone, Copy)]
pub struct Subscript<'e> {
    target: &'e ExprTree,
    node: &'e CheckedExpr,
    getter: &'e CheckedCallContract,
}

/// The operands of a getter, loaded as it takes them.
pub struct LoadedOperands {
    pub shape: AccessorShape,
    pub receiver: Value,
    pub written: Vec<Written>,
}

impl<'a> Emitter<'a> {
    /// Whether `expression` is an accessor pair's subscript, under the uses over
    /// it.
    pub fn reads_pair(&self, expression: &ExprTree) -> bool {
        let subscript = self.handled(expression);
        (self.tables.expression(subscript.node)).is_some_and(|node| {
            matches!(
                node.op.subscript_lvalue(),
                Some(CheckedSubscriptLValue::Load)
            )
        })
    }

    /// The subscript `expression` reads through the getter of an accessor pair,
    /// under the uses and the fields over it; `None` when it reads none.
    pub fn pair_read<'e>(&self, ctx: &Context, expression: &'e ExprTree) -> Option<Subscript<'e>>
    where
        'a: 'e,
    {
        let node = self.tables.expression(expression.node)?;
        match &node.op {
            CheckedOp::Implicit { .. } => self.pair_read(ctx, expression.children.first()?),
            CheckedOp::Member { .. } if callable_value(ctx, node).is_none() => {
                self.pair_read(ctx, expression.children.first()?)
            }
            // One being loaded is read by the load.
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
                if !self.loaded_operands.contains_key(&node.id) =>
            {
                let getter = match node.op.subscript_lvalue()? {
                    CheckedSubscriptLValue::Load => node.op.selected_call()?,
                    CheckedSubscriptLValue::Store(plan)
                        if plan.setter.is_none() && plan.declares_setter =>
                    {
                        &plan.getter
                    }
                    _ => return None,
                };
                Some(Subscript {
                    target: expression,
                    node,
                    getter,
                })
            }
            _ => None,
        }
    }

    /// The read of an accessor pair `expression` is, formed where it is written
    /// for one load: its receiver and its indexes evaluated, and its getter not
    /// called. `None` when it reads none.
    pub fn write_pair_read<'e>(
        &mut self,
        ctx: &mut Context,
        expression: &'e ExprTree,
    ) -> Result<Option<PairRead<'e>>, EmitError>
    where
        'a: 'e,
    {
        let Some(subscript) = self.pair_read(ctx, expression) else {
            return Ok(None);
        };
        let Subscript {
            target,
            node,
            getter,
        } = subscript;
        let operands = self.at(Some(node.location()), |this| {
            this.write_getter(ctx, (target, node), getter)
        })?;
        Ok(Some(PairRead::Once {
            subscript,
            operands: Box::new(operands),
        }))
    }

    /// The read `value` is of a field of an accessor pair's value, formed as
    /// [`Self::write_pair_read`] forms it, for an assignment: the store gives a
    /// whole element a destination, which calls the getter, and a field of one
    /// none.
    pub fn assigned_read<'e>(
        &mut self,
        ctx: &mut Context,
        value: &'e ExprTree,
    ) -> Result<Option<PairRead<'e>>, EmitError>
    where
        'a: 'e,
    {
        let field = (self.tables.expression(self.handled(value).node))
            .is_some_and(|node| matches!(node.op, CheckedOp::Member { .. }));
        if field {
            self.write_pair_read(ctx, value)
        } else {
            Ok(None)
        }
    }

    /// The read of an accessor pair `expression` is, formed where it is written
    /// as [`Self::write_pair_read`] forms it, for more loads than one.
    pub fn hold_pair_read<'e>(
        &mut self,
        ctx: &mut Context,
        expression: &'e ExprTree,
    ) -> Result<Option<HeldRead<'e>>, EmitError>
    where
        'a: 'e,
    {
        let Some(subscript) = self.pair_read(ctx, expression) else {
            return Ok(None);
        };
        let Subscript {
            target,
            node,
            getter,
        } = subscript;
        let operands = self.at(Some(node.location()), |this| {
            let (object, indexes, sources) = this.subscript_operands(node)?;
            let Some(object) = child(target, object) else {
                return this.refuse("call.operand");
            };
            let shape = this.accessor_shape(ctx, target, (node, getter), &sources)?;
            let lends = this.accessor_lends(&shape, getter)?;
            let receiver = this.shared_receiver(ctx, getter, object, lends)?;
            let mut operands = Vec::with_capacity(indexes.len());
            for (index, source) in indexes.into_iter().zip(sources) {
                let Some(operand) = child(target, index) else {
                    return this.refuse("call.operand");
                };
                operands.push((operand, source));
            }
            let taken = CheckedPairIndexes::default();
            let indexes = this.shared_indexes(ctx, target, operands, &taken)?;
            Ok((receiver, indexes))
        })?;
        Ok(Some(HeldRead {
            subscript,
            operands: Rc::new(operands),
        }))
    }

    /// What `build` emits of the expression `read` was formed of, its getter
    /// taking the operands evaluated already, then what the getter left in a
    /// receiver of its own stored back.
    pub fn load_pair_read<T>(
        &mut self,
        ctx: &mut Context,
        read: PairRead<'_>,
        build: impl FnOnce(&mut Self, &mut Context) -> Result<T, EmitError>,
    ) -> Result<T, EmitError> {
        match read {
            PairRead::Once {
                subscript,
                operands,
            } => {
                let node = subscript.node;
                let (shape, arguments) = *operands;
                let (receiver, written, write_backs) = self.at(Some(node.location()), |this| {
                    this.accessor_operands(ctx, arguments, &shape)
                })?;
                let loaded = LoadedOperands {
                    shape,
                    receiver,
                    written,
                };
                let built = self.read_by(ctx, node, loaded, build)?;
                self.store_write_backs(ctx, write_backs)?;
                Ok(built)
            }
            PairRead::Held(HeldRead {
                subscript,
                operands,
            }) => {
                let Subscript {
                    target,
                    node,
                    getter,
                } = subscript;
                let (shared, indexes) = &*operands;
                let sources: Vec<_> = indexes.iter().map(SharedIndex::source).collect();
                let shape = self.accessor_shape(ctx, target, (node, getter), &sources)?;
                let lends = self.accessor_lends(&shape, getter)?;
                let (receiver, written, around) = self.at(Some(node.location()), |this| {
                    let arguments = this.accessor_indexes(ctx, indexes, (getter, false), &shape)?;
                    let (receiver, around) =
                        this.accessor_receiver(ctx, shared, (getter, lends), None)?;
                    let written = this.load_indexes(ctx, arguments, &shape)?;
                    Ok((receiver, written, around))
                })?;
                let loaded = LoadedOperands {
                    shape,
                    receiver,
                    written,
                };
                let built = self.read_by(ctx, node, loaded, build)?;
                if let Some(around) = around {
                    self.store_receiver(ctx, shared, &around)?;
                }
                Ok(built)
            }
        }
    }

    /// What `build` emits of an expression that reads subscript `node`, whose
    /// getter takes `loaded`.
    fn read_by<T>(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        loaded: LoadedOperands,
        build: impl FnOnce(&mut Self, &mut Context) -> Result<T, EmitError>,
    ) -> Result<T, EmitError> {
        self.loaded_operands.insert(node.id, loaded);
        let built = build(self, ctx)?;
        if self.loaded_operands.remove(&node.id).is_some() {
            return self.refuse("access.unread_pair");
        }
        Ok(built)
    }
}
