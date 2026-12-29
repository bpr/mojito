//! Trait support: method-requirement satisfaction, associated-requirement
//! merging.

use super::overload_support::explicit_parameter_names;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_checked::ast_type::{AstType, SignatureTypes, SpelledArgument, SpelledContract};
use mojito_dialect::kgen::constraint::map_operands;
use mojito_dialect::kgen::param::generator::same_signature as declares_same_signature;
use mojito_dialect::kgen::param::{ParamPayload, PayloadBinder, PayloadNode, order, scalar};
use mojito_dialect::kgen::parameter_evaluator::ParameterEvaluator;
use mojito_dialect::lit::origin::{
    OriginParamId, PayloadSeg, TypedOrigin, binder_origin, root_and_path, substitute_implicit,
};
use mojito_dialect::lit::signature::{FnOriginMetadata, PayloadEnvironment};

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
    ctx: &Context,
    constraint: ConstraintKey,
    from_owner: &str,
    to: &DeclaredParams<'_>,
) -> ConstraintKey {
    let renamed: SolvedValues = (to.params().iter())
        .map(|target| {
            let id = ParamId::new(from_owner, target.param_id().slot);
            (id, target.read(ctx))
        })
        .collect();
    let binder = |binder: &PayloadBinder| {
        (binder.owner == from_owner)
            .then(|| (to.params().iter()).find(|target| target.id().1 == binder.slot))
            .flatten()
            .map(|target| {
                let (owner, slot) = target.id();
                PayloadBinder {
                    owner: owner.to_string(),
                    slot,
                    name: target.pog.name.clone(),
                }
            })
    };
    rebound_clause(ctx, constraint, &binder, &renamed)
}

/// A generator's result type `result`, stated over the binders `from`,
/// restated over `to` slot by slot, as two generator types compare with
/// their binder lists aligned by position (`comptime get[n: Int]:
/// SIMD[DType.int32, n]` in a trait and in its conformer). A result that
/// does not restate keeps its own binders.
pub(super) fn rebind_generator_result(
    ctx: &Context,
    result: TypeHandle,
    from: &DeclaredParams<'_>,
    to: &DeclaredParams<'_>,
) -> TypeHandle {
    let mut renamed = ParameterEvaluator::new();
    for (source, target) in from.params().iter().zip(to.params()) {
        let (owner, slot) = source.id();
        renamed.set_decl_binding(owner, slot, target.read(ctx));
    }
    renamed.rebound_type(ctx, result).unwrap_or(result)
}

/// Whether two compile-time arguments are equal: values as the one folder
/// compares them, and a value it does not compare (a tuple, a frozen struct)
/// structurally.
pub(super) fn ty_args_equal(ctx: &Context, left: &PayloadTyArg, right: &PayloadTyArg) -> bool {
    (left.as_constant(ctx))
        .zip(right.as_constant(ctx))
        .and_then(|(left, right)| scalar::comparison_holds(ctx, InfixOp::Eq, left, right))
        .unwrap_or_else(|| same_argument(ctx, left, right))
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

pub(super) fn same_method_shape(ctx: &Context, a: &MethodSig, b: &MethodSig) -> bool {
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
            || explicit_parameter_names(ctx, &a.declared.generator(ctx))
                == explicit_parameter_names(ctx, &b.declared.generator(ctx)))
        && parameter_packs(ctx, a) == parameter_packs(ctx, b)
}

