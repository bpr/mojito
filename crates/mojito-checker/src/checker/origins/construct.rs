//! Constructor origin binding: the struct origin binders a constructor's
//! parameters name — a `Pointer[Self.T, Self.origin]` parameter (upstream
//! `Span(unsafe_ptr=, length=)`), a `ref [Self.origin]` parameter, a
//! struct-typed parameter carrying `Self.origin` in its own tail
//! (`RefBox[Self.origin]`), or a `@fieldwise_init` field of any of those
//! shapes — bound from the call's arguments, checked against an explicitly
//! applied origin (`Span[Byte, origin_of(self)](...)`), and written into the
//! constructed value's origin tail.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use std::cell::Cell;

use mojito_ast::lang_items::LangItem;
use mojito_dialect::kgen::param::attrs::UnknownAttr;
use mojito_dialect::kgen::param::boolean::{as_bool, bool_constant, read_binder, truth};
use mojito_dialect::kgen::param::conversion::bool_at;
use mojito_dialect::kgen::param::domain::BoolDomain;
use mojito_dialect::kgen::param::{PayloadBinder, PayloadNode, order};
use mojito_dialect::kgen::parameter_evaluator::parameter_references;
use mojito_dialect::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use mojito_dialect::lit::origin::{
    OriginKey, OwnerId, PayloadSeg, binder_origin, binder_projection, cast_parts, coerces_to,
    is_static, is_untracked, loan_origin, mut_cast, origin_parameter, place_owner, pointer_parts,
    projected_binder, root_and_path, static_mutability, symbolic_cast, uncast, union,
    without_projection, without_subtree,
};
use mojito_dialect::lit::types::{OriginMutSlot, OriginSetType, OriginType, RefType};
use mojito_dialect::variadic_list;

/// The struct origin binders one construction binds: each binder's one
/// origin, and the `mut` a pointer argument bound it with.
#[derive(Default)]
pub(in crate::checker) struct ConstructorOriginBindings {
    pub(in crate::checker) bound: OriginBindings,
    /// The capability a `ref` argument lent a binder, where it is not its
    /// origin's storage's: a pointer dereference's is the pointer's.
    references: HashMap<ParamRef, OriginMutSlot>,
    /// The binders this binding binds.
    binders: CalleeBinders,
}

/// The value bindings a call substitutes into its callee's types
/// ([`Checker::call_values`]): `values`, and the callee `mut=` binders the
/// call leaves `open`, whose reads [`Checker::defer_mutability_reads`]
/// defers.
#[derive(Default)]
pub(in crate::checker) struct CallValues {
    pub(in crate::checker) values: SolvedValues,
    pub(in crate::checker) open: Vec<mojito_dialect::kgen::param::binder::ParamId>,
}

/// The origin binders a callee's call binds from its arguments: every one
/// its parameters name (a function value's contract), or exactly those a
/// declared list declares, a method's apart from its struct's, which its
/// receiver or construction binds instead.
#[derive(Clone, Default)]
pub(in crate::checker) enum CalleeBinders {
    #[default]
    Every,
    Declared(Vec<ParamRef>),
}

impl CalleeBinders {
    /// Whether the call binds the binder `id`.
    pub(in crate::checker) fn binds(&self, id: &ParamRef) -> bool {
        match self {
            Self::Every => true,
            Self::Declared(declared) => declared.contains(id),
        }
    }
}

/// What a construction supplies beside the arguments its selected
/// initializer binds: the application's explicit origins and `mut=`
/// keywords (`Span[Byte, origin_of(s)](…)`, `Origin[mut=False](…)`), and
/// the initializer's own origin binders its instantiation already bound
/// (`v: Origin` binding `v`'s `_mlir_origin`).
#[derive(Clone, Copy)]
pub(in crate::checker) struct StructApplication<'a> {
    pub(in crate::checker) origins: &'a [super::super::BoundOrigin],
    pub(in crate::checker) mutabilities: &'a [(ParamId, ParamKey)],
    pub(in crate::checker) own: &'a [(ParamRef, OriginKey)],
}

/// The origins a construction's application supplies, checked against its
/// arguments' origins in the enclosing body's frame: the receiver's
/// symbolic origin (`origin_of(self)`) and a place rooted at the receiver
/// name the same storage, as upstream's one `self_is_origin` does, and a
/// parameter's clause binder names its parameter's place.
#[derive(Clone, Copy)]
pub(in crate::checker) struct SuppliedOrigins<'a> {
    origins: &'a [super::super::BoundOrigin],
    receiver: Option<OriginKey>,
    checker: &'a Checker<'a>,
}

impl SuppliedOrigins<'_> {
    /// The origin the application supplies for the binder `id`.
    fn find(&self, id: &ParamRef) -> Option<&super::super::BoundOrigin> {
        self.origins.iter().find(|origin| origin.id == *id)
    }

    /// Whether `actual` converts to the supplied `allowed`, each read in the
    /// body's frame: every member of `actual` must be a member of `allowed`
    /// or a field or element projection of one, as upstream converts an
    /// argument to its parameter's type through `OriginType::covers`, so a
    /// field's origin is its holder's but an owner's interior storage is
    /// not its owner's ([`origin_converts_to`]).
    fn admits(&self, actual: OriginKey, allowed: OriginKey) -> bool {
        let ctx = self.checker.ctx;
        let here = |origin: OriginKey| {
            self.checker
                .clause_binders_in_body(self.receiver.map_or(origin, |receiver| {
                    super::rebase_self_origin(ctx, origin, receiver)
                }))
        };
        origin_converts_to(ctx, here(actual), here(allowed))
    }
}

/// Whether `target` is the `ImmOrigin` cast of `origin`, which an immutable
/// slot takes `origin` as.
pub(in crate::checker) fn is_immutable_cast_of(
    ctx: &Context,
    target: OriginKey,
    origin: OriginKey,
) -> bool {
    matches!(
        cast_parts(ctx, target),
        Some((base, OriginMutSlot::Known(false))) if coerces_to(ctx, origin, base)
    )
}

/// The origin binders `params`, a callee's whole declared list, declares
/// for its call to bind from the arguments: every `Origin` binder, and
/// every `OriginSet` one, which an argument whose type names it binds.
pub(in crate::checker) fn declared_origin_binders(
    ctx: &Context,
    params: &TableParams,
) -> impl Iterator<Item = ParamRef> + use<> {
    let params = params.generator(ctx);
    (DeclaredParams::new(ctx, &params).origin_references())
        .collect::<Vec<_>>()
        .into_iter()
}

/// Those of [`declared_origin_binders`] that take one origin.
pub(in crate::checker) fn single_origins(ctx: &Context, params: &TableParams) -> Vec<ParamRef> {
    let params = params.generator(ctx);
    (DeclaredParams::new(ctx, &params).params().iter())
        .filter(|param| !param.is_origin_set(ctx))
        .filter_map(DeclaredParam::origin_reference)
        .collect()
}

/// The origin binders among `params` whose `mut=` binder a bracket fixed
/// to `True` before the arguments bind them, as upstream binds explicit
/// parameters first: by a `mut=` argument among `mutabilities` (`f[m=True]`,
/// `V[m=True]`), or by a mutable origin `origins` binds to a sibling binder
/// that `mut=` binder governs too (`f[t=MutUntrackedOrigin]` over `o, t:
/// Origin[mut=m]`).
pub(in crate::checker) fn bracket_mutable_binders<'a>(
    ctx: &Context,
    params: &TableParams,
    mutabilities: impl IntoIterator<Item = (&'a ParamId, Option<bool>)>,
    origins: &[super::super::BoundOrigin],
) -> Vec<ParamRef> {
    let params = params.generator(ctx);
    let params = DeclaredParams::new(ctx, &params);
    let governor = |param: &DeclaredParam<'_>| {
        (params.governing_mutability(ctx, param)).map(DeclaredParam::param_id)
    };
    let fixed: Vec<_> = mutabilities
        .into_iter()
        .filter(|(_, mutable)| *mutable == Some(true))
        .map(|(id, _)| id.clone())
        .chain(
            origins
                .iter()
                .filter(|bound| bound.mutability == Some(OriginMutSlot::Known(true)))
                .filter_map(|bound| params.params().get(bound.slot).and_then(governor)),
        )
        .collect();
    (params.params().iter())
        .filter(|param| governor(param).is_some_and(|binder| fixed.contains(&binder)))
        .filter_map(DeclaredParam::origin_reference)
        .filter(|id| !origins.iter().any(|bound| bound.id == *id))
        .collect()
}

/// The parameter of `params`, a callee's or a struct's whole declared list,
/// that upstream reports first as failing to infer among its origin binders
/// and their `mut=` binders, spelled as upstream spells it: a `mut=` binder
/// `m` no bracket (`value_bound`), default, or bound sibling decides by its
/// name; a bare `o: Origin`'s implicit one as `mut`; a raw binder `r` (`r:
/// _LitOriginTypeOfMut[m]`) as `origin_of(r)`; and any other origin
/// binder as its type's implicit `origin_of(_mlir_origin)`. An origin
/// binder is bound when `origin_bound` holds of it, and a raw one also when
/// the sibling naming it as its `_mlir_origin` is. An `OriginSet` binder
/// is reported by its name, as upstream infers it as any parameter. The
/// origin of a positional collector is every call's to give
/// ([`DeclaredParams::is_collectors_origin`]).
pub(in crate::checker) fn uninferred_origin_parameter(
    ctx: &Context,
    params: &TableParams,
    origin_bound: &dyn Fn(ParamRef) -> bool,
    value_bound: &dyn Fn(&mojito_dialect::kgen::param::binder::ParamId) -> bool,
) -> Option<String> {
    let params = params.generator(ctx);
    let params = DeclaredParams::new(ctx, &params);
    let bound = |param: &DeclaredParam<'_>| {
        param.origin_reference().is_some_and(origin_bound)
            || (params.raw_origin_source(param))
                .and_then(DeclaredParam::origin_reference)
                .is_some_and(origin_bound)
    };
    let governs_bound = |mutability: &DeclaredParam<'_>| {
        params.params().iter().any(|param| {
            (params.governing_mutability(ctx, param))
                .is_some_and(|governor| governor.id() == mutability.id())
                && bound(param)
        })
    };
    // An alias-typed binder's implicit `$mut_o` is spelled as upstream's
    // `Origin` declares it.
    let spelled = |name: &str| {
        mojito_ast::ast::auto_binder_owner(name, "mut")
            .map_or_else(|| name.to_string(), |_| "mut".to_string())
    };
    let undeclared = |param: &DeclaredParam<'_>| {
        AstType(param.input)
            .dyn_cast::<OriginType>(ctx)
            .is_some_and(|ty| {
                matches!(ty.0, OriginMutSlot::Expr(read)
                if read_binder(ctx, read)
                    .filter(|binder| binder.is_unbound())
                    .and_then(|binder| binder.reference().ok())
                    .is_some_and(|binder| !value_bound(&binder.id)))
            })
    };
    params.params().iter().find_map(|param| {
        let name = &param.pog.name;
        if param.is_mutability {
            let decided = !matches!(param.pog.default, PogDefault::Absent)
                || value_bound(&param.param_id())
                || governs_bound(param);
            return (!decided).then(|| spelled(name));
        }
        if !param.is_origin() || bound(param) || params.is_collectors_origin(param) {
            return None;
        }
        Some(if param.is_origin_set(ctx) {
            name.clone()
        } else if param.is_raw_origin() {
            let raw = mojito_ast::ast::auto_binder_owner(name, "_mlir_origin");
            format!(
                "origin_of({})",
                raw.map_or(name.as_str(), |_| "_mlir_origin")
            )
        } else if undeclared(param) {
            "mut".to_string()
        } else {
            "origin_of(_mlir_origin)".to_string()
        })
    })
}

