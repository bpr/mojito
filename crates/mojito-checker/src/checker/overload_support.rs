//! Overload and signature support: canonical generic signatures,
//! callable identity/equivalence, lowered names, transfer-effect
//! wrapping, ranking, and overload selection.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangMethod;
use mojito_types::types::TyKind;
pub use mojito_types::types::canonical_generic_signature;
use mojito_types::types::{FuncTy, GenericFuncTy};

/// Whether control can leave the owned iterator before exhaustion. A `break`
/// belongs to the nearest loop, while return/raise escape through every nested
/// loop. This is used only when residual elements cannot be deleted implicitly.
pub(super) fn block_can_escape_owned_iteration(statements: &[Stmt], nested_loops: usize) -> bool {
    statements.iter().any(|statement| match &statement.kind {
        StmtKind::Break => nested_loops == 0,
        StmtKind::Return(_) | StmtKind::Raise(_) => true,
        StmtKind::If { branches, orelse } | StmtKind::ComptimeIf { branches, orelse } => {
            branches
                .iter()
                .any(|(_, body)| block_can_escape_owned_iteration(body, nested_loops))
                || orelse
                    .as_ref()
                    .is_some_and(|body| block_can_escape_owned_iteration(body, nested_loops))
        }
        StmtKind::While { body, orelse, .. } | StmtKind::For { body, orelse, .. } => {
            block_can_escape_owned_iteration(body, nested_loops + 1)
                || orelse
                    .as_ref()
                    .is_some_and(|body| block_can_escape_owned_iteration(body, nested_loops))
        }
        StmtKind::Try {
            body,
            handlers,
            orelse,
            finalbody,
        } => {
            block_can_escape_owned_iteration(body, nested_loops)
                || handlers
                    .iter()
                    .any(|clause| block_can_escape_owned_iteration(&clause.body, nested_loops))
                || orelse
                    .as_ref()
                    .is_some_and(|body| block_can_escape_owned_iteration(body, nested_loops))
                || finalbody
                    .as_ref()
                    .is_some_and(|body| block_can_escape_owned_iteration(body, nested_loops))
        }
        StmtKind::With { body, .. }
        | StmtKind::Scope(body)
        | StmtKind::Guard { orelse: body, .. } => {
            block_can_escape_owned_iteration(body, nested_loops)
        }
        // Nested declarations do not execute as part of the loop body.
        StmtKind::Def { .. } | StmtKind::Struct { .. } | StmtKind::Trait { .. } => false,
        _ => false,
    })
}

/// The required kind/type of a trait `comptime NAME: Annotation` member.
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) enum CtMemberReq {
    /// A compile-time value whose value type must match this type. A
    /// parameterized one (`comptime get[idx: Int]: Int`) is typed, as
    /// upstream types it, by the generator type `__generator_type[idx: Int]
    /// Int` ([`TyKind::Generator`]), which a conformer's member converts to
    /// position by position, names aside.
    Value(Ty),
    /// A compile-time type value whose type must conform to these trait bounds.
    /// `params` is non-empty for a parameterized associated type such as
    /// `comptime IteratorType[iterable_mut: Bool, //, iterable_origin:
    /// Origin[mut=iterable_mut]]: Iterator`; the raw `TypeParam`s are retained
    /// (rather than classified `ParamDecl`s) because `classify_params` erases
    /// origin parameters, which the application arity check needs.
    Type {
        bounds: Vec<String>,
        params: Vec<mojito_ast::ast::TypeParam>,
    },
}

pub(super) enum OverloadSelect {
    NoMatch,
    Ambiguous,
}

/// One call-compatible member of a free-function overload set.
pub(super) struct CallableOverloadMatch {
    pub(super) ret: Ty,
    pub(super) score: usize,
    pub(super) target: String,
    /// The candidate's index in its overload set. Two templates may share a
    /// lowered symbol, so the symbol alone does not name the selection.
    pub(super) index: usize,
    pub(super) error: Option<Ty>,
    /// [`owned_parameters`] of the candidate.
    pub(super) owned: Vec<bool>,
    /// [`owned_arguments`] of the call against the candidate.
    pub(super) owned_arguments: Vec<bool>,
    /// How many arguments with a lane (`simd_shape`) the candidate binds to a
    /// bare type parameter rather than through a `SIMD` pattern.
    pub(super) simd_erasures: usize,
}

/// A deliberately small implication relation for declaration availability,
/// where `implies` answers whether conformance to one trait proves
/// conformance to another, as a checker knowing the declared refinements
/// answers (`Comparable` proves `Equatable`). It proves only facts which are
/// syntactically present in a positive conjunction (plus exact
/// predicates). In particular it does not turn a failed symbolic
/// evaluation, a negation, or either arm of a disjunction into an
/// assumption.
pub(super) fn constraint_implies_by(
    premise: &GenericConstraint,
    consequence: &GenericConstraint,
    implies: &dyn Fn(&str, &str) -> bool,
) -> bool {
    if let GenericConstraint::WithMessage(condition, _) = premise {
        return constraint_implies_by(condition, consequence, implies);
    }
    if let GenericConstraint::WithMessage(condition, _) = consequence {
        return constraint_implies_by(premise, condition, implies);
    }
    if same_proposition(premise, consequence)
        || matches!(consequence, GenericConstraint::Bool(true))
    {
        return true;
    }
    match (premise, consequence) {
        (
            GenericConstraint::Conforms {
                operand: known,
                trait_name: available,
            },
            GenericConstraint::Conforms {
                operand: needed,
                trait_name: required,
            },
        ) if known == needed => implies(available, required),
        (_, GenericConstraint::And(left, right)) => {
            constraint_implies_by(premise, left, implies)
                && constraint_implies_by(premise, right, implies)
        }
        (GenericConstraint::And(left, right), _) => {
            constraint_implies_by(left, consequence, implies)
                || constraint_implies_by(right, consequence, implies)
        }
        _ => false,
    }
}

