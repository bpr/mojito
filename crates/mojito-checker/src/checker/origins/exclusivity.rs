//! Argument exclusivity over carried origins: a call may not hand one
//! callee a mutable path to some storage through one argument and any path
//! to the same storage through another, whether the path is the argument's
//! own place (a `mut` parameter) or an origin its declared parameter type
//! names (`RefBox[o]`, `List[RefBox[o]]`, a `Pointer[T, o]`), spelled or
//! received through a type argument (`value: T` bound to a `Span[Int,
//! origin_of(xs)]`). Current Mojo rejects `stash(sink,
//! RefBox(Pointer(to=view)))` over `mut sink: List[RefBox[o]], var box:
//! RefBox[o]` this way, and `l.insert(0, Span(xs))` on a `List[Span[Int,
//! origin_of(xs)]]` too. A callee decorated
//! `@__unsafe_nested_origins_read_only` (`List.append`) reaches every origin
//! its argument types carry immutably, so two such paths do not conflict,
//! and one decorated `@__unsafe_nested_origins_read_none` (`rebind_var`)
//! reaches none of them: only its arguments' own places are judged. An
//! `__accesses(...)` clause replaces the default accesses below each origin
//! it names ([`refine_accesses`](super::accesses::refine_accesses)).
//! An argument's own place is the storage its origin names, whatever it is
//! spelled through: the pin rejects `swap_add(r, x)` under `ref r = x`, as it
//! rejects `f(items, items[0])` and `self.bump(self.sizes[0])` over `def
//! bump(self, mut hits: Int)`. Places are field-sensitive: `f(p.a, p.b)`
//! reaches disjoint storage. Two tuple elements at different symbolic
//! indices may be one in some instance, so `f(t[i], t[j])` is rejected
//! unless the scope's assumptions prove `i != j`. Each argument a positional
//! collector (`*args`) gathers is an argument of its own under the collector's name, and a
//! tuple literal is its `Tuple` initializer's call over `var *args`: the pin
//! rejects `show(Span(xs), Span(xs))` and `(Span(xs), Span(xs))` over a
//! `var xs`. A gathered argument read by borrow is held by reference even
//! when its type is trivial, so its own place conflicts with a mutable path
//! to the same storage: the pin rejects `r(x, x)` over `r[*Ts](ref b: Int,
//! *rest: *Ts)`, and `both(k, k)` over `both(mut a: Int, *b: Int)`.
//!
//! A mutable access through a carried origin writes that origin, so an
//! accepted call ends the interior references below it, as upstream's
//! `invalidateOnMutation` ends them for each access of the same
//! `EffectiveCallAccesses`: `f(Pointer(to=xs))` stales `ref r = xs[0]`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::origin::{
    AccessContract, ElementIndex, Mutability, NestedOriginAccess, Origin, OriginPlace, OriginSeg,
    RefSig, SigMutability,
};
use mojito_types::types::TyKind;

/// The declared `ref` contracts of a call's callee, which decide the `ref`
/// arguments it reaches mutably: only an origin the declaration itself makes
/// mutable (`ref[o] b` over `o: MutOrigin`) grants that. A `ref` whose
/// mutability the call infers is an immutable access whatever it is passed,
/// as at the pin, which runs `f(s, s)` over `f(ref b: String, c: String)`.
#[derive(Clone, Copy)]
pub(in crate::checker) struct RefContracts<'a> {
    parameters: &'a [Option<RefSig>],
    receiver: Option<&'a RefSig>,
}

impl<'a> RefContracts<'a> {
    /// The contracts of a callee that takes no receiver.
    pub(in crate::checker) const fn of_parameters(parameters: &'a [Option<RefSig>]) -> Self {
        Self {
            parameters,
            receiver: None,
        }
    }

    pub(in crate::checker) fn of_method(resolved: &'a MethodCallResolution) -> Self {
        Self {
            parameters: &resolved.ref_params,
            receiver: resolved.declared_self_ref.as_ref(),
        }
    }

    /// Whether the callee reaches parameter `index`, passed by
    /// `convention`, mutably.
    pub(in crate::checker) fn writes_parameter(
        self,
        index: usize,
        convention: Option<ArgConvention>,
    ) -> bool {
        writes(
            convention,
            self.parameters.get(index).and_then(Option::as_ref),
        )
    }

