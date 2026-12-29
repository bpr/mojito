//! Trait support: method-requirement satisfaction, associated-requirement
//! merging.

use super::overload_support::explicit_parameter_names;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_checked::ast_type::AstType;
use mojito_dialect::kgen::param::generator::same_signature as declares_same_signature;
use mojito_types::param_expr::fold::comparison_holds;
use mojito_types::types::FuncTy;

/// Compose inherited associated-member requirements, as upstream merges
/// two traits' declarations of one member. Unparameterized type-valued
/// members denote one associated type, so refinement accumulates their
/// bounds instead of treating stronger composition as an ambiguity. Every
/// other requirement has a type of its own (a value's type, or a
/// parameterized member's `__generator_type`) that the other declaration
/// must restate exactly, parameter names included; anything else is
/// upstream's "invalid redefinition".
pub(super) fn merge_associated_requirement(
    checker: &Checker<'_>,
    existing: &mut CtMemberReq,
    incoming: &CtMemberReq,
    member: &str,
) -> Result<(), TypeError> {
    let agrees = match (&mut *existing, incoming) {
        (
            CtMemberReq::Type { bounds, params },
            CtMemberReq::Type {
                bounds: more,
                params: more_params,
            },
        ) if params.is_empty() && more_params.is_empty() => {
            for bound in more {
                if !bounds.contains(bound) {
                    bounds.push(bound.clone());
                }
            }
            true
        }
        (CtMemberReq::Value(ty), CtMemberReq::Value(more)) => {
            same_requirement_type(checker.ctx, ty.handle(), more.handle())
        }
        (CtMemberReq::Type { .. }, CtMemberReq::Type { .. }) => *existing == *incoming,
        _ => false,
    };
    if agrees {
        return Ok(());
    }
    Err(TypeError::InvalidRedefinition {
        name: member.to_string(),
        found: requirement_type(checker, existing),
        expected: requirement_type(checker, incoming),
    })
}

/// `constraint` over the binders `from_owner` owns restated over `to`'s,
/// slot by slot, as a conformer's member restates a requirement's clause
/// over its own parameters, names aside.
pub(super) fn rebind_slots(
    constraint: &GenericConstraint,
    from_owner: &str,
    to: &[ParamDecl],
) -> GenericConstraint {
    let context = ParamContext::shared();
    let mut renamed = mojito_types::param_expr::ParamBindings::new();
    for target in to {
        renamed.bind(
            ParamId::new(from_owner, target.id().slot),
            context.decl_ref(target.id().clone(), target.name(), target.binder_meta()),
        );
    }
    let binder = |reference: &ParamRef| match to
        .iter()
        .find(|target| target.id().slot == reference.id.slot)
    {
        Some(target) if *reference.id.owner == *from_owner => ParamRef {
            id: target.id().clone(),
            name: target.name().into(),
        },
        _ => reference.clone(),
    };
    let operand = |operand: &ConstraintOperand| match operand {
        ConstraintOperand::Expr(expr) => ConstraintOperand::Expr(
            context
                .replace(expr, &renamed)
                .unwrap_or_else(|_| expr.clone()),
        ),
        other => other.clone(),
    };
    constraint.map(&binder, &operand)
}

/// A generator's result type `result`, stated over the binders `from`,
/// restated over `to` slot by slot, as two generator types compare with
/// their binder lists aligned by position (`comptime get[n: Int]:
/// SIMD[DType.int32, n]` in a trait and in its conformer). A result that
/// does not restate keeps its own binders.
pub(super) fn rebind_generator_result(result: &Ty, from: &[ParamDecl], to: &[ParamDecl]) -> Ty {
    let context = ParamContext::shared();
    let mut renamed = mojito_types::param_expr::ParamBindings::new();
    for (source, target) in from.iter().zip(to) {
        renamed.bind(
            source.id().clone(),
            context.decl_ref(target.id().clone(), target.name(), target.binder_meta()),
        );
    }
    mojito_types::types::replace_parameters(&context, result, &renamed, 0)
        .unwrap_or_else(|_| result.clone())
}

/// Whether two compile-time arguments are equal: values as the one folder
/// compares them, and a value it does not compare (a tuple, a frozen struct)
/// structurally.
pub(super) fn ty_args_equal(left: &TyArg, right: &TyArg) -> bool {
    match (left.as_value(), right.as_value()) {
        (Some(left), Some(right)) => {
            comparison_holds(InfixOp::Eq, left, right).unwrap_or(left == right)
        }
        _ => left == right,
    }
}