/// Whether `premise` guarantees that `binder` conforms to `required`: of the
/// type itself, or of every element when `binder` is a pack
/// (`conforms_to(Ts.values, Trait)`), where `implies` answers whether one
/// trait proves another.
pub(super) fn binder_conformance_assumed(
    binder: &ParamRef,
    required: &str,
    premise: &GenericConstraint,
    implies: &dyn Fn(&str, &str) -> bool,
) -> bool {
    match premise {
        GenericConstraint::WithMessage(condition, _) => {
            binder_conformance_assumed(binder, required, condition, implies)
        }
        GenericConstraint::Conforms {
            operand,
            trait_name,
        } => {
            operand.binder() == Some(binder)
                && (trait_name == required || implies(trait_name, required))
        }
        GenericConstraint::And(left, right) => {
            binder_conformance_assumed(binder, required, left, implies)
                || binder_conformance_assumed(binder, required, right, implies)
        }
        _ => false,
    }
}

/// Whether the trivial-lifecycle predicate `available` proves the
/// lifecycle trait `required` it makes trivial. The traits' own
/// refinements are [`mojito_types::conformance::refines`]'s.
pub(super) fn builtin_trait_implies(available: &str, required: &str) -> bool {
    matches!(
        (available, required),
        ("IsTriviallyMovable", "Movable")
            | ("IsTriviallyCopyable", "Copyable" | "ImplicitlyCopyable")
            | ("IsTriviallyDeinitable", "Deinitable")
    )
}

/// Fold a clause list into one right-nested conjunction for truth-only
/// operations such as implication. Storage keeps the un-folded list so each
/// clause retains its own diagnostic message.
pub(super) fn fold_constraint_conjunction(constraints: &[GenericConstraint]) -> GenericConstraint {
    let mut folded: Option<GenericConstraint> = None;
    for constraint in constraints.iter().rev() {
        folded = Some(match folded {
            None => constraint.clone(),
            Some(rest) => GenericConstraint::And(Box::new(constraint.clone()), Box::new(rest)),
        });
    }
    folded.unwrap_or(GenericConstraint::Bool(true))
}

pub(super) fn canonical_generic_parameter_shape(
    decls: &[ParamDecl],
    params: &[Ty],
    variadic: Option<&Ty>,
    kw_variadic: Option<&Ty>,
) -> (Vec<ParamDecl>, Vec<Ty>, Option<Ty>, Option<Ty>) {
    let mut signature = params.to_vec();
    let variadic_index = variadic.map(|parameter| {
        let index = signature.len();
        signature.push(parameter.clone());
        index
    });
    let kw_variadic_index = kw_variadic.map(|parameter| {
        let index = signature.len();
        signature.push(parameter.clone());
        index
    });
    let (decls, signature) =
        canonical_generic_signature(&ParamDecl::argument_view(decls), &signature);
    (
        decls,
        signature[..params.len()].to_vec(),
        variadic_index.map(|index| signature[index].clone()),
        kw_variadic_index.map(|index| signature[index].clone()),
    )
}

pub(super) fn callable_parameter_count(ty: &Ty) -> Option<usize> {
    match ty.kind() {
        TyKind::Func(func) => Some(func.params.len()),
        TyKind::GenericFunc(generic) => {
            let GenericFuncTy {
                func: FuncTy { params, .. },
                ..
            } = &**generic;
            Some(params.len())
        }
        _ => None,
    }
}

pub(super) const fn method_arity_range(sig: &MethodSig) -> (usize, usize) {
    (sig.params.len(), sig.params.len())
}

/// Overload identity works at the mangled-symbol level: two parameter lists
/// are the same overload when every parameter type mangles identically. The
/// compile-time `StringLiteral` and the nominal stdlib `String` are distinct
/// keys, so a pair differing only in that type is a legal overload set (a
/// literal argument selects the exact `StringLiteral` member).
pub(super) fn symbol_equivalent_params(a: &[Ty], b: &[Ty]) -> bool {
    a == b
}

/// Current Mojo overloads a free function on a read versus an owned (`var`)
/// parameter of the same type, so ownership is part of callable identity.
pub(super) fn same_callable_signature(a: &Ty, b: &Ty) -> bool {
    owned_parameters(a) == owned_parameters(b)
        && mojito_symbol::symbol::VariadicKey::from_callable(a)
            .map(|collector| collector.position())
            == mojito_symbol::symbol::VariadicKey::from_callable(b)
                .map(|collector| collector.position())
        && match (a.kind(), b.kind()) {
            (TyKind::Func(a), TyKind::Func(b)) => {
                symbol_equivalent_params(&a.params, &b.params)
                    && a.variadic == b.variadic
                    && a.kw_variadic == b.kw_variadic
            }
            (TyKind::GenericFunc(a), TyKind::GenericFunc(b)) => {
                canonical_generic_parameter_shape(
                    &a.decls,
                    &a.params,
                    a.variadic.as_ref(),
                    a.kw_variadic.as_ref(),
                ) == canonical_generic_parameter_shape(
                    &b.decls,
                    &b.params,
                    b.variadic.as_ref(),
                    b.kw_variadic.as_ref(),
                )
            }
            _ => false,
        }
}

/// Bundled collection mutators store an argument into `self` through
/// pointer intrinsics the body-level store rule cannot see; their transfer
/// effects are seeded here (the declared-metadata pattern used for interior
/// projections) instead of inferred from bodies.
pub(super) fn seeded_transfer_effects()
-> HashMap<String, Vec<mojito_checked::checked::TransferEffect>> {
    use mojito_types::origin::SigOrigin;
    let effect = |src: usize| {
        vec![mojito_checked::checked::TransferEffect {
            dest: SigOrigin::Self_,
            src: SigOrigin::Param(src),
            // `var` element parameters own a moved value: only carried
            // loans transfer, never the parameter slot's own storage.
            src_is_place: false,
            mutable: true,
        }]
    };
    HashMap::from([
        (LangMethod::ListAppend.symbol().to_string(), effect(0)),
        (LangMethod::ListInsert.symbol().to_string(), effect(1)),
    ])
}

