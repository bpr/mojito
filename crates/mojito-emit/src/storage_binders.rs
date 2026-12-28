//! The move of a closure storage's enclosing binders to its own.
//!
//! Upstream's `liftClosure` declares the parameters a closure names as its
//! storage struct's own, reusing their spellings, and once the body is
//! emitted replaces every use of the enclosing binders in what the storage
//! holds with the struct's. [`StorageBinders`] is that replacement's rule
//! at each kind of site: the declaration pass applies it to what is
//! declared under a storage ([`crate::declare::nested`]), and the emitter
//! to the ops it built there, as the policy ([`Replacement`]) of the dialects'
//! replacer.

use mojito_checked::ast_type::Seam;
use std::collections::HashMap;

use pliron::context::Context;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::{input_err_noloc, input_error_noloc};

use mojito_dialect::attr_type_replacer::Replacement;
use mojito_dialect::kgen::func::import_generator;
use mojito_dialect::kgen::param::generator::signature_of;
use mojito_dialect::kgen::param::type_value::type_shape;
use mojito_dialect::kgen::param::value::PayloadValue;
use mojito_dialect::kgen::param::{ParamKey, PayloadBinder, PayloadNode, import_param};
use mojito_dialect::kgen::parameter_replacer::{
    ParameterReplacer, Replaced, Replacing, ScopedBinder,
};
use mojito_dialect::kgen::pog::{BodyConstraint, ConstraintOwner, DeclExtra};
use mojito_dialect::kgen::types::{GeneratorType, NoneType, ParamType, ParamTypeBody, TypeType};
use mojito_dialect::types::{PayloadTyArg, dyn_cast};
use mojito_types::param_expr::{ParamBindings, ParamContext, ParamError, ParamExpr, ParamId};
use mojito_types::types::{
    GenericConstraint, ParamDecl, Ty, TyArg, names_binder, own_parameter_bindings,
    replace_constraint_parameters, replace_parameters,
};

/// The replacement of each enclosing binder a storage declares by the
/// storage's own.
///
/// A site the replacement does not close keeps its spelling.
pub struct StorageBinders {
    context: ParamContext,
    bindings: ParamBindings,
    /// The storage's own declaration of each enclosing binder.
    owned: HashMap<ParamId, ParamDecl>,
}

impl StorageBinders {
    /// The move of each of `enclosing` to the declaration at its position
    /// in `own`, the storage's own parameters.
    pub fn new(enclosing: &[ParamDecl], own: &[ParamDecl]) -> Self {
        Self {
            context: ParamContext::shared(),
            bindings: own_parameter_bindings(enclosing, own),
            owned: enclosing
                .iter()
                .map(ParamDecl::id)
                .cloned()
                .zip(own.iter().cloned())
                .collect(),
        }
    }

