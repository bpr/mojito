//! The parameter expressions no upstream attribute class holds.
//!
//! [`ParamNodeAttr`] is every kind of expression that has no class of its own
//! yet, one [`PayloadNode`] variant each. The others are gaps:
//!
//! - [`HoleAttr`] is `#kgen.unknown` with an identity, which upstream's has
//!   none of.
//! - [`ParamListSatisfiesAttr`], [`ParamListContainsAttr`], and
//!   [`ParamListIndexOfAttr`] ask something of a list of types that upstream's
//!   library computes over it: `TypeList.any`, `all`, and `contains` reduce the
//!   list, and `_get_type_index` is a function.
//! - [`TypeIsTrivialAttr`] asks whether a lifecycle member of a type does
//!   nothing, which upstream reads as a witness of the member's trait.
//! - [`UnqualifiedTypeNameAttr`] is a type's name without its modules, which
//!   upstream's library cuts out of the text of `#kgen.get_type_name`.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, attr_interface_impl, format,
    pliron_attr,
};
use pliron::input_err_noloc;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use mojito_ast::lang_items::LangItem;

use crate::conformance::{TrivialLifecycle, trivial_predicate_spelling};
use crate::display::{PackList, PrinterContext, print_node, write_pack_elements, write_reduction};
use crate::kgen::attr_interfaces::{ParameterAttr, SubElementReplacer, replace_type};
use crate::kgen::param::attrs::ParamListAttr;
use crate::kgen::param::domain::{is_string, is_type, is_type_list, spelled};
use crate::kgen::param::error::ParamError;
use crate::kgen::param::order::{self, Term, form, number, param, predicate};
use crate::kgen::param::type_attrs::{REFLECTION_RANK, write_reflection};
use crate::kgen::param::type_query::{TypeQuery, type_queries, verify_type_value};
use crate::kgen::param::type_value::{ReflectionQuery, TypeNameForm, type_shape};
use crate::kgen::param::value::{self, LiteralValue, PayloadValue, nested_key};
use crate::kgen::param::{
    ParamKey, ParamPayload, PayloadNode, PayloadPackPredicate, generator, proposition,
    spelled_param,
};
use crate::kgen::types::{ParamListType, StringType, StructType as LiteralStructType};
use crate::mojito::string::StringAttr;
use crate::named_types;
use crate::types::{dyn_cast, isa};

/// `mojito.param`: an expression whose kind is a [`PayloadNode`] variant.
#[pliron_attr(name = "mojito.param", format = "$0")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamNodeAttr(pub Uniqued<ParamPayload>);

impl ParamNodeAttr {
    /// The expression `node` of the type `ty`.
    pub fn get(ctx: &Context, ty: TypeHandle, node: PayloadNode) -> ParamKey {
        ParamKey::new(ctx, Self(Uniqued::new(ctx, ParamPayload { ty, node })))
    }

    /// The kind of expression it is, with its parts.
    pub fn node<'c>(&self, ctx: &'c Context) -> &'c PayloadNode {
        &self.0.get(ctx).node
    }
}

