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
//! reaches none of them: only its arguments' own places are judged.
//! Two arguments' *own* places are the syntactic place rule's business
//! (`check_call_aliasing`); this rule judges every pair with a carried origin
//! on at least one side, and a read receiver's own place against every
//! argument's: the pin rejects `self.bump(self.sizes[0])` over `def
//! bump(self, mut hits: Int)`, as it rejects `f(items, items[0])`. Each argument a positional collector (`*args`)
//! gathers is an argument of its own under the collector's name, and a
//! tuple literal is its `Tuple` initializer's call over `var *args`: the pin
//! rejects `show(Span(xs), Span(xs))` and `(Span(xs), Span(xs))` over a
//! `var xs`. A gathered argument read by borrow is held by reference even
//! when its type is trivial, so its own place conflicts with a mutable path
//! to the same storage: the pin rejects `r(x, x)` over `r[*Ts](ref b: Int,
//! *rest: *Ts)`, and `both(k, k)` over `both(mut a: Int, *b: Int)`, which
//! the syntactic place rule never sees since it judges fixed slots only.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::origin::{Mutability, Origin, OriginPlace, places_overlap};
use mojito_types::types::TyKind;

/// How a callee reaches the origins its argument types carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(in crate::checker) enum NestedOrigins {
    /// As each origin allows: a mutable origin is reached mutably.
    AsDeclared,
    /// `@__unsafe_nested_origins_read_only`: immutably, as is a `ref`
    /// argument's own place.
    ReadOnly,
    /// `@__unsafe_nested_origins_read_none`: not at all; a `ref` argument's
    /// own place is still reached immutably.
    ReadNone,
}

impl NestedOrigins {
    pub(in crate::checker) fn of(decorators: &[mojito_ast::ast::Decorator]) -> Self {
        if mojito_ast::ast::is_nested_origins_read_none(decorators) {
            Self::ReadNone
        } else if mojito_ast::ast::is_nested_origins_read_only(decorators) {
            Self::ReadOnly
        } else {
            Self::AsDeclared
        }
    }

    fn read_only(self) -> bool {
        self != Self::AsDeclared
    }

    fn reaches_carried(self) -> bool {
        self != Self::ReadNone
    }
}

/// What a call's exclusivity is judged against besides its arguments: the
/// callee's name, its parameter names and types, and how it reaches the
/// origins its argument types carry.
pub(in crate::checker) struct ExclusivityCallee<'a> {
    pub(in crate::checker) name: &'a str,
    pub(in crate::checker) parameter_names: &'a [String],
    /// Declared parameter types with the callee's origin binders bound for
    /// this call and its type parameters left abstract.
    pub(in crate::checker) declared: &'a [Ty],
    /// The parameter types this call binds, type parameters substituted.
    pub(in crate::checker) bound: &'a [Ty],
    pub(in crate::checker) nested_origins: NestedOrigins,
    /// The arguments the callee's positional collector gathers.
    pub(in crate::checker) collected: Option<&'a CollectedArguments<'a>>,
    /// The callee is a type's initializer.
    pub(in crate::checker) initializer: bool,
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

/// One argument's access to caller storage: its own place when passed by
/// reference or read by borrow, each it may designate when it is a
/// reference to one of several, and the places its type carries.
struct ArgumentAccess {
    name: String,
    own: Vec<(OriginPlace, bool)>,
    /// Its own place is judged here rather than by the syntactic place
    /// rule: a positional collector gathers the argument, or it is a
    /// reference-returning call or a conditional over two places, whose
    /// place no place path names.
    own_judged: bool,
    carried: Vec<(OriginPlace, bool)>,
    /// The callee only reads the places the argument's type carries.
    carried_read_only: bool,
    /// A parameter type it fills names an `OriginSet` slot, which carries
    /// the set the argument's own type holds: any set converts to the
    /// slot's, so the binder's solution says nothing of this argument.
    holds_sets: bool,
}