/// Whether resolved signatures `a` and `b` are one member of a struct's
/// overload set: the same parameter shape with every binder compared by
/// its position, not its spelling, a `Some[Trait]` parameter's among them
/// ([`Checker::param_tys`]), so a conformer's `[W: Writer](mut writer: W)`
/// provides a default's `(mut writer: Some[Writer])`. This is how an
/// inherited default's stub is filtered against the struct's own members.
pub(super) fn same_resolved_shape(ctx: &Context, a: &MethodSig, b: &MethodSig) -> bool {
    let taken = |sig: &MethodSig| SignatureTypes {
        result: None,
        error: None,
        ..sig.signature_types(ctx)
    };
    let keyword_names = |sig: &MethodSig| match sig.keyword_only {
        Some(index) => sig.names[index..].to_vec(),
        None => Vec::new(),
    };
    method_arity_range(a) == method_arity_range(b)
        && keyword_names(a) == keyword_names(b)
        && same_signature(ctx, (a, &taken(a)), (b, &taken(b)))
}

pub(super) fn same_method_shape(a: &MethodSig, b: &MethodSig) -> bool {
    // Keyword-only parameter NAMES are part of overload identity: two
    // signatures with identical types may still be distinct overloads when
    // their keyword-only selectors differ (`s[byte=i]` vs `s[codepoint=i]`).
    let keyword_names = |sig: &MethodSig| match sig.keyword_only {
        Some(index) => sig.names[index..].to_vec(),
        None => Vec::new(),
    };
    method_arity_range(a) == method_arity_range(b)
        && symbol_equivalent_params(&a.param_tys(), &b.param_tys())
        && a.variadic == b.variadic
        && a.kw_variadic == b.kw_variadic
        && keyword_names(a) == keyword_names(b)
        && (!a.arguments.is_empty()
            || a.variadic.is_some()
            || a.kw_variadic.is_some()
            || explicit_parameter_names(&a.decls()).eq(explicit_parameter_names(&b.decls())))
        && parameter_packs(a).eq(parameter_packs(b))
}

/// Which explicit compile-time parameters of `sig` are packs, part of its
/// symbol (`SignatureKey`'s `packs`): `shuffle[*mask: SIMDLength]` overloads
/// `shuffle[mask: Array[SIMDLength, Self.length]]`.
fn parameter_packs(sig: &MethodSig) -> impl Iterator<Item = bool> + '_ {
    explicit_parameter_names(sig.declared.decls()).map(|name| name.starts_with('*'))
}