    /// Whether the callee reaches its receiver, passed by `convention`,
    /// mutably.
    pub(in crate::checker) fn writes_receiver(self, convention: Option<ArgConvention>) -> bool {
        writes(convention, self.receiver)
    }
}

/// What a call's exclusivity is judged against besides its arguments: the
/// callee's name, its parameter names and types, and how it reaches the
/// origins its argument types carry.
pub(in crate::checker) struct ExclusivityCallee<'a> {
    /// The call's occurrence, which a [`ResultSlot`] is matched against.
    pub(in crate::checker) call: &'a SourceSpan,
    pub(in crate::checker) name: &'a str,
    pub(in crate::checker) parameter_names: &'a [String],
    /// Declared parameter types with the callee's origin binders bound for
    /// this call and its type parameters left abstract.
    pub(in crate::checker) declared: &'a [Ty],
    /// The parameter types this call binds, type parameters substituted.
    pub(in crate::checker) bound: &'a [Ty],
    pub(in crate::checker) references: RefContracts<'a>,
    /// What the callee's signature declares, its origin binders bound for
    /// this call.
    pub(in crate::checker) accesses: std::borrow::Cow<'a, AccessContract>,
    /// The arguments the callee's positional collector gathers.
    pub(in crate::checker) collected: Option<&'a CollectedArguments<'a>>,
    /// The callee is a type's initializer.
    pub(in crate::checker) initializer: bool,
}

impl<'a> ExclusivityCallee<'a> {
    /// A free function's side of the exclusivity rule.
    pub(in crate::checker) const fn of_function(
        (call, name): (&'a SourceSpan, &'a str),
        parameter_names: &'a [String],
        (declared, bound): (&'a [Ty], &'a [Ty]),
        references: &'a [Option<RefSig>],
        accesses: std::borrow::Cow<'a, AccessContract>,
        collected: Option<&'a CollectedArguments<'a>>,
    ) -> Self {
        Self {
            call,
            name,
            parameter_names,
            declared,
            bound,
            references: RefContracts::of_parameters(references),
            accesses,
            collected,
            initializer: false,
        }
    }
}

/// The arguments a positional collector (`*args`) gathers, each judged as an
/// argument of its own under the collector's name.
pub(in crate::checker) struct CollectedArguments<'a> {
    pub(in crate::checker) name: &'a str,
    pub(in crate::checker) convention: Option<ArgConvention>,
    /// Each gathered argument with the types its access carries origins
    /// through: the declared element and the type the call binds it to.
    pub(in crate::checker) elements: Vec<(&'a Expr, Vec<Ty>)>,
}

impl CollectedArguments<'_> {
    /// No collector: a callee that gathers no arguments.
    pub(in crate::checker) const fn none() -> Self {
        Self {
            name: "args",
            convention: None,
            elements: Vec::new(),
        }
    }
}

/// A method call's receiver: its expression and convention, the declared
/// `Self` type with the receiver's origin tail bound, and the receiver's own
/// type.
pub(in crate::checker) struct ExclusivityReceiver<'a> {
    pub(in crate::checker) object: &'a Expr,
    pub(in crate::checker) convention: Option<ArgConvention>,
    pub(in crate::checker) declared: &'a Ty,
    pub(in crate::checker) bound: &'a Ty,
}

/// One declared argument of a callee.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ArgumentSlot {
    Receiver,
    Parameter(usize),
}

/// One argument's access to caller storage: its own place when passed by
/// reference, read by borrow, or moved from, each it may designate when it
/// is a reference to one of several, and the places its type carries.
#[derive(Default)]
pub(super) struct ArgumentAccess {
    pub(super) name: String,
    /// Which of the callee's arguments this is; `None` for one a collector
    /// gathers.
    pub(super) slot: Option<ArgumentSlot>,
    pub(super) own: Vec<(OriginPlace, bool)>,
    pub(super) carried: Vec<(OriginPlace, bool)>,
    /// The places the declared parameter type carries, and those the
    /// argument reaches at all, which a refined origin is attributed by;
    /// empty for a callee that refines none.
    pub(super) declared: Vec<OriginPlace>,
    pub(super) reached: Vec<OriginPlace>,
    /// The callee only reads the places the argument's type carries.
    pub(super) carried_read_only: bool,
    /// A parameter type it fills names an `OriginSet` slot, which carries
    /// the set the argument's own type holds: any set converts to the
    /// slot's, so the binder's solution says nothing of this argument.
    pub(super) holds_sets: bool,
}

