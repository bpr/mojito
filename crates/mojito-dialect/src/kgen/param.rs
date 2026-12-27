//! The parameter-expression attribute, `kgen.param_expr`: a front-end
//! [`ParamExpr`] re-homed as a payload uniqued in a Pliron context.
//!
//! Pliron attributes are boxed values, not uniqued as MLIR's are, so the
//! uniquing lives in the payload: [`ParamAttr`] holds a [`ParamKey`], and
//! every child expression is a key too, so equal subexpressions share one
//! payload. Upstream has one attribute class per node kind; here each
//! [`PayloadNode`] variant names the class it stands for, and the classes
//! arrive as their own attributes when the payload replaces `ParamKind`
//! (step 5 of `docs/pliron-future.md`).
//!
//! Identity is finer than `ParamExpr` equality: a struct value's spelling,
//! a binder's name, and a type's decorations are all kept, so an export is
//! the node imported, spelled as it was.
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
//! Import saves the node as it is; export rebuilds it raw
//! ([`ParamContext::decode`](mojito_types::param_expr::ParamContext::decode), upstream's builder for its generated parser)
//! and folds nothing.

use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, attr_interface_impl, format,
    pliron_attr,
};
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;
use pliron::{input_err_noloc, input_error_noloc};

use mojito_types::param_expr::{
    HoleKind, MetaTy, PackQuery, ParamExpr, ParamId, ParamKind, ParamOp, ParamRef, ReflectQuery,
    Spelling, TypeNameForm,
};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{PackPredicateRef, TrivialLifecycle};

use crate::kgen::types::{ParamListType, TypeType};
use crate::lit::origin::{OriginKey, export_origin, import_origin};
use crate::mojito::{MetaDictEntry, MetaDictType, MetaListType, MetaSetType, MetaTupleType};
use crate::spelled::spelled_leaf;
use crate::types::{ExportContext, dyn_cast, export_type, import_type, isa};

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
pub mod scalar;
pub mod string;
pub mod struct_value;
pub mod target;
pub mod type_value;
pub mod value;

use value::{PayloadValue, export_value, import_value};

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
    /// The declaration of `binder` with the meta-type `meta`.
    pub fn new(ctx: &Context, binder: &ParamRef, meta: &MetaTy) -> Result<Self> {
        Ok(Self {
            binder: PayloadBinder::from_ref(binder),
            ty: import_meta(ctx, meta)?,
        })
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
    /// The node's [`MetaTy`] as its one Pliron type: `kgen.type` for a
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

    pub(crate) fn reference(&self) -> Result<ParamRef> {
        let Ok(slot) = usize::try_from(self.slot) else {
            return input_err_noloc!("binder slot {} is beyond this host's usize", self.slot);
        };
        Ok(ParamRef {
            id: ParamId::new(&self.owner, slot),
            name: self.name.as_str().into(),
        })
    }
}

/// The node kinds, one per [`ParamKind`], each documented with the
/// upstream attribute it stands for.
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

    /// The parameters directly below this node, in the order
    /// [`ParamExpr::operands`] lists them. The parameters within its types
    /// are none.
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
    pub(crate) const fn from_lifecycle(lifecycle: TrivialLifecycle) -> Self {
        match lifecycle {
            TrivialLifecycle::Movable => Self::Movable,
            TrivialLifecycle::Copyable => Self::Copyable,
            TrivialLifecycle::Deinitable => Self::Deinitable,
        }
    }

    pub(crate) const fn lifecycle(self) -> TrivialLifecycle {
        match self {
            Self::Movable => TrivialLifecycle::Movable,
            Self::Copyable => TrivialLifecycle::Copyable,
            Self::Deinitable => TrivialLifecycle::Deinitable,
        }
    }
}

