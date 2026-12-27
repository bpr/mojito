//! Places, the counterpart of upstream's `LValue`s: the storage a name or
//! a field chain over one designates, through the `ref` binding a name
//! aliases; the reference a place is reached through, its steps built before
//! the op using it; and the loans a `ref` binding or a copy establishes on
//! places.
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

use std::collections::HashMap;
use std::hash::BuildHasher;

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_checked::checked::{
    CheckedExpr, CheckedNodeId, CheckedOp, ImplicitOp, MaterializedTemporary, VariantOp,
};
use mojito_common::slot::VarId;
use mojito_common::token::{DUMMY_SPAN, SourceSpan};
use mojito_dialect::import::place_reference;
use mojito_dialect::kgen::memory::GepIndex;
use mojito_dialect::kgen::param::domain::{closed_type, declared_struct};
use mojito_dialect::kgen::types::GeneratorType;
use mojito_dialect::lit::origin::{OriginKey, PayloadSeg, import_origin, import_path};
use mojito_dialect::lit::types::OriginMutSlot;
use mojito_dialect::mojito::loan::{LoansAttr, LoansEstablishOp, OptionalPath, PayloadLoan};
use mojito_dialect::mojito::slot::{PayloadIntrinsic, PlaceAttr, StorageGetOp};
use mojito_dialect::place::{
    InteriorOrigin, Place, PlaceLoan, Proj, StoredHandle, place_handle_ty, place_holds_reference,
    place_value_ty, stored_handle,
};
use mojito_dialect::slots::MATERIALIZED_SLOT;
use mojito_dialect::types::import_type;
use mojito_dialect::value::{IntrinsicSubscript, Reg};
use mojito_hir::hir::HirExpr;
use mojito_types::ct::MLIR_VALUE_FIELD;
use mojito_types::origin::{Mutability, Origin, OriginSeg};
use mojito_types::types::{ParamDecl, Ty, TyKind};

use crate::call_defaults::declared_params;
use crate::conversions::fresh_temporary;
use crate::emitter::{EmitError, Emitter};
use crate::exprs::{Uses, op_label};
use crate::write_backs::write_back;

/// The slot a reference to operand `place`, built where the operand lies,
/// originates in: the `ref` binding the place is reached through, else its
/// root.
pub fn read_origin(place: &Place) -> VarId {
    place.through.unwrap_or(place.root)
}

/// The whole of slot `slot`, typed as `types` types it.
pub fn slot_root<S: BuildHasher>(types: &HashMap<VarId, TypeHandle, S>, slot: VarId) -> Place {
    Place::root(slot, types.get(&slot).copied())
}

