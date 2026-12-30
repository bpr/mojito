//! The parameter expressions over a struct value that are attribute classes of
//! their own, each under upstream's name for it (`LITAttrs.td`).
//!
//! Each is built and folded by its constructor in
//! [`struct_value`](crate::kgen::param::struct_value).

use std::collections::HashSet;
use std::fmt;

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, attr_interface_impl, format,
    pliron_attr,
};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use crate::display::{PrinterContext, print_struct_value};
use crate::kgen::attr_interfaces::{ParameterAttr, SubElementReplacer};
use crate::kgen::param::domain::spelled;
use crate::kgen::param::error::ParamError;
use crate::kgen::param::order::{Term, named_params, param, same_type, text};
use crate::kgen::param::{ParamKey, generator, struct_value};
use crate::kgen::types::StringType;
use crate::library_names::LITERAL_VALUE_MEMBER;
use crate::lit::types::StructType;
use crate::types::isa;

/// `#lit.struct`: a struct value by its fields, in declaration order.
///
/// `spelling` is the construction the value folded from, by which a diagnostic
/// shows it. It takes no part in the equality of parameters
/// ([`order::same`](crate::kgen::param::order::same)), while the attribute's
/// identity has it. Upstream keeps a construction in a `#kgen.sugar` around the
/// value.
#[pliron_attr(
    name = "lit.struct",
    format = "`<[` vec($fields, CharSpace(`,`)) `], ` $spelling `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct LITStructAttr {
    pub fields: Vec<PayloadField>,
    pub spelling: ParamKey,
    pub ty: TypeHandle,
}

impl Verify for LITStructAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if !isa::<StructType>(ctx, self.ty) {
            return input_err_noloc!(
                "a struct value has type `{}`, not a struct's",
                spelled(ctx, self.ty)
            );
        }
        let spelling = self.spelling.ty(ctx);
        if !same_type(ctx, spelling, self.ty) {
            return input_err_noloc!(
                "a struct value of type `{}` is spelled by a construction of type `{}`",
                spelled(ctx, self.ty),
                spelled(ctx, spelling)
            );
        }
        let mut names = HashSet::new();
        match (self.fields.iter()).find(|field| !names.insert(field.name.as_str())) {
            Some(field) => {
                input_err_noloc!("a struct value has the field `{}` twice", field.name)
            }
            None => Ok(()),
        }
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for LITStructAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for LITStructAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { ty, ..self.clone() })
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        (self.fields.iter())
            .map(|field| field.value)
            .chain(std::iter::once(self.spelling))
            .collect()
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        (self.operands(ctx).into_iter()).all(|part| generator::is_closed(ctx, part))
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let fields = (self.fields.iter())
            .map(|field| {
                Ok(PayloadField {
                    name: field.name.clone(),
                    value: walk.param(field.value)?,
                })
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let spelling = walk.param(self.spelling)?;
        Ok(if fields == self.fields && spelling == self.spelling {
            key
        } else {
            struct_value::struct_value(ctx, &fields, spelling)
        })
    }

    fn rank(&self, _: &Context) -> u8 {
        19
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        let fields = (self.fields.iter()).map(|field| (field.name.as_str(), field.value));
        vec![named_params(fields)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        key: ParamKey,
        parent: u8,
    ) -> fmt::Result {
        print_struct_value(f, printer, (key, self), parent)
    }
}

/// `#lit.struct.extract`: the field `field` of the struct value `struct_value`.
#[pliron_attr(
    name = "lit.struct_extract",
    format = "`<` $struct_value `, ` $field `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct StructExtractAttr {
    pub struct_value: ParamKey,
    pub field: String,
    pub ty: TypeHandle,
}

impl StructExtractAttr {
    /// The unfolded read of the field `field` of `struct_value`, of the type
    /// `ty`.
    pub fn unfolded(
        ctx: &Context,
        struct_value: ParamKey,
        field: &str,
        ty: TypeHandle,
    ) -> ParamKey {
        let field = field.to_string();
        ParamKey::new(
            ctx,
            Self {
                struct_value,
                field,
                ty,
            },
        )
    }
}

impl Verify for StructExtractAttr {
    /// An element of a list of field names is a `!kgen.string`, whose text is
    /// read as a `StringLiteral`'s `value` (R272).
    fn verify(&self, ctx: &Context) -> Result<()> {
        let ty = self.struct_value.ty(ctx);
        let text = isa::<StringType>(ctx, ty) && self.field == LITERAL_VALUE_MEMBER;
        if isa::<StructType>(ctx, ty) || text {
            return Ok(());
        }
        input_err_noloc!(
            "the field `{}` is read of a value of type `{}`, not a struct's",
            self.field,
            spelled(ctx, ty)
        )
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for StructExtractAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for StructExtractAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { ty, ..self.clone() })
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        vec![self.struct_value]
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        generator::is_closed(ctx, self.struct_value)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let (base, ty) = (walk.param(self.struct_value)?, walk.declared(self.ty)?);
        if (base, ty) == (self.struct_value, self.ty) {
            Ok(key)
        } else {
            struct_value::field(ctx, base, &self.field, ty)
        }
    }

    fn rank(&self, _: &Context) -> u8 {
        14
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![text(&self.field), param(self.struct_value)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        write!(f, "{}.{}", printer.source(self.struct_value), self.field)
    }
}

/// One field of a [`LITStructAttr`].
#[format("$name `: ` $value")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadField {
    pub name: String,
    pub value: ParamKey,
}
