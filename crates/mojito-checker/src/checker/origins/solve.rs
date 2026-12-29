//! Per-call origin solving and aggregate-origin escape analysis.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::types::StructType as LiteralStructType;
use mojito_types::origin::{Mutability, Origin, RefTy};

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

/// The receiver a callee's body names `self`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::checker) enum CalleeReceiver {
    /// A function's or a static method's: none.
    Absent,
    /// A method's or an initializer's, of this convention.
    Passed(Option<ArgConvention>),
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
    pub(in crate::checker) fn owner_in_enclosing_scope(
        &self,
        owner: mojito_types::origin::OwnerId,
    ) -> bool {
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
        use mojito_types::origin::Origin;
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
        let receiver = self_owner.map(|root| {
            Origin::Place(mojito_types::origin::OriginPlace {
                root,
                path: Vec::new(),
            })
        });
        // The receiver's symbolic origin names its place in the body, and
        // each parameter's clause binder its parameter's place.
        let here = |origin: &Origin| {
            self.clause_binders_in_body(receiver.as_ref().map_or_else(
                || origin.clone(),
                |receiver| super::rebase_self_origin(origin, receiver),
            ))
        };
        let fits = |actual: &Origin, bound: &Origin| {
            let (actual, bound) = (&here(actual), &here(bound));
            actual.coerces_to(bound)
                || match (actual.uncast(), bound.uncast()) {
                    (Origin::Place(place), Origin::SelfParam) => {
                        place.path.is_empty() && self_owner == Some(place.root)
                    }
                    (Origin::Place(place), Origin::Param(_)) => {
                        place.path.is_empty() && is_param_owner(place.root)
                    }
                    (Origin::Place(place), Origin::Place(bound)) => place == bound,
                    (Origin::SelfParam, Origin::Place(bound)) => {
                        bound.path.is_empty() && self_owner == Some(bound.root)
                    }
                    (Origin::Param(_), Origin::Place(bound)) => {
                        bound.path.is_empty() && is_param_owner(bound.root)
                    }
                    _ => false,
                }
        };
        let converts = |actual: &mojito_types::origin::RefTy,
                        bound: &mojito_types::origin::RefTy| {
            mojito_types::origin::provenance_coerces(
                &here(&actual.origin),
                &actual.mutability,
                &here(&bound.origin),
                &bound.mutability,
            )
        };
        let mut mismatch = false;
        let reconciled = held(reconcile_origins(
            &self.seam,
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

    pub(in crate::checker) fn aggregate_origin_escapes(
        &self,
        origin: &mojito_types::origin::Origin,
    ) -> bool {
        use mojito_types::origin::Origin;
        let Some((base, allowed)) = self.aggregate_escape_contexts.last() else {
            return false;
        };
        match origin {
            Origin::Place(place) => {
                let scope = self.owner_scope(place.root);
                match scope {
                    Some(scope) => scope >= *base && !allowed.contains(&place.root),
                    // An owner registered in no named scope is a materialized
                    // borrow-source temporary: frame-local by construction,
                    // so it escapes unless explicitly allowed.
                    None => !allowed.contains(&place.root),
                }
            }
            Origin::Union(origins) => origins
                .iter()
                .any(|origin| self.aggregate_origin_escapes(origin)),
            Origin::MutCast(inner, _) => self.aggregate_origin_escapes(inner),
            Origin::Param(_)
            | Origin::Of(_)
            | Origin::SelfParam
            | Origin::Implicit { .. }
            | Origin::Projected(..)
            | Origin::Static
            | Origin::Untracked { .. }
            | Origin::UnsafeAny { .. }
            | Origin::Unbound => false,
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
        let actual = self.receiver_reference_actual(object, reference)?;
        check_ref_actual(reference, &actual, 0)?;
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
            let mut actual = self.argument_reference_actual(expression)?;
            check_ref_actual(reference, &actual, slot).map_err(|error| match error {
                TypeError::RefMutabilityMismatch { .. } => {
                    TypeError::ImmutableBinding("reference argument".to_string())
                }
                error => error,
            })?;
            if let Some(mutable) = reference.mutability.known() {
                actual.mutability = Mutability::of(mutable);
            }
            if actual.mutability != Mutability::Mutable {
                effective[slot] = Some(ArgConvention::Imm);
            }
            let argument = CalleeArgument::Regular(slot);
            if let Some(index) = references.inferred_by(argument, reference) {
                let operand = OriginOperand {
                    origin: actual.origin.clone(),
                    mutability: Some(actual.mutability.clone()),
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
            if !references.writes_argument(slot, *convention) {
                continue;
            }
            let Some(expression) = call.expression(slot) else {
                continue;
            };
            let lent = (actuals.iter())
                .find(|(at, ..)| *at == slot)
                .map(|(.., actual)| &actual.origin)
                .or_else(|| {
                    (origins.borrowed.iter())
                        .find(|(index, _)| {
                            references.owner(**index) == Some(CalleeArgument::Regular(slot))
                        })
                        .map(|(_, operand)| &operand.origin)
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
                    origin.clone(),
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
            let mutable = actual.mutability == Mutability::Mutable;
            if let Mutability::Param(parameter) = &reference.mutability
                && references.inferred_by(argument, reference).is_some()
                && let Some(previous) = mutabilities.insert(&parameter.id, mutable)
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
    ) -> Result<Option<RefTy>, TypeError> {
        let Some(result) = &references.result else {
            return Ok(None);
        };
        let convention = receiver.and_then(|(_, convention)| convention);
        let named = implicit_origins(&result.origin);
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
            .map(|(object, _)| self.argument_reference_actual(object))
            .transpose()?;
        if let Some(actual) = &lent_receiver
            && let Some(index) = (named.iter().copied())
                .find(|index| references.owner(*index) == Some(CalleeArgument::Receiver))
        {
            let mutability = match convention {
                Some(ArgConvention::Ref) => (references.receiver.as_ref())
                    .and_then(|reference| reference.mutability.known())
                    .map_or_else(|| actual.mutability.clone(), Mutability::of),
                convention => Mutability::of(convention == Some(ArgConvention::Mut)),
            };
            let operand = OriginOperand {
                origin: actual.origin.clone(),
                mutability: Some(mutability),
            };
            origins.borrowed.insert(index, operand);
        }
        let operand =
            |index: u32| (origins.lent.get(&index)).or_else(|| origins.borrowed.get(&index));
        // A struct origin parameter in the return (`ref[Self.o]`) resolves to
        // the origin the receiver's `ref[o]` field borrows, so the returned
        // reference records a loan on its ultimate source rather than an
        // abstract parameter the loan machinery would drop.
        let at_receiver = |origin: Origin| match receiver {
            Some((object, _)) => self.resolve_receiver_origin_arguments(origin, object),
            None => origin,
        };
        // What an origin the call bound no operand to decides by itself:
        // `ref[o]` over `o: Origin[mut=m]` has `m`'s mutability, the receiver
        // instance's `mut` argument, else what the origin there decides, else
        // the receiver's.
        let decided = |origin: &Origin| {
            let Some(((object, _), actual)) = receiver.zip(lent_receiver.as_ref()) else {
                return (self.bound_origin_mutability(origin)).unwrap_or(Mutability::Immutable);
            };
            let resolved = at_receiver(origin.clone());
            if decided_read_only(&resolved) {
                return Mutability::Immutable;
            }
            (result.mutability.binder())
                .and_then(|binder| self.receiver_bool_argument(object, binder))
                .map(Mutability::of)
                .or_else(|| self.decided_origin_mutability(&resolved))
                .unwrap_or_else(|| actual.mutability.clone())
        };
        let mutability = if result.origin == Origin::Unbound {
            union_mutability(
                (origins.lent.values()).map(|operand| operand_mutability(operand, &decided)),
            )
        } else {
            origin_mutability_of(
                &result.origin,
                &|index| {
                    operand(index).map_or(Mutability::Immutable, |operand| {
                        operand_mutability(operand, &decided)
                    })
                },
                &decided,
            )
        };
        let declared = at_receiver(self.bind_pack_origin(&result.origin, call)?);
        let origin = if declared == Origin::Unbound {
            let mut lent: Vec<_> = origins.lent.iter().collect();
            lent.sort_by_key(|(index, _)| **index);
            Origin::union(lent.into_iter().map(|(_, operand)| operand.origin.clone()))
        } else {
            declared.substitute_implicit(&|index| {
                operand(index)
                    .map(|operand| operand.origin.clone())
                    .or_else(|| references.owner(index).map(|_| Origin::Union(Vec::new())))
            })
        };
        Ok(Some(RefTy {
            referent: Ty::none(),
            origin,
            mutability: (result.mutability.known()).map_or(mutability, Mutability::of),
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
        for index in implicit_origins(&result.origin) {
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
                    let carried = self.aggregate_origins(expression);
                    if carried.is_empty() {
                        reference.origin
                    } else {
                        Origin::union(carried)
                    }
                }
                // A temporary the result borrows (`field(W(3))`) lives as
                // long as the reference, as upstream extends it: lowering
                // stores it in a hidden slot the call reads through,
                // immutably — a read borrow grants no write.
                Err(TypeError::Unsupported(message))
                    if message.contains("reference binding to a non-place expression") =>
                {
                    Origin::Place(self.materialize_borrow_place(expression, false)?)
                }
                Err(_) => continue,
            };
            let operand = OriginOperand {
                origin,
                mutability: Some(Mutability::of(convention == Some(ArgConvention::Mut))),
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
        (argument, reference): (CalleeArgument, &RefTy),
        (expression, actual): (&Expr, &RefTy),
    ) -> Result<(), TypeError> {
        if references.inferred_by(argument, reference).is_some() {
            return Ok(());
        }
        let slot = match argument {
            CalleeArgument::Receiver => 0,
            CalleeArgument::Regular(slot) => slot,
        };
        let over = |operands: &HashMap<u32, OriginOperand>| {
            reference.origin.substitute_implicit(&|index| {
                operands.get(&index).map(|operand| operand.origin.clone())
            })
        };
        let mismatch = |expected: String| {
            Ok::<_, TypeError>(TypeError::RefOriginMismatch {
                slot,
                ty: self.infer(expression)?.display(self.printer()).to_string(),
                expected,
                actual: spelled_origin(expression)
                    .unwrap_or_else(|| self.printed_origin(&actual.origin)),
            })
        };
        // An exact origin (`ImmStaticOrigin`, `ImmUntrackedOrigin`,
        // `MutUntrackedOrigin`) binds only an actual carrying that origin: a
        // tracked place does not convert, as upstream. (`*UnsafeAnyOrigin`
        // binds anything.)
        if let Some(expected) = exact_origin_mismatch(&over(references.bound()), &actual.origin) {
            return Err(mismatch(expected.to_string())?);
        }
        let undecided = |_: &Origin| Mutability::Immutable;
        let demanded = origin_mutability_of(
            &reference.origin,
            &|index| match (lent.get(&index), references.owner(index)) {
                (Some(operand), _) => operand_mutability(operand, &undecided),
                (None, Some(CalleeArgument::Regular(slot))) => {
                    let convention = call.conventions.get(slot).copied().flatten();
                    Mutability::of(convention == Some(ArgConvention::Mut) || consumes(convention))
                }
                (None, _) => Mutability::Immutable,
            },
            &undecided,
        );
        if demanded == Mutability::Mutable && actual.mutability != Mutability::Mutable {
            return Err(TypeError::RefMutabilityMismatch {
                slot,
                ty: self.infer(expression)?.display(self.printer()).to_string(),
            });
        }
        let expected = over(lent);
        let converts = actual.origin.is_untracked()
            || origin_converts_to(&actual.origin, &expected)
            || (self.lent_receiver(expression).is_some()
                && origin_is_declared(&Origin::SelfParam, &expected));
        if !converts {
            return Err(mismatch(self.clause_text(call, references, &expected))?);
        }
        (implicit_origins(&expected).into_iter())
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
        origin: &Origin,
    ) -> String {
        fn place(origin: &Origin, name: &dyn Fn(&Origin) -> String) -> String {
            use mojito_types::origin::OriginSeg;
            match origin {
                Origin::Projected(base, path) => {
                    path.iter()
                        .fold(place(base, name), |text, segment| match segment {
                            OriginSeg::Field(field) => format!("{text}.{field}"),
                            _ => text,
                        })
                }
                Origin::Union(members) => (members.iter())
                    .map(|member| place(member, name))
                    .collect::<Vec<_>>()
                    .join(", "),
                other => name(other),
            }
        }
        if implicit_origins(origin).is_empty() {
            return self.printed_origin(origin);
        }
        let text = place(origin, &|origin| match origin {
            Origin::Implicit { depth: 0, index } => (references.owner(*index))
                .map_or("argument", |owner| call.name(owner))
                .to_string(),
            other => self.printed_origin(other),
        });
        match origin {
            Origin::Implicit { .. } => text,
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
        origin: &Origin,
        call: &CallArguments<'_>,
    ) -> Result<Origin, TypeError> {
        if !mentions_pack_binder(origin) {
            return Ok(origin.clone());
        }
        let collected = (call.overflow.iter())
            .map(|&position| {
                let expression = &call.args[position];
                if !crate::checker::places::is_place_expr(expression)
                    && self.infer_reference_value(expression).is_none()
                {
                    let place = self.materialize_borrow_place(expression, false)?;
                    self.record_at(expression.source_span())
                        .pack_borrowed_temporary = true;
                    return Ok(Some(Origin::Place(place)));
                }
                Ok(self
                    .reference_actual(expression)
                    .ok()
                    .map(|actual| actual.origin))
            })
            .collect::<Result<Vec<_>, TypeError>>()?;
        let collected = Origin::union(collected.into_iter().flatten());
        Ok(substitute_origin_params(origin.clone(), &|id| {
            id.is_pack_binder().then(|| collected.clone())
        }))
    }

    /// The receiver `object`'s instance argument for the struct's `Bool`
    /// binder `binder`, when it is one and the instance decides it.
    fn receiver_bool_argument(&self, object: &Expr, binder: &ParamRef) -> Option<bool> {
        let applied = self.nominal_struct(self.infer(object).ok()?)?;
        let arguments = self.held_arguments(&applied.args).ok()?;
        let position = self
            .structs
            .get(applied.symbol.as_str())?
            .params
            .decls()
            .iter()
            .position(|decl| *decl.id() == binder.id)?;
        arguments.get(position)?.as_bool()
    }
}

impl Checker<'_> {
    /// Judge a `var` initializer against the explicit origin arguments its
    /// annotation supplied (erased from the resolved type): an
    /// `ImmStaticOrigin` slot rejects any borrowed local place (the `ref`
    /// demand's verdict, [`Self::solve_call_origins`]), and an
    /// `origin_of(place)` slot rejects a value borrowing only other roots.
    /// A value borrowing nothing (a literal view) satisfies any demand.
    #[allow(
        clippy::unused_self,
        reason = "TODO: make an associated function or use the receiver"
    )]
    pub(in crate::checker) fn check_storage_origin_demands(
        &self,
        context: &str,
        demands: &[(String, mojito_types::origin::Origin)],
        actuals: &[mojito_types::origin::Origin],
    ) -> Result<(), TypeError> {
        use mojito_types::origin::Origin;
        for (parameter, demand) in demands {
            match demand {
                Origin::Static => {
                    if actuals
                        .iter()
                        .any(|actual| !matches!(actual, Origin::Static))
                    {
                        return Err(TypeError::Unsupported(
                            "a local place cannot satisfy ImmStaticOrigin".to_string(),
                        ));
                    }
                }
                Origin::Place(place)
                    if !actuals.is_empty()
                        && !actuals
                            .iter()
                            .any(|actual| origin_rooted_at(actual, place.root)) =>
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
                _ => {}
            }
        }
        Ok(())
    }
}

/// The implicit origins of its signature `origin` names.
fn implicit_origins(origin: &Origin) -> Vec<u32> {
    match origin {
        Origin::Implicit { depth: 0, index } => vec![*index],
        Origin::Projected(base, _) | Origin::MutCast(base, _) => implicit_origins(base),
        Origin::Union(members) => members.iter().flat_map(implicit_origins).collect(),
        _ => Vec::new(),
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

/// The mutability of the signature's `origin`, `implicit` giving an implicit
/// origin's and `decided` any other's: a union is as mutable as every member
/// is, as upstream's `OriginUnionAttr::get` makes it, and a projection as its
/// base.
fn origin_mutability_of(
    origin: &Origin,
    implicit: &dyn Fn(u32) -> Mutability,
    decided: &dyn Fn(&Origin) -> Mutability,
) -> Mutability {
    use mojito_types::types::LitOriginMut;
    match origin {
        Origin::Implicit { depth: 0, index } => implicit(*index),
        Origin::Projected(base, _) => origin_mutability_of(base, implicit, decided),
        Origin::MutCast(_, LitOriginMut::Known(mutable)) => Mutability::of(*mutable),
        Origin::MutCast(_, LitOriginMut::Expr(mutable)) => {
            Mutability::of_bool(mutable).unwrap_or(Mutability::Immutable)
        }
        Origin::Union(members) => union_mutability(
            (members.iter()).map(|member| origin_mutability_of(member, implicit, decided)),
        ),
        other => decided(other),
    }
}

/// The mutability `operand` is lent at, which `decided` gives for one its
/// origin alone decides.
fn operand_mutability(
    operand: &OriginOperand,
    decided: &dyn Fn(&Origin) -> Mutability,
) -> Mutability {
    (operand.mutability.clone()).unwrap_or_else(|| decided(&operand.origin))
}

/// The mutability of a union of origins as mutable as `members`.
fn union_mutability(members: impl Iterator<Item = Mutability>) -> Mutability {
    members
        .reduce(|union, member| union.and(&member).unwrap_or(Mutability::Immutable))
        .unwrap_or(Mutability::Immutable)
}

/// Whether `origin`, through its projections, is decided read-only
/// ([`Origin::static_mutability`]).
fn decided_read_only(origin: &Origin) -> bool {
    match origin {
        Origin::Projected(base, _) => decided_read_only(base),
        origin => origin.static_mutability() == Some(false),
    }
}

/// Check `actual`, the place passed in argument `slot`, against its type
/// `reference`: the address space its clause names (`AddressSpace.generic`
/// when it names none), and the mutability a mutable clause origin requires.
fn check_ref_actual(reference: &RefTy, actual: &RefTy, slot: usize) -> Result<(), TypeError> {
    if let (Some(expected), Some(found)) = (
        reference.address_space.known(),
        actual.address_space.known(),
    ) && expected != found
    {
        return Err(TypeError::RefAddressSpaceMismatch {
            slot,
            ty: actual.referent.to_string(),
            expected,
            actual: found,
        });
    }
    if reference.mutability == Mutability::Mutable && actual.mutability != Mutability::Mutable {
        return Err(TypeError::RefMutabilityMismatch {
            slot,
            ty: actual.referent.to_string(),
        });
    }
    Ok(())
}

/// The exact origin `expected` demands when `actual` does not carry it:
/// `Static` needs a static actual; `Untracked { mutable }` needs an untracked
/// actual whose permission covers the demand.
fn exact_origin_mismatch(expected: &Origin, actual: &Origin) -> Option<&'static str> {
    match expected {
        Origin::Static => {
            (!matches!(actual, Origin::Static)).then_some(LangItem::ImmStaticOrigin.name())
        }
        Origin::Untracked { mutable } => {
            let satisfied =
                matches!(actual, Origin::Untracked { mutable: have } if !*mutable || *have);
            (!satisfied).then_some(if *mutable {
                LangItem::MutUntrackedOrigin.name()
            } else {
                LangItem::ImmUntrackedOrigin.name()
            })
        }
        _ => None,
    }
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
    seam: &Seam<'_>,
    [found, declared, bound]: [AstType; 3],
    fits: &dyn Fn(&Origin, &Origin) -> bool,
    converts: &dyn Fn(&RefTy, &RefTy) -> bool,
    mismatch: &mut bool,
) -> Result<AstType, String> {
    let ctx = seam.ctx();
    if let (Some(found_ref), Some(declared_ref), Some(bound_ref)) = (
        found.pointer_lit_ref(ctx),
        declared.pointer_lit_ref(ctx),
        bound.pointer_lit_ref(ctx),
    ) {
        let found_ref = seam.reference_record(&found_ref)?;
        return if converts(&found_ref, &seam.reference_record(&bound_ref)?) {
            seam.handle(&Ty::pointer_from_lit_ref(&RefTy {
                origin: seam.reference_record(&declared_ref)?.origin,
                ..found_ref
            }))
        } else {
            Ok(found)
        };
    }
    let each = |[found, declared, bound]: [Vec<AstType>; 3], mismatch: &mut bool| {
        found
            .into_iter()
            .zip(declared)
            .zip(bound)
            .map(|((found, declared), bound)| {
                reconcile_origins(seam, [found, declared, bound], fits, converts, mismatch)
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
            seam,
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
        let same = |actual: &Origin, bound: &Origin| actual == bound;
        let base = reconcile_origins(
            seam,
            [found_base, declared_base, bound_base],
            &same,
            &|_, _| false,
            mismatch,
        )?;
        let args = reconcile_origin_arguments(
            seam,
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
    seam: &Seam<'_>,
    [found, declared, bound]: [&[PayloadTyArg]; 3],
    fits: &dyn Fn(&Origin, &Origin) -> bool,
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
                        seam,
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
                    let actual = seam.origin(*actual)?;
                    if matches!(actual, Origin::Unbound) {
                        Ok(found.clone())
                    } else if fits(&actual, &seam.origin(*bound)?) {
                        Ok(declared.clone())
                    } else {
                        *mismatch |= body_place_origin(&actual);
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
fn body_place_origin(origin: &mojito_types::origin::Origin) -> bool {
    use mojito_types::origin::Origin;
    match origin {
        Origin::Place(_) => true,
        Origin::Union(members) => members.iter().all(body_place_origin),
        Origin::MutCast(inner, _) => body_place_origin(inner),
        _ => false,
    }
}

/// Whether `origin` names a callable's implicit pack origin.
fn mentions_pack_binder(origin: &mojito_types::origin::Origin) -> bool {
    use mojito_types::origin::Origin;
    match origin {
        Origin::Param(id) | Origin::Of(id) => id.is_pack_binder(),
        Origin::Union(members) => members.iter().any(mentions_pack_binder),
        Origin::MutCast(inner, _) | Origin::Projected(inner, _) => mentions_pack_binder(inner),
        _ => false,
    }
}
