//! Expressions, the counterpart of upstream's `ParserExprs.cpp`.
//!
//! Each is emitted as a value in its class ([`Emitter::emit_expr`]), which
//! [`crate::values`] loads as its consumer takes it ([`Emitter::operand`]).
//!
//! The leaves are built: a literal or a parameter constant, a
//! `kgen.param_constant` typed as its value, a closed parameter value's
//! constant, and a literal materialized at the type its use takes, a
//! `mojito.literal_materialize` of a `SIMD`'s storage and the struct
//! created over it; a read of a whole local slot, a `lit.ref.load` reading
//! it as a copy that names its type's `__copyinit__`, or, through a
//! reference parameter, a `mojito.ref_make` of its referent read and then
//! copied, or, through a `ref` binding, a `lit.ref.load` of the place it
//! aliases, the check's implicit copy of a name folded onto it; a member
//! read of a place, a `lit.ref.load` of the field's place copied, naming
//! its type's `__copyinit__`, where the check copies it, and a pointer's
//! `_mlir_value`, its value converted to its `!kgen.pointer`; a function
//! read as a value, by name, as a static member, or through a bracket,
//! the constant naming it; a parameter read through a value (`v.dtype`,
//! `s.value`), its constant after the receiver's effects; a value under
//! the assertions of a folded builtin, each a `kgen.param.assert` ahead of
//! its op, and one rebound to a conditional type's arm or back, a field
//! loaded through its place rebound; a transfer
//! of a whole local (`x^`), a `lit.load.consume` moving it out, or
//! forwarding it to an owned consumer, and one out of a reference
//! parameter or a field, a `lit.load.consume` of its place; the value a
//! `return` of a body returning a reference returns, a `mojito.ref_make`
//! of its place; and a value a consumer takes, held in its call-result
//! slot and forwarded out of it when it needs storage. The `@implicit`
//! conversions are [`crate::conversions`]'; the operators,
//! truthiness tests, and conditional expressions are
//! [`crate::operators`]', the calls [`crate::calls`]', the inline
//! MLIR ops [`crate::mlir_ops`]', the address builtins
//! [`crate::address_ops`]', the variant storage ops
//! [`crate::variant_ops`]', and walruses [`crate::walruses`]'. Any other
//! implicit operation, and every other expression, is refused by its op.

use mojito_checked::ast_type::{AstType, TableParam};
use mojito_dialect::kgen::param::attrs::ParamListGetAttr;
use mojito_dialect::kgen::param::simd::SIMDAttr;
use mojito_dialect::kgen::param::value::{LiteralValue, ScalarValue};
use mojito_dialect::kgen::types::{StringType, StructType as LiteralStructType};
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_ast::ast::{InfixOp, PrefixOp};
use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;

use mojito_checked::checked::{
    CheckedExpr, CheckedOp, ImplicitConstruct, ImplicitOp, TransferVerdict,
};
use mojito_dialect::import::pointer_conversion;
use mojito_dialect::kgen::aggregate::StructCreateOp;
use mojito_dialect::kgen::comptime::{ParamAssertOp, RebindOp};
use mojito_dialect::kgen::constant::{Constant, IsRunInComptimeInterpreterOp, ParamConstantOp};
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::param::callable::FuncSymbolAttr;
use mojito_dialect::kgen::param::domain::{holds_value, is_numeric_literal, storage};
use mojito_dialect::kgen::param::order::same_type;
use mojito_dialect::library_names::MLIR_VALUE_FIELD;
use mojito_dialect::lifecycle_rules::use_constructor_member;
use mojito_dialect::lit::types::{OriginMutSlot, RefType, StructType};
use mojito_dialect::lit::var::{Access, LoadConsumeOp, RefLoadOp};
use mojito_dialect::location::RegSpan;
use mojito_dialect::mojito::VariadicPackType;
use mojito_dialect::mojito::aggregate::FieldGetOp;
use mojito_dialect::mojito::call::optional_name;
use mojito_dialect::mojito::constant::LiteralMaterializeOp;
use mojito_dialect::mojito::lifecycle::ValueCopyOp;
use mojito_dialect::mojito::slot::{PayloadUseMode, RefMakeOp, VarUseAttr, referent};
use mojito_dialect::place::{Place, Proj, UseMode, place_handle_ty};
use mojito_dialect::type_facts::{literal_materializes_to, owns_droppable_storage, simd_storage};
use mojito_dialect::types::isa;
use mojito_dialect::value::Const;
use mojito_symbol::symbol::OverloadLookup;
use mojito_symbol::symbol_ref::SymbolRef;

use crate::emitter::{EmitError, Emitter};
use crate::expr_tree::ExprTree;
use crate::operators::contracted;
use crate::values::{
    AnyValue, Load, MBPValue, MBValue, MLValue, MRValue, Operand, PValue, SBValue, SRValue, Uses,
};

/// The label of an expression op the emitter refuses: its variant's name,
/// and an implicit operation's own.
pub fn op_label(op: &CheckedOp) -> String {
    let variant = |debug: String| {
        debug
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .next()
            .unwrap_or_default()
            .to_string()
    };
    match op {
        CheckedOp::Implicit { op, .. } => format!("implicit.{}", variant(format!("{op:?}"))),
        op => variant(format!("{op:?}")),
    }
}

/// The function a member or a bracket, node `node`, reads as a value: one
/// typed as a run-time function, with no call the check selected, naming the
/// callable the check resolved it to.
pub fn callable_value<'n>(ctx: &Context, node: &'n CheckedExpr) -> Option<&'n str> {
    if !matches!(
        node.op,
        CheckedOp::Member { .. } | CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
    ) || !node.ty.is_some_and(|ty| ty.is_runtime_function(ctx))
        || node.op.selected_call().is_some()
    {
        return None;
    }
    node.op.resolved_callable()
}

/// Compile-time value `value` read as a run-time one: a closed scalar's or
/// literal's constant, else the parameter constant the elaborator folds per
/// instance, a literal materialized at `ty`.
pub fn parameter_value(ctx: &Context, ty: Option<TypeHandle>, value: ParamKey) -> PValue {
    // A lane its storage types, and a mask, keep their type.
    let library_scalar = value.isa::<SIMDAttr>(ctx)
        && storage(ctx, value.ty(ctx)).is_none()
        && value.as_vector(ctx).is_none();
    let constant = match value.as_literal(ctx) {
        Some(LiteralValue::Int(value)) => Const::IntLiteral(value.clone()),
        Some(LiteralValue::Float(value)) => Const::FloatLiteral(value.clone()),
        Some(LiteralValue::String(text)) => Const::Str(text.to_string()),
        None => match value.as_scalar(ctx).filter(|_| library_scalar) {
            Some(ScalarValue::Int(value)) => Const::Int(value),
            Some(ScalarValue::Float(value)) => Const::Float(value),
            Some(ScalarValue::Bool(value)) => Const::Bool(value),
            _ => Const::Param(value),
        },
    };
    PValue {
        typed: constant.value_ty(ctx, ty),
        constant,
        ty,
    }
}

impl<'a> Emitter<'a> {
    /// A branch's condition: its value, a truthiness test the check made
    /// of it included.
    pub fn condition(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
    ) -> Result<Value, EmitError> {
        self.value(ctx, expression)
    }

