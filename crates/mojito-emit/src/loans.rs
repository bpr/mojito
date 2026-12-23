//! The loans a value carries into the storage it is held in, the
//! counterpart of the MIR lowering's loan facts (`facts.rs`), as upstream
//! keeps an origin's memory live while a value whose type names it is: a
//! slot's read, the loans its value holds; a conversion's, the place it
//! borrows; a construction's, the storage its result type's origins name;
//! a view result's, the places its arguments lend it; an origin-bearing
//! pointer's, the place its origin names; and any other call's, its
//! arguments'. A call's transfers of its arguments' loans into a
//! destination extend the loans its destination's root holds
//! ([`Emitter::install_call_transfers`]). The rules that read only the
//! owner-to-slot and slot-type tables are shared with the lowering
//! ([`mojito_ir::origin_loans`]).

use mojito_ast::ast::InfixOp;
use pliron::context::Context;

use mojito_checked::checked::{
    AddressOp, CheckedCallArgumentSource, CheckedExpr, CheckedNodeId, CheckedOp,
    CheckedTransferDest, ConversionSource, ImplicitOp, ValueCategory, VariantOp,
};
use mojito_hir::hir::{HirExpr, VarId};
use mojito_ir::origin_loans::{
    borrowed_ref_arguments, construction_origin_places, field_interior, is_construction,
    place_fields, pointer_origin_loans, pointer_place_loan, source_within, transfer_destination,
    transferred_loans, view_type_interior_loans,
};
use mojito_ir::type_facts::carries_references;
use mojito_ir::{MirInteriorOrigin, MirLoan, MirPlace};
use mojito_types::origin::{Origin, OriginSeg, OwnerId};
use mojito_types::types::Ty;

use crate::calls::child;
use crate::emitter::{EmitError, Emitter};
use crate::exprs::callable_value;

/// The roots of a call's transfer destinations: its receiver's, and each
/// argument's by position, as the places the lowering's operand builders
/// return root them. A root no transfer reaches stays `None`.
#[derive(Default)]
pub struct TransferRoots {
    receiver: Option<VarId>,
    arguments: Vec<Option<VarId>>,
}

/// What a call is called on: a method call's receiver operand, or the
/// root of the place a called value is read from.
#[derive(Clone, Copy)]
pub enum CalledOn<'e> {
    Operand(&'e HirExpr),
    Root(VarId),
}

