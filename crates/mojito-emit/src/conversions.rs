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

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;
use pliron::value::{DefiningEntity, Value};

use mojito_ast::lang_items::{LangItem, LangMethod};
use mojito_checked::checked::{
    CheckedCallValueAdjustment, CheckedExpr, CheckedNodeId, CheckedOp, ConversionMaterialization,
    ConversionSource, ImplicitConstruct, ImplicitOp, MaterializedTemporary,
};
use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;
use mojito_dialect::hlcf::ops::{ComptimeIfOp, IfOp};
use mojito_dialect::kgen::aggregate::StructCreateOp;
use mojito_dialect::kgen::call::CallOp;
use mojito_dialect::kgen::constant::ParamConstantOp;
use mojito_dialect::kgen::param::domain::{closed_type, declared_struct};
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::lifecycle_rules::use_constructor_member;
use mojito_dialect::lit::origin::{PayloadSeg, place_parts};
use mojito_dialect::lit::type_decl_info::is_string_literal;
use mojito_dialect::lit::types::RefType;
use mojito_dialect::lit::var::{Access, RefLoadOp, RefStoreOp};
use mojito_dialect::mojito::call::optional_name;
use mojito_dialect::mojito::constant::LiteralMaterializeOp;
use mojito_dialect::mojito::lifecycle::ValueCopyOp;
use mojito_dialect::mojito::slot::{PayloadUseMode, RefMakeOp, VarStoreAttr, VarUseAttr};
use mojito_dialect::place::{Place, PlaceLoan, UseMode};
use mojito_dialect::pop::memory::pointer_struct;
use mojito_dialect::slots::{MATERIALIZED_SLOT, VIEW_SLOT};
use mojito_dialect::type_facts::owns_droppable_storage;
use mojito_dialect::types::{import_type, isa};
use mojito_hir::hir::HirExpr;
use mojito_symbol::symbol::single_nominal_string_ctor;
use mojito_types::ct::MLIR_VALUE_FIELD;
use mojito_types::origin::Mutability;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyArg, TyKind};

use crate::call_shape::ShapedCallee;
use crate::calls::{CallTarget, CollectorOperand};
use crate::collectors::Gathered;
use crate::emitter::{EmitError, Emitter};
use crate::exprs::{Uses, callable_value};
use crate::origin_loans::{construction_origin_places, pointer_place_loan};
use crate::places::read_origin;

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

