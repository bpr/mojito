//! What a use puts in place of the parts of a declared type.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use crate::checker::*;
use mojito_checked::ast_type::{AstType, Seam};
use mojito_dialect::kgen::param::list::type_list;
use mojito_dialect::kgen::param::{ParamKey, PayloadNode};
use mojito_dialect::kgen::parameter_evaluator::{ParameterEvaluator, spread_list};
use mojito_dialect::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use mojito_dialect::kgen::types::{
    FuncType, GeneratorType, ParamType, ParamTypeBody, StructType as LiteralStructType, VariantType,
};
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::origin::OriginKey;
use mojito_dialect::lit::types::{MetaType, RefType, StructType};
use mojito_dialect::mojito::RuntimePackType;
use mojito_dialect::type_facts::is_abstract_self;
use mojito_dialect::types::PayloadTyArg;
use mojito_types::param_expr::ParamBindings;

/// What inference solved each type parameter to, by its declaration.
///
/// These are the bindings of upstream's `InferenceState`, which holds them in
/// its `ParameterEvaluator`. Values and origins are solved apart, so each use
/// puts these into an evaluator of its own.
#[derive(Clone, Default)]
pub(in crate::checker) struct SolvedTypes(HashMap<ParamId, AstType>);

impl SolvedTypes {
    /// The type parameters among `decls`, a struct's, at an instance's
    /// `arguments`. A value parameter binds no type, and the pack of a struct
    /// applied element by element (`Tuple[Int]`) binds the list of them all, as
    /// `DeclaredParams::application` binds it.
    ///
    /// # Errors
    ///
    /// A type argument no dialect has.
    pub fn of_instance(
        seam: &Seam<'_>,
        decls: &[ParamDecl],
        arguments: &[TyArg],
    ) -> Result<Self, TypeError> {
        if let Some((list, elements)) = positional_pack_types(decls, arguments) {
            let elements = (elements.iter())
                .map(|ty| seam.handle(ty).map(|ty| ty.0))
                .collect::<Result<_, _>>();
            let pack = RuntimePackType::get(seam.ctx(), held(elements)?);
            return Ok(Self::from_iter([(list.clone(), AstType(pack.into()))]));
        }
        ParamDecl::aligned_pairs(decls, arguments)
            .filter_map(|(decl, argument)| match (decl, argument) {
                (ParamDecl::Type { id, .. }, TyArg::Ty(ty)) => {
                    Some(held(seam.handle(ty)).map(|ty| (id.clone(), ty)))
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

    /// The evaluator that binds each solution: a pack's to the list it
    /// spreads, any other to its type.
    fn evaluator(&self, ctx: &Context) -> ParameterEvaluator<'static> {
        let mut evaluator = ParameterEvaluator::new();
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
        evaluator
    }
}

impl FromIterator<(ParamId, AstType)> for SolvedTypes {
    fn from_iter<I: IntoIterator<Item = (ParamId, AstType)>>(solutions: I) -> Self {
        Self(solutions.into_iter().collect())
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

/// `ty` with each value parameter and pack `bindings` binds replaced in its
/// arguments and its slots. An origin argument stays as `ty` names it, and so
/// does a type parameter.
pub(super) fn substitute_values(seam: &Seam<'_>, ty: AstType, bindings: &ParamBindings) -> AstType {
    if bindings.is_empty() {
        return ty;
    }
    let rule = BoundValues {
        seam,
        bindings,
        whole: false,
    };
    replaced(seam.ctx(), ty, &rule)
}

/// `ty` with each value parameter and pack `bindings` binds replaced, in its
/// origins too.
///
/// # Errors
///
/// A part the binding of a parameter in it does not fit.
pub(in crate::checker) fn resolve_values(
    seam: &Seam<'_>,
    ty: AstType,
    bindings: &ParamBindings,
) -> Result<AstType, ParamError> {
    if bindings.is_empty() {
        return Ok(ty);
    }
    let rule = BoundValues {
        seam,
        bindings,
        whole: true,
    };
    Replacing::new(seam.ctx(), &rule).ty(ty.0).map(AstType)
}

/// `ty` with every pack in `packs` bound to the types beside it, a spread of
/// one (`Tuple[*Ts]`) becoming them. It is `ty` itself where the evaluator
/// refuses.
pub(super) fn bind_packs<'p>(
    seam: &Seam<'_>,
    ty: AstType,
    packs: impl IntoIterator<Item = (&'p ParamId, Vec<Ty>)>,
) -> AstType {
    let ctx = seam.ctx();
    let bound = packs
        .into_iter()
        .map(|(pack, elements)| {
            let elements = (elements.iter())
                .map(|element| seam.handle(element).map(|element| element.0))
                .collect::<Result<Vec<_>, _>>()?;
            Ok((pack, type_list(ctx, &elements)))
        })
        .collect::<Result<Vec<_>, String>>();
    let Some(bound) = bound.ok().filter(|bound| !bound.is_empty()) else {
        return ty;
    };
    let mut evaluator = ParameterEvaluator::new();
    for (pack, list) in bound {
        evaluator.set_decl_binding(&pack.owner, pack.slot as u64, list);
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

/// [`rewritten`] of an origin.
pub(in crate::checker) fn rewritten_origin(
    seam: &Seam<'_>,
    origin: &mojito_types::origin::Origin,
    rule: impl FnOnce(OriginKey) -> Result<OriginKey, String>,
) -> mojito_types::origin::Origin {
    seam.origin_key(origin)
        .and_then(rule)
        .and_then(|replaced| seam.origin(replaced))
        .unwrap_or_else(|_| origin.clone())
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

/// The replacement of the value parameters `bindings` binds.
struct BoundValues<'a, 'c> {
    seam: &'a Seam<'c>,
    bindings: &'a ParamBindings,
    /// Whether an origin's parameters are replaced too, and a part a binding
    /// does not fit (an operator over a value of another type) is an error.
    /// Otherwise both stay as they are.
    whole: bool,
}

impl BoundValues<'_, '_> {
    /// A type whose own signature declares parameters, or one a trait-valued
    /// parameter bounds, with every parameter in it replaced.
    fn signature(&self, ty: TypeHandle) -> Result<TypeHandle, ParamError> {
        let held = self.seam.ty(AstType(ty)).map_err(ParamError::Unsupported)?;
        let replaced = mojito_types::types::replace_parameters(
            &ParamContext::shared(),
            &held,
            self.bindings,
            0,
        );
        match replaced {
            Ok(replaced) => (self.seam.handle(&replaced))
                .map(|replaced| replaced.0)
                .map_err(ParamError::Unsupported),
            Err(error) if self.whole => Err(error),
            Err(_) => Ok(ty),
        }
    }

    fn argument(&self, key: ParamKey) -> Result<ParamKey, ParamError> {
        let argument = TyArg::Val(self.seam.param(key).map_err(ParamError::Unsupported)?);
        let replaced = mojito_types::types::replace_argument_parameters(
            &ParamContext::shared(),
            &argument,
            self.bindings,
        );
        match replaced.map(|replaced| self.seam.argument(&replaced)) {
            Ok(Ok(PayloadTyArg::Val(replaced))) => Ok(replaced),
            Ok(Err(error)) => Err(ParamError::Unsupported(error)),
            Err(error) if self.whole => Err(error),
            Ok(Ok(_)) | Err(_) => Ok(key),
        }
    }
}

impl ParameterReplacer for BoundValues<'_, '_> {
    fn try_replace_param(
        &self,
        _walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        self.argument(key).map(Some)
    }

    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let (ctx, held) = (walk.context(), AstType(ty));
        let signature = match held.dyn_cast::<ParamType>(ctx).as_deref() {
            Some(ParamType(ParamTypeBody::Binder { trait_param, .. })) if trait_param.is_none() => {
                return Ok(Some(ty));
            }
            Some(ParamType(ParamTypeBody::SelfType)) => return Ok(Some(ty)),
            Some(ParamType(ParamTypeBody::Assoc { .. })) => false,
            Some(_) => true,
            None => held.isa::<FuncType>(ctx) || held.isa::<GeneratorType>(ctx),
        };
        if signature {
            return self.signature(ty).map(Some);
        }
        Ok(held.isa::<MetaType>(ctx).then_some(ty))
    }

    fn try_replace_origin(
        &self,
        _walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        Ok((!self.whole).then_some(origin))
    }
}
