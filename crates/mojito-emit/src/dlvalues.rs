//! Lvalues an accessor pair reads and writes, the counterpart of upstream's
//! `DLValues.cpp`: a subscript its `__getitem__` loads and its `__setitem__`
//! stores, which has no address, and a field of one.
//!
//! Such a value is formed where its expression is written
//! ([`Emitter::dlvalue`]), and holds its operands with no accessor called. Each
//! load calls the getter ([`Emitter::load_dlvalue`]) and each store the setter
//! ([`Emitter::store_dlvalue`]), so a use that reads and writes one calls both,
//! and a store into a field of one loads the value around the field, writes the
//! field, and stores that value back. A call a `mut` parameter of which takes
//! one loads it with its other arguments, and stores it once it has returned
//! ([`WriteBacks`]); a call that raises stores nothing.
//!
//! A load is a temporary of its own, a field's a copy taken out of the value
//! around it. A field of a type a read may not copy is used where it lies in that
//! value instead, a divergence `docs/roadmap.md` records.

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_ast::ast::ArgConvention;
use mojito_checked::ast_type::AstType;
use mojito_checked::checked::{
    CheckedCallArgumentSource, CheckedCallContract, CheckedCallValueAdjustment, CheckedExpr,
    CheckedNodeId, CheckedOp, CheckedSubscriptLValue,
};
use mojito_common::token::SourceSpan;
use mojito_dialect::lit::types::{OriginMutSlot, RefType};
use mojito_dialect::place::{Place, Proj};
use mojito_dialect::types::isa;

use crate::arguments::Argument;
use crate::calls::{CallInvalidation, binding, child, raise_conversion};
use crate::emitter::{EmitError, Emitter};
use crate::expr_tree::ExprTree;
use crate::operand_bindings::OperandBinding;
use crate::receivers::SharedReceiver;
use crate::stores::HeldIndex;
use crate::subscripts::{AccessorCall, AccessorShape, ResultRegister, Written};

/// An lvalue with no address.
pub enum DLValue<'e> {
    Subscript(Box<SubscriptDLValue<'e>>),
    /// Field `field`, typed `ty`, of the value `base` designates, which member
    /// `target` spells.
    Field {
        target: &'e ExprTree,
        base: Box<Self>,
        field: String,
        ty: TypeHandle,
    },
}

/// What each call argument an accessor pair serves was loaded into, in the order
/// the call loaded them, which it stores back once it has returned, the last
/// first: upstream's `afterCallActions.lvalueWritebacks`.
pub type WriteBacks<'e> = Vec<(DLValue<'e>, Place)>;

/// The subscript `target`, whose core is `node`, its `setter` stores.
pub struct SubscriptDLValue<'e> {
    target: &'e ExprTree,
    node: &'e CheckedExpr,
    setter: &'e CheckedCallContract,
    operands: Operands<'e>,
}

