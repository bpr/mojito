//! `@implicit` conversions, the counterpart of upstream's
//! `emitImplicitConversionToType` (`IREmitter.cpp`): the call of the
//! target's selected `@implicit` constructor on the source, which the check
//! recorded as [`ImplicitOp::Construct`], and the hidden storage a
//! temporary takes where a reference to it is wanted.
//!
//! A source taken as an owned value ([`ConversionSource::Owned`]) is
//! evaluated, a source literal materialized at the constructor's
//! parameter, and a `@__nonmaterializable` source materialized to its
//! target first, held in a call-result slot when the constructor reads a
//! memory-only one. A source the constructor reads by address
//! ([`ConversionSource::Read`]) is passed as a reference to the place it
//! names, or to the call-result or `$mat_r<N>` slot holding the temporary.
//! A view constructor ([`ConversionSource::Borrow`]) is passed the named
//! place it borrows, and its result is held in a `$conv_view_r<N>` slot (or
//! its call-result slot) carrying the borrow's loan. A temporary the check
//! materialized for its conversion or its call is stored once in its
//! owner's slot, which the conversion or the call borrows. Then comes the
//! constructor's `kgen.call`, typed as the conversion's target, over the
//! source and each default its further parameters take, built right
//! before it ([`crate::defaults`]), a constructor's `*args` collector
//! over the source after them ([`crate::collectors`]), and its error
//! region when it raises. A converting raise's error region builds the
//! same call on the raised error ([`Emitter::converted_error`]). A
//! `**kwargs` constructor is refused by label.

use mojito_dialect::lit::application::application;
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;
use pliron::value::{DefiningEntity, Value};

use mojito_ast::ast::ArgConvention;
use mojito_ast::lang_items::{LangItem, LangMethod};
use mojito_checked::checked::{
    CheckedCallValueAdjustment, CheckedExpr, CheckedNodeId, CheckedOp, ConversionMaterialization,
    ConversionSource, ImplicitConstruct, ImplicitOp, MaterializedTemporary,
};
use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;
use mojito_dialect::call_contract::CallShape;
use mojito_dialect::hlcf::ops::{ComptimeIfOp, IfOp};
use mojito_dialect::kgen::aggregate::StructCreateOp;
use mojito_dialect::kgen::call::CallOp;
use mojito_dialect::kgen::constant::ParamConstantOp;
use mojito_dialect::kgen::param::domain::{declared_struct, is_numeric_literal};
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::library_names::MLIR_VALUE_FIELD;
use mojito_dialect::lit::origin::{PayloadSeg, place_parts};
use mojito_dialect::lit::type_decl_info::is_string_literal;
use mojito_dialect::lit::types::{OriginMutSlot, RefType};
use mojito_dialect::lit::var::{Access, RefLoadOp, RefStoreOp};
use mojito_dialect::mojito::constant::LiteralMaterializeOp;
use mojito_dialect::mojito::lifecycle::ValueCopyOp;
use mojito_dialect::mojito::slot::{PayloadUseMode, RefMakeOp, VarStoreAttr, VarUseAttr};
use mojito_dialect::place::{Place, PlaceLoan, UseMode};
use mojito_dialect::pop::memory::pointer_struct;
use mojito_dialect::slots::{MATERIALIZED_SLOT, VIEW_SLOT};
use mojito_dialect::type_facts::owns_droppable_storage;
use mojito_dialect::types::{PayloadTyArg, isa};
use mojito_symbol::symbol::single_nominal_string_ctor;

use crate::call_defaults::DefaultBindings;
use crate::call_shape::ShapedCallee;
use crate::calls::{CallTarget, CollectorOperand, WrittenCall};
use crate::collectors::{Element, Gathered, owns_elements};
use crate::defaults::FilledCall;
use crate::emitter::{EmitError, Emitter};
use crate::expr_tree::ExprTree;
use crate::exprs::callable_value;
use crate::origin_loans::{construction_origin_places, pointer_place_loan};
use crate::places::read_origin;
use crate::values::{AnyValue, MRValue, Operand, SRValue, Uses};

/// The source of an `@implicit` conversion, emitted where it is written and
/// taken where the conversion is ([`Emitter::convert_source`]).
pub enum Source<'e> {
    /// A temporary the check materialized, in its owner's slot, with its value
    /// when that is itself a reference.
    Temporary {
        slot: VarId,
        reference: Option<Value>,
    },
    /// A place the constructor borrows or reads by address, and whether its
    /// source names it.
    Place { place: Place, placed: bool },
    /// An owned temporary, in its call-result slot.
    Slot(VarId),
    /// A display, its elements emitted and not yet built.
    Display(Box<WrittenCall<'e>>),
    /// Any other value, the source it is of, and no load of it built.
    Value(&'e ExprTree, Operand<'e>),
}

/// Whether the body defines `value`, typed `ty`, fresh: a call's result, a
/// copy, a constant, a literal's materialization, a construction, the value a
/// conditional's arms yield, a slot's copy, or a pointer formed from a place;
/// a slot's forward or move is not.
pub fn owned_temporary(ctx: &Context, value: Value, ty: Option<TypeHandle>) -> bool {
    let DefiningEntity::Op(op) = value.defining_entity() else {
        return false;
    };
    let is = |predicate: fn(Ptr<Operation>, &Context) -> bool| predicate(op, ctx);
    is(Operation::is_op::<CallOp>)
        || is(Operation::is_op::<ValueCopyOp>)
        || is(Operation::is_op::<ParamConstantOp>)
        || is(Operation::is_op::<LiteralMaterializeOp>)
        || is(Operation::is_op::<StructCreateOp>)
        || is(Operation::is_op::<IfOp>)
        || is(Operation::is_op::<ComptimeIfOp>)
        || (is(Operation::is_op::<RefMakeOp>) && ty.is_some_and(|ty| pointer_struct(ctx, ty).is_some()))
        || (is(Operation::is_op::<RefLoadOp>)
            && Access::carried(ctx, op).iter().any(|access| {
                matches!(
                    access,
                    Access::Use(VarUseAttr { mode, .. }) if *mode == PayloadUseMode::import(UseMode::Copy)
                )
            }))
}

