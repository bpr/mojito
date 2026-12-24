//! Expressions, the counterpart of upstream's `ParserExprs.cpp`.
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

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::value::Value;

use mojito_ast::ast::{InfixOp, PrefixOp};
use mojito_common::token::SourceSpan;

use mojito_checked::checked::{
    CheckedExpr, CheckedOp, ImplicitConstruct, ImplicitOp, MlirOpKind, TransferVerdict, VariantOp,
};
use mojito_dialect::import::pointer_conversion;
use mojito_dialect::kgen::aggregate::StructCreateOp;
use mojito_dialect::kgen::call::FuncSymbolAttr;
use mojito_dialect::kgen::comptime::{ParamAssertOp, RebindOp, import_assertion};
use mojito_dialect::kgen::constant::{
    IsRunInComptimeInterpreterOp, ParamConstantOp, import_constant,
};
use mojito_dialect::kgen::decl::import_declaration;
use mojito_dialect::lit::var::{Access, LoadConsumeOp, RefLoadOp};
use mojito_dialect::location::RegSpan;
use mojito_dialect::mojito::aggregate::FieldGetOp;
use mojito_dialect::mojito::call::optional_name;
use mojito_dialect::mojito::constant::LiteralMaterializeOp;
use mojito_dialect::mojito::lifecycle::ValueCopyOp;
use mojito_dialect::mojito::slot::{PayloadUseMode, RefMakeOp, VarUseAttr};
use mojito_dialect::types::import_type;
use mojito_hir::hir::{HirExpr, VarId};
use mojito_ir::lifecycle_rules::use_constructor_member;
use mojito_ir::move_lattice::owns_droppable_storage;
use mojito_ir::{Const, MirLoan, MirPlace, UseMode, mir_place_handle_ty, place_holds_reference};
use mojito_symbol::symbol::OverloadLookup;
use mojito_types::ct::{CtValue, MLIR_VALUE_FIELD};
use mojito_types::origin::Mutability;
use mojito_types::param_expr::{ParamExpr, ParamKind};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    SimdDtype, Ty, TyKind, dtype_of_value, dtype_value, is_nominal_string, literal_materializes_to,
    simd_length_of_image, simd_storage, storage_simd,
};

use crate::emitter::{EmitError, Emitter};
use crate::operators::contracted;

/// How a consumer takes an operand's value: whether the check copies it
/// (an implicit copy over it), whether the consumer owns it, as a
/// discard does, so a transfer forwards the slot's storage, and whether it
/// takes its address, as a by-address `read` parameter does, so a place is
/// lent and not loaded.
#[derive(Clone, Copy, Default)]
pub struct Uses {
    pub copy: bool,
    pub owned: bool,
    pub addressed: bool,
}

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

/// The function a member or a bracket, node `node`, reads as a value, as
/// the lowering's `access_family` finds it: one typed as a run-time
/// function, with no call the check selected, naming the callable the
/// check resolved it to.
pub fn callable_value(node: &CheckedExpr) -> Option<&str> {
    if !matches!(
        node.op,
        CheckedOp::Member { .. } | CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
    ) || !node.ty.as_ref().is_some_and(Ty::is_runtime_function)
        || node.op.selected_call().is_some()
    {
        return None;
    }
    node.op.resolved_callable()
}

impl<'a> Emitter<'a> {
    /// A branch's condition: its value, a truthiness test the check made
    /// of it included.
    pub fn condition(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
    ) -> Result<Value, EmitError> {
        self.value(ctx, expression)
    }

    /// The value of `expression`.
    pub fn value(&mut self, ctx: &mut Context, expression: &HirExpr) -> Result<Value, EmitError> {
        self.operand(ctx, expression, Uses::default())
    }

    /// The value of `expression`, taken by its consumer as `uses` says.
    pub fn operand(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        uses: Uses,
    ) -> Result<Value, EmitError> {
        let Some(node) = self.tables.expression(expression.node) else {
            return self.refuse("expr.unchecked");
        };
        let value = match &node.op {
            CheckedOp::Implicit { .. } if self.reads_reference_value(expression) => {
                self.reference_value(ctx, expression, false)
            }
            CheckedOp::Implicit {
                op: ImplicitOp::ParamAssert { .. },
                ..
            } => self.asserted(ctx, expression, uses),
            CheckedOp::Implicit { op, .. } => match expression.children.first() {
                Some(operand) => self.implicit_value(ctx, (node, op), operand, uses),
                None => self.refuse(&format!("expr.{}", op_label(&node.op))),
            },
            _ => self.at(Some(node.location()), |this| {
                this.with_write_backs(ctx, |this, ctx| {
                    this.located_value(ctx, expression, node, uses)
                })
            }),
        }?;
        if let Some(ty) = &node.ty {
            self.value_tys.entry(value).or_insert_with(|| ty.clone());
        }
        Ok(value)
    }

