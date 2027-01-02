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
    CloneAttributeIntoContext, CloneIntoContext, StableHash, format, pliron_attr,
};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_ast::lang_items::LangItem;
use mojito_symbol::symbol::is_nominal_instance;

use crate::display::{Held, PrinterContext, print_origin, print_struct_value};
use crate::kgen::attr_interfaces::{ParameterAttr, SubElementReplacer};
use crate::kgen::param::aggregate::verify_constants;
use crate::kgen::param::domain::{is_string, literal_slot, spelled};
use crate::kgen::param::error::ParamError;
use crate::kgen::param::order::{
    Term, constants_term, form, literal_term, named_params, param, same_type, struct_term, text,
};
use crate::kgen::param::value::LiteralValue;
use crate::kgen::param::{ParamKey, generator, struct_value};
use crate::kgen::types::{ParamType, StringType};
use crate::library_names::LITERAL_VALUE_MEMBER;
use crate::lit::types::StructType;
use crate::mojito::string::StringAttr;
use crate::registration::register_attr_interfaces;
use crate::types::{dyn_cast, isa};

/// `#lit.struct`: a struct value by its fields, in declaration order.
///
/// It is a constant when it has no `spelling`, and then every field is one. An
/// `IntLiteral`, a `FloatLiteral`, and a `StringLiteral` are one of no field,
/// whose type holds the number or the text
/// ([`literal_of_type`](crate::kgen::param::value::literal_of_type)).
///
/// `spelling` is the construction an open value folded from, by which a
/// diagnostic shows it. It takes no part in the equality of parameters
/// ([`order::same`](crate::kgen::param::order::same)), while the attribute's
/// identity has it. Upstream keeps a construction in a `#kgen.sugar` around the
/// value.
#[pliron_attr(
    name = "lit.struct",
    format = "`<[` vec($fields, CharSpace(`,`)) `]` opt($spelling, label($spelling), delimiters(`, `, ``)) `> : ` $ty"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct LITStructAttr {
    pub fields: Vec<PayloadField>,
    pub spelling: Option<ParamKey>,
    pub ty: TypeHandle,
}

impl LITStructAttr {
    /// The constant struct of the type `ty` whose fields are the constants
    /// `fields`.
    pub fn constant(ctx: &Context, ty: TypeHandle, fields: Vec<PayloadField>) -> ParamKey {
        let spelling = None;
        ParamKey::new(
            ctx,
            Self {
                fields,
                spelling,
                ty,
            },
        )
    }

    /// The constant of the struct `symbol`, which its type names with no
    /// argument.
    pub fn named(ctx: &Context, symbol: &str, fields: Vec<PayloadField>) -> ParamKey {
        let ty = StructType::get(ctx, symbol.to_string(), Vec::new()).into();
        Self::constant(ctx, ty, fields)
    }

    /// The symbol of the struct.
    pub fn symbol(&self, ctx: &Context) -> Option<String> {
        dyn_cast::<StructType>(ctx, self.ty).map(|held| held.symbol.clone())
    }

    /// Whether the struct is `item`, or an instance of it.
    pub fn is(&self, ctx: &Context, item: LangItem) -> bool {
        self.symbol(ctx)
            .is_some_and(|symbol| is_nominal_instance(&symbol, item.linked()))
    }

    /// The value of the field `wanted`.
    pub fn field(&self, wanted: &str) -> Option<ParamKey> {
        (self.fields.iter())
            .find(|field| field.name == wanted)
            .map(|field| field.value)
    }

    /// Whether the constant is a literal of the library's, whose type holds what
    /// it is.
    pub fn is_literal(&self, ctx: &Context) -> bool {
        self.fields.is_empty() && literal_slot(ctx, self.ty).is_some()
    }

