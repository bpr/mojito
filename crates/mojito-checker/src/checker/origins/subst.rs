//! Sig-origin lowering and substitution: projection, instantiation,
//! binding, and call-through translation.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use std::borrow::Cow;

use mojito_checked::ast_type::AstType;
use mojito_dialect::kgen::param::boolean::{read_binder, truth};
use mojito_dialect::kgen::param::{ParamKey, PayloadBinder};
use mojito_dialect::kgen::parameter_evaluator::{origin_raised_into, raised_into};
use mojito_dialect::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use mojito_dialect::kgen::types::{
    FuncType, GeneratorType, ParamType, ParamTypeBody, StructType as LiteralStructType,
};
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::origin::{
    OriginKey, OwnerId, PayloadSeg, TypedOrigin, binder_origin, is_specialized_within,
    is_symbolic_cast, is_untracked, mut_cast, origin_of, origin_parameter, overlaps, place_owner,
    place_parts, places, pointer_parts, projected_binder, reference_mutability, replace_origins,
    reprojected, root_and_path, same_step, static_mutability, step, stepped, symbolic_cast,
    try_replace_origins, uncast, union, without_subtree,
};
use mojito_dialect::lit::types::{OriginMutSlot, OriginType, RefPackType, RefType, StructType};
use mojito_dialect::types::{PayloadTyArg, dyn_cast};
use pliron::context::Context;
use pliron::r#type::TypeHandle;

/// The mutability a parametric (`Origin[mut=mut]`) origin binder takes when
/// bound to an origin ([`OriginBindings::inferred`]): one the origin's
/// context decides, a binder of the scope it names included
/// ([`crate::checker::Checker::rooted_binder_mutability`]); `None` leaves
/// its `mut` to what the bound origin alone decides.
pub(in crate::checker) type BinderMutability<'a> =
    &'a dyn Fn(ParamRef, OriginKey) -> Option<OriginMutSlot>;

/// What one origin substitution ([`replace_struct_origins`]) binds:
/// each origin binder's origin, and the `mut` its implicit value binder
/// (upstream's `m` in `o: Origin[mut=m]`) takes with it — a `Bool`,
/// another binder's `mut`, or a symbolic cast's expression — as upstream
/// infers `m` with the origin and substitutes both at once.
#[derive(Clone, Debug, Default)]
pub(in crate::checker) struct OriginBindings {
    pub(in crate::checker) origins: HashMap<ParamRef, OriginKey>,
    pub(in crate::checker) mutabilities: HashMap<ParamRef, ParamKey>,
    /// The `mut=` binder of the bound list that governs each origin binder
    /// (`m` in `o: Origin[mut=m]`), whose read in a type binds with its
    /// origin ([`Self::govern`]).
    governing: HashMap<ParamId, ParamRef>,
    /// The closed `mut` an argument's application bound to each `mut=`
    /// binder its parameter's slot reads (`Span[m, T, o]` against
    /// `Span[True, Int, origin_of(xs)]` binds `m` to `True`), by binder,
    /// until [`Self::govern`] learns which origin each governs.
    pub(in crate::checker) read_mutabilities: HashMap<ParamId, ParamKey>,
    /// Whether [`Self::govern`] learned the bound list, so `governing`
    /// names every `mut=` binder the list declares.
    listed: bool,
    /// The bound binders whose origin is already an `Origin[mut=False]`
    /// value as its context decides it ([`Self::infer_mutabilities`]): a
    /// read argument's place, an immutable binder. Such an origin binds a
    /// `mut=False` binder as itself, with no `ImmOrigin` conversion
    /// ([`Self::bind_member_origin`]).
    immutable: std::collections::HashSet<ParamRef>,
}

impl OriginBindings {
    /// `origins` with no binder's `mut` decided: an application whose
    /// `mut` reads a bound binder keeps that binder.
    pub(in crate::checker) fn of_origins(origins: HashMap<ParamRef, OriginKey>) -> Self {
        Self {
            origins,
            mutabilities: HashMap::new(),
            governing: HashMap::new(),
            read_mutabilities: HashMap::new(),
            listed: false,
            immutable: std::collections::HashSet::new(),
        }
    }

    /// Know each `mut=` binder of the bound list `params` by the origin
    /// binder it governs, so a type reading that binder (`Span[m, T, o]`
    /// over `o: Origin[mut=m]`) takes the `mut` the origin binds with, as
    /// upstream substitutes `m` with `o`.
    pub(in crate::checker) fn govern(&mut self, ctx: &Context, params: &DeclaredParams<'_>) {
        self.listed = true;
        self.governing
            .extend(params.mutability_params().filter_map(|mutability| {
                let governed = params.governed_origin_position(ctx, mutability)?;
                Some((
                    mutability.param_id(),
                    params.params()[governed].origin_reference()?,
                ))
            }));
        for (binder, value) in std::mem::take(&mut self.read_mutabilities) {
            if let Some(origin) = self.governing.get(&binder) {
                self.mutabilities.entry(origin.clone()).or_insert(value);
            }
        }
    }

    /// `origins`, each binder's `mut` inferred from the origin it binds
    /// ([`inferred_mut_argument`]).
    pub(in crate::checker) fn inferred(
        ctx: &Context,
        origins: HashMap<ParamRef, OriginKey>,
        binder_mutability: BinderMutability<'_>,
    ) -> Self {
        let mut bindings = Self::of_origins(origins);
        bindings.infer_mutabilities(ctx, binder_mutability);
        bindings
    }

    /// Decide the `mut` of every bound binder that has none yet
    /// ([`inferred_mut_argument`]), and learn which bound origins are
    /// already immutable ([`Self::immutable`]) whatever `mut` their binder
    /// takes.
    pub(in crate::checker) fn infer_mutabilities(
        &mut self,
        ctx: &Context,
        binder_mutability: BinderMutability<'_>,
    ) {
        for (id, origin) in &self.origins {
            let bound = bound_origin_mutability(ctx, id.clone(), *origin, binder_mutability);
            if bound == Some(OriginMutSlot::Known(false)) {
                self.immutable.insert(id.clone());
            }
            if !self.mutabilities.contains_key(id)
                && let Some(value) = inferred_mut_argument(ctx, *origin, bound)
            {
                self.mutabilities.insert(id.clone(), value);
            }
        }
    }

