//! The canonical order of parameter attributes, upstream's
//! `ParameterAttr::compare`, over keys and type handles.
//!
//! A key's identity is finer than a parameter's: it keeps a binder's name and a
//! struct value's spelling. So a fold asks [`same`], never `==`, whether two
//! operands are one parameter.

use std::cmp::Ordering;

use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::{FunctionType, IntegerType};
use pliron::context::Context;
use pliron::printable::Printable;
use pliron::r#type::TypeHandle;

use mojito_common::literal::{FloatLiteral, IntLiteral};
use mojito_symbol::symbol::struct_template;

use super::value::{
    PayloadCell, PayloadLane, PayloadMemory, PayloadValue, float_literal, int_literal,
};
use super::{
    ParamKey, PayloadBinder, PayloadNode, PayloadPackPredicate, PayloadPackQuery, PayloadReflect,
    PayloadSlot, PayloadTypeName,
};
use crate::kgen::pog::{
    CallableDefaultKey, CallableDefaultPayload, ConstraintKey, ConstraintOwner, ConstraintPayload,
    DeclExtra, OptionalBinder, OptionalNumber, OptionalType, PayloadOperand, PogDefault,
    PogMetadata,
};
use crate::kgen::types as kgen;
use crate::lit::origin::{OriginKey, OriginPayload, PayloadIndex, PayloadTag, TypedOrigin};
use crate::lit::signature::PayloadEnvironment;
use crate::lit::{origin::PayloadSeg, types as lit};
use crate::mojito::{
    ComptimeListType, MetaListType, MetaTupleType, RuntimePackType, VariadicPackType,
};
use crate::pop::memory::pointer_struct;
use crate::pop::types as pop;
use crate::types::{PayloadAddressSpace, PayloadOriginKind, PayloadTyArg, dyn_cast};

/// The canonical order of two parameters of one context.
pub fn compare(ctx: &Context, left: ParamKey, right: ParamKey) -> Ordering {
    if left == right {
        return Ordering::Equal;
    }
    let (a, b) = (&left.get(ctx).node, &right.get(ctx).node);
    let quick = rank(a).cmp(&rank(b)).then_with(|| match (a, b) {
        (PayloadNode::DeclRef(a), PayloadNode::DeclRef(b)) => {
            (&a.owner, a.slot).cmp(&(&b.owner, b.slot))
        }
        _ => Ordering::Equal,
    });
    quick.then_with(|| compare_nodes(&KeyOrder::new(ctx), &Node::Param(left), &Node::Param(right)))
}

/// Whether two keys name one parameter.
pub fn same(ctx: &Context, left: ParamKey, right: ParamKey) -> bool {
    compare(ctx, left, right).is_eq()
}

/// Whether two constants hold one value, whatever types them.
pub fn same_value(ctx: &Context, left: &PayloadValue, right: &PayloadValue) -> bool {
    same_term(ctx, &value_term(ctx, left), &value_term(ctx, right))
}

/// Whether two handles are one type, as two parameters of them compare.
pub fn same_type(ctx: &Context, left: TypeHandle, right: TypeHandle) -> bool {
    compare_nodes(&KeyOrder::new(ctx), &Node::Type(left), &Node::Type(right)).is_eq()
}

/// Whether two origins are one, whatever spells the parameters they read.
pub fn same_origin(ctx: &Context, left: OriginKey, right: OriginKey) -> bool {
    left == right || same_term(ctx, &origin_term(ctx, left), &origin_term(ctx, right))
}

/// Whether two arguments of a struct type or a function's symbol are one.
pub fn same_argument(ctx: &Context, left: &PayloadTyArg, right: &PayloadTyArg) -> bool {
    same_term(ctx, &argument_term(ctx, left), &argument_term(ctx, right))
}

/// Whether two `where` constraints are one clause.
pub fn same_constraint(ctx: &Context, left: ConstraintKey, right: ConstraintKey) -> bool {
    compare_constraint(ctx, left, right).is_eq()
}

/// The canonical order of two `where` constraints.
pub fn compare_constraint(ctx: &Context, left: ConstraintKey, right: ConstraintKey) -> Ordering {
    if left == right {
        return Ordering::Equal;
    }
    let (left, right) = (constraint_term(ctx, left), constraint_term(ctx, right));
    compare_terms(&KeyOrder::new(ctx), &left, &right)
}

/// The canonical order of two operands of a `where` constraint.
pub fn compare_operand(ctx: &Context, left: &PayloadOperand, right: &PayloadOperand) -> Ordering {
    let (left, right) = (operand_term(ctx, left), operand_term(ctx, right));
    compare_terms(&KeyOrder::new(ctx), &left, &right)
}

/// Whether two handles are one type as a type comparison (`T == Int`)
/// decides it, a struct's backend instance (`Box$mono$…`) being the struct
/// it instantiates.
pub fn same_template(ctx: &Context, left: TypeHandle, right: TypeHandle) -> bool {
    let templates = KeyOrder {
        naming: Naming::Template,
        ..KeyOrder::new(ctx)
    };
    compare_nodes(&templates, &Node::Type(left), &Node::Type(right)).is_eq()
}

