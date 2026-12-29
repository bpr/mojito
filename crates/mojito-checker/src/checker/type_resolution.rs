//! Resolution of source type annotations into checked types, each the
//! dialects' type an [`AstType`] holds:
//! type-argument-bearing builtins (List/Set/Dict/Pointer/Tuple/SIMD/Variant),
//! dependent/associated type projection, and type-parameter lookup.
//! Extracted from `checker.rs`; see `docs/symbol-map.md`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::FunctionTypeExpr;
use mojito_ast::lang_items::{LangItem, LangMethod};
use mojito_checked::ast_type::{SignatureTypes, SpelledArgument, SpelledContract};
use mojito_checked::checked::BracketBound as BoundAttribute;
use mojito_dialect::kgen::declared_params::is_open;
use mojito_dialect::kgen::param::generator::body_of;
use mojito_dialect::kgen::param::{ParamKey, PayloadBinder, PayloadNode, list, order};
use mojito_dialect::kgen::parameter_evaluator::parameter_references;
use mojito_dialect::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use mojito_dialect::kgen::pog::{DeclExtra, OptionalNumber, PassingKind};
use mojito_dialect::kgen::types::{FuncType, ParamType, ParamTypeBody, SimdDtypeSlot};
use mojito_dialect::lit::application::{application, declared_application};
use mojito_dialect::lit::origin::{
    OriginKey, OriginPayload, TypedOrigin, binder_origin, cast_parts, mut_cast, pointer_parts,
    root_and_path, uncast,
};
use mojito_dialect::lit::signature::{FnOriginMetadata, PayloadEnvironment};
use mojito_dialect::lit::types::{OriginType, RefType, StructType, TraitType};
use mojito_dialect::mojito::InferType;
use mojito_dialect::pop::types::ArraySizeSlot;
use mojito_dialect::types::PayloadAddressSpace;
use mojito_types::types::TYPE_OF_ALL_TYPES;

/// Current Mojo treats a bare `def(...)` in a general type position (struct
/// field, collection element) as a trait, not a storable callable-value type;
/// callable values are limited to parameters and local bindings.
pub(super) fn reject_stored_callable_type(
    ctx: &Context,
    ty: AstType,
    position: &str,
) -> Result<(), TypeError> {
    if ty.callable(ctx).is_some() {
        return Err(TypeError::Unsupported(format!(
            "a 'def(...)' type names a trait in {position} in current Mojo, not a storable \
             callable value; callable values are limited to parameters and 'def(...) thin' \
             local bindings"
        )));
    }
    Ok(())
}

/// What each bracket argument of one application bound to, in source
/// order: `Some` for an argument with no run-time form (a type, an origin,
/// or a compile-time value), as upstream's op carries each argument as the
/// parameter attribute its binding produced.
pub(super) type BracketAttributes = Vec<Option<TyArg>>;

/// What [`Checker::resolve_use_params`] bound a use site's parameters to:
/// the type substitution, the full argument list in declaration order (the
/// identity), and the attributes its bracket arguments bound to, keyed by
/// declaration: a struct application's over the struct's whole declared
/// list, each origin argument in its declared slot.
pub(super) struct BoundParameters {
    pub(super) subst: SolvedTypes,
    pub(super) arguments: Vec<TyArg>,
    pub(super) attributes: DeclaredAttributes,
    /// The origin arguments the bracket bound, each in its binder's
    /// declared slot, which the use substitutes into its signature.
    pub(super) origins: Vec<BoundOrigin>,
}

/// The origin and `mut=` arguments one bracket binds over its callee's
/// whole declared list ([`Checker::bound_bracket_origins`]).
#[derive(Default)]
pub(super) struct BracketOrigins {
    pub(super) origins: Vec<BoundOrigin>,
    pub(super) mutabilities: Vec<BoundMutability>,
}

/// What a bracket applies: a callee, whose origin arguments bind its
/// signature, or a struct type at the given strictness, whose origin
/// arguments are part of the type's identity.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BracketUse {
    Call,
    Type(super::StorageStrictness),
}

/// One `mut=` argument a bracket binds: the declared slot of an origin's
/// mutability binder, its identity, the argument's source position, and
/// the `Bool` it binds (a deferred argument where it leaves the binder to
/// its origin).
#[derive(Clone)]
pub(super) struct BoundMutability {
    pub(super) slot: usize,
    pub(super) id: mojito_types::param_expr::ParamId,
    pub(super) position: usize,
    pub(super) value: TyArg,
}

/// The explicit arguments of a call's bracket, resolved once before its
/// run-time arguments are typed: the substitution an argument display
/// solves under, the bracket's origin arguments bound in their declared
/// slots, and each resolved type argument, which the call's binder
/// ([`Checker::resolve_explicit_use_params`]) reads instead of resolving
/// it again, as upstream binds each bracket argument once.
#[derive(Default)]
pub(super) struct ExplicitTypes {
    pub(super) subst: SolvedTypes,
    /// Each resolved argument with its declared slot and its source
    /// position in the bracket.
    resolved: Vec<(usize, usize, BoundArgument)>,
    /// The origin arguments, each bound in its binder's declared slot.
    origins: Vec<BoundOrigin>,
    /// The `mut=` arguments, each bound in its binder's declared slot.
    mutabilities: Vec<BoundMutability>,
}

impl ExplicitTypes {
    /// Record `argument`, the bracket argument at `position`, bound to the
    /// parameter declared at `index`.
    pub(super) fn insert(&mut self, index: usize, position: usize, argument: BoundArgument) {
        self.resolved.push((index, position, argument));
    }

    /// The argument at `position` resolved for the parameter declared at
    /// `index`.
    pub(super) fn resolved(&self, index: usize, position: usize) -> Option<BoundArgument> {
        self.resolved
            .iter()
            .find(|(slot, at, _)| (*slot, *at) == (index, position))
            .map(|(_, _, argument)| argument.clone())
    }

    /// The origin argument at `position` bound to the origin binder
    /// declared at `slot`.
    pub(super) fn origin(&self, slot: usize, position: usize) -> Option<&BoundOrigin> {
        self.origins
            .iter()
            .find(|bound| (bound.slot, bound.position) == (slot, position))
    }

    /// The origin arguments the bracket bound.
    pub(super) fn origins(&self) -> &[BoundOrigin] {
        &self.origins
    }

    /// The `mut=` argument at `position` bound to the mutability binder
    /// declared at `slot`.
    pub(super) fn mutability(&self, slot: usize, position: usize) -> Option<&BoundMutability> {
        self.mutabilities
            .iter()
            .find(|bound| (bound.slot, bound.position) == (slot, position))
    }

    /// The `mut=` arguments the bracket bound.
    pub(super) fn mutabilities(&self) -> &[BoundMutability] {
        &self.mutabilities
    }

    /// Record the origin and `mut=` arguments the bracket bound.
    pub(super) fn set_origins(&mut self, bound: BracketOrigins) {
        self.origins = bound.origins;
        self.mutabilities = bound.mutabilities;
    }
}

/// What [`Checker::resolve_param_arg`] bound one bracket argument to: its
/// value, and whether binding made a value-shaped argument an attribute
/// beyond what [`bracket_attribute`] reads off the value (a converted
/// constructor application, a `SIMDLength`'s lane count, a generator, a
/// trait, a display's literal application, a closed raw value list).
#[derive(Clone)]
pub(super) struct BoundArgument {
    pub(super) value: TyArg,
    attribute: bool,
}

impl BoundArgument {
    /// The attribute `argument` carries, bound as `self`.
    pub(super) fn bracket_attribute(&self, argument: &mojito_ast::ast::ParamArg) -> Option<TyArg> {
        bracket_attribute(argument, &self.value)
            .or_else(|| self.attribute.then(|| self.value.clone()))
    }

    const fn attribute(value: TyArg) -> Self {
        Self {
            value,
            attribute: true,
        }
    }
}

impl From<TyArg> for BoundArgument {
    fn from(value: TyArg) -> Self {
        Self {
            value,
            attribute: false,
        }
    }
}

/// The value parameters a use binds, for [`Checker::resolve_dependent_ty`]:
/// replacement bindings, a pack's list among them, open or not. A callee's
/// own arguments ([`Self::own`]) bind its declarations by identity, as
/// upstream substitutes a signature's own parameter declarations, so a
/// caller binder of the same spelling an argument mentions is never
/// rebound.
#[derive(Debug, Default)]
pub(super) struct DependentValues {
    bindings: mojito_types::param_expr::ParamBindings,
}

impl DependentValues {
    /// The value arguments of `params`, bound by their parameters'
    /// identities.
    pub(super) fn own(ctx: &Context, params: &DeclaredParams<'_>, arguments: &[TyArg]) -> Self {
        let mut values = Self::default();
        for (param, argument) in params.aligned(arguments) {
            // An unsolved `mut=` binds nothing: `defer_mutability_reads`
            // makes each struct slot reading its binder unsolved.
            if !argument.is_value() || param.is_visible_type_pack(ctx) || argument.is_unsolved() {
                continue;
            }
            if let Some(bound) = argument.value_expr() {
                values.bindings.bind(param.param_id(), bound);
            }
        }
        values
    }

    /// A name → parameter expression map's bindings, each reference bound
    /// by its spelling.
    pub(super) fn named(values: &HashMap<String, ParamExpr>) -> Self {
        Self {
            bindings: mojito_types::param_expr::ParamBindings::from_named_values(values),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }
}

/// The attribute bracket argument `argument` carries once binding resolved
/// it to `bound`: a pack's spread always has one, and any other argument
/// only when it bound to a type or an origin, a run-time value having none.
pub(super) fn bracket_attribute(
    argument: &mojito_ast::ast::ParamArg,
    bound: &TyArg,
) -> Option<TyArg> {
    use mojito_ast::ast::ParamArg;
    match argument {
        ParamArg::Named { value, .. } => bracket_attribute(value, bound),
        argument
            if argument
                .spread_operand()
                .and_then(Expr::spread_pack_name)
                .is_some() =>
        {
            Some(bound.clone())
        }
        // A trait, a type list, or a KGEN string has no run-time form, so
        // such an argument is an attribute like a type. So is a compile-time
        // string an application computes, which is the elaborator's frozen
        // result rather than the argument expression's own value.
        ParamArg::Value(_) => matches!(bound, TyArg::Ty(_) | TyArg::Origin(..))
            .then(|| bound.clone())
            .or_else(|| {
                (bound.is_value()
                    && (bound.is_compile_time_only() || computed_string_literal(bound)))
                .then(|| bound.clone())
            }),
    }
}

/// The attribute of a dtype bracket argument that bound to `dtype`.
pub(super) fn dtype_attribute(
    argument: &mojito_ast::ast::ParamArg,
    dtype: &SimdDtype,
) -> Option<TyArg> {
    bracket_attribute(
        argument,
        &match dtype {
            SimdDtype::Known(dtype) => TyArg::value(mojito_types::types::dtype_value(*dtype)),
            SimdDtype::Expr(expr) => TyArg::expr(expr.clone()),
        },
    )
}

/// What a declared-parameter binder bound each bracket argument to, keyed
/// by declaration as upstream's binder fills the op's parameter list: per
/// declared parameter, in declaration order, the attributes of the bracket
/// arguments bound to it (none for an omitted or inferred one, one per
/// element for a pack), each at its source position, which the checked
/// call's node-building reads to build its declared parameters
/// ([`mojito_checked::checked::CheckedParameter`]).
#[derive(Clone, Debug, Default)]
pub(super) struct DeclaredAttributes {
    slots: Vec<Vec<BoundAttribute>>,
    /// The name of each slot's declared parameter, `None` for a slot the
    /// binder keyed by no declaration.
    declarations: Vec<Option<String>>,
}

impl DeclaredAttributes {
    /// No attribute yet for any of the declared parameters `params`.
    pub(super) fn new<P: CompileTimeParam>(params: &[P]) -> Self {
        Self {
            slots: vec![Vec::new(); params.len()],
            declarations: params
                .iter()
                .map(|param| Some(param.keyword().to_string()))
                .collect(),
        }
    }

    /// Bind the argument at source `position` of the parameter declared at
    /// `index` to `attribute`, replacing what it was bound to.
    pub(super) fn bind(&mut self, index: usize, position: usize, attribute: Option<PayloadTyArg>) {
        if self.slots.len() <= index {
            self.slots.resize(index + 1, Vec::new());
        }
        let slot = &mut self.slots[index];
        match slot.iter_mut().find(|bound| bound.position == position) {
            Some(bound) => bound.attribute = attribute,
            None => slot.push(BoundAttribute {
                position,
                attribute,
            }),
        }
    }

    /// Name the parameter declared at `index` `declaration`.
    pub(super) fn declare(&mut self, index: usize, declaration: &str) {
        if self.declarations.len() <= index {
            self.declarations.resize(index + 1, None);
        }
        self.declarations[index] = Some(declaration.to_string());
    }

    /// Set each attribute `folded` carries, keeping every one it leaves
    /// `None`.
    pub(super) fn merge(&mut self, folded: Self) {
        for (index, slot) in folded.slots.into_iter().enumerate() {
            for bound in slot {
                if bound.attribute.is_some() {
                    self.bind(index, bound.position, bound.attribute);
                }
            }
        }
        for (index, declaration) in folded.declarations.into_iter().enumerate() {
            if let Some(declaration) = declaration
                && self.declarations.get(index).is_none_or(Option::is_none)
            {
                self.declare(index, &declaration);
            }
        }
    }

    /// The binding the checked node records
    /// ([`mojito_checked::checked::NodeFacts::parameter_attributes`]).
    pub(super) fn binding(&self) -> mojito_checked::checked::BracketBinding {
        mojito_checked::checked::BracketBinding {
            slots: self.slots.clone(),
            declarations: self.declarations.clone(),
        }
    }

    /// The attributes laid out by source position.
    pub(super) fn source_order(&self) -> Vec<Option<PayloadTyArg>> {
        self.binding().source_order()
    }

    /// The source-ordered `attributes` a compiler builtin's binder bound
    /// `args` to, each keyed by the declaration of `params` its argument
    /// binds by [`mojito_ast::call::match_parameter_slots`]' rule.
    pub(super) fn of_builtin(
        seam: &Seam<'_>,
        name: &str,
        params: &[BuiltinParam],
        args: &[mojito_ast::ast::ParamArg],
        attributes: BracketAttributes,
    ) -> Result<Self, TypeError> {
        let keywords = mojito_ast::call::bracket_keywords(args);
        let slots = mojito_ast::call::match_parameter_slots(params, &keywords)
            .map_err(|error| error.into_type_error(name))?;
        let mut declared = Self::new(params);
        for (position, (index, attribute)) in slots.into_iter().zip(attributes).enumerate() {
            let attribute = attribute.map(|bound| held(seam.argument(&bound)));
            declared.bind(index, position, attribute.transpose()?);
        }
        Ok(declared)
    }
}

/// One compile-time parameter of a compiler builtin, as upstream's library
/// declares it (`List[T: AnyType, /]`, `Variant.isa[T]`): the
/// declaration the builtin's binder keys each bracket argument's attribute
/// by ([`DeclaredAttributes::of_builtin`]).
#[derive(Clone, Copy)]
pub(super) struct BuiltinParam {
    /// The declared name, a pack's with its `*`.
    name: &'static str,
    /// Whether the parameter is declared before `//`.
    infer_only: bool,
    /// Whether the parameter is declared after a bare `*`.
    keyword_only: bool,
}

impl BuiltinParam {
    /// A parameter declared after any `//`.
    const fn new(name: &'static str) -> Self {
        Self {
            name,
            infer_only: false,
            keyword_only: false,
        }
    }

    /// A parameter declared before `//`, bound by keyword or inferred.
    const fn infer_only(name: &'static str) -> Self {
        Self {
            name,
            infer_only: true,
            keyword_only: false,
        }
    }

    /// A parameter declared after a bare `*`, bound by keyword alone.
    const fn keyword_only(name: &'static str) -> Self {
        Self {
            name,
            infer_only: false,
            keyword_only: true,
        }
    }
}

impl mojito_ast::call::CompileTimeParam for BuiltinParam {
    fn keyword(&self) -> &str {
        self.name.trim_start_matches('*')
    }

    fn infer_only(&self) -> bool {
        self.infer_only
    }

    fn variadic(&self) -> bool {
        self.name.starts_with('*')
    }

    fn keyword_only(&self) -> bool {
        self.keyword_only
    }
}

/// A `Pointer[...]` bracket bound over upstream's declared parameter list
/// ([`Checker::pointer_bracket`]): each slot the bracket spells, the origin
/// already passed at its `mut=` argument's type.
#[derive(Default)]
pub(super) struct PointerBracket {
    /// A `mut=` literal; `None` when absent or spelled by a value.
    pub(super) mutability: Option<bool>,
    pub(super) element: Option<AstType>,
    /// The `origin` argument with the `mut` it is held at, canonical
    /// ([`pointer_parts`]).
    pub(super) origin: Option<(OriginKey, OriginMutSlot)>,
    pub(super) address_space: Option<mojito_types::types::AddressSpaceSlot>,
    /// The attribute each source argument carries.
    pub(super) attributes: DeclaredAttributes,
}

/// A one-type list: `reflect[T: AnyType]`, `Variant.isa[T: AnyType]`,
/// `_unqualified_type_name[T: AnyType]`, `TypeList.contains[T: AnyType]`,
/// and a one-type-argument trait test (`IsTriviallyMovable[T: AnyType]`).
pub(super) const T_PARAMS: &[BuiltinParam] = &[BuiltinParam::new("T")];

/// One origin argument a bracket binds: its origin binder's declared slot
/// and the [`OriginPayload::Binder`] id a
/// signature names that binder by, the argument's source position and
/// attribute, and the origin it binds.
#[derive(Clone)]
pub(super) struct BoundOrigin {
    pub(super) slot: usize,
    pub(super) id: OriginParamId,
    pub(super) position: usize,
    pub(super) attribute: Option<TyArg>,
    pub(super) origin: OriginKey,
    /// The argument's capability when known (`None` for a symbolic one):
    /// an `ImmOrigin(o)` cast binds the slot immutably whatever `o` allows.
    pub(super) mutability: Option<OriginMutSlot>,
}

/// A struct application's bracket bound over the struct's whole declared
/// list ([`Checker::struct_bracket`]): the explicit arguments its binder
/// reads back, and the origin and `mut=` arguments the application fixes.
pub(super) struct StructBracket {
    pub(super) explicit: ExplicitTypes,
    /// One origin per origin binder, in declared order, the unbound one
    /// where the application leaves it to inference.
    pub(super) origins: Vec<OriginKey>,
    /// The origin arguments that bind an origin, which a construction's
    /// arguments are checked against.
    pub(super) bound: Vec<BoundOrigin>,
    /// The value each `mut=` argument gives its binder, by identity.
    pub(super) mutabilities: Vec<(mojito_types::param_expr::ParamId, ParamExpr)>,
}

impl StructBracket {
    /// The application a construction's origin binding checks the selected
    /// initializer against, beside `own`, the initializer's own origin
    /// binders its instantiation bound.
    pub(super) fn application<'a>(
        &'a self,
        own: &'a [(OriginParamId, OriginKey)],
    ) -> super::origins::StructApplication<'a> {
        super::origins::StructApplication {
            origins: &self.bound,
            mutabilities: &self.mutabilities,
            own,
        }
    }
}

