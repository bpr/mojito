//! The canonical order of parameter expressions, read from their structure.
//!
//! [`compare`] is upstream's `ParameterAttr::compare`: two nodes of one kind
//! order by their sub-elements and two types by the names of their Pliron
//! types and then by theirs, never by printed text, an address, an
//! allocation order, or a source location.
//!
//! What a node holds is a [`Term`], which an [`Order`] opens one node at a
//! time. [`ExprOrder`] opens a [`ParamExpr`], and `mojito-dialect` opens the
//! parameter attribute the same way, so the two forms of one parameter order
//! alike. A part that identity leaves out (a binder's spelling, a struct
//! value's and a display's, a callable type's transfer effects) is no part
//! of a term.

use std::cmp::Ordering;

use mojito_ast::ast::ArgConvention;
use mojito_common::literal::{FloatLiteral, IntLiteral};

use super::{MetaTy, PackQuery, ParamExpr, ParamKind, ParamRef, ReflectQuery, TypeNameForm};
use crate::ct::{CtLane, CtValue, FuncSymbolRef};
use crate::origin::{
    CallableEnvironment, CaptureAccess, ElementIndex, Mutability, Origin, OriginSeg,
    ProjectionOperand, RefSig, RefTy, SigMutability, SigOrigin,
};
use crate::types::{
    AddressSpaceSlot, ArraySize, CallableDefault, ConstraintOperand, DependentType, FuncTy,
    GeneratorTy, GenericConstraint, LitOriginMut, OriginKind, OriginMutability, PackPredicateRef,
    ParamDecl, SimdDtype, SimdWidth, TrivialLifecycle, Ty, TyArg, TyKind,
};

/// What one part of a node holds, as the order reads it.
#[derive(Debug, Clone)]
pub enum Term<N> {
    /// A number, a flag, or the number of a form among its alternatives.
    Number(i128),
    Int(IntLiteral),
    Float(FloatLiteral),
    Text(String),
    /// The parts of one form in order, compared in order.
    Parts(Vec<Self>),
    /// A list of any length: the shorter list comes first, as upstream
    /// orders two lists of sub-elements.
    List(Vec<Self>),
    /// A node opened only when it differs from its counterpart.
    Node(N),
}

/// How the nodes of one representation are read by [`compare`].
pub trait Order {
    /// A parameter expression or a type.
    type Node;

    /// Whether the two nodes are one, decided without opening either.
    fn same(&self, left: &Self::Node, right: &Self::Node) -> bool;

    /// The parts of `node`.
    fn open(&self, node: &Self::Node) -> Term<Self::Node>;
}

/// The order of `left` and `right`: `Equal` exactly when no part that
/// identity reads tells them apart.
pub fn compare<O: Order>(order: &O, left: &O::Node, right: &O::Node) -> Ordering {
    if order.same(left, right) {
        return Ordering::Equal;
    }
    compare_terms(order, &order.open(left), &order.open(right))
}

/// The order of two parts, as [`compare`] orders the nodes holding them.
pub fn compare_terms<O: Order>(order: &O, left: &Term<O::Node>, right: &Term<O::Node>) -> Ordering {
    const fn tag<N>(term: &Term<N>) -> u8 {
        match term {
            Term::Number(_) => 0,
            Term::Int(_) => 1,
            Term::Float(_) => 2,
            Term::Text(_) => 3,
            Term::Parts(_) => 4,
            Term::List(_) => 5,
            Term::Node(_) => 6,
        }
    }
    let each = |left: &[Term<O::Node>], right: &[Term<O::Node>]| {
        left.iter()
            .zip(right)
            .map(|(left, right)| compare_terms(order, left, right))
            .find(|ordering| ordering.is_ne())
            .unwrap_or_else(|| left.len().cmp(&right.len()))
    };
    match (left, right) {
        (Term::Number(left), Term::Number(right)) => left.cmp(right),
        (Term::Int(left), Term::Int(right)) => left.cmp(right),
        (Term::Float(left), Term::Float(right)) => left.cmp(right),
        (Term::Text(left), Term::Text(right)) => left.cmp(right),
        (Term::Parts(left), Term::Parts(right)) => each(left, right),
        (Term::List(left), Term::List(right)) => {
            left.len().cmp(&right.len()).then_with(|| each(left, right))
        }
        (Term::Node(left), Term::Node(right)) => compare(order, left, right),
        _ => tag(left).cmp(&tag(right)),
    }
}

