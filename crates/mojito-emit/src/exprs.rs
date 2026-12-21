//! Expressions, the counterpart of upstream's `ParserExprs.cpp`.
//!
//! The leaves are built: a `Bool` literal, a `kgen.param_constant`; a read
//! of a whole local slot, a `lit.ref.load` reading it as a copy that names
//! its type's `__copyinit__`, or, through a reference parameter, a
//! `mojito.ref_make` of its referent read and then copied, or, through a
//! `ref` binding, a `lit.ref.load` of the place it aliases, the check's
//! implicit copy of a name folded onto it; a transfer of a whole local
//! (`x^`), a `lit.load.consume` moving it out, or forwarding it to an owned
//! consumer, and one out of a reference parameter or a field, a
//! `lit.load.consume` of its place; and the value a `return` of a body
//! returning a reference returns, a `mojito.ref_make` of its place. Any
//! other implicit operation, and every other expression, is refused by its
//! op.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::value::Value;

use mojito_common::token::SourceSpan;

use mojito_checked::checked::{CheckedExpr, CheckedOp, ImplicitOp, TransferVerdict};
use mojito_dialect::kgen::call::FuncSymbolAttr;
use mojito_dialect::kgen::constant::{ParamConstantOp, import_constant};
use mojito_dialect::kgen::decl::import_declaration;
use mojito_dialect::lit::var::{Access, LoadConsumeOp, RefLoadOp};
use mojito_dialect::mojito::call::optional_name;
use mojito_dialect::mojito::lifecycle::ValueCopyOp;
use mojito_dialect::mojito::slot::{PayloadUseMode, RefMakeOp, VarUseAttr};
use mojito_dialect::types::import_type;
use mojito_hir::hir::{HirExpr, VarId};
use mojito_ir::lifecycle_rules::use_constructor_member;
use mojito_ir::move_lattice::owns_droppable_storage;
use mojito_ir::{Const, MirLoan, MirPlace, UseMode, mir_place_handle_ty, place_holds_reference};
use mojito_types::origin::Mutability;
use mojito_types::types::{Ty, TyKind};

use crate::emitter::{EmitError, Emitter};

/// How a consumer takes an operand's value: whether the check copies it
/// (an implicit copy over it), and whether the consumer owns it, as a
/// discard does, so a transfer forwards the slot's storage.
#[derive(Clone, Copy, Default)]
pub struct Uses {
    pub copy: bool,
    pub owned: bool,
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

impl Emitter<'_> {
    /// A branch's condition: its value, the check having made no
    /// truthiness test of it.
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
        match &node.op {
            // A copy of a slot's value is the slot's read, which copies.
            CheckedOp::Implicit {
                op: ImplicitOp::Copy,
                ..
            } => match expression.children.first() {
                Some(operand) if self.reads_slot(operand) => {
                    self.operand(ctx, operand, Uses { copy: true, ..uses })
                }
                _ => self.refuse("expr.implicit.Copy"),
            },
            CheckedOp::Bool(value) => self.bool_literal(ctx, node, *value),
            CheckedOp::Identifier(..) => self.name_read(ctx, node, uses),
            CheckedOp::Transfer { verdict, .. } => match expression.children.first() {
                Some(operand) => self.transfer(ctx, node, operand, *verdict, uses),
                None => self.refuse("expr.Transfer"),
            },
            op => self.refuse(&format!("expr.{}", op_label(op))),
        }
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
        let (returned, _) = self.used(expression, "return")?;
        let Some(node) = self.tables.expression(returned.node) else {
            return self.refuse("expr.unchecked");
        };
        if !forwards_handle {
            let place = self.place(expression)?;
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
            return self.refuse("return.forwarded_handle");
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
        Ok(value)
    }

    /// The local slot name node `node` reads, as the lowering's
    /// `local_binding_var` finds it: the slot its binding was bound to,
    /// or a parameter's, which its first read binds, found by HIR's
    /// resolution of the name, else, in a statement HIR keeps whole, by
    /// its spelling. A name no local
    /// binding names, one a compile-time binding denotes, and one another
    /// slot aliases are refused.
    pub fn local_slot(&mut self, node: &CheckedExpr) -> Result<VarId, EmitError> {
        if node
            .op
            .callee()
            .and_then(|callee| callee.function())
            .is_some()
        {
            return self.refuse("expr.function_name");
        }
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
        if self.cfg.aliases.contains_key(&binding) {
            return self.refuse("expr.name");
        }
        // An opaque statement's names are resolved by their binding, and
        // a parameter's first by its spelling.
        let resolved = self.cfg.slots.get(&node.id).copied().or_else(|| {
            let CheckedOp::Identifier(name, _) = &node.op else {
                return None;
            };
            self.vars
                .iter()
                .take(self.cfg.n_params)
                .position(|var| var == name)
                .map(|slot| slot as VarId)
        });
        match (self.owner_slots.get(&binding).copied(), resolved) {
            (Some(bound), None) => Ok(bound),
            (Some(bound), Some(slot)) if bound == slot => Ok(slot),
            (None, Some(slot))
                if (slot as usize) < self.cfg.n_params
                    && !self.owner_slots.values().any(|bound| *bound == slot) =>
            {
                self.owner_slots.insert(binding, slot);
                Ok(slot)
            }
            _ => self.refuse("expr.name"),
        }
    }

