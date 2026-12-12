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
//! Construction, folding, and replacement stay with [`ParamContext`].
//! Import saves the node as it is; export rebuilds it raw
//! ([`ParamContext::decode`], upstream's builder for its generated parser)
//! and folds nothing.

use pliron::context::Context;
use pliron::derive::{
    CloneAttributeIntoContext, CloneIntoContext, StableHash, format, pliron_attr,
};
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;
use pliron::{input_err_noloc, input_error_noloc};

use mojito_types::origin::Origin;
use mojito_types::param_expr::{
    HoleKind, MetaTy, PackQuery, ParamContext, ParamExpr, ParamId, ParamKind, ParamOp, ParamRef,
    ReflectQuery, Spelling, TypeNameForm,
};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{PackPredicateRef, TrivialLifecycle};

use crate::carrier::{Encoded, MirTyType};
use crate::spelled::spelled_leaf;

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
}

/// One node: its meta-type and its kind.
#[format("`<` $meta ` | ` $node `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct ParamPayload {
    pub meta: PayloadMeta,
    pub node: PayloadNode,
}

/// A [`MetaTy`]. Upstream's expression attribute is typed; until every
/// meta-type has a Pliron type (R3047), the meta-type is this payload.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadMeta {
    Value(TypeHandle),
    Type,
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    Tuple(Vec<Self>),
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    List(Vec<Self>),
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    Dict(Vec<PayloadMetaEntry>),
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    Set(Vec<Self>),
    /// The one element meta-type of a parameter list.
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    ParamList(Vec<Self>),
}