/// `value` as the order reads a form's number, flag, or tag.
pub fn number<N>(value: impl Into<i128>) -> Term<N> {
    Term::Number(value.into())
}

/// `text` as the order reads it.
pub fn text<N>(value: &str) -> Term<N> {
    Term::Text(value.to_string())
}

/// `values`, each read by `term`, as one list.
pub fn list<N, T>(values: impl IntoIterator<Item = T>, term: impl FnMut(T) -> Term<N>) -> Term<N> {
    Term::List(values.into_iter().map(term).collect())
}

/// An optional part, an absent one first.
pub fn optional<N>(value: Option<Term<N>>) -> Term<N> {
    Term::List(value.into_iter().collect())
}

/// The form numbered `tag` over `parts`.
pub fn form<N, const COUNT: usize>(tag: u8, parts: [Term<N>; COUNT]) -> Term<N> {
    Term::Parts(std::iter::once(number(tag)).chain(parts).collect())
}

/// A type of the Pliron type `name` over `parts`.
pub fn typed<N, const COUNT: usize>(name: &str, parts: [Term<N>; COUNT]) -> Term<N> {
    Term::Parts(std::iter::once(text(name)).chain(parts).collect())
}

/// An integer constant: every integer form orders by value, and two equal
/// values by `form`.
pub fn integer<N>(value: IntLiteral, form: u8) -> Term<N> {
    Term::Parts(vec![number(INTEGER), Term::Int(value), number(form)])
}

/// The number [`integer`] gives every integer constant, below every other
/// constant's.
pub const INTEGER: u8 = 0;

/// A node of the front end's representation.
#[derive(Debug, Clone)]
pub enum ExprNode {
    Param(ParamExpr),
    Type(Ty),
    /// A meta-type, read as the one Pliron type it is.
    Meta(MetaTy),
}

/// The order over [`ParamExpr`]s and [`Ty`]s.
pub struct ExprOrder;

impl Order for ExprOrder {
    type Node = ExprNode;

    fn same(&self, left: &ExprNode, right: &ExprNode) -> bool {
        match (left, right) {
            (ExprNode::Param(left), ExprNode::Param(right)) => left == right,
            (ExprNode::Type(left), ExprNode::Type(right)) => left == right,
            (ExprNode::Meta(left), ExprNode::Meta(right)) => left == right,
            _ => false,
        }
    }

    fn open(&self, node: &ExprNode) -> Part {
        match node {
            ExprNode::Param(expr) => expr_term(expr),
            ExprNode::Type(ty) => type_term(ty),
            ExprNode::Meta(meta) => meta_term(meta),
        }
    }
}

type Part = Term<ExprNode>;

fn param(expr: &ParamExpr) -> Part {
    Term::Node(ExprNode::Param(expr.clone()))
}

fn ty(ty: &Ty) -> Part {
    Term::Node(ExprNode::Type(ty.clone()))
}

fn kind(kind: TyKind) -> Part {
    Term::Node(ExprNode::Type(kind.into()))
}

fn meta(meta: &MetaTy) -> Part {
    Term::Node(ExprNode::Meta(meta.clone()))
}

fn index<N>(value: usize) -> Term<N> {
    number(value as u64)
}

fn binder(reference: &ParamRef) -> Part {
    Term::Parts(vec![text(&reference.id.owner), index(reference.id.slot)])
}