impl ConstructorOriginBindings {
    /// Substitute the bound binders into a parameter or field type
    /// ([`replace_struct_origins`]).
    pub(in crate::checker) fn bind(&self, ctx: &Context, ty: AstType) -> AstType {
        replace_struct_origins(ctx, ty, &self.bound)
    }

    /// [`Self::bind`] together with the origins `own`, the
    /// initializer's own binders' a call bound, in one substitution, so a
    /// struct binder's origin naming a caller's binder whose id is an own
    /// binder's, or the reverse, stays the caller's.
    pub(in crate::checker) fn substitute_with(
        &self,
        ctx: &Context,
        ty: AstType,
        own: &[(ParamRef, OriginKey)],
    ) -> AstType {
        let mut bound = self.bound.clone();
        for (id, origin) in own {
            bound.origins.entry(id.clone()).or_insert(*origin);
        }
        replace_struct_origins(ctx, ty, &bound)
    }

    /// [`Self::bind`] for a declared result, or a compile-time
    /// parameter's type checked against its argument: a binder this call
    /// bound only through a struct argument's origin tail (`v: View[o]`
    /// over `-> Pointer[T, o]`) takes its `mut` from `binder_mutability`
    /// too ([`OriginBindings::infer_mutabilities`]), as upstream infers `m`
    /// with `o`, so the type's pointers over it, and its reads of the
    /// `mut=` binder governing it, bind.
    pub(in crate::checker) fn substitute_result(
        &self,
        ctx: &Context,
        ty: AstType,
        binder_mutability: BinderMutability<'_>,
    ) -> AstType {
        let mut bound = self.bound.clone();
        bound.infer_mutabilities(ctx, binder_mutability);
        replace_struct_origins(ctx, ty, &bound)
    }

    /// Bind each bound binder `params` declares immutable (`o: ImmOrigin`)
    /// at `mut=False`, whatever its place's storage, as upstream converts the
    /// argument's origin to the binder's `Origin[mut=False]` type. A binder
    /// declared mutable over a read-only place is an error the fixed-mutability
    /// check reports, so it keeps what its place decides.
    pub(in crate::checker) fn fix_declared_mutabilities(
        &mut self,
        ctx: &Context,
        params: &DeclaredParams<'_>,
    ) {
        for param in params.params() {
            if let Some(id) = param.origin_reference()
                && param.declared_mutability(ctx) == Some(OriginMutSlot::Known(false))
                && self.bound.origins.contains_key(&id)
            {
                self.bound
                    .mutabilities
                    .insert(id, OriginMutSlot::Known(false).argument(ctx));
            }
        }
    }

    /// [`Self::substitute_result`] over a parameter list: a parameter over
    /// a bare `o: Origin` reads its `mut` as `o`'s implicit `mut=` binder,
    /// which the bound origin decides.
    pub(in crate::checker) fn substitute_result_all(
        &self,
        ctx: &Context,
        tys: &[AstType],
        binder_mutability: BinderMutability<'_>,
    ) -> Vec<AstType> {
        let mut bound = self.bound.clone();
        bound.infer_mutabilities(ctx, binder_mutability);
        tys.iter()
            .map(|ty| replace_struct_origins(ctx, *ty, &bound))
            .collect()
    }

    /// Whether the call bound no binder.
    pub(in crate::checker) fn is_empty(&self) -> bool {
        self.bound.is_empty()
    }

    /// What the call puts in the origin binder `id` where a `ref` type names
    /// it: the origin bound to it, at the mutability of that binding where
    /// it is decided, as upstream infers the binder's `mut` with its origin:
    /// a pointer's from its provenance, a struct tail's from its owner.
    pub(in crate::checker) fn operand(
        &self,
        id: &ParamRef,
        checker: &Checker<'_>,
    ) -> Option<super::OriginOperand> {
        let origin = *self.bound.origins.get(id)?;
        let mutability = self
            .bound_mutability(id, checker)
            .filter(|bound| bound.known().is_some());
        Some(super::OriginOperand { origin, mutability })
    }

    /// The origin each origin parameter of `params`, the struct's, takes at a
    /// call through an application spelling `tail`: the explicit origin where
    /// the application supplied one, else the origin its binder bound, else
    /// unbound, and a raw origin binder the origin its sibling binds.
    pub(in crate::checker) fn applied_origins(
        &self,
        ctx: &Context,
        params: &DeclaredParams<'_>,
        tail: &[OriginKey],
    ) -> Vec<OriginKey> {
        let slots: Vec<_> = params.origin_references().collect();
        let mut bound: Vec<_> = (slots.iter().zip(tail))
            .map(|(id, explicit)| match explicit.get(ctx) {
                OriginPayload::Unbound => self.tail(ctx, id).unwrap_or(*explicit),
                _ => *explicit,
            })
            .collect();
        let origin_params = params.params().iter().filter(|param| param.is_origin());
        for (index, param) in origin_params.enumerate() {
            if let Some(source) = params.raw_origin_source(param)
                && let Some(source) = slots.iter().position(|slot| source.has_id(&slot.id))
            {
                bound[index] = bound[source];
            }
        }
        bound
    }

    /// The origin binder `id` names in a constructed value's tail: its
    /// bound origin, a pointer argument's `_subtree` dropped.
    pub(in crate::checker) fn tail(&self, ctx: &Context, id: &ParamRef) -> Option<OriginKey> {
        (self.bound.origins.get(id)).map(|origin| tail_origin(ctx, *origin))
    }

    /// The mutability binder `id` was bound with: a pointer argument's,
    /// else the storage its origin names, each owner at the mutability
    /// `checker` lends a reference to it.
    pub(in crate::checker) fn bound_mutability(
        &self,
        id: &ParamRef,
        checker: &Checker<'_>,
    ) -> Option<OriginMutSlot> {
        let ctx = checker.ctx;
        (self.bound.mutabilities.get(id))
            .and_then(|value| truth(ctx, *value))
            .map(OriginMutSlot::Known)
            .or_else(|| self.pointer_binding(ctx, id).map(|(_, mutable)| mutable))
            .or_else(|| self.references.get(id).cloned())
            .or_else(|| {
                origin_mutability(ctx, *self.bound.origins.get(id)?, &|owner| {
                    checker.owner_reference_mutability(owner)
                })
            })
    }

    /// The canonical pointer origin and mutability a pointer argument
    /// bound binder `id` with ([`pointer_parts`]).
    fn pointer_binding(&self, ctx: &Context, id: &ParamRef) -> Option<(OriginKey, OriginMutSlot)> {
        let origin = *self.bound.origins.get(id)?;
        pointer_parts(ctx, origin, self.bound.mutability(ctx, id)?)
    }

    /// Bind binder `id` to a pointer argument's canonical `origin` and
    /// `mutability`; a second binding must name the same ones.
    fn bind_pointer(
        &mut self,
        ctx: &Context,
        id: &ParamRef,
        (origin, mutability): (OriginKey, OriginMutSlot),
        conflict: impl Fn() -> TypeError,
    ) -> Result<(), TypeError> {
        if !self.binders.binds(id) {
            return Ok(());
        }
        match self.pointer_binding(ctx, id) {
            None => {
                self.bound.origins.insert(id.clone(), origin);
                (self.bound.mutabilities).insert(id.clone(), mutability.argument(ctx));
                Ok(())
            }
            Some((bound, lent))
                if order::same_origin(ctx, bound, origin) && lent.is_same(ctx, &mutability) =>
            {
                Ok(())
            }
            Some(_) => Err(conflict()),
        }
    }

    /// Bind a tail slot; a second binding of the same slot must name the
    /// same storage (a subtree projection does not make it different).
    fn bind_origin(
        &mut self,
        ctx: &Context,
        id: &ParamRef,
        origin: OriginKey,
        conflict: impl Fn() -> TypeError,
    ) -> Result<(), TypeError> {
        if matches!(origin.get(ctx), OriginPayload::Unbound) || !self.binders.binds(id) {
            return Ok(());
        }
        let origin = tail_origin(ctx, origin);
        match self.bound.origins.get(id) {
            None => {
                self.bound.origins.insert(id.clone(), origin);
                Ok(())
            }
            Some(existing) if coerces_to(ctx, origin, *existing) => Ok(()),
            Some(_) => Err(conflict()),
        }
    }

