//! `ref [...]` clauses: the one lowering of a clause to the `!lit.ref` type
//! it spells, as upstream's `processRefOriginSpecifier` does it.
//!
//! Each operand is an origin from the start. A clause reads the arguments
//! declared before it, each at the origin its own type is over, so nothing
//! here names an argument by its position.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::{DeclaredParam, OriginSpec};
use mojito_types::origin::{Mutability, Origin, OriginParamId, OriginSeg, RefTy};

/// The `ref` clauses a declaration or a function type spells.
#[derive(Clone, Copy)]
pub(in crate::checker) struct SignatureClauses<'s> {
    /// The receiver's.
    pub receiver: Option<&'s OriginSpec>,
    /// Each parameter but the receiver, with its own.
    pub params: &'s [FnParam],
    pub result: Option<&'s OriginSpec>,
    /// The classified list the clauses read: any enclosing struct's binders,
    /// then the signature's own.
    pub decls: &'s [ParamDecl],
    /// How many of `decls` are the enclosing struct's.
    pub struct_params: usize,
}

/// The types of the values a signature passes, which its `!lit.ref` types
/// refer to.
pub(in crate::checker) struct ReferentTypes<'s> {
    /// The receiver's convention and type, when the signature takes one.
    pub receiver: Option<(Option<ArgConvention>, &'s Ty)>,
    /// Each regular argument's.
    pub regular: &'s [Ty],
    pub result: &'s Ty,
}

/// What a clause can name: the signature's parameters, and each argument
/// declared before it.
pub(in crate::checker) struct ClauseScope<'s> {
    decls: &'s [ParamDecl],
    struct_params: usize,
    arguments: Vec<ScopedArgument<'s>>,
    /// The `read` heterogeneous collector, whose pack origin a clause names
    /// `args.origin` ([`pack_collector`]).
    collector: Option<&'s str>,
    /// Whether a name that is no argument is looked up in the scopes around
    /// the signature.
    encloses: bool,
}

/// An argument a clause can name.
struct ScopedArgument<'s> {
    name: &'s str,
    ty: Ty,
    /// The origin its type is over and how mutable that origin is. `None`
    /// for one with no memory to borrow.
    origin: Option<(Origin, Mutability)>,
}