/// Whether two handles are one type after `LowerLIT`, so a load or store of one
/// through an address of the other needs no bitcast.
///
/// No origin is compared, a `!lit.ref` is the `!kgen.pointer` to its referent,
/// a `!lit.ref.pack` the `!kgen.struct` of its elements' pointers, and a
/// `Pointer` keeps of its mutability whether it is known to be mutable.
pub fn same_lowered(ctx: &Context, left: TypeHandle, right: TypeHandle) -> bool {
    let lowered = KeyOrder {
        naming: Naming::Lowered,
        ..KeyOrder::new(ctx)
    };
    compare_nodes(&lowered, &Node::Type(left), &Node::Type(right)).is_eq()
}

/// Whether two keys are one parameter after `LowerLIT`: [`same`], each type
/// they hold compared as [`same_lowered`] compares it.
pub fn same_lowered_param(ctx: &Context, left: ParamKey, right: ParamKey) -> bool {
    let lowered = KeyOrder {
        naming: Naming::Lowered,
        ..KeyOrder::new(ctx)
    };
    compare_nodes(&lowered, &Node::Param(left), &Node::Param(right)).is_eq()
}

/// The canonical order of two origin paths, step by step, a prefix first.
pub fn compare_paths(ctx: &Context, left: &[PayloadSeg], right: &[PayloadSeg]) -> Ordering {
    compare_terms(&KeyOrder::new(ctx), &path_term(left), &path_term(right))
}

/// Both operands of a commutative operator, in canonical order.
pub fn ordered(ctx: &Context, left: ParamKey, right: ParamKey) -> (ParamKey, ParamKey) {
    if compare(ctx, right, left).is_lt() {
        (right, left)
    } else {
        (left, right)
    }
}

/// The order over the keys and the type handles of one context.
struct KeyOrder<'c> {
    ctx: &'c Context,
    naming: Naming,
}

/// What a type is compared as.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Naming {
    /// Itself.
    Exact,
    /// Itself, a struct named by the template it instantiates.
    Template,
    /// What `LowerLIT` makes of it ([`same_lowered`]).
    Lowered,
}