    /// Whether `expression` is a name or a copy of one.
    fn reads_slot(&self, expression: &HirExpr) -> bool {
        match self.tables.expression(expression.node).map(|node| &node.op) {
            Some(CheckedOp::Identifier(..)) => true,
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Copy,
                ..
            }) => expression
                .children
                .first()
                .is_some_and(|operand| self.reads_slot(operand)),
            _ => false,
        }
    }

    /// The `Bool` literal `value`, node `node`.
    fn bool_literal(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        value: bool,
    ) -> Result<Value, EmitError> {
        let ty = import_type(ctx, &Ty::bool()).map_err(|error| self.failed(&error))?;
        let constant =
            import_constant(ctx, &Const::Bool(value), ty).map_err(|error| self.failed(&error))?;
        let op = ParamConstantOp::new(ctx, constant, ty).get_operation();
        let value = self.defined_value(ctx, op, node, None);
        self.value_tys.insert(value, Ty::bool());
        Ok(value)
    }

    /// A read of the whole local slot name node `node` names, as the
    /// lowering's `read_slot` reads it: a slot's own read, which copies,
    /// or, through a reference parameter, its referent read through an
    /// immutable `mojito.ref_make` of it, copied when `uses` copies it.
    fn name_read(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        uses: Uses,
    ) -> Result<Value, EmitError> {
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

    /// The referent of reference parameter `slot`, typed `slot_ty`, read
    /// by name node `node` as `read_slot` reads it: the read's value
    /// numbered first, then the handle's, then the copy's when `uses`
    /// copies it.
    fn reference_read(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        slot: VarId,
        (slot_ty, uses): (&Ty, Uses),
    ) -> Result<Value, EmitError> {
        let location = node.location();
        let read = self.fresh(&location, Some(slot));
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
        let handle = self.place_reference(ctx, &place, &handle_ty, (&location, slot))?;
        let ty = import_type(ctx, slot_ty).map_err(|error| self.failed(&error))?;
        let op = RefLoadOp::new(ctx, handle, None, ty).get_operation();
        self.define(ctx, op, &[read]);
        let value = op.deref(ctx).get_result(0);
        if !uses.copy {
            return Ok(value);
        }
        let copy_ty = node.ty.clone().unwrap_or_else(|| slot_ty.clone());
        self.copy_read(ctx, value, &copy_ty, (&location, slot))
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
        let read = self.fresh(&location, Some(slot));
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
        let (reference, attr, steps) = self.place_operand(ctx, &place)?;
        let handle = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let op = RefLoadOp::new(ctx, reference, Some(Access::Place(attr)), handle).get_operation();
        self.define_after_steps(ctx, steps, op, &[read]);
        let value = op.deref(ctx).get_result(0);
        if !uses.copy {
            return Ok(value);
        }
        let copy_ty = node.ty.clone().unwrap_or(ty);
        self.copy_read(ctx, value, &copy_ty, (&location, slot))
    }

    /// The `mojito.value_copy` of `value`, a read of slot `origin` at
    /// `location`, typed `ty` and running its type's `__copyinit__`.
    fn copy_read(
        &mut self,
        ctx: &mut Context,
        value: Value,
        ty: &Ty,
        (location, origin): (&SourceSpan, VarId),
    ) -> Result<Value, EmitError> {
        let copied = self.fresh(location, Some(origin));
        let constructor = self.constructor(ctx, ty, UseMode::Copy)?;
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let op = ValueCopyOp::named(ctx, value, handle, constructor).get_operation();
        self.define(ctx, op, &[copied]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty.clone());
        Ok(value)
    }

    /// The transfer `x^` node `node` is, of the operand `operand`, as the
    /// lowering's `transfer` lowers it: a trivial value's copy, which
    /// leaves its source initialized; otherwise the whole local slot
    /// moved out, running its type's `__moveinit__`, or forwarded with no
    /// initializer to a consumer that owns it.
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
        let Some(transferred) = self.tables.expression(operand.node) else {
            return self.refuse("expr.unchecked");
        };
        let name = match &transferred.op {
            CheckedOp::Identifier(..) => transferred,
            CheckedOp::Member { .. } => {
                let place = self.place(operand)?;
                return self.move_place(ctx, &place, node);
            }
            _ => return self.refuse("expr.Transfer"),
        };
        let slot = self.local_slot(name)?;
        if ((slot as usize) < self.cfg.n_params || self.ref_bindings.contains(&slot))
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
    fn move_place(
        &mut self,
        ctx: &mut Context,
        place: &MirPlace,
        node: &CheckedExpr,
    ) -> Result<Value, EmitError> {
        let moved = self.fresh(&node.location(), Some(place.root));
        let Some(ty) = place.ty.clone() else {
            return self.refuse("expr.untyped");
        };
        let (reference, attr, steps) = self.place_operand(ctx, place)?;
        let ty = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let op = LoadConsumeOp::new(ctx, reference, Access::Place(attr), ty).get_operation();
        self.define_after_steps(ctx, steps, op, &[moved]);
        Ok(op.deref(ctx).get_result(0))
    }

    /// The member a copy or a move of a `ty` runs, with its signature,
    /// when its type names one.
    fn constructor(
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
