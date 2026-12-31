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
use mojito_dialect::kgen::param::boolean::truth;
use mojito_dialect::kgen::param::operator;
use mojito_dialect::kgen::param::order::same_origin;
use mojito_dialect::lit::origin::{
    OriginSetAttr, PayloadIndex, is_untracked, may_overlap, place_owner, places, root_and_path,
    static_mutability, stepped, without_subtree,
};
use mojito_dialect::lit::signature::{AccessContract, NestedOriginAccess};
use mojito_dialect::lit::types::RefType;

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
    pub(in crate::checker) declared: &'a [AstType],
    /// The parameter types this call binds, type parameters substituted.
    pub(in crate::checker) bound: &'a [AstType],
    pub(in crate::checker) references: &'a CallReferences,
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
        (declared, bound): (&'a [AstType], &'a [AstType]),
        references: &'a CallReferences,
        accesses: std::borrow::Cow<'a, AccessContract>,
        collected: Option<&'a CollectedArguments<'a>>,
    ) -> Self {
        Self {
            call,
            name,
            parameter_names,
            declared,
            bound,
            references,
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
    pub(in crate::checker) elements: CollectedElements<'a>,
}

/// Each argument a collector gathers with the types its access carries
/// origins through: the declared element and the type the call binds it to.
pub(in crate::checker) type CollectedElements<'a> = Vec<(&'a Expr, Vec<AstType>)>;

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
    pub(in crate::checker) declared: AstType,
    pub(in crate::checker) bound: AstType,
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
    pub(super) own: Vec<(ParamKey, bool)>,
    pub(super) carried: Vec<(ParamKey, bool)>,
    /// The places the declared parameter type carries, and those the
    /// argument reaches at all, which a refined origin is attributed by;
    /// empty for a callee that refines none.
    pub(super) declared: Vec<ParamKey>,
    pub(super) reached: Vec<ParamKey>,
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

    fn carry(&mut self, ctx: &Context, place: ParamKey, mutable: bool) {
        let place = without_subtree(ctx, place);
        let mutable = mutable && !self.carried_read_only;
        let known = |(known, _): &&mut (ParamKey, bool)| same_origin(ctx, *known, place);
        match self.carried.iter_mut().find(known) {
            Some((_, known_mutable)) => *known_mutable |= mutable,
            None => self.carried.push((place, mutable)),
        }
    }

    pub(super) fn paths(&self) -> impl Iterator<Item = &(ParamKey, bool)> {
        self.own.iter().chain(&self.carried)
    }
}

