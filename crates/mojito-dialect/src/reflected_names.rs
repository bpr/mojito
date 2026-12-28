//! The names reflection gives a closed type, spelled from its handle.
//!
//! These are upstream's `#kgen.get_type_name` and `#kgen.get_base_type_name`,
//! which its elaborator prints from the type attribute a query holds.
//!
//! [`unqualified_type_name`] is the one a diagnostic shows, which differs from
//! reflection's in what it leaves out.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_symbol::symbol::{demangle_specialization, specialization_template};
use mojito_types::types::{
    SimdDtype, is_nominal_instance, struct_template, unqualified_struct_name,
};

use crate::display::{PrinterContext, source, storage_closure_trait};
use crate::kgen::declared_params::type_arguments;
use crate::kgen::param::domain::{
    LiteralKind, dtype_value, is_struct, known_dtype, literal_slot, vector,
};
use crate::kgen::param::list::known_types;
use crate::kgen::param::value::{PayloadValue, import_value};
use crate::kgen::param::{ParamKey, PayloadNode, PayloadTypeName};
use crate::kgen::parameter_replacer::is_pack_value;
use crate::kgen::types::{NoneType, SimdDtypeSlot, SimdType, VariantType};
use crate::kgen::utils::positional_elements;
use crate::lit::types::StructType;
use crate::pop::memory::holds_reference;
use crate::types::{PayloadTyArg, dyn_cast, isa};

/// What answers for the module a struct of a linked name is declared in.
pub type ModuleOf<'a> = dyn Fn(&str) -> Option<String> + 'a;

/// The spelling `form` asks for of the closed type `ty`.
///
/// A name is qualified by its declaring module (`probe.Point`), except that
/// `SIMD`, `Bool`, `String`, and `List` spell bare unless the form qualifies
/// builtins. Each argument spells inside the brackets: a type in the same
/// form, a scalar `value : Type`, a `Bool` or a `DType` bare, and an origin
/// `{}`. A base name is the type's declared name alone.
pub fn reflected_type_name(
    ctx: &Context,
    ty: TypeHandle,
    form: &PayloadTypeName,
    module_of: &ModuleOf<'_>,
) -> String {
    match form {
        PayloadTypeName::Name { qualified_builtins } => TypeNameSpeller {
            ctx,
            qualified_builtins: *qualified_builtins,
            module_of,
        }
        .name(ty),
        PayloadTypeName::Base => base_name(ctx, ty),
        PayloadTypeName::Unqualified => UnqualifiedSpeller {
            printer: PrinterContext::new(ctx),
            whole_instance: true,
        }
        .name(ty),
    }
}

/// The unqualified name of `ty` as a diagnostic shows it: reflection's without
/// the values an elaborated instance's symbol bakes, and without the origins
/// but where `printer` names them.
///
/// `mojito_types::types::unqualified_type_name` is the check's copy, and a
/// change to one goes in both.
pub fn unqualified_type_name(printer: PrinterContext<'_>, ty: TypeHandle) -> String {
    UnqualifiedSpeller {
        printer,
        whole_instance: false,
    }
    .name(ty)
}

/// What a type is to its name.
enum Named {
    /// A vector's dtype and lane count.
    Simd(String, String),
    /// A type spelled as the declaration of a lang item, applied to nothing.
    Item(LangItem),
    Variant(Vec<TypeHandle>),
    /// The declared `Tuple` of these types.
    Tuple(Vec<TypeHandle>),
    Struct(String, Vec<PayloadTyArg>),
    /// Any other type, a pointer among them, which spells as source.
    Other,
}

impl Named {
    fn of(ctx: &Context, ty: TypeHandle) -> Self {
        if let Some(vector) = vector(ctx, ty) {
            let width = source(ctx, &vector.width).to_string();
            return Self::Simd(dtype_text(ctx, &vector), width);
        }
        match literal_slot(ctx, ty) {
            Some((LiteralKind::Int, _)) => return scalar(Dtype::Int),
            Some((LiteralKind::Float, _)) => return scalar(Dtype::Float64),
            Some((LiteralKind::String, _)) => return Self::Item(LangItem::StringLiteral),
            None => {}
        }
        for item in [LangItem::Bool, LangItem::Error] {
            if is_struct(ctx, ty, item) {
                return Self::Item(item);
            }
        }
        if isa::<VariantType>(ctx, ty) {
            return Self::Variant(positional_elements(ctx, ty).unwrap_or_default());
        }
        let Some(applied) = dyn_cast::<StructType>(ctx, ty).filter(|_| !holds_reference(ctx, ty))
        else {
            return Self::Other;
        };
        if is_nominal_instance(&applied.symbol, LangItem::Tuple.linked())
            && let Some(elements) = type_arguments(&applied.args)
        {
            return Self::Tuple(elements);
        }
        Self::Struct(applied.symbol.clone(), applied.args.clone())
    }
}

