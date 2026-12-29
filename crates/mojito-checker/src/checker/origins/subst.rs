//! Sig-origin lowering and substitution: projection, instantiation,
//! binding, and call-through translation.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_checked::ast_type::{AstType, Seam};
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::param::boolean::read_binder;
use mojito_dialect::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use mojito_dialect::kgen::types::{ParamType, ParamTypeBody, StructType as LiteralStructType};
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::origin::{OriginKey, TypedOrigin, is_symbolic_cast};
use mojito_dialect::lit::types::{RefPackType, RefType, StructType};
use mojito_dialect::types::PayloadTyArg;
use pliron::context::Context;
use pliron::r#type::TypeHandle;

/// The mutability a parametric (`Origin[mut=mut]`) origin binder takes when
/// bound to an origin ([`OriginBindings::inferred`]): one the origin's
/// context decides, a binder of the scope it names included
/// ([`crate::checker::Checker::rooted_binder_mutability`]); `None` leaves
/// its `mut` to what the bound origin alone decides.
pub(in crate::checker) type BinderMutability<'a> =
    &'a dyn Fn(
        mojito_types::origin::OriginParamId,
        &mojito_types::origin::Origin,
    ) -> Option<mojito_types::origin::Mutability>;

/// What one origin substitution ([`replace_struct_origins`]) binds:
/// each origin binder's origin, and the `mut` its implicit value binder
/// (upstream's `m` in `o: Origin[mut=m]`) takes with it — a `Bool`,
/// another binder's `mut`, or a symbolic cast's expression — as upstream
/// infers `m` with the origin and substitutes both at once.
#[derive(Clone, Debug, Default)]
pub(in crate::checker) struct OriginBindings {
    pub(in crate::checker) origins:
        HashMap<mojito_types::origin::OriginParamId, mojito_types::origin::Origin>,
    pub(in crate::checker) mutabilities: HashMap<mojito_types::origin::OriginParamId, ParamExpr>,
    /// The `mut=` binder of the bound list that governs each origin binder
    /// (`m` in `o: Origin[mut=m]`), whose read in a type binds with its
    /// origin ([`Self::govern`]).
    governing: HashMap<mojito_types::param_expr::ParamId, mojito_types::origin::OriginParamId>,
    /// The closed `mut` an argument's application bound to each `mut=`
    /// binder its parameter's slot reads (`Span[m, T, o]` against
    /// `Span[True, Int, origin_of(xs)]` binds `m` to `True`), by binder,
    /// until [`Self::govern`] learns which origin each governs.
    pub(in crate::checker) read_mutabilities: HashMap<mojito_types::param_expr::ParamId, ParamExpr>,
    /// Whether [`Self::govern`] learned the bound list, so `governing`
    /// names every `mut=` binder the list declares.
    listed: bool,
    /// The bound binders whose origin is already an `Origin[mut=False]`
    /// value as its context decides it ([`Self::infer_mutabilities`]): a
    /// read argument's place, an immutable binder. Such an origin binds a
    /// `mut=False` binder as itself, with no `ImmOrigin` conversion
    /// ([`Self::bind_member_origin`]).
    immutable: std::collections::HashSet<mojito_types::origin::OriginParamId>,
}

impl OriginBindings {
    /// `origins` with no binder's `mut` decided: an application whose
    /// `mut` reads a bound binder keeps that binder.
    pub(in crate::checker) fn of_origins(
        origins: HashMap<mojito_types::origin::OriginParamId, mojito_types::origin::Origin>,
    ) -> Self {
        Self {
            origins,
            mutabilities: HashMap::new(),
            governing: HashMap::new(),
            read_mutabilities: HashMap::new(),
            listed: false,
            immutable: std::collections::HashSet::new(),
        }
    }

    /// Know each `mut=` binder of the bound list `decls` by the origin
    /// binder it governs, so a type reading that binder (`Span[m, T, o]`
    /// over `o: Origin[mut=m]`) takes the `mut` the origin binds with, as
    /// upstream substitutes `m` with `o`.
    pub(in crate::checker) fn govern(&mut self, decls: &[ParamDecl]) {
        self.listed = true;
        self.governing.extend(decls.iter().filter_map(|decl| {
            match decl {
                ParamDecl::Origin {
                    mutability: mojito_types::types::OriginMutability::Binder(binder),
                    ..
                } => ParamDecl::governing_origin(decls, &binder.id)
                    .map(|origin| (binder.id.clone(), origin)),
                _ => None,
            }
        }));
        for (binder, value) in std::mem::take(&mut self.read_mutabilities) {
            if let Some(origin) = self.governing.get(&binder) {
                self.mutabilities.entry(*origin).or_insert(value);
            }
        }
    }

    /// `origins`, each binder's `mut` inferred from the origin it binds
    /// ([`inferred_mut_argument`]).
    pub(in crate::checker) fn inferred(
        origins: HashMap<mojito_types::origin::OriginParamId, mojito_types::origin::Origin>,
        binder_mutability: BinderMutability<'_>,
    ) -> Self {
        let mut bindings = Self::of_origins(origins);
        bindings.infer_mutabilities(binder_mutability);
        bindings
    }

    /// Decide the `mut` of every bound binder that has none yet
    /// ([`inferred_mut_argument`]), and learn which bound origins are
    /// already immutable ([`Self::immutable`]) whatever `mut` their binder
    /// takes.
    pub(in crate::checker) fn infer_mutabilities(
        &mut self,
        binder_mutability: BinderMutability<'_>,
    ) {
        for (id, origin) in &self.origins {
            if bound_origin_mutability(*id, origin, binder_mutability)
                == Some(mojito_types::origin::Mutability::Immutable)
            {
                self.immutable.insert(*id);
            }
            if !self.mutabilities.contains_key(id)
                && let Some(value) = inferred_mut_argument(*id, origin, binder_mutability)
            {
                self.mutabilities.insert(*id, value);
            }
        }
    }

    /// Whether nothing is bound.
    pub(in crate::checker) fn is_empty(&self) -> bool {
        self.origins.is_empty()
    }

    /// The `mut` binder `id` is bound with, as a reference's mutability:
    /// `None` when undecided or a symbolic cast's expression.
    pub(in crate::checker) fn mutability(
        &self,
        id: mojito_types::origin::OriginParamId,
    ) -> Option<mojito_types::origin::Mutability> {
        if self
            .origins
            .get(&id)
            .is_some_and(|origin| origin.symbolic_cast_mutability().is_some())
        {
            return None;
        }
        mojito_types::origin::Mutability::of_mut_argument(self.mutabilities.get(&id)?)
    }

    /// The origin binder of the bound list whose `mut` the `mut=` binder
    /// `binder` reads ([`Self::govern`]). Without the list, `root`, the
    /// bound binder a pointer or reference reading it is rooted in:
    /// `Pointer[m, T, o]` over `o: Origin[mut=m]` spells `o`'s `mut` as
    /// `m`. With it, a binder no origin of the list governs (a receiver's
    /// `Self.mut`) is no bound binder's.
    fn governed(
        &self,
        binder: &mojito_types::param_expr::ParamRef,
        root: Option<mojito_types::origin::OriginParamId>,
    ) -> Option<mojito_types::origin::OriginParamId> {
        self.governing
            .get(&binder.id)
            .copied()
            .or_else(|| root.filter(|id| !self.listed && self.origins.contains_key(id)))
    }