impl ArgumentAccess {
    fn new(name: String, slot: Option<ArgumentSlot>, nested: NestedOriginAccess) -> Self {
        Self {
            name,
            slot,
            carried_read_only: nested != NestedOriginAccess::Unrestricted,
            ..Self::default()
        }
    }

    fn carry(&mut self, place: &OriginPlace, mutable: bool) {
        let place = place.without_subtree();
        let mutable = mutable && !self.carried_read_only;
        match self.carried.iter_mut().find(|(known, _)| *known == place) {
            Some((_, known_mutable)) => *known_mutable |= mutable,
            None => self.carried.push((place, mutable)),
        }
    }

    pub(super) fn paths(&self) -> impl Iterator<Item = &(OriginPlace, bool)> {
        self.own.iter().chain(&self.carried)
    }
}

impl Checker {
    /// The within-call aliasing rules of a free call in order: a transferred
    /// value cannot bind a `mut`/`ref` slot (`reject_transfer_into_mutable`),
    /// then this module's exclusivity rule.
    pub(in crate::checker) fn check_free_call_aliasing(
        &self,
        callee: &ExclusivityCallee<'_>,
        conventions: &[Option<ArgConvention>],
        slots: &[ArgSlot],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<(), TypeError> {
        crate::checker::places::reject_transfer_into_mutable(
            callee.name,
            slots,
            conventions,
            args,
            kwargs,
        )?;
        self.bind_mutable_subscript_arguments(callee.name, slots, conventions, args, kwargs)?;
        self.check_argument_origin_exclusivity(callee, None, conventions, slots, args, kwargs)
    }

    /// The name `callee`'s declaration gives its `*args` collector, `args`
    /// for a callee no declaration names.
    pub(in crate::checker) fn collector_name(&self, callee: &str) -> &str {
        self.collector_names
            .get(callee)
            .map_or("args", String::as_str)
    }

    /// The arguments `callee`'s positional collector gathers under
    /// `convention`, each with the types its access carries origins through.
    pub(in crate::checker) fn collected_arguments<'a>(
        &'a self,
        (callee, convention): (&str, Option<ArgConvention>),
        elements: Vec<(&'a Expr, Vec<Ty>)>,
    ) -> CollectedArguments<'a> {
        CollectedArguments {
            name: self.collector_name(callee),
            convention,
            elements,
        }
    }