    /// [`Self::bind_origin`] for a struct tail's argument `origin` of
    /// type `ty`: a set binds an unbound `OriginSet` binder and
    /// agrees with a bound one, since any set converts to any other.
    fn bind_origin_argument(
        &mut self,
        ctx: &Context,
        id: &ParamRef,
        (origin, ty): (OriginKey, TypeHandle),
        conflict: impl Fn() -> TypeError,
    ) -> Result<(), TypeError> {
        if isa::<OriginSetType>(ctx, ty) && self.bound.origins.contains_key(id) {
            return Ok(());
        }
        self.bind_origin(ctx, id, origin, conflict)
    }
}

impl Checker<'_> {
    /// A call's solved arguments over its callee's whole declared list
    /// `params`, as upstream's call holds a value for every declared
    /// parameter: `arguments`, the type and value binders' solutions over
    /// the list's argument view ([`DeclaredParams::argument_view`]), with each
    /// origin binder's origin in place, the one its bracket bound
    /// (`bracket`) or else the one the arguments' places bound it to
    /// (`bindings`), and each `mut=` binder's value, that origin's
    /// mutability. A mutability the caller's own `mut=` binder decides is
    /// a read of that binder, which the caller's instance closes, an
    /// implicit one no read in scope spells included
    /// ([`OriginMutSlot::argument`]), and only an undecided one is
    /// unsolved ([`PayloadTyArg::unsolved`]), upstream's `?`. A raw origin binder
    /// no bracket or place binds takes the
    /// binding of the sibling whose `_mlir_origin=` names it
    /// ([`DeclaredParams::raw_origin_source`]), and so does the `mut=` binder it
    /// governs, as upstream infers both from that sibling's type.
    /// `arguments` is returned as it stands when it is no solution of the
    /// argument view.
    pub(in crate::checker) fn declared_call_arguments(
        &self,
        params: &TableParams,
        arguments: &[PayloadTyArg],
        bracket: &HashMap<ParamRef, OriginKey>,
        bindings: Option<&ConstructorOriginBindings>,
    ) -> Vec<PayloadTyArg> {
        let params = params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        if arguments.len() != params.arguments_params().count()
            || arguments.len() == params.params().len()
        {
            return arguments.to_vec();
        }
        let own =
            |id: &ParamRef| (bracket.get(id).copied()).or_else(|| bindings?.tail(self.ctx, id));
        // The binder whose binding `param` takes: its own, else the sibling's
        // whose declared type names it as its `_mlir_origin`.
        let source = |param: &DeclaredParam<'_>| {
            let id = param.origin_reference()?;
            let sibling = || (params.raw_origin_source(param))?.origin_reference();
            Some(match own(&id) {
                Some(_) => id,
                None => sibling().unwrap_or(id),
            })
        };
        let origin = |id: Option<ParamRef>| {
            id.as_ref()
                .and_then(own)
                .unwrap_or_else(|| self.unbound_origin())
        };
        // The elements a call collects lend it no place of theirs
        // ([`mojito_dialect::variadic_list::element_origin`]), and the emitter
        // gives the origin of a pack the call forwards.
        let collected = |param: &DeclaredParam<'_>| {
            let mutability = param.declared_mutability(self.ctx)?.known()?;
            let origin = variadic_list::element_origin(self.ctx, mutability);
            (params.is_collectors_origin(param)).then_some(origin)
        };
        let mut solved = arguments.iter();
        let mut declared = (params.params().iter())
            .map(|param| {
                if param.is_origin() {
                    let origin = collected(param).unwrap_or_else(|| origin(source(param)));
                    return param.origin_argument(origin);
                }
                if !param.is_mutability {
                    return (solved.next().cloned())
                        .unwrap_or_else(|| self.deferred_argument(param));
                }
                let Some(governed) = params.governed_origin_position(self.ctx, param) else {
                    return self.unsolved_argument(param);
                };
                let id = source(&params.params()[governed]);
                let bound = (id.clone())
                    .filter(|id| !bracket.contains_key(id))
                    .and_then(|id| bindings?.bound_mutability(&id, self));
                let slot = self.call_mutability_slot(param, origin(id), bound.as_ref());
                PayloadTyArg::value(self.ctx, slot)
            })
            .collect::<Vec<_>>();
        params.type_origins(self.ctx, &mut declared);
        // A method's `o: Origin[mut=Self.mut]` is governed by its struct's
        // parameter, which the receiver decided: the origin's own mutability.
        for (param, argument) in params.params().iter().zip(&mut declared) {
            let foreign = (param.mutability_binder(self.ctx)).is_some_and(|binder| {
                !params.params().iter().any(|governing| governing.is(binder))
            });
            if let PayloadTyArg::Origin { origin, ty } = argument
                && foreign
            {
                let bound = source(param)
                    .filter(|id| !bracket.contains_key(id))
                    .and_then(|id| bindings?.bound_mutability(&id, self));
                let slot = (self.slot_mutability(*origin, bound.as_ref()))
                    .or_else(|| self.decided_binder_read(*origin, bound.as_ref()))
                    .and_then(|value| OriginMutSlot::of_argument(self.ctx, value))
                    .unwrap_or_else(|| OriginMutSlot::unsolved(self.ctx));
                *ty = OriginType::get(self.ctx, slot).into();
            }
        }
        declared
    }

    /// The value an origin's `mut=` binder `decl` holds where its governed
    /// origin is `origin`, as upstream's instance and call carry it in
    /// place: the origin's own when the origin alone decides it (a cast's,
    /// a static origin's `False`), else `bound`, the mutability a
    /// construction's arguments bound, when there is one, else the
    /// origin's own (a place's owner's). A mutability nothing decides
    /// yet (an unbound origin's, or one a binder out of scope decides)
    /// is unsolved ([`PayloadTyArg::unsolved`]), upstream's `?`, following its
    /// origin as an unbound slot and an origin binder do; a `mut=` binder
    /// in scope (`o: Origin[mut=m]`) decides it as its read, which the
    /// instance holds, as upstream's does. The value is of the type `ty`,
    /// a raw `!kgen.scalar<bool>` binder's (a `ref` argument's `x_is_mut`)
    /// the storage of the `Bool` mutability.
    pub(in crate::checker) fn origin_mutability_slot(
        &self,
        ty: TypeHandle,
        origin: OriginKey,
        bound: Option<&OriginMutSlot>,
    ) -> ParamKey {
        self.slot_mutability(origin, bound)
            .and_then(|slot| bool_at(self.ctx, slot, ty).ok())
            .unwrap_or_else(|| UnknownAttr::get(self.ctx, ty))
    }

    /// [`Self::origin_mutability_slot`]'s value where the origin, `bound`,
    /// or a binder in scope decides it: `None` where nothing does yet.
    pub(in crate::checker) fn slot_mutability(
        &self,
        origin: OriginKey,
        bound: Option<&OriginMutSlot>,
    ) -> Option<ParamKey> {
        let decided = self.decided_slot_mutability(origin, bound);
        Some(match decided {
            Some(OriginMutSlot::Known(mutable)) => {
                bool_constant(self.ctx, BoolDomain::Bool, mutable)
            }
            // A raw `!kgen.scalar<bool>` binder (a `ref` argument's
            // `x_is_mut`) decides it as the `Bool` its storage creates.
            Some(open)
                if let Some(read) = (self.mutability_binder(&open))
                    .and_then(|binder| self.mutability_binder_read(&binder)) =>
            {
                as_bool(self.ctx, read)
            }
            _ => symbolic_cast(self.ctx, origin)?,
        })
    }

    /// How a call of a callee declaring the whole list `params`, with
    /// `declared` its solved arguments over that list
    /// ([`Self::declared_call_arguments`]), binds the callee's value
    /// binders in the types it substitutes: over the whole list, its `mut=`
    /// binders among them, as upstream's call binds every declared
    /// parameter, else over its argument view's solutions `arguments`. A `mut=` binder the call leaves unsolved is bound to
    /// nothing and listed for [`Self::defer_mutability_reads`].
    pub(in crate::checker) fn call_values(
        &self,
        (params, declared): (&TableParams, &[PayloadTyArg]),
        arguments: &[PayloadTyArg],
    ) -> CallValues {
        let whole = declared.len() == params.len(self.ctx);
        let solved = if whole { declared } else { arguments };
        let params = params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let values = SolvedValues::of_application(self.ctx, &params, solved);
        let open = (params.params().iter().enumerate())
            .filter(|(index, param)| {
                param.is_mutability && (!whole || is_open(self.ctx, &declared[*index]))
            })
            .map(|(_, param)| param.param_id())
            .collect();
        CallValues { values, open }
    }

    /// `ty`, a callee's type a call substituted, with every struct
    /// instance's `mut=` slot that still reads a callee `mut=` binder the
    /// call left `open` ([`Self::call_values`]) unsolved again, as its
    /// governed origin is: the callee's binder is out of the caller's scope.
    pub(in crate::checker) fn defer_mutability_reads(
        &self,
        ty: AstType,
        open: &[mojito_dialect::kgen::param::binder::ParamId],
    ) -> AstType {
        if open.is_empty() {
            return ty;
        }
        let rule = StructArguments(|name: &str, arguments: Vec<PayloadTyArg>| {
            let Some(info) = self.structs.get(name) else {
                return Ok(arguments);
            };
            let params = info.params.generator(self.ctx);
            let params = DeclaredParams::new(self.ctx, &params);
            let deferred: Vec<_> = (params.aligned(&arguments).into_iter())
                .map(|(param, argument)| {
                    if param.is_mutability && reads_one_of(self.ctx, argument, open) {
                        param.unsolved(self.ctx)
                    } else {
                        argument.clone()
                    }
                })
                .collect();
            Ok(if deferred.len() == arguments.len() {
                deferred
            } else {
                arguments
            })
        });
        replaced(self.ctx, ty, &rule)
    }

    /// `ty` resolved at a call's `values` ([`Self::call_values`]): its
    /// dependent values closed, and every `mut=` read the call left open
    /// unsolved.
    pub(in crate::checker) fn resolve_call_dependent_ty(
        &self,
        ty: AstType,
        values: &CallValues,
    ) -> Result<AstType, TypeError> {
        self.resolve_dependent_ty(ty, &values.values)
            .map(|resolved| self.defer_mutability_reads(resolved, &values.open))
    }

    /// The value a struct application's `mut=` slot `param` holds when it
    /// is unsolved ([`PayloadTyArg::unsolved`]), read as its governed origin's
    /// mutability, as `Origin[mut=mut]` ties the two: the `Bool` or
    /// binder read the origin decides. `None`
    /// where nothing decides it yet (an unbound origin's).
    pub(in crate::checker) fn deferred_mutability_value(
        &self,
        params: &DeclaredParams<'_>,
        arguments: &[PayloadTyArg],
        param: &DeclaredParam<'_>,
    ) -> Option<ParamKey> {
        let governing = params.governed_origin_position(self.ctx, param)?;
        let governing = params.params()[governing].id();
        let (_, PayloadTyArg::Origin { origin, .. }) = (params.aligned(arguments).into_iter())
            .find(|(candidate, _)| candidate.id() == governing)?
        else {
            return None;
        };
        self.slot_mutability(*origin, None)
    }

    /// The value each origin `mut=` binder among `params`, a callee's whole
    /// declared list, takes from the origin `bindings` bound its origin to.
    pub(in crate::checker) fn own_origin_mutabilities(
        &self,
        params: &TableParams,
        bindings: &ConstructorOriginBindings,
    ) -> Vec<(ParamId, ParamKey)> {
        let params = params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let slots = self.own_origin_mutability_slots(&params, bindings);
        (slots.into_iter())
            .map(|(param, value, _)| (param.param_id(), value))
            .collect()
    }

    /// Each origin `mut=` parameter of `params` whose origin `bindings` bound,
    /// with its value and whether that origin decides it
    /// ([`Self::slot_mutability`]).
    fn own_origin_mutability_slots<'g>(
        &self,
        params: &DeclaredParams<'g>,
        bindings: &ConstructorOriginBindings,
    ) -> Vec<(DeclaredParam<'g>, ParamKey, bool)> {
        (params.mutability_params())
            .filter_map(|param| {
                let governed = params.governed_origin_position(self.ctx, param)?;
                let governed = params.params()[governed].origin_reference()?;
                let origin = *bindings.bound.origins.get(&governed)?;
                Some((param, origin, bindings.bound_mutability(&governed, self)))
            })
            .map(|(param, origin, bound)| {
                let ty = param.value_type(self.ctx);
                (
                    *param,
                    self.origin_mutability_slot(ty, origin, bound.as_ref()),
                    self.slot_mutability(origin, bound.as_ref()).is_some(),
                )
            })
            .collect()
    }

    /// The whole parameter list of the struct whose members are being
    /// checked, the binders `Self` holds.
    pub(in crate::checker) fn self_struct_params(&self) -> Option<&TableParams> {
        let self_ty = self.self_type()?;
        let owner = self_ty.dyn_cast::<StructType>(self.ctx)?;
        self.structs.get(&owner.symbol).map(|info| &info.params)
    }

    /// [`Self::own_origin_mutabilities`] as solved values, each binder the
    /// origins leave undecided left out.
    pub(in crate::checker) fn own_mutability_values(
        &self,
        params: &TableParams,
        bindings: &ConstructorOriginBindings,
    ) -> SolvedValues {
        let params = params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let slots = self.own_origin_mutability_slots(&params, bindings);
        (slots.into_iter())
            .filter(|(_, _, decided)| *decided)
            .map(|(param, value, _)| (param.param_id(), value))
            .collect()
    }

    /// The instance of the struct `info` whose argument binders take `view`
    /// and whose origin binders take `origins`, each origin's `mut=` binder
    /// holding its [`Self::origin_mutability_slot`] value, or the value an
    /// explicit `mut=` keyword gave it (`explicit`).
    pub(in crate::checker) fn place_struct_origins(
        &self,
        params: &TableParams,
        view: impl IntoIterator<Item = PayloadTyArg>,
        origins: impl IntoIterator<Item = OriginKey>,
        explicit: &[(ParamId, ParamKey)],
    ) -> Vec<PayloadTyArg> {
        self.place_origins(params, view, origins, &|param, origin| {
            (explicit.iter())
                .find(|(id, _)| param.has_id(id))
                .map_or_else(
                    || self.origin_mutability_slot(param.value_type(self.ctx), origin, None),
                    |(_, value)| *value,
                )
        })
    }

    /// The checked type of a construction: the solved argument view with
    /// the origins the application (`bracket`) and the arguments bound in
    /// place. An origin binder neither the application spells nor the
    /// arguments bound fails to infer, as upstream infers a parent struct's
    /// parameters from the initializer's arguments alone, named in
    /// upstream's words ([`uninferred_origin_parameter`]).
    pub(in crate::checker) fn constructed_type(
        &self,
        name: &str,
        view: Vec<PayloadTyArg>,
        bracket: &super::super::type_resolution::StructBracket,
        bindings: &ConstructorOriginBindings,
    ) -> Result<AstType, TypeError> {
        let arguments = match self.structs.get(name) {
            Some(info) => {
                let params = info.params.generator(self.ctx);
                let params = DeclaredParams::new(self.ctx, &params);
                let slots = || params.origin_references();
                let origin_params = || params.params().iter().filter(|param| param.is_origin());
                let bound = bindings.applied_origins(self.ctx, &params, &bracket.origins);
                let origin_bound = |id: ParamRef| {
                    (bound.iter().zip(slots()))
                        .any(|(origin, slot)| slot == id && !self.is_unbound(*origin))
                };
                if let Some(param) = origin_params()
                    .find(|param| param.origin_reference().is_some_and(|id| !origin_bound(id)))
                {
                    let parameter = uninferred_origin_parameter(
                        self.ctx,
                        &info.params,
                        &origin_bound,
                        &|binder| bracket.mutabilities.iter().any(|(id, _)| id == binder),
                    )
                    .unwrap_or_else(|| param.pog.name.clone());
                    return Err(TypeError::BadCall {
                        func: name.to_string(),
                        reason: format!(
                            "failed to infer parameter '{parameter}' of parent struct '{name}'"
                        ),
                    });
                }
                let origins = bound
                    .into_iter()
                    .zip(origin_params())
                    .map(|(origin, param)| self.slot_converted_origin(param, origin))
                    .collect::<Vec<_>>();
                let view = (view.into_iter())
                    .filter(|argument| !matches!(argument, PayloadTyArg::Origin { .. }));
                self.place_origins(&info.params, view, origins, &|param, origin| {
                    let id = param.param_id();
                    if let Some((_, value)) =
                        bracket.mutabilities.iter().find(|(bound, _)| *bound == id)
                    {
                        return *value;
                    }
                    let bound = (params.governed_origin_position(self.ctx, param))
                        .and_then(|governed| params.params()[governed].origin_reference())
                        .and_then(|id| bindings.bound_mutability(&id, self));
                    // A pointer's `mut` is its canonical form's: the
                    // mutability binder's own read where one decides it,
                    // which a place below a `ref[o]` parameter carries.
                    if name == LangItem::Pointer.linked()
                        && let Some(read) = self.decided_binder_read(origin, bound.as_ref())
                    {
                        return read;
                    }
                    self.origin_mutability_slot(param.value_type(self.ctx), origin, bound.as_ref())
                })
            }
            None => view,
        };
        Ok(self.struct_instance_type(name, arguments))
    }

    /// Bind the struct origin binders the selected constructor's parameters
    /// name from the arguments filling those slots, and check every slot
    /// naming an explicitly applied origin against its argument.
    ///
    /// `bound` pairs each argument expression with the parameter index it
    /// fills and that parameter's declared (unsubstituted) type; `arg_tys`
    /// runs parallel to it. The result maps each struct binder to what the
    /// call binds it to, for substitution into the parameter types before
    /// coercion ([`ConstructorOriginBindings::bind`]) and for the
    /// constructed value's tail.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::checker) fn bind_constructor_origins(
        &self,
        struct_name: &str,
        callee: &str,
        params: &TableParams,
        sig: &MethodSig,
        bound: &[(usize, &Expr, AstType)],
        arg_tys: &[AstType],
        application: StructApplication<'_>,
    ) -> Result<ConstructorOriginBindings, TypeError> {
        let receiver = self.receiver_origin();
        let explicit = SuppliedOrigins {
            origins: application.origins,
            receiver,
            checker: self,
        };
        let declared = params.generator(self.ctx);
        let declared = DeclaredParams::new(self.ctx, &declared);
        let mut bindings = ConstructorOriginBindings::default();
        for ((index, expression, pattern), &actual) in bound.iter().zip(arg_tys) {
            let parameter = sig.names.get(*index).map_or("?", String::as_str);
            let context = || format!("argument '{parameter}' to '{struct_name}.{callee}'");
            let converted = self.view_conversion_actual((*pattern, actual), expression, params);
            Self::bind_origin_pattern(
                struct_name,
                &context,
                &declared,
                *pattern,
                converted.unwrap_or(actual),
                explicit,
                &mut bindings,
            )?;
            // A `ref[o]` parameter naming the initializer's own origin
            // binder lends it the argument's place, which `out self` may
            // refine the struct's own binder over.
            if let Some(id) = (sig.conventions.get(*index) == Some(&Some(ArgConvention::Ref)))
                .then(|| sig.ref_argument(self.ctx, *index))
                .flatten()
                .and_then(|reference| {
                    mojito_dialect::lit::origin::origin_parameter(self.ctx, reference.origin.origin)
                })
                .filter(|id| declared_origin_binders(self.ctx, &sig.declared).any(|own| own == *id))
                && let Some((actual, _)) = self.reference_argument(expression)
            {
                bindings.bind_origin(self.ctx, &id, actual, || {
                    conflicting_binding(struct_name, parameter)
                })?;
            }
            // A `ref [Self.o]` parameter binds its binder to the argument's
            // origin: a reference-valued place (a `ref [o]` parameter of the
            // enclosing signature) carries its declared origin, any other
            // place its own.
            if let Some((id, _)) = sig.owner_origin_binder(self.ctx, *index)
                && let Some(slot) = declared.declaring(&id.id)
                && let Some((borrowed, lent)) = self.reference_argument(expression)
            {
                if let Some(supplied) = explicit.find(&id)
                    && !explicit.admits(borrowed, supplied.origin)
                {
                    return Err(TypeError::TypeMismatch {
                        expected: format!(
                            "a reference whose origin is the supplied '{}' argument",
                            slot.pog.name
                        ),
                        found: format!(
                            "a reference of origin {}",
                            self.printed_origin_key(borrowed)
                        ),
                        context: context(),
                    });
                }
                bindings.bind_origin(self.ctx, &id, borrowed, || {
                    conflicting_binding(struct_name, &slot.pog.name)
                })?;
                // A `Pointer`'s place origin folds with a decided `mut`
                // only, so a place reached through a `ref` whose `mut=`
                // binder is out of scope (a bare `ref` parameter's) lends
                // it immutably.
                let lent = match lent {
                    Some(OriginMutSlot::Expr(_))
                        if struct_name == LangItem::Pointer.linked()
                            && place_owner(self.ctx, borrowed).is_some()
                            && (lent.as_ref())
                                .and_then(|open| self.mutability_binder(open))
                                .is_some_and(|binder| {
                                    self.mutability_binder_read(&binder).is_none()
                                }) =>
                    {
                        Some(OriginMutSlot::Known(false))
                    }
                    Some(OriginMutSlot::Expr(_)) | None => None,
                    known => known,
                };
                if let Some(lent) = lent
                    && bindings.binders.binds(&id)
                {
                    bindings.references.entry(id).or_insert(lent);
                }
            }
        }
        // A struct origin binder whose `mut=` binder the bracket fixed to
        // `True` (`V[m=True](q)`) takes no immutable argument origin.
        for id in bracket_mutable_binders(
            self.ctx,
            params,
            application
                .mutabilities
                .iter()
                .map(|(id, value)| (id, truth(self.ctx, *value))),
            application.origins,
        ) {
            let bound = bindings.bound_mutability(&id, self);
            let Some(slot) = (bound == Some(OriginMutSlot::Known(false)))
                .then(|| declared.declaring(&id.id))
                .flatten()
            else {
                continue;
            };
            return Err(TypeError::TypeMismatch {
                expected: format!(
                    "a mutable origin for parameter '{}' of '{struct_name}'",
                    slot.pog.name
                ),
                found: "an immutable origin".to_string(),
                context: format!("argument to '{struct_name}.{callee}'"),
            });
        }
        self.bind_refined_origins(struct_name, sig, application, &mut bindings)?;
        Ok(bindings)
    }

    /// Bind the struct origin slots an initializer's `out self` refines to
    /// the origin the refinement spells (`out self: StaticString` on
    /// `StringSpan[origin]` binds `origin` to the static origin), as the
    /// pin's call result is its declared result with the call's solutions
    /// substituted: an initializer's own binder (`-> ImmOrigin[_mlir_origin=
    /// v._mlir_origin]`) takes what the call bound it to, and a known `mut=`
    /// slot the refinement spells casts the slot's origin to it. An
    /// explicitly applied origin naming different storage, or an explicit
    /// `mut=` naming a different mutability, makes the initializer no
    /// candidate.
    pub(in crate::checker) fn bind_refined_origins(
        &self,
        struct_name: &str,
        sig: &MethodSig,
        application: StructApplication<'_>,
        bindings: &mut ConstructorOriginBindings,
    ) -> Result<(), TypeError> {
        let (Some(refined), Some(info)) = (&sig.refined_self, self.structs.get(struct_name)) else {
            return Ok(());
        };
        let refined = refined
            .dyn_cast::<StructType>(self.ctx)
            .map_or_default(|applied| applied.args.clone());
        let own: Vec<ParamRef> = declared_origin_binders(self.ctx, &sig.declared).collect();
        let declared = info.params.generator(self.ctx);
        let declared = DeclaredParams::new(self.ctx, &declared);
        for (defined, param) in refined.iter().zip(declared.params()) {
            let (PayloadTyArg::Origin { origin, .. }, Some(id)) =
                (defined, param.origin_reference())
            else {
                continue;
            };
            let origin = *origin;
            let names_own = |id: &PayloadBinder| own.contains(&ParamRef::from(id));
            // A struct binder or `Self` leaves the slot unrefined.
            match origin.get(self.ctx) {
                OriginPayload::SelfRef => continue,
                OriginPayload::Binder(param) if !names_own(param) => continue,
                _ => {}
            }
            // The constructor's own binders the arguments or its bracket
            // solved (`out self: V[Self.T, ImmOrigin(src)]`) are the call's.
            let mut origin = super::substitute_origin_params(self.ctx, origin, &|binder| {
                bindings.tail(self.ctx, &binder).or_else(|| {
                    application
                        .own
                        .iter()
                        .find(|(candidate, _)| *candidate == binder)
                        .map(|(_, origin)| *origin)
                })
            });
            if matches!(origin.get(self.ctx), OriginPayload::Binder(param) if names_own(param)) {
                continue;
            }
            if let Some(governing) = declared.governing_mutability(self.ctx, param)
                && let Some(mutable) = (declared.params().iter())
                    .position(|candidate| candidate.id() == governing.id())
                    .and_then(|slot| refined.get(slot))
                    .and_then(|argument| argument.as_bool(self.ctx))
            {
                if let Some((_, spelled)) = application
                    .mutabilities
                    .iter()
                    .find(|(candidate, _)| *candidate == governing.param_id())
                    .filter(|(_, spelled)| truth(self.ctx, *spelled) != Some(mutable))
                {
                    return Err(TypeError::TypeMismatch {
                        expected: self.printer().source(*spelled).to_string(),
                        found: mutable.to_string(),
                        context: format!(
                            "parameter '{}' of the return type '{}'",
                            governing.pog.name,
                            sig.refined_self.map_or_else(String::new, |instance| {
                                instance.display(self.printer()).to_string()
                            })
                        ),
                    });
                }
                let cast = mut_cast(self.ctx, origin, OriginMutSlot::Known(mutable));
                origin = self.fold_origin_mut_cast(cast);
            }
            // An applied `ImmOrigin(o)` takes the refinement's `o` as that
            // cast, whatever the refined `mut=` slot is spelled over.
            if let Some(applied) = application.origins.iter().find(|applied| {
                applied.id == id && is_immutable_cast_of(self.ctx, applied.origin, origin)
            }) {
                origin = applied.origin;
            }
            let conflict = || conflicting_binding(struct_name, &param.pog.name);
            if application
                .origins
                .iter()
                .any(|applied| applied.id == id && !coerces_to(self.ctx, origin, applied.origin))
            {
                return Err(conflict());
            }
            bindings.bind_origin(self.ctx, &id, origin, conflict)?;
        }
        Ok(())
    }

    /// Bind the struct origin binders a `@fieldwise_init` construction's
    /// field types name from the arguments filling those fields, checking
    /// them against the explicitly applied origins like a hand-written
    /// constructor's parameters. `arg_tys` are the types the arguments
    /// solve as: a view conversion's result where one converts the argument
    /// to its field ([`Self::view_conversion_actual`]).
    pub(in crate::checker) fn bind_fieldwise_origins(
        &self,
        struct_name: &str,
        info: &crate::checker::StructInfo,
        arg_tys: &[AstType],
        explicit: &[super::super::BoundOrigin],
    ) -> Result<ConstructorOriginBindings, TypeError> {
        let receiver = self.receiver_origin();
        let explicit = SuppliedOrigins {
            origins: explicit,
            receiver,
            checker: self,
        };
        let mut bindings = ConstructorOriginBindings::default();
        let params = info.params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        for ((field, pattern), actual) in info.fields.iter().zip(arg_tys) {
            let context = || format!("field '{field}' of '{struct_name}'");
            Self::bind_origin_pattern(
                struct_name,
                &context,
                &params,
                *pattern,
                *actual,
                explicit,
                &mut bindings,
            )?;
        }
        Ok(bindings)
    }

    /// Bind a callable's own origin binders from the arguments filling the
    /// parameters that name them: pointer binders through
    /// [`Self::bind_callable_pointer_origins`], and struct origin tails
    /// (`def stash[o: Origin](mut sink: List[RefBox[o]], var box: RefBox[o])`
    /// called with a `List[RefBox[origin_of(view)]]`) from the actuals' tails.
    /// `bound` pairs a parameter index with the actual type.
    pub(in crate::checker) fn bind_callee_origins(
        &self,
        callee: &str,
        names: &[String],
        params: &[AstType],
        bound: &[(usize, AstType)],
        binders: CalleeBinders,
    ) -> Result<ConstructorOriginBindings, TypeError> {
        let pointers =
            self.bind_callable_pointer_origins(callee, names, params, bound, &binders)?;
        let mut bindings = ConstructorOriginBindings {
            bound: OriginBindings::default(),
            references: HashMap::new(),
            binders,
        };
        for (id, (origin, mutability)) in pointers {
            bindings.bound.origins.insert(id.clone(), origin);
            bindings
                .bound
                .mutabilities
                .insert(id, mutability.argument(self.ctx));
        }
        for (index, actual) in bound {
            let Some(pattern) = params.get(*index) else {
                continue;
            };
            let parameter = names.get(*index).map_or("?", String::as_str);
            bind_callable_tail_pattern(self.ctx, *pattern, *actual, &mut bindings, &|| {
                TypeError::BadCall {
                    func: callee.to_string(),
                    reason: format!(
                        "arguments bind conflicting origins for parameter '{parameter}'"
                    ),
                }
            })?;
        }
        Ok(bindings)
    }

    /// Bind a callable's own origin binders named by its pointer-typed
    /// parameters from the arguments filling those slots
    /// (`def peek[o: Origin](p: Pointer[Int, o])` called with `Pointer(to=x)`
    /// binds `o` to `x`'s provenance). A `MutOrigin` binder rejects an
    /// immutable-origin actual; a projected binder is checked by coercion,
    /// not bound. `bound` pairs a parameter index with the actual type; a
    /// binder `binders` does not bind is an enclosing struct's, left alone.
    fn bind_callable_pointer_origins(
        &self,
        callee: &str,
        names: &[String],
        params: &[AstType],
        bound: &[(usize, AstType)],
        binders: &CalleeBinders,
    ) -> Result<HashMap<ParamRef, (OriginKey, OriginMutSlot)>, TypeError> {
        let ctx = self.ctx;
        let mut bindings: HashMap<ParamRef, (OriginKey, OriginMutSlot)> = HashMap::new();
        let canonical = |ty: AstType| {
            (ty.pointer_or_lit_ref(ctx)).and_then(|reference| reference_provenance(ctx, &reference))
        };
        for (index, actual) in bound {
            let (Some((pattern, mutability)), Some(actual_origin)) = (
                params.get(*index).copied().and_then(canonical),
                canonical(*actual),
            ) else {
                continue;
            };
            let Some((id, projection)) = binder_projection(ctx, pattern) else {
                continue;
            };
            if !binders.binds(&id) {
                continue;
            }
            let parameter = names.get(*index).map_or("?", String::as_str);
            if mutability == OriginMutSlot::Known(true)
                && let Some(found) = not_statically_mutable(ctx, &actual_origin)
            {
                return Err(TypeError::TypeMismatch {
                    expected: format!(
                        "a mutable-origin pointer for parameter '{parameter}' of '{callee}'"
                    ),
                    found,
                    context: format!("argument '{parameter}' to '{callee}'"),
                });
            }
            if !projection.is_empty() {
                continue;
            }
            match bindings.get(&id) {
                None => {
                    bindings.insert(id, actual_origin);
                }
                Some((origin, mutability))
                    if order::same_origin(ctx, *origin, actual_origin.0)
                        && mutability.is_same(ctx, &actual_origin.1) => {}
                Some(_) => {
                    return Err(TypeError::BadCall {
                        func: callee.to_string(),
                        reason: format!(
                            "arguments bind conflicting origins for parameter '{parameter}'"
                        ),
                    });
                }
            }
        }
        Ok(bindings)
    }

    /// The mutability `origin` decides by itself: a place's owner's, a
    /// static or cast origin's, a projection's base's, or an enclosing
    /// binder's ([`Self::bound_origin_mutability`]).
    pub(in crate::checker) fn decided_origin_mutability(
        &self,
        origin: OriginKey,
    ) -> Option<OriginMutSlot> {
        let (root, _) = root_and_path(self.ctx, origin);
        match root.get(self.ctx) {
            OriginPayload::Binder(_) | OriginPayload::OriginOf(_) => {
                self.bound_origin_mutability(root)
            }
            // The receiver's origin has the receiver's capability.
            OriginPayload::SelfRef => self.argument_mutability("self"),
            _ => origin_mutability(self.ctx, root, &|owner| {
                self.owner_reference_mutability(owner)
            }),
        }
    }

    /// The origin a struct's origin slot `param` holds for the origin its
    /// construction bound: an `ImmOrigin` (`Origin[mut=False]`) slot holds
    /// the `ImmOrigin(o)` cast of an `o` not already immutable, as
    /// upstream's implicit conversion of the inferred origin to the slot's
    /// type makes it, and as the slot's explicit annotation resolves.
    fn slot_converted_origin(&self, param: &DeclaredParam<'_>, origin: OriginKey) -> OriginKey {
        match param.declared_mutability(self.ctx) {
            Some(immutable @ OriginMutSlot::Known(false)) => {
                self.fold_origin_mut_cast(mut_cast(self.ctx, origin, immutable))
            }
            _ => origin,
        }
    }

    /// The mutability the enclosing origin binder `id` declares
    /// ([`DeclaredParam::declared_mutability`]); a sibling of the list being
    /// classified counts as enclosing.
    pub(in crate::checker) fn enclosing_origin_mutability(
        &self,
        binder: &ParamId,
    ) -> Option<OriginMutSlot> {
        let declared = self.origin_parameter_in_scope(binder)?;
        self.declared_origin_mutability(&declared.declared())
    }

    /// The mutability a reference through the origin parameter `param`
    /// carries: its fixed `mut`, else its `mut=` binder's symbolic one. A
    /// `mut=` binder a list classified out of its scope names by spelling
    /// alone resolves to the value parameter of that spelling in scope. `None` for an origin set
    /// and a `mut=` nothing resolves.
    pub(in crate::checker) fn declared_origin_mutability(
        &self,
        param: &DeclaredParam<'_>,
    ) -> Option<OriginMutSlot> {
        let unbound = self
            .origin_mutability_binder(param)
            .filter(|binder| binder.is_unbound() && &*binder.name != "_");
        match unbound {
            Some(binder) => self.mutability_binder_named(&binder.name),
            None => param.declared_mutability(self.ctx),
        }
    }

    /// The symbolic mutability of the value parameter `name` in scope: the
    /// enclosing struct's own (a member reads it through `Self`), the
    /// scope's, or the enclosing list's.
    fn mutability_binder_named(&self, name: &str) -> Option<OriginMutSlot> {
        let declared = |params: &TableParams| {
            let params = params.generator(self.ctx);
            (DeclaredParams::new(self.ctx, &params).params().iter())
                .find(|param| param.is_value() && param.pog.name == name)
                .map(|param| PayloadBinder::from_ref(&param.reference()))
        };
        self.value_parameter_in_scope(name)
            .and_then(|read| read_binder(self.ctx, read))
            .filter(|binder| !binder.is_unbound())
            .cloned()
            .or_else(|| declared(&self.enclosing_params))
            .or_else(|| self.self_struct_params().and_then(declared))
            .map(|binder| OriginMutSlot::of_binder(self.ctx, &binder))
    }

    /// The mutability of the enclosing origin binder `origin` is rooted
    /// in, through projections and mutability casts
    /// ([`Self::enclosing_origin_mutability`]): upstream's `m` for an
    /// origin of type `Origin[mut=m]`. `None` for an origin no enclosing
    /// binder roots (a place, the receiver, a fixed origin).
    pub(in crate::checker) fn rooted_binder_mutability(
        &self,
        origin: OriginKey,
    ) -> Option<OriginMutSlot> {
        match root_and_path(self.ctx, origin).0.get(self.ctx) {
            OriginPayload::Binder(id) | OriginPayload::OriginOf(id) => {
                self.enclosing_origin_mutability(&id.param_id())
            }
            OriginPayload::MutCast { operand, .. } => self.rooted_binder_mutability(*operand),
            _ => None,
        }
    }

    /// The read of the `mut=` binder `binder` when it is a value parameter
    /// in scope: the enclosing struct's own parameter a member reads
    /// through `Self` ([`Self::own_struct_binder_read`]), or a parameter
    /// of the scope.
    pub(in crate::checker) fn mutability_binder_read(&self, binder: &ParamRef) -> Option<ParamKey> {
        self.own_struct_binder_read(binder).or_else(|| {
            let read = self.value_parameter_in_scope(&binder.name)?;
            read_binder(self.ctx, read)
                .is_some_and(|read| is_declared_by(read, &binder.id))
                .then_some(read)
        })
    }

    /// The read of `binder` as the enclosing struct's own parameter, the
    /// argument `Self` holds for it ([`DeclaredParam::own_argument`]), when the
    /// struct whose members are being checked declares it: a member reads
    /// its struct's binders through `Self`, never as a bare name.
    fn own_struct_binder_read(&self, binder: &ParamRef) -> Option<ParamKey> {
        let params = self.self_struct_params()?.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let own = (params.params().iter()).find(|param| param.param_id() == binder.id)?;
        own.own_argument(self.ctx).as_residual(self.ctx)
    }

    /// The origin an argument lends to a `ref [o]` parameter: a
    /// reference-valued place (a `ref [o]` parameter of the enclosing
    /// signature, a `ref` binding) carries its declared origin, any other
    /// place its own storage, and a temporary the hidden slot it
    /// materializes into; beside it, the capability the argument lends
    /// where its reference records one: a pointer dereference lends the
    /// pointer's, not its holder's.
    pub(in crate::checker) fn reference_argument(
        &self,
        expression: &Expr,
    ) -> Option<(OriginKey, Option<OriginMutSlot>)> {
        // A `ref [o]` parameter of the enclosing signature lends its binder.
        if let Some((id, _)) = self.clause_bound_place(expression) {
            return Some((binder_origin(self.ctx, &id), None));
        }
        // A lent receiver lends `origin_of(self)` (`Pointer(to=self)`).
        if let Some(mutability) = self.lent_receiver(expression) {
            let receiver = Uniqued::new(self.ctx, OriginPayload::SelfRef);
            return Some((receiver, Some(mutability)));
        }
        self.returned_reference_parameter_origin(expression)
            .map(|origin| (origin, None))
            .or_else(|| {
                self.argument_reference_actual(expression)
                    .ok()
                    .map(|reference| {
                        let lent = reference.origin.mutability(self.ctx);
                        (reference.origin.origin, lent)
                    })
            })
    }

    /// The mutability [`Self::origin_mutability_slot`] decides for an
    /// origin `origin`: the origin's own when it alone decides it (a
    /// cast's, a static origin's), else `bound`, else the origin's own
    /// through its owner or enclosing binder.
    fn decided_slot_mutability(
        &self,
        origin: OriginKey,
        bound: Option<&OriginMutSlot>,
    ) -> Option<OriginMutSlot> {
        static_mutability(self.ctx, origin)
            .map(OriginMutSlot::Known)
            .or_else(|| bound.cloned())
            .or_else(|| self.decided_origin_mutability(origin))
    }

    /// The value a call records in its callee's `mut=` binder `param`
    /// governing `origin`: [`Self::origin_mutability_slot`]'s, except that
    /// a mutability a binder of the caller decides that no read in scope
    /// spells (an implicit `x_is_mut`) is that binder's read
    /// ([`OriginMutSlot::argument`]), as upstream's call reads the
    /// caller's inferred `mut`, rather than the callee's own binder, which
    /// no caller binds. One nothing decides is unsolved.
    fn call_mutability_slot(
        &self,
        param: &DeclaredParam<'_>,
        origin: OriginKey,
        bound: Option<&OriginMutSlot>,
    ) -> ParamKey {
        let ty = param.value_type(self.ctx);
        (self.slot_mutability(origin, bound))
            .or_else(|| self.decided_binder_read(origin, bound))
            .map_or_else(
                || UnknownAttr::get(self.ctx, ty),
                |value| bool_at(self.ctx, value, ty).unwrap_or(value),
            )
    }

    /// The read of the binder that alone decides the mutability of `origin`
    /// ([`Self::decided_slot_mutability`]), in scope or not.
    fn decided_binder_read(
        &self,
        origin: OriginKey,
        bound: Option<&OriginMutSlot>,
    ) -> Option<ParamKey> {
        self.decided_slot_mutability(origin, bound)
            .filter(|decided| decided.reads_binder(self.ctx))
            .map(|decided| decided.argument(self.ctx))
    }

    /// `view` and `origins` at the parameters of `params` that take them, each
    /// in declared order, as upstream's `!kgen.struct` holds one argument per
    /// parameter: an origin `origins` leaves out unbound, and each origin's
    /// `mut=` parameter at the value `mutability` gives it. `view` followed by
    /// `origins` when `view` is not one argument per argument parameter (a
    /// struct keyed on its lone pack, applied element by element).
    fn place_origins(
        &self,
        params: &TableParams,
        view: impl IntoIterator<Item = PayloadTyArg>,
        origins: impl IntoIterator<Item = OriginKey>,
        mutability: &dyn Fn(&DeclaredParam<'_>, OriginKey) -> ParamKey,
    ) -> Vec<PayloadTyArg> {
        let params = params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let view: Vec<PayloadTyArg> = view.into_iter().collect();
        let mut origins = origins.into_iter();
        if view.len() != params.arguments_params().count() {
            return (view.into_iter())
                .chain(origins.map(|origin| PayloadTyArg::undeclared_origin(self.ctx, origin)))
                .collect();
        }
        let mut view = view.into_iter();
        let mut placed = (params.params().iter())
            .map(|param| {
                if param.is_origin() {
                    let origin = origins.next().unwrap_or_else(|| self.unbound_origin());
                    param.origin_argument(origin)
                } else if param.is_mutability {
                    self.unsolved_argument(param)
                } else {
                    view.next().unwrap_or_else(|| self.deferred_argument(param))
                }
            })
            .collect::<Vec<_>>();
        params.place_raw_origins(&mut placed);
        for (index, param) in params.params().iter().enumerate() {
            if !param.is_mutability {
                continue;
            }
            let governed = (params.governed_origin_position(self.ctx, param))
                .and_then(|governed| placed[governed].as_origin())
                .unwrap_or_else(|| self.unbound_origin());
            placed[index] = PayloadTyArg::value(self.ctx, mutability(param, governed));
        }
        params.type_origins(self.ctx, &mut placed);
        placed
    }

    /// Bind the struct binders one declared parameter or field type names
    /// from the actual filling it: a pointer's or `!lit.ref`'s binder from
    /// the actual pointer's or `!lit.ref`'s provenance, a reference's binder from the reference's origin, and a
    /// struct-typed pattern's tail binders from the actual's tail (recursing
    /// through nested type arguments and tuples).
    #[allow(clippy::too_many_arguments)]
    fn bind_origin_pattern(
        struct_name: &str,
        context: &dyn Fn() -> String,
        params: &DeclaredParams<'_>,
        pattern: AstType,
        actual: AstType,
        explicit: SuppliedOrigins<'_>,
        bindings: &mut ConstructorOriginBindings,
    ) -> Result<(), TypeError> {
        let ctx = explicit.checker.ctx;
        let slot_of = |id: &ParamRef| params.declaring(&id.id);
        if let Some((declared, reference)) = pattern.matching_pointer_parts(ctx, actual)
            && let Some((id, projection, actual_origin)) =
                projected_binder_provenance(ctx, &declared, &reference)
        {
            let Some(slot) = slot_of(&id) else {
                return Ok(());
            };
            let requires_mut = slot.declared_mutability(ctx) == Some(OriginMutSlot::Known(true));
            if requires_mut && let Some(found) = not_statically_mutable(ctx, &actual_origin) {
                return Err(TypeError::TypeMismatch {
                    expected: format!(
                        "a mutable-origin pointer for parameter '{}' of '{struct_name}'",
                        slot.pog.name
                    ),
                    found,
                    context: context(),
                });
            }
            if let Some(supplied) = explicit.find(&id) {
                let actual = actual_origin.0;
                let within = if loan_origin(ctx, actual).is_some() {
                    explicit.admits(actual, supplied.origin)
                } else {
                    is_untracked(ctx, supplied.origin)
                        || (is_static(ctx, actual) && is_static(ctx, supplied.origin))
                };
                if !within {
                    return Err(TypeError::TypeMismatch {
                        expected: format!(
                            "a pointer whose origin is the supplied '{}' argument",
                            slot.pog.name
                        ),
                        found: format!(
                            "a pointer of origin {}",
                            explicit.checker.printed_origin_key(actual)
                        ),
                        context: context(),
                    });
                }
            }
            // A projected parameter origin (`Self.origin._subtree`)
            // binds the provenance below the projection; one the actual
            // does not end in is checked by coercion, not bound.
            let (actual, mutability) = actual_origin;
            let Some(base) = without_projection(ctx, actual, &projection) else {
                return Ok(());
            };
            return bindings.bind_pointer(ctx, &id, (base, mutability), || {
                conflicting_binding(struct_name, &slot.pog.name)
            });
        }
        if let (Some(declared), Some(reference)) = (
            pattern.dyn_cast::<RefType>(ctx),
            actual.dyn_cast::<RefType>(ctx),
        ) {
            let OriginPayload::Binder(id) = declared.origin.origin.get(ctx) else {
                return Ok(());
            };
            let id = ParamRef::from(id);
            let Some(slot) = slot_of(&id) else {
                return Ok(());
            };
            let lent = reference.origin.origin;
            if let Some(supplied) = explicit.find(&id)
                && !explicit.admits(lent, supplied.origin)
            {
                return Err(TypeError::TypeMismatch {
                    expected: format!(
                        "a reference whose origin is the supplied '{}' argument",
                        slot.pog.name
                    ),
                    found: format!(
                        "a reference of origin {}",
                        explicit.checker.printed_origin_key(lent)
                    ),
                    context: context(),
                });
            }
            return bindings.bind_origin(ctx, &id, lent, || {
                conflicting_binding(struct_name, &slot.pog.name)
            });
        }
        if let Some((pattern, actual)) = matching_applications(ctx, pattern, actual) {
            for (pattern, actual) in pattern.args.iter().zip(&actual.args) {
                match (pattern, actual) {
                    (PayloadTyArg::Ty(pattern), PayloadTyArg::Ty(actual)) => {
                        Self::bind_origin_pattern(
                            struct_name,
                            context,
                            params,
                            AstType(*pattern),
                            AstType(*actual),
                            explicit,
                            bindings,
                        )?;
                    }
                    (
                        PayloadTyArg::Origin { origin, .. },
                        PayloadTyArg::Origin { origin: actual, ty },
                    ) if let OriginPayload::Binder(id) = origin.get(ctx) => {
                        let id = ParamRef::from(id);
                        let (actual, ty) = (*actual, *ty);
                        // A binder past the struct's is the
                        // constructor's own (`other: V[Self.T, src]`),
                        // which the source's tail solves.
                        let Some(slot) = slot_of(&id) else {
                            bindings.bind_origin_argument(ctx, &id, (actual, ty), || {
                                TypeError::BadCall {
                                    func: struct_name.to_string(),
                                    reason: format!("{} binds conflicting origins", context()),
                                }
                            })?;
                            continue;
                        };
                        if let Some(supplied) = explicit.find(&id)
                            && isa::<OriginType>(ctx, ty)
                            && !matches!(actual.get(ctx), OriginPayload::Unbound)
                            && !explicit.admits(actual, supplied.origin)
                        {
                            return Err(TypeError::TypeMismatch {
                                expected: format!(
                                    "a value whose origin is the supplied '{}' argument",
                                    slot.pog.name
                                ),
                                found: format!(
                                    "a value of origin {}",
                                    explicit.checker.printed_origin_key(actual)
                                ),
                                context: context(),
                            });
                        }
                        bindings.bind_origin_argument(ctx, &id, (actual, ty), || {
                            conflicting_binding(struct_name, &slot.pog.name)
                        })?;
                    }
                    // The actual's closed `mut` binds the struct's
                    // `mut=` binder the pattern's slot reads, with the
                    // origin it governs, as upstream unifies the two
                    // applications (`Span[Byte, Self.origin]` against
                    // `Span[True, UInt8, o]` binds `Self.mut` to `True`).
                    (PayloadTyArg::Val(read), PayloadTyArg::Val(value)) => {
                        if let Some((read, mutable)) = closed_mutability(ctx, *read, *value)
                            && let Some(governed) = (params.mutability_params())
                                .find(|param| param.param_id() == read)
                                .and_then(|param| params.governed_origin_position(ctx, param))
                                .and_then(|governed| params.params()[governed].origin_reference())
                                .filter(|id| bindings.binders.binds(id))
                        {
                            bindings
                                .bound
                                .mutabilities
                                .entry(governed)
                                .or_insert(mutable);
                        }
                    }
                    _ => {}
                }
            }
            return Ok(());
        }
        for (pattern, actual) in matching_storage(ctx, pattern, actual) {
            Self::bind_origin_pattern(
                struct_name,
                context,
                params,
                pattern,
                actual,
                explicit,
                bindings,
            )?;
        }
        Ok(())
    }
}