impl Checker<'_> {
    /// The `!lit.ref` type of each argument a signature takes by address,
    /// and of its `ref` result, as upstream types them.
    ///
    /// Each argument is declared once it is typed, so a clause names only
    /// the ones before it, and the result's names any. An argument that is
    /// no `ref` is typed over its implicit origin, and is `None` when it is
    /// typed by its value.
    pub(in crate::checker) fn reference_types(
        &self,
        clauses: &SignatureClauses<'_>,
        referents: &ReferentTypes<'_>,
        implicit: &ImplicitOrigins,
    ) -> Result<ReferenceTypes, TypeError> {
        let mut scope = ClauseScope {
            decls: clauses.decls,
            struct_params: clauses.struct_params,
            arguments: Vec::with_capacity(referents.regular.len() + 1),
            collector: None,
            encloses: true,
        };
        let mut arguments = Vec::with_capacity(referents.regular.len() + 1);
        if let Some((convention, ty)) = referents.receiver {
            let receiver = ("self", convention, clauses.receiver);
            let implicit = implicit.receiver.as_ref();
            arguments.push(self.declare_argument(&mut scope, receiver, ty, implicit)?);
        }
        let mut regular = (referents.regular.iter()).zip(&implicit.regular);
        for param in clauses.params {
            let argument = (param.name.as_str(), param.convention, param.origin.as_ref());
            if !is_regular_argument(param) {
                // A collector's clause types no argument of its own.
                self.argument_clause(argument, Ty::none(), &scope)?;
                continue;
            }
            let (ty, implicit) = regular.next().ok_or_else(|| {
                TypeError::InvariantViolation(format!("argument '{}' has no type", param.name))
            })?;
            arguments.push(self.declare_argument(&mut scope, argument, ty, implicit.as_ref())?);
        }
        scope.collector = pack_collector(clauses.params);
        let result = clauses
            .result
            .map(|clause| {
                let result = self.lower_ref_clause(clause, referents.result.clone(), &scope)?;
                if result.origin == Origin::Unbound {
                    return Err(TypeError::Unsupported(
                        "cannot infer origin for a function result".to_string(),
                    ));
                }
                Ok(result)
            })
            .transpose()?;
        Ok(ReferenceTypes {
            arguments,
            result,
            implicit_origins: implicit.count,
        })
    }

    /// The `!lit.ref` to `referent` the clause `spec` spells: its origin
    /// operands joined, [`Origin::Unbound`] where it leaves the origin to be
    /// inferred (`_`, or an address space alone), and the address space it
    /// names. It is as mutable as its origin, a union as the `and` of its
    /// members.
    pub(in crate::checker) fn lower_ref_clause(
        &self,
        spec: &[Expr],
        referent: Ty,
        scope: &ClauseScope<'_>,
    ) -> Result<RefTy, TypeError> {
        let (operands, address_space) = split_ref_clause(spec, scope.decls, self)?;
        let joined = operands
            .iter()
            .filter(|operand| !infers_origin(operand))
            .map(|operand| self.clause_operand(operand, scope))
            .collect::<Result<Vec<_>, _>>()?;
        let (origin, mutability) = if joined.is_empty() {
            (Origin::Unbound, Mutability::unsolved())
        } else {
            joined_origins(joined)?
        };
        Ok(RefTy {
            referent,
            origin,
            mutability,
            address_space,
        })
    }

    /// The type of `argument`, its name, convention, and clause, whose value
    /// is of type `ty`, declared in `scope` for the clauses after it.
    fn declare_argument<'s>(
        &self,
        scope: &mut ClauseScope<'s>,
        argument: (&'s str, Option<ArgConvention>, Option<&'s OriginSpec>),
        ty: &Ty,
        implicit: Option<&ImplicitOrigin>,
    ) -> Result<Option<RefTy>, TypeError> {
        let clause = self.argument_clause(argument, ty.clone(), scope)?;
        let own = implicit
            .filter(|origin| origin.typed)
            .map(|origin| RefTy::implicit(ty.clone(), origin.index, origin.mutability.clone()));
        let reference = match (clause, own) {
            // A function type's bare `ref` is over an implicit origin too.
            (Some(clause), Some(own)) => Some(RefTy {
                address_space: clause.address_space,
                ..own
            }),
            (clause, own) => clause.or(own),
        };
        scope.arguments.push(ScopedArgument {
            name: argument.0,
            ty: ty.clone(),
            origin: reference
                .as_ref()
                .map(|reference| (reference.origin.clone(), reference.mutability.clone()))
                .or_else(|| implicit.map(|origin| (origin.origin(), origin.mutability.clone()))),
        });
        Ok(reference)
    }

    /// The `!lit.ref` to `referent` a `ref` argument's clause spells; `None`
    /// for one passed by another convention, which takes no clause. A clause
    /// projecting an interior at a parameter's tag
    /// (`ref[o._get_owned_interior[name]] x`) is upstream's use of a
    /// parametric tag, which it rejects.
    fn argument_clause(
        &self,
        (name, convention, clause): (&str, Option<ArgConvention>, Option<&OriginSpec>),
        referent: Ty,
        scope: &ClauseScope<'_>,
    ) -> Result<Option<RefTy>, TypeError> {
        if convention != Some(ArgConvention::Ref) {
            return match clause {
                Some(_) if name != "self" => Err(TypeError::Unsupported(format!(
                    "origin clause on non-ref parameter '{name}'"
                ))),
                _ => Ok(None),
            };
        }
        let spec = clause.map_or(&[][..], Vec::as_slice);
        let reference = self.lower_ref_clause(spec, referent, scope)?;
        if reference.origin.has_parametric_interior() {
            return Err(TypeError::ParametricInteriorTag);
        }
        Ok(Some(reference))
    }

    /// The origin one operand of a clause names, and how mutable it is.
    fn clause_operand(
        &self,
        operand: &Expr,
        scope: &ClauseScope<'_>,
    ) -> Result<(Origin, Mutability), TypeError> {
        // A mutability cast names the storage of the origin it casts.
        if let Some(conversion) = self.conversion(operand) {
            let (cast, mutable) = conversion?;
            let (origin, _) = self.clause_operand(cast, scope)?;
            return Ok((origin, Mutability::of(mutable)));
        }
        if let Some((cast, destination)) = origin_mut_cast_syntax(operand) {
            let mutability = cast_mutability(destination, scope.decls)?;
            let (origin, _) = self.clause_operand(cast, scope)?;
            return Ok((origin, mutability));
        }
        if let Some(OriginProjection { base, kind }) = self.projection(operand) {
            let segment = scope.projection_segment(kind)?;
            let (base, mutability) = self.clause_operand(base, scope)?;
            return Ok((base.reprojected(&[segment]), mutability));
        }
        if let Some(application) = self.application(operand) {
            let (base, mutability) = self.clause_operand(application.operand, scope)?;
            let path = held(self.seam.path(&application.path))?;
            return Ok((base.reprojected(&path), mutability));
        }
        if let ExprKind::Call {
            name,
            args,
            kwargs,
            param_args,
        } = &operand.kind
            && name == "origin_of"
            && kwargs.is_empty()
            && param_args.is_empty()
        {
            if args.is_empty() {
                return Err(TypeError::Unsupported(
                    "origin_of requires at least one parameter place".to_string(),
                ));
            }
            let places = args
                .iter()
                .map(|argument| self.clause_place(argument, scope))
                .collect::<Result<Vec<_>, _>>()?;
            return joined_origins(places);
        }
        let shadowed = operand
            .identifier()
            .is_some_and(|name| scope.argument(name).is_some());
        if !shadowed {
            if let Some(origin) = scope.binder(operand)? {
                let mutability = self
                    .clause_origin_mutability(&origin, scope)
                    .unwrap_or_else(Mutability::unsolved);
                return Ok((origin, mutability));
            }
            if (scope.collector).is_some_and(|collector| names_pack_origin(operand, collector)) {
                // The pack origin is `Origin[mut=False]` for a `read`
                // collector.
                let pack = Origin::Param(OriginParamId::pack_binder());
                return Ok((pack, Mutability::Immutable));
            }
            if let Some((origin, mutable)) = self.value(operand) {
                return Ok((self.held_origin(origin)?, Mutability::of(mutable)));
            }
        }
        if let Some(delegated) = self.delegated_call_origin(operand, scope)? {
            let (origin, mutability) = delegated;
            return Ok((
                self.held_origin(origin)?,
                self.held_mutability(&mutability)?,
            ));
        }
        if place_path(operand).is_some() {
            return self.clause_place(operand, scope);
        }
        Err(TypeError::Unsupported(
            "origin clauses must name origins or parameter places".to_string(),
        ))
    }

    /// The origin of the place `place`, a path below an argument, below the
    /// receiver of the method around a function type, or below a local of
    /// the body around the signature.
    fn clause_place(
        &self,
        place: &Expr,
        scope: &ClauseScope<'_>,
    ) -> Result<(Origin, Mutability), TypeError> {
        let (root, path) = place_path(place).ok_or_else(|| {
            TypeError::Unsupported("origin_of requires parameter places".to_string())
        })?;
        let (origin, mutability) = if let Some(argument) = scope.argument(root) {
            argument.origin()?
        } else if root == "self" && scope.encloses {
            // A function type takes no receiver, so its clause's `self` is
            // the enclosing method's.
            let origin = Origin::SelfParam;
            let mutability = self
                .bound_origin_mutability(self.origin_key(&origin)?)
                .ok_or_else(|| TypeError::UndefinedVariable(root.to_string()))?;
            (origin, self.held_mutability(&mutability)?)
        } else if scope.encloses && self.lookup_owner(root).is_some() {
            let RefTy {
                origin, mutability, ..
            } = self.reference_record(&self.reference_actual(place)?)?;
            return Ok((origin, mutability));
        } else {
            return Err(TypeError::UndefinedVariable(root.to_string()));
        };
        let path: Vec<OriginSeg> = path
            .into_iter()
            .map(|segment| match segment {
                PlaceSeg::Field(name) => OriginSeg::Field(name),
                PlaceSeg::Index => OriginSeg::AnyIndex,
            })
            .collect();
        Ok((origin.reprojected(&path), mutability))
    }

    /// The mutability `origin` has where a clause names it: a parameter's
    /// `mut=`, an argument's origin's, a projection's base's, the `and` of a
    /// union's members', else the one the origin decides itself
    /// ([`Self::bound_origin_mutability`]).
    pub(super) fn clause_origin_mutability(
        &self,
        origin: &Origin,
        scope: &ClauseScope<'_>,
    ) -> Option<Mutability> {
        let bound = || {
            let slot = self.bound_origin_mutability(self.origin_key(origin).ok()?)?;
            self.held_mutability(&slot).ok()
        };
        match origin {
            Origin::Param(id) => ParamDecl::origin_mutability(scope.decls, *id).or_else(bound),
            Origin::Implicit { .. } => (scope.arguments.iter())
                .filter_map(|argument| argument.origin.as_ref())
                .find(|(named, _)| named == origin)
                .map(|(_, mutability)| mutability.clone()),
            Origin::Projected(base, _) => self.clause_origin_mutability(base, scope),
            Origin::Union(members) => {
                let mut members =
                    (members.iter()).map(|member| self.clause_origin_mutability(member, scope));
                let first = members.next()??;
                members.try_fold(first, |union, member| union.and(&member?))
            }
            _ => bound(),
        }
    }
}

