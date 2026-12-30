//! `ref [...]` clauses: the one lowering of a clause to the `!lit.ref` type
//! it spells, as upstream's `processRefOriginSpecifier` does it.
//!
//! Each operand is an origin from the start. A clause reads the arguments
//! declared before it, each at the origin its own type is over, so nothing
//! here names an argument by its position.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::{DeclaredParam, OriginSpec};
use mojito_dialect::kgen::param::PayloadBinder;
use mojito_dialect::kgen::param::boolean::mutability_read;
use mojito_dialect::kgen::param::order::same_origin;
use mojito_dialect::lit::origin::{
    PayloadIndex, PayloadSeg, PayloadTag, has_parametric_interior, implicit_origin, mut_cast,
    place_owner, reprojected, root_and_path, substitute_implicit, union, union_operands,
};
use mojito_dialect::types::PayloadAddressSpace;

/// The `ref` clauses a declaration or a function type spells.
#[derive(Clone, Copy)]
pub(in crate::checker) struct SignatureClauses<'s> {
    /// The receiver's.
    pub receiver: Option<&'s OriginSpec>,
    /// Each parameter but the receiver, with its own.
    pub params: &'s [FnParam],
    pub result: Option<&'s OriginSpec>,
    /// The parameters the clauses read: any enclosing struct's, then the
    /// signature's own.
    pub declared: &'s TableParams,
    /// How many of `declared` are the enclosing struct's.
    pub struct_params: usize,
}

/// The types of the values a signature passes, which its `!lit.ref` types
/// refer to.
pub(in crate::checker) struct ReferentTypes<'s> {
    /// The receiver's convention and type, when the signature takes one.
    pub receiver: Option<(Option<ArgConvention>, AstType)>,
    /// Each regular argument's.
    pub regular: &'s [AstType],
    pub result: AstType,
}

/// What a clause can name: the signature's parameters, and each argument
/// declared before it.
pub(in crate::checker) struct ClauseScope<'s> {
    declared: &'s TableParams,
    struct_params: usize,
    arguments: Vec<ScopedArgument<'s>>,
    /// The `read` heterogeneous collector, whose origin a clause names
    /// `args.origin` ([`pack_collector`]), and the parameter declared for it.
    /// `None` too where the signature declares none, as a function type's.
    collector: Option<(&'s str, OriginKey)>,
    /// Whether a name that is no argument is looked up in the scopes around
    /// the signature.
    encloses: bool,
}