    /// The origin each parameter is bound to, one of type `Origin[mut=False]`
    /// to an origin of that type ([`Self::bind_member_origin`]).
    pub(in crate::checker) fn solutions(&self, ctx: &Context) -> Vec<(ParamId, OriginKey)> {
        (self.origins.iter())
            .map(|(id, origin)| (id.id.clone(), self.converted(ctx, id, *origin)))
            .collect()
    }

    /// Whether nothing is bound.
    pub(in crate::checker) fn is_empty(&self) -> bool {
        self.origins.is_empty()
    }

    /// The `mut` binder `id` is bound with, as a reference's mutability:
    /// `None` when undecided or a symbolic cast's expression.
    pub(in crate::checker) fn mutability(
        &self,
        ctx: &Context,
        id: &ParamRef,
    ) -> Option<OriginMutSlot> {
        let cast = |origin: &OriginKey| is_symbolic_cast(ctx, *origin);
        if self.origins.get(id).is_some_and(cast) {
            return None;
        }
        reference_mutability(ctx, *self.mutabilities.get(id)?)
    }

    /// The origin binder of the bound list whose `mut` the `mut=` binder
    /// `binder` reads ([`Self::govern`]). Without the list, `root`, the
    /// bound binder a pointer or reference reading it is rooted in:
    /// `Pointer[m, T, o]` over `o: Origin[mut=m]` spells `o`'s `mut` as
    /// `m`. With it, a binder no origin of the list governs (a receiver's
    /// `Self.mut`) is no bound binder's.
    fn governed(&self, binder: &PayloadBinder, root: Option<ParamRef>) -> Option<ParamRef> {
        (self.governing.get(&binder.param_id()).cloned())
            .or_else(|| root.filter(|id| !self.listed && self.origins.contains_key(id)))
    }

    /// `origin` with each bound binder but the one `held` substituted.
    fn bind_origin(&self, ctx: &Context, origin: OriginKey, held: Option<&ParamRef>) -> OriginKey {
        substitute_origin_params(ctx, origin, &|id| {
            (held != Some(&id))
                .then(|| self.origins.get(&id).copied())
                .flatten()
        })
    }

    /// An associated application's origin argument with what this binds
    /// substituted. A binder bound at `mut=False` (an `ImmOrigin` binder)
    /// over an origin not already immutable binds as the `ImmOrigin(...)`
    /// of its origin, as upstream converts the argument to a value of the
    /// binder's `Origin[mut=False]` type (`IteratorType[False,
    /// ImmOrigin(l)]`); an immutable one ([`Self::immutable`], a read
    /// argument's place) is that type already and binds as itself. The
    /// member's own `mut=` argument beside it ([`Self::bound_mut`])
    /// is its own.
    fn bind_member_origin(&self, ctx: &Context, origin: OriginKey) -> OriginKey {
        let (id, place) = match origin.get(ctx) {
            OriginPayload::Binder(id) => (ParamRef::from(id), false),
            OriginPayload::OriginOf(id) => (ParamRef::from(id), true),
            _ => return self.bind_origin(ctx, origin, None),
        };
        self.origins.get(&id).map_or(origin, |bound| {
            let bound = if place {
                origin_of(ctx, *bound)
            } else {
                *bound
            };
            self.converted(ctx, &id, bound)
        })
    }

    /// `origin`, what the parameter `id` is bound to, as a value of the
    /// parameter's type: at `mut=False`, the `ImmOrigin(...)` of an origin
    /// that is not immutable already.
    fn converted(&self, ctx: &Context, id: &ParamRef, origin: OriginKey) -> OriginKey {
        let fixed = (self.mutabilities.get(id)).and_then(|value| truth(ctx, *value));
        if fixed == Some(false) && !self.immutable.contains(id) {
            mut_cast(ctx, origin, OriginMutSlot::Known(false))
        } else {
            origin
        }
    }

    /// These bindings as the part `walk` is at names them, whose signatures
    /// name a parameter outside them so many further out, and may redeclare
    /// one.
    fn raised_into<R: ParameterReplacer>(
        &self,
        walk: &Replacing<'_, R>,
    ) -> Result<Self, ParamError> {
        let inside = |id: &ParamRef| {
            let id = ParamRef {
                id: id.id.inside(walk.signatures()),
                name: id.name.clone(),
            };
            (walk.outside(&PayloadBinder::from_ref(&id)).is_some()).then_some(id)
        };
        Ok(Self {
            origins: (self.origins.iter())
                .filter_map(|(id, origin)| Some((inside(id)?, *origin)))
                .map(|(id, origin)| Ok((id, origin_raised_into(walk, origin)?)))
                .collect::<Result<_, ParamError>>()?,
            mutabilities: (self.mutabilities.iter())
                .filter_map(|(id, value)| Some((inside(id)?, *value)))
                .map(|(id, value)| Ok((id, raised_into(walk, value)?)))
                .collect::<Result<_, ParamError>>()?,
            governing: (self.governing.iter())
                .filter_map(|(mutability, id)| {
                    Some((mutability.inside(walk.signatures()), inside(id)?))
                })
                .collect(),
            read_mutabilities: HashMap::new(),
            listed: self.listed,
            immutable: self.immutable.iter().filter_map(inside).collect(),
        })
    }

    /// What this binds the `mut` that the `mut` argument `value` reads to:
    /// the read of the `mut=` binder governing a bound origin
    /// ([`Self::governed`]), a pointer's rooted in `root`.
    fn bound_mut(
        &self,
        ctx: &Context,
        value: ParamKey,
        root: Option<ParamRef>,
    ) -> Option<ParamKey> {
        let governed = self.governed(read_binder(ctx, value)?, root)?;
        self.mutabilities.get(&governed).copied()
    }