impl<'s> ClauseScope<'s> {
    /// The scope of a view result's origin slot over `clauses`, whose
    /// receiver is at the implicit origin 0 and whose `i`-th regular argument
    /// is at `i + 1`, whether or not each is passed by address, each as
    /// mutable as `mutability` says its convention makes it.
    pub(super) fn of_view_result(
        clauses: &SignatureClauses<'s>,
        mutability: &dyn Fn(Option<ArgConvention>) -> Mutability,
        receiver: Option<ArgConvention>,
    ) -> Self {
        let argument = |index, name, convention| ScopedArgument {
            name,
            ty: Ty::none(),
            origin: Some((Origin::Implicit { depth: 0, index }, mutability(convention))),
        };
        let regular = (clauses.params.iter()).filter(|param| is_regular_argument(param));
        Self {
            decls: clauses.decls,
            struct_params: clauses.struct_params,
            arguments: std::iter::once(argument(0, "self", receiver))
                .chain(
                    (1..)
                        .zip(regular)
                        .map(|(index, param)| argument(index, &param.name, param.convention)),
                )
                .collect(),
            collector: None,
            encloses: false,
        }
    }

    /// The parameters the clauses read.
    pub(super) const fn decls(&self) -> &'s [ParamDecl] {
        self.decls
    }

    /// The type and the origin of the argument `name`; `None` for a name
    /// that is no argument declared so far.
    pub(super) fn argument_at(
        &self,
        name: &str,
    ) -> Option<Result<(&Ty, Origin, Mutability), TypeError>> {
        self.argument(name).map(|argument| {
            let (origin, mutability) = argument.origin()?;
            Ok((&argument.ty, origin, mutability))
        })
    }

    fn argument(&self, name: &str) -> Option<&ScopedArgument<'s>> {
        (self.arguments.iter()).find(|argument| argument.name == name)
    }

    /// The origin parameter `operand` names, bare (`o`) or, for the
    /// enclosing struct's, qualified (`Self.o`), as the pin requires there.
    fn binder(&self, operand: &Expr) -> Result<Option<Origin>, TypeError> {
        let Some((_, id)) =
            origin_binder_name(operand).and_then(|name| origin_decl(self.decls, name))
        else {
            return Ok(None);
        };
        self.reject_unqualified(operand, id.0 as usize)?;
        Ok(Some(Origin::Param(id)))
    }

    /// Reject a bare reference to the enclosing struct's parameter at
    /// `position` of its list.
    fn reject_unqualified(&self, operand: &Expr, position: usize) -> Result<(), TypeError> {
        match operand.identifier() {
            Some(name) if !name.starts_with("__") && position < self.struct_params => {
                Err(unqualified_struct_binder(name))
            }
            _ => Ok(()),
        }
    }

    /// The one path segment a projection takes. Its operand is a literal's
    /// value, or the parameter it names (`name`, `Self.name`), as upstream's
    /// `#lit.interior.origin<o, name.value>` holds it.
    fn projection_segment(&self, kind: ProjectionKind<'_>) -> Result<OriginSeg, TypeError> {
        use mojito_types::origin::{ElementIndex, InteriorTag};
        match kind {
            ProjectionKind::Interior(tag) => match &tag.kind {
                ExprKind::Str(text) => Ok(InteriorTag::Known(text.clone())),
                _ => self
                    .value_parameter(tag, Ty::is_string_literal)?
                    .map(InteriorTag::Expr)
                    .ok_or_else(|| {
                        TypeError::Unsupported(
                            "an interior origin's tag must be a string literal or a \
                             'StringLiteral' parameter"
                                .to_string(),
                        )
                    }),
            }
            .map(OriginSeg::Interior),
            ProjectionKind::Element(index) => match &index.kind {
                ExprKind::Int(literal) => {
                    literal.to_i64().map(ElementIndex::Known).ok_or_else(|| {
                        TypeError::Unsupported("an element index out of 'Int' range".into())
                    })
                }
                _ => self
                    .value_parameter(index, |ty| ty.kind().is_int())?
                    .map(ElementIndex::Expr)
                    .ok_or_else(|| {
                        TypeError::Unsupported(
                            "an element origin's index must be an integer literal or an 'Int' \
                             parameter"
                                .to_string(),
                        )
                    }),
            }
            .map(OriginSeg::Element),
            ProjectionKind::Subtree => Ok(OriginSeg::Subtree),
        }
    }

    /// The reference to the value parameter `operand` names, of a type
    /// `admits` accepts; `None` for an expression that names no parameter.
    fn value_parameter(
        &self,
        operand: &Expr,
        admits: impl Fn(&Ty) -> bool,
    ) -> Result<Option<ParamExpr>, TypeError> {
        let Some(name) = origin_binder_name(operand) else {
            return Ok(None);
        };
        // A pack's hidden list binder is no parameter the struct spells.
        let (position, decl) = (self.decls.iter().filter(|decl| !decl.is_pack_list()))
            .enumerate()
            .find(|(_, decl)| {
                matches!(decl, ParamDecl::Value { ty, .. } if decl.name() == name && admits(ty))
            })
            .ok_or_else(|| TypeError::UndefinedVariable(name.to_string()))?;
        self.reject_unqualified(operand, position)?;
        let reference = mojito_types::param_expr::ParamContext::shared().decl_ref(
            decl.id().clone(),
            decl.name(),
            decl.binder_meta(),
        );
        Ok(Some(reference))
    }
}