/// A node by its kind, its payload, and its type.
fn expr_term(expr: &ParamExpr) -> Part {
    let mut parts = vec![number(expr.rank())];
    match expr.kind() {
        ParamKind::Constant(value) => parts.push(value_term(value)),
        ParamKind::DeclRef(reference) => parts.push(binder(reference)),
        ParamKind::IndexRef { depth, index } => parts.extend([number(*depth), number(*index)]),
        ParamKind::Op { op, operands } => parts.extend([
            number(*op as u8),
            Term::Parts(operands.iter().map(param).collect()),
        ]),
        ParamKind::Identical(left, right) => parts.extend([param(left), param(right)]),
        ParamKind::Conforms {
            subject,
            trait_name,
        } => parts.extend([param(subject), text(trait_name)]),
        ParamKind::Trivial { lifecycle, subject } => {
            parts.extend([lifecycle_term(*lifecycle), param(subject)]);
        }
        ParamKind::TypeShape(shape) => parts.push(ty(shape)),
        ParamKind::Origin(origin) => parts.push(origin_term(origin)),
        ParamKind::Select { elements, index } => {
            parts.extend([list(elements, ty), param(index)]);
        }
        ParamKind::ListGet { list, index } => parts.extend([param(list), param(index)]),
        // Upstream compares two extractions by their fields' names first.
        ParamKind::Field { base, name } => parts.extend([text(name), param(base)]),
        ParamKind::Reflect { subject, query } => {
            parts.extend([param(subject), reflect_term(query)]);
        }
        ParamKind::TypeMember {
            subject,
            name,
            args,
        } => parts.extend([param(subject), text(name), list(args, param)]),
        ParamKind::PackQuery { pack, query } => parts.extend([param(pack), pack_term(query)]),
        ParamKind::Apply { function, args } => parts.extend([
            text(function.as_str()),
            Term::Parts(args.iter().map(param).collect()),
        ]),
        ParamKind::ListTabulate { count, element } => {
            parts.extend([param(count), param(element)]);
        }
        ParamKind::ListConcat { lists } => parts.push(list(lists, param)),
        ParamKind::ListLiteral { elements } => parts.push(list(elements, param)),
        ParamKind::BindParams { generator, args } => parts.extend([
            param(generator),
            list(args, |arg| optional(arg.as_ref().map(param))),
        ]),
        ParamKind::StructValue { fields, .. } => parts.push(Term::Parts(
            fields
                .iter()
                .map(|(name, value)| Term::Parts(vec![text(name), param(value)]))
                .collect(),
        )),
        ParamKind::Unsolved => {}
        ParamKind::Hole { kind, token } => parts.extend([number(*kind as u8), number(*token)]),
    }
    parts.push(meta(expr.meta()));
    Term::Parts(parts)
}

fn lifecycle_term<N>(lifecycle: TrivialLifecycle) -> Term<N> {
    number(lifecycle as u8)
}

fn reflect_term<N>(query: &ReflectQuery) -> Term<N> {
    match query {
        ReflectQuery::IsStruct => form(0, []),
        ReflectQuery::FieldCount => form(1, []),
        ReflectQuery::FieldNames => form(2, []),
        ReflectQuery::FieldTypes => form(3, []),
        ReflectQuery::FieldIndex(name) => form(4, [text(name)]),
        ReflectQuery::FieldNamed(name) => form(5, [text(name)]),
        ReflectQuery::TypeName(TypeNameForm::Name { qualified_builtins }) => {
            form(6, [number(*qualified_builtins)])
        }
        ReflectQuery::TypeName(TypeNameForm::Base) => form(7, []),
        ReflectQuery::TypeName(TypeNameForm::Unqualified) => form(8, []),
    }
}

fn pack_term(query: &PackQuery) -> Part {
    match query {
        PackQuery::Length => form(0, []),
        PackQuery::Conforms(name) => form(1, [text(name)]),
        PackQuery::Predicate { predicate, all } => {
            form(2, [predicate_term(predicate), number(*all)])
        }
        PackQuery::Contains(element) => form(3, [param(element)]),
        PackQuery::IndexOf(element) => form(4, [param(element)]),
    }
}

fn predicate_term<N>(predicate: &PackPredicateRef) -> Term<N> {
    match predicate {
        PackPredicateRef::Trivial(lifecycle) => form(0, [lifecycle_term(*lifecycle)]),
        PackPredicateRef::Alias(name) => form(1, [text(name)]),
    }
}