impl Checker<'_> {
    /// The type a function-type or `__generator_type` expression spells,
    /// at a nesting level of its own, so an application spelled in its
    /// signature is one nested in the annotation. Any other expression is
    /// an invariant violation.
    pub(super) fn callable_type(&self, expr: &Expr) -> Result<AstType, TypeError> {
        let depth = self.annotation_depth.get();
        self.annotation_depth.set(depth + 1);
        let ty = match &expr.kind {
            ExprKind::FunctionType(callable) => self.function_type(callable),
            ExprKind::GeneratorType { params, result } => self.generator_type(params, result),
            _ => Err(TypeError::InvariantViolation(
                "a callable type is a function type or a generator type".to_string(),
            )),
        };
        self.annotation_depth.set(depth);
        ty
    }

    /// The type `annotation` denotes, upstream's `emitExprType`: the one
    /// compile-time builder in the type context, where the `None` value is
    /// the none type, at the annotation's nesting level
    /// ([`Self::at_annotation_depth`]), so only the outermost application
    /// may leave its origin slots to inference.
    pub(super) fn emit_expr_type(&self, annotation: &Expr) -> Result<AstType, TypeError> {
        if matches!(annotation.kind, ExprKind::None) {
            return Ok(AstType::none(self.ctx));
        }
        self.at_annotation_depth(annotation, || self.annotation_type(annotation))
    }

    /// Run `emit` for the type expression `annotation` at its nesting
    /// level: one that is not itself a name or a bracket application opens
    /// a level, as an application opens its own ([`Self::applied_type`]).
    pub(super) fn at_annotation_depth<R>(&self, annotation: &Expr, emit: impl FnOnce() -> R) -> R {
        if matches!(annotation.kind, ExprKind::Identifier(_))
            || annotation.bracket_application().is_some()
        {
            return emit();
        }
        let depth = self.annotation_depth.get();
        self.annotation_depth.set(depth + 1);
        let built = emit();
        self.annotation_depth.set(depth);
        built
    }

    /// The type an annotation slot's expression denotes ([`Self::emit_expr_type`]).
    pub(super) fn ty_from_anno(&self, annotation: &Expr) -> Result<AstType, TypeError> {
        self.emit_expr_type(annotation)
    }

    /// The function type `callable` spells, its signature resolved in the
    /// scopes already open; `declared` holds the parameters its origin
    /// reference signatures (`ref[o] T`) read, its own followed by any
    /// context.
    pub(super) fn function_signature_type(
        &self,
        callable: &FunctionTypeExpr,
        declared: &TableParams,
    ) -> Result<AstType, TypeError> {
        use mojito_ast::ast::ParamKind as ArgumentKind;
        let FunctionTypeExpr {
            params,
            ret,
            ret_reference,
            thin,
            raises,
            raises_type,
            ..
        } = callable;
        let environment = if *thin {
            PayloadEnvironment::Thin
        } else {
            PayloadEnvironment::Default
        };
        let function_params: Vec<FnParam> = params
            .iter()
            .enumerate()
            .map(|(index, parameter)| FnParam {
                name: parameter
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("arg{index}")),
                ty: parameter.ty.clone(),
                default: None,
                kind: parameter.kind,
                convention: parameter.convention,
                origin: parameter.origin.clone(),
            })
            .collect();
        let regular: Vec<&FnParam> = function_params
            .iter()
            .filter(|parameter| parameter.kind == ArgumentKind::Regular)
            .collect();
        let of_kind = |kind| function_params.iter().find(|param| param.kind == kind);
        let spelled =
            |param: Option<&FnParam>| param.map(|param| self.ty_from_anno(&param.ty)).transpose();
        let arguments = regular
            .iter()
            .map(|parameter| self.ty_from_anno(&parameter.ty))
            .collect::<Result<Vec<_>, _>>()?;
        let collector = of_kind(ArgumentKind::Variadic);
        let collected = spelled(collector)?;
        let keywords = spelled(of_kind(ArgumentKind::KwVariadic))?;
        let result = self.ty_from_anno(ret)?;
        let error = raises
            .then(|| match raises_type {
                Some(error) => self.ty_from_anno(error),
                None => Ok(AstType::error(self.ctx)),
            })
            .transpose()?;
        let before = function_params
            .iter()
            .take_while(|parameter| parameter.kind == ArgumentKind::Regular)
            .count();
        let implicit = self
            .implicit_origins(
                None,
                regular
                    .iter()
                    .map(|parameter| parameter.convention)
                    .zip(arguments.iter().copied()),
                collector.map(|_| before),
            )
            .with_bare_references(
                self.ctx,
                regular.iter().map(|parameter| {
                    parameter.convention == Some(ArgConvention::Ref)
                        && super::origins::clause_infers_origin(
                            self.ctx,
                            parameter.origin.as_ref(),
                            declared,
                        )
                }),
            );
        let clauses = super::origins::SignatureClauses {
            receiver: None,
            params: &function_params,
            result: ret_reference.as_ref(),
            declared,
            struct_params: 0,
        };
        let types = super::origins::ReferentTypes {
            receiver: None,
            regular: &arguments,
            result,
        };
        let references = self.reference_types(&clauses, &types, &implicit)?;
        let origins = FnOriginMetadata {
            implicit_origins: references.implicit_origins,
            environment,
        };
        let returns_reference = references.result.is_some();
        let arguments = references.declared_arguments(self.ctx, arguments);
        let result =
            (references.result).map_or(result, |reference| AstType(reference.handle(self.ctx)));
        let types = SignatureTypes {
            arguments,
            collector: collected,
            keywords,
            error,
            result: Some(result),
        };
        let contract = SpelledContract {
            arguments: regular
                .iter()
                .map(|parameter| SpelledArgument {
                    name: parameter.name.clone(),
                    convention: parameter.convention,
                    passing: PassingKind::PosOrKw,
                    required: true,
                })
                .collect(),
            collector: collector.and_then(|parameter| parameter.convention),
            raises: *raises,
            returns_reference,
            origins,
        };
        Ok(AstType::function(self.ctx, &types, contract))
    }

    /// The argument `expr` of the callable-value parameter `param`, named
    /// `name` and typed `ty`, part of the instance's identity for a struct
    /// and a `def` alike: a function is its symbol, as the pin's
    /// `S[#kgen.func.symbol<@f>]`, and an enclosing callable binder (`f`,
    /// `Self.f`) or its application (`f[4]`) its reference, which the elaborator substitutes per
    /// instance. A capture-free nested `def` or lambda is the symbol of
    /// its generator applied to the binders in scope where it is declared
    /// ([`Self::nested_callable_symbol`]). A run-time local is the pin's
    /// dynamic-value rejection. A nested body declared where no open body
    /// names its binders, a static read through a parametric struct, and
    /// any argument at a generic callable slot keep the deferred marker, which
    /// the elaborator binds from the argument's register.
    fn resolve_callable_param_arg(
        &self,
        param: &DeclaredParam<'_>,
        name: &str,
        ty: AstType,
        expr: &Expr,
    ) -> Result<TyArg, TypeError> {
        // A callee's binder substitution leaves its projections on the
        // caller's concrete types open (`def(var List[Int].IteratorType[o]
        // .Element)`); the argument matches the type they close to.
        let ty = self.resolve_assoc_ty(ty);
        // An enclosing callable binder, or a bracket applying one (`f[4]`,
        // upstream's `#kgen.bind_params`), is a compile-time reference, in
        // a signature as in a body, where no run-time binding names it.
        if let Ok(binder) = self.fold_ct_expr(expr)
            && (binder.as_decl_ref().is_some()
                || matches!(binder.kind(), ParamKind::BindParams { .. }))
            && let Some(actual) = self.value_type(&binder)
        {
            if !self.value_coerces(actual, ty) {
                return Err(TypeError::TypeMismatch {
                    expected: self.spelled_type(ty),
                    found: self.spelled_type(actual),
                    context: format!("callable-value parameter '{name}'"),
                });
            }
            return Ok(TyArg::expr(binder));
        }
        let actual = self.infer_toward(expr, Some(ty))?;
        // A capture-free generic lambda is its generator's symbol with its
        // own binders open, a thin value as at the pin; the check types it
        // `capturing[]` only because it gives a generic lambda no thin type.
        if ty.generic_func(self.ctx).is_some()
            && matches!(expr.kind, ExprKind::Lambda { .. })
            && !self.is_closure_storage(actual)
            && let Some(symbol) = self.nested_callable_symbol(expr)
        {
            let thin = actual.in_environment(self.ctx, PayloadEnvironment::Thin);
            if !self.value_coerces(thin, ty) {
                return Err(TypeError::TypeMismatch {
                    expected: self.spelled_type(ty),
                    found: self.spelled_type(thin),
                    context: format!("callable-value parameter '{name}'"),
                });
            }
            return Ok(TyArg::value(CtValue::FuncSymbol(symbol)));
        }
        // A closure's storage is a run-time value, and so is a capturing
        // lambda's closure, as at the pin.
        let captures = self.is_closure_storage(actual)
            || actual.callable(self.ctx).is_some_and(|func| {
                matches!(
                    func.metadata.origins.environment,
                    PayloadEnvironment::Capturing(_)
                )
            });
        if matches!(expr.kind, ExprKind::Lambda { .. }) && captures {
            return Err(TypeError::CapturingLambdaParameter);
        }
        if self.is_closure_storage(actual) {
            return Err(TypeError::DynamicParameterValue);
        }
        // A parametric function binds none of its parameters, so it is no
        // value of a non-parametric function type: upstream infers no
        // specialization from the slot.
        if ty.isa::<FuncType>(self.ctx) && super::is_unbound_parametric_function(&self.seam, actual)
        {
            return Err(TypeError::ParamValueType {
                callee: super::generics::binder_callee(&param.param_id()),
                param: name.to_string(),
                expected: self.spelled_type(ty),
                found: self.spelled_type(actual),
            });
        }
        if !self.value_coerces(actual, ty) {
            return Err(TypeError::TypeMismatch {
                expected: self.spelled_type(ty),
                found: self.spelled_type(actual),
                context: format!("callable-value parameter '{name}'"),
            });
        }
        let symbolic = ty.callable(self.ctx).is_some();
        if symbolic && let Some(symbol) = self.nested_callable_symbol(expr) {
            return Ok(TyArg::value(CtValue::FuncSymbol(symbol)));
        }
        if let ExprKind::Identifier(local) = &expr.kind
            && self.is_local_binding(local)
        {
            if self.compile_time_callee(local) {
                return self.deferred_argument(param);
            }
            if !self.reads_compile_time_binding(local) {
                return Err(TypeError::DynamicParameterValue);
            }
        }
        if symbolic && let Some((_, symbol)) = self.callable_value_symbol(expr, ty)? {
            return Ok(TyArg::value(CtValue::FuncSymbol(symbol)));
        }
        self.deferred_argument(param)
    }

    /// The argument of a generator-typed parameter (`apply[Twice]()`,
    /// `apply[S.k]()`, `apply[G]()`): a generator that converts to the
    /// declared generator type ([`mojito_types::types::generator_converts`]),
    /// as upstream converts one, constant or still a parameter. Any other
    /// argument is rejected with the pin's parameter-type mismatch.
    fn resolve_generator_param_arg(
        &self,
        param: &DeclaredParam<'_>,
        expected: AstType,
        arg: &mojito_ast::ast::ParamArg,
    ) -> Result<TyArg, TypeError> {
        use mojito_ast::ast::ParamArg;
        let expr = match arg {
            ParamArg::Named { value, .. } => {
                return self.resolve_generator_param_arg(param, expected, value);
            }
            ParamArg::Value(expr) => expr.clone(),
        };
        let generator = self.compile_dependent_ct_expr(&expr)?;
        if !generator
            .meta()
            .is_generator_of(&MetaTy::value(self.held_type(expected)?))
        {
            return Err(TypeError::ParamValueType {
                callee: super::generics::binder_callee(&param.param_id()),
                param: param.pog.name.clone(),
                expected: self.spelled_type(expected),
                found: generator.meta().to_string(),
            });
        }
        Ok(TyArg::expr(self.converted_generator(generator, expected)?))
    }

    /// A constant generator converted to the generator type `expected`, as
    /// upstream's generator conversion converts the body: a literal body
    /// (`One[a: Int] = 1`) takes the expected result type (`Int`).
    fn converted_generator(
        &self,
        generator: ParamExpr,
        expected: AstType,
    ) -> Result<ParamExpr, TypeError> {
        let expected = expected
            .value_generator(self.ctx)
            .map(|generator| self.held_type(generator.body))
            .transpose()?;
        let (Some(CtValue::Generator(value)), Some(expected)) = (generator.as_constant(), expected)
        else {
            return Ok(generator);
        };
        let Some(body) = value
            .body
            .as_constant()
            .filter(|_| !value.body.meta().is_value_of(&expected))
        else {
            return Ok(generator);
        };
        let context = &self.param_context;
        let body = context
            .constant_as(body.clone(), &expected)
            .map_err(param_error)?;
        context
            .constant(CtValue::Generator(Box::new(
                mojito_types::ct::GeneratorValue {
                    params: value.params.clone(),
                    body,
                },
            )))
            .map_err(param_error)
    }

    /// Upstream's generator type `__generator_type[params] result`
    /// ([`GeneratorType`]): its parameters classified as a declaration's
    /// are (a value parameter by its type, a type parameter by its bounds).
    /// While the list is open its binders are owned by the nesting level, as
    /// an inline function type's are ([`Self::inline_callable_type`]), and the
    /// type it closes to names them by slot. The list scopes the result, so a result naming its own binders (`T`, `List[T]`) names
    /// them; a result naming a trait is the trait used as a type, the type
    /// of a type a generator yields.
    fn generator_type(
        &self,
        params: &[mojito_ast::ast::TypeParam],
        result: &Expr,
    ) -> Result<AstType, TypeError> {
        let level = self.inline_callable_depth.get();
        self.inline_callable_depth.set(level + 1);
        let lowered = self.generator_type_at(&format!("$generator:inline:{level}"), params, result);
        self.inline_callable_depth.set(level);
        lowered
    }

    /// [`Self::generator_type`], its binders owned by `owner` while its list
    /// is open.
    fn generator_type_at(
        &self,
        owner: &str,
        params: &[mojito_ast::ast::TypeParam],
        result: &Expr,
    ) -> Result<AstType, TypeError> {
        let params = self.classify_param_list(owner, params)?;
        // The list scopes the result, as a declaration's list scopes its
        // signature: `__generator_type[T: Copyable] List[T]`.
        self.push_param_scope(&params)?;
        let result = match &result.kind {
            // A trait-valued binder in scope is the trait it binds used as a
            // type (`__generator_type[From: From] To` over `To:
            // type_of(AnyType)`), symbolic until the binder is bound.
            ExprKind::Identifier(name)
                if self.lookup_tparam(name).is_none()
                    && let Some(binder) = self.trait_valued_binder(name) =>
            {
                self.denoted_by(&binder)
            }
            // A trait or an `&` composition of traits is the trait value
            // used as a type, as upstream's `AnyTrait` value of `&` is.
            _ => match self.trait_value(result) {
                Some(value) => value.map(|value| AstType::trait_type(self.ctx, value.traits)),
                None => self.emit_expr_type(result),
            },
        };
        self.pop_param_scope();
        let body = body_of(self.ctx, result?.0).map_err(param_error)?;
        Ok(AstType(params.list(self.ctx).closed_over(self.ctx, body)))
    }

    /// The type `name[args]` denotes, beside what each of its bracket
    /// arguments bound to, as an annotation resolves it.
    pub(super) fn applied_type(
        &self,
        name: &str,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<(AstType, DeclaredAttributes), TypeError> {
        let depth = self.annotation_depth.get();
        self.annotation_depth.set(depth + 1);
        let resolved = self.applied_type_at_depth(name, args);
        self.annotation_depth.set(depth);
        resolved
    }

    /// The type `name[args]` names: the application [`Self::applied_type`]
    /// resolves, or, when the head names no type, the expression it
    /// spells ([`Self::value_headed_type`]).
    pub(super) fn named_type(
        &self,
        name: &str,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<AstType, TypeError> {
        match self.applied_type(name, args) {
            Err(TypeError::UnknownType(unknown)) if unknown == name => {
                self.value_headed_type(name, args)
            }
            resolved => resolved.map(|(ty, _)| ty),
        }
    }

    /// The type a `Named` annotation denotes when its head names no type:
    /// the expression it spells (the head, or its subscript by the bracket
    /// arguments), built as upstream's `emitExprType` builds any annotation,
    /// so a compile-time value's subscript is its `__getitem_param__`
    /// element and a value alone is "expected a type". The spelling is asked
    /// first, so a local value never shadows a type of its name here. A head
    /// that names nothing at all stays an unknown type.
    pub(super) fn value_headed_type(
        &self,
        name: &str,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<AstType, TypeError> {
        use mojito_ast::ast::{ParamArg, SubscriptArg};
        let unknown = || TypeError::UnknownType(name.to_string());
        let operand = |arg: &ParamArg| match arg {
            ParamArg::Value(value) => Some(value.clone()),
            ParamArg::Named { .. } => None,
        };
        let operands = args
            .iter()
            .map(operand)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(unknown)?;
        let span = operands
            .first()
            .map_or_else(mojito_common::token::Span::default, |first| first.span);
        let head = Expr::new(ExprKind::Identifier(name.to_string()), span);
        let expr = match <[Expr; 1]>::try_from(operands) {
            Ok([index]) => Expr::new(
                ExprKind::Index {
                    object: Box::new(head),
                    index: Box::new(index),
                },
                span,
            ),
            Err(operands) if operands.is_empty() => head,
            Err(operands) => Expr::new(
                ExprKind::MultiIndex {
                    object: Box::new(head),
                    args: operands.into_iter().map(SubscriptArg::Index).collect(),
                },
                span,
            ),
        };
        self.denoted_type(&expr, "type annotation")
            .map_err(|error| match error {
                TypeError::NotComptime(unbound) if unbound == name => unknown(),
                error => error,
            })
    }

    /// The arguments the enclosing struct's `Self` gives its argument
    /// binders (`self_params`), position by position.
    pub(super) fn self_view_arguments(&self) -> Option<std::borrow::Cow<'_, [TyArg]>> {
        let (owner, arguments) = self.self_type()?.kind().as_non_pointer_struct()?;
        Some(
            self.structs
                .get(owner)
                .map_or(std::borrow::Cow::Borrowed(arguments.as_slice()), |info| {
                    info.view_arguments(self.ctx, arguments)
                }),
        )
    }

    /// The enclosing struct's own type parameter named `name`, whatever `Self`
    /// binds it to.
    pub(super) fn self_type_parameter_named(&self, name: &str) -> Option<AstType> {
        let params = self.self_params.generator(self.ctx);
        (DeclaredParams::new(self.ctx, &params).params().iter())
            .filter(|param| param.pog.name == name)
            .find_map(|param| self.type_parameter(param))
    }

    /// The type the enclosing struct's type parameter at `index` denotes
    /// as `Self` binds it: the argument a concrete `Self` supplies (`Self.T`
    /// is `Int` while `Self` is `Optional[Int]`), else the parameter itself.
    pub(super) fn self_type_parameter(&self, index: usize) -> Result<Option<AstType>, TypeError> {
        let params = self.self_params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let Some(param) = params.params().get(index) else {
            return Ok(None);
        };
        if matches!(param.decl, DeclExtra::Type { .. })
            && let Some(arguments) = self.self_view_arguments()
            && arguments.len() >= params.params().len()
            && let Some(TyArg::Ty(bound)) = arguments.get(index)
            && let bound = self.type_handle(bound)?
            && !bound.is_type_parameter(self.ctx)
        {
            return Ok(Some(bound));
        }
        Ok(self.type_parameter(param))
    }

    /// `Self.NAME`, one of the enclosing struct's own type parameters as
    /// `Self` binds it ([`Self::self_type_parameter`]), else a type member
    /// of `Self` ([`Self::associated_type_for_self`]), as upstream reads
    /// `Self.Ts` from the struct's parameter list. The struct's own pack
    /// is named by its starred spelling (`*Ts`).
    pub(super) fn self_pack_type(&self, name: &str) -> Result<AstType, TypeError> {
        let params = self.self_params.generator(self.ctx);
        (params.params.pogs.iter())
            .position(|pog| pog.name == name)
            .and_then(|index| self.self_type_parameter(index).transpose())
            .unwrap_or_else(|| self.associated_type_for_self(name))
    }

    /// The parametric function type `callable` spells inline, in a type
    /// argument or an annotation (`OptionalReg[def[d: DType](Scalar[d])
    /// thin -> Scalar[d]]`): its own list opened over the enclosing
    /// declaration's, as an alias body or a callable bound opens it. While
    /// the list is open its binders are owned by the nesting level of inline
    /// spellings, so a spelling nested in another's signature never shares
    /// the outer list's binders. The type it closes to names them by slot.
    fn inline_callable_type(&self, callable: &FunctionTypeExpr) -> Result<AstType, TypeError> {
        let level = self.inline_callable_depth.get();
        self.inline_callable_depth.set(level + 1);
        let lowered = self.lower_anonymous_callable_type(
            &format!("$callable:inline:{level}"),
            callable,
            &self.enclosing_type_params,
        );
        self.inline_callable_depth.set(level);
        lowered
    }

    /// The function type `callable` spells, upstream's `emitExprType` of a
    /// function-type expression. One with its own `def[...]` list is
    /// resolved in the scope of that list wherever it is spelled, as
    /// upstream emits every type in the scope of its own parameters: a
    /// generator over its binders.
    fn function_type(&self, callable: &FunctionTypeExpr) -> Result<AstType, TypeError> {
        if !callable.type_params.is_empty() {
            return self.inline_callable_type(callable);
        }
        // A clause with no list has no binder to constrain.
        if !callable.where_clauses.is_empty() {
            return Err(TypeError::Unsupported(
                "a 'where' clause on a function type is only supported on a \
                 compile-time callable parameter bound with def[...] parameters"
                    .to_string(),
            ));
        }
        self.function_signature_type(callable, &TableParams::empty(self.ctx))
    }

    /// The parameter list of a parameterized associated type `name` reachable from
    /// a base type — a trait's abstract `Self` or a bounded type parameter — or
    /// `None` when the member is monomorphic, absent, or on a concrete struct
    /// (whose concrete resolution is handled separately).
    pub(super) fn parameterized_assoc_params(
        &self,
        base_ty: AstType,
        name: &str,
    ) -> Option<Vec<mojito_ast::ast::TypeParam>> {
        if base_ty.is_self_type(self.ctx) {
            let member = self.trait_self_comptime.last()?.get(name)?;
            return match member {
                CtMemberReq::Type { params, .. } if !params.is_empty() => Some(params.clone()),
                _ => None,
            };
        }
        if base_ty.is_type_parameter(self.ctx) {
            return self.lookup_trait_assoc_params(&self.refined_bound(base_ty)?, name);
        }
        // A concrete struct that instantiates the member: its parameter list
        // comes from the struct's own parameterized definition, so an
        // application such as a conformer's `Self.IteratorType[origin_of(self)]`
        // resolves concretely rather than falling through to dependent indexing.
        self.is_struct_or_pointer(base_ty)
            .then(|| self.nominal_struct(base_ty))
            .flatten()
            .and_then(|applied| self.structs.get(applied.symbol.as_str()))
            .and_then(|info| info.parameterized_associated.get(name))
            .map(|member| member.params.clone())
    }

    /// The whole application of the member `name` declaring `params`,
    /// `explicit` its explicit parameters' arguments in order, as
    /// upstream's application carries every declared parameter: each
    /// infer-only `mut=` binder takes the mutability slot of the origin
    /// argument it governs ([`Self::origin_mutability_slot`]), as upstream
    /// infers it with the origin. `bounds`, beside `explicit`, holds the
    /// mutability a signature's unbound origin argument still decides
    /// ([`Self::signature_origin_mutability`]).
    ///
    /// # Errors
    ///
    /// An infer-only parameter no origin argument governs, which an
    /// abstract base gives nothing to infer from.
    pub(super) fn member_application_arguments(
        &self,
        name: &str,
        params: &[mojito_ast::ast::TypeParam],
        explicit: Vec<TyArg>,
        bounds: &[Option<OriginMutSlot>],
    ) -> Result<Vec<TyArg>, TypeError> {
        let mut explicit = explicit.into_iter();
        let mut bounds = bounds.iter();
        let (slots, bounds): (Vec<Option<TyArg>>, Vec<Option<_>>) = params
            .iter()
            .map(|param| {
                if param.infer_only {
                    (None, None)
                } else {
                    (explicit.next(), bounds.next().cloned().flatten())
                }
            })
            .unzip();
        self.whole_member_arguments(name, params, slots, &bounds)
    }

    /// The mutability a signature's origin argument naming a place only
    /// the body resolves (`origin_of(w.items)`) has, which binds its slot
    /// unbound: its root argument's, as the signature's convention gives
    /// it (`True` under a `mut w`, `w`'s binder under a `ref w`). `None`
    /// outside a signature and for any other argument.
    pub(super) fn signature_origin_mutability(
        &self,
        argument: &mojito_ast::ast::ParamArg,
    ) -> Option<OriginMutSlot> {
        if !self.signature_origin_leniency.get() {
            return None;
        }
        origin_of_root(argument, |expression| {
            self.origin_projection(expression)
                .map(|projection| projection.base)
                .or_else(|| {
                    self.applied_origin_projection(expression)
                        .filter(|application| application.follows_operand)
                        .map(|application| application.operand)
                })
        })
        .and_then(|root| self.argument_mutability(root))
    }

    /// `ty` with every associated application's deferred `mut=` arguments,
    /// in it and in its struct arguments, recomputed from the origin
    /// argument each governs ([`Self::member_application_arguments`]), as
    /// a site that rebinds an application's origins leaves them to follow.
    pub(super) fn settle_member_mutabilities(&self, ty: AstType) -> AstType {
        replaced(self.ctx, ty, &SettledMembers(self))
    }

    /// `slots`, one per parameter of `params`, with each infer-only `mut=`
    /// binder's slot the mutability its governed origin argument gives it,
    /// or the one `bounds` holds at that argument's index: an open slot
    /// always, and a deferred one unless the origin leaves it undecided, as
    /// a struct instance's deferred `mut=` slot follows its rebased origin.
    fn whole_member_arguments(
        &self,
        name: &str,
        params: &[mojito_ast::ast::TypeParam],
        mut slots: Vec<Option<TyArg>>,
        bounds: &[Option<OriginMutSlot>],
    ) -> Result<Vec<TyArg>, TypeError> {
        for (index, param) in params.iter().enumerate() {
            if !param.infer_only {
                continue;
            }
            // A raw origin binder holds its sibling's origin.
            let raw_source = (0..params.len()).find_map(|candidate| {
                match self.origin_binder_at(params, candidate)?.decl {
                    DeclExtra::Origin {
                        mlir_origin: OptionalNumber::Some(raw),
                        ..
                    } if raw as usize == index => match slots.get(candidate)? {
                        Some(origin @ TyArg::Origin(..)) => Some(origin.clone()),
                        _ => None,
                    },
                    _ => None,
                }
            });
            if let Some(origin) = raw_source {
                slots[index] = Some(origin);
                continue;
            }
            let governed = self
                .governing_origin_at(params, &param.name)
                .and_then(|governing| match slots.get(governing)? {
                    Some(argument) => Some((
                        self.argument_origin(argument)?,
                        bounds.get(governing).cloned().flatten(),
                    )),
                    None => None,
                });
            let Some((origin, bound)) = governed else {
                if slots[index].is_some() {
                    continue;
                }
                return Err(TypeError::Unsupported(format!(
                    "the infer-only parameter '{}' of '{name}', which no origin argument \
                     governs, applied through an abstract base; spell the base as a \
                     concrete struct",
                    param.name
                )));
            };
            let mutability = MetaTy::value(Ty::bool());
            let value =
                TyArg::expr(self.origin_mutability_slot(mutability, origin, bound.as_ref()));
            let undecided = self.slot_mutability(origin, bound.as_ref()).is_none();
            let slot = &mut slots[index];
            if slot.is_none() || (!undecided && slot.as_ref().is_some_and(TyArg::is_unsolved)) {
                *slot = Some(value);
            }
        }
        Ok(slots.into_iter().flatten().collect())
    }

    /// The type an indexed projection `base[index]` denotes: an unbound
    /// pack's dependent element (`Self.Ts[i]`),
    /// a parameterized member application (`Self.IteratorType[o]`,
    /// `C.IteratorType[o]`), or else an index into a dependent type
    /// sequence (`values.Ts[i]`).
    pub(super) fn indexed_projection_type(
        &self,
        base: &Expr,
        index: &Expr,
    ) -> Result<AstType, TypeError> {
        if let Some(pack) = self.unbound_pack_type(base) {
            return self.pack_element_type(pack, index);
        }
        // A parameterized member application is spelled like a dependent
        // index; it resolves as an application rather than as sequence
        // indexing.
        let application = match &base.kind {
            // `Self.IteratorType[..]`: the concrete `Self` (a registered
            // struct) when there is one, so the member resolves concretely;
            // otherwise a trait's abstract `Self`.
            _ if let Some(name) = base.self_member() => {
                let base = (self.self_ty.as_ref().map(TableType::handle))
                    .filter(|ty| ty.isa::<StructType>(self.ctx))
                    .unwrap_or_else(|| AstType::self_type(self.ctx));
                let args = [mojito_ast::ast::subscript_param_arg(index)];
                let applied = if self.declared_member(base, name) {
                    Some(self.member_application(base, name, &args)?)
                } else {
                    self.parameterized_assoc_application(base, name, &args)?
                };
                // `Self`'s own member is no dependent type sequence.
                return applied.ok_or_else(dependent_indexing_unsupported);
            }
            // `C.IteratorType[..]` over a bounded type parameter or another
            // base; a base that names no type (`values.Ts` over a
            // value binding) falls through to dependent sequence indexing.
            ExprKind::Member { object, field } => {
                self.member_index_application(object, field, index)?
            }
            _ => None,
        };
        if let Some(applied) = application {
            return Ok(applied);
        }
        let (elements, element) = self.dependent_type_sequence(base)?;
        let index = self.compile_dependent_ct_expr(index)?;
        self.resolve_dependent_index(&elements, &index, &element)
    }

    /// Resolve a parameterized associated-type application `base.name[args]`.
    /// Returns `None` when `name` is not a parameterized associated member of
    /// `base` (so the caller falls back to dependent sequence indexing). The
    /// result is a symbolic associated type; concrete resolution happens once the
    /// base is a conforming struct (a later iteration subtask).
    pub(super) fn parameterized_assoc_application(
        &self,
        base_ty: AstType,
        name: &str,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<Option<AstType>, TypeError> {
        let Some(params) = self.parameterized_assoc_params(base_ty, name) else {
            return Ok(None);
        };
        // Explicit parameters (after the `//` infer-only marker) are supplied at
        // the application; infer-only parameters are derived from them.
        let explicit: Vec<&mojito_ast::ast::TypeParam> =
            params.iter().filter(|p| !p.infer_only).collect();
        if args.len() != explicit.len() {
            return Err(TypeError::WrongTypeArgCount {
                name: name.to_string(),
                expected: explicit.len(),
                got: args.len(),
            });
        }
        // A struct member's checked declarations tell a value parameter
        // whose type the syntax cannot (`idx: SIMDLength`).
        let declared = self
            .nominal_struct(base_ty)
            .and_then(|applied| self.structs.get(applied.symbol.as_str()))
            .and_then(|info| info.parameterized_associated.get(name))
            .map(|member| match &member.template {
                MemberTemplate::Type { decls, .. } | MemberTemplate::Value { decls, .. } => {
                    decls.generator(self.ctx)
                }
            });
        let declared = (declared.as_ref()).map(|params| DeclaredParams::new(self.ctx, params));
        // Carry the application arguments in the checked type. The base here is
        // still abstract (`Self` or a bounded parameter). An `origin_of(self)`
        // argument in a trait method's abstract signature has no bound `self`
        // place; it lowers to the symbolic [`OriginPayload::SelfRef`], resolved to the
        // concrete receiver origin once the base is a conforming struct. Concrete
        // substitution and per-kind argument validation happen there.
        let origins: Vec<bool> = params
            .iter()
            .enumerate()
            .filter(|(_, param)| !param.infer_only)
            .map(|(index, _)| self.origin_binder_at(&params, index).is_some())
            .collect();
        // A signature's `origin_of(x)` over a `ref[o]` argument is
        // upstream's `origin_of(o)`, which an abstract application keeps
        // apart from `o`; a concrete one resolves it to `o`.
        let concrete = self.is_struct_or_pointer(base_ty);
        let arguments = explicit
            .iter()
            .zip(origins)
            .zip(args)
            .map(|((param, origin), arg)| match (arg, &declared) {
                (mojito_ast::ast::ParamArg::Value(value), Some(declared))
                    if (declared.params().iter())
                        .any(|declared| declared.pog.name == param.name && declared.is_value()) =>
                {
                    self.fold_ct_expr(value).map(TyArg::expr)
                }
                (mojito_ast::ast::ParamArg::Value(value), _)
                    if origin
                        && !concrete
                        && let Some(argument) = self.signature_argument_origin_of(value) =>
                {
                    self.origin_attribute(argument)
                }
                _ => self.lower_assoc_application_arg(param, origin, arg),
            })
            .collect::<Result<Vec<_>, _>>()?;
        // A signature's argument left unbound for the call
        // (`origin_of(w.items)`) still decides the member's `mut=`, as a
        // struct application's slot does.
        let bounds: Vec<_> = arguments
            .iter()
            .zip(args)
            .map(|(lowered, arg)| match lowered {
                lowered if self.is_unbound_argument(lowered) => {
                    self.signature_origin_mutability(arg)
                }
                _ => None,
            })
            .collect();
        let arguments = self.member_application_arguments(name, &params, arguments, &bounds)?;
        // A concrete struct base instantiates the member here and now (a conformer
        // spelling `Self.IteratorType[origin_of(self)]` as its own return type):
        // resolve it through the same path as a non-indexed struct-based
        // application. An abstract base (`Self` or a bounded parameter) stays
        // symbolic until the base becomes a conforming struct.
        if concrete {
            return Ok(Some(
                self.associated_type_from_base(base_ty, name, &arguments)?,
            ));
        }
        let arguments = self.argument_handles(&arguments)?;
        Ok(Some(AstType::associated(
            self.ctx, base_ty, name, arguments,
        )))
    }

    /// The type member `name` of `base`, applied to `args` (none for an
    /// unparameterized member): `T.Element`, `S[Int].Of[Bool]`, `S.Of[Bool]`.
    pub(super) fn member_type(
        &self,
        base: &Expr,
        name: &str,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<AstType, TypeError> {
        let (base_ty, generator) = self.member_base(base)?;
        let member = if args.is_empty() {
            self.associated_type_from_base(base_ty, name, &[])?
        } else {
            self.member_application(base_ty, name, args)?
        };
        self.generator_member_type(generator, name, member)
    }

    /// `member`, the type member `name` read through a base
    /// [`Self::member_base`] resolved, once a generator base's read is
    /// cleared of its unbound parameters.
    fn generator_member_type(
        &self,
        generator: Option<&str>,
        name: &str,
        member: AstType,
    ) -> Result<AstType, TypeError> {
        if let Some(base) = generator {
            self.reject_unbound_dependence(base, name, &PayloadTyArg::Ty(member.0))?;
        }
        Ok(member)
    }

    /// The type a member read's base names or constructs, beside the
    /// struct's name when the base is a bare parameterized struct, read as
    /// its unbound generator ([`Self::unbound_generator`]).
    pub(super) fn member_base<'a>(
        &self,
        base: &'a Expr,
    ) -> Result<(AstType, Option<&'a str>), TypeError> {
        if let ExprKind::Identifier(name) = &base.kind
            && let Some(generator) = self.unbound_generator(name)
        {
            return Ok((generator, Some(name)));
        }
        // A compile-time construction's member is its type's (`S[2]().H`).
        if matches!(
            base.kind,
            ExprKind::Call { .. } | ExprKind::Invoke { .. } | ExprKind::MethodCall { .. }
        ) && !self.may_denote_type(base)
        {
            return self.compile_time_value_type(base).map(|ty| (ty, None));
        }
        self.emit_expr_type(base)
            .or_else(|error| self.value_base_type(base).ok_or(error))
            .map(|ty| (ty, None))
    }

    /// `base.name[args]` over a whole bracket list (`S[Int].Of[Bool]`,
    /// `M.Pair[1, 2]`). A struct's parameterized member, a type or a value
    /// denoting one (`TypeList.__getitem_param__[SIMDLength(0)]`), binds the
    /// list through the contract an alias application uses (keywords,
    /// defaults, bounds, a value's declared type); an abstract base lowers
    /// each argument at its declared parameter.
    pub(super) fn member_application(
        &self,
        base_ty: AstType,
        name: &str,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<AstType, TypeError> {
        if let Some(applied) = self.nominal_struct(base_ty)
            && let struct_name = applied.symbol.as_str()
            && let Some(member) = self
                .structs
                .get(struct_name)
                .and_then(|info| info.parameterized_associated.get(name))
            && let MemberTemplate::Type { decls, .. } | MemberTemplate::Value { decls, .. } =
                &member.template
        {
            let declared = decls.generator(self.ctx);
            let declared = DeclaredParams::new(self.ctx, &declared);
            // Every parameter binds, an infer-only one (`Trait` of
            // `TypeList.of`) from its keyword or the arguments it types.
            let slots: Option<Vec<usize>> = member
                .params
                .iter()
                .map(|param| {
                    (declared.params().iter()).position(|declared| declared.pog.name == param.name)
                })
                .collect();
            if let Some(slots) = slots {
                let label = format!("{}.{name}", self.spelled_type(base_ty));
                let bound = self.resolve_use_params(&label, &declared, args, &[], &[])?;
                let arguments: Vec<TyArg> = slots
                    .into_iter()
                    .map(|index| {
                        (declared.source_argument(self.ctx, &bound.arguments, index))
                            .cloned()
                            .unwrap_or_else(|| bound.arguments[index].clone())
                    })
                    .collect();
                return self.associated_type_from_base(base_ty, name, &arguments);
            }
        }
        self.parameterized_assoc_application(base_ty, name, args)?
            .ok_or_else(|| TypeError::NoSuchAssociatedType {
                object_type: self.spelled_type(base_ty),
                member: name.to_string(),
            })
    }

    /// `inner.name[index]`, a one-argument application of `inner`'s
    /// parameterized member, or `None` when `inner` names no type or `name`
    /// is no parameterized member of it. A member with an infer-only
    /// parameter (`ParameterList.of[1]`) binds its bracket as a whole list
    /// does, which infers it.
    fn member_index_application(
        &self,
        inner: &Expr,
        name: &str,
        index: &Expr,
    ) -> Result<Option<AstType>, TypeError> {
        let Ok((base_ty, generator)) = self.member_base(inner) else {
            return Ok(None);
        };
        let infers = self
            .parameterized_assoc_params(base_ty, name)
            .is_some_and(|params| params.iter().any(|param| param.infer_only));
        let applied = if infers || self.declared_member(base_ty, name) {
            Some(self.member_application(
                base_ty,
                name,
                &[mojito_ast::ast::subscript_param_arg(index)],
            )?)
        } else {
            self.parameterized_assoc_application(
                base_ty,
                name,
                &[mojito_ast::ast::subscript_param_arg(index)],
            )?
        };
        applied
            .map(|applied| self.generator_member_type(generator, name, applied))
            .transpose()
    }

    /// Whether `name` is a concrete struct's parameterized member whose
    /// bracket binds against its declared parameters, as a whole
    /// list does: a member with no origin parameter, which the declared
    /// parameters erase.
    fn declared_member(&self, base_ty: AstType, name: &str) -> bool {
        let Some(applied) = self.nominal_struct(base_ty) else {
            return false;
        };
        self.structs
            .get(applied.symbol.as_str())
            .and_then(|info| info.parameterized_associated.get(name))
            .is_some_and(|member| !self.declares_origin_metadata(&member.params))
    }

    /// Lower one application argument of a parameterized associated type into a
    /// checked `TyArg`, dispatched by the declared parameter's kind: an origin
    /// parameter takes an `origin_of(...)`/builtin origin, a value parameter a
    /// compile-time value, and a type parameter a type. `origin` tells
    /// whether `param` is an origin binder ([`Self::origin_binder_at`]).
    /// The origin a signature's `origin_of(x)` names when `x` is a whole
    /// `ref` argument of the signature being read: upstream's `origin_of(o)`
    /// over its clause binder `o` ([`Self::origin_of_reference`]). `None`
    /// for any other expression, and in a body, where `origin_of(x)` reads
    /// the `!lit.ref<T, o>` `x` is typed as, `o` itself.
    fn signature_argument_origin_of(&self, expression: &Expr) -> Option<OriginKey> {
        let ExprKind::Call {
            name,
            args,
            kwargs,
            param_args,
        } = &expression.kind
        else {
            return None;
        };
        let [place] = args.as_slice() else {
            return None;
        };
        if name != "origin_of" || !kwargs.is_empty() || !param_args.is_empty() {
            return None;
        }
        let (root, path) = crate::checker::places::place_path(place)?;
        if !path.is_empty() {
            return None;
        }
        let (binder, _) = self.signature_argument_binder(root)?;
        Some(self.origin_of_reference(binder_origin(self.ctx, binder)))
    }

    fn lower_assoc_application_arg(
        &self,
        param: &mojito_ast::ast::TypeParam,
        origin: bool,
        argument: &mojito_ast::ast::ParamArg,
    ) -> Result<TyArg, TypeError> {
        use mojito_ast::ast::ParamArg;
        // A conversion (`ImmOrigin(o)`) or cast (`o.unsafe_mut_cast[m]()`)
        // binds the member's origin at its mutability, as the member's
        // infer-only `mut` binder takes it.
        if origin
            && let ParamArg::Value(expression) = argument
            && let Some(read) = self
                .origin_method_cast(expression)
                .or_else(|| self.origin_conversion(expression))
        {
            return read.and_then(|(origin, _)| self.origin_attribute(origin));
        }
        if origin {
            return match self.explicit_origin_argument(argument) {
                Ok(origin) => self.origin_attribute(origin),
                // A signature may name a parameter's place only the body can
                // resolve (`C.IteratorType[origin_of(items)]`), as a struct
                // application's origin tail may: it is left to the call.
                Err(_)
                    if self.signature_origin_leniency.get()
                        && syntactic_origin_argument(argument) =>
                {
                    self.origin_attribute(self.unbound_origin())
                }
                Err(error) => Err(error),
            };
        }
        let arg = match argument {
            ParamArg::Value(arg) => arg,
            ParamArg::Named { name, .. } => {
                return Err(TypeError::Unsupported(format!(
                    "the keyword argument '{name}=' of an associated member application"
                )));
            }
        };
        if is_value_parameter(param) {
            return Ok(TyArg::expr(self.fold_ct_expr(arg)?));
        }
        // A `!kgen.type` binder takes a trait as a type
        // (`_MLIR.KGENParamListType[Tr]`).
        if param.lone_bound() == Some(TYPE_OF_ALL_TYPES)
            && let Some(ty) = self.trait_type_arg(argument)
        {
            return ty.and_then(|ty| self.type_argument(ty));
        }
        // A type parameter: a bare identifier or a member chain rooted at a
        // name that is no binding (`M.KGENTypeType`) names a type;
        // otherwise the argument must evaluate to a compile-time type value.
        let ty = match &arg.kind {
            ExprKind::Identifier(_) => self.emit_expr_type(arg)?,
            ExprKind::Member { .. } if self.may_denote_type(arg) => self.emit_expr_type(arg)?,
            _ => match self.fold_ct_expr(arg)?.as_type() {
                Some(ty) => return Ok(TyArg::Ty(ty.clone())),
                None => {
                    return Err(TypeError::TypeMismatch {
                        expected: "a type".to_string(),
                        found: "a value".to_string(),
                        context: format!("associated type parameter '{}'", param.name),
                    });
                }
            },
        };
        self.type_argument(ty)
    }

    /// The type the application `name[args]` names at the current depth, as
    /// [`Self::applied_type`] answers it.
    fn applied_type_at_depth(
        &self,
        name: &str,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<(AstType, DeclaredAttributes), TypeError> {
        if let Some(applied) = self.builtin_applied_type(name, args)? {
            return Ok(applied);
        }
        // Literal families are lang items: direct `_` holes are solved
        // from an initializer before ordinary generic-bound checking.
        match LangItem::of_linked(name) {
            Some(LangItem::List) => return self.list_type(args),
            Some(LangItem::Set) => return self.set_type(args),
            Some(LangItem::Dict) => return self.dict_type(args),
            Some(LangItem::Tuple) => return self.tuple_type(args),
            _ => {}
        }
        // Generic comptime aliases share the redeclaration-checked
        // type namespace with structs; expand an application into the
        // aliased type before the struct lookup.
        if let Some(alias) = self.comptime_aliases.get(name) {
            let alias = alias.clone();
            return self.resolve_comptime_alias(name, &alias, args);
        }
        // Relative package re-exports may retain only the sibling
        // module tail in a qualified comptime-alias reference. Resolve
        // that spelling when it selects one unique registered alias, and
        // no declared struct is spelled so (the program's own `Scalar`).
        if name.starts_with("__module$") && !self.structs.contains_key(name) {
            let leaf = name.rsplit('$').next().unwrap_or(name);
            let mut matches = self
                .comptime_aliases
                .keys()
                .filter(|candidate| candidate.rsplit('$').next() == Some(leaf));
            if let Some(candidate) = matches.next()
                && matches.next().is_none()
                && let Some(alias) = self.comptime_aliases.get(candidate)
            {
                let candidate = candidate.to_string();
                let alias = alias.clone();
                return self.resolve_comptime_alias(&candidate, &alias, args);
            }
        }
        // The declared `Pointer` struct's applications are the compiler's
        // pointer type (the handle constructors fold them), so its bracket binds here.
        if name == LangItem::Pointer.linked() {
            return self.pointer_type(args);
        }
        if let Some(info) = self.structs.get(name) {
            // A bare parametric struct is not concrete where the position
            // must name a concrete type; only a run-time or compile-time
            // parameter's own annotation, or an initialized binding's,
            // leaves its parameters to inference.
            if args.is_empty()
                && self.application_strictness() == super::StorageStrictness::Full
                && let Some(shown) = unbound_struct_spelling(self.ctx, name, &info.params)
            {
                return Err(TypeError::NotConcrete(shown));
            }
            let BoundParameters {
                arguments,
                attributes,
                ..
            } = self.resolve_struct_use_args(name, args, &[], &[])?;
            return Ok((self.struct_instance_type(name, &arguments)?, attributes));
        }
        // The enclosing struct's own parameter spelled bare: Mojo
        // requires `Self.T` / `Self.n` inside the body.
        if args.is_empty() && self.is_enclosing_struct_param(name) {
            return Err(TypeError::UnqualifiedStructParam(name.to_string()));
        }
        // A spread the pack-qualification pass normalized to the bare
        // spelling names the enclosing struct's pack.
        if args.is_empty() && name.starts_with('*') && self.self_ty.is_some() {
            return self
                .self_pack_type(name)
                .map(|ty| (ty, DeclaredAttributes::default()));
        }
        // A `def`'s own `Ts[index]` while the pack is still a
        // parameter: the dependent element type.
        if let [mojito_ast::ast::ParamArg::Value(index)] = args
            && let Some(pack) = self.lookup_tparam(&format!("*{}", name.trim_start_matches('*')))
        {
            return self
                .pack_element_type(pack, index)
                .map(|ty| (ty, DeclaredAttributes::default()));
        }
        Err(TypeError::UnknownType(name.to_string()))
    }

    /// The type a bracketed `__mlir_type[...]` spelling denotes, read as
    /// KGEN reads it: the text pieces joined, each operand a `{}` hole.
    /// `!kgen.param_list<T>` is upstream's `_MLIR.KGENParamListType[T]`
    /// body, the raw parameter list of `T`, and `!kgen.simd<length, dtype>`
    /// the vector storage `SIMD._mlir_value` holds ([`AstType::simd_storage`]),
    /// `!kgen.simd<length, address>` a vector of `length` addresses
    /// ([`SimdDtypeSlot::Address`]),
    /// and `!kgen.pointer<T>` the default-address-space address a `Pointer`
    /// wraps ([`AstType::kgen_pointer`]). `!kgen.struct<:param_list<type> L>`
    /// is the literal struct of a computed list of types
    /// (`VariadicPack._kgen_pack_with_pointer_type`). `!lit.origin<mut>` is
    /// an origin's raw attribute type ([`Seam::raw_origin`]), and
    /// `!lit.ref<T, origin._mlir_origin[, 0]>` and `!lit.ref.pack<…>` the
    /// references a `Pointer` and a `VariadicPack` hold. Every other spelling
    /// is outside the subset.
    fn mlir_applied_type(&self, args: &[mojito_ast::ast::ParamArg]) -> Result<AstType, TypeError> {
        let (text, operands) = mojito_types::types::mlir_type_spelling(args);
        match (text.as_str(), operands.as_slice()) {
            ("!kgen.param_list<{}>", [element]) => self.mlir_param_list_type(element),
            ("!kgen.simd<{},{}>", [length, dtype]) => {
                let width = self.mlir_index_operand(length)?;
                let dtype = mojito_types::types::mlir_value_operand(dtype)
                    .ok_or_else(|| mlir_operand_mismatch("!kgen.dtype", LangItem::DType.name()))?;
                let vector =
                    self.simd_of(&self.dtype_from_arg(&dtype)?, &positive_width(width)?)?;
                Ok(vector.simd_storage(self.ctx).unwrap_or(vector))
            }
            ("!kgen.simd<{},address>", [length]) => {
                let width = positive_width(self.mlir_index_operand(length)?)?;
                let width = held(self.seam.width(&width))?;
                Ok(AstType::lanes(self.ctx, width, SimdDtypeSlot::Address))
            }
            ("!kgen.struct<{}>", [elements]) => self.mlir_param_pack_struct(elements),
            ("!kgen.struct<:param_list<type>{}>", [list]) => self.mlir_param_list_struct(list),
            ("!lit.ref.pack<:param_list<{}>{},{}>", [element_trait, elements, origin]) => {
                self.mlir_ref_pack_type(element_trait, elements, origin)
            }
            ("!kgen.pointer<{}>", [element]) => {
                self.mlir_pointer_type(element, &mojito_types::types::AddressSpaceSlot::GENERIC)
            }
            ("!kgen.pointer<{},{}>", [element, address_space]) => {
                let space = self.mlir_address_space_operand(address_space)?;
                self.mlir_pointer_type(element, &space)
            }
            ("!lit.ref<{},{}>", [element, origin]) => self.mlir_lit_ref_type(
                element,
                origin,
                &mojito_types::types::AddressSpaceSlot::GENERIC,
            ),
            ("!lit.ref<{},{},{}>", [element, origin, address_space]) => {
                let address_space = self.mlir_address_space_operand(address_space)?;
                self.mlir_lit_ref_type(element, origin, &address_space)
            }
            (text, [element, origin])
                if let Some(space) = literal_address_space(text, "!lit.ref<{},{},") =>
            {
                self.mlir_lit_ref_type(element, origin, &space)
            }
            (text, [element])
                if let Some(space) = literal_address_space(text, "!kgen.pointer<{},") =>
            {
                self.mlir_pointer_type(element, &space)
            }
            ("!lit.origin<{}>", [mutability]) => {
                let mutability = self.mlir_bool_operand(mutability)?;
                Ok(AstType(OriginType::get(self.ctx, mutability).into()))
            }
            ("!pop.array<{},{}>", [size, element]) => {
                let size = self.mlir_array_size_operand(size)?;
                let element = self.mlir_type_operand(element)?;
                Ok(AstType::array_storage(self.ctx, size, element))
            }
            (text, [element]) => {
                let size = text
                    .strip_prefix("!pop.array<")
                    .and_then(|rest| rest.strip_suffix(",{}>"))
                    .and_then(|size| size.parse().ok())
                    .ok_or_else(unsupported_mlir_type)?;
                let size = ArraySizeSlot::Known(size);
                let element = self.mlir_type_operand(element)?;
                Ok(AstType::array_storage(self.ctx, size, element))
            }
            _ => Err(unsupported_mlir_type()),
        }
    }

    /// The `index` size operand of a `!pop.array`, an `Int`'s
    /// `__mlir_index__()` (`Self.size.__mlir_index__()`), as upstream's
    /// `StaticTuple` spells its storage.
    fn mlir_array_size_operand(
        &self,
        arg: &mojito_ast::ast::ParamArg,
    ) -> Result<ArraySizeSlot, TypeError> {
        let mojito_ast::ast::ParamArg::Value(size) = arg else {
            return Err(mlir_operand_mismatch(
                "index",
                &format!("{}.__mlir_index__()", ScalarKind::Int.name()),
            ));
        };
        let size = self.compile_dependent_ct_expr(size)?;
        match mojito_types::types::ArraySize::of(size).map_err(param_error)? {
            mojito_types::types::ArraySize::Known(size) => Ok(ArraySizeSlot::Known(size)),
            mojito_types::types::ArraySize::Expr(size) => {
                held(self.seam.key(&size)).map(ArraySizeSlot::Expr)
            }
        }
    }

    /// The literal struct `!kgen.struct<~Ts.values>` of a type
    /// list's elements, which Mojito holds as the compiler-private tuple
    /// storage ([`AstType::storage_of`]) of the same elements, exactly as
    /// `__RuntimeTuple[*Ts]` builds them.
    fn mlir_param_pack_struct(
        &self,
        elements: &mojito_ast::ast::ParamArg,
    ) -> Result<AstType, TypeError> {
        use mojito_ast::ast::{ParamArg, PrefixOp};
        let ParamArg::Value(Expr {
            kind: ExprKind::Prefix(PrefixOp::Invert, values),
            ..
        }) = elements
        else {
            return Err(unsupported_mlir_type());
        };
        Ok(AstType::storage_of(
            self.ctx,
            self.mlir_type_list_elements(values)?,
        ))
    }

    /// The literal struct `!kgen.struct<:param_list<type> L>`
    /// of the list of types a compile-time expression `L` computes
    /// ([`Self::param_list_tuple`]).
    fn mlir_param_list_struct(
        &self,
        list: &mojito_ast::ast::ParamArg,
    ) -> Result<AstType, TypeError> {
        let mojito_ast::ast::ParamArg::Value(expr) = list else {
            return Err(unsupported_mlir_type());
        };
        let list = self.compile_dependent_ct_expr(expr)?;
        if !matches!(list.meta(), MetaTy::ParamList(_)) {
            return Err(TypeError::TypeMismatch {
                expected: "a parameter list of types".to_string(),
                found: list.meta().to_string(),
                context: "the list operand of a '!kgen.struct<:param_list<type>>'".to_string(),
            });
        }
        self.param_list_tuple(&list, expr)
    }

    /// The reference pack `!lit.ref.pack<:param_list<Trait> Ts.values,
    /// origin._mlir_origin>`, upstream's `VariadicPack._mlir_type`: one
    /// `!lit.ref` under `origin` to each element of the type list `Ts`.
    fn mlir_ref_pack_type(
        &self,
        element_trait: &mojito_ast::ast::ParamArg,
        elements: &mojito_ast::ast::ParamArg,
        origin: &mojito_ast::ast::ParamArg,
    ) -> Result<AstType, TypeError> {
        use mojito_ast::ast::ParamArg;
        if let Some(element_trait) = self.trait_type_arg(element_trait) {
            element_trait?;
        }
        let ParamArg::Value(values) = elements else {
            return Err(unsupported_mlir_type());
        };
        let elements = self.mlir_type_list_elements(values)?;
        let (origin, mutability) = self.mlir_origin_operand(origin)?;
        let origin = TypedOrigin::new(self.ctx, origin, mutability);
        Ok(AstType::reference_pack(self.ctx, elements, origin))
    }

    /// The reference `!lit.ref<element, origin._mlir_origin[, as]>`, a
    /// `!lit.ref` to `element` under `origin` in `address_space`, as
    /// upstream's `Pointer._mlir_lit_ref` spells it.
    fn mlir_lit_ref_type(
        &self,
        element: &mojito_ast::ast::ParamArg,
        origin: &mojito_ast::ast::ParamArg,
        address_space: &mojito_types::types::AddressSpaceSlot,
    ) -> Result<AstType, TypeError> {
        let (origin, mutability) = self.mlir_origin_operand(origin)?;
        let referent = self.mlir_type_operand(element)?;
        let origin = TypedOrigin::new(self.ctx, origin, mutability);
        let space = held(self.seam.address_space(address_space))?;
        Ok(AstType(
            RefType::get(self.ctx, referent.0, origin, space).into(),
        ))
    }

    /// The address `!kgen.pointer<element[, as]>` of an `element` in
    /// `address_space`.
    fn mlir_pointer_type(
        &self,
        element: &mojito_ast::ast::ParamArg,
        address_space: &mojito_types::types::AddressSpaceSlot,
    ) -> Result<AstType, TypeError> {
        let element = self.mlir_type_operand(element)?;
        let space = held(self.seam.address_space(address_space))?;
        Ok(AstType::kgen_pointer(self.ctx, element, space))
    }

    /// The `index` address-space operand of a `!kgen.pointer` or a
    /// `!lit.ref`, an `AddressSpace`'s `_value._mlir_value`
    /// (`Self.address_space._value._mlir_value`), as upstream's `Pointer`
    /// spells its raw types; or a closed `SIMDLength`'s `_mlir_value`.
    fn mlir_address_space_operand(
        &self,
        arg: &mojito_ast::ast::ParamArg,
    ) -> Result<mojito_types::types::AddressSpaceSlot, TypeError> {
        use mojito_ast::ast::ParamArg;
        let holder = format!("{}._value", LangItem::AddressSpace.name());
        let not_index = || mlir_operand_mismatch("index", &holder);
        let operand = mojito_types::types::mlir_value_operand(arg).ok_or_else(not_index)?;
        if let ParamArg::Value(Expr {
            kind: ExprKind::Member { object, field },
            ..
        }) = &operand
            && field == mojito_types::types::ADDRESS_SPACE_VALUE_FIELD
        {
            return self.address_space_arg(&ParamArg::Value((**object).clone()));
        }
        self.slot_value(&operand)?
            .as_constant()
            .and_then(mojito_types::types::known_simd_length)
            .and_then(|space| u32::try_from(space).ok())
            .map(mojito_types::types::AddressSpaceSlot::Known)
            .ok_or_else(not_index)
    }

    /// The raw origin operand `X._mlir_origin` of an MLIR type spelling,
    /// the origin `X` names (`Self.o`, a binder `o`, `origin_of(...)`).
    fn mlir_origin_operand(
        &self,
        origin: &mojito_ast::ast::ParamArg,
    ) -> Result<(OriginKey, OriginMutSlot), TypeError> {
        super::raw_origin_argument(origin)
            .ok_or_else(unsupported_mlir_type)
            .and_then(|base| self.pointer_origin_arg(&base))
    }

    /// The elements of a type list's raw `values` (`Self.Ts.values`,
    /// `Ts.values`, any other list's) as tuple elements: an enclosing
    /// pack spreads as `*Self.Ts` does.
    fn mlir_type_list_elements(&self, values: &Expr) -> Result<Vec<AstType>, TypeError> {
        use mojito_ast::ast::ParamArg;
        let ExprKind::Member { object, field } = &values.kind else {
            return Err(unsupported_mlir_type());
        };
        if field != "values" {
            return Err(unsupported_mlir_type());
        }
        // An enclosing pack (`Self.Ts`, `Ts`) spreads as `*Self.Ts` does,
        // and any other type list by its elements.
        let spread = ParamArg::Value(Expr {
            kind: ExprKind::Spread(object.clone()),
            ..values.clone()
        });
        let (elements, _) = self.tuple_element_types(std::slice::from_ref(&spread))?;
        Ok(elements)
    }

    /// The raw parameter list `!kgen.param_list<element>` holds.
    fn mlir_param_list_type(
        &self,
        element: &mojito_ast::ast::ParamArg,
    ) -> Result<AstType, TypeError> {
        let element = match self.trait_type_arg(element) {
            Some(element) => element?,
            None => self.mlir_type_operand(element)?,
        };
        Ok(AstType::param_list(self.ctx, element))
    }

    /// A type operand of an MLIR type spelling: a type (`Int`,
    /// `Self.element_type`) or a type binder in scope.
    fn mlir_type_operand(&self, element: &mojito_ast::ast::ParamArg) -> Result<AstType, TypeError> {
        use mojito_ast::ast::ParamArg;
        match element {
            ParamArg::Value(
                operand @ Expr {
                    kind: ExprKind::Identifier(_),
                    ..
                },
            ) => self.emit_expr_type(operand),
            ParamArg::Value(Expr {
                kind: ExprKind::Member { object, field },
                ..
            }) if matches!(&object.kind, ExprKind::Identifier(base) if base == "__mlir_type") => {
                AstType::mlir_named(self.ctx, field).ok_or_else(unsupported_mlir_type)
            }
            ParamArg::Value(expr) if self.may_denote_type(expr) => self.emit_expr_type(expr),
            _ => Err(unsupported_mlir_type()),
        }
    }

    /// An `index` operand of an MLIR type spelling, a `SIMDLength`'s
    /// `_mlir_value`, as the length the slot holds. An `Int`'s
    /// `_mlir_value` is a scalar `!kgen.simd`, never an index, as at the
    /// pin.
    fn mlir_index_operand(&self, arg: &mojito_ast::ast::ParamArg) -> Result<SimdWidth, TypeError> {
        let not_index = || mlir_operand_mismatch("index", LangItem::SimdLength.name());
        let operand = mojito_types::types::mlir_value_operand(arg).ok_or_else(not_index)?;
        let length = self.slot_value(&operand)?;
        if !(self.value_type(&length)).is_some_and(|ty| ty.is_simd_length(self.ctx)) {
            return Err(not_index());
        }
        SimdWidth::of_length(&self.param_context, length).map_err(param_error)
    }

    /// The `!kgen.scalar<bool>` mutability operand of a `!lit.origin`, a
    /// `Bool`'s `_mlir_value` (`mut._mlir_value`, `True._mlir_value`), as
    /// upstream's `_LitOriginTypeOfMut` spells it, a closed storage, or
    /// a `ref` argument's implicit raw `x_is_mut`, as its `x_is_origin`
    /// names it. The slot holds the `Bool` the storage creates.
    pub(in crate::checker) fn mlir_bool_operand(
        &self,
        arg: &mojito_ast::ast::ParamArg,
    ) -> Result<OriginMutSlot, TypeError> {
        let not_bool = || mlir_operand_mismatch("i1", ScalarKind::Bool.name());
        let mutability = if let Some(operand) = mojito_types::types::mlir_value_operand(arg) {
            self.slot_value(&operand)?
        } else {
            let storage = self.slot_value(arg)?;
            let stored = AstType::scalar_storage(self.ctx, Dtype::Bool);
            if !(self.value_type(&storage)).is_some_and(|ty| ty.is_equal_canon(self.ctx, stored)) {
                return Err(not_bool());
            }
            // Only a `ref` argument's implicit `x_is_mut` is read as a raw
            // mutability (`ParamRef::mutability_meta`).
            if storage.as_constant().is_none()
                && !storage
                    .as_decl_ref()
                    .is_some_and(|binder| mojito_ast::ast::is_ref_mutability_binder(&binder.name))
            {
                return Err(TypeError::Unsupported(format!(
                    "a raw `!kgen.scalar<bool>` parameter as an origin's mutability \
                     ('{storage}'); declare it 'Bool'"
                )));
            }
            self.param_context
                .scalar_from_storage(&storage)
                .map_err(param_error)?
        };
        match mojito_types::types::LitOriginMut::of(mutability).map_err(|_| not_bool())? {
            mojito_types::types::LitOriginMut::Known(mutable) => Ok(OriginMutSlot::Known(mutable)),
            mojito_types::types::LitOriginMut::Expr(read) => {
                held(self.seam.key(&read)).map(OriginMutSlot::Expr)
            }
        }
    }

    /// The type a bracket argument denotes where a trait is a type (a raw
    /// list's element, a `!kgen.type` binder's argument), as KGEN holds a
    /// trait as the type `!lit.trait<…>`: a trait or a `&` composition is
    /// its [`TraitType`], and a trait-valued binder in scope (`Tr`) the
    /// symbolic type it binds. `None` when the argument names neither.
    pub(super) fn trait_type_arg(
        &self,
        arg: &mojito_ast::ast::ParamArg,
    ) -> Option<Result<AstType, TypeError>> {
        use mojito_ast::ast::ParamArg;
        let trait_binder = |name: &str| {
            self.value_parameter_in_scope(name)
                .filter(|reference| {
                    self.value_type(reference)
                        .is_some_and(|ty| ty.metatype_traits(self.ctx).is_some())
                })
                .map(|reference| self.denoted_by(&reference))
        };
        let expr = match arg {
            ParamArg::Named { value, .. } => return self.trait_type_arg(value),
            ParamArg::Value(expr) => expr,
        };
        if let Some(value) = self.trait_value(expr) {
            return Some(value.map(|value| AstType::trait_type(self.ctx, value.traits)));
        }
        if let ExprKind::Identifier(name) = &expr.kind {
            return trait_binder(name);
        }
        // The enclosing struct's own trait-valued binder (`Self.Trait`).
        let param = expr.self_member()?;
        let value = self.self_param_value(param)?;
        match (value.as_value(), value.as_residual()) {
            (Some(CtValue::Trait(traits)), _) => {
                Some(Ok(AstType::trait_type(self.ctx, traits.clone())))
            }
            (_, Some(expr)) if value.is_trait_valued() => Some(self.denoted_by(expr)),
            _ => None,
        }
    }

    /// The type a compiler-known name applies to `args` (`Never`, `SIMD`,
    /// `Scalar`, the compiler-private storage types, a type parameter in
    /// scope), beside its bracket attributes; `None` for any other name.
    fn builtin_applied_type(
        &self,
        name: &str,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<Option<(AstType, DeclaredAttributes)>, TypeError> {
        if name == "__mlir_type" {
            return self
                .mlir_applied_type(args)
                .map(|ty| Some((ty, DeclaredAttributes::default())));
        }
        if name == "Some"
            && let [mojito_ast::ast::ParamArg::Value(argument)] = args
            && let Some(existential) = self.existential_type(argument)?
        {
            return Ok(Some((existential, DeclaredAttributes::default())));
        }
        if name == "Never" && args.is_empty() {
            return Ok(Some((
                AstType::never(self.ctx),
                DeclaredAttributes::default(),
            )));
        }
        if args.is_empty()
            && let Some(parameter) = self.lookup_tparam(name)
        {
            return Ok(Some((parameter, DeclaredAttributes::default())));
        }
        // `Bool` is still the compiler's own spelling; `Int`, `UInt`, and
        // `Float64` resolve through `std.simd`'s comptime aliases.
        if args.is_empty() && name == LangItem::Bool.linked() {
            return Ok(Some((
                AstType::bool(self.ctx),
                DeclaredAttributes::default(),
            )));
        }
        if name == LangItem::Simd.linked() && !self.simd_declared_application(args) {
            return self.simd_type(args).map(Some);
        }
        if name == "$pack" {
            let (elements, attributes) = self.tuple_element_types(args)?;
            let attributes =
                DeclaredAttributes::of_builtin(&self.seam, name, PACK_PARAMS, args, attributes)?;
            return Ok(Some((
                AstType::runtime_pack(self.ctx, elements),
                attributes,
            )));
        }
        if name == "__RuntimeTuple" {
            let (elements, attributes) = self.tuple_element_types(args)?;
            let attributes =
                DeclaredAttributes::of_builtin(&self.seam, name, PACK_PARAMS, args, attributes)?;
            return Ok(Some((AstType::storage_of(self.ctx, elements), attributes)));
        }
        // Compiler-private tagged-union storage (the self-hosted
        // `Variant`'s field): the intrinsic union type, reachable only
        // from bundled standard-library sources.
        if name == mojito_types::types::VARIANT_STORAGE_TYPE_NAME {
            if !self.bundled_stdlib_declaration {
                return Err(TypeError::Unsupported(format!(
                    "'{name}' is compiler-private storage; use Variant from std.utils"
                )));
            }
            return self.variant_type(args).map(Some);
        }
        // The case-indexed storage of an `enum`: the intrinsic union over
        // the case payload types, which may repeat and may be none at all.
        if name == mojito_types::types::ENUM_STORAGE_TYPE_NAME {
            if !self.enum_storage_allowed() {
                return Err(TypeError::Unsupported(format!(
                    "'{name}' is the storage of an 'enum'; declare one instead"
                )));
            }
            return self.enum_storage_type(args).map(Some);
        }
        if name == "_" && args.is_empty() {
            return Ok(Some((
                AstType::infer(self.ctx),
                DeclaredAttributes::default(),
            )));
        }
        if name == LangItem::DType.linked()
            && args.is_empty()
            && !self.declares_lang_struct(LangItem::DType)
        {
            return Ok(Some((
                AstType::dtype(self.ctx),
                DeclaredAttributes::default(),
            )));
        }
        Ok(None)
    }

    /// The anonymous type binder upstream's `Some[X]` binds its trait
    /// parameter to, before a declaration owns it
    /// ([`declare_existential`]): `X` evaluated to its trait value (a trait, a trait
    /// constant, a `&` composition) bounds it by those traits, and a
    /// function type bounds it as a callable (`Some[def(var Int)]`). A
    /// trait-valued binder (`Some[Tr]` over `Tr: type_of(Writable)`,
    /// `Some[Self.Tr]`) bounds it symbolically: by the binder's declared
    /// trait set, until a substitution binds the trait it receives.
    /// `None` when `X` is none of these.
    fn existential_type(&self, argument: &Expr) -> Result<Option<AstType>, TypeError> {
        if let Some((trait_param, declared)) = self.trait_valued_argument(argument) {
            let body = ParamTypeBody::Binder {
                binder: PayloadBinder::from_ref(&trait_param_existential_binder(&trait_param)),
                bounds: declared,
                callable_bound: None,
                trait_param: Some(PayloadBinder::from_ref(&trait_param)),
            };
            return Ok(Some(AstType::param(self.ctx, body)));
        }
        let (spelling, bounds, callable_bound) =
            if let ExprKind::FunctionType(callable) = &argument.kind {
                let bound = self.function_type(callable)?;
                (self.spelled_type(bound), Vec::new(), Some(bound.0))
            } else if let ExprKind::Identifier(trait_name) = &argument.kind
                && (COMPILER_TRAITS.contains(&trait_name.as_str())
                    || self.traits.contains_key(trait_name)
                    || self.predeclared_traits.contains(trait_name))
            {
                (trait_name.clone(), vec![trait_name.clone()], None)
            } else if let Some(value) = self.trait_value(argument) {
                let traits = value?.traits;
                (traits.join(" & "), traits, None)
            } else {
                return Ok(None);
            };
        let body = ParamTypeBody::Binder {
            binder: PayloadBinder::from_ref(&existential_binder(&spelling)),
            bounds,
            callable_bound,
            trait_param: None,
        };
        Ok(Some(AstType::param(self.ctx, body)))
    }

    /// The trait-valued binder `argument` builds to (`Tr`, `Self.Tr`), with
    /// its declared trait set, as the one compile-time builder reads it.
    fn trait_valued_argument(&self, argument: &Expr) -> Option<(ParamRef, Vec<String>)> {
        let built = self.compile_dependent_ct_expr(argument).ok()?;
        let declared = self.value_type(&built)?.metatype_traits(self.ctx)?;
        Some((built.as_decl_ref()?.clone(), declared))
    }

    /// Resolve a struct application's explicit compile-time arguments over
    /// the struct's whole declared list, in one solve, as upstream binds a
    /// type's parameter list ([`Self::struct_bracket`]). The resolved
    /// arguments hold each origin argument at its binder's position:
    /// origin arguments are part of the struct's checked identity, and a
    /// slot the application leaves to inference is [`OriginPayload::Unbound`].
    pub(super) fn resolve_struct_use_args(
        &self,
        name: &str,
        args: &[mojito_ast::ast::ParamArg],
        patterns: &[AstType],
        actuals: &[AstType],
    ) -> Result<BoundParameters, TypeError> {
        let Some(info) = self.structs.get(name) else {
            return Err(TypeError::UnknownType(name.to_string()));
        };
        let params = info.params.generator(self.ctx);
        let bracket = self.struct_bracket(name, args)?;
        let BoundParameters {
            subst,
            arguments,
            attributes,
            ..
        } = self.resolve_explicit_use_params(
            name,
            &DeclaredParams::new(self.ctx, &params),
            (args, &bracket.explicit),
            patterns,
            actuals,
        )?;
        Ok(BoundParameters {
            subst,
            arguments: self.place_struct_bracket(info, arguments, None, &bracket)?,
            attributes,
            origins: Vec::new(),
        })
    }

    /// The explicit arguments of struct `name`'s application `args`, bound
    /// over its whole declared list as a type's bracket
    /// ([`BracketUse::Type`]): each origin and `mut=` argument in its
    /// binder's slot, and each type argument resolved once, for
    /// [`Self::resolve_explicit_use_params`] to read back. A type
    /// application must bind its origin binders
    /// ([`Self::check_struct_application`]).
    pub(super) fn struct_bracket(
        &self,
        name: &str,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<StructBracket, TypeError> {
        let params = self.struct_params(name);
        let params =
            (params.as_ref()).map_or_default(|params| DeclaredParams::new(self.ctx, params));
        // Only the outermost application of a collected storage annotation
        // reports its demands; nested applications resolve uncollected.
        let collecting = self.storage_origin_demands.take();
        let strictness = self.application_strictness();
        let explicit =
            self.explicit_bracket_args(name, &params, args, BracketUse::Type(strictness));
        if let Some(mut demands) = collecting {
            if let Ok(explicit) = &explicit {
                let bound = (explicit.origins().iter())
                    .filter(|bound| !self.is_unbound(bound.origin))
                    .map(|bound| (params.params()[bound.slot].pog.name.clone(), bound.origin));
                demands.extend(bound);
            }
            self.storage_origin_demands.replace(Some(demands));
        }
        let explicit = explicit?;
        let bound: Vec<BoundOrigin> = explicit
            .origins()
            .iter()
            .filter(|bound| !self.is_unbound(bound.origin))
            .cloned()
            .collect();
        let origins = (params.origin_numbers())
            .map(|id| {
                bound
                    .iter()
                    .find(|origin| origin.id.0 == id)
                    .map_or_else(|| self.unbound_origin(), |origin| origin.origin)
            })
            .collect();
        // A signature's origin naming an argument's places binds its slot
        // only per call, but its `mut=` is the argument's already.
        let argument_mutabilities = explicit
            .origins()
            .iter()
            .filter(|bound| self.is_unbound(bound.origin))
            .filter_map(|bound| {
                let mutability = bound.mutability.clone()?;
                let origin = params.origin(bound.id.0)?;
                let governing = params.governing_mutability(self.ctx, origin)?;
                self.slot_mutability(bound.origin, Some(&mutability))
                    .map(|value| (governing.param_id(), value))
            });
        let mutabilities = explicit
            .mutabilities()
            .iter()
            .filter_map(|bound| Some((bound.id.clone(), bound.value.as_expr()?.clone())))
            .chain(argument_mutabilities)
            .collect();
        Ok(StructBracket {
            explicit,
            origins,
            bound,
            mutabilities,
        })
    }

    /// The instance of the struct `info` an application bound as `bracket`
    /// names, its argument binders taking `view` and its origin binders the
    /// origins of `instance`, when there is one, else the application's
    /// ([`Self::place_struct_origins`]).
    pub(super) fn place_struct_bracket(
        &self,
        info: &super::StructInfo,
        view: impl IntoIterator<Item = TyArg>,
        instance: Option<AstType>,
        bracket: &StructBracket,
    ) -> Result<Vec<TyArg>, TypeError> {
        let origins = self.instance_origins_or(instance, &bracket.origins);
        self.place_struct_origins(&info.params, view, origins, &bracket.mutabilities)
    }

    /// Check that a type application of `name` binds its declared list
    /// `params`, as upstream's type expression must ("use '[]' to bind
    /// missing parameters"): unless the position leaves parameters to
    /// inference ([`Self::application_strictness`]), a nonempty bracket
    /// binds each explicit origin binder, and a concrete position spells
    /// none as `_`. A pack the bracket's positional arguments fill leaves
    /// the origin binders after it to keywords, so a bracket naming none of
    /// them binds the pack alone.
    pub(super) fn check_struct_application(
        name: &str,
        params: &DeclaredParams<'_>,
        bound: &[Vec<(usize, &mojito_ast::ast::ParamArg)>],
        strictness: super::StorageStrictness,
    ) -> Result<(), TypeError> {
        if strictness == super::StorageStrictness::Off || bound.iter().all(Vec::is_empty) {
            return Ok(());
        }
        let explicit_origins = || {
            (params.params().iter())
                .zip(bound)
                .filter(|(param, _)| param.is_origin() && !param.infer_only())
        };
        let packed = (params.params().iter()).any(|param| !param.infer_only() && param.variadic())
            && explicit_origins().all(|(_, arguments)| arguments.is_empty());
        if packed {
            return Ok(());
        }
        for (param, arguments) in explicit_origins() {
            let Some(&(_, argument)) = arguments.first() else {
                return Err(TypeError::CannotInferParam {
                    name: name.to_string(),
                    param: param.pog.name.clone(),
                });
            };
            if strictness == super::StorageStrictness::Full
                && mojito_ast::call::unbound_marker(argument).is_some()
            {
                return Err(TypeError::NotConcrete(format!("{name}[_]")));
            }
        }
        Ok(())
    }

    /// The checked parameter list of struct `name`, when it is registered.
    pub(super) fn struct_params(&self, name: &str) -> Option<std::cell::Ref<'_, GeneratorType>> {
        (self.structs.get(name)).map(|info| info.params.generator(self.ctx))
    }

    /// Resolve a return annotation: explicit origin slots must be applied
    /// there (a bare origin-slotted generic or a placeholder is not concrete,
    /// pin-attested), while an applied origin expression naming places only
    /// the body can resolve (`origin_of(self.entries)`) is accepted
    /// syntactically and erased.
    pub(super) fn resolve_return_annotation(
        &self,
        annotation: &Expr,
    ) -> Result<AstType, TypeError> {
        let saved = self.signature_origin_leniency.replace(true);
        let result = self.resolve_storage_annotation(annotation, super::StorageStrictness::Full);
        self.signature_origin_leniency.set(saved);
        result
    }

    /// Resolve the return annotation of a compiler-generated (`$`-mangled)
    /// specialization: it rebinds an already-checked annotation whose origin
    /// identity is legitimately erased, so signature concreteness does not
    /// apply, but an origin expression naming a parameter place
    /// (`Span[T, origin_of(xs)]` cloned as `view$Int`) is still accepted
    /// syntactically and erased rather than judged against the erased binder.
    pub(super) fn resolve_generated_return_annotation(
        &self,
        annotation: &Expr,
    ) -> Result<AstType, TypeError> {
        let saved = self.signature_origin_leniency.replace(true);
        let generated = self.generated_declaration.replace(true);
        let result = self.resolve_storage_annotation(annotation, super::StorageStrictness::Off);
        self.generated_declaration.set(generated);
        self.signature_origin_leniency.set(saved);
        result
    }

    /// [`Self::resolve_storage_annotation`] that also returns the explicit
    /// origin arguments the annotation's outermost struct application
    /// supplied (`var w: StringSpan[ImmStaticOrigin] = s`, `var v: Span[Int,
    /// origin_of(xs)] = xs`), erased from the resolved type, so the binding
    /// site can judge its initializer against them.
    pub(super) fn resolve_storage_annotation_with_origins(
        &self,
        annotation: &Expr,
        strictness: super::StorageStrictness,
    ) -> Result<(AstType, Vec<(String, OriginKey)>), TypeError> {
        let saved = self.storage_origin_demands.replace(Some(Vec::new()));
        let result = self.resolve_storage_annotation(annotation, strictness);
        let demands = self
            .storage_origin_demands
            .replace(saved)
            .unwrap_or_default();
        result.map(|ty| (ty, demands))
    }

    /// Resolve a type annotation in a storage position (a struct field or a
    /// local `var` type): explicit origin slots must be bound there, because
    /// storage has no constructor value argument to infer them from.
    pub(super) fn resolve_storage_annotation(
        &self,
        annotation: &Expr,
        strictness: super::StorageStrictness,
    ) -> Result<AstType, TypeError> {
        let saved = self.strict_storage_annotation.replace(strictness);
        let result = self.emit_expr_type(annotation);
        self.strict_storage_annotation.set(saved);
        result
    }

    /// The `comptime` binding annotation `annotation` as shown when it
    /// spells a parametric struct bare (`comptime x: W = W[1]()`), whose
    /// value cannot be constructed, as at the pin.
    pub(super) fn unconstructible_comptime_annotation(&self, annotation: &Expr) -> Option<String> {
        let ExprKind::Identifier(name) = &annotation.kind else {
            return None;
        };
        let info = self.structs.get(name)?;
        unbound_struct_spelling(self.ctx, name, &info.params)
    }

    /// Accept one resolved origin argument against its declared slot: a slot
    /// declared `Origin[mut=True]` rejects a provably immutable argument, and
    /// a value-shaped accepted argument records `origin` as its attribute —
    /// it is compile-time data on the construction, never a runtime value. A
    /// storage annotation is never lowered, so its arguments record nothing.
    /// Answers the bracket attribute the argument bound to.
    /// How strictly the struct application being resolved must bind its
    /// parameters. A struct applied as a type argument of another
    /// application (`List[RefBox]`, `List[W]`) must name a concrete type in
    /// every position, as at the pin; only the outermost application may
    /// leave parameters to inference. A compiler-generated declaration
    /// rebinds already-checked spellings and keeps its context's leniency.
    pub(super) fn application_strictness(&self) -> super::StorageStrictness {
        let generated = self.generated_declaration.get()
            || (self.self_ty.as_ref())
                .and_then(|ty| ty.handle().non_pointer_struct(self.ctx))
                .is_some_and(|applied| applied.symbol.contains('$'));
        if self.annotation_depth.get() > 1 && !generated {
            super::StorageStrictness::Full
        } else {
            self.strict_storage_annotation.get()
        }
    }

    /// Reject `argument`, an origin argument of parameter `param` of `name`,
    /// when it is not the binder's representation: the raw `!lit.origin`
    /// an `X._mlir_origin` reads and the `Origin` value `X` are distinct
    /// types, and each binder takes only its own.
    pub(super) fn check_origin_argument_representation(
        &self,
        name: &str,
        param: &DeclaredParam<'_>,
        argument: &mojito_ast::ast::ParamArg,
    ) -> Result<(), TypeError> {
        let mut value = argument;
        while let mojito_ast::ast::ParamArg::Named { value: inner, .. } = value {
            value = inner;
        }
        let lit = param.is_raw_origin();
        if !param.is_origin()
            || origin_placeholder(value)
            || self.origin_argument_is_raw(value) == lit
        {
            return Ok(());
        }
        let fixed = (self.resolve_origin_param_arg(value).ok()).and_then(|(_, own)| own?.known());
        let expected = match param.mutability_binder(self.ctx) {
            Some(binder) if lit => format!("LITOrigin[{}]", binder.name),
            Some(binder) => format!("{}[mut={}]", LangItem::Origin.name(), binder.name),
            None if param.is_origin_set(self.ctx) => LangItem::OriginSet.name().to_string(),
            None => {
                let fixed = param.declared_mutability(self.ctx);
                super::origin_value_type(fixed.and_then(|slot| slot.known()), lit)
            }
        };
        Err(TypeError::TypeMismatch {
            expected,
            found: super::origin_value_type(fixed, !lit),
            context: format!("value passed to '{}' of '{name}'", param.pog.name),
        })
    }

    /// The origin set origin argument `value` converts to, as upstream
    /// converts a bracket value to `!lit.origin.set`: a raw `!lit.origin`
    /// ([`Self::origin_argument_is_raw`]) is the set of its one origin, and
    /// a use of an in-scope `OriginSet` binder is that binder. `None` for
    /// any other argument, an `Origin` value included.
    pub(super) fn origin_set_argument(
        &self,
        value: &mojito_ast::ast::ParamArg,
    ) -> Option<Result<OriginKey, TypeError>> {
        let binder = match value {
            mojito_ast::ast::ParamArg::Value(expr) => super::origin_binder_name(expr),
            mojito_ast::ast::ParamArg::Named { .. } => None,
        };
        if self.origin_argument_is_raw(value) {
            return Some(self.explicit_origin_argument(value));
        }
        binder
            .and_then(|name| self.enclosing_origin_set_binder(name))
            .map(|id| Ok(binder_origin(self.ctx, id)))
    }

    /// Whether origin argument `value` is a raw `!lit.origin` rather than
    /// an `Origin` value: a raw read ([`super::reads_raw_origin`]), or a
    /// use of an in-scope origin binder (`r`, `Self.r`) declared raw.
    fn origin_argument_is_raw(&self, value: &mojito_ast::ast::ParamArg) -> bool {
        use mojito_ast::ast::ParamArg;
        let binder = match value {
            ParamArg::Value(expr) => super::origin_binder_name(expr),
            ParamArg::Named { .. } => None,
        };
        super::reads_raw_origin(value)
            || binder
                .and_then(|name| self.enclosing_origin_type_param(name))
                .is_some_and(|(_, origin)| origin.declared().is_raw_origin())
    }

    /// Resolve the type-valued sequence at the base of an indexed type
    /// projection, with the meta-type its elements have. A source value may
    /// expose such a sequence through an associated compile-time member; its
    /// runtime value is never inspected.
    pub(super) fn dependent_type_sequence(
        &self,
        projection: &Expr,
    ) -> Result<(Vec<AstType>, MetaTy), TypeError> {
        let ExprKind::Member {
            object,
            field: name,
        } = &projection.kind
        else {
            return Err(dependent_indexing_unsupported());
        };
        let bound = match &object.kind {
            ExprKind::Identifier(binding) => self.lookup(binding),
            _ => None,
        };
        let base_ty = bound.map_or_else(|| self.emit_expr_type(object), Ok)?;

        // Public Tuple exposes its concrete element pack as `Ts`. Use the
        // checked nominal arguments, never its generated symbol text.
        let absent = || TypeError::NoSuchAssociatedType {
            object_type: self.spelled_type(base_ty),
            member: name.clone(),
        };
        let applied = base_ty.non_pointer_struct(self.ctx).ok_or_else(absent)?;
        let struct_name = applied.symbol.as_str();
        // An element is a value of the trait the struct's pack declares, as
        // upstream types its `param_list.get` by the pack's list.
        let element = self
            .structs
            .get(struct_name)
            .and_then(|info| {
                let params = info.params.generator(self.ctx);
                let params = DeclaredParams::new(self.ctx, &params);
                let list = params.type_pack_list(self.ctx, name)?;
                match self.binder_meta(list).ok()? {
                    MetaTy::ParamList(element) if element.type_traits().is_some() => Some(*element),
                    _ => None,
                }
            })
            .unwrap_or(MetaTy::Type);
        if name == "Ts"
            && let Some(elements) = base_ty.tuple_elements(self.ctx)
        {
            return Ok((elements, element));
        }

        let info = self
            .structs
            .get(struct_name)
            .ok_or_else(|| TypeError::UnknownType(struct_name.to_string()))?;
        let value = info.associated.get(name).ok_or_else(absent)?;
        let Some(CtValue::Tuple(values) | CtValue::List(values)) = value.as_constant() else {
            return Err(absent());
        };
        let arguments = self.held_arguments(&applied.args)?;
        let params = info.params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let substitution = SolvedTypes::of_instance(&self.seam, &params, &arguments)?;
        let elements = values
            .iter()
            .map(|value| match value {
                CtValue::Type(ty) => {
                    let ty = substitution.rebound_type(self.ctx, self.type_handle(ty)?);
                    Ok(self.resolve_assoc_ty(ty))
                }
                _ => Err(TypeError::NotComptime(format!(
                    "{}.{name} contains a non-type value",
                    self.spelled_type(base_ty)
                ))),
            })
            .collect::<Result<_, _>>()?;
        Ok((elements, element))
    }

    /// The type at `index` of `elements`: one of them when the index is
    /// closed, and otherwise the selection itself, for a later specialization
    /// to make. The selection is typed `meta`.
    pub(super) fn resolve_dependent_index(
        &self,
        elements: &[AstType],
        index: &ParamExpr,
        meta: &MetaTy,
    ) -> Result<AstType, TypeError> {
        let ctx = self.ctx;
        // Selecting a type needs the index's value, so it is evaluated.
        let index = self.param_context.fold(index).map_err(param_error)?;
        let index = held(self.seam.key(&index))?;
        let kind = held(self.seam.meta_type(meta))?;
        let elements: Vec<_> = elements.iter().map(|element| element.0).collect();
        list::select(ctx, &elements, index, kind)
            .map(|selected| AstType::denoted(ctx, selected))
            .map_err(param_error)
    }

    /// `ty` once a generic use has supplied its value parameters: each
    /// reference to one `values` binds replaced, in its origins too.
    pub(super) fn resolve_dependent_ty(
        &self,
        ty: AstType,
        values: &DependentValues,
    ) -> Result<AstType, TypeError> {
        resolve_values(&self.seam, ty, &values.bindings).map_err(param_error)
    }

    pub(super) fn associated_type_for_self(&self, name: &str) -> Result<AstType, TypeError> {
        if let Some(reqs) = self.trait_self_comptime.last()
            && let Some(req) = reqs.get(name)
        {
            return match req {
                CtMemberReq::Type { .. } => {
                    let base = AstType::self_type(self.ctx);
                    Ok(AstType::associated(self.ctx, base, name, Vec::new()))
                }
                CtMemberReq::Value(_) => Err(TypeError::NoSuchAssociatedType {
                    object_type: "Self".to_string(),
                    member: name.to_string(),
                }),
            };
        }
        let Some(self_ty) = self.self_ty.as_ref().map(TableType::handle) else {
            return Err(TypeError::UnknownSelfParam(name.to_string()));
        };
        if self_ty
            .non_pointer_struct(self.ctx)
            .is_some_and(|applied| !self.structs.contains_key(&applied.symbol))
        {
            return Err(TypeError::UnknownSelfParam(name.to_string()));
        }
        self.associated_type_from_base(self_ty, name, &[])
    }

    pub(super) fn associated_type_from_base(
        &self,
        base: AstType,
        name: &str,
        args: &[TyArg],
    ) -> Result<AstType, TypeError> {
        let absent = || TypeError::NoSuchAssociatedType {
            object_type: self.spelled_type(base),
            member: name.to_string(),
        };
        let open = || {
            self.argument_handles(args)
                .map(|args| AstType::associated(self.ctx, base, name, args))
        };
        if let Some(applied) = base.non_pointer_struct(self.ctx) {
            return self.declared_associated_type(base, &applied, name, args);
        }
        if base.is_type_parameter(self.ctx) {
            let bounds = self.refined_bound(base).unwrap_or_default();
            return match self.lookup_trait_assoc_type(&bounds, name) {
                Some(_) => open(),
                None => Err(absent()),
            };
        }
        if base.is_associated(self.ctx) {
            return open();
        }
        // A vector's `!kgen.simd` storage type, its `_mlir_value`'s.
        if base.is_simd(self.ctx) && name == "_mlir_type" && args.is_empty() {
            return Ok(base.simd_storage(self.ctx).unwrap_or(base));
        }
        // A member alias `SIMD` or `Pointer` declares, over the type's
        // parameters; a pointer's type parameter too (`type_of(p).T`).
        let declares = |info: &super::StructInfo| {
            info.associated.contains_key(name)
                || info.parameterized_associated.contains_key(name)
                || (base.is_pointer(self.ctx)
                    && DeclaredParams::new(self.ctx, &info.params.generator(self.ctx))
                        .arguments_params()
                        .any(|param| param.pog.name == name))
        };
        match self.nominal_struct(base) {
            Some(applied) if self.structs.get(&applied.symbol).is_some_and(declares) => {
                self.declared_associated_type(base, &applied, name, args)
            }
            _ => Err(absent()),
        }
    }

    /// The associated member `name` of the declared struct `base` applies,
    /// which `applied` is the application of.
    fn declared_associated_type(
        &self,
        base: AstType,
        applied: &StructType,
        name: &str,
        args: &[TyArg],
    ) -> Result<AstType, TypeError> {
        let absent = || TypeError::NoSuchAssociatedType {
            object_type: self.spelled_type(base),
            member: name.to_string(),
        };
        let info = self
            .structs
            .get(&applied.symbol)
            .ok_or_else(|| TypeError::UnknownType(applied.symbol.clone()))?;
        let targs = &self.held_arguments(&applied.args)?;
        // A parameterized associated member instantiated by a conforming
        // struct: substitute the application's arguments into its template.
        if let Some(member) = info.parameterized_associated.get(name) {
            let member = member.clone();
            let params = self.argument_params(&info.params);
            let targs = info.view_arguments(self.ctx, targs).into_owned();
            return self.resolve_parameterized_member(base, name, &member, &params, &targs, args);
        }
        let params = info.params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let view = params.view(targs);
        let params = params.argument_view();
        // A type parameter of the struct is a member of its application
        // (`List[Int].T`).
        if args.is_empty()
            && let Some(TyArg::Ty(argument)) = (params.params().iter())
                .position(|param| param.pog.name == name)
                .and_then(|index| params.source_argument(self.ctx, &view, index).cloned())
        {
            return self.type_handle(&argument);
        }
        let value = info.associated.get(name).ok_or_else(absent)?;
        if let Some(constraints) = info.associated_constraints.get(name) {
            let environment = ConstraintEnvironment::declared(&params, &view);
            if !(environment.arguments()).any(|argument| self.is_symbolic_argument(argument)) {
                for constraint in constraints {
                    self.validate_constraint_in_environment(
                        &format!("{}.{name}", self.spelled_type(base)),
                        constraint,
                        &environment,
                    )?;
                }
            }
        }
        let ty = self.type_handle(value.as_type().ok_or_else(absent)?)?;
        // The member's type names the struct's own parameters of
        // every kind; the instance binds them all at once.
        Ok(self.resolve_assoc_ty(self.substitute_at_instance(ty, info, targs)))
    }

    /// Expand a generic comptime alias application (`Alias[args]`) into the
    /// aliased type. `resolve_use_params` validates arity, bounds, defaults,
    /// and the alias's declaration constraints — including repeated `where`
    /// clauses, each retaining its own message — through the same contract a
    /// struct application uses; the resulting arguments then substitute into
    /// the symbolic template.
    fn resolve_comptime_alias(
        &self,
        name: &str,
        alias: &ComptimeAlias,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<(AstType, DeclaredAttributes), TypeError> {
        if let Some(generator) = alias.generator.as_deref()
            && (!args.is_empty() || matches!(alias.body, AliasBody::Generator))
        {
            return self.applied_type_at_depth(generator, args);
        }
        if let Some((head, applied)) = self.alias_infer_only_application(alias, args) {
            return self.applied_type_at_depth(head, &applied);
        }
        let template = match &alias.body {
            AliasBody::Type(template) => template,
            AliasBody::Predicate(_) => {
                return Err(TypeError::Unsupported(format!(
                    "'{name}' is a Bool-valued comptime alias, not a type"
                )));
            }
            AliasBody::Value(_) | AliasBody::OriginValue => {
                return Err(TypeError::Unsupported(format!(
                    "'{name}' is a value comptime alias, not a type"
                )));
            }
            AliasBody::Generator => {
                return Err(TypeError::InvariantViolation(format!(
                    "generator alias '{name}' names no struct"
                )));
            }
        };
        let params = alias.params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let BoundParameters {
            arguments: tyargs,
            attributes,
            origins,
            ..
        } = self.resolve_use_params(name, &params, args, &[], &[])?;
        let mut types = SolvedTypes::default();
        let mut values = HashMap::new();
        let mut ids = mojito_types::param_expr::ParamBindings::new();
        for (param, argument) in params.aligned(&tyargs) {
            if let Some(list) = self.forwarded_type_pack(param, argument) {
                ids.bind(param.param_id(), list);
            }
            match (param.decl, argument) {
                (DeclExtra::Type { .. }, TyArg::Ty(ty)) => {
                    types.bind(param.param_id(), self.type_handle(ty)?);
                }
                // A type pack binds its element list: `Ts.values` reads it.
                (DeclExtra::Type { .. } | DeclExtra::Value { .. }, TyArg::Val(value)) => {
                    if let Some(bound) = argument.value_expr() {
                        ids.bind(param.param_id(), bound);
                    }
                    if param.is_value() {
                        values.insert(param.pog.name.clone(), value.clone());
                    }
                }
                _ => {}
            }
        }
        // A spread of a type pack (`Tuple[*Ts]`) expands to its elements.
        let template = super::generics::expand_solved_packs(
            &self.seam,
            template.handle(),
            &alias.params,
            &tyargs,
        );
        let bindings = AssocBindings { types, values, ids };
        // The origin arguments bind the alias's origin binders wherever the
        // template names them, a pointer's provenance included, at the
        // mutability each bound origin gives a parametric binder.
        let tails = super::generics::bracket_origin_keys(&origins);
        let substituted = super::generics::bind_struct_origins(
            &self.seam,
            substitute_assoc(&self.seam, template, &bindings),
            &tails,
            &|_, origin| self.bound_origin_mutability(origin),
        );
        let substituted = bind_alias_origin_placeholders(&self.seam, substituted, &params, args);
        // The symbolic template keeps canonical `Tuple[T, ...]`; a substituted
        // application must re-select the executable nominal implementation so
        // discovery can materialize it.
        Ok((self.resolve_assoc_ty(substituted), attributes))
    }

    /// The struct application an alias declaring no parameters takes
    /// `args` into, when each is a keyword naming an infer-only parameter
    /// the alias's struct application leaves unbound: upstream's alias
    /// keeps such a parameter applicable (`ImmOrigin[_mlir_origin=r]`
    /// over `comptime ImmOrigin = Origin[mut=False]`). `None` for any other
    /// application.
    fn alias_infer_only_application<'a>(
        &self,
        alias: &'a ComptimeAlias,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Option<(&'a str, Vec<mojito_ast::ast::ParamArg>)> {
        use mojito_ast::ast::ParamArg;
        if !alias.params.is_empty(self.ctx) || args.is_empty() {
            return None;
        }
        let (head, written) = alias.value.bracket_application()?;
        let params = self.struct_params(head)?;
        let params = DeclaredParams::new(self.ctx, &params);
        let bound = |keyword: &str| {
            written
                .iter()
                .any(|argument| matches!(argument, ParamArg::Named { name, .. } if name == keyword))
        };
        args.iter()
            .all(|argument| {
                matches!(argument, ParamArg::Named { name: keyword, .. }
                    if !bound(keyword)
                        && (params.params().iter())
                            .any(|param| param.infer_only() && param.pog.name == *keyword))
            })
            .then(|| (head, written.iter().chain(args).cloned().collect()))
    }

    /// Concretely resolve a parameterized associated-type application on a
    /// conforming struct. Binds the struct's own parameters (from its type
    /// arguments) and the member's parameters (from the application's whole
    /// list, one argument per declared parameter) into the member's
    /// symbolic template. The unapplied member stays symbolic.
    ///
    /// # Errors
    ///
    /// An application carrying anything but the whole list, which every
    /// producer builds ([`Self::member_application_arguments`]).
    fn resolve_parameterized_member(
        &self,
        base: AstType,
        name: &str,
        member: &ParameterizedMember,
        struct_params: &TableParams,
        struct_targs: &[TyArg],
        args: &[TyArg],
    ) -> Result<AstType, TypeError> {
        let spelled = || format!("{}.{name}", self.spelled_type(base));
        let (decls, declared, template) = match &member.template {
            MemberTemplate::Type {
                decls,
                declared,
                template,
            } => (decls, declared, template),
            MemberTemplate::Value { .. } => {
                return Err(TypeError::TypeMismatch {
                    expected: "a type".to_string(),
                    found: "a value".to_string(),
                    context: format!("'{}' is a compile-time value member", spelled()),
                });
            }
        };
        if args.is_empty() {
            return Ok(AstType::associated(self.ctx, base, name, Vec::new()));
        }
        if args.len() != member.params.len() {
            return Err(TypeError::InvariantViolation(format!(
                "the application of '{}' carries {} of its {} parameters",
                spelled(),
                args.len(),
                member.params.len()
            )));
        }
        // The struct's own type and value parameters concretize `Self.T` / `Self.n`
        // references in the template, and its type pack binds by identity to
        // the element list the instance closed it at (`Self.Ts[id]`).
        let struct_list = struct_params.generator(self.ctx);
        let struct_list = DeclaredParams::new(self.ctx, &struct_list);
        let mut types = SolvedTypes::of_instance(&self.seam, &struct_list, struct_targs)?;
        let mut values = HashMap::new();
        for (index, param) in struct_list.params().iter().enumerate() {
            if param.is_value()
                && let Some(TyArg::Val(value)) =
                    struct_list.source_argument(self.ctx, struct_targs, index)
            {
                values.insert(param.pog.name.clone(), value.clone());
            }
        }
        let mut ids = mojito_types::param_expr::ParamBindings::new();
        if let Some((pack, elements)) =
            super::generics::bound_pack_elements(self.ctx, struct_params, struct_targs)
        {
            ids.bind(pack, self.param_context.type_list(elements));
        }
        // The member's own explicit parameters concretize from the application:
        // a value binder by its identity, converted at its declared type as a
        // parameter binding converts (`0` at `idx: Int` is `Int(0)`, and an
        // integer at `idx: SIMDLength` is upstream's implicit
        // `SIMDLength.__init__(Int)` applied to it). Origin
        // parameters are keyed by the id assigned while the template was
        // lowered (their position in `enclosing_type_params`).
        let declaring = self
            .nominal_struct(base)
            .and_then(|applied| self.struct_params(applied.symbol.as_str()));
        let struct_names: HashSet<&str> = (declaring.as_ref()).map_or_default(|params| {
            (params.params.pogs.iter())
                .map(|pog| pog.name.as_str())
                .collect()
        });
        let declared = declared.generator(self.ctx);
        let declared = DeclaredParams::new(self.ctx, &declared);
        let mut origins = HashMap::new();
        let mut supplied = HashSet::new();
        for (index, (param, arg)) in member.params.iter().zip(args).enumerate() {
            match arg {
                TyArg::Ty(ty) => {
                    types.bind(
                        member_binder(&member.binder_owner, index, &param.name).id,
                        self.type_handle(ty)?,
                    );
                }
                argument @ TyArg::Val(_) => {
                    let own = (declared.params().iter()).find(|own| own.pog.name == param.name);
                    let value = match own {
                        Some(own) => self.converted_member_argument(argument, own)?,
                        None => argument.clone(),
                    };
                    if let Some(own) = own
                        && let Some(bound) = value.value_expr()
                    {
                        // A pack's arguments are its list binder's.
                        let id = declared.list_of(self.ctx, own).unwrap_or(own).param_id();
                        if !bound.is_placeholder() {
                            supplied.insert(id.clone());
                        }
                        ids.bind(id, bound);
                    }
                    // A member parameter its declaration binds by identity
                    // above never binds by name where the struct declares
                    // that name too (`IteratorType[iterable_mut: Bool, //,
                    // …] = Self` over the struct's own `iterable_mut`): the
                    // name is `Self`'s.
                    if let Some(value) = value.as_expr()
                        && !(own.is_some() && struct_names.contains(param.name.as_str()))
                    {
                        values.insert(param.name.clone(), value.clone());
                    }
                }
                TyArg::Origin(origin, ..) => {
                    origins.insert(
                        OriginParamId((member.param_base + index) as u32),
                        origin.clone(),
                    );
                }
            }
        }
        let decls = decls.generator(self.ctx);
        let decls = DeclaredParams::new(self.ctx, &decls);
        self.validate_member_availability(
            &spelled(),
            &member.availability,
            (&struct_list, struct_targs),
            &decls,
            member
                .params
                .iter()
                .map(|parameter| parameter.name.as_str())
                .zip(args),
        )?;
        // A spread of the member's own type pack (`Tuple[*Ts]`) expands to
        // its elements.
        let elements = (member.params.iter().zip(args)).filter_map(|(parameter, argument)| {
            let own = (decls.params().iter()).find(|own| own.pog.name == parameter.name)?;
            let list = decls.list_of(self.ctx, own).unwrap_or(own);
            (list.is_type_pack().then(|| list.param_id())).zip(argument.type_list_elements())
        });
        let template = super::generics::bind_packs(&self.seam, template.handle(), elements);
        // Each of the member's origin `mut=` binders takes the mutability
        // its bound origin decides, as upstream infers it with the origin;
        // one nothing decides yet is deferred as the origin is.
        let mut open = Vec::new();
        for param in declared.mutability_params() {
            let id = param.param_id();
            // A `mut=` binder the application binds (a requirement's
            // `IteratorType[self_is_mut, o]`) keeps that argument.
            if supplied.contains(&id) {
                continue;
            }
            let governed = (declared.governed_origin_position(self.ctx, param))
                .and_then(|position| origins.get(&origin_number(&declared.params()[position])?));
            let read = governed
                .and_then(|origin| self.slot_mutability(self.seam.origin_key(origin).ok()?, None))
                .filter(|value| !value.is_placeholder());
            match read {
                Some(read) => ids.bind(id, read),
                None if governed.is_some() => open.push(id),
                None => {}
            }
        }
        let template = self.defer_mutability_reads(template, &open);
        let bindings = AssocBindings { types, values, ids };
        // The origin arguments bind the member's origin binders as an
        // alias's bind its own: a pointer's provenance included, at the
        // mutability each bound origin gives a parametric binder. A
        // mutability no `Mutability` spells (a cast to a value binder,
        // `o.unsafe_mut_cast[m]()`) keeps the binder's own.
        let tails = (origins.iter())
            .map(|(id, origin)| Ok((*id, held(self.seam.origin_key(origin))?)))
            .collect::<Result<HashMap<_, _>, TypeError>>()?;
        let substituted = super::generics::bind_struct_origins(
            &self.seam,
            substitute_assoc(&self.seam, template, &bindings),
            &tails,
            &|id, origin| {
                self.bound_origin_mutability(origin)
                    .or_else(|| declared.origin(id.0)?.declared_mutability(self.ctx))
            },
        );
        Ok(self.resolve_assoc_ty(substituted))
    }

    /// `value` bound at the member parameter `param`: at a `SIMDLength`
    /// binder an integer converted as upstream's implicit
    /// `SIMDLength.__init__(Int)` converts it, so `1` is `SIMDLength(1)`, and
    /// any other value converted at the binder's type.
    fn converted_member_argument(
        &self,
        value: &TyArg,
        param: &DeclaredParam<'_>,
    ) -> Result<TyArg, TypeError> {
        if !param.is_value() {
            return Ok(value.clone());
        }
        let lanes = (AstType(param.input).is_simd_length(self.ctx))
            .then(|| value.value_expr())
            .flatten()
            .filter(|lanes| lanes.meta().is_integer());
        let Some(lanes) = lanes else {
            let ty = self.declared_type(param)?;
            let converted = value.as_value().cloned();
            return Ok(converted
                .and_then(|value| value.materialize_as(&ty))
                .map_or_else(|| value.clone(), TyArg::value));
        };
        let length = self.simd_length_of_lanes(&lanes).ok_or_else(|| {
            TypeError::InvariantViolation(format!("'{lanes}' does not convert to a SIMDLength"))
        })?;
        Ok(TyArg::expr(length))
    }

    /// `ty` with its member reads on concrete subjects closed, as a binder
    /// substitution leaves them: a type member (`S.Elem`) becomes the type
    /// the subject binds, and a value member (`S[Int, Bool]._types[0]`,
    /// `Box[S.K]`) the subject's value.
    pub(super) fn resolve_assoc_ty(&self, ty: AstType) -> AstType {
        replaced(self.ctx, ty, &ClosedMembers(self))
    }

    /// Resolve one supplied parameter argument against its declared parameter: a
    /// type parameter takes a type (bound-checked); a value parameter takes a
    /// comptime `Int` or the enclosing struct's own value parameter spelled
    /// `Self.n` (upstream's required spelling inside a struct body). A value
    /// argument of a type parameter is the type its expression denotes
    /// ([`Self::denoted_type`]).
    pub(super) fn resolve_param_arg(
        &self,
        param: &DeclaredParam<'_>,
        arg: &mojito_ast::ast::ParamArg,
    ) -> Result<BoundArgument, TypeError> {
        use mojito_ast::ast::ParamArg;
        let name = &param.pog.name;
        let slot = AstType(param.input);
        let bounds = param.bounds(self.ctx).unwrap_or_default();
        match param.decl {
            // An origin is inferred from a place, never bound by a bracket
            // argument until instances and calls carry their origins in
            // declared order.
            DeclExtra::Origin { .. } => Err(TypeError::Unsupported(format!(
                "an explicit argument for the origin parameter '{name}'"
            ))),
            // A trait is a type in KGEN, so `!kgen.type` binds one
            // (`_MLIR.KGENParamListType[Tr]`, `k[Copyable]()`).
            DeclExtra::Type { .. }
                if matches!(bounds.as_slice(), [only] if only == TYPE_OF_ALL_TYPES)
                    && let Some(ty) = self.trait_type_arg(arg) =>
            {
                self.type_argument(ty?).map(Into::into)
            }
            DeclExtra::Type { .. } => {
                // A bare or parameterized type argument the parser encoded as a
                // value expression binds the type, which is its attribute.
                let ty = match arg {
                    // A pack's spread (`*Ts`) binds the pack.
                    ParamArg::Value(_) if let Some(operand) = arg.spread_operand() => {
                        match (&operand.kind, operand.self_member()) {
                            (_, Some(field)) => self.self_pack_type(&format!("*{field}"))?,
                            (ExprKind::Identifier(pack), None) => {
                                self.applied_type(&format!("*{pack}"), &[])?.0
                            }
                            _ => return Err(TypeError::UnknownType(name.clone())),
                        }
                    }
                    // A reflected field type (`reflect[Q].field_at[0].T`,
                    // or a name bound to one) is an `AnyType` value, which
                    // binds only a binder that asks nothing more of it.
                    ParamArg::Value(expression)
                        if let Some(reflected) =
                            self.reflected_type_operand(expression).transpose() =>
                    {
                        self.check_trait_typed_argument(param, &bounds, &["AnyType".to_string()])?;
                        reflected?
                    }
                    // Any other expression is the type it denotes, built by
                    // the one builder; once it resolves it is the call's
                    // parameter attribute, never a runtime value.
                    // The enclosing struct's value parameter (`Self.n`) is a
                    // value, which a type slot does not take.
                    ParamArg::Value(expression)
                        if let Some(found) = expression.self_member().and_then(|member| {
                            let params = self.self_params.generator(self.ctx);
                            (DeclaredParams::new(self.ctx, &params).params().iter())
                                .find(|own| own.is_value() && own.pog.name == member)
                                .map(|own| self.spelled_type(AstType(own.input)))
                        }) =>
                    {
                        return Err(TypeError::TypeParamValueType {
                            owner: param.id().0.to_string(),
                            param: name.clone(),
                            expected: if bounds.is_empty() {
                                "AnyType".to_string()
                            } else {
                                bounds.join(" & ")
                            },
                            found,
                        });
                    }
                    // A type typed by a trait (a selection from a
                    // `KGENParamList[Trait]`, folded or not) is judged by
                    // that trait alone, as upstream judges the attribute's
                    // type against the binder's.
                    ParamArg::Value(expression) => {
                        let (ty, meta) = self
                            .denoted_typed_type(expression, &format!("type parameter '{name}'"))?;
                        if let Some(traits) = meta.type_traits() {
                            self.check_trait_typed_argument(param, &bounds, traits)?;
                            return self.type_argument(ty).map(Into::into);
                        }
                        ty
                    }
                    ParamArg::Named { value, .. } => {
                        return self.resolve_param_arg(param, value);
                    }
                };
                self.check_type_argument_bounds(name, &bounds, ty)?;
                self.type_argument(ty).map(Into::into)
            }
            DeclExtra::Value { .. } if let Some(bound) = slot.metatype_traits(self.ctx) => self
                .resolve_trait_param_arg(param, &bound, arg)
                .map(BoundArgument::attribute),
            DeclExtra::Value { .. } if slot.value_generator(self.ctx).is_some() => self
                .resolve_generator_param_arg(param, slot, arg)
                .map(BoundArgument::attribute),
            // A leading-dot argument (`f[.bool]()`) names a member of the
            // parameter's declared type, as upstream resolves it against
            // the parameter's type.
            DeclExtra::Value { .. }
                if let ParamArg::Value(expr) = arg
                    && super::inference::contextual_root_span(expr).is_some() =>
            {
                let base = self.contextual_parameter_base(slot, expr)?;
                let rewritten =
                    super::inference::with_contextual_root(expr, &ExprKind::Identifier(base));
                let resolved = self.resolve_param_arg(param, &ParamArg::Value(rewritten))?;
                // The argument's own nodes are typed against the parameter,
                // so a later read of the bracket takes the resolved base.
                let _position = self.comptime_position();
                self.infer_with_expected(expr, slot, true)?;
                Ok(resolved)
            }
            // A list or set display at a type that takes it, or a brace at
            // any other type but a dictionary, is the construction
            // upstream's parser emits for it (`T(a, b,
            // __list_literal__=None)`, `T(a, b, __set_literal__=None)`,
            // `T(a, b)`): the argument is that construction's value.
            DeclExtra::Value { .. }
                if let ParamArg::Value(expr) = arg
                    && let Some(construction) = self.display_construction(expr, slot) =>
            {
                let resolved = self.resolve_param_arg(param, &ParamArg::Value(construction?))?;
                let _position = self.comptime_position();
                self.infer_with_expected(expr, slot, true)?;
                Ok(resolved)
            }
            DeclExtra::Value { .. } => match arg {
                ParamArg::Value(expr) => {
                    if slot.callable(self.ctx).is_some() {
                        return self
                            .resolve_callable_param_arg(param, name, slot, expr)
                            .map(Into::into);
                    }
                    // Source validation types before the elaborator folds a
                    // value argument it alone can evaluate (a vector
                    // constructor keying `AHasher[SIMD[DType.uint64, 4](0)]`);
                    // the application stays symbolic in that argument, and
                    // the executable check sees the folded value.
                    // An argument computed from parameters still open
                    // (`self[Self.Ts.length - 1 - i]`) is that expression,
                    // and a binder in scope shadows a module constant of its
                    // name (a `comptime for i` under a module `comptime i`).
                    // A scalar or a `String` computed some other way from
                    // them (`h(L[0])`, `n > 2`, `pick(n)`) is the application
                    // of the function lifted for it.
                    let _lifting = self.lifting_position();
                    // A tuple or list display at a struct slot is the
                    // application of the literal constructor its slot
                    // selects, and so is a closed tuple constant's folded
                    // value, at its natural type.
                    let applied = |applied: Result<ParamExpr, TypeError>| {
                        applied.map_err(|error| match error {
                            TypeError::TypeMismatch {
                                expected, found, ..
                            } => TypeError::TypeMismatch {
                                expected,
                                found,
                                context: format!("value parameter '{name}'"),
                            },
                            error => error,
                        })
                    };
                    let constructed = slot.non_pointer_struct(self.ctx).is_some();
                    let display = constructed
                        .then(|| self.display_application(expr, Some(slot)))
                        .flatten();
                    let value = match display {
                        Some(display) => {
                            return Ok(applied_display_argument(applied(display)?));
                        }
                        None => match self.fold_ct_expr(expr).map(TyArg::expr) {
                            Ok(value) if constructed => {
                                match value
                                    .as_value()
                                    .and_then(|closed| self.aggregate_application(closed, slot))
                                {
                                    Some(aggregate) => {
                                        return Ok(applied_display_argument(applied(aggregate)?));
                                    }
                                    None => value,
                                }
                            }
                            Ok(value) => value,
                            Err(error) => match self
                                .lifted_application(expr)
                                .filter(|expression| expression.as_constant().is_none())
                            {
                                Some(expression) => TyArg::expr(expression),
                                None => return Err(self.unevaluated_argument(error, expr)),
                            },
                        },
                    };
                    let value = value
                        .as_residual()
                        .and_then(|application| {
                            self.string_parameter_application(application, slot)
                        })
                        .map_or(value, TyArg::expr);
                    if let Some(expression) = value.as_residual()
                        && expression.as_type().is_none()
                    {
                        self.record_compiled_expression(expr, expression);
                    }
                    // A struct over an applied module constant is its own
                    // type at the pin (`Buf[f(7)]` is not `Buf[8]`), which no
                    // instance below the waist can be named by yet.
                    if self.structs.contains_key(param.id().0)
                        && let Some(applied) = value.as_residual()
                        && applied.as_constant().is_none()
                        && applied.require_constant().is_ok()
                    {
                        return Err(TypeError::Unsupported(format!(
                            "a module constant that applies a function cannot be a struct \
                             argument yet: '{applied}'"
                        )));
                    }
                    // A type bound to a value slot is its metatype there, which
                    // converts to no value type, as at the pin: even the slot's
                    // own type (`Box[Int]` over `n: Int`) is `AnyStruct[Int]`.
                    if let Some(bound) = value.as_type_value()
                        && let Some(error) = self.type_value_mismatch(self.asked(bound), slot)
                    {
                        let (expected, found) = match error {
                            TypeError::MetatypeConversion { found, expected } => (expected, found),
                            TypeError::TypeAsInstance(ty) => {
                                (ty.clone(), format!("AnyStruct[{ty}]"))
                            }
                            error => return Err(error),
                        };
                        return Err(TypeError::ParamValueType {
                            callee: super::generics::binder_callee(&param.param_id()),
                            param: name.clone(),
                            expected,
                            found,
                        });
                    }
                    let actual = self
                        .member_value_type(expr)
                        .or_else(|| {
                            value
                                .as_expr()
                                .and_then(|value| self.argument_value_ty(value, slot))
                        })
                        .ok_or_else(|| TypeError::TypeMismatch {
                            expected: self.elided_type(slot),
                            found: "a non-materializable compile-time value".to_string(),
                            context: format!("value parameter '{name}'"),
                        })?;
                    let listed = slot.param_list_element(self.ctx);
                    if actual.param_list_element(self.ctx).is_some()
                        && listed.is_some_and(|ty| ty.trait_type_bound(self.ctx).is_some())
                    {
                        if !self.param_list_converts(actual, slot) {
                            return Err(self.param_list_argument_error(param, name, actual, slot));
                        }
                        // The list binds as its slot's type, so an open list
                        // of plain types is a list of the slot's trait.
                        if let Some(list) = value.as_residual() {
                            let slot = MetaTy::value(self.held_type(slot)?);
                            let typed = self.param_context.list_at(list, &slot);
                            if typed != *list {
                                return Ok(BoundArgument {
                                    value: TyArg::expr(typed),
                                    attribute: true,
                                });
                            }
                        }
                    } else if let Some(lanes) = self.simd_length_lanes(
                        actual,
                        slot,
                        &value.value_expr().ok_or_else(|| {
                            param_error(mojito_types::param_expr::ParamError::NotConstant(
                                value.to_string(),
                            ))
                        })?,
                    ) {
                        let lanes = lanes?;
                        let lanes = lanes.as_i64().map_or_else(
                            || TyArg::expr(lanes),
                            |lanes| TyArg::value(CtValue::Int(lanes)),
                        );
                        return Ok(BoundArgument::attribute(lanes));
                    } else if !self.converts_by_origins(actual, slot)
                        // The origins a call binds from a compile-time
                        // argument are its checked type's
                        // ([`Self::bracket_origin_places`]), which a folded
                        // value's type need not spell.
                        && !self
                            .probe(|| self.compile_time_argument_ty(arg))
                            .is_some_and(|checked| self.converts_by_origins(checked, slot))
                    {
                        // A struct parameter converts its argument through
                        // the `@implicit` constructor a run-time argument's
                        // own type selects (a literal its `IntLiteral` one).
                        // An annotated constant (`comptime T: StaticString =
                        // "x"`) whose value folds to a literal converts from
                        // that literal, as its binding did.
                        let source = match self.argument_source_type(expr, &value, actual) {
                            declared if self.converts_by_origins(declared, slot) => actual,
                            declared => declared,
                        };
                        let mut parameter = None;
                        let converted =
                            self.implicit_parameter_application(source, slot, |ty| {
                                parameter = Some(ty);
                                self.applied_argument(expr, ty)
                            })?;
                        let (Some(application), Some(parameter)) = (converted, parameter) else {
                            return Err(TypeError::TypeMismatch {
                                expected: self.elided_type(slot),
                                found: self.elided_type(actual),
                                context: format!("value parameter '{name}'"),
                            });
                        };
                        self.record_literal_materializations(expr, source, parameter)?;
                        // The converted value is the constructor's call node,
                        // never the argument expression's run-time value.
                        return Ok(BoundArgument::attribute(TyArg::expr(application)));
                    }
                    self.record_literal_materializations(expr, actual, slot)?;
                    // A type list (`Ts.values`), a closed raw list of
                    // values, or a KGEN string has no run-time form.
                    let closed_value_list = matches!(value.as_value(), Some(CtValue::Tuple(elements))
                        if !elements.iter().any(|element| matches!(element, CtValue::Type(_))));
                    let attribute =
                        value.is_compile_time_only() || (closed_value_list && listed.is_some());
                    let bound = |value| BoundArgument { value, attribute };
                    // A symbolic enclosing-scope parameter stays symbolic here;
                    // specialization bakes it out like the callable case above.
                    if value.as_residual().is_some() {
                        return Ok(bound(value));
                    }
                    let rendered = value.to_string();
                    let ty = self.held_type(slot)?;
                    if let Some(value) = value
                        .as_value()
                        .cloned()
                        .and_then(|closed| closed.materialize_as(&ty))
                    {
                        return Ok(bound(TyArg::value(value)));
                    }
                    // A literal at a vector whose dtype is still symbolic
                    // (`Scalar[dtype]`) is its declared literal initializer's
                    // application.
                    self.implicit_parameter_application(actual, slot, |ty| {
                        self.applied_argument(expr, ty)
                    })?
                    .map(|application| bound(TyArg::expr(application)))
                    .ok_or_else(|| TypeError::TypeMismatch {
                        expected: self.elided_type(slot),
                        found: rendered,
                        context: format!("value parameter '{name}'"),
                    })
                }
                ParamArg::Named { value, .. } => self.resolve_param_arg(param, value),
            },
        }
    }

    /// Record the binding a declared-parameter binder bound the
    /// application at `span`'s bracket arguments to, keyed by declaration,
    /// as the checked call's parameters read it. One of run-time values
    /// alone keeps a binding another binder already recorded there.
    pub(super) fn record_declared_attributes(
        &self,
        span: SourceSpan,
        attributes: &DeclaredAttributes,
    ) {
        let binding = attributes.binding();
        if binding.slots.iter().all(Vec::is_empty)
            || (binding.is_runtime()
                && self.has_fact(&span, |facts| facts.parameter_attributes.is_some()))
        {
            return;
        }
        self.record_at(span).parameter_attributes = Some(binding);
    }

    /// Record, in the binding the application at `span` already recorded,
    /// the closed values `folded` carries for its value-shaped bracket
    /// arguments: the instantiation solved them, so the call carries them
    /// as parameter attributes, as upstream's op does.
    pub(super) fn record_folded_bracket_attributes(
        &self,
        span: &SourceSpan,
        folded: &DeclaredAttributes,
    ) {
        let folded = folded.binding();
        if folded.is_runtime() {
            return;
        }
        let mut binding = self
            .fact(span, |facts| facts.parameter_attributes.as_ref())
            .unwrap_or_default();
        for (index, slot) in folded.slots.into_iter().enumerate() {
            for bound in slot {
                if bound.attribute.is_some() {
                    binding.set(index, bound.position, bound.attribute);
                }
            }
        }
        for (index, declaration) in folded.declarations.iter().enumerate() {
            binding.declare(index, declaration.as_deref());
        }
        self.record_at(span.clone()).parameter_attributes = Some(binding);
    }

    /// Resolve the type in value position `expr`, recording the type
    /// at it ([`mojito_checked::checked::NodeFacts::type_operand`]).
    pub(super) fn type_value(&self, expr: &Expr) -> Result<AstType, TypeError> {
        let resolved = self.emit_expr_type(expr)?;
        self.record_at(expr.source_span()).type_operand = Some(resolved);
        Ok(resolved)
    }

    /// Resolve `List[T]` from its single type argument.
    pub(super) fn list_type(
        &self,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<(AstType, DeclaredAttributes), TypeError> {
        if args.is_empty() {
            return Ok((
                AstType::list_of(self.ctx, AstType::infer(self.ctx)),
                DeclaredAttributes::default(),
            ));
        }
        if args.len() != 1 {
            return Err(TypeError::WrongTypeArgCount {
                name: "List".to_string(),
                expected: 1,
                got: args.len(),
            });
        }
        let (element, attributes) = self.collection_type_arguments("List", args)?;
        // `List[T: AnyType]`: only a `!kgen.type` binder falls short. An
        // inference hole (`List[_]`) is unknown until its binding solves it.
        if self.conformance(element[0], "AnyType")
            == mojito_types::conformance::Conformance::Refuted
        {
            return Err(TypeError::TraitNotSatisfied {
                param: "T".to_string(),
                ty: self.spelled_type(element[0]),
                trait_name: "AnyType".to_string(),
                reason: None,
            });
        }
        let attributes =
            DeclaredAttributes::of_builtin(&self.seam, "List", LIST_PARAMS, args, attributes)?;
        Ok((AstType::list_of(self.ctx, element[0]), attributes))
    }

    /// Each of `args` resolved as a type argument of `collection`, beside
    /// the attribute each bound to.
    fn collection_type_arguments(
        &self,
        collection: &str,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<(Vec<AstType>, BracketAttributes), TypeError> {
        let types = args
            .iter()
            .map(|argument| self.collection_type_argument(collection, argument))
            .collect::<Result<Vec<_>, _>>()?;
        let attributes = self.types_attributes(args, &types)?;
        Ok((types, attributes))
    }

    pub(super) fn collection_type_argument(
        &self,
        collection: &str,
        argument: &mojito_ast::ast::ParamArg,
    ) -> Result<AstType, TypeError> {
        let resolved = match argument {
            mojito_ast::ast::ParamArg::Value(expression) => {
                self.denoted_type(expression, &format!("{collection} type argument"))
            }
            mojito_ast::ast::ParamArg::Named { .. } => Err(TypeError::TypeMismatch {
                expected: "a positional type argument".to_string(),
                found: "a named argument".to_string(),
                context: format!("{collection} type argument"),
            }),
        }?;
        reject_stored_callable_type(
            self.ctx,
            resolved,
            &format!("the '{collection}' element type"),
        )?;
        Ok(resolved)
    }

    pub(super) fn set_type(
        &self,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<(AstType, DeclaredAttributes), TypeError> {
        let types = match args {
            [] => Vec::new(),
            [element] => vec![self.collection_type_argument("Set", element)?],
            [element, hasher] => vec![
                self.collection_type_argument("Set", element)?,
                self.collection_type_argument("Set", hasher)?,
            ],
            _ => {
                return Err(TypeError::WrongTypeArgCount {
                    name: "Set".to_string(),
                    expected: 2,
                    got: args.len(),
                });
            }
        };
        let ty = match types.as_slice() {
            [] => self.nominal_set(AstType::infer(self.ctx)),
            [element] => self.nominal_set(*element),
            [element, hasher, ..] => AstType::set_of(self.ctx, *element, Some(*hasher)),
        };
        self.check_declared_application(ty)?;
        let attributes = self.types_attributes(args, &types)?;
        Ok((
            ty,
            DeclaredAttributes::of_builtin(&self.seam, "Set", SET_PARAMS, args, attributes)?,
        ))
    }

    pub(super) fn dict_type(
        &self,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<(AstType, DeclaredAttributes), TypeError> {
        let types = match args {
            [] => Vec::new(),
            [key, value] => vec![
                self.collection_type_argument("Dict", key)?,
                self.collection_type_argument("Dict", value)?,
            ],
            [key, value, hasher] => vec![
                self.collection_type_argument("Dict", key)?,
                self.collection_type_argument("Dict", value)?,
                self.collection_type_argument("Dict", hasher)?,
            ],
            _ => {
                return Err(TypeError::WrongTypeArgCount {
                    name: "Dict".to_string(),
                    expected: 3,
                    got: args.len(),
                });
            }
        };
        let ty = match types.as_slice() {
            [key, value] => self.nominal_dict(*key, *value),
            [key, value, hasher, ..] => AstType::dict_of(self.ctx, *key, *value, Some(*hasher)),
            _ => self.nominal_dict(AstType::infer(self.ctx), AstType::infer(self.ctx)),
        };
        self.check_declared_application(ty)?;
        let attributes = self.types_attributes(args, &types)?;
        Ok((
            ty,
            DeclaredAttributes::of_builtin(&self.seam, "Dict", DICT_PARAMS, args, attributes)?,
        ))
    }

    /// `Set[T]` with the hasher-state argument filled from the linked
    /// declaration's default (`S: HasherBuilder =
    /// DefaultHashBuilder[DefaultHasher]`); a seam program without the
    /// stdlib keeps the element-only spelling.
    pub(super) fn nominal_set(&self, element: AstType) -> AstType {
        let hasher = self.default_hasher_argument(LangItem::Set.linked());
        AstType::set_of(self.ctx, element, hasher)
    }

    /// `Dict[K, V]` with the hasher argument filled from the linked
    /// declaration's default; see [`Self::nominal_set`].
    pub(super) fn nominal_dict(&self, key: AstType, value: AstType) -> AstType {
        let hasher = self.default_hasher_argument(LangItem::Dict.linked());
        AstType::dict_of(self.ctx, key, value, hasher)
    }

    /// Check the type arguments of `ty`, an application of a linked struct,
    /// against the bounds its declaration's type parameters state, as
    /// upstream checks a type application against its declaration
    /// (`'Set' parameter 'T' has 'KeyElement' type`). A collection display or
    /// comprehension is checked as the application it builds. An inference
    /// hole is checked once its binding solves it.
    pub(super) fn check_declared_application(&self, ty: AstType) -> Result<(), TypeError> {
        let Some(applied) = ty.non_pointer_struct(self.ctx) else {
            return Ok(());
        };
        let Some(info) = self.structs.get(&applied.symbol) else {
            return Ok(());
        };
        let params = info.params.generator(self.ctx);
        (DeclaredParams::new(self.ctx, &params).params().iter())
            .zip(&applied.args)
            .try_for_each(
                |(param, argument)| match (param.bounds(self.ctx), argument) {
                    (Some(bounds), PayloadTyArg::Ty(argument))
                        if !AstType(*argument).isa::<InferType>(self.ctx) =>
                    {
                        self.check_type_argument_bounds(
                            &param.pog.name,
                            &bounds,
                            AstType(*argument),
                        )
                    }
                    _ => Ok(()),
                },
            )
    }

    /// The declared default of a hash collection's trailing
    /// `S: HasherBuilder` parameter, when the collection is linked with one.
    fn default_hasher_argument(&self, collection: &str) -> Option<AstType> {
        let params = self.struct_params(collection)?;
        let params = DeclaredParams::new(self.ctx, &params);
        let hasher = params.arguments_params().last()?;
        let PogDefault::Type(default) = &hasher.pog.default else {
            return None;
        };
        (hasher.bounds(self.ctx)?.iter())
            .any(|bound| bound == LangItem::HasherBuilder.linked())
            .then_some(AstType(*default))
    }

    /// Check a type argument whose own type is the trait composition
    /// `traits` (a selection from a `KGENParamList[Trait]`, a reflected field
    /// type's `AnyType`) against the type parameter `param`'s `bounds`: each
    /// bound must follow from `traits`, whatever type the argument folds to,
    /// as upstream compares the attribute's type with the binder's.
    /// The rejection of the raw list `actual` bound to the raw-list slot
    /// `ty` of `declared`, spelled `name`. A slot whose trait is closed
    /// (`KGENParamList[Copyable]`) mismatches its value's type in upstream's
    /// words, a call's or a type application's; one over a trait binder still
    /// being inferred (`KGENParamList[Tr]`) failed that inference, which
    /// upstream reports as the conversion.
    fn param_list_argument_error(
        &self,
        declared: &DeclaredParam<'_>,
        name: &str,
        actual: AstType,
        ty: AstType,
    ) -> TypeError {
        let param = name.trim_start_matches('*').to_string();
        let closed = (ty.param_list_element(self.ctx))
            .is_some_and(|element| element.isa::<TraitType>(self.ctx));
        let (expected, found) = (self.spelled_type(ty), self.spelled_type(actual));
        if !closed {
            return TypeError::ParamListConversion {
                param,
                from: found,
                to: expected,
            };
        }
        let callee = super::generics::binder_callee(&declared.param_id());
        if let Some(owner) = &callee
            && self.structs.contains_key(declared.id().0)
        {
            TypeError::TypeParamValueType {
                owner: owner.clone(),
                param,
                expected,
                found,
            }
        } else {
            TypeError::ParamValueType {
                callee,
                param,
                expected,
                found,
            }
        }
    }

    fn check_trait_typed_argument(
        &self,
        param: &DeclaredParam<'_>,
        bounds: &[String],
        traits: &[String],
    ) -> Result<(), TypeError> {
        let Some(bound) = bounds.iter().find(|bound| {
            !traits
                .iter()
                .any(|available| self.trait_implies(available, bound))
        }) else {
            return Ok(());
        };
        let (owner, _) = param.id();
        Err(TypeError::BadCall {
            func: owner.to_string(),
            reason: format!(
                "'{owner}' parameter '{}' has '{bound}' type, but value has type '{}'",
                param.pog.name,
                traits.join(" & ")
            ),
        })
    }

    /// Check `ty`, bound to the type parameter `param`, against each of the
    /// parameter's declared `bounds`.
    fn check_type_argument_bounds(
        &self,
        param: &str,
        bounds: &[String],
        ty: AstType,
    ) -> Result<(), TypeError> {
        match bounds.iter().find(|bound| !self.conforms_to(ty, bound)) {
            Some(bound) => Err(TypeError::TraitNotSatisfied {
                param: param.to_string(),
                ty: self.spelled_type(ty),
                trait_name: bound.clone(),
                reason: self.trait_failure_reason(ty, bound),
            }),
            None => Ok(()),
        }
    }

    /// Resolve a `Pointer[...]` bracket by [`Self::pointer_bracket`]. The pin's
    /// `origin` has no default, so a type position must bind it (or unbind
    /// it explicitly with `_` or `...`); a bracket leaving it open fails to
    /// infer it, as the pin reports.
    pub(super) fn pointer_type(
        &self,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<(AstType, DeclaredAttributes), TypeError> {
        let bracket = self.pointer_bracket(args)?;
        let Some(element) = bracket.element else {
            return Err(TypeError::BadCall {
                func: LangItem::Pointer.linked().to_string(),
                reason: "failed to infer parameter 'T'".to_string(),
            });
        };
        let Some((origin, mutability)) = bracket.origin else {
            return Err(TypeError::CannotInferParam {
                name: LangItem::Pointer.linked().to_string(),
                param: "origin".to_string(),
            });
        };
        let address_space = bracket
            .address_space
            .unwrap_or(mojito_types::types::AddressSpaceSlot::GENERIC);
        // Only an initialized local's annotation leaves its space to the
        // initializer; a storage position must name a concrete one.
        if address_space.is_inferred()
            && self.application_strictness() == super::StorageStrictness::Full
        {
            return Err(TypeError::NotConcrete(pointer_spelling(
                &self.spelled_type(element),
                &self.printed_origin_key(origin),
                args,
            )));
        }
        let reference = RefType {
            referent: element.0,
            origin: TypedOrigin::new(self.ctx, origin, mutability),
            address_space: held(self.seam.address_space(&address_space))?,
        };
        let pointer = AstType::pointer_over(self.ctx, &reference).ok_or_else(|| {
            TypeError::InvariantViolation("no `Pointer` holds the bracket's reference".to_string())
        })?;
        Ok((pointer, bracket.attributes))
    }

    /// Bind a `Pointer[...]` bracket as upstream's binder binds
    /// `Pointer[mut: Bool, //, T: AnyType, origin: Origin[mut=mut], *,
    /// address_space: AddressSpace = .generic]`: positionals fill `T` and
    /// `origin`, a keyword binds any slot by name (`mut` only ahead of every
    /// positional, `address_space` only by keyword), and a `mut=` literal
    /// passes the origin at its type: `True` rejects an immutable origin,
    /// `False` converts a mutable one to immutable.
    pub(super) fn pointer_bracket(
        &self,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<PointerBracket, TypeError> {
        use mojito_ast::ast::ParamArg;
        let name = LangItem::Pointer.linked();
        let keywords = mojito_ast::call::bracket_keywords(args);
        let slots = mojito_ast::call::match_parameter_slots(POINTER_PARAMS, &keywords)
            .map_err(|error| error.into_type_error(name))?;
        let mut bracket = PointerBracket::default();
        let mut origin_argument = None;
        for (argument, &slot) in args.iter().zip(&slots) {
            let value = match argument {
                ParamArg::Named { value, .. } => value.as_ref(),
                other @ ParamArg::Value(_) => other,
            };
            match POINTER_PARAMS[slot].name {
                "mut" => {
                    bracket.mutability =
                        super::generics::origin_mutability_literal(name, "mut", value)?;
                }
                "T" => bracket.element = Some(self.pointer_element_arg(name, value)?),
                "origin" => {
                    origin_argument = Some(value);
                }
                _ if origin_placeholder(value) => {
                    bracket.address_space = Some(mojito_types::types::AddressSpaceSlot::inferred(
                        &self.param_context,
                    ));
                }
                _ => bracket.address_space = Some(self.address_space_arg(value)?),
            }
        }
        if let Some(argument) = origin_argument {
            bracket.origin = Some(self.pointer_bracket_origin(name, argument, &bracket)?);
        }
        if let Some((origin, mutability)) = bracket.origin.take() {
            bracket.origin = Some(match (bracket.mutability, mutability.known()) {
                (Some(true), Some(false)) => {
                    return Err(TypeError::TypeMismatch {
                        expected: super::origin_value_type(Some(true), false),
                        found: super::origin_value_type(Some(false), false),
                        context: format!("value passed to 'origin' of '{name}'"),
                    });
                }
                (Some(false), _) => {
                    let immutable = OriginMutSlot::Known(false);
                    let cast = mut_cast(self.ctx, origin, immutable.clone());
                    let Some(parts) = pointer_parts(self.ctx, cast, immutable) else {
                        let origin = self.printed_origin_key(origin);
                        return Err(TypeError::Unsupported(format!(
                            "the origin {origin} as an immutable pointer's origin"
                        )));
                    };
                    parts
                }
                _ => (origin, mutability),
            });
        }
        let attributes = args
            .iter()
            .zip(&slots)
            .map(|(argument, &slot)| {
                let bound = match POINTER_PARAMS[slot].name {
                    "T" => (bracket.element)
                        .map(|element| self.type_argument(element))
                        .transpose()?,
                    "origin" => (bracket.origin.as_ref())
                        .map(|(origin, _)| self.origin_attribute(*origin))
                        .transpose()?,
                    _ => None,
                };
                Ok(bound.and_then(|bound| bracket_attribute(argument, &bound)))
            })
            .collect::<Result<_, TypeError>>()?;
        bracket.attributes =
            DeclaredAttributes::of_builtin(&self.seam, name, POINTER_PARAMS, args, attributes)?;
        Ok(bracket)
    }

    /// A `Pointer` bracket's element argument: a type, a bare identifier,
    /// or an expression denoting a type.
    fn pointer_element_arg(
        &self,
        name: &str,
        argument: &mojito_ast::ast::ParamArg,
    ) -> Result<AstType, TypeError> {
        use mojito_ast::ast::ParamArg;
        match argument {
            ParamArg::Value(
                element @ Expr {
                    kind: ExprKind::Identifier(_),
                    ..
                },
            ) => self.emit_expr_type(element),
            ParamArg::Value(element) => self.denoted_type(element, &format!("{name} element type")),
            ParamArg::Named { value, .. } => self.pointer_element_arg(name, value),
        }
    }

    /// A `Pointer` bracket's origin argument. A placeholder (`_`) is a
    /// parameter whose origin, and so whose `mut`, is inferred per call: it
    /// accepts any provenance, the callee holds no loan, and the body cannot
    /// prove the capability, so upstream rejects writes and
    /// mutable-demanding forwards through it. Outside parameter position
    /// the bare placeholder is not concrete (upstream's verdict).
    fn pointer_bracket_origin(
        &self,
        name: &str,
        argument: &mojito_ast::ast::ParamArg,
        bracket: &PointerBracket,
    ) -> Result<(OriginKey, OriginMutSlot), TypeError> {
        if !origin_placeholder(argument) {
            return self.pointer_origin_arg(argument);
        }
        if !self.resolving_parameter_annotation.get() {
            let element = bracket
                .element
                .map_or_else(|| "T".to_string(), |element| self.spelled_type(element));
            return Err(TypeError::Unsupported(format!(
                "'{name}[{element}, _]' is not concrete outside parameter position: a \
                 bare placeholder origin is inferred only for a parameter; spell \
                 ImmPointer[T, _] or MutPointer[T, _] here"
            )));
        }
        let immutable = OriginMutSlot::Known(false);
        let any = OriginPayload::Any(OriginType::get(self.ctx, immutable.clone()).into());
        Ok((Uniqued::new(self.ctx, any), immutable))
    }

    /// The address space a `Pointer`'s `address_space=` argument, or an
    /// `unsafe_address_space_cast` target, names: an `AddressSpace` value,
    /// closed (`AddressSpace.shared`, a leading-dot `.generic`) or a binder
    /// in scope (`Self.address_space`, `a`).
    pub(super) fn address_space_arg(
        &self,
        argument: &mojito_ast::ast::ParamArg,
    ) -> Result<mojito_types::types::AddressSpaceSlot, TypeError> {
        use mojito_ast::ast::ParamArg;
        let mut value = argument;
        while let ParamArg::Named { value: inner, .. } = value {
            value = inner;
        }
        let rewritten;
        let value = match value {
            ParamArg::Value(expr) if super::inference::contextual_root_span(expr).is_some() => {
                rewritten = ParamArg::Value(super::inference::with_contextual_root(
                    expr,
                    &ExprKind::Identifier(LangItem::AddressSpace.linked().to_string()),
                ));
                &rewritten
            }
            other => other,
        };
        let found = self.slot_value(value)?;
        mojito_types::types::AddressSpaceSlot::of(found.clone()).map_err(|_| {
            TypeError::TypeMismatch {
                expected: LangItem::AddressSpace.linked().to_string(),
                found: found.to_string(),
                context: "a pointer's address space".to_string(),
            }
        })
    }

    /// A `Pointer`'s origin argument, resolved as any struct's origin
    /// argument is ([`Self::resolve_origin_param_arg`]), with its `mut`:
    /// upstream's `Pointer` is a struct whose `origin` parameter is an
    /// ordinary `Origin[mut=mut]` value.
    pub(super) fn pointer_origin_arg(
        &self,
        argument: &mojito_ast::ast::ParamArg,
    ) -> Result<(OriginKey, OriginMutSlot), TypeError> {
        let (origin, mutability) = self.resolve_origin_param_arg(argument)?;
        // The receiver's origin has the mutability the receiver's convention
        // gives, in the signature as in the body; a cast keeps its own, and
        // one of unknown mutability falls back to the receiver's.
        let roots_at_receiver = |origin| {
            let (root, _) = root_and_path(self.ctx, origin);
            matches!(root.get(self.ctx), OriginPayload::SelfRef)
        };
        let storage = uncast(self.ctx, origin);
        let receiver = roots_at_receiver(storage)
            .then(|| self.argument_mutability("self"))
            .flatten();
        let mutability = if roots_at_receiver(origin) {
            receiver.or(mutability)
        } else {
            mutability.or(receiver)
        };
        let Some(mutability) = mutability else {
            let origin = self.printed_origin_key(origin);
            return Err(TypeError::Unsupported(format!(
                "the origin {origin} of unknown mutability as a pointer's origin"
            )));
        };
        if let Some(parts) = pointer_parts(self.ctx, origin, mutability) {
            return Ok(parts);
        }
        let origin = self.printed_origin_key(origin);
        Err(TypeError::Unsupported(
            if matches!(storage.get(self.ctx), OriginPayload::Union(_)) {
                format!(
                    "the origin {origin}, which names an origin binder or the receiver, as a pointer's union origin"
                )
            } else {
                format!("the origin {origin} as a pointer's origin")
            },
        ))
    }

    /// Resolve `Tuple[T1, …, Tn]` from its type arguments (each a type).
    /// The tuple storage of the literal struct of the type list `list`
    /// (`!kgen.struct<:param_list<type> L>`): a known list's
    /// elements, the spread (`*Ts`) of a pack in scope as `Self.Ts` or `Ts`,
    /// and the spread of a list still open otherwise. A list a
    /// `kgen.rebind` retypes is its operand's types, so its tuple is the
    /// operand's (`VariadicPack._kgen_element_types`).
    pub(super) fn param_list_tuple(
        &self,
        list: &ParamExpr,
        site: &Expr,
    ) -> Result<AstType, TypeError> {
        use mojito_ast::ast::ParamArg;
        let values = held(self.seam.key(list))?;
        if let Some(elements) = list::elements(self.ctx, values, None).map_err(param_error)? {
            let elements = (elements.into_iter())
                .map(|element| AstType::denoted(self.ctx, element))
                .collect();
            return Ok(AstType::storage_of(self.ctx, elements));
        }
        let pack = list
            .rebound_list()
            .unwrap_or(list)
            .as_decl_ref()
            .and_then(|reference| {
                let name = reference.name.trim_start_matches('*');
                let at = |kind| Expr::new(kind, site.span);
                let own = at(ExprKind::Member {
                    object: Box::new(at(ExprKind::Identifier("Self".to_string()))),
                    field: name.to_string(),
                });
                let bare = at(ExprKind::Identifier(name.to_string()));
                [
                    ParamArg::Value(at(ExprKind::Spread(Box::new(own)))),
                    ParamArg::Value(at(ExprKind::Spread(Box::new(bare)))),
                ]
                .iter()
                .find_map(|pack| self.pack_spread_argument(pack).and_then(Result::ok))
            });
        let element = pack.unwrap_or_else(|| AstType::param(self.ctx, ParamTypeBody::Expr(values)));
        Ok(AstType::storage_of(self.ctx, vec![element]))
    }

    pub(super) fn tuple_element_types(
        &self,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<(Vec<AstType>, BracketAttributes), TypeError> {
        let mut elems = Vec::with_capacity(args.len());
        let mut attributes = Vec::with_capacity(args.len());
        for arg in args {
            if let Some(pack) = self.pack_spread_argument(arg) {
                let pack = pack?;
                attributes.push(bracket_attribute(arg, &self.type_argument(pack)?));
                elems.push(pack);
                continue;
            }
            // A spread of a computed list is its elements once every length
            // in it is known, and the whole argument list until then.
            if let mojito_ast::ast::ParamArg::Value(Expr {
                kind: ExprKind::Spread(operand),
                ..
            }) = arg
            {
                let list = self.type_list_operand(operand)?.ok_or_else(|| {
                    TypeError::Unsupported(
                        "a spread type argument takes a pack or a type list".to_string(),
                    )
                })?;
                let list = held(self.seam.key(&list))?;
                match list::elements(self.ctx, list, None).map_err(param_error)? {
                    Some(elements) => elems.extend(
                        (elements.into_iter()).map(|element| AstType::denoted(self.ctx, element)),
                    ),
                    None => elems.push(AstType::param(self.ctx, ParamTypeBody::Expr(list))),
                }
                attributes.push(None);
                continue;
            }
            let element = match arg {
                // A bare-identifier arg is reinterpreted as a type (as elsewhere).
                mojito_ast::ast::ParamArg::Value(
                    element @ Expr {
                        kind: ExprKind::Identifier(_),
                        ..
                    },
                ) => self.emit_expr_type(element)?,
                mojito_ast::ast::ParamArg::Value(element) => {
                    self.denoted_type(element, "Tuple element type")?
                }
                mojito_ast::ast::ParamArg::Named { .. } => {
                    return Err(TypeError::Unsupported(
                        "named Tuple element arguments".to_string(),
                    ));
                }
            };
            attributes.push(bracket_attribute(arg, &self.type_argument(element)?));
            elems.push(element);
        }
        self.reject_mixed_spread("Tuple", &elems)?;
        Ok((elems, attributes))
    }

    /// The pack a type names by itself while it is still a parameter: the
    /// enclosing struct's `Self.Ts`, or a bare `Ts` of an enclosing `def` or
    /// method.
    fn unbound_pack_type(&self, base: &Expr) -> Option<AstType> {
        if let Some(name) = base.self_member() {
            let starred = format!("*{}", name.trim_start_matches('*'));
            let params = self.self_params.generator(self.ctx);
            return DeclaredParams::new(self.ctx, &params)
                .type_pack_list(self.ctx, name)
                .and_then(|_| self.self_pack_type(&starred).ok())
                .filter(|ty| ty.is_type_parameter(self.ctx));
        }
        let ExprKind::Identifier(name) = &base.kind else {
            return None;
        };
        self.lookup_tparam(&format!("*{}", name.trim_start_matches('*')))
    }

    /// The type of the compile-time value a type expression subscripts or a
    /// member read reads through: a struct construction
    /// (`TypeList[Ts.values]()`), or one through a type's parameterized
    /// member (`M.List[Bool, Int]()`) or a generic alias (`L[Bool, Int]()`),
    /// whose struct has an `__init__` taking no argument. The construction
    /// is typed only to evaluate it, as the type a read reads through.
    pub(super) fn compile_time_value_type(&self, value: &Expr) -> Result<AstType, TypeError> {
        self.evaluating(|| {
            let not_construction = || {
                TypeError::Unsupported(
                    "a subscript in a type takes a struct construction".to_string(),
                )
            };
            let constructed = |ty: AstType| {
                ty.non_pointer_struct(self.ctx)
                    .map(|applied| applied.symbol.clone())
            };
            let (ty, name, args, kwargs) = match &value.kind {
                ExprKind::Call {
                    name,
                    param_args,
                    args,
                    kwargs,
                } if self.structs.contains_key(name) => (
                    self.applied_type(name, param_args)?.0,
                    name.clone(),
                    args,
                    kwargs,
                ),
                // A construction through a generic alias (`L[Bool, Int]()`)
                // constructs the struct its application denotes.
                ExprKind::Call {
                    name,
                    param_args,
                    args,
                    kwargs,
                } if self.comptime_aliases.contains_key(name) => {
                    let ty = self.applied_type(name, param_args)?.0;
                    let name = constructed(ty).ok_or_else(not_construction)?;
                    (ty, name, args, kwargs)
                }
                ExprKind::Invoke {
                    callee,
                    param_args,
                    args,
                    kwargs,
                } => {
                    let ExprKind::Member { object, field } = &callee.kind else {
                        return Err(not_construction());
                    };
                    if !self.may_denote_type(object) {
                        return Err(not_construction());
                    }
                    let ty = self.member_type(object, field, param_args)?;
                    let name = constructed(ty).ok_or_else(not_construction)?;
                    (ty, name, args, kwargs)
                }
                // A call of a type member (`CompilationTarget.current()`)
                // constructs the type the member names.
                ExprKind::MethodCall { .. } => {
                    let construction = self
                        .type_member_construction(value)
                        .ok_or_else(not_construction)?;
                    return self.compile_time_value_type(&construction);
                }
                _ => return Err(not_construction()),
            };
            let info = self.structs.get(&name).ok_or_else(not_construction)?;
            if !args.is_empty() || !kwargs.is_empty() {
                return Err(TypeError::Unsupported(
                    "a compile-time construction takes no arguments".to_string(),
                ));
            }
            let nullary = info.methods.get("__init__").is_some_and(|overloads| {
                overloads
                    .iter()
                    .any(|overload| overload.required.iter().all(|required| !required))
            }) || (info.fieldwise_init && info.declared_field_names.is_empty());
            if !nullary {
                return Err(TypeError::BadCall {
                    func: name,
                    reason: "no '__init__' overload takes no arguments".to_string(),
                });
            }
            Ok(ty)
        })
    }

    /// `application`, an argument of a value parameter or of an applied
    /// callable's runtime parameter of type `ty`, in the parameter's
    /// domain when that differs from its own: an application computing a
    /// `String` (`label[pick(n)]()`, `ln(String("ab"))`) binds a `String`
    /// parameter as the compile-time string the elaborator freezes its
    /// result to, which a value parameter's call carries as the argument's
    /// attribute ([`bracket_attribute`]). `None` for any other argument.
    pub(super) fn string_parameter_application(
        &self,
        application: &ParamExpr,
        ty: AstType,
    ) -> Option<ParamExpr> {
        let mojito_types::param_expr::ParamKind::Apply { function, args } = application.kind()
        else {
            return None;
        };
        let computes_string = self.value_type(application).is_some_and(|computed| {
            computed
                .non_pointer_struct(self.ctx)
                .is_some_and(|applied| {
                    applied.args.is_empty()
                        && mojito_symbol::symbol::is_stdlib_string_struct(&applied.symbol)
                })
        });
        if !ty.is_string_literal(self.ctx) || !computes_string {
            return None;
        }
        let ty = self.held_type(ty).ok()?;
        Some(self.param_context.apply(function, args, MetaTy::value(ty)))
    }

    /// Resolve the argument of a trait-valued parameter whose type is
    /// `AnyTrait[bound]`: a trait or a composition refining every trait of
    /// `bound`, or a trait-valued binder in scope (`f[Tr]()`, `W[Self.Tr]`)
    /// whose own bound does. A type or another value is a type mismatch, as
    /// upstream's metatype conversion reports it.
    fn resolve_trait_param_arg(
        &self,
        param: &DeclaredParam<'_>,
        bound: &[String],
        arg: &mojito_ast::ast::ParamArg,
    ) -> Result<TyArg, TypeError> {
        use mojito_ast::ast::ParamArg;
        let trait_metatype = |traits: &[String]| {
            self.spelled_type(AstType::trait_metatype(self.ctx, traits.to_vec()))
        };
        let mismatch = |found: String| TypeError::ParamValueType {
            callee: super::generics::binder_callee(&param.param_id()),
            param: param.pog.name.clone(),
            expected: trait_metatype(bound),
            found,
        };
        let type_argument = |source: Result<AstType, TypeError>| {
            source.map(|ty| mismatch(format!("AnyStruct[{}]", self.spelled_type(ty))))
        };
        let value = match arg {
            ParamArg::Named { value, .. } => {
                return self.resolve_trait_param_arg(param, bound, value);
            }
            ParamArg::Value(expr) => match self.trait_value(expr) {
                Some(value) => {
                    let value = value?;
                    return if self.traits_satisfy(&value.ty, bound) {
                        Ok(TyArg::trait_value(value.traits, bound.to_vec()))
                    } else {
                        Err(mismatch(trait_metatype(&value.ty)))
                    };
                }
                None => match self.compile_dependent_ct_expr(expr) {
                    Ok(value) => value,
                    Err(error) => {
                        let source = match &expr.kind {
                            ExprKind::Identifier(_) => self.emit_expr_type(expr),
                            _ if let Some((name, args)) = self.parameter_application(expr) => {
                                self.applied_type(name, &args).map(|(ty, _)| ty)
                            }
                            _ => return Err(error),
                        };
                        return Err(type_argument(source).unwrap_or(error));
                    }
                },
            },
        };
        match self.param_expr_ty(&value, AstType::error(self.ctx)) {
            Some(ty) if let Some(traits) = ty.metatype_traits(self.ctx) => {
                if self.traits_satisfy(&traits, bound) {
                    Ok(TyArg::expr(value))
                } else {
                    Err(mismatch(self.spelled_type(ty)))
                }
            }
            found => Err(mismatch(match (value.as_constant(), found) {
                (Some(CtValue::IntLiteral(literal)), _) => {
                    format!("{}[{literal}]", ScalarKind::IntLiteral.name())
                }
                // A type's value is its metatype.
                (Some(CtValue::Type(ty)), _) => {
                    let ty = self.type_handle(ty)?;
                    ty.type_binder_bounds(self.ctx).map_or_else(
                        || format!("AnyStruct[{}]", self.spelled_type(ty)),
                        |bounds| self.binder_metatype(&bounds),
                    )
                }
                (_, Some(ty)) => self.spelled_type(ty),
                (Some(constant), None) => constant.to_string(),
                (None, None) => value.to_string(),
            })),
        }
    }

    fn pack_is_shadowed(&self, starred: &str) -> bool {
        // `local_type_aliases` is searched ahead of `tparams`, so a binding in
        // any alias scope is nearer than one in any parameter scope.
        let nearest = |name: &str| {
            self.local_type_aliases
                .iter()
                .rposition(|scope| scope.contains_key(name))
                .map(|scope| (1u8, scope))
                .or_else(|| {
                    self.param_scopes
                        .borrow()
                        .types
                        .iter()
                        .rposition(|scope| scope.contains_key(name))
                        .map(|scope| (0u8, scope))
                })
        };
        let bare = nearest(starred.trim_start_matches('*'));
        match (bare, nearest(starred)) {
            // A pack declared bare alongside its starred name is not a shadow.
            (Some(bare), Some(pack)) => bare > pack,
            (Some(_), None) => true,
            (None, _) => false,
        }
    }

    /// The pack a spread type argument (`*Self.Ts`, or a `def`'s own `*Ts`)
    /// names while that pack is still a parameter, as its [`ParamTypeBody::Binder`].
    pub(super) fn pack_spread_argument(
        &self,
        arg: &mojito_ast::ast::ParamArg,
    ) -> Option<Result<AstType, TypeError>> {
        // The elaborator's pack-qualification pass owns the rule that a member
        // spells its struct's pack `Self.Ts`; a spread it has normalized to
        // the bare spelling still names that pack.
        let operand = arg.spread_operand()?;
        if let Some(field) = operand.self_member() {
            return Some(self.self_pack_type(&format!("*{field}")));
        }
        let ExprKind::Identifier(name) = &operand.kind else {
            return None;
        };
        let pack = format!("*{name}");
        if self.pack_is_shadowed(&pack) {
            return Some(Err(TypeError::UnknownType(pack)));
        }
        Some(
            self.lookup_tparam(&pack)
                .map_or_else(|| self.self_pack_type(&pack), Ok),
        )
    }

    pub(super) fn tuple_type(
        &self,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<(AstType, DeclaredAttributes), TypeError> {
        let (elements, attributes) = self.tuple_element_types(args)?;
        for &element in &elements {
            reject_stored_callable_type(self.ctx, element, "the 'Tuple' element type")?;
        }
        let attributes =
            DeclaredAttributes::of_builtin(&self.seam, "Tuple", PACK_PARAMS, args, attributes)?;
        Ok((AstType::tuple_of(self.ctx, elements), attributes))
    }

    /// The annotated type of an initialized local with the origin slots its
    /// annotation left to inference bound from the initializer's type
    /// (`var p: P = P(Pointer(to=xs))` declares a `P[origin_of(xs)]`, as
    /// upstream infers it), recursing through type arguments. A `SIMD[dt, _]`
    /// width hole takes the initializer's lane count the same way.
    pub(super) fn bind_unbound_tails(&self, declared: AstType, found: AstType) -> AstType {
        let ctx = self.ctx;
        if let Some(vector) = declared.simd(ctx) {
            let SimdWidthSlot::Expr(length) = vector.width else {
                return declared;
            };
            let known = (found.simd_slots(ctx)).filter(|found| {
                is_hole(ctx, length) && matches!(found.width, SimdWidthSlot::Known(_))
            });
            return known.map_or(declared, |found| {
                AstType::vector(ctx, &vector.dtype, &found.width).unwrap_or(declared)
            });
        }
        if let (Some(reference), Some(found)) =
            (declared.pointer_lit_ref(ctx), found.pointer_lit_ref(ctx))
        {
            let inferred = matches!(&reference.address_space, PayloadAddressSpace::Expr(space)
                if is_hole(ctx, *space));
            if !inferred {
                return declared;
            }
            let reference = RefType {
                address_space: found.address_space,
                ..reference
            };
            return AstType::pointer_over(ctx, &reference).unwrap_or(declared);
        }
        let (Some(spelled), Some(bound)) = (
            declared.non_pointer_struct(ctx),
            found.non_pointer_struct(ctx),
        ) else {
            return declared;
        };
        if spelled.symbol != bound.symbol || spelled.args.len() != bound.args.len() {
            return declared;
        }
        let arguments = (spelled.args.iter())
            .zip(&bound.args)
            .map(|(declared, found)| match (declared, found) {
                (PayloadTyArg::Ty(declared), PayloadTyArg::Ty(found)) => PayloadTyArg::Ty(
                    self.bind_unbound_tails(AstType(*declared), AstType(*found))
                        .0,
                ),
                (PayloadTyArg::Origin { origin, .. }, PayloadTyArg::Origin { .. })
                    if matches!(*origin.get(ctx), OriginPayload::Unbound) =>
                {
                    found.clone()
                }
                (PayloadTyArg::Val(_), PayloadTyArg::Val(_)) if is_open(ctx, declared) => {
                    found.clone()
                }
                _ => declared.clone(),
            })
            .collect();
        AstType(application(ctx, &spelled.symbol, arguments))
    }

    /// The upstream-worded rejection of a struct value flowing into a
    /// destination of the same struct whose origin arguments differ (`p =
    /// P(Pointer(to=ys))` over `P[origin_of(xs)]`), or of a string literal
    /// into a `StringLiteral` of another text, or a numeric literal into a
    /// literal type of another value; `None` when the two differ in
    /// anything but their origin tails or their values.
    pub(super) fn struct_origin_mismatch(
        &self,
        found: AstType,
        expected: AstType,
    ) -> Option<TypeError> {
        let ctx = self.ctx;
        if found.is_string_literal(ctx) && expected.is_string_literal(ctx)
            || found.is_numeric_literal(ctx) && expected.is_numeric_literal(ctx)
        {
            return (!found.is_equal_canon(ctx, expected)).then(|| {
                TypeError::OriginIdentityMismatch {
                    found: self.spelled_type(found),
                    expected: self.spelled_type(expected),
                }
            });
        }
        let (own, other) = (
            found.non_pointer_struct(ctx)?,
            expected.non_pointer_struct(ctx)?,
        );
        if own.symbol != other.symbol || own.args.len() != other.args.len() {
            return None;
        }
        // An origin's `mut=` value differs with its origin.
        let params = self.struct_params(&own.symbol);
        let params = (params.as_ref()).map_or_default(|params| DeclaredParams::new(ctx, params));
        let params = params.params();
        let mutability_slot =
            |index: usize| params.len() == own.args.len() && params[index].is_mutability;
        let only_tails_differ =
            own.args
                .iter()
                .zip(&other.args)
                .enumerate()
                .all(|(index, (found, expected))| match (found, expected) {
                    (PayloadTyArg::Origin { .. }, PayloadTyArg::Origin { .. }) => true,
                    (PayloadTyArg::Val(_), PayloadTyArg::Val(_)) if mutability_slot(index) => true,
                    _ => same_argument(ctx, found, expected),
                });
        only_tails_differ.then(|| {
            let printer = self.printer().naming_origins();
            TypeError::OriginIdentityMismatch {
                found: found.unqualified_name(printer),
                expected: expected.unqualified_name(printer),
            }
        })
    }

    /// Construct the checked identity of a struct application.
    pub(super) fn struct_instance_type(
        &self,
        name: &str,
        arguments: &[TyArg],
    ) -> Result<AstType, TypeError> {
        let arguments = self.argument_handles(arguments)?;
        Ok(AstType(declared_application(self.ctx, name, arguments)))
    }

    /// The struct's own instance type as `Self` resolves to inside its methods:
    /// [`StructInfo::self_instance`], the same value the checker
    /// installs as `self_ty` during registration, so a `self`-typed parameter's
    /// resolved type is equal to it. Used to canonicalize overload keys back to
    /// `Self` (see [`method_lowered_name`]). `None` when `name` is not a
    /// registered struct (e.g. abstract trait dispatch).
    pub(super) fn self_instance_ty(&self, name: &str) -> Option<AstType> {
        // The nominal String struct keeps its stable `String` overload spelling
        // on both sides; canonicalizing it to `Self` would break the
        // literal→String constructor bridge (see `self_struct_spelling`).
        if mojito_symbol::symbol::is_stdlib_string_struct(name) {
            return None;
        }
        let info = self.structs.get(name)?;
        Some(info.self_instance(self.ctx, name))
    }

    /// [`Self::self_instance_ty`], whose arguments a refinement is compared by.
    pub(super) fn held_self_instance(&self, name: &str) -> Option<Ty> {
        self.self_instance_ty(name)
            .and_then(|instance| self.held_type(instance).ok())
    }

    /// The symbol of overload `sig` of the struct `name`'s `method`
    /// ([`method_lowered_name`]).
    pub(super) fn method_symbol(&self, name: &str, method: &str, sig: &MethodSig) -> String {
        method_lowered_name(self.ctx, name, method, sig, self.self_instance_ty(name))
    }

    /// The generator a bare parameterized struct name denotes as the base
    /// of a member read (`S.n`, `S.Of[Bool]`): the struct at its own
    /// binders, its defaults unfilled, as the pin reads it. `None` when
    /// `name` is a binding, a parameter, or an alias, or names no
    /// parameterized struct.
    pub(super) fn unbound_generator(&self, name: &str) -> Option<AstType> {
        if self.binds(name)
            || self.lookup_tparam(name).is_some()
            || self.value_parameter_in_scope(name).is_some()
            || self.comptime_aliases.contains_key(name)
        {
            return None;
        }
        (self.structs.get(name))
            .filter(|info| info.params.takes_arguments(self.ctx))
            .map(|info| info.self_instance(self.ctx, name))
    }

    /// Reject `value`, the member `member` read through the generator of
    /// struct `name`, when it depends on one of the generator's unbound
    /// parameters, as the pin does.
    pub(super) fn reject_unbound_dependence(
        &self,
        name: &str,
        member: &str,
        value: &PayloadTyArg,
    ) -> Result<(), TypeError> {
        let Some(info) = self.structs.get(name) else {
            return Ok(());
        };
        let params = info.params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let named =
            |reference: PayloadBinder| params.arguments_params().find(|param| param.is(&reference));
        let references = parameter_references(self.ctx, value).map_err(param_error)?;
        match references.into_iter().find_map(named) {
            Some(parameter) => Err(TypeError::UnboundParameterMember {
                member: member.to_string(),
                parameter: format!("{name}.{}", parameter.keyword()),
            }),
            None => Ok(()),
        }
    }

    /// Resolve the alternatives of `Variant[T1, ..., Tn]`.  Alternative order
    /// is significant because it becomes the runtime tag; duplicate types would
    /// make `isa[T]` and `value[T]` ambiguous and are rejected here.
    pub(super) fn variant_type(
        &self,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<(AstType, DeclaredAttributes), TypeError> {
        if args.is_empty() {
            return Err(TypeError::WrongTypeArgCount {
                name: "Variant".to_string(),
                expected: 1,
                got: 0,
            });
        }
        let mut alternatives = Vec::with_capacity(args.len());
        for arg in args {
            let alternative = match self.pack_spread_argument(arg) {
                Some(pack) => pack?,
                None => self.type_param_argument(arg, "Variant alternative")?,
            };
            reject_stored_callable_type(self.ctx, alternative, "a 'Variant' alternative type")?;
            alternatives.push(alternative);
        }
        self.reject_mixed_spread("Variant", &alternatives)?;
        let attributes = self.types_attributes(args, &alternatives)?;
        let attributes =
            DeclaredAttributes::of_builtin(&self.seam, "Variant", PACK_PARAMS, args, attributes)?;
        Ok((AstType::variant_of(self.ctx, alternatives), attributes))
    }

    /// Resolve the case payload types of `__EnumStorage[T1, ..., Tn]`. Unlike
    /// a `Variant`'s alternatives they may repeat, since every operation
    /// selects a case by index, and an enum without cases has none.
    pub(super) fn enum_storage_type(
        &self,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<(AstType, DeclaredAttributes), TypeError> {
        let alternatives = args
            .iter()
            .map(|arg| self.type_param_argument(arg, "enum case payload"))
            .collect::<Result<Vec<_>, _>>()?;
        let attributes = DeclaredAttributes::of_builtin(
            &self.seam,
            mojito_types::types::ENUM_STORAGE_TYPE_NAME,
            PACK_PARAMS,
            args,
            self.types_attributes(args, &alternatives)?,
        )?;
        Ok((AstType::variant_of(self.ctx, alternatives), attributes))
    }

    /// Whether the declaration being checked may name `__EnumStorage`: an
    /// `enum`, whose generated members do, or the bundled library.
    pub(super) const fn enum_storage_allowed(&self) -> bool {
        self.enum_declaration || self.bundled_stdlib_declaration
    }

    pub(super) fn type_param_argument(
        &self,
        arg: &mojito_ast::ast::ParamArg,
        context: &str,
    ) -> Result<AstType, TypeError> {
        match arg {
            mojito_ast::ast::ParamArg::Value(expression)
                if let Some(reflected) = self.reflected_type_operand(expression).transpose() =>
            {
                reflected
            }
            mojito_ast::ast::ParamArg::Value(
                expression @ Expr {
                    kind: ExprKind::Identifier(_),
                    ..
                },
            ) => self.emit_expr_type(expression),
            mojito_ast::ast::ParamArg::Value(expression) => self.denoted_type(expression, context),
            mojito_ast::ast::ParamArg::Named { .. } => Err(TypeError::Unsupported(format!(
                "named arguments are not supported in {context}"
            ))),
        }
    }

    /// Whether `SIMD[args]` resolves through the declared struct. It does
    /// not before the bundled `SIMD` registers (a module alias registered
    /// ahead of the structs, R1846), nor over a `_` width a binding's
    /// initializer solves (R1790), which only the positional reader holds.
    fn simd_declared_application(&self, args: &[mojito_ast::ast::ParamArg]) -> bool {
        self.declares_lang_struct(LangItem::Simd) && !args.iter().any(is_hole_argument)
    }

    /// Resolve `SIMD[DType.<dt>, width]` from its two positional arguments
    /// to its `(dtype, width)` slots.
    fn positional_simd_dims(
        &self,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<(SimdDtype, SimdWidth, BracketAttributes), TypeError> {
        if args.len() != 2 {
            return Err(TypeError::WrongTypeArgCount {
                name: LangItem::Simd.name().to_string(),
                expected: 2,
                got: args.len(),
            });
        }
        let dtype = self.dtype_from_arg(&args[0])?;
        let (width, width_attribute) = if matches!(
            &args[1],
            mojito_ast::ast::ParamArg::Value(Expr { kind: ExprKind::Identifier(name), .. }) if name == "_"
        ) {
            (SimdWidth::inferred(&self.param_context), None)
        } else {
            self.simd_width(&args[1])?
        };
        let attributes = vec![dtype_attribute(&args[0], &dtype), width_attribute];
        Ok((dtype, width, attributes))
    }

    /// The (canonicalized) type of `SIMD[DType.<dt>, width]` by the
    /// positional reader.
    fn simd_type(
        &self,
        args: &[mojito_ast::ast::ParamArg],
    ) -> Result<(AstType, DeclaredAttributes), TypeError> {
        let (dtype, width, attributes) = self.positional_simd_dims(args)?;
        let attributes = DeclaredAttributes::of_builtin(
            &self.seam,
            LangItem::Simd.linked(),
            SIMD_PARAMS,
            args,
            attributes,
        )?;
        Ok((self.simd_of(&dtype, &width)?, attributes))
    }

    /// Evaluate a SIMD width argument to the `SIMDLength` its slot holds:
    /// a length as it is, and an `Int` converted by upstream's implicit
    /// `SIMDLength.__init__(Int)`, so `SIMD[dt, n]` holds `SIMDLength(n)`
    /// as at the pin. A known lane count must be positive; a symbolic one
    /// is its instantiation's to check.
    pub(super) fn simd_width(
        &self,
        arg: &mojito_ast::ast::ParamArg,
    ) -> Result<(SimdWidth, Option<TyArg>), TypeError> {
        let value = self.slot_value(arg)?;
        let attribute = bracket_attribute(arg, &TyArg::expr(value.clone()));
        let length = match value.as_constant() {
            None if (self.value_type(&value)).is_some_and(|ty| ty.is_simd_length(self.ctx)) => {
                value
            }
            None if value.meta().is_integer() => self
                .simd_length_of_lanes(&value)
                .ok_or_else(|| TypeError::BadSimdWidth(value.to_string()))?,
            None => return Err(TypeError::BadSimdWidth(value.to_string())),
            Some(CtValue::Struct { .. }) => value,
            Some(count) => {
                let width = mojito_types::param_expr::fold::integer_value(count)
                    .and_then(|width| width.to_i64())
                    .ok_or_else(|| TypeError::BadSimdWidth(count.to_string()))?;
                return Ok((positive_width(SimdWidth::Known(width))?, attribute));
            }
        };
        let width = SimdWidth::of_length(&self.param_context, length).map_err(param_error)?;
        Ok((positive_width(width)?, attribute))
    }

    /// The `SIMDLength` parameter a width slot holds: its length, or the
    /// closed `SIMDLength(k)` of a known count.
    pub(super) fn simd_length_parameter(&self, width: &SimdWidth) -> Option<ParamExpr> {
        match width {
            SimdWidth::Expr(length) => Some(length.clone()),
            SimdWidth::Known(count) => self
                .param_context
                .constant(mojito_types::types::simd_length_value(*count))
                .ok(),
        }
    }

    /// The `SIMDLength` the lane count `lanes` converts to: upstream's
    /// implicit `SIMDLength.__init__(Int)` applied to it, so `n` is
    /// `SIMDLength(n)` and four lanes the closed `SIMDLength(4)`. A program
    /// checked without the bundled library declares no `SIMDLength`, and
    /// its width is that constructor's folded body, the same value.
    pub(super) fn simd_length_of_lanes(&self, lanes: &ParamExpr) -> Option<ParamExpr> {
        let by_symbol = || {
            mojito_types::types::simd_length_converted(
                &self.param_context,
                LangMethod::SimdLengthFromInt.symbol(),
                lanes,
            )
            .ok()
        };
        if !self.declares_lang_struct(LangItem::SimdLength) {
            return by_symbol();
        }
        // A field type resolved before the bundled `SIMDLength`'s
        // initializers are checked applies the same constructor by symbol.
        let length = AstType::simd_length(self.ctx);
        self.implicit_parameter_application(AstType::int(self.ctx), length, |_| Some(lanes.clone()))
            .ok()
            .flatten()
            .or_else(by_symbol)
    }

    /// The error a value argument `expr` that did not evaluate reports: a
    /// run-time value is no parameter value, as at the pin
    /// ([`Self::dynamic_parameter_error`]), and a name nothing declares is
    /// unknown.
    fn unevaluated_argument(&self, error: TypeError, expr: &Expr) -> TypeError {
        match (&error, &expr.kind) {
            (TypeError::NotComptime(_), _)
                if !self.outside_bodies() && !self.reads_compile_time_alone(expr) =>
            {
                self.dynamic_parameter_error(expr)
            }
            (TypeError::NotComptime(_), ExprKind::Identifier(variable)) if self.binds(variable) => {
                TypeError::DynamicParameterValue
            }
            (TypeError::NotComptime(_), ExprKind::Identifier(variable))
                if !self.comptime_aliases.contains_key(variable)
                    && !self.structs.contains_key(variable) =>
            {
                TypeError::UndefinedVariable(variable.clone())
            }
            _ => error,
        }
    }

    /// The value an index-valued bracket argument evaluates to: a
    /// compile-time value, or — while its declaration is a template — an
    /// expression over value parameters in scope.
    fn slot_value(&self, arg: &mojito_ast::ast::ParamArg) -> Result<ParamExpr, TypeError> {
        match arg {
            mojito_ast::ast::ParamArg::Value(expr) => {
                let _lifting = self.lifting_position();
                self.fold_ct_expr(expr)
                    .or_else(|error| self.lifted_application(expr).ok_or(error))
            }
            mojito_ast::ast::ParamArg::Named { .. } => {
                Err(TypeError::BadSimdWidth("a named argument".to_string()))
            }
        }
    }

    /// If `name` is a generic type parameter currently in scope, return its
    /// complete checked type-parameter fact.
    pub(super) fn lookup_tparam(&self, name: &str) -> Option<AstType> {
        self.local_type_aliases
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .map(TableType::handle)
            .or_else(|| {
                self.param_scopes
                    .borrow()
                    .types
                    .iter()
                    .rev()
                    .find_map(|scope| scope.get(name))
                    .map(TableType::handle)
            })
    }

    /// The type of the parameter expression `argument` bound at a
    /// parameter of the type `position`.
    pub(super) fn argument_value_ty(
        &self,
        argument: &ParamExpr,
        position: AstType,
    ) -> Option<AstType> {
        match argument.spelled_value() {
            Some(value) => self.ct_value_ty(&value, position),
            None => self.param_expr_ty(argument, position),
        }
    }

    /// The type an argument `expr`, valued `value` of type `actual`,
    /// converts from: a struct parameter converts through the `@implicit`
    /// constructor its run-time type selects (a literal its `IntLiteral`
    /// one), and a binder a signature reads is no variable there, of the
    /// type it binds whatever a module declaration shares its name.
    fn argument_source_type(&self, expr: &Expr, value: &TyArg, actual: AstType) -> AstType {
        if value
            .as_residual()
            .is_some_and(|read| read.as_decl_ref().is_some())
        {
            return actual;
        }
        // The argument is typed only to read its type off: the call's
        // binding converts the value, not the syntax.
        let _position = self.comptime_position();
        self.evaluating(|| self.infer(expr)).unwrap_or(actual)
    }

    /// The type of the compile-time value a member read's base spells when
    /// it names no type (`w.E` over `comptime w = W[3]()`): upstream types
    /// the base as an expression and reads the member on its type. A local
    /// `comptime` binding the builder does not inline types as its
    /// construction (`comptime L = TypeList.of[Trait=AnyType, Int]()`); a
    /// run-time local or argument types as its declared type (`var z: p.T`).
    fn value_base_type(&self, expr: &Expr) -> Option<AstType> {
        if let Some(ty) = self
            .compile_dependent_ct_expr(expr)
            .ok()
            .and_then(|built| built.meta().value_ty())
            .and_then(|ty| self.type_handle(&ty).ok())
        {
            return Some(ty);
        }
        let ExprKind::Identifier(name) = &expr.kind else {
            return None;
        };
        if let Some(bound) = self.local_comptime_value(name) {
            return self.compile_time_value_type(bound).ok();
        }
        self.member_subject(expr)
    }

    /// The attributes of bracket arguments `args` that each bound to the type
    /// beside it in `types`.
    pub(super) fn types_attributes(
        &self,
        args: &[mojito_ast::ast::ParamArg],
        types: &[AstType],
    ) -> Result<BracketAttributes, TypeError> {
        args.iter()
            .zip(types)
            .map(|(argument, ty)| Ok(bracket_attribute(argument, &self.type_argument(*ty)?)))
            .collect()
    }

    /// Whether a bound argument is still symbolic: an expression over open
    /// parameters, or an aggregate holding one.
    pub(super) fn is_symbolic_argument(&self, argument: &TyArg) -> bool {
        match argument {
            TyArg::Val(_) => argument.as_residual().is_some(),
            TyArg::Origin(..) => (self.argument_origin(argument)).is_some_and(|origin| {
                matches!(
                    root_and_path(self.ctx, origin).0.get(self.ctx),
                    OriginPayload::Binder(_) | OriginPayload::SelfRef
                )
            }),
            TyArg::Ty(ty) => is_symbolic_type(self.ctx, self.asked(ty)),
        }
    }

    /// Whether `ty` applies a struct, any but a `SIMD`, whose declaration's
    /// parameterized members its application answers.
    fn is_struct_or_pointer(&self, ty: AstType) -> bool {
        ty.non_simd_struct(self.ctx).is_some()
    }

    /// The type the parameter expression `expr` denotes.
    pub(super) fn denoted_by(&self, expr: &ParamExpr) -> Result<AstType, TypeError> {
        held(self.seam.key(expr)).map(|key| AstType::denoted(self.ctx, key))
    }
}

/// `List[T: AnyType, /]`.
const LIST_PARAMS: &[BuiltinParam] = &[BuiltinParam::new("T")];
/// `Set[T: KeyElement, S: HasherBuilder = DefaultHashBuilder[DefaultHasher]]`.
const SET_PARAMS: &[BuiltinParam] = &[BuiltinParam::new("T"), BuiltinParam::new("S")];
/// `Dict[K: KeyElement, V: Movable, S: HasherBuilder = …]`.
const DICT_PARAMS: &[BuiltinParam] = &[
    BuiltinParam::new("K"),
    BuiltinParam::new("V"),
    BuiltinParam::new("S"),
];
/// A pack-only list: `Tuple[*Ts: AnyType]`, `Variant[*Ts: AnyType]`, and
/// the compiler-private storages over one.
const PACK_PARAMS: &[BuiltinParam] = &[BuiltinParam::new("*Ts")];
/// `SIMD[dtype: DType, length: SIMDLength]`.
const SIMD_PARAMS: &[BuiltinParam] = &[BuiltinParam::new("dtype"), BuiltinParam::new("length")];
/// `Pointer[mut: Bool, //, T: AnyType, origin: Origin[mut=mut], *,
/// address_space: AddressSpace = .generic]`.
const POINTER_PARAMS: &[BuiltinParam] = &[
    BuiltinParam::infer_only("mut"),
    BuiltinParam::new("T"),
    BuiltinParam::new("origin"),
    BuiltinParam::keyword_only("address_space"),
];
/// Whether `value` is an application computing a compile-time string
/// ([`Checker::string_parameter_application`]).
fn computed_string_literal(value: &TyArg) -> bool {
    matches!(value.as_residual(), Some(expression)
        if matches!(expression.kind(), mojito_types::param_expr::ParamKind::Apply { .. })
            && expression.meta().as_value().is_some_and(Ty::is_string_literal))
}

/// Whether `ty`, a bound argument, is still symbolic. A literal's type is
/// closed even where its value is not.
fn is_symbolic_type(ctx: &Context, ty: AstType) -> bool {
    !ty.is_string_literal(ctx) && !ty.is_numeric_literal(ctx) && ty.is_symbolic(ctx)
}

/// Whether `key` is the hole an annotation leaves for its value to infer.
fn is_hole(ctx: &Context, key: ParamKey) -> bool {
    matches!(key.get(ctx).node, PayloadNode::Hole { .. })
}

/// Whether two arguments of one struct are the same.
fn same_argument(ctx: &Context, left: &PayloadTyArg, right: &PayloadTyArg) -> bool {
    match (left, right) {
        (PayloadTyArg::Ty(left), PayloadTyArg::Ty(right)) => {
            AstType(*left).is_equal_canon(ctx, AstType(*right))
        }
        (PayloadTyArg::Val(left), PayloadTyArg::Val(right)) => order::same(ctx, *left, *right),
        _ => left == right,
    }
}

/// Whether a parameterized member's own parameter is a value (`n: Int`).
pub(super) fn is_value_parameter(param: &mojito_ast::ast::TypeParam) -> bool {
    param.value_type.is_some()
        || param
            .lone_bound()
            .is_some_and(|only| ScalarKind::named(only).is_some_and(|kind| kind.ty().is_some()))
}

/// The literal address space `N` an MLIR type spelling's text ends with
/// after `prefix` (`!lit.ref<{},{},1>`).
fn literal_address_space(
    text: &str,
    prefix: &str,
) -> Option<mojito_types::types::AddressSpaceSlot> {
    text.strip_prefix(prefix)?
        .strip_suffix('>')?
        .parse()
        .ok()
        .map(mojito_types::types::AddressSpaceSlot::Known)
}

pub(super) fn unsupported_mlir_type() -> TypeError {
    TypeError::Unsupported(
        "this MLIR type spelling is outside the supported subset; only \
         '__mlir_type.index', '__mlir_type.i1', '__mlir_type.`!kgen.scalar<dtype>`', \
         '__mlir_type.`!kgen.type`', '__mlir_type.`!kgen.string`', \
         '__mlir_type[`!kgen.param_list<`, T, `>`]', \
         '__mlir_type[`!kgen.simd<`, length._mlir_value, `, `, dtype._mlir_value, `>`]', \
         '__mlir_type[`!kgen.struct<`, ~Ts.values, `>`]', \
         '__mlir_type[`!kgen.struct<:param_list<type> `, L, `>`]', \
         '__mlir_type[`!kgen.pointer<`, T, `>`]' (with an optional address space \
         `as._value._mlir_value` or literal `N`), \
         '__mlir_type[`!lit.origin<`, mut._mlir_value, `>`]', \
         '__mlir_type[`!lit.ref<`, T, `, `, origin._mlir_origin, `>`]' (with an optional \
         address space, as for '!kgen.pointer'), \
         '__mlir_type[`!pop.array<`, n.__mlir_index__(), `, `, T, `>`]', and \
         '__mlir_type.`!pop.array<n, T>`' are accepted"
            .to_string(),
    )
}

/// An MLIR type operand of the wrong attribute type: `expected` holds only
/// the `_mlir_value` of a `holder`.
fn mlir_operand_mismatch(expected: &str, holder: &str) -> TypeError {
    TypeError::TypeMismatch {
        expected: format!("'{expected}' (a {holder}'s '_mlir_value')"),
        found: "another operand".to_string(),
        context: "MLIR type operand".to_string(),
    }
}

/// `width` as a SIMD length, which must be positive; a symbolic one is its
/// instantiation's to check. A length need not be a power of two: the pin
/// admits `SIMD[DType.float32, 3]` and rejects only a value of it that survives to
/// an elaborated instance, which the `kgen-verifier` pass refuses.
fn positive_width(width: SimdWidth) -> Result<SimdWidth, TypeError> {
    match width {
        SimdWidth::Known(w) if w < 1 => Err(TypeError::BadSimdWidth(w.to_string())),
        width => Ok(width),
    }
}

/// The struct `name` spelled bare as shown when it declares parameters:
/// a hole per parameter the application spells (`P[_, _]`), or `W` alone
/// when every parameter is infer-only. `None` for a struct without
/// parameters or a compiler-minted specialization.
fn unbound_struct_spelling(ctx: &Context, name: &str, params: &TableParams) -> Option<String> {
    let params = params.generator(ctx);
    let params = DeclaredParams::new(ctx, &params);
    if params.params().is_empty() || mojito_symbol::symbol::specialization_template(name).is_some()
    {
        return None;
    }
    let holes = (params.params().iter())
        .filter(|param| !param.infer_only())
        .count();
    Some(if holes == 0 {
        name.to_string()
    } else {
        format!("{name}[{}]", vec!["_"; holes].join(", "))
    })
}

/// `ty`, an alias's expansion, with each origin binder the bracket
/// `args` leaves to inference (`MutPointer[T, _]`, `AS[_]`) bound as
/// a parameter's `_` binds it: a struct's origin slot unbound, and then a
/// pointer's origin any origin at the binder's declared mutability
/// (immutable for a parametric binder, whose capability the body
/// cannot prove). An unbound slot is no pointer's origin, so the first
/// substitution leaves pointers to the second.
fn bind_alias_origin_placeholders(
    seam: &Seam<'_>,
    ty: AstType,
    params: &DeclaredParams<'_>,
    args: &[mojito_ast::ast::ParamArg],
) -> AstType {
    use super::origins::{OriginBindings, replace_struct_origins};
    let ctx = seam.ctx();
    let Ok(slots) = mojito_ast::call::bracket_unbound_slots(params.params(), args) else {
        return ty;
    };
    let mut tails = OriginBindings::default();
    let mut pointers = OriginBindings::default();
    for (param, open) in params.params().iter().zip(&slots.open) {
        if let (Some(origin), Some(_)) = (origin_number(param), open) {
            let declared = param.declared_mutability(ctx);
            let mutable = OriginMutSlot::Known(declared == Some(OriginMutSlot::Known(true)));
            let any = OriginPayload::Any(OriginType::get(ctx, mutable.clone()).into());
            (tails.origins).insert(origin, Uniqued::new(ctx, OriginPayload::Unbound));
            pointers.origins.insert(origin, Uniqued::new(ctx, any));
            pointers.mutabilities.insert(origin, mutable.argument(ctx));
        }
    }
    let unbound = replace_struct_origins(ctx, ty, &tails);
    replace_struct_origins(ctx, unbound, &pointers)
}

fn origin_placeholder(argument: &mojito_ast::ast::ParamArg) -> bool {
    let mut value = argument;
    while let mojito_ast::ast::ParamArg::Named { value: inner, .. } = value {
        value = inner;
    }
    matches!(
        value,
        mojito_ast::ast::ParamArg::Value(Expr {
            kind: ExprKind::Identifier(name),
            ..
        }) if name == "_" || name == "..."
    )
}

/// The origin a struct's origin slot `param` binds for the resolved
/// argument `(origin, mutability)`: an `ImmOrigin` (`Origin[mut=False]`)
/// slot given an origin not already immutable binds its `ImmOrigin(o)`
/// cast, as upstream's implicit conversion of the argument to the slot's
/// type makes it, and as an explicit `ImmOrigin(o)` resolves.
pub(super) fn immutable_slot_origin(
    ctx: &Context,
    param: &DeclaredParam<'_>,
    (origin, mutability): (OriginKey, Option<OriginMutSlot>),
) -> (OriginKey, Option<OriginMutSlot>) {
    let immutable = OriginMutSlot::Known(false);
    let cast = cast_parts(ctx, origin).map(|(_, cast)| cast);
    if param.declared_mutability(ctx).as_ref() != Some(&immutable)
        || mutability.as_ref() == Some(&immutable)
        || matches!(origin.get(ctx), OriginPayload::Unbound)
        || cast.as_ref() == Some(&immutable)
    {
        return (origin, mutability);
    }
    let cast = mut_cast(ctx, origin, immutable.clone());
    (cast, Some(immutable))
}

/// The argument an `origin_of(...)` application argument roots its places
/// at (`xs` in `origin_of(xs.items)`), seen through the origin projections
/// and `Origin`-valued applications `projection` peels to the operand whose
/// mutability they take (`origin_of(xs)._get_owned_interior["element"]`,
/// which upstream types at its base's mutability, or `Elem[origin_of(xs)]`
/// over it), `None` for any other argument.
pub(super) fn origin_of_root<'a>(
    argument: &'a mojito_ast::ast::ParamArg,
    projection: impl for<'e> Fn(&'e Expr) -> Option<&'e Expr>,
) -> Option<&'a str> {
    let mut value = argument;
    while let mojito_ast::ast::ParamArg::Named { value: inner, .. } = value {
        value = inner;
    }
    let mojito_ast::ast::ParamArg::Value(expression) = value else {
        return None;
    };
    let mut expression: &Expr = expression;
    while let Some(base) = projection(expression) {
        expression = base;
    }
    match &expression.kind {
        ExprKind::Call { name, args, .. } if name == "origin_of" => match args.as_slice() {
            [place] => super::overload_support::place_root_name(place),
            _ => None,
        },
        _ => None,
    }
}

/// Whether an application argument is syntactically origin-shaped — an
/// `origin_of(...)` call, a binder name (`o`, `Self.o`), or a projected origin
/// expression — regardless of whether its places resolve in this context.
pub(super) fn syntactic_origin_argument(argument: &mojito_ast::ast::ParamArg) -> bool {
    let mut value = argument;
    while let mojito_ast::ast::ParamArg::Named { value: inner, .. } = value {
        value = inner;
    }
    match value {
        mojito_ast::ast::ParamArg::Value(expression) => match &expression.kind {
            // An `origin_of` observation, or a conversion of an origin
            // (`ImmOrigin(o)`); the check rejects a call building no origin.
            ExprKind::Call { name, .. } if name == "origin_of" => true,
            ExprKind::Call { .. } => {
                super::origins::conversion_operand(expression).is_some_and(|operand| {
                    syntactic_origin_argument(&mojito_ast::ast::ParamArg::Value(operand.clone()))
                })
            }
            ExprKind::Identifier(_)
            | ExprKind::Member { .. }
            | ExprKind::Index { .. }
            | ExprKind::MultiIndex { .. } => true,
            // A method building an origin from an origin receiver
            // (`o.unsafe_mut_cast[False]()`).
            ExprKind::Invoke {
                callee,
                args,
                kwargs,
                ..
            } if args.is_empty() && kwargs.is_empty() => match &callee.kind {
                ExprKind::Member { object, .. } => {
                    syntactic_origin_argument(&mojito_ast::ast::ParamArg::Value((**object).clone()))
                }
                _ => false,
            },
            _ => false,
        },
        mojito_ast::ast::ParamArg::Named { .. } => false,
    }
}

/// A `Pointer` application as the pin shows one that is not concrete:
/// its pointee, its origin (`_` where the bracket leaves it open), and an
/// `address_space=_` hole.
fn pointer_spelling(element: &str, origin: &str, args: &[mojito_ast::ast::ParamArg]) -> String {
    let origin_open = args.iter().any(|argument| {
        origin_placeholder(argument)
            && !matches!(argument, mojito_ast::ast::ParamArg::Named { name, .. } if name == "address_space")
    });
    let origin = if origin_open {
        "_".to_string()
    } else {
        origin.to_string()
    };
    format!(
        "{}[{element}, {origin}, address_space=_]",
        LangItem::Pointer.linked()
    )
}

/// Whether a bracket argument is the `_` hole, positional or keyword.
fn is_hole_argument(arg: &mojito_ast::ast::ParamArg) -> bool {
    match arg {
        mojito_ast::ast::ParamArg::Value(Expr {
            kind: ExprKind::Identifier(name),
            ..
        }) => name == "_",
        mojito_ast::ast::ParamArg::Named { value, .. } => is_hole_argument(value),
        mojito_ast::ast::ParamArg::Value(_) => false,
    }
}

/// The bracket argument a display or a module display constant spells, as its
/// literal constructor's application: the parameter value the emitter reads,
/// never the display's run-time value.
fn applied_display_argument(application: ParamExpr) -> BoundArgument {
    BoundArgument::attribute(TyArg::expr(application))
}

/// The rejection of an index into a base that is no type-valued member.
fn dependent_indexing_unsupported() -> TypeError {
    TypeError::Unsupported(
        "dependent type indexing requires a type-valued associated member".to_string(),
    )
}

/// The replacement of every associated application's deferred `mut=`
/// arguments by those the origin argument each governs decides
/// ([`Checker::settle_member_mutabilities`]).
struct SettledMembers<'a, 'c>(&'a Checker<'c>);

impl ParameterReplacer for SettledMembers<'_, '_> {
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
        let (ctx, checker) = (walk.context(), self.0);
        let held = AstType(ty).dyn_cast::<ParamType>(ctx);
        let Some(ParamType(ParamTypeBody::Assoc { base, name, args })) = held.as_deref() else {
            return Ok((!holds_instances(ctx, AstType(ty))).then_some(ty));
        };
        let base = AstType(walk.ty(*base)?);
        let args = replaced_types(walk, args)?;
        let params = checker
            .parameterized_assoc_params(base, name)
            .filter(|params| !args.is_empty() && params.len() == args.len());
        let settled = params.and_then(|params| {
            let slots = checker.held_arguments(&args).ok()?;
            let slots = slots.into_iter().map(Some).collect();
            let whole = checker.whole_member_arguments(name, &params, slots, &[]);
            checker.argument_handles(&whole.ok()?).ok()
        });
        let settled = AstType::associated(ctx, base, name, settled.unwrap_or(args));
        Ok(Some(settled.0))
    }

    fn try_replace_origin(
        &self,
        _walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        Ok(Some(origin))
    }
}

/// The replacement of the member reads on concrete subjects by what each
/// subject binds ([`Checker::resolve_assoc_ty`]).
struct ClosedMembers<'a, 'c>(&'a Checker<'c>);

impl ParameterReplacer for ClosedMembers<'_, '_> {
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
        let (ctx, checker, held) = (walk.context(), self.0, AstType(ty));
        match held.dyn_cast::<ParamType>(ctx).as_deref() {
            Some(ParamType(ParamTypeBody::Assoc { base, name, args })) => {
                let base = AstType(walk.ty(*base)?);
                let args = replaced_types(walk, args)?;
                let closed = checker
                    .held_arguments(&args)
                    .and_then(|args| checker.associated_type_from_base(base, name, &args));
                let closed = closed.unwrap_or_else(|_| AstType::associated(ctx, base, name, args));
                Ok(Some(closed.0))
            }
            Some(ParamType(ParamTypeBody::Expr(_))) => {
                Ok(Some(checker.answer_concrete_members(held).0))
            }
            _ if held.non_pointer_struct(ctx).is_some() => {
                let walked = AstType(walk.type_parts(ty)?);
                Ok(Some(checker.answer_concrete_members(walked).0))
            }
            _ if held.is_simd(ctx) => Ok(Some(checker.answer_concrete_members(held).0)),
            _ => Ok(None),
        }
    }

    fn try_replace_origin(
        &self,
        _walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        Ok(Some(origin))
    }
}
