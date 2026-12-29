//! What a use puts in place of the parts of a declared type.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use crate::checker::*;
use mojito_checked::ast_type::{AstType, Seam};
use mojito_dialect::kgen::declared_params::holds_place;
use mojito_dialect::kgen::param::list::type_list;
use mojito_dialect::kgen::param::{ParamKey, PayloadNode};
use mojito_dialect::kgen::parameter_evaluator::{ParameterEvaluator, spread_list};
use mojito_dialect::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use mojito_dialect::kgen::pog::DeclExtra;
use mojito_dialect::kgen::types::{
    ParamType, ParamTypeBody, StructType as LiteralStructType, VariantType,
};
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::origin::OriginKey;
use mojito_dialect::lit::types::{RefType, StructType};
use mojito_dialect::mojito::RuntimePackType;
use mojito_dialect::type_facts::is_abstract_self;
use mojito_dialect::types::PayloadTyArg;

/// What inference solved each type parameter to, by its declaration.
///
/// These are bindings of upstream's `InferenceState`, which holds them in its
/// `ParameterEvaluator`. The values' are [`SolvedValues`], and [`Solutions`] is
/// both.
#[derive(Clone, Default)]
pub(in crate::checker) struct SolvedTypes(HashMap<ParamId, AstType>);

impl SolvedTypes {
    /// The type parameters among `params`, a struct's, at an instance's
    /// `arguments`. A value parameter binds no type, and the pack of a struct
    /// applied element by element (`Tuple[Int]`) binds the list of them all, as
    /// `DeclaredParams::application` binds it.
    pub fn of_instance(
        ctx: &Context,
        params: &DeclaredParams<'_>,
        arguments: &[PayloadTyArg],
    ) -> Self {
        if let Some((list, elements)) = positional_pack_types(ctx, params, arguments) {
            let pack = RuntimePackType::get(ctx, elements);
            return Self::from_iter([(list, AstType(pack.into()))]);
        }
        (params.aligned(arguments).into_iter())
            .filter_map(|(param, argument)| match (param.decl, argument) {
                (DeclExtra::Type { .. }, PayloadTyArg::Ty(ty)) => {
                    Some((param.param_id(), AstType(*ty)))
                }
                _ => None,
            })
            .collect()
    }

    /// Bind `id` to `ty`, whatever it was bound to.
    pub fn bind(&mut self, id: ParamId, ty: AstType) {
        self.0.insert(id, ty);
    }

    /// Bind `id` to `ty` unless it is already bound.
    pub fn bind_open(&mut self, id: ParamId, ty: AstType) {
        self.0.entry(id).or_insert(ty);
    }

    /// Bind each parameter `other` binds as it does.
    pub fn extend(&mut self, other: Self) {
        self.0.extend(other.0);
    }

    /// Keep the bindings of the parameters `keep` holds of.
    pub fn retain(&mut self, keep: impl Fn(&ParamId) -> bool) {
        self.0.retain(|id, _| keep(id));
    }

    pub fn get(&self, id: &ParamId) -> Option<AstType> {
        self.0.get(id).copied()
    }

    pub fn contains(&self, id: &ParamId) -> bool {
        self.0.contains_key(id)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&ParamId, AstType)> {
        self.0.iter().map(|(id, ty)| (id, *ty))
    }

    /// `ty` with each reference to a solved parameter replaced by its
    /// solution, upstream's `getReboundType`.
    ///
    /// It is `ty` itself where nothing is solved, and where the evaluator
    /// refuses.
    pub fn rebound_type(&self, ctx: &Context, ty: AstType) -> AstType {
        if self.is_empty() {
            return ty;
        }
        self.evaluator(ctx)
            .rebound_type(ctx, ty.0)
            .map_or(ty, AstType)
    }

    /// [`Self::rebound_type`] of a `Ty`.
    pub fn rebound(&self, seam: &Seam<'_>, ty: &Ty) -> Ty {
        if self.is_empty() {
            return ty.clone();
        }
        rewritten(seam, ty, |ty| Ok(self.rebound_type(seam.ctx(), ty)))
    }