impl Emitter<'_> {
    /// The loans the value of `expression` carries into the slot it is
    /// stored in, as the lowering's `aggregate_borrows` finds them of the
    /// leaves the emitter builds, under the uses, temporaries, and
    /// assertions over it: a literal, a parameter constant, a literal's
    /// materialization, a truthiness test, a built-in operator, a function
    /// read as a value, an inline op, and any other
    /// implicit operation that is not a use carry none; a slot's read, the
    /// loans its value holds, unless it is the referent read through a
    /// reference of a type holding no reference of its own; a transfer,
    /// its operand's; a field read, its object's when its type can hold a
    /// reference; a conditional expression or a value-returning `and`/`or`
    /// whose type can, both arms'; a call's, its result's
    /// ([`Self::call_loans`]), an invoked value's those of the pointer its
    /// contract returns; a subscript's, its view's
    /// ([`Self::subscript_loans`]); an `@implicit` conversion, the loans
    /// recorded for it, else a view constructor's loan of the place it
    /// borrows, else its source's; and a materialized temporary, a loan of
    /// its owner's slot, else its operand's. A borrow is refused.
    pub fn aggregate_borrows(&mut self, expression: &HirExpr) -> Result<Vec<MirLoan>, EmitError> {
        if let Some((conversion, source)) = self.converted(expression) {
            if let Some(loans) = self
                .conversion_view_loans
                .get(&self.handled(expression).node)
            {
                return Ok(loans.clone());
            }
            return match conversion.source {
                ConversionSource::Borrow { mutable } => self.view_loans(source, mutable),
                _ => self.aggregate_borrows(source),
            };
        }
        if let Some(temporary) = self.tables.materialized_temporary(expression.node)
            && let Some(slot) = self.owner_slots.get(&temporary.owner).copied()
        {
            return Ok(vec![MirLoan {
                place: MirPlace::root(slot, self.slot_tys.get(&slot).cloned()),
                mutable: temporary.mutable,
                interior: None,
                shared: false,
                setup: false,
            }]);
        }
        let (used, borrow) = self.lent(expression)?;
        let Some(node) = self.tables.expression(used.node) else {
            return self.refuse("expr.unchecked");
        };
        if borrow.is_some() {
            return self.refuse("bind.aggregate_borrow");
        }
        let holds_references = node.ty.as_ref().is_some_and(carries_references);
        match &node.op {
            CheckedOp::Bool(_)
            | CheckedOp::Int(_)
            | CheckedOp::Float(_)
            | CheckedOp::Str(_)
            | CheckedOp::None
            | CheckedOp::EmptySubscript
            | CheckedOp::IsRunInComptimeInterpreter
            | CheckedOp::ParamConstant { .. }
            | CheckedOp::Implicit { .. }
            | CheckedOp::Comprehension { .. }
            | CheckedOp::Prefix(..) => Ok(Vec::new()),
            CheckedOp::Infix(..) | CheckedOp::IfExpr { .. } => {
                let arms = match &node.op {
                    CheckedOp::Infix(InfixOp::And | InfixOp::Or, ..) => &used.children[..],
                    CheckedOp::IfExpr { .. } => used.children.get(1..).unwrap_or_default(),
                    _ => &[],
                };
                if !holds_references {
                    return Ok(Vec::new());
                }
                let mut loans = Vec::new();
                for arm in arms {
                    loans.extend(self.aggregate_borrows(arm)?);
                }
                Ok(loans)
            }
            CheckedOp::Lambda { def }
                if self
                    .tables
                    .statement(*def)
                    .and_then(|statement| self.closure(statement.binding))
                    .is_some_and(|info| info.storage.is_none()) =>
            {
                Ok(Vec::new())
            }
            CheckedOp::Identifier(name, _)
                if self.function_name(node, name).is_some()
                    || self
                        .closure(node.binding)
                        .is_some_and(|info| info.storage.is_none()) =>
            {
                Ok(Vec::new())
            }
            CheckedOp::Member { .. } | CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
                if callable_value(node).is_some() =>
            {
                Ok(Vec::new())
            }
            CheckedOp::Mlir { .. } => Ok(Vec::new()),
            CheckedOp::Address {
                op: AddressOp::MvalueAsLitRef { mutable },
                ..
            } => self.place_address_loans(used, node, *mutable),
            CheckedOp::Variant {
                op: VariantOp::Make { .. } | VariantOp::MakeInitWith { .. },
                ..
            } => {
                let mut loans = Vec::new();
                if holds_references {
                    for operand in &used.children {
                        loans.extend(self.aggregate_borrows(operand)?);
                    }
                }
                Ok(loans)
            }
            CheckedOp::Address { .. } | CheckedOp::Variant { .. } | CheckedOp::Named { .. } => {
                Ok(Vec::new())
            }
            CheckedOp::Call { .. } => self.call_loans(used, node),
            op if op.is_method_call() => self.method_loans(used, node),
            CheckedOp::Invoke { .. } => Ok(self.contract_pointer_loans(node).unwrap_or_default()),
            CheckedOp::Index { object, .. } | CheckedOp::MultiIndex { object, .. } => {
                match child(used, *object) {
                    Some(object) => self.subscript_loans(node, object),
                    None => self.refuse("bind.aggregate_borrow"),
                }
            }
            CheckedOp::Identifier(..) => {
                let slot = self.local_slot(node)?;
                let through =
                    self.aliases.contains_key(&slot) || self.runtime_aliases.contains(&slot);
                Ok(self
                    .aggregate_loans
                    .get(&slot)
                    .filter(|_| !through || holds_references)
                    .cloned()
                    .unwrap_or_default())
            }
            CheckedOp::Transfer { .. } | CheckedOp::Member { .. } => match used.children.first() {
                Some(operand)
                    if holds_references || matches!(node.op, CheckedOp::Transfer { .. }) =>
                {
                    self.aggregate_borrows(operand)
                }
                Some(_) => Ok(Vec::new()),
                None => self.refuse("bind.aggregate_borrow"),
            },
            _ => self.refuse("bind.aggregate_borrow"),
        }
    }

    /// The loans the result of subscript `node` on `object` carries, as
    /// the subscript arm of the lowering's `aggregate_borrows` finds them:
    /// a view's (`l[1:3]`, `s[byte=0:1]`), its receiver's loans, else the
    /// interior loans its type names below the place the receiver is, else
    /// a whole loan of that place; any other subscript's, none.
    pub fn subscript_loans(
        &mut self,
        node: &CheckedExpr,
        object: &HirExpr,
    ) -> Result<Vec<MirLoan>, EmitError> {
        if node
            .op
            .callee()
            .is_none_or(|callee| callee.view_result.is_none())
        {
            return Ok(Vec::new());
        }
        let loans = self.aggregate_borrows(object)?;
        if !loans.is_empty() || !self.names_place(object) {
            return Ok(loans);
        }
        let place = self.place(object)?;
        let Some(ty) = node.ty.as_ref() else {
            return self.refuse("expr.untyped");
        };
        let interiors = view_type_interior_loans(
            (&mut self.owner_slots, &self.slot_tys),
            ty,
            Some(place.root),
        );
        if !interiors.is_empty() {
            return Ok(interiors);
        }
        Ok(vec![MirLoan {
            place,
            mutable: false,
            interior: None,
            shared: false,
            setup: false,
        }])
    }

    /// The loans the result of call `node`, which `expression` evaluates,
    /// carries, as the call arm of the lowering's `aggregate_borrows`
    /// finds them: a construction's, those of the storage its result
    /// type's origins name ([`Self::construction_loans`]); a view's, its
    /// arguments' loans, else the places its arguments lend it
    /// ([`Self::view_result_loans`]); an origin-bearing pointer's, the
    /// places its origin names; and any other call's, none when its type
    /// carries no reference, else its arguments'. Each arm that finds none
    /// gives way to the next.
    pub fn call_loans(
        &mut self,
        expression: &HirExpr,
        node: &CheckedExpr,
    ) -> Result<Vec<MirLoan>, EmitError> {
        let Some(ty) = node.ty.as_ref() else {
            return self.refuse("expr.untyped");
        };
        if is_construction(&node.op)
            && let Some(loans) = self.construction_loans(expression, node, ty)?
        {
            return Ok(loans);
        }
        if node
            .op
            .callee()
            .is_some_and(|callee| callee.view_result.is_some())
        {
            let loans = self.view_result_loans(expression, node, ty)?;
            if !loans.is_empty() {
                return Ok(loans);
            }
        }
        if let Some(reference) = ty.pointer_lit_ref()
            && let Some(mutable) = reference.mutability.known()
            && let Some(loans) = pointer_origin_loans(
                (&mut self.owner_slots, &self.slot_tys),
                &reference.origin,
                mutable,
            )
            && !loans.is_empty()
        {
            return Ok(loans);
        }
        if !carries_references(ty) {
            return Ok(Vec::new());
        }
        let mut loans = Vec::new();
        for argument in positional_then_keyword(expression, node) {
            loans.extend(self.aggregate_borrows(argument)?);
        }
        Ok(loans)
    }

    /// The roots of the destinations call `node`'s transfers name: the
    /// root of what it is called on, `receiver`, or of its positional
    /// argument among `args`, under the uses over it, `None` for a default
    /// the call fills. A destination without a place of its own, such as
    /// one reached through a call's reference result or a filled default,
    /// is refused as `call.transfer_destination`.
    pub fn transfer_roots(
        &mut self,
        expression: &HirExpr,
        node: &CheckedExpr,
        receiver: Option<CalledOn<'_>>,
        args: &[Option<CheckedNodeId>],
    ) -> Result<TransferRoots, EmitError> {
        let mut roots = TransferRoots {
            receiver: None,
            arguments: vec![None; args.len()],
        };
        for transfer in &node.call_transfers {
            let (operand, root) = match transfer.dest {
                CheckedTransferDest::Receiver => match receiver {
                    Some(CalledOn::Root(root)) => {
                        roots.receiver = Some(root);
                        continue;
                    }
                    Some(CalledOn::Operand(receiver)) => (Some(receiver), &mut roots.receiver),
                    None => (None, &mut roots.receiver),
                },
                CheckedTransferDest::Argument(index) if index < args.len() => (
                    args[index].and_then(|argument| child(expression, argument)),
                    &mut roots.arguments[index],
                ),
                CheckedTransferDest::Argument(_) | CheckedTransferDest::Owner(_) => continue,
            };
            let Some(operand) = operand else {
                return self.refuse("call.transfer_destination");
            };
            match self.place(operand) {
                Ok(place) => *root = Some(place.root),
                Err(_) => return self.refuse("call.transfer_destination"),
            }
        }
        Ok(roots)
    }

    /// The loans call `node`'s transfers move into their destinations at
    /// `roots`, as the lowering's `install_call_transfers` installs them:
    /// each a `mojito.loans_establish` on the destination's root
    /// ([`transfer_destination`]) of the loans its domain, the root whole
    /// or the interior path below it, held with the ones the transfer adds
    /// ([`transferred_loans`]), its marker at the call and originating in
    /// that root. A transfer adding no loan installs nothing.
    pub fn install_call_transfers(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        roots: &TransferRoots,
    ) -> Result<(), EmitError> {
        let site = node.location();
        for transfer in &node.call_transfers {
            let Some(root) = transfer_destination(
                transfer.dest,
                (roots.receiver, &roots.arguments),
                &self.owner_slots,
                self.cfg.n_params,
            ) else {
                continue;
            };
            let domain = (!transfer.dest_path.is_empty()).then(|| MirInteriorOrigin {
                root,
                path: transfer.dest_path.clone(),
            });
            let held = match &domain {
                Some(domain) => self
                    .transfer_domain_loans
                    .get(&(root, domain.path.clone()))
                    .cloned(),
                None => self.aggregate_loans.get(&root).cloned(),
            };
            let Some(loans) = transferred_loans(
                (&mut self.owner_slots, &self.slot_tys),
                transfer,
                held.unwrap_or_default(),
            ) else {
                continue;
            };
            match &domain {
                Some(domain) => self
                    .transfer_domain_loans
                    .insert((root, domain.path.clone()), loans.clone()),
                None => self.aggregate_loans.insert(root, loans.clone()),
            };
            self.establish_loans_into(ctx, root, &loans, (&site, root), domain.as_ref())?;
        }
        Ok(())
    }

    /// The loans the address of a place, built by
    /// `__get_mvalue_as_litref(place)`, carries, as the lowering's
    /// `place_address_loans` finds them: the place's, or the interior its
    /// reference's origin names, and the owners a union origin adds.
    fn place_address_loans(
        &mut self,
        expression: &HirExpr,
        node: &CheckedExpr,
        mutable: bool,
    ) -> Result<Vec<MirLoan>, EmitError> {
        let Some(source) = expression.children.first() else {
            return self.refuse("bind.aggregate_borrow");
        };
        let place = self.place(source)?;
        let reference = node
            .ty
            .as_ref()
            .and_then(|ty| ty.kind().pointer_or_lit_ref());
        if let Some(reference) = &reference
            && let Origin::Place(origin) = reference.origin.uncast()
            && matches!(origin.path.last(), Some(OriginSeg::Subtree))
        {
            return Ok(pointer_place_loan(
                (&mut self.owner_slots, &self.slot_tys),
                origin,
                mutable,
                Some(place),
                true,
            ));
        }
        let root = place.root;
        let mut loans = vec![MirLoan {
            place,
            mutable,
            interior: None,
            shared: true,
            setup: false,
        }];
        if let Some(reference) = node.ty.as_ref().and_then(Ty::pointer_lit_ref)
            && matches!(reference.origin.uncast(), Origin::Union(_))
        {
            loans.extend(
                pointer_origin_loans(
                    (&mut self.owner_slots, &self.slot_tys),
                    &reference.origin,
                    mutable,
                )
                .into_iter()
                .flatten()
                .filter(|loan| loan.place.root != root),
            );
        }
        Ok(loans)
    }

    /// The loans of the places the origin of the pointer call `node`'s
    /// contract returns names; `None` for any other result.
    fn contract_pointer_loans(&mut self, node: &CheckedExpr) -> Option<Vec<MirLoan>> {
        let reference = node.op.selected_call()?.result_ty.pointer_lit_ref()?;
        let mutable = reference.mutability.known()?;
        pointer_origin_loans(
            (&mut self.owner_slots, &self.slot_tys),
            &reference.origin,
            mutable,
        )
    }

    /// The loans the result of method call `node`, which `expression`
    /// evaluates, carries, as the method arm of the lowering's
    /// `aggregate_borrows` finds them: a value of its receiver's own type,
    /// the loans its receiver's value holds; an origin-bearing pointer's,
    /// the places its origin names; a view's, its receiver's and each
    /// place argument's it lends ([`Self::lent_to_view`]); any other,
    /// none. A call binding `ref` arguments the check recorded lends what
    /// its result type's origins name, as a construction does
    /// ([`Self::construction_loans`]).
    fn method_loans(
        &mut self,
        expression: &HirExpr,
        node: &CheckedExpr,
    ) -> Result<Vec<MirLoan>, EmitError> {
        let (Some(object), Some((args, _))) = (
            self.method_receiver(expression, node),
            node.op.call_arguments(),
        ) else {
            return self.refuse("bind.aggregate_borrow");
        };
        if borrowed_ref_arguments(&node.op).is_some()
            && let Some(ty) = &node.ty
            && let Some(loans) = self.construction_loans(expression, node, ty)?
        {
            return Ok(loans);
        }
        let callee = node.op.callee();
        if callee.is_some_and(|callee| callee.receiver_value_result) {
            return self.aggregate_borrows(object);
        }
        if let Some(loans) = self.contract_pointer_loans(node) {
            return Ok(loans);
        }
        let Some(named) = callee.and_then(|callee| callee.view_result.clone()) else {
            if self.type_receiver(object).is_none()
                || !node.ty.as_ref().is_none_or(carries_references)
            {
                return Ok(Vec::new());
            }
            let mut loans = Vec::new();
            for argument in positional_then_keyword(expression, node) {
                loans.extend(self.aggregate_borrows(argument)?);
            }
            return Ok(loans);
        };
        let mut loans = self.lent_to_view(object, &named)?;
        for argument in ids_children(expression, args.iter().copied()) {
            let source = self
                .converted(argument)
                .map_or(argument, |(_, source)| source);
            if self.lends_to_view(source) {
                loans.extend(self.lent_to_view(source, &[])?);
            }
        }
        Ok(loans)
    }

    /// The loans `source`, the receiver of a view result or a place
    /// argument it lends, gives the view, as the lowering's
    /// `lent_to_view` finds them: its own loans, then, for a place, a loan
    /// of the place, unless it is a local `ref` binding's slot or a whole
    /// loan of it is already among them. An element of a subscripted
    /// container, and a view naming an owned interior (`named`), are
    /// refused.
    fn lent_to_view(
        &mut self,
        source: &HirExpr,
        named: &[String],
    ) -> Result<Vec<MirLoan>, EmitError> {
        let mut loans = self.aggregate_borrows(source)?;
        if self.crosses_subscript(source) {
            return self.refuse("bind.aggregate_borrow");
        }
        if !self.names_place(source) {
            return Ok(loans);
        }
        let place = self.place(source)?;
        if (self.runtime_aliases.contains(&place.root)
            && (place.root as usize) >= self.cfg.n_params)
            || loans.iter().any(|loan| {
                loan.place.root == place.root && loan.place.is_whole_root() && place.is_whole_root()
            })
        {
            return Ok(loans);
        }
        let (_, borrow) = self.used(source, "bind")?;
        let interior = field_interior(&place, named);
        loans.push(MirLoan {
            place,
            mutable: borrow == Some(true),
            interior,
            shared: false,
            setup: false,
        });
        Ok(loans)
    }

    /// Whether the place chain `expression` computes crosses a subscript.
    fn crosses_subscript(&self, expression: &HirExpr) -> bool {
        let Ok((computed, _)) = self.lent(expression) else {
            return false;
        };
        match self.tables.expression(computed.node).map(|node| &node.op) {
            Some(CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }) => true,
            Some(CheckedOp::Member { .. }) => computed
                .children
                .first()
                .is_some_and(|object| self.crosses_subscript(object)),
            _ => false,
        }
    }

    /// The node `expression` computes under the uses, temporaries,
    /// reference reads, and assertions over it, as the lowering's
    /// `Node::new` handles it, and the capability the outermost borrow
    /// over it lends it with, if one does: a call's reference result is
    /// its call, whose loans are any call's.
    fn lent<'e>(&self, expression: &'e HirExpr) -> Result<(&'e HirExpr, Option<bool>), EmitError> {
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
                ImplicitOp::Borrow { mutable } => borrow = borrow.or(Some(*mutable)),
                ImplicitOp::Copy
                | ImplicitOp::Read { .. }
                | ImplicitOp::Retain
                | ImplicitOp::LoadNoCopy
                | ImplicitOp::Consume { .. }
                | ImplicitOp::MaterializeTemporary(_)
                | ImplicitOp::ReadReference { .. }
                | ImplicitOp::ParamAssert { .. } => {}
                _ => return Ok((expression, borrow)),
            }
            let Some(operand) = expression.children.first() else {
                return Ok((expression, borrow));
            };
            expression = operand;
        }
    }

    /// The loans construction `node`, which `expression` evaluates, typed
    /// `ty`, holds on the storage the origins its type names, as the
    /// lowering's `construction_origin_loans` finds them: a place an
    /// argument lends is loaned shared at that argument's place, reborrowed
    /// through it for a `_subtree` origin; a place no argument lends takes
    /// the loans a value moved into the result carries on it, else a
    /// keep-alive loan granting no access; an origin binder names the
    /// storage of the `ref` arguments bound to it. `None` when the type
    /// names no tracked storage.
    fn construction_loans(
        &mut self,
        expression: &HirExpr,
        node: &CheckedExpr,
        ty: &Ty,
    ) -> Result<Option<Vec<MirLoan>>, EmitError> {
        let Some((named, binders)) = construction_origin_places(ty) else {
            return Ok(None);
        };
        let result_mutable = ty
            .kind()
            .pointer_or_lit_ref()
            .and_then(|reference| reference.mutability.known());
        let recorded = borrowed_ref_arguments(&node.op).unwrap_or_default();
        let mut candidates: Vec<(&HirExpr, Option<bool>)> = Vec::new();
        for &(source, mutable) in recorded {
            if let Some(argument) = argument_at(expression, node, source) {
                candidates.push((argument, Some(mutable)));
            }
        }
        candidates.extend(
            keyword_then_positional(expression, node)
                .into_iter()
                .map(|argument| (argument, None)),
        );
        candidates.retain(|(argument, _)| self.category(argument) == Some(ValueCategory::Place));
        let mut lowered = Vec::new();
        for (argument, _) in &candidates {
            lowered.push(if self.field_path(argument) {
                Some(self.place(argument)?)
            } else {
                None
            });
        }
        let mut loans = Vec::new();
        let mut chosen_sources = Vec::new();
        let mut carried: Option<Vec<MirLoan>> = None;
        for (place, cast) in named {
            let Some(root) = self.owner_slots.get(&place.root).copied() else {
                continue;
            };
            let chosen = candidates
                .iter()
                .zip(&lowered)
                .position(|((argument, _), source)| match source {
                    Some(source) => {
                        source.root == root
                            && source_within(place_fields(source).as_deref(), &place.path)
                    }
                    None => self.subscript_root(argument) == Some(place.root),
                });
            chosen_sources.extend(chosen);
            let mutable = result_mutable
                .or(cast)
                .or_else(|| chosen.and_then(|index| candidates[index].1))
                .unwrap_or(false);
            let source = chosen
                .map(|index| self.lowered_place(candidates[index].0, &mut lowered[index]))
                .transpose()?;
            match source {
                Some(source)
                    if source.root == root
                        && !matches!(place.path.last(), Some(OriginSeg::Subtree)) =>
                {
                    loans.push(MirLoan {
                        place: source,
                        mutable,
                        interior: None,
                        shared: true,
                        setup: false,
                    });
                }
                Some(source) => loans.extend(pointer_place_loan(
                    (&mut self.owner_slots, &self.slot_tys),
                    &place,
                    mutable,
                    Some(source),
                    true,
                )),
                None => {
                    if carried.is_none() {
                        carried = Some(self.value_argument_loans(expression, node)?);
                    }
                    let from_values: Vec<MirLoan> = carried
                        .as_deref()
                        .unwrap_or_default()
                        .iter()
                        .filter(|loan| loan.place.root == root)
                        .cloned()
                        .collect();
                    if from_values.is_empty() {
                        loans.extend(
                            pointer_place_loan(
                                (&mut self.owner_slots, &self.slot_tys),
                                &place,
                                mutable,
                                None,
                                true,
                            )
                            .into_iter()
                            .map(|loan| MirLoan {
                                setup: true,
                                ..loan
                            }),
                        );
                    } else {
                        loans.extend(from_values);
                    }
                }
            }
        }
        if binders {
            for &(source, mutable) in recorded {
                let Some(argument) = argument_at(expression, node, source) else {
                    continue;
                };
                let index = candidates
                    .iter()
                    .position(|(candidate, _)| std::ptr::eq(*candidate, argument));
                if index.is_some_and(|index| chosen_sources.contains(&index)) {
                    continue;
                }
                let place = match index.and_then(|index| lowered[index].clone()) {
                    Some(place) => place,
                    None => self.place(argument)?,
                };
                loans.push(MirLoan {
                    place,
                    mutable,
                    interior: None,
                    shared: true,
                    setup: false,
                });
            }
        }
        Ok((!loans.is_empty()).then_some(loans))
    }

    /// The place `argument` designates, lowered once into `lowered`.
    fn lowered_place(
        &mut self,
        argument: &HirExpr,
        lowered: &mut Option<MirPlace>,
    ) -> Result<MirPlace, EmitError> {
        if let Some(place) = lowered {
            return Ok(place.clone());
        }
        let place = self.place(argument)?;
        *lowered = Some(place.clone());
        Ok(place)
    }

    /// The loans the arguments of call `node`, which `expression`
    /// evaluates, that are values and not places carry: what a value moved
    /// into a construction's result carries on the storage its own type
    /// names (`Wrap(b.view())`).
    fn value_argument_loans(
        &mut self,
        expression: &HirExpr,
        node: &CheckedExpr,
    ) -> Result<Vec<MirLoan>, EmitError> {
        let mut loans = Vec::new();
        for argument in positional_then_keyword(expression, node) {
            if self.category(argument) != Some(ValueCategory::Place) {
                loans.extend(self.aggregate_borrows(argument)?);
            }
        }
        Ok(loans)
    }

    /// The loans view result `node`, which `expression` evaluates, typed
    /// `ty`, takes, as the lowering's view arm finds them: its arguments'
    /// loans, else the interior loans its type names below the place an
    /// argument lends it (rooted at that sole place's slot), and a whole
    /// loan of each lent place no interior loan covers.
    fn view_result_loans(
        &mut self,
        expression: &HirExpr,
        node: &CheckedExpr,
        ty: &Ty,
    ) -> Result<Vec<MirLoan>, EmitError> {
        let arguments = positional_then_keyword(expression, node);
        let mut loans = Vec::new();
        for argument in &arguments {
            loans.extend(self.aggregate_borrows(argument)?);
        }
        if !loans.is_empty() {
            return Ok(loans);
        }
        let mut places = Vec::new();
        for argument in arguments {
            let source = self
                .converted(argument)
                .map_or(argument, |(_, source)| source);
            if self.lends_to_view(source) {
                places.push(self.place(source)?);
            }
        }
        let receiver = match places.as_slice() {
            [sole] => Some(sole.root),
            _ => None,
        };
        let mut loans =
            view_type_interior_loans((&mut self.owner_slots, &self.slot_tys), ty, receiver);
        for place in places {
            if loans.iter().all(|loan| loan.place.root != place.root) {
                loans.push(MirLoan {
                    place,
                    mutable: false,
                    interior: None,
                    shared: false,
                    setup: false,
                });
            }
        }
        Ok(loans)
    }

    /// Whether a view result lends it place argument `expression`, as the
    /// lowering's `lends_to_view` decides: a place a view can borrow whose
    /// type is a struct but a `SIMD`, or one its call retains.
    fn lends_to_view(&self, expression: &HirExpr) -> bool {
        self.names_place(expression)
            && (self
                .tables
                .expression(self.handled(expression).node)
                .and_then(|node| node.ty.as_ref())
                .is_some_and(|ty| ty.kind().is_non_simd_struct())
                || self.retains(expression))
    }

    /// The value category of the node `expression` computes under the
    /// uses over it.
    fn category(&self, expression: &HirExpr) -> Option<ValueCategory> {
        let (computed, _) = self.lent(expression).ok()?;
        self.tables
            .expression(computed.node)
            .map(|node| node.category)
    }

    /// Whether `expression` is a place spelled by fields alone from a
    /// name, which lowers without evaluating an operand.
    fn field_path(&self, expression: &HirExpr) -> bool {
        let Ok((computed, _)) = self.lent(expression) else {
            return false;
        };
        match self.tables.expression(computed.node).map(|node| &node.op) {
            Some(CheckedOp::Identifier(..)) => true,
            Some(CheckedOp::Member { .. }) => computed
                .children
                .first()
                .is_some_and(|object| self.field_path(object)),
            _ => false,
        }
    }

    /// The owner a subscripted place `expression` is rooted at.
    fn subscript_root(&self, expression: &HirExpr) -> Option<OwnerId> {
        let (computed, _) = self.lent(expression).ok()?;
        let node = self.tables.expression(computed.node)?;
        match &node.op {
            CheckedOp::Identifier(..) => node
                .binding
                .or_else(|| computed.place.as_ref().map(|place| place.owner)),
            CheckedOp::Member { .. }
            | CheckedOp::Index { .. }
            | CheckedOp::Variant {
                op: VariantOp::Project { .. },
                ..
            } => self.subscript_root(computed.children.first()?),
            _ => None,
        }
    }
}