    /// Retype each reference to one of `decls`, declared under the storage
    /// and typed by a binder it moves: a declaration keeps its identity,
    /// and its references take its type over the storage's binders.
    /// `decls` may hold their moved form already.
    pub fn retype<'d>(&mut self, decls: impl IntoIterator<Item = &'d ParamDecl>) {
        let retyped: Vec<ParamDecl> = decls
            .into_iter()
            .filter(|decl| !self.declares(decl.id()))
            .filter_map(|decl| {
                let mut moved = decl.clone();
                self.move_decls(std::slice::from_mut(&mut moved));
                self.types_by_own(&moved).then_some(moved)
            })
            .collect();
        for decl in retyped {
            match &decl.own_argument() {
                TyArg::Ty(ty) => self.bindings.bind_type(decl.id().clone(), ty.clone()),
                argument @ TyArg::Val(_) if let Some(reference) = argument.as_residual() => {
                    self.bindings.bind(decl.id().clone(), reference.clone());
                }
                TyArg::Val(_) | TyArg::Origin(..) => {}
            }
        }
    }

    pub fn moved(&self, ty: &Ty) -> Ty {
        replace_parameters(&self.context, ty, &self.bindings, 0).unwrap_or_else(|_| ty.clone())
    }

    pub fn moved_expr(&self, expr: &ParamExpr) -> ParamExpr {
        self.context
            .replace(expr, &self.bindings)
            .unwrap_or_else(|_| expr.clone())
    }

    pub fn move_constraint(&self, constraint: &mut GenericConstraint) {
        if let Ok(moved) = replace_constraint_parameters(&self.context, constraint, &self.bindings)
        {
            *constraint = moved;
        }
    }

    /// Move the references `decls` make, each keeping its identity but a
    /// copy of a binder the storage declares, which becomes the storage's.
    pub fn move_decls(&self, decls: &mut [ParamDecl]) {
        for decl in decls {
            if let Some(own) = self.owned.get(decl.id()) {
                decl.clone_from(own);
                continue;
            }
            match decl {
                ParamDecl::Type {
                    trait_param,
                    callable_bound,
                    default,
                    constraints,
                    ..
                } => {
                    for ty in callable_bound.iter_mut().chain(default.iter_mut()) {
                        *ty = self.moved(ty);
                    }
                    if let Some(binder) = trait_param
                        && let Some(own) = self.owned.get(&binder.id)
                    {
                        *binder = own.binder();
                    }
                    for constraint in constraints {
                        self.move_constraint(constraint);
                    }
                }
                ParamDecl::Value {
                    ty,
                    default,
                    constraints,
                    ..
                } => {
                    *ty = self.moved(ty);
                    if let Some(default) = default {
                        *default = self.moved_expr(default);
                    }
                    for constraint in constraints {
                        self.move_constraint(constraint);
                    }
                }
                ParamDecl::Origin { .. } => {}
            }
        }
    }

    /// The same move over the dialects' types.
    ///
    /// # Errors
    ///
    /// A type or a parameter that does not import.
    pub fn replacement(&self, ctx: &Context) -> Result<StorageReplacement> {
        StorageReplacement::new(ctx, self)
    }

    /// Whether the storage declares the binder `id`, by its enclosing
    /// declaration or as its own.
    fn declares(&self, id: &ParamId) -> bool {
        self.owned.contains_key(id) || self.owned.values().any(|own| own.id() == id)
    }

    /// Whether a reference to `decl` is typed by a binder of the storage's
    /// own.
    fn types_by_own(&self, decl: &ParamDecl) -> bool {
        let argument = decl.own_argument();
        self.owned.values().map(ParamDecl::binder).any(|own| {
            matches!(decl, ParamDecl::Type { trait_param: Some(binder), .. } if *binder == own)
                || match &argument {
                    TyArg::Ty(ty) => names_binder(ty, &own),
                    TyArg::Val(_) => argument.names_binder(&own),
                    TyArg::Origin(..) => false,
                }
        })
    }
}

/// The move of a storage's enclosing binders over the dialects' types: the
/// policy of the replacer, which leaves no site open.
///
/// A site the replacement does not close keeps its spelling.
pub struct StorageReplacement {
    /// The type each type binder moves to.
    types: HashMap<ScopedId, TypeHandle>,
    /// The parameter each value binder and each pack's list moves to.
    values: HashMap<ScopedId, ParamKey>,
    /// The storage's own declaration of each enclosing binder.
    owned: HashMap<ScopedId, OwnDeclaration>,
}

impl StorageReplacement {
    fn new(ctx: &Context, binders: &StorageBinders) -> Result<Self> {
        let seam = Seam::new(ctx);
        let types = binders.bindings.types().iter();
        let values = binders.bindings.values().iter();
        Ok(Self {
            types: types
                .map(|(id, ty)| Ok((scoped(id), seam.handle(ty)?.0)))
                .collect::<std::result::Result<_, String>>()
                .map_err(|message| input_error_noloc!("{message}"))?,
            values: values
                .map(|(id, value)| Ok((scoped(id), import_param(ctx, value)?.0)))
                .collect::<Result<_>>()?,
            owned: binders
                .owned
                .iter()
                .map(|(id, own)| {
                    let body = NoneType::get(ctx).into();
                    let generator = import_generator(ctx, std::slice::from_ref(own), body)?;
                    let Some(generator) = signature_of(ctx, generator) else {
                        return input_err_noloc!("a parameter list is a `!kgen.generator`");
                    };
                    let binder = PayloadBinder::from_ref(&own.binder());
                    Ok((scoped(id), OwnDeclaration { binder, generator }))
                })
                .collect::<Result<_>>()?,
        })
    }

    fn walk<'a>(&'a self, ctx: &'a Context) -> Replacing<'a, Self> {
        Replacing::new(ctx, self)
    }

    /// `held` of the parameter `binder` names, unless a signature around the
    /// part redeclares it.
    fn bound<'t, T>(
        walk: &Replacing<'_, Self>,
        binder: &PayloadBinder,
        held: &'t HashMap<ScopedId, T>,
    ) -> Option<&'t T> {
        let binder = walk.outside(binder)?;
        held.get(&(binder.owner, binder.slot))
    }
}

