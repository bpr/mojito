//! Parameter expressions, each an attribute uniqued in a Pliron context.
//!
//! A [`ParamKey`] is the handle of any expression, and every child expression
//! is a key too, so equal subexpressions are one attribute. Upstream has one
//! attribute class per kind of expression, over one interface
//! ([`ParameterAttr`]). The kinds here that are such a class are in [`attrs`],
//! and the others are the variants of [`PayloadNode`], each naming the class it
//! stands for, in one class of its own ([`ParamNodeAttr`]).
//!
//! Identity is finer than the equality of parameters ([`order::same`]): a
//! struct value's spelling and a binder's name are kept, so a node is spelled
//! as it was built.
//!
//! Each node is built and folded over keys by the constructor of its kind:
//! [`operator`] an operator, [`struct_value`] a struct's field and a struct
//! value, [`list`] a parameter list and what reads one, [`generator`] a
//! generator's application, [`proposition`] a proposition, [`type_value`] a
//! type and what reads one, and [`target`] what reads the compilation.
//! [`conversion`] types a constant by its declaration, and [`order`] compares
//! two keys. [`param_op`] lists the operators, [`arithmetic`] and [`lane`] are
//! what a scalar fold computes, [`binder`] is a declared parameter's identity,
//! and [`error`] why a fold has no value. A parameter is replaced by
//! [`parameter_evaluator`](crate::kgen::parameter_evaluator), which asks a
//! [`parameter_evaluation_context`](crate::kgen::parameter_evaluation_context)
//! the queries the elaborator answers.

use std::fmt;

use pliron::attribute::{AttrObj, Attribute, AttributeDict, attr_cast};
use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, format, pliron_attr,
};
use pliron::identifier::Identifier;
use pliron::parsable::{IntoParseResult, Parsable, ParseResult, StateStream, StreamLocation};
use pliron::printable::{self, Printable};
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;
use pliron::{input_err, input_err_noloc};

use crate::conformance::TrivialLifecycle;
use crate::display::source;
use crate::kgen::attr_interfaces::ParameterAttr;
use crate::kgen::param::attrs::ParamDeclRefAttr;
use crate::kgen::param::binder::{ParamId, ParamRef, UNBOUND_BINDER_PREFIX};
use crate::kgen::param::param_op::ParamOp;
use crate::lit::origin::OriginKey;
use crate::mojito::param::ParamNodeAttr;
use crate::spelled::spelled_leaf;

pub mod arithmetic;
pub mod attrs;
pub mod binder;
pub mod boolean;
pub mod comparison;
pub mod conversion;
pub mod domain;
pub mod dtype;
pub mod error;
pub mod generator;
pub mod lane;
pub mod list;
pub mod literal;
pub mod memory;
pub mod operator;
pub mod order;
pub mod param_op;
pub mod polynomial;
pub mod proposition;
pub mod renaming;
pub mod scalar;
pub mod string;
pub mod struct_value;
pub mod target;
pub mod type_value;
pub mod value;

use value::PayloadValue;

/// A parameter expression in a Pliron context: the attribute that is it, which
/// the context holds once.
///
/// Upstream's slot for any expression is a `TypedAttr`, a pointer to an
/// attribute its context uniques. Pliron's attributes are boxed values, so the
/// handle is the uniqued box. Equal keys of one context are one attribute; keys
/// of two contexts never compare, and a clone into another context re-interns.
/// Every key's attribute is a [`ParameterAttr`].
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub struct ParamKey(Uniqued<AttrObj>);

impl ParamKey {
    /// The handle of `attribute` in `ctx`.
    pub fn new(ctx: &Context, attribute: impl ParameterAttr) -> Self {
        Self(Uniqued::new(ctx, Box::new(attribute)))
    }

    /// The handle of `attribute`, when it is a parameter expression.
    pub fn of(ctx: &Context, attribute: &dyn Attribute) -> Option<Self> {
        attr_cast::<dyn ParameterAttr>(attribute).map(|attribute| attribute.key(ctx))
    }