    /// The type `ty` of an origin argument with what this binds substituted,
    /// as [`Self::bound_mut`] binds the `mut` argument beside it.
    fn bound_origin_type(&self, ctx: &Context, ty: TypeHandle) -> TypeHandle {
        let slot = dyn_cast::<OriginType>(ctx, ty).map(|ty| ty.0.clone());
        let Some(OriginMutSlot::Expr(read)) = slot else {
            return ty;
        };
        (self.bound_mut(ctx, read, None))
            .and_then(|bound| OriginMutSlot::of_argument(ctx, bound))
            .map_or(ty, |slot| OriginType::get(ctx, slot).into())
    }

    /// The binder whose `mut` a pointer's `mut` argument `value` reads, its
    /// origin rooted in `root`, when this leaves it undecided: the pointer's
    /// origin stays unbound, which would otherwise pair a bound origin
    /// with the callee's own `mut`.
    fn undecided_mut_binder(
        &self,
        ctx: &Context,
        value: ParamKey,
        root: Option<ParamRef>,
    ) -> Option<ParamRef> {
        self.governed(read_binder(ctx, value)?, root)
            .filter(|id| self.origins.contains_key(id) && !self.mutabilities.contains_key(id))
    }

    /// A reference's origin and mutability with what this binds
    /// substituted, unchanged when no pointer holds the result. A symbolic
    /// mutability takes the `mut` of the bound origin binder its `mut=`
    /// binder governs ([`Self::govern`]), else of the bound binder the
    /// reference is rooted in, as `Pointer[m, T, o]` over `o:
    /// Origin[mut=m]` spells it.
    fn bind_reference(&self, ctx: &Context, reference: &TypedOrigin) -> TypedOrigin {
        let Some(mutability) = reference.mutability(ctx) else {
            return reference.clone();
        };
        let governed = match &mutability {
            OriginMutSlot::Expr(read) => read_binder(ctx, *read)
                .and_then(|binder| self.governed(binder, projected_binder(ctx, reference.origin))),
            OriginMutSlot::Known(_) => None,
        };
        let (held, bound_mutability) = match governed.map(|id| (self.mutability(ctx, &id), id)) {
            Some((Some(bound), _)) => (None, bound),
            Some((None, id)) => (Some(id), mutability),
            None => (None, mutability),
        };
        let bound = self.bind_origin(ctx, reference.origin, held.as_ref());
        if pointer_parts(ctx, bound, bound_mutability.clone()).is_some() {
            TypedOrigin::new(ctx, bound, bound_mutability)
        } else {
            reference.clone()
        }
    }
}

/// `origin` with a signature projection's `path` applied: a place takes the
/// path, and a binder or the receiver keeps an interior, element, or subtree
/// projection (`Self.o._get_owned_interior["element"]`), as upstream's
/// `#lit.interior.origin` over a binder names storage distinct from the
/// binder. A field path over a binder (`origin_of(o_ref.field)`) stays the
/// binder, which names no field below itself.
pub(in crate::checker) fn project_origin(
    ctx: &Context,
    origin: OriginKey,
    path: &[PayloadSeg],
) -> OriginKey {
    if let OriginPayload::Union(members) = origin.get(ctx) {
        let members = members
            .iter()
            .map(|member| project_origin(ctx, *member, path));
        return union(ctx, members);
    }
    if place_owner(ctx, origin).is_some() {
        return (path.iter().cloned()).fold(origin, |base, segment| step(ctx, base, segment));
    }
    let distinct = path.iter().all(|segment| {
        matches!(
            segment,
            PayloadSeg::Interior(_) | PayloadSeg::Element(_) | PayloadSeg::Subtree
        )
    });
    if distinct {
        reprojected(ctx, origin, path)
    } else {
        origin
    }
}

/// `origin`, a callee's declared one, at a receiver whose type's origin
/// arguments are `tail`, keyed by binder, leaving unresolvable parameters
/// symbolic. Shared by the iteration protocol and the delegated-call
/// expression-origin resolution.
pub(in crate::checker) fn instantiate_bound_origin(
    ctx: &Context,
    origin: OriginKey,
    tail: &HashMap<ParamRef, OriginKey>,
) -> OriginKey {
    replace_origins(ctx, origin, &|part| match part.get(ctx) {
        OriginPayload::Binder(id) => bound_argument(ctx, tail, &ParamRef::from(id)),
        OriginPayload::MutCast { .. } => Some(part),
        _ => None,
    })
}

/// A delegated callee's receiver, as the clause that calls the callee names
/// its parts ([`map_delegated_origin`]).
pub(in crate::checker) struct DelegatedReceiver<'r> {
    /// The origin of the receiver path.
    pub origin: OriginKey,
    /// The receiver type's own origin arguments, by the callee's binder.
    pub arguments: &'r HashMap<ParamRef, OriginKey>,
    /// The enclosing binder each of the callee's is, along the receiver path
    /// ([`Checker::delegated_receiver_binder_map`]).
    pub correspondences: &'r [(ParamRef, ParamRef)],
    /// What a binder neither of those names is, when it can be only one.
    pub fallback: Option<OriginKey>,
}

/// `origin`, a delegated callee's `ref` result's as its body names it, in the
/// terms of the clause delegating to it: the callee's `self` is the receiver
/// path, and each of its struct's origin parameters the origin the receiver
/// binds it to. One nothing binds is an error, not a silent fallback: a wrong
/// origin would let a returned reference escape checking.
pub(in crate::checker) fn map_delegated_origin(
    ctx: &Context,
    origin: OriginKey,
    receiver: &DelegatedReceiver<'_>,
) -> Result<OriginKey, TypeError> {
    let named = |id: &ParamRef| {
        bound_argument(ctx, receiver.arguments, id)
            .or_else(|| {
                (receiver.correspondences.iter())
                    .find(|(callee, _)| callee == id)
                    .map(|(_, enclosing)| binder_origin(ctx, enclosing))
            })
            .or(receiver.fallback)
            .ok_or_else(|| {
                "the delegated callee's origin parameter is not bound by the receiver's type \
                 arguments"
                    .to_string()
            })
    };
    try_replace_origins(ctx, origin, &|part| match part.get(ctx) {
        OriginPayload::SelfRef => Ok(Some(receiver.origin)),
        OriginPayload::Binder(id) => named(&ParamRef::from(id)).map(Some),
        OriginPayload::Implicit { .. } | OriginPayload::Unbound => Err(
            "the delegated callee's ref-return origin must be declared in terms of its receiver \
             or struct origin parameters"
                .to_string(),
        ),
        _ => Ok(None),
    })
    .map_err(TypeError::Unsupported)
}