impl ScopedArgument<'_> {
    /// The origin a clause naming this argument names.
    fn origin(&self) -> Result<(Origin, Mutability), TypeError> {
        self.origin
            .clone()
            .ok_or_else(|| TypeError::NoMemoryOrigin {
                ty: self.ty.to_string(),
                context: "origin specifier".into(),
            })
    }
}

/// Whether the clause `spec` leaves its origin to be inferred: it names none,
/// or `_`.
pub(in crate::checker) fn clause_infers_origin(
    spec: Option<&OriginSpec>,
    decls: &[ParamDecl],
) -> bool {
    clause_origins(spec.map(Vec::as_slice), decls)
        .is_none_or(|operands| operands.iter().all(infers_origin))
}

/// The pin's rejection for a bare struct-parameter reference in a member
/// origin clause.
pub(in crate::checker) fn unqualified_struct_binder(name: &str) -> TypeError {
    TypeError::Unsupported(format!(
        "unqualified access to struct parameter '{name}'; use 'Self.{name}' instead"
    ))
}

/// Whether `param` is one argument a call passes by position or name, rather
/// than a collector or the named result.
pub(in crate::checker) fn is_regular_argument(param: &FnParam) -> bool {
    param.kind == mojito_ast::ast::ParamKind::Regular && !param.is_named_result()
}