/// Whether `node` evaluates to a fresh owned temporary: a call's result, an
/// operator's, a conditional expression's, a comprehension's, an MLIR op's, or
/// that of a subscript whose getter returns by value.
pub fn fresh_temporary(node: &CheckedExpr) -> bool {
    let returned = matches!(
        node.op,
        CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
    ) && node
        .op
        .selected_call()
        .is_some_and(|contract| contract.reference_result.is_none());
    returned
        || matches!(
            node.op,
            CheckedOp::Call { .. }
                | CheckedOp::Invoke { .. }
                | CheckedOp::MethodCall { .. }
                | CheckedOp::Infix(..)
                | CheckedOp::Reflected(..)
                | CheckedOp::Prefix(..)
                | CheckedOp::IfExpr { .. }
                | CheckedOp::Comprehension { .. }
                | CheckedOp::Mlir {
                    result: Some(_),
                    ..
                }
                | CheckedOp::Address {
                    result: Some(_),
                    ..
                }
                | CheckedOp::Variant {
                    result: Some(_),
                    ..
                }
        )
}

impl<'a> Emitter<'a> {
    /// The value of the `@implicit` conversion `conversion`, node `id`, of
    /// `source`: the source emitted ([`Self::write_source`]), then converted
    /// ([`Self::convert_source`]).
    pub fn conversion(
        &mut self,
        ctx: &mut Context,
        conversion: (CheckedNodeId, &ImplicitConstruct),
        source: &ExprTree,
    ) -> Result<AnyValue<'static>, EmitError> {
        let written = self.write_source(ctx, conversion.1, source, false)?;
        self.convert_source(ctx, conversion, (source, written))
    }

    /// The source `source` of conversion `conversion` emitted where it is
    /// written, and not yet taken: a temporary the check materialized, stored
    /// in its owner's slot; the place a constructor borrows, or reads by
    /// address; any other value, in its storage when its producer returns it
    /// through memory, an owned one only when it is `held` past what is built
    /// before its conversion, a call's later arguments.
    pub fn write_source<'e>(
        &mut self,
        ctx: &mut Context,
        conversion: &ImplicitConstruct,
        source: &'e ExprTree,
        held: bool,
    ) -> Result<Source<'e>, EmitError>
    where
        'a: 'e,
    {
        let Some(source_node) = self.tables.expression(source.node) else {
            return self.refuse("expr.unchecked");
        };
        let location = source_node.location();
        if let Some(temporary) = self.tables.materialized_temporary(source.node) {
            return self.write_materialized(ctx, conversion, (source, &location), temporary);
        }
        if matches!(conversion.source, ConversionSource::Borrow { .. }) {
            if conversion.source_literal.is_some() || conversion.materialization.is_some() {
                return self.refuse("conversion.borrow_literal");
            }
            let placed = self.names_place(ctx, source)
                && !self.reaches_reference_result(source)
                && !self.rooted_at_unstored(source);
            let place = self.lvalue(ctx, source)?;
            return Ok(Source::Place { place, placed });
        }
        let source = self.untransferred(source);
        let owned = conversion.source == ConversionSource::Owned;
        if !owned {
            let named = self.names_place(ctx, source) && !self.rooted_at_temporary(source);
            if named || self.reaches_reference_result(source) {
                return Ok(Source::Place {
                    place: self.lvalue(ctx, source)?,
                    placed: true,
                });
            }
        }
        if let Some(call) = self.write_display(ctx, source)? {
            return Ok(Source::Display(Box::new(call)));
        }
        let operand = self.write_value(ctx, source)?;
        if let AnyValue::Register(SRValue(value)) = operand.value
            && (held || !owned)
            && !self.is_reference(ctx, value)
            && let Some(slot) = self.result_storage(ctx, source, value)?
        {
            return Ok(Source::Slot(slot));
        }
        Ok(Source::Value(source, operand))
    }

    /// The value of the conversion `conversion`, node `id`, of `written`,
    /// `source` emitted ([`Self::write_source`]): a materialized source's
    /// ([`Self::materialized_conversion`]), a view constructor's
    /// ([`Self::view_conversion`]), or else the source's value, its reference
    /// when the constructor reads it by address ([`Self::read_source`]), a
    /// source literal materialized at the constructor's parameter, a
    /// `@__nonmaterializable` source's materialization, then the constructor's
    /// call on it, typed as the conversion's target, numbered before its raise
    /// flag. A result held in a slot is read as its consumer takes it
    /// ([`Self::held_result`]).
    pub fn convert_source(
        &mut self,
        ctx: &mut Context,
        (id, conversion): (CheckedNodeId, &ImplicitConstruct),
        (source, written): (&ExprTree, Source<'_>),
    ) -> Result<AnyValue<'static>, EmitError> {
        let Some(source_node) = self.tables.expression(source.node) else {
            return self.refuse("expr.unchecked");
        };
        let location = source_node.location();
        if let Some(temporary) = self.tables.materialized_temporary(source.node) {
            return self.materialized_conversion(
                ctx,
                (id, conversion),
                (source, written, &location),
                temporary,
            );
        }
        if let ConversionSource::Borrow { mutable } = conversion.source {
            return self.view_conversion(
                ctx,
                (id, conversion),
                (source, written, &location),
                mutable,
            );
        }
        let constructor = (
            conversion.constructor.as_str(),
            &conversion.instantiated_args[..],
        );
        let shape = self.constructor_shape(ctx, constructor)?;
        let gathers = shape.gathers();
        let adapts = conversion.source_literal.is_some() || conversion.materialization.is_some();
        if conversion.source == ConversionSource::Owned {
            let argument = self.owned_source(ctx, written, gathers && !adapts, &location)?;
            let built = self.constructed_from(ctx, conversion, (shape, argument), &location)?;
            return Ok(built.into());
        }
        let (argument, unheld) = match self.read_source(ctx, source, written, gathers && !adapts)? {
            ReadSource::Held(argument) => (argument, false),
            ReadSource::Unheld(value) => (Element::value(value), true),
        };
        let mut argument = self.adapted_source(ctx, conversion, (argument, gathers), &location)?;
        let callee = self.applied_symbol(
            ctx,
            conversion.constructor.as_str(),
            conversion.instantiated_args.clone(),
        )?;
        let dest = self.fresh(&location, None);
        let edge = self.raise_edge(
            ctx,
            (conversion.raises.map(TypeHandle::from), None),
            &location,
        )?;
        if unheld
            && let Element::Value { value, .. } = argument
            && let Some(ty) = self
                .value_or_node_ty(value, source.node)
                .filter(|_| self.materializable(ctx, source, value))
        {
            argument = if gathers {
                let place = self.materialized_place(ctx, value, ty)?;
                self.hold_loans(ctx, place.root, source, &location)?;
                self.element_at(ctx, place, (location.clone(), false))
            } else {
                Element::value(self.materialize_in_slot(ctx, source, value, ty)?)
            };
        }
        let (operands, collector) = self.constructor_operands(ctx, shape, argument, &location)?;
        let built = self.collecting_call_op(
            ctx,
            (CallTarget::function(callee), operands, collector),
            (dest, conversion.ty.0),
            edge.as_ref(),
        )?;
        Ok(built.into())
    }

    /// The `@implicit` conversion `conversion` of `value`, the owned value of
    /// its source, at `location`: a source literal materialized at the
    /// constructor's parameter, a `@__nonmaterializable` source's
    /// materialization, then the constructor's call on it, typed as the
    /// conversion's target ([`Self::constructed_from`]). A source the
    /// constructor reads by address or borrows has a place, not a value, and
    /// is refused (`conversion.unowned`).
    pub fn convert_value(
        &mut self,
        ctx: &mut Context,
        conversion: &ImplicitConstruct,
        value: Value,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        if conversion.source != ConversionSource::Owned {
            return self.refuse("conversion.unowned");
        }
        let constructor = (
            conversion.constructor.as_str(),
            &conversion.instantiated_args[..],
        );
        let shape = self.constructor_shape(ctx, constructor)?;
        self.constructed_from(ctx, conversion, (shape, Element::value(value)), location)
    }

    /// The error in `slot`, of type `ty`, converted by `conversion` at `site`
    /// in a converting raise's error region, as upstream's `emitRaise`
    /// converts a raised value to its error slot's type: the constructor's
    /// call on the slot's immutable `!lit.ref` when it reads the error where
    /// it lies (`by_address`), its collector addressing it there and keeping
    /// the slot live, else on the error moved out of the slot.
    pub fn converted_error(
        &mut self,
        ctx: &mut Context,
        (slot, ty): (VarId, TypeHandle),
        conversion: &ConversionMaterialization,
        site: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let constructor = (
            conversion.constructor.as_str(),
            &conversion.instantiated_args[..],
        );
        let shape = self.constructor_shape(ctx, constructor)?;
        let place = Place::root(slot, Some(ty));
        let raised = if !conversion.by_address {
            Element::value(self.move_out_of(ctx, (slot, ty), Some((site, None)))?)
        } else if shape.gathers() {
            self.element_at(ctx, place, (site.clone(), false))
        } else {
            let handle_ty = self.place_handle_ty(ctx, &place, OriginMutSlot::Known(false))?;
            Element::value(self.place_reference(ctx, &place, handle_ty, (site, slot))?)
        };
        let callee = self.applied_symbol(ctx, constructor.0, constructor.1.to_vec())?;
        let dest = self.fresh(site, None);
        let (operands, collector) = self.constructor_operands(ctx, shape, raised, site)?;
        self.collecting_call_op(
            ctx,
            (CallTarget::function(callee), operands, collector),
            (dest, conversion.ty.0),
            None,
        )
    }

    /// Whether the constructor of `conversion` takes its source, a `var`
    /// parameter, rather than read it.
    pub fn takes_source(
        &self,
        ctx: &Context,
        conversion: &ImplicitConstruct,
    ) -> Result<bool, EmitError> {
        let Some(callee) = self.callee(ctx, conversion.constructor.as_str())? else {
            return Ok(false);
        };
        let shape = self.shape(ctx, &ShapedCallee::Declared(callee))?;
        Ok((shape.operands.parameters.first())
            .is_some_and(|parameter| parameter.convention == Some(ArgConvention::Var)))
    }

    /// The loans the view conversion `conversion` of `source` holds: a
    /// whole-place loan of the named place it borrows, as mutable as the check
    /// bound it. A source naming no place is refused.
    pub fn view_loans(
        &mut self,
        ctx: &Context,
        (source, built): (&ExprTree, TypeHandle),
        mutable: bool,
    ) -> Result<Vec<PlaceLoan>, EmitError> {
        if !self.names_place(ctx, source) {
            return self.refuse("bind.conversion_borrow");
        }
        let loans = self.storage_loans(ctx, source, mutable, false)?;
        let source = loans.first().map(|loan| loan.place.clone());
        let interiors = self.interior_place_loans(ctx, built, mutable, source.as_ref());
        Ok(if interiors.is_empty() {
            loans
        } else {
            interiors
        })
    }

    /// The loans on the interior places the origins of view type `built`
    /// name, reborrowed through `source`; none when it names no interior.
    pub fn interior_place_loans(
        &mut self,
        ctx: &Context,
        built: TypeHandle,
        mutable: bool,
        source: Option<&mojito_dialect::place::Place>,
    ) -> Vec<PlaceLoan> {
        let mut interiors = Vec::new();
        for named in construction_origin_places(ctx, built).map_or_default(|(named, _)| named) {
            let interior = place_parts(ctx, named.0).is_some_and(|(_, path)| {
                path.iter()
                    .any(|segment| matches!(segment, PayloadSeg::Interior(_)))
            });
            if interior && !interiors.contains(&named) {
                interiors.push(named);
            }
        }
        self.loaned(ctx, |slots| {
            interiors
                .into_iter()
                .filter_map(|(place, cast)| {
                    let mutable = cast.unwrap_or(mutable);
                    let source = source.cloned();
                    pointer_place_loan(slots, place, mutable, source, true)
                })
                .collect()
        })
    }

    /// The temporary `value`, operand `expression`, bound to a hidden
    /// `$mat_r<N>` slot of its own typed `ty` and passed as its immutable
    /// reference, as upstream gives a register-passable temporary `anonymous`
    /// storage where a `!lit.ref` is wanted: the slot holds the loans the
    /// temporary carries, put on it after its reference.
    pub fn materialize_in_slot(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        value: Value,
        ty: TypeHandle,
    ) -> Result<Value, EmitError> {
        let Some(location) = self
            .tables
            .expression(expression.node)
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let place = self.materialized_place(ctx, value, ty)?;
        let slot = place.root;
        let handle_ty = self.place_handle_ty(ctx, &place, OriginMutSlot::Known(false))?;
        let reference = self.place_reference(ctx, &place, handle_ty, (&location, slot))?;
        self.hold_loans(ctx, slot, expression, &location)?;
        Ok(reference)
    }

    /// The owner's slot of `expression`, a temporary the check materialized as
    /// `temporary`, evaluated and stored there once
    /// ([`Self::materialized_slot`]); with its value when that is itself a
    /// reference, which a consumer passes as it is.
    pub fn stored_temporary(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        temporary: MaterializedTemporary,
    ) -> Result<(VarId, Option<Value>), EmitError> {
        if let Some(slot) = self.holding_slot(ctx, temporary) {
            return Ok((slot, None));
        }
        let Some(location) = self
            .tables
            .expression(expression.node)
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let inner = self.handled(expression);
        let value = self.value(ctx, inner)?;
        let slot = self.materialized_slot(ctx, (inner, value), temporary, &location)?;
        Ok((slot, self.is_reference(ctx, value).then_some(value)))
    }

    /// What a consumer passes of the value hidden slot `slot` holds, at
    /// `location`: its reference, as mutable as `wanted` and the slot allow,
    /// when it is passed by address, else the slot read whole.
    pub fn slot_operand(
        &mut self,
        ctx: &mut Context,
        slot: VarId,
        wanted: Option<OriginMutSlot>,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let place = self.hidden_place(ctx, slot)?;
        let Some(ty) = place.ty else {
            return self.refuse("slot.untyped");
        };
        if let Some(wanted) = wanted {
            let handle_ty = self.place_handle_ty(ctx, &place, wanted)?;
            return self.place_reference(ctx, &place, handle_ty, (location, slot));
        }
        let read = self.load_place(ctx, &place, ty, (location, slot))?;
        self.value_tys.insert(read, ty);
        Ok(read)
    }

    /// Whether `expression` applies an `@implicit` conversion under the
    /// implicit operations over it.
    pub fn converts(&self, expression: &ExprTree) -> bool {
        match self.tables.expression(expression.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Construct(_),
                ..
            }) => true,
            Some(CheckedOp::Implicit { .. }) => expression
                .children
                .first()
                .is_some_and(|operand| self.converts(operand)),
            _ => false,
        }
    }

    /// Bind `value`, typed `ty`, to a fresh hidden slot named `name`, not in
    /// place: the storage of a temporary no call-result slot holds.
    pub fn hidden_slot(
        &mut self,
        ctx: &mut Context,
        value: Value,
        (name, ty): (&str, TypeHandle),
    ) -> Result<VarId, EmitError> {
        let slot = self.typed_slot(ctx, name, ty)?;
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Some(ty),
            in_place: false,
        });
        let op = RefStoreOp::new(ctx, value, self.slot(slot)?, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        Ok(slot)
    }

    /// The place of `value`, typed `ty`, a temporary no storage holds, bound
    /// to a hidden `$mat_r<N>` slot where a reference to it is wanted.
    pub fn materialized_place(
        &mut self,
        ctx: &mut Context,
        value: Value,
        ty: TypeHandle,
    ) -> Result<Place, EmitError> {
        let Some(reg) = self.value_regs.get(&value).copied() else {
            return self.refuse("expr.unnumbered");
        };
        let slot = self.hidden_slot(ctx, value, (&format!("{MATERIALIZED_SLOT}{reg}"), ty))?;
        Ok(Place::root(slot, Some(ty)))
    }

    /// Whether `expression`, under the uses over it, names a place a view can
    /// borrow: a name of a local, or a field read.
    pub fn names_place(&self, ctx: &Context, expression: &ExprTree) -> bool {
        self.tables
            .expression(self.handled(expression).node)
            .is_some_and(|node| match &node.op {
                CheckedOp::Identifier(name, _) => self.function_name(node, name).is_none(),
                CheckedOp::Member { field, .. } => {
                    callable_value(ctx, node).is_none() && field != MLIR_VALUE_FIELD
                }
                _ => false,
            })
    }

    /// The slot of `temporary`, whose value `value` operand `inner` evaluated,
    /// bound once per owner: its call-result slot when its producer returns it
    /// through memory, else a `$mat_r<N>` slot, carrying the loans the
    /// temporary holds, at `location`.
    pub fn materialized_slot(
        &mut self,
        ctx: &mut Context,
        (inner, value): (&ExprTree, Value),
        temporary: MaterializedTemporary,
        location: &SourceSpan,
    ) -> Result<VarId, EmitError> {
        if let Some(slot) = self.owner_slots.get(&temporary.owner).copied() {
            return Ok(slot);
        }
        let ty = self.value_or_node_ty(value, inner.node);
        let (Some(ty), Some(reg)) = (ty, self.value_regs.get(&value).copied()) else {
            return self.refuse("expr.untyped");
        };
        if self.binders.lifted {
            let slot = self.typed_slot(ctx, &format!("{MATERIALIZED_SLOT}{reg}"), ty)?;
            self.comptime_memory(
                ctx,
                location,
                slot,
                (value, ty),
                &OriginMutSlot::Known(true),
            )?;
            self.owner_slots.insert(temporary.owner, slot);
            return Ok(slot);
        }
        let slot = if self.indirect_result(inner) {
            self.call_result_slot(ctx, value, (reg, ty))?
        } else {
            self.hidden_slot(ctx, value, (&format!("{MATERIALIZED_SLOT}{reg}"), ty))?
        };
        self.owner_slots.insert(temporary.owner, slot);
        self.hold_loans(ctx, slot, inner, location)?;
        Ok(slot)
    }

    /// Whether `value`, which operand `expression` evaluated to, is a
    /// temporary a hidden slot may own and destroy: a value, not a reference
    /// to one, that is a fresh temporary, a transfer, or a value the body
    /// defines fresh ([`owned_temporary`]).
    pub fn materializable(&self, ctx: &Context, expression: &ExprTree, value: Value) -> bool {
        let Some(node) = self.tables.expression(self.handled(expression).node) else {
            return false;
        };
        let addressed = self.is_reference(ctx, value)
            && !node.ty.as_ref().is_some_and(|ty| ty.isa::<RefType>(ctx));
        !addressed
            && (fresh_temporary(node)
                || matches!(node.op, CheckedOp::Transfer { .. })
                || owned_temporary(ctx, value, self.value_tys.get(&value).copied()))
    }

    /// `value`, a chained comparison's operand already evaluated, as one
    /// link's call takes it at `location`: through each of `adjustments`, the
    /// adaptations that link's check froze, a literal's materialization at its
    /// target, an `@implicit` conversion the call of its constructor
    /// ([`Self::constructed_from`]). Any other adaptation is refused
    /// (`call.adjustment`).
    pub fn value_adjustments(
        &mut self,
        ctx: &mut Context,
        adjustments: &[CheckedCallValueAdjustment],
        (value, location): (Value, &SourceSpan),
    ) -> Result<Value, EmitError> {
        let mut value = value;
        for adjustment in adjustments {
            value = match adjustment {
                CheckedCallValueAdjustment::MaterializeLiteral { target } => {
                    self.materialize(ctx, value, target.0, location)?
                }
                CheckedCallValueAdjustment::ImplicitConversion(conversion) => {
                    let constructor = (
                        conversion.constructor.as_str(),
                        &conversion.instantiated_args[..],
                    );
                    let shape = self.constructor_shape(ctx, constructor)?;
                    let argument = (shape, Element::value(value));
                    self.constructed_from(ctx, conversion, argument, location)?
                }
                CheckedCallValueAdjustment::IndexNormalization { .. } => {
                    return self.refuse("call.adjustment");
                }
            };
        }
        Ok(value)
    }

    /// The call of the constructor, of shape `shape`, of conversion
    /// `conversion` on `argument`, its owned source, adapted
    /// ([`Self::adapted_source`]), at `location`, typed as the conversion's
    /// target and numbered before its raise flag.
    fn constructed_from(
        &mut self,
        ctx: &mut Context,
        conversion: &ImplicitConstruct,
        (shape, argument): (ConstructorShape, Element),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let gathers = shape.gathers();
        let argument = self.adapted_source(ctx, conversion, (argument, gathers), location)?;
        let callee = self.applied_symbol(
            ctx,
            conversion.constructor.as_str(),
            conversion.instantiated_args.clone(),
        )?;
        let dest = self.fresh(location, None);
        let edge = self.raise_edge(
            ctx,
            (conversion.raises.map(TypeHandle::from), None),
            location,
        )?;
        let (operands, collector) = self.constructor_operands(ctx, shape, argument, location)?;
        self.collecting_call_op(
            ctx,
            (CallTarget::function(callee), operands, collector),
            (dest, conversion.ty.0),
            edge.as_ref(),
        )
    }

    /// Put the loans the temporary `expression` carries on hidden slot `slot`,
    /// which holds it, at `location`.
    pub fn hold_loans(
        &mut self,
        ctx: &mut Context,
        slot: VarId,
        expression: &ExprTree,
        location: &SourceSpan,
    ) -> Result<(), EmitError> {
        let loans = self.aggregate_borrows(ctx, expression)?;
        self.establish_loans(ctx, slot, &loans, location)?;
        if !loans.is_empty() {
            self.aggregate_loans.insert(slot, loans);
        }
        Ok(())
    }

    /// Where the call of a conversion's `constructor`, at compile-time
    /// arguments `arguments`, passes its source, operand 0, and the defaults
    /// its further parameters take. One that collects `**kwargs`, or owns its
    /// `*args`, converts nothing, and is refused (`conversion.variadic`).
    fn constructor_shape(
        &self,
        ctx: &Context,
        (constructor, arguments): (&str, &[PayloadTyArg]),
    ) -> Result<ConstructorShape, EmitError> {
        let Some(callee) = self.callee(ctx, constructor)? else {
            return Ok(ConstructorShape {
                filled: FilledCall::as_written(vec![0]),
                collects: None,
            });
        };
        let callee = ShapedCallee::Declared(callee);
        let shape = self.shape(ctx, &callee)?;
        if shape.kw_variadic().is_some() || owns_elements(&shape) {
            return self.refuse("conversion.variadic");
        }
        let bindings =
            || self.callee_bindings(ctx, (constructor, &callee, &shape), None, arguments);
        let filled = self.place_filled(ctx, &shape, bindings, (vec![0], Vec::new()))?;
        let bindings = filled.collected.as_ref().map(|_| bindings()).transpose()?;
        Ok(ConstructorShape {
            filled,
            collects: bindings.map(|bindings| (shape, bindings)),
        })
    }

    /// The operands of the call of a constructor of shape `shape` on
    /// `argument` at `location`: the argument, then each default the
    /// constructor's further parameters take, built right before the call
    /// ([`Emitter::filled_defaults`]), then the collector of its `*args`, which
    /// gathers the argument when no parameter before it takes it
    /// ([`Emitter::collector`]), with what keeps its referent live after the
    /// call.
    fn constructor_operands(
        &mut self,
        ctx: &mut Context,
        shape: ConstructorShape,
        argument: Element,
        location: &SourceSpan,
    ) -> Result<(Vec<Value>, Option<CollectorOperand>), EmitError> {
        let gathers = shape.gathers();
        let ConstructorShape { filled, collects } = shape;
        let mut defaults = self.filled_defaults(ctx, &filled.defaults, location)?;
        let passed = match &argument {
            Element::Value { value, .. } if !gathers => Some(*value),
            _ => None,
        };
        let collector = match (collects, filled.collector_position()) {
            (Some((shape, bindings)), Some(position)) => {
                let element = gathers.then_some(Gathered {
                    element: argument,
                    ty: None,
                    unpacked: false,
                });
                let (built, postlude) =
                    self.collector(ctx, (&shape, &bindings), element.as_slice(), location)?;
                defaults.push(built);
                Some(CollectorOperand {
                    position,
                    postlude,
                    span: location.clone(),
                    location: Some(location.clone()),
                })
            }
            _ => None,
        };
        let Some(operands) = filled.operands(&[passed], &defaults) else {
            return self.refuse("conversion.operand");
        };
        Ok((operands, collector))
    }

    /// `argument`, the source of `conversion`, as the constructor takes it at
    /// `location`: a source literal materialized at the constructor's
    /// parameter, then a `@__nonmaterializable` source's materialization
    /// ([`Self::materialize_source`]), whose slot the constructor's collector
    /// addresses when it `gathers` the source.
    fn adapted_source(
        &mut self,
        ctx: &mut Context,
        conversion: &ImplicitConstruct,
        (argument, gathers): (Element, bool),
        location: &SourceSpan,
    ) -> Result<Element, EmitError> {
        if conversion.source_literal.is_none() && conversion.materialization.is_none() {
            return Ok(argument);
        }
        let Element::Value { mut value, .. } = argument else {
            return self.refuse("conversion.adapted_place");
        };
        // A parameter constant typed a literal may hold a scalar, which is itself.
        let literal = (self.value_tys.get(&value)).is_none_or(|ty| is_numeric_literal(ctx, *ty));
        if let Some(parameter) = conversion.source_literal.filter(|_| literal) {
            value = self.materialize(ctx, value, parameter.0, location)?;
        }
        match &conversion.materialization {
            Some(materialization) => {
                self.materialize_source(ctx, value, (materialization, gathers), location)
            }
            None => Ok(Element::value(value)),
        }
    }

    /// The result `value`, register `reg`, of conversion `conversion`, which
    /// borrows its source's storage, held: in a hidden slot
    /// (`$conv_view_r<N>`, or its call-result slot when the constructor
    /// returns it through memory) carrying `loans`, at `location`.
    fn held_result(
        &mut self,
        ctx: &mut Context,
        conversion: &ImplicitConstruct,
        (value, reg): (Value, u32),
        (loans, location): (Vec<PlaceLoan>, &SourceSpan),
    ) -> Result<AnyValue<'static>, EmitError> {
        let ty = conversion.ty.0;
        let indirect = conversion.indirect_result;
        let slot = if indirect {
            self.call_result_slot(ctx, value, (reg, ty))?
        } else {
            self.hidden_slot(ctx, value, (&format!("{VIEW_SLOT}{reg}"), ty))?
        };
        self.establish_loans(ctx, slot, &loans, location)?;
        self.aggregate_loans.insert(slot, loans);
        Ok(AnyValue::Memory(MRValue::View { slot, ty, indirect }))
    }

    /// The owned value of `written`, the source of a conversion at `location`
    /// whose constructor takes it, or the element it is when the constructor's
    /// collector `gathers` it.
    fn owned_source(
        &mut self,
        ctx: &mut Context,
        written: Source<'_>,
        gathers: bool,
        location: &SourceSpan,
    ) -> Result<Element, EmitError> {
        let value = match written {
            Source::Value(source, operand) if gathers => {
                return self.borrowed_element(ctx, (source, operand), None);
            }
            Source::Slot(slot) if gathers => {
                let place = self.hidden_place(ctx, slot)?;
                return Ok(self.element_at(ctx, place, (location.clone(), false)));
            }
            Source::Value(source, operand) => {
                self.load_written(ctx, source, operand, Uses::default())
            }
            Source::Slot(slot) => self.slot_forward(ctx, slot, location),
            Source::Display(call) => self.finish_call(ctx, *call),
            Source::Place { .. } | Source::Temporary { .. } => self.refuse("conversion.unowned"),
        };
        value.map(Element::value)
    }

    /// The source `source` of a conversion whose constructor reads it by
    /// address ([`ConversionSource::Read`]), `written` already, passed as its
    /// immutable reference ([`ReadSource`]): a named place's, read where it
    /// lies, through the `ref` binding that reaches it; the reference a `ref`
    /// binding's slot holds ([`Emitter::addressed_read`]); the reference a call
    /// returns or a conditional selects; a temporary's call-result slot's when
    /// its producer returns it through memory; a temporary's field's
    /// ([`Emitter::emit_load`]); else the value itself. One the constructor's
    /// collector `gathers` is the place it lies at, with no reference built.
    fn read_source(
        &mut self,
        ctx: &mut Context,
        source: &ExprTree,
        written: Source<'_>,
        gathers: bool,
    ) -> Result<ReadSource, EmitError> {
        let Some(node) = self.tables.expression(self.handled(source).node) else {
            return self.refuse("expr.unchecked");
        };
        let location = node.location();
        let uses = Uses {
            addressed: true,
            ..Uses::default()
        };
        let (source, value) = match written {
            Source::Place { place, .. } => {
                return self.held_source(ctx, place, gathers, &location);
            }
            Source::Slot(slot) => {
                let place = self.hidden_place(ctx, slot)?;
                return self.held_source(ctx, place, gathers, &location);
            }
            Source::Temporary { .. } => return self.refuse("conversion.unowned"),
            Source::Display(call) => (source, self.finish_call(ctx, *call)?),
            Source::Value(source, operand) if gathers => {
                match self.borrowed_element(ctx, (source, operand), None)? {
                    Element::Value { value, owner: None } => (source, value),
                    element => return Ok(ReadSource::Held(element)),
                }
            }
            Source::Value(source, operand) => {
                (source, self.load_written(ctx, source, operand, uses)?)
            }
        };
        if self.is_reference(ctx, value) {
            return Ok(ReadSource::Held(if gathers {
                Element::Reference(value)
            } else {
                Element::value(value)
            }));
        }
        if let Some(slot) = self.result_storage(ctx, source, value)? {
            let place = self.hidden_place(ctx, slot)?;
            return self.held_source(ctx, place, gathers, &location);
        }
        Ok(ReadSource::Unheld(value))
    }

    /// A conversion's source that lies at `place`, as its constructor reads it
    /// at `location`: the place's immutable reference, or the place itself when
    /// the constructor's collector `gathers` it.
    fn held_source(
        &mut self,
        ctx: &mut Context,
        place: Place,
        gathers: bool,
        location: &SourceSpan,
    ) -> Result<ReadSource, EmitError> {
        let held = if gathers {
            self.element_at(ctx, place, (location.clone(), false))
        } else {
            Element::value(self.addressed_read(ctx, &place, location)?)
        };
        Ok(ReadSource::Held(held))
    }

    /// The view conversion `conversion`, node `id`, of `source`, its place
    /// `written` already, at `location`, whose constructor's `ref [origin]` parameter borrows the
    /// named place the source designates: the place's mutable reference,
    /// narrowed to the place's own mutability, numbered where the source is
    /// read, through the `ref` binding that reaches it; the reference a `ref`
    /// binding's slot holds ([`Emitter::stored_handle_operand`]); the
    /// constructor's call, its result originating in the place's root; then
    /// the result held in a hidden slot (`$conv_view_r<N>`, or its call-result
    /// slot when the constructor returns it through memory) carrying the
    /// borrow's loan, and read out of it as `uses` takes it. A source that
    /// names no place lends the storage its value was read from, whose loans
    /// are those of the hidden handle the place goes through, else one of the
    /// whole place, recorded for the conversion ([`Self::aggregate_borrows`]).
    fn view_conversion(
        &mut self,
        ctx: &mut Context,
        (id, conversion): (CheckedNodeId, &ImplicitConstruct),
        (source, written, location): (&ExprTree, Source<'_>, &SourceSpan),
        mutable: bool,
    ) -> Result<AnyValue<'static>, EmitError> {
        let Source::Place { place, placed } = written else {
            return self.refuse("conversion.borrow_literal");
        };
        let constructor = (
            conversion.constructor.as_str(),
            &conversion.instantiated_args[..],
        );
        let shape = self.constructor_shape(ctx, constructor)?;
        let argument = if shape.gathers() {
            self.element_at(ctx, place.clone(), (location.clone(), false))
        } else if self.holds_reference(ctx, &place) {
            let wanted = OriginMutSlot::Known(false);
            Element::value(self.stored_handle_operand(ctx, (&place, wanted), location)?)
        } else {
            let handle_ty = self.place_handle_ty(ctx, &place, OriginMutSlot::Known(true))?;
            let origin = if placed {
                read_origin(&place)
            } else {
                place.root
            };
            Element::value(self.place_reference(ctx, &place, handle_ty, (location, origin))?)
        };
        let callee = self.applied_symbol(
            ctx,
            conversion.constructor.as_str(),
            conversion.instantiated_args.clone(),
        )?;
        let dest = self.fresh(location, Some(place.root));
        let reg = dest.0;
        let edge = self.raise_edge(
            ctx,
            (conversion.raises.map(TypeHandle::from), None),
            location,
        )?;
        let (operands, collector) = self.constructor_operands(ctx, shape, argument, location)?;
        let built = self.collecting_call_op(
            ctx,
            (CallTarget::function(callee), operands, collector),
            (dest, conversion.ty.0),
            edge.as_ref(),
        )?;
        let loans = if self.names_place(ctx, source) {
            self.view_loans(ctx, (source, conversion.ty.0), mutable)?
        } else if let Some(handle) = place.through {
            self.aggregate_loans
                .get(&handle)
                .into_iter()
                .flatten()
                .map(|loan| PlaceLoan {
                    setup: false,
                    ..loan.clone()
                })
                .collect()
        } else {
            vec![PlaceLoan {
                place,
                mutable,
                interior: None,
                shared: false,
                setup: false,
            }]
        };
        if !self.names_place(ctx, source) {
            self.conversion_view_loans.insert(id, loans.clone());
        }
        self.held_result(ctx, conversion, (built, reg), (loans, location))
    }

    /// The slot of `temporary`'s owner once it holds the temporary, one that is
    /// no reference.
    fn holding_slot(&self, ctx: &Context, temporary: MaterializedTemporary) -> Option<VarId> {
        let slot = self.owner_slots.get(&temporary.owner).copied()?;
        let ty = self.slot_tys.get(&slot)?;
        (!isa::<RefType>(ctx, *ty)).then_some(slot)
    }

    /// Whether `value` is typed as a reference.
    pub fn is_reference(&self, ctx: &Context, value: Value) -> bool {
        self.value_tys
            .get(&value)
            .is_some_and(|ty| isa::<RefType>(ctx, *ty))
    }

    /// The source `source`, at `location`, of `conversion`, a temporary the
    /// check materialized as `temporary`, stored in its owner's slot
    /// ([`Self::stored_source`]); a compile-time one is stored where it is
    /// converted, since emitting it builds no op.
    fn write_materialized<'e>(
        &mut self,
        ctx: &mut Context,
        conversion: &ImplicitConstruct,
        (source, location): (&'e ExprTree, &SourceSpan),
        temporary: MaterializedTemporary,
    ) -> Result<Source<'e>, EmitError>
    where
        'a: 'e,
    {
        let borrows = matches!(conversion.source, ConversionSource::Borrow { .. });
        if conversion.materialization.is_some() || (conversion.source_literal.is_some() && !borrows)
        {
            return self.refuse("conversion.materialized_literal");
        }
        if let Some(slot) = self.holding_slot(ctx, temporary) {
            return Ok(Source::Temporary {
                slot,
                reference: None,
            });
        }
        let inner = self.handled(source);
        let operand = self.write_value(ctx, inner)?;
        if matches!(operand.value, AnyValue::Param(_)) {
            return Ok(Source::Value(inner, operand));
        }
        self.stored_source(ctx, conversion, (inner, operand), (temporary, location))
    }

    /// The materialized source `inner`, emitted as `operand`, of `conversion`,
    /// at `location`, a compile-time string first wrapped in the nominal
    /// `String` a view constructor lends, stored once in the slot of the owner
    /// of `temporary` (its call-result slot when it returns through memory,
    /// else `$mat_r<N>`) with the loans it carries.
    fn stored_source<'e>(
        &mut self,
        ctx: &mut Context,
        conversion: &ImplicitConstruct,
        (inner, operand): (&ExprTree, Operand<'_>),
        (temporary, location): (MaterializedTemporary, &SourceSpan),
    ) -> Result<Source<'e>, EmitError> {
        let mut value = self.load_written(ctx, inner, operand, Uses::default())?;
        value = self.nominal_string_view(ctx, value, conversion, location)?;
        if let Some(parameter) = &conversion.source_literal {
            value = self.materialize(ctx, value, parameter.0, location)?;
        }
        let slot = self.materialized_slot(ctx, (inner, value), temporary, location)?;
        Ok(Source::Temporary {
            slot,
            reference: self.is_reference(ctx, value).then_some(value),
        })
    }

    /// The conversion `conversion` of `source`, at `location`, whose source,
    /// `written` already, is a temporary the check materialized as `temporary`,
    /// stored in its owner's slot ([`Self::stored_source`]): the slot passed as the reference the constructor
    /// binds, or read whole for an owned source; the constructor's call; then
    /// its result held carrying a loan of the slot ([`Self::held_result`]).
    fn materialized_conversion(
        &mut self,
        ctx: &mut Context,
        (id, conversion): (CheckedNodeId, &ImplicitConstruct),
        (source, written, location): (&ExprTree, Source<'_>, &SourceSpan),
        temporary: MaterializedTemporary,
    ) -> Result<AnyValue<'static>, EmitError> {
        let inner = self.handled(source);
        let Some(inner_node) = self.tables.expression(inner.node) else {
            return self.refuse("expr.unchecked");
        };
        let written = match written {
            Source::Value(inner, operand) => {
                self.stored_source(ctx, conversion, (inner, operand), (temporary, location))?
            }
            written => written,
        };
        let Source::Temporary { slot, reference } = written else {
            return self.refuse("conversion.materialized_literal");
        };
        let place = self.hidden_place(ctx, slot)?;
        let Some(slot_ty) = place.ty else {
            return self.refuse("slot.untyped");
        };
        let wanted = match conversion.source {
            ConversionSource::Borrow { .. } => Some(OriginMutSlot::Known(true)),
            ConversionSource::Read => Some(OriginMutSlot::Known(false)),
            ConversionSource::Owned => None,
        };
        let constructor = (
            conversion.constructor.as_str(),
            &conversion.instantiated_args[..],
        );
        let shape = self.constructor_shape(ctx, constructor)?;
        let argument = match (reference, wanted) {
            (Some(reference), _) if shape.gathers() => Element::Reference(reference),
            (Some(reference), _) => Element::value(reference),
            (None, _) if shape.gathers() => {
                self.element_at(ctx, place.clone(), (location.clone(), false))
            }
            (None, Some(wanted)) => {
                let handle_ty = self.place_handle_ty(ctx, &place, wanted)?;
                Element::value(self.place_reference(ctx, &place, handle_ty, (location, slot))?)
            }
            (None, None) => {
                let read = self.load_place(ctx, &place, slot_ty, (location, slot))?;
                self.value_tys.insert(read, slot_ty);
                Element::value(read)
            }
        };
        let callee = self.applied_symbol(
            ctx,
            conversion.constructor.as_str(),
            conversion.instantiated_args.clone(),
        )?;
        let dest = self.fresh(location, Some(slot));
        let reg = dest.0;
        let edge = self.raise_edge(
            ctx,
            (conversion.raises.map(TypeHandle::from), None),
            location,
        )?;
        let (operands, collector) = self.constructor_operands(ctx, shape, argument, location)?;
        let built = self.collecting_call_op(
            ctx,
            (CallTarget::function(callee), operands, collector),
            (dest, conversion.ty.0),
            edge.as_ref(),
        )?;
        let mutable = match conversion.source {
            ConversionSource::Borrow { mutable }
                if matches!(
                    inner_node.op,
                    CheckedOp::ParamConstant { .. }
                        | CheckedOp::Identifier(..)
                        | CheckedOp::Member { .. }
                ) =>
            {
                mutable
            }
            _ => temporary.mutable,
        };
        let loans = vec![PlaceLoan {
            place,
            mutable,
            interior: None,
            shared: false,
            setup: false,
        }];
        self.conversion_view_loans.insert(id, loans.clone());
        self.held_result(ctx, conversion, (built, reg), (loans, location))
    }

    /// `value` wrapped in the nominal `String` a view constructor lends,
    /// when it is a compile-time string and `conversion`'s constructor takes
    /// one: the call of `String`'s `StringLiteral` initializer, at the
    /// literal's text.
    fn nominal_string_view(
        &mut self,
        ctx: &mut Context,
        value: Value,
        conversion: &ImplicitConstruct,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let Some(literal) = self
            .value_tys
            .get(&value)
            .copied()
            .filter(|ty| is_string_literal(ctx, *ty))
            .filter(|_| single_nominal_string_ctor(conversion.constructor.as_str()))
        else {
            return Ok(value);
        };
        let text = declared_struct(ctx, literal).map_or_default(|literal| literal.args.clone());
        let callee =
            self.applied_symbol(ctx, LangMethod::StringFromStringLiteral.symbol(), text)?;
        let dest = self.fresh(location, None);
        let ty = application(ctx, LangItem::String.linked(), Vec::new());
        self.call_op(
            ctx,
            CallTarget::function(callee),
            vec![value],
            (dest, ty),
            None,
        )
    }

    /// `value`, a `@__nonmaterializable` source, materialized to its
    /// target through `materialization`, the target's `@implicit` constructor,
    /// at `location`: the constructor's call, then, when the converting
    /// constructor reads a target owning droppable storage, its call-result
    /// slot, read whole, or passed as its immutable reference when it is read
    /// by address, or the slot itself when the constructor's collector `gathers`
    /// it.
    fn materialize_source(
        &mut self,
        ctx: &mut Context,
        value: Value,
        (materialization, gathers): (&ConversionMaterialization, bool),
        location: &SourceSpan,
    ) -> Result<Element, EmitError> {
        let ty = materialization.ty.0;
        let callee = self.applied_symbol(
            ctx,
            &materialization.constructor,
            materialization.instantiated_args.clone(),
        )?;
        let dest = self.fresh(location, None);
        let reg = dest.0;
        let built = self.call_op(
            ctx,
            CallTarget::function(callee),
            vec![value],
            (dest, ty),
            None,
        )?;
        if !materialization.reads || !owns_droppable_storage(ctx, ty) {
            return Ok(Element::value(built));
        }
        let slot = self.call_result_slot(ctx, built, (reg, ty))?;
        let place = Place::root(slot, Some(ty));
        if gathers {
            return Ok(self.element_at(ctx, place, (location.clone(), false)));
        }
        if materialization.by_address {
            let handle_ty = self.place_handle_ty(ctx, &place, OriginMutSlot::Known(false))?;
            let reference = self.place_reference(ctx, &place, handle_ty, (location, slot))?;
            return Ok(Element::value(reference));
        }
        let read = self.load_place(ctx, &place, ty, (location, slot))?;
        self.value_tys.insert(read, ty);
        Ok(Element::value(read))
    }
}

/// Where the call of a conversion's constructor passes its source
/// ([`Emitter::constructor_shape`]), with, for a variadic constructor, its
/// shape and what its collector closes over.
struct ConstructorShape {
    filled: FilledCall,
    collects: Option<(CallShape, DefaultBindings)>,
}

impl ConstructorShape {
    /// Whether the constructor's collector gathers the source.
    fn gathers(&self) -> bool {
        self.filled.gathers(0)
    }
}

/// How [`Emitter::read_source`] passes a conversion's by-address source.
enum ReadSource {
    /// What the constructor takes: the source's reference, built where the
    /// source is read, or the element its collector gathers.
    Held(Element),
    /// The source's value, which no storage holds, bound to a hidden slot
    /// once the constructor's result is numbered.
    Unheld(Value),
}