impl Emitter<'_> {
    /// The place `expression` designates under the uses over it: a name's
    /// slot, or the place a `ref` binding of it aliases, reached through the
    /// binding; then a field step per member, typed as HIR's place types it,
    /// else as the check does.
    pub fn place(&mut self, ctx: &Context, expression: &HirExpr) -> Result<Place, EmitError> {
        self.place_in(Reach::Named(ctx), expression)
    }

    /// The place `expression` designates, as [`Self::place`] finds it,
    /// building the ops that reach it: a call's reference result, held in
    /// its hidden slot ([`Self::reference_result_place`]), is the base of the
    /// field steps below it, and so is the element a written-back subscript
    /// loads ([`Self::write_back_place`]).
    pub fn lvalue(&mut self, ctx: &mut Context, expression: &HirExpr) -> Result<Place, EmitError> {
        self.place_in(Reach::Built(ctx), expression)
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
    /// temporary the check materialized, whether its slot holds it yet or not:
    /// a place no name reaches.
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

    /// The node `expression` computes under the uses over it, and the
    /// capability the outermost borrow over it lends it with, if one does: a
    /// call's reference result is its read ([`ImplicitOp::ReadReference`]), a
    /// `rebind` is itself ([`ImplicitOp::Rebind`]), and a temporary the check
    /// materialized whose owner's slot holds it is its
    /// [`ImplicitOp::MaterializeTemporary`]. Any other materialized temporary
    /// and any other implicit operation are refused, each under `prefix`.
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
        place: &Place,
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
        loans: &[PlaceLoan],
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
        loans: &[PlaceLoan],
        (site, origin): (&SourceSpan, VarId),
        dest_interior: Option<&InteriorOrigin>,
    ) -> Result<(), EmitError> {
        let marker = self.fresh(site, Some(origin));
        let (mut places, mut roots, mut steps, mut payloads) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for loan in loans {
            let (place, attr, place_steps) = self.place_operand(ctx, &loan.place)?;
            places.push(place);
            steps.extend(place_steps);
            let interior = self.interior_operand(loan.interior.as_ref(), &mut roots)?;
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
            dest_interior: self.interior_operand(dest_interior, &mut roots)?,
        };
        let ty = closed_type(ctx, &Ty::none());
        let reference = self.slot(reference)?;
        let op = LoansEstablishOp::new(ctx, reference, places, roots, attr, ty);
        self.define_after_steps(ctx, steps, op.get_operation(), &[marker]);
        Ok(())
    }

    /// The `mojito.loans_establish` of `loans`, copied from another slot's,
    /// on slot `reference`, recorded as `reference`'s own, its marker
    /// unspanned and originating in the first loan's root. Nothing when
    /// `loans` is empty.
    pub fn establish_copied_loans(
        &mut self,
        ctx: &mut Context,
        reference: VarId,
        loans: Vec<PlaceLoan>,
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

    /// The checked origin `origin` as the dialects hold it.
    pub fn imported_origin(&self, ctx: &Context, origin: &Origin) -> Result<OriginKey, EmitError> {
        import_origin(ctx, origin).map_err(|error| self.failed(&error))
    }

    /// The payload segments of origin path `path`.
    pub fn payload_path(
        &self,
        ctx: &Context,
        path: &[OriginSeg],
    ) -> Result<Vec<PayloadSeg>, EmitError> {
        import_path(ctx, path).map_err(|error| self.failed(&error))
    }

    /// The element that storage subscript `node`, which `expression`
    /// evaluates, reads: a pack's element is loaded from its place, and any
    /// other storage's is a `mojito.storage_get` of the storage's value.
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
        let Some(intrinsic) = object_ty.and_then(IntrinsicSubscript::of) else {
            return self.refuse("expr.Index");
        };
        if intrinsic == IntrinsicSubscript::VariadicStorage {
            let place = self.lvalue(ctx, expression)?;
            let ty = match place.ty {
                Some(ty) => ty,
                None => self.imported(ctx, &ty)?,
            };
            let loaded = self.fresh(&location, Some(place.root));
            self.interior_invalidations(ctx, expression)?;
            let value = self.load_place_as(ctx, &place, ty, loaded)?;
            self.value_tys.insert(value, ty);
            if !uses.copy {
                return Ok(value);
            }
            return self.copy_read(ctx, value, ty, (&location, Some(place.root)));
        }
        let base = self.value(ctx, object)?;
        let at = self.index_operand(ctx, index)?;
        let dest = self.fresh(&location, None);
        self.interior_invalidations(ctx, index)?;
        self.interior_invalidations(ctx, expression)?;
        let handle = self.imported(ctx, &ty)?;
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
    pub fn slot_place(
        &mut self,
        ctx: &Context,
        slot: VarId,
        node: &CheckedExpr,
    ) -> Result<Place, EmitError> {
        if let Some(loan) = self.aliases.get(&slot) {
            let mut place = loan.place.clone();
            place.through = Some(slot);
            return Ok(place);
        }
        if !self.slot_tys.contains_key(&slot)
            && let Some(ty) = node
                .binding
                .and_then(|_| node.place_ty.clone())
                .or_else(|| node.ty.clone())
        {
            let ty = self.imported(ctx, &ty)?;
            self.slot_tys.insert(slot, ty);
        }
        Ok(self.slot_root(slot))
    }

    /// The type `value` was typed as it was built, else the type of the
    /// expression `node` it is the value of; `None` for an untyped one.
    pub fn value_or_node_ty(
        &self,
        ctx: &Context,
        value: Value,
        node: CheckedNodeId,
    ) -> Result<Option<TypeHandle>, EmitError> {
        match self.value_tys.get(&value) {
            Some(ty) => Ok(Some(*ty)),
            None => self.node_ty(ctx, node),
        }
    }

    /// The type of expression `node`; `None` for an untyped one, or for an
    /// overload set, which has no type.
    pub fn node_ty(
        &self,
        ctx: &Context,
        node: CheckedNodeId,
    ) -> Result<Option<TypeHandle>, EmitError> {
        self.tables
            .expression(node)
            .and_then(|node| node.ty.as_ref())
            .filter(|ty| !matches!(ty.kind(), TyKind::Overload(_)))
            .map(|ty| self.imported(ctx, ty))
            .transpose()
    }

    /// The dialect's type of `ty`.
    pub fn imported(&self, ctx: &Context, ty: &Ty) -> Result<TypeHandle, EmitError> {
        import_type(ctx, ty).map_err(|error| self.failed(&error))
    }

    /// The dialect's type of `ty`, when there is one.
    pub fn imported_option(
        &self,
        ctx: &Context,
        ty: Option<&Ty>,
    ) -> Result<Option<TypeHandle>, EmitError> {
        ty.map(|ty| self.imported(ctx, ty)).transpose()
    }

    /// The parameters `decls` declare, as the input list of a generator.
    pub fn imported_params(
        &self,
        ctx: &Context,
        decls: &[ParamDecl],
    ) -> Result<GeneratorType, EmitError> {
        declared_params(ctx, decls).map_err(|error| self.failed(&error))
    }

    /// The type `typed` when there is one, else the dialect's type of `ty`.
    pub fn or_imported(
        &self,
        ctx: &Context,
        typed: Option<TypeHandle>,
        ty: Option<&Ty>,
    ) -> Result<Option<TypeHandle>, EmitError> {
        match typed {
            Some(typed) => Ok(Some(typed)),
            None => self.imported_option(ctx, ty),
        }
    }

    /// The type of slot `slot` as the walk has typed it, else the error type.
    pub fn slot_ty(&self, ctx: &Context, slot: VarId) -> TypeHandle {
        self.slot_tys
            .get(&slot)
            .copied()
            .unwrap_or_else(|| closed_type(ctx, &Ty::error()))
    }

    /// Whether a value of type `ty` is passed in a register
    /// ([`TypeDeclInfo::register_passable`](mojito_dialect::lit::type_decl_info::TypeDeclInfo::register_passable)).
    pub fn register_passable(&self, ctx: &Context, ty: TypeHandle) -> Result<bool, EmitError> {
        self.types
            .register_passable(ctx, ty)
            .map_err(|error| self.failed(&error))
    }

    /// The lifecycle member `member` of the struct `ty` names, `None` for a
    /// struct without one or any other type.
    pub fn struct_member(&self, ctx: &Context, ty: TypeHandle, member: &str) -> Option<&str> {
        let declared = declared_struct(ctx, ty)?;
        self.declarations.lifecycle_member(&declared.symbol, member)
    }

    /// The whole of slot `slot`, typed as the walk has typed it.
    pub fn slot_root(&self, slot: VarId) -> Place {
        slot_root(&self.slot_tys, slot)
    }

    /// Whether `place` designates a `ref` binding's own slot
    /// ([`place_holds_reference`]).
    pub fn holds_reference(&self, ctx: &Context, place: &Place) -> bool {
        place_holds_reference(ctx, place, self.ref_bindings.contains(&place.root))
    }

    /// The type of the value an operand at `place` passes
    /// ([`place_value_ty`]).
    pub fn place_value_ty(&self, ctx: &Context, place: &Place) -> Option<TypeHandle> {
        place_value_ty(ctx, place, self.ref_bindings.contains(&place.root))
    }

    /// The type of the reference `place` lends at `requested`
    /// ([`place_handle_ty`]); `binds_root` says whether its root is a `ref`
    /// binding. `None` for an untyped place.
    pub fn handle_ty(
        &self,
        ctx: &Context,
        place: &Place,
        binds_root: bool,
        requested: Option<&Mutability>,
    ) -> Result<Option<TypeHandle>, EmitError> {
        let requested = requested
            .map(|mutability| self.mutability(ctx, mutability))
            .transpose()?;
        Ok(place_handle_ty(ctx, place, binds_root, requested))
    }

    /// How `place` lends the reference it holds as mutable as `wanted`
    /// ([`stored_handle`]), and the type of the handle lent.
    pub fn stored_handle(
        &self,
        ctx: &Context,
        place: &Place,
        binds_root: bool,
        wanted: &Mutability,
    ) -> Result<Option<(Place, TypeHandle)>, EmitError> {
        let wanted = self.mutability(ctx, wanted)?;
        Ok(stored_handle(ctx, place, binds_root, wanted)
            .map(|StoredHandle { place, handle }| (place, handle)))
    }

    /// The place `expression` designates, the ops reaching a call's
    /// reference result or an owned expression temporary built into `ctx`
    /// when given, else refused as `place.reference_result` or by the
    /// temporary's label.
    fn place_in(&mut self, mut reach: Reach<'_>, expression: &HirExpr) -> Result<Place, EmitError> {
        let (used, borrow) = self.used(expression, "place")?;
        let Some(node) = self.tables.expression(used.node) else {
            return self.refuse("expr.unchecked");
        };
        match &node.op {
            CheckedOp::Identifier(..) => self.name_place(reach.ctx(), node),
            CheckedOp::Implicit {
                op: ImplicitOp::Rebind { dest, .. },
                ..
            } => match used.children.first() {
                Some(operand) => {
                    let dest = self.imported(reach.ctx(), dest)?;
                    Ok(self.place_in(reach, operand)?.rebound(dest))
                }
                None => self.refuse("place.rebind"),
            },
            CheckedOp::Implicit {
                op: ImplicitOp::ReadReference { .. },
                ..
            } => match reach {
                Reach::Built(ctx) => {
                    self.reference_result_place(ctx, used, (false, borrow == Some(true)))
                }
                Reach::Named(_) => self.refuse("place.reference_result"),
            },
            CheckedOp::Implicit {
                op: ImplicitOp::MaterializeTemporary(temporary),
                ..
            } => {
                let Some(slot) = self.owner_slots.get(&temporary.owner).copied() else {
                    return self.refuse("place.materialized");
                };
                Ok(self.slot_root(slot))
            }
            // A transfer whose place is projected takes nothing out of it,
            // and uses all of it.
            CheckedOp::Transfer { .. }
                if let Some(operand) = used.children.first()
                    && self.names_place(operand) =>
            {
                match reach {
                    Reach::Built(ctx) => {
                        let place = self.place_in(Reach::Built(&mut *ctx), operand)?;
                        self.use_place(ctx, &place, &node.location())?;
                        Ok(place)
                    }
                    Reach::Named(_) => self.place_in(reach, operand),
                }
            }
            CheckedOp::Member { field, .. } => {
                let Some(object) = used.children.first() else {
                    return self.refuse("place.Member");
                };
                if field == MLIR_VALUE_FIELD && self.pointer_valued(object) {
                    return self.refuse("place.pointer_value");
                }
                let mut place = match &mut reach {
                    Reach::Built(ctx) if self.temporary_root(object) => {
                        self.temporary_root_place(ctx, object)?
                    }
                    Reach::Built(ctx) if let Some(temporary) = self.unstored_temporary(object) => {
                        self.unstored_place(ctx, object, temporary)?
                    }
                    reach => self.place_in(reach.reborrow(), object)?,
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
                place.project(Proj::Field(field.clone()), self.imported(reach.ctx(), &ty)?);
                Ok(place)
            }
            CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
                if write_back(node).is_some() =>
            {
                match reach {
                    Reach::Built(ctx) => self.write_back_place(ctx, used),
                    Reach::Named(_) => self.refuse("access.write_back"),
                }
            }
            CheckedOp::Named { .. } if self.yields_destination(used, node) => {
                match (reach, self.walrus_destinations.get(&node.id)) {
                    (Reach::Built(ctx), _) => self.walrus_place(ctx, (used, node)),
                    (Reach::Named(_), Some(place)) => Ok(place.clone()),
                    (Reach::Named(_), None) => self.refuse("place.Named"),
                }
            }
            CheckedOp::Variant {
                op: VariantOp::Project { index, .. } | VariantOp::Get { index, .. },
                ..
            } => {
                let Some(storage) = used.children.first() else {
                    return self.refuse("place.Variant");
                };
                let mut place = self.place_in(reach.reborrow(), storage)?;
                let Some(ty) = node.place_ty.clone().or_else(|| node.ty.clone()) else {
                    return self.refuse("place.untyped");
                };
                let step = Proj::Variant(
                    GepIndex::import(reach.ctx(), index).map_err(|error| self.failed(&error))?,
                );
                place.project(step, self.imported(reach.ctx(), &ty)?);
                Ok(place)
            }
            CheckedOp::Index { .. } if node.op.selected_call().is_none() => {
                let [object, index] = used.children.as_slice() else {
                    return self.refuse("place.Index");
                };
                let mut place = self.place_in(reach.reborrow(), object)?;
                let step = match (self.exact_element(object, index), &mut reach) {
                    (Some(element), _) => Proj::ConstIndex(element),
                    (None, Reach::Built(ctx)) => {
                        let index = self.index_operand(ctx, index)?;
                        self.index_step(index)?
                    }
                    (None, Reach::Named(_)) => return self.refuse("place.Index"),
                };
                let Some(ty) = node.place_ty.clone().or_else(|| node.ty.clone()) else {
                    return self.refuse("place.untyped");
                };
                place.project(step, self.imported(reach.ctx(), &ty)?);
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
        self.materialize_at(ctx, value, closed_type(ctx, &Ty::int()), &at)
    }

    /// Whether `object`, a member's object, is an owned expression temporary
    /// whose storage the member projects: a fresh temporary
    /// ([`fresh_temporary`]) or a parameter constant, under the uses over it,
    /// that is no reference result and no temporary the check materialized.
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
    /// ([`Self::temporary_root`]), its value built into the storage holding
    /// it: a conditional expression whose result is not register-passable, and
    /// that no borrow is over, in its own result slot
    /// ([`Self::conditional_into_slot`]); a result its call returns through
    /// memory in its call-result slot ([`Self::result_storage`],
    /// [`Self::loaned_call_result`]); any other value in a hidden `$mat_r<N>`
    /// slot of its own, as upstream holds an expression temporary in an
    /// anonymous `lit.var.decl`.
    fn temporary_root_place(
        &mut self,
        ctx: &mut Context,
        object: &HirExpr,
    ) -> Result<Place, EmitError> {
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
        Ok(self.slot_root(slot))
    }

    /// The place of `object`, a member's object the check materialized as
    /// `temporary`, stored in its owner's slot and read whole there: the view
    /// a call returns whose pointer field a chain dereferences
    /// (`make(xs).src[]`), or a temporary whose field a borrow outlives its
    /// expression with, held in upstream's anonymous `lit.var.decl`.
    pub fn unstored_place(
        &mut self,
        ctx: &mut Context,
        object: &HirExpr,
        temporary: MaterializedTemporary,
    ) -> Result<Place, EmitError> {
        let (slot, _) = self.stored_temporary(ctx, object, temporary)?;
        self.hidden_place(ctx, slot)
    }

    /// The hidden `$mat_r<N>` slot `value`, temporary `expression`'s value, is
    /// bound to, not in place, typed as the value, else as the node.
    fn temporary_slot(
        &mut self,
        ctx: &mut Context,
        expression: &HirExpr,
        value: Value,
    ) -> Result<VarId, EmitError> {
        let ty = self.value_or_node_ty(ctx, value, expression.node)?;
        let (Some(ty), Some(reg)) = (ty, self.value_regs.get(&value).copied()) else {
            return self.refuse("expr.untyped");
        };
        self.hidden_slot(ctx, value, (&format!("{MATERIALIZED_SLOT}{reg}"), ty))
    }

    /// The place name node `node` roots: the place the `ref` binding it names
    /// aliases, reached through the binding, else its slot, typed as the walk
    /// typed it, else as HIR's place for the name, which the check gives a
    /// name it bound, else as the name reads.
    fn name_place(&mut self, ctx: &Context, node: &CheckedExpr) -> Result<Place, EmitError> {
        let slot = self.local_slot(node)?;
        self.slot_place(ctx, slot, node)
    }

    /// The payload path of interior domain `interior` when given, its root
    /// slot pushed onto `roots`.
    fn interior_operand(
        &self,
        interior: Option<&InteriorOrigin>,
        roots: &mut Vec<Value>,
    ) -> Result<OptionalPath, EmitError> {
        let Some(interior) = interior else {
            return Ok(OptionalPath::Absent);
        };
        roots.push(self.slot(interior.root)?);
        Ok(OptionalPath::Some(interior.path.clone()))
    }

    /// The origin mutability `mutability` is.
    fn mutability(
        &self,
        ctx: &Context,
        mutability: &Mutability,
    ) -> Result<OriginMutSlot, EmitError> {
        OriginMutSlot::import(ctx, mutability).map_err(|error| self.failed(&error))
    }
}

/// How a place is found: by its names alone, or with the ops reaching it
/// built.
enum Reach<'c> {
    Named(&'c Context),
    Built(&'c mut Context),
}

impl Reach<'_> {
    const fn ctx(&self) -> &Context {
        match self {
            Self::Named(ctx) => ctx,
            Self::Built(ctx) => ctx,
        }
    }

    const fn reborrow(&mut self) -> Reach<'_> {
        match self {
            Self::Named(ctx) => Reach::Named(ctx),
            Self::Built(ctx) => Reach::Built(ctx),
        }
    }
}