    /// The value of `expression`.
    pub fn value(&mut self, ctx: &mut Context, expression: &ExprTree) -> Result<Value, EmitError> {
        self.operand(ctx, expression, Uses::default())
    }

    /// The value of `expression`, loaded as its consumer takes it, `uses`.
    pub fn operand(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        uses: Uses,
    ) -> Result<Value, EmitError> {
        self.within(ctx, expression, |this, ctx| {
            let operand = this.emit_expr(ctx, expression)?;
            this.emit_load(ctx, operand, uses)
        })
    }

    /// `expression` emitted where it is written, with no load of it built: a
    /// consumer that takes it after what is written later loads it then
    /// ([`Self::load_written`]).
    pub fn write_value<'e>(
        &mut self,
        ctx: &mut Context,
        expression: &'e ExprTree,
    ) -> Result<Operand<'e>, EmitError>
    where
        'a: 'e,
    {
        self.within(ctx, expression, |this, ctx| this.emit_expr(ctx, expression))
    }

    /// The value of `operand`, `expression` emitted ([`Self::write_value`]),
    /// loaded as its consumer takes it, `uses`, at the expression's location.
    pub fn load_written(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        operand: Operand<'_>,
        uses: Uses,
    ) -> Result<Value, EmitError> {
        let location = self.built_location(expression)?;
        self.at(location, |this| this.emit_load(ctx, operand, uses))
    }

    /// The literal `literal` materializes, emitted as `operand`, loaded and
    /// materialized at its target: a parameter constant typed a literal may
    /// hold a scalar, which is itself.
    pub fn built_literal(
        &mut self,
        ctx: &mut Context,
        literal: &ExprTree,
        operand: Operand<'_>,
    ) -> Result<Value, EmitError> {
        let (Some(node), Some(source)) = (
            self.tables.expression(literal.node),
            literal.children.first(),
        ) else {
            return self.refuse("expr.unchecked");
        };
        let CheckedOp::Implicit {
            op: ImplicitOp::Materialize { target },
            ..
        } = &node.op
        else {
            return self.refuse("expr.implicit.Materialize");
        };
        let value = self.load_written(ctx, source, operand, Uses::default())?;
        let scalar = (self.value_tys.get(&value)).is_some_and(|ty| !is_numeric_literal(ctx, *ty));
        if scalar {
            return Ok(value);
        }
        self.materialize(ctx, value, target.0, &node.location())
    }

    /// Build the assertions among the uses over `expression`, outermost first,
    /// each ahead of the value it is over.
    pub fn build_assertions(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
    ) -> Result<(), EmitError> {
        let handled = self.handled(expression).node;
        let mut used = expression;
        while used.node != handled {
            used = match self.asserted_value(ctx, used)? {
                value if value.node != used.node => value,
                _ => match used.children.first() {
                    Some(operand) => operand,
                    None => return Ok(()),
                },
            };
        }
        Ok(())
    }

    /// `expression` emitted, its value in the class its producer leaves it
    /// in and the uses over it applied: a copy is the consumer's to build once
    /// it loads the value, and an assertion is built ahead of the value.
    pub fn emit_expr<'e>(
        &mut self,
        ctx: &mut Context,
        expression: &'e ExprTree,
    ) -> Result<Operand<'e>, EmitError>
    where
        'a: 'e,
    {
        let Some(node) = self.tables.expression(expression.node) else {
            return self.refuse("expr.unchecked");
        };
        match (&node.op, expression.children.first()) {
            (
                CheckedOp::Implicit {
                    op: ImplicitOp::ParamAssert { .. },
                    ..
                },
                _,
            ) => self.asserted(ctx, expression),
            (CheckedOp::Implicit { op, .. }, Some(operand)) => {
                self.apply_use(ctx, (expression, node, op), operand)
            }
            (CheckedOp::Implicit { .. }, None) => {
                self.refuse(&format!("expr.{}", op_label(&node.op)))
            }
            _ => {
                let value = self.emitted_value(ctx, expression, node)?;
                Ok(Operand::new(expression, node.location(), value))
            }
        }
    }

    /// The value a `return` of `expression` returns: its value, or, in a body
    /// returning a reference, the reference a `ref` binding it names holds,
    /// else the `mojito.ref_make` of the place it designates, typed as a
    /// reference to that place. Any other reference is refused.
    pub fn return_value(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
    ) -> Result<Value, EmitError> {
        // A lifted condition leaf returns its `Bool(x)` conversion, and no
        // check recorded the conversion to the function's type.
        if let Some(target) = self.thunk_result {
            let value = self.condition(ctx, expression)?;
            let Some(location) = self
                .tables
                .expression(self.tables.held(expression.node))
                .map(CheckedExpr::location)
            else {
                return self.refuse("expr.unchecked");
            };
            return self.materialize_at(ctx, value, target, &location);
        }
        if !self.returns_reference {
            return self.value(ctx, expression);
        }
        let forwards_handle = expression.place.as_ref().is_some_and(|place| {
            place.whole
                && place.ty.isa::<RefType>(ctx)
                && self
                    .owner_slots
                    .get(&place.owner)
                    .is_some_and(|slot| self.ref_bindings.contains(slot))
        });
        if let Some((reference, call)) = self.read_reference(expression) {
            return self.reference_handle(ctx, call, reference);
        }
        let (returned, _) = self.used(expression, "return")?;
        let Some(node) = self.tables.expression(returned.node) else {
            return self.refuse("expr.unchecked");
        };
        if !forwards_handle {
            let place = self.lvalue(ctx, expression)?;
            let location = self
                .tables
                .expression(self.tables.held(expression.node))
                .map_or_else(|| node.location(), CheckedExpr::location);
            let Some(handle_ty) =
                place_handle_ty(ctx, &place, self.ref_bindings.contains(&place.root), None)
            else {
                return self.refuse("return.untyped");
            };
            return self.place_reference(ctx, &place, handle_ty, (&location, place.root));
        }
        if !matches!(node.op, CheckedOp::Identifier(..)) {
            return self.refuse("return.forwarded_handle");
        }
        let slot = self.local_slot(node)?;
        let Some(loan) = self.aliases.get(&slot).cloned() else {
            // A binding of a call's reference result, or a `for ref`
            // target, holds the handle itself.
            let mut place = self.slot_root(slot);
            place.through = Some(slot);
            let Some(handle_ty) =
                place_handle_ty(ctx, &place, self.ref_bindings.contains(&slot), None)
                    .filter(|_| self.runtime_aliases.contains(&slot))
            else {
                return self.refuse("return.forwarded_handle");
            };
            return self.place_reference(ctx, &place, handle_ty, (&node.location(), slot));
        };
        let mutability = if loan.mutable {
            OriginMutSlot::Known(true)
        } else {
            OriginMutSlot::Known(false)
        };
        let bound = self
            .slot_tys
            .get(&slot)
            .copied()
            .filter(|ty| self.ref_bindings.contains(&slot) && isa::<RefType>(ctx, *ty));
        let binds_root = self.ref_bindings.contains(&loan.place.root);
        let handle_ty = match bound {
            Some(ty) => Some(ty),
            None => place_handle_ty(ctx, &loan.place, binds_root, Some(mutability)),
        };
        let Some(handle_ty) = handle_ty else {
            return self.refuse("return.untyped");
        };
        self.place_reference(
            ctx,
            &loan.place,
            handle_ty,
            (&node.location(), loan.place.root),
        )
    }

    /// The node `expression` evaluates once the copies over it are
    /// folded onto its read: the node whose type its value has.
    pub fn held<'e>(&self, expression: &'e ExprTree) -> &'e ExprTree {
        match self.tables.expression(expression.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Copy,
                ..
            }) => expression
                .children
                .first()
                .map_or(expression, |operand| self.held(operand)),
            _ => expression,
        }
    }

    /// The node `expression` computes under every implicit operation
    /// over it, which makes the interior invalidations of its evaluation.
    pub fn core<'e>(&self, expression: &'e ExprTree) -> &'e ExprTree {
        match self.tables.expression(expression.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit { .. }) => expression
                .children
                .first()
                .map_or(expression, |operand| self.core(operand)),
            _ => expression,
        }
    }

    /// The `mojito.ref_make` of place `place`, after its steps, typed
    /// `handle_ty`, its value at `location` originating in `origin`: the
    /// reference a read or a write through a reference binding goes
    /// through, a `ref` binding holds, or a reference result returns.
    pub fn place_reference(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        handle_ty: TypeHandle,
        (location, origin): (&SourceSpan, VarId),
    ) -> Result<Value, EmitError> {
        let handle = self.fresh(location, Some(origin));
        let (root, attr, steps) = self.place_operand(ctx, place)?;
        let op = RefMakeOp::new(ctx, root, attr, handle_ty).get_operation();
        self.define_after_steps(ctx, steps, op, &[handle]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, handle_ty);
        self.value_places.insert(value, place.clone());
        Ok(value)
    }

    /// The referent of `slot`, a reference parameter typed `slot_ty` or a
    /// `ref` binding holding a reference typed `slot_ty`, read at `location`
    /// as a `ty` through the `mojito.ref_make` of the slot reached through
    /// itself. The read's register is numbered before the handle's.
    pub fn referent(
        &mut self,
        ctx: &mut Context,
        slot: VarId,
        (slot_ty, ty): (TypeHandle, TypeHandle),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let read = self.fresh(location, Some(slot));
        // The handle is typed as a reference to the slot's storage, a
        // pointer parameter's pointer, before the place is marked as
        // reached through the slot.
        let mut place = Place::root(slot, Some(slot_ty));
        let binds_root = self.ref_bindings.contains(&slot);
        let Some(handle_ty) =
            place_handle_ty(ctx, &place, binds_root, Some(OriginMutSlot::Known(false)))
        else {
            return self.refuse("expr.reference_name");
        };
        place.through = Some(slot);
        let handle = self.place_reference(ctx, &place, handle_ty, (location, slot))?;
        let op = RefLoadOp::new(ctx, handle, None, ty).get_operation();
        self.define(ctx, op, &[read]);
        Ok(op.deref(ctx).get_result(0))
    }

    /// The local slot name node `node` reads, or a call by name calls: the
    /// slot its binding was bound to, or the parameter's its name spells, which
    /// its first read binds. A name no local binding names and one a
    /// compile-time binding denotes are refused.
    pub fn local_slot(&mut self, node: &CheckedExpr) -> Result<VarId, EmitError> {
        let Some(binding) = node.binding else {
            return self.refuse("expr.name");
        };
        if self
            .binders
            .loop_bindings
            .iter()
            .any(|(owner, _)| *owner == binding)
            || self.binders.comptime_value(binding).is_some()
        {
            return self.refuse("expr.comptime_name");
        }
        // A parameter's first read binds its slot.
        let name = match &node.op {
            CheckedOp::Identifier(name, _) | CheckedOp::Call { name, .. } => name,
            _ => "",
        };
        match self.bound_slot(Some(binding), name) {
            Some(slot) => Ok(slot),
            None => self.refuse("expr.name"),
        }
    }

    /// The function name node `node`, written `name`, reads as a value: the
    /// function the check resolved it to; else none for a closure's name,
    /// which reads its closure ([`Self::closure_value`]); else, for a name no
    /// local binding or parameter names, its spelling when the program's
    /// overload sets know it as a function.
    pub fn function_name(&self, node: &CheckedExpr, name: &str) -> Option<String> {
        if let Some(target) = node.op.callable_target() {
            return Some(target.to_string());
        }
        if self.closure(node.binding).is_some() {
            return None;
        }
        (!self.names_local(node, name) && self.overloads.is_function(name))
            .then(|| name.to_string())
    }

    /// Whether node `node`, a name or a call by name spelled `spelling`,
    /// names a slot of this frame: a local's its binding was bound to, or a
    /// parameter's.
    pub fn names_local(&self, node: &CheckedExpr, spelling: &str) -> bool {
        node.binding.is_some_and(|binding| {
            self.owner_slots.contains_key(&binding)
                || self
                    .vars
                    .iter()
                    .take(self.n_params)
                    .any(|var| var == spelling)
        })
    }

    /// `value`, the value of `expression` its consumer takes: held in its
    /// call-result slot when it needs storage ([`Self::result_storage`]) and
    /// forwarded out of it at the expression, as upstream's consumer takes its
    /// `__call_result_tmp__`; any other value is itself.
    pub fn call_result_operand(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        value: Value,
    ) -> Result<Value, EmitError> {
        let Some(slot) = self.result_storage(ctx, expression, value)? else {
            return Ok(value);
        };
        let Some(location) = self
            .tables
            .expression(self.tables.held(expression.node))
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        self.slot_forward(ctx, slot, &location)
    }

    /// The forward of slot `slot`'s value out of it at `location`, typed
    /// as the slot.
    pub fn slot_forward(
        &mut self,
        ctx: &mut Context,
        slot: VarId,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let ty = self.slot_ty(ctx, slot);
        let taken = self.fresh(location, Some(slot));
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::Forward),
            constructor: optional_name(None),
        });
        let op = LoadConsumeOp::new(ctx, self.slot(slot)?, access, ty).get_operation();
        self.define(ctx, op, &[taken]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// `rebind[dest](e)` read as a value, `value` the operand read at its own
    /// type, `operand` when it records none: `value` when that type is `dest`,
    /// else its `kgen.rebind` to `dest` at `location`.
    pub fn rebound_value(
        &mut self,
        ctx: &mut Context,
        value: Value,
        (operand, dest): (TypeHandle, TypeHandle),
        location: &SourceSpan,
    ) -> Value {
        let source = *self.value_tys.entry(value).or_insert(operand);
        if same_type(ctx, source, dest) {
            return value;
        }
        let rebound = self.fresh(location, None);
        let op = RebindOp::new(ctx, value, dest).get_operation();
        self.define(ctx, op, &[rebound]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, dest);
        value
    }

    /// `value` materialized at `target` at `location` when it is a literal
    /// that materializes there; otherwise `value`.
    pub fn materialize_at(
        &mut self,
        ctx: &mut Context,
        value: Value,
        target: TypeHandle,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        match self.value_tys.get(&value) {
            Some(found) if literal_materializes_to(ctx, *found, target) => {
                self.materialize(ctx, value, target, location)
            }
            _ => Ok(value),
        }
    }

    /// The `kgen.param_constant` of `constant`, node `node`'s value
    /// ([`Self::node_constant`]).
    pub fn constant(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        constant: Const,
    ) -> Result<Value, EmitError> {
        let value = self.node_constant(ctx, node, constant);
        self.emit_pvalue(ctx, &node.location(), &value)
    }

    /// `constant`, node `node`'s value: typed as the constant's value
    /// ([`Const::value_ty`]), else as the node.
    pub fn node_constant(&self, ctx: &Context, node: &CheckedExpr, constant: Const) -> PValue {
        let ty = self.node_ty(node.id);
        PValue {
            typed: constant.value_ty(ctx, ty),
            constant,
            ty,
        }
    }

    /// The `kgen.param_constant` of `constant` at `location`: typed `typed`,
    /// else `fallback`, its value's type recorded only when `typed` is.
    pub fn constant_at(
        &mut self,
        ctx: &mut Context,
        location: &SourceSpan,
        (typed, fallback): (Option<TypeHandle>, Option<TypeHandle>),
        constant: &Const,
    ) -> Result<Value, EmitError> {
        let Some(ty) = typed.or(fallback) else {
            return self.refuse("expr.untyped");
        };
        let attribute = Constant::of(ctx, constant, ty);
        let op = ParamConstantOp::new(ctx, attribute, ty).get_operation();
        let result = self.fresh(location, None);
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        if let Some(ty) = typed {
            self.value_tys.insert(value, ty);
        }
        Ok(value)
    }

    /// The run-time value of compile-time value `value`, parameter constant
    /// node `node` ([`parameter_value`]).
    pub fn param_constant(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        value: ParamKey,
    ) -> Result<Value, EmitError> {
        let value = parameter_value(ctx, node.ty.map(TypeHandle::from), value);
        self.emit_pvalue(ctx, &node.location(), &value)
    }

    /// Literal `value` materialized at `target`, at `location`: at a `SIMD`,
    /// its `!kgen.simd` storage's `mojito.literal_materialize` and the
    /// `kgen.struct_create` of the target over it, as upstream's
    /// `SIMD.__init__(IntLiteral)` converts at `Self._mlir_type`; at a
    /// `!kgen.simd`, the conversion alone. Any other target is refused.
    pub fn materialize(
        &mut self,
        ctx: &mut Context,
        value: Value,
        target: TypeHandle,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        if let Some(storage_ty) = simd_storage(ctx, target) {
            let storage = self.fresh(location, None);
            let created = self.fresh(location, None);
            let op = LiteralMaterializeOp::new(ctx, value, storage_ty).get_operation();
            self.define(ctx, op, &[storage]);
            let field = op.deref(ctx).get_result(0);
            self.value_tys.insert(field, storage_ty);
            let op = StructCreateOp::new(ctx, vec![field], target).get_operation();
            self.define(ctx, op, &[created]);
            let value = op.deref(ctx).get_result(0);
            self.value_tys.insert(value, target);
            return Ok(value);
        }
        if storage(ctx, target).is_none() {
            return self.refuse("materialize.non_simd");
        }
        let result = self.fresh(location, None);
        let op = LiteralMaterializeOp::new(ctx, value, target).get_operation();
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, target);
        Ok(value)
    }

    /// The `lit.ref.load` of `place`, after its steps, typed `ty`, its value
    /// at `location` originating in `origin`.
    pub fn load_place(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        ty: TypeHandle,
        (location, origin): (&SourceSpan, VarId),
    ) -> Result<Value, EmitError> {
        let loaded = self.fresh(location, Some(origin));
        self.load_place_as(ctx, place, ty, loaded)
    }

    /// The immutable reference to `place`, lent at `location` where a load
    /// of it would lie.
    pub fn lent_place(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let handle_ty = self.place_handle_ty(ctx, place, OriginMutSlot::Known(false))?;
        self.place_reference(ctx, place, handle_ty, (location, place.root))
    }

    /// The member a copy or a move of a `ty` runs, with its signature,
    /// when its type names one.
    pub fn constructor(
        &self,
        ctx: &Context,
        ty: TypeHandle,
        mode: UseMode,
    ) -> Result<Option<FuncSymbolAttr>, EmitError> {
        let Some(member) =
            use_constructor_member(mode).and_then(|member| self.struct_member(ctx, ty, member))
        else {
            return Ok(None);
        };
        let Some(callee) = self.callee(ctx, member)? else {
            return self.refuse("expr.undeclared_constructor");
        };
        Ok(Some(FuncSymbolAttr {
            symbol: member.to_string(),
            arguments: Vec::new(),
            signature: callee.signature,
        }))
    }

    /// The receiver of a parameter read through a value or a type, the
    /// operands of `expression`, built for its effects: a value receiver
    /// (`f().dtype`) still runs, while a name or a type operand, never typed
    /// as a value, has none.
    pub fn parameter_receiver(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
    ) -> Result<(), EmitError> {
        for object in &expression.children {
            let evaluated = self
                .tables
                .expression(self.handled(object).node)
                .is_some_and(|node| {
                    !matches!(node.op, CheckedOp::Identifier(..)) && node.ty.is_some()
                });
            if evaluated {
                self.value(ctx, object)?;
            }
        }
        Ok(())
    }

    /// The lane dtype `dtype` a SIMD type's `dtype` read reads: a binder's
    /// read, a closed `DType`'s constant, or the parameter constant the
    /// elaborator answers. Any other is refused.
    pub fn dtype_constant(&self, ctx: &Context, dtype: ParamKey) -> Result<PValue, EmitError> {
        let ty = dtype.ty(ctx);
        if let Some(reference) = dtype.decl_ref(ctx) {
            let Some(ty) = self.binders.declared_type(ctx, reference) else {
                return self.refuse("dtype.unsupported");
            };
            Ok(parameter_value(ctx, Some(ty), dtype))
        } else if dtype.as_struct(ctx).is_some() {
            Ok(PValue {
                constant: Const::Value(dtype),
                typed: Some(AstType::dtype(ctx).0),
                ty: None,
            })
        } else if (dtype.is_elaborated(ctx) || dtype.isa::<ParamListGetAttr>(ctx))
            && holds_value(ctx, ty)
        {
            Ok(PValue {
                constant: Const::Param(dtype),
                typed: Some(ty),
                ty: None,
            })
        } else {
            self.refuse("dtype.unsupported")
        }
    }

    /// The compile-time assertions `expression` puts over a value,
    /// outermost first, each its condition and message, and that value.
    pub fn assertions<'e>(
        &self,
        expression: &'e ExprTree,
    ) -> (Vec<(TableParam, &'a str)>, &'e ExprTree) {
        let mut assertions = Vec::new();
        let mut operand = expression;
        while let Some(CheckedOp::Implicit {
            op: ImplicitOp::ParamAssert { value, message },
            ..
        }) = self.tables.expression(operand.node).map(|node| &node.op)
            && let Some(child) = operand.children.first()
        {
            assertions.push((*value, message.as_str()));
            operand = child;
        }
        (assertions, operand)
    }

    /// [`Self::load_place`] into the numbered result `loaded`.
    pub fn load_place_as(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        ty: TypeHandle,
        loaded: (u32, RegSpan),
    ) -> Result<Value, EmitError> {
        let (reference, attr, steps) = self.place_operand(ctx, place)?;
        let op = RefLoadOp::new(ctx, reference, Some(Access::Place(attr)), ty).get_operation();
        self.define_after_steps(ctx, steps, op, &[loaded]);
        let value = op.deref(ctx).get_result(0);
        self.value_places.insert(value, place.clone());
        Ok(value)
    }

    /// [`Self::move_place`] into the numbered result `moved`.
    pub fn move_place_into(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        moved: (u32, RegSpan),
    ) -> Result<Value, EmitError> {
        let Some(ty) = place.ty else {
            return self.refuse("expr.untyped");
        };
        let (reference, attr, steps) = self.place_operand(ctx, place)?;
        let op = LoadConsumeOp::new(ctx, reference, Access::Place(attr), ty).get_operation();
        self.define_after_steps(ctx, steps, op, &[moved]);
        Ok(op.deref(ctx).get_result(0))
    }

    /// Emit `expression` in what `build` builds, at its own location; an implicit
    /// operation that builds ops of its own opens none.
    fn within<T>(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        build: impl FnOnce(&mut Self, &mut Context) -> Result<T, EmitError>,
    ) -> Result<T, EmitError> {
        match self.built_location(expression)? {
            Some(location) => self.at(Some(location), |this| build(this, ctx)),
            None => build(self, ctx),
        }
    }

    /// The location what `expression` evaluates is built at, its own; `None`
    /// for an implicit operation that builds ops of its own, which lie at its
    /// consumer's.
    fn built_location(&self, expression: &ExprTree) -> Result<Option<SourceSpan>, EmitError> {
        let mut written = expression;
        loop {
            let Some(node) = self.tables.expression(written.node) else {
                return self.refuse("expr.unchecked");
            };
            match (&node.op, written.children.first()) {
                (
                    CheckedOp::Implicit {
                        op:
                            ImplicitOp::Copy
                            | ImplicitOp::LoadNoCopy
                            | ImplicitOp::Borrow { .. }
                            | ImplicitOp::Retain
                            | ImplicitOp::Read { .. }
                            | ImplicitOp::Consume { .. }
                            | ImplicitOp::MaterializeTemporary(_)
                            | ImplicitOp::ParamAssert { .. },
                        ..
                    },
                    Some(operand),
                ) => written = operand,
                (CheckedOp::Implicit { .. }, _) => return Ok(None),
                _ => return Ok(Some(node.location())),
            }
        }
    }

    /// Implicit operation `op`, node `node`, which `expression` evaluates,
    /// applied to `operand`: how a call passes it, which its consumer reads off
    /// the check; a copy, which an owned value takes as it is; a
    /// load with no copy, of a call's reference result alone; a temporary's
    /// materialization, its operand, the consumers that want its slot taking
    /// it through the table's `materialized_temporary`; a call's reference
    /// result ([`Self::reference_operand`]); a literal's materialization at its
    /// target; a scalar's truthiness test, and any other's `__bool__` call
    /// ([`Self::bool_call`]); an `@implicit` conversion
    /// ([`Self::conversion`]); a rebind ([`Self::rebound_operand`]); and a
    /// function's inflation, whose operand its type names
    /// ([`Self::inflated_value`]). Any other is refused.
    fn apply_use<'e>(
        &mut self,
        ctx: &mut Context,
        (expression, node, op): (&'e ExprTree, &CheckedExpr, &ImplicitOp),
        operand: &'e ExprTree,
    ) -> Result<Operand<'e>, EmitError>
    where
        'a: 'e,
    {
        let value = match op {
            ImplicitOp::Borrow { .. }
            | ImplicitOp::Retain
            | ImplicitOp::Read { .. }
            | ImplicitOp::Consume { .. } => return self.emit_expr(ctx, operand),
            ImplicitOp::Copy => return self.emit_expr(ctx, operand).map(Operand::copied),
            ImplicitOp::MaterializeTemporary(_) => {
                return self.emit_expr(ctx, operand).map(Operand::held);
            }
            ImplicitOp::LoadNoCopy => {
                let operand = self.emit_expr(ctx, operand)?;
                if !matches!(operand.value, AnyValue::Reference(_)) {
                    return self.refuse("expr.implicit.LoadNoCopy");
                }
                return Ok(operand.uncopied());
            }
            ImplicitOp::ReadReference { .. } => return self.reference_operand(ctx, expression),
            ImplicitOp::Rebind { operand: ty, dest } => {
                return self.rebound_operand(ctx, (expression, node), operand, (ty.0, dest.0));
            }
            ImplicitOp::Construct(conversion) => {
                let Some(source) = self.tables.expression(operand.node) else {
                    return self.refuse("expr.unchecked");
                };
                let value = self.conversion(ctx, (node.id, conversion), operand)?;
                return Ok(Operand::new(expression, source.location(), value));
            }
            ImplicitOp::Materialize { .. } => {
                let literal = self.write_value(ctx, operand)?;
                self.built_literal(ctx, expression, literal)?
            }
            ImplicitOp::Truthy(None) => self.truth(ctx, operand)?,
            ImplicitOp::Truthy(Some(truthiness)) => {
                self.bool_call(ctx, node, truthiness, operand)?
            }
            ImplicitOp::Inflate { ty, .. } => self.inflated_value(ctx, ty.0, &node.location()),
            _ => return self.refuse(&format!("expr.{}", op_label(&node.op))),
        };
        Ok(Operand::new(expression, node.location(), value.into()))
    }

    /// The value of a function inflated to `ty` at `location` where it
    /// binds a `def(...)` bound: the `kgen.struct_create` of its inflated
    /// type, which has no field, as upstream's `getInflatedClosureTarget`
    /// names the callee in the type alone.
    fn inflated_value(
        &mut self,
        ctx: &mut Context,
        ty: TypeHandle,
        location: &SourceSpan,
    ) -> Value {
        let dest = self.fresh(location, None);
        let op = StructCreateOp::new(ctx, Vec::new(), ty).get_operation();
        self.define(ctx, op, &[dest]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        value
    }

    /// `operand` retyped from `source` to `dest` by rebind `node`, which
    /// `expression` evaluates. A place, and what a reference a call returned
    /// refers to, is rebound to `dest` and read there, copied when a copy sits
    /// over the rebind or under it; any other operand is its value rebound,
    /// owned or borrowed as the operand is.
    fn rebound_operand<'e>(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&'e ExprTree, &CheckedExpr),
        operand: &'e ExprTree,
        (source, dest): (TypeHandle, TypeHandle),
    ) -> Result<Operand<'e>, EmitError>
    where
        'a: 'e,
    {
        let read = self.within(ctx, operand, |this, ctx| {
            let mut operand = if this.read_reference(operand).is_some() {
                this.uncopied_reference(ctx, operand)?.copied()
            } else {
                this.emit_expr(ctx, operand)?
            };
            match &mut operand.value {
                AnyValue::Place(named) if !matches!(named.load, Load::Payload | Load::Element) => {
                    named.place = named.place.clone().rebound(dest);
                    named.ty = dest;
                    named.value_ty = dest;
                    named.load = Load::Place;
                    return Ok(operand);
                }
                AnyValue::BorrowedMemory(field) => {
                    field.place = field.place.clone().rebound(dest);
                    field.ty = dest;
                    field.copy_ty = dest;
                    return Ok(operand);
                }
                AnyValue::Reference(MBPValue { place, ty }) => {
                    *place = place.clone().rebound(dest);
                    *ty = dest;
                    return Ok(operand);
                }
                _ => {}
            }
            let (expression, location) = (operand.expression, operand.location.clone());
            let owned = operand.loads_owned();
            let value = this.emit_load(ctx, operand, Uses::default())?;
            let value = if owned {
                AnyValue::Register(SRValue(value))
            } else {
                AnyValue::BorrowedRegister(SBValue { value, ty: source })
            };
            Ok(Operand::new(expression, location, value))
        })?;
        let mut rebind = |value| {
            let location = node.location();
            self.rebound_value(ctx, value, (source, dest), &location)
        };
        let value = match read.value {
            AnyValue::Register(SRValue(value)) => AnyValue::Register(SRValue(rebind(value))),
            AnyValue::BorrowedRegister(SBValue { value, .. }) => {
                AnyValue::BorrowedRegister(SBValue {
                    value: rebind(value),
                    ty: dest,
                })
            }
            _ => return Ok(read),
        };
        Ok(Operand::new(expression, node.location(), value))
    }

    /// The value under the assertions of `expression`, each a
    /// `kgen.param.assert` ahead of the value's own op and at its location,
    /// the innermost first.
    fn asserted<'e>(
        &mut self,
        ctx: &mut Context,
        expression: &'e ExprTree,
    ) -> Result<Operand<'e>, EmitError>
    where
        'a: 'e,
    {
        let operand = self.asserted_value(ctx, expression)?;
        self.emit_expr(ctx, operand)
    }

    /// Build the assertions [`Self::asserted`] puts ahead of the value of
    /// `expression`, and answer the expression under them.
    fn asserted_value<'e>(
        &mut self,
        ctx: &mut Context,
        expression: &'e ExprTree,
    ) -> Result<&'e ExprTree, EmitError> {
        let (assertions, operand) = self.assertions(expression);
        let location = self
            .tables
            .expression(self.handled(operand).node)
            .map(CheckedExpr::location);
        self.at(location, |this| {
            for (value, message) in assertions.into_iter().rev() {
                let cond = this.comptime_test(ctx, Some(value))?;
                let message = Const::Str(message.to_string());
                let message = Constant::of(ctx, &message, StringType::get(ctx).into());
                let op = ParamAssertOp::new(ctx, cond, Some(message), false).get_operation();
                this.define(ctx, op, &[]);
            }
            Ok::<_, EmitError>(())
        })?;
        Ok(operand)
    }

    /// The value of `node`, which `expression` evaluates and is no implicit
    /// operation, in its class: an accessor pair the check gave a use that writes
    /// it formed, with neither called.
    fn emitted_value<'e>(
        &mut self,
        ctx: &mut Context,
        expression: &'e ExprTree,
        node: &CheckedExpr,
    ) -> Result<AnyValue<'e>, EmitError>
    where
        'a: 'e,
    {
        if self.is_dynamic(expression) {
            return self.dlvalue(ctx, expression).map(AnyValue::Dynamic);
        }
        let constant = match &node.op {
            CheckedOp::Int(value) => Some(Const::IntLiteral(value.clone())),
            CheckedOp::Float(value) => Some(Const::FloatLiteral(value.clone())),
            CheckedOp::Bool(value) => Some(Const::Bool(*value)),
            CheckedOp::Str(text) => Some(Const::Str(text.clone())),
            CheckedOp::None => Some(Const::None),
            _ => None,
        };
        if let Some(constant) = constant {
            let value = self.node_constant(ctx, node, constant);
            return Ok(AnyValue::Param(value));
        }
        let value = match &node.op {
            CheckedOp::IsRunInComptimeInterpreter => {
                let ty = AstType::bool(ctx).0;
                let op = IsRunInComptimeInterpreterOp::new(ctx, ty).get_operation();
                let value = self.defined_value(ctx, op, node, None);
                self.value_tys.insert(value, AstType::bool(ctx).0);
                Ok(value)
            }
            CheckedOp::ParamConstant { value, .. } => {
                let ty = node.ty.map(TypeHandle::from);
                let value = parameter_value(ctx, ty, value.key());
                return Ok(AnyValue::Param(value));
            }
            CheckedOp::Identifier(name, _) => return self.named_value(ctx, node, name),
            CheckedOp::Member { object, .. }
            | CheckedOp::Index { object, .. }
            | CheckedOp::MultiIndex { object, .. }
                if callable_value(ctx, node).is_some()
                    && let Some(info) = self.nested_bracket(node, *object) =>
            {
                let arguments = node
                    .op
                    .callee()
                    .and_then(|callee| callee.instantiated_args.clone())
                    .unwrap_or_default();
                self.closure_value(ctx, node, &info, (arguments, node.ty))
            }
            CheckedOp::Member { .. } | CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
                if let Some(function) = callable_value(ctx, node) =>
            {
                let value = self.callable_constant(ctx, expression, node, function);
                return Ok(AnyValue::Param(value));
            }
            CheckedOp::Lambda { def } => self.lambda_value(ctx, node, *def),
            CheckedOp::Member { field, .. } => {
                return self.member_value(ctx, expression, node, field);
            }
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
                if node.op.selected_call().is_some() =>
            {
                self.subscript_call(ctx, expression, node)
            }
            CheckedOp::Mlir { op, operands, .. } => {
                return self.mlir_op(ctx, (expression, node), (op, operands));
            }
            CheckedOp::Address { op, .. } => {
                return self.address_op(ctx, (expression, node), op, None);
            }
            CheckedOp::Variant { op, .. } => {
                return self.variant_op(ctx, (expression, node), op);
            }
            CheckedOp::Named { .. } => return self.walrus_value(ctx, (expression, node)),
            CheckedOp::FieldRef { .. } => {
                let held = node.ty.and_then(|ty| ty.dyn_cast::<RefType>(ctx));
                let Some(reference) = held.map(|held| held.clone()) else {
                    return self.refuse("expr.FieldRef");
                };
                self.reference_handle(ctx, expression, &reference)
            }
            CheckedOp::Index { .. } => return self.storage_value(ctx, (expression, node)),
            CheckedOp::Call { name, .. } => self.call(ctx, expression, node, name),
            op if op.is_method_call() => self.method_call(ctx, expression, node),
            CheckedOp::Invoke { .. } => self.invocation(ctx, (expression, node), None),
            CheckedOp::Prefix(op, ..) if *op != PrefixOp::Not && contracted(node) => {
                self.operator_call(ctx, expression, node)
            }
            CheckedOp::Infix(op, ..)
                if !matches!(
                    op,
                    InfixOp::And | InfixOp::Or | InfixOp::In | InfixOp::NotIn
                ) && contracted(node) =>
            {
                self.operator_call(ctx, expression, node)
            }
            CheckedOp::Transfer { verdict, .. } => match expression.children.first() {
                Some(operand) => return self.transfer(ctx, node, operand, *verdict),
                None => self.refuse("expr.Transfer"),
            },
            CheckedOp::Prefix(op, ..) => match expression.children.first() {
                Some(operand) => self.prefix(ctx, node, *op, operand),
                None => self.refuse("expr.Prefix"),
            },
            CheckedOp::Infix(op, ..) => match expression.children.as_slice() {
                [_, container]
                    if matches!(op, InfixOp::In | InfixOp::NotIn)
                        && self
                            .tables
                            .expression(container.node)
                            .and_then(|container| container.ty.as_ref())
                            .is_some_and(|ty| ty.isa::<StructType>(ctx)) =>
                {
                    self.contains_call(ctx, (expression, node), container, *op == InfixOp::NotIn)
                }
                [left, right] => self.infix(ctx, node, *op, (left, right)),
                _ => self.refuse("expr.Infix"),
            },
            CheckedOp::Reflected(..) => self.operator_call(ctx, expression, node),
            CheckedOp::Compare { .. } => self.compare_chain(ctx, expression, node),
            CheckedOp::Comprehension { .. } => self.comprehension(ctx, node),
            CheckedOp::IfExpr { comptime, .. } => match expression.children.as_slice() {
                [cond, then, orelse] => {
                    self.conditional(ctx, node, (cond, *comptime), (then, orelse))
                }
                _ => self.refuse("expr.IfExpr"),
            },
            op => self.refuse(&format!("expr.{}", op_label(op))),
        }?;
        Ok(value.into())
    }

    /// The `@implicit` conversion `expression` applies under the uses,
    /// temporaries, reference reads, and assertions over it, and its source.
    pub fn converted<'e>(
        &self,
        expression: &'e ExprTree,
    ) -> Option<(&'e ImplicitConstruct, &'e ExprTree)>
    where
        'a: 'e,
    {
        let handled = self.handled(expression);
        match &self.tables.expression(handled.node)?.op {
            CheckedOp::Implicit {
                op: ImplicitOp::Construct(conversion),
                ..
            } => Some((conversion, handled.children.first()?)),
            _ => None,
        }
    }

    /// The node `expression` is built as: the node under the uses,
    /// temporaries, reference reads, and assertions over it.
    pub fn handled<'e>(&self, expression: &'e ExprTree) -> &'e ExprTree {
        match self.tables.expression(expression.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit {
                op:
                    ImplicitOp::Borrow { .. }
                    | ImplicitOp::Copy
                    | ImplicitOp::LoadNoCopy
                    | ImplicitOp::Retain
                    | ImplicitOp::Read { .. }
                    | ImplicitOp::Consume { .. }
                    | ImplicitOp::MaterializeTemporary(_)
                    | ImplicitOp::ReadReference { .. }
                    | ImplicitOp::ParamAssert { .. },
                ..
            }) => expression
                .children
                .first()
                .map_or(expression, |operand| self.handled(operand)),
            _ => expression,
        }
    }

    /// A member read `object.field`, node `node`: a pointer's `_mlir_value` is
    /// the pointer's value converted to its `!kgen.pointer`; a field of a value
    /// no slot holds is taken out of the value; one below a call's reference
    /// result, or below an owned expression temporary, is a borrowed value
    /// below the result's hidden slot or the temporary's storage; and any
    /// other is the field's place, typed as the place ([`Self::lvalue`]).
    fn member_value(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        node: &CheckedExpr,
        field: &str,
    ) -> Result<AnyValue<'static>, EmitError> {
        let location = node.location();
        if field == MLIR_VALUE_FIELD
            && let Some(object) = expression.children.first()
            && self.pointer_valued(ctx, object)
        {
            let value = self.value(ctx, object)?;
            let Some(ty) = node.ty else {
                return self.refuse("expr.untyped");
            };
            let result = self.fresh(&location, None);
            let handle = ty.0;
            let op = pointer_conversion(ctx, value, handle);
            self.define(ctx, op, &[result]);
            return Ok(op.deref(ctx).get_result(0).into());
        }
        let unnamed =
            self.reaches_reference_result(expression) || self.rooted_at_temporary(expression);
        let mut projected = None;
        if let Some(object) = expression.children.first()
            && !unnamed
            && !self.lends_place(expression)
            && self.tables.materialized_temporary(object.node).is_none()
        {
            let object = self.write_value(ctx, object)?;
            match object.value {
                AnyValue::Param(_) | AnyValue::Register(_) | AnyValue::BorrowedRegister(_) => {
                    return self.value_field(ctx, object, (node, field));
                }
                AnyValue::Place(MLValue { mut place, .. }) => {
                    let Some(ty) = node.place_ty.or(node.ty) else {
                        return self.refuse("expr.untyped");
                    };
                    place.project(Proj::Field(field.to_string()), ty.0);
                    projected = Some(place);
                }
                _ => {}
            }
        }
        let place = match projected {
            Some(place) => place,
            None => self.lvalue(ctx, expression)?,
        };
        let Some(ty) = place.ty.or_else(|| node.ty.map(TypeHandle::from)) else {
            return self.refuse("expr.untyped");
        };
        if unnamed {
            let copy_ty = self.node_ty(node.id).unwrap_or(ty);
            return Ok(AnyValue::BorrowedMemory(MBValue { place, ty, copy_ty }));
        }
        Ok(AnyValue::Place(MLValue {
            origin: place.root,
            place,
            ty,
            value_ty: ty,
            load: Load::Place,
        }))
    }

    /// Field `field` of `object`, a value no slot holds, which member `node`
    /// reads: a borrowed value, taken out of the object's register.
    fn value_field(
        &mut self,
        ctx: &mut Context,
        object: Operand<'_>,
        (node, field): (&CheckedExpr, &str),
    ) -> Result<AnyValue<'static>, EmitError> {
        let base = self.emit_load(ctx, object, Uses::default())?;
        let Some(ty) = self.node_ty(node.id) else {
            return self.refuse("expr.untyped");
        };
        let result = self.fresh(&node.location(), None);
        let op = FieldGetOp::new(ctx, base, field, ty).get_operation();
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        Ok(AnyValue::BorrowedRegister(SBValue { value, ty }))
    }

    /// The function `function` a member or a bracket, node `node`, reads as a
    /// value: the constant naming it, at the compile-time arguments its
    /// bracket bound and the struct instance a static read through a
    /// parametric struct is a member of. Its object is never evaluated.
    fn callable_constant(
        &self,
        ctx: &Context,
        expression: &ExprTree,
        node: &CheckedExpr,
        function: &str,
    ) -> PValue {
        let function = SymbolRef::new(function);
        let arguments = node
            .op
            .callee()
            .and_then(|callee| callee.instantiated_args.clone())
            .unwrap_or_default();
        let receiver = self
            .static_value_receiver(ctx, expression)
            .map(|receiver| receiver.0);
        let constant = if arguments.is_empty() && receiver.is_none() {
            Const::Function(function)
        } else {
            Const::FunctionInstance {
                function,
                arguments,
                receiver,
            }
        };
        self.node_constant(ctx, node, constant)
    }

    /// The struct instance a static member read as a value through
    /// `expression`, a member or a bracket over one, is a member of
    /// ([`CheckedExpr::static_value_receiver`] of the member's object).
    fn static_value_receiver(&self, ctx: &Context, expression: &ExprTree) -> Option<AstType> {
        let node = self.tables.expression(expression.node)?;
        let member = match node.op {
            CheckedOp::Member { .. } => expression,
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. } => {
                self.handled(expression.children.first()?)
            }
            _ => return None,
        };
        if !matches!(
            self.tables.expression(member.node)?.op,
            CheckedOp::Member { .. }
        ) {
            return None;
        }
        let object = self.handled(member.children.first()?);
        self.tables
            .expression(object.node)?
            .static_value_receiver(ctx)
    }

    /// What name node `node`, written `name`, names: a function's name is the
    /// constant naming it, and a closure's without storage its value
    /// ([`Self::closure_value`]); a name of a compile-time value is the value;
    /// otherwise it is a place: the local slot it names, the referent of the
    /// reference a reference parameter's slot holds, or the place the `ref`
    /// binding it names aliases, read through the binding.
    fn named_value(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        name: &str,
    ) -> Result<AnyValue<'static>, EmitError> {
        if node.op.callable_target().is_none()
            && let Some(info) = self.closure(node.binding).cloned()
            && (info.storage.is_none() || !self.owner_slots.contains_key(&info.binding))
        {
            let value = self.closure_value(ctx, node, &info, (Vec::new(), None))?;
            return Ok(value.into());
        }
        if let Some(function) = self.function_name(node, name) {
            let constant = Const::Function(SymbolRef::new(function));
            return Ok(AnyValue::Param(self.node_constant(ctx, node, constant)));
        }
        if let Some(value) = self.denoted_name(ctx, node) {
            let value = parameter_value(ctx, node.ty.map(TypeHandle::from), value);
            return Ok(AnyValue::Param(value));
        }
        let slot = self.local_slot(node)?;
        if let Some(loan) = self.aliases.get(&slot) {
            let mut place = loan.place.clone();
            place.through = Some(slot);
            let Some(ty) = place.ty else {
                return self.refuse("expr.untyped");
            };
            let holds_reference = self.holds_reference(ctx, &place);
            let ty = referent(ctx, ty).filter(|_| holds_reference).unwrap_or(ty);
            return Ok(AnyValue::Place(MLValue {
                place,
                ty,
                value_ty: self.node_ty(node.id).unwrap_or(ty),
                origin: slot,
                load: Load::Alias,
            }));
        }
        let slot_ty = self.slot_tys.get(&slot).copied();
        let (Some(ty), Some(slot_ty)) = (self.node_ty(node.id), slot_ty) else {
            return self.refuse("expr.untyped");
        };
        let load = if self.runtime_aliases.contains(&slot) {
            Load::Referent(slot_ty)
        } else {
            Load::Slot
        };
        Ok(AnyValue::Place(MLValue {
            place: self.slot_root(slot),
            ty,
            value_ty: ty,
            origin: slot,
            load,
        }))
    }

    /// The `mojito.value_copy` of `value`, a read originating in slot
    /// `origin` at `location`, typed `ty` and running its type's
    /// `__copyinit__`.
    pub fn copy_read(
        &mut self,
        ctx: &mut Context,
        value: Value,
        ty: TypeHandle,
        (location, origin): (&SourceSpan, Option<VarId>),
    ) -> Result<Value, EmitError> {
        let copied = self.fresh(location, origin);
        let constructor = self.constructor(ctx, ty, UseMode::Copy)?;
        let op = ValueCopyOp::named(ctx, value, ty, constructor).get_operation();
        self.define(ctx, op, &[copied]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// The transfer `x^` node `node` is, of the operand `operand` under a
    /// `read` over it: a trivial value's copy, which leaves its source
    /// initialized; the owned value at a field's or a `rebind`'s place; the
    /// value of an operand that names no place; otherwise the owned value of
    /// the whole local slot.
    fn transfer(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        operand: &ExprTree,
        verdict: Option<TransferVerdict>,
    ) -> Result<AnyValue<'static>, EmitError> {
        let owned = |place| Ok(AnyValue::Memory(MRValue::Place(place)));
        if verdict == Some(TransferVerdict::TrivialCopy) {
            return self.value(ctx, operand).map(AnyValue::from);
        }
        // A `read` the check bound the transferred place to (a chained
        // comparison's middle) is the place the transfer moves out of.
        let operand = match self.tables.expression(operand.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Read { .. },
                ..
            }) => operand.children.first().unwrap_or(operand),
            _ => operand,
        };
        let Some(transferred) = self.tables.expression(operand.node) else {
            return self.refuse("expr.unchecked");
        };
        let name = match &transferred.op {
            CheckedOp::Identifier(..) => transferred,
            CheckedOp::Member { .. }
            | CheckedOp::Implicit {
                op: ImplicitOp::Rebind { .. },
                ..
            } if self.lends_place(operand) => {
                return self.lvalue(ctx, operand).and_then(owned);
            }
            // A field of an owned expression temporary is taken out of the
            // temporary's storage, leaving a hole the check of lifetimes
            // sees where the temporary is destroyed.
            CheckedOp::Member { .. } if self.rooted_at_temporary(operand) => {
                return self.lvalue(ctx, operand).and_then(owned);
            }
            CheckedOp::Named { .. } => {
                return self.walrus_transfer(ctx, operand);
            }
            CheckedOp::Index { object, .. }
                if transferred.op.selected_call().is_none()
                    && self
                        .tables
                        .expression(self.tables.held(*object))
                        .and_then(|object| object.ty.as_ref())
                        .is_some_and(|ty| ty.isa::<LiteralStructType>(ctx)) =>
            {
                return self.lvalue(ctx, operand).and_then(owned);
            }
            _ => {
                return self.value(ctx, operand).map(AnyValue::from);
            }
        };
        let slot = self.local_slot(name)?;
        if ((slot as usize) < self.n_params || self.ref_bindings.contains(&slot))
            && self.runtime_aliases.contains(&slot)
        {
            let slot_ty = self.slot_tys.get(&slot).copied();
            let ty = slot_ty.map(|ty| referent(ctx, ty).unwrap_or(ty));
            if !ty.is_some_and(|ty| {
                owns_droppable_storage(ctx, ty) || isa::<VariadicPackType>(ctx, ty)
            }) {
                return self.value(ctx, operand).map(AnyValue::from);
            }
            let mut place = self.slot_root(slot);
            place.ty = ty;
            place.through = Some(slot);
            return owned(place);
        }
        let slot_ty = self.slot_tys.get(&slot).copied();
        let Some(ty) = self.node_ty(node.id).or(slot_ty) else {
            return self.refuse("expr.untyped");
        };
        Ok(AnyValue::Memory(MRValue::Slot { slot, ty }))
    }

    /// The value at `place` moved out by transfer node `node`: a
    /// `lit.load.consume` of the place after its steps, typed as the place.
    pub fn move_place(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        node: &CheckedExpr,
    ) -> Result<Value, EmitError> {
        let moved = self.fresh(&node.location(), Some(place.root));
        self.move_place_into(ctx, place, moved)
    }

    /// The one result of `op`, appended as node `node`'s value, its span
    /// originating in `origin`.
    fn defined_value(
        &mut self,
        ctx: &Context,
        op: Ptr<Operation>,
        node: &CheckedExpr,
        origin: Option<VarId>,
    ) -> Value {
        let result = self.fresh(&node.location(), origin);
        self.define(ctx, op, &[result]);
        op.deref(ctx).get_result(0)
    }
}
