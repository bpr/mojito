//! Per-call origin solving and aggregate-origin escape analysis.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::param::boolean::{read_binder, truth};
use mojito_dialect::kgen::param::{PayloadBinder, order};
use mojito_dialect::kgen::types::StructType as LiteralStructType;
use mojito_dialect::lit::origin::{
    OriginKey, OriginParamId, OriginPayload, OwnerId, PayloadSeg, TypedOrigin, coerces_to,
    implicit_origins, is_static, is_untracked, place_owner, provenance_coerces, root_and_path,
    static_mutability, substitute_implicit, uncast, union,
};
use mojito_dialect::lit::types::{OriginMutSlot, OriginType, RefType};
use mojito_dialect::types::dyn_cast;
use pliron::uniqued_any::Uniqued;

/// The arguments of one call, as its solve reads them.
#[derive(Clone, Copy)]
pub(in crate::checker) struct CallArguments<'c> {
    /// What each regular argument of the callee takes.
    pub slots: &'c [ArgSlot],
    /// Its declared convention.
    pub conventions: &'c [Option<ArgConvention>],
    /// Its name.
    pub names: &'c [String],
    /// The callee's name.
    pub callee: &'c str,
    /// The positions the callee's positional collector gathers.
    pub overflow: &'c [usize],
    pub args: &'c [Expr],
    pub kwargs: &'c [mojito_ast::ast::KwArg],
}

/// The receiver a call's `ref` result may borrow, and how its callee takes
/// it.
pub(in crate::checker) type CallReceiver<'c> = (&'c Expr, Option<ArgConvention>);

/// The origins one call puts in its callee's implicit ones.
#[derive(Default)]
pub(in crate::checker) struct CallOrigins {
    /// Of each `ref` argument, and of each origin parameter the call bound.
    lent: HashMap<u32, OriginOperand>,
    /// Of each argument the `ref` result names that is no `ref` itself. A
    /// clause naming one takes no operand of the call, since upstream checks
    /// it against the implicit origin itself.
    borrowed: HashMap<u32, OriginOperand>,
}

impl<'c> CallArguments<'c> {
    /// The expression the argument in `slot` takes; `None` for a default.
    fn expression(&self, slot: usize) -> Option<&'c Expr> {
        match self.slots.get(slot)? {
            ArgSlot::Positional(position) => Some(&self.args[*position]),
            ArgSlot::Keyword(position) => Some(&self.kwargs[*position].value),
            ArgSlot::Default => None,
        }
    }

    /// The name of `argument`.
    fn name(&self, argument: CalleeArgument) -> &'c str {
        match argument {
            CalleeArgument::Receiver => "self",
            CalleeArgument::Regular(slot) => {
                self.names.get(slot).map_or("argument", String::as_str)
            }
        }
    }

    /// The convention of `argument`, `receiver` the receiver's.
    fn convention(
        &self,
        argument: CalleeArgument,
        receiver: Option<ArgConvention>,
    ) -> Option<ArgConvention> {
        match argument {
            CalleeArgument::Receiver => receiver,
            CalleeArgument::Regular(slot) => self.conventions.get(slot).copied().flatten(),
        }
    }
}

