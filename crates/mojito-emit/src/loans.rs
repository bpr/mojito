//! The loans a value carries into the storage it is held in, as upstream keeps
//! an origin's memory live while a value whose type names it is: a slot's
//! read, the loans its value holds; a conversion's, the place it borrows; a
//! construction's, the storage its result type's origins name; a view
//! result's, the places its arguments lend it; an origin-bearing pointer's,
//! the place its origin names; and any other call's, its arguments'. A
//! borrowed place a subscript or a call's reference reaches is loaned as the
//! storage its origins name, with no op ([`Emitter::storage_loans`]). A call's
//! transfers of its arguments' loans into a destination extend the loans its
//! destination's root holds ([`Emitter::install_call_transfers`]). The rules
//! that read only the owner-to-slot and slot-type tables are
//! [`crate::origin_loans`]'s.

use mojito_ast::ast::InfixOp;
use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_checked::checked::{
    AddressOp, CheckedCallArgumentSource, CheckedExpr, CheckedNodeId, CheckedOp,
    CheckedTransferDest, ConversionSource, ImplicitOp, ValueCategory, VariantOp,
};
use mojito_common::slot::VarId;
use mojito_dialect::lit::origin::{
    OriginKey, PayloadSeg, PayloadTag, compare_members, place_owner, place_parts, places, step,
    uncast,
};
use mojito_dialect::lit::types::RefType;
use mojito_dialect::place::{InteriorOrigin, Place, PlaceLoan};
use mojito_dialect::pop::memory::pointer_struct;
use mojito_dialect::type_facts::{carries_references, pointer_or_lit_ref};
use mojito_hir::hir::HirExpr;
use mojito_types::origin::{Origin, OriginPlace, OwnerId};

use crate::calls::child;
use crate::conversions::fresh_temporary;
use crate::emitter::{EmitError, Emitter};
use crate::exprs::callable_value;
use crate::origin_loans::{
    LoanSlots, borrowed_ref_arguments, construction_origin_places, field_interior, interior_path,
    is_construction, is_union, lies_in_interior, place_fields, pointer_origin_loans,
    pointer_place_loan, source_within, transfer_destinations, transferred_loans,
    view_type_interior_loans,
};

/// The roots of a call's transfer destinations: its receiver's, and each
/// argument's by position, each the root of the place it was built at. A root
/// no transfer reaches stays `None`.
#[derive(Default)]
pub struct TransferRoots {
    receiver: Vec<VarId>,
    arguments: Vec<Vec<VarId>>,
}

/// What a call is called on: a method call's receiver operand, or the
/// root of the place a called value is read from.
#[derive(Clone, Copy)]
pub enum CalledOn<'e> {
    Operand(&'e HirExpr),
    Root(VarId),
}