/// `origin`, a callee's, with each value parameter an interior tag or an
/// element index of it reads replaced by what `bound` binds it to, as
/// upstream's call substitutes `name` in `#lit.interior.origin<o,
/// name.value>` and `index` in `#lit.origin.element<o, index>`. An operand
/// bound to a value of another type keeps its parameter.
pub(in crate::checker) fn bind_origin_operands(
    ctx: &Context,
    origin: OriginKey,
    bound: &SolvedValues,
) -> OriginKey {
    (bound.evaluator(ctx))
        .rebound_origin(ctx, origin)
        .unwrap_or(origin)
}

/// Whether any place constituent of `origin` roots at `owner`. Used to detect
/// an origin-parameter resolution that fell back to the receiver's own storage
/// (no construction-time binding was recorded) rather than naming the borrowed
/// source — such a resolution is still symbolic for write-legality judgments.
pub(in crate::checker) fn origin_rooted_at(
    ctx: &Context,
    origin: OriginKey,
    owner: OwnerId,
) -> bool {
    places(ctx, origin)
        .iter()
        .any(|place| place_owner(ctx, *place) == Some(owner))
}

/// Whether a struct field's declared type borrows the origin parameter `id`: a
/// `ref[o]` field, or a `Pointer[..., o]` or reference pack over it.
pub(in crate::checker) fn field_carries_origin_param(
    ctx: &Context,
    ty: AstType,
    id: &ParamRef,
) -> bool {
    let reference = ty.dyn_cast::<RefType>(ctx).map(|held| held.origin.clone());
    let is_reference = reference.is_some();
    let held = reference
        .or_else(|| {
            ty.dyn_cast::<RefPackType>(ctx)
                .map(|held| held.origin.clone())
        })
        .or_else(|| ty.pointer_lit_ref(ctx).map(|held| held.origin));
    let Some((origin, mutability)) =
        held.and_then(|held| Some((held.origin, held.mutability(ctx)?)))
    else {
        return false;
    };
    // An origin rooted in the binder through a mutability cast and an interior
    // or subtree projection carries it where a pointer could hold it.
    (is_reference && origin_parameter(ctx, origin).as_ref() == Some(id))
        || (projected_binder(ctx, uncast(ctx, origin)).as_ref() == Some(id)
            && pointer_parts(ctx, origin, mutability).is_some())
}

/// Substitute what `bindings` binds into `ty`, simultaneously, recursing
/// through struct arguments, tuples, reference referents, and function
/// types: every struct
/// origin argument naming a bound binder, a projection re-applied below
/// the bound origin ([`reprojected`]), and every `mut` argument
/// reading a bound binder's `mut`. A `Pointer` is one more struct
/// application, so a pointer over a binder bound
/// to a symbolic cast becomes the nominal symbolic-cast pointer. An
/// application that held a pointer keeps its origin and `mut` arguments
/// when the bound ones are no pointer's (an unbound slot, a `mut` its
/// origin contradicts), and a reference or reference pack its own,
/// alike. It is `ty` itself where a part of it takes no such origin.
pub(in crate::checker) fn replace_struct_origins(
    ctx: &Context,
    ty: AstType,
    bindings: &OriginBindings,
) -> AstType {
    if bindings.is_empty() {
        return ty;
    }
    Replacing::new(ctx, &BoundOrigins(bindings))
        .ty(ty.0)
        .map_or(ty, AstType)
}

/// `ty` with each associated application's argument naming one of
/// `implicit`, a callee's bare-`ref` binders (`x_is_origin`), read as
/// [`OriginPayload::OriginOf`] of it: the callee's signature can name such a
/// binder only as `origin_of(x)`, which a call binds to upstream's `origin_of`
/// of the argument's origin ([`origin_of`]).
pub(in crate::checker) fn mark_implicit_origin_of(
    ctx: &Context,
    ty: AstType,
    implicit: &[ParamRef],
) -> AstType {
    if implicit.is_empty() {
        return ty;
    }
    map_member_origins(ctx, ty, &|origin| match origin.get(ctx) {
        OriginPayload::Binder(id) if implicit.contains(&ParamRef::from(id)) => {
            Some(origin_of(ctx, origin))
        }
        _ => None,
    })
}

/// `ty` with each associated application's origin argument that `map`
/// rewrites replaced, through struct and associated arguments and tuple
/// elements: the arguments an abstract application compares exactly.
pub(in crate::checker) fn map_member_origins(
    ctx: &Context,
    ty: AstType,
    map: &dyn Fn(OriginKey) -> Option<OriginKey>,
) -> AstType {
    replaced(ctx, ty, &MemberOrigins(map))
}

/// `ty` with each origin a part of it names that `map` rewrites replaced,
/// through type arguments, tuples, packs, and referents. A pointer keeps its
/// origin.
pub(in crate::checker) fn map_type_origins(
    ctx: &Context,
    ty: AstType,
    map: &dyn Fn(OriginKey) -> Option<OriginKey>,
) -> AstType {
    let pointers = false;
    replaced(ctx, ty, &TypeOrigins { map, pointers })
}

/// [`map_type_origins`] over a pointer's origin too.
pub(in crate::checker) fn map_every_origin(
    ctx: &Context,
    ty: AstType,
    map: &dyn Fn(OriginKey) -> Option<OriginKey>,
) -> AstType {
    let pointers = true;
    replaced(ctx, ty, &TypeOrigins { map, pointers })
}

/// The bare-`ref` binders (`x_is_origin`) among `params`
/// ([`mojito_ast::ast::ref_binder_names`]).
pub(in crate::checker) fn implicit_ref_origins(params: &DeclaredParams<'_>) -> Vec<ParamRef> {
    (params.params().iter())
        .filter(|param| mojito_ast::ast::ref_binder_owner(&param.pog.name).is_some())
        .filter_map(DeclaredParam::origin_reference)
        .collect()
}