impl Emitter<'_> {
    /// The value of the `@implicit` conversion `conversion`, node `id`, of
    /// `source`: a materialized source's ([`Self::materialized_conversion`]),
    /// a view constructor's ([`Self::view_conversion`]), or else the source's
    /// value, its reference when the constructor reads it by address
    /// ([`Self::read_source`]), a source literal materialized at the
    /// constructor's parameter, a `@__nonmaterializable` source's
    /// materialization, then the constructor's call on it, typed as the
    /// conversion's target, numbered before its raise flag. A result held in a
    /// slot is read as `uses` takes it ([`Self::held_result`]).
    pub fn conversion(
        &mut self,
        ctx: &mut Context,
        (id, conversion): (CheckedNodeId, &ImplicitConstruct),
        source: &HirExpr,
        uses: Uses,
    ) -> Result<Value, EmitError> {
        let Some(source_node) = self.tables.expression(source.node) else {
            return self.refuse("expr.unchecked");
        };
        self.constructor_shape(&conversion.constructor)?;
        let location = source_node.location();
        if let Some(temporary) = self.tables.materialized_temporary(source.node) {
            return self.materialized_conversion(
                ctx,
                (id, conversion),
                (source, &location),
                (temporary, uses),
            );
        }
        if let ConversionSource::Borrow { mutable } = conversion.source {
            return self.view_conversion(
                ctx,
                (id, conversion),
                (source, &location),
                (mutable, uses),
            );
        }
        if conversion.source == ConversionSource::Owned {
            let value = self.value(ctx, source)?;
            return self.convert_value(ctx, conversion, value, &location);
        }
        let (mut argument, unheld) = match self.read_source(ctx, source)? {
            ReadSource::Reference(reference) => (reference, false),
            ReadSource::Unheld(value) => (value, true),
        };
        if let Some(parameter) = &conversion.source_literal {
            argument =
                self.materialize(ctx, argument, self.imported(ctx, parameter)?, &location)?;
        }
        if let Some(materialization) = &conversion.materialization {
            argument = self.materialize_source(ctx, argument, materialization, &location)?;
        }
        let callee = self.callee_symbol(
            ctx,
            conversion.constructor.as_str(),
            &conversion.instantiated_args,
        )?;
        let dest = self.fresh(&location, None);
        let edge = self.raise_edge(
            ctx,
            (self.imported_option(ctx, conversion.raises.as_ref())?, None),
            &location,
        )?;
        if unheld {
            let argument_ty = self.value_tys.get(&argument).copied();
            let ty = self.or_imported(ctx, argument_ty, source_node.ty.as_ref())?;
            if let Some(ty) = ty.filter(|_| self.materializable(ctx, source, argument)) {
                argument = self.materialize_in_slot(ctx, source, argument, ty)?;
            }
        }
        let (operands, collector) = self.constructor_operands(
            ctx,
            (
                conversion.constructor.as_str(),
                &conversion.instantiated_args,
            ),
            argument,
            &location,
        )?;
        self.collecting_call_op(
            ctx,
            (CallTarget::function(callee), operands, collector),
            (dest, self.imported(ctx, &conversion.ty)?),
            (edge.as_ref(), None),
        )
    }

    /// The `@implicit` conversion `conversion` of `value`, the owned value of
    /// its source, at `location`: a source literal materialized at the
    /// constructor's parameter, a `@__nonmaterializable` source's
    /// materialization, then the constructor's call on it, typed as the
    /// conversion's target, numbered before its raise flag. A source the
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
        self.constructor_shape(&conversion.constructor)?;
        let mut argument = value;
        if let Some(parameter) = &conversion.source_literal {
            argument = self.materialize(ctx, argument, self.imported(ctx, parameter)?, location)?;
        }
        if let Some(materialization) = &conversion.materialization {
            argument = self.materialize_source(ctx, argument, materialization, location)?;
        }
        let callee = self.callee_symbol(
            ctx,
            conversion.constructor.as_str(),
            &conversion.instantiated_args,
        )?;
        let dest = self.fresh(location, None);
        let edge = self.raise_edge(
            ctx,
            (self.imported_option(ctx, conversion.raises.as_ref())?, None),
            location,
        )?;
        let (operands, collector) = self.constructor_operands(
            ctx,
            (
                conversion.constructor.as_str(),
                &conversion.instantiated_args,
            ),
            argument,
            location,
        )?;
        self.collecting_call_op(
            ctx,
            (CallTarget::function(callee), operands, collector),
            (dest, self.imported(ctx, &conversion.ty)?),
            (edge.as_ref(), None),
        )
    }

    /// The error in `slot`, of type `ty`, converted by `conversion` at `site`
    /// in a converting raise's error region, as upstream's `emitRaise`
    /// converts a raised value to its error slot's type: the constructor's
    /// call on the slot's immutable `!lit.ref` when it reads the error where
    /// it lies (`by_address`), its collector readdressing it and keeping the
    /// slot live, else on the error moved out of the slot.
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
        self.constructor_shape(constructor.0)?;
        let raised = if conversion.by_address {
            let place = Place::root(slot, Some(ty));
            let handle_ty = self.place_handle_ty(ctx, &place, Mutability::Immutable)?;
            self.place_reference(ctx, &place, handle_ty, (site, slot))?
        } else {
            self.move_out_of(ctx, (slot, ty), Some((site, None)))?
        };
        let callee = self.callee_symbol(ctx, constructor.0, constructor.1)?;
        let dest = self.fresh(site, None);
        let (operands, collector) = self.constructor_operands(ctx, constructor, raised, site)?;
        self.collecting_call_op(
            ctx,
            (CallTarget::function(callee), operands, collector),
            (dest, self.imported(ctx, &conversion.ty)?),
            (None, None),
        )
    }

    /// The loans the view conversion `conversion` of `source` holds: a
    /// whole-place loan of the named place it borrows, as mutable as the check
    /// bound it. A source naming no place is refused.
    pub fn view_loans(
        &mut self,
        ctx: &Context,
        (source, built): (&HirExpr, TypeHandle),
        mutable: bool,
    ) -> Result<Vec<PlaceLoan>, EmitError> {
        if !self.names_place(source) {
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
        expression: &HirExpr,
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
        let handle_ty = self.place_handle_ty(ctx, &place, Mutability::Immutable)?;
        let reference = self.place_reference(ctx, &place, handle_ty, (&location, slot))?;
        let loans = self.aggregate_borrows(ctx, expression)?;
        self.establish_loans(ctx, slot, &loans, &location)?;
        if !loans.is_empty() {
            self.aggregate_loans.insert(slot, loans);
        }
        Ok(reference)
    }

    /// The owner's slot of `expression`, a temporary the check materialized as
    /// `temporary`, evaluated and stored there once
    /// ([`Self::materialized_slot`]); with its value when that is itself a
    /// reference, which a consumer passes as it is.
    pub fn stored_temporary(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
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

    /// The value of call operand `expression`, a temporary the check
    /// materialized as `temporary`: stored in its owner's slot
    /// ([`Self::stored_temporary`]), then the slot's reference, as mutable
    /// as `wanted` and the slot allow, when the operand is passed by
    /// address, else the slot read whole.
    pub fn materialized_operand(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        temporary: MaterializedTemporary,
        wanted: Option<Mutability>,
    ) -> Result<Value, EmitError> {
        let (slot, reference) = self.stored_temporary(ctx, expression, temporary)?;
        if let Some(reference) = reference {
            return Ok(reference);
        }
        let Some(location) = self
            .tables
            .expression(expression.node)
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let place = self.hidden_place(ctx, slot)?;
        let Some(ty) = place.ty else {
            return self.refuse("slot.untyped");
        };
        if let Some(wanted) = wanted {
            let handle_ty = self.place_handle_ty(ctx, &place, wanted)?;
            return self.place_reference(ctx, &place, handle_ty, (&location, slot));
        }
        let read = self.load_place(ctx, &place, ty, (&location, slot))?;
        self.value_tys.insert(read, ty);
        Ok(read)
    }

    /// Whether `expression` applies an `@implicit` conversion under the
    /// implicit operations over it.
    pub fn converts(&self, expression: &HirExpr) -> bool {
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
    pub fn names_place(&self, expression: &HirExpr) -> bool {
        self.tables
            .expression(self.handled(expression).node)
            .is_some_and(|node| match &node.op {
                CheckedOp::Identifier(name, _) => self.function_name(node, name).is_none(),
                CheckedOp::Member { field, .. } => {
                    callable_value(node).is_none() && field != MLIR_VALUE_FIELD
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
        (inner, value): (&HirExpr, Value),
        temporary: MaterializedTemporary,
        location: &SourceSpan,
    ) -> Result<VarId, EmitError> {
        if let Some(slot) = self.owner_slots.get(&temporary.owner).copied() {
            return Ok(slot);
        }
        let ty = self.value_or_node_ty(ctx, value, inner.node)?;
        let (Some(ty), Some(reg)) = (ty, self.value_regs.get(&value).copied()) else {
            return self.refuse("expr.untyped");
        };
        if self.binders.lifted {
            let slot = self.intern_slot(ctx, &format!("{MATERIALIZED_SLOT}{reg}"))?;
            self.comptime_memory(ctx, location, slot, (value, ty), &Mutability::Mutable)?;
            self.owner_slots.insert(temporary.owner, slot);
            return Ok(slot);
        }
        let slot = if self.indirect_result(inner) {
            self.call_result_slot(ctx, value, (reg, ty))?
        } else {
            self.hidden_slot(ctx, value, (&format!("{MATERIALIZED_SLOT}{reg}"), ty))?
        };
        self.owner_slots.insert(temporary.owner, slot);
        let loans = self.aggregate_borrows(ctx, inner)?;
        self.establish_loans(ctx, slot, &loans, location)?;
        if !loans.is_empty() {
            self.aggregate_loans.insert(slot, loans);
        }
        Ok(slot)
    }

    /// Whether `value`, which operand `expression` evaluated to, is a
    /// temporary a hidden slot may own and destroy: a value, not a reference
    /// to one, that is a fresh temporary, a transfer, or a value the body
    /// defines fresh ([`owned_temporary`]).
    pub fn materializable(&self, ctx: &Context, expression: &HirExpr, value: Value) -> bool {
        let Some(node) = self.tables.expression(self.handled(expression).node) else {
            return false;
        };
        let addressed = self.is_reference(ctx, value)
            && !node
                .ty
                .as_ref()
                .is_some_and(|ty| matches!(ty.kind(), TyKind::Ref(_)));
        !addressed
            && (fresh_temporary(node)
                || matches!(node.op, CheckedOp::Transfer { .. })
                || owned_temporary(ctx, value, self.value_tys.get(&value).copied()))
    }

    /// `value`, a chained comparison's operand already evaluated, as one
    /// link's call takes it at `location`: through each of `adjustments`, the
    /// adaptations that link's check froze, a literal's materialization at its
    /// target, an `@implicit` conversion the direct call of its constructor,
    /// typed `parameter_ty`. Any other adaptation is refused
    /// (`call.adjustment`).
    pub fn value_adjustments(
        &mut self,
        ctx: &mut Context,
        adjustments: &[CheckedCallValueAdjustment],
        parameter_ty: Option<TypeHandle>,
        (value, location): (Value, &SourceSpan),
    ) -> Result<Value, EmitError> {
        let mut value = value;
        for adjustment in adjustments {
            value = match adjustment {
                CheckedCallValueAdjustment::MaterializeLiteral { target } => {
                    self.materialize(ctx, value, self.imported(ctx, target)?, location)?
                }
                CheckedCallValueAdjustment::ImplicitConversion {
                    target,
                    instantiated_args,
                    ..
                } => {
                    let callee = self.callee_symbol(ctx, target, instantiated_args)?;
                    let dest = self.fresh(location, None);
                    let ty = parameter_ty.unwrap_or_else(|| closed_type(ctx, &Ty::error()));
                    self.call_op(
                        ctx,
                        CallTarget::function(callee),
                        vec![value],
                        (dest, ty),
                        (None, None),
                    )?
                }
                _ => return self.refuse("call.adjustment"),
            };
        }
        Ok(value)
    }

    /// Refuse a conversion whose `constructor` collects `**kwargs`
    /// (`conversion.variadic`).
    fn constructor_shape(&self, constructor: &str) -> Result<(), EmitError> {
        let Some(declaration) = self.declarations.function(constructor) else {
            return Ok(());
        };
        if declaration.kw_variadic.is_some() {
            return self.refuse("conversion.variadic");
        }
        Ok(())
    }

    /// The operands of the call of a conversion's `constructor` on
    /// `argument` at `location`: the argument, then each default the
    /// constructor's further parameters take, built right before the call
    /// ([`Emitter::filled_defaults`]), bound by the conversion's compile-time
    /// arguments (`instantiated_args`); a constructor collecting `*args` takes
    /// the argument in its collector, built right after the defaults
    /// ([`Emitter::collector`]), with what keeps its referent live after the
    /// call.
    fn constructor_operands(
        &mut self,
        ctx: &mut Context,
        (constructor, instantiated_args): (&str, &[TyArg]),
        argument: Value,
        location: &SourceSpan,
    ) -> Result<(Vec<Value>, Option<CollectorOperand>), EmitError> {
        let Some(declaration) = self.declarations.function(constructor) else {
            return Ok((vec![argument], None));
        };
        let callee = ShapedCallee::Declared(declaration);
        let shape = self.shape(ctx, callee)?;
        let bindings =
            || self.callee_bindings(ctx, (constructor, callee, &shape), None, instantiated_args);
        let filled = self.place_filled(ctx, &shape, bindings, (vec![0], Vec::new()))?;
        let collected = filled.collected.as_ref().map(|_| bindings()).transpose()?;
        let mut defaults = self.filled_defaults(ctx, &filled.defaults, location)?;
        let collector = match (collected, filled.collector_position()) {
            (Some(bindings), Some(position)) => {
                let elements = [Gathered {
                    value: argument,
                    ty: None,
                    unpacked: false,
                }];
                let (pack, postlude) =
                    self.collector(ctx, (&shape, &bindings), &elements, location)?;
                defaults.push(pack);
                Some(CollectorOperand {
                    position,
                    postlude,
                    span: location.clone(),
                    location: Some(location.clone()),
                })
            }
            _ => None,
        };
        Ok((filled.operands(&[argument], &defaults), collector))
    }

    /// The result `value`, register `reg`, of conversion `conversion`, which
    /// borrows its source's storage, held: in a hidden slot
    /// (`$conv_view_r<N>`, or its call-result slot when the constructor
    /// returns it through memory) carrying `loans`, at `location`, then read
    /// out of it as a copy, which names its type's `__copyinit__`; for a
    /// consumer that takes its address (`uses`), the slot's immutable
    /// reference; or, for one that owns a result returned through memory, the
    /// value forwarded out of the slot.
    fn held_result(
        &mut self,
        ctx: &mut Context,
        conversion: &ImplicitConstruct,
        (value, reg): (Value, u32),
        (loans, location): (Vec<PlaceLoan>, &SourceSpan),
        uses: Uses,
    ) -> Result<Value, EmitError> {
        let ty = conversion.ty.clone();
        let slot = if conversion.indirect_result {
            self.call_result_slot(ctx, value, (reg, self.imported(ctx, &ty)?))?
        } else {
            self.hidden_slot(
                ctx,
                value,
                (&format!("{VIEW_SLOT}{reg}"), self.imported(ctx, &ty)?),
            )?
        };
        self.establish_loans(ctx, slot, &loans, location)?;
        self.aggregate_loans.insert(slot, loans);
        if uses.addressed {
            return self.lent_place(
                ctx,
                &Place::root(slot, Some(self.imported(ctx, &ty)?)),
                location,
            );
        }
        if uses.owned && conversion.indirect_result {
            let value = self.slot_forward(ctx, slot, location)?;
            self.value_tys.insert(value, self.imported(ctx, &ty)?);
            return Ok(value);
        }
        let read = self.fresh(location, Some(slot));
        let handle = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let constructor = use_constructor_member(UseMode::Copy)
            .and_then(|member| self.declarations.struct_member(&ty, member));
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::Copy),
            constructor: optional_name(constructor),
        });
        let op = RefLoadOp::new(ctx, self.slot(slot)?, Some(access), handle).get_operation();
        self.define(ctx, op, &[read]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, self.imported(ctx, &ty)?);
        Ok(value)
    }

    /// The source of a conversion whose constructor reads it by address
    /// ([`ConversionSource::Read`]), passed as its immutable reference
    /// ([`ReadSource`]): a named place's, read where it lies, through the
    /// `ref` binding that reaches it; the reference a `ref` binding's slot
    /// holds ([`Emitter::addressed_read`]); a temporary's call-result slot's
    /// when its producer returns it through memory; a temporary's field's
    /// ([`Emitter::place_use`]); else the value itself.
    fn read_source(
        &mut self,
        ctx: &mut Context,
        source: &HirExpr,
    ) -> Result<ReadSource, EmitError> {
        let Some(node) = self.tables.expression(self.handled(source).node) else {
            return self.refuse("expr.unchecked");
        };
        let location = node.location();
        if self.names_place(source) && !self.rooted_at_temporary(source) {
            let place = self.place(ctx, source)?;
            return self
                .addressed_read(ctx, &place, &location)
                .map(ReadSource::Reference);
        }
        let uses = Uses {
            addressed: true,
            ..Uses::default()
        };
        let value = self.operand(ctx, source, uses)?;
        if self.is_reference(ctx, value) {
            return Ok(ReadSource::Reference(value));
        }
        if let Some(slot) = self.result_storage(ctx, source, value)? {
            let place = self.slot_root(slot);
            let handle_ty = self.place_handle_ty(ctx, &place, Mutability::Immutable)?;
            let reference = self.place_reference(ctx, &place, handle_ty, (&location, slot))?;
            return Ok(ReadSource::Reference(reference));
        }
        Ok(ReadSource::Unheld(value))
    }

    /// The view conversion `conversion`, node `id`, of `source`, at
    /// `location`, whose constructor's `ref [origin]` parameter borrows the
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
        (source, location): (&HirExpr, &SourceSpan),
        (mutable, uses): (bool, Uses),
    ) -> Result<Value, EmitError> {
        if conversion.source_literal.is_some() || conversion.materialization.is_some() {
            return self.refuse("conversion.borrow_literal");
        }
        let placed = self.names_place(source)
            && !self.reaches_reference_result(source)
            && !self.rooted_at_unstored(source);
        let place = self.lvalue(ctx, source)?;
        let handle_ty = self.place_handle_ty(ctx, &place, Mutability::Mutable)?;
        let argument = if self.holds_reference(ctx, &place) {
            self.stored_handle_operand(ctx, (&place, Mutability::Immutable), location)?
        } else {
            let origin = if placed {
                read_origin(&place)
            } else {
                place.root
            };
            self.place_reference(ctx, &place, handle_ty, (location, origin))?
        };
        let callee = self.callee_symbol(
            ctx,
            conversion.constructor.as_str(),
            &conversion.instantiated_args,
        )?;
        let dest = self.fresh(location, Some(place.root));
        let reg = dest.0;
        let edge = self.raise_edge(
            ctx,
            (self.imported_option(ctx, conversion.raises.as_ref())?, None),
            location,
        )?;
        let (operands, collector) = self.constructor_operands(
            ctx,
            (
                conversion.constructor.as_str(),
                &conversion.instantiated_args,
            ),
            argument,
            location,
        )?;
        let built = self.collecting_call_op(
            ctx,
            (CallTarget::function(callee), operands, collector),
            (dest, self.imported(ctx, &conversion.ty)?),
            (edge.as_ref(), None),
        )?;
        let loans = if self.names_place(source) {
            self.view_loans(ctx, (source, self.imported(ctx, &conversion.ty)?), mutable)?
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
        if !self.names_place(source) {
            self.conversion_view_loans.insert(id, loans.clone());
        }
        self.held_result(ctx, conversion, (built, reg), (loans, location), uses)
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

    /// The conversion `conversion` of `source`, at `location`, whose source is
    /// a temporary the check materialized as `temporary`: the unconverted
    /// source, a compile-time string first wrapped in the nominal `String` a
    /// view constructor lends, stored once in its owner's slot (its
    /// call-result slot when it returns through memory, else `$mat_r<N>`) with
    /// the loans it carries; the slot passed as the reference the constructor
    /// binds, or read whole for an owned source; the constructor's call; then
    /// its result held carrying a loan of the slot ([`Self::held_result`]).
    fn materialized_conversion(
        &mut self,
        ctx: &mut Context,
        (id, conversion): (CheckedNodeId, &ImplicitConstruct),
        (source, location): (&HirExpr, &SourceSpan),
        (temporary, uses): (MaterializedTemporary, Uses),
    ) -> Result<Value, EmitError> {
        let borrows = matches!(conversion.source, ConversionSource::Borrow { .. });
        if conversion.materialization.is_some() || (conversion.source_literal.is_some() && !borrows)
        {
            return self.refuse("conversion.materialized_literal");
        }
        let inner = self.handled(source);
        let Some(inner_node) = self.tables.expression(inner.node) else {
            return self.refuse("expr.unchecked");
        };
        let (slot, reference) = if let Some(slot) = self.holding_slot(ctx, temporary) {
            (slot, None)
        } else {
            let mut value = self.value(ctx, inner)?;
            value = self.nominal_string_view(ctx, value, conversion, location)?;
            if let Some(parameter) = &conversion.source_literal {
                value = self.materialize(ctx, value, self.imported(ctx, parameter)?, location)?;
            }
            let slot = self.materialized_slot(ctx, (inner, value), temporary, location)?;
            (slot, self.is_reference(ctx, value).then_some(value))
        };
        let place = self.hidden_place(ctx, slot)?;
        let Some(slot_ty) = place.ty else {
            return self.refuse("slot.untyped");
        };
        let wanted = match conversion.source {
            ConversionSource::Borrow { .. } => Some(Mutability::Mutable),
            ConversionSource::Read => Some(Mutability::Immutable),
            ConversionSource::Owned => None,
        };
        let argument = match (reference, wanted) {
            (Some(reference), _) => reference,
            (None, Some(wanted)) => {
                let handle_ty = self.place_handle_ty(ctx, &place, wanted)?;
                self.place_reference(ctx, &place, handle_ty, (location, slot))?
            }
            (None, None) => {
                let read = self.load_place(ctx, &place, slot_ty, (location, slot))?;
                self.value_tys.insert(read, slot_ty);
                read
            }
        };
        let callee = self.callee_symbol(
            ctx,
            conversion.constructor.as_str(),
            &conversion.instantiated_args,
        )?;
        let dest = self.fresh(location, Some(slot));
        let reg = dest.0;
        let edge = self.raise_edge(
            ctx,
            (self.imported_option(ctx, conversion.raises.as_ref())?, None),
            location,
        )?;
        let (operands, collector) = self.constructor_operands(
            ctx,
            (
                conversion.constructor.as_str(),
                &conversion.instantiated_args,
            ),
            argument,
            location,
        )?;
        let built = self.collecting_call_op(
            ctx,
            (CallTarget::function(callee), operands, collector),
            (dest, self.imported(ctx, &conversion.ty)?),
            (edge.as_ref(), None),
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
        self.held_result(ctx, conversion, (built, reg), (loans, location), uses)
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
        let ty: Ty = TyKind::Struct(SymbolRef::from(LangItem::String), Vec::new()).into();
        self.call_op(
            ctx,
            CallTarget::function(callee),
            vec![value],
            (dest, self.imported(ctx, &ty)?),
            (None, None),
        )
    }

    /// `value`, a `@__nonmaterializable` source, materialized to its
    /// target through `materialization`, the target's `@implicit` constructor,
    /// at `location`: the constructor's call, then, when the converting
    /// constructor reads a target owning droppable storage, its call-result
    /// slot, read whole, or passed as its immutable reference when it is read
    /// by address.
    fn materialize_source(
        &mut self,
        ctx: &mut Context,
        value: Value,
        materialization: &ConversionMaterialization,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let ty = self.imported(ctx, &materialization.ty)?;
        let callee = self.callee_symbol(
            ctx,
            &materialization.constructor,
            &materialization.instantiated_args,
        )?;
        let dest = self.fresh(location, None);
        let reg = dest.0;
        let built = self.call_op(
            ctx,
            CallTarget::function(callee),
            vec![value],
            (dest, ty),
            (None, None),
        )?;
        if !materialization.reads || !owns_droppable_storage(ctx, ty) {
            return Ok(built);
        }
        let slot = self.call_result_slot(ctx, built, (reg, ty))?;
        let place = Place::root(slot, Some(ty));
        if materialization.by_address {
            let handle_ty = self.place_handle_ty(ctx, &place, Mutability::Immutable)?;
            return self.place_reference(ctx, &place, handle_ty, (location, slot));
        }
        let read = self.load_place(ctx, &place, ty, (location, slot))?;
        self.value_tys.insert(read, ty);
        Ok(read)
    }
}

/// How [`Emitter::read_source`] passes a conversion's by-address source.
enum ReadSource {
    /// The reference the constructor takes, built where the source is
    /// read.
    Reference(Value),
    /// The source's value, which no storage holds, bound to a hidden slot
    /// once the constructor's result is numbered.
    Unheld(Value),
}