impl<'c> KeyOrder<'c> {
    const fn new(ctx: &'c Context) -> Self {
        Self {
            ctx,
            naming: Naming::Exact,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Node {
    Param(ParamKey),
    Type(TypeHandle),
}

/// What one part of a node holds, as the order reads it.
#[derive(Clone)]
enum Term {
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
    Node(Node),
}

impl KeyOrder<'_> {
    /// The parts of `node`.
    fn open(&self, node: &Node) -> Term {
        match node {
            Node::Param(key) => key_term(self.ctx, *key),
            Node::Type(handle) => (self.naming == Naming::Lowered)
                .then(|| lowered_term(self.ctx, *handle))
                .flatten()
                .unwrap_or_else(|| type_term(self.ctx, *handle, self.naming == Naming::Template)),
        }
    }
}

/// The order of `left` and `right`: `Equal` exactly when no part that
/// identity reads tells them apart.
fn compare_nodes(order: &KeyOrder<'_>, left: &Node, right: &Node) -> Ordering {
    if left == right {
        return Ordering::Equal;
    }
    compare_terms(order, &order.open(left), &order.open(right))
}

/// The order of two parts, as [`compare_nodes`] orders the nodes holding them.
fn compare_terms(order: &KeyOrder<'_>, left: &Term, right: &Term) -> Ordering {
    const fn tag(term: &Term) -> u8 {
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
    let each = |left: &[Term], right: &[Term]| {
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
        (Term::Node(left), Term::Node(right)) => compare_nodes(order, left, right),
        _ => tag(left).cmp(&tag(right)),
    }
}

/// `value` as the order reads a form's number, flag, or tag.
fn number(value: impl Into<i128>) -> Term {
    Term::Number(value.into())
}

/// `text` as the order reads it.
fn text(value: &str) -> Term {
    Term::Text(value.to_string())
}

/// `values`, each read by `term`, as one list.
fn list<T>(values: impl IntoIterator<Item = T>, term: impl FnMut(T) -> Term) -> Term {
    Term::List(values.into_iter().map(term).collect())
}

/// An optional part, an absent one first.
fn optional(value: Option<Term>) -> Term {
    Term::List(value.into_iter().collect())
}

/// The form numbered `tag` over `parts`.
fn form<const COUNT: usize>(tag: u8, parts: [Term; COUNT]) -> Term {
    Term::Parts(std::iter::once(number(tag)).chain(parts).collect())
}

/// A type of the Pliron type `name` over `parts`.
fn typed<const COUNT: usize>(name: &str, parts: [Term; COUNT]) -> Term {
    Term::Parts(std::iter::once(text(name)).chain(parts).collect())
}

/// An integer constant: every integer form orders by value, and two equal
/// values by `form`.
fn integer(value: IntLiteral, form: u8) -> Term {
    Term::Parts(vec![number(INTEGER), Term::Int(value), number(form)])
}

/// The number [`integer`] gives every integer constant, below every other
/// constant's.
const INTEGER: u8 = 0;

fn same_term(ctx: &Context, left: &Term, right: &Term) -> bool {
    compare_terms(&KeyOrder::new(ctx), left, right).is_eq()
}

const fn param(key: ParamKey) -> Term {
    Term::Node(Node::Param(key))
}

const fn ty(handle: TypeHandle) -> Term {
    Term::Node(Node::Type(handle))
}

fn parts<const COUNT: usize>(parts: [Term; COUNT]) -> Term {
    Term::Parts(parts.into())
}

fn keys(keys: &[ParamKey]) -> Term {
    list(keys, |key| param(*key))
}

fn types(handles: &[TypeHandle]) -> Term {
    list(handles, |handle| ty(*handle))
}

fn names(names: &[String]) -> Term {
    list(names, |name| text(name))
}

fn binder(binder: &PayloadBinder) -> Term {
    parts([text(&binder.owner), number(binder.slot)])
}

const fn rank(node: &PayloadNode) -> u8 {
    match node {
        PayloadNode::Constant(_) => 0,
        PayloadNode::DeclRef(_) => 1,
        PayloadNode::IndexRef { .. } => 2,
        PayloadNode::Op { .. } => 3,
        PayloadNode::Identical(..) => 4,
        PayloadNode::Conforms { .. } => 5,
        PayloadNode::Trivial { .. } => 6,
        PayloadNode::TypeShape(_) => 7,
        PayloadNode::Select { .. } => 8,
        PayloadNode::ListGet { .. } => 9,
        PayloadNode::Reflect { .. } => 10,
        PayloadNode::PackQuery { .. } => 11,
        PayloadNode::Apply { .. } => 12,
        PayloadNode::Hole { .. } => 13,
        PayloadNode::Field { .. } => 14,
        PayloadNode::ListTabulate { .. } => 15,
        PayloadNode::ListConcat { .. } => 16,
        PayloadNode::TypeMember { .. } => 17,
        PayloadNode::BindParams { .. } => 18,
        PayloadNode::StructValue { .. } => 19,
        PayloadNode::Origin(_) => 20,
        PayloadNode::ListLiteral { .. } => 21,
        PayloadNode::Unsolved => 22,
    }
}

/// A node by its kind, its payload, and its type.
fn key_term(ctx: &Context, key: ParamKey) -> Term {
    let payload = key.get(ctx);
    let mut held = vec![number(rank(&payload.node))];
    match &payload.node {
        PayloadNode::Constant(value) => held.push(value_term(ctx, value)),
        PayloadNode::DeclRef(reference) => held.push(binder(reference)),
        PayloadNode::IndexRef { depth, index } => held.extend([number(*depth), number(*index)]),
        PayloadNode::Op { op, operands } => held.extend([
            number(op.0 as u8),
            Term::Parts(operands.iter().map(|key| param(*key)).collect()),
        ]),
        PayloadNode::Identical(left, right) => held.extend([param(*left), param(*right)]),
        PayloadNode::Conforms {
            subject,
            trait_name,
        } => held.extend([param(*subject), text(trait_name)]),
        PayloadNode::Trivial { lifecycle, subject } => {
            held.extend([number(*lifecycle as u8), param(*subject)]);
        }
        PayloadNode::TypeShape(shape) => held.push(ty(*shape)),
        PayloadNode::Origin(origin) => held.push(origin_term(ctx, *origin)),
        PayloadNode::Select { elements, index } => held.extend([types(elements), param(*index)]),
        PayloadNode::ListGet { list, index } => held.extend([param(*list), param(*index)]),
        PayloadNode::Field { base, name } => held.extend([text(name), param(*base)]),
        PayloadNode::Reflect { subject, query } => {
            held.extend([param(*subject), reflect_term(query)]);
        }
        PayloadNode::TypeMember {
            subject,
            name,
            args,
        } => held.extend([param(*subject), text(name), keys(args)]),
        PayloadNode::PackQuery { pack, query } => held.extend([param(*pack), pack_term(query)]),
        PayloadNode::Apply { function, args } => held.extend([
            text(function),
            Term::Parts(args.iter().map(|key| param(*key)).collect()),
        ]),
        PayloadNode::ListTabulate { count, element } => {
            held.extend([param(*count), param(*element)]);
        }
        PayloadNode::ListConcat { lists } => held.push(keys(lists)),
        PayloadNode::ListLiteral { elements } => held.push(keys(elements)),
        PayloadNode::BindParams { generator, args } => held.extend([
            param(*generator),
            list(args, |slot| {
                optional(match slot {
                    PayloadSlot::Bound(arg) => Some(param(*arg)),
                    PayloadSlot::Unbound => None,
                })
            }),
        ]),
        PayloadNode::StructValue { fields, .. } => held.push(Term::Parts(
            fields
                .iter()
                .map(|field| parts([text(&field.name), param(field.value)]))
                .collect(),
        )),
        PayloadNode::Unsolved => {}
        PayloadNode::Hole { kind, token } => held.extend([number(*kind as u8), number(*token)]),
    }
    held.push(ty(payload.ty));
    Term::Parts(held)
}

fn reflect_term(query: &PayloadReflect) -> Term {
    match query {
        PayloadReflect::IsStruct => form(0, []),
        PayloadReflect::FieldCount => form(1, []),
        PayloadReflect::FieldNames => form(2, []),
        PayloadReflect::FieldTypes => form(3, []),
        PayloadReflect::FieldIndex(name) => form(4, [text(name)]),
        PayloadReflect::FieldNamed(name) => form(5, [text(name)]),
        PayloadReflect::TypeName(PayloadTypeName::Name { qualified_builtins }) => {
            form(6, [number(*qualified_builtins)])
        }
        PayloadReflect::TypeName(PayloadTypeName::Base) => form(7, []),
        PayloadReflect::TypeName(PayloadTypeName::Unqualified) => form(8, []),
    }
}

fn pack_term(query: &PayloadPackQuery) -> Term {
    match query {
        PayloadPackQuery::Length => form(0, []),
        PayloadPackQuery::Conforms(name) => form(1, [text(name)]),
        PayloadPackQuery::Predicate { predicate, all } => {
            form(2, [predicate_term(predicate), number(*all)])
        }
        PayloadPackQuery::Contains(element) => form(3, [param(*element)]),
        PayloadPackQuery::IndexOf(element) => form(4, [param(*element)]),
    }
}

fn predicate_term(predicate: &PayloadPackPredicate) -> Term {
    match predicate {
        PayloadPackPredicate::Trivial(lifecycle) => form(0, [number(*lifecycle as u8)]),
        PayloadPackPredicate::Alias(name) => form(1, [text(name)]),
    }
}

/// An exact integer from its digits; text that is none, which import never
/// writes, by its spelling.
fn digits_term(digits: &str) -> Term {
    int_literal(digits).map_or_else(|_| text(digits), Term::Int)
}

fn exact_term(spelling: &str) -> Term {
    float_literal(spelling).map_or_else(|_| text(spelling), Term::Float)
}

fn value_term(ctx: &Context, value: &PayloadValue) -> Term {
    let values = |values: &[PayloadValue]| list(values, |value| value_term(ctx, value));
    match value {
        PayloadValue::Int(value) => integer((*value).into(), 0),
        PayloadValue::UInt(value) => integer((*value).into(), 1),
        PayloadValue::Index(value) => integer((*value).into(), 2),
        PayloadValue::IntLiteral(digits) => {
            parts([number(INTEGER), digits_term(digits), number(3)])
        }
        PayloadValue::Float(bits) => form(1, [number(*bits)]),
        PayloadValue::FloatLiteral(value) => form(2, [exact_term(value)]),
        PayloadValue::Bool(value) => form(3, [number(*value)]),
        PayloadValue::None => form(4, []),
        PayloadValue::Str(value) => form(5, [text(value)]),
        PayloadValue::Tuple(held) => form(6, [values(held)]),
        PayloadValue::List(held) => form(7, [values(held)]),
        PayloadValue::Dtype(dtype) => form(10, [number(dtype.0.code())]),
        PayloadValue::Simd { dtype, lanes } => form(
            11,
            [
                number(dtype.0.code()),
                list(lanes, |lane| match lane {
                    PayloadLane::Int(value) => form(0, [number(value.0)]),
                    PayloadLane::Float(bits) => form(1, [number(*bits)]),
                    PayloadLane::Bool(value) => form(2, [number(*value)]),
                }),
            ],
        ),
        PayloadValue::Struct { name, fields } => form(
            12,
            [
                text(name),
                list(fields, |field| {
                    parts([text(&field.name), value_term(ctx, &field.value)])
                }),
            ],
        ),
        PayloadValue::Variant {
            alternatives,
            index,
            payload,
        } => form(13, [types(alternatives), number(*index), values(payload)]),
        PayloadValue::Pointer { memory, offset } => form(
            14,
            [
                optional(match memory {
                    PayloadMemory::Dangling => None,
                    PayloadMemory::Slots(cells) => Some(list(cells, |cell| {
                        optional(match cell {
                            PayloadCell::Written(value) => Some(value_term(ctx, value)),
                            PayloadCell::Empty => None,
                        })
                    })),
                }),
                number(*offset),
            ],
        ),
        PayloadValue::StoreToMem(referent) => Term::Parts(
            std::iter::once(number(15))
                .chain(referent.iter().map(|value| value_term(ctx, value)))
                .collect(),
        ),
        PayloadValue::Type(handle) => form(16, [ty(*handle)]),
        PayloadValue::Trait(traits) => form(17, [names(traits)]),
        PayloadValue::KgenString(value) => form(18, [text(value)]),
        PayloadValue::PopIntLiteral(digits) => form(19, [digits_term(digits)]),
        PayloadValue::PopFloatLiteral(value) => form(20, [exact_term(value)]),
        PayloadValue::MlirAttr(value) => form(21, [text(value)]),
        PayloadValue::KgenTarget(target) => form(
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
        PayloadValue::PopArray { element, elements } => form(23, [ty(*element), values(elements)]),
        PayloadValue::Generator { ty: held, body } => form(24, [param(*body), ty(*held)]),
        PayloadValue::FuncSymbol { symbol, arguments } => {
            form(25, symbol_parts(ctx, symbol, arguments))
        }
        PayloadValue::RemovedArg => form(26, []),
    }
}

fn symbol_parts(ctx: &Context, symbol: &str, arguments: &[PayloadTyArg]) -> [Term; 2] {
    [text(symbol), arguments_term(ctx, arguments)]
}

fn arguments_term(ctx: &Context, arguments: &[PayloadTyArg]) -> Term {
    list(arguments, |argument| argument_term(ctx, argument))
}

fn argument_term(ctx: &Context, argument: &PayloadTyArg) -> Term {
    match argument {
        PayloadTyArg::Ty(handle) => form(0, [ty(*handle)]),
        PayloadTyArg::Val(key) => form(1, [param(*key)]),
        PayloadTyArg::Origin { origin, kind } => form(
            2,
            [
                origin_term(ctx, *origin),
                number(match kind {
                    PayloadOriginKind::Origin => 0_u8,
                    PayloadOriginKind::Set => 1,
                }),
            ],
        ),
    }
}

/// A type: its Pliron type's name, then the parts it holds. A struct is
/// named by its template where `templates` asks it.
fn type_term(ctx: &Context, handle: TypeHandle, templates: bool) -> Term {
    let name = handle.deref(ctx).get_type_id().to_string();
    let name = name.as_str();
    if let Some(held) = dyn_cast::<lit::StructType>(ctx, handle) {
        let symbol = if templates {
            struct_template(&held.symbol)
        } else {
            &held.symbol
        };
        typed(name, [text(symbol), arguments_term(ctx, &held.args)])
    } else if let Some(held) = dyn_cast::<kgen::SimdType>(ctx, handle) {
        typed(
            name,
            [
                match &held.width {
                    kgen::SimdWidthSlot::Known(width) => form(0, [number(*width)]),
                    kgen::SimdWidthSlot::Expr(key) => form(1, [param(*key)]),
                },
                match &held.dtype {
                    kgen::SimdDtypeSlot::Known(dtype) => form(0, [number(dtype.0.code())]),
                    kgen::SimdDtypeSlot::Address => form(1, []),
                    kgen::SimdDtypeSlot::Expr(key) => form(2, [param(*key)]),
                },
            ],
        )
    } else if let Some(held) = dyn_cast::<kgen::PointerType>(ctx, handle) {
        typed(name, [ty(held.element), space_term(&held.address_space)])
    } else if let Some(held) = dyn_cast::<lit::RefType>(ctx, handle) {
        let [origin, mutability] = typed_origin(ctx, &held.origin);
        typed(
            name,
            [
                ty(held.referent),
                origin,
                mutability,
                space_term(&held.address_space),
            ],
        )
    } else if let Some(held) = dyn_cast::<lit::RefPackType>(ctx, handle) {
        let [origin, mutability] = typed_origin(ctx, &held.origin);
        typed(name, [types(&held.elements), origin, mutability])
    } else if let Some(held) = dyn_cast::<kgen::ParamType>(ctx, handle) {
        typed(name, [body_term(ctx, &held.0)])
    } else if let Some(held) = dyn_cast::<pop::ArrayType>(ctx, handle) {
        typed(
            name,
            [
                match &held.size {
                    pop::ArraySizeSlot::Known(size) => form(0, [number(*size)]),
                    pop::ArraySizeSlot::Expr(key) => form(1, [param(*key)]),
                },
                ty(held.element),
            ],
        )
    } else if let Some(held) = dyn_cast::<kgen::StructType>(ctx, handle) {
        typed(name, [types(&held.0)])
    } else if let Some(held) = dyn_cast::<kgen::VariantType>(ctx, handle) {
        typed(name, [types(&held.0)])
    } else if let Some(held) = dyn_cast::<kgen::ParamListType>(ctx, handle) {
        typed(name, [ty(held.0)])
    } else if let Some(held) = dyn_cast::<lit::TraitType>(ctx, handle) {
        typed(name, [names(&held.0)])
    } else if let Some(held) = dyn_cast::<lit::MetaType>(ctx, handle) {
        typed(name, [ty(held.0)])
    } else if let Some(held) = dyn_cast::<lit::OriginType>(ctx, handle) {
        typed(
            name,
            [match &held.0 {
                lit::OriginMutSlot::Known(mutable) => form(0, [number(*mutable)]),
                lit::OriginMutSlot::Expr(key) => form(1, [param(*key)]),
            }],
        )
    } else if let Some(held) = dyn_cast::<RuntimePackType>(ctx, handle) {
        typed(name, [types(&held.0)])
    } else if let Some(held) = dyn_cast::<VariadicPackType>(ctx, handle) {
        typed(name, [ty(held.0)])
    } else if let Some(held) = dyn_cast::<ComptimeListType>(ctx, handle) {
        typed(name, [ty(held.0)])
    } else if let Some(held) = dyn_cast::<MetaTupleType>(ctx, handle) {
        typed(name, [types(&held.0)])
    } else if let Some(held) = dyn_cast::<MetaListType>(ctx, handle) {
        typed(name, [types(&held.0)])
    } else if let Some(held) = dyn_cast::<IntegerType>(ctx, handle) {
        typed(name, [number(held.width())])
    } else if let Some(func) = dyn_cast::<kgen::FuncType>(ctx, handle) {
        func_term(ctx, name, &func)
    } else if let Some(generator) = dyn_cast::<kgen::GeneratorType>(ctx, handle) {
        typed(name, [decls_term(ctx, &generator), ty(generator.body)])
    } else if crate::types::is_dataless(ctx, handle) {
        typed(name, [])
    } else {
        // No parameter is of such a type.
        typed(name, [text(&handle.disp(ctx).to_string())])
    }
}

/// The term of a type `LowerLIT` replaces or whose arguments hold an origin
/// ([`same_lowered`]); `None` for any other, whose parts alone may differ.
fn lowered_term(ctx: &Context, handle: TypeHandle) -> Option<Term> {
    let pointer = |element, space| kgen::PointerType::get(ctx, element, space).into();
    let replaced = if let Some(held) = dyn_cast::<lit::RefType>(ctx, handle) {
        pointer(held.referent, held.address_space.clone())
    } else if let Some(held) = dyn_cast::<lit::RefPackType>(ctx, handle) {
        let elements = held.elements.iter();
        let pointers = elements.map(|element| pointer(*element, PayloadAddressSpace::Known(0)));
        kgen::StructType::get(ctx, pointers.collect()).into()
    } else {
        let held = dyn_cast::<lit::StructType>(ctx, handle)?;
        let name = handle.deref(ctx).get_type_id().to_string();
        let mutability = pointer_struct(ctx, handle)
            .and_then(|pointer| pointer.reference(ctx))
            .and_then(|reference| {
                Some(
                    dyn_cast::<lit::OriginType>(ctx, reference.origin.ty)?
                        .0
                        .known(),
                )
            });
        let arguments = held
            .args
            .iter()
            .enumerate()
            .map(|(at, argument)| match argument {
                PayloadTyArg::Origin { .. } => form(2, []),
                PayloadTyArg::Val(_)
                    if at == 0
                        && let Some(known) = mutability =>
                {
                    form(3, [number(known == Some(true))])
                }
                argument => argument_term(ctx, argument),
            });
        return Some(typed(
            &name,
            [text(&held.symbol), Term::List(arguments.collect())],
        ));
    };
    Some(type_term(ctx, replaced, false))
}

fn body_term(ctx: &Context, body: &kgen::ParamTypeBody) -> Term {
    match body {
        kgen::ParamTypeBody::Binder {
            binder: reference,
            bounds,
            callable_bound,
            trait_param,
        } => form(
            0,
            [
                binder(reference),
                names(bounds),
                optional(callable_bound.map(ty)),
                optional(trait_param.as_ref().map(binder)),
            ],
        ),
        kgen::ParamTypeBody::SelfType => form(1, []),
        kgen::ParamTypeBody::Assoc { base, name, args } => {
            form(2, [ty(*base), text(name), arguments_term(ctx, args)])
        }
        kgen::ParamTypeBody::Expr(key) => form(3, [param(*key)]),
    }
}

fn space_term(space: &PayloadAddressSpace) -> Term {
    match space {
        PayloadAddressSpace::Known(space) => form(0, [number(*space)]),
        PayloadAddressSpace::Expr(key) => form(1, [param(*key)]),
    }
}

fn typed_origin(ctx: &Context, origin: &TypedOrigin) -> [Term; 2] {
    [origin_term(ctx, origin.origin), ty(origin.ty)]
}

/// An origin, its projections read as one path from their root.
fn origin_term(ctx: &Context, origin: OriginKey) -> Term {
    let mut path = Vec::new();
    let mut root = origin;
    loop {
        let (base, segment) = match root.get(ctx) {
            OriginPayload::Field { base, name } => {
                if matches!(base.get(ctx), OriginPayload::StaticRoot) {
                    break;
                }
                (*base, PayloadSeg::Field(name.clone()))
            }
            OriginPayload::Element { base, index } => (*base, PayloadSeg::Element(index.clone())),
            OriginPayload::Interior { base, tag } => (*base, PayloadSeg::Interior(tag.clone())),
            OriginPayload::Subtree(base) => (*base, PayloadSeg::Subtree),
            OriginPayload::AnyIndex(base) => (*base, PayloadSeg::AnyIndex),
            _ => break,
        };
        path.push(segment);
        root = base;
    }
    path.reverse();
    let root = match root.get(ctx) {
        OriginPayload::Local(owner) => return form(2, [number(*owner), path_term(&path)]),
        OriginPayload::Binder(id) => form(0, [number(*id)]),
        OriginPayload::SelfRef => form(1, []),
        OriginPayload::OriginOf(id) => form(3, [number(*id)]),
        OriginPayload::Union(members) => {
            form(6, [list(members, |member| origin_term(ctx, *member))])
        }
        OriginPayload::Untracked(held) => form(7, [ty(*held)]),
        OriginPayload::Any(held) => form(8, [ty(*held)]),
        OriginPayload::MutCast { operand, ty: held } => {
            form(9, [origin_term(ctx, *operand), ty(*held)])
        }
        OriginPayload::Unbound => form(10, []),
        OriginPayload::Implicit { depth, index } => form(11, [number(*depth), number(*index)]),
        // `StaticConstantOrigin`, a field of the static root; the root
        // itself is no origin.
        _ => form(4, []),
    };
    if path.is_empty() {
        root
    } else {
        form(5, [root, path_term(&path)])
    }
}

fn path_term(path: &[PayloadSeg]) -> Term {
    Term::Parts(path.iter().map(segment_term).collect())
}

fn segment_term(segment: &PayloadSeg) -> Term {
    match segment {
        PayloadSeg::Field(name) => form(0, [text(name)]),
        PayloadSeg::AnyIndex => form(1, []),
        PayloadSeg::Element(index) => form(
            2,
            [match index {
                PayloadIndex::Known(value) => form(0, [number(*value)]),
                PayloadIndex::Expr(key) => form(1, [param(*key)]),
            }],
        ),
        PayloadSeg::Interior(tag) => form(
            3,
            [match tag {
                PayloadTag::Known(tag) => form(0, [text(tag)]),
                PayloadTag::Expr(key) => form(1, [param(*key)]),
            }],
        ),
        PayloadSeg::Subtree => form(4, []),
    }
}

fn func_term(ctx: &Context, name: &str, func: &kgen::FuncType) -> Term {
    let (inputs, results) = dyn_cast::<FunctionType>(ctx, func.values)
        .map_or_default(|values| (values.arg_types(), values.res_types()));
    let inputs = inputs
        .iter()
        .zip(&func.args.pogs)
        .zip(&func.metadata.conventions)
        .map(|((held, pog), convention)| {
            parts([
                ty(*held),
                text(&pog.name),
                number(pog.passing as u8),
                number(pog.variadic as u8),
                match &pog.default {
                    PogDefault::Absent => form(0, []),
                    PogDefault::Declared { symbol, arguments } => {
                        form(2, symbol_parts(ctx, symbol, arguments))
                    }
                    _ => form(1, []),
                },
                number(*convention as u8),
            ])
        })
        .collect();
    let origins = &func.metadata.origins;
    let mut held = vec![text(name), Term::List(inputs)];
    held.extend(results.into_iter().map(ty));
    held.extend([
        number(func.metadata.effects.throws),
        match &origins.environment {
            PayloadEnvironment::Default => form(0, []),
            PayloadEnvironment::Thin => form(1, []),
            PayloadEnvironment::Capturing(captures) => form(
                2,
                [list(captures, |capture| {
                    parts([origin_term(ctx, capture.origin), number(capture.write)])
                })],
            ),
        },
        number(func.metadata.effects.refresult),
        number(origins.implicit_origins),
    ]);
    Term::Parts(held)
}

/// A generator's declarations, each with the constraints stated on it.
fn decls_term(ctx: &Context, generator: &kgen::GeneratorType) -> Term {
    let decls = generator
        .inputs
        .iter()
        .zip(&generator.params.pogs)
        .zip(&generator.decls);
    list(decls.enumerate(), |(at, ((input, pog), extra))| {
        let constraints = generator
            .params
            .body_constraints
            .iter()
            .filter(|constraint| constraint.decl == ConstraintOwner::Decl(at as u64));
        decl_term(
            ctx,
            *input,
            pog,
            extra,
            list(constraints, |constraint| {
                constraint_term(ctx, constraint.constraint)
            }),
        )
    })
}

fn decl_term(
    ctx: &Context,
    input: TypeHandle,
    pog: &PogMetadata,
    extra: &DeclExtra,
    constraints: Term,
) -> Term {
    let name = text(&pog.name);
    let passing = number(pog.passing as u8);
    let variadic = number(pog.variadic as u8);
    match extra {
        DeclExtra::Type {
            owner,
            slot,
            trait_param,
            callable_bound,
        } => form(
            0,
            [
                ty(input),
                name,
                passing,
                variadic,
                optional(match &pog.default {
                    PogDefault::Type(held) => Some(ty(*held)),
                    _ => None,
                }),
                text(owner),
                number(*slot),
                optional(match trait_param {
                    OptionalBinder::Some(reference) => Some(binder(reference)),
                    OptionalBinder::Absent => None,
                }),
                optional(match callable_bound {
                    OptionalType::Some(bound) => Some(ty(*bound)),
                    OptionalType::Absent => None,
                }),
                constraints,
            ],
        ),
        DeclExtra::Value { owner, slot } => form(
            1,
            [
                ty(input),
                name,
                passing,
                variadic,
                optional(match &pog.default {
                    PogDefault::Value(key) => Some(param(*key)),
                    _ => None,
                }),
                optional(match &pog.default {
                    PogDefault::Callable(key) => Some(callable_default_term(ctx, *key)),
                    _ => None,
                }),
                text(owner),
                number(*slot),
                constraints,
            ],
        ),
        DeclExtra::Origin {
            owner,
            slot,
            origin,
            lit,
            mlir_origin,
        } => form(
            2,
            [
                ty(input),
                name,
                passing,
                text(owner),
                number(*slot),
                number(*origin),
                number(*lit),
                optional(match mlir_origin {
                    OptionalNumber::Some(id) => Some(number(*id)),
                    OptionalNumber::Absent => None,
                }),
            ],
        ),
    }
}

fn callable_default_term(ctx: &Context, default: CallableDefaultKey) -> Term {
    match default.get(ctx) {
        CallableDefaultPayload::Symbol { symbol, arguments } => {
            form(0, symbol_parts(ctx, symbol, arguments))
        }
        CallableDefaultPayload::Parameter(reference) => form(1, [binder(reference)]),
        CallableDefaultPayload::If {
            condition,
            then_value,
            else_value,
        } => form(
            2,
            [
                param(*condition),
                callable_default_term(ctx, *then_value),
                callable_default_term(ctx, *else_value),
            ],
        ),
    }
}

fn constraint_term(ctx: &Context, constraint: ConstraintKey) -> Term {
    let operand = |operand: &PayloadOperand| operand_term(ctx, operand);
    let pair = |tag, left: &PayloadOperand, right: &PayloadOperand| {
        form(tag, [operand(left), operand(right)])
    };
    let child = |key: &ConstraintKey| constraint_term(ctx, *key);
    match constraint.get(ctx) {
        ConstraintPayload::WithMessage { condition, message } => {
            form(0, [child(condition), text(message)])
        }
        ConstraintPayload::Located {
            clause,
            file,
            start,
            end,
        } => form(
            16,
            [child(clause), text(file), number(*start), number(*end)],
        ),
        ConstraintPayload::Conforms {
            operand: subject,
            trait_name,
        } => form(1, [operand(subject), text(trait_name)]),
        ConstraintPayload::PackPredicate {
            operand: subject,
            predicate,
            all,
        } => form(
            2,
            [operand(subject), predicate_term(predicate), number(*all)],
        ),
        ConstraintPayload::PackContains {
            operand: subject,
            element,
        } => pair(3, subject, element),
        ConstraintPayload::Trivial {
            lifecycle,
            operand: subject,
        } => form(4, [number(*lifecycle as u8), operand(subject)]),
        ConstraintPayload::Eq(left, right) => pair(5, left, right),
        ConstraintPayload::Ne(left, right) => pair(6, left, right),
        ConstraintPayload::Lt(left, right) => pair(7, left, right),
        ConstraintPayload::Le(left, right) => pair(8, left, right),
        ConstraintPayload::Gt(left, right) => pair(9, left, right),
        ConstraintPayload::Ge(left, right) => pair(10, left, right),
        ConstraintPayload::And(left, right) => form(11, [child(left), child(right)]),
        ConstraintPayload::Or(left, right) => form(12, [child(left), child(right)]),
        ConstraintPayload::Not(inner) => form(13, [child(inner)]),
        ConstraintPayload::Bool(value) => form(14, [number(*value)]),
    }
}

fn operand_term(ctx: &Context, operand: &PayloadOperand) -> Term {
    let nested = |tag, operands: &[PayloadOperand]| {
        Term::Parts(
            std::iter::once(number(tag))
                .chain(operands.iter().map(|operand| operand_term(ctx, operand)))
                .collect(),
        )
    };
    match operand {
        PayloadOperand::Param(reference) => form(0, [binder(reference)]),
        PayloadOperand::Value(value) => form(1, [value_term(ctx, value)]),
        PayloadOperand::Type(handle) => form(2, [ty(*handle)]),
        PayloadOperand::PackLength(inner) => nested(3, inner),
        PayloadOperand::Values(inner) => nested(4, inner),
        PayloadOperand::Expr(key) => form(5, [param(*key)]),
    }
}