/// A constant: exact integers by value across their forms, any other by its
/// form and then its payload, a float by the order of its bits.
fn value_term(value: &CtValue) -> Part {
    match value {
        CtValue::Int(value) => integer((*value).into(), 0),
        CtValue::UInt(value) => integer((*value).into(), 1),
        CtValue::Index(value) => integer((*value).into(), 2),
        CtValue::IntLiteral(value) => integer(value.clone(), 3),
        CtValue::Float(bits) => form(1, [number(*bits)]),
        CtValue::FloatLiteral(value) => form(2, [Term::Float(value.clone())]),
        CtValue::Bool(value) => form(3, [number(*value)]),
        CtValue::None => form(4, []),
        CtValue::Str(value) => form(5, [text(value)]),
        CtValue::Tuple(values) => form(6, [list(values, value_term)]),
        CtValue::List(values) => form(7, [list(values, value_term)]),
        CtValue::Dict { entries, .. } => form(
            8,
            [list(entries, |(key, value)| {
                Term::Parts(vec![value_term(key), value_term(value)])
            })],
        ),
        CtValue::Set { elements, .. } => form(9, [list(elements, value_term)]),
        CtValue::Dtype(dtype) => form(10, [number(dtype.code())]),
        CtValue::Simd { dtype, lanes } => form(
            11,
            [
                number(dtype.code()),
                list(lanes, |lane| match lane {
                    CtLane::Int(value) => form(0, [number(*value)]),
                    CtLane::Float(bits) => form(1, [number(*bits)]),
                    CtLane::Bool(value) => form(2, [number(*value)]),
                }),
            ],
        ),
        CtValue::Struct { name, fields } => form(
            12,
            [
                text(name.as_str()),
                list(fields, |(name, value)| {
                    Term::Parts(vec![text(name), value_term(value)])
                }),
            ],
        ),
        CtValue::Variant {
            alternatives,
            index: selected,
            payload,
        } => form(
            13,
            [
                list(alternatives, ty),
                index(*selected),
                optional(payload.as_deref().map(value_term)),
            ],
        ),
        CtValue::Pointer { memory, offset } => form(
            14,
            [
                optional(
                    memory
                        .as_ref()
                        .map(|slots| list(slots, |slot| optional(slot.as_ref().map(value_term)))),
                ),
                number(*offset),
            ],
        ),
        CtValue::StoreToMem(referent) => form(15, [value_term(referent)]),
        CtValue::Type(value) => form(16, [ty(value)]),
        CtValue::Trait(traits) => form(17, [list(traits, |name| text(name))]),
        CtValue::KgenString(value) => form(18, [text(value)]),
        CtValue::PopIntLiteral(value) => form(19, [Term::Int(value.clone())]),
        CtValue::PopFloatLiteral(value) => form(20, [Term::Float(value.clone())]),
        CtValue::MlirAttr(value) => form(21, [text(value)]),
        CtValue::KgenTarget(target) => form(
            22,
            [
                text(&target.triple),
                text(&target.stdlib_plugin),
                text(&target.arch),
                text(&target.features),
                text(&target.data_layout),
                number(target.index_bit_width),
                number(target.simd_bit_width),
            ],
        ),
        CtValue::PopArray { element, elements } => {
            form(23, [ty(element), list(elements, value_term)])
        }
        // Upstream compares two generators by their bodies.
        CtValue::Generator(generator) => form(
            24,
            [
                param(&generator.body),
                kind(TyKind::Generator(Box::new(GeneratorTy {
                    params: generator.params.clone(),
                    result: generator.result(),
                }))),
            ],
        ),
        CtValue::FuncSymbol(symbol) => form(25, symbol_parts(symbol)),
        CtValue::RemovedArg => form(26, []),
    }
}

fn symbol_parts(function: &FuncSymbolRef) -> [Part; 2] {
    [
        text(function.symbol.as_str()),
        list(&function.arguments, argument_term),
    ]
}

fn argument_term(argument: &TyArg) -> Part {
    match argument {
        TyArg::Ty(argument) => form(0, [ty(argument)]),
        TyArg::Val(argument) => form(1, [param(argument)]),
        TyArg::Origin(origin, kind) => form(
            2,
            [
                origin_term(origin),
                number(match kind {
                    OriginKind::Origin => 0_u8,
                    OriginKind::Set => 1,
                }),
            ],
        ),
    }
}

/// A meta-type, as the one type an attribute of it has.
fn meta_term(held: &MetaTy) -> Part {
    match held {
        MetaTy::Value(ty) | MetaTy::Trait(ty) => type_term(ty),
        MetaTy::Type => typed("kgen.type", []),
        MetaTy::ParamList(element) => typed("kgen.param_list", [meta(element)]),
        MetaTy::Tuple(elements) => typed("mojito.meta_tuple", [list(elements, meta)]),
        MetaTy::List(elements) => typed("mojito.meta_list", [list(elements, meta)]),
        MetaTy::Set(elements) => typed("mojito.meta_set", [list(elements, meta)]),
        MetaTy::Dict(entries) => typed(
            "mojito.meta_dict",
            [list(entries, |(key, value)| {
                Term::Parts(vec![meta(key), meta(value)])
            })],
        ),
    }
}