    /// The expression an op holds under `key`, when it holds one.
    pub fn held(ctx: &Context, attributes: &AttributeDict, key: &Identifier) -> Option<Self> {
        Self::of(ctx, &**attributes.0.get(key)?)
    }

    /// Have an op hold the expression under `key`.
    pub fn hold(self, ctx: &Context, attributes: &mut AttributeDict, key: &Identifier) {
        attributes.0.insert(key.clone(), self.attribute(ctx));
    }

    /// The constant `value` of the type `ty`.
    pub fn constant(ctx: &Context, ty: TypeHandle, value: PayloadValue) -> Self {
        value::constant(ctx, ty, value)
    }

    /// The attribute itself, as an op holds it.
    pub fn attribute(self, ctx: &Context) -> AttrObj {
        self.0.get(ctx).clone()
    }

    /// The attribute, when it is of the class `A`.
    pub fn dyn_cast<A: Attribute>(self, ctx: &Context) -> Option<&A> {
        self.0.get(ctx).downcast_ref()
    }

    /// Whether the attribute is of the class `A`.
    pub fn isa<A: Attribute>(self, ctx: &Context) -> bool {
        self.dyn_cast::<A>(ctx).is_some()
    }

    /// The expression's kind and its parts, when the kind has no class of its
    /// own.
    pub fn node(self, ctx: &Context) -> Option<&PayloadNode> {
        self.dyn_cast::<ParamNodeAttr>(ctx)
            .map(|attribute| attribute.node(ctx))
    }

    /// The parameter a reference to a declared one names.
    pub fn decl_ref(self, ctx: &Context) -> Option<&PayloadBinder> {
        self.dyn_cast::<ParamDeclRefAttr>(ctx)
            .map(|reference| &reference.binder)
    }

    /// The value a constant is; `None` for an expression.
    pub fn value(self, ctx: &Context) -> Option<&PayloadValue> {
        self.node(ctx)?.as_constant()
    }

    /// The type of the expression's value.
    pub fn ty(self, ctx: &Context) -> TypeHandle {
        self.expression(ctx).get_type(ctx)
    }

    /// The parameters directly below the expression, in order.
    pub fn operands(self, ctx: &Context) -> Vec<Self> {
        self.expression(ctx).operands(ctx)
    }

    /// The same expression typed `ty`.
    #[must_use]
    pub fn retyped(self, ctx: &Context, ty: TypeHandle) -> Self {
        self.expression(ctx).retyped(ctx, ty)
    }

    /// The attribute as the interface every expression has.
    ///
    /// # Panics
    ///
    /// Never: no constructor takes another attribute.
    pub fn expression(self, ctx: &Context) -> &dyn ParameterAttr {
        attr_cast(&**self.0.get(ctx)).expect("a key's attribute is a parameter expression")
    }
}

impl Printable for ParamKey {
    fn fmt(
        &self,
        ctx: &Context,
        state: &printable::State,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result {
        Printable::fmt(&self.0, ctx, state, f)
    }
}

impl Parsable for ParamKey {
    type Arg = ();
    type Parsed = Self;

    fn parse<'a>(state_stream: &mut StateStream<'a>, (): ()) -> ParseResult<'a, Self> {
        let loc = state_stream.loc();
        let (attribute, _) = AttrObj::parse(state_stream, ())?;
        match Self::of(state_stream.state.ctx, &*attribute) {
            Some(key) => Ok(key).into_parse_result(),
            None => input_err!(
                loc,
                "`{}` is no parameter expression",
                attribute.get_attr_id()
            )
            .into_parse_result(),
        }
    }
}

/// `kgen.param_decl`: upstream's `#kgen.param.decl<name : type>`, a
/// binder a region op declares (an `hlcf.comptime_for`'s iterator) and its
/// type.
#[pliron_attr(
    name = "kgen.param_decl",
    format = "`<` $binder ` : ` $ty `>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamDeclAttr {
    pub binder: PayloadBinder,
    pub ty: TypeHandle,
}

impl ParamDeclAttr {
    /// The declaration of `binder`, whose value has the type `ty`.
    pub fn new(binder: &ParamRef, ty: TypeHandle) -> Self {
        Self {
            binder: PayloadBinder::from_ref(binder),
            ty,
        }
    }