impl Checker<'_> {
    /// Whether an owner is bound BELOW the current function's scope base —
    /// enclosing-frame storage a nested def reaches through captures
    /// (`self`, parameters, or enclosing locals), as opposed to storage the
    /// current frame itself introduced.
    pub(in crate::checker) fn owner_in_enclosing_scope(&self, owner: OwnerId) -> bool {
        let Some(base) = self.function_bases.last().copied() else {
            return false;
        };
        self.owner_scope(owner).is_some_and(|scope| scope < base)
    }

    /// The enclosing body's return annotation resolved over the body's own
    /// places (`-> Span[T, origin_of(self.items)]` over the receiver's
    /// field), the type a returned initializer list constructs as upstream
    /// spells it in the body. `None` outside a body or where the annotation
    /// does not resolve so.
    pub(in crate::checker) fn body_return_type(&self) -> Option<AstType> {
        let Some(Some((annotation, generated))) = self.return_annotations.last() else {
            return None;
        };
        if *generated {
            self.resolve_generated_return_annotation(annotation)
        } else {
            self.resolve_return_annotation(annotation)
        }
        .ok()
    }

    /// Judge the struct origin tails of a returned value against the
    /// enclosing body's return annotation resolved over the body's own
    /// places, where `origin_of(self.items)` names the receiver's field and
    /// not, as in the signature, the whole receiver. A tail that fits takes
    /// the declared signature origin, so the ordinary return coercion sees
    /// the signature's spelling; one that does not is rejected with
    /// upstream's text. Every non-tail part of the type stays as found.
    pub(in crate::checker) fn reconcile_return_origins(
        &self,
        found: &Ty,
        declared: &Ty,
    ) -> Result<Ty, TypeError> {
        let ctx = self.ctx;
        let Some(Some((annotation, generated))) = self.return_annotations.last() else {
            return Ok(found.clone());
        };
        let resolved = if *generated {
            self.resolve_generated_return_annotation(annotation)
        } else {
            self.resolve_return_annotation(annotation)
        };
        let Ok(bound) = resolved else {
            return Ok(found.clone());
        };
        let frames = self.transfer_frames.borrow();
        let frame = frames.last();
        // A found tail fits the bound one when it coerces — a field or
        // element projection converts to its holder's origin, as upstream's
        // `OriginType::covers` walks them — or when both name the same
        // receiver or parameter storage itself: one symbolically, the
        // other as its place. An owned interior of that storage is another
        // origin, which does not fit its owner's.
        let self_owner = frame.and_then(|frame| frame.self_owner);
        let is_param_owner = |root| frame.is_some_and(|frame| frame.param_owners.contains(&root));
        let receiver = self_owner.map(|root| Uniqued::new(ctx, OriginPayload::Local(root.0)));
        // The receiver's symbolic origin names its place in the body, and
        // each parameter's clause binder its parameter's place.
        let here = |origin: OriginKey| {
            let origin = receiver.map_or(origin, |receiver| {
                super::rebase_self_origin(ctx, origin, receiver)
            });
            self.clause_binders_in_body(origin)
        };
        // The owner whose whole storage `origin` is.
        let whole = |origin: OriginKey| match origin.get(ctx) {
            OriginPayload::Local(owner) => Some(OwnerId(*owner)),
            _ => None,
        };
        let fits = |actual: OriginKey, bound: OriginKey| {
            let (actual, bound) = (here(actual), here(bound));
            if coerces_to(ctx, actual, bound) {
                return true;
            }
            let (actual, bound) = (uncast(ctx, actual), uncast(ctx, bound));
            let names = |symbolic: OriginKey, place: OriginKey| match symbolic.get(ctx) {
                OriginPayload::SelfRef => whole(place).is_some_and(|root| self_owner == Some(root)),
                OriginPayload::Binder(_) => whole(place).is_some_and(is_param_owner),
                _ => false,
            };
            names(bound, actual)
                || names(actual, bound)
                || (place_owner(ctx, actual).is_some() && order::same_origin(ctx, actual, bound))
        };
        let converts = |actual: &RefType, bound: &RefType| {
            let at = |origin: &TypedOrigin| TypedOrigin {
                origin: here(origin.origin),
                ty: origin.ty,
            };
            provenance_coerces(ctx, &at(&actual.origin), &at(&bound.origin))
        };
        let mut mismatch = false;
        let reconciled = held(reconcile_origins(
            ctx,
            [self.asked(found), self.asked(declared), bound],
            &fits,
            &converts,
            &mut mismatch,
        ))?;
        if mismatch {
            return Err(TypeError::OriginIdentityMismatch {
                found: self.printed_type_with_origins(found),
                expected: self.type_with_origins(bound),
            });
        }
        self.held_type(reconciled)
    }

    /// The return annotation a body's `return` re-resolves — a value
    /// return, not a `ref` result's referent — flagged when it is the
    /// rebound annotation of a compiler-generated (`$`-mangled)
    /// specialization.
    pub(in crate::checker) fn body_return_annotation(
        annotation: Option<&Expr>,
        reference: Option<&mojito_ast::ast::OriginSpec>,
        name: &str,
    ) -> Option<(Expr, bool)> {
        value_result(annotation, reference)
            .map(|annotation| (annotation.clone(), name.contains('$')))
    }

    /// Abstract a body-level origin to a signature-relative origin for a
    /// transfer effect. `None` means no caller-side loan is needed
    /// (static/untracked storage) or the origin is not signature-expressible.
    /// Interior paths abstract to their root — a coarser, sound
    /// over-approximation of the transferred loan. A capture-reachable
    /// enclosing owner abstracts to a concrete `Bound` origin (owner ids are
    /// checker-global), grounded where the storage lives.
    pub(in crate::checker) fn abstract_body_origin(
        &self,
        origin: &mojito_types::origin::Origin,
        param_owners: &[mojito_types::origin::OwnerId],
        self_owner: Option<mojito_types::origin::OwnerId>,
    ) -> Option<mojito_types::origin::SigOrigin> {
        use mojito_types::origin::{Origin, SigOrigin};
        match origin {
            Origin::Place(place) => {
                if Some(place.root) == self_owner {
                    return Some(SigOrigin::Self_);
                }
                if let Some(index) = param_owners.iter().position(|owner| *owner == place.root) {
                    return Some(SigOrigin::Param(index));
                }
                self.owner_in_enclosing_scope(place.root).then(|| {
                    SigOrigin::Bound(Origin::Place(mojito_types::origin::OriginPlace {
                        root: place.root,
                        path: Vec::new(),
                    }))
                })
            }
            Origin::SelfParam => Some(SigOrigin::Self_),
            Origin::MutCast(inner, _) => self.abstract_body_origin(inner, param_owners, self_owner),
            Origin::Union(origins) => {
                let members: Vec<_> = origins
                    .iter()
                    .filter_map(|origin| {
                        self.abstract_body_origin(origin, param_owners, self_owner)
                    })
                    .collect();
                match members.len() {
                    0 => None,
                    1 => members.into_iter().next(),
                    _ => Some(SigOrigin::union(members)),
                }
            }
            Origin::Projected(base, path) => self
                .abstract_body_origin(base, param_owners, self_owner)
                .map(|base| SigOrigin::Projected(Box::new(base), path.clone())),
            Origin::Param(_)
            | Origin::Of(_)
            | Origin::Implicit { .. }
            | Origin::Static
            | Origin::Untracked { .. }
            | Origin::UnsafeAny { .. }
            | Origin::Unbound => None,
        }
    }

    pub(in crate::checker) fn aggregate_origin_escapes(&self, origin: OriginKey) -> bool {
        let ctx = self.ctx;
        let Some((base, allowed)) = self.aggregate_escape_contexts.last() else {
            return false;
        };
        if let Some(root) = place_owner(ctx, origin) {
            // An owner registered in no named scope is a materialized
            // borrow-source temporary: frame-local by construction, so it
            // escapes unless explicitly allowed.
            let local = self.owner_scope(root).is_none_or(|scope| scope >= *base);
            return local && !allowed.contains(&root);
        }
        match origin.get(ctx) {
            OriginPayload::Union(origins) => origins
                .iter()
                .any(|origin| self.aggregate_origin_escapes(*origin)),
            OriginPayload::MutCast { operand, .. } => self.aggregate_origin_escapes(*operand),
            _ => false,
        }
    }

    /// Check the `ref` receiver `object` of `call` against its type in
    /// `references`, as any `ref` argument is checked: its place's address
    /// space, the mutability the type demands, and the origin its clause
    /// names, unless the call infers that from the receiver itself.
    pub(in crate::checker) fn check_receiver_ref(
        &self,
        object: &Expr,
        call: &CallArguments<'_>,
        references: &CallReferences,
    ) -> Result<(), TypeError> {
        let Some(reference) = &references.receiver else {
            return Ok(());
        };
        let actual = self.held_ref(&self.receiver_reference_actual(object, reference)?)?;
        self.check_ref_actual(reference, &actual, 0)?;
        self.check_reference_operand(
            call,
            references,
            references.bound(),
            (CalleeArgument::Receiver, reference),
            (object, &actual),
        )
    }

    /// Solve one call's `ref` arguments against `references`: put each
    /// operand's origin in the implicit origin it is lent at, and check every
    /// other operand against its type with those substituted. Returns the
    /// effective conventions, and the origins the call's result is over
    /// ([`Self::call_reference_result`]).
    pub(in crate::checker) fn solve_call_origins(
        &self,
        call: &CallArguments<'_>,
        references: &CallReferences,
    ) -> Result<(Vec<Option<ArgConvention>>, CallOrigins), TypeError> {
        let ctx = self.ctx;
        let mut effective = call.conventions.to_vec();
        // The declaration convention, not the effective alias-checking
        // convention below, determines whether execution needs the caller's
        // place. An immutable `ref` becomes a shared read for conflict
        // checking, but the VM still needs its handle through the call.
        for (slot, convention) in call.conventions.iter().enumerate() {
            if matches!(convention, Some(ArgConvention::Mut | ArgConvention::Ref))
                && let Some(expression) = call.expression(slot)
            {
                self.record_at(expression.source_span()).call_place_use = true;
            }
        }
        let mut origins = CallOrigins {
            lent: references.bound().clone(),
            ..CallOrigins::default()
        };
        let mut actuals = Vec::new();
        for (slot, reference) in references.arguments.iter().enumerate() {
            let (Some(reference), Some(expression)) = (reference, call.expression(slot)) else {
                continue;
            };
            let mut actual = self.held_ref(&self.argument_reference_actual(expression)?)?;
            self.check_ref_actual(reference, &actual, slot)
                .map_err(|error| match error {
                    TypeError::RefMutabilityMismatch { .. } => {
                        TypeError::ImmutableBinding("reference argument".to_string())
                    }
                    error => error,
                })?;
            if let Some(mutable) = known_mutability(ctx, reference) {
                actual.origin =
                    TypedOrigin::new(ctx, actual.origin.origin, OriginMutSlot::Known(mutable));
            }
            if !actual.is_mutable(ctx) {
                effective[slot] = Some(ArgConvention::Imm);
            }
            let argument = CalleeArgument::Regular(slot);
            if let Some(index) = references.inferred_by(ctx, argument, reference) {
                let operand = OriginOperand {
                    origin: actual.origin.origin,
                    mutability: actual.origin.mutability(ctx),
                };
                origins.lent.insert(index, operand);
            }
            actuals.push((slot, reference, expression, actual));
        }
        origins.borrowed = self.borrowed_operands(call, references)?;
        // An argument the callee reaches mutably may redefine every interior
        // origin below the passed place. This is an explicit checked call
        // effect; lowering must not infer it from a generic `Call` place.
        for (slot, convention) in effective.iter().enumerate() {
            if !references.writes_argument(ctx, slot, *convention) {
                continue;
            }
            let Some(expression) = call.expression(slot) else {
                continue;
            };
            let lent = (actuals.iter())
                .find(|(at, ..)| *at == slot)
                .map(|(.., actual)| actual.origin.origin)
                .or_else(|| {
                    (origins.borrowed.iter())
                        .find(|(index, _)| {
                            references.owner(**index) == Some(CalleeArgument::Regular(slot))
                        })
                        .map(|(_, operand)| operand.origin)
                });
            if let Some(origin) = lent {
                let except = match &expression.kind {
                    ExprKind::Identifier(name) if self.lookup_ref_binding(name).is_some() => {
                        self.lookup_owner(name)
                    }
                    _ => None,
                };
                self.record_aggregate_origin_invalidation_except(
                    expression.source_span(),
                    self.held_origin(origin)?,
                    except,
                );
            } else {
                self.record_interior_invalidation(expression.source_span(), expression);
            }
        }
        let mut mutabilities = HashMap::new();
        for (slot, reference, expression, actual) in &actuals {
            let argument = CalleeArgument::Regular(*slot);
            self.check_reference_operand(
                call,
                references,
                &origins.lent,
                (argument, reference),
                (expression, actual),
            )?;
            let mutable = actual.is_mutable(ctx);
            if let Some(parameter) = reference_binder(ctx, reference)
                && references.inferred_by(ctx, argument, reference).is_some()
                && let Some(previous) =
                    mutabilities.insert((parameter.owner.as_str(), parameter.slot), mutable)
                && previous != mutable
            {
                return Err(TypeError::BadCall {
                    func: "reference argument".to_string(),
                    reason:
                        "arguments infer conflicting values for one origin mutability parameter"
                            .to_string(),
                });
            }
        }
        Ok((effective, origins))
    }

    /// The reference the `ref` result of `call` is, over the `origins` the
    /// call solved and the `receiver` a method takes, its referent left for
    /// the call to type. `None` for a call that returns a value.
    pub(in crate::checker) fn call_reference_result(
        &self,
        call: &CallArguments<'_>,
        references: &CallReferences,
        mut origins: CallOrigins,
        receiver: Option<CallReceiver<'_>>,
    ) -> Result<Option<RefType>, TypeError> {
        let ctx = self.ctx;
        let Some(result) = &references.result else {
            return Ok(None);
        };
        let result_mutability = result.origin.mutability(ctx);
        let convention = receiver.and_then(|(_, convention)| convention);
        let named = implicit_origins(ctx, result.origin.origin);
        for argument in named.iter().filter_map(|index| references.owner(*index)) {
            if consumes(call.convention(argument, convention)) {
                return Err(consumed_origin(call, argument, "its result"));
            }
        }
        // A temporary receiver of a `ref[self]`-returning method
        // (`FormatStruct(writer, "P").params(...)`) materializes as an
        // anonymous owned binding, as a temporary bound to a `ref`
        // parameter does: the result borrows that frame-local slot and
        // the temporary lives as long as the statement that chains on it.
        let lent_receiver = receiver
            .map(|(object, _)| self.held_ref(&self.argument_reference_actual(object)?))
            .transpose()?;
        if let Some(actual) = &lent_receiver
            && let Some(index) = (named.iter().copied())
                .find(|index| references.owner(*index) == Some(CalleeArgument::Receiver))
        {
            let mutability = match convention {
                Some(ArgConvention::Ref) => (references.receiver.as_ref())
                    .and_then(|reference| known_mutability(ctx, reference))
                    .map(OriginMutSlot::Known)
                    .or_else(|| actual.origin.mutability(ctx)),
                convention => Some(OriginMutSlot::Known(convention == Some(ArgConvention::Mut))),
            };
            let operand = OriginOperand {
                origin: actual.origin.origin,
                mutability,
            };
            origins.borrowed.insert(index, operand);
        }
        let operand =
            |index: u32| (origins.lent.get(&index)).or_else(|| origins.borrowed.get(&index));
        // A struct origin parameter in the return (`ref[Self.o]`) resolves to
        // the origin the receiver's `ref[o]` field borrows, so the returned
        // reference records a loan on its ultimate source rather than an
        // abstract parameter the loan machinery would drop.
        let at_receiver = |origin: OriginKey| match receiver {
            Some((object, _)) => self.resolve_receiver_origin_arguments(origin, object),
            None => origin,
        };
        // What an origin the call bound no operand to decides by itself:
        // `ref[o]` over `o: Origin[mut=m]` has `m`'s mutability, the receiver
        // instance's `mut` argument, else what the origin there decides, else
        // the receiver's.
        let decided = |origin: OriginKey| {
            let Some(((object, _), actual)) = receiver.zip(lent_receiver.as_ref()) else {
                return held(self.binder_mutability(origin)).map(or_immutable);
            };
            let resolved = at_receiver(origin);
            if decided_read_only(ctx, resolved) {
                return Ok(OriginMutSlot::Known(false));
            }
            if let Some(mutable) = reference_binder(ctx, result)
                .and_then(|binder| self.receiver_bool_argument(object, binder))
            {
                return Ok(OriginMutSlot::Known(mutable));
            }
            let decided =
                self.decided_slot(resolved, &|origin| self.decided_origin_mutability(origin));
            Ok(or_immutable(
                held(decided)?.or_else(|| actual.origin.mutability(ctx)),
            ))
        };
        let unbound = |origin: OriginKey| matches!(origin.get(ctx), OriginPayload::Unbound);
        let mutability = if unbound(result.origin.origin) {
            union_mutability(
                ctx,
                (origins.lent.values()).map(|operand| operand_mutability(operand, &decided)),
            )?
        } else {
            origin_mutability_of(
                ctx,
                result.origin.origin,
                &|index| {
                    operand(index).map_or(Ok(OriginMutSlot::Known(false)), |operand| {
                        operand_mutability(operand, &decided)
                    })
                },
                &decided,
            )?
        };
        let declared = at_receiver(self.bind_pack_origin(result.origin.origin, call)?);
        let origin = if unbound(declared) {
            let mut lent: Vec<_> = origins.lent.iter().collect();
            lent.sort_by_key(|(index, _)| **index);
            union(ctx, lent.into_iter().map(|(_, operand)| operand.origin))
        } else {
            substitute_implicit(ctx, declared, &|index| {
                operand(index)
                    .map(|operand| operand.origin)
                    .or_else(|| references.owner(index).map(|_| union(ctx, [])))
            })
        };
        let mutability = result_mutability
            .filter(|mutability| mutability.known().is_some())
            .unwrap_or(mutability);
        Ok(Some(RefType {
            referent: AstType::none(ctx).0,
            origin: TypedOrigin::new(ctx, origin, mutability),
            address_space: result.address_space.clone(),
        }))
    }

    /// The origin each argument of `call` that is no `ref` lends the `ref`
    /// result naming it, by that argument's implicit origin.
    ///
    /// A by-value carrier the result borrows (`def first_key(c: EntryCursor)
    /// -> ref[c.current().key] Int`, a delegated clause resolved to the
    /// carrier itself) designates storage the carrier borrows, so it lends
    /// what the carrier holds: the executable handle re-roots at that
    /// storage, not at the carrier. One holding nothing lends its own place.
    fn borrowed_operands(
        &self,
        call: &CallArguments<'_>,
        references: &CallReferences,
    ) -> Result<HashMap<u32, OriginOperand>, TypeError> {
        let mut borrowed = HashMap::new();
        let Some(result) = &references.result else {
            return Ok(borrowed);
        };
        for index in implicit_origins(self.ctx, result.origin.origin) {
            let Some(CalleeArgument::Regular(slot)) = references.owner(index) else {
                continue;
            };
            let convention = call.conventions.get(slot).copied().flatten();
            if convention == Some(ArgConvention::Ref) || consumes(convention) {
                continue;
            }
            let Some(expression) = call.expression(slot) else {
                continue;
            };
            let origin = match self.reference_actual(expression) {
                Ok(reference) => {
                    let carried = self.origin_keys(&self.aggregate_origins(expression))?;
                    if carried.is_empty() {
                        self.origin_key(&reference.origin)?
                    } else {
                        union(self.ctx, carried)
                    }
                }
                // A temporary the result borrows (`field(W(3))`) lives as
                // long as the reference, as upstream extends it: lowering
                // stores it in a hidden slot the call reads through,
                // immutably — a read borrow grants no write.
                Err(TypeError::Unsupported(message))
                    if message.contains("reference binding to a non-place expression") =>
                {
                    self.materialized_origin(expression)?
                }
                Err(_) => continue,
            };
            let operand = OriginOperand {
                origin,
                mutability: Some(OriginMutSlot::Known(convention == Some(ArgConvention::Mut))),
            };
            borrowed.insert(index, operand);
        }
        Ok(borrowed)
    }

    /// Check `actual`, the reference `expression` lends the `ref` argument
    /// `argument` of `call`, against `reference`, its type, over the origins
    /// `lent` the call has put in the signature: at no less than its
    /// mutability, at an origin that converts to its origin. An argument the
    /// call infers that origin from fits it.
    fn check_reference_operand(
        &self,
        call: &CallArguments<'_>,
        references: &CallReferences,
        lent: &HashMap<u32, OriginOperand>,
        (argument, reference): (CalleeArgument, &RefType),
        (expression, actual): (&Expr, &RefType),
    ) -> Result<(), TypeError> {
        let ctx = self.ctx;
        if references.inferred_by(ctx, argument, reference).is_some() {
            return Ok(());
        }
        let slot = match argument {
            CalleeArgument::Receiver => 0,
            CalleeArgument::Regular(slot) => slot,
        };
        let over = |operands: &HashMap<u32, OriginOperand>| {
            substitute_implicit(ctx, reference.origin.origin, &|index| {
                operands.get(&index).map(|operand| operand.origin)
            })
        };
        let mismatch = |expected: String| {
            Ok::<_, TypeError>(TypeError::RefOriginMismatch {
                slot,
                ty: self.infer(expression)?.display(self.printer()).to_string(),
                expected,
                actual: spelled_origin(expression)
                    .unwrap_or_else(|| self.printed_origin_key(actual.origin.origin)),
            })
        };
        // An exact origin (`ImmStaticOrigin`, `ImmUntrackedOrigin`,
        // `MutUntrackedOrigin`) binds only an actual carrying that origin: a
        // tracked place does not convert, as upstream. (`*UnsafeAnyOrigin`
        // binds anything.)
        if let Some(expected) =
            exact_origin_mismatch(ctx, over(references.bound()), actual.origin.origin)
        {
            return Err(mismatch(expected.to_string())?);
        }
        let undecided = |_: OriginKey| Ok(OriginMutSlot::Known(false));
        let demanded = origin_mutability_of(
            ctx,
            reference.origin.origin,
            &|index| match (lent.get(&index), references.owner(index)) {
                (Some(operand), _) => operand_mutability(operand, &undecided),
                (None, Some(CalleeArgument::Regular(slot))) => {
                    let convention = call.conventions.get(slot).copied().flatten();
                    Ok(OriginMutSlot::Known(
                        convention == Some(ArgConvention::Mut) || consumes(convention),
                    ))
                }
                (None, _) => Ok(OriginMutSlot::Known(false)),
            },
            &undecided,
        )?;
        // A clause's own cast to an immutable origin asks for no more.
        if known_mutability(ctx, reference) != Some(false)
            && demanded.known() == Some(true)
            && !actual.is_mutable(ctx)
        {
            return Err(TypeError::RefMutabilityMismatch {
                slot,
                ty: self.infer(expression)?.display(self.printer()).to_string(),
            });
        }
        let expected = over(lent);
        let converts = is_untracked(ctx, actual.origin.origin)
            || origin_converts_to(ctx, actual.origin.origin, expected)
            || (self.lent_receiver(expression).is_some()
                && origin_is_declared(ctx, Uniqued::new(ctx, OriginPayload::SelfRef), expected));
        if !converts {
            return Err(mismatch(self.clause_text(call, references, expected))?);
        }
        (implicit_origins(ctx, expected).into_iter())
            .filter_map(|index| references.owner(index))
            .find(|owner| consumes(call.convention(*owner, None)))
            .map_or(Ok(()), |owner| {
                let borrower = format!("the origin of '{}'", call.name(argument));
                Err(consumed_origin(call, owner, &borrower))
            })
    }

    /// `origin`, a clause's at a call, as upstream's diagnostic spells it: an
    /// argument's by its name, a place beneath one and a union as
    /// `origin_of(...)`.
    fn clause_text(
        &self,
        call: &CallArguments<'_>,
        references: &CallReferences,
        origin: OriginKey,
    ) -> String {
        fn place(ctx: &Context, origin: OriginKey, name: &dyn Fn(OriginKey) -> String) -> String {
            let (root, path) = root_and_path(ctx, origin);
            match root.get(ctx) {
                _ if !path.is_empty() && place_owner(ctx, root).is_none() => {
                    path.iter()
                        .fold(place(ctx, root, name), |text, segment| match segment {
                            PayloadSeg::Field(field) => format!("{text}.{field}"),
                            _ => text,
                        })
                }
                OriginPayload::Union(members) => (members.iter())
                    .map(|member| place(ctx, *member, name))
                    .collect::<Vec<_>>()
                    .join(", "),
                _ => name(origin),
            }
        }
        let ctx = self.ctx;
        if implicit_origins(ctx, origin).is_empty() {
            return self.printed_origin_key(origin);
        }
        let text = place(ctx, origin, &|origin| match origin.get(ctx) {
            OriginPayload::Implicit { depth: 0, index } => (references.owner(*index))
                .map_or("argument", |owner| call.name(owner))
                .to_string(),
            _ => self.printed_origin_key(origin),
        });
        match origin.get(ctx) {
            OriginPayload::Implicit { .. } => text,
            _ => format!("origin_of({text})"),
        }
    }

    /// `origin`, a callee's `ref` result's, with its implicit pack origin
    /// (`ref[args.origin]`) bound to the places of the arguments its `read`
    /// collector gathers, as upstream's call binds the collector's
    /// `VariadicPack` origin. A collected temporary the result borrows
    /// (`first(String("q"), s)`, `first(n + 1, s)`) lives as long as the
    /// reference, as at a `read` parameter: lowering stores it in a hidden
    /// slot the pack element reads through, register-passable or not, as
    /// upstream's pack refers to each element where it lies.
    fn bind_pack_origin(
        &self,
        origin: OriginKey,
        call: &CallArguments<'_>,
    ) -> Result<OriginKey, TypeError> {
        if !mentions_pack_binder(self.ctx, origin) {
            return Ok(origin);
        }
        let collected = (call.overflow.iter())
            .map(|&position| {
                let expression = &call.args[position];
                if !crate::checker::places::is_place_expr(expression)
                    && self.infer_reference_value(expression).is_none()
                {
                    let place = self.materialized_origin(expression)?;
                    self.record_at(expression.source_span())
                        .pack_borrowed_temporary = true;
                    return Ok(Some(place));
                }
                (self.reference_actual(expression).ok())
                    .map(|actual| self.origin_key(&actual.origin))
                    .transpose()
            })
            .collect::<Result<Vec<_>, TypeError>>()?;
        let collected = union(self.ctx, collected.into_iter().flatten());
        Ok(substitute_origin_params(self.ctx, origin, &|id| {
            id.is_pack_binder().then_some(collected)
        }))
    }

    /// The origin of the hidden slot the temporary `expression` is
    /// materialized in for a read borrow.
    fn materialized_origin(&self, expression: &Expr) -> Result<OriginKey, TypeError> {
        let place = self.materialize_borrow_place(expression, false)?;
        self.origin_key(&mojito_types::origin::Origin::Place(place))
    }

    /// The receiver `object`'s instance argument for the struct's `Bool`
    /// binder `binder`, when it is one and the instance decides it.
    fn receiver_bool_argument(&self, object: &Expr, binder: &PayloadBinder) -> Option<bool> {
        let applied = self.nominal_struct(self.infer(object).ok()?)?;
        let position = self
            .structs
            .get(applied.symbol.as_str())?
            .params
            .decls()
            .iter()
            .position(|decl| {
                *decl.id().owner == *binder.owner && decl.id().slot as u64 == binder.slot
            })?;
        match applied.args.get(position)? {
            PayloadTyArg::Val(value) => truth(self.ctx, *value),
            _ => None,
        }
    }

    /// Check `actual`, the place passed in argument `slot`, against its type
    /// `reference`: the address space its clause names (`AddressSpace.generic`
    /// when it names none), and the mutability a mutable clause origin
    /// requires.
    fn check_ref_actual(
        &self,
        reference: &RefType,
        actual: &RefType,
        slot: usize,
    ) -> Result<(), TypeError> {
        let ty = || AstType(actual.referent).display(self.printer()).to_string();
        if let (Some(expected), Some(found)) = (
            reference.address_space.known(),
            actual.address_space.known(),
        ) && expected != found
        {
            return Err(TypeError::RefAddressSpaceMismatch {
                slot,
                ty: ty(),
                expected,
                actual: found,
            });
        }
        if reference.is_mutable(self.ctx) && !actual.is_mutable(self.ctx) {
            return Err(TypeError::RefMutabilityMismatch { slot, ty: ty() });
        }
        Ok(())
    }
}