    /// `origin` with each bound binder but those `held` substituted.
    fn bind_origin(
        &self,
        origin: &mojito_types::origin::Origin,
        held: &[mojito_types::origin::OriginParamId],
    ) -> mojito_types::origin::Origin {
        substitute_origin_params(origin.clone(), &|id| {
            (!held.contains(&id))
                .then(|| self.origins.get(&id).cloned())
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
    fn bind_member_origin(
        &self,
        origin: &mojito_types::origin::Origin,
    ) -> mojito_types::origin::Origin {
        use mojito_types::origin::Origin;
        match origin {
            Origin::Param(id) | Origin::Of(id)
                if self.mutabilities.get(id).and_then(ParamExpr::as_bool) == Some(false)
                    && !self.immutable.contains(id) =>
            {
                self.origins.get(id).map_or_else(
                    || origin.clone(),
                    |bound| {
                        Origin::immutable(match origin {
                            Origin::Of(_) => Origin::origin_of(bound.clone()),
                            _ => bound.clone(),
                        })
                    },
                )
            }
            _ => self.bind_origin(origin, &[]),
        }
    }

    /// What this binds the `mut` that the `mut` argument `value` reads to:
    /// the read of the `mut=` binder governing a bound origin
    /// ([`Self::governed`]), a pointer's rooted in `root`.
    fn bound_mut(
        &self,
        value: &ParamExpr,
        root: Option<mojito_types::origin::OriginParamId>,
    ) -> Option<&ParamExpr> {
        value
            .as_decl_ref()
            .and_then(|reference| self.governed(reference, root))
            .and_then(|id| self.mutabilities.get(&id))
    }

    /// The binder whose `mut` a pointer's `mut` argument `value` reads, its
    /// origin rooted in `root`, when this leaves it undecided: the pointer's
    /// origin stays unbound, which would otherwise pair a bound origin
    /// with the callee's own `mut`.
    fn undecided_mut_binder(
        &self,
        value: &ParamExpr,
        root: Option<mojito_types::origin::OriginParamId>,
    ) -> Option<mojito_types::origin::OriginParamId> {
        value
            .as_decl_ref()
            .and_then(|binder| self.governed(binder, root))
            .filter(|id| self.origins.contains_key(id) && !self.mutabilities.contains_key(id))
    }

    /// A reference's origin and mutability with what this binds
    /// substituted, unchanged when no pointer holds the result. A symbolic
    /// mutability takes the `mut` of the bound origin binder its `mut=`
    /// binder governs ([`Self::govern`]), else of the bound binder the
    /// reference is rooted in, as `Pointer[m, T, o]` over `o:
    /// Origin[mut=m]` spells it.
    fn bind_reference(
        &self,
        origin: &mojito_types::origin::Origin,
        mutability: &mojito_types::origin::Mutability,
    ) -> (
        mojito_types::origin::Origin,
        mojito_types::origin::Mutability,
    ) {
        use mojito_types::origin::Mutability;
        let (held, bound_mutability) = match mutability {
            Mutability::Param(binder) => match self.governed(binder, rooted_binder(origin)) {
                Some(id) => match self.mutability(id) {
                    Some(bound) => (Vec::new(), bound),
                    None => (vec![id], mutability.clone()),
                },
                None => (Vec::new(), mutability.clone()),
            },
            fixed => (Vec::new(), fixed.clone()),
        };
        let bound = self.bind_origin(origin, &held);
        if bound.holdable_by_pointer(&bound_mutability) {
            (bound, bound_mutability)
        } else {
            (origin.clone(), mutability.clone())
        }
    }
}

pub(in crate::checker) fn lower_sig_origin_expression(
    expression: &Expr,
    decls: &[ParamDecl],
    params: &[&FnParam],
    struct_params: usize,
    values: &dyn OriginDecls,
) -> Result<mojito_types::origin::SigOrigin, TypeError> {
    use mojito_types::origin::SigOrigin;
    // A mutability cast names its receiver's storage; the capability it
    // pins is the reference contract's ([`lower_ref_sig`]).
    if let Some((receiver, _)) = origin_mut_cast_syntax(expression) {
        return lower_sig_origin_expression(receiver, decls, params, struct_params, values);
    }
    if let Some(OriginProjection { base, kind }) = values.projection(expression) {
        let segment = lower_sig_projection(kind, decls)?;
        return Ok(SigOrigin::Projected(
            Box::new(lower_sig_origin_expression(
                base,
                decls,
                params,
                struct_params,
                values,
            )?),
            vec![segment],
        ));
    }
    if let Some(application) = values.application(expression) {
        let base =
            lower_sig_origin_expression(application.operand, decls, params, struct_params, values)?;
        return Ok(if application.path.is_empty() {
            base
        } else {
            SigOrigin::Projected(Box::new(base), application.path)
        });
    }
    match &expression.kind {
        ExprKind::Identifier(name) if name == "self" => Ok(SigOrigin::Self_),
        ExprKind::Identifier(name) => {
            if let Some(index) = params.iter().position(|parameter| parameter.name == *name) {
                return Ok(SigOrigin::Param(index));
            }
            if let Some(origin) = sig_origin_for_binder(name, decls, params, struct_params) {
                if !name.starts_with("__")
                    && origin_decl(decls, name)
                        .is_some_and(|(_, id)| (id.0 as usize) < struct_params)
                {
                    return Err(unqualified_struct_binder(name));
                }
                return Ok(origin);
            }
            Err(TypeError::UndefinedVariable(name.clone()))
        }
        // Upstream's qualified struct-binder spelling (`Self.o`), including
        // as the base of a projected clause such as
        // `Self.o._get_owned_interior["element"]`.
        ExprKind::Member { object, field }
            if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self")
                && let Some(origin) =
                    sig_origin_for_binder(field, decls, params, struct_params) =>
        {
            Ok(origin)
        }
        ExprKind::Call {
            name,
            args,
            kwargs,
            param_args,
        } if name == "origin_of" && kwargs.is_empty() && param_args.is_empty() => {
            let members = args
                .iter()
                .map(|argument| {
                    let (root, path) = place_path(argument).ok_or_else(|| {
                        TypeError::Unsupported("origin_of requires parameter places".to_string())
                    })?;
                    let base = if root == "self" {
                        SigOrigin::Self_
                    } else {
                        let index = params
                            .iter()
                            .position(|parameter| parameter.name == root)
                            .ok_or_else(|| TypeError::UndefinedVariable(root.to_string()))?;
                        SigOrigin::Param(index)
                    };
                    Ok(project_sig_origin(base, &path))
                })
                .collect::<Result<Vec<_>, TypeError>>()?;
            Ok(match members.as_slice() {
                [single] => single.clone(),
                _ => SigOrigin::union(members),
            })
        }
        ExprKind::Member { .. } | ExprKind::Index { .. } => {
            let (root, path) = place_path(expression)
                .ok_or_else(|| TypeError::Unsupported("invalid origin place".to_string()))?;
            let base = if root == "self" {
                SigOrigin::Self_
            } else {
                let index = params
                    .iter()
                    .position(|parameter| parameter.name == root)
                    .ok_or_else(|| TypeError::UndefinedVariable(root.to_string()))?;
                SigOrigin::Param(index)
            };
            Ok(project_sig_origin(base, &path))
        }
        _ => Err(TypeError::Unsupported(
            "unsupported origin contract".to_string(),
        )),
    }
}

pub(in crate::checker) fn project_sig_origin(
    base: mojito_types::origin::SigOrigin,
    path: &[PlaceSeg],
) -> mojito_types::origin::SigOrigin {
    mojito_types::origin::SigOrigin::Projected(
        Box::new(base),
        path.iter()
            .map(|segment| match segment {
                PlaceSeg::Field(name) => mojito_types::origin::OriginSeg::Field(name.clone()),
                PlaceSeg::Index => mojito_types::origin::OriginSeg::AnyIndex,
            })
            .collect(),
    )
}

/// `origin` with a signature projection's `path` applied: a place takes the
/// path, and a binder or the receiver keeps an interior, element, or subtree
/// projection (`Self.o._get_owned_interior["element"]`), as upstream's
/// `#lit.interior.origin` over a binder names storage distinct from the
/// binder. A field path over a binder (`origin_of(o_ref.field)`) stays the
/// binder, which names no field below itself.
pub(in crate::checker) fn project_origin(
    origin: mojito_types::origin::Origin,
    path: &[mojito_types::origin::OriginSeg],
) -> mojito_types::origin::Origin {
    use mojito_types::origin::{Origin, OriginSeg};
    match origin {
        Origin::Place(mut place) => {
            place.path.extend_from_slice(path);
            Origin::Place(place)
        }
        Origin::Union(members) => Origin::union(
            members
                .into_iter()
                .map(|member| project_origin(member, path)),
        ),
        other
            if path.iter().all(|segment| {
                matches!(
                    segment,
                    OriginSeg::Interior(_) | OriginSeg::Element(_) | OriginSeg::Subtree
                )
            }) =>
        {
            other.reprojected(path)
        }
        other => other,
    }
}

/// Instantiate a callee's declared signature origin against a receiver's
/// concrete struct type arguments (`TyArg::Origin` entries are retained in
/// origin tail, keyed by binder): `Self_` maps to the receiver itself,
/// `Bound(Param(i))` to the origin the receiver's tail binds for binder `i`,
/// and projections/unions recurse. Shared by the iteration protocol and the
/// delegated-call expression-origin resolution.
pub(in crate::checker) fn instantiate_sig_origin(
    signature: &mojito_types::origin::SigOrigin,
    tail: &HashMap<mojito_types::origin::OriginParamId, mojito_types::origin::Origin>,
) -> mojito_types::origin::Origin {
    use mojito_types::origin::{Origin, OriginParamId, SigOrigin};

    match signature {
        SigOrigin::Self_ | SigOrigin::Infer => Origin::SelfParam,
        SigOrigin::Carried(_) => Origin::Union(vec![]),
        SigOrigin::Param(index) => Origin::Param(OriginParamId(*index as u32)),
        SigOrigin::Bound(origin) => instantiate_bound_origin(origin, tail),
        SigOrigin::Static => Origin::Static,
        SigOrigin::Untracked { mutable } | SigOrigin::UnsafeAny { mutable } => {
            Origin::Untracked { mutable: *mutable }
        }
        SigOrigin::Projected(base, path) => {
            project_origin(instantiate_sig_origin(base, tail), path)
        }
        SigOrigin::Union(members) => Origin::union(
            members
                .iter()
                .map(|member| instantiate_sig_origin(member, tail)),
        ),
    }
}

/// See [`instantiate_sig_origin`]: resolve a bound origin's parameters against
/// the receiver's origin tail, leaving unresolvable parameters symbolic.
pub(in crate::checker) fn instantiate_bound_origin(
    origin: &mojito_types::origin::Origin,
    tail: &HashMap<mojito_types::origin::OriginParamId, mojito_types::origin::Origin>,
) -> mojito_types::origin::Origin {
    use mojito_types::origin::Origin;

    match origin {
        Origin::Param(parameter) => match tail.get(parameter) {
            Some(bound) if !matches!(bound, Origin::Unbound) => bound.clone(),
            _ => Origin::Param(*parameter),
        },
        Origin::Union(members) => Origin::union(
            members
                .iter()
                .map(|member| instantiate_bound_origin(member, tail)),
        ),
        Origin::Projected(base, path) => instantiate_bound_origin(base, tail).reprojected(path),
        _ => origin.clone(),
    }
}

/// Map a delegated callee's declared ref-return origin into the delegating
/// caller's signature terms: the callee's `Self` becomes the caller's
/// receiver path, and each callee struct origin parameter must resolve to the
/// receiver type's corresponding origin argument (already spelled in caller
/// terms). Unresolvable forms are contextual errors, not silent fallbacks —
/// a wrong origin identity would let a returned reference escape checking.
/// `receiver_fallback`: for a parameter-rooted receiver, the receiver origin a
/// callee struct binder resolves to when nothing names it (see
/// `delegated_call_ref_sig`).
pub(in crate::checker) fn map_delegated_sig_origin(
    callee: &mojito_types::origin::SigOrigin,
    receiver_tail: &HashMap<mojito_types::origin::OriginParamId, mojito_types::origin::Origin>,
    receiver: &mojito_types::origin::SigOrigin,
    correspondences: &[(u32, u32)],
    caller_binder: Option<&mojito_types::origin::Origin>,
    receiver_fallback: Option<&mojito_types::origin::SigOrigin>,
) -> Result<mojito_types::origin::SigOrigin, TypeError> {
    use mojito_types::origin::{Origin, SigOrigin};

    pub(super) fn map_bound(
        origin: &Origin,
        receiver_tail: &HashMap<mojito_types::origin::OriginParamId, Origin>,
        correspondences: &[(u32, u32)],
        caller_binder: Option<&Origin>,
    ) -> Result<Origin, TypeError> {
        match origin {
            Origin::Param(parameter) => receiver_tail
                .get(parameter)
                .filter(|bound| !matches!(bound, Origin::Unbound))
                .cloned()
                // The field application's recorded binder correspondence
                // (`var iter: EntryIter[Self.o2]` maps EntryIter's binder to
                // `o2`) resolves a tail the receiver type left symbolic.
                .or_else(|| {
                    correspondences
                        .iter()
                        .find(|(callee_index, _)| *callee_index == parameter.0)
                        .map(|(_, enclosing)| {
                            Origin::Param(mojito_types::origin::OriginParamId(*enclosing))
                        })
                })
                .or_else(|| caller_binder.cloned())
                .ok_or_else(|| {
                    TypeError::Unsupported(
                        "the delegated callee's origin parameter is not bound by the \
                             receiver's type arguments"
                            .to_string(),
                    )
                }),
            Origin::Union(members) => Ok(Origin::union(
                members
                    .iter()
                    .map(|member| map_bound(member, receiver_tail, correspondences, caller_binder))
                    .collect::<Result<Vec<_>, _>>()?,
            )),
            Origin::Projected(base, path) => {
                map_bound(base, receiver_tail, correspondences, caller_binder)
                    .map(|base| base.reprojected(path))
            }
            other => Ok(other.clone()),
        }
    }

    match callee {
        SigOrigin::Self_ => Ok(receiver.clone()),
        SigOrigin::Bound(origin) => {
            match map_bound(origin, receiver_tail, correspondences, caller_binder) {
                Ok(bound) => Ok(SigOrigin::Bound(bound)),
                Err(error) => receiver_fallback.cloned().ok_or(error),
            }
        }
        SigOrigin::Static => Ok(SigOrigin::Static),
        SigOrigin::Untracked { mutable } => Ok(SigOrigin::Untracked { mutable: *mutable }),
        SigOrigin::UnsafeAny { mutable } => Ok(SigOrigin::UnsafeAny { mutable: *mutable }),
        SigOrigin::Projected(base, path) => Ok(SigOrigin::Projected(
            Box::new(map_delegated_sig_origin(
                base,
                receiver_tail,
                receiver,
                correspondences,
                caller_binder,
                receiver_fallback,
            )?),
            path.clone(),
        )),
        SigOrigin::Union(members) => Ok(SigOrigin::Union(
            members
                .iter()
                .map(|member| {
                    map_delegated_sig_origin(
                        member,
                        receiver_tail,
                        receiver,
                        correspondences,
                        caller_binder,
                        receiver_fallback,
                    )
                })
                .collect::<Result<Vec<_>, _>>()?,
        )),
        SigOrigin::Param(_) | SigOrigin::Infer | SigOrigin::Carried(_) => {
            Err(TypeError::Unsupported(
                "the delegated callee's ref-return origin must be declared in terms of its \
             receiver or struct origin parameters"
                    .to_string(),
            ))
        }
    }
}

/// A call's `ref` contracts, `signatures` per argument slot and `result`,
/// with each origin binder `open` admits bound from the `ref` arguments
/// whose own clause names it, as upstream's call infers a binder from the
/// arguments passed to it: the contract over the binder names those slots'
/// union (`SigOrigin::Param`), which the call's solve resolves to their
/// origins. A binder no parameter's clause names keeps its own name, for
/// pointer and struct-tail solving to bind.
pub(in crate::checker) fn bind_ref_binders(
    signatures: &[Option<mojito_types::origin::RefSig>],
    result: Option<&mojito_types::origin::RefSig>,
    open: &dyn Fn(mojito_types::origin::OriginParamId) -> bool,
) -> (
    Vec<Option<mojito_types::origin::RefSig>>,
    Option<mojito_types::origin::RefSig>,
) {
    bind_ref_binders_with_receiver(None, signatures, result, open)
}

/// [`bind_ref_binders`] for a method, whose receiver is argument 0: a
/// binder the receiver's clause `receiver` names (`ref[o] self`) also
/// stands for the receiver (`SigOrigin::Self_`), joined with the slots
/// naming it.
pub(in crate::checker) fn bind_ref_binders_with_receiver(
    receiver: Option<&mojito_types::origin::RefSig>,
    signatures: &[Option<mojito_types::origin::RefSig>],
    result: Option<&mojito_types::origin::RefSig>,
    open: &dyn Fn(mojito_types::origin::OriginParamId) -> bool,
) -> (
    Vec<Option<mojito_types::origin::RefSig>>,
    Option<mojito_types::origin::RefSig>,
) {
    use mojito_types::origin::{Origin, OriginParamId, RefSig, SigOrigin};
    fn bind(
        origin: &SigOrigin,
        slots: &HashMap<OriginParamId, Vec<usize>>,
        receiver: Option<OriginParamId>,
    ) -> SigOrigin {
        match origin {
            SigOrigin::Bound(Origin::Param(id)) => {
                let named: Vec<SigOrigin> = (receiver == Some(*id))
                    .then_some(SigOrigin::Self_)
                    .into_iter()
                    .chain(
                        slots
                            .get(id)
                            .into_iter()
                            .flatten()
                            .copied()
                            .map(SigOrigin::Param),
                    )
                    .collect();
                match named.len() {
                    0 => origin.clone(),
                    1 => named.into_iter().next().expect("one binding"),
                    _ => SigOrigin::union(named),
                }
            }
            SigOrigin::Projected(base, path) => {
                SigOrigin::Projected(Box::new(bind(base, slots, receiver)), path.clone())
            }
            SigOrigin::Union(members) => {
                SigOrigin::union(members.iter().map(|member| bind(member, slots, receiver)))
            }
            other => other.clone(),
        }
    }
    let receiver = match receiver {
        Some(RefSig {
            origin: SigOrigin::Bound(Origin::Param(id)),
            ..
        }) if open(*id) => Some(*id),
        _ => None,
    };
    let mut slots = HashMap::<OriginParamId, Vec<usize>>::new();
    for (index, signature) in signatures.iter().enumerate() {
        if let Some(RefSig {
            origin: SigOrigin::Bound(Origin::Param(id)),
            ..
        }) = signature
            && open(*id)
        {
            slots.entry(*id).or_default().push(index);
        }
    }
    let rebind = |signature: &RefSig| RefSig {
        origin: bind(&signature.origin, &slots, receiver),
        mutability: signature.mutability.clone(),
        address_space: signature.address_space.clone(),
    };
    (
        signatures
            .iter()
            .map(|signature| signature.as_ref().map(rebind))
            .collect(),
        result.map(rebind),
    )
}

/// The `ref` result contract `result` as a body with the `ref` contracts
/// `signatures` judges its returned references by: beside the places it
/// names, each argument whose own clause names only places within those
/// (`ref a: T, ref [a] b: T` under `-> ref [a] T`), whose operand the call
/// already converted to them.
pub(in crate::checker) fn with_arguments_within(
    mut result: mojito_types::origin::RefSig,
    signatures: &[Option<mojito_types::origin::RefSig>],
) -> mojito_types::origin::RefSig {
    use mojito_types::origin::{OriginSeg, SigOrigin};
    fn within(origin: &SigOrigin, allowed: &SigOrigin) -> bool {
        if origin == allowed {
            return true;
        }
        match (origin, allowed) {
            (SigOrigin::Union(members), _) => members.iter().all(|member| within(member, allowed)),
            (_, SigOrigin::Union(allowed)) => allowed.iter().any(|allowed| within(origin, allowed)),
            (SigOrigin::Projected(base, path), _) => {
                path.iter()
                    .all(|segment| matches!(segment, OriginSeg::Field(_)))
                    && within(base, allowed)
            }
            _ => false,
        }
    }
    for (index, signature) in signatures.iter().enumerate() {
        if let Some(signature) = signature
            && signature.origin != SigOrigin::Infer
            && within(&signature.origin, &result.origin)
        {
            result.origin = SigOrigin::union([result.origin, SigOrigin::Param(index)]);
        }
    }
    result
}

/// `signature` with each contract over an origin binder `tails` binds
/// naming the bound origin instead (`g[origin_of(xs)]` over
/// `-> ref [o] Int`).
pub(in crate::checker) fn bind_sig_origin(
    signature: &mojito_types::origin::SigOrigin,
    tails: &HashMap<mojito_types::origin::OriginParamId, mojito_types::origin::Origin>,
) -> mojito_types::origin::SigOrigin {
    use mojito_types::origin::{Origin, SigOrigin};
    match signature {
        SigOrigin::Bound(Origin::Param(id)) => tails.get(id).map_or_else(
            || signature.clone(),
            |origin| SigOrigin::Bound(origin.clone()),
        ),
        SigOrigin::Projected(base, path) => {
            SigOrigin::Projected(Box::new(bind_sig_origin(base, tails)), path.clone())
        }
        SigOrigin::Union(members) => {
            SigOrigin::union(members.iter().map(|member| bind_sig_origin(member, tails)))
        }
        _ => signature.clone(),
    }
}

/// `signature` with each interior tag and element index naming a declared
/// binder ([`ProjectionOperand::Binder`](mojito_types::origin::ProjectionOperand::Binder))
/// replaced by the operand `bound` binds it to, as upstream's call
/// substitutes `name` in `#lit.interior.origin<o, name.value>` and `index`
/// in `#lit.origin.element<o, index>`; a binder `bound` leaves open, or
/// binds to a value of another type, keeps its index.
pub(in crate::checker) fn bind_ref_sig_operands(
    mut signature: mojito_types::origin::RefSig,
    bound: &dyn Fn(usize) -> Option<ParamExpr>,
) -> mojito_types::origin::RefSig {
    use mojito_types::origin::SigOrigin;
    fn bind(origin: &mut SigOrigin, bound: &dyn Fn(usize) -> Option<ParamExpr>) {
        match origin {
            SigOrigin::Projected(base, path) => {
                bind(base, bound);
                bind_path_operands(path, bound);
            }
            SigOrigin::Union(members) => {
                for member in members {
                    bind(member, bound);
                }
            }
            SigOrigin::Bound(origin) => bind_origin_operands(origin, bound),
            _ => {}
        }
    }
    bind(&mut signature.origin, bound);
    signature
}

/// [`bind_ref_sig_operands`] over the origin a `!lit.ref` type names.
pub(in crate::checker) fn bind_origin_operands(
    origin: &mut mojito_types::origin::Origin,
    bound: &dyn Fn(usize) -> Option<ParamExpr>,
) {
    use mojito_types::origin::Origin;
    match origin {
        Origin::Place(place) => bind_path_operands(&mut place.path, bound),
        Origin::Projected(base, path) => {
            bind_origin_operands(base, bound);
            bind_path_operands(path, bound);
        }
        Origin::Union(members) => {
            for member in members {
                bind_origin_operands(member, bound);
            }
        }
        _ => {}
    }
}

/// The value a call's declared argument binds the binder a contract's
/// [`ProjectionOperand::Binder`](mojito_types::origin::ProjectionOperand::Binder)
/// `index` names: `declared` holds one argument per binder of `decls`.
/// `None` for an argument that is no value.
pub(in crate::checker) fn declared_projection_operand(
    decls: &[ParamDecl],
    declared: &[TyArg],
    index: usize,
) -> Option<ParamExpr> {
    let binder = sig_interior_tag_decl(decls, index)?;
    let position = decls.iter().position(|decl| decl.id() == binder.id())?;
    let TyArg::Val(value) = declared.get(position)? else {
        return None;
    };
    Some(value.clone())
}

pub(in crate::checker) fn sig_origin_has_bound(
    signature: &mojito_types::origin::SigOrigin,
) -> bool {
    use mojito_types::origin::SigOrigin;
    match signature {
        SigOrigin::Bound(_) => true,
        SigOrigin::Projected(base, _) => sig_origin_has_bound(base),
        SigOrigin::Union(members) => members.iter().any(sig_origin_has_bound),
        _ => false,
    }
}

/// Whether any place constituent of `origin` roots at `owner`. Used to detect
/// an origin-parameter resolution that fell back to the receiver's own storage
/// (no construction-time binding was recorded) rather than naming the borrowed
/// source — such a resolution is still symbolic for write-legality judgments.
pub(in crate::checker) fn origin_rooted_at(
    origin: &mojito_types::origin::Origin,
    owner: mojito_types::origin::OwnerId,
) -> bool {
    use mojito_types::origin::Origin;
    match origin {
        Origin::Place(place) => place.root == owner,
        Origin::Union(members) => members.iter().any(|member| origin_rooted_at(member, owner)),
        Origin::MutCast(inner, _) => origin_rooted_at(inner, owner),
        _ => false,
    }
}

/// Whether a struct field's declared type borrows the origin parameter `id`: a
/// `ref[o]` field, or a `Pointer[..., o]` or reference pack over it.
pub(in crate::checker) fn field_carries_origin_param(
    seam: &Seam<'_>,
    ty: AstType,
    id: mojito_types::origin::OriginParamId,
) -> bool {
    use mojito_types::origin::Origin;
    let ctx = seam.ctx();
    let reference = ty.dyn_cast::<RefType>(ctx).map(|held| held.origin.clone());
    let is_reference = reference.is_some();
    let held = reference
        .or_else(|| {
            ty.dyn_cast::<RefPackType>(ctx)
                .map(|held| held.origin.clone())
        })
        .or_else(|| ty.pointer_lit_ref(ctx).map(|held| held.origin));
    let Some(Ok((origin, mutability))) = held.map(|held| seam.reference(&held)) else {
        return false;
    };
    let is_binder = |origin: &Origin| matches!(origin, Origin::Param(named) if *named == id);
    // An origin rooted in the binder through a mutability cast and an interior
    // or subtree projection carries it where a pointer could hold it.
    (is_reference && is_binder(&origin))
        || (origin.holdable_by_pointer(&mutability) && is_binder(origin.uncast().projection_base()))
}

/// Substitute what `bindings` binds into `ty`, simultaneously, recursing
/// through struct arguments, tuples, and reference referents: every struct
/// origin argument naming a bound binder, a projection re-applied below
/// the bound origin ([`Origin::reprojected`]), and every `mut` argument
/// reading a bound binder's `mut`. A `Pointer` is one more struct
/// application, so a pointer over a binder bound
/// to a symbolic cast becomes the nominal symbolic-cast pointer. An
/// application that held a pointer keeps its origin and `mut` arguments
/// when the bound ones are no pointer's (an unbound slot, a `mut` its
/// origin contradicts), and a reference or reference pack its own,
/// alike. It is `ty` itself where a part of it takes no such origin.
///
/// [`Origin::reprojected`]: mojito_types::origin::Origin::reprojected
pub(in crate::checker) fn replace_struct_origins(
    seam: &Seam<'_>,
    ty: AstType,
    bindings: &OriginBindings,
) -> AstType {
    if bindings.is_empty() {
        return ty;
    }
    Replacing::new(seam.ctx(), &BoundOrigins { seam, bindings })
        .ty(ty.0)
        .map_or(ty, AstType)
}

/// Each interior tag and element index of `path` that names a declared
/// binder, replaced by the operand `bound` binds it to.
fn bind_path_operands(
    path: &mut [mojito_types::origin::OriginSeg],
    bound: &dyn Fn(usize) -> Option<ParamExpr>,
) {
    use mojito_types::origin::{OriginSeg, ProjectionKey, ProjectionOperand};
    fn close<K: ProjectionKey>(
        operand: &mut ProjectionOperand<K>,
        bound: &dyn Fn(usize) -> Option<ParamExpr>,
    ) {
        if let ProjectionOperand::Binder(index) = *operand
            && let Some(closed) = bound(index).and_then(|value| ProjectionOperand::of(value).ok())
        {
            *operand = closed;
        }
    }
    for segment in path {
        match segment {
            OriginSeg::Interior(tag) => close::<String>(tag, bound),
            OriginSeg::Element(index) => close::<i64>(index, bound),
            _ => {}
        }
    }
}

/// `ty` with each associated application's argument naming one of
/// `implicit`, a callee's bare-`ref` binders (`x_is_origin`), read as
/// [`Origin::Of`] of it: the callee's signature can name such a binder
/// only as `origin_of(x)`, which a call binds to upstream's `origin_of`
/// of the argument's origin ([`Origin::origin_of`]).
///
/// [`Origin::Of`]: mojito_types::origin::Origin::Of
/// [`Origin::origin_of`]: mojito_types::origin::Origin::origin_of
pub(in crate::checker) fn mark_implicit_origin_of(
    seam: &Seam<'_>,
    ty: AstType,
    implicit: &[mojito_types::origin::OriginParamId],
) -> AstType {
    use mojito_types::origin::Origin;
    if implicit.is_empty() {
        return ty;
    }
    map_member_origins(seam, ty, &|origin| match origin {
        Origin::Param(id) if implicit.contains(id) => Some(Origin::Of(*id)),
        _ => None,
    })
}

/// `ty` with each associated application's origin argument that `map`
/// rewrites replaced, through struct and associated arguments and tuple
/// elements: the arguments an abstract application compares exactly.
pub(in crate::checker) fn map_member_origins(
    seam: &Seam<'_>,
    ty: AstType,
    map: &dyn Fn(&mojito_types::origin::Origin) -> Option<mojito_types::origin::Origin>,
) -> AstType {
    replaced(seam.ctx(), ty, &MemberOrigins { seam, map })
}

/// The bare-`ref` binders (`x_is_origin`) among `decls`
/// ([`mojito_ast::ast::ref_binder_names`]).
pub(in crate::checker) fn implicit_ref_origins(
    decls: &[ParamDecl],
) -> Vec<mojito_types::origin::OriginParamId> {
    decls
        .iter()
        .filter_map(|decl| match decl {
            ParamDecl::Origin { origin, name, .. }
                if mojito_ast::ast::ref_binder_owner(name).is_some() =>
            {
                Some(*origin)
            }
            _ => None,
        })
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
    seam: &Seam<'_>,
    ty: AstType,
    origin: &mojito_types::origin::Origin,
    member: &mojito_types::origin::Origin,
) -> AstType {
    replaced(
        seam.ctx(),
        ty,
        &SelfOrigins {
            seam,
            origin,
            member,
        },
    )
}

/// Replace each `Origin::Param(id)` for which `concrete` yields a binding with that
/// concrete origin, recursing through unions and leaving every other origin as-is.
pub(in crate::checker) fn substitute_origin_params(
    origin: mojito_types::origin::Origin,
    concrete: &impl Fn(mojito_types::origin::OriginParamId) -> Option<mojito_types::origin::Origin>,
) -> mojito_types::origin::Origin {
    use mojito_types::origin::Origin;
    match origin {
        Origin::Param(id) => concrete(id).unwrap_or(Origin::Param(id)),
        Origin::Of(id) => concrete(id).map_or(Origin::Of(id), Origin::origin_of),
        Origin::Union(members) => Origin::union(
            members
                .into_iter()
                .map(|member| substitute_origin_params(member, concrete)),
        ),
        Origin::MutCast(inner, mutability) => {
            Origin::mut_cast(substitute_origin_params(*inner, concrete), mutability)
        }
        Origin::Projected(base, path) => {
            substitute_origin_params(*base, concrete).reprojected(&path)
        }
        other => other,
    }
}

pub(in crate::checker) fn substitute_sig_origin(
    signature: &mojito_types::origin::SigOrigin,
    actual: &[Option<mojito_types::origin::Origin>],
) -> mojito_types::origin::Origin {
    use mojito_types::origin::{Origin, SigOrigin};
    match signature {
        SigOrigin::Self_ | SigOrigin::Carried(_) => Origin::Union(vec![]),
        SigOrigin::Bound(origin) => origin.clone(),
        SigOrigin::Param(index) => actual
            .get(*index)
            .and_then(Clone::clone)
            .unwrap_or(Origin::Union(vec![])),
        SigOrigin::Static => Origin::Static,
        SigOrigin::Untracked { mutable } | SigOrigin::UnsafeAny { mutable } => {
            Origin::Untracked { mutable: *mutable }
        }
        SigOrigin::Projected(base, path) => {
            project_origin(substitute_sig_origin(base, actual), path)
        }
        SigOrigin::Union(members) => Origin::union(
            members
                .iter()
                .map(|member| substitute_sig_origin(member, actual)),
        ),
        SigOrigin::Infer => Origin::union(actual.iter().filter_map(Clone::clone)),
    }
}

pub(in crate::checker) fn substitute_sig_origin_with_self(
    signature: &mojito_types::origin::SigOrigin,
    actual: &[Option<mojito_types::origin::Origin>],
    self_origin: Option<mojito_types::origin::Origin>,
) -> mojito_types::origin::Origin {
    use mojito_types::origin::{Origin, SigOrigin};
    match signature {
        SigOrigin::Self_ => self_origin.unwrap_or_else(|| Origin::Union(vec![])),
        SigOrigin::Union(members) => Origin::union(
            members
                .iter()
                .map(|member| substitute_sig_origin_with_self(member, actual, self_origin.clone())),
        ),
        SigOrigin::Projected(base, path) => project_origin(
            substitute_sig_origin_with_self(base, actual, self_origin),
            path,
        ),
        _ => substitute_sig_origin(signature, actual),
    }
}

/// Whether `origin` ends in a `._subtree` projection, below which nothing
/// projects.
pub(in crate::checker) fn ends_in_subtree(origin: &mojito_types::origin::Origin) -> bool {
    use mojito_types::origin::{Origin, OriginSeg};
    match origin {
        Origin::Place(place) => matches!(place.path.last(), Some(OriginSeg::Subtree)),
        Origin::Projected(_, path) => matches!(path.last(), Some(OriginSeg::Subtree)),
        Origin::MutCast(inner, _) => ends_in_subtree(inner),
        _ => false,
    }
}

/// `origin` with the receiver's symbolic origin (`origin_of(self)`) read as
/// `receiver`, an interior or subtree projection re-applied below it.
pub(in crate::checker) fn rebase_self_origin(
    origin: &mojito_types::origin::Origin,
    receiver: &mojito_types::origin::Origin,
) -> mojito_types::origin::Origin {
    use mojito_types::origin::Origin;
    match origin {
        Origin::SelfParam => receiver.clone(),
        Origin::Projected(base, path) if **base == Origin::SelfParam => receiver
            .project_path(path)
            .unwrap_or_else(|| receiver.clone()),
        Origin::MutCast(inner, mutability) => {
            Origin::mut_cast(rebase_self_origin(inner, receiver), mutability.clone())
        }
        Origin::Union(members) => Origin::union(
            members
                .iter()
                .map(|member| rebase_self_origin(member, receiver)),
        ),
        other => other.clone(),
    }
}

pub(in crate::checker) fn origin_is_within(
    actual: &mojito_types::origin::Origin,
    allowed: &mojito_types::origin::Origin,
) -> bool {
    use mojito_types::origin::Origin;
    match actual {
        Origin::Union(members) => members
            .iter()
            .all(|member| origin_is_within(member, allowed)),
        _ => match allowed {
            Origin::Union(members) => members
                .iter()
                .any(|member| origin_is_within(actual, member)),
            _ => actual.overlaps(allowed),
        },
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
    actual: &mojito_types::origin::Origin,
    allowed: &mojito_types::origin::Origin,
) -> bool {
    origin_is_declared(actual, allowed) || origin_is_declared(&actual.without_subtree(), allowed)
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
    actual: &mojito_types::origin::Origin,
    declared: &mojito_types::origin::Origin,
) -> bool {
    use mojito_types::origin::{Origin, OriginSeg};
    let same_segment = |actual: &OriginSeg, declared: &OriginSeg| {
        let element = |segment: &OriginSeg| {
            matches!(
                segment,
                OriginSeg::AnyIndex | OriginSeg::Element(_) | OriginSeg::Interior(_)
            )
        };
        actual == declared
            || (matches!(actual, OriginSeg::AnyIndex) && element(declared))
            || (matches!(declared, OriginSeg::AnyIndex) && element(actual))
    };
    let same_path = |actual: &[OriginSeg], declared: &[OriginSeg]| {
        actual.len() == declared.len()
            && actual
                .iter()
                .zip(declared)
                .all(|(actual, declared)| same_segment(actual, declared))
    };
    match (actual, declared) {
        (Origin::MutCast(actual, _), _) => origin_is_declared(actual, declared),
        (_, Origin::MutCast(declared, _)) => origin_is_declared(actual, declared),
        (Origin::Union(members), _) => members
            .iter()
            .all(|member| origin_is_declared(member, declared)),
        (_, Origin::Union(members)) => members
            .iter()
            .any(|member| origin_is_declared(actual, member)),
        (_, declared) if declared.is_untracked() => true,
        (Origin::Place(actual), Origin::Place(declared)) => {
            if actual.root != declared.root {
                return false;
            }
            if let Some((OriginSeg::Subtree, base)) = declared.path.split_last() {
                return actual
                    .path
                    .get(..base.len())
                    .is_some_and(|prefix| same_path(prefix, base));
            }
            // Nothing is within an interior or a dynamic index but itself.
            let projections = if matches!(
                declared.path.last(),
                Some(OriginSeg::Interior(_) | OriginSeg::AnyIndex)
            ) {
                0
            } else {
                actual
                    .path
                    .iter()
                    .rev()
                    .take_while(|segment| {
                        matches!(segment, OriginSeg::Field(_) | OriginSeg::Element(_))
                    })
                    .count()
            };
            (0..=projections).any(|dropped| {
                same_path(&actual.path[..actual.path.len() - dropped], &declared.path)
            })
        }
        _ => actual.is_specialized_within(declared),
    }
}

/// Whether the body of the callable declaring `params`, called on
/// `receiver`, may mutate its `parameter`: as a binding of its clause may
/// be ([`ref_binding_is_writable`]), or through a clause naming only
/// arguments that are no `ref` themselves and are mutable there
/// (`mut a: T, ref [a] b: U`).
pub(in crate::checker) fn ref_parameter_is_writable(
    parameter: &FnParam,
    (receiver, params): (CalleeReceiver, &[FnParam]),
    decls: &[ParamDecl],
    values: &dyn OriginDecls,
) -> bool {
    use mojito_types::origin::{SigMutability, SigOrigin};
    fn names_mutable(origin: &SigOrigin, receiver: CalleeReceiver, params: &[FnParam]) -> bool {
        let mutable = |convention| {
            matches!(
                convention,
                Some(ArgConvention::Mut | ArgConvention::Var | ArgConvention::Deinit)
            )
        };
        match origin {
            SigOrigin::Param(index) => params
                .get(*index)
                .is_some_and(|parameter| mutable(parameter.convention)),
            SigOrigin::Self_ => {
                matches!(receiver, CalleeReceiver::Passed(convention) if mutable(convention))
            }
            SigOrigin::Projected(base, _) => names_mutable(base, receiver, params),
            SigOrigin::Union(members) => members
                .iter()
                .all(|member| names_mutable(member, receiver, params)),
            _ => false,
        }
    }
    let origin = parameter.origin.as_ref();
    ref_binding_is_writable(
        parameter.convention,
        origin.map(Vec::as_slice),
        decls,
        values,
    ) || lower_ref_convention_sig(
        parameter.convention,
        origin,
        decls,
        &params.iter().collect::<Vec<_>>(),
        0,
        values,
    )
    .ok()
    .flatten()
    .is_some_and(|signature| {
        signature.mutability == SigMutability::Infer
            && names_mutable(&signature.origin, receiver, params)
    })
}

/// Whether a parameter/receiver may be mutated while its generic body is
/// checked. A bare `ref` has parametric mutability: it propagates the caller's
/// capability to returned references, but its body cannot assume that the
/// caller supplied mutable storage. Only an explicitly mutable origin grants
/// unconditional write access: one through a builtin mutable origin, or
/// through an origin binder of the classified list `decls` declared
/// `mut=True`.
pub(in crate::checker) fn ref_binding_is_writable(
    convention: Option<ArgConvention>,
    origin: Option<&[Expr]>,
    decls: &[ParamDecl],
    values: &dyn OriginDecls,
) -> bool {
    if convention != Some(ArgConvention::Ref) {
        return parameter_is_writable(&convention);
    }
    let origins = clause_origins(origin, decls);
    let Some([expression]) = origins.as_deref() else {
        return false;
    };
    let Some(origin_name) = origin_binder_name(expression) else {
        return values.value(expression).is_some_and(|(_, mutable)| mutable);
    };
    match origin_decl(decls, origin_name) {
        Some((decl, _)) => {
            origin_decl_mutability(decl, decls) == mojito_types::origin::SigMutability::Mutable
        }
        None => values.value(expression).is_some_and(|(_, mutable)| mutable),
    }
}

/// Translate a concrete callable's effects through a recorded call-through
/// mapping into effects of the OUTER callee. A frame-local source flowing
/// into a signature destination rejects: the body-local loan would dangle
/// once the higher-order body returns. `Self_` terms of a callable-struct's
/// `__call__` map to the callable slot itself (its runtime-parameter
/// storage); for a compile-time callable value there is no such storage, so
/// those terms stay a documented permissive residue.
pub(in crate::checker) fn translate_call_through(
    effects: &[mojito_dialect::declaration::TransferEffect],
    through: &mojito_dialect::declaration::CallThroughEffect,
) -> Result<Vec<mojito_dialect::declaration::TransferEffect>, TypeError> {
    use mojito_dialect::declaration::{CallThroughCallee, TransferEffect};
    use mojito_types::origin::SigOrigin;
    let callee_slot = match &through.callee {
        CallThroughCallee::RuntimeParam(index) => Some(*index),
        CallThroughCallee::ValueParam(_) => None,
    };
    let mut translated: Vec<TransferEffect> = Vec::new();
    let mut push = |effect: TransferEffect| {
        if effect.dest != effect.src && !translated.contains(&effect) {
            translated.push(effect);
        }
    };
    for effect in effects {
        let translate_base = |base: &SigOrigin| match base {
            SigOrigin::Self_ => callee_slot.map(SigOrigin::Param),
            SigOrigin::Param(index) => through
                .args
                .get(*index)
                .and_then(|argument| argument.place.clone()),
            // A concrete captured owner survives frame boundaries verbatim.
            bound @ SigOrigin::Bound(_) => Some(bound.clone()),
            _ => None,
        };
        let dest = match &effect.dest {
            SigOrigin::Projected(base, path) => translate_base(base)
                .map(|translated| SigOrigin::Projected(Box::new(translated), path.clone())),
            dest => translate_base(dest),
        };
        // A frame-local destination dies with the higher-order body; there
        // is nothing for the caller to install (documented residue).
        let Some(dest) = dest else {
            continue;
        };
        match &effect.src {
            SigOrigin::Param(index) => {
                let Some(argument) = through.args.get(*index) else {
                    continue;
                };
                if argument.local {
                    return Err(TypeError::StoredReferenceEscapesOrigin);
                }
                if effect.src_is_place
                    && let Some(place) = &argument.place
                {
                    push(TransferEffect {
                        dest: dest.clone(),
                        src: place.clone(),
                        src_is_place: true,
                        mutable: effect.mutable,
                    });
                }
                for sig in &argument.carried {
                    push(TransferEffect {
                        dest: dest.clone(),
                        src: sig.clone(),
                        src_is_place: false,
                        mutable: effect.mutable,
                    });
                }
            }
            SigOrigin::Self_ => {
                if let Some(slot) = callee_slot {
                    push(TransferEffect {
                        dest,
                        src: SigOrigin::Param(slot),
                        src_is_place: effect.src_is_place,
                        mutable: effect.mutable,
                    });
                }
            }
            // A concrete captured owner survives frame boundaries verbatim.
            bound @ SigOrigin::Bound(_) => {
                push(TransferEffect {
                    dest,
                    src: bound.clone(),
                    src_is_place: effect.src_is_place,
                    mutable: effect.mutable,
                });
            }
            _ => {}
        }
    }
    Ok(translated)
}

/// The name supplied for a callable value parameter at a call site, the
/// bracket list bound to the callee's declarations as the check binds it
/// ([`mojito_ast::call::bind_parameter_slots`]). `None` for a defaulted,
/// unnamed, unbound (`_`, `...`), or unmatched argument (permissive).
pub(in crate::checker) fn callable_value_argument(
    decls: &[mojito_types::types::ParamDecl],
    decl_name: &str,
    param_args: &[mojito_ast::ast::ParamArg],
) -> Option<String> {
    use mojito_ast::ast::ParamArg;
    let index = decls.iter().position(|decl| decl.name() == decl_name)?;
    let keywords = mojito_ast::call::bracket_keywords(param_args);
    let argument = mojito_ast::call::bind_parameter_slots(decls, &keywords)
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

/// The mutability the origin bound to binder `id` has as its context
/// decides it, else as the origin alone does; `None` for an unbound slot.
fn bound_origin_mutability(
    id: mojito_types::origin::OriginParamId,
    origin: &mojito_types::origin::Origin,
    binder_mutability: BinderMutability<'_>,
) -> Option<mojito_types::origin::Mutability> {
    use mojito_types::origin::{Mutability, Origin};
    if matches!(origin, Origin::Unbound) {
        return None;
    }
    binder_mutability(id, origin).or_else(|| origin.static_mutability().map(Mutability::of))
}

/// The `mut` an `Origin[mut=m]` binder `id` takes bound to `origin`, as
/// upstream infers `m` from the bound origin's type: a symbolic cast's
/// own expression, else `binder_mutability`'s answer (a place below a
/// `ref` parameter at that parameter's binder, an origin rooted in a
/// binder at that binder's `mut`), else the mutability the origin alone
/// decides. An unbound slot decides none.
fn inferred_mut_argument(
    id: mojito_types::origin::OriginParamId,
    origin: &mojito_types::origin::Origin,
    binder_mutability: BinderMutability<'_>,
) -> Option<ParamExpr> {
    let context = mojito_types::param_expr::ParamContext::shared();
    if let Some(expression) = origin.symbolic_cast_mutability() {
        return Some(context.argument_node(expression.clone()));
    }
    bound_origin_mutability(id, origin, binder_mutability)
        .map(|mutability| mutability.mut_argument())
}

/// The origin binder `origin` is rooted in through interior and subtree
/// projections, whose `mut` a pointer under it reads; `None` below a
/// mutability cast, which decides the pointer's `mut` itself.
fn rooted_binder(
    origin: &mojito_types::origin::Origin,
) -> Option<mojito_types::origin::OriginParamId> {
    (!matches!(origin, mojito_types::origin::Origin::MutCast(..)))
        .then(|| origin.binder_projection().map(|(id, _)| id))
        .flatten()
}

/// [`replace_struct_origins`]'s replacement.
struct BoundOrigins<'a, 'c> {
    seam: &'a Seam<'c>,
    bindings: &'a OriginBindings,
}

impl BoundOrigins<'_, '_> {
    fn application(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: AstType,
        held: &StructType,
    ) -> Result<TypeHandle, ParamError> {
        let ctx = walk.context();
        // A pointer's `mut`, its first argument, reads the `mut` of the binder
        // its origin is rooted in.
        let pointer = ty.pointer_lit_ref(ctx);
        let root = pointer
            .as_ref()
            .map(|reference| self.seam.origin(reference.origin.origin))
            .transpose()
            .map_err(ParamError::Unsupported)?
            .and_then(|origin| rooted_binder(&origin));
        let undecided = match (root, held.args.first()) {
            (Some(_), Some(PayloadTyArg::Val(mutability))) => {
                let mutability = self
                    .seam
                    .param(*mutability)
                    .map_err(ParamError::Unsupported)?;
                self.bindings.undecided_mut_binder(&mutability, root)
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
                        PayloadTyArg::Origin { origin, kind } if bind => PayloadTyArg::Origin {
                            origin: mapped_origin(self.seam, *origin, |origin| {
                                self.bindings.bind_origin(origin, undecided.as_slice())
                            })?,
                            kind: *kind,
                        },
                        PayloadTyArg::Val(key) if bind => {
                            PayloadTyArg::Val(self.mut_argument(*key, root.filter(|_| index == 0))?)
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

    /// The `mut` argument `key` with what the bindings decide in place of the
    /// binder it reads.
    fn mut_argument(
        &self,
        key: ParamKey,
        root: Option<mojito_types::origin::OriginParamId>,
    ) -> Result<ParamKey, ParamError> {
        if read_binder(self.seam.ctx(), key).is_none() {
            return Ok(key);
        }
        self.seam
            .param(key)
            .and_then(|read| match self.bindings.bound_mut(&read, root) {
                Some(bound) => self.seam.key(bound),
                None => Ok(key),
            })
            .map_err(ParamError::Unsupported)
    }

    fn reference(&self, held: &TypedOrigin) -> Result<TypedOrigin, ParamError> {
        self.seam
            .reference(held)
            .map(|(origin, mutability)| self.bindings.bind_reference(&origin, &mutability))
            .and_then(|(origin, mutability)| self.seam.typed(&origin, &mutability))
            .map_err(ParamError::Unsupported)
    }
}

impl ParameterReplacer for BoundOrigins<'_, '_> {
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
            let origin = self.reference(&reference.origin)?;
            let space = reference.address_space.clone();
            return Ok(Some(RefType::get(ctx, referent, origin, space).into()));
        }
        if let Some(pack) = held.dyn_cast::<RefPackType>(ctx) {
            let elements = types(walk, &pack.elements)?;
            let origin = self.reference(&pack.origin)?;
            return Ok(Some(RefPackType::get(ctx, elements, origin).into()));
        }
        associated(walk, held, |walk, argument| {
            Ok(match argument {
                PayloadTyArg::Ty(ty) => PayloadTyArg::Ty(walk.ty(*ty)?),
                PayloadTyArg::Origin { origin, kind } => PayloadTyArg::Origin {
                    origin: mapped_origin(self.seam, *origin, |origin| {
                        self.bindings.bind_member_origin(origin)
                    })?,
                    kind: *kind,
                },
                PayloadTyArg::Val(key) => PayloadTyArg::Val(self.mut_argument(*key, None)?),
            })
        })
    }
}

/// [`map_member_origins`]'s replacement.
struct MemberOrigins<'a, 'c> {
    seam: &'a Seam<'c>,
    map: &'a dyn Fn(&mojito_types::origin::Origin) -> Option<mojito_types::origin::Origin>,
}

impl ParameterReplacer for MemberOrigins<'_, '_> {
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
            PayloadTyArg::Origin { origin, kind } => Ok(PayloadTyArg::Origin {
                origin: mapped_origin(self.seam, *origin, |origin| {
                    (self.map)(origin).unwrap_or_else(|| origin.clone())
                })?,
                kind: *kind,
            }),
            other => type_argument(walk, other),
        })
    }
}

/// [`bind_self_origin_arguments`]'s replacement.
struct SelfOrigins<'a, 'c> {
    seam: &'a Seam<'c>,
    origin: &'a mojito_types::origin::Origin,
    member: &'a mojito_types::origin::Origin,
}

impl SelfOrigins<'_, '_> {
    /// `argument` with the receiver's origin `receiver` in place of
    /// `origin_of(self)`, below an `ImmOrigin(...)` cast and with an interior
    /// or subtree projection re-applied
    /// (`origin_of(self)._get_owned_interior["bytes"]`); a receiver's origin
    /// that cannot carry the projection binds whole.
    fn rebased(
        argument: &mojito_types::origin::Origin,
        receiver: &mojito_types::origin::Origin,
    ) -> Option<mojito_types::origin::Origin> {
        use mojito_types::origin::Origin;
        match argument {
            Origin::SelfParam => Some(receiver.clone()),
            Origin::Projected(base, path) if **base == Origin::SelfParam => Some(
                receiver
                    .project_path(path)
                    .unwrap_or_else(|| receiver.clone()),
            ),
            Origin::MutCast(inner, mutability) => Self::rebased(inner, receiver)
                .map(|origin| Origin::mut_cast(origin, mutability.clone())),
            _ => None,
        }
    }

    fn argument(
        &self,
        walk: &mut Replacing<'_, Self>,
        argument: &PayloadTyArg,
        receiver: &mojito_types::origin::Origin,
    ) -> Result<PayloadTyArg, ParamError> {
        match argument {
            PayloadTyArg::Origin { origin, kind } => Ok(PayloadTyArg::Origin {
                origin: mapped_origin(self.seam, *origin, |origin| {
                    Self::rebased(origin, receiver).unwrap_or_else(|| origin.clone())
                })?,
                kind: *kind,
            }),
            other => type_argument(walk, other),
        }
    }
}

impl ParameterReplacer for SelfOrigins<'_, '_> {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let held = AstType(ty);
        if let Some(applied) = held.non_pointer_struct(walk.context()) {
            return applied_with(walk, ty, &applied, |walk, argument| {
                self.argument(walk, argument, self.origin)
            });
        }
        if held.isa::<LiteralStructType>(walk.context()) {
            return Ok(Some(ty));
        }
        associated(walk, held, |walk, argument| {
            self.argument(walk, argument, self.member)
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
/// other type names no origin these substitutions reach, and stays.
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

/// `origin` as `map` rewrites it, through the seam.
fn mapped_origin(
    seam: &Seam<'_>,
    origin: OriginKey,
    map: impl FnOnce(&mojito_types::origin::Origin) -> mojito_types::origin::Origin,
) -> Result<OriginKey, ParamError> {
    seam.origin(origin)
        .and_then(|held| {
            let mapped = map(&held);
            if mapped == held {
                Ok(origin)
            } else {
                seam.origin_key(&mapped)
            }
        })
        .map_err(ParamError::Unsupported)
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