/// Upstream's `#kgen.get_type_name` printer over one form.
struct TypeNameSpeller<'a> {
    ctx: &'a Context,
    qualified_builtins: bool,
    module_of: &'a ModuleOf<'a>,
}

impl TypeNameSpeller<'_> {
    fn name(&self, ty: TypeHandle) -> String {
        match Named::of(self.ctx, ty) {
            Named::Simd(dtype, width) => self.simd(&dtype, &width),
            Named::Item(item) => self.item(item),
            Named::Variant(_) => self.applied(
                LangItem::Variant.module(),
                LangItem::Variant.name(),
                &unprintable_pack(),
            ),
            Named::Tuple(_) => {
                let module = (self.module_of)(LangItem::Tuple.linked()).unwrap_or_default();
                self.applied(&module, LangItem::Tuple.name(), &unprintable_pack())
            }
            Named::Struct(symbol, arguments) => self.structure(&symbol, &arguments),
            Named::Other => source(self.ctx, ty).to_string(),
        }
    }

    /// The struct `symbol` applied to `arguments`. The list its pack binds
    /// prints as upstream's printer shows a parameter list.
    fn structure(&self, symbol: &str, arguments: &[PayloadTyArg]) -> String {
        let (template, mut spelled) =
            baked_arguments(self.ctx, struct_template(symbol), |value| self.value(value));
        let list = pack_list(self.ctx, arguments);
        spelled.extend(
            arguments
                .iter()
                .enumerate()
                .map(|(index, argument)| match argument {
                    _ if Some(index) == list => UNPRINTABLE.to_string(),
                    PayloadTyArg::Ty(ty) => self.name(*ty),
                    PayloadTyArg::Val(key) => spelled_value(self.ctx, *key).map_or_else(
                        || source(self.ctx, *key).to_string(),
                        |value| self.value(&value),
                    ),
                    PayloadTyArg::Origin { .. } => "{}".to_string(),
                }),
        );
        self.applied(
            &(self.module_of)(template).unwrap_or_default(),
            declared_name(template),
            &spelled,
        )
    }

    /// A parameter value inside a type's brackets: a scalar `value : Type`, a
    /// `Bool` or a `DType` bare, a struct value its fields (`{3 :
    /// SIMD[DType.int, 1], True}`), and a one-field struct its field alone.
    fn value(&self, value: &PayloadValue) -> String {
        if let Some(dtype) = dtype_value(value) {
            return self.dtype(&SimdDtype::Known(dtype).to_string());
        }
        match value {
            PayloadValue::Bool(value) => bool_text(*value),
            PayloadValue::Int(value) => self.scalar(value, Dtype::Int),
            PayloadValue::IntLiteral(digits) => self.scalar(digits, Dtype::Int),
            PayloadValue::UInt(value) => self.scalar(value, Dtype::UInt),
            PayloadValue::Float(bits) => {
                self.scalar(&format!("{:?}", f64::from_bits(*bits)), Dtype::Float64)
            }
            PayloadValue::FloatLiteral(_) => self.scalar(&source(self.ctx, value), Dtype::Float64),
            PayloadValue::Simd { dtype, lanes } => {
                let shown = source(self.ctx, value).to_string();
                let elements = shown.split(" : ").next().unwrap_or(&shown);
                let elements = match lanes.as_slice() {
                    [_] => elements.trim_start_matches('[').trim_end_matches(']'),
                    _ => elements,
                };
                let dtype = SimdDtype::Known(dtype.0).to_string();
                format!("{elements} : {}", self.simd(&dtype, &lanes.len()))
            }
            PayloadValue::Type(ty) => self.name(*ty),
            PayloadValue::Struct { fields, .. } => match fields.as_slice() {
                [field] => self.value(&field.value),
                fields => {
                    let fields: Vec<_> = fields
                        .iter()
                        .map(|field| self.value(&field.value))
                        .collect();
                    format!("{{{}}}", fields.join(", "))
                }
            },
            other => source(self.ctx, other).to_string(),
        }
    }

    fn applied(&self, module: &str, base: &str, arguments: &[String]) -> String {
        bracketed(&self.qualify(module, base), arguments)
    }

    /// `base` qualified by `module`, a library builtin bare unless the form
    /// qualifies builtins.
    fn qualify(&self, module: &str, base: &str) -> String {
        let builtin = LangItem::find(module, base).is_some_and(|item| {
            matches!(
                item,
                LangItem::Simd | LangItem::Bool | LangItem::String | LangItem::List
            )
        });
        if builtin && !self.qualified_builtins || module.is_empty() {
            base.to_string()
        } else {
            format!("{module}.{base}")
        }
    }

    fn item(&self, item: LangItem) -> String {
        self.qualify(item.module(), item.name())
    }

    /// `value` as a constant of the width-one vector of `dtype`.
    fn scalar(&self, value: &dyn std::fmt::Display, dtype: Dtype) -> String {
        let dtype = SimdDtype::Known(dtype).to_string();
        format!("{value} : {}", self.simd(&dtype, &1))
    }

    fn simd(&self, dtype: &str, width: &dyn std::fmt::Display) -> String {
        format!(
            "{}[{}, {width}]",
            self.item(LangItem::Simd),
            self.dtype(dtype)
        )
    }

    fn dtype(&self, dtype: &str) -> String {
        if self.qualified_builtins {
            format!("{}.{dtype}", LangItem::DType.module())
        } else {
            dtype.to_string()
        }
    }
}