impl Checker<'_> {
    /// Judge a `var` initializer against the explicit origin arguments its
    /// annotation supplied (erased from the resolved type): an
    /// `ImmStaticOrigin` slot rejects any borrowed local place (the `ref`
    /// demand's verdict, [`Self::solve_call_origins`]), and an
    /// `origin_of(place)` slot rejects a value borrowing only other roots.
    /// A value borrowing nothing (a literal view) satisfies any demand.
    pub(in crate::checker) fn check_storage_origin_demands(
        &self,
        context: &str,
        demands: &[(String, mojito_types::origin::Origin)],
        actuals: &[mojito_types::origin::Origin],
    ) -> Result<(), TypeError> {
        let ctx = self.ctx;
        let actuals = self.origin_keys(actuals)?;
        for (parameter, demand) in demands {
            let demand = self.origin_key(demand)?;
            if is_static(ctx, demand) {
                if !actuals.iter().all(|actual| is_static(ctx, *actual)) {
                    return Err(TypeError::Unsupported(
                        "a local place cannot satisfy ImmStaticOrigin".to_string(),
                    ));
                }
            } else if let Some(root) = place_owner(ctx, demand)
                && !actuals.is_empty()
                && !(actuals.iter()).any(|actual| origin_rooted_at(ctx, *actual, root))
            {
                return Err(TypeError::TypeMismatch {
                    expected: format!(
                        "a value borrowing the place named by the '{parameter}' origin \
                             argument"
                    ),
                    found: "a value borrowing a different place".to_string(),
                    context: context.to_string(),
                });
            }
        }
        Ok(())
    }
}