/// A conforming method may promise no error where its trait requirement raises,
/// but a raising implementation must preserve the exact declared error family.
/// Bare `raises` denotes `Error`; it is not a wildcard for a distinct typed
/// error. `raises Never` is already normalized to a non-raising signature when
/// `MethodSig` is built.
///
/// The `ref` results are compared apart ([`same_ref_return`],
/// [`ref_return_within_subtree`]).
///
/// Defaults are the witness's own: a call through the bound fills each slot
/// it leaves out from the requirement's declaration (`TraitRequirement::defaults`),
/// so a witness may default differently, or not at all. So is its
/// positional-only marker: the pin lets `__lt__(self, rhs: Self, /)`
/// witness `Comparable.__lt__(self, rhs: Self)`, and the reverse.
///
/// # Errors
///
/// A canonical type a table cannot hold ([`super::table_type`]).
pub(super) fn method_satisfies_requirement(
    ctx: &Context,
    got: &MethodSig,
    required: &MethodSig,
) -> Result<bool, TypeError> {
    if got.raises && !required.raises {
        return Ok(false);
    }
    let mut got_shape = canonical_own_binder_reads(ctx, got)?;
    let mut required_shape = canonical_own_binder_reads(ctx, required)?;
    // A witness that raises nothing promises no error of the requirement's.
    // One naming the method's own type parameter (`raises E`) compares by
    // that parameter's position, as the other signature types do.
    let compared = |shape: &MethodSig| SignatureTypes {
        error: (got.raises)
            .then(|| shape.signature_types(ctx).error)
            .flatten(),
        ..shape.signature_types(ctx)
    };
    if !same_signature(
        ctx,
        (&got_shape, &compared(&got_shape)),
        (&required_shape, &compared(&required_shape)),
    ) {
        return Ok(false);
    }
    let (got_references, required_references) =
        (canonical_references(got), canonical_references(required));
    if got_references.receiver != required_references.receiver
        || got_references.arguments != required_references.arguments
    {
        return Ok(false);
    }
    got_shape.view_return = canonical_view_return(got);
    required_shape.view_return = canonical_view_return(required);
    for shape in [&mut got_shape, &mut required_shape] {
        shape.declared.clone_from(&required.declared);
        shape.arguments.clone_from(&required.arguments);
        shape.receiver_ref.clone_from(&required.receiver_ref);
        shape.implicit_origins = required.implicit_origins;
        shape.variadic.clone_from(&required.variadic);
        shape.kw_variadic.clone_from(&required.kw_variadic);
        shape.result.clone_from(&required.result);
        shape.returns_reference = required.returns_reference;
        shape.error = None;
        shape.raises = false;
        shape.overload = None;
    }
    got_shape.required.clone_from(&required.required);
    got_shape.defaults.clone_from(&required.defaults);
    got_shape
        .default_solves
        .clone_from(&required.default_solves);
    got_shape.positional_only = required.positional_only;
    got_shape.synthesized_default = required.synthesized_default;
    got_shape.generated = required.generated;
    // `@__unsafe_nested_origins_read_only` decides how the witness's own
    // calls count the origins their argument types carry, not its type: a
    // call through the bound counts them as the requirement declares.
    got_shape.accesses = required.accesses.clone();
    // A collector is never bound by name, so a witness may rename it, and a
    // call through the bound binds a positional parameter by the
    // requirement's name, so the witness may rename that too.
    got_shape.variadic_name.clone_from(&required.variadic_name);
    let positional = required.keyword_only.unwrap_or(required.names.len());
    if got_shape.names.len() == required.names.len() {
        got_shape.names[..positional].clone_from_slice(&required.names[..positional]);
    }
    Ok(got_shape == required_shape)
}

/// `requirement`, a trait method's signature, with each of its own origin
/// binders, and each binder index its `ref` contracts read, numbered past
/// `offset` parameters, as a conformer's own method numbers its own past
/// its struct's: at the conformer, `Self`'s origin binders then never alias
/// the requirement's.
///
/// # Errors
///
/// A renumbered type a table cannot hold ([`super::table_type`]).
pub(super) fn own_origins_past(
    ctx: &Context,
    requirement: &MethodSig,
    offset: usize,
) -> Result<MethodSig, TypeError> {
    use mojito_types::origin::{InteriorTag, Origin, OriginParamId, OriginSeg, RefTy};
    fn shift_tags(origin: &mut Origin, offset: usize) {
        match origin {
            Origin::Projected(base, path) => {
                shift_tags(base, offset);
                for segment in path {
                    if let OriginSeg::Interior(InteriorTag::Binder(index)) = segment {
                        *index += offset;
                    }
                }
            }
            Origin::Union(members) => {
                for member in members {
                    shift_tags(member, offset);
                }
            }
            _ => {}
        }
    }
    let shifted =
        |id: OriginParamId| OriginParamId(id.0 + u32::try_from(offset).unwrap_or(u32::MAX - id.0));
    let origins: HashMap<u32, Origin> = requirement
        .declared
        .decls()
        .iter()
        .filter_map(|decl| match decl {
            ParamDecl::Origin { origin, .. } => Some((origin.0, Origin::Param(shifted(*origin)))),
            _ => None,
        })
        .collect();
    if offset == 0 || origins.is_empty() {
        return Ok(requirement.clone());
    }
    let mut shifted_sig = requirement
        .clone()
        .with_types(ctx, |ty| {
            mojito_types::types::bind_origin_params(ty, &origins)
        })?
        .with_references(ctx, |reference| {
            let mut origin = reference.origin.substitute_params(&origins);
            shift_tags(&mut origin, offset);
            RefTy {
                origin,
                ..reference.clone()
            }
        })?;
    let mut declared = shifted_sig.declared.decls().to_vec();
    for decl in &mut declared {
        if let ParamDecl::Origin {
            origin,
            mlir_origin,
            ..
        } = decl
        {
            *origin = shifted(*origin);
            *mlir_origin = mlir_origin.map(shifted);
        }
    }
    shifted_sig.declared = super::table_params(ctx, declared)?;
    let origins = origins
        .into_iter()
        .map(|(id, origin)| (OriginParamId(id), origin))
        .collect();
    for view in &mut shifted_sig.view_return {
        view.sig.origin = super::origins::bind_sig_origin(&view.sig.origin, &origins);
    }
    Ok(shifted_sig)
}