/// Whether a parameter type names a callee origin binder: a `Pointer[T, o]`,
/// a `ref[o]` referent, or a struct carrying `o` in its origin tail.
pub(in crate::checker) fn names_origin_binder(ctx: &Context, parameter: AstType) -> bool {
    names_origin_binder_in(ctx, parameter, &|_| true)
}

/// [`names_origin_binder`] for the binders `among` admits, each as it is named
/// outside `parameter`: no parameter of a function type in it.
pub(in crate::checker) fn names_origin_binder_in(
    ctx: &Context,
    parameter: AstType,
    among: &dyn Fn(ParamRef) -> bool,
) -> bool {
    let finder = NamedOrigins {
        among,
        found: Cell::new(false),
    };
    // A type the walk does not list names what was found before it.
    let _ = Replacing::new(ctx, &finder).ty(parameter.0);
    finder.found.get()
}

/// [`names_origin_binder_in`]'s walk, a replacer that replaces nothing.
struct NamedOrigins<'a> {
    among: &'a dyn Fn(ParamRef) -> bool,
    found: Cell<bool>,
}

impl ParameterReplacer for NamedOrigins<'_> {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let (ctx, held) = (walk.context(), AstType(ty));
        let admits = |named: Option<ParamRef>| {
            named
                .and_then(|named| walk.outside(&PayloadBinder::from_ref(&named)))
                .is_some_and(|named| (self.among)(ParamRef::from(&named)))
        };
        let found = if let Some(reference) = held.pointer_or_lit_ref(ctx) {
            admits(projected_binder(ctx, uncast(ctx, reference.origin.origin)))
        } else if let Some(reference) = held.dyn_cast::<RefType>(ctx) {
            admits(origin_parameter(ctx, reference.origin.origin))
        } else {
            held.non_pointer_struct(ctx).is_some_and(|held| {
                (held.args.iter()).any(|argument| match argument {
                    PayloadTyArg::Origin { origin, .. } => admits(origin_parameter(ctx, *origin)),
                    _ => false,
                })
            })
        };
        self.found.set(self.found.get() || found);
        Ok(self.found.get().then_some(ty))
    }
}