impl Checker<'_> {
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
            .get(self.ctx, callee)
            .map_or("args", String::as_str)
    }

    /// The arguments `callee`'s positional collector gathers under
    /// `convention`, each with the types its access carries origins through.
    pub(in crate::checker) fn collected_arguments<'a>(
        &'a self,
        (callee, convention): (&str, Option<ArgConvention>),
        elements: CollectedElements<'a>,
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
        element: Option<AstType>,
        positions: &[usize],
        args: &'a [Expr],
        resolve: impl Fn(AstType) -> Result<AstType, TypeError>,
    ) -> Result<CollectedArguments<'a>, TypeError> {
        let elements = self.gathered_elements(element, positions, args, resolve)?;
        Ok(self.collected_arguments(callee, elements))
    }

    /// The arguments a method's positional collector gathers, under the
    /// collector's declared name and convention.
    pub(in crate::checker) fn method_collected_arguments<'a>(
        &self,
        resolved: &'a MethodCallResolution,
        args: &'a [Expr],
    ) -> Result<CollectedArguments<'a>, TypeError> {
        Ok(CollectedArguments {
            name: resolved.variadic_name.as_deref().unwrap_or("args"),
            convention: resolved.variadic_convention,
            elements: self.gathered_elements(
                resolved.variadic_element,
                &resolved.positional_overflow,
                args,
                Ok,
            )?,
        })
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
        resolve: impl Fn(AstType) -> Result<AstType, TypeError>,
    ) -> Result<CollectedArguments<'a>, TypeError> {
        Ok(CollectedArguments {
            name: sig.variadic_name.as_deref().unwrap_or("args"),
            convention: sig.variadic_convention,
            elements: self.gathered_elements(sig.variadic, positions, args, resolve)?,
        })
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
                callee
                    .references
                    .writes_receiver(self.ctx, receiver.convention),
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
            let declared = callee.declared.get(index).copied();
            access.own = self.own_places(
                argument,
                convention,
                callee
                    .references
                    .writes_argument(self.ctx, index, convention),
                (nested, declared),
            );
            self.record_carried_accesses(
                &mut access,
                callee,
                declared,
                callee.bound.get(index).copied(),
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
                    types.first().copied(),
                    types.get(1).copied(),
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
                .map(|set| self.specialized_access_set(set, callee.references, &accesses))
                .collect();
            super::accesses::refine_accesses(self.ctx, &mut accesses, &sets);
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
        declared: Option<AstType>,
        bound: Option<AstType>,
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
            access.declared = access.carried.iter().map(|(place, _)| *place).collect();
        }
        if let Some(bound) = bound {
            self.record_carried_places(access, bound, CarriedSlots::Declared);
        }
        self.record_held_sets(access, argument);
        if refined {
            let reached = access.paths().map(|(place, _)| *place).collect();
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
    pub(in crate::checker) fn designated_places(&self, argument: &Expr) -> Vec<ParamKey> {
        if self.is_owned_subscript(argument) {
            return Vec::new();
        }
        let ctx = &*self.ctx;
        let place = match self.place_origin(argument) {
            Ok(place) if place_owner(ctx, place).is_some() => place,
            Ok(origin) => return places(ctx, origin),
            Err(_) => {
                return self
                    .fact(&argument.source_span(), |facts| {
                        facts.reference_result.as_ref()
                    })
                    .map_or_else(Vec::new, |reference| {
                        places(ctx, reference.origin.uncast(ctx))
                    });
            }
        };
        let owner = place_owner(ctx, place);
        if let Some((element, referents)) = &*self.inplace_element.borrow()
            && Some(*element) == owner
        {
            return project_places(ctx, referents, place);
        }
        let Some(reference) = crate::checker::places::place_path(argument)
            .filter(|(root, _)| self.lookup_owner(root) == owner)
            .and_then(|(root, _)| self.ref_binding(root))
        else {
            return vec![place];
        };
        let referent = reference.origin.uncast(ctx);
        let referents = places(ctx, referent);
        // An untracked reference names no storage the caller tracks.
        if is_untracked(ctx, referent.uncast(ctx)) {
            Vec::new()
        } else if referents.is_empty() {
            vec![place]
        } else {
            project_places(ctx, &referents, place)
        }
    }

    /// Whether accesses to `left` and `right` may reach common storage in
    /// some instance the enclosing scope allows, as upstream's
    /// `ExclusivityChecker` judges a pair of paths.
    pub(super) fn may_alias(&self, left: ParamKey, right: ParamKey) -> bool {
        may_overlap(self.ctx, left, right).is_some_and(|unequal| !self.any_proven_unequal(&unequal))
    }

    /// Whether a mutable path of `access` may alias any path of `other`.
    fn mutably_aliases(&self, access: &ArgumentAccess, other: &ArgumentAccess) -> bool {
        access.paths().any(|(place, mutable)| {
            *mutable
                && other
                    .paths()
                    .any(|(theirs, _)| self.may_alias(*place, *theirs))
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
            self.record_origin_invalidation(call.clone(), *place, None);
        }
    }

    /// Whether the scope's assumptions prove that one of the index `pairs`
    /// is unequal. Only an assumption proves it: the pin keeps `i != i + 1`
    /// undecided, where [`operator::infix`] folds it, so `t[i]` and
    /// `t[i + 1]` may alias.
    fn any_proven_unequal(&self, pairs: &[(PayloadIndex, PayloadIndex)]) -> bool {
        let infix = |op, left, right| operator::infix(self.ctx, op, left, right);
        let read = |index: &PayloadIndex| match index {
            PayloadIndex::Known(index) => {
                let index = PayloadTyArg::Val(ParamKey::int(self.ctx, *index));
                self.bound_key(&index).ok()
            }
            PayloadIndex::Expr(index) => Some(*index),
        };
        pairs
            .iter()
            .filter_map(|(left, right)| {
                infix(InfixOp::Ne, read(left)?, read(right)?)
                    .ok()
                    .filter(|unequal| truth(self.ctx, *unequal).is_none())
            })
            .reduce(|any, unequal| {
                infix(InfixOp::Or, any, unequal)
                    .expect("two residual comparisons are `Bool` operands")
            })
            .is_some_and(|disjoint| self.assumptions_prove(disjoint))
    }

    /// An argument passed by reference (`mut`/`ref`) reaches its own place,
    /// mutably where the callee `writes` it ([`CallReferences::writes_argument`]) and, for a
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
        (nested, declared): (NestedOriginAccess, Option<AstType>),
    ) -> Vec<(ParamKey, bool)> {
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
            .map(|place| (without_subtree(self.ctx, place), mutable))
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
            self.record_carried_places(access, own, CarriedSlots::Sets);
        }
    }

    /// The caller places a type names in `slots`: struct origin tails (a
    /// `mut=True` slot mutably, a `mut=False` slot immutably, a symbolic
    /// `mut=m` or `OriginSet` slot as the place allows), pointer
    /// provenance, and reference origins, recursing through type arguments
    /// and tuples.
    fn record_carried_places(&self, access: &mut ArgumentAccess, ty: AstType, slots: CarriedSlots) {
        if let Some(reference) = ty.dyn_cast::<RefType>(self.ctx) {
            self.record_carried_places(access, AstType(reference.referent), slots);
            if slots != CarriedSlots::Sets
                && let Some(mutability) = reference.origin.mutability(self.ctx)
            {
                self.record_origin_places(
                    access,
                    reference.origin.uncast(self.ctx),
                    mutability.known(),
                );
            }
            return;
        }
        for element in ty.storage_elements(self.ctx).into_iter().flatten() {
            self.record_carried_places(access, element, slots);
        }
        if let Some(applied) = ty.non_pointer_struct(self.ctx) {
            self.record_struct_places(access, &applied, slots);
        } else if let Some(reference) = ty.pointer_lit_ref(self.ctx) {
            self.record_carried_places(access, AstType(reference.referent), slots);
            if slots == CarriedSlots::Declared
                && let Some(mutability) = reference.origin.mutability(self.ctx)
            {
                self.record_origin_places(
                    access,
                    reference.origin.uncast(self.ctx),
                    mutability.known(),
                );
            }
        }
    }

    /// [`Self::record_carried_places`] of the struct application `applied`:
    /// its type arguments' places and those its origin tail names.
    fn record_struct_places(
        &self,
        access: &mut ArgumentAccess,
        applied: &StructType,
        slots: CarriedSlots,
    ) {
        for argument in &applied.args {
            if let PayloadTyArg::Ty(inner) = argument {
                self.record_carried_places(access, AstType(*inner), slots);
            }
        }
        let Some(info) = self.structs.get(self.ctx, &applied.symbol) else {
            return;
        };
        // Upstream's `StringSpan[origin: ImmOrigin]` only ever reads what it
        // views, where the bundled one keeps a `mut` parameter (R1916).
        let read_only = mojito_symbol::symbol::is_stdlib_string_span_struct(&applied.symbol);
        // An origin whose `mut=` binder the instance closes to `False` is
        // only read (`Span[False, T, o]`), whatever its place lends; any
        // other is judged by its place.
        let params = info.params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let read_through = |origin: &DeclaredParam<'_>| {
            let Some(mutability) = params.governing_mutability(self.ctx, origin) else {
                return false;
            };
            (params.aligned(&applied.args).into_iter()).any(|(candidate, argument)| {
                candidate.id() == mutability.id()
                    && matches!(argument, PayloadTyArg::Val(value)
                        if truth(self.ctx, *value) == Some(false))
            })
        };
        let origins = applied.args.iter().filter_map(|argument| match argument {
            PayloadTyArg::Origin(origin) => Some(*origin),
            PayloadTyArg::Ty(_) | PayloadTyArg::Val(_) => None,
        });
        let declared = (params.params().iter()).filter(|param| param.is_origin());
        for (param, origin) in declared.zip(origins) {
            let is_set = param.is_origin_set(self.ctx);
            if is_set {
                access.holds_sets |= slots == CarriedSlots::Declared;
            }
            if is_set != (slots == CarriedSlots::Sets) {
                continue;
            }
            let fixed = || param.declared_mutability(self.ctx)?.known();
            let mutable = if read_only {
                Some(false)
            } else {
                fixed().or_else(|| read_through(param).then_some(false))
            };
            self.record_origin_places(access, origin, mutable);
        }
    }

    fn record_origin_places(
        &self,
        access: &mut ArgumentAccess,
        origin: ParamKey,
        mutable: Option<bool>,
    ) {
        for (place, mutable) in self.origin_places(origin, mutable) {
            access.carry(self.ctx, place, mutable);
        }
    }

    /// The caller places `origin` names, each with whether an access of it
    /// may write: as a mutability cast fixes it, else as `mutable` says,
    /// else as the place's owner allows.
    pub(super) fn origin_places(
        &self,
        origin: ParamKey,
        mutable: Option<bool>,
    ) -> Vec<(ParamKey, bool)> {
        let set = origin.dyn_cast::<OriginSetAttr>(self.ctx);
        let members = (set.map(|set| &set.operands[..])).or_else(|| origin.union_members(self.ctx));
        if let Some(members) = members {
            return (members.iter())
                .flat_map(|member| self.origin_places(*member, mutable))
                .collect();
        }
        if let Some(operand) = origin.cast_operand(self.ctx) {
            return self.origin_places(operand, static_mutability(self.ctx, origin).or(mutable));
        }
        (place_owner(self.ctx, origin).into_iter())
            .map(|owner| {
                (
                    origin,
                    mutable.unwrap_or_else(|| self.owner_is_mutable(owner)),
                )
            })
            .collect()
    }

    /// Each gathered argument at `positions` with the types its access
    /// carries origins through: a pack element binds to its argument's own
    /// checked type, a homogeneous element to the type `resolve` gives it.
    /// A checked argument is read, not retyped: a display argument typed
    /// at its element (`[1, 2]` at `List[Int]`) would otherwise respell
    /// its natural construction.
    fn gathered_elements<'a>(
        &self,
        element: Option<AstType>,
        positions: &[usize],
        args: &'a [Expr],
        resolve: impl Fn(AstType) -> Result<AstType, TypeError>,
    ) -> Result<CollectedElements<'a>, TypeError> {
        let Some(element) = element else {
            return Ok(Vec::new());
        };
        let pack = element.is_pack_spread(self.ctx);
        positions
            .iter()
            .map(|&position| {
                let argument = &args[position];
                let bound = if pack {
                    self.fact(&argument.source_span(), |facts| facts.ty.as_ref())
                        .or_else(|| self.infer(argument).ok())
                } else {
                    Some(resolve(element)?)
                };
                Ok((argument, std::iter::once(element).chain(bound).collect()))
            })
            .collect()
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

/// `place`'s projections, rooted at each of `referents` instead.
fn project_places(ctx: &Context, referents: &[ParamKey], place: ParamKey) -> Vec<ParamKey> {
    let (_, path) = root_and_path(ctx, place);
    referents
        .iter()
        .map(|referent| stepped(ctx, *referent, path.iter().cloned()))
        .collect()
}