/// Whether `a` and `b` return one `ref` type up to their own binders, each
/// named by its place in its method's list ([`canonical_references`]).
pub(super) fn same_ref_return(a: &MethodSig, b: &MethodSig) -> bool {
    canonical_references(a).result == canonical_references(b).result
}

/// Whether `got` returns a `ref` within the subtree `required`'s result
/// names (`ref[origin_of(self)._subtree]`): that origin itself or any
/// projection below it, at the requirement's capability and address space,
/// as upstream's `EnumLike` lets a witness choose any origin within the
/// subject's subtree.
pub(super) fn ref_return_within_subtree(got: &MethodSig, required: &MethodSig) -> bool {
    use mojito_types::origin::{Origin, OriginSeg};
    fn flatten(origin: &Origin) -> (&Origin, &[OriginSeg]) {
        match origin {
            Origin::Projected(base, path) => (base, path),
            other => (other, &[]),
        }
    }
    let (Some(got), Some(required)) = (
        canonical_references(got).result,
        canonical_references(required).result,
    ) else {
        return false;
    };
    let (required_root, required_path) = flatten(&required.origin);
    let Some((OriginSeg::Subtree, prefix)) = required_path.split_last() else {
        return false;
    };
    let (got_root, got_path) = flatten(&got.origin);
    got_root == required_root
        && got_path.starts_with(prefix)
        && got.mutability == required.mutability
        && got.address_space == required.address_space
}

/// A method's availability clauses with its own binders named by their
/// position, as [`canonical_own_binder_reads`] names them in its signature: a
/// binder an operand's expression reads (`d.is_floating_point()`) as well
/// as a bare one.
pub(super) fn canonical_availability(method: &MethodSig) -> Vec<GenericConstraint> {
    let canonical_id = |index| ParamId::new(mojito_types::types::CONTRACT_BINDER_OWNER, index);
    let canonical = |reference: &ParamRef| {
        method
            .decls()
            .iter()
            .position(|decl| decl.id() == &reference.id)
            .map_or_else(
                || reference.clone(),
                |index| ParamRef {
                    id: canonical_id(index),
                    name: format!("${index}").into(),
                },
            )
    };
    let context = ParamContext::shared();
    let renamed = canonical_binder_refs(method);
    let operand = |operand: &ConstraintOperand| match operand {
        ConstraintOperand::Expr(expr) => ConstraintOperand::Expr(
            context
                .replace(expr, &renamed)
                .unwrap_or_else(|_| expr.clone()),
        ),
        other => other.clone(),
    };
    method
        .availability
        .iter()
        .map(|constraint| constraint.map(&canonical, &operand))
        .collect()
}

impl Checker<'_> {
    /// Whether `method`, a read-receiver `__call__`, answers a struct's
    /// `def(...)` conformance `contract`: a generic contract's binders must be
    /// its own, up to spelling, over a mutually coercible signature. A bare
    /// `ref` argument's implicit binders are no part of either: the
    /// contract's `ref` declares none.
    ///
    /// # Errors
    ///
    /// A call surface a table cannot hold the type of ([`super::table_type`]).
    pub(super) fn call_method_matches_contract(
        &self,
        method: &MethodSig,
        contract: AstType,
    ) -> Result<bool, TypeError> {
        let mut func = method_func_ty(method, mojito_types::origin::CallableEnvironment::Default);
        let decls = method.declared.decls();
        let callable = if contract.generic_func(self.ctx).is_none() {
            super::origins::infer_bare_references(&mut func, decls);
            Ty::func(func)
        } else if decls.is_empty() {
            Ty::func(func)
        } else {
            Ty::func_generator(GenericFuncTy {
                decls: decls.to_vec(),
                func,
            })
        };
        let actual = super::table_type(self.ctx, callable)?.handle();
        Ok(actual.is_same_contract(self.ctx, contract))
    }
}