/// The implicit origin a signature gives an argument it does not declare
/// `ref`, as upstream's `hasImplicitOrigin` decides it.
#[derive(Debug, Clone)]
pub(in crate::checker) struct ImplicitOrigin {
    /// Its position among the signature's implicit origins.
    index: u32,
    /// Whether a `!lit.ref` over it is mutable: every convention's but
    /// `read`'s.
    mutability: Mutability,
    /// Whether the argument is typed over it: every one but a
    /// register-passable `read` one whose destructor runs code, which is
    /// typed by its value.
    typed: bool,
}

impl ImplicitOrigin {
    /// The origin itself, of the signature that declares it.
    const fn origin(&self) -> Origin {
        Origin::Implicit {
            depth: 0,
            index: self.index,
        }
    }
}

/// The implicit origin of each argument of a signature that has one.
#[derive(Debug, Default)]
pub(in crate::checker) struct ImplicitOrigins {
    receiver: Option<ImplicitOrigin>,
    regular: Vec<Option<ImplicitOrigin>>,
    /// How many the signature declares, its collectors' among them.
    count: u32,
}

impl Checker<'_> {
    /// The implicit origins of a signature taking `receiver`, then each of
    /// `regular`, with its positional collector before the `collector`-th,
    /// each argument its convention and declared type.
    pub(in crate::checker) fn implicit_origins(
        &self,
        receiver: Option<(Option<ArgConvention>, AstType)>,
        regular: impl IntoIterator<Item = (Option<ArgConvention>, AstType)>,
        collector: Option<usize>,
    ) -> ImplicitOrigins {
        let mut next = 0;
        let mut declare = |(convention, ty): (Option<ArgConvention>, AstType)| {
            let (mutability, typed) = match convention {
                Some(ArgConvention::Mut) => (Mutability::Mutable, true),
                Some(ArgConvention::Var | ArgConvention::Deinit) if self.memory_only(ty) => {
                    (Mutability::Mutable, true)
                }
                None | Some(ArgConvention::Imm) if !self.borrowed_in_register(ty) => {
                    (Mutability::Immutable, self.memory_only(ty))
                }
                _ => return None,
            };
            let index = next;
            next += 1;
            Some(ImplicitOrigin {
                index,
                mutability,
                typed,
            })
        };
        let receiver = receiver.and_then(&mut declare);
        let regular = regular
            .into_iter()
            .enumerate()
            .map(|(position, argument)| {
                if collector == Some(position) {
                    // A collector takes its pack's address.
                    declare((Some(ArgConvention::Mut), argument.1));
                }
                declare(argument)
            })
            .collect();
        ImplicitOrigins {
            receiver,
            regular,
            count: next,
        }
    }
}