/// Bind the callee origin binders a parameter type's struct tails (and
/// reference origins) name from the actual's, recursing through type
/// arguments and tuples. Pointer binders are the pointer solver's.
fn bind_callable_tail_pattern(
    ctx: &Context,
    pattern: AstType,
    actual: AstType,
    bindings: &mut ConstructorOriginBindings,
    conflict: &dyn Fn() -> TypeError,
) -> Result<(), TypeError> {
    // A pointer nested in a type argument (`Layout[Pointer[Int, o]]`)
    // binds its binder from the actual's provenance; a projected binder
    // (`o._get_owned_interior["element"]`) binds the provenance below
    // the projection, and one the actual does not end in is checked by
    // coercion, not bound.
    if let Some((declared, provenance)) = pattern.matching_pointer_parts(ctx, actual) {
        let below = (AstType(declared.referent), AstType(provenance.referent));
        if let Some((id, projection, (actual, mutability))) =
            projected_binder_provenance(ctx, &declared, &provenance)
            && let Some(base) = without_projection(ctx, actual, &projection)
        {
            bindings.bind_pointer(ctx, &id, (base, mutability), conflict)?;
        }
        return bind_callable_tail_pattern(ctx, below.0, below.1, bindings, conflict);
    }
    if let Some((pattern, actual)) = matching_applications(ctx, pattern, actual) {
        for (pattern, actual) in pattern.args.iter().zip(&actual.args) {
            match (pattern, actual) {
                (PayloadTyArg::Ty(pattern), PayloadTyArg::Ty(actual)) => {
                    bind_callable_tail_pattern(
                        ctx,
                        AstType(*pattern),
                        AstType(*actual),
                        bindings,
                        conflict,
                    )?;
                }
                (
                    PayloadTyArg::Origin { origin, .. },
                    PayloadTyArg::Origin { origin: actual, ty },
                ) if let OriginPayload::Binder(id) = origin.get(ctx) => {
                    let (id, actual) = (ParamRef::from(id), (*actual, *ty));
                    bindings.bind_origin_argument(ctx, &id, actual, conflict)?;
                }
                // The actual's closed `mut` binds the `mut=` binder the
                // pattern's slot reads, as upstream unifies the two
                // applications ([`OriginBindings::govern`]).
                (PayloadTyArg::Val(read), PayloadTyArg::Val(value)) => {
                    if let Some((read, mutable)) = closed_mutability(ctx, *read, *value) {
                        bindings
                            .bound
                            .read_mutabilities
                            .entry(read)
                            .or_insert(mutable);
                    }
                }
                _ => {}
            }
        }
        return Ok(());
    }
    if let (Some(declared), Some(reference)) = (
        pattern.dyn_cast::<RefType>(ctx),
        actual.dyn_cast::<RefType>(ctx),
    ) && let OriginPayload::Binder(id) = declared.origin.origin.get(ctx)
    {
        let id = ParamRef::from(id);
        bindings.bind_origin(ctx, &id, reference.origin.origin, conflict)?;
        // A `ref[o]` argument over `o: Origin[mut=m]` lends `m` its
        // capability, as upstream's `!lit.ref` binds both.
        if (declared.origin.mutability(ctx)).is_some_and(|slot| slot.reads_binder(ctx))
            && bindings.binders.binds(&id)
            && let Some(lent) = reference.origin.mutability(ctx)
        {
            bindings.references.entry(id).or_insert(lent);
        }
    }
    let below = pattern
        .referent(ctx)
        .zip(actual.referent(ctx))
        .into_iter()
        .chain(matching_storage(ctx, pattern, actual));
    for (pattern, actual) in below {
        bind_callable_tail_pattern(ctx, pattern, actual, bindings, conflict)?;
    }
    Ok(())
}