/// Each value an aggregate, a variant, or frozen memory holds is a constant.
///
/// Upstream's aggregates hold any typed attribute, and one of them asks its own
/// whether it is closed. A constant here is closed whatever it holds.
impl Verify for ParamNodeAttr {
    fn verify(&self, ctx: &Context) -> pliron::result::Result<()> {
        let PayloadNode::Constant(value) = self.node(ctx);
        if let Some(open) = value.held().into_iter().find(|held| !held.is_constant(ctx)) {
            return input_err_noloc!(
                "a constant holds `{}`, which is no constant",
                spelled_param(ctx, open)
            );
        }
        let ty = self.0.get(ctx).ty;
        let types = match value {
            PayloadValue::Tuple(values) => {
                if let Some(list) = dyn_cast::<ParamListType>(ctx, ty) {
                    vec![list.0; values.len()]
                } else if let Some(fields) = dyn_cast::<LiteralStructType>(ctx, ty) {
                    fields.0.clone()
                } else {
                    return Ok(());
                }
            }
            _ => return Ok(()),
        };
        let held = value.held();
        if held.len() != types.len() {
            return input_err_noloc!(
                "a constant of type `{}` holds {} element(s)",
                spelled(ctx, ty),
                held.len()
            );
        }
        for (position, (held, expected)) in held.into_iter().zip(types).enumerate() {
            let found = held.ty(ctx);
            if !order::same_type(ctx, found, expected) {
                return input_err_noloc!(
                    "element {position} of a constant list or tuple has type `{}`, not `{}`",
                    spelled(ctx, found),
                    spelled(ctx, expected)
                );
            }
        }
        Ok(())
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamNodeAttr {
    fn get_type(&self, ctx: &Context) -> TypeHandle {
        self.0.get(ctx).ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamNodeAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, *self)
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        // The text of a `StringLiteral` is its type's, which another string
        // type has not.
        if (isa::<StringType>(ctx, ty) || is_string(ctx, ty))
            && let Some(LiteralValue::String(text)) = self.key(ctx).as_literal(ctx)
        {
            return StringAttr::get(ctx, ty, text);
        }
        let PayloadNode::Constant(value) = self.node(ctx);
        match (value, dyn_cast::<ParamListType>(ctx, ty)) {
            (PayloadValue::Tuple(values), Some(list)) => {
                ParamListAttr::constant(ctx, values, list.0)
            }
            _ => value::constant(ctx, ty, value.clone()),
        }
    }

    fn is_constant(&self) -> bool {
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
    ) -> Result<ParamKey, ParamError> {
        replace_node(ctx, key, self.node(ctx), walk)
    }

    fn rank(&self, ctx: &Context) -> u8 {
        order::node_rank(self.node(ctx))
    }

    fn terms(&self, ctx: &Context) -> Vec<Term> {
        match self.key(ctx).as_literal(ctx) {
            Some(literal) => vec![order::literal_term(literal)],
            None => order::node_terms(ctx, self.node(ctx)),
        }
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        key: ParamKey,
        _: u8,
    ) -> fmt::Result {
        print_node(f, printer, self.node(printer.ctx), key)
    }
}

/// `mojito.hole<kind, token>`: a value nothing is known of, equal to no other.
///
/// Upstream's `#kgen.unknown` of one type is one attribute, so two of them are
/// equal. The token, local to the process, keeps two holes apart.
#[pliron_attr(
    name = "mojito.hole",
    format = "`<` $kind `, ` $token `> : ` $ty",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct HoleAttr {
    pub kind: PayloadHole,
    pub token: u64,
    pub ty: TypeHandle,
}

impl HoleAttr {
    /// A new hole of the type `ty`.
    pub fn get(ctx: &Context, kind: PayloadHole, ty: TypeHandle) -> ParamKey {
        let token = NEXT_HOLE.fetch_add(1, Ordering::Relaxed);
        ParamKey::new(ctx, Self { kind, token, ty })
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for HoleAttr {
    fn get_type(&self, _: &Context) -> TypeHandle {
        self.ty
    }
}

#[attr_interface_impl]
impl ParameterAttr for HoleAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    fn retyped(&self, ctx: &Context, ty: TypeHandle) -> ParamKey {
        ParamKey::new(ctx, Self { ty, ..self.clone() })
    }

    fn is_closed(&self, _: &Context) -> bool {
        false
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> Result<ParamKey, ParamError> {
        replace_type(ctx, key, walk)
    }

    fn rank(&self, _: &Context) -> u8 {
        13
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![number(self.kind as u8), number(self.token)]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        _: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        match self.kind {
            PayloadHole::Unknown => write!(f, "?unknown{}", self.token),
            PayloadHole::Unbound => write!(f, "?unbound{}", self.token),
        }
    }
}

/// `mojito.param_list_satisfies`: whether every type of a list, or any, satisfies a
/// predicate, a `Bool`.
#[pliron_attr(
    name = "mojito.param_list_satisfies",
    format = "`<` $param_list `, ` $predicate `, ` $all `>`"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamListSatisfiesAttr {
    pub param_list: ParamKey,
    pub predicate: PayloadPackPredicate,
    /// Whether every type must, and not one alone.
    pub all: bool,
}

impl ParamListSatisfiesAttr {
    /// Whether `all` the types of `param_list`, or any, satisfy `predicate`.
    pub fn get(
        ctx: &Context,
        param_list: ParamKey,
        predicate: PayloadPackPredicate,
        all: bool,
    ) -> ParamKey {
        ParamKey::new(
            ctx,
            Self {
                param_list,
                predicate,
                all,
            },
        )
    }
}

impl Verify for ParamListSatisfiesAttr {
    fn verify(&self, ctx: &Context) -> pliron::result::Result<()> {
        verify_lists_types(ctx, self.param_list)
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamListSatisfiesAttr {
    fn get_type(&self, ctx: &Context) -> TypeHandle {
        named_types::bool(ctx)
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamListSatisfiesAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    /// The type is the class's own.
    fn retyped(&self, ctx: &Context, _: TypeHandle) -> ParamKey {
        self.key(ctx)
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        vec![self.param_list]
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        generator::is_closed(ctx, self.param_list)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        _: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> Result<ParamKey, ParamError> {
        let param_list = walk.param(self.param_list)?;
        Ok(Self::get(ctx, param_list, self.predicate.clone(), self.all))
    }

    fn rank(&self, _: &Context) -> u8 {
        11
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![
            param(self.param_list),
            form(2, [predicate(&self.predicate), number(self.all)]),
        ]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        let name = LangItem::TypeList.name();
        write!(f, "{name}[{}]()", PackList(printer, self.param_list))?;
        write_reduction(f, &self.predicate, self.all)
    }
}

/// `mojito.param_list_contains`: whether a list of types holds the type
/// `element`, a `Bool`.
#[pliron_attr(
    name = "mojito.param_list_contains",
    format = "`<` $param_list `, ` $element `>`"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamListContainsAttr {
    pub param_list: ParamKey,
    pub element: ParamKey,
}

impl ParamListContainsAttr {
    /// Whether the type `element` is among those of `param_list`.
    pub fn get(ctx: &Context, param_list: ParamKey, element: ParamKey) -> ParamKey {
        ParamKey::new(
            ctx,
            Self {
                param_list,
                element,
            },
        )
    }
}

impl Verify for ParamListContainsAttr {
    fn verify(&self, ctx: &Context) -> pliron::result::Result<()> {
        verify_lists_types(ctx, self.param_list)?;
        let ty = self.element.ty(ctx);
        if is_type(ctx, ty) {
            return Ok(());
        }
        input_err_noloc!(
            "an element of type `{}` is looked for in a list of types",
            spelled(ctx, ty)
        )
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamListContainsAttr {
    fn get_type(&self, ctx: &Context) -> TypeHandle {
        named_types::bool(ctx)
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamListContainsAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    /// The type is the class's own.
    fn retyped(&self, ctx: &Context, _: TypeHandle) -> ParamKey {
        self.key(ctx)
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        vec![self.param_list, self.element]
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        generator::is_closed(ctx, self.param_list) && generator::is_closed(ctx, self.element)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        _: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> Result<ParamKey, ParamError> {
        let param_list = walk.param(self.param_list)?;
        let element = walk.param(self.element)?;
        Ok(Self::get(ctx, param_list, element))
    }

    fn rank(&self, _: &Context) -> u8 {
        11
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![param(self.param_list), form(3, [param(self.element)])]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        let name = LangItem::TypeList.name();
        let (list, element) = (
            PackList(printer, self.param_list),
            printer.source(self.element),
        );
        write!(f, "{name}[{list}]().contains[{element}]()")
    }
}

/// `mojito.param_list_index_of`: the position of the type `element` in a list
/// of types, an `Int`.
#[pliron_attr(
    name = "mojito.param_list_index_of",
    format = "`<` $param_list `, ` $element `>`"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamListIndexOfAttr {
    pub param_list: ParamKey,
    pub element: ParamKey,
}

impl ParamListIndexOfAttr {
    /// The position of the type `element` among those of `param_list`.
    pub fn get(ctx: &Context, param_list: ParamKey, element: ParamKey) -> ParamKey {
        ParamKey::new(
            ctx,
            Self {
                param_list,
                element,
            },
        )
    }
}

impl Verify for ParamListIndexOfAttr {
    fn verify(&self, ctx: &Context) -> pliron::result::Result<()> {
        verify_lists_types(ctx, self.param_list)?;
        let ty = self.element.ty(ctx);
        if is_type(ctx, ty) {
            return Ok(());
        }
        input_err_noloc!(
            "an element of type `{}` is looked for in a list of types",
            spelled(ctx, ty)
        )
    }
}

#[attr_interface_impl]
impl TypedAttrInterface for ParamListIndexOfAttr {
    fn get_type(&self, ctx: &Context) -> TypeHandle {
        named_types::int(ctx)
    }
}

#[attr_interface_impl]
impl ParameterAttr for ParamListIndexOfAttr {
    fn key(&self, ctx: &Context) -> ParamKey {
        ParamKey::new(ctx, self.clone())
    }

    /// The type is the class's own.
    fn retyped(&self, ctx: &Context, _: TypeHandle) -> ParamKey {
        self.key(ctx)
    }

    fn operands(&self, _: &Context) -> Vec<ParamKey> {
        vec![self.param_list, self.element]
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        generator::is_closed(ctx, self.param_list) && generator::is_closed(ctx, self.element)
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        _: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> Result<ParamKey, ParamError> {
        let param_list = walk.param(self.param_list)?;
        let element = walk.param(self.element)?;
        Ok(Self::get(ctx, param_list, element))
    }

    fn rank(&self, _: &Context) -> u8 {
        11
    }

    fn terms(&self, _: &Context) -> Vec<Term> {
        vec![param(self.param_list), form(4, [param(self.element)])]
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        _: ParamKey,
        _: u8,
    ) -> fmt::Result {
        write!(f, "_get_type_index[{}, ", printer.source(self.element))?;
        match self.param_list.decl_ref(printer.ctx) {
            Some(binder) => write!(f, "*{}", binder.name)?,
            None => write_pack_elements(f, printer, self.param_list)?,
        }
        f.write_str("]()")
    }
}

/// `mojito.type_is_trivial`: whether the member `lifecycle` of the type
/// `type_value` does nothing, a `Bool`.
#[pliron_attr(
    name = "mojito.type_is_trivial",
    format = "`<` $lifecycle `, ` $type_value `>`"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct TypeIsTrivialAttr {
    pub lifecycle: TrivialLifecycle,
    pub type_value: ParamKey,
}

impl Verify for TypeIsTrivialAttr {
    fn verify(&self, ctx: &Context) -> pliron::result::Result<()> {
        verify_type_value(ctx, "mojito.type_is_trivial", self.type_value)
    }
}

impl TypeQuery for TypeIsTrivialAttr {
    const RANK: u8 = 6;

    fn parts(&self) -> Vec<ParamKey> {
        vec![self.type_value]
    }

    fn answer_type(&self, ctx: &Context) -> TypeHandle {
        named_types::bool(ctx)
    }

    fn over(
        &self,
        ctx: &Context,
        parts: &[ParamKey],
        _: TypeHandle,
    ) -> Result<ParamKey, ParamError> {
        proposition::trivial(ctx, self.lifecycle, parts[0])
    }

    fn terms(&self) -> Vec<Term> {
        vec![number(self.lifecycle as u8), param(self.type_value)]
    }

    fn print(&self, f: &mut fmt::Formatter<'_>, printer: PrinterContext<'_>) -> fmt::Result {
        let predicate = trivial_predicate_spelling(self.lifecycle);
        write!(f, "{predicate}[{}]", printer.source(self.type_value))
    }
}

/// `mojito.unqualified_type_name`: the name of the type `type_value` with its
/// parameters, no struct in it qualified by its module, a `!kgen.string`.
#[pliron_attr(name = "mojito.unqualified_type_name", format = "`<` $type_value `>`")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct UnqualifiedTypeNameAttr {
    pub type_value: ParamKey,
}

impl Verify for UnqualifiedTypeNameAttr {
    fn verify(&self, ctx: &Context) -> pliron::result::Result<()> {
        verify_type_value(ctx, "mojito.unqualified_type_name", self.type_value)
    }
}

impl TypeQuery for UnqualifiedTypeNameAttr {
    const RANK: u8 = REFLECTION_RANK;

    fn parts(&self) -> Vec<ParamKey> {
        vec![self.type_value]
    }

    fn answer_type(&self, ctx: &Context) -> TypeHandle {
        StringType::get(ctx).into()
    }

    fn over(
        &self,
        ctx: &Context,
        parts: &[ParamKey],
        _: TypeHandle,
    ) -> Result<ParamKey, ParamError> {
        let type_value = parts[0];
        Ok(ParamKey::new(ctx, Self { type_value }))
    }

    fn terms(&self) -> Vec<Term> {
        vec![param(self.type_value), form(8, [])]
    }

    fn print(&self, f: &mut fmt::Formatter<'_>, printer: PrinterContext<'_>) -> fmt::Result {
        let query = ReflectionQuery::TypeName(TypeNameForm::Unqualified);
        write_reflection(f, printer, self.type_value, &query)
    }
}

type_queries!(TypeIsTrivialAttr, UnqualifiedTypeNameAttr);

/// Which slot a hole stands for.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadHole {
    Unknown,
    Unbound,
}

/// The token of the next [`HoleAttr`].
static NEXT_HOLE: AtomicU64 = AtomicU64::new(0);

/// Refuse a query of a parameter `list` whose elements are no types.
fn verify_lists_types(ctx: &Context, list: ParamKey) -> pliron::result::Result<()> {
    let ty = list.ty(ctx);
    if is_type_list(ctx, ty) {
        return Ok(());
    }
    input_err_noloc!(
        "a query of a list of types is asked of type `{}`",
        spelled(ctx, ty)
    )
}

/// `node` of the type `ty`, which `key` is, over its replaced parts.
fn replace_node(
    ctx: &Context,
    key: ParamKey,
    node: &PayloadNode,
    walk: &mut dyn SubElementReplacer,
) -> Result<ParamKey, ParamError> {
    Ok(match node {
        PayloadNode::Constant(_) => replace_constant(ctx, key, walk)?,
    })
}

/// The constant `key` with its value and its type replaced. One typed by its
/// value alone stays so.
fn replace_constant(
    ctx: &Context,
    key: ParamKey,
    walk: &mut dyn SubElementReplacer,
) -> Result<ParamKey, ParamError> {
    let replaced = walk.constant(key)?;
    if replaced == key {
        return replace_type(ctx, key, walk);
    }
    let ty = key.ty(ctx);
    if let Some(PayloadValue::Type(held)) = replaced.value(ctx) {
        return Ok(type_shape(ctx, *held, walk.declared(ty)?));
    }
    let own = nested_key(ctx, key).is_some_and(|own| order::same_type(ctx, own.ty(ctx), ty));
    if own {
        return Ok(replaced);
    }
    Ok(replaced.retyped(ctx, walk.declared(ty)?))
}