    /// The binder declared.
    pub fn reference(&self) -> Result<ParamRef> {
        self.binder.reference()
    }
}

/// One node: its type and its kind.
#[format("`<` $ty ` | ` $node `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct ParamPayload {
    /// The node's meta-type: `kgen.type` for a
    /// type, `kgen.param_list` for a parameter list, a value domain's own
    /// type, and a `mojito` gap type for a compile-time aggregate
    /// ([`crate::mojito::MetaTupleType`] and its siblings).
    pub ty: TypeHandle,
    pub node: PayloadNode,
}

/// A binder by identity, its owning declaration and slot, with its source
/// spelling.
#[format("`<` $owner `, ` $slot `, ` $name `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadBinder {
    pub owner: String,
    pub slot: u64,
    pub name: String,
}

impl PayloadBinder {
    pub fn from_ref(reference: &ParamRef) -> Self {
        Self {
            owner: reference.id.owner.to_string(),
            slot: reference.id.slot as u64,
            name: reference.name.to_string(),
        }
    }

    /// Whether the binder names a parameter by its spelling alone, which no
    /// declaration binds yet ([`ParamRef::unbound`]).
    pub fn is_unbound(&self) -> bool {
        self.owner.starts_with(UNBOUND_BINDER_PREFIX)
    }

    /// The declaration that owns the binder, and its slot there.
    pub fn param_id(&self) -> ParamId {
        ParamId::new(&self.owner, self.slot as usize)
    }

    /// The binder by identity and name.
    pub fn reference(&self) -> Result<ParamRef> {
        let Ok(slot) = usize::try_from(self.slot) else {
            return input_err_noloc!("binder slot {} is beyond this host's usize", self.slot);
        };
        Ok(ParamRef {
            id: ParamId::new(&self.owner, slot),
            name: self.name.as_str().into(),
        })
    }
}

/// The kinds of expression with no class of their own, each documented with the
/// upstream attribute it stands for.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadNode {
    /// The value's own attribute ([`PayloadValue`]).
    Constant(PayloadValue),
    /// `#kgen.param.expr<opcode, …>`; the string and cast operators are
    /// `pop` and `kgen` attributes of their own upstream
    /// (`#pop.string_concat`, `#pop.cast`, `#kgen.simd_splat`).
    #[format("`<` $op ` [` vec($operands, CharSpace(`,`)) `]>`")]
    Op {
        op: PayloadOp,
        operands: Vec<ParamKey>,
    },
    /// `#kgen.param.identical`.
    #[format("`<` $0 `, ` $1 `>`")]
    Identical(ParamKey, ParamKey),
    /// `#kgen.type_conforms_to_trait`.
    #[format("`<` $subject `, ` $trait_name `>`")]
    Conforms {
        subject: ParamKey,
        trait_name: String,
    },
    /// No upstream attribute: upstream asks the trait conformance.
    #[format("`<` $lifecycle `, ` $subject `>`")]
    Trivial {
        lifecycle: TrivialLifecycle,
        subject: ParamKey,
    },
    /// `#kgen.type`.
    TypeShape(TypeHandle),
    /// A `lit` origin attribute ([`crate::lit::origin`]), typed by the
    /// node's meta-type.
    Origin(OriginKey),
    /// No single upstream attribute: upstream reads an element of a
    /// constant type list with `#kgen.param_list.get`.
    #[format("`<[` vec($elements, CharSpace(`,`)) `], ` $index `>`")]
    Select {
        elements: Vec<TypeHandle>,
        index: ParamKey,
    },
    /// `#kgen.param_list.get`.
    #[format("`<` $list `, ` $index `>`")]
    ListGet { list: ParamKey, index: ParamKey },
    /// `#kgen.struct.extract`, by name where upstream extracts by index.
    #[format("`<` $base `, ` $name `>`")]
    Field { base: ParamKey, name: String },
    /// One attribute per query upstream (`#kgen.struct_field_types`,
    /// `#kgen.is_struct_type`, `#kgen.get_type_name`, …).
    #[format("`<` $subject `, ` $query `>`")]
    Reflect {
        subject: ParamKey,
        query: PayloadReflect,
    },
    /// `#kgen.get_witness`: a type's member from its witness table.
    #[format("`<` $subject `, ` $name ` [` vec($args, CharSpace(`,`)) `]>`")]
    TypeMember {
        subject: ParamKey,
        name: String,
        args: Vec<ParamKey>,
    },
    /// `#kgen.param_list.size` for a length; no single upstream attribute
    /// for the other queries, which upstream's library computes over the
    /// list.
    #[format("`<` $pack `, ` $query `>`")]
    PackQuery {
        pack: ParamKey,
        query: PayloadPackQuery,
    },
    /// `#kgen.param.expr<apply, …>`: a compile-time application.
    #[format("`<` $function ` [` vec($args, CharSpace(`,`)) `]>`")]
    Apply {
        function: String,
        args: Vec<ParamKey>,
    },
    /// `#kgen.param_list.tabulate`.
    #[format("`<` $count `, ` $element `>`")]
    ListTabulate { count: ParamKey, element: ParamKey },
    /// `#kgen.param_list.concat`.
    #[format("`[` vec($lists, CharSpace(`,`)) `]`")]
    ListConcat { lists: Vec<ParamKey> },
    /// `#kgen.param_list`.
    #[format("`[` vec($elements, CharSpace(`,`)) `]`")]
    ListLiteral { elements: Vec<ParamKey> },
    /// `#kgen.bind_params`.
    #[format("`<` $generator ` [` vec($args, CharSpace(`,`)) `]>`")]
    BindParams {
        generator: ParamKey,
        args: Vec<PayloadSlot>,
    },
    /// `#kgen.struct`: a folded construction's fields, with the
    /// construction it was spelled as.
    #[format("`<[` vec($fields, CharSpace(`,`)) `], ` $spelling `>`")]
    StructValue {
        fields: Vec<PayloadField>,
        spelling: ParamKey,
    },
}