/// The arguments of call `node`, which `expression` evaluates: its
/// positional ones, then its keyword ones.
pub fn positional_then_keyword<'e>(
    expression: &'e HirExpr,
    node: &CheckedExpr,
) -> Vec<&'e HirExpr> {
    let Some((args, kwargs)) = node.op.call_arguments() else {
        return Vec::new();
    };
    ids_children(
        expression,
        args.iter()
            .copied()
            .chain(kwargs.iter().map(|keyword| keyword.value)),
    )
}

/// The argument call `node`, which `expression` evaluates, binds from
/// `source`: its positional or keyword argument at that index; `None` for
/// a defaulted parameter.
fn argument_at<'e>(
    expression: &'e HirExpr,
    node: &CheckedExpr,
    source: CheckedCallArgumentSource,
) -> Option<&'e HirExpr> {
    let (args, kwargs) = node.op.call_arguments()?;
    let id = match source {
        CheckedCallArgumentSource::Positional(index) => *args.get(index)?,
        CheckedCallArgumentSource::Keyword(index) => kwargs.get(index)?.value,
        CheckedCallArgumentSource::Default => return None,
    };
    child(expression, id)
}

/// The arguments of call `node`, which `expression` evaluates: its
/// keyword ones, then its positional ones, the order a construction's
/// candidates take.
fn keyword_then_positional<'e>(expression: &'e HirExpr, node: &CheckedExpr) -> Vec<&'e HirExpr> {
    let Some((args, kwargs)) = node.op.call_arguments() else {
        return Vec::new();
    };
    ids_children(
        expression,
        kwargs
            .iter()
            .map(|keyword| keyword.value)
            .chain(args.iter().copied()),
    )
}

/// The children of `expression` evaluating the nodes `ids`, in order.
fn ids_children(expression: &HirExpr, ids: impl Iterator<Item = CheckedNodeId>) -> Vec<&HirExpr> {
    ids.filter_map(|id| child(expression, id)).collect()
}