    /// The constant over `values` in place of its fields', at the type `ty`.
    #[must_use]
    pub fn over(&self, values: &[ParamKey], ty: TypeHandle) -> Self {
        let fields = (self.fields.iter())
            .zip(values)
            .map(|(field, value)| PayloadField {
                name: field.name.clone(),
                value: *value,
            })
            .collect();
        Self {
            fields,
            spelling: self.spelling,
            ty,
        }
    }
}

impl Verify for LITStructAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if !isa::<StructType>(ctx, self.ty) {
            return input_err_noloc!(
                "a struct value has type `{}`, not a struct's",
                spelled(ctx, self.ty)
            );
        }
        let values: Vec<_> = self.fields.iter().map(|field| field.value).collect();
        let Some(spelling) = self.spelling.map(|spelling| spelling.ty(ctx)) else {
            return verify_constants(ctx, "lit.struct", &values);
        };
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

impl TypedAttrInterface for LITStructAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

impl ParameterAttr for LITStructAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        // The text of a `StringLiteral` is its type's, which another string
        // type has not.
        if (isa::<StringType>(ctx, ty) || is_string(ctx, ty))
            && let Some(LiteralValue::String(text)) = self.key(ctx).as_literal(ctx)
        {
            return StringAttr::get(ctx, ty, text);
        }
        // Of a type the function reading it still has a parameter for, the
        // constant keeps its own.
        if self.spelling.is_none() && isa::<ParamType>(ctx, ty) {
            return self.key(ctx);
        }
        // A struct of one field read at the type of its storage, a `Tuple` at
        // its `!kgen.struct`, is that storage.
        if let [field] = self.fields.as_slice()
            && self.spelling.is_none()
            && !isa::<StructType>(ctx, ty)
        {
            return field.value.retyped(ctx, ty);
        }
        ParamKey::new(ctx, Self { ty, ..self.clone() })
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        let Some(spelling) = self.spelling else {
            return Vec::new();
        };
        (self.fields.iter())
            .map(|field| field.value)
            .chain(std::iter::once(spelling))
            .collect()
    }

    fn is_constant(&self, _: &Context) -> bool {
        self.spelling.is_none()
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
        let Some(spelling) = self.spelling else {
            let values: Vec<_> = self.fields.iter().map(|field| field.value).collect();
            let replaced = (values.iter())
                .map(|value| walk.param(*value))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            let ty = walk.declared(self.ty)?;
            return Ok(if replaced == values && ty == self.ty {
                key
            } else {
                ParamKey::new(ctx, self.over(&replaced, ty))
            });
        };
        let fields = (self.fields.iter())
            .map(|field| {
                Ok(PayloadField {
                    name: field.name.clone(),
                    value: walk.param(field.value)?,
                })
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let replaced = walk.param(spelling)?;
        Ok(if fields == self.fields && replaced == spelling {
            key
        } else {
            struct_value::struct_value(ctx, &fields, replaced)
        })
    }

    fn rank(&self, _: &Context) -> u8 {
        if self.spelling.is_some() { 19 } else { 0 }
    }

    fn terms(&self, ctx: &Context) -> Vec<Term> {
        if self.spelling.is_none() {
            let key = self.key(ctx);
            if let Some(literal) = key.as_literal(ctx) {
                return vec![literal_term(literal)];
            }
            // A `Tuple` is one value with its bare storage, which a frozen one is.
            return vec![match key.as_sequence(ctx) {
                Some(elements) => form(6, [constants_term(ctx, elements)]),
                None => struct_term(ctx, &self.symbol(ctx).unwrap_or_default(), &self.fields),
            }];
        }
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
        match (self.spelling, key.origin(printer.ctx)) {
            (Some(spelling), _) => print_struct_value(f, printer, (key, self, spelling), parent),
            (None, Some(origin)) => print_origin(f, printer, origin),
            (None, None) => write!(f, "{}", printer.source(Held(key))),
        }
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

impl TypedAttrInterface for StructExtractAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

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

register_attr_interfaces! {
    TypedAttrInterface => [LITStructAttr, StructExtractAttr],
    ParameterAttr => [LITStructAttr, StructExtractAttr],
}