pub(super) fn place_root_name(expr: &Expr) -> Option<&str> {
    match &expr.kind {
        ExprKind::Identifier(name) => Some(name),
        ExprKind::Member { object, .. }
        | ExprKind::Index { object, .. }
        | ExprKind::MultiIndex { object, .. } => place_root_name(object),
        _ => None,
    }
}

/// Whether an argument hands over a value the callee may own: an explicit
/// transfer `x^` or an rvalue, never a place.
pub(super) fn argument_is_owned(argument: &Expr) -> bool {
    matches!(argument.kind, ExprKind::Transfer(_)) || place_root_name(argument).is_none()
}

/// The lowered symbol the checker records as the resolved callee of an
/// overloaded free-function call — formatted by the canonical symbol module so
/// it names exactly the `MirFunction` the MIR emits for that definition.
pub(super) fn callable_lowered_name(name: &str, ty: &Ty) -> Option<String> {
    let FuncTy {
        params,
        names,
        variadic,
        kw_variadic,
        conventions,
        ..
    } = ty.callable()?;
    // Declaration order, as the definition side spells it: every regular
    // parameter after the collector is keyword-only.
    let collector_position = mojito_symbol::symbol::VariadicKey::from_callable(ty)
        .map_or(params.len(), |collector| collector.position())
        .min(params.len());
    let signature_types: Vec<_> = params[..collector_position]
        .iter()
        .chain(variadic.iter())
        .chain(&params[collector_position..])
        .collect();
    Some(function_parts_symbol(
        name,
        SignatureParts {
            types: signature_types,
            kw_variadic: kw_variadic.as_ref(),
            keyword_names: names[collector_position..].to_vec(),
            decls: ty
                .as_generic_func()
                .map_or(&[][..], |generic| &generic.decls),
            custom_receiver: None,
            generated: false,
        },
        conventions,
    ))
}

/// The facts of a typed signature its overload symbol spells: its
/// parameter types in declared order, a positional collector's element at
/// its position, its keyword collector's element, its keyword-only
/// parameters' names, and its compile-time parameters.
pub(super) struct SignatureParts<'a> {
    pub(super) types: Vec<&'a Ty>,
    pub(super) kw_variadic: Option<&'a Ty>,
    pub(super) keyword_names: Vec<String>,
    pub(super) decls: &'a [ParamDecl],
    /// A method's custom receiver type ([`MethodSig`]'s `custom_self`).
    pub(super) custom_receiver: Option<&'a Ty>,
    /// Whether it is a trait default's wrapper beside a same-shape own
    /// member ([`MethodSig`]'s `generated`).
    pub(super) generated: bool,
}

/// The overload symbol of free function `name` over `parts`, its regular
/// parameters' declared `conventions` telling an owned one.
pub(super) fn function_parts_symbol(
    name: &str,
    parts: SignatureParts<'_>,
    conventions: &[Option<mojito_ast::ast::ArgConvention>],
) -> String {
    let signature = mojito_symbol::symbol::SignatureKey::from_tys(parts.types)
        .with_kw_variadic(parts.kw_variadic)
        .with_keyword_names(parts.keyword_names)
        .with_owned_params(conventions)
        .with_parameter_names(explicit_parameter_names(parts.decls));
    mojito_symbol::symbol::function_symbol(name, &signature)
}

/// The overload symbol of method `method` of `type_name` over `parts`, its
/// struct's instance type `self_ty` spelled `Self`, its receiver, when it
/// `has_self`, taken by `self_convention`.
pub(super) fn method_parts_symbol(
    type_name: &str,
    method: &str,
    parts: SignatureParts<'_>,
    self_ty: Option<&Ty>,
    has_self: bool,
    self_convention: Option<mojito_ast::ast::ArgConvention>,
) -> String {
    let signature = mojito_symbol::symbol::SignatureKey::from_tys_with_self(parts.types, self_ty)
        .with_kw_variadic(parts.kw_variadic)
        .with_keyword_names(parts.keyword_names)
        .with_parameter_names(explicit_parameter_names(parts.decls))
        .with_custom_receiver(parts.custom_receiver, self_ty)
        .with_generated(parts.generated);
    if mojito_symbol::symbol::receiver_overloaded_method(method) {
        if has_self {
            mojito_symbol::symbol::receiver_method_symbol(
                type_name,
                method,
                self_convention,
                &signature,
            )
        } else {
            mojito_symbol::symbol::static_method_symbol(type_name, method, &signature)
        }
    } else {
        mojito_symbol::symbol::method_symbol(type_name, method, &signature)
    }
}

/// The lowered symbol of an overloaded method/constructor resolution, likewise
/// canonical. `sig.params` are the declared parameter types with `Self`
/// substituted to the enclosing struct at declaration time; `self_ty` (the
/// receiver struct's instance type) canonicalizes those occurrences back to
/// `Self`, so the key matches the MIR definition side, which mangles the bare
/// `Self` annotation. Pass `None` for abstract trait dispatch, whose `sig`
/// parameters retain `TyKind::SelfType` and already spell `Self`.
pub(super) fn method_lowered_name(
    type_name: &str,
    method: &str,
    sig: &MethodSig,
    self_ty: Option<&Ty>,
) -> String {
    // The variadic element participates in overload identity at its declared
    // position (the MIR symbol walks parameters in source order).
    let mut signature_types: Vec<&Ty> = sig.params.iter().collect();
    if let Some(element) = sig.variadic.as_ref() {
        let index = sig
            .variadic_index
            .unwrap_or(signature_types.len())
            .min(signature_types.len());
        signature_types.insert(index, element);
    }
    let keyword_names = match sig.keyword_only {
        Some(index) => sig.names[index..].to_vec(),
        None => Vec::new(),
    };
    method_parts_symbol(
        type_name,
        method,
        SignatureParts {
            types: signature_types,
            kw_variadic: sig.kw_variadic.as_ref(),
            keyword_names,
            decls: &sig.decls(),
            custom_receiver: sig.custom_self.as_ref(),
            generated: sig.generated,
        },
        self_ty,
        sig.has_self,
        sig.self_convention,
    )
}

