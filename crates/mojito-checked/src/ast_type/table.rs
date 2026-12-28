//! A type as a declaration table holds it, and as an annotation resolves to
//! it: the dialects' handle, beside the `Ty` it was imported from.
//!
//! No rule makes a `Ty` of a handle, so it keeps both until its last
//! reader asks the handle. A reader still on the `Ty` says so with
//! [`TableType::ty`]; there is no `Deref` that would hide one.

use mojito_dialect::types::import_type;
use mojito_types::types::Ty;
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
    /// A type no dialect has, an overload set among them, naming it.
    pub fn new(ctx: &Context, ty: Ty) -> Result<Self, String> {
        let handle = import_type(ctx, &ty)
            .map_err(|error| format!("no dialect type for `{ty}`: {}", error.disp(ctx)))?;
        Ok(Self {
            handle: AstType(handle),
            ty,
        })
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