/// The function type of `method`'s call surface, its receiver excluded,
/// in `environment`.
pub(super) fn method_func_ty(
    method: &MethodSig,
    environment: mojito_types::origin::CallableEnvironment,
) -> FuncTy {
    FuncTy {
        environment,
        params: (method.arguments.iter())
            .map(|ty| ty.ty().clone())
            .collect(),
        names: method.names.clone(),
        ret: method.result.ty().clone(),
        returns_reference: method.returns_reference,
        implicit_origins: method.implicit_origins,
        required: method.required.clone(),
        variadic: method.variadic.clone().map(TableType::into_ty),
        variadic_convention: method.variadic_convention,
        kw_variadic: method.kw_variadic.clone().map(TableType::into_ty),
        positional_only: method.positional_only,
        keyword_only: FuncTy::keyword_only_start(method.keyword_only, method.arguments.len()),
        raises: method.raises,
        error: method.error.clone().map(TableType::into_ty),
        conventions: method.conventions.clone(),
        defaults: None,
    }
}

/// The base of the slots a method's own origin binders and their `mut=`
/// binders take in its canonical shape: above every declared,
/// reference-mutability, and pack binder id.
const CANONICAL_ORIGIN_BASE: u32 = 1 << 24;

/// Whether the types of two methods, each over its method's own parameters,
/// are one signature's: a witness spelled `def push[X: Hasher]` satisfies a
/// requirement spelled `def push[H: Hasher]`, since a binder's identity is
/// its declaration's and its spelling is not part of the shape.
fn same_signature(
    ctx: &Context,
    (left, left_types): (&MethodSig, &SignatureTypes),
    (right, right_types): (&MethodSig, &SignatureTypes),
) -> bool {
    left_types.are_same_over(
        ctx,
        &left.declared.generator(ctx),
        (right_types, &right.declared.generator(ctx)),
    )
}

/// `method` with its own origin binders and their `mut=` binders named by
/// their place in the own list wherever its signature types read them
/// (`V[m, Int, o]` for `v: V[Int, o]` over `m: Bool, //, o:
/// Origin[mut=m]`), as [`canonical_references`] names them in a `ref`
/// type. Neither is an argument binder, so [`same_signature`] leaves both
/// where a type names them; each declaration's own
/// binder ids name its owner, and a method numbers its own origin ids past
/// every origin its owner declares.
fn canonical_own_binder_reads(ctx: &Context, method: &MethodSig) -> Result<MethodSig, TypeError> {
    let context = ParamContext::shared();
    let mut renamed = mojito_types::param_expr::ParamBindings::new();
    for (slot, decl) in method.declared.decls().iter().enumerate() {
        if decl.is_origin_mutability_binder(method.declared.decls()) {
            renamed.bind(
                decl.id().clone(),
                context.decl_ref(
                    ParamId::new(
                        mojito_types::types::CONTRACT_BINDER_OWNER,
                        CANONICAL_ORIGIN_BASE as usize + slot,
                    ),
                    &format!("${slot}"),
                    decl.binder_meta(),
                ),
            );
        }
    }
    let origins: HashMap<u32, mojito_types::origin::Origin> = own_origin_slots(method)
        .map(|(id, slot)| (id.0, mojito_types::origin::Origin::Param(slot)))
        .collect();
    if renamed.is_empty() && origins.is_empty() {
        return Ok(method.clone());
    }
    method.clone().with_types(ctx, |ty| {
        let ty = mojito_types::types::replace_parameters(&context, ty, &renamed, 0)
            .unwrap_or_else(|_| ty.clone());
        mojito_types::types::bind_origin_params(&ty, &origins)
    })
}

/// Each of `method`'s own origin binders with the canonical id its place
/// among them gives it, above [`CANONICAL_ORIGIN_BASE`].
fn own_origin_slots(
    method: &MethodSig,
) -> impl Iterator<
    Item = (
        mojito_types::origin::OriginParamId,
        mojito_types::origin::OriginParamId,
    ),
> + '_ {
    method
        .declared
        .decls()
        .iter()
        .filter_map(|decl| match decl {
            ParamDecl::Origin { origin, .. } => Some(*origin),
            _ => None,
        })
        .zip(0u32..)
        .map(|(id, index)| {
            (
                id,
                mojito_types::origin::OriginParamId(CANONICAL_ORIGIN_BASE + index),
            )
        })
}