/// The names a call may bind in brackets, as the declaration side spells
/// them (a pack's with its leading `*`): every argument binder
/// ([`ParamDecl::argument_binders`]) after the `//` infer-only marker.
pub(super) fn explicit_parameter_names(decls: &[ParamDecl]) -> impl Iterator<Item = &str> {
    ParamDecl::argument_binders(decls)
        .filter(|decl| {
            !matches!(
                decl,
                ParamDecl::Type {
                    infer_only: true,
                    ..
                } | ParamDecl::Value {
                    infer_only: true,
                    ..
                }
            )
        })
        .map(ParamDecl::name)
}

/// The lowered symbol of registered method `sig` of `type_name`, which a
/// call selecting it names: the overload's canonical symbol when its
/// registration qualified it ([`MethodSig::overload`]), its name one of a
/// prescanned overload set, else the plain `{type}.{method}`, as MIR
/// declares it. A name's registered signatures do not decide it: a stub an
/// own member suppressed counts in the set and registers nothing.
pub(super) fn selected_method_symbol(
    type_name: &str,
    method: &str,
    sig: &MethodSig,
    self_ty: Option<&Ty>,
) -> String {
    if sig.overload.is_some() {
        method_lowered_name(type_name, method, sig, self_ty)
    } else {
        format!("{type_name}.{method}")
    }
}

/// The raw-slot operations on `Pointer` are an implementation privilege,
/// not source-language API. Linked expressions retain their exact source path;
/// only files physically shipped in the compiler's collection library receive
/// the checked adjustment that can lower these operations.
pub(super) fn is_bundled_collection_source(source: Option<&str>) -> bool {
    let (Some(root), Some(source)) = (mojito_module::module::bundled_root(), source) else {
        return false;
    };
    let stdlib = root.join("stdlib");
    let source = Path::new(stamped_source_module(source));
    source == stdlib.join("std/collections/list.mojo")
        || source == stdlib.join("list.mojo")
        || source == stdlib.join("std/collections/dict.mojo")
        || source == stdlib.join("dict.mojo")
        || source == stdlib.join("std/collections/array.mojo")
        || source == stdlib.join("std/collections/optional.mojo")
        || source == stdlib.join("optional.mojo")
        || source == stdlib.join("std/memory/alloc.mojo")
        || source == stdlib.join("std/memory/owned_pointer.mojo")
}

/// The source a struct declaration belongs to for the bundled-crossing gate:
/// its module, or — for a specialized variadic struct, whose top-level
/// module is cleared so its per-accessor source tags survive — the stamped
/// source of its first method body statement.
pub(super) fn bundled_struct_source<'a>(
    module: Option<&'a str>,
    methods: &'a [mojito_ast::ast::Method],
) -> Option<&'a str> {
    module.or_else(|| {
        methods.iter().find_map(|method| {
            method
                .body
                .first()
                .and_then(|statement| statement.module.as_deref())
        })
    })
}

/// Static `Pointer[T, MutUntrackedOrigin].alloc[_aligned]` is the compiler's heap primitive,
/// retired from source-language API by the current layout-based model (the
/// audited head rejects it). The `std/memory/` package modules `alloc.mojo`,
/// the allocation crossing, and `owned_pointer.mojo` are the bundled
/// crossing; every other module — stdlib included — allocates through
/// `std.memory.alloc`. `std/utils/variant.mojo` is the second crossing: the
/// self-hosted `Variant` names the compiler-private `__VariantStorage`.
/// A specialization's source tag still belongs to its crossing module.
pub(super) fn is_bundled_stdlib_source(source: Option<&str>) -> bool {
    let (Some(root), Some(source)) = (mojito_module::module::bundled_root(), source) else {
        return false;
    };
    let stdlib = root.join("stdlib");
    let source = Path::new(stamped_source_module(source));
    source == stdlib.join("std/memory/alloc.mojo")
        || source == stdlib.join("std/memory/owned_pointer.mojo")
        || source == stdlib.join("std/utils/variant.mojo")
}

/// The bundled modules whose `ref[self]` accessors read a compiler-private
/// storage field (`Tuple`'s `__RuntimeTuple`, `Variant`'s
/// `__VariantStorage`) where upstream reaches
/// the same storage through a raw pointer carrying `self`'s origin, or, as
/// `VariadicList`'s does, an element through an untracked pointer where
/// upstream's result names the elements' origin. Their returns keep the
/// owner's origin.
pub(super) fn is_bundled_private_storage_source(source: Option<&str>) -> bool {
    let (Some(root), Some(source)) = (mojito_module::module::bundled_root(), source) else {
        return false;
    };
    let stdlib = root.join("stdlib");
    let source = Path::new(stamped_source_module(source));
    source == stdlib.join("std/builtin/tuple.mojo")
        || source == stdlib.join("std/builtin/_enum.mojo")
        || source == stdlib.join("std/builtin/variadics.mojo")
        || source == stdlib.join("std/utils/variant.mojo")
}

