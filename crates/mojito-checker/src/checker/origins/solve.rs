//! Per-call origin solving and aggregate-origin escape analysis.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::types::StructType as LiteralStructType;
use mojito_types::origin::{Origin, RefTy};

/// The arguments a call's `ref` contracts name, as its callee declares them.
#[derive(Clone, Copy)]
pub(in crate::checker) struct CalleeArguments<'c> {
    /// The name of each argument after the receiver.
    pub names: &'c [String],
    pub receiver: CalleeReceiver,
}

/// The receiver a callee's contracts name `self`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::checker) enum CalleeReceiver {
    /// A function's or a static method's: none.
    Absent,
    /// A method's or an initializer's, of this convention.
    Passed(Option<ArgConvention>),
}

/// What a `ref` clause that names an argument by its implicit origin asks
/// of its operand.
struct ImplicitClause<'c> {
    /// Whether every argument it names is mutable in the callee.
    mutable: bool,
    /// An argument it names that the call consumes.
    consumed: Option<&'c str>,
}

impl<'c> ImplicitClause<'c> {
    /// What a clause naming the argument `name` of `convention` asks;
    /// `None` for one that has no implicit origin.
    const fn of(name: &'c str, convention: Option<ArgConvention>) -> Option<Self> {
        let (mutable, consumed) = match convention {
            Some(ArgConvention::Ref | ArgConvention::Out) => return None,
            Some(ArgConvention::Var | ArgConvention::Deinit) => (true, Some(name)),
            Some(ArgConvention::Mut) => (true, None),
            None | Some(ArgConvention::Imm) => (false, None),
        };
        Some(Self { mutable, consumed })
    }
}