/// Whether an argument of `convention` is consumed by the call.
const fn consumes(convention: Option<ArgConvention>) -> bool {
    matches!(convention, Some(ArgConvention::Var | ArgConvention::Deinit))
}

/// A call whose `borrower` names the origin of `argument`, which the call
/// itself consumes.
fn consumed_origin(
    call: &CallArguments<'_>,
    argument: CalleeArgument,
    borrower: &str,
) -> TypeError {
    TypeError::BadCall {
        func: call.callee.to_string(),
        reason: format!(
            "use of uninitialized value: '{}' is consumed by the call, and {borrower} names it",
            call.name(argument)
        ),
    }
}

/// The mutability of an origin the call bound no operand to.
type DecidedMutability<'d> = &'d dyn Fn(OriginKey) -> Result<OriginMutSlot, TypeError>;

/// The mutability of the signature's `origin`, `implicit` giving an implicit
/// origin's and `decided` any other's: a union is as mutable as every member
/// is, as upstream's `OriginUnionAttr::get` makes it, and a projection as its
/// base.
fn origin_mutability_of(
    ctx: &Context,
    origin: OriginKey,
    implicit: &dyn Fn(u32) -> Result<OriginMutSlot, TypeError>,
    decided: DecidedMutability<'_>,
) -> Result<OriginMutSlot, TypeError> {
    if place_owner(ctx, origin).is_some() {
        return decided(origin);
    }
    let (root, _) = root_and_path(ctx, origin);
    match root.get(ctx) {
        OriginPayload::Implicit { depth: 0, index } => implicit(*index),
        OriginPayload::MutCast { ty, .. } => Ok(or_immutable(
            dyn_cast::<OriginType>(ctx, *ty)
                .and_then(|cast| OriginMutSlot::of_argument(ctx, cast.0.argument(ctx))),
        )),
        OriginPayload::Union(members) => union_mutability(
            ctx,
            (members.iter()).map(|member| origin_mutability_of(ctx, *member, implicit, decided)),
        ),
        _ => decided(root),
    }
}

