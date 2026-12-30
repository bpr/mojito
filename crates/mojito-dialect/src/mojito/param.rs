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

use crate::display::{PackList, PrinterContext, print_node, write_pack_elements, write_reduction};
use crate::kgen::attr_interfaces::{
    ContextuallyEvaluatedAttrInterface, ParameterAttr, SubElementReplacer, replace_type,
};
use crate::kgen::param::domain::{is_type, lists_types, spelled};
use crate::kgen::param::error::ParamError;
use crate::kgen::param::order::{self, Term, form, number, param, predicate};
use crate::kgen::param::type_value::{self, type_shape};
use crate::kgen::param::value::{PayloadValue, constant, type_of};
use crate::kgen::param::{
    ParamKey, ParamPayload, PayloadField, PayloadNode, PayloadPackPredicate, PayloadSlot,
    generator, operator, proposition, struct_value,
};
use crate::kgen::parameter_evaluation_context::ParameterEvaluationContext;
use crate::kgen::parameter_replacer::Replaced;
use crate::named_types;

/// `mojito.param`: an expression whose kind is a [`PayloadNode`] variant.
#[pliron_attr(name = "mojito.param", format = "$0", verifier = "succ")]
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
        Self::get(ctx, ty, self.node(ctx).clone())
    }

    fn operands(&self, ctx: &Context) -> Vec<ParamKey> {
        self.node(ctx).operands()
    }

    fn is_closed(&self, ctx: &Context) -> bool {
        let node = self.node(ctx);
        !matches!(node, PayloadNode::TypeShape(_))
            && node
                .operands()
                .iter()
                .all(|part| generator::is_closed(ctx, *part))
    }

    fn replace_sub_elements(
        &self,
        ctx: &Context,
        key: ParamKey,
        walk: &mut dyn SubElementReplacer,
    ) -> Result<ParamKey, ParamError> {
        let ParamPayload { ty, node } = self.0.get(ctx);
        replace_node(ctx, key, (*ty, node), walk)
    }

    fn rank(&self, ctx: &Context) -> u8 {
        order::node_rank(self.node(ctx))
    }

    fn terms(&self, ctx: &Context) -> Vec<Term> {
        order::node_terms(ctx, self.node(ctx))
    }

    fn print_display_value(
        &self,
        f: &mut fmt::Formatter<'_>,
        printer: PrinterContext<'_>,
        key: ParamKey,
        parent: u8,
    ) -> fmt::Result {
        print_node(f, printer, (key, self.node(printer.ctx)), parent)
    }
}

