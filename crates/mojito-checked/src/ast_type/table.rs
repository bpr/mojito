//! A type and a parameter list as a declaration table holds them, the type as
//! an annotation resolves to it too: the dialects' handle, beside the `Ty` or
//! the `ParamDecl`s it was imported from.
//!
//! Each keeps both until its last reader asks the handle. A reader still on the
//! other half says so with [`TableType::ty`] or [`TableParams::decls`]; there is
//! no `Deref` that would hide one.

use std::cell::Ref;

use mojito_dialect::kgen::declared_params::{DeclaredParam, DeclaredParams};
use mojito_dialect::kgen::func::import_generator;
use mojito_dialect::kgen::param_list::ParamList;
use mojito_dialect::kgen::types::{GeneratorType, NoneType};
use mojito_dialect::types::import_type;
use mojito_types::types::{ParamDecl, Ty};
use pliron::context::Context;
use pliron::printable::Printable;

use super::AstType;

/// A declaration table's or an annotation's type, a node of the check's
/// context.
///
/// Two are equal when their `Ty`s are. In a package's records the handle is
/// its entry in the dialects' section, as [`AstType`] encodes.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct TableType {
    handle: AstType,
    ty: Ty,
}

impl TableType {
    /// `ty` with its handle in `ctx`.
    ///
    /// # Errors
    ///
    /// A type no dialect has, the struct metatype of a trait among them, naming
    /// it.
    pub fn new(ctx: &Context, ty: Ty) -> Result<Self, String> {
        let handle = import_type(ctx, &ty)
            .map_err(|error| format!("no dialect type for `{ty}`: {}", error.disp(ctx)))?;
        Ok(Self {
            handle: AstType(handle),
            ty,
        })
    }

    /// `ty` with `handle`, the node it is ([`super::Seam::table`]).
    pub(super) const fn paired(handle: AstType, ty: Ty) -> Self {
        Self { handle, ty }
    }

    /// The type as the dialects hold it.
    #[must_use]
    pub const fn handle(&self) -> AstType {
        self.handle
    }

    /// The type as the check's rules over a `Ty` read it.
    #[must_use]
    pub const fn ty(&self) -> &Ty {
        &self.ty
    }

    /// The type as the check's rules over a `Ty` read it, alone.
    #[must_use]
    pub fn into_ty(self) -> Ty {
        self.ty
    }
}

impl PartialEq for TableType {
    fn eq(&self, other: &Self) -> bool {
        self.ty == other.ty
    }
}

/// A declaration's parameter list, a node of the check's context.
///
/// Upstream's list is part of the declaration's generator type. The handle is
/// that generator over nothing, as `lit.struct` holds its own
/// (`StructForm::params`). A list the check reads is built as one
/// ([`ParamList`]), and its `ParamDecl`s are read back from it
/// ([`super::Seam::params`]).
///
/// Two are equal when their `ParamDecl`s are, and it encodes as [`TableType`]
/// does.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct TableParams {
    handle: AstType,
    decls: Vec<ParamDecl>,
}

impl TableParams {
    /// `decls` with their handle in `ctx`.
    ///
    /// # Errors
    ///
    /// A list no generator declares, one of a type no dialect has among them,
    /// naming its parameters.
    pub fn new(ctx: &Context, decls: Vec<ParamDecl>) -> Result<Self, String> {
        let handle = import_generator(ctx, &decls, NoneType::get(ctx).into()).map_err(|error| {
            let names: Vec<&str> = decls.iter().map(ParamDecl::name).collect();
            format!(
                "no generator declares `[{}]`: {}",
                names.join(", "),
                error.disp(ctx)
            )
        })?;
        Ok(Self {
            handle: AstType(handle),
            decls,
        })
    }

    /// The list of no parameters.
    #[must_use]
    pub fn empty(ctx: &Context) -> Self {
        Self::paired(AstType(ParamList::new(ctx).finish(ctx)), Vec::new())
    }

    /// `decls` with `handle`, the list they are ([`super::Seam::params`]).
    pub(super) const fn paired(handle: AstType, decls: Vec<ParamDecl>) -> Self {
        Self { handle, decls }
    }

    /// The list as the dialects hold it, a [`GeneratorType`].
    #[must_use]
    pub const fn handle(&self) -> AstType {
        self.handle
    }

    /// The generator [`Self::handle`] is, whose parameters
    /// [`DeclaredParams`]
    /// reads.
    ///
    /// # Panics
    ///
    /// Never: the handle is made a generator.
    #[must_use]
    pub fn generator<'c>(&self, ctx: &'c Context) -> Ref<'c, GeneratorType> {
        self.handle
            .dyn_cast(ctx)
            .expect("a parameter list's handle is a generator")
    }

    /// The list open again, to be added to or edited.
    #[must_use]
    pub fn list(&self, ctx: &Context) -> ParamList {
        ParamList::of(&self.generator(ctx))
    }

    /// The list as a checked fact records it, absent for no parameters.
    #[must_use]
    pub fn recorded(&self) -> Option<AstType> {
        (!self.is_empty()).then_some(self.handle)
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.decls.is_empty()
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.decls.len()
    }

    /// Whether a call binds a parameter of the list by position
    /// ([`DeclaredParam::is_argument`]).
    #[must_use]
    pub fn takes_arguments(&self, ctx: &Context) -> bool {
        let params = self.generator(ctx);
        (DeclaredParams::new(ctx, &params).params().iter()).any(DeclaredParam::is_argument)
    }

    /// Whether the list declares an origin, or a set of them.
    #[must_use]
    pub fn declares_origins(&self, ctx: &Context) -> bool {
        let params = self.generator(ctx);
        (DeclaredParams::new(ctx, &params).params().iter()).any(DeclaredParam::is_origin)
    }

    /// The list as the check's rules over a `ParamDecl` read it.
    #[must_use]
    pub fn decls(&self) -> &[ParamDecl] {
        &self.decls
    }

    /// The list as the check's rules over a `ParamDecl` read it, alone.
    #[must_use]
    pub fn into_decls(self) -> Vec<ParamDecl> {
        self.decls
    }
}

impl PartialEq for TableParams {
    fn eq(&self, other: &Self) -> bool {
        self.decls == other.decls
    }
}