/// Each of `method`'s own argument binders as a reference to its
/// position, the identity [`canonical_own_binder_reads`] and
/// [`canonical_availability`] give it.
fn canonical_binder_refs(method: &MethodSig) -> mojito_types::param_expr::ParamBindings {
    let context = ParamContext::shared();
    let mut renamed = mojito_types::param_expr::ParamBindings::new();
    for (index, decl) in method.decls().iter().enumerate() {
        renamed.bind(
            decl.id().clone(),
            context.decl_ref(
                ParamId::new(mojito_types::types::CONTRACT_BINDER_OWNER, index),
                &format!("${index}"),
                decl.binder_meta(),
            ),
        );
    }
    renamed
}

/// The `ref` types of `method`, their referents left out, as two methods
/// compare them: its own binders named by position ([`OwnBinders`]), and an
/// implicit origin by the argument whose own it is, since how many precede it
/// differs with what else the two take by address.
fn canonical_references(method: &MethodSig) -> CallReferences {
    use mojito_types::origin::{Origin, RefTy};
    let binders = OwnBinders::of(method);
    let references = CallReferences::of_method(method, &|_| false, &|_| None);
    let named = |index: u32| match references.owner(index) {
        Some(CalleeArgument::Receiver) => 0,
        Some(CalleeArgument::Regular(at)) => at as u32 + 1,
        None => index,
    };
    references.clone().map(&|reference| RefTy {
        referent: Ty::none(),
        origin: binders.origin(&match reference.origin.map_implicit(&named) {
            Origin::Union(members) => Origin::union(members),
            origin => origin,
        }),
        mutability: binders.mutability(&reference.mutability),
        address_space: binders.address_space(&reference.address_space),
    })
}

