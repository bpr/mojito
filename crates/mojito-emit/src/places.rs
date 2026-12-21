//! Places, the counterpart of upstream's `LValue`s: the storage a name or
//! a field chain over one designates, through the `ref` binding a name
//! aliases, as the MIR lowering's `place` builds it; the reference a place
//! is reached through, its steps built before the op using it; and the
//! loans a `ref` binding or a copy establishes on places.
//!
//! A place's root is a slot, a field step each `mojito.ref_struct_ger`
//! below it. A subscript, a variant's payload, a call's reference result,
//! a temporary, and a `rebind` are refused by label.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::value::Value;

use mojito_checked::checked::{CheckedExpr, CheckedOp, ImplicitOp};
use mojito_common::token::SourceSpan;
use mojito_dialect::import::place_reference;
use mojito_dialect::mojito::loan::{LoansAttr, LoansEstablishOp, OptionalPath, PayloadLoan};
use mojito_dialect::mojito::slot::PlaceAttr;
use mojito_dialect::types::import_type;
use mojito_hir::hir::{HirExpr, VarId};
use mojito_ir::{MirLoan, MirPlace, Proj};
use mojito_types::ct::MLIR_VALUE_FIELD;
use mojito_types::types::Ty;

use crate::emitter::{EmitError, Emitter};
use crate::exprs::op_label;