/// How upstream's printer shows a parameter list.
const UNPRINTABLE: &str = "<unprintable>";

/// A pack's arguments: its list, and its visible parameter.
fn unprintable_pack() -> Vec<String> {
    vec![UNPRINTABLE.to_string(), "{}".to_string()]
}

/// The declared name of the base type of `ty`, without module or parameters.
fn base_name(ctx: &Context, ty: TypeHandle) -> String {
    match Named::of(ctx, ty) {
        Named::Simd(..) => LangItem::Simd.name().to_string(),
        Named::Item(item) => item.name().to_string(),
        Named::Variant(_) => LangItem::Variant.name().to_string(),
        Named::Tuple(_) => LangItem::Tuple.name().to_string(),
        Named::Struct(symbol, _) => {
            let template = struct_template(&symbol);
            declared_name(specialization_template(template).unwrap_or(template)).to_string()
        }
        Named::Other => source(ctx, ty).to_string(),
    }
}

/// The printer of a name with its parameters, each struct unqualified by its
/// module.
#[derive(Clone, Copy)]
struct UnqualifiedSpeller<'a> {
    printer: PrinterContext<'a>,
    /// Whether an instance names its origins and the values its symbol bakes,
    /// as reflection does and a diagnostic does not.
    whole_instance: bool,
}