/// A type: the name of its Pliron type, then the parts that type holds.
fn type_term(held: &Ty) -> Part {
    match held.kind() {
        TyKind::None => typed("kgen.none", []),
        TyKind::Never => typed("kgen.never", []),
        TyKind::KgenString => typed("kgen.string", []),
        TyKind::KgenDtype => typed("kgen.dtype", []),
        TyKind::KgenDeferred => typed("kgen.deferred", []),
        TyKind::KgenTarget => typed("kgen.target", []),
        TyKind::TypeType => typed("kgen.type", []),
        TyKind::PopIntLiteral => typed("pop.int_literal", []),
        TyKind::PopFloatLiteral => typed("pop.float_literal", []),
        TyKind::LitOriginSet => typed("lit.origin_set", []),
        TyKind::Index => typed("mojito.index", []),
        TyKind::Infer => typed("mojito.infer", []),
        TyKind::I1 => typed("builtin.integer", [number(1)]),
        TyKind::Ui8 => typed("builtin.integer", [number(8)]),
        TyKind::Struct(symbol, arguments) => typed(
            "lit.struct",
            [text(symbol.as_str()), list(arguments, argument_term)],
        ),
        TyKind::KgenSimd { dtype, width } => typed(
            "kgen.simd",
            [
                width_term(width),
                match dtype {
                    SimdDtype::Known(dtype) => form(0, [number(dtype.code())]),
                    SimdDtype::Expr(expr) => form(2, [param(expr)]),
                },
            ],
        ),
        TyKind::KgenAddressSimd { width } => typed("kgen.simd", [width_term(width), form(1, [])]),
        TyKind::KgenPointer {
            element,
            address_space,
        } => typed("kgen.pointer", [ty(element), space_term(address_space)]),
        TyKind::Ref(RefTy {
            referent,
            origin,
            mutability,
            address_space,
        }) => typed(
            "lit.ref",
            [
                ty(referent),
                origin_term(origin),
                kind(TyKind::LitOrigin(origin_mut(mutability))),
                space_term(address_space),
            ],
        ),
        TyKind::LitRefPack {
            elements,
            origin,
            mutability,
        } => typed(
            "lit.ref_pack",
            [
                list(elements, ty),
                origin_term(origin),
                kind(TyKind::LitOrigin(origin_mut(mutability))),
            ],
        ),
        TyKind::Param {
            binder: reference,
            bounds,
            callable_bound,
            trait_param,
        } => typed(
            "kgen.param",
            [form(
                0,
                [
                    binder(reference),
                    list(bounds, |name| text(name)),
                    optional(callable_bound.as_ref().map(ty)),
                    optional(trait_param.as_deref().map(binder)),
                ],
            )],
        ),
        TyKind::SelfType => typed("kgen.param", [form(1, [])]),
        TyKind::Assoc { base, name, args } => typed(
            "kgen.param",
            [form(2, [ty(base), text(name), list(args, argument_term)])],
        ),
        TyKind::Dependent(DependentType::Parameter(expr)) => {
            typed("kgen.param", [form(3, [param(expr)])])
        }
        TyKind::PopArray { size, element } => typed(
            "pop.array",
            [
                match size {
                    ArraySize::Known(size) => form(0, [number(*size)]),
                    ArraySize::Expr(expr) => form(1, [param(expr)]),
                },
                ty(element),
            ],
        ),
        TyKind::Tuple(elements) => typed("kgen.struct", [list(elements, ty)]),
        TyKind::Variant(elements) => typed("kgen.variant", [list(elements, ty)]),
        TyKind::ParamList(element) => typed("kgen.param_list", [ty(element)]),
        TyKind::Trait(traits) => typed("lit.trait", [list(traits, |name| text(name))]),
        TyKind::AnyTrait(traits) => typed("lit.meta", [kind(TyKind::Trait(traits.clone()))]),
        TyKind::AnyStruct(inner) => typed("lit.meta", [ty(inner)]),
        TyKind::LitOrigin(LitOriginMut::Known(mutable)) => {
            typed("lit.origin", [form(0, [number(*mutable)])])
        }
        TyKind::LitOrigin(LitOriginMut::Expr(expr)) => {
            typed("lit.origin", [form(1, [param(expr)])])
        }
        TyKind::RuntimePack(elements) => typed("mojito.runtime_pack", [list(elements, ty)]),
        TyKind::VariadicPack(element) => typed("mojito.variadic_pack", [ty(element)]),
        TyKind::ComptimeList(element) => typed("mojito.comptime_list", [ty(element)]),
        TyKind::Func(func) => func_term(func),
        TyKind::GenericFunc(generic) => typed(
            "kgen.generator",
            [
                list(&generic.decls, decl_term),
                kind(TyKind::Func(Box::new(generic.func.clone()))),
            ],
        ),
        TyKind::Generator(generator) => typed(
            "kgen.generator",
            [list(&generator.params, decl_term), ty(&generator.result)],
        ),
        // An overload set has no Pliron type.
        TyKind::Overload(members) => typed("overload", [list(members, ty)]),
    }
}