/// The bundled modules that spell upstream's `lit.ownership.mark_initialized`
/// and `lit.ownership.mark_destroyed`: those reaching compiler-private storage
/// ([`is_bundled_private_storage_source`]); `std/simd.mojo`,
/// `std/utils/static_tuple.mojo`, `std/memory/maybe_uninit.mojo`, and
/// `std/collections/array.mojo`, whose initializers declare `out self`
/// initialized before writing it; and
/// `std/memory/memory.mojo`, whose `forget_deinit` ends its owned argument
/// without a deinitializer.
pub(super) fn is_bundled_ownership_marker_source(source: Option<&str>) -> bool {
    is_bundled_private_storage_source(source)
        || mojito_module::module::bundled_root()
            .zip(source)
            .is_some_and(|(root, source)| {
                let module = Path::new(stamped_source_module(source));
                [
                    "stdlib/std/simd.mojo",
                    "stdlib/std/utils/static_tuple.mojo",
                    "stdlib/std/memory/maybe_uninit.mojo",
                    "stdlib/std/memory/memory.mojo",
                    "stdlib/std/collections/array.mojo",
                ]
                .iter()
                .any(|path| module == root.join(path))
            })
}

/// The bundled `std/builtin/variadics.mojo`, whose `ParameterList` and
/// `TypeList` alone read a raw parameter list's size and elements, and whose
/// `ParameterList` alone addresses its static elements.
pub(super) fn is_bundled_variadics_source(source: Option<&str>) -> bool {
    let (Some(root), Some(source)) = (mojito_module::module::bundled_root(), source) else {
        return false;
    };
    Path::new(stamped_source_module(source)) == root.join("stdlib/std/builtin/variadics.mojo")
}

/// The bundled `std/builtin/string_literal.mojo` and `std/string.mojo`,
/// whose `StringLiteral.ptr` and `StaticString(_kgen)` alone read a
/// `!kgen.string`'s address as a `Pointer` (upstream's `pop.string.address`
/// gives the `!kgen.pointer` its `Pointer` wraps).
pub(super) fn is_bundled_kgen_string_source(source: Option<&str>) -> bool {
    let (Some(root), Some(source)) = (mojito_module::module::bundled_root(), source) else {
        return false;
    };
    let module = Path::new(stamped_source_module(source));
    module == root.join("stdlib/std/builtin/string_literal.mojo")
        || module == root.join("stdlib/std/string.mojo")
}

/// Whether a source belongs to a bundled standard-library module, directly or
/// through a specialization tag layered on its path.
///
/// A generic-struct instance reached only from there is not recorded as a
/// fact of the program: the instances a user-reachable body reaches through
/// its storage and signatures are minted by the elaborator itself.
pub fn is_bundled_module_source(source: Option<&str>) -> bool {
    let (Some(root), Some(source)) = (mojito_module::module::bundled_root(), source) else {
        return false;
    };
    Path::new(stamped_source_module(source)).starts_with(root.join("stdlib"))
}

/// `source` as a compiled package spells it wherever it is installed:
/// relative to the bundled library's root when it is a library source, as
/// is.
pub(super) fn library_relative(source: &str) -> std::borrow::Cow<'_, str> {
    mojito_module::module::bundled_root()
        .and_then(|root| {
            Path::new(source)
                .strip_prefix(root.join("stdlib"))
                .ok()
                .map(|relative| relative.display().to_string().into())
        })
        .unwrap_or_else(|| source.into())
}

/// The module path beneath a specialization source tag: a specialized
/// variadic struct, its unrolled accessors, and a per-instantiation method
/// clone are stamped `<module>$<instance>…`, and keep the module's
/// privileges.
fn stamped_source_module(source: &str) -> &str {
    source.split('$').next().unwrap_or(source)
}

/// View a statement as a struct declaration, for the order-independent
/// declaration pre-passes and the source-order walk alike.
/// The declaration view of a struct statement. `shell` marks a template
/// that checks only per specialization as a shell — source validation's
/// counterpart of the elaborator's own shell marking.
pub(super) fn struct_declaration(stmt: &Stmt) -> Option<StructDeclaration<'_>> {
    let StmtKind::Struct {
        name,
        type_params,
        conforms,
        callable_conformance,
        conformance_conditions,
        conformance_opt_outs,
        where_clauses,
        fields,
        associated,
        methods,
        fieldwise_init,
        decorators,
        enum_cases,
    } = &stmt.kind
    else {
        return None;
    };
    Some(StructDeclaration {
        module: &stmt.module,
        name,
        type_params,
        conforms,
        callable_conformance,
        conformance_conditions,
        conformance_opt_outs,
        where_clauses,
        fields,
        associated,
        methods,
        fieldwise_init: *fieldwise_init,
        decorators,
        enum_cases: enum_cases.as_deref(),
    })
}

/// Merge a callable's committed transfer effects into a function type taken
/// as a value, so an indirect call replays them from the type itself. Union,
/// never replacement: a rebake after the entry grew keeps earlier effects.
pub(super) fn with_transfer_effects(
    mut callable: Ty,
    effects: &[mojito_checked::checked::TransferEffect],
) -> Ty {
    let missing = callable.callable().is_some_and(|func| {
        effects
            .iter()
            .any(|effect| !func.transfers.0.contains(effect))
    });
    if missing {
        callable.update(|kind| {
            if let Some(FuncTy { transfers, .. }) = kind.callable_mut() {
                for effect in effects {
                    if !transfers.0.contains(effect) {
                        transfers.0.push(effect.clone());
                    }
                }
            }
        });
    }
    callable
}

/// The transfer effects carried by a callable value's checked type (empty
/// for non-callables and for contracts that never had effects baked).
pub(super) fn contract_transfer_effects(ty: &Ty) -> &[mojito_checked::checked::TransferEffect] {
    callable_contract_ty(ty)
        .and_then(Ty::callable)
        .map_or(&[], |func| &func.transfers.0)
}

pub(super) fn with_callable_environment(
    mut callable: Ty,
    environment: mojito_types::origin::CallableEnvironment,
) -> Ty {
    if callable.callable().is_some() {
        callable.update(|kind| {
            if let Some(func) = kind.callable_mut() {
                func.environment = environment;
            }
        });
    }
    callable
}

pub(super) fn overload_rank(
    conversions: usize,
    variadic: bool,
    signature_len: usize,
    generic: bool,
) -> usize {
    const SIGNATURE_LENGTH_MAX: usize = 255;
    conversions * LITERAL_DEFAULT_RANK
        + usize::from(variadic) * VARIADIC_RANK
        + signature_len.min(SIGNATURE_LENGTH_MAX) * SIGNATURE_LENGTH_RANK
        + usize::from(generic)
}