/// Bind a trait method's `origin_of(self)` arguments to the receiver's
/// `origin`: `C.IteratorType[origin_of(self)]` from `items.__iter__()` names
/// `C.IteratorType[origin_of(items)]`, recursing through an associated
/// projection's base (`C.IteratorType[o].Element`) and struct arguments.
/// An associated application's arguments bind `member` instead, the
/// receiver's origin as the call's `origin_of(self)` reads it (upstream's
/// `origin_of(o)` through a `ref[o]` receiver), which only such an
/// application keeps apart from `origin`.
pub(in crate::checker) fn bind_self_origin_arguments(
    ctx: &Context,
    ty: AstType,
    origin: OriginKey,
    member: OriginKey,
) -> AstType {
    replaced(ctx, ty, &SelfOrigins { origin, member })
}

/// `origin` with each origin binder `concrete` binds replaced by what it
/// binds it to, `origin_of(o)` by the `origin_of` of that.
pub(in crate::checker) fn substitute_origin_params(
    ctx: &Context,
    origin: OriginKey,
    concrete: &dyn Fn(ParamRef) -> Option<OriginKey>,
) -> OriginKey {
    replace_origins(ctx, origin, &|part| match part.get(ctx) {
        OriginPayload::Binder(id) => concrete(ParamRef::from(id)),
        OriginPayload::OriginOf(id) => {
            concrete(ParamRef::from(id)).map(|bound| origin_of(ctx, bound))
        }
        _ => None,
    })
}

/// `origin`, a callee's view result's, with each argument it names by its
/// [`argument_slot`](super::argument_slot) at the origin `actual` gives it,
/// projected as a place is ([`project_origin`]). An argument given none lends
/// nothing: the empty union.
pub(in crate::checker) fn at_arguments(
    ctx: &Context,
    origin: OriginKey,
    actual: &dyn Fn(CalleeArgument) -> Option<OriginKey>,
) -> OriginKey {
    match origin.get(ctx) {
        OriginPayload::Union(members) => union(
            ctx,
            (members.iter()).map(|member| at_arguments(ctx, *member, actual)),
        ),
        _ if let Some((operand, mutability)) = cast_parts(ctx, origin) => {
            mut_cast(ctx, at_arguments(ctx, operand, actual), mutability)
        }
        _ => {
            let (root, path) = root_and_path(ctx, origin);
            super::slot_argument(ctx, root).map_or(origin, |argument| {
                let lent = actual(argument).unwrap_or_else(|| union(ctx, []));
                project_origin(ctx, lent, &path)
            })
        }
    }
}

/// `origin` with the receiver's symbolic origin (`origin_of(self)`) read as
/// `receiver`, an interior or subtree projection re-applied below it.
pub(in crate::checker) fn rebase_self_origin(
    ctx: &Context,
    origin: OriginKey,
    receiver: OriginKey,
) -> OriginKey {
    replace_origins(ctx, origin, &|part| {
        matches!(part.get(ctx), OriginPayload::SelfRef).then_some(receiver)
    })
}

/// Whether every member of `actual` may designate storage a member of
/// `allowed` does.
pub(in crate::checker) fn origin_is_within(
    ctx: &Context,
    actual: OriginKey,
    allowed: OriginKey,
) -> bool {
    match (actual.get(ctx), allowed.get(ctx)) {
        (OriginPayload::Union(members), _) => members
            .iter()
            .all(|member| origin_is_within(ctx, *member, allowed)),
        (_, OriginPayload::Union(members)) => members
            .iter()
            .any(|member| origin_is_within(ctx, actual, *member)),
        _ => overlaps(ctx, actual, allowed),
    }
}

/// Whether an argument's `actual` origin converts to the `allowed` origin an
/// explicit origin argument fixes ([`origin_is_declared`]). A field converts
/// to its holder's origin, but an owner's interior (`xs["element"]`) is an
/// origin distinct from its owner's, so a pointer at it does not bind the
/// owner's origin; only the conservative
/// subtree a pointer minted from a `ref` binding takes reads as the binding's
/// own origin, as upstream's `Pointer(to=r)` is `origin_of(r)`.
pub(in crate::checker) fn origin_converts_to(
    ctx: &Context,
    actual: OriginKey,
    allowed: OriginKey,
) -> bool {
    origin_is_declared(ctx, actual, allowed)
        || origin_is_declared(ctx, without_subtree(ctx, actual), allowed)
}

/// Whether a returned reference's origin is one its declaration names: every
/// member of `actual` must be a member of `declared` or a field or element
/// projection of one, as upstream's `OriginType::covers` walks them through
/// `isSpecializedOriginWithin` (`self.x` and `t[0]` return at `ref[self]`
/// and `ref[t]`). An element interior is a different origin from its
/// container, and the walk stops at one: `self.items[0]` does not return at
/// `ref[self.items]` or `ref[self]`. An index whose value is not part of the
/// origin identity stands for the one element segment at its position, a
/// declared `_subtree` covers the places beneath its base, an untracked
/// declared origin accepts any reference, and a mutability cast
/// (`ImmOrigin(o)`) names the storage of the origin it casts.
pub(in crate::checker) fn origin_is_declared(
    ctx: &Context,
    actual: OriginKey,
    declared: OriginKey,
) -> bool {
    match (actual.get(ctx), declared.get(ctx)) {
        (OriginPayload::MutCast { operand, .. }, _) => {
            return origin_is_declared(ctx, *operand, declared);
        }
        (_, OriginPayload::MutCast { operand, .. }) => {
            return origin_is_declared(ctx, actual, *operand);
        }
        (OriginPayload::Union(members), _) => {
            return (members.iter()).all(|member| origin_is_declared(ctx, *member, declared));
        }
        (_, OriginPayload::Union(members)) => {
            return (members.iter()).any(|member| origin_is_declared(ctx, actual, *member));
        }
        _ if is_untracked(ctx, declared) => return true,
        _ => {}
    }
    place_parts(ctx, actual)
        .zip(place_parts(ctx, declared))
        .map_or_else(
            || is_specialized_within(ctx, actual, declared),
            |((owner, actual), (declared_owner, declared))| {
                owner == declared_owner && path_is_declared(ctx, &actual, &declared)
            },
        )
}