fn width_term(width: &SimdWidth) -> Part {
    match width {
        SimdWidth::Known(width) => form(0, [number(*width)]),
        SimdWidth::Expr(expr) => form(1, [param(expr)]),
    }
}

fn space_term(space: &AddressSpaceSlot) -> Part {
    match space {
        AddressSpaceSlot::Known(space) => form(0, [number(*space)]),
        AddressSpaceSlot::Expr(expr) => form(1, [param(expr)]),
    }
}

/// The mutability slot of the `!lit.origin<m>` a reference's origin has.
fn origin_mut(mutability: &Mutability) -> LitOriginMut {
    mutability.known().map_or_else(
        || LitOriginMut::Expr(mutability.mut_argument()),
        LitOriginMut::Known,
    )
}

fn origin_term(origin: &Origin) -> Part {
    let mutable = |mutable: bool| kind(TyKind::LitOrigin(LitOriginMut::Known(mutable)));
    match origin {
        Origin::Param(id) => form(0, [number(id.0)]),
        Origin::SelfParam => form(1, []),
        Origin::Place(place) => form(2, [number(place.root.0), path_term(&place.path)]),
        Origin::Of(id) => form(3, [number(id.0)]),
        Origin::Static => form(4, []),
        Origin::Projected(base, path) => form(5, [origin_term(base), path_term(path)]),
        Origin::Union(members) => form(6, [list(members, origin_term)]),
        Origin::Untracked { mutable: held } => form(7, [mutable(*held)]),
        Origin::UnsafeAny { mutable: held } => form(8, [mutable(*held)]),
        Origin::MutCast(operand, mutability) => form(
            9,
            [
                origin_term(operand),
                kind(TyKind::LitOrigin(mutability.clone())),
            ],
        ),
        Origin::Unbound => form(10, []),
    }
}

/// A projection's steps, compared from its base outward.
fn path_term(path: &[OriginSeg]) -> Part {
    Term::Parts(path.iter().map(segment_term).collect())
}

fn segment_term(segment: &OriginSeg) -> Part {
    match segment {
        OriginSeg::Field(name) => form(0, [text(name)]),
        OriginSeg::AnyIndex => form(1, []),
        OriginSeg::Element(ElementIndex::Known(value)) => form(2, [form(0, [number(*value)])]),
        OriginSeg::Element(ElementIndex::Expr(expr)) => form(2, [form(1, [param(expr)])]),
        OriginSeg::Element(ElementIndex::Binder(slot)) => form(2, [form(2, [index(*slot)])]),
        OriginSeg::Interior(ProjectionOperand::Known(tag)) => form(3, [form(0, [text(tag)])]),
        OriginSeg::Interior(ProjectionOperand::Expr(expr)) => form(3, [form(1, [param(expr)])]),
        OriginSeg::Interior(ProjectionOperand::Binder(slot)) => form(3, [form(2, [index(*slot)])]),
        OriginSeg::Subtree => form(4, []),
    }
}

fn contract_term(contract: &RefSig) -> Part {
    Term::Parts(vec![
        signature_term(&contract.origin),
        match &contract.mutability {
            SigMutability::Immutable => form(0, []),
            SigMutability::Mutable => form(1, []),
            SigMutability::BoolParam(slot) => form(2, [index(*slot)]),
            SigMutability::Infer => form(3, []),
        },
        space_term(&contract.address_space),
    ])
}

fn signature_term(origin: &SigOrigin) -> Part {
    match origin {
        SigOrigin::Self_ => form(0, []),
        SigOrigin::Param(slot) => form(1, [index(*slot)]),
        SigOrigin::Bound(origin) => form(2, [origin_term(origin)]),
        SigOrigin::Static => form(3, []),
        SigOrigin::Untracked { mutable } => form(4, [number(*mutable)]),
        SigOrigin::UnsafeAny { mutable } => form(5, [number(*mutable)]),
        SigOrigin::Projected(base, path) => form(6, [signature_term(base), path_term(path)]),
        SigOrigin::Union(members) => form(7, [list(members, signature_term)]),
        SigOrigin::Infer => form(8, []),
        SigOrigin::Carried(carried) => form(9, [ty(carried)]),
    }
}

