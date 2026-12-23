//! Places, the counterpart of upstream's `LValue`s: the storage a name or
//! a field chain over one designates, through the `ref` binding a name
//! aliases, as the MIR lowering's `place` builds it; the reference a place
//! is reached through, its steps built before the op using it; and the
//! loans a `ref` binding or a copy establishes on places.
//!
//! A place's root is a slot, a field step each `mojito.ref_struct_ger`
//! below it. A place below a call's reference result is rooted at the
//! hidden slot holding the result's handle, one below an owned expression
//! temporary at the storage holding the temporary, as upstream projects an
//! anonymous `lit.var.decl`, and a written-back subscript at the slot its
//! getter loads ([`Emitter::write_back_place`]); each is built only where
//! the place is built as an lvalue ([`Emitter::lvalue`]). So is one whose
//! steps take ops ([`Emitter::takes_ops`]): a storage subscript no accessor
//! serves (`self.storage[i]`), whose index is built and named by its
//! register, and a walrus, whose store is ([`Emitter::walrus_place`]). A
//! variant's payload is a step below its storage. A temporary the check
//! materialized is its owner's slot once that slot is stored, and a field
//! below one no slot holds yet stores it first, as an lvalue
//! ([`Emitter::unstored_place`]). A `rebind`'s place is its operand's
//! retyped. A subscript through an accessor is refused by label.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::value::Value;

use mojito_checked::checked::{
    CheckedExpr, CheckedOp, ImplicitOp, MaterializedTemporary, VariantOp,
};
use mojito_common::token::{DUMMY_SPAN, SourceSpan};
use mojito_dialect::import::place_reference;
use mojito_dialect::lit::origin::PayloadSeg;
use mojito_dialect::mojito::loan::{LoansAttr, LoansEstablishOp, OptionalPath, PayloadLoan};
use mojito_dialect::mojito::slot::{PayloadIntrinsic, PlaceAttr, StorageGetOp};
use mojito_dialect::types::import_type;
use mojito_hir::hir::{HirExpr, VarId};
use mojito_ir::slots::MATERIALIZED_SLOT;
use mojito_ir::{MirInteriorOrigin, MirIntrinsicSubscript, MirLoan, MirPlace, Proj, Reg};
use mojito_types::ct::MLIR_VALUE_FIELD;
use mojito_types::origin::OriginSeg;
use mojito_types::types::{Ty, TyKind};

use crate::conversions::fresh_temporary;
use crate::emitter::{EmitError, Emitter};
use crate::exprs::{Uses, op_label};
use crate::write_backs::write_back;

/// The slot a reference to `place` that stands where the place's read
/// stood originates in, as the lowering's `address_definition` keeps the
/// read's register: the `ref` binding the place is reached through, else
/// its root. A fresh reference, which follows a read or stands for none,
/// originates in the root.
pub fn read_origin(place: &MirPlace) -> VarId {
    place.through.unwrap_or(place.root)
}