/// An argument a clause can name.
struct ScopedArgument<'s> {
    name: &'s str,
    ty: AstType,
    /// The origin its type is over and how mutable that origin is. `None`
    /// for one with no memory to borrow.
    origin: Option<(OriginKey, OriginMutSlot)>,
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
            declared: clauses.declared,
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
                self.argument_clause(argument, AstType::none(self.ctx), &scope)?;
                continue;
            }
            let (ty, implicit) = regular.next().ok_or_else(|| {
                TypeError::InvariantViolation(format!("argument '{}' has no type", param.name))
            })?;
            arguments.push(self.declare_argument(&mut scope, argument, *ty, implicit.as_ref())?);
        }
        let declared = clauses.declared.generator(self.ctx);
        let declared = DeclaredParams::new(self.ctx, &declared);
        scope.collector = pack_collector(clauses.params)
            .map(|name| (name, declared.collector_origin(self.ctx, name)))
            .filter(|(_, origin)| !self.is_unbound(*origin));
        let result = clauses
            .result
            .map(|clause| {
                let result = self.lower_ref_clause(clause, referents.result, &scope)?;
                if self.is_unbound(result.origin.uncast(self.ctx)) {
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
    /// operands joined, [`OriginPayload::Unbound`] where it leaves the origin to be
    /// inferred (`_`, or an address space alone), and the address space it
    /// names. It is as mutable as its origin, a union as the `and` of its
    /// members.
    pub(in crate::checker) fn lower_ref_clause(
        &self,
        spec: &[Expr],
        referent: AstType,
        scope: &ClauseScope<'_>,
    ) -> Result<RefType, TypeError> {
        let (operands, address_space) = split_ref_clause(self.ctx, spec, scope.declared, self)?;
        let joined = operands
            .iter()
            .filter(|operand| !infers_origin(operand))
            .map(|operand| self.clause_operand(operand, scope))
            .collect::<Result<Vec<_>, _>>()?;
        let (origin, mutability) = if joined.is_empty() {
            (self.unbound_origin(), OriginMutSlot::unsolved(self.ctx))
        } else {
            self.joined_origins(joined)?
        };
        Ok(RefType {
            referent: referent.0,
            origin: mut_cast(self.ctx, origin, mutability),
            address_space,
        })
    }

    /// The type of `argument`, its name, convention, and clause, whose value
    /// is of type `ty`, declared in `scope` for the clauses after it.
    fn declare_argument<'s>(
        &self,
        scope: &mut ClauseScope<'s>,
        argument: (&'s str, Option<ArgConvention>, Option<&'s OriginSpec>),
        ty: AstType,
        implicit: Option<&ImplicitOrigin>,
    ) -> Result<Option<RefType>, TypeError> {
        let clause = self.argument_clause(argument, ty, scope)?;
        let own = implicit
            .filter(|origin| origin.typed)
            .map(|origin| origin.reference(self.ctx, ty));
        let reference = match (clause, own) {
            // A function type's bare `ref` is over an implicit origin too.
            (Some(clause), Some(own)) => Some(RefType {
                address_space: clause.address_space,
                ..own
            }),
            (clause, own) => clause.or(own),
        };
        scope.arguments.push(ScopedArgument {
            name: argument.0,
            ty,
            origin: (reference.as_ref())
                .map(|reference| &reference.origin)
                .and_then(|typed| Some((typed.uncast(self.ctx), typed.mutability(self.ctx)?)))
                .or_else(|| {
                    implicit.map(|origin| (origin.origin(self.ctx), origin.mutability.clone()))
                }),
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
        referent: AstType,
        scope: &ClauseScope<'_>,
    ) -> Result<Option<RefType>, TypeError> {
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
        if has_parametric_interior(self.ctx, reference.origin.uncast(self.ctx)) {
            return Err(TypeError::ParametricInteriorTag);
        }
        Ok(Some(reference))
    }

    /// The origin one operand of a clause names, and how mutable it is.
    fn clause_operand(
        &self,
        operand: &Expr,
        scope: &ClauseScope<'_>,
    ) -> Result<(OriginKey, OriginMutSlot), TypeError> {
        // A mutability cast names the storage of the origin it casts.
        if let Some(conversion) = self.conversion(operand) {
            let (cast, mutable) = conversion?;
            let (origin, _) = self.clause_operand(cast, scope)?;
            return Ok((origin, OriginMutSlot::Known(mutable)));
        }
        if let Some((cast, destination)) = origin_mut_cast_syntax(operand) {
            let mutability = self.cast_mutability(destination, scope.declared)?;
            let (origin, _) = self.clause_operand(cast, scope)?;
            return Ok((origin, mutability));
        }
        if let Some(OriginProjection { base, kind }) = self.projection(operand) {
            let segment = scope.projection_segment(self.ctx, kind)?;
            let (base, mutability) = self.clause_operand(base, scope)?;
            return Ok((reprojected(self.ctx, base, &[segment]), mutability));
        }
        if let Some(application) = self.application(operand) {
            let (base, mutability) = self.clause_operand(application.operand, scope)?;
            return Ok((reprojected(self.ctx, base, &application.path), mutability));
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
            return self.joined_origins(places);
        }
        let shadowed = operand
            .identifier()
            .is_some_and(|name| scope.argument(name).is_some());
        if !shadowed {
            if let Some(origin) = scope.binder(self.ctx, operand)? {
                let mutability = self
                    .clause_origin_mutability(origin, scope)
                    .unwrap_or_else(|| OriginMutSlot::unsolved(self.ctx));
                return Ok((origin, mutability));
            }
            if let Some((_, origin)) =
                (scope.collector).filter(|(collector, _)| names_pack_origin(operand, collector))
            {
                // A `read` collector's origin is `Origin[mut=False]`.
                return Ok((origin, OriginMutSlot::Known(false)));
            }
            if let Some((origin, mutable)) = self.value(operand) {
                return Ok((origin, OriginMutSlot::Known(mutable)));
            }
        }
        if let Some(delegated) = self.delegated_call_origin(operand, scope)? {
            return Ok(delegated);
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
    ) -> Result<(OriginKey, OriginMutSlot), TypeError> {
        let (root, path) = place_path(place).ok_or_else(|| {
            TypeError::Unsupported("origin_of requires parameter places".to_string())
        })?;
        let (origin, mutability) = if let Some(argument) = scope.argument(root) {
            argument.origin(self.printer())?
        } else if root == "self" && scope.encloses {
            // A function type takes no receiver, so its clause's `self` is
            // the enclosing method's.
            let origin = self.receiver_symbol();
            let mutability = origin
                .solved_mutability(self.ctx)
                .ok_or_else(|| TypeError::UndefinedVariable(root.to_string()))?;
            (origin, mutability)
        } else if scope.encloses && self.lookup_owner(root).is_some() {
            let origin = self.reference_actual(place)?.origin;
            let mutability =
                (origin.mutability(self.ctx)).unwrap_or_else(|| OriginMutSlot::unsolved(self.ctx));
            return Ok((origin.uncast(self.ctx), mutability));
        } else {
            return Err(TypeError::UndefinedVariable(root.to_string()));
        };
        let path: Vec<PayloadSeg> = path
            .into_iter()
            .map(|segment| match segment {
                PlaceSeg::Field(name) => PayloadSeg::Field(name),
                PlaceSeg::Index => PayloadSeg::AnyIndex,
            })
            .collect();
        Ok((reprojected(self.ctx, origin, &path), mutability))
    }

    /// The mutability `origin` has where a clause names it: a parameter's
    /// `mut=`, an argument's origin's, a projection's base's, the `and` of a
    /// union's members', else the one the origin's type holds.
    pub(super) fn clause_origin_mutability(
        &self,
        origin: OriginKey,
        scope: &ClauseScope<'_>,
    ) -> Option<OriginMutSlot> {
        let (base, path) = root_and_path(self.ctx, origin);
        if !path.is_empty() && place_owner(self.ctx, base).is_none() {
            return self.clause_origin_mutability(base, scope);
        }
        let bound = || origin.solved_mutability(self.ctx);
        match origin.get(self.ctx) {
            OriginPayload::Binder(id) => {
                let declared = scope.declared.generator(self.ctx);
                (DeclaredParams::new(self.ctx, &declared).declaring(&id.param_id()))
                    .and_then(|param| param.declared_mutability(self.ctx))
                    .or_else(bound)
            }
            OriginPayload::Implicit { .. } => (scope.arguments.iter())
                .filter_map(|argument| argument.origin.as_ref())
                .find(|(named, _)| same_origin(self.ctx, *named, origin))
                .map(|(_, mutability)| mutability.clone()),
            OriginPayload::Union(members) => {
                let mut members = (union_operands(self.ctx, origin, members).into_iter())
                    .map(|member| self.clause_origin_mutability(member, scope));
                let first = members.next()??;
                members.try_fold(first, |union, member| union.and(self.ctx, &member?))
            }
            _ => bound(),
        }
    }

    /// The union of `origins`, as mutable as the `and` of them, upstream's
    /// `OriginUnionAttr::get`.
    fn joined_origins(
        &self,
        origins: Vec<(OriginKey, OriginMutSlot)>,
    ) -> Result<(OriginKey, OriginMutSlot), TypeError> {
        let (origins, mutabilities): (Vec<_>, Vec<_>) = origins.into_iter().unzip();
        let origin = union(self.ctx, origins);
        let mutability = mutabilities
            .into_iter()
            .map(Some)
            .reduce(|union, member| union?.and(self.ctx, &member?))
            .flatten()
            .ok_or_else(|| {
                TypeError::InvariantViolation(format!(
                    "a 'ref' clause's origin '{}' decides no mutability",
                    self.printed_origin_key(origin)
                ))
            })?;
        Ok((origin, mutability))
    }

    /// The capability `o.unsafe_mut_cast[destination]()` pins a `ref` clause
    /// to: a `Bool` literal's, or the `Bool` binder of `declared` the destination
    /// names (`m`, `Self.mut`).
    fn cast_mutability(
        &self,
        destination: &mojito_ast::ast::ParamArg,
        declared: &TableParams,
    ) -> Result<OriginMutSlot, TypeError> {
        use mojito_ast::ast::ParamArg;
        let name = match destination {
            ParamArg::Value(Expr {
                kind: ExprKind::Bool(mutable),
                ..
            }) => return Ok(OriginMutSlot::Known(*mutable)),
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
        let declared = declared.generator(self.ctx);
        name.and_then(|name| {
            (DeclaredParams::new(self.ctx, &declared).params().iter())
                .find(|param| param.is_value() && param.pog.name == name)
                .map(mojito_dialect::kgen::declared_params::DeclaredParam::reference)
        })
        .map(|binder| {
            let read = mutability_read(self.ctx, &PayloadBinder::from_ref(&binder));
            OriginMutSlot::Expr(read)
        })
        .ok_or_else(|| {
            TypeError::Unsupported(
                "an 'unsafe_mut_cast' in a reference origin clause whose mutability is neither \
                 a Bool literal nor a Bool binder in scope"
                    .to_string(),
            )
        })
    }
}

impl<'s> ClauseScope<'s> {
    /// The scope of a view result's origin slot over `clauses`, each argument
    /// at its [`argument_slot`], whether or not it is passed by address, as
    /// mutable as `mutability` says its convention makes it.
    pub(super) fn of_view_result(
        ctx: &Context,
        clauses: &SignatureClauses<'s>,
        mutability: &dyn Fn(Option<ArgConvention>) -> OriginMutSlot,
        receiver: Option<ArgConvention>,
    ) -> Self {
        let argument = |argument, name, convention| {
            let mutability = mutability(convention);
            ScopedArgument {
                name,
                ty: AstType::none(ctx),
                origin: Some((argument_slot(ctx, argument, mutability.clone()), mutability)),
            }
        };
        let regular = (clauses.params.iter()).filter(|param| is_regular_argument(param));
        Self {
            declared: clauses.declared,
            struct_params: clauses.struct_params,
            arguments: std::iter::once(argument(CalleeArgument::Receiver, "self", receiver))
                .chain(regular.enumerate().map(|(at, param)| {
                    argument(CalleeArgument::Regular(at), &param.name, param.convention)
                }))
                .collect(),
            collector: None,
            encloses: false,
        }
    }

    /// The parameters the clauses read.
    pub(super) const fn declared(&self) -> &'s TableParams {
        self.declared
    }

    /// The type and the origin of the argument `name`; `None` for a name
    /// that is no argument declared so far.
    pub(super) fn argument_at(
        &self,
        printer: PrinterContext<'_>,
        name: &str,
    ) -> Option<Result<(AstType, OriginKey, OriginMutSlot), TypeError>> {
        self.argument(name).map(|argument| {
            let (origin, mutability) = argument.origin(printer)?;
            Ok((argument.ty, origin, mutability))
        })
    }

    fn argument(&self, name: &str) -> Option<&ScopedArgument<'s>> {
        (self.arguments.iter()).find(|argument| argument.name == name)
    }

    /// The origin parameter `operand` names, bare (`o`) or, for the
    /// enclosing struct's, qualified (`Self.o`), as the pin requires there.
    fn binder(&self, ctx: &Context, operand: &Expr) -> Result<Option<OriginKey>, TypeError> {
        let Some((position, binder)) =
            origin_binder_name(operand).and_then(|name| origin_named(ctx, self.declared, name))
        else {
            return Ok(None);
        };
        self.reject_unqualified(operand, position)?;
        Ok(Some(binder))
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
    fn projection_segment(
        &self,
        ctx: &Context,
        kind: ProjectionKind<'_>,
    ) -> Result<PayloadSeg, TypeError> {
        match kind {
            ProjectionKind::Interior(tag) => match &tag.kind {
                ExprKind::Str(text) => Ok(PayloadTag::Known(text.clone())),
                _ => self
                    .value_parameter(ctx, tag, AstType::is_string_literal)?
                    .map(PayloadTag::Expr)
                    .ok_or_else(|| {
                        TypeError::Unsupported(
                            "an interior origin's tag must be a string literal or a \
                             'StringLiteral' parameter"
                                .to_string(),
                        )
                    }),
            }
            .map(PayloadSeg::Interior),
            ProjectionKind::Element(index) => match &index.kind {
                ExprKind::Int(literal) => {
                    literal.to_i64().map(PayloadIndex::Known).ok_or_else(|| {
                        TypeError::Unsupported("an element index out of 'Int' range".into())
                    })
                }
                _ => self
                    .value_parameter(ctx, index, AstType::is_int)?
                    .map(PayloadIndex::Expr)
                    .ok_or_else(|| {
                        TypeError::Unsupported(
                            "an element origin's index must be an integer literal or an 'Int' \
                             parameter"
                                .to_string(),
                        )
                    }),
            }
            .map(PayloadSeg::Element),
            ProjectionKind::Subtree => Ok(PayloadSeg::Subtree),
        }
    }

    /// The reference to the value parameter `operand` names, of a type
    /// `admits` accepts; `None` for an expression that names no parameter.
    fn value_parameter(
        &self,
        ctx: &Context,
        operand: &Expr,
        admits: impl Fn(AstType, &Context) -> bool,
    ) -> Result<Option<ParamKey>, TypeError> {
        let Some(name) = origin_binder_name(operand) else {
            return Ok(None);
        };
        let declared = self.declared.generator(ctx);
        let declared = DeclaredParams::new(ctx, &declared);
        // A pack's hidden list binder is no parameter the struct spells.
        let (position, param) = (declared.params().iter().enumerate())
            .find(|(_, param)| {
                param.is_value()
                    && !param.is_pack_list()
                    && param.pog.name == name
                    && admits(AstType(param.value_type(ctx)), ctx)
            })
            .ok_or_else(|| TypeError::UndefinedVariable(name.to_string()))?;
        self.reject_unqualified(operand, position)?;
        Ok(Some(param.own_read(ctx)))
    }
}

impl ScopedArgument<'_> {
    /// The origin a clause naming this argument names.
    fn origin(&self, printer: PrinterContext<'_>) -> Result<(OriginKey, OriginMutSlot), TypeError> {
        self.origin
            .clone()
            .ok_or_else(|| no_memory_origin(printer, self.ty))
    }
}

/// Whether the clause `spec` leaves its origin to be inferred: it names none,
/// or `_`.
pub(in crate::checker) fn clause_infers_origin(
    ctx: &Context,
    spec: Option<&OriginSpec>,
    declared: &TableParams,
) -> bool {
    clause_origins(ctx, spec.map(Vec::as_slice), declared)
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
    mutability: OriginMutSlot,
    /// Whether the argument is typed over it: every one but a
    /// register-passable `read` one whose destructor runs code, which is
    /// typed by its value.
    typed: bool,
}

impl ImplicitOrigin {
    /// The origin itself, of the signature that declares it.
    fn origin(&self, ctx: &Context) -> OriginKey {
        implicit_origin(ctx, 0, self.index, self.mutability.clone())
    }

    /// The `!lit.ref<referent, *[0,index]>` of an argument taken by address
    /// over it, as upstream's `makeImplicitRefTypeForArg` makes it.
    fn reference(&self, ctx: &Context, referent: AstType) -> RefType {
        RefType {
            referent: referent.0,
            origin: mut_cast(ctx, self.origin(ctx), self.mutability.clone()),
            address_space: PayloadAddressSpace::Known(0),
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
                Some(ArgConvention::Mut) => (OriginMutSlot::Known(true), true),
                Some(ArgConvention::Var | ArgConvention::Deinit) if self.memory_only(ty) => {
                    (OriginMutSlot::Known(true), true)
                }
                None | Some(ArgConvention::Imm) if !self.borrowed_in_register(ty) => {
                    (OriginMutSlot::Known(false), self.memory_only(ty))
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
        ctx: &Context,
        bare: impl IntoIterator<Item = bool>,
    ) -> Self {
        for (origin, bare) in self.regular.iter_mut().zip(bare) {
            if bare {
                *origin = Some(ImplicitOrigin {
                    index: self.count,
                    mutability: OriginMutSlot::unsolved(ctx),
                    typed: true,
                });
                self.count += 1;
            }
        }
        self
    }

    /// The origin each argument is stored at, the receiver's first when the
    /// signature takes one, each typed by its entry of `references`: its
    /// `ref` type's, else its own, which one typed by its value has too.
    /// `None` for an argument held in a register.
    pub(in crate::checker) fn storage<'r>(
        &self,
        ctx: &Context,
        receiver: bool,
        references: impl IntoIterator<Item = Option<&'r RefType>>,
    ) -> Vec<Option<OriginKey>> {
        (receiver.then_some(&self.receiver).into_iter())
            .chain(&self.regular)
            .zip(references)
            .map(|(own, reference)| {
                (reference.map(|reference| reference.origin.uncast(ctx)))
                    .or_else(|| own.as_ref().map(|own| own.origin(ctx)))
            })
            .collect()
    }
}

impl ImplicitOrigins {
    /// The `!lit.ref` types of the method `sig` where its implicit origins
    /// are these: which arguments pass by address may differ from where it
    /// was declared, so each implicit origin its types name is renumbered to
    /// the same argument's here.
    pub(in crate::checker) fn redeclared(
        &self,
        (ctx, printer): (&Context, PrinterContext<'_>),
        sig: &MethodSig,
        self_ty: AstType,
    ) -> Result<ReferenceTypes, TypeError> {
        let declared = sig.references(ctx);
        let receiver = sig.has_self.then_some(CalleeArgument::Receiver);
        let own = |argument: CalleeArgument| match argument {
            CalleeArgument::Receiver => self.receiver.as_ref(),
            CalleeArgument::Regular(at) => self.regular.get(at)?.as_ref(),
        };
        let value = |argument: CalleeArgument| match argument {
            CalleeArgument::Receiver => self_ty,
            CalleeArgument::Regular(at) => sig.value_ty(ctx, at),
        };
        let renumbered = |reference: RefType| {
            let missing = std::cell::Cell::new(None);
            let origin = substitute_implicit(ctx, reference.origin.uncast(ctx), &|index| {
                let owner = declared.owner(index)?;
                let here = own(owner);
                if here.is_none() {
                    missing.set(Some(owner));
                }
                here.map(|origin| origin.origin(ctx))
            });
            match missing.get() {
                None => Ok(at_origin(ctx, reference, origin)),
                Some(owner) => Err(no_memory_origin(printer, value(owner))),
            }
        };
        let argument = |argument: CalleeArgument| {
            let clause = match argument {
                CalleeArgument::Receiver => sig.receiver_clause().cloned(),
                CalleeArgument::Regular(at) => sig.ref_clause(ctx, at),
            };
            clause.map_or_else(
                || {
                    Ok(own(argument).filter(|origin| origin.typed).map(|origin| {
                        let referent = match argument {
                            CalleeArgument::Receiver => AstType::self_type(ctx),
                            CalleeArgument::Regular(at) => sig.value_ty(ctx, at),
                        };
                        origin.reference(ctx, referent)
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
            result: sig.ref_result(ctx).map(renumbered).transpose()?,
            implicit_origins: self.count,
        })
    }
}

/// The `!lit.ref` types a signature gives its arguments and its result.
#[derive(Debug)]
pub(in crate::checker) struct ReferenceTypes {
    /// The receiver's first when the signature takes one, then each regular
    /// argument's, `None` for one typed by its value.
    pub arguments: Vec<Option<RefType>>,
    /// The `ref` result's; `None` for a result returned as its value.
    pub result: Option<RefType>,
    /// How many implicit origins the signature declares.
    pub implicit_origins: u32,
}

impl ReferenceTypes {
    /// The declared type of each argument of the value types `referents`, a
    /// receiver's first when the signature takes one.
    pub(in crate::checker) fn declared_arguments(
        &self,
        ctx: &Context,
        referents: impl IntoIterator<Item = AstType>,
    ) -> Vec<AstType> {
        referents
            .into_iter()
            .zip(&self.arguments)
            .map(|(ty, reference)| {
                (reference.as_ref()).map_or(ty, |reference| AstType(reference.handle(ctx)))
            })
            .collect()
    }
}

fn infers_origin(operand: &Expr) -> bool {
    operand.identifier() == Some("_")
}

/// The error of a clause that names an argument of type `ty`, which has no
/// memory to borrow.
fn no_memory_origin(printer: PrinterContext<'_>, ty: AstType) -> TypeError {
    TypeError::NoMemoryOrigin {
        ty: ty.display(printer).to_string(),
        context: "origin specifier".into(),
    }
}