impl UnqualifiedSpeller<'_> {
    fn name(self, ty: TypeHandle) -> String {
        let ctx = self.printer.ctx;
        // A literal's value is part of what an origin mismatch shows.
        if self.printer.names_origins() && literal_slot(ctx, ty).is_some() {
            return self.printer.source(ty).to_string();
        }
        match Named::of(ctx, ty) {
            Named::Simd(dtype, width) => format!("{}[{dtype}, {width}]", LangItem::Simd.name()),
            Named::Item(item) => item.name().to_string(),
            Named::Variant(alternatives) => {
                format!(
                    "{}[{}]",
                    LangItem::Variant.name(),
                    self.names(&alternatives)
                )
            }
            Named::Tuple(elements) => {
                format!("{}[{}]", LangItem::Tuple.name(), self.names(&elements))
            }
            Named::Struct(..) if self.is_closure(ty) => self.printer.source(ty).to_string(),
            Named::Struct(symbol, arguments) => self.structure(&symbol, &arguments),
            Named::Other if isa::<NoneType>(ctx, ty) => "None".to_string(),
            Named::Other => self.printer.source(ty).to_string(),
        }
    }

    fn names(self, types: &[TypeHandle]) -> String {
        let names: Vec<_> = types.iter().map(|ty| self.name(*ty)).collect();
        names.join(", ")
    }

    /// Whether `ty` is a closure's storage, which shows as its closure trait.
    fn is_closure(self, ty: TypeHandle) -> bool {
        dyn_cast::<StructType>(self.printer.ctx, ty)
            .is_some_and(|applied| storage_closure_trait(self.printer, &applied).is_some())
    }

    /// The struct `symbol` applied to `arguments`. An elaborated instance
    /// keeps its arguments and spells its template's name. A printer that
    /// names origins shows them among the arguments, each value as source
    /// spells it.
    fn structure(self, symbol: &str, arguments: &[PayloadTyArg]) -> String {
        let ctx = self.printer.ctx;
        if self.printer.names_origins() {
            let shown = self.printer.displayed_arguments(symbol, arguments);
            let spelled: Vec<_> = shown
                .into_iter()
                .map(|argument| match argument {
                    PayloadTyArg::Ty(ty) => self.name(*ty),
                    PayloadTyArg::Val(key) => known_types(ctx, *key, None).map_or_else(
                        || self.printer.source(argument).to_string(),
                        |types| self.names(&types),
                    ),
                    PayloadTyArg::Origin { .. } => self.printer.source(argument).to_string(),
                })
                .collect();
            return bracketed(unqualified_struct_name(symbol), &spelled);
        }
        let (template, mut spelled) =
            baked_arguments(ctx, struct_template(symbol), |value| self.value(value));
        if !self.whole_instance {
            spelled.clear();
        }
        spelled.extend(arguments.iter().filter_map(|argument| {
            match argument {
                PayloadTyArg::Ty(ty) => Some(self.name(*ty)),
                // A bound type pack spells its element types.
                PayloadTyArg::Val(key) => Some(match known_types(ctx, *key, None) {
                    Some(types) => self.names(&types),
                    None => spelled_value(ctx, *key).map_or_else(
                        || self.printer.source(*key).to_string(),
                        |value| self.value(&value),
                    ),
                }),
                origin @ PayloadTyArg::Origin { .. } => self
                    .whole_instance
                    .then(|| self.printer.source(origin).to_string()),
            }
        }));
        bracketed(unqualified_struct_name(template), &spelled)
    }

    /// A value argument inside a name: a scalar `value : Type`, a `Bool` bare,
    /// and a type its own name.
    fn value(self, value: &PayloadValue) -> String {
        let scalar = |value: &dyn std::fmt::Display, dtype| {
            let dtype = SimdDtype::Known(dtype);
            format!("{value} : {}[{dtype}, 1]", LangItem::Simd.name())
        };
        match value {
            PayloadValue::Bool(value) => bool_text(*value),
            PayloadValue::Int(value) => scalar(value, Dtype::Int),
            PayloadValue::IntLiteral(digits) => scalar(digits, Dtype::Int),
            PayloadValue::UInt(value) => scalar(value, Dtype::UInt),
            PayloadValue::Float(bits) => {
                scalar(&format!("{:?}", f64::from_bits(*bits)), Dtype::Float64)
            }
            PayloadValue::FloatLiteral(_) => scalar(&self.printer.source(value), Dtype::Float64),
            PayloadValue::Type(ty) => self.name(*ty),
            other => self.printer.source(other).to_string(),
        }
    }
}

/// The template `symbol` specializes, itself if none, beside the values its
/// suffix bakes, each as `spell` spells it.
fn baked_arguments<'s>(
    ctx: &Context,
    symbol: &'s str,
    spell: impl Fn(&PayloadValue) -> String,
) -> (&'s str, Vec<String>) {
    let (template, baked) = demangle_specialization(symbol).unwrap_or((symbol, Vec::new()));
    let baked = baked
        .iter()
        .map(|value| {
            import_value(ctx, value).map_or_else(|_| value.to_string(), |value| spell(&value))
        })
        .collect();
    (template, baked)
}

/// The value a name spells the argument `key` by: the constant it is, or the
/// type of a type node.
fn spelled_value(ctx: &Context, key: ParamKey) -> Option<PayloadValue> {
    match &key.get(ctx).node {
        PayloadNode::Constant(value) => Some(value.clone()),
        PayloadNode::TypeShape(ty) => Some(PayloadValue::Type(*ty)),
        _ => None,
    }
}

/// The position among a struct's `arguments` of the list its pack binds, which
/// stands beside its visible parameter's value.
fn pack_list(ctx: &Context, arguments: &[PayloadTyArg]) -> Option<usize> {
    arguments
        .iter()
        .any(|argument| is_pack_value(ctx, argument))
        .then(|| {
            arguments
                .iter()
                .position(|argument| crate::display::is_list_argument(ctx, argument))
        })
        .flatten()
}

fn scalar(dtype: Dtype) -> Named {
    Named::Simd(SimdDtype::Known(dtype).to_string(), "1".to_string())
}

/// The dtype of a vector as source spells it.
fn dtype_text(ctx: &Context, vector: &SimdType) -> String {
    match &vector.dtype {
        SimdDtypeSlot::Expr(key) if known_dtype(ctx, vector).is_none() => {
            source(ctx, *key).to_string()
        }
        _ => known_dtype(ctx, vector).map_or_default(|dtype| SimdDtype::Known(dtype).to_string()),
    }
}

