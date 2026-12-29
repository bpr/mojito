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
use mojito_ast::lang_items::LangItem;
use mojito_dialect::kgen::param::PayloadNode;
use mojito_dialect::kgen::param::boolean::truth;
use mojito_dialect::kgen::param::order;
use mojito_dialect::kgen::parameter_evaluator::parameter_references;
use mojito_dialect::lit::origin::{
    OriginKey, coerces_to, mut_cast, pointer_parts, projected_binder, uncast, union,
    without_subtree,
};
use mojito_dialect::lit::types::{OriginMutSlot, OriginType, RefType};
use mojito_dialect::types::{PayloadOriginKind, dyn_cast};
use mojito_types::origin::{Mutability, Origin, OriginParamId, OriginSeg};

/// The struct origin binders one construction binds: each binder's one
/// origin, and the `mut` a pointer argument bound it with.
#[derive(Default)]
pub(in crate::checker) struct ConstructorOriginBindings {
    pub(in crate::checker) bound: OriginBindings,
    /// The capability a `ref` argument lent a binder, where it is not its
    /// origin's storage's: a pointer dereference's is the pointer's.
    references: HashMap<OriginParamId, Mutability>,
    /// The binders this binding binds.
    binders: CalleeBinders,
}

/// The value bindings a call substitutes into its callee's types
/// ([`Checker::call_values`]): `values`, and the callee `mut=` binders the
/// call leaves `open`, whose reads [`Checker::defer_mutability_reads`]
/// defers.
#[derive(Default)]
pub(in crate::checker) struct CallValues {
    pub(in crate::checker) values: DependentValues,
    pub(in crate::checker) open: Vec<mojito_types::param_expr::ParamId>,
}

/// The origin binders a callee's call binds from its arguments: every one
/// its parameters name (a function value's contract), or exactly those a
/// declared list declares, a method's numbered past its struct's, which its
/// receiver or construction binds instead.
#[derive(Clone, Default)]
pub(in crate::checker) enum CalleeBinders {
    #[default]
    Every,
    Declared(Vec<OriginParamId>),
}

impl CalleeBinders {
    /// Whether the call binds the binder `id`.
    pub(in crate::checker) fn binds(&self, id: OriginParamId) -> bool {
        match self {
            Self::Every => true,
            Self::Declared(declared) => declared.contains(&id),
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
    pub(in crate::checker) mutabilities: &'a [(mojito_types::param_expr::ParamId, ParamExpr)],
    pub(in crate::checker) own: &'a [(OriginParamId, OriginKey)],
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
    fn find(&self, id: OriginParamId) -> Option<&super::super::BoundOrigin> {
        self.origins.iter().find(|origin| origin.id == id)
    }

    /// Whether `actual` converts to the supplied `allowed`, each read in the
    /// body's frame: every member of `actual` must be a member of `allowed`
    /// or a field or element projection of one, as upstream converts an
    /// argument to its parameter's type through `OriginType::covers`, so a
    /// field's origin is its holder's but an owner's interior storage is
    /// not its owner's ([`origin_converts_to`]).
    fn admits(&self, actual: OriginKey, allowed: &Origin) -> Result<bool, TypeError> {
        let ctx = self.checker.ctx;
        let here = |origin: OriginKey| {
            self.checker
                .clause_binders_in_body(self.receiver.map_or(origin, |receiver| {
                    super::rebase_self_origin(ctx, origin, receiver)
                }))
        };
        let allowed = self.checker.origin_key(allowed)?;
        Ok(origin_converts_to(ctx, here(actual), here(allowed)))
    }
}

/// Whether `target` is the `ImmOrigin` cast of `origin`, which an immutable
/// slot takes `origin` as.
pub(in crate::checker) fn is_immutable_cast_of(target: &Origin, origin: &Origin) -> bool {
    matches!(
        target,
        Origin::MutCast(base, mojito_types::types::LitOriginMut::Known(false))
            if origin.coerces_to(base)
    )
}

/// The origin binders `decls`, a callee's whole declared list, declares
/// for its call to bind from the arguments: every `Origin` binder, and
/// every `OriginSet` one, which an argument whose type names it binds.
pub(in crate::checker) fn declared_origin_binders(
    decls: &[ParamDecl],
) -> impl Iterator<Item = OriginParamId> + '_ {
    decls.iter().filter_map(|decl| match decl {
        ParamDecl::Origin { origin, .. } => Some(*origin),
        _ => None,
    })
}

/// The origin binders among `decls` whose `mut=` binder a bracket fixed
/// to `True` before the arguments bind them, as upstream binds explicit
/// parameters first: by a `mut=` argument among `mutabilities` (`f[m=True]`,
/// `V[m=True]`), or by a mutable origin `origins` binds to a sibling binder
/// that `mut=` binder governs too (`f[t=MutUntrackedOrigin]` over `o, t:
/// Origin[mut=m]`).
pub(in crate::checker) fn bracket_mutable_binders<'a>(
    decls: &[ParamDecl],
    mutabilities: impl IntoIterator<Item = (&'a mojito_types::param_expr::ParamId, &'a ParamExpr)>,
    origins: &[super::super::BoundOrigin],
) -> Vec<OriginParamId> {
    let governor = |decl: &ParamDecl| match decl {
        ParamDecl::Origin {
            mutability: mojito_types::types::OriginMutability::Binder(binder),
            ..
        } => Some(binder.id.clone()),
        _ => None,
    };
    let fixed: Vec<_> = mutabilities
        .into_iter()
        .filter(|(_, value)| value.as_bool() == Some(true))
        .map(|(id, _)| id.clone())
        .chain(
            origins
                .iter()
                .filter(|bound| bound.mutability == Some(Mutability::Mutable))
                .filter_map(|bound| decls.get(bound.slot).and_then(governor)),
        )
        .collect();
    decls
        .iter()
        .filter_map(|decl| match decl {
            ParamDecl::Origin { origin, .. }
                if governor(decl).is_some_and(|binder| fixed.contains(&binder))
                    && !origins.iter().any(|bound| bound.id == *origin) =>
            {
                Some(*origin)
            }
            _ => None,
        })
        .collect()
}

/// The parameter of `decls`, a callee's or a struct's whole declared list,
/// that upstream reports first as failing to infer among its origin binders
/// and their `mut=` binders, spelled as upstream spells it: a `mut=` binder
/// `m` no bracket (`value_bound`), default, or bound sibling decides by its
/// name; a bare `o: Origin`'s implicit one as `mut`; a raw binder `r` (`r:
/// _LitOriginTypeOfMut[m]`) as `origin_of(r)`; and any other origin
/// binder as its type's implicit `origin_of(_mlir_origin)`. An origin
/// binder is bound when `origin_bound` holds of it, and a raw one also when
/// the sibling naming it as its `_mlir_origin` is. An `OriginSet` binder
/// is reported by its name, as upstream infers it as any parameter.
pub(in crate::checker) fn uninferred_origin_parameter(
    decls: &[ParamDecl],
    origin_bound: &dyn Fn(OriginParamId) -> bool,
    value_bound: &dyn Fn(&mojito_types::param_expr::ParamId) -> bool,
) -> Option<String> {
    use mojito_types::types::OriginMutability;
    let bound = |id: OriginParamId| {
        origin_bound(id) || ParamDecl::raw_origin_source(decls, id).is_some_and(origin_bound)
    };
    let governs_bound = |binder: &mojito_types::param_expr::ParamId| {
        decls.iter().any(|decl| {
            matches!(decl, ParamDecl::Origin {
                origin,
                mutability: OriginMutability::Binder(governor),
                ..
            } if governor.id == *binder && bound(*origin))
        })
    };
    // An alias-typed binder's implicit `$mut_o` is spelled as upstream's
    // `Origin` declares it.
    let spelled = |name: &str| {
        mojito_ast::ast::auto_binder_owner(name, "mut")
            .map_or_else(|| name.to_string(), |_| "mut".to_string())
    };
    decls.iter().find_map(|decl| match decl {
        ParamDecl::Value {
            id, name, default, ..
        } if decl.is_origin_mutability_binder(decls) => {
            (default.is_none() && !value_bound(id) && !governs_bound(id)).then(|| spelled(name))
        }
        ParamDecl::Origin { origin, .. } if bound(*origin) => None,
        ParamDecl::Origin {
            name,
            mutability: OriginMutability::Set,
            ..
        } => Some(name.clone()),
        ParamDecl::Origin {
            name, lit: true, ..
        } => Some(format!(
            "origin_of({})",
            mojito_ast::ast::auto_binder_owner(name, "_mlir_origin")
                .map_or(name.as_str(), |_| "_mlir_origin")
        )),
        ParamDecl::Origin {
            mutability: OriginMutability::Binder(binder),
            ..
        } if binder.is_unbound() && !value_bound(&binder.id) => Some("mut".to_string()),
        ParamDecl::Origin { .. } => Some("origin_of(_mlir_origin)".to_string()),
        _ => None,
    })
}