impl Emitter<'_> {
    /// The place `expression` designates, as the lowering's `place`
    /// builds it under the uses over it: a name's slot, or the place a
    /// `ref` binding of it aliases, reached through the binding; then a
    /// field step per member, typed as HIR's place types it, else as the
    /// check does.
    pub fn place(&mut self, expression: &HirExpr) -> Result<MirPlace, EmitError> {
        self.place_in(None, expression)
    }

    /// The place `expression` designates, as [`Self::place`] finds it,
    /// building the ops that reach it: a call's reference result, held in
    /// its hidden slot ([`Self::reference_result_place`]), is the base of
    /// the field steps below it, as the lowering's
    /// `lower_projected_reference_place` builds it, and so is the element a
    /// written-back subscript loads ([`Self::write_back_place`]).
    pub fn lvalue(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
    ) -> Result<MirPlace, EmitError> {
        self.place_in(Some(ctx), expression)
    }

    /// Whether the place `expression` designates is reached through a
    /// call's reference result or a written-back subscript's element, which
    /// only [`Self::lvalue`] builds.
    pub fn reaches_reference_result(&self, expression: &HirExpr) -> bool {
        let Ok((used, _)) = self.used(expression, "place") else {
            return false;
        };
        match self.tables.expression(used.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit {
                op: ImplicitOp::ReadReference { .. },
                ..
            }) => true,
            Some(CheckedOp::Member { .. }) => used
                .children
                .first()
                .is_some_and(|object| self.reaches_reference_result(object)),
            Some(CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }) => self
                .tables
                .expression(used.node)
                .and_then(write_back)
                .is_some(),
            _ => false,
        }
    }

    /// Whether `expression` designates a place: a name, a walrus, or a
    /// field, a payload, or a storage element of one.
    pub fn lends_place(&self, expression: &HirExpr) -> bool {
        let Ok((used, _)) = self.used(expression, "place") else {
            return false;
        };
        let Some(node) = self.tables.expression(used.node) else {
            return false;
        };
        match &node.op {
            CheckedOp::Identifier(..) => true,
            CheckedOp::Implicit {
                op: ImplicitOp::Rebind { .. },
                ..
            } => used
                .children
                .first()
                .is_some_and(|object| self.lends_place(object)),
            CheckedOp::Named { .. } => self.yields_destination(used, node),
            CheckedOp::Index { .. } if node.op.selected_call().is_some() => false,
            CheckedOp::Index { .. }
            | CheckedOp::Member { .. }
            | CheckedOp::Variant {
                op: VariantOp::Project { .. } | VariantOp::Get { .. },
                ..
            } => used
                .children
                .first()
                .is_some_and(|object| self.lends_place(object)),
            _ => false,
        }
    }

    /// Whether the place `expression` designates takes ops of its own to
    /// reach: a walrus's store, or a storage subscript's index, at the root
    /// or below a field or a payload step.
    pub fn takes_ops(&self, expression: &HirExpr) -> bool {
        let Ok((used, _)) = self.used(expression, "place") else {
            return false;
        };
        let Some(node) = self.tables.expression(used.node) else {
            return false;
        };
        match &node.op {
            CheckedOp::Named { .. } => self.yields_destination(used, node),
            CheckedOp::Index { .. } if node.op.selected_call().is_none() => true,
            CheckedOp::Variant {
                op: VariantOp::Project { .. } | VariantOp::Get { .. },
                ..
            }
            | CheckedOp::Member { .. } => used
                .children
                .first()
                .is_some_and(|object| self.takes_ops(object)),
            _ => false,
        }
    }

    /// Whether the place `expression` designates is a field chain over an
    /// owned expression temporary ([`Self::temporary_root_place`]) or over
    /// one the check materialized that no slot holds yet
    /// ([`Self::unstored_temporary`]), which only [`Self::lvalue`] builds.
    pub fn rooted_at_temporary(&self, expression: &HirExpr) -> bool {
        let Ok((used, _)) = self.used(expression, "place") else {
            return false;
        };
        match self.tables.expression(used.node).map(|node| &node.op) {
            Some(CheckedOp::Member { .. }) => used.children.first().is_some_and(|object| {
                self.temporary_root(object)
                    || self.unstored_temporary(object).is_some()
                    || self.rooted_at_temporary(object)
            }),
            _ => false,
        }
    }

    /// The temporary the check materialized `expression` as, when its
    /// owner's slot does not hold it yet.
    pub fn unstored_temporary(&self, expression: &HirExpr) -> Option<MaterializedTemporary> {
        self.tables
            .materialized_temporary(expression.node)
            .filter(|temporary| !self.owner_slots.contains_key(&temporary.owner))
    }

    /// Whether the place `expression` designates is a field chain over a
    /// temporary the check materialized that no slot holds yet.
    pub fn rooted_at_unstored(&self, expression: &HirExpr) -> bool {
        let Ok((used, _)) = self.used(expression, "place") else {
            return false;
        };
        matches!(
            self.tables.expression(used.node).map(|node| &node.op),
            Some(CheckedOp::Member { .. })
        ) && used.children.first().is_some_and(|object| {
            self.unstored_temporary(object).is_some() || self.rooted_at_unstored(object)
        })
    }

    /// Whether the place `expression` designates is a field chain over a
    /// temporary the check materialized, whether its slot holds it yet or
    /// not: a place no name reaches, as the lowering's `simple_place`
    /// judges it.
    pub fn rooted_at_held(&self, expression: &HirExpr) -> bool {
        let object = self.handled(expression);
        matches!(
            self.tables.expression(object.node).map(|node| &node.op),
            Some(CheckedOp::Member { .. })
        ) && object.children.first().is_some_and(|object| {
            self.tables
                .materialized_temporary(object.node)
                .is_some_and(|_| {
                    !self
                        .tables
                        .expression(self.handled(object).node)
                        .is_some_and(|node| matches!(node.op, CheckedOp::ParamConstant { .. }))
                })
                || self.rooted_at_held(object)
        })
    }

    /// The node `expression` computes under the uses over it, the
    /// lowering's node handle for it, and the capability the outermost
    /// borrow over it lends it with, if one does: a call's reference
    /// result is its read ([`ImplicitOp::ReadReference`]), a `rebind` is
    /// itself ([`ImplicitOp::Rebind`]), and a temporary the check
    /// materialized whose owner's slot holds it is its
    /// [`ImplicitOp::MaterializeTemporary`]. Any other materialized
    /// temporary and any other implicit operation are refused, each under
    /// `prefix`.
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
                ImplicitOp::MaterializeTemporary(temporary)
                    if self.owner_slots.contains_key(&temporary.owner) =>
                {
                    return Ok((expression, borrow));
                }
                ImplicitOp::MaterializeTemporary(_) => {
                    return self.refuse(&format!("{prefix}.materialized"));
                }
                ImplicitOp::ReadReference { .. } => return Ok((expression, borrow)),
                ImplicitOp::Rebind { .. } => return Ok((expression, borrow)),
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
        let index = |reg: Reg| match self.indexes.get(&reg.0) {
            Some(value) => Ok(*value),
            None => pliron::input_err_noloc!("a place's index %r{} is not built", reg.0),
        };
        let (reference, attr) = place_reference(ctx, self.name, (root, place), &index, &mut steps)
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
    /// originating in the first loan's root ([`Self::establish_loans_into`]).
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
        let origin = first.place.root;
        self.establish_loans_into(ctx, reference, loans, (site, origin), None)
    }

    /// The `mojito.loans_establish` of `loans` on slot `reference`, into
    /// its interior domain `dest_interior` when given, as the import builds
    /// it: each loan's place reached after its steps, each interior loan's
    /// root slot and then the domain's root slot as its root operands, and
    /// its marker at `site`, originating in slot `origin`.
    pub fn establish_loans_into(
        &mut self,
        ctx: &mut Context,
        reference: VarId,
        loans: &[MirLoan],
        (site, origin): (&SourceSpan, VarId),
        dest_interior: Option<&MirInteriorOrigin>,
    ) -> Result<(), EmitError> {
        let marker = self.fresh(site, Some(origin));
        let (mut places, mut roots, mut steps, mut payloads) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for loan in loans {
            let (place, attr, place_steps) = self.place_operand(ctx, &loan.place)?;
            places.push(place);
            steps.extend(place_steps);
            let interior = self.interior_operand(ctx, loan.interior.as_ref(), &mut roots)?;
            payloads.push(PayloadLoan {
                mutable: loan.mutable,
                shared: loan.shared,
                setup: loan.setup,
                root_ty: attr.root_ty,
                ty: attr.ty,
                through: attr.through,
                interior,
            });
        }
        let attr = LoansAttr {
            loans: payloads,
            dest_interior: self.interior_operand(ctx, dest_interior, &mut roots)?,
        };
        let ty = import_type(ctx, &Ty::none()).map_err(|error| self.failed(&error))?;
        let reference = self.slot(reference)?;
        let op = LoansEstablishOp::new(ctx, reference, places, roots, attr, ty);
        self.define_after_steps(ctx, steps, op.get_operation(), &[marker]);
        Ok(())
    }

    /// The `mojito.loans_establish` of `loans`, copied from another slot's,
    /// on slot `reference`, recorded as `reference`'s own, its marker
    /// unspanned and originating in the first loan's root, as the
    /// lowering's `establish_copied_loans`. Nothing when `loans` is empty.
    pub fn establish_copied_loans(
        &mut self,
        ctx: &mut Context,
        reference: VarId,
        loans: Vec<MirLoan>,
    ) -> Result<(), EmitError> {
        let Some(first) = loans.first() else {
            return Ok(());
        };
        let origin = first.place.root;
        let site = SourceSpan::new(None, DUMMY_SPAN);
        self.establish_loans_into(ctx, reference, &loans, (&site, origin), None)?;
        self.aggregate_loans.insert(reference, loans);
        Ok(())
    }

    /// The payload segments of origin path `path`.
    pub fn payload_path(
        &self,
        ctx: &Context,
        path: &[OriginSeg],
    ) -> Result<Vec<PayloadSeg>, EmitError> {
        path.iter()
            .map(|segment| PayloadSeg::import(ctx, segment))
            .collect::<pliron::result::Result<Vec<_>>>()
            .map_err(|error| self.failed(&error))
    }

    /// The element that storage subscript `node`, which `expression`
    /// evaluates, reads, as the lowering's `storage_element_read` and
    /// intrinsic `Index` read it: a pack's element is loaded from its
    /// place, and any other storage's is a `mojito.storage_get` of the
    /// storage's value.
    pub fn storage_read(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        uses: Uses,
    ) -> Result<Value, EmitError> {
        let [object, index] = expression.children.as_slice() else {
            return self.refuse("expr.Index");
        };
        let location = node.location();
        let Some(ty) = node.ty.clone() else {
            return self.refuse("expr.untyped");
        };
        let object_ty = self
            .tables
            .expression(self.handled(object).node)
            .and_then(|node| node.ty.as_ref());
        let Some(intrinsic) = object_ty.and_then(MirIntrinsicSubscript::of) else {
            return self.refuse("expr.Index");
        };
        if intrinsic == MirIntrinsicSubscript::VariadicStorage {
            let place = self.lvalue(ctx, expression)?;
            let ty = place.ty.clone().unwrap_or(ty);
            let loaded = self.fresh(&location, Some(place.root));
            self.interior_invalidations(ctx, expression)?;
            let value = self.load_place_as(ctx, &place, &ty, loaded)?;
            self.value_tys.insert(value, ty.clone());
            if !uses.copy {
                return Ok(value);
            }
            return self.copy_read(ctx, value, &ty, (&location, Some(place.root)));
        }
        let base = self.value(ctx, object)?;
        let at = self.index_operand(ctx, index)?;
        let dest = self.fresh(&location, None);
        self.interior_invalidations(ctx, index)?;
        self.interior_invalidations(ctx, expression)?;
        let handle = import_type(ctx, &ty).map_err(|error| self.failed(&error))?;
        let op = StorageGetOp::new(ctx, base, at, PayloadIntrinsic::import(intrinsic), handle)
            .get_operation();
        self.define(ctx, op, &[dest]);
        Ok(op.deref(ctx).get_result(0))
    }

    /// The place step at `index`, a value of this body, which
    /// [`Self::place_operand`] looks up by its register.
    pub fn index_step(&mut self, index: Value) -> Result<Proj, EmitError> {
        let Some(reg) = self.value_regs.get(&index).copied() else {
            return self.refuse("expr.unnumbered");
        };
        self.indexes.insert(reg, index);
        Ok(Proj::Index(Reg(reg)))
    }

    /// The place name node `node`, whose slot is `slot`, roots.
    pub fn slot_place(&mut self, slot: VarId, node: &CheckedExpr) -> MirPlace {
        if let Some(loan) = self.aliases.get(&slot) {
            let mut place = loan.place.clone();
            place.through = Some(slot);
            return place;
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
        place
    }

    /// The place `expression` designates, the ops reaching a call's
    /// reference result or an owned expression temporary built into `ctx`
    /// when given, else refused as `place.reference_result` or by the
    /// temporary's label.
    fn place_in(
        &mut self,
        ctx: Option<&mut Context>,
        expression: &HirExpr,
    ) -> Result<MirPlace, EmitError> {
        let (used, borrow) = self.used(expression, "place")?;
        let Some(node) = self.tables.expression(used.node) else {
            return self.refuse("expr.unchecked");
        };
        match &node.op {
            CheckedOp::Identifier(..) => self.name_place(node),
            CheckedOp::Implicit {
                op: ImplicitOp::Rebind { dest, .. },
                ..
            } => match used.children.first() {
                Some(operand) => Ok(self.place_in(ctx, operand)?.rebound(dest)),
                None => self.refuse("place.rebind"),
            },
            CheckedOp::Implicit {
                op: ImplicitOp::ReadReference { .. },
                ..
            } => match ctx {
                Some(ctx) => self.reference_result_place(ctx, used, (false, borrow == Some(true))),
                None => self.refuse("place.reference_result"),
            },
            CheckedOp::Implicit {
                op: ImplicitOp::MaterializeTemporary(temporary),
                ..
            } => {
                let Some(slot) = self.owner_slots.get(&temporary.owner).copied() else {
                    return self.refuse("place.materialized");
                };
                Ok(MirPlace::root(slot, self.slot_tys.get(&slot).cloned()))
            }
            CheckedOp::Member { field, .. } => {
                let Some(object) = used.children.first() else {
                    return self.refuse("place.Member");
                };
                if field == MLIR_VALUE_FIELD && self.pointer_valued(object) {
                    return self.refuse("place.pointer_value");
                }
                let mut place = match ctx {
                    Some(ctx) if self.temporary_root(object) => {
                        self.temporary_root_place(ctx, object)?
                    }
                    Some(ctx) if let Some(temporary) = self.unstored_temporary(object) => {
                        self.unstored_place(ctx, object, temporary)?
                    }
                    ctx => self.place_in(ctx, object)?,
                };
                let Some(ty) = used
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
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
                if write_back(node).is_some() =>
            {
                match ctx {
                    Some(ctx) => self.write_back_place(ctx, used),
                    None => self.refuse("access.write_back"),
                }
            }
            CheckedOp::Named { .. } if self.yields_destination(used, node) => {
                match (ctx, self.walrus_destinations.get(&node.id)) {
                    (Some(ctx), _) => self.walrus_place(ctx, (used, node)),
                    (None, Some(place)) => Ok(place.clone()),
                    (None, None) => self.refuse("place.Named"),
                }
            }
            CheckedOp::Variant {
                op: VariantOp::Project { index, .. } | VariantOp::Get { index, .. },
                ..
            } => {
                let Some(storage) = used.children.first() else {
                    return self.refuse("place.Variant");
                };
                let mut place = self.place_in(ctx, storage)?;
                let Some(ty) = node.place_ty.clone().or_else(|| node.ty.clone()) else {
                    return self.refuse("place.untyped");
                };
                place.project(Proj::Variant(index.clone()), ty);
                Ok(place)
            }
            CheckedOp::Index { .. } if node.op.selected_call().is_none() => {
                let [object, index] = used.children.as_slice() else {
                    return self.refuse("place.Index");
                };
                let mut ctx = ctx;
                let mut place = self.place_in(ctx.as_deref_mut(), object)?;
                let step = match (self.exact_element(object, index), ctx) {
                    (Some(element), _) => Proj::ConstIndex(element),
                    (None, Some(ctx)) => {
                        let index = self.index_operand(ctx, index)?;
                        self.index_step(index)?
                    }
                    (None, None) => return self.refuse("place.Index"),
                };
                let Some(ty) = node.place_ty.clone().or_else(|| node.ty.clone()) else {
                    return self.refuse("place.untyped");
                };
                place.project(step, ty);
                Ok(place)
            }
            op => self.refuse(&format!("place.{}", op_label(op))),
        }
    }

    /// The element of tuple `object` the integer literal `index` names.
    fn exact_element(&self, object: &HirExpr, index: &HirExpr) -> Option<usize> {
        let object = self.tables.expression(self.handled(object).node)?;
        let TyKind::Tuple(_) = object.ty.as_ref()?.kind() else {
            return None;
        };
        match &self.tables.expression(index.node)?.op {
            CheckedOp::Int(value) => usize::try_from(value.to_u64()?).ok(),
            _ => None,
        }
    }

    /// The value of `index`, a storage subscript's, at `Int`.
    fn index_operand(&mut self, ctx: &mut Context, index: &HirExpr) -> Result<Value, EmitError> {
        let Some(at) = self
            .tables
            .expression(self.handled(index).node)
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let value = self.value(ctx, index)?;
        self.materialize_at(ctx, value, &Ty::int(), &at)
    }

    /// Whether `object`, a member's object, is an owned expression
    /// temporary whose storage the member projects, as the lowering's
    /// `temporary_root_place` decides: a fresh temporary
    /// ([`fresh_temporary`]) or a parameter constant, under the uses over
    /// it, that is no reference result and no temporary the check
    /// materialized.
    pub fn temporary_root(&self, object: &HirExpr) -> bool {
        if self.tables.materialized_temporary(object.node).is_some() {
            return false;
        }
        let Ok((used, _)) = self.used(object, "place") else {
            return false;
        };
        self.tables.expression(used.node).is_some_and(|node| {
            write_back(node).is_none()
                && (fresh_temporary(node) || matches!(node.op, CheckedOp::ParamConstant { .. }))
                && node
                    .op
                    .selected_call()
                    .is_none_or(|contract| contract.reference_result.is_none())
        })
    }

    /// The root place of `object`, an owned expression temporary
    /// ([`Self::temporary_root`]), its value built into the storage
    /// holding it, as the lowering's `temporary_root_place` and `expr_c`
    /// hold it: a conditional expression whose result is not
    /// register-passable, and that no borrow is over, in its own result
    /// slot ([`Self::conditional_into_slot`]); a result its call returns
    /// through memory in its call-result slot ([`Self::result_storage`],
    /// [`Self::loaned_call_result`]); any other value in a hidden
    /// `$mat_r<N>` slot of its own, as upstream holds an expression
    /// temporary in an anonymous `lit.var.decl`.
    fn temporary_root_place(
        &mut self,
        ctx: &mut Context,
        object: &HirExpr,
    ) -> Result<MirPlace, EmitError> {
        let (used, _) = self.used(object, "place")?;
        let slot = if let Some(slot) = self.own_result_slot(ctx, object)? {
            slot
        } else {
            let value = self.value(ctx, used)?;
            match self.result_storage(ctx, used, value)? {
                Some(slot) => slot,
                None => match self.loaned_call_result(ctx, used, value)? {
                    Some(slot) => slot,
                    None => self.temporary_slot(ctx, used, value)?,
                },
            }
        };
        Ok(MirPlace::root(slot, self.slot_tys.get(&slot).cloned()))
    }

    /// The place of `object`, a member's object the check materialized as
    /// `temporary`, stored in its owner's slot and read whole there, as the
    /// lowering's `materialized_temporary_base_place` builds it: the view a
    /// call returns whose pointer field a chain dereferences
    /// (`make(xs).src[]`), or a temporary whose field a borrow outlives its
    /// expression with, held in upstream's anonymous `lit.var.decl`.
    pub fn unstored_place(
        &mut self,
        ctx: &mut Context,
        object: &HirExpr,
        temporary: MaterializedTemporary,
    ) -> Result<MirPlace, EmitError> {
        self.materialized_operand(ctx, object, temporary, None)?;
        match self.owner_slots.get(&temporary.owner).copied() {
            Some(slot) => self.hidden_place(slot),
            None => self.refuse("place.materialized"),
        }
    }

    /// The hidden `$mat_r<N>` slot `value`, temporary `expression`'s
    /// value, is bound to, not in place, as the lowering's
    /// `temporary_storage` binds a register value, typed as the value,
    /// else as the node.
    fn temporary_slot(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        value: Value,
    ) -> Result<VarId, EmitError> {
        let ty = self.value_tys.get(&value).cloned().or_else(|| {
            self.tables
                .expression(expression.node)
                .and_then(|node| node.ty.clone())
        });
        let (Some(ty), Some(reg)) = (ty, self.value_regs.get(&value).copied()) else {
            return self.refuse("expr.untyped");
        };
        self.hidden_slot(ctx, value, (&format!("{MATERIALIZED_SLOT}{reg}"), &ty))
    }

    /// The place name node `node` roots, as the lowering's
    /// `name_place_root` finds it: the place the `ref` binding it names
    /// aliases, reached through the binding, else its slot, typed as the
    /// walk typed it, else as HIR's place for the name, which the check
    /// gives a name it bound, else as the name reads.
    fn name_place(&mut self, node: &CheckedExpr) -> Result<MirPlace, EmitError> {
        let slot = self.local_slot(node)?;
        Ok(self.slot_place(slot, node))
    }

    /// The payload path of interior domain `interior` when given, its root
    /// slot pushed onto `roots`.
    fn interior_operand(
        &self,
        ctx: &Context,
        interior: Option<&MirInteriorOrigin>,
        roots: &mut Vec<Value>,
    ) -> Result<OptionalPath, EmitError> {
        let Some(interior) = interior else {
            return Ok(OptionalPath::Absent);
        };
        roots.push(self.slot(interior.root)?);
        self.payload_path(ctx, &interior.path)
            .map(OptionalPath::Some)
    }
}