impl ImplicitOrigins {
    /// These, with one more for each argument `bare` says is a bare `ref`,
    /// after every other: a function type's names no binder, so its origin
    /// and its mutability are what each call lends.
    pub(in crate::checker) fn with_bare_references(
        mut self,
        bare: impl IntoIterator<Item = bool>,
    ) -> Self {
        for (origin, bare) in self.regular.iter_mut().zip(bare) {
            if bare {
                *origin = Some(ImplicitOrigin {
                    index: self.count,
                    mutability: Mutability::unsolved(),
                    typed: true,
                });
                self.count += 1;
            }
        }
        self
    }
}

impl ImplicitOrigins {
    /// The `!lit.ref` types of the method `sig` where its implicit origins
    /// are these: which arguments pass by address may differ from where it
    /// was declared, so each implicit origin its types name is renumbered to
    /// the same argument's here.
    pub(in crate::checker) fn redeclared(
        &self,
        seam: &Seam<'_>,
        sig: &MethodSig,
        self_ty: &Ty,
    ) -> Result<ReferenceTypes, TypeError> {
        let declared = sig.references(seam)?;
        let receiver = sig.has_self.then_some(CalleeArgument::Receiver);
        let own = |argument: CalleeArgument| match argument {
            CalleeArgument::Receiver => self.receiver.as_ref(),
            CalleeArgument::Regular(at) => self.regular.get(at)?.as_ref(),
        };
        let value = |argument: CalleeArgument| match argument {
            CalleeArgument::Receiver => self_ty,
            CalleeArgument::Regular(at) => sig.value_ty(at),
        };
        let renumbered = |reference: &RefTy| {
            let missing = std::cell::Cell::new(None);
            let origin = reference.origin.map_implicit(&|index| {
                let Some(owner) = declared.owner(index) else {
                    return index;
                };
                own(owner).map_or_else(
                    || {
                        missing.set(Some(owner));
                        index
                    },
                    |origin| origin.index,
                )
            });
            missing.get().map_or_else(
                || {
                    Ok(RefTy {
                        origin,
                        ..reference.clone()
                    })
                },
                |owner| {
                    Err(TypeError::NoMemoryOrigin {
                        ty: value(owner).to_string(),
                        context: "origin specifier".into(),
                    })
                },
            )
        };
        let argument = |argument: CalleeArgument| {
            let clause = match argument {
                CalleeArgument::Receiver => sig.receiver_clause(),
                CalleeArgument::Regular(at) => sig.ref_clause(at),
            };
            clause.map_or_else(
                || {
                    Ok(own(argument).filter(|origin| origin.typed).map(|origin| {
                        let referent = match argument {
                            CalleeArgument::Receiver => Ty::self_type(),
                            CalleeArgument::Regular(at) => sig.value_ty(at).clone(),
                        };
                        RefTy::implicit(referent, origin.index, origin.mutability.clone())
                    }))
                },
                |reference| renumbered(reference).map(Some),
            )
        };
        Ok(ReferenceTypes {
            arguments: (receiver.into_iter())
                .chain((0..sig.arguments.len()).map(CalleeArgument::Regular))
                .map(argument)
                .collect::<Result<_, _>>()?,
            result: sig.ref_result().map(renumbered).transpose()?,
            implicit_origins: self.count,
        })
    }
}