impl ConstructorOriginBindings {
    /// Substitute the bound binders into a parameter or field type
    /// ([`replace_struct_origins`]).
    pub(in crate::checker) fn bind(&self, seam: &Seam<'_>, ty: AstType) -> AstType {
        replace_struct_origins(seam.ctx(), ty, &self.bound)
    }

    /// [`Self::bind`] together with the origins `own`, the
    /// initializer's own binders' a call bound, in one substitution, so a
    /// struct binder's origin naming a caller's binder whose id is an own
    /// binder's, or the reverse, stays the caller's.
    pub(in crate::checker) fn substitute_with(
        &self,
        seam: &Seam<'_>,
        ty: AstType,
        own: &[(OriginParamId, OriginKey)],
    ) -> AstType {
        let mut bound = self.bound.clone();
        for (id, origin) in own {
            bound.origins.entry(*id).or_insert(*origin);
        }
        replace_struct_origins(seam.ctx(), ty, &bound)
    }

    /// [`Self::bind`] for a declared result, or a compile-time
    /// parameter's type checked against its argument: a binder this call
    /// bound only through a struct argument's origin tail (`v: View[o]`
    /// over `-> Pointer[T, o]`) takes its `mut` from `binder_mutability`
    /// too ([`OriginBindings::infer_mutabilities`]), as upstream infers `m`
    /// with `o`, so the type's pointers over it, and its reads of the
    /// `mut=` binder governing it, bind. `ty` itself where
    /// `binder_mutability` refuses.
    pub(in crate::checker) fn substitute_result(
        &self,
        seam: &Seam<'_>,
        ty: AstType,
        binder_mutability: BinderMutability<'_>,
    ) -> AstType {
        let mut bound = self.bound.clone();
        if (bound.infer_mutabilities(seam.ctx(), binder_mutability)).is_err() {
            return ty;
        }
        replace_struct_origins(seam.ctx(), ty, &bound)
    }

    /// Bind each bound binder `decls` declares immutable (`o: ImmOrigin`)
    /// at `mut=False`, whatever its place's storage, as upstream converts the
    /// argument's origin to the binder's `Origin[mut=False]` type. A binder
    /// declared mutable over a read-only place is an error the fixed-mutability
    /// check reports, so it keeps what its place decides.
    pub(in crate::checker) fn fix_declared_mutabilities(
        &mut self,
        ctx: &Context,
        decls: &[ParamDecl],
    ) {
        for decl in decls {
            if let ParamDecl::Origin {
                origin,
                mutability: mojito_types::types::OriginMutability::Fixed(false),
                ..
            } = decl
                && self.bound.origins.contains_key(origin)
            {
                self.bound
                    .mutabilities
                    .insert(*origin, OriginMutSlot::Known(false).argument(ctx));
            }
        }
    }