/// Translate a concrete callable's effects through a recorded call-through
/// mapping into effects of the OUTER callee. A frame-local source flowing
/// into a signature destination rejects: the body-local loan would dangle
/// once the higher-order body returns. The receiver of a callable-struct's
/// `__call__` maps to the callable slot itself (its runtime-parameter
/// storage); for a compile-time callable value there is no such storage, so
/// those terms stay a documented permissive residue.
pub(in crate::checker) fn translate_call_through(
    ctx: &Context,
    effects: &[TransferEffect],
    through: &CallThroughEffect,
) -> Result<Vec<TransferEffect>, TypeError> {
    let callee_slot = match &through.callee {
        CallThroughCallee::RuntimeParam(index) => {
            Some(super::argument_slot(ctx, CalleeArgument::Regular(*index)))
        }
        CallThroughCallee::ValueParam(_) => None,
    };
    let mut translated: Vec<TransferEffect> = Vec::new();
    let mut push = |dest: OriginKey, src: OriginKey, src_is_place: bool, mutable: bool| {
        if !same_origin(ctx, dest, src) {
            let effect = TransferEffect {
                dest,
                src: TransferSource::Origin(src),
                src_is_place,
                mutable,
            };
            add_effect(ctx, &mut translated, effect);
        }
    };
    for effect in effects {
        let (base, path) = root_and_path(ctx, effect.dest);
        let base = match super::slot_argument(ctx, base) {
            Some(CalleeArgument::Receiver) => callee_slot,
            Some(CalleeArgument::Regular(index)) => {
                (through.args.get(index)).and_then(|argument| argument.place)
            }
            // A captured owner survives frame boundaries verbatim.
            None => place_owner(ctx, base).map(|_| base),
        };
        // A frame-local destination dies with the higher-order body; there
        // is nothing for the caller to install (documented residue).
        let Some(dest) = base.map(|base| stepped(ctx, base, path)) else {
            continue;
        };
        let TransferSource::Origin(src) = effect.src else {
            continue;
        };
        match super::slot_argument(ctx, src) {
            Some(CalleeArgument::Regular(index)) => {
                let Some(argument) = through.args.get(index) else {
                    continue;
                };
                if argument.local {
                    return Err(TypeError::StoredReferenceEscapesOrigin);
                }
                if effect.src_is_place
                    && let Some(place) = argument.place
                {
                    push(dest, place, true, effect.mutable);
                }
                for sig in &argument.carried {
                    push(dest, *sig, false, effect.mutable);
                }
            }
            Some(CalleeArgument::Receiver) => {
                if let Some(slot) = callee_slot {
                    push(dest, slot, effect.src_is_place, effect.mutable);
                }
            }
            // A captured owner survives frame boundaries verbatim.
            None if place_owner(ctx, src).is_some() => {
                push(dest, src, effect.src_is_place, effect.mutable);
            }
            None => {}
        }
    }
    Ok(translated)
}

/// The name supplied for a callable value parameter at a call site, the
/// bracket list bound to the callee's declarations as the check binds it
/// ([`mojito_ast::call::bind_parameter_slots`]). `None` for a defaulted,
/// unnamed, unbound (`_`, `...`), or unmatched argument (permissive).
pub(in crate::checker) fn callable_value_argument(
    ctx: &Context,
    declared: &GeneratorType,
    decl_name: &str,
    param_args: &[mojito_ast::ast::ParamArg],
) -> Option<String> {
    use mojito_ast::ast::ParamArg;
    let view = DeclaredParams::new(ctx, declared).argument_view();
    let index = (view.params().iter()).position(|param| param.pog.name == decl_name)?;
    let keywords = mojito_ast::call::bracket_keywords(param_args);
    let argument = mojito_ast::call::bind_parameter_slots(view.params(), &keywords)
        .into_iter()
        .zip(param_args)
        .find_map(|(slot, argument)| (slot == Ok(index)).then_some(argument))?;
    let argument = match argument {
        ParamArg::Named { value, .. } => value.as_ref(),
        positional @ ParamArg::Value(_) => positional,
    };
    if mojito_ast::call::unbound_marker(argument).is_some() {
        return None;
    }
    match argument {
        ParamArg::Value(Expr {
            kind: ExprKind::Identifier(name),
            ..
        }) => Some(name.clone()),
        _ => None,
    }
}

/// Whether a place at `actual` below its owner is one the place at `declared`
/// below the same owner names ([`origin_is_declared`]).
fn path_is_declared(ctx: &Context, actual: &[PayloadSeg], declared: &[PayloadSeg]) -> bool {
    let element = |segment: &PayloadSeg| {
        matches!(
            segment,
            PayloadSeg::AnyIndex | PayloadSeg::Element(_) | PayloadSeg::Interior(_)
        )
    };
    let same_segment = |actual: &PayloadSeg, declared: &PayloadSeg| {
        same_step(ctx, actual, declared)
            || (matches!(actual, PayloadSeg::AnyIndex) && element(declared))
            || (matches!(declared, PayloadSeg::AnyIndex) && element(actual))
    };
    let same_path = |actual: &[PayloadSeg], declared: &[PayloadSeg]| {
        actual.len() == declared.len()
            && (actual.iter().zip(declared))
                .all(|(actual, declared)| same_segment(actual, declared))
    };
    if let Some((PayloadSeg::Subtree, base)) = declared.split_last() {
        return actual
            .get(..base.len())
            .is_some_and(|prefix| same_path(prefix, base));
    }
    // Nothing is within an interior or a dynamic index but itself.
    let opaque = matches!(
        declared.last(),
        Some(PayloadSeg::Interior(_) | PayloadSeg::AnyIndex)
    );
    let projections = if opaque {
        0
    } else {
        (actual.iter().rev())
            .take_while(|segment| matches!(segment, PayloadSeg::Field(_) | PayloadSeg::Element(_)))
            .count()
    };
    (0..=projections).any(|dropped| same_path(&actual[..actual.len() - dropped], declared))
}