/// An origin binder a reference's pattern projects, its projection, and the
/// provenance of the reference that binds it.
type ProjectedProvenance = (ParamRef, Vec<PayloadSeg>, (OriginKey, OriginMutSlot));

/// The origin binder the reference `pattern` projects, below the `actual`
/// reference that binds it.
fn projected_binder_provenance(
    ctx: &Context,
    pattern: &RefType,
    actual: &RefType,
) -> Option<ProjectedProvenance> {
    let (origin, _) = reference_provenance(ctx, pattern)?;
    let (id, projection) = binder_projection(ctx, origin)?;
    Some((id, projection, reference_provenance(ctx, actual)?))
}

/// The origin and the mutability a pointer holding `reference` is spelled with
/// ([`pointer_parts`]).
fn reference_provenance(ctx: &Context, reference: &RefType) -> Option<(OriginKey, OriginMutSlot)> {
    pointer_parts(
        ctx,
        reference.origin.origin,
        reference.origin.mutability(ctx)?,
    )
}

/// The applications a pattern and its actual are, of one struct other than
/// `SIMD` and of as many arguments.
fn matching_applications(
    ctx: &Context,
    pattern: AstType,
    actual: AstType,
) -> Option<(StructType, StructType)> {
    let pattern = pattern.non_simd_struct(ctx)?;
    let actual = actual.dyn_cast::<StructType>(ctx)?;
    (pattern.symbol == actual.symbol && pattern.args.len() == actual.args.len())
        .then(|| (pattern.clone(), actual.clone()))
}