    /// [`Self::substitute_result`] over a parameter list: a parameter over
    /// a bare `o: Origin` reads its `mut` as `o`'s implicit `mut=` binder,
    /// which the bound origin decides.
    pub(in crate::checker) fn substitute_result_all(
        &self,
        seam: &Seam<'_>,
        tys: &[AstType],
        binder_mutability: BinderMutability<'_>,
    ) -> Vec<AstType> {
        let mut bound = self.bound.clone();
        if (bound.infer_mutabilities(seam.ctx(), binder_mutability)).is_err() {
            return tys.to_vec();
        }
        tys.iter()
            .map(|ty| replace_struct_origins(seam.ctx(), *ty, &bound))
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
    ///
    /// # Errors
    ///
    /// Those of [`Self::bound_mutability`].
    pub(in crate::checker) fn operand(
        &self,
        id: OriginParamId,
        checker: &Checker<'_>,
    ) -> Result<Option<super::OriginOperand>, String> {
        let Some(&origin) = self.bound.origins.get(&id) else {
            return Ok(None);
        };
        let mutability = self
            .bound_mutability(id, checker)?
            .and_then(|bound| bound.known())
            .map(OriginMutSlot::Known);
        Ok(Some(super::OriginOperand { origin, mutability }))
    }

    /// The constructed value's origin tail: each slot's explicit origin where
    /// the application supplied one, else the origin its binder bound, else
    /// unbound.
    ///
    /// # Errors
    ///
    /// What [`Seam`] refuses.
    pub(in crate::checker) fn bind_origins(
        &self,
        seam: &Seam<'_>,
        slots: impl Iterator<Item = OriginParamId>,
        tail: &[Origin],
    ) -> Result<Vec<Origin>, String> {
        slots
            .zip(tail)
            .map(|(id, explicit)| match explicit {
                Origin::Unbound => self
                    .tail(seam.ctx(), id)
                    .map_or(Ok(Origin::Unbound), |bound| seam.origin(bound)),
                bound => Ok(bound.clone()),
            })
            .collect()
    }

    /// The origin binder `id` names in a constructed value's tail: its
    /// bound origin, a pointer argument's `_subtree` dropped.
    pub(in crate::checker) fn tail(&self, ctx: &Context, id: OriginParamId) -> Option<OriginKey> {
        (self.bound.origins.get(&id)).map(|origin| tail_origin(ctx, *origin))
    }

    /// The mutability binder `id` was bound with: a pointer argument's,
    /// else the storage its origin names, each owner at the mutability
    /// `checker` lends a reference to it.
    ///
    /// # Errors
    ///
    /// What [`Seam`] refuses.
    pub(in crate::checker) fn bound_mutability(
        &self,
        id: OriginParamId,
        checker: &Checker<'_>,
    ) -> Result<Option<Mutability>, String> {
        let (ctx, seam) = (checker.ctx, &checker.seam);
        if let Some(mutable) =
            (self.bound.mutabilities.get(&id)).and_then(|value| truth(ctx, *value))
        {
            return Ok(Some(Mutability::of(mutable)));
        }
        if let Some((_, mutability)) = self.pointer_binding(ctx, id) {
            return seam.mutability(&mutability).map(Some);
        }
        if let Some(mutability) = self.references.get(&id) {
            return Ok(Some(mutability.clone()));
        }
        let Some(&origin) = self.bound.origins.get(&id) else {
            return Ok(None);
        };
        Ok(origin_mutability(&seam.origin(origin)?, &|owner| {
            checker.owner_reference_mutability(owner)
        }))
    }

    /// The canonical pointer origin and mutability a pointer argument
    /// bound binder `id` with ([`pointer_parts`]).
    fn pointer_binding(
        &self,
        ctx: &Context,
        id: OriginParamId,
    ) -> Option<(OriginKey, OriginMutSlot)> {
        let origin = *self.bound.origins.get(&id)?;
        pointer_parts(ctx, origin, self.bound.mutability(ctx, id)?)
    }

    /// Bind binder `id` to a pointer argument's canonical `origin` and
    /// `mutability`; a second binding must name the same ones.
    fn bind_pointer(
        &mut self,
        ctx: &Context,
        id: OriginParamId,
        (origin, mutability): (OriginKey, OriginMutSlot),
        conflict: impl Fn() -> TypeError,
    ) -> Result<(), TypeError> {
        if !self.binders.binds(id) {
            return Ok(());
        }
        match self.pointer_binding(ctx, id) {
            None => {
                self.bound.origins.insert(id, origin);
                self.bound.mutabilities.insert(id, mutability.argument(ctx));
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
        id: OriginParamId,
        origin: OriginKey,
        conflict: impl Fn() -> TypeError,
    ) -> Result<(), TypeError> {
        if matches!(origin.get(ctx), OriginPayload::Unbound) || !self.binders.binds(id) {
            return Ok(());
        }
        let origin = tail_origin(ctx, origin);
        match self.bound.origins.get(&id) {
            None => {
                self.bound.origins.insert(id, origin);
                Ok(())
            }
            Some(existing) if coerces_to(ctx, origin, *existing) => Ok(()),
            Some(_) => Err(conflict()),
        }
    }

    /// [`Self::bind_origin`] for a struct tail's argument `origin` of
    /// attribute type `kind`: a set binds an unbound `OriginSet` binder and
    /// agrees with a bound one, since any set converts to any other.
    fn bind_origin_argument(
        &mut self,
        ctx: &Context,
        id: OriginParamId,
        (origin, kind): (OriginKey, PayloadOriginKind),
        conflict: impl Fn() -> TypeError,
    ) -> Result<(), TypeError> {
        if kind == PayloadOriginKind::Set && self.bound.origins.contains_key(&id) {
            return Ok(());
        }
        self.bind_origin(ctx, id, origin, conflict)
    }
}

impl Checker<'_> {
    /// A call's solved arguments over its callee's whole declared list
    /// `decls`, as upstream's call holds a value for every declared
    /// parameter: `arguments`, the type and value binders' solutions over
    /// the list's argument view ([`ParamDecl::argument_view`]), with each
    /// origin binder's origin in place, the one its bracket bound
    /// (`bracket`) or else the one the arguments' places bound it to
    /// (`bindings`), and each `mut=` binder's value, that origin's
    /// mutability. A mutability the caller's own `mut=` binder decides is
    /// a read of that binder, which the caller's instance closes, an
    /// implicit one no read in scope spells included
    /// ([`Mutability::mut_argument`]), and only an undecided one is
    /// unsolved ([`TyArg::unsolved`]), upstream's `?`. A raw origin binder
    /// no bracket or place binds takes the
    /// binding of the sibling whose `_mlir_origin=` names it
    /// ([`ParamDecl::raw_origin_source`]), and so does the `mut=` binder it
    /// governs, as upstream infers both from that sibling's type.
    /// `arguments` is returned as it stands when it is no solution of the
    /// argument view.
    ///
    /// # Errors
    ///
    /// What [`Seam`] refuses.
    pub(in crate::checker) fn declared_call_arguments(
        &self,
        decls: &[ParamDecl],
        arguments: &[TyArg],
        bracket: &HashMap<OriginParamId, OriginKey>,
        bindings: Option<&ConstructorOriginBindings>,
    ) -> Result<Vec<TyArg>, TypeError> {
        if arguments.len() != ParamDecl::argument_binders(decls).count()
            || arguments.len() == decls.len()
        {
            return Ok(arguments.to_vec());
        }
        let own = |id: OriginParamId| {
            (bracket.get(&id).copied()).or_else(|| bindings?.tail(self.ctx, id))
        };
        // The binder whose binding `id` takes: its own, else the sibling's
        // whose declared type names it as its `_mlir_origin`.
        let source = |id: OriginParamId| match own(id) {
            Some(_) => id,
            None => ParamDecl::raw_origin_source(decls, id).unwrap_or(id),
        };
        let origin = |id: OriginParamId| {
            own(source(id)).map_or(Ok(Origin::Unbound), |origin| self.held_origin(origin))
        };
        let bound = |id: OriginParamId| {
            bindings.map_or(Ok(None), |bindings| {
                held(bindings.bound_mutability(source(id), self))
            })
        };
        let mut solved = arguments.iter();
        decls
            .iter()
            .map(|decl| {
                Ok(match decl {
                    ParamDecl::Origin { origin: id, .. } => TyArg::origin_for(decl, origin(*id)?),
                    _ if decl.is_origin_mutability_binder(decls) => {
                        match ParamDecl::governing_origin(decls, decl.id()) {
                            None => TyArg::unsolved(decl),
                            Some(id) => {
                                let bound = if bracket.contains_key(&source(id)) {
                                    None
                                } else {
                                    bound(id)?
                                };
                                let origin = origin(id)?;
                                TyArg::expr(self.call_mutability_slot(
                                    decl,
                                    &origin,
                                    bound.as_ref(),
                                ))
                            }
                        }
                    }
                    _ => solved
                        .next()
                        .cloned()
                        .unwrap_or(TyArg::origin(Origin::Unbound)),
                })
            })
            .collect()
    }

    /// The value an origin's `mut=` binder `decl` holds where its governed
    /// origin is `origin`, as upstream's instance and call carry it in
    /// place: the origin's own when the origin alone decides it (a cast's,
    /// a static origin's `False`), else `bound`, the mutability a
    /// construction's arguments bound, when there is one, else the
    /// origin's own (a place's owner's). A mutability nothing decides
    /// yet (an unbound origin's, or one a binder out of scope decides)
    /// is unsolved ([`TyArg::unsolved`]), upstream's `?`, following its
    /// origin as `Origin::Unbound` and `Origin::Param` do; a `mut=` binder
    /// in scope (`o: Origin[mut=m]`) decides it as its read, which the
    /// instance holds, as upstream's does. The value is at `decl`'s type,
    /// a raw `!kgen.scalar<bool>` binder's (a `ref` argument's `x_is_mut`)
    /// the storage of the `Bool` mutability.
    pub(in crate::checker) fn origin_mutability_slot(
        &self,
        decl: &ParamDecl,
        origin: &Origin,
        bound: Option<&Mutability>,
    ) -> ParamExpr {
        let meta = decl.binder_meta();
        self.slot_mutability(origin, bound)
            .and_then(|slot| self.param_context.bool_at(&slot, &meta).ok())
            .unwrap_or_else(|| self.param_context.unsolved(meta))
    }

    /// [`Self::origin_mutability_slot`]'s value where the origin, `bound`,
    /// or a binder in scope decides it: `None` where nothing does yet.
    pub(in crate::checker) fn slot_mutability(
        &self,
        origin: &Origin,
        bound: Option<&Mutability>,
    ) -> Option<ParamExpr> {
        let context = mojito_types::param_expr::ParamContext::shared();
        Some(match self.decided_slot_mutability(origin, bound) {
            Some(Mutability::Mutable) => context.value_argument(CtValue::Bool(true)),
            Some(Mutability::Immutable) => context.value_argument(CtValue::Bool(false)),
            // A raw `!kgen.scalar<bool>` binder (a `ref` argument's
            // `x_is_mut`) decides it as the `Bool` its storage creates.
            Some(Mutability::Param(binder))
                if let Some(read) = self.mutability_binder_read(&binder) =>
            {
                let read = context.argument_node(read);
                if read.meta().as_value().is_some_and(|ty| ty.kind().is_bool()) {
                    read
                } else {
                    context.scalar_from_storage(&read).ok()?
                }
            }
            Some(Mutability::Param(_) | Mutability::Expr(_)) | None => {
                context.argument_node(origin.symbolic_cast_mutability()?.clone())
            }
        })
    }

    /// How a call of a callee declaring the whole list `binders`, with
    /// `declared` its solved arguments over that list
    /// ([`Self::declared_call_arguments`]), binds the callee's value
    /// binders in the types it substitutes: over the whole list, its `mut=`
    /// binders among them, as upstream's call binds every declared
    /// parameter, else over the argument view `decls` and its solutions
    /// `arguments`. A `mut=` binder the call leaves unsolved is bound to
    /// nothing and listed for [`Self::defer_mutability_reads`].
    pub(in crate::checker) fn call_values(
        (binders, declared): (&[ParamDecl], &[TyArg]),
        decls: &[ParamDecl],
        arguments: &[TyArg],
    ) -> CallValues {
        let whole = declared.len() == binders.len();
        let values = if whole {
            DependentValues::own(binders, declared)
        } else {
            DependentValues::own(decls, arguments)
        };
        let open = binders
            .iter()
            .enumerate()
            .filter(|(index, decl)| {
                decl.is_origin_mutability_binder(binders)
                    && (!whole || declared[*index].is_unsolved())
            })
            .map(|(_, decl)| decl.id().clone())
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
        open: &[mojito_types::param_expr::ParamId],
    ) -> AstType {
        if open.is_empty() {
            return ty;
        }
        let rule = StructArguments(|name: &str, arguments: Vec<PayloadTyArg>| {
            let Some(info) = self.structs.get(name) else {
                return Ok(arguments);
            };
            let params = info.params.decls();
            let deferred: Vec<_> = ParamDecl::aligned_pairs(params, &arguments)
                .map(|(decl, argument)| {
                    (decl.is_origin_mutability_binder(params)
                        && reads_one_of(self.ctx, argument, open))
                    .then_some(decl)
                })
                .collect();
            if deferred.len() != arguments.len() {
                return Ok(arguments);
            }
            arguments
                .into_iter()
                .zip(deferred)
                .map(|(argument, deferred)| {
                    deferred.map_or(Ok(argument), |decl| {
                        self.seam.argument(&TyArg::unsolved(decl))
                    })
                })
                .collect()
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

    /// The value a struct application's `mut=` slot `decl` holds when it
    /// is unsolved ([`TyArg::unsolved`]), read as its governed origin's
    /// mutability, as `Origin[mut=mut]` ties the two: the `Bool` or
    /// binder read the origin decides. `None`
    /// where nothing decides it yet (an unbound origin's).
    pub(in crate::checker) fn deferred_mutability_value(
        &self,
        decls: &[ParamDecl],
        arguments: &[TyArg],
        decl: &ParamDecl,
    ) -> Option<ParamExpr> {
        let governing = decls[ParamDecl::governing_origin_position(decls, decl.id())?].id();
        let (_, TyArg::Origin(origin, ..)) = ParamDecl::aligned_pairs(decls, arguments)
            .find(|(candidate, _)| candidate.id() == governing)?
        else {
            return None;
        };
        self.slot_mutability(origin, None)
    }

    /// The value each origin `mut=` binder among `decls`, a callee's whole
    /// declared list, takes from the origin `bindings` bound its origin to.
    pub(in crate::checker) fn own_origin_mutabilities(
        &self,
        decls: &[ParamDecl],
        bindings: &ConstructorOriginBindings,
    ) -> Result<Vec<(mojito_types::param_expr::ParamId, ParamExpr)>, TypeError> {
        Ok((self.own_origin_mutability_slots(decls, bindings)?)
            .into_iter()
            .map(|(id, value, _)| (id, value))
            .collect())
    }

    /// [`Self::own_origin_mutabilities`], each with whether the origin
    /// decides it ([`Self::slot_mutability`]).
    fn own_origin_mutability_slots(
        &self,
        decls: &[ParamDecl],
        bindings: &ConstructorOriginBindings,
    ) -> Result<Vec<(mojito_types::param_expr::ParamId, ParamExpr, bool)>, TypeError> {
        ParamDecl::mutability_binders(decls)
            .filter_map(|decl| {
                let governed = ParamDecl::governing_origin(decls, decl.id())?;
                let origin = *bindings.bound.origins.get(&governed)?;
                Some((decl, governed, origin))
            })
            .map(|(decl, governed, origin)| {
                let origin = self.held_origin(origin)?;
                let bound = held(bindings.bound_mutability(governed, self))?;
                Ok((
                    decl.id().clone(),
                    self.origin_mutability_slot(decl, &origin, bound.as_ref()),
                    self.slot_mutability(&origin, bound.as_ref()).is_some(),
                ))
            })
            .collect()
    }

    /// The whole parameter list of the struct whose members are being
    /// checked, the binders `Self` holds.
    pub(in crate::checker) fn self_struct_params(&self) -> Option<&[ParamDecl]> {
        let (owner, _) = self
            .self_type()
            .and_then(mojito_types::types::nominal_parts)?;
        self.structs.get(owner).map(|info| info.params.decls())
    }

    /// [`Self::own_origin_mutabilities`] keyed by binder name, for a
    /// by-name value substitution, each binder the origins leave undecided
    /// left out.
    pub(in crate::checker) fn own_mutability_values(
        &self,
        decls: &[ParamDecl],
        bindings: &ConstructorOriginBindings,
    ) -> Result<Vec<(String, ParamExpr)>, TypeError> {
        Ok((self.own_origin_mutability_slots(decls, bindings)?)
            .into_iter()
            .filter(|(_, _, decided)| *decided)
            .filter_map(|(id, value, _)| {
                decls
                    .iter()
                    .find(|decl| *decl.id() == id)
                    .map(|decl| (decl.binder().name.to_string(), value))
            })
            .collect())
    }

    /// The instance of the struct `info` whose argument binders take `view`
    /// and whose origin binders take `origins`, each origin's `mut=` binder
    /// holding its [`Self::origin_mutability_slot`] value, or the value an
    /// explicit `mut=` keyword gave it (`explicit`).
    pub(in crate::checker) fn place_struct_origins(
        &self,
        decls: &[ParamDecl],
        view: impl IntoIterator<Item = TyArg>,
        origins: impl IntoIterator<Item = Origin>,
        explicit: &[(mojito_types::param_expr::ParamId, ParamExpr)],
    ) -> Vec<TyArg> {
        ParamDecl::place_origins_with(decls, view, origins, |decl, origin| {
            TyArg::expr(explicit.iter().find(|(id, _)| id == decl.id()).map_or_else(
                || self.origin_mutability_slot(decl, origin, None),
                |(_, value)| value.clone(),
            ))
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
        view: Vec<TyArg>,
        bracket: &super::super::type_resolution::StructBracket,
        bindings: &ConstructorOriginBindings,
    ) -> Result<AstType, TypeError> {
        let arguments = match self.structs.get(name) {
            Some(info) => {
                let mut bound = held(bindings.bind_origins(
                    &self.seam,
                    info.origin_decls().map(|(id, _)| id),
                    &bracket.origins,
                ))?;
                // A raw origin binder holds the origin its sibling binds.
                let decls: Vec<ParamDecl> =
                    info.origin_decls().map(|(_, decl)| decl.clone()).collect();
                let mut placed: Vec<TyArg> = bound.iter().cloned().map(TyArg::origin).collect();
                ParamDecl::place_raw_origins(&decls, &mut placed);
                for (origin, placed) in bound.iter_mut().zip(placed) {
                    if let TyArg::Origin(placed, ..) = placed {
                        *origin = placed;
                    }
                }
                let origin_bound = |id: OriginParamId| {
                    bound
                        .iter()
                        .zip(info.origin_decls())
                        .any(|(origin, (slot, _))| slot == id && !matches!(origin, Origin::Unbound))
                };
                if let Some((_, decl)) = info.origin_decls().find(|(id, _)| !origin_bound(*id)) {
                    let parameter = uninferred_origin_parameter(
                        info.params.decls(),
                        &origin_bound,
                        &|binder| bracket.mutabilities.iter().any(|(id, _)| id == binder),
                    )
                    .unwrap_or_else(|| decl.name().to_string());
                    return Err(TypeError::BadCall {
                        func: name.to_string(),
                        reason: format!(
                            "failed to infer parameter '{parameter}' of parent struct '{name}'"
                        ),
                    });
                }
                let origins = bound
                    .into_iter()
                    .zip(info.origin_decls())
                    .map(|(origin, (_, decl))| self.slot_converted_origin(decl, origin))
                    .collect::<Vec<_>>();
                let lent = info
                    .origin_decls()
                    .map(|(id, _)| Ok((id, held(bindings.bound_mutability(id, self))?)))
                    .collect::<Result<HashMap<_, _>, TypeError>>()?;
                ParamDecl::place_origins_with(
                    info.params.decls(),
                    view.into_iter()
                        .filter(|argument| !matches!(argument, TyArg::Origin(..))),
                    origins,
                    |decl, origin| {
                        if let Some((_, value)) =
                            bracket.mutabilities.iter().find(|(id, _)| id == decl.id())
                        {
                            return TyArg::expr(value.clone());
                        }
                        let bound = ParamDecl::governing_origin(info.params.decls(), decl.id())
                            .and_then(|id| lent.get(&id)?.clone());
                        // A pointer's `mut` is its canonical form's: the
                        // mutability binder's own read where one decides it,
                        // which a place below a `ref[o]` parameter carries.
                        if name == LangItem::Pointer.linked()
                            && let Some(mutability @ Mutability::Param(_)) =
                                self.decided_slot_mutability(origin, bound.as_ref())
                        {
                            return TyArg::expr(mutability.mut_argument());
                        }
                        TyArg::expr(self.origin_mutability_slot(decl, origin, bound.as_ref()))
                    },
                )
            }
            None => view,
        };
        self.struct_instance_type(name, &arguments)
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
        params: &[ParamDecl],
        sig: &MethodSig,
        bound: &[(usize, &Expr, &Ty)],
        arg_tys: &[AstType],
        application: StructApplication<'_>,
    ) -> Result<ConstructorOriginBindings, TypeError> {
        let receiver = self.receiver_origin();
        let explicit = SuppliedOrigins {
            origins: application.origins,
            receiver,
            checker: self,
        };
        let mut bindings = ConstructorOriginBindings::default();
        for ((index, expression, pattern), &actual) in bound.iter().zip(arg_tys) {
            let parameter = sig.names.get(*index).map_or("?", String::as_str);
            let context = || format!("argument '{parameter}' to '{struct_name}.{callee}'");
            let pattern = self.asked(pattern);
            let converted = self.view_conversion_actual((pattern, actual), expression, params);
            Self::bind_origin_pattern(
                struct_name,
                &context,
                params,
                pattern,
                converted.unwrap_or(actual),
                explicit,
                &mut bindings,
            )?;
            // A `ref[o]` parameter naming the initializer's own origin
            // binder lends it the argument's place, which `out self` may
            // refine the struct's own binder over.
            if let Some(id) = (sig.conventions.get(*index) == Some(&Some(ArgConvention::Ref)))
                .then(|| sig.ref_argument(*index))
                .flatten()
                .and_then(|reference| match reference.origin {
                    Origin::Param(id) => Some(id),
                    _ => None,
                })
                .filter(|id| declared_origin_binders(sig.declared.decls()).any(|own| own == *id))
                && let Some((actual, _)) = self.reference_argument(expression)
            {
                let actual = self.origin_key(&actual)?;
                bindings.bind_origin(self.ctx, id, actual, || {
                    conflicting_binding(struct_name, parameter)
                })?;
            }
            // A `ref [Self.o]` parameter binds its binder to the argument's
            // origin: a reference-valued place (a `ref [o]` parameter of the
            // enclosing signature) carries its declared origin, any other
            // place its own.
            if let Some((id, _)) = sig.owner_origin_binder(*index)
                && let Some(slot) = super::super::struct_origin_decl(params, id)
                && let Some((actual, lent)) = self.reference_argument(expression)
            {
                let borrowed = self.origin_key(&actual)?;
                if let Some(supplied) = explicit.find(id)
                    && !explicit.admits(borrowed, &supplied.origin)?
                {
                    return Err(TypeError::TypeMismatch {
                        expected: format!(
                            "a reference whose origin is the supplied '{}' argument",
                            slot.name()
                        ),
                        found: format!("a reference of origin {}", self.printed_origin(&actual)),
                        context: context(),
                    });
                }
                bindings.bind_origin(self.ctx, id, borrowed, || {
                    conflicting_binding(struct_name, slot.name())
                })?;
                // A `Pointer`'s place origin folds with a decided `mut`
                // only, so a place reached through a `ref` whose `mut=`
                // binder is out of scope (a bare `ref` parameter's) lends
                // it immutably.
                let lent = match lent {
                    Some(Mutability::Param(binder))
                        if struct_name == LangItem::Pointer.linked()
                            && matches!(actual, Origin::Place(_))
                            && self.mutability_binder_read(&binder).is_none() =>
                    {
                        Some(Mutability::Immutable)
                    }
                    Some(Mutability::Param(_) | Mutability::Expr(_)) | None => None,
                    concrete => concrete,
                };
                if let Some(lent) = lent
                    && bindings.binders.binds(id)
                {
                    bindings.references.entry(id).or_insert(lent);
                }
            }
        }
        // A struct origin binder whose `mut=` binder the bracket fixed to
        // `True` (`V[m=True](q)`) takes no immutable argument origin.
        for id in bracket_mutable_binders(
            params,
            application
                .mutabilities
                .iter()
                .map(|(id, value)| (id, value)),
            application.origins,
        ) {
            let bound = held(bindings.bound_mutability(id, self))?;
            let Some(slot) = (bound == Some(Mutability::Immutable))
                .then(|| super::super::struct_origin_decl(params, id))
                .flatten()
            else {
                continue;
            };
            return Err(TypeError::TypeMismatch {
                expected: format!(
                    "a mutable origin for parameter '{}' of '{struct_name}'",
                    slot.name()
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
        let refined = mojito_types::types::nominal_parts(refined.ty())
            .map_or_default(|(_, arguments)| arguments.into_owned());
        let own: Vec<OriginParamId> = declared_origin_binders(sig.declared.decls()).collect();
        for (defined, decl) in refined.iter().zip(info.params.decls()) {
            let (
                TyArg::Origin(origin, ..),
                ParamDecl::Origin {
                    origin: id,
                    mutability,
                    ..
                },
            ) = (defined, decl)
            else {
                continue;
            };
            // A struct binder or `Self` leaves the slot unrefined.
            if matches!(origin, Origin::SelfParam)
                || matches!(origin, Origin::Param(param) if !own.contains(param))
            {
                continue;
            }
            // The constructor's own binders the arguments or its bracket
            // solved (`out self: V[Self.T, ImmOrigin(src)]`) are the call's.
            let origin = self.origin_key(origin)?;
            let origin = super::substitute_origin_params(self.ctx, origin, &|binder| {
                bindings.tail(self.ctx, binder).or_else(|| {
                    application
                        .own
                        .iter()
                        .find(|(candidate, _)| *candidate == binder)
                        .map(|(_, origin)| *origin)
                })
            });
            let mut origin = self.held_origin(origin)?;
            if matches!(origin, Origin::Param(param) if own.contains(&param)) {
                continue;
            }
            if let mojito_types::types::OriginMutability::Binder(binder) = mutability
                && let Some(mutable) = info
                    .params
                    .decls()
                    .iter()
                    .position(|candidate| *candidate.id() == binder.id)
                    .and_then(|slot| refined.get(slot))
                    .and_then(TyArg::as_bool)
            {
                if let Some((_, spelled)) = application
                    .mutabilities
                    .iter()
                    .find(|(candidate, _)| *candidate == binder.id)
                    .filter(|(_, spelled)| spelled.as_bool() != Some(mutable))
                {
                    return Err(TypeError::TypeMismatch {
                        expected: spelled.to_string(),
                        found: mutable.to_string(),
                        context: format!(
                            "parameter '{}' of the return type '{}'",
                            binder.name,
                            sig.refined_self
                                .as_ref()
                                .map_or_else(String::new, |instance| instance.ty().to_string())
                        ),
                    });
                }
                origin = self.fold_origin_mut_cast(&Origin::mut_cast(
                    origin,
                    mojito_types::types::LitOriginMut::Known(mutable),
                ));
            }
            // An applied `ImmOrigin(o)` takes the refinement's `o` as that
            // cast, whatever the refined `mut=` slot is spelled over.
            if let Some(applied) = application
                .origins
                .iter()
                .find(|applied| applied.id == *id && is_immutable_cast_of(&applied.origin, &origin))
            {
                origin = applied.origin.clone();
            }
            let conflict = || conflicting_binding(struct_name, decl.name());
            if application
                .origins
                .iter()
                .any(|applied| applied.id == *id && !origin.coerces_to(&applied.origin))
            {
                return Err(conflict());
            }
            bindings.bind_origin(self.ctx, *id, self.origin_key(&origin)?, conflict)?;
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
        arg_tys: &[Ty],
        explicit: &[super::super::BoundOrigin],
    ) -> Result<ConstructorOriginBindings, TypeError> {
        let receiver = self.receiver_origin();
        let explicit = SuppliedOrigins {
            origins: explicit,
            receiver,
            checker: self,
        };
        let mut bindings = ConstructorOriginBindings::default();
        let params = info.params.decls();
        for ((field, pattern), actual) in info.fields.iter().zip(arg_tys) {
            let context = || format!("field '{field}' of '{struct_name}'");
            Self::bind_origin_pattern(
                struct_name,
                &context,
                params,
                pattern.handle(),
                self.asked(actual),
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
        params: &[Ty],
        bound: &[(usize, &Ty)],
        binders: CalleeBinders,
    ) -> Result<ConstructorOriginBindings, TypeError> {
        let pointers = Self::bind_callable_pointer_origins(callee, names, params, bound, &binders)?;
        let mut bindings = ConstructorOriginBindings {
            bound: OriginBindings::default(),
            references: HashMap::new(),
            binders,
        };
        for (id, (origin, mutability)) in pointers {
            let mutability = held(self.seam.mutability_slot(&mutability))?;
            bindings.bound.origins.insert(id, self.origin_key(&origin)?);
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
            bind_callable_tail_pattern(
                &self.seam,
                self.asked(pattern),
                self.asked(actual),
                &mut bindings,
                &|| TypeError::BadCall {
                    func: callee.to_string(),
                    reason: format!(
                        "arguments bind conflicting origins for parameter '{parameter}'"
                    ),
                },
            )?;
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
    pub(in crate::checker) fn bind_callable_pointer_origins(
        callee: &str,
        names: &[String],
        params: &[Ty],
        bound: &[(usize, &Ty)],
        binders: &CalleeBinders,
    ) -> Result<HashMap<OriginParamId, (Origin, Mutability)>, TypeError> {
        let mut bindings: HashMap<OriginParamId, (Origin, Mutability)> = HashMap::new();
        let canonical = |ty: &Ty| {
            ty.kind().pointer_or_lit_ref().and_then(|reference| {
                reference
                    .origin
                    .canonical_pointer_parts(&reference.mutability)
            })
        };
        for (index, actual) in bound {
            let (Some((pattern, mutability)), Some(actual_origin)) =
                (params.get(*index).and_then(canonical), canonical(actual))
            else {
                continue;
            };
            let Some((id, projection)) = pattern.binder_projection() else {
                continue;
            };
            if !binders.binds(id) {
                continue;
            }
            let parameter = names.get(*index).map_or("?", String::as_str);
            if mutability == Mutability::Mutable
                && let Some(found) = not_statically_mutable(&actual_origin)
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
                Some(existing) if *existing == actual_origin => {}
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
        origin: &Origin,
    ) -> Option<Mutability> {
        match origin {
            Origin::Projected(base, _) => self.decided_origin_mutability(base),
            Origin::Param(_) | Origin::Of(_) => self.bound_origin_mutability(origin),
            // The receiver's origin has the receiver's capability.
            Origin::SelfParam => self.argument_mutability("self"),
            _ => origin_mutability(origin, &|owner| self.owner_reference_mutability(owner)),
        }
    }

    /// The origin a struct's origin slot `decl` holds for the origin its
    /// construction bound: an `ImmOrigin` (`Origin[mut=False]`) slot holds
    /// the `ImmOrigin(o)` cast of an `o` not already immutable, as
    /// upstream's implicit conversion of the inferred origin to the slot's
    /// type makes it, and as the slot's explicit annotation resolves.
    fn slot_converted_origin(&self, decl: &ParamDecl, origin: Origin) -> Origin {
        match decl {
            ParamDecl::Origin {
                mutability: mojito_types::types::OriginMutability::Fixed(false),
                ..
            } => self.fold_origin_mut_cast(&Origin::immutable(origin)),
            _ => origin,
        }
    }

    /// The mutability the enclosing origin binder `id` declares
    /// ([`ParamDecl::origin_mutability`]); a sibling of the list being
    /// classified counts as enclosing.
    pub(in crate::checker) fn enclosing_origin_mutability(
        &self,
        id: OriginParamId,
    ) -> Option<Mutability> {
        let classifying = self.classifying_param_decls.borrow();
        self.enclosing_param_decls
            .iter()
            .chain(classifying.iter())
            .find(|decl| matches!(decl, ParamDecl::Origin { origin, .. } if *origin == id))
            .and_then(|decl| ParamDecl::origin_mutability(std::slice::from_ref(decl), id))
    }

    /// The mutability a reference through the origin binder `decl`
    /// ([`ParamDecl::Origin`], numbered `id`) carries: its fixed `mut`,
    /// else its `mut=` binder's symbolic one. A `mut=` binder a list
    /// classified out of its scope names by spelling alone resolves to the
    /// enclosing binder `id`'s, else to the value parameter of that
    /// spelling in scope. `None` for an origin set and a `mut=` nothing
    /// resolves.
    pub(in crate::checker) fn declared_origin_mutability(
        &self,
        decl: &ParamDecl,
        id: OriginParamId,
    ) -> Option<Mutability> {
        match decl {
            ParamDecl::Origin {
                mutability: OriginMutability::Binder(binder),
                ..
            } if binder.is_unbound() && &*binder.name != "_" => self
                .enclosing_origin_mutability(id)
                .or_else(|| self.mutability_binder_named(&binder.name)),
            _ => ParamDecl::origin_mutability(std::slice::from_ref(decl), id),
        }
    }

    /// The symbolic mutability of the value parameter `name` in scope: the
    /// enclosing struct's own (a member reads it through `Self`), the
    /// scope's, or the enclosing list's.
    fn mutability_binder_named(&self, name: &str) -> Option<Mutability> {
        let declared = |decls: &[ParamDecl]| {
            decls
                .iter()
                .find(|decl| decl.name() == name && matches!(decl, ParamDecl::Value { .. }))
                .map(ParamDecl::binder)
        };
        self.value_parameter_in_scope(name)
            .and_then(|read| {
                read.as_decl_ref()
                    .filter(|read| !read.is_unbound())
                    .cloned()
            })
            .or_else(|| declared(&self.enclosing_param_decls))
            .or_else(|| self.self_struct_params().and_then(declared))
            .map(Mutability::param)
    }

    /// The mutability of the enclosing origin binder `origin` is rooted
    /// in, through projections and mutability casts
    /// ([`Self::enclosing_origin_mutability`]): upstream's `m` for an
    /// origin of type `Origin[mut=m]`. `None` for an origin no enclosing
    /// binder roots (a place, the receiver, a fixed origin).
    pub(in crate::checker) fn rooted_binder_mutability(
        &self,
        origin: &Origin,
    ) -> Option<Mutability> {
        match origin {
            Origin::Param(id) | Origin::Of(id) => self.enclosing_origin_mutability(*id),
            Origin::Projected(base, _) | Origin::MutCast(base, _) => {
                self.rooted_binder_mutability(base)
            }
            _ => None,
        }
    }

    /// The read of the `mut=` binder `binder` when it is a value parameter
    /// in scope: the enclosing struct's own parameter a member reads
    /// through `Self` ([`Self::own_struct_binder_read`]), or a parameter
    /// of the scope.
    pub(in crate::checker) fn mutability_binder_read(
        &self,
        binder: &ParamRef,
    ) -> Option<ParamExpr> {
        self.own_struct_binder_read(binder).or_else(|| {
            self.value_parameter_in_scope(&binder.name)
                .filter(|read| read.as_decl_ref().is_some_and(|read| read.id == binder.id))
        })
    }

    /// The read of `binder` as the enclosing struct's own parameter, the
    /// argument `Self` holds for it ([`ParamDecl::own_argument`]), when the
    /// struct whose members are being checked declares it: a member reads
    /// its struct's binders through `Self`, never as a bare name.
    fn own_struct_binder_read(&self, binder: &ParamRef) -> Option<ParamExpr> {
        self.self_struct_params()?
            .iter()
            .find(|decl| decl.binder().id == binder.id)
            .and_then(|decl| decl.own_argument().as_residual().cloned())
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
    ) -> Option<(Origin, Option<Mutability>)> {
        // A `ref [o]` parameter of the enclosing signature lends its binder.
        if let Some((id, _)) = self.clause_bound_place(expression) {
            return Some((Origin::Param(id), None));
        }
        // A lent receiver lends `origin_of(self)` (`Pointer(to=self)`).
        if let Some(mutability) = self.lent_receiver(expression) {
            return Some((Origin::SelfParam, Some(mutability)));
        }
        self.returned_reference_parameter_origin(expression)
            .map(|origin| (origin, None))
            .or_else(|| {
                self.argument_reference_actual(expression)
                    .ok()
                    .map(|reference| (reference.origin, Some(reference.mutability)))
            })
    }

    /// The mutability [`Self::origin_mutability_slot`] decides for an
    /// origin `origin`: the origin's own when it alone decides it (a
    /// cast's, a static origin's), else `bound`, else the origin's own
    /// through its owner or enclosing binder.
    fn decided_slot_mutability(
        &self,
        origin: &Origin,
        bound: Option<&Mutability>,
    ) -> Option<Mutability> {
        origin
            .static_mutability()
            .map(Mutability::of)
            .or_else(|| bound.cloned())
            .or_else(|| self.decided_origin_mutability(origin))
    }

    /// The value a call records in its callee's `mut=` binder `decl`
    /// governing `origin`: [`Self::origin_mutability_slot`]'s, except that
    /// a mutability a binder of the caller decides that no read in scope
    /// spells (an implicit `x_is_mut`) is that binder's read
    /// ([`Mutability::mut_argument`]), as upstream's call reads the
    /// caller's inferred `mut`, rather than the callee's own binder, which
    /// no caller binds. One nothing decides is unsolved.
    fn call_mutability_slot(
        &self,
        decl: &ParamDecl,
        origin: &Origin,
        bound: Option<&Mutability>,
    ) -> ParamExpr {
        let meta = decl.binder_meta();
        let value = match self.slot_mutability(origin, bound) {
            None if let Some(mutability @ Mutability::Param(_)) =
                self.decided_slot_mutability(origin, bound) =>
            {
                mutability.mut_argument()
            }
            Some(value) => value,
            None => return self.param_context.unsolved(meta),
        };
        self.param_context.bool_at(&value, &meta).unwrap_or(value)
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
        params: &[ParamDecl],
        pattern: AstType,
        actual: AstType,
        explicit: SuppliedOrigins<'_>,
        bindings: &mut ConstructorOriginBindings,
    ) -> Result<(), TypeError> {
        let seam = &explicit.checker.seam;
        let ctx = seam.ctx();
        let slot_of = |id: &OriginParamId| super::super::struct_origin_decl(params, *id);
        if let Some((declared, reference)) = pattern.matching_pointer_parts(ctx, actual)
            && let Some((id, projection, actual_origin)) =
                projected_binder_provenance(seam, &declared, &reference)?
        {
            let Some(slot) = slot_of(&id) else {
                return Ok(());
            };
            let requires_mut = matches!(
                slot,
                ParamDecl::Origin {
                    mutability: mojito_types::types::OriginMutability::Fixed(true),
                    ..
                }
            );
            if requires_mut && let Some(found) = not_statically_mutable(&actual_origin) {
                return Err(TypeError::TypeMismatch {
                    expected: format!(
                        "a mutable-origin pointer for parameter '{}' of '{struct_name}'",
                        slot.name()
                    ),
                    found,
                    context: context(),
                });
            }
            if let Some(supplied) = explicit.find(id) {
                let actual = &actual_origin.0;
                let within = if actual.pointer_loan_origin().is_some() {
                    explicit.admits(held(seam.origin_key(actual))?, &supplied.origin)?
                } else {
                    supplied.origin.is_untracked()
                        || (*actual == Origin::Static && supplied.origin == Origin::Static)
                };
                if !within {
                    return Err(TypeError::TypeMismatch {
                        expected: format!(
                            "a pointer whose origin is the supplied '{}' argument",
                            slot.name()
                        ),
                        found: format!("a pointer of origin {actual}"),
                        context: context(),
                    });
                }
            }
            // A projected parameter origin (`Self.origin._subtree`)
            // binds the provenance below the projection; one the actual
            // does not end in is checked by coercion, not bound.
            let (actual, mutability) = actual_origin;
            let Some(base) = actual.without_projection(&projection) else {
                return Ok(());
            };
            let base = (
                held(seam.origin_key(&base))?,
                held(seam.mutability_slot(&mutability))?,
            );
            return bindings.bind_pointer(ctx, id, base, || {
                conflicting_binding(struct_name, slot.name())
            });
        }
        if let (Some(declared), Some(reference)) = (
            pattern.dyn_cast::<RefType>(ctx),
            actual.dyn_cast::<RefType>(ctx),
        ) {
            let OriginPayload::Binder(id) = declared.origin.origin.get(ctx) else {
                return Ok(());
            };
            let id = OriginParamId(*id);
            let Some(slot) = slot_of(&id) else {
                return Ok(());
            };
            let lent = reference.origin.origin;
            if let Some(supplied) = explicit.find(id)
                && !explicit.admits(lent, &supplied.origin)?
            {
                return Err(TypeError::TypeMismatch {
                    expected: format!(
                        "a reference whose origin is the supplied '{}' argument",
                        slot.name()
                    ),
                    found: format!("a reference of origin {}", held(seam.origin(lent))?),
                    context: context(),
                });
            }
            return bindings.bind_origin(ctx, id, lent, || {
                conflicting_binding(struct_name, slot.name())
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
                        PayloadTyArg::Origin {
                            origin: actual,
                            kind,
                        },
                    ) if let OriginPayload::Binder(id) = origin.get(ctx) => {
                        let id = OriginParamId(*id);
                        let (actual, kind) = (*actual, *kind);
                        // A binder past the struct's is the
                        // constructor's own (`other: V[Self.T, src]`),
                        // which the source's tail solves.
                        let Some(slot) = slot_of(&id) else {
                            bindings.bind_origin_argument(ctx, id, (actual, kind), || {
                                TypeError::BadCall {
                                    func: struct_name.to_string(),
                                    reason: format!("{} binds conflicting origins", context()),
                                }
                            })?;
                            continue;
                        };
                        if let Some(supplied) = explicit.find(id)
                            && kind == PayloadOriginKind::Origin
                            && !matches!(actual.get(ctx), OriginPayload::Unbound)
                            && !explicit.admits(actual, &supplied.origin)?
                        {
                            return Err(TypeError::TypeMismatch {
                                expected: format!(
                                    "a value whose origin is the supplied '{}' argument",
                                    slot.name()
                                ),
                                found: format!("a value of origin {}", held(seam.origin(actual))?),
                                context: context(),
                            });
                        }
                        bindings.bind_origin_argument(ctx, id, (actual, kind), || {
                            conflicting_binding(struct_name, slot.name())
                        })?;
                    }
                    // The actual's closed `mut` binds the struct's
                    // `mut=` binder the pattern's slot reads, with the
                    // origin it governs, as upstream unifies the two
                    // applications (`Span[Byte, Self.origin]` against
                    // `Span[True, UInt8, o]` binds `Self.mut` to `True`).
                    (PayloadTyArg::Val(read), PayloadTyArg::Val(value)) => {
                        if let Some((read, mutable)) = closed_mutability(seam, *read, *value)?
                            && let Some(governed) = ParamDecl::governing_origin(params, &read)
                                .filter(|id| bindings.binders.binds(*id))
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

/// [`names_origin_binder`] for the binders `among` admits.
pub(in crate::checker) fn names_origin_binder_in(
    ctx: &Context,
    parameter: AstType,
    among: &dyn Fn(OriginParamId) -> bool,
) -> bool {
    let binds = |origin: OriginKey| matches!(origin.get(ctx), OriginPayload::Binder(id) if among(OriginParamId(*id)));
    parameter.mentions(ctx, &|candidate| {
        if let Some(reference) = candidate.pointer_or_lit_ref(ctx) {
            return projected_binder(ctx, uncast(ctx, reference.origin.origin)).is_some_and(among);
        }
        if let Some(reference) = candidate.dyn_cast::<RefType>(ctx) {
            return binds(reference.origin.origin);
        }
        candidate.non_pointer_struct(ctx).is_some_and(|held| {
            held.args.iter().any(
                |argument| matches!(argument, PayloadTyArg::Origin { origin, .. } if binds(*origin)),
            )
        })
    })
}

/// Bind the callee origin binders a parameter type's struct tails (and
/// reference origins) name from the actual's, recursing through type
/// arguments and tuples. Pointer binders are the pointer solver's.
fn bind_callable_tail_pattern(
    seam: &Seam<'_>,
    pattern: AstType,
    actual: AstType,
    bindings: &mut ConstructorOriginBindings,
    conflict: &dyn Fn() -> TypeError,
) -> Result<(), TypeError> {
    let ctx = seam.ctx();
    // A pointer nested in a type argument (`Layout[Pointer[Int, o]]`)
    // binds its binder from the actual's provenance; a projected binder
    // (`o._get_owned_interior["element"]`) binds the provenance below
    // the projection, and one the actual does not end in is checked by
    // coercion, not bound.
    if let Some((declared, provenance)) = pattern.matching_pointer_parts(ctx, actual) {
        let below = (AstType(declared.referent), AstType(provenance.referent));
        if let Some((id, projection, (actual, mutability))) =
            projected_binder_provenance(seam, &declared, &provenance)?
            && let Some(base) = actual.without_projection(&projection)
        {
            let base = (
                held(seam.origin_key(&base))?,
                held(seam.mutability_slot(&mutability))?,
            );
            bindings.bind_pointer(ctx, id, base, conflict)?;
        }
        return bind_callable_tail_pattern(seam, below.0, below.1, bindings, conflict);
    }
    if let Some((pattern, actual)) = matching_applications(ctx, pattern, actual) {
        for (pattern, actual) in pattern.args.iter().zip(&actual.args) {
            match (pattern, actual) {
                (PayloadTyArg::Ty(pattern), PayloadTyArg::Ty(actual)) => {
                    bind_callable_tail_pattern(
                        seam,
                        AstType(*pattern),
                        AstType(*actual),
                        bindings,
                        conflict,
                    )?;
                }
                (
                    PayloadTyArg::Origin { origin, .. },
                    PayloadTyArg::Origin {
                        origin: actual,
                        kind,
                    },
                ) if let OriginPayload::Binder(id) = origin.get(ctx) => {
                    let (id, actual) = (OriginParamId(*id), (*actual, *kind));
                    bindings.bind_origin_argument(ctx, id, actual, conflict)?;
                }
                // The actual's closed `mut` binds the `mut=` binder the
                // pattern's slot reads, as upstream unifies the two
                // applications ([`OriginBindings::govern`]).
                (PayloadTyArg::Val(read), PayloadTyArg::Val(value)) => {
                    if let Some((read, mutable)) = closed_mutability(seam, *read, *value)? {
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
        let id = OriginParamId(*id);
        bindings.bind_origin(ctx, id, reference.origin.origin, conflict)?;
        // A `ref[o]` argument over `o: Origin[mut=m]` lends `m` its
        // capability, as upstream's `!lit.ref` binds both.
        if (declared.origin.mutability(ctx)).is_some_and(|slot| slot.reads_binder(ctx))
            && bindings.binders.binds(id)
        {
            let lent = held(seam.reference(&reference.origin))?.1;
            bindings.references.entry(id).or_insert(lent);
        }
    }
    let below = pattern
        .referent(ctx)
        .zip(actual.referent(ctx))
        .into_iter()
        .chain(matching_storage(ctx, pattern, actual));
    for (pattern, actual) in below {
        bind_callable_tail_pattern(seam, pattern, actual, bindings, conflict)?;
    }
    Ok(())
}

/// An origin binder a reference's pattern projects, its projection, and the
/// provenance of the reference that binds it.
type ProjectedProvenance = (OriginParamId, Vec<OriginSeg>, (Origin, Mutability));

/// The origin binder the reference `pattern` projects, below the `actual`
/// reference that binds it.
///
/// # Errors
///
/// What [`Seam`] refuses.
fn projected_binder_provenance(
    seam: &Seam<'_>,
    pattern: &RefType,
    actual: &RefType,
) -> Result<Option<ProjectedProvenance>, TypeError> {
    let parts = |reference: &RefType| {
        let (origin, mutability) = held(seam.reference(&reference.origin))?;
        Ok::<_, TypeError>(origin.canonical_pointer_parts(&mutability))
    };
    let Some((origin, _)) = parts(pattern)? else {
        return Ok(None);
    };
    let Some((id, projection)) = origin.binder_projection() else {
        return Ok(None);
    };
    Ok(parts(actual)?.map(|provenance| (id, projection.to_vec(), provenance)))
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
    seam: &Seam<'_>,
    read: ParamKey,
    value: ParamKey,
) -> Result<Option<(ParamId, ParamKey)>, TypeError> {
    let ctx = seam.ctx();
    let Some(mutable) = truth(ctx, value) else {
        return Ok(None);
    };
    let read = held(seam.param(read))?;
    Ok(read.as_decl_ref().map(|read| {
        let value = OriginMutSlot::Known(mutable).argument(ctx);
        (read.id.clone(), value)
    }))
}

/// The origin a struct tail records for a bound slot: the storage identity,
/// without the subtree projection a pointer's loan domain may carry.
fn tail_origin(ctx: &Context, origin: OriginKey) -> OriginKey {
    match origin.get(ctx) {
        OriginPayload::Union(members) => {
            union(ctx, members.iter().map(|member| tail_origin(ctx, *member)))
        }
        OriginPayload::MutCast { operand, ty } => match dyn_cast::<OriginType>(ctx, *ty) {
            Some(cast) => mut_cast(ctx, tail_origin(ctx, *operand), cast.0.clone()),
            None => origin,
        },
        _ => without_subtree(ctx, origin),
    }
}

/// The mutability of a reference over `origin`: its owner's for a place,
/// mutable for a union only when every member is.
fn origin_mutability(
    origin: &Origin,
    owner_mutability: &dyn Fn(mojito_types::origin::OwnerId) -> Mutability,
) -> Option<Mutability> {
    match origin {
        Origin::Place(place) => Some(owner_mutability(place.root)),
        Origin::Untracked { mutable } | Origin::UnsafeAny { mutable } => Some(if *mutable {
            Mutability::Mutable
        } else {
            Mutability::Immutable
        }),
        Origin::Static => Some(Mutability::Immutable),
        Origin::MutCast(..) => origin.static_mutability().map(Mutability::of),
        Origin::Union(members) if !members.is_empty() => {
            let mut all = members
                .iter()
                .map(|member| origin_mutability(member, owner_mutability));
            Some(
                if all.all(|mutability| mutability == Some(Mutability::Mutable)) {
                    Mutability::Mutable
                } else {
                    Mutability::Immutable
                },
            )
        }
        _ => None,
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
    !matches!(value.get(ctx).node, PayloadNode::Constant(_))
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
fn not_statically_mutable((origin, mutability): &(Origin, Mutability)) -> Option<String> {
    match mutability.known() {
        Some(false) => Some("an immutable-origin pointer".to_string()),
        None if origin.binder_projection().is_some() => {
            Some("a pointer whose origin's mutability is a parameter".to_string())
        }
        _ => None,
    }
}