/// What a store writes.
pub enum StoredElement<'p> {
    /// The value loaded into this place, as the operation on it left it.
    Loaded(&'p Place),
    /// A value no slot holds.
    Value(Value),
    /// The value in this place, which its consumer keeps.
    Kept(&'p Place),
    /// A value built as the setter takes it, and what its evaluation
    /// invalidates.
    Passed(Value, Option<CallInvalidation>),
}

/// The receiver and the indexes of a subscript.
enum Operands<'e> {
    /// Written, which the setter alone takes, in its shape: none once it has.
    Written(Option<Box<(AccessorShape, Vec<Argument<'e>>)>>),
    /// Held for both accessors: `getter` loads an `element`.
    Shared {
        getter: &'e CheckedCallContract,
        element: TypeHandle,
        receiver: Box<SharedReceiver<'e>>,
        indexes: Vec<SharedIndex>,
    },
}

/// An index held for both accessors, by its node and the source it serves.
pub type SharedIndex = (CheckedNodeId, CheckedCallArgumentSource, HeldIndex);

impl<'a> Emitter<'a> {
    /// Whether `expression` designates an lvalue its setter stores: a
    /// subscript, or a field of one.
    pub fn is_dynamic(&self, expression: &ExprTree) -> bool {
        let Ok((used, _)) = self.used(expression, "place") else {
            return false;
        };
        let Some(node) = self.tables.expression(used.node) else {
            return false;
        };
        match &node.op {
            CheckedOp::Member { .. } => {
                (used.children.first()).is_some_and(|object| self.is_dynamic(object))
            }
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. } => accessors(node).is_some(),
            _ => false,
        }
    }

    /// The lvalue `expression` designates ([`Self::is_dynamic`]), formed where
    /// it is written: its operands evaluated, and no accessor called.
    pub fn dlvalue<'e>(
        &mut self,
        ctx: &mut Context,
        expression: &'e ExprTree,
    ) -> Result<DLValue<'e>, EmitError>
    where
        'a: 'e,
    {
        let (target, _) = self.used(expression, "place")?;
        let tables = self.tables;
        let Some(node) = tables.expression(target.node) else {
            return self.refuse("expr.unchecked");
        };
        let CheckedOp::Member { field, .. } = &node.op else {
            let subscript = self.subscript_dlvalue(ctx, (target, node))?;
            return Ok(DLValue::Subscript(Box::new(subscript)));
        };
        let Some(object) = target.children.first() else {
            return self.refuse("place.Member");
        };
        let typed = target.place.as_ref().map(|place| place.ty);
        let Some(ty) = typed.or(node.place_ty).or(node.ty) else {
            return self.refuse("place.untyped");
        };
        Ok(DLValue::Field {
            target,
            base: Box::new(self.dlvalue(ctx, object)?),
            field: field.clone(),
            ty: ty.0,
        })
    }

    /// `lvalue` loaded, as upstream's `DLValue::emitLoad` loads it: the place of
    /// what its getter returned, or of the copy of a field taken out of the value
    /// loaded around it.
    pub fn load_dlvalue(
        &mut self,
        ctx: &mut Context,
        lvalue: &mut DLValue<'_>,
    ) -> Result<Place, EmitError> {
        let place = self.borrow_dlvalue(ctx, lvalue)?;
        let DLValue::Field { target, ty, .. } = lvalue else {
            return Ok(place);
        };
        let (target, ty) = (*target, *ty);
        let apart = (self.types.implicitly_copyable(ctx, ty)).map_err(|it| self.failed(&it))?;
        if !apart {
            return Ok(place);
        }
        let Some(location) = (self.tables.expression(target.node)).map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let copied = self.copied_place(ctx, &place, (ty, &location))?;
        self.materialized_place(ctx, copied, ty)
    }

    /// Store `element` into `lvalue`, as upstream's `DLValue::emitStore` stores
    /// it: through the setter, or into the field of the value around it, which is
    /// loaded for the write and stored in turn, and the interior invalidations
    /// of the field's evaluation.
    pub fn store_dlvalue(
        &mut self,
        ctx: &mut Context,
        lvalue: &mut DLValue<'_>,
        element: StoredElement<'_>,
    ) -> Result<(), EmitError> {
        let (target, base, field, ty) = match lvalue {
            DLValue::Subscript(subscript) => return self.store_subscript(ctx, subscript, element),
            DLValue::Field {
                target,
                base,
                field,
                ty,
            } => (*target, base, field, *ty),
        };
        if let StoredElement::Loaded(place) = &element
            && !place.proj.is_empty()
        {
            return self.store_dlvalue(ctx, base, StoredElement::Loaded(&around(place)));
        }
        let Some(node) = self.tables.expression(target.node) else {
            return self.refuse("expr.unchecked");
        };
        let location = node.location();
        let loaded = self.load_dlvalue(ctx, base)?;
        let value = match element {
            StoredElement::Loaded(place) => self.slot_forward(ctx, place.root, &location)?,
            StoredElement::Kept(place) => self.copied_place(ctx, place, (ty, &location))?,
            StoredElement::Value(value) | StoredElement::Passed(value, _) => value,
        };
        let mut place = loaded.clone();
        place.project(Proj::Field(field.clone()), ty);
        self.store_into(ctx, &place, value)?;
        self.store_dlvalue(ctx, base, StoredElement::Loaded(&loaded))?;
        self.invalidate(ctx, &node.effects.invalidations, &location, None)
    }

    /// The assignment `target = value` into an lvalue its setter stores: the
    /// target formed, the value, then the store.
    pub fn assign_dlvalue(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        value: &ExprTree,
    ) -> Result<(), EmitError> {
        let mut lvalue = self.dlvalue(ctx, target)?;
        let DLValue::Subscript(subscript) = &lvalue else {
            let stored = self.assigned_value(ctx, node, value)?;
            self.flush_anchors(ctx)?;
            return self.store_dlvalue(ctx, &mut lvalue, StoredElement::Value(stored));
        };
        let setter = subscript.setter;
        let (_, _, sources) = self.subscript_operands(node)?;
        let (_, source) = with_stored_value(sources);
        let stored = self.setter_value(ctx, (node, setter), source, value)?;
        let element = StoredElement::Passed(stored, self.evaluation_invalidation(value));
        self.store_dlvalue(ctx, &mut lvalue, element)
    }

    /// The walrus `target := value`, typed `ty`, into an lvalue its setter stores:
    /// the assignment of a value the walrus keeps and yields.
    pub fn walrus_dlvalue(
        &mut self,
        ctx: &mut Context,
        (target, node): (&ExprTree, &CheckedExpr),
        value: &ExprTree,
        ty: TypeHandle,
    ) -> Result<Value, EmitError> {
        let mut lvalue = self.dlvalue(ctx, target)?;
        let Some(at) =
            (self.tables.expression(self.handled(value).node)).map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let kept = self.assigned_value(ctx, node, value)?;
        let kept = self.materialized_place(ctx, kept, ty)?;
        self.store_dlvalue(ctx, &mut lvalue, StoredElement::Kept(&kept))?;
        let evaluated = self.evaluation_invalidation(value);
        self.invalidate_after_call(ctx, evaluated.as_slice())?;
        self.slot_forward(ctx, kept.root, &at)
    }

    /// Store back what a call loaded for its arguments, once it has returned.
    pub fn store_write_backs(
        &mut self,
        ctx: &mut Context,
        write_backs: WriteBacks<'_>,
    ) -> Result<(), EmitError> {
        for (mut lvalue, place) in write_backs.into_iter().rev() {
            self.store_dlvalue(ctx, &mut lvalue, StoredElement::Loaded(&place))?;
        }
        Ok(())
    }

    /// Refuse an operand loaded for an operation that stores nothing back.
    pub fn refuse_write_backs(&self, write_backs: &WriteBacks<'_>) -> Result<(), EmitError> {
        if write_backs.is_empty() {
            return Ok(());
        }
        self.refuse("access.write_back")
    }

    /// A copy of the value at `place`, typed `ty` and read at `location`.
    fn copied_place(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        (ty, location): (TypeHandle, &SourceSpan),
    ) -> Result<Value, EmitError> {
        let read = self.load_place(ctx, place, ty, (location, place.root))?;
        self.value_tys.insert(read, ty);
        self.copy_read(ctx, read, ty, (location, None))
    }

    /// `lvalue` loaded, a field where it lies in the value its getter returned.
    fn borrow_dlvalue(
        &mut self,
        ctx: &mut Context,
        lvalue: &mut DLValue<'_>,
    ) -> Result<Place, EmitError> {
        match lvalue {
            DLValue::Subscript(subscript) => self.load_subscript(ctx, subscript),
            DLValue::Field {
                base, field, ty, ..
            } => {
                let mut place = self.borrow_dlvalue(ctx, base)?;
                place.project(Proj::Field(field.clone()), *ty);
                Ok(place)
            }
        }
    }

    /// Subscript `target`, whose core is `node`, formed, as upstream forms a
    /// `SubscriptDLValue`. A plain store's receiver and indexes are written as its
    /// setter takes them. A pair's are the receiver as the getter takes it, then
    /// each raw index, each evaluated once for both accessors: an index either
    /// one's collector gathers is held where both can read it
    /// ([`Self::raw_indexes`]), since a collector takes an element's address.
    fn subscript_dlvalue<'e>(
        &mut self,
        ctx: &mut Context,
        (target, node): (&'e ExprTree, &'e CheckedExpr),
    ) -> Result<SubscriptDLValue<'e>, EmitError>
    where
        'a: 'e,
    {
        let Some((getter, setter)) = accessors(node) else {
            return self.refuse("place.accessor_pair");
        };
        let (object, indexes, sources) = self.subscript_operands(node)?;
        let Some(object) = child(target, object) else {
            return self.refuse("call.operand");
        };
        let (stored, _) = with_stored_value(sources.clone());
        let Some((getter, element)) = getter else {
            self.refuse_call_shapes(node, None)?;
            let shape = self.accessor_shape(ctx, target, (node, setter), &stored)?;
            let lends = self.accessor_lends(&shape, setter)?;
            let mut arguments = vec![self.write_receiver(ctx, setter, object, lends)?];
            for (index, source) in indexes.iter().zip(&sources) {
                let Some(operand) = child(target, *index) else {
                    return self.refuse("call.operand");
                };
                arguments.push(self.write_argument(ctx, operand, binding(node, *source))?);
            }
            return Ok(SubscriptDLValue {
                target,
                node,
                setter,
                operands: Operands::Written(Some(Box::new((shape, arguments)))),
            });
        };
        let shape = self.accessor_shape(ctx, target, (node, getter), &sources)?;
        let stored = self.accessor_shape(ctx, target, (node, setter), &stored)?;
        let lends = self.accessor_lends(&shape, getter)?;
        let receiver = Box::new(self.shared_receiver(ctx, getter, object, lends)?);
        let raw = self.raw_indexes(
            ctx,
            target,
            (&indexes, &sources),
            [Some(getter), Some(setter)],
            (&[&shape, &stored], true),
        )?;
        let indexes = (raw.into_iter().zip(sources))
            .map(|((operand, held), source)| (operand.node, source, held))
            .collect();
        Ok(SubscriptDLValue {
            target,
            node,
            setter,
            operands: Operands::Shared {
                getter,
                element,
                receiver,
                indexes,
            },
        })
    }

    /// The element of `subscript`, as its getter returns it: the indexes and the
    /// receiver as the getter takes them, its call, and its result, in a
    /// `$call_result_tmp_r<N>` slot, whose place it is.
    fn load_subscript(
        &mut self,
        ctx: &mut Context,
        subscript: &mut SubscriptDLValue<'_>,
    ) -> Result<Place, EmitError> {
        let (target, node) = (subscript.target, subscript.node);
        let Operands::Shared {
            getter,
            element,
            receiver,
            indexes,
        } = &mut subscript.operands
        else {
            return self.refuse("access.getter");
        };
        let (getter, element) = (*getter, *element);
        let sources = index_sources(indexes);
        let shape = self.accessor_shape(ctx, target, (node, getter), &sources)?;
        let lends = self.accessor_lends(&shape, getter)?;
        let written = self.adapted_indexes(ctx, target, indexes, (getter, None), &shape)?;
        let (value, around) = self.accessor_receiver(ctx, receiver, (getter, lends), None)?;
        let call = AccessorCall {
            contract: getter,
            shape,
            receiver: value,
            written,
            conversion: raise_conversion(node),
            write_backs: Vec::new(),
        };
        let current = self.accessor(
            ctx,
            node,
            call,
            (ResultRegister::Fresh, getter.result_ty.0),
            Self::call_boundary(getter, &node.location()),
        )?;
        let Some(reg) = self.value_regs.get(&current).copied() else {
            return self.refuse("expr.unnumbered");
        };
        let slot = self.call_result_slot(ctx, current, (reg, element))?;
        if let Some(around) = around {
            self.store_receiver(ctx, receiver, &around)?;
        }
        Ok(Place::root(slot, Some(element)))
    }

    /// Store `element` through the setter of `subscript`: the indexes and the
    /// receiver as the setter takes them, the element as it takes its value
    /// ([`Self::setter_element`]), and its call, its result numbered after the
    /// body's values.
    fn store_subscript(
        &mut self,
        ctx: &mut Context,
        subscript: &mut SubscriptDLValue<'_>,
        mut element: StoredElement<'_>,
    ) -> Result<(), EmitError> {
        let SubscriptDLValue {
            target,
            node,
            setter,
            operands,
        } = subscript;
        let (target, node, setter) = (*target, *node, *setter);
        let location = node.location();
        let (_, indexes, sources) = self.subscript_operands(node)?;
        let (sources, value_source) = with_stored_value(sources);
        let evaluated = match &mut element {
            StoredElement::Passed(_, evaluated) => evaluated.take(),
            _ => None,
        };
        let (shape, (receiver, around), mut written, write_backs, conversion, invalidations);
        match operands {
            Operands::Written(operands) => {
                let Some(operands) = operands.take() else {
                    return self.refuse("access.setter");
                };
                let (setter_shape, arguments) = *operands;
                let value;
                (value, written, write_backs) =
                    self.accessor_operands(ctx, arguments, &setter_shape)?;
                (receiver, around) = (value, None);
                shape = setter_shape;
                conversion = raise_conversion(node);
                invalidations = (indexes.iter())
                    .filter_map(|index| child(target, *index))
                    .filter_map(|operand| self.evaluation_invalidation(operand))
                    .chain(evaluated)
                    .chain(self.core_invalidation(target))
                    .collect();
            }
            Operands::Shared {
                getter,
                receiver: shared,
                indexes,
                ..
            } => {
                let getter = *getter;
                shape = self.accessor_shape(ctx, target, (node, setter), &sources)?;
                let lends = self.accessor_lends(&shape, setter)?;
                let accessors = (setter, Some(getter));
                written = self.adapted_indexes(ctx, target, indexes, accessors, &shape)?;
                (receiver, around) =
                    self.accessor_receiver(ctx, shared, (setter, lends), Some(getter))?;
                write_backs = Vec::new();
                conversion = setter.raise_conversion.as_deref();
                invalidations = Self::call_boundary(setter, &location);
            }
        }
        let stored = self.setter_element(ctx, node, (setter, value_source), &element)?;
        written.push(Written::Value(stored));
        let span = (self.value_spans.get(&receiver))
            .map_or_else(|| location.clone(), |(span, _)| span.clone());
        let call = AccessorCall {
            contract: setter,
            shape,
            receiver,
            written,
            conversion,
            write_backs,
        };
        let result = (ResultRegister::Late(span), AstType::none(ctx).0);
        self.accessor(ctx, node, call, result, invalidations)?;
        match (around, operands) {
            (Some(around), Operands::Shared { receiver, .. }) => {
                self.store_receiver(ctx, receiver, &around)
            }
            _ => Ok(()),
        }
    }

    /// The stored `element` as `setter` takes it as its argument `source`: one
    /// the setter neither owns nor adapts read, by its slot's immutable
    /// reference where the setter reads it by address, a value no slot holds
    /// first held in a `$mat_r<N>` one; else the value taken, a kept one copied,
    /// or its slot's reference where the conversion reads its source by address,
    /// through the setter's adjustments, the result held in a call-result slot
    /// of its own and passed as that slot's reference where a `read` setter
    /// reads it by address.
    fn setter_element(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        (setter, source): (&CheckedCallContract, CheckedCallArgumentSource),
        element: &StoredElement<'_>,
    ) -> Result<Value, EmitError> {
        if let StoredElement::Passed(value, _) = *element {
            return Ok(value);
        }
        let adjustments = setter
            .boundary
            .arguments
            .iter()
            .find(|argument| argument.source == source)
            .map_or(&[][..], |argument| argument.adjustments.as_slice());
        let argument = setter
            .arguments
            .iter()
            .find(|argument| argument.source == source);
        let owned = argument.is_some_and(|argument| {
            matches!(
                argument.convention,
                Some(ArgConvention::Var | ArgConvention::Deinit)
            )
        });
        let by_address = OperandBinding::of_argument(setter, source)
            == Some(OperandBinding::Read { by_address: true });
        let location = node.location();
        let immutable = Some(OriginMutSlot::Known(false));
        if adjustments.is_empty() && !owned {
            let held;
            let place = match *element {
                StoredElement::Loaded(slot) | StoredElement::Kept(slot) => slot,
                StoredElement::Value(value) | StoredElement::Passed(value, _) => {
                    match self.value_tys.get(&value).copied() {
                        Some(ty) if by_address && !isa::<RefType>(ctx, ty) => {
                            held = self.materialized_place(ctx, value, ty)?;
                            &held
                        }
                        _ => return Ok(value),
                    }
                }
            };
            let wanted = immutable.filter(|_| by_address);
            return self.receiver_of_place(ctx, place, (&location, node), wanted);
        }
        let converts_by_address = matches!(
            adjustments.first(),
            Some(CheckedCallValueAdjustment::ImplicitConversion {
                source_by_address: true,
                ..
            })
        );
        let value = match *element {
            StoredElement::Value(value) | StoredElement::Passed(value, _) => value,
            StoredElement::Loaded(slot) | StoredElement::Kept(slot) if converts_by_address => {
                self.receiver_of_place(ctx, slot, (&location, node), immutable.clone())?
            }
            StoredElement::Loaded(slot) => self.slot_forward(ctx, slot.root, &location)?,
            StoredElement::Kept(slot) => {
                let Some(ty) = slot.ty else {
                    return self.refuse("expr.untyped");
                };
                self.copied_place(ctx, slot, (ty, &location))?
            }
        };
        let parameter_ty = argument.map(|argument| &argument.parameter_ty);
        let value = self.value_adjustments(
            ctx,
            adjustments,
            parameter_ty.copied().map(TypeHandle::from),
            (value, &location),
        )?;
        if owned || !by_address {
            return Ok(value);
        }
        let Some(ty) = self.value_tys.get(&value).copied() else {
            return Ok(value);
        };
        let Some(reg) = self.value_regs.get(&value).copied() else {
            return self.refuse("expr.unnumbered");
        };
        let held = self.call_result_slot(ctx, value, (reg, ty))?;
        let place = Place::root(held, Some(ty));
        self.receiver_of_place(ctx, &place, (&location, node), immutable)
    }
}

