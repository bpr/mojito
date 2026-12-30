//! The parameter-expression attribute, `kgen.param_expr`: a payload uniqued in
//! a Pliron context.
//!
//! Pliron attributes are boxed values, not uniqued as MLIR's are, so the
//! uniquing lives in the payload: [`ParamAttr`] holds a [`ParamKey`], and
//! every child expression is a key too, so equal subexpressions share one
//! payload. Upstream has one attribute class per node kind; here each
//! [`PayloadNode`] variant names the class it stands for (step 5 of
//! `docs/pliron-future.md`).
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
//! two keys. A parameter is replaced by
//! [`parameter_evaluator`](crate::kgen::parameter_evaluator), which asks a
//! [`parameter_evaluation_context`](crate::kgen::parameter_evaluation_context)
//! the queries the elaborator answers.

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, attr_interface_impl, format,
    pliron_attr,
};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use mojito_types::param_expr::{
    ParamId, ParamOp, ParamRef, ReflectQuery, TypeNameForm, UNBOUND_BINDER_PREFIX,
};
use mojito_types::types::TrivialLifecycle;

use crate::display::source;
use crate::lit::origin::OriginKey;
use crate::spelled::spelled_leaf;

pub mod boolean;
pub mod comparison;
pub mod conversion;
pub mod domain;
pub mod dtype;
pub mod generator;
pub mod list;
pub mod literal;
pub mod memory;
pub mod operator;
pub mod order;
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

/// One parameter expression's node in a Pliron context. Equal keys of one
/// context are one payload; keys of two contexts never compare, and a
/// clone into another context re-interns.
pub type ParamKey = Uniqued<ParamPayload>;

/// A parameter expression carried on an operation or a type.
#[pliron_attr(name = "kgen.param_expr", format = "$0", verifier = "succ")]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct ParamAttr(pub ParamKey);

impl ParamAttr {
    /// The payload this attribute names in `ctx`.
    pub fn payload<'c>(&self, ctx: &'c Context) -> &'c ParamPayload {
        self.0.get(ctx)
    }

    /// The constant `value` of the type `ty`.
    pub fn constant(ctx: &Context, ty: TypeHandle, value: PayloadValue) -> Self {
        Self(value::constant(ctx, ty, value))
    }

    /// The value this attribute is; `None` for an expression.
    pub fn value<'c>(&self, ctx: &'c Context) -> Option<&'c PayloadValue> {
        self.payload(ctx).node.as_constant()
    }

    /// The same node typed `ty`.
    #[must_use]
    pub fn retyped(&self, ctx: &Context, ty: TypeHandle) -> Self {
        let node = self.payload(ctx).node.clone();
        Self(Uniqued::new(ctx, ParamPayload { ty, node }))
    }
}

/// Upstream's expression attributes are typed, each by its node's type.
#[attr_interface_impl]
impl TypedAttrInterface for ParamAttr {
    fn get_type(&self, ctx: &Context) -> TypeHandle {
        self.payload(ctx).ty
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

/// The node kinds, each documented with the upstream attribute it stands for.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadNode {
    /// The value's own attribute ([`PayloadValue`]).
    Constant(PayloadValue),
    /// `#kgen.param.decl.ref`.
    DeclRef(PayloadBinder),
    /// `#kgen.param.index.ref`.
    #[format("`<` $depth `, ` $index `>`")]
    IndexRef { depth: u32, index: u32 },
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
        lifecycle: PayloadLifecycle,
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
    /// `#kgen.unknown`: a slot inference has not solved.
    Unsolved,
    /// `#kgen.unknown`: a reserved typed hole, with its process-local
    /// token.
    #[format("`<` $kind `, ` $token `>`")]
    Hole { kind: PayloadHole, token: u64 },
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
            Self::Constant(_)
            | Self::DeclRef(_)
            | Self::IndexRef { .. }
            | Self::TypeShape(_)
            | Self::Origin(_)
            | Self::Unsolved
            | Self::Hole { .. } => Vec::new(),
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

/// A [`TrivialLifecycle`].
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadLifecycle {
    Movable,
    Copyable,
    Deinitable,
}

impl PayloadLifecycle {
    /// The lifecycle as the dialects hold it.
    pub const fn from_lifecycle(lifecycle: TrivialLifecycle) -> Self {
        match lifecycle {
            TrivialLifecycle::Movable => Self::Movable,
            TrivialLifecycle::Copyable => Self::Copyable,
            TrivialLifecycle::Deinitable => Self::Deinitable,
        }
    }

    pub const fn lifecycle(self) -> TrivialLifecycle {
        match self {
            Self::Movable => TrivialLifecycle::Movable,
            Self::Copyable => TrivialLifecycle::Copyable,
            Self::Deinitable => TrivialLifecycle::Deinitable,
        }
    }
}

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

impl PayloadReflect {
    /// The query the check asks by this one.
    pub fn query(&self) -> ReflectQuery {
        match self {
            Self::IsStruct => ReflectQuery::IsStruct,
            Self::FieldCount => ReflectQuery::FieldCount,
            Self::FieldNames => ReflectQuery::FieldNames,
            Self::FieldTypes => ReflectQuery::FieldTypes,
            Self::FieldIndex(name) => ReflectQuery::FieldIndex(name.clone()),
            Self::FieldNamed(name) => ReflectQuery::FieldNamed(name.clone()),
            Self::TypeName(form) => ReflectQuery::TypeName(match form {
                PayloadTypeName::Name { qualified_builtins } => TypeNameForm::Name {
                    qualified_builtins: *qualified_builtins,
                },
                PayloadTypeName::Base => TypeNameForm::Base,
                PayloadTypeName::Unqualified => TypeNameForm::Unqualified,
            }),
        }
    }
}

/// A [`TypeNameForm`].
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadTypeName {
    #[format("`<` $qualified_builtins `>`")]
    Name {
        qualified_builtins: bool,
    },
    Base,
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

/// A [`PackPredicateRef`].
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadPackPredicate {
    Trivial(PayloadLifecycle),
    Alias(String),
}

/// Which slot a hole stands for.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadHole {
    Unknown,
    Unbound,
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

/// Visit `key` and every parameter below it ([`PayloadNode::operands`]), each
/// before its own. The parameters within its types are not visited
/// ([`parameter_references`](super::parameter_evaluator::parameter_references)
/// reads those).
pub fn visit(ctx: &Context, key: ParamKey, visitor: &mut dyn FnMut(ParamKey)) {
    visitor(key);
    for operand in key.get(ctx).node.operands() {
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
    let PayloadNode::Op { op, operands } = &key.get(ctx).node else {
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