impl Emitter<'_> {
    /// The place `expression` designates, as the lowering's `place`
    /// builds it under the uses over it: a name's slot, or the place a
    /// `ref` binding of it aliases, reached through the binding; then a
    /// field step per member, typed as HIR's place types it, else as the
    /// check does.
    pub fn place(&mut self, expression: &HirExpr) -> Result<MirPlace, EmitError> {
        let (expression, _) = self.used(expression, "place")?;
        let Some(node) = self.tables.expression(expression.node) else {
            return self.refuse("expr.unchecked");
        };
        match &node.op {
            CheckedOp::Identifier(..) => self.name_place(node),
            CheckedOp::Member { field, .. } => {
                let Some(object) = expression.children.first() else {
                    return self.refuse("place.Member");
                };
                if field == MLIR_VALUE_FIELD && self.pointer_valued(object) {
                    return self.refuse("place.pointer_value");
                }
                let mut place = self.place(object)?;
                let Some(ty) = expression
                    .place
                    .as_ref()
                    .map(|place| place.ty.clone())
                    .or_else(|| node.place_ty.clone())
                    .or_else(|| node.ty.clone())
                else {
                    return self.refuse("place.untyped");
                };
                place.project(Proj::Field(field.clone()), ty);
                Ok(place)
            }
            op => self.refuse(&format!("place.{}", op_label(op))),
        }
    }

    /// The node `expression` computes under the uses over it, the
    /// lowering's node handle for it, and the capability the outermost
    /// borrow over it lends it with, if one does. A temporary, a call's
    /// reference result, a `rebind`, and any other implicit operation are
    /// refused, each under `prefix`.
    pub fn used<'e>(
        &self,
        expression: &'e HirExpr,
        prefix: &str,
    ) -> Result<(&'e HirExpr, Option<bool>), EmitError> {
        let mut expression = expression;
        let mut borrow = None;
        loop {
            let Some(node) = self.tables.expression(expression.node) else {
                return self.refuse("expr.unchecked");
            };
            let CheckedOp::Implicit { op, .. } = &node.op else {
                return Ok((expression, borrow));
            };
            match op {
                ImplicitOp::Borrow { mutable } => {
                    borrow = borrow.or(Some(*mutable));
                }
                ImplicitOp::Copy
                | ImplicitOp::Read { .. }
                | ImplicitOp::Retain
                | ImplicitOp::LoadNoCopy
                | ImplicitOp::Consume { .. } => {}
                ImplicitOp::MaterializeTemporary(_) => {
                    return self.refuse(&format!("{prefix}.materialized"));
                }
                ImplicitOp::ReadReference { .. } => {
                    return self.refuse(&format!("{prefix}.reference_result"));
                }
                ImplicitOp::Rebind { .. } => return self.refuse(&format!("{prefix}.rebind")),
                _ => return self.refuse(&format!("{prefix}.{}", op_label(&node.op))),
            }
            let Some(operand) = expression.children.first() else {
                return self.refuse(&format!("{prefix}.{}", op_label(&node.op)));
            };
            expression = operand;
        }
    }

    /// The reference place `place` is reached through, its attribute, and
    /// the steps to it from its root's slot, built but not yet placed.
    pub fn place_operand(
        &self,
        ctx: &mut Context,
        place: &MirPlace,
    ) -> Result<(Value, PlaceAttr, Vec<Ptr<Operation>>), EmitError> {
        let root = self.slot(place.root)?;
        let mut steps = Vec::new();
        let no_index = |_| pliron::input_err_noloc!("a place's index is not emitted");
        let (reference, attr) =
            place_reference(ctx, self.name, (root, place), &no_index, &mut steps)
                .map_err(|error| self.failed(&error))?;
        Ok((reference, attr, steps))
    }

    /// Whether `expression`, under the uses over it, is typed as a pointer.
    pub fn pointer_valued(&self, expression: &HirExpr) -> bool {
        self.tables
            .expression(self.tables.held(expression.node))
            .and_then(|node| node.ty.as_ref())
            .is_some_and(Ty::is_pointer)
    }

    /// The `mojito.loans_establish` of `loans` on slot `reference`, each
    /// loan's place reached after its steps, its marker at `site` and
    /// originating in the first loan's root.
    pub fn establish_loans(
        &mut self,
        ctx: &mut Context,
        reference: VarId,
        loans: &[MirLoan],
        site: &SourceSpan,
    ) -> Result<(), EmitError> {
        let Some(first) = loans.first() else {
            return Ok(());
        };
        let marker = self.fresh(site, Some(first.place.root));
        let (mut places, mut steps, mut payloads) = (Vec::new(), Vec::new(), Vec::new());
        for loan in loans {
            if loan.interior.is_some() {
                return self.refuse("loan.interior");
            }
            let (place, attr, place_steps) = self.place_operand(ctx, &loan.place)?;
            places.push(place);
            steps.extend(place_steps);
            payloads.push(PayloadLoan {
                mutable: loan.mutable,
                shared: loan.shared,
                setup: loan.setup,
                root_ty: attr.root_ty,
                ty: attr.ty,
                through: attr.through,
                interior: OptionalPath::Absent,
            });
        }
        let attr = LoansAttr {
            loans: payloads,
            dest_interior: OptionalPath::Absent,
        };
        let ty = import_type(ctx, &Ty::none()).map_err(|error| self.failed(&error))?;
        let reference = self.slot(reference)?;
        let op = LoansEstablishOp::new(ctx, reference, places, Vec::new(), attr, ty);
        self.define_after_steps(ctx, steps, op.get_operation(), &[marker]);
        Ok(())
    }

    /// The place name node `node` roots, as the lowering's
    /// `name_place_root` finds it: the place the `ref` binding it names
    /// aliases, reached through the binding, else its slot, typed as the
    /// walk typed it, else as HIR's place for the name, which the check
    /// gives a name it bound, else as the name reads.
    fn name_place(&mut self, node: &CheckedExpr) -> Result<MirPlace, EmitError> {
        let slot = self.local_slot(node)?;
        if let Some(loan) = self.aliases.get(&slot) {
            let mut place = loan.place.clone();
            place.through = Some(slot);
            return Ok(place);
        }
        let mut place = MirPlace::root(slot, self.slot_tys.get(&slot).cloned());
        if place.root_ty.is_none() {
            let ty = node
                .binding
                .and_then(|_| node.place_ty.clone())
                .or_else(|| node.ty.clone());
            place.root_ty.clone_from(&ty);
            place.ty.clone_from(&ty);
            if let Some(ty) = ty {
                self.slot_tys.insert(slot, ty);
            }
        }
        Ok(place)
    }
}
