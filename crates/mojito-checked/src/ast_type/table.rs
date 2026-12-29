//! A type, a parameter list, and a list of `where` clauses as a declaration
//! table holds them, the type as an annotation resolves to it too.
//!
//! A parameter list and a clause are the dialects' nodes alone. A type is its
//! handle beside the `Ty` it was imported from, until the last reader of that
//! asks the handle: one still on it says so with [`TableType::ty`], and there
//! is no `Deref` that would hide one.

use std::cell::Ref;
use std::ops::Deref;

use mojito_dialect::call_contract::declared_binders;
use mojito_dialect::kgen::declared_params::{DeclaredParam, DeclaredParams};
use mojito_dialect::kgen::func::import_generator;
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::param_list::ParamList;
use mojito_dialect::kgen::pog::ConstraintKey;
use mojito_dialect::kgen::types::{GeneratorType, NoneType};
use mojito_dialect::types::import_type;
use mojito_types::types::{ParamDecl, Ty};
use pliron::context::Context;
use pliron::printable::Printable;
use pliron::r#type::TypeHandle;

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
/// (`StructForm::params`). A list is built as one ([`ParamList`]), and
/// [`DeclaredParams`] reads its parameters.
///
/// Two are equal when they are one node. In a package's records it is its entry
/// in the dialects' section, as [`AstType`] encodes.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct TableParams(AstType);

impl TableParams {
    /// The list of `decls` in `ctx`.
    ///
    /// # Errors
    ///
    /// A list no generator declares, one of a type no dialect has among them,
    /// naming its parameters.
    pub fn new(ctx: &Context, decls: &[ParamDecl]) -> Result<Self, String> {
        let handle = import_generator(ctx, decls, NoneType::get(ctx).into()).map_err(|error| {
            let names: Vec<&str> = decls.iter().map(ParamDecl::name).collect();
            format!(
                "no generator declares `[{}]`: {}",
                names.join(", "),
                error.disp(ctx)
            )
        })?;
        Ok(Self(AstType(handle)))
    }

    /// The list of no parameters.
    #[must_use]
    pub fn empty(ctx: &Context) -> Self {
        Self::of(ctx, ParamList::new(ctx))
    }

    /// The built `list`.
    #[must_use]
    pub fn of(ctx: &Context, list: ParamList) -> Self {
        Self(AstType(list.finish(ctx)))
    }

    /// The parameters the function type `callee` declares, over nothing; none
    /// for one that is not generic.
    #[must_use]
    pub fn of_callee(ctx: &Context, callee: AstType) -> Self {
        (callee.generic_func(ctx)).map_or_else(
            || Self::empty(ctx),
            |generic| Self(AstType(declared_binders(ctx, &generic))),
        )
    }

    /// The parameters a checked fact records as `list` ([`Self::recorded`]).
    #[must_use]
    pub fn of_recorded(ctx: &Context, list: Option<AstType>) -> Self {
        list.map_or_else(|| Self::empty(ctx), Self)
    }

    /// The list a lowered declaration holds as `list`
    /// ([`mojito_dialect::declaration::FunctionTypes::param_list`]).
    #[must_use]
    pub const fn of_declared(list: TypeHandle) -> Self {
        Self(AstType(list))
    }

    /// The list as the dialects hold it, a [`GeneratorType`].
    #[must_use]
    pub const fn handle(&self) -> AstType {
        self.0
    }

    /// The generator [`Self::handle`] is, whose parameters
    /// [`DeclaredParams`] reads.
    ///
    /// # Panics
    ///
    /// Never: the handle is made a generator.
    #[must_use]
    pub fn generator<'c>(&self, ctx: &'c Context) -> Ref<'c, GeneratorType> {
        self.0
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
    pub fn recorded(&self, ctx: &Context) -> Option<AstType> {
        (!self.is_empty(ctx)).then_some(self.0)
    }

    #[must_use]
    pub fn is_empty(&self, ctx: &Context) -> bool {
        self.len(ctx) == 0
    }

    #[must_use]
    pub fn len(&self, ctx: &Context) -> usize {
        self.generator(ctx).decls.len()
    }

    /// Whether a call binds a parameter of the list by position
    /// ([`DeclaredParam::is_argument`]).
    #[must_use]
    pub fn takes_arguments(&self, ctx: &Context) -> bool {
        let params = self.generator(ctx);
        (DeclaredParams::new(ctx, &params).params().iter()).any(DeclaredParam::is_argument)
    }

    /// How many parameters of the list a call binds by position
    /// ([`DeclaredParam::is_argument`]).
    #[must_use]
    pub fn argument_count(&self, ctx: &Context) -> usize {
        let params = self.generator(ctx);
        DeclaredParams::new(ctx, &params).arguments_params().count()
    }

    /// Whether the list declares an origin, or a set of them.
    #[must_use]
    pub fn declares_origins(&self, ctx: &Context) -> bool {
        let params = self.generator(ctx);
        (DeclaredParams::new(ctx, &params).params().iter()).any(DeclaredParam::is_origin)
    }
}

impl PartialEq for TableParams {
    fn eq(&self, other: &Self) -> bool {
        self.0.0 == other.0.0
    }
}

/// A compile-time value a declaration (a struct's member, an alias's body) or
/// a checked fact holds, a node of the check's context.
///
/// In a package's records it is its entry in the dialects' section. Two are
/// equal when they are the same node, which one parameter spelled two ways is
/// not ([`mojito_dialect::kgen::param::order::same`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TableParam(#[serde(with = "mojito_dialect::bytecode::recorded")] ParamKey);

impl TableParam {
    /// The value itself.
    #[must_use]
    pub const fn key(self) -> ParamKey {
        self.0
    }
}

impl From<ParamKey> for TableParam {
    fn from(value: ParamKey) -> Self {
        Self(value)
    }
}

/// The `where` clauses of a declaration, nodes of the check's context.
///
/// In a package's records each is its entry in the dialects' section. Two lists
/// are equal when their clauses are the same nodes.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TableClauses(#[serde(with = "mojito_dialect::bytecode::recorded")] Vec<ConstraintKey>);

impl TableClauses {
    /// Add `clause` after the others.
    pub fn push(&mut self, clause: ConstraintKey) {
        self.0.push(clause);
    }
}

impl Deref for TableClauses {
    type Target = [ConstraintKey];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl From<Vec<ConstraintKey>> for TableClauses {
    fn from(clauses: Vec<ConstraintKey>) -> Self {
        Self(clauses)
    }
}

impl<'a> IntoIterator for &'a TableClauses {
    type Item = &'a ConstraintKey;
    type IntoIter = std::slice::Iter<'a, ConstraintKey>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl FromIterator<ConstraintKey> for TableClauses {
    fn from_iter<I: IntoIterator<Item = ConstraintKey>>(clauses: I) -> Self {
        Self(clauses.into_iter().collect())
    }
}

impl Extend<ConstraintKey> for TableClauses {
    fn extend<I: IntoIterator<Item = ConstraintKey>>(&mut self, clauses: I) {
        self.0.extend(clauses);
    }
}