/// The mutability `operand` is lent at, which `decided` gives for one its
/// origin alone decides.
fn operand_mutability(
    operand: &OriginOperand,
    decided: DecidedMutability<'_>,
) -> Result<OriginMutSlot, TypeError> {
    (operand.mutability.clone()).map_or_else(|| decided(operand.origin), Ok)
}

/// The mutability of a union of origins as mutable as `members`.
fn union_mutability(
    ctx: &Context,
    mut members: impl Iterator<Item = Result<OriginMutSlot, TypeError>>,
) -> Result<OriginMutSlot, TypeError> {
    let Some(first) = members.next() else {
        return Ok(OriginMutSlot::Known(false));
    };
    members.try_fold(first?, |union, member| {
        Ok(or_immutable(union.and(ctx, &member?)))
    })
}

/// `mutability`, or a read-only one where nothing decides it.
fn or_immutable(mutability: Option<OriginMutSlot>) -> OriginMutSlot {
    mutability.unwrap_or(OriginMutSlot::Known(false))
}

/// The closed mutability of `reference`.
fn known_mutability(ctx: &Context, reference: &RefType) -> Option<bool> {
    reference.origin.mutability(ctx)?.known()
}

/// The `mut=` binder that alone decides the mutability of `reference`.
fn reference_binder<'c>(ctx: &'c Context, reference: &RefType) -> Option<&'c PayloadBinder> {
    match reference.origin.mutability(ctx)? {
        OriginMutSlot::Expr(read) => read_binder(ctx, read),
        OriginMutSlot::Known(_) => None,
    }
}