impl ArgumentAccess {
    const fn new(name: String, carried_read_only: bool) -> Self {
        Self {
            name,
            own: Vec::new(),
            own_judged: false,
            carried: Vec::new(),
            carried_read_only,
            holds_sets: false,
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

    /// Whether a mutable path of `self` overlaps any path of `other`,
    /// other than the two arguments' own places unless one is judged here.
    fn mutably_overlaps(&self, other: &Self) -> bool {
        let judges_own = self.own_judged || other.own_judged;
        let own_mutable = self
            .own
            .iter()
            .filter(|(_, mutable)| *mutable)
            .any(|(place, _)| {
                other
                    .own
                    .iter()
                    .filter(|_| judges_own)
                    .chain(other.carried.iter())
                    .any(|(theirs, _)| places_overlap(place, theirs))
            });
        let carried_mutable =
            self.carried
                .iter()
                .filter(|(_, mutable)| *mutable)
                .any(|(place, _)| {
                    other
                        .own
                        .iter()
                        .map(|(theirs, _)| theirs)
                        .chain(other.carried.iter().map(|(theirs, _)| theirs))
                        .any(|theirs| places_overlap(place, theirs))
                });
        own_mutable || carried_mutable
    }
}

impl Checker {
    /// The within-call aliasing rules of a free call in order: a transferred
    /// value cannot bind a `mut`/`ref` slot (`reject_transfer_into_mutable`),
    /// then the syntactic place rule (`check_call_aliasing`), then this
    /// module's carried-origin rule.
    pub(in crate::checker) fn check_free_call_aliasing(
        &self,
        callee: &ExclusivityCallee<'_>,
        conventions: &[Option<ArgConvention>],
        copied_reads: &[bool],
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
        self.check_call_aliasing(slots, conventions, copied_reads, args, kwargs)?;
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

    /// A free function's side of the exclusivity rule.
    pub(in crate::checker) fn free_callee<'a>(
        &self,
        name: &'a str,
        parameter_names: &'a [String],
        declared: &'a [Ty],
        bound: &'a [Ty],
        collected: Option<&'a CollectedArguments<'a>>,
    ) -> ExclusivityCallee<'a> {
        ExclusivityCallee {
            name,
            parameter_names,
            declared,
            bound,
            nested_origins: if self.nested_origins_read_none_functions.contains(name) {
                NestedOrigins::ReadNone
            } else if self.nested_origins_read_only_functions.contains(name) {
                NestedOrigins::ReadOnly
            } else {
                NestedOrigins::AsDeclared
            },
            collected,
            initializer: false,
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
        let carried = callee.nested_origins.reaches_carried();
        let mut accesses: Vec<ArgumentAccess> = Vec::new();
        if let Some(receiver) = receiver {
            let mut access =
                ArgumentAccess::new("self".to_string(), callee.nested_origins.read_only());
            access.own = self.own_places(
                receiver.object,
                receiver.convention,
                callee.nested_origins.read_only(),
                false,
            );
            // A read receiver's own place is judged here: the syntactic
            // receiver rule (`check_receiver_aliasing`) judges only an
            // exclusive one, and the pin rejects `self.bump(self.n)` over
            // `def bump(self, mut hits: Int)`.
            access.own_judged = matches!(receiver.convention, None | Some(ArgConvention::Imm))
                || self.is_unnamed_reference(receiver.object);
            if carried {
                self.record_carried_places(&mut access, receiver.declared, CarriedSlots::Declared);
                self.record_carried_places(&mut access, receiver.bound, CarriedSlots::Declared);
                self.record_held_sets(&mut access, receiver.object);
            }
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
                callee.nested_origins.read_only(),
            );
            access.own = self.own_places(
                argument,
                conventions.get(index).copied().flatten(),
                callee.nested_origins.read_only(),
                false,
            );
            access.own_judged = self.is_unnamed_reference(argument);
            if carried {
                for parameter in [callee.declared.get(index), callee.bound.get(index)]
                    .into_iter()
                    .flatten()
                {
                    self.record_carried_places(&mut access, parameter, CarriedSlots::Declared);
                }
                self.record_held_sets(&mut access, argument);
            }
            accesses.push(access);
        }
        if let Some(collected) = callee.collected {
            for (argument, types) in &collected.elements {
                let mut access = ArgumentAccess::new(
                    collected.name.to_string(),
                    callee.nested_origins.read_only(),
                );
                access.own_judged = true;
                access.own = self.own_places(
                    argument,
                    collected.convention,
                    callee.nested_origins.read_only(),
                    true,
                );
                if carried {
                    for ty in types {
                        self.record_carried_places(&mut access, ty, CarriedSlots::Declared);
                    }
                    self.record_held_sets(&mut access, argument);
                }
                accesses.push(access);
            }
        }
        for (left, first) in accesses.iter().enumerate() {
            for second in &accesses[left + 1..] {
                let first_mutable = first.mutably_overlaps(second);
                let second_mutable = second.mutably_overlaps(first);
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
        Ok(())
    }

    /// An argument passed by reference (`mut`/`ref`) reaches its own place
    /// mutably, a `ref` one immutably when the callee only reads
    /// (`ref_read_only`), and a reference to one of several places each of
    /// them; a place argument read by borrow reaches it
    /// immutably; a transferred, consumed, or non-place argument reaches no
    /// place of its own, nor does a read of a fixed slot that takes an
    /// independent copy. A `gathered` read is held by reference whatever its
    /// type.
    fn own_places(
        &self,
        argument: &Expr,
        convention: Option<ArgConvention>,
        ref_read_only: bool,
        gathered: bool,
    ) -> Vec<(OriginPlace, bool)> {
        if matches!(argument.kind, ExprKind::Transfer(_)) {
            return Vec::new();
        }
        let places = match self.origin_place(argument) {
            Ok(place) => vec![place],
            Err(_) => self
                .fact(&argument.source_span(), |facts| {
                    facts.reference_result.as_ref()
                })
                .map_or_else(Vec::new, |reference| {
                    reference.origin.places().cloned().collect()
                }),
        };
        if places.is_empty() {
            return Vec::new();
        }
        let mutable = match convention {
            Some(ArgConvention::Mut) => true,
            Some(ArgConvention::Ref) => !ref_read_only,
            Some(ArgConvention::Var | ArgConvention::Deinit | ArgConvention::Out) => {
                return Vec::new();
            }
            Some(ArgConvention::Imm) | None => {
                let copied = !gathered
                    && self
                        .infer(argument)
                        .is_ok_and(|ty| self.call_read_is_independent_copy(&ty));
                if copied {
                    return Vec::new();
                }
                false
            }
        };
        places
            .into_iter()
            .map(|place| (place.without_subtree(), mutable))
            .collect()
    }

    /// Whether `argument` yields a reference no place path names: a
    /// reference-returning call's, or a conditional's over two places.
    fn is_unnamed_reference(&self, argument: &Expr) -> bool {
        crate::checker::places::place_path(argument).is_none()
            && self.infer_reference_value(argument).is_some()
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
        match origin {
            Origin::Place(place) => {
                let mutable = mutable.unwrap_or_else(|| self.owner_is_mutable(place.root));
                access.carry(place, mutable);
            }
            Origin::Union(members) => {
                for member in members {
                    self.record_origin_places(access, member, mutable);
                }
            }
            Origin::MutCast(inner, _) => {
                self.record_origin_places(access, inner, origin.static_mutability().or(mutable));
            }
            Origin::Param(_)
            | Origin::Of(_)
            | Origin::SelfParam
            | Origin::Projected(..)
            | Origin::Static
            | Origin::Untracked { .. }
            | Origin::UnsafeAny { .. }
            | Origin::Unbound => {}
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

/// Whether a collector's declared element is a type pack's (`*Ts`), each
/// argument binding an element type of its own.
fn is_pack_element(element: &Ty) -> bool {
    matches!(
        element.kind(),
        TyKind::Param { binder, .. } if binder.name.starts_with('*')
    )
}
