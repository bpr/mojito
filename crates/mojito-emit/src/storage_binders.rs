//! The move of a closure storage's enclosing binders to its own.
//!
//! Upstream's `liftClosure` declares the parameters a closure names as its
//! storage struct's own, reusing their spellings, and once the body is
//! emitted replaces every use of the enclosing binders in what the storage
//! holds with the struct's, the captured origins' promoted to parameters of it
//! among them. [`StorageReplacement`] is that replacement: the
//! declaration pass applies it to what is declared under a storage
//! ([`crate::declare::nested`]), and the emitter to the ops it built there,
//! as the policy ([`Replacement`]) of the dialects' replacer.

use std::collections::HashMap;

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_dialect::attr_type_replacer::Replacement;
use mojito_dialect::kgen::param::binder::{ParamId, ParamRef};
use mojito_dialect::kgen::param::error::ParamError;
use mojito_dialect::kgen::param::generator::{declared_type, retaining, signature_of};
use mojito_dialect::kgen::param::type_value::type_shape;
use mojito_dialect::kgen::param::{ParamKey, PayloadBinder};
use mojito_dialect::kgen::param_list::ParamList;
use mojito_dialect::kgen::parameter_replacer::{
    ParameterReplacer, Replaced, Replacing, ScopedBinder,
};
use mojito_dialect::kgen::pog::{ArgDefaultKey, BodyConstraint, ConstraintKey, ConstraintOwner};
use mojito_dialect::kgen::types::{GeneratorType, ParamType, ParamTypeBody, TypeType};
use mojito_dialect::lit::origin::{binder_origin, named_parameter, naming};
use mojito_dialect::lit::types::{OriginMutSlot, OriginType};
use mojito_dialect::types::{PayloadTyArg, dyn_cast};

use crate::closure_analysis::ClosureStorage;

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
    /// The move of each parameter `enclosing` declares to the one at its
    /// position in `own`, the storage's own list. Both are lists as a
    /// declaration holds one
    /// ([`mojito_dialect::declaration::StructTypes::param_list`]).
    pub fn new(ctx: &Context, enclosing: TypeHandle, own: TypeHandle) -> Self {
        let (enclosing, own) = (ParamList::held(ctx, enclosing), ParamList::held(ctx, own));
        let mut replacement = Self {
            types: HashMap::new(),
            values: HashMap::new(),
            owned: HashMap::new(),
        };
        let params = own.params(ctx);
        let paired = enclosing.generator().decls.iter().zip(params.params());
        for (at, (moved, _)) in paired.enumerate() {
            let (owner, slot) = moved.id();
            let id = (owner.to_string(), slot);
            replacement.move_to(ctx, id, (&own, at));
        }
        replacement
    }

    /// The move of a body lifted into `storage`'s method, which holds
    /// `captures`: that of its enclosing binders ([`Self::new`]), and that of
    /// the provisional origin of each reference capture
    /// ([`provisional_origin`]) to the origin parameter its field refers
    /// through.
    pub fn lifting(ctx: &Context, storage: &ClosureStorage) -> Self {
        let mut replacement = Self::new(ctx, storage.param_list, storage.parameters);
        let own = ParamList::held(ctx, storage.parameters);
        let declared = &storage.declared;
        let leading = own.len() - declared.origin_arguments.len();
        for (capture, field) in declared.fields.iter().enumerate() {
            if let Some(reference) = &field.reference {
                let id = (captured_origins(&declared.name), capture as u64);
                replacement.move_to(ctx, id, (&own, leading + reference.position));
            }
        }
        replacement
    }

    /// Move the parameter `id` to the one `own` declares at `at`.
    fn move_to(&mut self, ctx: &Context, id: ScopedId, (own, at): (&ParamList, usize)) {
        let params = own.params(ctx);
        let Some(own_param) = params.params().get(at) else {
            return;
        };
        if let PayloadTyArg::Ty(ty) = own_param.own_argument(ctx) {
            self.types.insert(id.clone(), ty);
        }
        if own_param.is_value() || own_param.is_type_pack() {
            self.values.insert(id.clone(), own_param.read(ctx));
        }
        let declaration = OwnDeclaration {
            binder: PayloadBinder::from_ref(&own_param.reference()),
            generator: retaining(own.generator(), &[at]),
        };
        self.owned.insert(id, declaration);
    }

    /// `list`, the parameters a declaration under the storage declares, moved
    /// ([`Self::contract`]); itself when it does not close.
    pub fn list(&self, ctx: &Context, list: TypeHandle) -> TypeHandle {
        signature_of(ctx, list)
            .and_then(|declared| self.contract(ctx, &declared))
            .map_or(list, |moved| declared_type(ctx, moved))
    }

    /// The `where` clause `clause` of one, moved; itself when it does not
    /// close.
    pub fn constraint(&self, ctx: &Context, clause: ConstraintKey) -> ConstraintKey {
        self.walk(ctx).constraint(clause).unwrap_or(clause)
    }

    /// The parameter default `default` of one, moved; itself when it does not
    /// close.
    pub fn argument_default(&self, ctx: &Context, default: ArgDefaultKey) -> ArgDefaultKey {
        (self.walk(ctx).argument_default(default)).unwrap_or(default)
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
        let Some(binder) = named_parameter(ctx, key) else {
            return Ok(None);
        };
        if key.is_origin(ctx) {
            return Self::bound(walk, binder, &self.owned)
                .map(|own| {
                    Ok(naming(
                        ctx,
                        key,
                        own.binder.clone(),
                        walk.declared(key.ty(ctx))?,
                    ))
                })
                .transpose();
        }
        if let Some(value) = Self::bound(walk, binder, &self.values) {
            return Ok(Some(*value));
        }
        Self::bound(walk, binder, &self.types)
            .map(|ty| Ok(type_shape(ctx, *ty, walk.declared(key.ty(ctx))?)))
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
        (self.owned).contains_key(&(binder.owner.clone(), binder.slot))
    }
}

impl Replacement for StorageReplacement {
    fn ty(&self, ctx: &Context, ty: TypeHandle) -> std::result::Result<TypeHandle, ParamError> {
        Ok(self.walk(ctx).ty(ty).unwrap_or(ty))
    }

    fn param(&self, ctx: &Context, key: ParamKey) -> std::result::Result<ParamKey, ParamError> {
        Ok(self.walk(ctx).param(key).unwrap_or(key))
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
            let (owner, slot) = decl.id();
            let own = self.owned.get(&(owner.to_string(), slot));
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

/// The origin a reference capture's slot refers through until the storage
/// named `storage`, which declares it, is: the capture at `position`'s, a
/// parameter no declaration has ([`StorageReplacement::lifting`]).
pub fn provisional_origin(
    ctx: &Context,
    storage: &str,
    position: usize,
    mutability: OriginMutSlot,
) -> ParamKey {
    let binder = ParamRef {
        id: ParamId::new(&captured_origins(storage), position),
        name: format!("$captured{position}").into(),
    };
    binder_origin(ctx, &binder, OriginType::get(ctx, mutability).into())
}

/// The owner of the provisional origins of the storage named `storage`.
fn captured_origins(storage: &str) -> String {
    format!("{storage}$captured")
}

/// A parameter's owner and its slot there.
type ScopedId = (String, u64);

/// A parameter the storage declares: its binder, and its one declaration as
/// the input list of a generator.
struct OwnDeclaration {
    binder: PayloadBinder,
    generator: GeneratorType,
}