/// How an argument is passed, and which collector it is, in the order of
/// the dialect's `PassingKind` and `VariadicKind`.
const POS_OR_KW: u8 = 0;
const POS: u8 = 1;
const KW: u8 = 2;
const IMPLICIT: u8 = 3;
const INFERRED: u8 = 4;
const NOT_VARARG: u8 = 0;
const POS_VARARG: u8 = 1;
const PACK_VARARG: u8 = 2;
const KW_VARARG: u8 = 3;

/// The name upstream gives a raising function's implicit error argument.
const ERROR_ARG: &str = "__error__";

/// An argument's convention, in the order of the dialect's
/// `PayloadConvention`.
const fn convention_number(convention: Option<ArgConvention>) -> u8 {
    match convention {
        None => 0,
        Some(ArgConvention::Imm) => 1,
        Some(ArgConvention::Mut) => 2,
        Some(ArgConvention::Ref) => 3,
        Some(ArgConvention::Var) => 4,
        Some(ArgConvention::Deinit) => 5,
        Some(ArgConvention::Out) => 6,
    }
}

const BYREF_ERROR: u8 = 7;

/// A function type as `!kgen.func` holds it: one input per argument, in call
/// order, a collector and the implicit error argument among them.
fn func_term(func: &FuncTy) -> Part {
    let input = |held: &Ty, name: &str, passing: u8, variadic: u8, default: bool, passed: u8| {
        Term::Parts(vec![
            ty(held),
            text(name),
            number(passing),
            number(variadic),
            number(default),
            number(passed),
        ])
    };
    let collector = |held: &Ty, variadic, convention| {
        input(
            held,
            "",
            POS_OR_KW,
            variadic,
            false,
            convention_number(convention),
        )
    };
    let count = func.params.len();
    let variadic_at = func.keyword_only.unwrap_or(count);
    let mut inputs = Vec::new();
    for at in 0..=count {
        if at == variadic_at
            && let Some(held) = &func.variadic
        {
            inputs.push(collector(held, POS_VARARG, func.variadic_convention));
        }
        if let Some(held) = func.params.get(at) {
            let passing = if func.positional_only.is_some_and(|end| at < end) {
                POS
            } else if func.keyword_only.is_some_and(|start| at >= start) {
                KW
            } else {
                POS_OR_KW
            };
            inputs.push(input(
                held,
                func.names.get(at).map_or("", String::as_str),
                passing,
                NOT_VARARG,
                func.required.get(at) == Some(&false),
                convention_number(func.conventions.get(at).copied().flatten()),
            ));
        }
    }
    if let Some(held) = &func.kw_variadic {
        inputs.push(collector(held, KW_VARARG, None));
    }
    if let Some(held) = &func.error {
        inputs.push(input(
            held,
            ERROR_ARG,
            IMPLICIT,
            NOT_VARARG,
            false,
            BYREF_ERROR,
        ));
    }
    typed(
        "kgen.func",
        [
            Term::List(inputs),
            ty(&func.ret),
            number(func.raises),
            match &func.environment {
                CallableEnvironment::Default => form(0, []),
                CallableEnvironment::Thin => form(1, []),
                CallableEnvironment::Capturing(captures) => form(
                    2,
                    [list(&captures.0, |capture| {
                        Term::Parts(vec![
                            origin_term(&capture.origin),
                            number(capture.access == CaptureAccess::Write),
                        ])
                    })],
                ),
            },
            list(&func.ref_params, |contract| {
                optional(contract.as_ref().map(contract_term))
            }),
            optional(func.ref_return.as_deref().map(contract_term)),
        ],
    )
}