/// The origin `arguments` binds the binder `id` to, unless it is unbound.
fn bound_argument(
    ctx: &Context,
    arguments: &HashMap<ParamRef, OriginKey>,
    id: &ParamRef,
) -> Option<OriginKey> {
    (arguments.get(id).copied()).filter(|bound| !matches!(bound.get(ctx), OriginPayload::Unbound))
}

/// The mutability the origin bound to binder `id` has as its context
/// decides it, else as the origin alone does; `None` for an unbound slot.
fn bound_origin_mutability(
    ctx: &Context,
    id: ParamRef,
    origin: OriginKey,
    binder_mutability: BinderMutability<'_>,
) -> Option<OriginMutSlot> {
    if matches!(origin.get(ctx), OriginPayload::Unbound) {
        return None;
    }
    binder_mutability(id, origin)
        .or_else(|| static_mutability(ctx, origin).map(OriginMutSlot::Known))
}

/// The `mut` an `Origin[mut=m]` binder takes bound to `origin`, as
/// upstream infers `m` from the bound origin's type: a symbolic cast's
/// own expression, else `bound`, the mutability its context decides (a place
/// below a `ref` parameter at that parameter's binder, an origin rooted in a
/// binder at that binder's `mut`) or the origin alone does
/// ([`bound_origin_mutability`]). An unbound slot decides none.
fn inferred_mut_argument(
    ctx: &Context,
    origin: OriginKey,
    bound: Option<OriginMutSlot>,
) -> Option<ParamKey> {
    symbolic_cast(ctx, origin).or_else(|| bound.map(|bound| bound.argument(ctx)))
}

/// [`replace_struct_origins`]'s replacement.
struct BoundOrigins<'a>(&'a OriginBindings);

impl<'a> BoundOrigins<'a> {
    /// The bindings as the part `walk` is at names them.
    fn at(&self, walk: &Replacing<'_, Self>) -> Result<Cow<'a, OriginBindings>, ParamError> {
        if walk.depth() == 0 {
            return Ok(Cow::Borrowed(self.0));
        }
        self.0.raised_into(walk).map(Cow::Owned)
    }

    fn application(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: AstType,
        held: &StructType,
    ) -> Result<TypeHandle, ParamError> {
        let (ctx, bindings) = (walk.context(), self.at(walk)?);
        // A pointer's `mut`, its first argument, reads the `mut` of the binder
        // its origin is rooted in, below no mutability cast.
        let pointer = ty.pointer_lit_ref(ctx);
        let root =
            (pointer.as_ref()).and_then(|reference| projected_binder(ctx, reference.origin.origin));
        let undecided = match (&root, held.args.first()) {
            (Some(_), Some(PayloadTyArg::Val(mutability))) => {
                bindings.undecided_mut_binder(ctx, *mutability, root.clone())
            }
            _ => None,
        };
        let mut rebuild = |bind: bool| {
            let args = held
                .args
                .iter()
                .enumerate()
                .map(|(index, argument)| {
                    Ok(match argument {
                        PayloadTyArg::Ty(ty) => PayloadTyArg::Ty(walk.ty(*ty)?),
                        PayloadTyArg::Origin { origin, ty } if bind => PayloadTyArg::Origin {
                            origin: bindings.bind_origin(ctx, *origin, undecided.as_ref()),
                            ty: bindings.bound_origin_type(ctx, *ty),
                        },
                        PayloadTyArg::Val(key) if bind => {
                            let root = root.clone().filter(|_| index == 0);
                            PayloadTyArg::Val(match bindings.bound_mut(ctx, *key, root) {
                                Some(bound) => bound,
                                None if read_binder(ctx, *key).is_some() => *key,
                                None => walk.param(*key)?,
                            })
                        }
                        other => other.clone(),
                    })
                })
                .collect::<Result<Vec<_>, ParamError>>()?;
            Ok::<_, ParamError>(if args == held.args {
                ty.0
            } else {
                application(ctx, &held.symbol, args)
            })
        };
        let bound = rebuild(true)?;
        if pointer.is_some()
            && !AstType(bound).is_pointer(ctx)
            && !holds_symbolic_cast(ctx, AstType(bound))
        {
            return rebuild(false);
        }
        Ok(bound)
    }
}

impl ParameterReplacer for BoundOrigins<'_> {
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        Ok(self.at(walk)?.bound_mut(walk.context(), key, None))
    }

    fn try_replace_origin(
        &self,
        walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        let bindings = self.at(walk)?;
        Ok(Some(bindings.bind_origin(walk.context(), origin, None)))
    }

    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let (ctx, held) = (walk.context(), AstType(ty));
        if let Some(applied) = held.non_simd_struct(ctx) {
            return self.application(walk, held, &applied).map(Some);
        }
        if let Some(reference) = held.dyn_cast::<RefType>(ctx) {
            let referent = walk.ty(reference.referent)?;
            let origin = self.at(walk)?.bind_reference(ctx, &reference.origin);
            let space = reference.address_space.clone();
            return Ok(Some(RefType::get(ctx, referent, origin, space).into()));
        }
        if let Some(pack) = held.dyn_cast::<RefPackType>(ctx) {
            let elements = types(walk, &pack.elements)?;
            let origin = self.at(walk)?.bind_reference(ctx, &pack.origin);
            return Ok(Some(RefPackType::get(ctx, elements, origin).into()));
        }
        if held.isa::<FuncType>(ctx) || held.isa::<GeneratorType>(ctx) {
            return Ok(None);
        }
        let bindings = self.at(walk)?;
        associated(walk, held, |walk, argument| {
            Ok(match argument {
                PayloadTyArg::Ty(ty) => PayloadTyArg::Ty(walk.ty(*ty)?),
                PayloadTyArg::Origin { origin, ty } => PayloadTyArg::Origin {
                    origin: bindings.bind_member_origin(ctx, *origin),
                    ty: bindings.bound_origin_type(ctx, *ty),
                },
                PayloadTyArg::Val(key) => {
                    PayloadTyArg::Val(bindings.bound_mut(ctx, *key, None).unwrap_or(*key))
                }
            })
        })
    }
}