/// A [`ReflectQuery`].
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
    fn from_query(query: &ReflectQuery) -> Self {
        match query {
            ReflectQuery::IsStruct => Self::IsStruct,
            ReflectQuery::FieldCount => Self::FieldCount,
            ReflectQuery::FieldNames => Self::FieldNames,
            ReflectQuery::FieldTypes => Self::FieldTypes,
            ReflectQuery::FieldIndex(name) => Self::FieldIndex(name.clone()),
            ReflectQuery::FieldNamed(name) => Self::FieldNamed(name.clone()),
            ReflectQuery::TypeName(form) => Self::TypeName(match form {
                TypeNameForm::Name { qualified_builtins } => PayloadTypeName::Name {
                    qualified_builtins: *qualified_builtins,
                },
                TypeNameForm::Base => PayloadTypeName::Base,
                TypeNameForm::Unqualified => PayloadTypeName::Unqualified,
            }),
        }
    }

    fn query(&self) -> ReflectQuery {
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

/// A [`PackQuery`].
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

impl PayloadPackQuery {
    fn import(ctx: &Context, query: &PackQuery) -> Result<Self> {
        Ok(match query {
            PackQuery::Length => Self::Length,
            PackQuery::Conforms(name) => Self::Conforms(name.clone()),
            PackQuery::Predicate { predicate, all } => Self::Predicate {
                predicate: PayloadPackPredicate::import(predicate),
                all: *all,
            },
            PackQuery::Contains(element) => Self::Contains(import_key(ctx, element)?),
            PackQuery::IndexOf(element) => Self::IndexOf(import_key(ctx, element)?),
        })
    }

    fn export(&self, ctx: &Context, params: &ExportContext) -> Result<PackQuery> {
        Ok(match self {
            Self::Length => PackQuery::Length,
            Self::Conforms(name) => PackQuery::Conforms(name.clone()),
            Self::Predicate { predicate, all } => PackQuery::Predicate {
                predicate: predicate.export(),
                all: *all,
            },
            Self::Contains(element) => PackQuery::Contains(export_key(ctx, params, *element)?),
            Self::IndexOf(element) => PackQuery::IndexOf(export_key(ctx, params, *element)?),
        })
    }
}

/// A [`PackPredicateRef`].
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadPackPredicate {
    Trivial(PayloadLifecycle),
    Alias(String),
}

impl PayloadPackPredicate {
    pub(crate) fn import(predicate: &PackPredicateRef) -> Self {
        match predicate {
            PackPredicateRef::Trivial(lifecycle) => {
                Self::Trivial(PayloadLifecycle::from_lifecycle(*lifecycle))
            }
            PackPredicateRef::Alias(name) => Self::Alias(name.clone()),
        }
    }

    pub(crate) fn export(&self) -> PackPredicateRef {
        match self {
            Self::Trivial(lifecycle) => PackPredicateRef::Trivial(lifecycle.lifecycle()),
            Self::Alias(name) => PackPredicateRef::Alias(name.clone()),
        }
    }
}

/// A [`HoleKind`].
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadHole {
    Unknown,
    Unbound,
}

impl PayloadHole {
    const fn from_kind(kind: HoleKind) -> Self {
        match kind {
            HoleKind::Unknown => Self::Unknown,
            HoleKind::Unbound => Self::Unbound,
        }
    }

    const fn kind(self) -> HoleKind {
        match self {
            Self::Unknown => HoleKind::Unknown,
            Self::Unbound => HoleKind::Unbound,
        }
    }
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

/// Save `expr` in `ctx`, children first, as it is: nothing is folded or
/// re-canonicalized.
pub fn import_param(ctx: &Context, expr: &ParamExpr) -> Result<ParamAttr> {
    import_key(ctx, expr).map(ParamAttr)
}

/// Rebuild the expression `attr` names into `params`, raw.
///
/// Export goes through [`ParamContext::decode`](mojito_types::param_expr::ParamContext::decode): every spelling, binder
/// name, and decoration survives, and nothing folds. An operator node must be
/// a fixed point of [`operator::rebuild`], over its own operands, as every
/// node the canonical constructors built is. One that is not is refused
/// rather than given another identity.
pub fn export_param(ctx: &Context, params: &ExportContext, attr: &ParamAttr) -> Result<ParamExpr> {
    export_key(ctx, params, attr.0)
}

/// `key` as a diagnostic spells it.
pub(crate) fn spelled_param(ctx: &Context, key: ParamKey) -> String {
    export_key(ctx, &ExportContext::default(), key).map_or_else(
        |_| ParamAttr(key).disp(ctx).to_string(),
        |key| key.to_string(),
    )
}

pub(crate) fn import_key(ctx: &Context, expr: &ParamExpr) -> Result<ParamKey> {
    let node = match expr.kind() {
        ParamKind::Constant(value) => PayloadNode::Constant(import_value(ctx, value)?),
        ParamKind::DeclRef(reference) => PayloadNode::DeclRef(PayloadBinder::from_ref(reference)),
        ParamKind::IndexRef { depth, index } => PayloadNode::IndexRef {
            depth: *depth,
            index: *index,
        },
        ParamKind::Op { op, operands } => PayloadNode::Op {
            op: PayloadOp(*op),
            operands: import_keys(ctx, operands)?,
        },
        ParamKind::Identical(left, right) => {
            PayloadNode::Identical(import_key(ctx, left)?, import_key(ctx, right)?)
        }
        ParamKind::Conforms {
            subject,
            trait_name,
        } => PayloadNode::Conforms {
            subject: import_key(ctx, subject)?,
            trait_name: trait_name.clone(),
        },
        ParamKind::Trivial { lifecycle, subject } => PayloadNode::Trivial {
            lifecycle: PayloadLifecycle::from_lifecycle(*lifecycle),
            subject: import_key(ctx, subject)?,
        },
        ParamKind::TypeShape(ty) => PayloadNode::TypeShape(import_type(ctx, ty)?),
        ParamKind::Origin(origin) => PayloadNode::Origin(import_origin(ctx, origin)?),
        ParamKind::Select { elements, index } => PayloadNode::Select {
            elements: elements
                .iter()
                .map(|ty| import_type(ctx, ty))
                .collect::<Result<_>>()?,
            index: import_key(ctx, index)?,
        },
        ParamKind::ListGet { list, index } => PayloadNode::ListGet {
            list: import_key(ctx, list)?,
            index: import_key(ctx, index)?,
        },
        ParamKind::Field { base, name } => PayloadNode::Field {
            base: import_key(ctx, base)?,
            name: name.clone(),
        },
        ParamKind::Reflect { subject, query } => PayloadNode::Reflect {
            subject: import_key(ctx, subject)?,
            query: PayloadReflect::from_query(query),
        },
        ParamKind::TypeMember {
            subject,
            name,
            args,
        } => PayloadNode::TypeMember {
            subject: import_key(ctx, subject)?,
            name: name.clone(),
            args: import_keys(ctx, args)?,
        },
        ParamKind::PackQuery { pack, query } => PayloadNode::PackQuery {
            pack: import_key(ctx, pack)?,
            query: PayloadPackQuery::import(ctx, query)?,
        },
        ParamKind::Apply { function, args } => PayloadNode::Apply {
            function: function.as_str().to_string(),
            args: import_keys(ctx, args)?,
        },
        ParamKind::ListTabulate { count, element } => PayloadNode::ListTabulate {
            count: import_key(ctx, count)?,
            element: import_key(ctx, element)?,
        },
        ParamKind::ListConcat { lists } => PayloadNode::ListConcat {
            lists: import_keys(ctx, lists)?,
        },
        ParamKind::ListLiteral { elements } => PayloadNode::ListLiteral {
            elements: import_keys(ctx, elements)?,
        },
        ParamKind::BindParams { generator, args } => PayloadNode::BindParams {
            generator: import_key(ctx, generator)?,
            args: args
                .iter()
                .map(|arg| {
                    arg.as_ref().map_or(Ok(PayloadSlot::Unbound), |arg| {
                        import_key(ctx, arg).map(PayloadSlot::Bound)
                    })
                })
                .collect::<Result<_>>()?,
        },
        ParamKind::StructValue { fields, spelling } => PayloadNode::StructValue {
            fields: fields
                .iter()
                .map(|(name, value)| {
                    Ok(PayloadField {
                        name: name.clone(),
                        value: import_key(ctx, value)?,
                    })
                })
                .collect::<Result<_>>()?,
            spelling: import_key(ctx, &spelling.0)?,
        },
        ParamKind::Unsolved => PayloadNode::Unsolved,
        ParamKind::Hole { kind, token } => PayloadNode::Hole {
            kind: PayloadHole::from_kind(*kind),
            token: *token,
        },
    };
    let ty = import_meta(ctx, expr.meta())?;
    Ok(Uniqued::new(ctx, ParamPayload { ty, node }))
}

pub(crate) fn export_key(
    ctx: &Context,
    params: &ExportContext,
    key: ParamKey,
) -> Result<ParamExpr> {
    if let Some(exported) = params.exprs.borrow().get(&key) {
        return Ok(exported.clone());
    }
    let decoded = decode_key(ctx, params, key)?;
    canonical_operator(ctx, key).map_err(|finding| input_error_noloc!("{finding}"))?;
    params.exprs.borrow_mut().insert(key, decoded.clone());
    Ok(decoded)
}

/// Whether the operator `key` stores, when it stores one, is the one its
/// constructor builds: the finding that it is not, in words. Any other node
/// is.
pub(crate) fn canonical_operator(ctx: &Context, key: ParamKey) -> std::result::Result<(), String> {
    let PayloadNode::Op { op, operands } = &key.get(ctx).node else {
        return Ok(());
    };
    let stored = || {
        decode_key(ctx, &ExportContext::default(), key).map_or_else(
            |_| ParamAttr(key).disp(ctx).to_string(),
            |stored| stored.to_string(),
        )
    };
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

/// The expression `key` holds, whether or not its operator is canonical
/// ([`canonical_operator`]), over exported operands.
fn decode_key(ctx: &Context, params: &ExportContext, key: ParamKey) -> Result<ParamExpr> {
    let payload = key.get(ctx);
    let meta = export_meta(ctx, params, payload.ty)?;
    let child = |key: &ParamKey| export_key(ctx, params, *key);
    let kind = match &payload.node {
        PayloadNode::Constant(value) => ParamKind::Constant(export_value(ctx, params, value)?),
        PayloadNode::DeclRef(binder) => ParamKind::DeclRef(binder.reference()?),
        PayloadNode::IndexRef { depth, index } => ParamKind::IndexRef {
            depth: *depth,
            index: *index,
        },
        PayloadNode::Op { op, operands } => ParamKind::Op {
            op: op.0,
            operands: export_keys(ctx, params, operands)?,
        },
        PayloadNode::Identical(left, right) => ParamKind::Identical(child(left)?, child(right)?),
        PayloadNode::Conforms {
            subject,
            trait_name,
        } => ParamKind::Conforms {
            subject: child(subject)?,
            trait_name: trait_name.clone(),
        },
        PayloadNode::Trivial { lifecycle, subject } => ParamKind::Trivial {
            lifecycle: lifecycle.lifecycle(),
            subject: child(subject)?,
        },
        PayloadNode::TypeShape(ty) => ParamKind::TypeShape(export_type(ctx, params, *ty)?),
        PayloadNode::Origin(origin) => ParamKind::Origin(export_origin(ctx, params, *origin)?),
        PayloadNode::Select { elements, index } => ParamKind::Select {
            elements: elements
                .iter()
                .map(|ty| export_type(ctx, params, *ty))
                .collect::<Result<_>>()?,
            index: child(index)?,
        },
        PayloadNode::ListGet { list, index } => ParamKind::ListGet {
            list: child(list)?,
            index: child(index)?,
        },
        PayloadNode::Field { base, name } => ParamKind::Field {
            base: child(base)?,
            name: name.clone(),
        },
        PayloadNode::Reflect { subject, query } => ParamKind::Reflect {
            subject: child(subject)?,
            query: query.query(),
        },
        PayloadNode::TypeMember {
            subject,
            name,
            args,
        } => ParamKind::TypeMember {
            subject: child(subject)?,
            name: name.clone(),
            args: export_keys(ctx, params, args)?,
        },
        PayloadNode::PackQuery { pack, query } => ParamKind::PackQuery {
            pack: child(pack)?,
            query: query.export(ctx, params)?,
        },
        PayloadNode::Apply { function, args } => ParamKind::Apply {
            function: SymbolRef::new(function.as_str()),
            args: export_keys(ctx, params, args)?,
        },
        PayloadNode::ListTabulate { count, element } => ParamKind::ListTabulate {
            count: child(count)?,
            element: child(element)?,
        },
        PayloadNode::ListConcat { lists } => ParamKind::ListConcat {
            lists: export_keys(ctx, params, lists)?,
        },
        PayloadNode::ListLiteral { elements } => ParamKind::ListLiteral {
            elements: export_keys(ctx, params, elements)?,
        },
        PayloadNode::BindParams { generator, args } => ParamKind::BindParams {
            generator: child(generator)?,
            args: args
                .iter()
                .map(|slot| match slot {
                    PayloadSlot::Bound(arg) => child(arg).map(Some),
                    PayloadSlot::Unbound => Ok(None),
                })
                .collect::<Result<_>>()?,
        },
        PayloadNode::StructValue { fields, spelling } => ParamKind::StructValue {
            fields: fields
                .iter()
                .map(|field| Ok((field.name.clone(), child(&field.value)?)))
                .collect::<Result<_>>()?,
            spelling: Spelling(child(spelling)?),
        },
        PayloadNode::Unsolved => ParamKind::Unsolved,
        PayloadNode::Hole { kind, token } => ParamKind::Hole {
            kind: kind.kind(),
            token: *token,
        },
    };
    Ok(params.params.decode(meta, kind))
}

fn import_keys(ctx: &Context, exprs: &[ParamExpr]) -> Result<Vec<ParamKey>> {
    exprs.iter().map(|expr| import_key(ctx, expr)).collect()
}

fn export_keys(ctx: &Context, params: &ExportContext, keys: &[ParamKey]) -> Result<Vec<ParamExpr>> {
    keys.iter()
        .map(|key| export_key(ctx, params, *key))
        .collect()
}

/// The one type `meta` is. Only `MetaTy::value`'s canonical spelling
/// imports: a `Value` holding a type of types or a parameter list would
/// share its type with `Type` or `ParamList`, so it is refused by name.
fn import_meta(ctx: &Context, meta: &MetaTy) -> Result<TypeHandle> {
    let list = |metas: &[MetaTy]| {
        metas
            .iter()
            .map(|meta| import_meta(ctx, meta))
            .collect::<Result<Vec<_>>>()
    };
    Ok(match meta {
        MetaTy::Value(ty) if !meta.is_canonical() => {
            return input_err_noloc!(
                "the meta-type `{meta}` is not canonical: `MetaTy::value` spells a `{ty}` value as `{}`",
                MetaTy::value(ty.clone())
            );
        }
        MetaTy::Value(ty) => import_type(ctx, ty)?,
        MetaTy::Type => TypeType::get(ctx).into(),
        MetaTy::Trait(ty) => import_type(ctx, ty)?,
        MetaTy::ParamList(element) => ParamListType::get(ctx, import_meta(ctx, element)?).into(),
        MetaTy::Tuple(elements) => MetaTupleType::get(ctx, list(elements)?).into(),
        MetaTy::List(elements) => MetaListType::get(ctx, list(elements)?).into(),
        MetaTy::Set(elements) => MetaSetType::get(ctx, list(elements)?).into(),
        MetaTy::Dict(entries) => MetaDictType::get(
            ctx,
            entries
                .iter()
                .map(|(key, value)| {
                    Ok(MetaDictEntry {
                        key: import_meta(ctx, key)?,
                        value: import_meta(ctx, value)?,
                    })
                })
                .collect::<Result<_>>()?,
        )
        .into(),
    })
}

/// The meta-type `ty` is: the inverse of [`import_meta`], every other type
/// a value domain.
pub(crate) fn export_meta(ctx: &Context, params: &ExportContext, ty: TypeHandle) -> Result<MetaTy> {
    let list = |tys: &[TypeHandle]| {
        tys.iter()
            .map(|ty| export_meta(ctx, params, *ty))
            .collect::<Result<Vec<_>>>()
    };
    let meta = if isa::<TypeType>(ctx, ty) {
        MetaTy::Type
    } else if isa::<crate::lit::types::TraitType>(ctx, ty) {
        MetaTy::Trait(export_type(ctx, params, ty)?)
    } else if let Some(held) = dyn_cast::<ParamListType>(ctx, ty) {
        MetaTy::ParamList(Box::new(export_meta(ctx, params, held.0)?))
    } else if let Some(held) = dyn_cast::<MetaTupleType>(ctx, ty) {
        MetaTy::Tuple(list(&held.0)?)
    } else if let Some(held) = dyn_cast::<MetaListType>(ctx, ty) {
        MetaTy::List(list(&held.0)?)
    } else if let Some(held) = dyn_cast::<MetaSetType>(ctx, ty) {
        MetaTy::Set(list(&held.0)?)
    } else if let Some(held) = dyn_cast::<MetaDictType>(ctx, ty) {
        MetaTy::Dict(
            held.0
                .iter()
                .map(|entry| {
                    Ok((
                        export_meta(ctx, params, entry.key)?,
                        export_meta(ctx, params, entry.value)?,
                    ))
                })
                .collect::<Result<_>>()?,
        )
    } else {
        // A trait-valued binder's type (`+Self.Trait`) types a selected
        // type, which no canonical `Value` holds.
        let exported = export_type(ctx, params, ty)?;
        MetaTy::trait_typed(exported.clone()).unwrap_or(MetaTy::Value(exported))
    };
    Ok(meta)
}

#[cfg(test)]
mod tests;