impl ParameterReplacer for StorageReplacement {
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        let ctx = walk.context();
        let payload = key.get(ctx);
        let PayloadNode::DeclRef(binder) = &payload.node else {
            return Ok(None);
        };
        if let Some(value) = Self::bound(walk, binder, &self.values) {
            return Ok(Some(*value));
        }
        Self::bound(walk, binder, &self.types)
            .map(|ty| Ok(type_shape(ctx, *ty, walk.declared(payload.ty)?)))
            .transpose()
    }

    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        Ok(match dyn_cast::<ParamType>(walk.context(), ty).as_deref() {
            Some(ParamType(ParamTypeBody::Binder { binder, .. })) => {
                Self::bound(walk, binder, &self.types).copied()
            }
            _ => None,
        })
    }

    fn try_replace_binder(
        &self,
        walk: &mut Replacing<'_, Self>,
        binder: &PayloadBinder,
    ) -> Replaced<ParamKey> {
        let ctx = walk.context();
        let value = Self::bound(walk, binder, &self.values).copied();
        Ok(value.or_else(|| {
            Self::bound(walk, binder, &self.types)
                .map(|ty| type_shape(ctx, *ty, TypeType::get(ctx).into()))
        }))
    }

    fn binds(&self, binder: &ScopedBinder) -> bool {
        match binder {
            ScopedBinder::Param { owner, slot } => {
                let id = (owner.clone(), *slot);
                self.types.contains_key(&id) || self.values.contains_key(&id)
            }
            ScopedBinder::Origin(_) => false,
        }
    }
}

impl Replacement for StorageReplacement {
    fn ty(&self, ctx: &Context, ty: TypeHandle) -> std::result::Result<TypeHandle, ParamError> {
        Ok(self.walk(ctx).ty(ty).unwrap_or(ty))
    }

    fn param(&self, ctx: &Context, key: ParamKey) -> std::result::Result<ParamKey, ParamError> {
        Ok(self.walk(ctx).param(key).unwrap_or(key))
    }

    fn value(
        &self,
        ctx: &Context,
        value: &PayloadValue,
    ) -> std::result::Result<PayloadValue, ParamError> {
        Ok(self
            .walk(ctx)
            .value(value)
            .unwrap_or_else(|_| value.clone()))
    }

    fn binder(&self, _: &Context, binder: &PayloadBinder) -> Option<PayloadBinder> {
        self.owned
            .get(&(binder.owner.clone(), binder.slot))
            .map(|own| own.binder.clone())
    }

    fn ty_arg(
        &self,
        ctx: &Context,
        argument: &PayloadTyArg,
    ) -> std::result::Result<PayloadTyArg, ParamError> {
        Ok(self
            .walk(ctx)
            .ty_arg(argument)
            .unwrap_or_else(|_| argument.clone()))
    }

    /// Each declaration keeps its identity but a copy of a binder the storage
    /// declares, which becomes the storage's.
    fn contract(&self, ctx: &Context, generator: &GeneratorType) -> Option<GeneratorType> {
        let mut moved = self.walk(ctx).signature(generator).ok()?;
        let mut constraints = Vec::new();
        for (index, decl) in generator.decls.iter().enumerate() {
            let at = ConstraintOwner::Decl(index as u64);
            let (DeclExtra::Type { owner, slot, .. }
            | DeclExtra::Value { owner, slot }
            | DeclExtra::Origin { owner, slot, .. }) = decl;
            let own = self.owned.get(&(owner.clone(), *slot));
            if let Some(OwnDeclaration { generator: own, .. }) = own {
                moved.inputs[index] = own.inputs[0];
                moved.decls[index] = own.decls[0].clone();
                moved.params.pogs[index] = own.params.pogs[0].clone();
                constraints.extend(
                    own.params
                        .body_constraints
                        .iter()
                        .map(|own| BodyConstraint {
                            decl: at,
                            ..own.clone()
                        }),
                );
            } else {
                let held = moved.params.body_constraints.iter();
                constraints.extend(held.filter(|held| held.decl == at).cloned());
            }
        }
        let rest = moved.params.body_constraints.into_iter();
        constraints.extend(rest.filter(|held| !matches!(held.decl, ConstraintOwner::Decl(_))));
        moved.params.body_constraints = constraints;
        Some(moved)
    }
}

/// A parameter's owner and its slot there.
type ScopedId = (String, u64);

/// A parameter the storage declares: its binder, and its one declaration as
/// the input list of a generator.
struct OwnDeclaration {
    binder: PayloadBinder,
    generator: GeneratorType,
}

fn scoped(id: &ParamId) -> ScopedId {
    (id.owner.to_string(), id.slot as u64)
}