/// The elements of a pattern's and its actual's tuple storage, paired.
fn matching_storage(
    ctx: &Context,
    pattern: AstType,
    actual: AstType,
) -> impl Iterator<Item = (AstType, AstType)> + use<> {
    pattern
        .storage_elements(ctx)
        .zip(actual.storage_elements(ctx))
        .filter(|(patterns, actuals)| patterns.len() == actuals.len())
        .into_iter()
        .flat_map(|(patterns, actuals)| patterns.into_iter().zip(actuals))
}

/// The `mut=` binder a pattern's value argument reads and the `Bool` its
/// actual closes it to, when they are those.
fn closed_mutability(
    ctx: &Context,
    read: ParamKey,
    value: ParamKey,
) -> Option<(ParamId, ParamKey)> {
    let value = OriginMutSlot::Known(truth(ctx, value)?).argument(ctx);
    Some((read_binder(ctx, read)?.param_id(), value))
}

/// The origin a struct tail records for a bound slot: the storage identity,
/// without the subtree projection a pointer's loan domain may carry.
fn tail_origin(ctx: &Context, origin: OriginKey) -> OriginKey {
    if let Some((operand, cast)) = cast_parts(ctx, origin) {
        return mut_cast(ctx, tail_origin(ctx, operand), cast);
    }
    match origin.get(ctx) {
        OriginPayload::Union(members) => {
            union(ctx, members.iter().map(|member| tail_origin(ctx, *member)))
        }
        _ => without_subtree(ctx, origin),
    }
}

