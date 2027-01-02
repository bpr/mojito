//! The constants that are a function: upstream's `#kgen.func.symbol`, a function by
//! its name, and `#kgen.gen`, a generator over a parameter expression.

use std::fmt;

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use super::ParamKey;
use super::domain::{is_function, spellable_type, spelled};
use super::error::ParamError;
use super::generator::{body_of, generator_type};
use super::order::{Term, decls_term, form, param, symbol_parts, ty as type_term};
use crate::display::{PrinterContext, write_brackets, write_declarations};
use crate::kgen::attr_interfaces::{ParameterAttr, SubElementReplacer};
use crate::kgen::pog::{DeclExtra, PogList};
use crate::kgen::types::{GeneratorType, TypeType};
use crate::lit::types::TraitType;
use crate::registration::register_attr_interfaces;
use crate::types::PayloadTyArg;

/// `#kgen.func_symbol`: a function's symbol and the compile-time arguments its
/// bracket bound, a constant of the function's type at them.
///
/// The symbol is Mojito's string (the note's §Gaps, "Symbol names"). A
/// `kgen.call` holds one for its callee, whose arguments are the call's
/// `instantiated_args` and whose type is the callee's declared signature, where
/// upstream's is the signature its arguments instantiate.
#[pliron_attr(
    name = "kgen.func_symbol",
    format = "`<` $symbol `, [` vec($arguments, CharSpace(`,`)) `]> : ` $signature"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct FuncSymbolAttr {
    pub symbol: String,
    pub arguments: Vec<PayloadTyArg>,
    pub signature: TypeHandle,
}

impl FuncSymbolAttr {
    /// The function `symbol` at `arguments`, of the type `signature`.
    pub fn get(
        ctx: &Context,
        symbol: impl Into<String>,
        arguments: Vec<PayloadTyArg>,
        signature: TypeHandle,
    ) -> ParamKey {
        let symbol = symbol.into();
        ParamKey::new(
            ctx,
            Self {
                symbol,
                arguments,
                signature,
            },
        )
    }
}

impl Verify for FuncSymbolAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if is_function(ctx, self.signature) {
            return Ok(());
        }
        input_err_noloc!(
            "the function `{}` has type `{}`, not a function's",
            self.symbol,
            spelled(ctx, self.signature)
        )
    }
}

impl TypedAttrInterface for FuncSymbolAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.signature
    }
}

impl ParameterAttr for FuncSymbolAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        ParamKey::new(
            ctx,
            Self {
                signature: ty,
                ..self.clone()
            },
        )
    }

    fn is_constant(&self, _: &Context) -> bool {
        true
    }

    fn is_closed(&self, _: &Context) -> bool {
        true
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let (symbol, arguments) = walk.symbol(&self.symbol, &self.arguments)?;
        let signature = walk.declared(self.signature)?;
        let replaced = Self {
            symbol,
            arguments,
            signature,
        };
        Ok(if replaced == *self {
            key
        } else {
            ParamKey::new(ctx, replaced)
        })
    }

    fn rank(&self, _: &Context) -> u8 {
        0
    }

    fn terms(&self, ctx: &Context) -> Vec<Term> {
        vec![form(25, symbol_parts(ctx, &self.symbol, &self.arguments))]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        f.write_str(&self.symbol)?;
        write_brackets(
            f,
            (self.arguments.iter()).map(|argument| printer.source(argument)),
        )
    }
}

/// `#kgen.gen`: a generator over the parameters `decls` declares, of the types
/// `input_param_types`, whose body is the parameter expression `body`.
///
/// Its type is computed, as upstream's is, over the type of the body. The body
/// names the parameters by the binders `decls` keeps, where upstream's names them
/// by index, so the type owns them by position ([`generator_type`]) and the value
/// as they were declared.
#[pliron_attr(
    name = "kgen.gen",
    format = "`<` $body `, [` vec($input_param_types, CharSpace(`,`)) `], ` $metadata `, [` vec($decls, CharSpace(`,`)) `]>`"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct GeneratorAttr {
    pub body: ParamKey,
    pub input_param_types: Vec<TypeHandle>,
    pub metadata: PogList,
    pub decls: Vec<DeclExtra>,
}

impl GeneratorAttr {
    /// The generator over the parameters `list` declares whose body is `body`.
    pub fn get(ctx: &Context, list: &GeneratorType, body: ParamKey) -> ParamKey {
        ParamKey::new(
            ctx,
            Self {
                body,
                input_param_types: list.inputs.clone(),
                metadata: list.params.clone(),
                decls: list.decls.clone(),
            },
        )
    }

    /// The generator's signature over the parameters as they were declared. It
    /// yields its body's type, a type-valued body's `AnyType`.
    ///
    /// # Errors
    ///
    /// A body whose type is a function type with a slot of a signature around it.
    pub fn signature(&self, ctx: &Context) -> std::result::Result<GeneratorType, ParamError> {
        let yielded = spellable_type(ctx, self.body.ty(ctx))
            .unwrap_or_else(|| TraitType::get(ctx, vec!["AnyType".to_string()]).into());
        Ok(GeneratorType {
            inputs: self.input_param_types.clone(),
            body: body_of(ctx, yielded)?,
            params: self.metadata.clone(),
            decls: self.decls.clone(),
        })
    }
}

impl Verify for GeneratorAttr {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let (inputs, pogs) = (self.input_param_types.len(), self.metadata.pogs.len());
        if inputs != self.decls.len() || inputs != pogs {
            return input_err_noloc!(
                "a generator of {inputs} parameters has {pogs} names and {} declarations",
                self.decls.len()
            );
        }
        match self.signature(ctx) {
            Ok(_) => Ok(()),
            Err(error) => input_err_noloc!("{error}"),
        }
    }
}

impl TypedAttrInterface for GeneratorAttr {
    fn get_type(&self, ctx: &Context) -> TypeHandle {
        let signature = self
            .signature(ctx)
            .expect("the verifier refuses a generator with no type");
        generator_type(ctx, signature)
    }
}

impl ParameterAttr for GeneratorAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    /// The type is the one its body and its parameters give.
    fn retyped(&self, ctx: &Context, _: TypeHandle) -> ParamKey {
        self.key(ctx)
    }

    fn is_constant(&self, _: &Context) -> bool {
        true
    }

    fn is_closed(&self, _: &Context) -> bool {
        true
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> std::result::Result<ParamKey, ParamError> {
        let list = GeneratorType {
            inputs: self.input_param_types.clone(),
            body: TypeType::get(ctx).into(),
            params: self.metadata.clone(),
            decls: self.decls.clone(),
        };
        let (signature, body) = walk.generator(&list, self.body)?;
        Ok(if signature == list && body == self.body {
            key
        } else {
            Self::get(ctx, &signature, body)
        })
    }

    fn rank(&self, _: &Context) -> u8 {
        0
    }

    fn terms(&self, ctx: &Context) -> Vec<Term> {
        let list = GeneratorType {
            inputs: self.input_param_types.clone(),
            body: self.body.ty(ctx),
            params: self.metadata.clone(),
            decls: self.decls.clone(),
        };
        let held = decls_term(ctx, &list);
        vec![form(24, [param(self.body), held, type_term(list.body)])]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        f.write_str("__gen")?;
        if let Ok(signature) = self.signature(printer.ctx) {
            write_declarations(f, printer, &signature)?;
        }
        write!(f, " {}", printer.source(self.body))
    }
}

register_attr_interfaces! {
    TypedAttrInterface => [FuncSymbolAttr, GeneratorAttr],
    ParameterAttr => [FuncSymbolAttr, GeneratorAttr],
}