    /// The value a `return` of `expression` returns, as the lowering's
    /// `lower_return_value` builds it: its value, or, in a body returning
    /// a reference, the reference a `ref` binding it names holds, else
    /// the `mojito.ref_make` of the place it designates, typed as a
    /// reference to that place. Any other reference is refused.
    pub fn return_value(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
    ) -> Result<Value, EmitError> {
        // A lifted condition leaf returns its `Bool(x)` conversion, and no
        // check recorded the conversion to the function's type.
        if let Some(target) = self.thunk_result.clone() {
            let value = self.condition(ctx, expression)?;
            let Some(location) = self
                .tables
                .expression(self.tables.held(expression.node))
                .map(CheckedExpr::location)
            else {
                return self.refuse("expr.unchecked");
            };
            return self.materialize_at(ctx, value, &target, &location);
        }
        if !self.returns_reference {
            return self.value(ctx, expression);
        }
        let forwards_handle = expression.place.as_ref().is_some_and(|place| {
            place.projections.is_empty()
                && matches!(place.ty.kind(), TyKind::Ref(_))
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
                mir_place_handle_ty(&place, self.ref_bindings.contains(&place.root), None)
            else {
                return self.refuse("return.untyped");
            };
            return self.place_reference(ctx, &place, &handle_ty, (&location, place.root));
        }
        if !matches!(node.op, CheckedOp::Identifier(..)) {
            return self.refuse("return.forwarded_handle");
        }
        let slot = self.local_slot(node)?;
        let Some(loan) = self.aliases.get(&slot).cloned() else {
            // A binding of a call's reference result, or a `for ref`
            // target, holds the handle itself.
            let mut place = MirPlace::root(slot, self.slot_tys.get(&slot).cloned());
            place.through = Some(slot);
            let Some(handle_ty) =
                mir_place_handle_ty(&place, self.ref_bindings.contains(&slot), None)
                    .filter(|_| self.runtime_aliases.contains(&slot))
            else {
                return self.refuse("return.forwarded_handle");
            };
            return self.place_reference(ctx, &place, &handle_ty, (&node.location(), slot));
        };
        let mutability = if loan.mutable {
            Mutability::Mutable
        } else {
            Mutability::Immutable
        };
        let Some(handle_ty) = self
            .slot_tys
            .get(&slot)
            .filter(|ty| self.ref_bindings.contains(&slot) && matches!(ty.kind(), TyKind::Ref(_)))
            .cloned()
            .or_else(|| {
                mir_place_handle_ty(
                    &loan.place,
                    self.ref_bindings.contains(&loan.place.root),
                    Some(mutability),
                )
            })
        else {
            return self.refuse("return.untyped");
        };
        self.place_reference(
            ctx,
            &loan.place,
            &handle_ty,
            (&node.location(), loan.place.root),
        )
    }

    /// The node `expression` evaluates once the copies over it are
    /// folded onto its read: the node whose type its value has.
    pub fn held<'e>(&self, expression: &'e HirExpr) -> &'e HirExpr {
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
    pub fn core<'e>(&self, expression: &'e HirExpr) -> &'e HirExpr {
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
        place: &MirPlace,
        handle_ty: &Ty,
        (location, origin): (&SourceSpan, VarId),
    ) -> Result<Value, EmitError> {
        let handle = self.fresh(location, Some(origin));
        let (root, attr, steps) = self.place_operand(ctx, place)?;
        let ty = import_type(ctx, handle_ty).map_err(|error| self.failed(&error))?;
        let op = RefMakeOp::new(ctx, root, attr, ty).get_operation();
        self.define_after_steps(ctx, steps, op, &[handle]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, handle_ty.clone());
        self.value_places.insert(value, place.clone());
        Ok(value)
    }

    /// The register a read of the referent of `slot`, a reference
    /// parameter typed `slot_ty` or a `ref` binding holding a reference
    /// typed `slot_ty`, numbers at `location`, and the handle the read goes
    /// through, built after it, as the lowering's `read_slot` numbers
    /// them: the `ref.make` of the slot reached through itself.
    pub fn slot_handle(
        &mut self,
        ctx: &mut Context,
        slot: VarId,
        slot_ty: &Ty,
        location: &SourceSpan,
    ) -> Result<((u32, RegSpan), Value), EmitError> {
        let read = self.fresh(location, Some(slot));
        // The handle is typed as a reference to the slot's storage, a
        // pointer parameter's pointer, before the place is marked as
        // reached through the slot.
        let mut place = MirPlace::root(slot, Some(slot_ty.clone()));
        let Some(handle_ty) = mir_place_handle_ty(
            &place,
            self.ref_bindings.contains(&slot),
            Some(Mutability::Immutable),
        ) else {
            return self.refuse("expr.reference_name");
        };
        place.through = Some(slot);
        let handle = self.place_reference(ctx, &place, &handle_ty, (location, slot))?;
        Ok((read, handle))
    }

    /// The referent of `slot`, a reference parameter typed `slot_ty` or a
    /// `ref` binding holding a reference typed `slot_ty`, read at
    /// `location` as a `ty` through [`Self::slot_handle`].
    pub fn referent(
        &mut self,
        ctx: &mut Context,
        slot: VarId,
        (slot_ty, ty): (&Ty, &Ty),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let (read, handle) = self.slot_handle(ctx, slot, slot_ty, location)?;
        let ty = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let op = RefLoadOp::new(ctx, handle, None, ty).get_operation();
        self.define(ctx, op, &[read]);
        Ok(op.deref(ctx).get_result(0))
    }

    /// The local slot name node `node` reads, or a call by name calls, as the lowering's
    /// `local_binding_var` finds it: the slot its binding was bound to,
    /// or a parameter's, which its first read binds, found by HIR's
    /// resolution of the name, else, in a statement HIR keeps whole, by
    /// its spelling. A `match` case's declaration HIR did not run names the
    /// slot that holds its value (`Cfg::aliases`). A name no local
    /// binding names and one a compile-time binding denotes are refused.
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
        // An opaque statement's names are resolved by their binding, and
        // a parameter's first by its spelling.
        let resolved = self.cfg.slots.get(&node.id).copied().or_else(|| {
            let (CheckedOp::Identifier(name, _) | CheckedOp::Call { name, .. }) = &node.op else {
                return None;
            };
            self.vars
                .iter()
                .take(self.n_params)
                .position(|var| var == name)
                .map(|slot| slot as VarId)
        });
        match (self.owner_slots.get(&binding).copied(), resolved) {
            (Some(bound), None) => Ok(bound),
            (Some(bound), Some(slot)) if bound == slot => Ok(slot),
            (None, Some(slot))
                if (slot as usize) < self.n_params
                    && !self.owner_slots.values().any(|bound| *bound == slot) =>
            {
                self.owner_slots.insert(binding, slot);
                Ok(slot)
            }
            _ => self.refuse("expr.name"),
        }
    }

    /// The function name node `node`, written `name`, reads as a value,
    /// as the lowering's `identifier_read` finds it: the function the
    /// check resolved it to; else none for a closure's name, which reads
    /// its closure ([`Self::closure_value`]); else, for a name no local
    /// binding or parameter names, its spelling when the program's
    /// overload sets know it as a function.
    pub fn function_name(&self, node: &CheckedExpr, name: &str) -> Option<String> {
        if let Some(target) = node.op.callable_target() {
            return Some(target.to_string());
        }
        if self.closure(node.binding).is_some() {
            return None;
        }
        let spelling = self
            .cfg
            .slots
            .get(&node.id)
            .and_then(|slot| self.vars.get(*slot as usize))
            .map_or(name, String::as_str);
        (!self.names_local(node, spelling) && self.overloads.is_function(spelling))
            .then(|| spelling.to_string())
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

    /// `value`, the value of `expression` its consumer takes, as the
    /// lowering's `operand_c` takes it: held in its call-result slot when
    /// it needs storage ([`Self::result_storage`]) and forwarded out of
    /// it at the expression, as upstream's consumer takes its
    /// `__call_result_tmp__`; any other value is itself.
    pub fn call_result_operand(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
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
        let ty = self.slot_tys.get(&slot).cloned().unwrap_or_else(Ty::error);
        let taken = self.fresh(location, Some(slot));
        let handle = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::Forward),
            constructor: optional_name(None),
        });
        let op = LoadConsumeOp::new(ctx, self.slot(slot)?, access, handle).get_operation();
        self.define(ctx, op, &[taken]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// `rebind[dest](e)` read as a value, `value` the operand read at its
    /// own type, `operand` when it records none, as the lowering's
    /// `rebind_value` builds it: `value` when that type is `dest`, else
    /// its `kgen.rebind` to `dest` at `location`.
    pub fn rebound_value(
        &mut self,
        ctx: &mut Context,
        value: Value,
        (operand, dest): (&Ty, &Ty),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let source = self
            .value_tys
            .entry(value)
            .or_insert_with(|| operand.clone());
        if source == dest {
            return Ok(value);
        }
        let rebound = self.fresh(location, None);
        let handle = import_type(ctx, dest).map_err(|error| self.failed(&error))?;
        let op = RebindOp::new(ctx, value, handle).get_operation();
        self.define(ctx, op, &[rebound]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, dest.clone());
        Ok(value)
    }

    /// `value` materialized at `target` at `location` when it is a literal
    /// that materializes there, as the lowering's `materialize_register`
    /// converts it; otherwise `value`.
    pub fn materialize_at(
        &mut self,
        ctx: &mut Context,
        value: Value,
        target: &Ty,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        match self.value_tys.get(&value) {
            Some(found) if literal_materializes_to(found, target) => {
                self.materialize(ctx, value, target, location)
            }
            _ => Ok(value),
        }
    }

    /// The `kgen.param_constant` of `constant`, node `node`'s value, as
    /// the lowering's `constant_at` builds it: typed as the constant's
    /// value ([`Const::value_ty`]), else as the node.
    pub fn constant(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        constant: &Const,
    ) -> Result<Value, EmitError> {
        let typed = constant.value_ty(node.ty.clone());
        self.constant_at(ctx, &node.location(), (typed, node.ty.as_ref()), constant)
    }

    /// The `kgen.param_constant` of `constant` at `location`, as the
    /// lowering's `constant_at` builds it: typed `typed`, else `fallback`,
    /// its value's type recorded only when `typed` is.
    pub fn constant_at(
        &mut self,
        ctx: &mut Context,
        location: &SourceSpan,
        (typed, fallback): (Option<Ty>, Option<&Ty>),
        constant: &Const,
    ) -> Result<Value, EmitError> {
        let Some(ty) = typed.clone().or_else(|| fallback.cloned()) else {
            return self.refuse("expr.untyped");
        };
        let op = self.param_constant_op(ctx, &ty, constant)?;
        let result = self.fresh(location, None);
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        if let Some(ty) = typed {
            self.value_tys.insert(value, ty);
        }
        Ok(value)
    }

    /// The run-time value of compile-time value `value`, parameter
    /// constant node `node`, as the lowering's `param_value_register`
    /// builds it: a closed scalar's or literal's constant, else the
    /// parameter constant the elaborator folds per instance; then a
    /// literal materialized at the node's type, and a numeric literal at
    /// the type its use takes (`literal_target`).
    pub fn param_constant(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        value: &ParamExpr,
        literal_target: Option<&Ty>,
    ) -> Result<Value, EmitError> {
        let location = node.location();
        self.param_constant_at(ctx, (&location, node.ty.as_ref()), value, literal_target)
    }

    /// The `kgen.param_constant` of `constant` typed `ty`, not yet
    /// appended.
    pub fn param_constant_op(
        &self,
        ctx: &mut Context,
        ty: &Ty,
        constant: &Const,
    ) -> Result<Ptr<Operation>, EmitError> {
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let attribute =
            import_constant(ctx, constant, handle).map_err(|error| self.failed(&error))?;
        Ok(ParamConstantOp::new(ctx, attribute, handle).get_operation())
    }

    /// Literal `value` materialized at `target`, at `location`, as the
    /// lowering's `materialize_literal` builds it: at a `SIMD`, its
    /// `!kgen.simd` storage's `mojito.literal_materialize` and the
    /// `kgen.struct_create` of the target over it, as upstream's
    /// `SIMD.__init__(IntLiteral)` converts at `Self._mlir_type`; at a
    /// `!kgen.simd`, the conversion alone. Any other target is refused.
    pub fn materialize(
        &mut self,
        ctx: &mut Context,
        value: Value,
        target: &Ty,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let converted = |this: &mut Self, ctx: &mut Context, ty: &Ty| {
            let storage = this.fresh(location, None);
            let handle = import_type(ctx, ty).map_err(|error| this.failed(&error))?;
            Ok::<_, EmitError>((storage, handle))
        };
        if let Some(storage_ty) = simd_storage(target) {
            let (storage, storage_handle) = converted(self, ctx, &storage_ty)?;
            let created = self.fresh(location, None);
            let op = LiteralMaterializeOp::new(ctx, value, storage_handle).get_operation();
            self.define(ctx, op, &[storage]);
            let field = op.deref(ctx).get_result(0);
            self.value_tys.insert(field, storage_ty);
            let handle = import_type(ctx, target).map_err(|error| self.failed(&error))?;
            let op = StructCreateOp::new(ctx, vec![field], handle).get_operation();
            self.define(ctx, op, &[created]);
            let value = op.deref(ctx).get_result(0);
            self.value_tys.insert(value, target.clone());
            return Ok(value);
        }
        if storage_simd(target).is_none() {
            return self.refuse("materialize.non_simd");
        }
        let (result, handle) = converted(self, ctx, target)?;
        let op = LiteralMaterializeOp::new(ctx, value, handle).get_operation();
        self.define(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, target.clone());
        Ok(value)
    }

    /// The `lit.ref.load` of `place`, after its steps, typed `ty`, its
    /// value at `location` originating in `origin`: the lowering's
    /// `place.load`.
    pub fn load_place(
        &mut self,
        ctx: &mut Context,
        place: &MirPlace,
        ty: &Ty,
        (location, origin): (&SourceSpan, VarId),
    ) -> Result<Value, EmitError> {
        let loaded = self.fresh(location, Some(origin));
        self.load_place_as(ctx, place, ty, loaded)
    }

    /// The `ty` at `place`, read at `location` as `uses` takes it: its
    /// load, then the copy of that when `uses` copies it; or, for a
    /// consumer that takes its address, the place's immutable reference and
    /// no load, as upstream lends an lvalue where a `!lit.ref` is wanted
    /// and the lowering turns the load into the place's reference.
    pub fn place_use(
        &mut self,
        ctx: &mut Context,
        (place, ty): (&MirPlace, &Ty),
        location: &SourceSpan,
        uses: Uses,
    ) -> Result<Value, EmitError> {
        if uses.addressed && !uses.copy {
            return self.lent_place(ctx, place, location);
        }
        let value = self.load_place(ctx, place, ty, (location, place.root))?;
        self.value_tys.insert(value, ty.clone());
        if !uses.copy {
            return Ok(value);
        }
        self.copy_read(ctx, value, ty, (location, Some(place.root)))
    }

    /// The immutable reference to `place`, lent at `location` where a load
    /// of it would lie.
    pub fn lent_place(
        &mut self,
        ctx: &mut Context,
        place: &MirPlace,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let handle_ty = self.place_handle_ty(place, Mutability::Immutable)?;
        self.place_reference(ctx, place, &handle_ty, (location, place.root))
    }

    /// The member a copy or a move of a `ty` runs, with its signature,
    /// when its type names one.
    pub fn constructor(
        &self,
        ctx: &Context,
        ty: &Ty,
        mode: UseMode,
    ) -> Result<Option<FuncSymbolAttr>, EmitError> {
        let Some(member) = use_constructor_member(mode)
            .and_then(|member| self.declarations.struct_member(ty, member))
        else {
            return Ok(None);
        };
        let Some(declaration) = self.declarations.function(member) else {
            return self.refuse("expr.undeclared_constructor");
        };
        let signature = import_declaration(ctx, declaration)
            .map_err(|error| self.failed(&error))?
            .0
            .func_type_generator;
        Ok(Some(FuncSymbolAttr {
            symbol: member.to_string(),
            arguments: Vec::new(),
            signature,
        }))
    }

    /// The receiver of a parameter read through a value or a type, the
    /// operands of `expression`, built for its effects, as the lowering's
    /// `lower_parameter_receiver` builds it: a value receiver
    /// (`f().dtype`) still runs, while a name or a type operand, never
    /// typed as a value, has none.
    pub fn parameter_receiver(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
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

    /// The lane dtype `dtype` a SIMD type's `dtype` read, node `node`,
    /// reads, as the lowering's `lower_dtype_constant` builds it: a known
    /// one's constant; a symbolic one's binder read, a closed `DType`'s
    /// constant, or the parameter constant the elaborator answers. Any
    /// other is refused.
    pub fn dtype_constant(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        dtype: &SimdDtype,
    ) -> Result<Value, EmitError> {
        let expr = match dtype {
            SimdDtype::Known(dtype) => {
                return self.constant(ctx, node, &Const::Value(dtype_value(*dtype)));
            }
            SimdDtype::Expr(expr) => expr,
        };
        let location = node.location();
        match expr.kind() {
            ParamKind::DeclRef(reference) => {
                let Some(ty) = self
                    .binders
                    .values
                    .iter()
                    .rfind(|(binder, _)| binder == reference)
                    .map(|(_, ty)| ty.clone())
                    .or_else(|| self.binders.callable_binder(reference))
                else {
                    return self.refuse("dtype.unsupported");
                };
                self.param_constant_at(ctx, (&location, Some(&ty)), expr, None)
            }
            ParamKind::Constant(value) if let Some(dtype) = dtype_of_value(value) => self
                .constant_at(
                    ctx,
                    &location,
                    (Some(Ty::dtype()), None),
                    &Const::Value(dtype_value(dtype)),
                ),
            ParamKind::ListGet { .. } | ParamKind::Apply { .. }
                if let Some(ty) = expr.meta().as_value() =>
            {
                let ty = ty.clone();
                self.constant_at(
                    ctx,
                    &location,
                    (Some(ty), None),
                    &Const::Param(expr.clone()),
                )
            }
            _ if simd_length_of_image(expr).is_some()
                && let Some(ty) = expr.meta().as_value() =>
            {
                let ty = ty.clone();
                self.constant_at(
                    ctx,
                    &location,
                    (Some(ty), None),
                    &Const::Param(expr.clone()),
                )
            }
            _ => self.refuse("dtype.unsupported"),
        }
    }

    /// The compile-time assertions `expression` puts over a value,
    /// outermost first, each its condition and message, and that value.
    pub fn assertions<'e>(
        &self,
        expression: &'e HirExpr,
    ) -> (Vec<(&'a ParamExpr, &'a str)>, &'e HirExpr) {
        let mut assertions = Vec::new();
        let mut operand = expression;
        while let Some(CheckedOp::Implicit {
            op: ImplicitOp::ParamAssert { value, message },
            ..
        }) = self.tables.expression(operand.node).map(|node| &node.op)
            && let Some(child) = operand.children.first()
        {
            assertions.push((value, message.as_str()));
            operand = child;
        }
        (assertions, operand)
    }

    /// [`Self::load_place`] into the numbered result `loaded`.
    pub fn load_place_as(
        &mut self,
        ctx: &mut Context,
        place: &MirPlace,
        ty: &Ty,
        loaded: (u32, RegSpan),
    ) -> Result<Value, EmitError> {
        let (reference, attr, steps) = self.place_operand(ctx, place)?;
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let op = RefLoadOp::new(ctx, reference, Some(Access::Place(attr)), handle).get_operation();
        self.define_after_steps(ctx, steps, op, &[loaded]);
        let value = op.deref(ctx).get_result(0);
        self.value_places.insert(value, place.clone());
        Ok(value)
    }

    /// [`Self::move_place`] into the numbered result `moved`.
    pub fn move_place_into(
        &mut self,
        ctx: &mut Context,
        place: &MirPlace,
        moved: (u32, RegSpan),
    ) -> Result<Value, EmitError> {
        let Some(ty) = place.ty.clone() else {
            return self.refuse("expr.untyped");
        };
        let (reference, attr, steps) = self.place_operand(ctx, place)?;
        let ty = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let op = LoadConsumeOp::new(ctx, reference, Access::Place(attr), ty).get_operation();
        self.define_after_steps(ctx, steps, op, &[moved]);
        Ok(op.deref(ctx).get_result(0))
    }

    /// The value of implicit operation `op`, node `node`, over `operand`,
    /// as the lowering's `implicit_value` builds it: a copy of a place's
    /// value is the place's read, which copies, and one of a constant, a
    /// callable constant, a parameter read, a temporary the check
    /// materialized, or a call's result, which the call returns owned, is
    /// the value itself; a temporary's materialization
    /// read as a value is its operand's value, the consumers that want its
    /// slot taking it through the table's `materialized_temporary`;
    /// a literal's materialization at its target; a scalar's truthiness
    /// test, and any other's `__bool__` call ([`Self::bool_call`]); an
    /// `@implicit` conversion ([`Self::conversion`]); a rebind
    /// ([`Self::rebound_operand`]); and a function's inflation, whose
    /// operand its type names ([`Self::inflated_value`]). Any other is
    /// refused.
    fn implicit_value(
        &mut self,
        ctx: &mut Context,
        (node, op): (&CheckedExpr, &ImplicitOp),
        operand: &HirExpr,
        uses: Uses,
    ) -> Result<Value, EmitError> {
        match op {
            ImplicitOp::Copy if self.reads_place(operand) => {
                self.operand(ctx, operand, Uses { copy: true, ..uses })
            }
            ImplicitOp::Copy if self.is_constant_value(operand) => self.operand(ctx, operand, uses),
            ImplicitOp::Copy if self.tables.materialized_temporary(operand.node).is_some() => {
                self.operand(ctx, operand, uses)
            }
            ImplicitOp::Copy if self.calls(operand) => self.operand(ctx, operand, uses),
            ImplicitOp::MaterializeTemporary(_) => self.operand(ctx, operand, uses),
            ImplicitOp::Materialize { target } => {
                let value = self.value(ctx, operand)?;
                self.materialize(ctx, value, target, &node.location())
            }
            ImplicitOp::Truthy(None) => self.truth(ctx, operand),
            ImplicitOp::Construct(conversion) => {
                self.conversion(ctx, (node.id, conversion), operand, uses)
            }
            ImplicitOp::Truthy(Some(truthiness)) => self.bool_call(ctx, node, truthiness, operand),
            ImplicitOp::Rebind { operand: ty, dest } => {
                self.rebound_operand(ctx, node, operand, (ty, dest), uses)
            }
            ImplicitOp::Inflate { ty, .. } => self.inflated_value(ctx, ty, &node.location()),
            _ => self.refuse(&format!("expr.{}", op_label(&node.op))),
        }
    }

    /// The value of a function inflated to `ty` at `location` where it
    /// binds a `def(...)` bound: the `kgen.struct_create` of its inflated
    /// type, which has no field, as upstream's `getInflatedClosureTarget`
    /// names the callee in the type alone.
    fn inflated_value(
        &mut self,
        ctx: &mut Context,
        ty: &Ty,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let dest = self.fresh(location, None);
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let op = StructCreateOp::new(ctx, Vec::new(), handle).get_operation();
        self.define(ctx, op, &[dest]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty.clone());
        Ok(value)
    }

    /// The value of `operand`, retyped from `source` to `dest` by rebind
    /// `node`. A field read is the load of its place rebound to `dest`,
    /// then its copy at `dest` when a copy sits over the rebind or under
    /// it; any other operand is its value rebound.
    fn rebound_operand(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        operand: &HirExpr,
        (source, dest): (&Ty, &Ty),
        uses: Uses,
    ) -> Result<Value, EmitError> {
        let field = self
            .tables
            .expression(self.handled(operand).node)
            .filter(|read| matches!(read.op, CheckedOp::Member { .. }))
            .filter(|_| self.names_place(operand) && self.field_chain(operand));
        let Some(read) = field else {
            let value = self.value(ctx, operand)?;
            return self.rebound_value(ctx, value, (source, dest), &node.location());
        };
        let place = self.place(operand)?.rebound(dest);
        let location = read.location();
        let copy = uses.copy || self.held(operand).node != operand.node;
        self.place_use(ctx, (&place, dest), &location, Uses { copy, ..uses })
    }

    /// The value of `expression`, an assertion over an operand, as the
    /// lowering's `located_expr_op` builds it: each `kgen.param.assert`
    /// ahead of the operand's own op and at its location, the innermost
    /// first.
    fn asserted(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        uses: Uses,
    ) -> Result<Value, EmitError> {
        let (assertions, operand) = self.assertions(expression);
        let location = self
            .tables
            .expression(self.handled(operand).node)
            .map(CheckedExpr::location);
        self.at(location, |this| {
            for (value, message) in assertions.into_iter().rev() {
                let value = this.comptime_test(Some(value))?;
                let message = Const::Str(message.to_string());
                let (cond, message) = import_assertion(ctx, &value, Some(&message))
                    .map_err(|error| this.failed(&error))?;
                let op = ParamAssertOp::new(ctx, cond, message, false).get_operation();
                this.define(ctx, op, &[]);
            }
            Ok(())
        })?;
        self.operand(ctx, operand, uses)
    }

    /// Whether `operand` is a call: a function's, a method's, or a
    /// value's invocation.
    fn calls(&self, operand: &HirExpr) -> bool {
        self.tables.expression(operand.node).is_some_and(|node| {
            matches!(
                node.op,
                CheckedOp::Call { .. } | CheckedOp::MethodCall { .. } | CheckedOp::Invoke { .. }
            )
        })
    }

    /// The value of `node`, which `expression` evaluates and is no
    /// implicit operation, its ops at its location, as the lowering's
    /// `located_expr_op` builds it.
    fn located_value(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        node: &CheckedExpr,
        uses: Uses,
    ) -> Result<Value, EmitError> {
        match &node.op {
            CheckedOp::Int(value) => self.constant(ctx, node, &Const::IntLiteral(value.clone())),
            CheckedOp::Float(value) => {
                self.constant(ctx, node, &Const::FloatLiteral(value.clone()))
            }
            CheckedOp::Bool(value) => self.constant(ctx, node, &Const::Bool(*value)),
            CheckedOp::Str(text) => self.constant(ctx, node, &Const::Str(text.clone())),
            CheckedOp::None => self.constant(ctx, node, &Const::None),
            CheckedOp::EmptySubscript => self.constant(ctx, node, &Const::Int(0)),
            CheckedOp::IsRunInComptimeInterpreter => {
                let ty = import_type(ctx, &Ty::bool()).map_err(|error| self.failed(&error))?;
                let op = IsRunInComptimeInterpreterOp::new(ctx, ty).get_operation();
                let value = self.defined_value(ctx, op, node, None);
                self.value_tys.insert(value, Ty::bool());
                Ok(value)
            }
            CheckedOp::ParamConstant {
                value,
                literal_target,
                ..
            } => self.param_constant(ctx, node, value, literal_target.as_ref()),
            CheckedOp::Identifier(name, _) => self.name_read(ctx, node, name, uses),
            CheckedOp::Member { object, .. }
            | CheckedOp::Index { object, .. }
            | CheckedOp::MultiIndex { object, .. }
                if callable_value(node).is_some()
                    && let Some(info) = self.nested_bracket(node, *object) =>
            {
                let arguments = node
                    .op
                    .callee()
                    .and_then(|callee| callee.instantiated_args.clone())
                    .unwrap_or_default();
                self.closure_value(ctx, node, &info, (arguments, node.ty.clone()))
            }
            CheckedOp::Member { .. } | CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
                if let Some(function) = callable_value(node) =>
            {
                self.callable_constant(ctx, expression, node, function)
            }
            CheckedOp::Lambda { def } => self.lambda_value(ctx, node, *def),
            CheckedOp::Member { field, .. } => self.member_read(ctx, expression, node, field, uses),
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
                if node.op.selected_call().is_some() =>
            {
                self.subscript_call(ctx, expression, node)
            }
            CheckedOp::Mlir { op, operands, .. } => {
                self.mlir_op(ctx, (expression, node), (op, operands))
            }
            CheckedOp::Address { op, .. } => {
                self.address_op(ctx, (expression, node), op, (uses.owned, None))
            }
            CheckedOp::Variant { op, .. } => self.variant_op(ctx, (expression, node), op, uses),
            CheckedOp::Named { .. } => self.walrus_read(ctx, (expression, node), uses),
            CheckedOp::FieldRef { .. } => {
                let Some(reference) = node.ty.as_ref().and_then(|ty| match ty.kind() {
                    TyKind::Ref(reference) => Some(reference.clone()),
                    _ => None,
                }) else {
                    return self.refuse("expr.FieldRef");
                };
                self.reference_handle(ctx, expression, &reference)
            }
            CheckedOp::Index { .. } => self.storage_read(ctx, (expression, node), uses),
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
                Some(operand) => self.transfer(ctx, node, operand, *verdict, uses),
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
                            .and_then(mojito_types::types::nominal_parts)
                            .is_some() =>
                {
                    self.contains_call(ctx, (expression, node), container, *op == InfixOp::NotIn)
                }
                [left, right] => self.infix(ctx, node, *op, (left, right)),
                _ => self.refuse("expr.Infix"),
            },
            CheckedOp::Reflected(..) => self.operator_call(ctx, expression, node),
            CheckedOp::Compare { .. } => self.compare_chain(ctx, expression, node),
            CheckedOp::Comprehension { clauses, .. } => {
                self.comprehension(ctx, expression, node, clauses)
            }
            CheckedOp::IfExpr { comptime, .. } => match expression.children.as_slice() {
                [cond, then, orelse] => {
                    self.conditional(ctx, node, (cond, comptime.as_ref()), (then, orelse))
                }
                _ => self.refuse("expr.IfExpr"),
            },
            op => self.refuse(&format!("expr.{}", op_label(op))),
        }
    }

    /// [`Self::param_constant`] at `location`, typed `ty` when the value
    /// has a checked type, as the lowering's `param_value_register_at`
    /// builds it.
    fn param_constant_at(
        &mut self,
        ctx: &mut Context,
        (location, ty): (&SourceSpan, Option<&Ty>),
        value: &ParamExpr,
        literal_target: Option<&Ty>,
    ) -> Result<Value, EmitError> {
        let constant = match value.kind() {
            ParamKind::Constant(CtValue::Int(n)) => Const::Int(*n),
            ParamKind::Constant(CtValue::IntLiteral(n)) => Const::IntLiteral(n.clone()),
            ParamKind::Constant(CtValue::Bool(b)) => Const::Bool(*b),
            ParamKind::Constant(CtValue::Str(text))
                if !value.meta().as_value().is_some_and(is_nominal_string) =>
            {
                Const::Str(text.clone())
            }
            ParamKind::Constant(CtValue::Float(bits)) => Const::Float(f64::from_bits(*bits)),
            ParamKind::Constant(CtValue::FloatLiteral(literal)) => {
                Const::FloatLiteral(literal.clone())
            }
            _ => Const::Param(value.clone()),
        };
        let typed = constant.value_ty(ty.cloned());
        let mut value = self.constant_at(ctx, location, (typed, ty), &constant)?;
        if let Some(ty) = ty {
            value = self.materialize_at(ctx, value, ty, location)?;
        }
        let literal = self
            .value_tys
            .get(&value)
            .is_some_and(|ty| ty.kind().is_numeric_literal());
        match literal_target.filter(|_| literal) {
            Some(target) => self.materialize(ctx, value, target, location),
            None => Ok(value),
        }
    }

    /// Whether `expression`, under the copies over it, is a parameter
    /// constant, a literal's materialization, a callable constant, or a
    /// parameter read through a value, a fresh value a copy of which is
    /// the value itself, as the lowering's `Node::new` folds it and its
    /// leaves ignore the copy.
    fn is_constant_value(&self, expression: &HirExpr) -> bool {
        self.tables
            .expression(self.held(expression).node)
            .is_some_and(|node| {
                callable_value(node).is_some()
                    || matches!(
                        node.op,
                        CheckedOp::ParamConstant { .. }
                            | CheckedOp::Implicit {
                                op: ImplicitOp::Materialize { .. },
                                ..
                            }
                            | CheckedOp::Mlir {
                                op: MlirOpKind::ParamMember { .. }
                                    | MlirOpKind::DtypeConstant { .. },
                                ..
                            }
                    )
            })
    }

    /// Whether `expression` reads the referent of a call's reference result
    /// as a value: its [`ImplicitOp::ReadReference`], under the copies and
    /// uncopied loads over it.
    fn reads_reference_value(&self, expression: &HirExpr) -> bool {
        match self.tables.expression(expression.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit {
                op: ImplicitOp::ReadReference { .. },
                ..
            }) => true,
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Copy | ImplicitOp::LoadNoCopy,
                ..
            }) => expression
                .children
                .first()
                .is_some_and(|operand| self.reads_reference_value(operand)),
            _ => false,
        }
    }

    /// Whether `expression` is a name, a member read, or a copy of one: a
    /// read of a place, which copies where the check copies it.
    fn reads_place(&self, expression: &HirExpr) -> bool {
        match self.tables.expression(expression.node).map(|node| &node.op) {
            Some(
                CheckedOp::Identifier(..)
                | CheckedOp::Member { .. }
                | CheckedOp::Named { .. }
                | CheckedOp::Variant {
                    op: VariantOp::Project { .. } | VariantOp::Get { .. },
                    ..
                },
            ) => true,
            Some(op @ CheckedOp::Index { .. }) => op.selected_call().is_none(),
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Copy,
                ..
            }) => expression
                .children
                .first()
                .is_some_and(|operand| self.reads_place(operand)),
            _ => false,
        }
    }

    /// The `@implicit` conversion `expression` applies under the uses,
    /// temporaries, reference reads, and assertions over it, and its
    /// source, as the lowering's `Node::conversion` finds it.
    pub fn converted<'e>(
        &self,
        expression: &'e HirExpr,
    ) -> Option<(&'e ImplicitConstruct, &'e HirExpr)>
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

    /// The node MIR's lowering handles `expression` as: the node under
    /// the uses, temporaries, reference reads, and assertions over it.
    pub fn handled<'e>(&self, expression: &'e HirExpr) -> &'e HirExpr {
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

    /// A member read `object.field`, node `node`, as the lowering's
    /// `member_expr` builds it over a place: a pointer's `_mlir_value`
    /// is the pointer's value converted to its `!kgen.pointer`; any other
    /// member of a place is the `lit.ref.load` of the field's place,
    /// typed as the place, then its copy, which names the type's
    /// `__copyinit__`, when `uses` copies it; one below a call's reference
    /// result, or below an owned expression temporary, as the lowering's
    /// `load_temporary_field` reads it, reads the place below the result's
    /// hidden slot or the temporary's storage ([`Self::lvalue`]), its
    /// copy, typed as the node, originating in no slot. A field of a value
    /// no slot holds is taken out of the value.
    fn member_read(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        node: &CheckedExpr,
        field: &str,
        uses: Uses,
    ) -> Result<Value, EmitError> {
        let location = node.location();
        if field == MLIR_VALUE_FIELD
            && let Some(object) = expression.children.first()
            && self.pointer_valued(object)
        {
            let value = self.value(ctx, object)?;
            let Some(ty) = node.ty.clone() else {
                return self.refuse("expr.untyped");
            };
            let result = self.fresh(&location, None);
            let handle = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
            let op = pointer_conversion(ctx, value, handle);
            self.define(ctx, op, &[result]);
            return Ok(op.deref(ctx).get_result(0));
        }
        // A field of a value no slot holds is extracted from the value.
        if self.rooted_at_value(expression)
            && let CheckedOp::Member { field, .. } = &node.op
            && let Some(object) = expression.children.first()
        {
            let base = self.value(ctx, self.handled(object))?;
            let Some(ty) = node.ty.clone() else {
                return self.refuse("expr.untyped");
            };
            let result = self.fresh(&location, None);
            let into = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
            let op = FieldGetOp::new(ctx, base, field, into).get_operation();
            self.define(ctx, op, &[result]);
            let value = op.deref(ctx).get_result(0);
            self.value_tys.insert(value, ty.clone());
            if !uses.copy {
                return Ok(value);
            }
            return self.copy_read(ctx, value, &ty, (&location, None));
        }
        let projected =
            self.reaches_reference_result(expression) || self.rooted_at_temporary(expression);
        let place = self.lvalue(ctx, expression)?;
        let Some(ty) = place.ty.clone().or_else(|| node.ty.clone()) else {
            return self.refuse("expr.untyped");
        };
        if projected && uses.copy {
            let ty = node.ty.clone().unwrap_or(ty);
            let value = self.load_place(ctx, &place, &ty, (&location, place.root))?;
            self.value_tys.insert(value, ty.clone());
            return self.copy_read(ctx, value, &ty, (&location, None));
        }
        self.place_use(ctx, (&place, &ty), &location, uses)
    }

    /// The function `function` a member or a bracket, node `node`, reads
    /// as a value, as the lowering's `callable_constant` builds it: the
    /// constant naming it, at the compile-time arguments its bracket
    /// bound and the struct instance a static read through a parametric
    /// struct is a member of. Its object is never evaluated.
    fn callable_constant(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        node: &CheckedExpr,
        function: &str,
    ) -> Result<Value, EmitError> {
        let function = SymbolRef::new(function);
        let arguments = node
            .op
            .callee()
            .and_then(|callee| callee.instantiated_args.clone())
            .unwrap_or_default();
        let receiver = self.static_value_receiver(expression);
        let constant = if arguments.is_empty() && receiver.is_none() {
            Const::Function(function)
        } else {
            Const::FunctionInstance {
                function,
                arguments,
                receiver,
            }
        };
        self.constant(ctx, node, &constant)
    }

    /// The struct instance a static member read as a value through
    /// `expression`, a member or a bracket over one, is a member of
    /// ([`CheckedExpr::static_value_receiver`] of the member's object).
    fn static_value_receiver(&self, expression: &HirExpr) -> Option<Ty> {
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
        self.tables.expression(object.node)?.static_value_receiver()
    }

    /// A read of name node `node`, written `name`, as the lowering's
    /// `identifier_read` reads it: a function's name is the constant
    /// naming it, and a closure's without storage its value
    /// ([`Self::closure_value`]); otherwise a read of the whole local slot it names, as
    /// `read_slot` reads it, a slot's own read, which copies, or, through
    /// a reference parameter, its referent read through an immutable
    /// `mojito.ref_make` of it, copied when `uses` copies it.
    fn name_read(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        name: &str,
        uses: Uses,
    ) -> Result<Value, EmitError> {
        if node.op.callable_target().is_none()
            && let Some(info) = self.closure(node.binding).cloned()
            && (info.storage.is_none() || !self.owner_slots.contains_key(&info.binding))
        {
            return self.closure_value(ctx, node, &info, (Vec::new(), None));
        }
        if let Some(function) = self.function_name(node, name) {
            return self.constant(ctx, node, &Const::Function(SymbolRef::new(function)));
        }
        if let Some(value) = self.denoted_name(node) {
            return self.param_constant(ctx, node, &value, None);
        }
        let slot = self.local_slot(node)?;
        if let Some(loan) = self.aliases.get(&slot).cloned() {
            return self.alias_read(ctx, node, (slot, loan), uses);
        }
        let (Some(ty), Some(slot_ty)) = (node.ty.clone(), self.slot_tys.get(&slot).cloned()) else {
            return self.refuse("expr.untyped");
        };
        if self.runtime_aliases.contains(&slot) {
            return self.reference_read(ctx, node, slot, (&slot_ty, uses));
        }
        let constructor = use_constructor_member(UseMode::Copy)
            .and_then(|member| self.declarations.struct_member(&slot_ty, member));
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::Copy),
            constructor: optional_name(constructor),
        });
        let reference = self.slot(slot)?;
        let ty = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let op = RefLoadOp::new(ctx, reference, Some(access), ty).get_operation();
        Ok(self.defined_value(ctx, op, node, Some(slot)))
    }

    /// The referent of reference parameter `slot`, typed `slot_ty`, or of
    /// a `ref` binding holding a reference typed `slot_ty`, read by name
    /// node `node` as `read_slot` reads it: the read's value, typed as the
    /// node, numbered first, then the handle's, then the copy's when
    /// `uses` copies it.
    fn reference_read(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        slot: VarId,
        (slot_ty, uses): (&Ty, Uses),
    ) -> Result<Value, EmitError> {
        let location = node.location();
        let read_ty = node.ty.clone().unwrap_or_else(|| match slot_ty.kind() {
            TyKind::Ref(reference) => reference.referent.clone(),
            _ => slot_ty.clone(),
        });
        let value = self.referent(ctx, slot, (slot_ty, &read_ty), &location)?;
        if !uses.copy {
            return Ok(value);
        }
        let copy_ty = read_ty;
        self.copy_read(ctx, value, &copy_ty, (&location, Some(slot)))
    }

    /// The referent of `ref` binding `slot`, which aliases `loan`'s
    /// place, read by name node `node` as `read_slot` reads it: a
    /// `lit.ref.load` of the place through the binding, after its steps,
    /// then its copy when `uses` copies it.
    fn alias_read(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        (slot, loan): (VarId, MirLoan),
        uses: Uses,
    ) -> Result<Value, EmitError> {
        let location = node.location();
        let mut place = loan.place;
        place.through = Some(slot);
        let holds_reference =
            place_holds_reference(&place, self.ref_bindings.contains(&place.root));
        let Some(ty) = place.ty.clone().map(|ty| match ty.kind() {
            TyKind::Ref(reference) if holds_reference => reference.referent.clone(),
            _ => ty,
        }) else {
            return self.refuse("expr.untyped");
        };
        let value = self.load_place(ctx, &place, &ty, (&location, slot))?;
        if !uses.copy {
            return Ok(value);
        }
        let copy_ty = node.ty.clone().unwrap_or(ty);
        self.copy_read(ctx, value, &copy_ty, (&location, Some(slot)))
    }

    /// The `mojito.value_copy` of `value`, a read originating in slot
    /// `origin` at `location`, typed `ty` and running its type's
    /// `__copyinit__`.
    pub fn copy_read(
        &mut self,
        ctx: &mut Context,
        value: Value,
        ty: &Ty,
        (location, origin): (&SourceSpan, Option<VarId>),
    ) -> Result<Value, EmitError> {
        let copied = self.fresh(location, origin);
        let constructor = self.constructor(ctx, ty, UseMode::Copy)?;
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let op = ValueCopyOp::named(ctx, value, handle, constructor).get_operation();
        self.define(ctx, op, &[copied]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty.clone());
        Ok(value)
    }

    /// The transfer `x^` node `node` is, of the operand `operand` under a
    /// `read` over it, as the lowering's `transfer` lowers it: a trivial
    /// value's copy, which leaves its source initialized; a field's or a
    /// `rebind`'s place moved out; the value of an operand that names no
    /// place; otherwise the whole local slot moved out, running its type's
    /// `__moveinit__`, or forwarded with no initializer to a consumer that
    /// owns it.
    fn transfer(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        operand: &HirExpr,
        verdict: Option<TransferVerdict>,
        uses: Uses,
    ) -> Result<Value, EmitError> {
        if verdict == Some(TransferVerdict::TrivialCopy) {
            return self.value(ctx, operand);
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
                let place = self.place(operand)?;
                return self.move_place(ctx, &place, node);
            }
            // A field of an owned expression temporary is taken out of the
            // temporary's storage, leaving a hole the check of lifetimes
            // sees where the temporary is destroyed.
            CheckedOp::Member { .. } if self.rooted_at_temporary(operand) => {
                let place = self.lvalue(ctx, operand)?;
                return self.move_place(ctx, &place, node);
            }
            CheckedOp::Named { .. } => {
                return self.walrus_transfer(ctx, operand, node);
            }
            CheckedOp::Index { object, .. }
                if transferred.op.selected_call().is_none()
                    && self
                        .tables
                        .expression(self.tables.held(*object))
                        .and_then(|object| object.ty.as_ref())
                        .is_some_and(|ty| matches!(ty.kind(), TyKind::Tuple(_))) =>
            {
                let place = self.lvalue(ctx, operand)?;
                return self.move_place(ctx, &place, node);
            }
            _ => {
                return self.value(ctx, operand);
            }
        };
        let slot = self.local_slot(name)?;
        if ((slot as usize) < self.n_params || self.ref_bindings.contains(&slot))
            && self.runtime_aliases.contains(&slot)
        {
            let slot_ty = self.slot_tys.get(&slot).cloned();
            let ty = match slot_ty.as_ref().map(Ty::kind) {
                Some(TyKind::Ref(reference)) => Some(reference.referent.clone()),
                _ => slot_ty.clone(),
            };
            if !ty.as_ref().is_some_and(|ty| {
                owns_droppable_storage(ty) || matches!(ty.kind(), TyKind::VariadicPack(_))
            }) {
                return self.value(ctx, operand);
            }
            let mut place = MirPlace::root(slot, slot_ty);
            place.ty = ty;
            place.through = Some(slot);
            return self.move_place(ctx, &place, node);
        }
        let Some(ty) = node
            .ty
            .clone()
            .or_else(|| self.slot_tys.get(&slot).cloned())
        else {
            return self.refuse("expr.untyped");
        };
        let mode = if uses.owned {
            UseMode::Forward
        } else {
            UseMode::Move
        };
        let constructor = use_constructor_member(mode).and_then(|member| {
            self.slot_tys
                .get(&slot)
                .and_then(|slot_ty| self.declarations.struct_member(slot_ty, member))
        });
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(mode),
            constructor: optional_name(constructor),
        });
        let reference = self.slot(slot)?;
        let ty = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let op = LoadConsumeOp::new(ctx, reference, access, ty).get_operation();
        Ok(self.defined_value(ctx, op, node, Some(slot)))
    }

    /// The value at `place` moved out by transfer node `node`, as the
    /// lowering's `place.move` takes it: a `lit.load.consume` of the place
    /// after its steps, typed as the place.
    pub fn move_place(
        &mut self,
        ctx: &mut Context,
        place: &MirPlace,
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
