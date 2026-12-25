//! Trait support: method-requirement satisfaction, associated-requirement
//! merging.

use super::overload_support::explicit_parameter_names;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::param_expr::fold::comparison_holds;
use mojito_types::types::{FuncTy, TransferSet};
use mojito_types::types::{GeneratorTy, TyKind};

pub(super) use mojito_types::types::same_generator_signature;

/// Compose inherited associated-member requirements, as upstream merges
/// two traits' declarations of one member. Unparameterized type-valued
/// members denote one associated type, so refinement accumulates their
/// bounds instead of treating stronger composition as an ambiguity. Every
/// other requirement has a type of its own (a value's type, or a
/// parameterized member's `__generator_type`) that the other declaration
/// must restate exactly, parameter names included; anything else is
/// upstream's "invalid redefinition".
pub(super) fn merge_associated_requirement(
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
            match (ty.as_generator(), more.as_generator()) {
                (Some(generator), Some(more)) => same_generator_type(generator, more),
                _ => ty == more,
            }
        }
        (CtMemberReq::Type { .. }, CtMemberReq::Type { .. }) => *existing == *incoming,
        _ => false,
    };
    if agrees {
        return Ok(());
    }
    Err(TypeError::InvalidRedefinition {
        name: member.to_string(),
        found: requirement_type(existing),
        expected: requirement_type(incoming),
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
    let context = ParamContext::detached();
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
    let context = ParamContext::detached();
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
pub(super) fn same_resolved_shape(a: &MethodSig, b: &MethodSig) -> bool {
    let canonical = |sig: &MethodSig| {
        super::overload_support::canonical_generic_parameter_shape(
            &sig.declared,
            &sig.params,
            sig.variadic.as_ref(),
            sig.kw_variadic.as_ref(),
        )
    };
    let keyword_names = |sig: &MethodSig| match sig.keyword_only {
        Some(index) => sig.names[index..].to_vec(),
        None => Vec::new(),
    };
    method_arity_range(a) == method_arity_range(b)
        && keyword_names(a) == keyword_names(b)
        && canonical(a) == canonical(b)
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
        && symbol_equivalent_params(&a.params, &b.params)
        && a.variadic == b.variadic
        && a.kw_variadic == b.kw_variadic
        && keyword_names(a) == keyword_names(b)
        && (!a.params.is_empty()
            || a.variadic.is_some()
            || a.kw_variadic.is_some()
            || explicit_parameter_names(&a.decls()).eq(explicit_parameter_names(&b.decls())))
        && parameter_packs(a).eq(parameter_packs(b))
}

/// Which explicit compile-time parameters of `sig` are packs, part of its
/// symbol (`SignatureKey`'s `packs`): `shuffle[*mask: SIMDLength]` overloads
/// `shuffle[mask: Array[SIMDLength, Self.length]]`.
fn parameter_packs(sig: &MethodSig) -> impl Iterator<Item = bool> + '_ {
    explicit_parameter_names(&sig.declared).map(|name| name.starts_with('*'))
}

/// A conforming method may promise no error where its trait requirement raises,
/// but a raising implementation must preserve the exact declared error family.
/// Bare `raises` denotes `Error`; it is not a wildcard for a distinct typed
/// error. `raises Never` is already normalized to a non-raising signature when
/// `MethodSig` is built.
///
/// Defaults are the witness's own: a call through the bound fills each slot
/// it leaves out from the requirement's declaration (`TraitRequirement::defaults`),
/// so a witness may default differently, or not at all. So is its
/// positional-only marker: the pin lets `__lt__(self, rhs: Self, /)`
/// witness `Comparable.__lt__(self, rhs: Self)`, and the reverse.
pub(super) fn method_satisfies_requirement(got: &MethodSig, required: &MethodSig) -> bool {
    let mut got_shape = canonical_method_shape(got);
    let got_error = got_shape.error.take();
    got_shape.raises = false;
    got_shape.overload = None;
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
    got_shape.nested_origins = required.nested_origins;
    // A collector is never bound by name, so a witness may rename it, and a
    // call through the bound binds a positional parameter by the
    // requirement's name, so the witness may rename that too.
    got_shape.variadic_name.clone_from(&required.variadic_name);
    let positional = required.keyword_only.unwrap_or(required.names.len());
    if got_shape.names.len() == required.names.len() {
        got_shape.names[..positional].clone_from_slice(&required.names[..positional]);
    }
    let mut required_shape = canonical_method_shape(required);
    let required_error = required_shape.error.take();
    required_shape.raises = false;
    required_shape.overload = None;
    if got_shape != required_shape {
        return false;
    }
    if !got.raises {
        return true;
    }
    if !required.raises {
        return false;
    }
    // A typed error naming the method's own type parameter (`raises E`)
    // compares by that parameter's canonical slot, as the other signature
    // types do.
    got_error == required_error
}

/// `requirement`, a trait method's signature, with each of its own origin
/// binders, and each binder index its `ref` contracts read, numbered past
/// `offset` parameters, as a conformer's own method numbers its own past
/// its struct's: at the conformer, `Self`'s origin binders then never alias
/// the requirement's.
pub(super) fn own_origins_past(requirement: &MethodSig, offset: usize) -> MethodSig {
    use mojito_types::origin::{
        InteriorTag, Origin, OriginParamId, OriginSeg, RefSig, SigMutability, SigOrigin,
    };
    fn shift_sig_origin(
        origin: &SigOrigin,
        origins: &HashMap<u32, Origin>,
        offset: usize,
    ) -> SigOrigin {
        match origin {
            SigOrigin::Bound(bound) => SigOrigin::Bound(bound.substitute_params(origins)),
            SigOrigin::Projected(base, path) => SigOrigin::Projected(
                Box::new(shift_sig_origin(base, origins, offset)),
                path.iter()
                    .map(|segment| match segment {
                        OriginSeg::Interior(InteriorTag::Binder(index)) => {
                            OriginSeg::Interior(InteriorTag::Binder(index + offset))
                        }
                        other => other.clone(),
                    })
                    .collect(),
            ),
            SigOrigin::Union(members) => SigOrigin::Union(
                members
                    .iter()
                    .map(|member| shift_sig_origin(member, origins, offset))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
    let shifted =
        |id: OriginParamId| OriginParamId(id.0 + u32::try_from(offset).unwrap_or(u32::MAX - id.0));
    let origins: HashMap<u32, Origin> = requirement
        .declared
        .iter()
        .filter_map(|decl| match decl {
            ParamDecl::Origin { origin, .. } => Some((origin.0, Origin::Param(shifted(*origin)))),
            _ => None,
        })
        .collect();
    if offset == 0 || origins.is_empty() {
        return requirement.clone();
    }
    let ty = |ty: &Ty| mojito_types::types::bind_origin_params(ty, &origins);
    let sig = |sig: &RefSig| RefSig {
        origin: shift_sig_origin(&sig.origin, &origins, offset),
        mutability: match sig.mutability {
            SigMutability::BoolParam(index) => SigMutability::BoolParam(index + offset),
            ref other => other.clone(),
        },
        address_space: sig.address_space.clone(),
    };
    let mut shifted_sig = requirement.clone();
    for decl in &mut shifted_sig.declared {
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
    shifted_sig.params = requirement.params.iter().map(ty).collect();
    shifted_sig.ret = ty(&requirement.ret);
    shifted_sig.variadic = requirement.variadic.as_ref().map(ty);
    shifted_sig.kw_variadic = requirement.kw_variadic.as_ref().map(ty);
    shifted_sig.error = requirement.error.as_ref().map(ty);
    shifted_sig.self_ref = requirement.self_ref.as_ref().map(sig);
    shifted_sig.ref_params = requirement
        .ref_params
        .iter()
        .map(|ref_sig| ref_sig.as_ref().map(sig))
        .collect();
    shifted_sig.ref_return = requirement.ref_return.as_ref().map(sig);
    shifted_sig
}

/// Whether `a` and `b` return one `ref` contract up to their own binders,
/// each named by its place in its method's list ([`canonicalize_ref_sigs`]).
pub(super) fn same_ref_return(a: &MethodSig, b: &MethodSig) -> bool {
    let canonical = |method: &MethodSig| {
        let mut shape = method.clone();
        canonicalize_ref_sigs(method, &mut shape);
        shape.ref_return
    };
    a.ref_return == b.ref_return || canonical(a) == canonical(b)
}

/// Whether `got` returns a `ref` within the subtree `required`'s result
/// names (`ref[origin_of(self)._subtree]`): that origin itself or any
/// projection below it, at the requirement's capability and address space,
/// as upstream's `EnumLike` lets a witness choose any origin within the
/// subject's subtree.
pub(super) fn ref_return_within_subtree(got: &MethodSig, required: &MethodSig) -> bool {
    use mojito_types::origin::{OriginSeg, SigOrigin};
    fn flatten(origin: &SigOrigin) -> (&SigOrigin, Vec<OriginSeg>) {
        match origin {
            SigOrigin::Projected(base, path) => {
                let (root, mut segments) = flatten(base);
                segments.extend(path.iter().cloned());
                (root, segments)
            }
            other => (other, Vec::new()),
        }
    }
    let canonical = |method: &MethodSig| {
        let mut shape = method.clone();
        canonicalize_ref_sigs(method, &mut shape);
        shape.ref_return
    };
    let (Some(got), Some(required)) = (canonical(got), canonical(required)) else {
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
/// position, as [`canonical_method_shape`] names them in its signature: a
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
    let context = ParamContext::detached();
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

pub(super) fn method_callable_ty(method: &MethodSig) -> Ty {
    TyKind::Func(Box::new(method_func_ty(
        method,
        mojito_types::origin::CallableEnvironment::Default,
    )))
    .into()
}

/// Whether `method`, a read-receiver `__call__`, answers a struct's
/// `def(...)` conformance `contract`: a generic contract's binders must be
/// its own, up to spelling, over a mutually coercible signature. A bare `ref`
/// argument's implicit binders are no part of either: the contract's `ref`
/// declares none.
pub(super) fn call_method_matches_contract(method: &MethodSig, contract: &Ty) -> bool {
    if matches!(contract.kind(), TyKind::GenericFunc(_)) {
        return generic_callable_shapes_match(&method_generic_callable_ty(method), contract);
    }
    let mut method = method.clone();
    let implicit = super::origins::implicit_ref_origins(&method.declared);
    for sig in method.ref_params.iter_mut().flatten() {
        if matches!(
            &sig.origin,
            mojito_types::origin::SigOrigin::Bound(mojito_types::origin::Origin::Param(id))
                if implicit.contains(id)
        ) {
            sig.origin = mojito_types::origin::SigOrigin::Infer;
            sig.mutability = mojito_types::origin::SigMutability::Infer;
        }
    }
    let actual = method_callable_ty(&method);
    coerces(&actual, contract) && coerces(contract, &actual)
}

/// The function type of `method`'s call surface, its receiver excluded,
/// in `environment`.
pub(super) fn method_func_ty(
    method: &MethodSig,
    environment: mojito_types::origin::CallableEnvironment,
) -> FuncTy {
    FuncTy {
        environment,
        params: method.params.clone(),
        names: method.names.clone(),
        ret: method.ret.clone(),
        required: method.required.clone(),
        variadic: method.variadic.clone(),
        variadic_convention: method.variadic_convention,
        kw_variadic: method.kw_variadic.clone(),
        positional_only: method.positional_only,
        keyword_only: FuncTy::keyword_only_start(method.keyword_only, method.params.len()),
        raises: method.raises,
        error: method.error.clone(),
        conventions: method.conventions.clone(),
        ref_params: method.ref_params.clone(),
        ref_return: method.ref_return.clone().map(Box::new),
        transfers: TransferSet::default(),
        defaults: None,
    }
}

/// The base of the slots a method's own origin binders and their `mut=`
/// binders take in its canonical shape: above every declared,
/// reference-mutability, and pack binder id.
const CANONICAL_ORIGIN_BASE: u32 = 1 << 24;

/// A method's contract with its own binders canonicalized to signature slots
/// (`canonical_generic_signature`): a witness spelled `def push[X: Hasher]`
/// satisfies a requirement spelled `def push[H: Hasher]`, since a binder's
/// identity is its declaration's and its spelling is not part of the shape.
fn canonical_method_shape(method: &MethodSig) -> MethodSig {
    let decls = method.decls();
    let mut shape = canonical_own_binder_reads(method);
    if decls.is_empty() {
        // Own origin and `mut=` binders compare through the types naming
        // them, by the slots `canonical_own_binder_reads` gave them, as they
        // do beside argument binders below.
        shape.declared = decls.into_owned();
        canonicalize_ref_sigs(method, &mut shape);
        return shape;
    }
    let mut types = shape.params.clone();
    types.push(shape.ret.clone());
    types.extend(shape.variadic.clone());
    types.extend(shape.kw_variadic.clone());
    types.extend(shape.error.clone());
    let (decls, mut types) = mojito_types::types::canonical_generic_signature(&decls, &types);
    shape.declared = decls;
    shape.error = method
        .error
        .is_some()
        .then(|| types.pop().expect("error type"));
    shape.kw_variadic = method
        .kw_variadic
        .is_some()
        .then(|| types.pop().expect("keyword collector type"));
    shape.variadic = method
        .variadic
        .is_some()
        .then(|| types.pop().expect("collector type"));
    shape.ret = types.pop().expect("return type");
    shape.params = types;
    canonicalize_ref_sigs(method, &mut shape);
    shape
}

/// `method` with its own origin binders and their `mut=` binders named by
/// their place in the own list wherever its signature types read them
/// (`V[m, Int, o]` for `v: V[Int, o]` over `m: Bool, //, o:
/// Origin[mut=m]`), as [`canonicalize_ref_sigs`] names them in a `ref`
/// contract. Neither is an argument binder, so
/// `canonical_generic_signature` leaves both out; each declaration's own
/// binder ids name its owner, and a method numbers its own origin ids past
/// every origin its owner declares.
fn canonical_own_binder_reads(method: &MethodSig) -> MethodSig {
    let context = ParamContext::detached();
    let mut renamed = mojito_types::param_expr::ParamBindings::new();
    for (slot, decl) in method.declared.iter().enumerate() {
        if decl.is_origin_mutability_binder(&method.declared) {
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
    let mut shape = method.clone();
    if renamed.is_empty() && origins.is_empty() {
        return shape;
    }
    let rename = |ty: &Ty| {
        let ty = mojito_types::types::replace_parameters(&context, ty, &renamed, 0)
            .unwrap_or_else(|_| ty.clone());
        mojito_types::types::bind_origin_params(&ty, &origins)
    };
    shape.params = method.params.iter().map(rename).collect();
    shape.ret = rename(&method.ret);
    shape.variadic = method.variadic.as_ref().map(rename);
    shape.kw_variadic = method.kw_variadic.as_ref().map(rename);
    shape.error = method.error.as_ref().map(rename);
    shape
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
/// position, the identity [`canonical_method_shape`] and
/// [`canonical_availability`] give it.
fn canonical_binder_refs(method: &MethodSig) -> mojito_types::param_expr::ParamBindings {
    let context = ParamContext::detached();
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

/// `method`'s `ref` contracts (receiver, parameters, result) with its own
/// binders named by position: each origin binder by its place among the
/// declared origin binders, each value binder an address space reads by
/// [`canonical_binder_refs`]. A method's own origin ids are numbered past
/// its owner's, so a requirement and a parametric struct's witness spell
/// one binder differently.
fn canonicalize_ref_sigs(method: &MethodSig, shape: &mut MethodSig) {
    use mojito_types::origin::{
        InteriorTag, Origin, OriginParamId, OriginSeg, RefSig, SigMutability, SigOrigin,
    };
    fn rename(
        origin: &SigOrigin,
        origins: &HashMap<OriginParamId, OriginParamId>,
        own: &dyn Fn(usize) -> Option<usize>,
    ) -> SigOrigin {
        match origin {
            SigOrigin::Bound(Origin::Param(id)) => {
                SigOrigin::Bound(Origin::Param(origins.get(id).copied().unwrap_or(*id)))
            }
            SigOrigin::Projected(base, path) => SigOrigin::Projected(
                Box::new(rename(base, origins, own)),
                path.iter()
                    .map(|segment| match segment {
                        OriginSeg::Interior(InteriorTag::Binder(index)) => {
                            OriginSeg::Interior(InteriorTag::Binder(own(*index).unwrap_or(*index)))
                        }
                        other => other.clone(),
                    })
                    .collect(),
            ),
            SigOrigin::Union(members) => SigOrigin::Union(
                members
                    .iter()
                    .map(|member| rename(member, origins, own))
                    .collect(),
            ),
            other => other.clone(),
        }
    }
    let origins: HashMap<OriginParamId, OriginParamId> = own_origin_slots(method).collect();
    let context = ParamContext::detached();
    let values = canonical_binder_refs(method);
    // A `mut=` binder is named by its place in the own list too. Its
    // `BoolParam` index counts the owner's parameters, as each own origin
    // binder's id does, so the first one shows how many there are.
    let declared = || {
        method
            .declared
            .iter()
            .enumerate()
            .filter(|(_, decl)| !decl.is_pack_list())
    };
    let owner_params = declared()
        .enumerate()
        .find_map(|(index, (_, decl))| match decl {
            ParamDecl::Origin { origin, .. } => (origin.0 as usize).checked_sub(index),
            _ => None,
        });
    // A `Bool` binder's `BoolParam` index, and an interior tag binder's
    // index, as the own list's canonical slot.
    let own = |index: usize| {
        owner_params
            .and_then(|owner| index.checked_sub(owner))
            .and_then(|own| declared().nth(own))
            .map(|(slot, _)| CANONICAL_ORIGIN_BASE as usize + slot)
    };
    let mutability = |sig: &RefSig| match sig.mutability {
        SigMutability::BoolParam(index) => {
            own(index).map_or_else(|| sig.mutability.clone(), SigMutability::BoolParam)
        }
        _ => sig.mutability.clone(),
    };
    let canonical = |sig: &RefSig| RefSig {
        origin: rename(&sig.origin, &origins, &own),
        mutability: mutability(sig),
        address_space: match &sig.address_space {
            mojito_types::types::AddressSpaceSlot::Expr(expr) => {
                mojito_types::types::AddressSpaceSlot::Expr(
                    context
                        .replace(expr, &values)
                        .unwrap_or_else(|_| expr.clone()),
                )
            }
            known @ mojito_types::types::AddressSpaceSlot::Known(_) => known.clone(),
        },
    };
    shape.self_ref = method.self_ref.as_ref().map(canonical);
    shape.ref_params = method
        .ref_params
        .iter()
        .map(|sig| sig.as_ref().map(canonical))
        .collect();
    shape.ref_return = method.ref_return.as_ref().map(canonical);
    shape.view_return = method
        .view_return
        .iter()
        .map(|view| ViewReturnOrigin {
            sig: canonical(&view.sig),
            ..view.clone()
        })
        .collect();
}

/// A requirement's type as upstream spells it in a redefinition error.
fn requirement_type(requirement: &CtMemberReq) -> String {
    match requirement {
        CtMemberReq::Value(ty) => ty.to_string(),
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

/// `method`'s call surface as a callable contract with its own binders:
/// the generic function type a `def[...]` contract's `__call__` must match.
fn method_generic_callable_ty(method: &MethodSig) -> Ty {
    let func = method_func_ty(method, mojito_types::origin::CallableEnvironment::Default);
    if method.declared.is_empty() {
        return TyKind::Func(Box::new(func)).into();
    }
    TyKind::GenericFunc(Box::new(GenericFuncTy {
        decls: method.declared.clone(),
        func,
    }))
    .into()
}

/// Whether two generic callables are one contract: the same binders up to
/// spelling, each with the same constraints, over mutually coercible
/// signatures.
fn generic_callable_shapes_match(actual: &Ty, expected: &Ty) -> bool {
    use mojito_types::types::erase_generic_callable_binders;
    erase_generic_callable_binders(actual)
        .zip(erase_generic_callable_binders(expected))
        .is_some_and(|((actual_decls, actual), (expected_decls, expected))| {
            actual_decls == expected_decls
                && coerces(&actual, &expected)
                && coerces(&expected, &actual)
        })
}

/// Whether two declarations of one parameterized value requirement state
/// the same generator type: the same signature position by position, the
/// same binder names (the type spells them, so a refinement may not rename
/// one), and one result over the binders both own. Their `where` clauses
/// compare as every inherited member's constraints do, by implication.
fn same_generator_type(left: &GeneratorTy, right: &GeneratorTy) -> bool {
    left.result == right.result
        && same_generator_signature(&left.params, &right.params)
        && left
            .params
            .iter()
            .zip(&right.params)
            .all(|(left, right)| left.name() == right.name())
}
