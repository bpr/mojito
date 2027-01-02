//! The variant storage ops ([`mojito_checked::checked::CheckedOp::Variant`]):
//! a construction is a `kgen.variant.create`, after the call of its
//! `init_with=` factory when it has one, naming the payload's `__moveinit__`
//! where it is built; the tag read, `isa`, and `unwrap` are each their op over
//! the storage, which `unwrap` moves out first. A projection is a place
//! ([`Emitter::lvalue`]'s payload step) its value read loads, and so is
//! `unsafe_get` of a storage that has a place.

use mojito_checked::ast_type::AstType;
use mojito_dialect::kgen::types::VariantType;
use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_checked::checked::{CheckedExpr, VariantOp};
use mojito_dialect::kgen::memory::GepIndex;
use mojito_dialect::kgen::variant::{VariantCreateOp, VariantGetOp, VariantIsOp};
use mojito_dialect::mojito::variant::{VariantTagOp, VariantTakeOp};
use mojito_dialect::place::UseMode;

use crate::emitter::{EmitError, Emitter};
use crate::expr_tree::ExprTree;
use crate::values::{AnyValue, Load, MLValue, Uses};

impl Emitter<'_> {
    /// The value of variant storage op `node`, over its operator `op` and
    /// evaluated by `expression`.
    pub fn variant_op(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&ExprTree, &CheckedExpr),
        op: &VariantOp,
    ) -> Result<AnyValue<'static>, EmitError> {
        let Some(operand) = expression.children.first() else {
            return self.refuse("expr.Variant");
        };
        let Some(ty) = node.ty.map(TypeHandle::from) else {
            return self.refuse("expr.untyped");
        };
        let value = match op {
            VariantOp::Make {
                alternatives,
                index,
            } => {
                let owned = Uses {
                    owned: true,
                    ..Uses::default()
                };
                let payload = self.operand(ctx, operand, owned)?;
                self.made_variant(ctx, node, (alternatives, index), payload)
            }
            VariantOp::MakeInitWith {
                alternatives,
                index,
                payload,
            } => {
                let payload = self.placed_payload(ctx, node, operand, payload.0)?;
                self.made_variant(ctx, node, (alternatives, index), payload)
            }
            VariantOp::Project { .. } => return self.payload(ctx, expression, ty),
            VariantOp::Get { .. } if self.lends_place(operand) => {
                return self.payload(ctx, expression, ty);
            }
            VariantOp::Get { index, .. } => {
                self.storage_op(ctx, (operand, node), ty, |ctx, variant, ty| {
                    VariantGetOp::new(ctx, variant, *index, ty).get_operation()
                })
            }
            VariantOp::Is { index, .. } => {
                self.storage_op(ctx, (operand, node), ty, |ctx, variant, ty| {
                    VariantIsOp::new(ctx, variant, *index, ty).get_operation()
                })
            }
            VariantOp::Tag { .. } => {
                self.storage_op(ctx, (operand, node), ty, |ctx, variant, ty| {
                    VariantTagOp::new(ctx, variant, ty).get_operation()
                })
            }
            VariantOp::Take { index, .. } => {
                let place = self.lvalue(ctx, operand)?;
                let Some(storage) = self.tables.expression(self.handled(operand).node) else {
                    return self.refuse("expr.unchecked");
                };
                let moved = self.fresh(&storage.location(), None);
                let variant = self.move_place_into(ctx, &place, moved)?;
                let dest = self.fresh(&node.location(), None);
                self.interior_invalidations(ctx, expression)?;
                let op = VariantTakeOp::new(ctx, variant, *index, ty).get_operation();
                self.define(ctx, op, &[dest]);
                Ok(op.deref(ctx).get_result(0))
            }
        }?;
        Ok(value.into())
    }

    /// The payload of type `ty` that `expression` reads, where it lies.
    fn payload(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        ty: TypeHandle,
    ) -> Result<AnyValue<'static>, EmitError> {
        let place = self.lvalue(ctx, expression)?;
        Ok(AnyValue::Place(MLValue {
            origin: place.root,
            place,
            ty,
            value_ty: ty,
            load: Load::Payload,
        }))
    }

    /// The one-result op `build` makes, for `node`, of the value of the
    /// storage `operand` and the result type `ty`.
    fn storage_op(
        &mut self,
        ctx: &mut Context,
        (operand, node): (&ExprTree, &CheckedExpr),
        ty: TypeHandle,
        build: impl FnOnce(&mut Context, Value, TypeHandle) -> Ptr<Operation>,
    ) -> Result<Value, EmitError> {
        let variant = self.value(ctx, operand)?;
        let dest = self.fresh(&node.location(), None);
        let op = build(ctx, variant, ty);
        self.define(ctx, op, &[dest]);
        Ok(op.deref(ctx).get_result(0))
    }

    /// The storage over `alternatives` that `node` constructs, holding
    /// `payload`, the alternative `index` selects.
    fn made_variant(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        (alternatives, index): (&[AstType], &GepIndex),
        payload: Value,
    ) -> Result<Value, EmitError> {
        let dest = self.fresh(&node.location(), None);
        let held = alternatives
            .iter()
            .map(|alternative| alternative.0)
            .collect();
        let into = VariantType::get(ctx, held).into();
        let payload_ty = index.known().and_then(|at| alternatives.get(at));
        let moved_by = match payload_ty.copied().map(TypeHandle::from) {
            Some(ty) => self.constructor(ctx, ty, UseMode::Move)?,
            None => None,
        };
        let op = VariantCreateOp::new(ctx, payload, *index, moved_by, into).get_operation();
        self.define(ctx, op, &[dest]);
        Ok(op.deref(ctx).get_result(0))
    }
}