/// A generator's declared parameter, as its input type, its pog, and what
/// the declaration keeps beyond those hold it.
fn decl_term(decl: &ParamDecl) -> Part {
    let passing = |infer_only: bool, keyword_only: bool| {
        number(if infer_only {
            INFERRED
        } else if keyword_only {
            KW
        } else {
            POS_OR_KW
        })
    };
    let variadic = |variadic: bool, kind: u8| number(if variadic { kind } else { NOT_VARARG });
    match decl {
        ParamDecl::Type {
            id,
            name,
            bounds,
            trait_param,
            callable_bound,
            default,
            infer_only,
            keyword_only,
            variadic: pack,
            constraints,
        } => form(
            0,
            [
                kind(TyKind::Trait(bounds.clone())),
                text(name),
                passing(*infer_only, *keyword_only),
                variadic(*pack, PACK_VARARG),
                optional(default.as_ref().map(ty)),
                text(&id.owner),
                index(id.slot),
                optional(trait_param.as_ref().map(binder)),
                optional(callable_bound.as_ref().map(ty)),
                list(constraints, constraint_term),
            ],
        ),
        ParamDecl::Value {
            id,
            name,
            ty: declared,
            default,
            callable_default,
            infer_only,
            keyword_only,
            variadic: pack,
            constraints,
        } => form(
            1,
            [
                ty(declared),
                text(name),
                passing(*infer_only, *keyword_only),
                variadic(*pack, POS_VARARG),
                optional(default.as_ref().map(param)),
                optional(callable_default.as_ref().map(callable_default_term)),
                text(&id.owner),
                index(id.slot),
                list(constraints, constraint_term),
            ],
        ),
        ParamDecl::Origin {
            id,
            name,
            origin,
            mutability,
            infer_only,
            keyword_only,
            lit,
            mlir_origin,
        } => form(
            2,
            [
                kind(match mutability {
                    OriginMutability::Fixed(mutable) => {
                        TyKind::LitOrigin(LitOriginMut::Known(*mutable))
                    }
                    OriginMutability::Binder(binder) => TyKind::LitOrigin(LitOriginMut::Expr(
                        Mutability::param(binder.clone()).mut_argument(),
                    )),
                    OriginMutability::Set => TyKind::LitOriginSet,
                }),
                text(name),
                passing(*infer_only, *keyword_only),
                text(&id.owner),
                index(id.slot),
                number(origin.0),
                number(*lit),
                optional(mlir_origin.map(|id| number(id.0))),
            ],
        ),
    }
}

fn callable_default_term(default: &CallableDefault) -> Part {
    match default {
        CallableDefault::Symbol(symbol) => form(0, symbol_parts(symbol)),
        CallableDefault::Parameter(reference) => form(1, [binder(reference)]),
        CallableDefault::If {
            condition,
            then_value,
            else_value,
        } => form(
            2,
            [
                param(condition),
                callable_default_term(then_value),
                callable_default_term(else_value),
            ],
        ),
    }
}

fn constraint_term(constraint: &GenericConstraint) -> Part {
    let pair = |tag, left: &ConstraintOperand, right: &ConstraintOperand| {
        form(tag, [operand_term(left), operand_term(right)])
    };
    match constraint {
        GenericConstraint::WithMessage(condition, message) => {
            form(0, [constraint_term(condition), text(message)])
        }
        GenericConstraint::Conforms {
            operand,
            trait_name,
        } => form(1, [operand_term(operand), text(trait_name)]),
        GenericConstraint::PackPredicate {
            operand,
            predicate,
            all,
        } => form(
            2,
            [
                operand_term(operand),
                predicate_term(predicate),
                number(*all),
            ],
        ),
        GenericConstraint::PackContains { operand, element } => pair(3, operand, element),
        GenericConstraint::Trivial(lifecycle, operand) => {
            form(4, [lifecycle_term(*lifecycle), operand_term(operand)])
        }
        GenericConstraint::Eq(left, right) => pair(5, left, right),
        GenericConstraint::Ne(left, right) => pair(6, left, right),
        GenericConstraint::Lt(left, right) => pair(7, left, right),
        GenericConstraint::Le(left, right) => pair(8, left, right),
        GenericConstraint::Gt(left, right) => pair(9, left, right),
        GenericConstraint::Ge(left, right) => pair(10, left, right),
        GenericConstraint::And(left, right) => {
            form(11, [constraint_term(left), constraint_term(right)])
        }
        GenericConstraint::Or(left, right) => {
            form(12, [constraint_term(left), constraint_term(right)])
        }
        GenericConstraint::Not(inner) => form(13, [constraint_term(inner)]),
        GenericConstraint::Bool(value) => form(14, [number(*value)]),
    }
}

fn operand_term(operand: &ConstraintOperand) -> Part {
    match operand {
        ConstraintOperand::Param(reference) => form(0, [binder(reference)]),
        ConstraintOperand::Value(value) => form(1, [value_term(value)]),
        ConstraintOperand::Type(held) => form(2, [ty(held)]),
        ConstraintOperand::PackLength(inner) => form(3, [operand_term(inner)]),
        ConstraintOperand::Values(inner) => form(4, [operand_term(inner)]),
        ConstraintOperand::Expr(expr) => form(5, [param(expr)]),
    }
}