/// Whether `origin`, through its projections, is decided read-only
/// ([`static_mutability`]).
fn decided_read_only(ctx: &Context, origin: OriginKey) -> bool {
    static_mutability(ctx, root_and_path(ctx, origin).0) == Some(false)
}

/// The exact origin `expected` demands when `actual` does not carry it: the
/// static origin needs a static actual; an untracked one needs an untracked
/// actual whose permission covers the demand.
fn exact_origin_mismatch(
    ctx: &Context,
    expected: OriginKey,
    actual: OriginKey,
) -> Option<&'static str> {
    if is_static(ctx, expected) {
        return (!is_static(ctx, actual)).then_some(LangItem::ImmStaticOrigin.name());
    }
    let untracked = |origin: OriginKey| {
        matches!(origin.get(ctx), OriginPayload::Untracked(_))
            .then(|| static_mutability(ctx, origin) == Some(true))
    };
    let mutable = untracked(expected)?;
    let satisfied = untracked(actual).is_some_and(|have| !mutable || have);
    (!satisfied).then_some(if mutable {
        LangItem::MutUntrackedOrigin.name()
    } else {
        LangItem::ImmUntrackedOrigin.name()
    })
}

/// Upstream's `origin_of(<place>)` spelling of an argument's origin, for a
/// place spelled as an identifier or a member chain.
fn spelled_origin(expression: &Expr) -> Option<String> {
    fn place_text(expression: &Expr) -> Option<String> {
        match &expression.kind {
            ExprKind::Identifier(name) => Some(name.clone()),
            ExprKind::Member { object, field } => Some(format!("{}.{field}", place_text(object)?)),
            _ => None,
        }
    }
    place_text(expression).map(|text| format!("origin_of({text})"))
}