/// The accessors the check gave subscript `node`: the getter of a pair with the
/// type of what it loads, none for a plain store, and the setter; `None` for a
/// subscript no setter stores.
fn accessors(
    node: &CheckedExpr,
) -> Option<(
    Option<(&CheckedCallContract, TypeHandle)>,
    &CheckedCallContract,
)> {
    match node.op.subscript_lvalue()? {
        CheckedSubscriptLValue::Set { .. } => Some((None, node.op.selected_call()?)),
        CheckedSubscriptLValue::WriteBack(pair) => {
            Some((Some((&pair.getter, pair.element.0)), &pair.setter))
        }
        CheckedSubscriptLValue::Store(pair) => Some((
            Some((&pair.getter, pair.operand_ty.0)),
            pair.setter.as_ref()?,
        )),
    }
}

/// The sources `indexes` serve.
fn index_sources(indexes: &[SharedIndex]) -> Vec<CheckedCallArgumentSource> {
    indexes.iter().map(|(_, source, _)| *source).collect()
}

/// The sources `sources` a subscript's indexes serve and, last, the one its
/// setter takes the stored value as, its last keyword argument.
fn with_stored_value(
    mut sources: Vec<CheckedCallArgumentSource>,
) -> (Vec<CheckedCallArgumentSource>, CheckedCallArgumentSource) {
    let keywords = sources
        .iter()
        .filter(|source| matches!(source, CheckedCallArgumentSource::Keyword(_)))
        .count();
    let value = CheckedCallArgumentSource::Keyword(keywords);
    sources.push(value);
    (sources, value)
}

/// The place of the value field `field`, a projection of it, lies in.
fn around(field: &Place) -> Place {
    let mut place = field.clone();
    place.proj.pop();
    place.projection_tys.pop();
    place.ty = (place.projection_tys.last().copied()).or(place.root_ty);
    place
}