impl PayloadNode {
    /// The value this node is, when it is a constant.
    pub const fn as_constant(&self) -> Option<&PayloadValue> {
        match self {
            Self::Constant(value) => Some(value),
            _ => None,
        }
    }

    /// The parameters directly below this node, in order. The parameters
    /// within its types are none.
    pub fn operands(&self) -> Vec<ParamKey> {
        match self {
            Self::Op { operands, .. } => operands.clone(),
            Self::Identical(left, right) => vec![*left, *right],
            Self::Conforms { subject, .. }
            | Self::Trivial { subject, .. }
            | Self::Reflect { subject, .. }
            | Self::Field { base: subject, .. } => vec![*subject],
            Self::TypeMember { subject, args, .. } => {
                std::iter::once(subject).chain(args).copied().collect()
            }
            Self::Select { index, .. } => vec![*index],
            Self::ListGet { list, index } => vec![*list, *index],
            Self::ListTabulate { count, element } => vec![*count, *element],
            Self::ListConcat { lists } => lists.clone(),
            Self::ListLiteral { elements } => elements.clone(),
            Self::PackQuery {
                pack,
                query: PayloadPackQuery::Contains(element) | PayloadPackQuery::IndexOf(element),
            } => vec![*pack, *element],
            Self::PackQuery { pack, .. } => vec![*pack],
            Self::Apply { args, .. } => args.clone(),
            Self::BindParams { generator, args } => std::iter::once(*generator)
                .chain(args.iter().filter_map(|slot| match slot {
                    PayloadSlot::Bound(arg) => Some(*arg),
                    PayloadSlot::Unbound => None,
                }))
                .collect(),
            Self::StructValue { fields, spelling } => fields
                .iter()
                .map(|field| field.value)
                .chain(std::iter::once(*spelling))
                .collect(),
            Self::Constant(_) | Self::TypeShape(_) | Self::Origin(_) => Vec::new(),
        }
    }
}

/// A [`ParamOp`], spelled by [`ParamOp::name`].
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy)]
pub struct PayloadOp(pub ParamOp);

spelled_leaf!(
    PayloadOp,
    ParamOp,
    "operator",
    ParamOp::name,
    ParamOp::from_name
);

