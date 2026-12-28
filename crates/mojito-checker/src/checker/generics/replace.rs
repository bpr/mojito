//! What a use puts in place of the parts of a declared type.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use crate::checker::*;
use mojito_checked::ast_type::{AstType, Seam};
use mojito_dialect::kgen::param::list::type_list;
use mojito_dialect::kgen::param::{ParamKey, PayloadNode};
use mojito_dialect::kgen::parameter_evaluator::{ParameterEvaluator, spread_list};
use mojito_dialect::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use mojito_dialect::kgen::types::{FuncType, GeneratorType, ParamType, ParamTypeBody};
use mojito_dialect::lit::origin::OriginKey;
use mojito_dialect::lit::types::MetaType;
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
    pub(in crate::checker) fn substitute_self(&self, ty: &Ty, replacement: &Ty) -> Ty {
        let seam = &self.seam;
        rewritten(seam, ty, |ty| {
            let subject = seam.handle(replacement)?.0;
            Replacing::new(seam.ctx(), &AbstractSelf(subject))
                .ty(ty.0)
                .map(AstType)
                .map_err(|error| error.to_string())
        })
    }
}

/// `ty` with each value parameter and pack `bindings` binds replaced in its
/// arguments and its slots. An origin argument stays as `ty` names it, and so
/// does a type parameter.
pub(super) fn substitute_values(seam: &Seam<'_>, ty: &Ty, bindings: &ParamBindings) -> Ty {
    if bindings.is_empty() {
        return ty.clone();
    }
    rewritten(seam, ty, |ty| {
        Replacing::new(seam.ctx(), &BoundValues { seam, bindings })
            .ty(ty.0)
            .map(AstType)
            .map_err(|error| error.to_string())
    })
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

/// The replacement of the value parameters `bindings` binds.
///
/// A part a binding does not fit (an operator over a value of another type)
/// stays as it is.
struct BoundValues<'a, 'c> {
    seam: &'a Seam<'c>,
    bindings: &'a ParamBindings,
}

impl BoundValues<'_, '_> {
    /// A type whose own signature declares parameters, or one a trait-valued
    /// parameter bounds, with every parameter in it replaced.
    fn whole(&self, ty: TypeHandle) -> Result<TypeHandle, String> {
        let held = self.seam.ty(AstType(ty))?;
        mojito_types::types::replace_parameters(&ParamContext::shared(), &held, self.bindings, 0)
            .map_or(Ok(ty), |replaced| {
                self.seam.handle(&replaced).map(|replaced| replaced.0)
            })
    }

    fn argument(&self, key: ParamKey) -> Result<ParamKey, String> {
        let argument = TyArg::Val(self.seam.param(key)?);
        let replaced = mojito_types::types::replace_argument_parameters(
            &ParamContext::shared(),
            &argument,
            self.bindings,
        );
        match replaced.map(|replaced| self.seam.argument(&replaced)) {
            Ok(Ok(PayloadTyArg::Val(replaced))) => Ok(replaced),
            Ok(Err(error)) => Err(error),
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
        self.argument(key)
            .map(Some)
            .map_err(ParamError::Unsupported)
    }

    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let (ctx, held) = (walk.context(), AstType(ty));
        let whole = match held.dyn_cast::<ParamType>(ctx).as_deref() {
            Some(ParamType(ParamTypeBody::Binder { trait_param, .. })) if trait_param.is_none() => {
                return Ok(Some(ty));
            }
            Some(ParamType(ParamTypeBody::SelfType)) => return Ok(Some(ty)),
            Some(ParamType(ParamTypeBody::Assoc { .. })) => false,
            Some(_) => true,
            None => held.isa::<FuncType>(ctx) || held.isa::<GeneratorType>(ctx),
        };
        if whole {
            return self.whole(ty).map(Some).map_err(ParamError::Unsupported);
        }
        Ok(held.isa::<MetaType>(ctx).then_some(ty))
    }

    fn try_replace_origin(
        &self,
        _walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        Ok(Some(origin))
    }
}