/// The name a struct's declaration spells, its linked name less any module
/// qualification.
fn declared_name(linked: &str) -> &str {
    linked
        .strip_prefix("__module$")
        .map_or(linked, |rest| rest.rsplit('$').next().unwrap_or(rest))
}

fn bracketed(name: &str, arguments: &[String]) -> String {
    if arguments.is_empty() {
        name.to_string()
    } else {
        format!("{name}[{}]", arguments.join(", "))
    }
}

fn bool_text(value: bool) -> String {
    (if value { "True" } else { "False" }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::import_type;
    use mojito_symbol::symbol::mangle;
    use mojito_types::ct::CtValue;
    use mojito_types::origin::Origin;
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::{OriginKind, Ty, TyArg, TyKind, tuple_type};

    /// A closed type of each kind is named in every form: with its module,
    /// with a builtin's too, by its base, and without modules.
    #[test]
    fn a_closed_type_is_named_in_every_form() {
        let mut ctx = Context::new();
        crate::register(&mut ctx).expect("registers");
        let module_of = |name: &str| (name != "List").then(|| "probe".to_string());
        let applied =
            |name: &str, arguments| Ty::new(TyKind::Struct(SymbolRef::new(name), arguments));
        let hasher =
            mangle("Hasher", &[CtValue::Int(3), CtValue::Bool(true)]).expect("a closed key");
        let point = vec![
            TyArg::Ty(Ty::int()),
            TyArg::value(CtValue::Int(3)),
            TyArg::value(CtValue::Bool(true)),
            TyArg::Origin(Origin::Static, OriginKind::Origin),
        ];
        for (ty, expected) in [
            (
                Ty::int(),
                [
                    "SIMD[DType.int, 1]",
                    "std.simd.SIMD[std.builtin.dtype.DType.int, 1]",
                    "SIMD",
                    "SIMD[DType.int, 1]",
                ],
            ),
            (
                Ty::bool(),
                ["Bool", "std.builtin.bool.Bool", "Bool", "Bool"],
            ),
            (Ty::none(), ["None", "None", "None", "None"]),
            (
                tuple_type(vec![Ty::int(), Ty::bool()]),
                [
                    "probe.Tuple[<unprintable>, {}]",
                    "probe.Tuple[<unprintable>, {}]",
                    "Tuple",
                    "Tuple[SIMD[DType.int, 1], Bool]",
                ],
            ),
            (
                TyKind::Variant(vec![Ty::int(), Ty::bool()]).into(),
                [
                    "std.utils.variant.Variant[<unprintable>, {}]",
                    "std.utils.variant.Variant[<unprintable>, {}]",
                    "Variant",
                    "Variant[SIMD[DType.int, 1], Bool]",
                ],
            ),
            (
                applied("List", vec![TyArg::Ty(Ty::bool())]),
                [
                    "List[Bool]",
                    "List[std.builtin.bool.Bool]",
                    "List",
                    "List[Bool]",
                ],
            ),
            (
                applied("__module$probe$Point", point),
                [
                    "probe.Point[SIMD[DType.int, 1], 3 : SIMD[DType.int, 1], True, {}]",
                    "probe.Point[std.simd.SIMD[std.builtin.dtype.DType.int, 1], \
                     3 : std.simd.SIMD[std.builtin.dtype.DType.int, 1], True, {}]",
                    "Point",
                    "Point[SIMD[DType.int, 1], 3 : SIMD[DType.int, 1], True, ImmStaticOrigin]",
                ],
            ),
            (
                applied(&hasher, Vec::new()),
                [
                    "probe.Hasher[3 : SIMD[DType.int, 1], True]",
                    "probe.Hasher[3 : std.simd.SIMD[std.builtin.dtype.DType.int, 1], True]",
                    "Hasher",
                    "Hasher[3 : SIMD[DType.int, 1], True]",
                ],
            ),
        ] {
            let handle = import_type(&ctx, &ty).expect("a type of the dialects");
            let name = |form| reflected_type_name(&ctx, handle, &form, &module_of);
            let names = [
                name(PayloadTypeName::Name {
                    qualified_builtins: false,
                }),
                name(PayloadTypeName::Name {
                    qualified_builtins: true,
                }),
                name(PayloadTypeName::Base),
                name(PayloadTypeName::Unqualified),
            ];
            assert_eq!(names, expected, "`{ty}`");
        }
    }
}