/// A dictionary meta-type's key and value meta-types.
#[format("$key `: ` $value")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadMetaEntry {
    pub key: PayloadMeta,
    pub value: PayloadMeta,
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
    fn from_ref(reference: &ParamRef) -> Self {
        Self {
            owner: reference.id.owner.to_string(),
            slot: reference.id.slot as u64,
            name: reference.name.to_string(),
        }
    }

    fn reference(&self) -> Result<ParamRef> {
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
    /// The `lit` origin attributes (`#lit.static.origin`, `#lit.any.origin`,
    /// `#lit.origin.set`, …), an encoded leaf until that family lands.
    Origin(Encoded<Origin>),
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
    const fn from_lifecycle(lifecycle: TrivialLifecycle) -> Self {
        match lifecycle {
            TrivialLifecycle::Movable => Self::Movable,
            TrivialLifecycle::Copyable => Self::Copyable,
            TrivialLifecycle::Deinitable => Self::Deinitable,
        }
    }

    const fn lifecycle(self) -> TrivialLifecycle {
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
                predicate: match predicate {
                    PackPredicateRef::Trivial(lifecycle) => {
                        PayloadPackPredicate::Trivial(PayloadLifecycle::from_lifecycle(*lifecycle))
                    }
                    PackPredicateRef::Alias(name) => PayloadPackPredicate::Alias(name.clone()),
                },
                all: *all,
            },
            PackQuery::Contains(element) => Self::Contains(import_key(ctx, element)?),
            PackQuery::IndexOf(element) => Self::IndexOf(import_key(ctx, element)?),
        })
    }

    fn export(&self, ctx: &Context, params: &ParamContext) -> Result<PackQuery> {
        Ok(match self {
            Self::Length => PackQuery::Length,
            Self::Conforms(name) => PackQuery::Conforms(name.clone()),
            Self::Predicate { predicate, all } => PackQuery::Predicate {
                predicate: match predicate {
                    PayloadPackPredicate::Trivial(lifecycle) => {
                        PackPredicateRef::Trivial(lifecycle.lifecycle())
                    }
                    PayloadPackPredicate::Alias(name) => PackPredicateRef::Alias(name.clone()),
                },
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
/// re-canonicalized. A type holding a parameter hole has no encoding and
/// is refused by name.
///
/// Must not run inside a package's type-section encoding scope
/// (`mojito_types::type_section`), where a type encodes as a section index.
pub fn import_param(ctx: &Context, expr: &ParamExpr) -> Result<ParamAttr> {
    import_key(ctx, expr).map(ParamAttr)
}

/// Rebuild the expression `attr` names into `params`, raw.
///
/// Export goes through [`ParamContext::decode`]: every spelling, binder
/// name, and decoration survives, and nothing folds. An operator node must be a fixed point of
/// [`ParamContext::rebuild`], as every node the canonical constructors
/// built is; one that is not is refused rather than given another identity.
pub fn export_param(ctx: &Context, params: &ParamContext, attr: &ParamAttr) -> Result<ParamExpr> {
    export_key(ctx, params, attr.0)
}

fn import_key(ctx: &Context, expr: &ParamExpr) -> Result<ParamKey> {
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
        ParamKind::TypeShape(ty) => PayloadNode::TypeShape(MirTyType::handle(ctx, ty)?),
        ParamKind::Origin(origin) => PayloadNode::Origin(Encoded::new(origin)?),
        ParamKind::Select { elements, index } => PayloadNode::Select {
            elements: elements
                .iter()
                .map(|ty| MirTyType::handle(ctx, ty))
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
    let meta = import_meta(ctx, expr.meta())?;
    Ok(Uniqued::new(ctx, ParamPayload { meta, node }))
}

fn import_keys(ctx: &Context, exprs: &[ParamExpr]) -> Result<Vec<ParamKey>> {
    exprs.iter().map(|expr| import_key(ctx, expr)).collect()
}

fn export_key(ctx: &Context, params: &ParamContext, key: ParamKey) -> Result<ParamExpr> {
    let payload = key.get(ctx);
    let meta = export_meta(ctx, params, &payload.meta)?;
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
        PayloadNode::TypeShape(ty) => ParamKind::TypeShape(export_ty(ctx, params, *ty)?),
        PayloadNode::Origin(origin) => ParamKind::Origin(origin.decode()?),
        PayloadNode::Select { elements, index } => ParamKind::Select {
            elements: elements
                .iter()
                .map(|ty| export_ty(ctx, params, *ty))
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
    let decoded = params.decode(meta, kind);
    if let ParamKind::Op { op, operands } = decoded.kind() {
        let rebuilt = params
            .rebuild(*op, operands)
            .map_err(|error| input_error_noloc!("`{decoded}` does not rebuild: {error}"))?;
        if rebuilt != decoded {
            return input_err_noloc!(
                "the stored `{}` node `{decoded}` is not canonical: the front end rebuilds it as `{rebuilt}`",
                op.name()
            );
        }
    }
    Ok(decoded)
}

fn export_keys(ctx: &Context, params: &ParamContext, keys: &[ParamKey]) -> Result<Vec<ParamExpr>> {
    keys.iter()
        .map(|key| export_key(ctx, params, *key))
        .collect()
}

/// The MIR type `handle` stands for, interned in `params`.
fn export_ty(
    ctx: &Context,
    params: &ParamContext,
    handle: TypeHandle,
) -> Result<mojito_types::types::Ty> {
    MirTyType::ty(ctx, handle).map(|ty| params.intern_ty(&ty))
}

fn import_meta(ctx: &Context, meta: &MetaTy) -> Result<PayloadMeta> {
    let list = |metas: &[MetaTy]| {
        metas
            .iter()
            .map(|meta| import_meta(ctx, meta))
            .collect::<Result<Vec<_>>>()
    };
    Ok(match meta {
        MetaTy::Value(ty) => PayloadMeta::Value(MirTyType::handle(ctx, ty)?),
        MetaTy::Type => PayloadMeta::Type,
        MetaTy::Tuple(elements) => PayloadMeta::Tuple(list(elements)?),
        MetaTy::List(elements) => PayloadMeta::List(list(elements)?),
        MetaTy::Dict(entries) => PayloadMeta::Dict(
            entries
                .iter()
                .map(|(key, value)| {
                    Ok(PayloadMetaEntry {
                        key: import_meta(ctx, key)?,
                        value: import_meta(ctx, value)?,
                    })
                })
                .collect::<Result<_>>()?,
        ),
        MetaTy::Set(elements) => PayloadMeta::Set(list(elements)?),
        MetaTy::ParamList(element) => PayloadMeta::ParamList(vec![import_meta(ctx, element)?]),
    })
}

fn export_meta(ctx: &Context, params: &ParamContext, meta: &PayloadMeta) -> Result<MetaTy> {
    let list = |metas: &[PayloadMeta]| {
        metas
            .iter()
            .map(|meta| export_meta(ctx, params, meta))
            .collect::<Result<Vec<_>>>()
    };
    Ok(match meta {
        PayloadMeta::Value(ty) => MetaTy::Value(export_ty(ctx, params, *ty)?),
        PayloadMeta::Type => MetaTy::Type,
        PayloadMeta::Tuple(elements) => MetaTy::Tuple(list(elements)?),
        PayloadMeta::List(elements) => MetaTy::List(list(elements)?),
        PayloadMeta::Dict(entries) => MetaTy::Dict(
            entries
                .iter()
                .map(|entry| {
                    Ok((
                        export_meta(ctx, params, &entry.key)?,
                        export_meta(ctx, params, &entry.value)?,
                    ))
                })
                .collect::<Result<_>>()?,
        ),
        PayloadMeta::Set(elements) => MetaTy::Set(list(elements)?),
        PayloadMeta::ParamList(element) => match element.as_slice() {
            [element] => MetaTy::ParamList(Box::new(export_meta(ctx, params, element)?)),
            _ => return input_err_noloc!("a parameter list has one element meta-type"),
        },
    })
}

#[cfg(test)]
mod tests;