/// Which explicit compile-time parameters of `sig` are packs, part of its
/// symbol (`SignatureKey`'s `packs`): `shuffle[*mask: SIMDLength]` overloads
/// `shuffle[mask: Array[SIMDLength, Self.length]]`.
fn parameter_packs(ctx: &Context, sig: &MethodSig) -> Vec<bool> {
    explicit_parameter_names(ctx, &sig.declared.generator(ctx))
        .iter()
        .map(|name| name.starts_with('*'))
        .collect()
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
    seam: &Seam<'_>,
    got: &MethodSig,
    required: &MethodSig,
) -> Result<bool, TypeError> {
    let ctx = seam.ctx();
    if got.raises && !required.raises {
        return Ok(false);
    }
    let mut got_shape = canonical_own_binder_reads(seam, got)?;
    let mut required_shape = canonical_own_binder_reads(seam, required)?;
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
    let (got_references, required_references) = (
        held(canonical_references(seam, got))?,
        held(canonical_references(seam, required))?,
    );
    let same = |got: &Option<RefType>, required: &Option<RefType>| {
        same_reference(ctx, got.as_ref(), required.as_ref())
    };
    if !same(&got_references.receiver, &required_references.receiver)
        || got_references.arguments.len() != required_references.arguments.len()
        || !(got_references.arguments.iter())
            .zip(&required_references.arguments)
            .all(|(got, required)| same(got, required))
    {
        return Ok(false);
    }
    got_shape.view_return = held(canonical_view_return(seam, got))?;
    required_shape.view_return = held(canonical_view_return(seam, required))?;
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
/// binders numbered past `offset` parameters, as a conformer's own method
/// numbers its own past its struct's: at the conformer, `Self`'s origin
/// binders then never alias the requirement's.
///
/// # Errors
///
/// A renumbered type a table cannot hold ([`super::table_type`]).
pub(super) fn own_origins_past(
    seam: &Seam<'_>,
    requirement: &MethodSig,
    offset: usize,
) -> Result<MethodSig, TypeError> {
    let ctx = seam.ctx();
    let shifted =
        |id: OriginParamId| OriginParamId(id.0 + u32::try_from(offset).unwrap_or(u32::MAX - id.0));
    let origins: HashMap<OriginParamId, OriginKey> =
        super::origins::declared_origin_binders(ctx, &requirement.declared)
            .map(|origin| (origin, binder_origin(ctx, shifted(origin))))
            .collect();
    if offset == 0 || origins.is_empty() {
        return Ok(requirement.clone());
    }
    let mut renamed = ParameterEvaluator::new();
    for (id, origin) in &origins {
        renamed.set_origin_binding(id.0, *origin);
    }
    let mut shifted_sig = requirement
        .clone()
        .with_types(seam, |ty| {
            renamed.rebound_type(ctx, ty.0).map_or(ty, AstType)
        })?
        .with_references(seam, |reference| {
            let origin =
                super::origins::substitute_origin_params(ctx, reference.origin.origin, &|id| {
                    origins.get(&id).copied()
                });
            super::origins::at_origin(reference, origin)
        })?;
    let mut declared = shifted_sig.declared.list(ctx);
    declared.number_origins_past(offset);
    shifted_sig.declared = TableParams::of(seam.ctx(), declared);
    for view in &mut shifted_sig.view_return {
        view.sig.origin = held(super::origins::bind_sig_origin(
            seam,
            &view.sig.origin,
            &origins,
        ))?;
    }
    Ok(shifted_sig)
}

/// Whether `a` and `b` return one `ref` type up to their own binders, each
/// named by its place in its method's list ([`canonical_references`]).
///
/// # Errors
///
/// What [`Seam`] refuses.
pub(super) fn same_ref_return(
    seam: &Seam<'_>,
    a: &MethodSig,
    b: &MethodSig,
) -> Result<bool, TypeError> {
    let result = |method| Ok::<_, TypeError>(held(canonical_references(seam, method))?.result);
    Ok(same_reference(
        seam.ctx(),
        result(a)?.as_ref(),
        result(b)?.as_ref(),
    ))
}

/// Whether `got` returns a `ref` within the subtree `required`'s result
/// names (`ref[origin_of(self)._subtree]`): that origin itself or any
/// projection below it, at the requirement's capability and address space,
/// as upstream's `EnumLike` lets a witness choose any origin within the
/// subject's subtree.
///
/// # Errors
///
/// What [`Seam`] refuses.
pub(super) fn ref_return_within_subtree(
    seam: &Seam<'_>,
    got: &MethodSig,
    required: &MethodSig,
) -> Result<bool, TypeError> {
    let ctx = seam.ctx();
    let (Some(got), Some(required)) = (
        held(canonical_references(seam, got))?.result,
        held(canonical_references(seam, required))?.result,
    ) else {
        return Ok(false);
    };
    let (required_root, required_path) = root_and_path(ctx, required.origin.origin);
    let Some((PayloadSeg::Subtree, prefix)) = required_path.split_last() else {
        return Ok(false);
    };
    let (got_root, got_path) = root_and_path(ctx, got.origin.origin);
    let within = got_path
        .get(..prefix.len())
        .is_some_and(|path| order::compare_paths(ctx, path, prefix).is_eq());
    let at = |reference: RefType| RefType {
        origin: TypedOrigin {
            origin: required_root,
            ty: reference.origin.ty,
        },
        ..reference
    };
    Ok(order::same_origin(ctx, got_root, required_root)
        && within
        && same_reference(ctx, Some(&at(got)), Some(&at(required))))
}

/// A method's availability clauses with its own binders named by their
/// position, as [`canonical_own_binder_reads`] names them in its signature: a
/// binder an operand's expression reads (`d.is_floating_point()`) as well
/// as a bare one.
pub(super) fn canonical_availability(ctx: &Context, method: &MethodSig) -> Vec<ConstraintKey> {
    let params = method.declared.generator(ctx);
    let params = DeclaredParams::new(ctx, &params);
    let canonical = |binder: &PayloadBinder| {
        (0u64..)
            .zip(params.arguments_params())
            .find(|(_, param)| param.is(binder))
            .map(|(slot, _)| positional_binder(slot))
    };
    let renamed = canonical_binder_refs(ctx, &params);
    (method.availability.iter())
        .map(|constraint| rebound_clause(ctx, *constraint, &canonical, &renamed))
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
    /// An origin of its signature that no `Ty` has.
    pub(super) fn call_method_matches_contract(
        &self,
        method: &MethodSig,
        contract: AstType,
    ) -> Result<bool, TypeError> {
        let (mut types, mut spelled) = method_contract(method, PayloadEnvironment::Default);
        let declared = &method.declared;
        let actual = if contract.generic_func(self.ctx).is_none() {
            let params = declared.generator(self.ctx);
            let params = DeclaredParams::new(self.ctx, &params);
            held(super::origins::infer_bare_references(
                self.ctx,
                (&mut types, &mut spelled),
                &params,
            ))?;
            AstType::function(self.ctx, &types, spelled)
        } else {
            self.function_over(declared, AstType::function(self.ctx, &types, spelled))
        };
        Ok(actual.is_same_contract(self.ctx, contract))
    }
}

/// The types of `method`'s call surface, its receiver excluded, and what it
/// spells beside them, in `environment`.
pub(super) fn method_contract(
    method: &MethodSig,
    environment: PayloadEnvironment,
) -> (SignatureTypes, SpelledContract) {
    let types = SignatureTypes {
        arguments: method.arguments.iter().map(TableType::handle).collect(),
        collector: method.variadic.as_ref().map(TableType::handle),
        keywords: method.kw_variadic.as_ref().map(TableType::handle),
        error: method.error.as_ref().map(TableType::handle),
        result: Some(method.result.handle()),
    };
    let spelled = SpelledContract {
        arguments: SpelledArgument::list(
            &method.names,
            &method.conventions,
            &method.required,
            (method.positional_only, method.keyword_only),
        ),
        collector: method.variadic_convention,
        raises: method.raises,
        returns_reference: method.returns_reference,
        origins: FnOriginMetadata {
            implicit_origins: method.implicit_origins,
            environment,
        },
    };
    (types, spelled)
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
fn canonical_own_binder_reads(seam: &Seam<'_>, method: &MethodSig) -> Result<MethodSig, TypeError> {
    let ctx = seam.ctx();
    let context = ParamContext::shared();
    let mut canonical = ParameterEvaluator::new();
    let mut renames = false;
    for (id, slot) in own_origin_slots(ctx, method) {
        canonical.set_origin_binding(id.0, binder_origin(ctx, slot));
        renames = true;
    }
    let params = method.declared.generator(ctx);
    let params = DeclaredParams::new(ctx, &params);
    for (slot, param) in params.params().iter().enumerate() {
        if param.is_mutability {
            let read = held(seam.param(param.read(ctx)))?;
            let read = context.decl_ref(
                ParamId::new(
                    mojito_types::types::CONTRACT_BINDER_OWNER,
                    CANONICAL_ORIGIN_BASE as usize + slot,
                ),
                &format!("${slot}"),
                read.meta().clone(),
            );
            let (owner, own) = param.id();
            canonical.set_decl_binding(owner, own, held(seam.key(&read))?);
            renames = true;
        }
    }
    if !renames {
        return Ok(method.clone());
    }
    method.clone().with_types(seam, |ty| {
        canonical.rebound_type(ctx, ty.0).map_or(ty, AstType)
    })
}

/// Each of `method`'s own origin binders with the canonical id its place
/// among them gives it, above [`CANONICAL_ORIGIN_BASE`].
fn own_origin_slots(
    ctx: &Context,
    method: &MethodSig,
) -> impl Iterator<Item = (OriginParamId, OriginParamId)> {
    super::origins::declared_origin_binders(ctx, &method.declared)
        .zip(0u32..)
        .map(|(id, index)| (id, OriginParamId(CANONICAL_ORIGIN_BASE + index)))
}

/// Each argument binder of `params`, a method's own, as a reference to its
/// position, the identity [`canonical_own_binder_reads`] and
/// [`canonical_availability`] give it.
fn canonical_binder_refs(ctx: &Context, params: &DeclaredParams<'_>) -> SolvedValues {
    let mut renamed = SolvedValues::default();
    for (slot, param) in (0u64..).zip(params.arguments_params()) {
        // Its type may read the binders before it (`n: StringLiteral[value]`).
        let ty = renamed.rebound_type(ctx, AstType(param.value_type(ctx))).0;
        let node = PayloadNode::DeclRef(positional_binder(slot));
        renamed.bind(
            param.param_id(),
            Uniqued::new(ctx, ParamPayload { ty, node }),
        );
    }
    renamed
}

/// The binder [`canonical_binder_refs`] names an argument binder at `slot` by.
fn positional_binder(slot: u64) -> PayloadBinder {
    PayloadBinder {
        owner: mojito_types::types::CONTRACT_BINDER_OWNER.to_string(),
        slot,
        name: format!("${slot}"),
    }
}

/// `clause` with each binder an operand is renamed by `binder`, and each
/// parameter an operand's expression reads bound by `solved`.
fn rebound_clause(
    ctx: &Context,
    clause: ConstraintKey,
    binder: &dyn Fn(&PayloadBinder) -> Option<PayloadBinder>,
    solved: &SolvedValues,
) -> ConstraintKey {
    let Ok(rebound) = map_operands(ctx, clause, &mut |operand| {
        Ok::<_, std::convert::Infallible>(match operand {
            PayloadOperand::Param(reference) => {
                PayloadOperand::Param(binder(reference).unwrap_or_else(|| reference.clone()))
            }
            PayloadOperand::Expr(expr) => PayloadOperand::Expr(rebound_key(ctx, *expr, solved)),
            other => other.clone(),
        })
    });
    rebound
}

/// `key` with each solved parameter in it bound, and `key` itself where the
/// evaluator refuses.
fn rebound_key(ctx: &Context, key: ParamKey, solved: &SolvedValues) -> ParamKey {
    (solved.evaluator(ctx).rebound_param(ctx, key)).unwrap_or(key)
}

/// [`rebound_key`] of a Rust `operand`.
fn rebound_operand(seam: &Seam<'_>, operand: &ParamExpr, solved: &SolvedValues) -> ParamExpr {
    (seam.key(operand).ok())
        .map(|key| rebound_key(seam.ctx(), key, solved))
        .and_then(|key| seam.param(key).ok())
        .unwrap_or_else(|| operand.clone())
}

/// The `ref` types of `method`, their referents left out, as two methods
/// compare them: its own binders named by position ([`OwnBinders`]), and an
/// implicit origin by the argument whose own it is, since how many precede it
/// differs with what else the two take by address.
///
/// # Errors
///
/// What [`Seam`] refuses.
fn canonical_references(seam: &Seam<'_>, method: &MethodSig) -> Result<CallReferences, String> {
    let ctx = seam.ctx();
    let binders = OwnBinders::of(seam.ctx(), method);
    let references = CallReferences::of_method(seam, method, &|_| false, &|_| Ok(None))?;
    let named = |index: u32| match references.owner(index) {
        Some(CalleeArgument::Receiver) => 0,
        Some(CalleeArgument::Regular(at)) => at as u32 + 1,
        None => index,
    };
    let canonical = |reference: RefType| {
        let origin = substitute_implicit(ctx, reference.origin.origin, &|index| {
            let index = named(index);
            Some(Uniqued::new(
                ctx,
                OriginPayload::Implicit { depth: 0, index },
            ))
        });
        let mutability = (reference.origin.mutability(ctx))
            .ok_or("a reference's origin has a mutability")
            .map(|slot| binders.mutability(seam, &slot))??;
        let ty: TypeHandle = RefType::get(
            ctx,
            AstType::none(ctx).0,
            TypedOrigin::new(ctx, binders.key(seam, origin), mutability),
            reference.address_space,
        )
        .into();
        let mut held = seam
            .held_reference(AstType(ty))
            .ok_or("a reference type exports as one")?;
        held.address_space = binders.address_space(seam, &held.address_space);
        seam.held_ref(&held)
    };
    references.clone().try_map(&canonical)
}

/// Whether two references, their referents left out, are one type, whatever
/// spells the parameters they read.
pub(super) fn same_reference(ctx: &Context, a: Option<&RefType>, b: Option<&RefType>) -> bool {
    let ty = |reference: &RefType| -> TypeHandle {
        let RefType {
            referent,
            origin,
            address_space,
        } = reference.clone();
        RefType::get(ctx, referent, origin, address_space).into()
    };
    match (a, b) {
        (Some(a), Some(b)) => order::same_type(ctx, ty(a), ty(b)),
        (a, b) => a.is_none() && b.is_none(),
    }
}

/// The origins `method`'s view result binds, its own binders named by
/// position ([`OwnBinders`]).
///
/// # Errors
///
/// What [`Seam`] refuses.
fn canonical_view_return(
    seam: &Seam<'_>,
    method: &MethodSig,
) -> Result<Vec<ViewReturnOrigin>, String> {
    use mojito_types::origin::{RefSig, SigOrigin};
    fn contract(
        seam: &Seam<'_>,
        origin: &SigOrigin,
        binders: &OwnBinders<'_>,
    ) -> Result<SigOrigin, String> {
        Ok(match origin {
            SigOrigin::Bound(origin) => {
                SigOrigin::Bound(seam.origin(binders.key(seam, seam.origin_key(origin)?))?)
            }
            SigOrigin::Projected(base, path) => SigOrigin::Projected(
                Box::new(contract(seam, base, binders)?),
                binders.path(seam, path),
            ),
            SigOrigin::Union(members) => SigOrigin::Union(
                (members.iter())
                    .map(|member| contract(seam, member, binders))
                    .collect::<Result<_, _>>()?,
            ),
            other => other.clone(),
        })
    }
    let binders = OwnBinders::of(seam.ctx(), method);
    (method.view_return.iter())
        .map(|view| {
            Ok(ViewReturnOrigin {
                sig: RefSig {
                    origin: contract(seam, &view.sig.origin, &binders)?,
                    mutability: seam.mutability(
                        &binders.mutability(seam, &seam.mutability_slot(&view.sig.mutability)?)?,
                    )?,
                    address_space: binders.address_space(seam, &view.sig.address_space),
                },
                ..view.clone()
            })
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
    origins: HashMap<OriginParamId, OriginParamId>,
    values: SolvedValues,
}

impl<'m> OwnBinders<'m> {
    fn of(ctx: &Context, method: &'m MethodSig) -> Self {
        let params = method.declared.generator(ctx);
        Self {
            method,
            origins: own_origin_slots(ctx, method).collect(),
            values: canonical_binder_refs(ctx, &DeclaredParams::new(ctx, &params)),
        }
    }

    fn key(&self, seam: &Seam<'_>, origin: OriginKey) -> OriginKey {
        let ctx = seam.ctx();
        let renumbered = super::origins::substitute_origin_params(ctx, origin, &|id| {
            (self.origins.get(&id)).map(|id| Uniqued::new(ctx, OriginPayload::Binder(id.0)))
        });
        super::origins::bind_origin_operands(ctx, renumbered, &self.values)
    }

    fn path(
        &self,
        seam: &Seam<'_>,
        path: &[mojito_types::origin::OriginSeg],
    ) -> Vec<mojito_types::origin::OriginSeg> {
        mojito_types::origin::try_map_path_exprs(path, &mut |operand| {
            Ok(rebound_operand(seam, operand, &self.values))
        })
        .unwrap_or_else(|_| path.to_vec())
    }

    fn mutability(
        &self,
        seam: &Seam<'_>,
        mutability: &OriginMutSlot,
    ) -> Result<OriginMutSlot, String> {
        let own = super::mutability_binder(seam, mutability).and_then(|binder| {
            let params = self.method.declared.generator(seam.ctx());
            (DeclaredParams::new(seam.ctx(), &params).params().iter())
                .position(|param| param.has_id(&binder.id))
        });
        let Some(slot) = own else {
            return Ok(mutability.clone());
        };
        let canonical = ParamRef {
            id: ParamId::new(
                mojito_types::types::CONTRACT_BINDER_OWNER,
                CANONICAL_ORIGIN_BASE as usize + slot,
            ),
            name: format!("${slot}").into(),
        };
        seam.key(&canonical.mutability_read())
            .map(OriginMutSlot::Expr)
    }

    fn address_space(
        &self,
        seam: &Seam<'_>,
        space: &mojito_types::types::AddressSpaceSlot,
    ) -> mojito_types::types::AddressSpaceSlot {
        use mojito_types::types::AddressSpaceSlot;
        match space {
            AddressSpaceSlot::Expr(expr) => {
                AddressSpaceSlot::Expr(rebound_operand(seam, expr, &self.values))
            }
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