/// [`overload_rank`] of a candidate declaring no compile-time parameters,
/// whose parameter types `params` may still leave origins to inference
/// ([`inferred_origin_count`]).
pub(super) fn concrete_overload_rank(conversions: usize, variadic: bool, params: &[Ty]) -> usize {
    let inferred = inferred_origin_count(params);
    overload_rank(conversions, variadic, inferred, inferred > 0)
}

/// How many origins `params` leave to inference without the signature
/// declaring them (`suffix: StringSpan`): upstream's auto-parameterization
/// makes each the callee's own inferred parameter, so a candidate taking one
/// ranks as generic beside a concrete candidate taking the same argument
/// through as many conversions, as `Path / "sub"` selects
/// `__truediv__(self, suffix: Self)` over `__truediv__(self, suffix:
/// StringSlice)`.
pub(super) fn inferred_origin_count(params: &[Ty]) -> usize {
    fn count(ty: &Ty) -> usize {
        match ty.kind() {
            struct_ty if let Some((_, arguments)) = struct_ty.as_non_pointer_struct() => arguments
                .iter()
                .map(|argument| match argument {
                    TyArg::Ty(ty) => count(ty),
                    TyArg::Origin(mojito_types::origin::Origin::Unbound, ..) => 1,
                    _ => 0,
                })
                .sum(),
            _ => 0,
        }
    }
    params.iter().map(count).sum()
}

/// How one candidate binds a call's arguments. A place handed to a `var`
/// parameter must be copied, and current Mojo charges that copy on every
/// candidate: `h(s)` selects `h[T: Writable](a: T)` over `h(var a: String)`,
/// while `h(String("t"))` selects the `var` one. The copy ranks below one
/// conversion and below the variadic bit, and above the signature length.
///
/// On a fixed-arity candidate, each argument a `ref` parameter binds ranks
/// next, below a copy and above the signature length: the pin selects
/// `f[T](x: T)` over `f(ref x: Int)` for `f(i)`, `f[S:
/// TrivialRegisterPassable, //, D](x: S)` over `f[S: AnyType, //, D](ref x:
/// S)` (upstream's two `rebind`s), and for a place `f(ref x: String)` over
/// `f(var x: String)`, whose copy ranks higher; a conversion outranks it, so
/// `ref x: Int` beats `x: Float64` for an `Int`.
///
/// The remaining terms decide between variadic candidates tied on every other
/// rank term, in order: a collector that takes at least one argument (which
/// outranks the copies); then more arguments bound by value; then fewer `ref`
/// parameters, which the pin ranks below the by-value term in a pack:
/// `f(x, y, x, x)` selects `f(a, ref b, c, *rest)` over `f(a, *rest)`. An
/// argument is bound by value when a read parameter of a trivially
/// register-passable type takes it, or a `var` parameter of any other type
/// takes a non-literal rvalue. So `f(1, 2, 3)` selects `f(a, b: Int, *rest)`
/// over `f(a, *rest)`, `f(1, 2)` selects `f(a, *rest)` because the other's
/// collector would be empty, and `f(1, s, 3)` is ambiguous beside `f(a, b:
/// String, *rest)`: a `String` binds by reference either way.
///
/// The collector and by-value terms stay variadic-only because the pin
/// follows different rules outside a pack: it selects `h(var a: Int)` for
/// `h(x + 1)` beside `h[T: Writable](a: T)`, where the by-value term would
/// select the generic candidate, and it accepts `q(7)` beside a read
/// overload, where the undecided rule would report ambiguity.
pub(super) struct ArgumentBinding {
    collector: Option<usize>,
    copies: usize,
    by_value: usize,
    refs: usize,
    undecided: bool,
}

impl ArgumentBinding {
    /// A binding for a candidate whose `*args` collector takes `collector`
    /// arguments, or `None` for a candidate that has no collector.
    pub(super) const fn new(collector: Option<usize>) -> Self {
        Self {
            collector,
            copies: 0,
            by_value: 0,
            refs: 0,
            undecided: false,
        }
    }

    /// Record one argument bound to a regular parameter of the given
    /// convention, whose resolved type is or is not trivially
    /// register-passable. A trivial value handed to a `var` parameter from
    /// anything but a place follows no rule the pinned Mojo lets a probe
    /// recover, so it leaves the candidate undecided.
    pub(super) fn bind(
        &mut self,
        convention: Option<ArgConvention>,
        trivial: bool,
        argument: &Expr,
    ) {
        self.bind_value(
            convention,
            trivial,
            argument_is_owned(argument),
            is_literal(argument),
        );
    }

    /// [`Self::bind`] for an argument known by whether it hands over a value
    /// the callee may own ([`argument_is_owned`]) and whether it is a
    /// literal, rather than by its expression.
    pub(super) fn bind_value(
        &mut self,
        convention: Option<ArgConvention>,
        trivial: bool,
        owned: bool,
        literal: bool,
    ) {
        match convention {
            None | Some(ArgConvention::Imm) => self.by_value += usize::from(trivial),
            Some(ArgConvention::Var) if !owned => self.copies += 1,
            Some(ArgConvention::Var) if trivial => self.undecided = true,
            Some(ArgConvention::Var) => self.by_value += usize::from(!literal),
            Some(ArgConvention::Ref) => self.refs += 1,
            Some(ArgConvention::Mut | ArgConvention::Out | ArgConvention::Deinit) => {}
        }
    }