impl Emitter<'_> {
    /// The loans the value of `expression` carries into the slot it is stored
    /// in, under the uses, temporaries, and assertions over it: a literal, a
    /// parameter constant, a literal's materialization, a truthiness test, an
    /// operator calling no dunder the check selected, a comparison chain, a
    /// function read as a value, an inline op, an unpacked pack, and any other
    /// implicit operation that is not a use carry none, nor does a local
    /// `comptime` name; a slot's read, the loans its value holds, unless it is
    /// the referent read through a reference of a type holding no reference of
    /// its own; a transfer, its operand's; a field read, its object's when its
    /// type can hold a reference; a conditional expression or a
    /// value-returning `and`/`or` whose type can, both arms'; a call's, its
    /// result's ([`Self::call_loans`]), an invoked value's those of the
    /// pointer its contract returns; an operator's, those of the dunder call
    /// it is ([`Self::method_loans`]); a subscript's, its view's
    /// ([`Self::subscript_loans`]); an `@implicit` conversion, the loans
    /// recorded for it, else a view constructor's loan of the place it
    /// borrows, else its source's; and a materialized temporary, a loan of its
    /// owner's slot, else its operand's; and a borrow, those of the place it
    /// lends ([`Self::borrowed_loans`]).
    pub fn aggregate_borrows(
        &mut self,
        ctx: &Context,
        expression: &HirExpr,
    ) -> Result<Vec<PlaceLoan>, EmitError> {
        if let Some((conversion, source)) = self.converted(expression) {
            if let Some(loans) = self
                .conversion_view_loans
                .get(&self.handled(expression).node)
            {
                return Ok(loans.clone());
            }
            return match conversion.source {
                ConversionSource::Borrow { mutable } => {
                    self.view_loans(ctx, (source, self.imported(ctx, &conversion.ty)?), mutable)
                }
                _ => self.aggregate_borrows(ctx, source),
            };
        }
        if let Some(temporary) = self.tables.materialized_temporary(expression.node)
            && let Some(slot) = self.owner_slots.get(&temporary.owner).copied()
        {
            return Ok(vec![PlaceLoan {
                place: self.slot_root(slot),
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
        if let Some(mutable) = borrow
            && let Some(loans) = self.borrowed_loans(ctx, (used, node), mutable)?
        {
            return Ok(loans);
        }
        let holds_references = self
            .imported_option(ctx, node.ty.as_ref())?
            .is_some_and(|ty| carries_references(ctx, ty));
        match &node.op {
            CheckedOp::Infix(InfixOp::And | InfixOp::Or, ..) | CheckedOp::IfExpr { .. } => {
                let arms = match &node.op {
                    CheckedOp::IfExpr { .. } => used.children.get(1..).unwrap_or_default(),
                    _ => &used.children[..],
                };
                if !holds_references {
                    return Ok(Vec::new());
                }
                let mut loans = Vec::new();
                for arm in arms {
                    loans.extend(self.aggregate_borrows(ctx, arm)?);
                }
                Ok(loans)
            }
            CheckedOp::Lambda { .. } | CheckedOp::Identifier(..)
                if let Some(info) = self.named_closure(node) =>
            {
                Ok(self.capture_loans(info))
            }
            CheckedOp::Identifier(name, _) if self.function_name(node, name).is_some() => {
                Ok(Vec::new())
            }
            CheckedOp::Member { .. } | CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. }
                if callable_value(node).is_some() =>
            {
                Ok(Vec::new())
            }
            CheckedOp::Address {
                op: AddressOp::MvalueAsLitRef { mutable },
                ..
            } => self.place_address_loans(ctx, used, node, *mutable),
            CheckedOp::Variant {
                op: VariantOp::Make { .. } | VariantOp::MakeInitWith { .. },
                ..
            } => {
                let mut loans = Vec::new();
                if holds_references {
                    for operand in &used.children {
                        loans.extend(self.aggregate_borrows(ctx, operand)?);
                    }
                }
                Ok(loans)
            }
            CheckedOp::Call { .. } => self.call_loans(ctx, used, node),
            op if op.is_method_call() || op.operator_call().is_some() => {
                self.method_loans(ctx, used, node)
            }
            CheckedOp::Invoke { .. } => {
                Ok(self.contract_pointer_loans(ctx, node)?.unwrap_or_default())
            }
            CheckedOp::Index { object, .. } | CheckedOp::MultiIndex { object, .. } => {
                match child(used, *object) {
                    Some(object) => self.subscript_loans(ctx, node, object),
                    None => self.refuse("bind.aggregate_borrow"),
                }
            }
            CheckedOp::Identifier(..) if self.comptime_name(node) => Ok(Vec::new()),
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
                    self.aggregate_borrows(ctx, operand)
                }
                Some(_) => Ok(Vec::new()),
                None => self.refuse("bind.aggregate_borrow"),
            },
            CheckedOp::ListLit(..) | CheckedOp::TupleLit(..) => {
                let mut loans = Vec::new();
                for element in &used.children {
                    loans.extend(self.aggregate_borrows(ctx, element)?);
                }
                Ok(loans)
            }
            _ => Ok(Vec::new()),
        }
    }

    /// The loans a borrow of `expression`, node `node`, takes at `mutable`:
    /// the ones a name's slot holds or its `ref` binding aliases, else a
    /// loan of the slot; or, of a field, an element, or a payload, its
    /// storage's ([`Self::storage_loans`]). `None` when it is no place.
    fn borrowed_loans(
        &mut self,
        ctx: &Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        mutable: bool,
    ) -> Result<Option<Vec<PlaceLoan>>, EmitError> {
        match &node.op {
            CheckedOp::Identifier(name, _)
                if self.function_name(node, name).is_none()
                    && self.named_closure(node).is_none()
                    && !self.comptime_name(node) =>
            {
                let slot = self.local_slot(node)?;
                let held = match self.aggregate_loans.get(&slot) {
                    Some(loans) => loans.clone(),
                    None => vec![match self.aliases.get(&slot) {
                        Some(alias) => alias.clone(),
                        None => PlaceLoan {
                            place: self.slot_root(slot),
                            mutable,
                            interior: None,
                            shared: false,
                            setup: false,
                        },
                    }],
                };
                let lent = held.into_iter().map(|loan| PlaceLoan { mutable, ..loan });
                Ok(Some(lent.collect()))
            }
            CheckedOp::Member { .. }
            | CheckedOp::Index { .. }
            | CheckedOp::Variant {
                op: VariantOp::Project { .. },
                ..
            } if callable_value(node).is_none() && !fresh_temporary(node) => self
                .storage_loans(ctx, expression, mutable, false)
                .map(Some),
            _ => Ok(None),
        }
    }

    /// The loans the result of subscript `node` on `object` carries: a view's
    /// (`l[1:3]`, `s[byte=0:1]`), its receiver's loans, else the interior
    /// loans its type names below the place the receiver is, else a whole loan
    /// of that place; any other subscript's, none.
    pub fn subscript_loans(
        &mut self,
        ctx: &Context,
        node: &CheckedExpr,
        object: &HirExpr,
    ) -> Result<Vec<PlaceLoan>, EmitError> {
        if node
            .op
            .callee()
            .is_none_or(|callee| callee.view_result.is_none())
        {
            return Ok(Vec::new());
        }
        let loans = self.aggregate_borrows(ctx, object)?;
        if !loans.is_empty() || !(self.names_place(object) || self.crosses_reference(object)) {
            return Ok(loans);
        }
        let lent = self.storage_loans(ctx, object, false, false)?;
        let Some(ty) = self.imported_option(ctx, node.ty.as_ref())? else {
            return self.refuse("expr.untyped");
        };
        let receiver = lent.first().map(|loan| loan.place.root);
        let interiors = self.loaned(ctx, |slots| view_type_interior_loans(slots, ty, receiver));
        Ok(if interiors.is_empty() {
            lent
        } else {
            interiors
        })
    }

    /// The loans the result of call `node`, which `expression` evaluates,
    /// carries: a construction's, those of the storage its result type's
    /// origins name ([`Self::construction_loans`]); a view's, its arguments'
    /// loans, else the places its arguments lend it
    /// ([`Self::view_result_loans`]); an origin-bearing pointer's, the places
    /// its origin names; and any other call's, none when its type carries no
    /// reference, else its arguments'. Each arm that finds none gives way to
    /// the next.
    pub fn call_loans(
        &mut self,
        ctx: &Context,
        expression: &HirExpr,
        node: &CheckedExpr,
    ) -> Result<Vec<PlaceLoan>, EmitError> {
        let Some(ty) = self.imported_option(ctx, node.ty.as_ref())? else {
            return self.refuse("expr.untyped");
        };
        if is_construction(&node.op)
            && let Some(loans) = self.construction_loans(ctx, expression, node, ty)?
        {
            return Ok(loans);
        }
        if node
            .op
            .callee()
            .is_some_and(|callee| callee.view_result.is_some())
        {
            let loans = self.view_result_loans(ctx, expression, node, ty)?;
            if !loans.is_empty() {
                return Ok(loans);
            }
        }
        if let Some((origin, mutable)) = pointer_loan_parts(ctx, ty)
            && let Some(loans) =
                self.loaned(ctx, |slots| pointer_origin_loans(slots, origin, mutable))
            && !loans.is_empty()
        {
            return Ok(loans);
        }
        if !carries_references(ctx, ty) {
            return Ok(Vec::new());
        }
        let mut loans = Vec::new();
        for argument in positional_then_keyword(expression, node) {
            loans.extend(self.aggregate_borrows(ctx, argument)?);
        }
        Ok(loans)
    }

    /// The roots of the destinations call `node`'s transfers name: the
    /// root of what it is called on, `receiver`, or of its positional
    /// argument among `args`, under the uses over it, `None` for a default
    /// the call fills. One reached through a reference is rooted wherever the
    /// places the reference's origin names are ([`Self::projected_roots`]),
    /// nowhere when they are no slot's of this frame, whose storage the
    /// enclosing callable's own effect describes. Any other rooted nowhere,
    /// such as a filled default, is refused as `call.transfer_destination`.
    pub fn transfer_roots(
        &mut self,
        ctx: &Context,
        expression: &HirExpr,
        node: &CheckedExpr,
        receiver: Option<CalledOn<'_>>,
        args: &[Option<CheckedNodeId>],
    ) -> Result<TransferRoots, EmitError> {
        let mut roots = TransferRoots {
            receiver: Vec::new(),
            arguments: vec![Vec::new(); args.len()],
        };
        for transfer in &node.call_transfers {
            let (operand, root) = match transfer.dest {
                CheckedTransferDest::Receiver => match receiver {
                    Some(CalledOn::Root(root)) => {
                        roots.receiver = vec![root];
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
            *root = match self.place(ctx, operand) {
                Ok(place) => vec![place.root],
                Err(_) => self.projected_roots(ctx, operand)?,
            };
            if root.is_empty() && self.stands_in_place(operand) {
                return self.refuse("call.transfer_destination");
            }
        }
        Ok(roots)
    }

    /// The loans call `node`'s transfers move into their destinations at
    /// `roots`: each a `mojito.loans_establish` on the destination's root
    /// ([`transfer_destinations`]) of the loans its domain, the root whole or
    /// the interior path below it, held with the ones the transfer adds
    /// ([`transferred_loans`]), its marker at the call and originating in that
    /// root. A transfer adding no loan installs nothing.
    pub fn install_call_transfers(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        roots: &TransferRoots,
    ) -> Result<(), EmitError> {
        let site = node.location();
        let installs: Vec<_> = node
            .call_transfers
            .iter()
            .flat_map(|transfer| {
                let named = (roots.receiver.as_slice(), roots.arguments.as_slice());
                transfer_destinations(transfer.dest, named, &self.owner_slots, self.n_params)
                    .into_iter()
                    .map(move |root| (transfer, root))
            })
            .collect();
        for (transfer, root) in installs {
            let whole = transfer.dest_path.is_empty();
            let domain = (root, self.payload_path(ctx, &transfer.dest_path)?);
            let held = if whole {
                self.aggregate_loans.get(&root).cloned()
            } else {
                self.transfer_domain_loans.get(&domain).cloned()
            };
            let sources = transfer
                .sources
                .iter()
                .map(|source| self.imported_origin(ctx, source))
                .collect::<Result<Vec<_>, _>>()?;
            let added = self.loaned(ctx, |slots| {
                let adding = (sources.as_slice(), transfer.mutable);
                transferred_loans(slots, adding, held.unwrap_or_default())
            });
            let Some(loans) = added else {
                continue;
            };
            let interior = (!whole).then(|| InteriorOrigin {
                root,
                path: domain.1.clone(),
            });
            if whole {
                self.aggregate_loans.insert(root, loans.clone());
            } else {
                self.transfer_domain_loans.insert(domain, loans.clone());
            }
            self.establish_loans_into(ctx, root, &loans, (&site, root), interior.as_ref())?;
        }
        Ok(())
    }

    /// What `find` finds over the slots this body's loans are placed on.
    pub fn loaned<T>(&mut self, ctx: &Context, find: impl FnOnce(&mut LoanSlots<'_>) -> T) -> T {
        find(&mut LoanSlots {
            ctx,
            owners: &mut self.owner_slots,
            types: &self.slot_tys,
        })
    }

    /// The loans the address of a place, built by
    /// `__get_mvalue_as_litref(place)`, carries: the place's, or the interior
    /// its reference's origin names, and the owners a union origin adds.
    fn place_address_loans(
        &mut self,
        ctx: &Context,
        expression: &HirExpr,
        node: &CheckedExpr,
        mutable: bool,
    ) -> Result<Vec<PlaceLoan>, EmitError> {
        let Some(source) = expression.children.first() else {
            return self.refuse("bind.aggregate_borrow");
        };
        let ty = self.imported_option(ctx, node.ty.as_ref())?;
        let named = |reference: RefType| uncast(ctx, reference.origin.origin);
        if let Some(origin) = ty
            .and_then(|ty| pointer_or_lit_ref(ctx, ty))
            .map(named)
            .filter(|origin| lies_in_interior(ctx, *origin))
        {
            let place = self.container_place(ctx, source)?;
            let loan = self.loaned(ctx, |slots| {
                pointer_place_loan(slots, origin, mutable, place, true)
            });
            return Ok(loan.into_iter().collect());
        }
        let mut loans = self.storage_loans(ctx, source, mutable, true)?;
        let roots: Vec<VarId> = loans.iter().map(|loan| loan.place.root).collect();
        if let Some(origin) = ty
            .and_then(|ty| pointer_struct(ctx, ty)?.reference(ctx))
            .map(named)
            .filter(|origin| is_union(ctx, *origin))
        {
            let named = self.loaned(ctx, |slots| pointer_origin_loans(slots, origin, mutable));
            loans.extend(
                named
                    .into_iter()
                    .flatten()
                    .filter(|loan| !roots.contains(&loan.place.root)),
            );
        }
        Ok(loans)
    }

    /// The loans of the places the origin of the pointer call `node`'s
    /// contract returns names; `None` for any other result.
    fn contract_pointer_loans(
        &mut self,
        ctx: &Context,
        node: &CheckedExpr,
    ) -> Result<Option<Vec<PlaceLoan>>, EmitError> {
        let result = node.op.selected_call().map(|contract| &contract.result_ty);
        let Some((origin, mutable)) = self
            .imported_option(ctx, result)?
            .and_then(|ty| pointer_loan_parts(ctx, ty))
        else {
            return Ok(None);
        };
        Ok(self.loaned(ctx, |slots| pointer_origin_loans(slots, origin, mutable)))
    }

    /// The loans the result of method call `node`, an operator's call of its
    /// dunder included, which `expression` evaluates, carries: a value of its
    /// receiver's own type, the loans its receiver's value holds; an
    /// origin-bearing pointer's, the places its origin names; a view's, its
    /// receiver's and each place argument's it lends ([`Self::lent_to_view`]);
    /// any other, none. A call binding `ref` arguments the check recorded
    /// lends what its result type's origins name, as a construction does
    /// ([`Self::construction_loans`]).
    fn method_loans(
        &mut self,
        ctx: &Context,
        expression: &HirExpr,
        node: &CheckedExpr,
    ) -> Result<Vec<PlaceLoan>, EmitError> {
        let (Some(object), Some((args, _))) = (
            self.method_receiver(expression, node),
            node.op.call_arguments(),
        ) else {
            return self.refuse("bind.aggregate_borrow");
        };
        let ty = self.imported_option(ctx, node.ty.as_ref())?;
        if borrowed_ref_arguments(&node.op).is_some()
            && let Some(ty) = ty
            && let Some(loans) = self.construction_loans(ctx, expression, node, ty)?
        {
            return Ok(loans);
        }
        let callee = node.op.callee();
        if callee.is_some_and(|callee| callee.receiver_value_result) {
            return self.aggregate_borrows(ctx, object);
        }
        if let Some(loans) = self.contract_pointer_loans(ctx, node)? {
            return Ok(loans);
        }
        let Some(named) = callee.and_then(|callee| callee.view_result.clone()) else {
            if self.type_receiver(object).is_none()
                || !ty.is_none_or(|ty| carries_references(ctx, ty))
            {
                return Ok(Vec::new());
            }
            let mut loans = Vec::new();
            for argument in positional_then_keyword(expression, node) {
                loans.extend(self.aggregate_borrows(ctx, argument)?);
            }
            return Ok(loans);
        };
        // A result type naming interiors of the receiver's own storage names
        // what it borrows exactly, the field each lies below included.
        if self.field_path(object)
            && let Some(ty) = ty
        {
            let loans = self.interior_place_loans(ctx, ty, false, None);
            let receiver = self.place(ctx, object)?.root;
            if !loans.is_empty() && loans.iter().all(|loan| loan.place.root == receiver) {
                return Ok(loans);
            }
        }
        let mut loans = self.lent_to_view(ctx, object, &named)?;
        for argument in ids_children(expression, args.iter().copied()) {
            let source = self
                .converted(argument)
                .map_or(argument, |(_, source)| source);
            if self.lends_to_view(source) {
                loans.extend(self.lent_to_view(ctx, source, &[])?);
            }
        }
        Ok(loans)
    }

    /// The loans `source`, the receiver of a view result or a place argument
    /// it lends, gives the view: its own loans, then, for a container's element
    /// or a pointer's pointee, the interior `named` below it, or an element's
    /// whole subtree when the view names the receiver itself; for any other
    /// place, a loan of the place, unless it is a local `ref` binding's slot
    /// or a whole loan of it is already among them.
    fn lent_to_view(
        &mut self,
        ctx: &Context,
        source: &HirExpr,
        named: &[String],
    ) -> Result<Vec<PlaceLoan>, EmitError> {
        let mut loans = self.aggregate_borrows(ctx, source)?;
        let mut lent = self.subscripted_origins(ctx, source)?;
        if named.is_empty() {
            lent.retain(|origin| lies_in_interior(ctx, *origin));
        }
        if !lent.is_empty() {
            let container = self.container_place(ctx, source)?.map(|place| place.root);
            for origin in lent {
                let origin = if named.is_empty() {
                    step(ctx, origin, PayloadSeg::Subtree)
                } else {
                    named.iter().fold(origin, |origin, tag| {
                        let tag = PayloadTag::Known(tag.clone());
                        step(ctx, origin, PayloadSeg::Interior(tag))
                    })
                };
                let named = self.loaned(ctx, |slots| slots.interior_origin(origin, container));
                let Some(interior) = named else {
                    continue;
                };
                loans.push(PlaceLoan {
                    place: self.slot_root(interior.root),
                    mutable: false,
                    interior: Some(interior),
                    shared: false,
                    setup: false,
                });
            }
            return Ok(loans);
        }
        if !self.names_place(source) {
            return Ok(loans);
        }
        let mutable = self.lent(source)?.1 == Some(true);
        if !self.stands_in_place(source) {
            loans.extend(self.storage_loans(ctx, source, mutable, false)?);
            return Ok(loans);
        }
        let place = self.place(ctx, source)?;
        if (self.runtime_aliases.contains(&place.root) && (place.root as usize) >= self.n_params)
            || loans.iter().any(|loan| {
                loan.place.root == place.root && loan.place.is_whole_root() && place.is_whole_root()
            })
        {
            return Ok(loans);
        }
        let interior = field_interior(&place, named);
        loans.push(PlaceLoan {
            place,
            mutable,
            interior,
            shared: false,
            setup: false,
        });
        Ok(loans)
    }

    /// The places the reference value of `expression` may point into: its
    /// interior references, and those the origin of the reference it reads
    /// names.
    pub fn reference_places(
        &self,
        ctx: &Context,
        expression: &HirExpr,
    ) -> Result<Vec<OriginKey>, EmitError> {
        let interior = match self.computed_op(expression) {
            Some(CheckedOp::Variant {
                op: VariantOp::Project { interior, .. },
                ..
            }) => interior.as_ref(),
            op => op
                .and_then(CheckedOp::callee)
                .and_then(|callee| callee.interior_reference.as_ref()),
        };
        let read = self
            .read_reference(expression)
            .map(|(reference, _)| self.imported_origin(ctx, &reference.origin))
            .transpose()?;
        self.named_places(ctx, interior, read)
    }

    /// The place a check recorded as `interior` and those the origin `read`
    /// names, in canonical order, each once.
    pub fn named_places(
        &self,
        ctx: &Context,
        interior: Option<&OriginPlace>,
        read: Option<OriginKey>,
    ) -> Result<Vec<OriginKey>, EmitError> {
        let interior = interior
            .map(|place| self.imported_origin(ctx, &Origin::Place(place.clone())))
            .transpose()?;
        let mut named: Vec<OriginKey> = interior
            .into_iter()
            .chain(read.map_or_default(|origin| places(ctx, origin)))
            .collect();
        named.sort_by(|left, right| compare_members(ctx, *left, *right));
        named.dedup();
        Ok(named)
    }

    /// The loans a borrow of place `source` takes, `shared` when a pointer's:
    /// of its place where it stands, or, of one read out of a container's
    /// element or a call's reference result, of the storage that element's or
    /// that reference's checked origins name, reached through
    /// [`Self::container_place`] when that is where it lies.
    pub fn storage_loans(
        &mut self,
        ctx: &Context,
        source: &HirExpr,
        mutable: bool,
        shared: bool,
    ) -> Result<Vec<PlaceLoan>, EmitError> {
        let loan = |place, interior| PlaceLoan {
            place,
            mutable,
            interior,
            shared,
            setup: false,
        };
        let container = self.container_place(ctx, source)?;
        if self.stands_in_place(source) {
            return Ok(container
                .map(|place| loan(place, None))
                .into_iter()
                .collect());
        }
        let root = container.as_ref().map(|place| place.root);
        let mut loans = Vec::new();
        for origin in self.projected_origins(ctx, source)? {
            let named = self.loaned(ctx, |slots| slots.interior_origin(origin, root));
            let Some(canonical) = named else {
                continue;
            };
            let place = match &container {
                Some(place) if place.root == canonical.root => place.clone(),
                _ => self.slot_root(canonical.root),
            };
            loans.push(loan(place, interior_path(&canonical)));
        }
        if loans.is_empty() {
            loans.extend(container.map(|place| loan(place, None)));
        }
        Ok(loans)
    }

    /// The place borrowed place `source` lies in that no op reaches: its
    /// own where it stands, else that of the outermost container it is read
    /// out of. `None` when that is no place.
    fn container_place(
        &mut self,
        ctx: &Context,
        source: &HirExpr,
    ) -> Result<Option<Place>, EmitError> {
        if self.stands_in_place(source) {
            return self.place(ctx, source).map(Some);
        }
        let mut container = None;
        let mut current = source;
        while let Some(object) = self.projected_object(current) {
            if self.crosses_reference(current) {
                container = Some(object);
            }
            current = object;
        }
        if self.crosses_reference(current) {
            return Ok(None);
        }
        Ok(container.and_then(|container| self.place(ctx, container).ok()))
    }

    /// The origins a view receiver `source` read through a subscript lies
    /// at: those of the reference the subscript returns, below which its
    /// fields lie; none for a receiver no name's subscript reaches.
    fn subscripted_origins(
        &self,
        ctx: &Context,
        source: &HirExpr,
    ) -> Result<Vec<OriginKey>, EmitError> {
        if self.subscript_root(source).is_none() {
            return Ok(Vec::new());
        }
        self.projected_origins(ctx, source)
    }

    /// Whether borrowed place `expression` is reached by fields and
    /// payloads alone, from a name or a temporary's storage, so no op
    /// computes it.
    fn stands_in_place(&self, expression: &HirExpr) -> bool {
        let mut current = expression;
        loop {
            if self.crosses_reference(current) {
                return false;
            }
            match self.projected_object(current) {
                Some(object) => current = object,
                None => return true,
            }
        }
    }

    /// The places borrowed place `expression` lies in when a subscript or a
    /// call's reference result reaches it: each place that reference may
    /// point into, then the fields projected below it.
    fn projected_origins(
        &self,
        ctx: &Context,
        expression: &HirExpr,
    ) -> Result<Vec<OriginKey>, EmitError> {
        let mut fields = Vec::new();
        let mut current = expression;
        while !self.crosses_reference(current) {
            match self.computed_op(current) {
                Some(CheckedOp::Member { field, .. }) => {
                    fields.push(PayloadSeg::Field(field.clone()));
                }
                _ => fields.clear(),
            }
            let Some(object) = self.projected_object(current) else {
                return Ok(Vec::new());
            };
            current = object;
        }
        let projected = |place| {
            let below = fields.iter().rev().cloned();
            below.fold(place, |place, field| step(ctx, place, field))
        };
        let reached = self.reference_places(ctx, current)?;
        Ok(reached.into_iter().map(projected).collect())
    }

    /// The slots borrowed place `expression` may lie in when a subscript or a
    /// call's reference result reaches it ([`Self::projected_origins`]).
    fn projected_roots(
        &self,
        ctx: &Context,
        expression: &HirExpr,
    ) -> Result<Vec<VarId>, EmitError> {
        let mut roots: Vec<VarId> = self
            .projected_origins(ctx, expression)?
            .into_iter()
            .filter_map(|place| self.owner_slots.get(&place_owner(ctx, place)?).copied())
            .collect();
        roots.sort_unstable();
        roots.dedup();
        Ok(roots)
    }

    /// Whether `expression` reads its place through a subscript or a call's
    /// reference result.
    fn crosses_reference(&self, expression: &HirExpr) -> bool {
        self.read_reference(expression).is_some()
            || matches!(
                self.computed_op(expression),
                Some(CheckedOp::Index { .. } | CheckedOp::MultiIndex { .. })
            )
    }

    /// The object place `expression` projects under the uses over it: a
    /// field's, a payload's, a subscript's, or a method call's receiver.
    fn projected_object<'e>(&self, expression: &'e HirExpr) -> Option<&'e HirExpr> {
        let (computed, _) = self.lent(expression).ok()?;
        let node = self.tables.expression(computed.node)?;
        if node.op.is_method_call() {
            return self.method_receiver(computed, node);
        }
        match &node.op {
            CheckedOp::Member { .. }
            | CheckedOp::Index { .. }
            | CheckedOp::MultiIndex { .. }
            | CheckedOp::Variant {
                op: VariantOp::Project { .. },
                ..
            } => computed.children.first(),
            _ => None,
        }
    }

    /// The op `expression` computes under the uses over it.
    fn computed_op(&self, expression: &HirExpr) -> Option<&CheckedOp> {
        let (computed, _) = self.lent(expression).ok()?;
        self.tables.expression(computed.node).map(|node| &node.op)
    }

    /// The node `expression` computes under the uses, temporaries, reference
    /// reads, and assertions over it, and the capability the outermost borrow
    /// over it lends it with, if one does: a call's reference result is its
    /// call, whose loans are any call's.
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
    /// `ty`, holds on the storage the origins its type names: a place an
    /// argument lends is loaned shared at that argument's place, reborrowed
    /// through it for a `_subtree` origin; a place no argument lends takes the
    /// loans a value moved into the result carries on it, else a keep-alive
    /// loan granting no access; an origin binder names the storage of the
    /// `ref` arguments bound to it. `None` when the type names no tracked
    /// storage.
    fn construction_loans(
        &mut self,
        ctx: &Context,
        expression: &HirExpr,
        node: &CheckedExpr,
        ty: TypeHandle,
    ) -> Result<Option<Vec<PlaceLoan>>, EmitError> {
        let Some((named, binders)) = construction_origin_places(ctx, ty) else {
            return Ok(None);
        };
        let result_mutable = pointer_or_lit_ref(ctx, ty)
            .and_then(|reference| reference.origin.mutability(ctx)?.known());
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
                Some(self.place(ctx, argument)?)
            } else {
                None
            });
        }
        let mut loans = Vec::new();
        let mut chosen_sources = Vec::new();
        let mut carried: Option<Vec<PlaceLoan>> = None;
        for (place, cast) in named {
            let Some((owner, path)) = place_parts(ctx, place) else {
                continue;
            };
            let Some(root) = self.owner_slots.get(&owner).copied() else {
                continue;
            };
            let chosen = candidates
                .iter()
                .zip(&lowered)
                .position(|((argument, _), source)| match source {
                    Some(source) => {
                        source.root == root && source_within(place_fields(source).as_deref(), &path)
                    }
                    None => self.subscript_root(argument) == Some(owner),
                });
            chosen_sources.extend(chosen);
            let mutable = result_mutable
                .or(cast)
                .or_else(|| chosen.and_then(|index| candidates[index].1))
                .unwrap_or(false);
            let source = match chosen {
                Some(index) => {
                    if lowered[index].is_none() {
                        lowered[index] = self.container_place(ctx, candidates[index].0)?;
                    }
                    lowered[index].clone()
                }
                None => None,
            };
            match source {
                Some(source) if source.root == root && !lies_in_interior(ctx, place) => {
                    loans.push(PlaceLoan {
                        place: source,
                        mutable,
                        interior: None,
                        shared: true,
                        setup: false,
                    });
                }
                Some(source) => loans.extend(self.loaned(ctx, |slots| {
                    pointer_place_loan(slots, place, mutable, Some(source), true)
                })),
                None => {
                    if carried.is_none() {
                        carried = Some(self.value_argument_loans(ctx, expression, node)?);
                    }
                    let from_values: Vec<PlaceLoan> = carried
                        .as_deref()
                        .unwrap_or_default()
                        .iter()
                        .filter(|loan| loan.place.root == root)
                        .cloned()
                        .collect();
                    if from_values.is_empty() {
                        let kept = self.loaned(ctx, |slots| {
                            pointer_place_loan(slots, place, mutable, None, true)
                        });
                        loans.extend(kept.map(|loan| PlaceLoan {
                            setup: true,
                            ..loan
                        }));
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
                loans.extend(match index.and_then(|index| lowered[index].clone()) {
                    Some(place) => vec![PlaceLoan {
                        place,
                        mutable,
                        interior: None,
                        shared: true,
                        setup: false,
                    }],
                    None => self.storage_loans(ctx, argument, mutable, true)?,
                });
            }
        }
        Ok((!loans.is_empty()).then_some(loans))
    }

    /// The loans the arguments of call `node`, which `expression`
    /// evaluates, that are values and not places carry: what a value moved
    /// into a construction's result carries on the storage its own type
    /// names (`Wrap(b.view())`).
    fn value_argument_loans(
        &mut self,
        ctx: &Context,
        expression: &HirExpr,
        node: &CheckedExpr,
    ) -> Result<Vec<PlaceLoan>, EmitError> {
        let mut loans = Vec::new();
        for argument in positional_then_keyword(expression, node) {
            if self.category(argument) != Some(ValueCategory::Place) {
                loans.extend(self.aggregate_borrows(ctx, argument)?);
            }
        }
        Ok(loans)
    }

    /// The loans view result `node`, which `expression` evaluates, typed `ty`,
    /// takes: its arguments' loans, else the interior loans its type names
    /// below the place an argument lends it (rooted at that sole place's
    /// slot), and a whole loan of each lent place no interior loan covers.
    fn view_result_loans(
        &mut self,
        ctx: &Context,
        expression: &HirExpr,
        node: &CheckedExpr,
        ty: TypeHandle,
    ) -> Result<Vec<PlaceLoan>, EmitError> {
        let arguments = positional_then_keyword(expression, node);
        let mut loans = Vec::new();
        for argument in &arguments {
            loans.extend(self.aggregate_borrows(ctx, argument)?);
        }
        if !loans.is_empty() {
            return Ok(loans);
        }
        let mut lent = Vec::new();
        for argument in arguments {
            let source = self
                .converted(argument)
                .map_or(argument, |(_, source)| source);
            if self.lends_to_view(source) {
                lent.extend(self.storage_loans(ctx, source, false, false)?);
            }
        }
        let receiver = match lent.as_slice() {
            [sole] => Some(sole.place.root),
            _ => None,
        };
        let mut loans = self.loaned(ctx, |slots| view_type_interior_loans(slots, ty, receiver));
        for loan in lent {
            if loans.iter().all(|held| held.place.root != loan.place.root) {
                loans.push(loan);
            }
        }
        Ok(loans)
    }

    /// Whether a view result lends it place argument `expression`: a place a
    /// view can borrow whose type is a struct but a `SIMD`, or one its call
    /// retains.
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

/// The origin a `Pointer` of type `ty` holds and whether it lends it mutably;
/// `None` for any other type, and at a binder's mutability.
fn pointer_loan_parts(ctx: &Context, ty: TypeHandle) -> Option<(OriginKey, bool)> {
    let reference = pointer_struct(ctx, ty)?.reference(ctx)?;
    let mutable = reference.origin.mutability(ctx)?.known()?;
    Some((reference.origin.origin, mutable))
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