/// See [`Checker::reconcile_return_origins`]: walk `found`, `declared`,
/// and the body-resolved `bound` in parallel. A found tail origin that
/// `fits` the bound one takes the declared origin, a tail still left to
/// inference stays as found, and any other tail sets `mismatch`. A found
/// pointer whose provenance `converts` to the bound pointer's, at another
/// origin, takes the declared origin; any other pointer stays as found for
/// the ordinary return coercion to judge.
fn reconcile_origins(
    ctx: &Context,
    [found, declared, bound]: [AstType; 3],
    fits: &dyn Fn(OriginKey, OriginKey) -> bool,
    converts: &dyn Fn(&RefType, &RefType) -> bool,
    mismatch: &mut bool,
) -> Result<AstType, String> {
    if let (Some(found_ref), Some(declared_ref), Some(bound_ref)) = (
        found.pointer_lit_ref(ctx),
        declared.pointer_lit_ref(ctx),
        bound.pointer_lit_ref(ctx),
    ) {
        if !converts(&found_ref, &bound_ref) {
            return Ok(found);
        }
        let mutability = or_immutable(found_ref.origin.mutability(ctx));
        let reference = RefType {
            origin: TypedOrigin::new(ctx, declared_ref.origin.origin, mutability),
            ..found_ref
        };
        return AstType::pointer_over(ctx, &reference)
            .ok_or_else(|| "no `Pointer` holds the declared origin".to_string());
    }
    let each = |[found, declared, bound]: [Vec<AstType>; 3], mismatch: &mut bool| {
        found
            .into_iter()
            .zip(declared)
            .zip(bound)
            .map(|((found, declared), bound)| {
                reconcile_origins(ctx, [found, declared, bound], fits, converts, mismatch)
            })
            .collect::<Result<Vec<_>, _>>()
    };
    if let (Some(found_held), Some(declared), Some(bound)) = (
        found.non_simd_struct(ctx),
        declared.dyn_cast::<StructType>(ctx),
        bound.dyn_cast::<StructType>(ctx),
    ) && !found.is_pointer(ctx)
        && found_held.symbol == declared.symbol
        && declared.symbol == bound.symbol
        && found_held.args.len() == declared.args.len()
        && declared.args.len() == bound.args.len()
    {
        let arguments = reconcile_origin_arguments(
            ctx,
            [&found_held.args, &declared.args, &bound.args],
            fits,
            mismatch,
        )?;
        return Ok(AstType(application(ctx, &found_held.symbol, arguments)));
    }
    // An associated application's origin is part of the projection's
    // identity and, unlike a struct tail, converts to no other origin:
    // `C.IteratorType[origin_of(items)]` is returned as itself, never as
    // the `C.IteratorType[o]` of a `ref[o] items` binder.
    if let (
        Some((found_base, found_name, found_args)),
        Some((declared_base, declared_name, declared_args)),
        Some((bound_base, bound_name, bound_args)),
    ) = (
        associated_parts(ctx, found),
        associated_parts(ctx, declared),
        associated_parts(ctx, bound),
    ) {
        if found_name != declared_name
            || declared_name != bound_name
            || found_args.len() != declared_args.len()
            || declared_args.len() != bound_args.len()
        {
            return Ok(found);
        }
        let same = |actual, bound| order::same_origin(ctx, actual, bound);
        let base = reconcile_origins(
            ctx,
            [found_base, declared_base, bound_base],
            &same,
            &|_, _| false,
            mismatch,
        )?;
        let args = reconcile_origin_arguments(
            ctx,
            [&found_args, &declared_args, &bound_args],
            &same,
            mismatch,
        )?;
        let assoc = ParamTypeBody::Assoc {
            base: base.0,
            name: found_name,
            args,
        };
        return Ok(AstType(ParamType::get(ctx, assoc).into()));
    }
    if let (Some(found_elements), Some(declared), Some(bound)) = (
        found.storage_elements(ctx),
        declared.storage_elements(ctx),
        bound.storage_elements(ctx),
    ) {
        if found_elements.len() != declared.len() || declared.len() != bound.len() {
            return Ok(found);
        }
        let elements = each([found_elements, declared, bound], mismatch)?;
        let elements = elements.into_iter().map(TypeHandle::from).collect();
        return Ok(AstType(LiteralStructType::get(ctx, elements).into()));
    }
    // The public `Tuple` and its generated specialization symbol compare
    // by element (see `coerces`); reconcile the elements in place.
    if let (Some(held), Some(found_elements), Some(declared), Some(bound)) = (
        found.dyn_cast::<StructType>(ctx),
        found.tuple_elements(ctx),
        declared.tuple_elements(ctx),
        bound.tuple_elements(ctx),
    ) && found_elements.len() == declared.len()
        && declared.len() == bound.len()
    {
        let mut elements = each([found_elements, declared, bound], mismatch)?.into_iter();
        let arguments = held
            .args
            .iter()
            .map(|argument| match argument {
                PayloadTyArg::Ty(_) => elements
                    .next()
                    .map_or_else(|| argument.clone(), |element| PayloadTyArg::Ty(element.0)),
                PayloadTyArg::Val(_) | PayloadTyArg::Origin { .. } => argument.clone(),
            })
            .collect();
        return Ok(AstType(application(ctx, &held.symbol, arguments)));
    }
    Ok(found)
}

