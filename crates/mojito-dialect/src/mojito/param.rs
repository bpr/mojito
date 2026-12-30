//! The parameter expressions no upstream attribute class holds.
//!
//! [`ParamNodeAttr`] is every kind of expression that has no class of its own
//! yet, one [`PayloadNode`] variant each. [`HoleAttr`] is a gap: upstream's
//! `#kgen.unknown` carries no identity.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, attr_interface_impl, format,
    pliron_attr,
};
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use crate::display::{PrinterContext, print_node};
use crate::kgen::attr_interfaces::{
    ContextuallyEvaluatedAttrInterface, ParameterAttr, SubElementReplacer, replace_type,
};
use crate::kgen::param::error::ParamError;
use crate::kgen::param::order::{self, Term, number};
use crate::kgen::param::type_value::{self, type_shape};
use crate::kgen::param::value::{PayloadValue, constant, type_of};
use crate::kgen::param::{
    ParamKey, ParamPayload, PayloadField, PayloadNode, PayloadPackQuery, PayloadSlot, generator,
    list, operator, proposition, struct_value,
};
use crate::kgen::parameter_evaluation_context::ParameterEvaluationContext;
use crate::kgen::parameter_replacer::Replaced;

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
        !matches!(
            node,
            PayloadNode::TypeShape(_) | PayloadNode::PackQuery { .. }
        ) && node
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

/// Which slot a hole stands for.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadHole {
    Unknown,
    Unbound,
}

/// The token of the next [`HoleAttr`].
static NEXT_HOLE: AtomicU64 = AtomicU64::new(0);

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
        } => proposition::conforms(ctx, walk.param(*subject)?, trait_name)?,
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
        PayloadNode::Select { elements, index } => {
            let replaced = each(elements, |element| walk.ty(*element))?;
            let (at, kind) = (walk.param(*index)?, walk.declared(ty)?);
            if replaced == *elements && at == *index && kind == ty {
                key
            } else {
                list::select(ctx, &replaced, at, kind)?
            }
        }
        PayloadNode::ListGet { list, index } => {
            let replaced = (walk.param(*list)?, walk.param(*index)?);
            let declared = walk.declared(ty)?;
            if replaced == (*list, *index) && declared == ty {
                key
            } else {
                list::list_get(
                    ctx,
                    replaced.0,
                    replaced.1,
                    Some(declared),
                    walk.evaluation_context(),
                )?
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
        PayloadNode::PackQuery { pack, query } => {
            let replaced = walk.param(*pack)?;
            let asked = match query {
                PayloadPackQuery::Contains(element) => {
                    PayloadPackQuery::Contains(walk.param(*element)?)
                }
                PayloadPackQuery::IndexOf(element) => {
                    PayloadPackQuery::IndexOf(walk.param(*element)?)
                }
                PayloadPackQuery::Length
                | PayloadPackQuery::Conforms(_)
                | PayloadPackQuery::Predicate { .. } => query.clone(),
            };
            if replaced == *pack && asked == *query {
                key
            } else if asked == PayloadPackQuery::Length {
                list::length(ctx, replaced)?
            } else {
                list::pack_query(ctx, replaced, asked, walk.evaluation_context())
            }
        }
        PayloadNode::Apply { function, args } => {
            let args = each(args, |arg| walk.param(*arg))?;
            struct_value::apply(ctx, function, args, walk.declared(ty)?)
        }
        PayloadNode::ListTabulate { count, element } => {
            let replaced = (walk.param(*count)?, walk.scoped_param(*element)?);
            if replaced == (*count, *element) {
                key
            } else {
                list::tabulate(ctx, replaced.0, replaced.1, walk.evaluation_context())?
            }
        }
        PayloadNode::ListConcat { lists } => {
            let replaced = each(lists, |list| walk.param(*list))?;
            if replaced == *lists {
                key
            } else {
                list::concat(ctx, &replaced)?
            }
        }
        PayloadNode::ListLiteral { elements } => {
            let replaced = each(elements, |element| walk.param(*element))?;
            if replaced == *elements {
                key
            } else {
                list::value_list(ctx, replaced)?
            }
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
