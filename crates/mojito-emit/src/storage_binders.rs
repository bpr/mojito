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

use std::collections::HashMap;

use mojito_dialect::attr_type_replacer::Replacement;
use mojito_dialect::value::{CallParamArg, Const};
use mojito_types::param_expr::{
    ParamBindings, ParamContext, ParamError, ParamExpr, ParamId, ParamRef,
};
use mojito_types::types::{
    FieldIndex, GenericConstraint, ParamDecl, Ty, TyArg, VariantIndex, names_binder,
    own_parameter_bindings, replace_argument_parameters, replace_constraint_parameters,
    replace_parameters, replace_value_parameters,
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
            context: ParamContext::detached(),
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

    pub fn move_ty_arg(&self, arg: &mut TyArg) {
        *arg = match arg {
            TyArg::Ty(ty) => TyArg::Ty(self.moved(ty)),
            _ => replace_argument_parameters(&self.context, arg, &self.bindings)
                .unwrap_or_else(|_| arg.clone()),
        };
    }

    pub fn move_param_arg(&self, arg: &mut CallParamArg) {
        if let Some(expr) = &mut arg.expr {
            *expr = self.moved_expr(expr);
        }
    }

    pub fn move_constant(&self, constant: &mut Const) {
        match constant {
            Const::Param(expr) => *expr = self.moved_expr(expr),
            Const::Value(value) => {
                if let Ok(moved) = replace_value_parameters(&self.context, value, &self.bindings) {
                    *value = moved;
                }
            }
            _ => {}
        }
    }

    pub fn move_variant_index(&self, index: &mut VariantIndex) {
        let Ok(()) = index
            .try_map_expr(|expr| Ok::<_, std::convert::Infallible>(self.moved_expr(expr)))
            .map(|moved| *index = moved);
    }

    pub fn move_field_index(&self, index: &mut FieldIndex) {
        let Ok(()) = index
            .try_map_expr(|expr| Ok::<_, std::convert::Infallible>(self.moved_expr(expr)))
            .map(|moved| *index = moved);
    }

    pub fn move_param_ref(&self, param: &mut ParamRef) {
        if let Some(own) = self.owned.get(&param.id) {
            *param = own.binder();
        }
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

/// The move of a storage's enclosing binders, which leaves no site open.
impl Replacement for StorageBinders {
    const REPLACES_CONTRACTS: bool = true;

    fn ty(&self, ty: &Ty) -> Result<Ty, ParamError> {
        Ok(self.moved(ty))
    }

    fn constant(&self, constant: &mut Const) -> Result<(), ParamError> {
        self.move_constant(constant);
        Ok(())
    }

    fn variant_index(&self, index: &mut VariantIndex) -> Result<(), ParamError> {
        self.move_variant_index(index);
        Ok(())
    }

    fn field_index(&self, index: &mut FieldIndex) -> Result<(), ParamError> {
        self.move_field_index(index);
        Ok(())
    }

    fn binder(&self, binder: &mut ParamRef) -> Result<(), ParamError> {
        self.move_param_ref(binder);
        Ok(())
    }

    fn ty_arg(&self, arg: &mut TyArg) -> Result<(), ParamError> {
        self.move_ty_arg(arg);
        Ok(())
    }

    fn param_arg(&self, arg: &mut CallParamArg) -> Result<(), ParamError> {
        self.move_param_arg(arg);
        Ok(())
    }

    fn param_decls(&self, decls: &mut [ParamDecl]) {
        self.move_decls(decls);
    }
}