    /// The rank this binding adds: the copies, which rank above the
    /// signature length on every candidate; the `ref` bindings, which rank
    /// there on a fixed-arity candidate and below the by-value term on a
    /// variadic one; and the collector and by-value terms a variadic
    /// candidate alone pays, below the signature length and above the
    /// generic bit. The variadic bit already separates a variadic candidate
    /// from a fixed-arity one, so the two placements never meet.
    pub(super) fn rank(&self) -> usize {
        const REFS_MAX: usize = 7;
        const BY_VALUE_MAX: usize = 31;
        const COPIES_MAX: usize = 31;
        let copies = self.copies.min(COPIES_MAX) * COPY_RANK;
        let refs = self.refs.min(REFS_MAX);
        let Some(collector_len) = self.collector else {
            return copies + refs * REF_RANK;
        };
        let by_value = BY_VALUE_MAX - self.by_value.min(BY_VALUE_MAX);
        copies
            + (usize::from(collector_len == 0) * EMPTY_COLLECTOR_RANK)
            + (usize::from(self.undecided) * UNDECIDED_BINDING)
            + (refs << 2)
            + (by_value << 5)
    }
}

/// The conversion cost of an argument a type pack absorbs. The pack element
/// is the argument's materialized type, so a literal costs what its
/// materialization costs a regular parameter: a string literal its
/// conversion to `String`, a numeric one the unit of its default type.
pub(super) fn pack_element_conversion_count(actual: &Ty) -> usize {
    match actual.kind() {
        kind if kind.is_string_literal() => CONVERSION_UNIT,
        kind if kind.is_numeric_literal() => 1,
        _ => 0,
    }
}

/// The conversion cost of one argument, in `CONVERSION_UNIT`s: 0 for an
/// exact match, one
/// unit for a numeric literal at its contextual default
/// type, and one whole conversion for an implicit conversion. A string
/// literal converting to anything but the nominal `String` costs two:
/// `String` is the literal's contextual default type, so it ranks above the
/// literal's other converting constructors (`StringSpan`), keeping
/// `s.__eq__("x")` selecting the `String`-typed overload beside the view one.
pub(super) fn conversion_count(actual: &Ty, expected: &Ty) -> usize {
    if actual == expected {
        0
    } else if actual.kind().is_int_literal() && expected.is_int()
        || actual.kind().is_float_literal() && expected.is_float64()
    {
        1
    } else if actual.is_string_literal()
        && !expected
            .kind()
            .as_non_pointer_struct()
            .is_some_and(|(name, args)| {
                args.is_empty() && mojito_symbol::symbol::is_stdlib_string_struct(name)
            })
    {
        2 * CONVERSION_UNIT
    } else {
        CONVERSION_UNIT
    }
}

pub(super) fn select_callable_overload(
    matches: Vec<CallableOverloadMatch>,
) -> Result<(Ty, String, usize, Option<Ty>), OverloadSelect> {
    let best = matches
        .iter()
        .map(|candidate| candidate.score)
        .min()
        .ok_or(OverloadSelect::NoMatch)?;
    if variadic_tie_is_undecided(matches.iter().map(|candidate| candidate.score), best) {
        return Err(OverloadSelect::Ambiguous);
    }
    let mut best_matches = matches
        .into_iter()
        .filter(|candidate| candidate.score == best)
        .collect::<Vec<_>>();
    if best_matches.len() != 1 {
        // Among candidates tied on every rank term, one binding an argument
        // with a lane through a `SIMD` pattern (`Scalar[dt]`, `SIMD[dt, 4]`)
        // beats one binding it to a bare type parameter: `kind(x)` over a
        // `Float64`, `Int32` or `Int` selects `kind[dt: DType](a: Scalar[dt])`
        // beside `kind[T: Copyable](a: T)`, as the pinned Mojo does. The rule
        // reaches no other pattern — `Optional[T]` and `List[Scalar[dt]]`
        // stay ambiguous beside `T` — and no argument without a lane: a `Bool`
        // converts into `Scalar[DType.bool]`, so the conversion count decides.
        let fewest_erasures = best_matches
            .iter()
            .map(|candidate| candidate.simd_erasures)
            .min()
            .unwrap_or(0);
        best_matches.retain(|candidate| candidate.simd_erasures == fewest_erasures);
    }
    if best_matches.len() != 1 {
        // A read and an owned overload of one parameter type tie on argument
        // scoring whenever the argument is owned: `ArgumentBinding` prices the
        // place handed to a `var` parameter, and nothing prices the owned
        // value handed to a read one. So at every parameter where the tied
        // candidates disagree on ownership, the argument decides: an owned
        // value (`x^`, an rvalue) selects `var`. A candidate without that
        // parameter, whose collector takes the argument, does not disagree.
        let survivors: Vec<usize> = best_matches
            .iter()
            .enumerate()
            .filter(|(_, candidate)| {
                candidate.owned.iter().enumerate().all(|(index, owned)| {
                    best_matches.iter().all(|other| {
                        other
                            .owned
                            .get(index)
                            .is_none_or(|other_owned| other_owned == owned)
                    }) || candidate
                        .owned_arguments
                        .get(index)
                        .copied()
                        .unwrap_or(false)
                        == *owned
                })
            })
            .map(|(index, _)| index)
            .collect();
        let [index] = survivors.as_slice() else {
            return Err(OverloadSelect::Ambiguous);
        };
        best_matches.swap(0, *index);
    }
    let CallableOverloadMatch {
        ret,
        target,
        index,
        error,
        ..
    } = best_matches.swap_remove(0);
    Ok((ret, target, index, error))
}

/// Whether each regular parameter of a callable is owned (`var`).
pub(super) fn owned_parameters(ty: &Ty) -> Vec<bool> {
    ty.callable().map_or_else(Vec::new, |func| {
        func.conventions
            .iter()
            .map(|convention| matches!(convention, Some(ArgConvention::Var)))
            .collect()
    })
}