    /// The arguments a generic callee's positional collector gathers at
    /// `positions`: a pack element binds to its argument's own type, a
    /// homogeneous element to the type the call resolves it to.
    pub(in crate::checker) fn generic_collected_arguments<'a>(
        &'a self,
        callee: (&str, Option<ArgConvention>),
        element: Option<&Ty>,
        positions: &[usize],
        args: &'a [Expr],
        resolve: impl Fn(&Ty) -> Result<Ty, TypeError>,
    ) -> CollectedArguments<'a> {
        let elements = self.gathered_elements(element, positions, args, resolve);
        self.collected_arguments(callee, elements)
    }

    /// The arguments a method's positional collector gathers, under the
    /// collector's declared name and convention.
    pub(in crate::checker) fn method_collected_arguments<'a>(
        &self,
        resolved: &'a MethodCallResolution,
        args: &'a [Expr],
    ) -> CollectedArguments<'a> {
        CollectedArguments {
            name: resolved.variadic_name.as_deref().unwrap_or("args"),
            convention: resolved.variadic_convention,
            elements: self.gathered_elements(
                resolved.variadic_element.as_ref(),
                &resolved.positional_overflow,
                args,
                |element| Ok(element.clone()),
            ),
        }
    }

    /// The arguments a signature's positional collector gathers at
    /// `positions`, under the collector's declared name and convention: a
    /// pack element binds to its argument's own type, a homogeneous element
    /// to the type `resolve` gives it.
    pub(in crate::checker) fn signature_collected_arguments<'a>(
        &self,
        sig: &'a MethodSig,
        positions: &[usize],
        args: &'a [Expr],
        resolve: impl Fn(&Ty) -> Result<Ty, TypeError>,
    ) -> CollectedArguments<'a> {
        CollectedArguments {
            name: sig.variadic_name.as_deref().unwrap_or("args"),
            convention: sig.variadic_convention,
            elements: self.gathered_elements(sig.variadic.as_ref(), positions, args, resolve),
        }
    }

    /// Reject a call two of whose arguments (the receiver included) reach
    /// overlapping caller storage with at least one mutable path, reporting
    /// the first such pair in argument order as current Mojo does.
    ///
    /// An argument carries the origins of its declared parameter type, whose
    /// slots fix their own mutability, and those of the type the call binds
    /// it to, which an origin reaching the callee through a type argument
    /// (`value: T` bound to a `Span[Int, origin_of(xs)]`) appears in only.
    pub(in crate::checker) fn check_argument_origin_exclusivity(
        &self,
        callee: &ExclusivityCallee<'_>,
        receiver: Option<&ExclusivityReceiver<'_>>,
        conventions: &[Option<ArgConvention>],
        slots: &[ArgSlot],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<(), TypeError> {
        let accesses =
            self.effective_call_accesses(callee, receiver, conventions, slots, args, kwargs);
        for (left, first) in accesses.iter().enumerate() {
            for second in &accesses[left + 1..] {
                if first.slot.is_some() && first.slot == second.slot {
                    continue;
                }
                let first_mutable = self.mutably_aliases(first, second);
                let second_mutable = self.mutably_aliases(second, first);
                if !first_mutable && !second_mutable {
                    continue;
                }
                return Err(TypeError::AliasingArguments {
                    first: first.name.clone(),
                    first_mutable,
                    second: second.name.clone(),
                    second_mutable,
                    callee: callee.name.to_string(),
                    initializer: callee.initializer,
                });
            }
        }
        self.check_result_slot(callee, &accesses)?;
        self.record_carried_invalidations(callee.call, &accesses);
        Ok(())
    }

    /// The accesses a call makes of the caller's storage, upstream's
    /// `EffectiveCallAccesses`: each argument's default from its convention
    /// and type, then what the callee's signature declares in its place.
    fn effective_call_accesses(
        &self,
        callee: &ExclusivityCallee<'_>,
        receiver: Option<&ExclusivityReceiver<'_>>,
        conventions: &[Option<ArgConvention>],
        slots: &[ArgSlot],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Vec<ArgumentAccess> {
        let nested = callee.accesses.nested;
        let mut accesses: Vec<ArgumentAccess> = Vec::new();
        if let Some(receiver) = receiver {
            let mut access =
                ArgumentAccess::new("self".to_string(), Some(ArgumentSlot::Receiver), nested);
            access.own = self.own_places(
                receiver.object,
                receiver.convention,
                callee.references.writes_receiver(receiver.convention),
                (nested, Some(receiver.declared)),
            );
            self.record_carried_accesses(
                &mut access,
                callee,
                Some(receiver.declared),
                Some(receiver.bound),
                receiver.object,
            );
            accesses.push(access);
        }
        for (index, slot) in slots.iter().enumerate() {
            let argument = match slot {
                ArgSlot::Positional(position) => &args[*position],
                ArgSlot::Keyword(position) => &kwargs[*position].value,
                ArgSlot::Default => continue,
            };
            let mut access = ArgumentAccess::new(
                callee
                    .parameter_names
                    .get(index)
                    .cloned()
                    .unwrap_or_else(|| format!("arg{index}")),
                Some(ArgumentSlot::Parameter(index)),
                nested,
            );
            let convention = conventions.get(index).copied().flatten();
            let declared = callee.declared.get(index);
            access.own = self.own_places(
                argument,
                convention,
                callee.references.writes_parameter(index, convention),
                (nested, declared),
            );
            self.record_carried_accesses(
                &mut access,
                callee,
                declared,
                callee.bound.get(index),
                argument,
            );
            accesses.push(access);
        }
        if let Some(collected) = callee.collected {
            for (argument, types) in &collected.elements {
                let mut access = ArgumentAccess::new(collected.name.to_string(), None, nested);
                access.own = self.own_places(
                    argument,
                    collected.convention,
                    collected.convention == Some(ArgConvention::Mut),
                    (nested, None),
                );
                self.record_carried_accesses(
                    &mut access,
                    callee,
                    types.first(),
                    types.get(1),
                    argument,
                );
                accesses.push(access);
            }
        }
        if !callee.accesses.sets.is_empty() {
            let sets: Vec<_> = callee
                .accesses
                .sets
                .iter()
                .map(|set| self.specialized_access_set(set, &accesses))
                .collect();
            super::accesses::refine_accesses(&mut accesses, &sets);
        }
        accesses
    }

    /// Record the default accesses through the origins `argument`'s
    /// `declared` and `bound` types carry, and, for a callee that refines
    /// an origin, the places a refinement is attributed by.
    fn record_carried_accesses(
        &self,
        access: &mut ArgumentAccess,
        callee: &ExclusivityCallee<'_>,
        declared: Option<&Ty>,
        bound: Option<&Ty>,
        argument: &Expr,
    ) {
        let refined = !callee.accesses.sets.is_empty();
        let reached = callee.accesses.nested != NestedOriginAccess::UncheckedReadNone;
        if !reached && !refined {
            return;
        }
        if let Some(declared) = declared {
            self.record_carried_places(access, declared, CarriedSlots::Declared);
        }
        if refined {
            access.declared = access
                .carried
                .iter()
                .map(|(place, _)| place.clone())
                .collect();
        }
        if let Some(bound) = bound {
            self.record_carried_places(access, bound, CarriedSlots::Declared);
        }
        self.record_held_sets(access, argument);
        if refined {
            let reached = access.paths().map(|(place, _)| place.clone()).collect();
            access.reached = reached;
        }
        if !reached {
            access.carried.clear();
        }
    }

    /// The caller storage `argument` names: the place its origin designates,
    /// read through a `ref` binding to its referent, each of several for a
    /// reference to one of them (`ref r = x if c else y`, `r.a`), a
    /// reference-returning call's result, and what a pointer points at
    /// (`p[]`, `p[].a`). Empty for a value, a value getter's
    /// result among them, which a `mut` argument writes back once the call
    /// returns, and for a reference of an untracked origin.
    pub(in crate::checker) fn designated_places(&self, argument: &Expr) -> Vec<OriginPlace> {
        if self.is_owned_subscript(argument) {
            return Vec::new();
        }
        if let Some(pointees) = self.pointee_places(argument) {
            return pointees;
        }
        let Ok(place) = self.origin_place(argument) else {
            return self
                .fact(&argument.source_span(), |facts| {
                    facts.reference_result.as_ref()
                })
                .map_or_else(Vec::new, |reference| {
                    reference.origin.places().cloned().collect()
                });
        };
        if let Some((element, referents)) = &*self.inplace_element.borrow()
            && *element == place.root
        {
            return project_places(referents, &place);
        }
        let Some(reference) = crate::checker::places::place_path(argument)
            .filter(|(root, _)| self.lookup_owner(root) == Some(place.root))
            .and_then(|(root, _)| self.lookup_ref_binding(root))
        else {
            return vec![place];
        };
        let referents: Vec<OriginPlace> = reference.origin.places().cloned().collect();
        match reference.origin.uncast() {
            // An untracked reference names no storage the caller tracks.
            Origin::Untracked { .. } | Origin::UnsafeAny { .. } => Vec::new(),
            _ if referents.is_empty() => vec![place],
            _ => project_places(&referents, &place),
        }
    }

    /// Whether accesses to `left` and `right` may reach common storage in
    /// some instance the enclosing scope allows, as upstream's
    /// `ExclusivityChecker` judges a pair of paths.
    pub(super) fn may_alias(&self, left: &OriginPlace, right: &OriginPlace) -> bool {
        left.may_overlap(right)
            .is_some_and(|unequal| !self.any_proven_unequal(&unequal))
    }

    /// Whether a mutable path of `access` may alias any path of `other`.
    fn mutably_aliases(&self, access: &ArgumentAccess, other: &ArgumentAccess) -> bool {
        access.paths().any(|(place, mutable)| {
            *mutable
                && other
                    .paths()
                    .any(|(theirs, _)| self.may_alias(place, theirs))
        })
    }

    /// Record that the call at `call` mutates each place its arguments'
    /// types carry mutably. The code that checks an argument's convention
    /// records the argument's own place.
    fn record_carried_invalidations(&self, call: &SourceSpan, accesses: &[ArgumentAccess]) {
        for (place, _) in accesses
            .iter()
            .flat_map(|access| &access.carried)
            .filter(|(_, mutable)| *mutable)
        {
            self.record_origin_invalidation(call.clone(), place.clone(), None);
        }
    }

    /// Whether the scope's assumptions prove that one of the index `pairs`
    /// is unequal. Only an assumption proves it: the pin keeps `i != i + 1`
    /// undecided, where `ParamContext::infix` folds it, so `t[i]` and
    /// `t[i + 1]` may alias.
    fn any_proven_unequal(&self, pairs: &[(&ElementIndex, &ElementIndex)]) -> bool {
        let context = &self.param_context;
        pairs
            .iter()
            .filter_map(|(left, right)| {
                let left = left.param_expr(context)?;
                let right = right.param_expr(context)?;
                context
                    .infix(InfixOp::Ne, &left, &right)
                    .ok()
                    .filter(|unequal| unequal.as_bool().is_none())
            })
            .reduce(|any, unequal| {
                context
                    .infix(InfixOp::Or, &any, &unequal)
                    .expect("two residual comparisons are `Bool` operands")
            })
            .is_some_and(|disjoint| self.assumptions_prove(&disjoint))
    }

    /// The caller storage a pointer's dereference, or a field below it,
    /// names. `None` for any other expression, and for a pointer whose
    /// origin is no caller place.
    fn pointee_places(&self, expression: &Expr) -> Option<Vec<OriginPlace>> {
        match &expression.kind {
            ExprKind::Member { object, field } => {
                let mut places = self.pointee_places(object)?;
                for place in &mut places {
                    place.path.push(OriginSeg::Field(field.clone()));
                }
                Some(places)
            }
            ExprKind::Index { object, .. } => {
                let pointer = self
                    .fact(&object.source_span(), |facts| facts.ty.as_ref())
                    .or_else(|| self.place_storage_ty(object))?;
                let places: Vec<OriginPlace> = pointer
                    .kind()
                    .pointer_lit_ref()?
                    .origin
                    .places()
                    .cloned()
                    .collect();
                (!places.is_empty()).then_some(places)
            }
            _ => None,
        }
    }

    /// An argument passed by reference (`mut`/`ref`) reaches its own place,
    /// mutably where the callee `writes` it ([`RefContracts`]) and, for a
    /// `ref` one, does not only read (`nested`), and a reference to one of
    /// several places each of them; one read by borrow reaches it
    /// immutably, a `^` lent to a read parameter included; one moved from
    /// (`^` into a consuming parameter) mutably. A non-place argument
    /// reaches no place of its own, nor does one copied into a consuming
    /// parameter, or one a parameter of its `declared` type borrows in a
    /// register ([`Checker::borrowed_in_register`]). A gathered read (no
    /// `declared` type) is held by reference whatever its type.
    fn own_places(
        &self,
        argument: &Expr,
        convention: Option<ArgConvention>,
        writes: bool,
        (nested, declared): (NestedOriginAccess, Option<&Ty>),
    ) -> Vec<(OriginPlace, bool)> {
        let (designator, transferred) = match &argument.kind {
            ExprKind::Transfer(inner) => (inner.as_ref(), true),
            _ => (argument, false),
        };
        let mutable = match convention {
            Some(ArgConvention::Mut) => writes,
            Some(ArgConvention::Ref) => writes && nested == NestedOriginAccess::Unrestricted,
            Some(ArgConvention::Var | ArgConvention::Deinit) if transferred => true,
            Some(ArgConvention::Var | ArgConvention::Deinit | ArgConvention::Out) => {
                return Vec::new();
            }
            Some(ArgConvention::Imm) | None
                if declared.is_some_and(|declared| self.borrowed_in_register(declared)) =>
            {
                return Vec::new();
            }
            Some(ArgConvention::Imm) | None => false,
        };
        self.designated_places(designator)
            .into_iter()
            .map(|place| (place.without_subtree(), mutable))
            .collect()
    }

    /// The places the sets of `argument`'s own type hold, when a parameter
    /// type it fills names an `OriginSet` slot ([`ArgumentAccess::holds_sets`]):
    /// the pin rejects `f(C[x](), C[x]())` over `f[os: OriginSet](c: C[os],
    /// d: C[os])` and a mutable `x`, and accepts `f(C[x](), C[y]())`.
    fn record_held_sets(&self, access: &mut ArgumentAccess, argument: &Expr) {
        if !access.holds_sets {
            return;
        }
        if let Ok(own) = self.infer(argument) {
            self.record_carried_places(access, &own, CarriedSlots::Sets);
        }
    }

    /// The caller places a type names in `slots`: struct origin tails (a
    /// `mut=True` slot mutably, a `mut=False` slot immutably, a symbolic
    /// `mut=m` or `OriginSet` slot as the place allows), pointer
    /// provenance, and reference origins, recursing through type arguments
    /// and tuples.
    fn record_carried_places(&self, access: &mut ArgumentAccess, ty: &Ty, slots: CarriedSlots) {
        match ty.kind() {
            struct_ty if let Some((name, arguments)) = struct_ty.as_non_pointer_struct() => {
                for argument in arguments {
                    if let TyArg::Ty(inner) = argument {
                        self.record_carried_places(access, inner, slots);
                    }
                }
                let Some(info) = self.structs.get(name) else {
                    return;
                };
                // Upstream's `StringSpan[origin: ImmOrigin]` only ever reads
                // what it views, where the bundled one keeps a `mut`
                // parameter (R1916).
                let read_only = mojito_types::types::is_stdlib_string_span_struct(name);
                // An origin whose `mut=` binder the instance closes to
                // `False` is only read (`Span[False, T, o]`), whatever its
                // place lends; any other is judged by its place.
                let read_through = |binder: &mojito_types::param_expr::ParamId| {
                    ParamDecl::aligned_pairs(&info.params, arguments).any(
                        |(candidate, argument)| {
                            candidate.id() == binder && argument.as_bool() == Some(false)
                        },
                    )
                };
                for ((_, decl), origin) in info
                    .origin_decls()
                    .zip(ParamDecl::origin_arguments(arguments))
                {
                    if decl.is_origin_set() {
                        access.holds_sets |= slots == CarriedSlots::Declared;
                    }
                    if decl.is_origin_set() != (slots == CarriedSlots::Sets) {
                        continue;
                    }
                    let mutable = match decl {
                        _ if read_only => Some(false),
                        ParamDecl::Origin {
                            mutability: mojito_types::types::OriginMutability::Fixed(fixed),
                            ..
                        } => Some(*fixed),
                        ParamDecl::Origin {
                            mutability: mojito_types::types::OriginMutability::Binder(binder),
                            ..
                        } if read_through(&binder.id) => Some(false),
                        _ => None,
                    };
                    self.record_origin_places(access, origin, mutable);
                }
            }
            pointer if let Some(reference) = pointer.pointer_lit_ref() => {
                self.record_carried_places(access, &reference.referent, slots);
                if slots == CarriedSlots::Declared
                    && let Some((origin, mutability)) = reference
                        .origin
                        .canonical_pointer_parts(&reference.mutability)
                {
                    self.record_origin_places(access, &origin, mutability.known());
                }
            }
            TyKind::Ref(reference) => {
                self.record_carried_places(access, &reference.referent, slots);
                if slots == CarriedSlots::Sets {
                    return;
                }
                self.record_origin_places(
                    access,
                    &reference.origin,
                    match reference.mutability {
                        Mutability::Mutable => Some(true),
                        Mutability::Immutable => Some(false),
                        Mutability::Param(_) => None,
                    },
                );
            }
            TyKind::Tuple(elements) => {
                for element in elements {
                    self.record_carried_places(access, element, slots);
                }
            }
            _ => {}
        }
    }

    fn record_origin_places(
        &self,
        access: &mut ArgumentAccess,
        origin: &Origin,
        mutable: Option<bool>,
    ) {
        for (place, mutable) in self.origin_places(origin, mutable) {
            access.carry(&place, mutable);
        }
    }

    /// The caller places `origin` names, each with whether an access of it
    /// may write: as a mutability cast fixes it, else as `mutable` says,
    /// else as the place's owner allows.
    pub(super) fn origin_places(
        &self,
        origin: &Origin,
        mutable: Option<bool>,
    ) -> Vec<(OriginPlace, bool)> {
        match origin {
            Origin::Place(place) => vec![(
                place.clone(),
                mutable.unwrap_or_else(|| self.owner_is_mutable(place.root)),
            )],
            Origin::Union(members) => members
                .iter()
                .flat_map(|member| self.origin_places(member, mutable))
                .collect(),
            Origin::MutCast(inner, _) => {
                self.origin_places(inner, origin.static_mutability().or(mutable))
            }
            Origin::Param(_)
            | Origin::Of(_)
            | Origin::SelfParam
            | Origin::Projected(..)
            | Origin::Static
            | Origin::Untracked { .. }
            | Origin::UnsafeAny { .. }
            | Origin::Unbound => Vec::new(),
        }
    }

    /// Each gathered argument at `positions` with the types its access
    /// carries origins through: a pack element binds to its argument's own
    /// checked type, a homogeneous element to the type `resolve` gives it.
    /// A checked argument is read, not retyped: a display argument typed
    /// at its element (`[1, 2]` at `List[Int]`) would otherwise respell
    /// its natural construction.
    fn gathered_elements<'a>(
        &self,
        element: Option<&Ty>,
        positions: &[usize],
        args: &'a [Expr],
        resolve: impl Fn(&Ty) -> Result<Ty, TypeError>,
    ) -> Vec<(&'a Expr, Vec<Ty>)> {
        element.map_or_else(Vec::new, |element| {
            let pack = is_pack_element(element);
            positions
                .iter()
                .map(|&position| {
                    let bound = if pack {
                        self.fact(&args[position].source_span(), |facts| facts.ty.as_ref())
                            .map_or_else(|| self.infer(&args[position]), Ok)
                            .ok()
                    } else {
                        resolve(element).ok()
                    };
                    (
                        &args[position],
                        std::iter::once(element.clone()).chain(bound).collect(),
                    )
                })
                .collect()
        })
    }
}