/// An operator over the answers to its operands. A fold that splits a query (a
/// pack's `conforms_to`, into one test per type) builds the parts with no
/// context, so they are asked here.
#[attr_interface_impl]
impl ContextuallyEvaluatedAttrInterface for ParamNodeAttr {
    fn evaluate_with_context(
        &self,
        ctx: &Context,
        context: &dyn ParameterEvaluationContext,
    ) -> Replaced<ParamKey> {
        let PayloadNode::Op { op, operands } = self.node(ctx) else {
            return Ok(None);
        };
        let answered = operands
            .iter()
            .map(|operand| match operand.node(ctx) {
                Some(PayloadNode::Conforms { .. }) => context
                    .evaluate_expression(ctx, *operand)
                    .map(|answer| answer.unwrap_or(*operand)),
                _ => Ok(*operand),
            })
            .collect::<Result<Vec<_>, _>>()?;
        if answered == *operands {
            return Ok(None);
        }
        operator::rebuild(ctx, op.0, &answered).map(Some)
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
    if lists_types(ctx, ty) {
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
    (ty, node): (TypeHandle, &PayloadNode),
    walk: &mut dyn SubElementReplacer,
) -> Result<ParamKey, ParamError> {
    Ok(match node {
        PayloadNode::Constant(value) => replace_constant(ctx, key, value, walk)?,
        PayloadNode::Origin(origin) => {
            let node = PayloadNode::Origin(walk.origin(*origin)?);
            ParamNodeAttr::get(ctx, walk.declared(ty)?, node)
        }
        PayloadNode::Op { op, operands } => {
            let replaced = each(operands, |operand| walk.param(*operand))?;
            if replaced == *operands {
                key
            } else if op.0.is_atom() {
                operator::rebuild(ctx, op.0, &replaced)?
            } else {
                operator::get(ctx, op.0, &replaced)?
            }
        }
        PayloadNode::Identical(left, right) => {
            let replaced = (walk.param(*left)?, walk.param(*right)?);
            if replaced == (*left, *right) {
                key
            } else {
                proposition::identical(ctx, replaced.0, replaced.1)
            }
        }
        PayloadNode::Conforms {
            subject,
            trait_name,
        } => {
            let subject = walk.param(*subject)?;
            proposition::conforms(ctx, subject, trait_name, walk.evaluation_context())?
        }
        PayloadNode::Trivial { lifecycle, subject } => {
            proposition::trivial(ctx, *lifecycle, walk.param(*subject)?)?
        }
        PayloadNode::TypeShape(shape) => {
            let (replaced, kind) = (walk.ty(*shape)?, walk.declared(ty)?);
            if (replaced, kind) == (*shape, ty) {
                key
            } else {
                type_shape(ctx, replaced, kind)
            }
        }
        PayloadNode::Field { base, name } => {
            let (replaced, declared) = (walk.param(*base)?, walk.declared(ty)?);
            if (replaced, declared) == (*base, ty) {
                key
            } else {
                struct_value::field(ctx, replaced, name, declared)?
            }
        }
        PayloadNode::Reflect { subject, query } => {
            type_value::reflect(ctx, walk.param(*subject)?, query.clone())
        }
        PayloadNode::TypeMember {
            subject,
            name,
            args,
        } => {
            let args = each(args, |arg| walk.param(*arg))?;
            let (subject, declared) = (walk.param(*subject)?, walk.declared(ty)?);
            type_value::type_member(ctx, subject, name, args, declared)
        }
        PayloadNode::Apply { function, args } => {
            let args = each(args, |arg| walk.param(*arg))?;
            struct_value::apply(ctx, function, args, walk.declared(ty)?)
        }
        PayloadNode::BindParams { generator, args } => {
            let replaced = walk.param(*generator)?;
            let bound = each(args, |slot| {
                Ok(match slot {
                    PayloadSlot::Bound(arg) => PayloadSlot::Bound(walk.param(*arg)?),
                    PayloadSlot::Unbound => PayloadSlot::Unbound,
                })
            })?;
            if replaced == *generator && bound == *args {
                key
            } else {
                generator::bind_params(ctx, replaced, &bound, walk.evaluation_context())?
            }
        }
        PayloadNode::StructValue { fields, spelling } => {
            let replaced = each(fields, |field| {
                Ok(PayloadField {
                    name: field.name.clone(),
                    value: walk.param(field.value)?,
                })
            })?;
            let spelled = walk.param(*spelling)?;
            if replaced == *fields && spelled == *spelling {
                key
            } else {
                struct_value::struct_value(ctx, &replaced, spelled)
            }
        }
    })
}

/// The constant `key`, holding `value`, with the value and its type replaced.
/// One typed by its value alone stays so.
fn replace_constant(
    ctx: &Context,
    key: ParamKey,
    value: &PayloadValue,
    walk: &mut dyn SubElementReplacer,
) -> Result<ParamKey, ParamError> {
    let replaced = walk.value(value)?;
    if replaced == *value {
        return replace_type(ctx, key, walk);
    }
    let ty = key.ty(ctx);
    if let PayloadValue::Type(held) = replaced {
        return Ok(type_shape(ctx, held, walk.declared(ty)?));
    }
    let own = type_of(ctx, value).is_ok_and(|own| order::same_type(ctx, own, ty));
    let ty = if own {
        type_of(ctx, &replaced).map_err(|error| ParamError::Unsupported(error.to_string()))?
    } else {
        walk.declared(ty)?
    };
    Ok(constant(ctx, ty, replaced))
}

/// Each of `parts` through `replace`.
fn each<T, U>(
    parts: &[T],
    replace: impl FnMut(&T) -> Result<U, ParamError>,
) -> Result<Vec<U>, ParamError> {
    parts.iter().map(replace).collect()
}