/// Per regular parameter of `callable`, whether the call's argument for it
/// hands over a value the callee may own: an explicit transfer `x^` or an
/// rvalue. A place argument is only borrowed or copied, and an unsupplied
/// parameter supplies nothing.
pub(super) fn owned_arguments(
    callable: &Ty,
    args: &[Expr],
    kwargs: &[mojito_ast::ast::KwArg],
) -> Vec<bool> {
    let Some(FuncTy { names, .. }) = callable.callable() else {
        return Vec::new();
    };
    names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            args.get(index)
                .or_else(|| {
                    kwargs
                        .iter()
                        .find(|kwarg| &kwarg.name == name)
                        .map(|kwarg| &kwarg.value)
                })
                .is_some_and(argument_is_owned)
        })
        .collect()
}

pub(super) fn select_method_overload(
    _method: &str,
    mut matches: Vec<MethodCallResolution>,
    receiver_transferred: Option<bool>,
) -> Result<MethodCallResolution, OverloadSelect> {
    select_method_overload_index(&matches, receiver_transferred)
        .map(|index| matches.swap_remove(index))
}

/// The position in `matches` of the candidate [`select_method_overload`]
/// selects.
pub(super) fn select_method_overload_index(
    matches: &[MethodCallResolution],
    receiver_transferred: Option<bool>,
) -> Result<usize, OverloadSelect> {
    let best = matches
        .iter()
        .map(|candidate| candidate.conversion_score)
        .min()
        .ok_or(OverloadSelect::NoMatch)?;
    if variadic_tie_is_undecided(
        matches.iter().map(|candidate| candidate.conversion_score),
        best,
    ) {
        return Err(OverloadSelect::Ambiguous);
    }
    // The `SIMD`-pattern tie-break of `select_callable_overload`, for methods:
    // `s.kind(x)` over a `Float64` selects `kind[dt: DType](self, a:
    // Scalar[dt])` beside `kind[T: Copyable](self, a: T)`.
    let fewest_erasures = matches
        .iter()
        .filter(|candidate| candidate.conversion_score == best)
        .map(|candidate| candidate.simd_erasures)
        .min()
        .unwrap_or(0);
    let best_matches: Vec<usize> = matches
        .iter()
        .enumerate()
        .filter(|(_, candidate)| {
            candidate.conversion_score == best && candidate.simd_erasures == fewest_erasures
        })
        .map(|(index, _)| index)
        .collect();
    if let [index] = best_matches.as_slice() {
        return Ok(*index);
    }
    // Current Mojo overloads some methods purely on the receiver convention
    // (a consuming `x^.m()` beside a borrowing `x.m()` — see
    // `symbol::receiver_overloaded_method`). Argument scoring cannot separate
    // those, so an otherwise tied set falls back to the call's explicit
    // receiver transfer. Only an exact single survivor resolves; anything
    // else stays ambiguous. The implicitly-copyable place satisfying a sole
    // deinit overload is unaffected — that path never reaches a tie.
    if let Some(transferred) = receiver_transferred {
        let survivors: Vec<usize> = best_matches
            .iter()
            .copied()
            .filter(|index| matches[*index].consumes_receiver == transferred)
            .collect();
        if let [index] = survivors.as_slice() {
            return Ok(*index);
        }
    }
    // Of tied candidates, a sole non-raising one is selected over raising
    // ones, as at the pin: a trait default's wrapper beside an own member
    // of its parameter shape that raises where the default does not, or
    // the reverse.
    let non_raising: Vec<usize> = best_matches
        .into_iter()
        .filter(|index| !matches[*index].raises)
        .collect();
    if let [index] = non_raising.as_slice() {
        return Ok(*index);
    }
    Err(OverloadSelect::Ambiguous)
}

pub(super) fn overload_candidates(existing: &Ty, new_ty: &Ty) -> Option<Vec<Ty>> {
    callable_parameter_count(new_ty)?;
    match existing.kind() {
        TyKind::Func(_) | TyKind::GenericFunc(_)
            if callable_parameter_count(existing).is_some() =>
        {
            Some(vec![existing.clone()])
        }
        TyKind::Overload(candidates) => Some(candidates.clone()),
        _ => None,
    }
}

/// The bit of a variadic binding's rank that marks it undecided.
const UNDECIDED_BINDING: usize = 1 << 1;

/// The rank bits `ArgumentBinding::rank` owns below the signature length: the
/// by-value, variadic `ref`, undecided and generic terms.
const BINDING_RANK_MASK: usize = SIGNATURE_LENGTH_RANK - 1;

/// Whether the candidates that tie with the best one on every term above the
/// binding's low word — the conversions, the variadic bit, the collector, the
/// copies and the signature length — include an undecided binding. Such a set
/// has no selection the pinned Mojo is known to agree with, so the call is
/// ambiguous. A candidate that loses on any of those terms is decided by them
/// and never joins the tie.
fn variadic_tie_is_undecided(scores: impl Iterator<Item = usize>, best: usize) -> bool {
    let tied: Vec<usize> = scores
        .filter(|score| score & !BINDING_RANK_MASK == best & !BINDING_RANK_MASK)
        .collect();
    tied.len() > 1 && tied.iter().any(|score| score & UNDECIDED_BINDING != 0)
}

const fn is_literal(argument: &Expr) -> bool {
    matches!(
        argument.kind,
        ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Bool(_)
            | ExprKind::Str(_)
            | ExprKind::ListLit(_)
    )
}

/// Whether two propositions are one. A reference no declaration binds is
/// identified by its spelling, so it is the binder of that spelling on the
/// other side.
fn same_proposition(left: &GenericConstraint, right: &GenericConstraint) -> bool {
    if left == right {
        return true;
    }
    let spelled = |constraint: &GenericConstraint| {
        let unbound = std::cell::Cell::new(false);
        let spelled = constraint.map(
            &|reference| {
                unbound.set(unbound.get() || reference.is_unbound());
                ParamRef::unbound(reference.name.trim_start_matches('*'))
            },
            &ConstraintOperand::clone,
        );
        (spelled, unbound.get())
    };
    let ((left, left_unbound), (right, right_unbound)) = (spelled(left), spelled(right));
    (left_unbound || right_unbound) && left == right
}