    /// The evaluator that binds each solution.
    fn evaluator(&self, ctx: &Context) -> ParameterEvaluator<'static> {
        let mut evaluator = ParameterEvaluator::new();
        self.bind_in(ctx, &mut evaluator);
        evaluator
    }

    /// Bind each solution in `evaluator`: a pack's to the list it spreads, any
    /// other to its type.
    fn bind_in(&self, ctx: &Context, evaluator: &mut ParameterEvaluator<'_>) {
        for (id, ty) in self.iter() {
            let slot = id.slot as u64;
            let elements = ty.runtime_pack_elements(ctx).map(|elements| {
                let elements: Vec<_> = elements.into_iter().map(|ty| ty.0).collect();
                type_list(ctx, &elements)
            });
            match elements
                .or_else(|| spread_list(ctx, ty.0))
                .or_else(|| ty.list_spread(ctx))
            {
                Some(list) => evaluator.set_decl_binding(&id.owner, slot, list),
                None => evaluator.set_type_binding(ctx, (&*id.owner, slot), ty.0),
            }
        }
    }
}

impl FromIterator<(ParamId, AstType)> for SolvedTypes {
    fn from_iter<I: IntoIterator<Item = (ParamId, AstType)>>(solutions: I) -> Self {
        Self(solutions.into_iter().collect())
    }
}

/// What inference solved each value parameter to, by its declaration, and each
/// type pack to its list.
///
/// They are the other bindings of upstream's `InferenceState`.
#[derive(Clone, Debug, Default)]
pub(in crate::checker) struct SolvedValues(HashMap<ParamId, ParamKey>);

impl SolvedValues {
    /// The value arguments among `arguments`, an application's of the
    /// declaration `params` are of.
    ///
    /// Each is bound by its parameter's identity, so a parameter of the caller
    /// that an argument mentions is never rebound, whatever it is called. An
    /// argument the application leaves unsolved binds nothing, since
    /// [`Checker::defer_mutability_reads`] answers its reads.
    pub fn of_application(
        ctx: &Context,
        params: &DeclaredParams<'_>,
        arguments: &[PayloadTyArg],
    ) -> Self {
        (params.aligned(arguments).into_iter())
            .filter(|(param, argument)| !param.is_visible_type_pack(ctx) && !is_open(ctx, argument))
            .filter_map(|(param, argument)| Some((param.param_id(), argument.bound_value(ctx)?)))
            .collect()
    }

    /// [`Self::of_application`] of a struct's instance, whose types may hold
    /// an unsolved argument as it is.
    pub fn of_instance(
        ctx: &Context,
        params: &DeclaredParams<'_>,
        arguments: &[PayloadTyArg],
    ) -> Self {
        (params.aligned(arguments).into_iter())
            .filter(|(param, _)| !param.is_visible_type_pack(ctx))
            .filter_map(|(param, argument)| Some((param.param_id(), argument.bound_value(ctx)?)))
            .collect()
    }

    /// Bind each parameter `other` binds as it does.
    pub fn extend(&mut self, other: Self) {
        self.0.extend(other.0);
    }

    /// Bind `id` to `value`, whatever it was bound to.
    pub fn bind(&mut self, id: ParamId, value: ParamKey) {
        self.0.insert(id, value);
    }

    /// Bind `id` to `value` unless it is already bound.
    pub fn bind_open(&mut self, id: ParamId, value: ParamKey) {
        self.0.entry(id).or_insert(value);
    }

    pub fn get(&self, id: &ParamId) -> Option<ParamKey> {
        self.0.get(id).copied()
    }

    /// The value `id` is bound to, unless that only holds a value's place.
    pub fn bound(&self, ctx: &Context, id: &ParamId) -> Option<ParamKey> {
        self.get(id).filter(|value| !holds_place(ctx, *value))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `ty` with each reference to a solved parameter replaced by its
    /// solution, and `ty` itself where the evaluator refuses.
    pub fn rebound_type(&self, ctx: &Context, ty: AstType) -> AstType {
        self.resolved_type(ctx, ty).unwrap_or(ty)
    }

    /// [`Self::rebound_type`], with what the evaluator refuses.
    ///
    /// # Errors
    ///
    /// A part the solution of a parameter in it does not fit.
    pub fn resolved_type(&self, ctx: &Context, ty: AstType) -> Result<AstType, ParamError> {
        if self.is_empty() {
            return Ok(ty);
        }
        self.evaluator(ctx).rebound_type(ctx, ty.0).map(AstType)
    }

    /// The evaluator that binds each solution.
    pub fn evaluator(&self, ctx: &Context) -> ParameterEvaluator<'static> {
        let mut evaluator = ParameterEvaluator::new();
        self.bind_in(ctx, &mut evaluator);
        evaluator
    }