/// The mutability of a reference over `origin`: its owner's for a place,
/// mutable for a union only when every member is.
fn origin_mutability(
    ctx: &Context,
    origin: OriginKey,
    owner_mutability: &dyn Fn(OwnerId) -> OriginMutSlot,
) -> Option<OriginMutSlot> {
    if let Some(owner) = place_owner(ctx, origin) {
        return Some(owner_mutability(owner));
    }
    match origin.get(ctx) {
        OriginPayload::Union(members) if !members.is_empty() => {
            let mutable = members.iter().all(|member| {
                origin_mutability(ctx, *member, owner_mutability)
                    == Some(OriginMutSlot::Known(true))
            });
            Some(OriginMutSlot::Known(mutable))
        }
        _ => static_mutability(ctx, origin).map(OriginMutSlot::Known),
    }
}

fn conflicting_binding(struct_name: &str, slot: &str) -> TypeError {
    TypeError::BadCall {
        func: struct_name.to_string(),
        reason: format!("arguments bind conflicting origins for parameter '{slot}'"),
    }
}

/// Whether `argument`, a value no constant closes, reads one of the binders
/// `open`.
fn reads_one_of(ctx: &Context, argument: &PayloadTyArg, open: &[ParamId]) -> bool {
    let PayloadTyArg::Val(value) = argument else {
        return false;
    };
    !matches!(value.node(ctx), Some(PayloadNode::Constant(_)))
        && parameter_references(ctx, argument).is_ok_and(|read| {
            read.iter().any(|binder| {
                (open.iter()).any(|id| *id.owner == *binder.owner && id.slot as u64 == binder.slot)
            })
        })
}

/// Why a pointer of provenance `origin` does not pass a `MutOrigin` binder,
/// `None` when it does: an immutable origin, or a callable's own origin
/// binder whose mutability is itself a parameter, which upstream converts to
/// `MutOrigin` no more than an immutable one. The receiver's symbolic
/// `origin_of(self)` still passes (R1215).
fn not_statically_mutable(
    ctx: &Context,
    (origin, mutability): &(OriginKey, OriginMutSlot),
) -> Option<String> {
    match mutability.known() {
        Some(false) => Some("an immutable-origin pointer".to_string()),
        None if binder_projection(ctx, *origin).is_some() => {
            Some("a pointer whose origin's mutability is a parameter".to_string())
        }
        _ => None,
    }
}