/// What a reflection asks of a type.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadReflect {
    IsStruct,
    FieldCount,
    FieldNames,
    FieldTypes,
    FieldIndex(String),
    FieldNamed(String),
    TypeName(PayloadTypeName),
}

/// The call that asks it, as source spells it.
impl fmt::Display for PayloadReflect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IsStruct => f.write_str("is_struct()"),
            Self::FieldCount => f.write_str("field_count()"),
            Self::FieldNames => f.write_str("field_names()"),
            Self::FieldTypes => f.write_str("field_types()"),
            Self::FieldIndex(name) => write!(f, "field_index[{name:?}]()"),
            Self::FieldNamed(name) => write!(f, "field[{name:?}].T"),
            Self::TypeName(form) => f.write_str(match form {
                PayloadTypeName::Name {
                    qualified_builtins: false,
                } => "name()",
                PayloadTypeName::Name {
                    qualified_builtins: true,
                } => "name[qualified_builtins=True]()",
                PayloadTypeName::Base => "base_name()",
                PayloadTypeName::Unqualified => "unqualified_name()",
            }),
        }
    }
}

/// Which spelling of a type a type-name query asks for.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadTypeName {
    /// `name[qualified_builtins=…]()`: the module-qualified name with its
    /// parameters, the library's most common types (`SIMD`, `Bool`,
    /// `String`, `List`) bare unless `qualified_builtins`.
    #[format("`<` $qualified_builtins `>`")]
    Name { qualified_builtins: bool },
    /// `base_name()`: the unqualified name of the type's base type.
    Base,
    /// `_unqualified_type_name[T]()`: the name with its parameters, each
    /// struct unqualified by its module.
    Unqualified,
}

/// What a query asks of a type pack.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadPackQuery {
    Length,
    Conforms(String),
    #[format("`<` $predicate `, ` $all `>`")]
    Predicate {
        predicate: PayloadPackPredicate,
        all: bool,
    },
    Contains(ParamKey),
    IndexOf(ParamKey),
}

/// What an `any` or `all` over a type pack asks of each element: a trivial
/// lifecycle facet, or a declared predicate alias by name.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadPackPredicate {
    Trivial(TrivialLifecycle),
    Alias(String),
}

/// One slot of a [`PayloadNode::BindParams`]: bound, or upstream's `?`.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadSlot {
    Bound(ParamKey),
    Unbound,
}

/// One field of a [`PayloadNode::StructValue`].
#[format("$name `: ` $value")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadField {
    pub name: String,
    pub value: ParamKey,
}

/// Visit `key` and every parameter below it ([`ParameterAttr::operands`]), each
/// before its own. The parameters within its types are not visited
/// ([`parameter_references`](super::parameter_evaluator::parameter_references)
/// reads those).
pub fn visit(ctx: &Context, key: ParamKey, visitor: &mut dyn FnMut(ParamKey)) {
    visitor(key);
    for operand in key.operands(ctx) {
        visit(ctx, operand, visitor);
    }
}

/// `key` as a diagnostic spells it.
pub(crate) fn spelled_param(ctx: &Context, key: ParamKey) -> String {
    source(ctx, key).to_string()
}

/// Whether the operator `key` stores, when it stores one, is the one its
/// constructor builds: the finding that it is not, in words. Any other node
/// is.
pub(crate) fn canonical_operator(ctx: &Context, key: ParamKey) -> std::result::Result<(), String> {
    let Some(PayloadNode::Op { op, operands }) = key.node(ctx) else {
        return Ok(());
    };
    let stored = || spelled_param(ctx, key);
    let rebuilt = operator::rebuild(ctx, op.0, operands)
        .map_err(|error| format!("`{}` does not rebuild: {error}", stored()))?;
    if order::same(ctx, rebuilt, key) {
        return Ok(());
    }
    Err(format!(
        "the stored `{}` node `{}` is not canonical: the front end rebuilds it as `{}`",
        op.0.name(),
        stored(),
        spelled_param(ctx, rebuilt)
    ))
}

#[cfg(test)]
pub(crate) mod tests;
