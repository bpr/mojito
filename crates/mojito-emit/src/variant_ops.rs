//! The variant storage ops ([`mojito_checked::checked::CheckedOp::Variant`]),
//! the counterpart of the MIR lowering's `variant_expr`: a construction is a
//! `kgen.variant.create`, after the call of its `init_with=` factory when it
//! has one, naming the payload's `__moveinit__` where it is built; the tag
//! read, `isa`, and `unwrap` are each their op over the storage, which
//! `unwrap` moves out first. A projection is a place
//! ([`Emitter::lvalue`]'s payload step) its value read loads, and so is
//! `unsafe_get` of a storage that has a place.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_checked::checked::{CheckedExpr, VariantOp};
use mojito_dialect::kgen::memory::GepIndex;
use mojito_dialect::kgen::variant::{VariantCreateOp, VariantGetOp, VariantIsOp};
use mojito_dialect::mojito::variant::{VariantTagOp, VariantTakeOp};
use mojito_dialect::types::import_type;
use mojito_hir::hir::HirExpr;
use mojito_ir::UseMode;
use mojito_ir::lifecycle_rules::variant_payload_ty;
use mojito_types::types::{Ty, TyKind, VariantIndex};

use crate::emitter::{EmitError, Emitter};
use crate::exprs::Uses;

impl Emitter<'_> {
    /// The value of variant storage op `node`, over its operator `op` and
    /// evaluated by `expression`, taken as `uses` says.
    pub fn variant_op(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        op: &VariantOp,
        uses: Uses,
    ) -> Result<Value, EmitError> {
        let Some(operand) = expression.children.first() else {
            return self.refuse("expr.Variant");
        };
        let Some(ty) = node.ty.clone() else {
            return self.refuse("expr.untyped");
        };
        match op {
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
                let payload = self.placed_payload(ctx, node, operand, payload)?;
                let made = self.made_variant(ctx, node, (alternatives, index), payload)?;
                for slot in self.argument_keepalives(std::iter::once(operand)) {
                    self.keep_alive(ctx, slot)?;
                }
                Ok(made)
            }
            VariantOp::Project { .. } => self.payload_read(ctx, (expression, node), &ty, uses),
            VariantOp::Get { .. } if self.lends_place(operand) => {
                self.payload_read(ctx, (expression, node), &ty, uses)
            }
            VariantOp::Get { index, .. } => {
                self.storage_op(ctx, (operand, node), &ty, |ctx, variant, ty| {
                    let index = GepIndex::import(ctx, index)?;
                    Ok(VariantGetOp::new(ctx, variant, index, ty).get_operation())
                })
            }
            VariantOp::Is { index, .. } => {
                self.storage_op(ctx, (operand, node), &ty, |ctx, variant, ty| {
                    let index = GepIndex::import(ctx, index)?;
                    Ok(VariantIsOp::new(ctx, variant, index, ty).get_operation())
                })
            }
            VariantOp::Tag { .. } => {
                self.storage_op(ctx, (operand, node), &ty, |ctx, variant, ty| {
                    Ok(VariantTagOp::new(ctx, variant, ty).get_operation())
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
                let into = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
                let index = GepIndex::import(ctx, index).map_err(|error| self.failed(&error))?;
                let op = VariantTakeOp::new(ctx, variant, index, into).get_operation();
                self.define(ctx, op, &[dest]);
                Ok(op.deref(ctx).get_result(0))
            }
        }
    }

    /// The payload of type `ty` that `node`, which `expression` evaluates,
    /// reads where it lies, as the lowering's `variant_payload_read` loads
    /// it: a copy keeps the storage alive past its constructor's call.
    fn payload_read(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        ty: &Ty,
        uses: Uses,
    ) -> Result<Value, EmitError> {
        let location = node.location();
        let place = self.lvalue(ctx, expression)?;
        let loaded = self.load_place(ctx, &place, ty, (&location, place.root))?;
        if !uses.copy {
            return Ok(loaded);
        }
        let copied = self.copy_read(ctx, loaded, ty, (&location, Some(place.root)))?;
        self.keep_alive(ctx, place.root)?;
        Ok(copied)
    }

    /// The one-result op `build` makes, for `node`, of the value of the
    /// storage `operand` and the result type `ty`.
    fn storage_op(
        &mut self,
        ctx: &mut Context,
        (operand, node): (&HirExpr, &CheckedExpr),
        ty: &Ty,
        build: impl FnOnce(&mut Context, Value, TypeHandle) -> pliron::result::Result<Ptr<Operation>>,
    ) -> Result<Value, EmitError> {
        let variant = self.value(ctx, operand)?;
        let dest = self.fresh(&node.location(), None);
        let into = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let op = build(ctx, variant, into).map_err(|error| self.failed(&error))?;
        self.define(ctx, op, &[dest]);
        Ok(op.deref(ctx).get_result(0))
    }

    /// The storage over `alternatives` that `node` constructs, holding
    /// `payload`, the alternative `index` selects.
    fn made_variant(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        (alternatives, index): (&[Ty], &VariantIndex),
        payload: Value,
    ) -> Result<Value, EmitError> {
        let dest = self.fresh(&node.location(), None);
        let moved_by = match variant_payload_ty(alternatives, index) {
            Some(ty) => self.constructor(ctx, ty, UseMode::Move)?,
            None => None,
        };
        let ty = Ty::new(TyKind::Variant(alternatives.to_vec()));
        let into = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let index = GepIndex::import(ctx, index).map_err(|error| self.failed(&error))?;
        let op = VariantCreateOp::new(ctx, payload, index, moved_by, into).get_operation();
        self.define(ctx, op, &[dest]);
        Ok(op.deref(ctx).get_result(0))
    }
}