    /// Bind each solution in `evaluator`. One that only holds a value's place
    /// binds nothing.
    fn bind_in(&self, ctx: &Context, evaluator: &mut ParameterEvaluator<'_>) {
        for (id, value) in &self.0 {
            if !holds_place(ctx, *value) {
                evaluator.set_decl_binding(&id.owner, id.slot as u64, *value);
            }
        }
    }
}

impl FromIterator<(ParamId, ParamKey)> for SolvedValues {
    fn from_iter<I: IntoIterator<Item = (ParamId, ParamKey)>>(solutions: I) -> Self {
        Self(solutions.into_iter().collect())
    }
}

/// What a use solved the type and the value parameters of a declaration to,
/// upstream's `InferenceState` but for the origins, which are put in first
/// ([`super::bind_struct_origins`]).
#[derive(Clone, Default)]
pub(in crate::checker) struct Solutions {
    pub types: SolvedTypes,
    pub values: SolvedValues,
}

impl Solutions {
    /// The parameters `params`, a struct's, at an instance's `arguments`.
    pub fn of_instance(
        ctx: &Context,
        params: &DeclaredParams<'_>,
        arguments: &[PayloadTyArg],
    ) -> Self {
        Self {
            types: SolvedTypes::of_instance(ctx, params, arguments),
            values: SolvedValues::of_instance(ctx, params, arguments),
        }
    }

    /// The parameters `params` at the `arguments` of an application of their
    /// declaration ([`SolvedValues::of_application`]).
    pub fn of_application(
        ctx: &Context,
        params: &DeclaredParams<'_>,
        arguments: &[PayloadTyArg],
    ) -> Self {
        Self {
            types: SolvedTypes::of_instance(ctx, params, arguments),
            values: SolvedValues::of_application(ctx, params, arguments),
        }
    }

    /// `ty` with each reference to a solved parameter replaced by its
    /// solution, every one at once: a type argument may hold another
    /// application of the declaration, whose parameters stay.
    ///
    /// It is `ty` itself where the evaluator refuses.
    pub fn rebound_type(&self, ctx: &Context, ty: AstType) -> AstType {
        self.resolved_type(ctx, ty).unwrap_or(ty)
    }

    /// [`Self::rebound_type`], with what the evaluator refuses.
    ///
    /// # Errors
    ///
    /// A part the solution of a parameter in it does not fit.
    pub fn resolved_type(&self, ctx: &Context, ty: AstType) -> Result<AstType, ParamError> {
        if self.types.is_empty() && self.values.is_empty() {
            return Ok(ty);
        }
        self.evaluator(ctx).rebound_type(ctx, ty.0).map(AstType)
    }

    /// The evaluator that binds each solution.
    pub fn evaluator(&self, ctx: &Context) -> ParameterEvaluator<'static> {
        let mut evaluator = self.types.evaluator(ctx);
        self.values.bind_in(ctx, &mut evaluator);
        evaluator
    }
}

impl Checker<'_> {
    /// `ty`, a type a trait spells over its abstract `Self`, with `Self` the
    /// type `replacement`: the struct that conforms, or a parameter the trait
    /// bounds. A read of a value member of `Self` stays one, for the caller
    /// that knows the member's value ([`Self::substitute_self_members`]).
    pub(in crate::checker) fn substitute_self(&self, ty: AstType, replacement: AstType) -> AstType {
        replaced(self.ctx, ty, &AbstractSelf(replacement.0))
    }
}

/// `ty` with every pack in `packs` bound to the types beside it, a spread of
/// one (`Tuple[*Ts]`) becoming them. It is `ty` itself where the evaluator
/// refuses.
pub(in crate::checker) fn bind_packs(
    ctx: &Context,
    ty: AstType,
    packs: impl IntoIterator<Item = (ParamId, Vec<TypeHandle>)>,
) -> AstType {
    let mut packs = packs.into_iter().peekable();
    if packs.peek().is_none() {
        return ty;
    }
    let mut evaluator = ParameterEvaluator::new();
    for (pack, elements) in packs {
        evaluator.set_decl_binding(&pack.owner, pack.slot as u64, type_list(ctx, &elements));
    }
    evaluator.rebound_type(ctx, ty.0).map_or(ty, AstType)
}