/// The `!lit.ref` types a signature gives its arguments and its result.
#[derive(Debug)]
pub(in crate::checker) struct ReferenceTypes {
    /// The receiver's first when the signature takes one, then each regular
    /// argument's, `None` for one typed by its value.
    pub arguments: Vec<Option<RefTy>>,
    /// The `ref` result's; `None` for a result returned as its value.
    pub result: Option<RefTy>,
    /// How many implicit origins the signature declares.
    pub implicit_origins: u32,
}

impl ReferenceTypes {
    /// The declared type of each argument of the value types `referents`, a
    /// receiver's first when the signature takes one.
    pub(in crate::checker) fn declared_arguments(
        &self,
        referents: impl IntoIterator<Item = Ty>,
    ) -> Vec<Ty> {
        referents
            .into_iter()
            .zip(&self.arguments)
            .map(|(ty, reference)| reference.clone().map_or(ty, Ty::lit_ref))
            .collect()
    }
}

fn infers_origin(operand: &Expr) -> bool {
    operand.identifier() == Some("_")
}

/// The union of `origins`, as mutable as the `and` of them, upstream's
/// `OriginUnionAttr::get`.
fn joined_origins(origins: Vec<(Origin, Mutability)>) -> Result<(Origin, Mutability), TypeError> {
    let (origins, mutabilities): (Vec<_>, Vec<_>) = origins.into_iter().unzip();
    let origin = Origin::union(origins);
    let mutability = mutabilities
        .into_iter()
        .map(Some)
        .reduce(|union, member| union?.and(&member?))
        .flatten()
        .ok_or_else(|| {
            TypeError::InvariantViolation(format!(
                "a 'ref' clause's origin {origin:?} decides no mutability"
            ))
        })?;
    Ok((origin, mutability))
}

/// The capability `o.unsafe_mut_cast[destination]()` pins a `ref` clause
/// to: a `Bool` literal's, or the `Bool` binder of `decls` the destination
/// names (`m`, `Self.mut`).
fn cast_mutability(
    destination: &mojito_ast::ast::ParamArg,
    decls: &[ParamDecl],
) -> Result<Mutability, TypeError> {
    use mojito_ast::ast::ParamArg;
    let name = match destination {
        ParamArg::Value(Expr {
            kind: ExprKind::Bool(mutable),
            ..
        }) => return Ok(Mutability::of(*mutable)),
        ParamArg::Value(Expr {
            kind: ExprKind::Identifier(name),
            ..
        }) => Some(name.as_str()),
        ParamArg::Value(Expr {
            kind: ExprKind::Member { object, field },
            ..
        }) if matches!(&object.kind, ExprKind::Identifier(name) if name == "Self") => {
            Some(field.as_str())
        }
        _ => None,
    };
    name.and_then(|name| {
        decls
            .iter()
            .find(|decl| matches!(decl, ParamDecl::Value { .. }) && decl.name() == name)
    })
    .map(|decl| Mutability::param(decl.binder()))
    .ok_or_else(|| {
        TypeError::Unsupported(
            "an 'unsafe_mut_cast' in a reference origin clause whose mutability is neither \
             a Bool literal nor a Bool binder in scope"
                .to_string(),
        )
    })
}