/// [`reconcile_origins`] over one application's arguments. A pointer type
/// argument is invariant: it never takes a wider origin.
fn reconcile_origin_arguments(
    ctx: &Context,
    [found, declared, bound]: [&[PayloadTyArg]; 3],
    fits: &dyn Fn(OriginKey, OriginKey) -> bool,
    mismatch: &mut bool,
) -> Result<Vec<PayloadTyArg>, String> {
    found
        .iter()
        .zip(declared)
        .zip(bound)
        .map(
            |((found, declared), bound)| match (found, declared, bound) {
                (PayloadTyArg::Ty(found), PayloadTyArg::Ty(declared), PayloadTyArg::Ty(bound)) => {
                    reconcile_origins(
                        ctx,
                        [AstType(*found), AstType(*declared), AstType(*bound)],
                        fits,
                        &|_, _| false,
                        mismatch,
                    )
                    .map(|ty| PayloadTyArg::Ty(ty.0))
                }
                (
                    PayloadTyArg::Origin { origin: actual, .. },
                    PayloadTyArg::Origin { .. },
                    PayloadTyArg::Origin { origin: bound, .. },
                ) => {
                    if matches!(actual.get(ctx), OriginPayload::Unbound) {
                        Ok(found.clone())
                    } else if fits(*actual, *bound) {
                        Ok(declared.clone())
                    } else {
                        *mismatch |= body_place_origin(ctx, *actual);
                        Ok(found.clone())
                    }
                }
                _ => Ok(found.clone()),
            },
        )
        .collect()
}

/// The base, the member's name, and the arguments of an associated type
/// application.
fn associated_parts(ctx: &Context, ty: AstType) -> Option<(AstType, String, Vec<PayloadTyArg>)> {
    match &ty.dyn_cast::<ParamType>(ctx)?.0 {
        ParamTypeBody::Assoc { base, name, args } => {
            Some((AstType(*base), name.clone(), args.clone()))
        }
        _ => None,
    }
}

/// Whether a found tail names the body's own storage — a place, or a union
/// of places — rather than a symbolic origin left from a callee's signature,
/// which the return annotation cannot judge.
fn body_place_origin(ctx: &Context, origin: OriginKey) -> bool {
    match origin.get(ctx) {
        OriginPayload::Union(members) => {
            (members.iter()).all(|member| body_place_origin(ctx, *member))
        }
        OriginPayload::MutCast { operand, .. } => body_place_origin(ctx, *operand),
        _ => place_owner(ctx, origin).is_some(),
    }
}

/// Whether `origin` names a callable's implicit pack origin.
fn mentions_pack_binder(ctx: &Context, origin: OriginKey) -> bool {
    match root_and_path(ctx, origin).0.get(ctx) {
        OriginPayload::Binder(id) | OriginPayload::OriginOf(id) => {
            OriginParamId(*id).is_pack_binder()
        }
        OriginPayload::Union(members) => {
            (members.iter()).any(|member| mentions_pack_binder(ctx, *member))
        }
        OriginPayload::MutCast { operand, .. } => mentions_pack_binder(ctx, *operand),
        _ => false,
    }
}