impl<'c> CalleeArguments<'c> {
    /// The name of the argument in `slot`.
    fn name(&self, slot: usize) -> &'c str {
        self.names.get(slot).map_or("argument", String::as_str)
    }

    /// What the clause origin `origin` asks where it names an argument that
    /// is no `ref` itself, whose origin is an implicit one of the callee's
    /// signature; `None` where it names none.
    fn implicit_clause(
        &self,
        origin: &mojito_types::origin::SigOrigin,
        conventions: &[Option<ArgConvention>],
    ) -> Option<ImplicitClause<'c>> {
        use mojito_types::origin::SigOrigin;
        match origin {
            SigOrigin::Param(slot) => {
                ImplicitClause::of(self.name(*slot), *conventions.get(*slot)?)
            }
            SigOrigin::Self_ => match self.receiver {
                CalleeReceiver::Absent => None,
                CalleeReceiver::Passed(convention) => ImplicitClause::of("self", convention),
            },
            SigOrigin::Projected(base, _) => self.implicit_clause(base, conventions),
            SigOrigin::Union(members) => members
                .iter()
                .filter_map(|member| self.implicit_clause(member, conventions))
                .reduce(|left, right| ImplicitClause {
                    mutable: left.mutable && right.mutable,
                    consumed: left.consumed.or(right.consumed),
                }),
            _ => None,
        }
    }

    /// The clause origin `origin` as upstream's diagnostic spells it: an
    /// argument's by its name, a place beneath one and a union as
    /// `origin_of(...)`.
    fn clause_text(&self, origin: &mojito_types::origin::SigOrigin) -> String {
        use mojito_types::origin::SigOrigin;
        match origin {
            SigOrigin::Param(_) | SigOrigin::Self_ => self.clause_place(origin),
            _ => format!("origin_of({})", self.clause_place(origin)),
        }
    }

    /// The places `origin` names, as `origin_of(...)` lists them.
    fn clause_place(&self, origin: &mojito_types::origin::SigOrigin) -> String {
        use mojito_types::origin::{OriginSeg, SigOrigin};
        match origin {
            SigOrigin::Param(slot) => self.name(*slot).to_string(),
            SigOrigin::Self_ => "self".to_string(),
            SigOrigin::Projected(base, path) => {
                path.iter()
                    .fold(self.clause_place(base), |text, segment| match segment {
                        OriginSeg::Field(field) => format!("{text}.{field}"),
                        _ => text,
                    })
            }
            SigOrigin::Union(members) => members
                .iter()
                .map(|member| self.clause_place(member))
                .collect::<Vec<_>>()
                .join(", "),
            other => substitute_sig_origin(other, &[]).to_string(),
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

    pub(in crate::checker) fn solve_call_origins(
        &self,
        slots: &[ArgSlot],
        conventions: &[Option<ArgConvention>],
        (signatures, return_signature): (
            &[Option<mojito_types::origin::RefSig>],
            Option<&mojito_types::origin::RefSig>,
        ),
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
        callee: CalleeArguments<'_>,
    ) -> Result<
        (
            Vec<Option<ArgConvention>>,
            Option<mojito_types::origin::RefTy>,
        ),
        TypeError,
    > {
        let (conventions, returned, _) = self.solve_call_origins_with_bool_bindings(
            slots,
            conventions,
            (signatures, return_signature, &|_| true),
            args,
            kwargs,
            callee,
        )?;
        Ok((conventions, returned))
    }

    /// Check the receiver `object` against its `ref` contract `signature`
    /// (a method's `self_ref`, its bracket's origins bound), as any `ref`
    /// argument is checked against its clause: its place's address space,
    /// the mutability the clause's origin requires, and an exact or bound
    /// origin. The receiver is argument 0 of `names`' call.
    pub(in crate::checker) fn check_receiver_ref(
        &self,
        object: &Expr,
        signature: &mojito_types::origin::RefSig,
    ) -> Result<(), TypeError> {
        let actual = self.receiver_reference_actual(object, signature)?;
        check_ref_actual(signature, &actual, 0)?;
        let origin_mismatch = |expected: String| TypeError::RefOriginMismatch {
            slot: 0,
            ty: actual.referent.to_string(),
            expected,
            actual: spelled_origin(object).unwrap_or_else(|| actual.origin.to_string()),
        };
        if let Some(expected) = exact_origin_mismatch(&signature.origin, &actual.origin) {
            return Err(origin_mismatch(expected.to_string()));
        }
        // A binder the call left open (`ref[o] self` with no bracket) is
        // the receiver's own origin. A lent receiver's is `origin_of(self)`,
        // which the call's solve binds ([`Self::solving_reference_actual`]).
        if sig_origin_has_bound(&signature.origin) && !sig_origin_has_open_binder(&signature.origin)
        {
            let allowed = substitute_sig_origin(&signature.origin, &[]);
            let lent = self.lent_receiver(object).is_some_and(|_| {
                origin_is_declared(&mojito_types::origin::Origin::SelfParam, &allowed)
            });
            if !lent && !origin_is_declared(&actual.origin, &allowed) {
                return Err(origin_mismatch(self.printed_origin(&allowed)));
            }
        }
        Ok(())
    }

    /// Solve one call's `ref` contracts against its arguments. `contracts`
    /// are the per-slot and result contracts, with the callee's origin
    /// binders the call binds (those `open` admits) bound from the `ref`
    /// arguments naming them ([`bind_ref_binders`]).
    pub(in crate::checker) fn solve_call_origins_with_bool_bindings(
        &self,
        slots: &[ArgSlot],
        conventions: &[Option<ArgConvention>],
        (signatures, return_signature, open): CallRefContracts<'_>,
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
        callee: CalleeArguments<'_>,
    ) -> Result<SolvedCallOrigins, TypeError> {
        use mojito_types::origin::{Mutability, Origin, RefTy, SigMutability};
        let (signatures, return_signature) = bind_ref_binders(signatures, return_signature, open);
        let (signatures, return_signature) = (&signatures[..], return_signature.as_ref());
        let carrier_slots = callee.receiver == CalleeReceiver::Absent;
        let mut effective = conventions.to_vec();
        let mut origins = vec![None; slots.len()];
        let mut mutable = vec![false; slots.len()];
        // The `mut=` binder of a caller's `ref` parameter an argument is
        // reached through, which an `Infer` result inherits when no
        // contributing argument is mutable.
        let mut symbolic = vec![None; slots.len()];
        // The declaration convention, not the effective alias-checking
        // convention below, determines whether execution needs the caller's
        // place. An immutable `ref` becomes a shared read for conflict
        // checking, but the VM still needs its handle through the call.
        for (index, convention) in conventions.iter().enumerate() {
            if !matches!(convention, Some(ArgConvention::Mut | ArgConvention::Ref)) {
                continue;
            }
            let Some(slot) = slots.get(index) else {
                continue;
            };
            let expression = match slot {
                ArgSlot::Positional(position) => &args[*position],
                ArgSlot::Keyword(position) => &kwargs[*position].value,
                ArgSlot::Default => continue,
            };
            self.record_at(expression.source_span()).call_place_use = true;
        }
        for (index, signature) in signatures.iter().enumerate() {
            let Some(signature) = signature else { continue };
            let Some(slot) = slots.get(index) else {
                continue;
            };
            let expression = match slot {
                ArgSlot::Positional(position) => &args[*position],
                ArgSlot::Keyword(position) => &kwargs[*position].value,
                ArgSlot::Default => continue,
            };
            let actual = self.argument_reference_actual(expression)?;
            check_ref_actual(signature, &actual, index).map_err(|error| match error {
                TypeError::RefMutabilityMismatch { .. } => {
                    TypeError::ImmutableBinding("reference argument".to_string())
                }
                error => error,
            })?;
            let is_mutable = actual.mutability == Mutability::Mutable;
            origins[index] = Some(actual.origin);
            if let Mutability::Param(parameter) = actual.mutability
                && matches!(
                    signature.mutability,
                    SigMutability::BoolParam(_) | SigMutability::Infer
                )
            {
                symbolic[index] = Some(Mutability::Param(parameter));
            }
            mutable[index] = match signature.mutability {
                SigMutability::Immutable => false,
                SigMutability::Mutable => true,
                SigMutability::BoolParam(_) | SigMutability::Infer => is_mutable,
            };
            if !mutable[index] {
                effective[index] = Some(ArgConvention::Imm);
            }
        }
        // A by-value carrier parameter the returned reference borrows
        // (`def first_key(c: EntryCursor) -> ref[c.current().key] Int` — a
        // parameter-rooted delegated clause resolved to the carrier itself):
        // the returned reference designates storage the carrier borrows, so
        // it loans the sources the carrier holds (its construction-time
        // origins — upstream's exact origin; the executable handle re-roots
        // at that storage, not at the carrier). A carrier holding nothing
        // falls back to the caller's place itself. Free-function calls only
        // (`carrier_slots`): in a method signature `SigOrigin::Param` indexes
        // the struct's origin binders, not argument slots.
        if let (true, Some(return_signature)) = (carrier_slots, return_signature) {
            for (index, slot) in slots.iter().enumerate() {
                if origins[index].is_some()
                    || !sig_origin_mentions_param(&return_signature.origin, index)
                {
                    continue;
                }
                let expression = match slot {
                    ArgSlot::Positional(position) => &args[*position],
                    ArgSlot::Keyword(position) => &kwargs[*position].value,
                    ArgSlot::Default => continue,
                };
                match self.place_origin(expression) {
                    Ok(origin) => {
                        let carried = self.aggregate_origins(expression);
                        origins[index] = Some(if carried.is_empty() {
                            origin
                        } else {
                            Origin::union(carried)
                        });
                    }
                    // A temporary the result borrows (`field(W(3))`) lives
                    // as long as the reference, as upstream extends it:
                    // lowering stores it in a hidden slot the call reads
                    // through, immutably — a read borrow grants no write.
                    Err(TypeError::Unsupported(message))
                        if message.contains("reference binding to a non-place expression")
                            && self.infer_reference_value(expression).is_none() =>
                    {
                        origins[index] = Some(Origin::Place(
                            self.materialize_borrow_place(expression, false)?,
                        ));
                    }
                    Err(_) => {}
                }
            }
        }
        // An argument the callee reaches mutably may redefine every interior
        // origin below the passed place. This is an explicit checked call
        // effect; lowering must not infer it from a generic `Call` place.
        let contracts = RefContracts::of_parameters(signatures);
        for (index, convention) in effective.iter().enumerate() {
            if !contracts.writes_parameter(index, *convention) {
                continue;
            }
            let Some(slot) = slots.get(index) else {
                continue;
            };
            let expression = match slot {
                ArgSlot::Positional(position) => &args[*position],
                ArgSlot::Keyword(position) => &kwargs[*position].value,
                ArgSlot::Default => continue,
            };
            if let Some(origin) = origins.get(index).and_then(Clone::clone) {
                let except = match &expression.kind {
                    ExprKind::Identifier(name) if self.lookup_ref_binding(name).is_some() => {
                        self.lookup_owner(name)
                    }
                    _ => None,
                };
                self.record_aggregate_origin_invalidation_except(
                    expression.source_span(),
                    origin,
                    except,
                );
            } else {
                self.record_interior_invalidation(expression.source_span(), expression);
            }
        }
        for (index, signature) in signatures.iter().enumerate() {
            // An exact-origin clause (`ImmStaticOrigin`, `ImmUntrackedOrigin`,
            // `MutUntrackedOrigin`) binds only an actual carrying that origin:
            // a tracked place does not convert, as upstream. (`*UnsafeAnyOrigin`
            // binds anything.)
            if let Some(signature) = signature
                && let Some(actual) = origins.get(index).and_then(Option::as_ref)
                && let Some(expected) = exact_origin_mismatch(&signature.origin, actual)
            {
                let expression = match slots.get(index) {
                    Some(ArgSlot::Positional(position)) => Some(&args[*position]),
                    Some(ArgSlot::Keyword(position)) => Some(&kwargs[*position].value),
                    _ => None,
                };
                let ty = expression
                    .map(|expression| self.infer(expression))
                    .transpose()?
                    .map_or_default(|ty| ty.display(self.printer()).to_string());
                return Err(TypeError::RefOriginMismatch {
                    slot: index,
                    ty,
                    expected: expected.to_string(),
                    actual: expression
                        .and_then(spelled_origin)
                        .unwrap_or_else(|| actual.to_string()),
                });
            }
            // A clause naming another argument (`ref [origin_of(a)] b`) binds
            // only storage within that argument's, as at the pin. A method's
            // `SigOrigin::Param` indexes its struct's binders instead.
            if carrier_slots
                && let Some(signature) = signature
                && (0..slots.len()).any(|other| {
                    signatures[other].is_some()
                        && sig_origin_mentions_param(&signature.origin, other)
                })
                && let Some(actual) = origins.get(index).and_then(Option::as_ref)
            {
                let allowed = substitute_sig_origin(&signature.origin, &origins);
                if !origin_converts_to(actual, &allowed) {
                    let expression = match slots.get(index) {
                        Some(ArgSlot::Positional(position)) => &args[*position],
                        Some(ArgSlot::Keyword(position)) => &kwargs[*position].value,
                        _ => continue,
                    };
                    return Err(TypeError::RefOriginMismatch {
                        slot: index,
                        ty: self.infer(expression)?.display(self.printer()).to_string(),
                        expected: self.printed_origin(&allowed),
                        actual: spelled_origin(expression)
                            .unwrap_or_else(|| self.printed_origin(actual)),
                    });
                }
            }
            if let Some(signature) = signature
                && let Some(actual) = origins.get(index).and_then(Option::as_ref)
                && let Some(implicit) = callee.implicit_clause(&signature.origin, conventions)
            {
                let expression = match slots.get(index) {
                    Some(ArgSlot::Positional(position)) => &args[*position],
                    Some(ArgSlot::Keyword(position)) => &kwargs[*position].value,
                    _ => continue,
                };
                let ty = self.infer(expression)?.display(self.printer()).to_string();
                if implicit.mutable && !mutable[index] {
                    return Err(TypeError::RefMutabilityMismatch { slot: index, ty });
                }
                let shared = substitute_sig_origin(&signature.origin, &origins);
                if !matches!(actual, Origin::Untracked { .. } | Origin::UnsafeAny { .. })
                    && !origin_converts_to(actual, &shared)
                {
                    return Err(TypeError::RefOriginMismatch {
                        slot: index,
                        ty,
                        expected: callee.clause_text(&signature.origin),
                        actual: spelled_origin(expression)
                            .unwrap_or_else(|| self.printed_origin(actual)),
                    });
                }
                if let Some(name) = implicit.consumed {
                    return Err(TypeError::BadCall {
                        func: "reference argument".to_string(),
                        reason: format!(
                            "use of uninitialized value: '{name}' is consumed by the call, and the origin of '{}' names it",
                            callee.name(index)
                        ),
                    });
                }
            }
            if let Some(signature) = signature
                && sig_origin_has_bound(&signature.origin)
                && let Some(actual) = origins.get(index).and_then(Option::as_ref)
            {
                let allowed = substitute_sig_origin(&signature.origin, &origins);
                if !origin_converts_to(actual, &allowed) {
                    return Err(TypeError::TypeMismatch {
                        expected: format!("the specialized origin {allowed:?}"),
                        found: format!("the argument origin {actual:?}"),
                        context: "call through an origin-specialized function value".to_string(),
                    });
                }
            }
        }
        let returned = return_signature.map(|signature| {
            let origin = substitute_sig_origin(&signature.origin, &origins);
            let contributes = |i: usize| {
                match &signature.mutability {
                SigMutability::Immutable | SigMutability::Mutable => false,
                SigMutability::BoolParam(parameter) => signatures[i].as_ref().is_some_and(|sig| {
                    matches!(sig.mutability, SigMutability::BoolParam(other) if other == *parameter)
                }),
                SigMutability::Infer => origins[i].is_some(),
            }
            };
            let mutability = match &signature.mutability {
                SigMutability::Immutable => Mutability::Immutable,
                SigMutability::Mutable => Mutability::Mutable,
                SigMutability::BoolParam(_) | SigMutability::Infer => {
                    if (0..slots.len()).any(|i| contributes(i) && mutable[i]) {
                        Mutability::Mutable
                    } else {
                        // Every contributing argument reached through one
                        // bare `ref` parameter carries its binder, as
                        // upstream's result binds `mut` to the argument's.
                        let mut binders = (0..slots.len())
                            .filter(|&i| contributes(i))
                            .map(|i| symbolic[i].clone());
                        match binders.next() {
                            Some(Some(binder))
                                if binders.all(|other| other.as_ref() == Some(&binder)) =>
                            {
                                binder
                            }
                            _ => Mutability::Immutable,
                        }
                    }
                }
            };
            RefTy {
                referent: Ty::none(), // replaced by the caller's declared return type
                origin,
                mutability,
                address_space: signature.address_space.clone(),
            }
        });
        let mut bool_bindings = HashMap::new();
        for (index, signature) in signatures.iter().enumerate() {
            let Some(mojito_types::origin::RefSig {
                mutability: SigMutability::BoolParam(parameter),
                ..
            }) = signature
            else {
                continue;
            };
            if origins.get(index).and_then(Option::as_ref).is_none() {
                continue;
            }
            if let Some(previous) = bool_bindings.insert(*parameter, mutable[index])
                && previous != mutable[index]
            {
                return Err(TypeError::BadCall {
                    func: "reference argument".to_string(),
                    reason:
                        "arguments infer conflicting values for one origin mutability parameter"
                            .to_string(),
                });
            }
        }
        Ok((effective, returned, bool_bindings))
    }

    /// A callee's ref-return signature with its implicit pack origin
    /// (`ref[args.origin]`) bound to the places of the arguments its `read`
    /// collector gathers (`overflow`, positions in `args`), as upstream's
    /// call binds the collector's `VariadicPack` origin.
    pub(in crate::checker) fn bind_ref_sig_pack_origin(
        &self,
        signature: Option<&mojito_types::origin::RefSig>,
        overflow: &[usize],
        args: &[Expr],
    ) -> Result<Option<mojito_types::origin::RefSig>, TypeError> {
        signature
            .map(|signature| {
                Ok(mojito_types::origin::RefSig {
                    origin: self.bind_sig_pack_origin(&signature.origin, overflow, args)?,
                    mutability: signature.mutability.clone(),
                    address_space: signature.address_space.clone(),
                })
            })
            .transpose()
    }

    /// See [`Self::bind_ref_sig_pack_origin`]: bind the pack origin within
    /// one declared signature origin. Only the callee's declaration names
    /// its own pack origin; one reaching the call through an actual is the
    /// caller's. A collected temporary the result borrows
    /// (`first(String("q"), s)`, `first(n + 1, s)`) lives as long as the
    /// reference, as at a `read` parameter: lowering stores it in a hidden
    /// slot the pack element reads through, register-passable or not, as
    /// upstream's pack refers to each element where it lies.
    pub(in crate::checker) fn bind_sig_pack_origin(
        &self,
        signature: &mojito_types::origin::SigOrigin,
        overflow: &[usize],
        args: &[Expr],
    ) -> Result<mojito_types::origin::SigOrigin, TypeError> {
        use mojito_types::origin::Origin;
        if !sig_mentions_pack_binder(signature) {
            return Ok(signature.clone());
        }
        let collected = overflow
            .iter()
            .map(|&position| {
                let expression = &args[position];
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
        Ok(map_sig_bound_origins(signature, &|origin| {
            substitute_origin_params(origin.clone(), &|id| {
                id.is_pack_binder().then(|| collected.clone())
            })
        }))
    }
}

impl Checker<'_> {
    /// Judge a `var` initializer against the explicit origin arguments its
    /// annotation supplied (erased from the resolved type): an
    /// `ImmStaticOrigin` slot rejects any borrowed local place (the `ref`
    /// demand's verdict, `solve_call_origins_with_bool_bindings`), and an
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

/// The declared exact origin `signature` demands when `actual` does not
/// carry it: `Static` needs a static actual; `Untracked { mutable }` needs an
/// untracked actual whose permission covers the demand.
/// Check `actual`, the place passed in argument `slot`, against its `ref`
/// contract `signature`: the address space its clause names
/// (`AddressSpace.generic` when it names none), and the mutability a
/// mutable clause origin requires.
fn check_ref_actual(
    signature: &mojito_types::origin::RefSig,
    actual: &mojito_types::origin::RefTy,
    slot: usize,
) -> Result<(), TypeError> {
    if let (Some(expected), Some(found)) = (
        signature.address_space.known(),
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
    if matches!(
        signature.mutability,
        mojito_types::origin::SigMutability::Mutable
    ) && actual.mutability != mojito_types::origin::Mutability::Mutable
    {
        return Err(TypeError::RefMutabilityMismatch {
            slot,
            ty: actual.referent.to_string(),
        });
    }
    Ok(())
}

/// Whether `signature` names an origin binder a call has not bound.
fn sig_origin_has_open_binder(signature: &mojito_types::origin::SigOrigin) -> bool {
    use mojito_types::origin::SigOrigin;
    match signature {
        SigOrigin::Bound(origin) => origin_has_param(origin),
        SigOrigin::Projected(base, _) => sig_origin_has_open_binder(base),
        SigOrigin::Union(members) => members.iter().any(sig_origin_has_open_binder),
        _ => false,
    }
}

/// Whether `origin` names an origin parameter.
fn origin_has_param(origin: &mojito_types::origin::Origin) -> bool {
    use mojito_types::origin::Origin;
    match origin {
        Origin::Param(_) => true,
        Origin::Union(members) => members.iter().any(origin_has_param),
        Origin::MutCast(inner, _) => origin_has_param(inner),
        _ => false,
    }
}

fn exact_origin_mismatch(
    signature: &mojito_types::origin::SigOrigin,
    actual: &mojito_types::origin::Origin,
) -> Option<&'static str> {
    use mojito_types::origin::{Origin, SigOrigin};
    match signature {
        SigOrigin::Static => {
            (!matches!(actual, Origin::Static)).then_some(LangItem::ImmStaticOrigin.name())
        }
        SigOrigin::Untracked { mutable } => {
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

/// Whether a declared signature origin names the callable's implicit pack
/// origin.
fn sig_mentions_pack_binder(signature: &mojito_types::origin::SigOrigin) -> bool {
    use mojito_types::origin::SigOrigin;
    match signature {
        SigOrigin::Bound(origin) => mentions_pack_binder(origin),
        SigOrigin::Projected(base, _) => sig_mentions_pack_binder(base),
        SigOrigin::Union(members) => members.iter().any(sig_mentions_pack_binder),
        _ => false,
    }
}

/// Rewrite every `Bound` origin within a declared signature origin.
fn map_sig_bound_origins(
    signature: &mojito_types::origin::SigOrigin,
    map: &impl Fn(&mojito_types::origin::Origin) -> mojito_types::origin::Origin,
) -> mojito_types::origin::SigOrigin {
    use mojito_types::origin::SigOrigin;
    match signature {
        SigOrigin::Bound(origin) => SigOrigin::Bound(map(origin)),
        SigOrigin::Projected(base, path) => {
            SigOrigin::Projected(Box::new(map_sig_bound_origins(base, map)), path.clone())
        }
        SigOrigin::Union(members) => SigOrigin::union(
            members
                .iter()
                .map(|member| map_sig_bound_origins(member, map)),
        ),
        other => other.clone(),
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
