//! Parameters declared under another identity, with every reference to one
//! moved.
//!
//! Upstream names a signature's own parameters by position
//! (`#kgen.param.index.ref`), so one it moves needs no renaming, and a
//! declaration's by name (`replaceIndexRefsWithNamedRefs` turns the first into
//! the second). Mojito's name their declaration and slot in both.

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::utils::table::HMap;

use super::binder::signature_owner;
use super::error::ParamError;
use super::{ParamKey, PayloadBinder};
use crate::kgen::param::attrs::ParamDeclRefAttr;
use crate::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing, ScopedBinder};
use crate::kgen::pog::{CallableDefaultKey, ConstraintKey};
use crate::kgen::types::{GeneratorType, ParamType, ParamTypeBody, TypeType};
use crate::lit::origin::{OriginKey, renamed_binder};
use crate::types::{PayloadTyArg, dyn_cast};

/// A parameter's identity: the declaration that owns it, and its slot there.
pub type Identity = (String, u64);

/// What a parameter is renamed to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Renamed {
    /// The parameter a declaration owns.
    Declared(Identity),
    /// The slot of the signature being renamed, which a signature inside it
    /// names a depth further out.
    Slot(u64),
}

/// The new identities of some parameters, each keyed by its old one.
///
/// A reference keeps its spelling, unless [`Self::spelled_by_slot`].
#[derive(Default)]
pub struct Renaming {
    renamed: HMap<Identity, Renamed>,
    by_slot: bool,
}

impl Renaming {
    pub fn new(renamed: impl IntoIterator<Item = (Identity, Renamed)>) -> Self {
        Self {
            renamed: renamed.into_iter().collect(),
            by_slot: false,
        }
    }

    /// The same, a reference spelled by the slot it names (`$0`).
    #[must_use]
    pub const fn spelled_by_slot(mut self) -> Self {
        self.by_slot = true;
        self
    }

    /// `signature` with the references of its inputs, its body, and its list
    /// renamed. What it declares keeps the identity it had.
    pub fn signature(
        &self,
        ctx: &Context,
        signature: &GeneratorType,
    ) -> Result<GeneratorType, ParamError> {
        Replacing::new(ctx, self).signature(signature)
    }

    /// `ty` with its references renamed.
    pub fn ty(&self, ctx: &Context, ty: TypeHandle) -> Result<TypeHandle, ParamError> {
        Replacing::new(ctx, self).ty(ty)
    }

    /// `argument` with its references renamed.
    pub fn argument(
        &self,
        ctx: &Context,
        argument: &PayloadTyArg,
    ) -> Result<PayloadTyArg, ParamError> {
        Replacing::new(ctx, self).ty_arg(argument)
    }

    /// `clause` with its references renamed.
    pub fn constraint(
        &self,
        ctx: &Context,
        clause: ConstraintKey,
    ) -> Result<ConstraintKey, ParamError> {
        Replacing::new(ctx, self).constraint(clause)
    }

    /// `default` with its references renamed.
    pub fn callable_default(
        &self,
        ctx: &Context,
        default: CallableDefaultKey,
    ) -> Result<CallableDefaultKey, ParamError> {
        Replacing::new(ctx, self).callable_default(default)
    }

    fn binder(&self, walk: &Replacing<'_, Self>, binder: &PayloadBinder) -> Option<PayloadBinder> {
        let named = walk.outside(binder)?;
        let (owner, slot) = match self.renamed.get(&(named.owner, named.slot))? {
            Renamed::Declared((owner, slot)) => (owner.clone(), *slot),
            Renamed::Slot(slot) => (signature_owner(walk.signatures()).into_owned(), *slot),
        };
        let name = if self.by_slot {
            positional_name(slot)
        } else {
            named.name
        };
        Some(PayloadBinder { owner, slot, name })
    }
}

impl ParameterReplacer for Renaming {
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        let ctx = walk.context();
        let Some(binder) = key.decl_ref(ctx) else {
            return Ok(None);
        };
        self.binder(walk, binder)
            .map(|binder| {
                let ty = walk.declared(key.ty(ctx))?;
                Ok(ParamDeclRefAttr::get(ctx, binder, ty))
            })
            .transpose()
    }

    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        let Some(ParamTypeBody::Binder {
            binder,
            bounds,
            callable_bound,
            trait_param,
        }) = dyn_cast::<ParamType>(ctx, ty).map(|held| held.0.clone())
        else {
            return Ok(None);
        };
        let Some(renamed) = self.binder(walk, &binder) else {
            return Ok(None);
        };
        let body = ParamTypeBody::Binder {
            binder: renamed,
            bounds,
            callable_bound: callable_bound.map(|bound| walk.ty(bound)).transpose()?,
            trait_param: trait_param.map(|binder| self.binder(walk, &binder).unwrap_or(binder)),
        };
        Ok(Some(ParamType::get(ctx, body).into()))
    }

    fn try_replace_binder(
        &self,
        walk: &mut Replacing<'_, Self>,
        binder: &PayloadBinder,
    ) -> Replaced<ParamKey> {
        let ctx = walk.context();
        Ok(self.binder(walk, binder).map(|binder| {
            // The constraint reads the binder alone, whatever types it.
            let ty = TypeType::get(ctx).into();
            ParamDeclRefAttr::get(ctx, binder, ty)
        }))
    }

    fn try_replace_origin(
        &self,
        walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        let ctx = walk.context();
        renamed_binder(ctx, origin, |binder| self.binder(walk, binder))
            .map(|renamed| walk.root_type(renamed))
            .transpose()
    }

    fn binds(&self, ScopedBinder { owner, slot }: &ScopedBinder) -> bool {
        self.renamed.contains_key(&(owner.clone(), *slot))
    }
}

/// The spelling of the parameter at `position` that no declaration names.
pub fn positional_name(position: u64) -> String {
    format!("${position}")
}
