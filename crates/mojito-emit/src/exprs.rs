//! Expressions, the counterpart of upstream's `ParserExprs.cpp`.
//!
//! Two leaves are built: a `Bool` literal, a `kgen.param_constant`, and a
//! copy of a whole local slot, a `lit.ref.load` reading it as a copy that
//! names its type's `__copyinit__`, the check's implicit copy of a name
//! folded onto it. Any other implicit operation, and every other
//! expression, is refused by its op.

use pliron::context::Context;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::value::Value;

use mojito_checked::checked::{CheckedExpr, CheckedOp, ImplicitOp};
use mojito_dialect::kgen::constant::{ParamConstantOp, import_constant};
use mojito_dialect::lit::var::{Access, RefLoadOp};
use mojito_dialect::mojito::call::optional_name;
use mojito_dialect::mojito::slot::{PayloadUseMode, VarUseAttr};
use mojito_dialect::types::import_type;
use mojito_hir::hir::HirExpr;
use mojito_ir::lifecycle_rules::use_constructor_member;
use mojito_ir::{Const, UseMode};
use mojito_types::types::Ty;

use crate::emitter::{EmitError, Emitter};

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
        let Some(node) = self.tables.expression(expression.node) else {
            return self.refuse("expr.unchecked");
        };
        match &node.op {
            // A copy of a slot's value is the slot's read, which copies.
            CheckedOp::Implicit {
                op: ImplicitOp::Copy,
                ..
            } => match expression.children.first() {
                Some(operand) if self.reads_slot(operand) => self.value(ctx, operand),
                _ => self.refuse("expr.implicit.Copy"),
            },
            CheckedOp::Bool(value) => self.bool_literal(ctx, node, *value),
            CheckedOp::Identifier(..) => self.slot_copy(ctx, node),
            op => self.refuse(&format!("expr.{}", op_label(op))),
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
        Ok(self.defined_value(ctx, op, node, None))
    }

    /// A copy of the whole local slot name node `node` reads: a parameter
    /// or a declared variable no reference binds, no compile-time binding
    /// denotes, and no other slot aliases.
    fn slot_copy(&mut self, ctx: &mut Context, node: &CheckedExpr) -> Result<Value, EmitError> {
        if node
            .op
            .callee()
            .and_then(|callee| callee.function())
            .is_some()
        {
            return self.refuse("expr.function_name");
        }
        let (Some(binding), Some(&slot)) = (node.binding, self.cfg.slots.get(&node.id)) else {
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
        let local = self.declared.get(&binding) == Some(&slot) || (slot as usize) < self.n_params;
        if !local || self.cfg.aliases.contains_key(&binding) {
            return self.refuse("expr.name");
        }
        if self.reference_params.contains(&slot) {
            return self.refuse("expr.reference_name");
        }
        let (Some(ty), Some(slot_ty)) = (node.ty.as_ref(), self.slot_tys.get(&slot)) else {
            return self.refuse("expr.untyped");
        };
        let constructor = use_constructor_member(UseMode::Copy)
            .and_then(|member| self.declarations.struct_member(slot_ty, member));
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::Copy),
            constructor: optional_name(constructor),
        });
        let reference = self.slot(slot)?;
        let ty = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let op = RefLoadOp::new(ctx, reference, Some(access), ty).get_operation();
        Ok(self.defined_value(ctx, op, node, Some(slot)))
    }

    /// The one result of `op`, appended as node `node`'s value, its span
    /// originating in `origin`.
    fn defined_value(
        &mut self,
        ctx: &Context,
        op: pliron::context::Ptr<Operation>,
        node: &CheckedExpr,
        origin: Option<mojito_hir::hir::VarId>,
    ) -> Value {
        let result = self.fresh(&node.location(), origin);
        self.define(ctx, op, &[result]);
        op.deref(ctx).get_result(0)
    }
}

/// The label of an expression op the emitter refuses: its variant's name,
/// and an implicit operation's own.
fn op_label(op: &CheckedOp) -> String {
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
