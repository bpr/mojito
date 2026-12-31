//! The string attribute with a type.

use std::fmt;

use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use crate::kgen::param::ParamKey;
use crate::kgen::param::domain::{LiteralKind, is_string, literal_slot, spelled};
use crate::kgen::param::leaf::{LeafConstant, leaf_constants};
use crate::kgen::param::order::{Term, form, text};
use crate::kgen::param::value::literal_of_type;
use crate::kgen::types::StringType;
use crate::types::isa;

/// `mojito.string<"text" : type>`: MLIR's builtin `StringAttr` with its type,
/// which Pliron's has none of.
///
/// Upstream's constant string is one of type `!kgen.string`. One of type
/// `String` stands for the `#lit.struct` of a `String`'s fields.
#[pliron_attr(name = "mojito.string", format = "`<` $value ` : ` $ty `>`")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct StringAttr {
    pub value: String,
    pub ty: TypeHandle,
}

impl StringAttr {
    /// The constant `value` at the type `ty`: a literal's own value at a
    /// `StringLiteral`, and this class at any other.
    pub fn get(ctx: &Context, ty: TypeHandle, value: impl Into<String>) -> ParamKey {
        if let Some((LiteralKind::String, _)) = literal_slot(ctx, ty)
            && let Some(literal) = literal_of_type(ctx, ty)
        {
            return literal;
        }
        let value = value.into();
        ParamKey::new(ctx, Self { value, ty })
    }
}

impl Verify for StringAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if isa::<StringType>(ctx, self.ty) || is_string(ctx, self.ty) {
            return Ok(());
        }
        input_err_noloc!("a string has type `{}`", spelled(ctx, self.ty))
    }
}

impl LeafConstant for StringAttr {
    fn constant_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }

    fn at_type(&self, ctx: &Context, _: ParamKey, ty: TypeHandle) -> ParamKey {
        Self::get(ctx, ty, self.value.clone())
    }

    fn term(&self, ctx: &Context) -> Term {
        let owned = !isa::<StringType>(ctx, self.ty);
        form(if owned { 5 } else { 18 }, [text(&self.value)])
    }

    fn spell(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.value)
    }
}

leaf_constants! {
    StringAttr,
}