/// The origins `method`'s view result binds, its own binders named by
/// position ([`OwnBinders`]).
fn canonical_view_return(method: &MethodSig) -> Vec<ViewReturnOrigin> {
    use mojito_types::origin::{RefSig, SigOrigin};
    fn contract(origin: &SigOrigin, binders: &OwnBinders<'_>) -> SigOrigin {
        match origin {
            SigOrigin::Bound(origin) => SigOrigin::Bound(binders.origin(origin)),
            SigOrigin::Projected(base, path) => SigOrigin::Projected(
                Box::new(contract(base, binders)),
                path.iter()
                    .map(|segment| binders.segment(segment))
                    .collect(),
            ),
            SigOrigin::Union(members) => SigOrigin::Union(
                (members.iter())
                    .map(|member| contract(member, binders))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
    let binders = OwnBinders::of(method);
    (method.view_return.iter())
        .map(|view| ViewReturnOrigin {
            sig: RefSig {
                origin: contract(&view.sig.origin, &binders),
                mutability: binders.mutability(&view.sig.mutability),
                address_space: binders.address_space(&view.sig.address_space),
            },
            ..view.clone()
        })
        .collect()
}

/// A method's own binders named by position: each origin binder by its place
/// among the declared origin binders, each value binder an address space
/// reads by [`canonical_binder_refs`]. A method's own origin ids are numbered
/// past its owner's, so a requirement and a parametric struct's witness spell
/// one binder differently.
struct OwnBinders<'m> {
    method: &'m MethodSig,
    origins: HashMap<mojito_types::origin::OriginParamId, mojito_types::origin::OriginParamId>,
    values: mojito_types::param_expr::ParamBindings,
}

impl<'m> OwnBinders<'m> {
    fn of(method: &'m MethodSig) -> Self {
        Self {
            method,
            origins: own_origin_slots(method).collect(),
            values: canonical_binder_refs(method),
        }
    }

    fn origin(&self, origin: &mojito_types::origin::Origin) -> mojito_types::origin::Origin {
        use mojito_types::origin::Origin;
        match origin {
            Origin::Param(id) => Origin::Param(self.origins.get(id).copied().unwrap_or(*id)),
            Origin::Projected(base, path) => Origin::Projected(
                Box::new(self.origin(base)),
                path.iter().map(|segment| self.segment(segment)).collect(),
            ),
            Origin::Union(members) => {
                Origin::Union(members.iter().map(|member| self.origin(member)).collect())
            }
            other => other.clone(),
        }
    }

    /// An interior tag binder's index as the own list's canonical slot. It
    /// counts the owner's parameters, as each own origin binder's id does, so
    /// the first one shows how many there are.
    fn segment(
        &self,
        segment: &mojito_types::origin::OriginSeg,
    ) -> mojito_types::origin::OriginSeg {
        use mojito_types::origin::{InteriorTag, OriginSeg};
        let OriginSeg::Interior(InteriorTag::Binder(index)) = segment else {
            return segment.clone();
        };
        let declared = || {
            (self.method.declared.decls().iter())
                .enumerate()
                .filter(|(_, decl)| !decl.is_pack_list())
        };
        let own = declared()
            .enumerate()
            .find_map(|(index, (_, decl))| match decl {
                ParamDecl::Origin { origin, .. } => (origin.0 as usize).checked_sub(index),
                _ => None,
            })
            .and_then(|owner| index.checked_sub(owner))
            .and_then(|own| declared().nth(own))
            .map(|(slot, _)| CANONICAL_ORIGIN_BASE as usize + slot);
        OriginSeg::Interior(InteriorTag::Binder(own.unwrap_or(*index)))
    }

    fn mutability(
        &self,
        mutability: &mojito_types::origin::Mutability,
    ) -> mojito_types::origin::Mutability {
        use mojito_types::origin::Mutability;
        let Mutability::Param(binder) = mutability else {
            return mutability.clone();
        };
        (self.method.declared.decls().iter())
            .position(|decl| *decl.id() == binder.id)
            .map_or_else(
                || mutability.clone(),
                |slot| {
                    Mutability::param(mojito_types::param_expr::ParamRef {
                        id: ParamId::new(
                            mojito_types::types::CONTRACT_BINDER_OWNER,
                            CANONICAL_ORIGIN_BASE as usize + slot,
                        ),
                        name: format!("${slot}").into(),
                    })
                },
            )
    }

    fn address_space(
        &self,
        space: &mojito_types::types::AddressSpaceSlot,
    ) -> mojito_types::types::AddressSpaceSlot {
        use mojito_types::types::AddressSpaceSlot;
        match space {
            AddressSpaceSlot::Expr(expr) => AddressSpaceSlot::Expr(
                ParamContext::shared()
                    .replace(expr, &self.values)
                    .unwrap_or_else(|_| expr.clone()),
            ),
            known @ AddressSpaceSlot::Known(_) => known.clone(),
        }
    }
}

/// A requirement's type as upstream spells it in a redefinition error.
fn requirement_type(checker: &Checker<'_>, requirement: &CtMemberReq) -> String {
    match requirement {
        CtMemberReq::Value(ty) => ty.handle().display(checker.printer()).to_string(),
        CtMemberReq::Type { bounds, params } => {
            let bounds = if bounds.is_empty() {
                "AnyType".to_string()
            } else {
                bounds.join(" & ")
            };
            if params.is_empty() {
                return bounds;
            }
            let params = params
                .iter()
                .map(|param| {
                    let bound = match param.spelled_head() {
                        Some(head) if param.value_type.is_some() => head.into_owned(),
                        _ => param.bound_names().collect::<Vec<_>>().join(" & "),
                    };
                    if bound.is_empty() {
                        param.name.clone()
                    } else {
                        format!("{}: {bound}", param.name)
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("__generator_type[{params}] {bounds}")
        }
    }
}

/// Whether two declarations of one value requirement state the same type.
///
/// Two generators do when each declares the same signature position by
/// position, the same parameter names (the type spells them, so a refinement
/// may not rename one), and one result over the parameters both own. Their
/// `where` clauses compare as every inherited member's constraints do, by
/// implication.
fn same_requirement_type(ctx: &Context, left: AstType, right: AstType) -> bool {
    let Some((declared, more)) = left.value_generator(ctx).zip(right.value_generator(ctx)) else {
        return left.is_equal_canon(ctx, right);
    };
    let (names, more_names) = (declared.params.pogs.iter(), more.params.pogs.iter());
    AstType(declared.body).is_equal_canon(ctx, AstType(more.body))
        && declares_same_signature(ctx, &declared, &more)
        && names
            .map(|pog| &pog.name)
            .eq(more_names.map(|pog| &pog.name))
}