/// [`map_type_origins`]'s and [`map_every_origin`]'s replacement.
struct TypeOrigins<'a> {
    map: &'a dyn Fn(OriginKey) -> Option<OriginKey>,
    /// Whether a pointer's own origin is mapped.
    pointers: bool,
}

impl ParameterReplacer for TypeOrigins<'_> {
    fn try_replace_param(
        &self,
        _walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        Ok(Some(key))
    }

    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let (ctx, held) = (walk.context(), AstType(ty));
        if self.pointers || !held.is_pointer(ctx) {
            return Ok(None);
        }
        (held.non_simd_struct(ctx)).map_or(Ok(None), |applied| {
            applied_with(walk, ty, &applied, type_argument)
        })
    }

    fn try_replace_origin(
        &self,
        _walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        Ok(Some((self.map)(origin).unwrap_or(origin)))
    }
}

/// [`map_member_origins`]'s replacement.
struct MemberOrigins<'a>(&'a dyn Fn(OriginKey) -> Option<OriginKey>);

impl ParameterReplacer for MemberOrigins<'_> {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let held = AstType(ty);
        if let Some(applied) = held.non_pointer_struct(walk.context()) {
            return applied_with(walk, ty, &applied, |walk, argument| {
                type_argument(walk, argument)
            });
        }
        associated(walk, held, |walk, argument| match argument {
            PayloadTyArg::Origin { origin, ty } => Ok(PayloadTyArg::Origin {
                origin: (self.0)(*origin).unwrap_or(*origin),
                ty: *ty,
            }),
            other => type_argument(walk, other),
        })
    }
}

/// [`bind_self_origin_arguments`]'s replacement.
struct SelfOrigins {
    origin: OriginKey,
    member: OriginKey,
}

impl SelfOrigins {
    /// `argument` with the receiver's origin `receiver` in place of
    /// `origin_of(self)`, below an `ImmOrigin(...)` cast and with an interior
    /// or subtree projection re-applied
    /// (`origin_of(self)._get_owned_interior["bytes"]`); a receiver's origin
    /// that cannot carry the projection binds whole. A union stays.
    fn rebased(ctx: &Context, argument: OriginKey, receiver: OriginKey) -> OriginKey {
        if matches!(uncast(ctx, argument).get(ctx), OriginPayload::Union(_)) {
            return argument;
        }
        rebase_self_origin(ctx, argument, receiver)
    }

    fn argument(
        walk: &mut Replacing<'_, Self>,
        argument: &PayloadTyArg,
        receiver: OriginKey,
    ) -> Result<PayloadTyArg, ParamError> {
        match argument {
            PayloadTyArg::Origin { origin, .. } => {
                let ctx = walk.context();
                Ok(argument.with_origin(ctx, Self::rebased(ctx, *origin, receiver)))
            }
            other => type_argument(walk, other),
        }
    }
}

impl ParameterReplacer for SelfOrigins {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let held = AstType(ty);
        if let Some(applied) = held.non_pointer_struct(walk.context()) {
            return applied_with(walk, ty, &applied, |walk, argument| {
                Self::argument(walk, argument, self.origin)
            });
        }
        if held.isa::<LiteralStructType>(walk.context()) {
            return Ok(Some(ty));
        }
        associated(walk, held, |walk, argument| {
            Self::argument(walk, argument, self.member)
        })
    }
}

/// The struct type `ty`, `held`, over the arguments `replace` gives.
fn applied_with<R: ParameterReplacer>(
    walk: &mut Replacing<'_, R>,
    ty: TypeHandle,
    held: &StructType,
    replace: impl Fn(&mut Replacing<'_, R>, &PayloadTyArg) -> Result<PayloadTyArg, ParamError>,
) -> Replaced<TypeHandle> {
    let args = (held.args.iter())
        .map(|argument| replace(walk, argument))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(if args == held.args {
        ty
    } else {
        application(walk.context(), &held.symbol, args)
    }))
}

/// An associated type over its base replaced and the arguments `replace`
/// gives, and a tuple's storage over its elements replaced (`None`). Any
/// other type stays.
fn associated<R: ParameterReplacer>(
    walk: &mut Replacing<'_, R>,
    ty: AstType,
    replace: impl Fn(&mut Replacing<'_, R>, &PayloadTyArg) -> Result<PayloadTyArg, ParamError>,
) -> Replaced<TypeHandle> {
    let ctx = walk.context();
    match ty.dyn_cast::<ParamType>(ctx).as_deref() {
        Some(ParamType(ParamTypeBody::Assoc { base, name, args })) => {
            let body = ParamTypeBody::Assoc {
                base: walk.ty(*base)?,
                name: name.clone(),
                args: (args.iter())
                    .map(|argument| replace(walk, argument))
                    .collect::<Result<_, _>>()?,
            };
            Ok(Some(ParamType::get(ctx, body).into()))
        }
        _ => Ok((!ty.isa::<LiteralStructType>(ctx)).then_some(ty.0)),
    }
}

fn type_argument<R: ParameterReplacer>(
    walk: &mut Replacing<'_, R>,
    argument: &PayloadTyArg,
) -> Result<PayloadTyArg, ParamError> {
    Ok(match argument {
        PayloadTyArg::Ty(ty) => PayloadTyArg::Ty(walk.ty(*ty)?),
        other => other.clone(),
    })
}

fn types<R: ParameterReplacer>(
    walk: &mut Replacing<'_, R>,
    held: &[TypeHandle],
) -> Result<Vec<TypeHandle>, ParamError> {
    held.iter().map(|ty| walk.ty(*ty)).collect()
}

/// Whether `ty` is an application with a symbolic-cast origin argument
/// (`o.unsafe_mut_cast[m]()`), which stays nominal until `m` folds.
fn holds_symbolic_cast(ctx: &Context, ty: AstType) -> bool {
    ty.non_simd_struct(ctx).is_some_and(|applied| {
        applied.args.iter().any(|argument| {
            matches!(argument, PayloadTyArg::Origin { origin, .. } if is_symbolic_cast(ctx, *origin))
        })
    })
}