/// `ty` as `rule` replaces its parts, and `ty` itself where the rule refuses
/// one.
pub(in crate::checker) fn replaced<R: ParameterReplacer>(
    ctx: &Context,
    ty: AstType,
    rule: &R,
) -> AstType {
    Replacing::new(ctx, rule).ty(ty.0).map_or(ty, AstType)
}

/// The replacement of a struct instance's arguments, innermost first, by the
/// rule held of the struct's name and them.
///
/// It reaches an instance through type arguments, the types storage and a
/// collector hold, and a pointer's or a reference's referent, whose own
/// arguments stay.
pub(in crate::checker) struct StructArguments<F>(pub F);

impl<F> ParameterReplacer for StructArguments<F>
where
    F: Fn(&str, Vec<PayloadTyArg>) -> Result<Vec<PayloadTyArg>, String>,
{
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
        let ctx = walk.context();
        if !holds_instances(ctx, AstType(ty)) {
            return Ok(Some(ty));
        }
        let applied = AstType(ty)
            .dyn_cast::<StructType>(ctx)
            .filter(|_| !AstType(ty).is_pointer(ctx));
        let Some(applied) = applied.as_deref() else {
            return Ok(None);
        };
        let arguments = replaced_types(walk, &applied.args)?;
        let arguments = (self.0)(&applied.symbol, arguments).map_err(ParamError::Unsupported)?;
        Ok(Some(if arguments == applied.args {
            ty
        } else {
            application(ctx, &applied.symbol, arguments)
        }))
    }

    fn try_replace_origin(
        &self,
        _walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        Ok(Some(origin))
    }
}

/// Whether the parts of `ty` are where an instance of a struct is looked for
/// ([`StructArguments`]).
pub(in crate::checker) fn holds_instances(ctx: &Context, ty: AstType) -> bool {
    ty.isa::<StructType>(ctx)
        || ty.isa::<RefType>(ctx)
        || ty.isa::<LiteralStructType>(ctx)
        || ty.isa::<RuntimePackType>(ctx)
        || ty.isa::<VariantType>(ctx)
}

/// `arguments` with each type among them replaced as `walk` replaces it.
pub(in crate::checker) fn replaced_types<R: ParameterReplacer>(
    walk: &mut Replacing<'_, R>,
    arguments: &[PayloadTyArg],
) -> Result<Vec<PayloadTyArg>, ParamError> {
    arguments
        .iter()
        .map(|argument| match argument {
            PayloadTyArg::Ty(ty) => walk.ty(*ty).map(PayloadTyArg::Ty),
            argument => Ok(argument.clone()),
        })
        .collect()
}

/// `ty` as `rule` rewrites it.
///
/// It is `ty` itself where the rule refuses it, whose part it could not
/// replace the check of the use reports, and where no dialect has it.
pub(in crate::checker) fn rewritten(
    seam: &Seam<'_>,
    ty: &Ty,
    rule: impl FnOnce(AstType) -> Result<AstType, String>,
) -> Ty {
    seam.handle(ty)
        .and_then(rule)
        .and_then(|replaced| seam.ty(replaced))
        .unwrap_or_else(|_| ty.clone())
}

/// `ty`, the spread of a pack, over the pack's binder at the traits `bounds`;
/// any other type itself.
pub(super) fn spread_bounded_by(ctx: &Context, ty: TypeHandle, bounds: &[String]) -> TypeHandle {
    let held = AstType(ty);
    if held.pack_binder(ctx).is_none() {
        return ty;
    }
    match held.dyn_cast::<ParamType>(ctx).as_deref() {
        Some(ParamType(ParamTypeBody::Binder {
            binder,
            callable_bound,
            trait_param,
            ..
        })) => ParamType::get(
            ctx,
            ParamTypeBody::Binder {
                binder: binder.clone(),
                bounds: bounds.to_vec(),
                callable_bound: *callable_bound,
                trait_param: trait_param.clone(),
            },
        )
        .into(),
        _ => ty,
    }
}

/// The replacement of a trait's abstract `Self` by the type held, where a type
/// names it.
struct AbstractSelf(TypeHandle);

impl ParameterReplacer for AbstractSelf {
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        let selects = matches!(key.get(walk.context()).node, PayloadNode::Select { .. });
        Ok((!selects).then_some(key))
    }

    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        Ok(is_abstract_self(walk.context(), ty).then_some(self.0))
    }

    fn try_replace_origin(
        &self,
        _walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        Ok(Some(origin))
    }
}