/// Which origin slots [`Checker::record_carried_places`] reads.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CarriedSlots {
    /// A parameter type's: every slot but an `OriginSet` one, whose
    /// binder's solution is no fact about the argument.
    Declared,
    /// An argument's own type's `OriginSet` slots alone.
    Sets,
}

/// Whether a callee reaches an argument passed by `convention`, declared by
/// `contract` when it is a `ref` one, mutably ([`RefContracts`]).
fn writes(convention: Option<ArgConvention>, contract: Option<&RefSig>) -> bool {
    match convention {
        Some(ArgConvention::Mut) => true,
        Some(ArgConvention::Ref) => {
            contract.is_some_and(|contract| contract.mutability == SigMutability::Mutable)
        }
        _ => false,
    }
}

/// `place`'s projections, rooted at each of `referents` instead.
fn project_places(referents: &[OriginPlace], place: &OriginPlace) -> Vec<OriginPlace> {
    referents
        .iter()
        .map(|referent| OriginPlace {
            root: referent.root,
            path: referent.path.iter().chain(&place.path).cloned().collect(),
        })
        .collect()
}

/// Whether a collector's declared element is a type pack's (`*Ts`), each
/// argument binding an element type of its own.
fn is_pack_element(element: &Ty) -> bool {
    matches!(
        element.kind(),
        TyKind::Param { binder, .. } if binder.name.starts_with('*')
    )
}
