//! The nodes the crate's tests are over: samples of every form, written as the
//! dialects print them (`samples/*.txt`), and short constructors for the rest.
//!
//! A sample file holds one node a line, with the source that spells it after
//! ` // `, below aliases that stand for a text wherever a later line names
//! them, as MLIR's own do.

use std::collections::HashMap;

use mojito_ast::ast::{Dtype, InfixOp};
use mojito_ast::lang_items::LangItem;
use pliron::context::Context;
use pliron::parsable::{Parsable, parse_from_str};
use pliron::r#type::TypeHandle;

use crate::declaration::{DeclaredStruct, StructDeclaration, StructTypes};
use crate::display::{ParameterType, source};
use crate::kgen::func::{FnEffects, FuncSignature, PayloadConvention, RegularArgument};
use crate::kgen::param::attrs::{CastToBuiltinAttr, ParamDeclRefAttr};
use crate::kgen::param::binder::{ParamId, ParamRef};
use crate::kgen::param::error::ParamError;
use crate::kgen::param::param_op::ParamOp;
use crate::kgen::param::value::{self, PayloadValue};
use crate::kgen::param::{ParamKey, PayloadBinder, operator, struct_value};
use crate::kgen::param_list::{ParamList, Parameter};
use crate::kgen::pog::{DeclExtra, PogDefault, VariadicKind};
use crate::kgen::types::{
    FuncType, ParamListType, ParamType, ParamTypeBody, PointerType, SimdDtypeSlot, SimdType,
    SimdWidthSlot, StructType as LiteralType,
};
use crate::library_names::MLIR_VALUE_FIELD;
use crate::lit::attrs::{LITStructAttr, PayloadField};
use crate::lit::origin::{binder_origin, mut_cast, unbound_origin};
use crate::lit::signature::{FnOriginMetadata, PayloadEnvironment};
use crate::lit::types::{OriginMutSlot, OriginType, RefType, StructType, TraitType};
use crate::named_types;
use crate::types::{PayloadAddressSpace, PayloadDtype, PayloadTyArg};

/// A node and the source that spells it.
#[derive(Clone, Debug)]
pub struct Sample<T> {
    pub node: T,
    pub spelling: String,
}

impl<T> Sample<T> {
    /// The sample's heading in a golden: a union of no place spells nothing.
    pub fn shown(&self) -> &str {
        match self.spelling.as_str() {
            "" => "(nothing)",
            spelling => spelling,
        }
    }
}

/// Types of every kind, each slot both known and symbolic where it has both.
pub fn types(ctx: &mut Context) -> Vec<Sample<TypeHandle>> {
    parsed(ctx, include_str!("samples/types.txt"))
}

/// Function and generator types.
pub fn functions(ctx: &mut Context) -> Vec<Sample<TypeHandle>> {
    parsed(ctx, include_str!("samples/functions.txt"))
}

/// Parameters of every node, and constants of every form.
pub fn params(ctx: &mut Context) -> Vec<Sample<ParamKey>> {
    parsed(ctx, include_str!("samples/params.txt"))
}

/// Origins of every form.
pub fn origins(ctx: &mut Context) -> Vec<Sample<ParamKey>> {
    parsed(ctx, include_str!("samples/origins.txt"))
}

/// [`types`] and [`functions`].
pub fn every_type(ctx: &mut Context) -> Vec<Sample<TypeHandle>> {
    let mut types = types(ctx);
    types.extend(functions(ctx));
    types
}

/// The parameter `name` in slot `slot` of `owner`.
pub fn binder(owner: &str, slot: usize, name: &str) -> ParamRef {
    ParamRef {
        id: ParamId::new(owner, slot),
        name: name.into(),
    }
}

/// A read of the parameter `binder` of the type `ty`.
pub fn read(ctx: &Context, binder: &ParamRef, ty: TypeHandle) -> ParamKey {
    ParamDeclRefAttr::get(ctx, PayloadBinder::from_ref(binder), ty)
}

/// The type the type parameter `binder` of the traits `bounds` is.
pub fn type_read(ctx: &Context, binder: &ParamRef, bounds: &[&str]) -> TypeHandle {
    let body = ParamTypeBody::Binder {
        binder: PayloadBinder::from_ref(binder),
        bounds: names(bounds),
        callable_bound: None,
        trait_param: None,
    };
    ParamType::get(ctx, body).into()
}

/// The constant `value`, typed by itself.
pub fn held(ctx: &Context, value: PayloadValue) -> ParamKey {
    value::constant_of(ctx, value).expect("a constant names no parameter")
}

/// The constant struct `name` of the constants `fields`, typed by its name alone.
pub fn frozen(ctx: &Context, name: &str, fields: Vec<(&str, ParamKey)>) -> ParamKey {
    let fields = (fields.into_iter())
        .map(|(name, value)| PayloadField {
            name: name.to_string(),
            value,
        })
        .collect();
    LITStructAttr::named(ctx, name, fields)
}

/// The constants an aggregate of `values` holds, one of an open type among them.
pub fn nested(ctx: &Context, values: impl IntoIterator<Item = PayloadValue>) -> Vec<ParamKey> {
    (values.into_iter())
        .map(|value| value::nested(ctx, value).expect("a value has a type"))
        .collect()
}

/// The `Int` constant `value`.
pub fn int(ctx: &Context, value: i64) -> ParamKey {
    ParamKey::int(ctx, value)
}

/// `left op right`, which folds. A `//` is the opcode, which source spells over
/// an `index`.
pub fn infix(ctx: &Context, op: InfixOp, left: ParamKey, right: ParamKey) -> ParamKey {
    match op {
        InfixOp::FloorDiv => operator::get(ctx, ParamOp::FloorDiv, &[left, right]),
        _ => operator::infix(ctx, op, left, right),
    }
    .expect("the operator folds")
}

/// The struct `name` applied to `args`.
pub fn applied(ctx: &Context, name: &str, args: Vec<PayloadTyArg>) -> TypeHandle {
    StructType::get(ctx, name.to_string(), args).into()
}

/// The struct `name` of no arguments.
pub fn plain(ctx: &Context, name: &str) -> TypeHandle {
    applied(ctx, name, Vec::new())
}

/// `!kgen.simd` of `lanes` lanes of `dtype`.
pub fn storage(ctx: &Context, dtype: Dtype, lanes: i64) -> TypeHandle {
    let dtype = SimdDtypeSlot::Known(PayloadDtype(dtype));
    SimdType::get(ctx, SimdWidthSlot::Known(lanes), dtype).into()
}

/// `!kgen.struct` of `elements`.
pub fn literal(ctx: &Context, elements: Vec<TypeHandle>) -> TypeHandle {
    LiteralType::get(ctx, elements).into()
}

/// A generic-space `!kgen.pointer` to `element`.
pub fn raw_pointer(ctx: &Context, element: TypeHandle) -> TypeHandle {
    PointerType::get(ctx, element, PayloadAddressSpace::GENERIC).into()
}

/// `!lit.trait` of `traits`.
pub fn traits(ctx: &Context, traits: &[&str]) -> TypeHandle {
    TraitType::get(ctx, names(traits)).into()
}

/// The list type of `element`s.
pub fn list_type(ctx: &Context, element: TypeHandle) -> TypeHandle {
    ParamListType::get(ctx, element).into()
}

/// The argument `origin` of an immutable `Origin` parameter.
pub fn origin_argument(ctx: &Context, origin: ParamKey) -> PayloadTyArg {
    PayloadTyArg::origin(ctx, origin, OriginMutSlot::Known(false))
}

/// `def(x0: P0, …) thin -> result`.
pub fn signature(params: &[TypeHandle], result: TypeHandle) -> FuncSignature {
    FuncSignature {
        arguments: (params.iter().enumerate())
            .map(|(index, ty)| RegularArgument {
                name: format!("x{index}"),
                ty: *ty,
                convention: PayloadConvention::Unspelled,
                default: PogDefault::Absent,
            })
            .collect(),
        variadic: None,
        kw_variadic: None,
        positional_only: None,
        keyword_only: None,
        result,
        effects: FnEffects {
            throws: false,
            refresult: false,
        },
        error: None,
        origins: FnOriginMetadata {
            implicit_origins: 0,
            environment: PayloadEnvironment::Thin,
        },
    }
}

/// The function type of `signature`.
pub fn function_of(ctx: &Context, signature: FuncSignature) -> TypeHandle {
    let func = signature.build(ctx).expect("the type keeps the signature");
    FuncType::get(ctx, func.values, func.metadata, func.args).into()
}

/// `def(x0: P0, …) thin -> result` as a type.
pub fn function(ctx: &Context, params: &[TypeHandle], result: TypeHandle) -> TypeHandle {
    function_of(ctx, signature(params, result))
}

/// The list `parameters` declare in order.
pub fn list(ctx: &Context, parameters: impl IntoIterator<Item = Parameter>) -> ParamList {
    let mut list = ParamList::new(ctx);
    for parameter in parameters {
        list.declare(parameter);
    }
    list
}

/// The type parameter `binder` of the traits `bounds`.
pub fn type_param(ctx: &Context, binder: &ParamRef, bounds: &[&str]) -> Parameter {
    Parameter::of_type(ctx, binder, names(bounds))
}

/// `parameter` as a pack, which collects the arguments from its place on.
pub const fn pack(mut parameter: Parameter) -> Parameter {
    parameter.pog.variadic = match parameter.decl {
        DeclExtra::Type { .. } => VariadicKind::PackVararg,
        _ => VariadicKind::PosVararg,
    };
    parameter
}

/// The visible parameter `binder` of the pack whose list is `list`: a
/// `TypeList` or a `ParameterList` of `held` over the list.
pub fn visible_pack(
    ctx: &Context,
    binder: &ParamRef,
    held: PayloadTyArg,
    list: &Parameter,
) -> Parameter {
    let item = match list.decl {
        DeclExtra::Type { .. } => LangItem::TypeList,
        _ => LangItem::ParameterList,
    };
    let read = PayloadTyArg::Val(list.declared().read(ctx));
    let ty = applied(ctx, item.linked(), vec![held, read]);
    pack(Parameter::of_value(binder, ty))
}

/// The origin parameter `binder`, as mutable as `slot`.
pub fn origin_param(ctx: &Context, binder: &ParamRef, slot: OriginMutSlot) -> Parameter {
    Parameter::of_origin(binder, OriginType::get(ctx, slot).into())
}

/// The struct `name` of `parameters` that declares its `fields` alone.
pub fn structure(
    ctx: &Context,
    name: &str,
    parameters: impl IntoIterator<Item = Parameter>,
    fields: &[(&str, TypeHandle)],
) -> DeclaredStruct {
    let fields = (fields.iter())
        .map(|(name, ty)| (name.to_string(), *ty))
        .collect();
    DeclaredStruct {
        declaration: StructDeclaration {
            name: name.to_string(),
            module: String::new(),
            explicit_destructors: HashMap::new(),
            provided_defaults: Vec::new(),
            explicit_destroy: None,
            register_passable: false,
            transparent_wrapper: false,
            members: Vec::new(),
            witness_tables: Vec::new(),
        },
        types: StructTypes {
            param_list: list(ctx, parameters).finish(ctx),
            fields,
            ..StructTypes::empty(ctx)
        },
    }
}

/// The origin parameter `binder` as an origin, whose `mut` nothing solves.
pub fn origin(ctx: &Context, binder: &ParamRef) -> ParamKey {
    binder_origin(ctx, binder, unsolved_origin_type(ctx))
}

/// The origin of a slot nothing binds.
pub fn unbound(ctx: &Context) -> ParamKey {
    unbound_origin(ctx, unsolved_origin_type(ctx))
}

/// The type of an origin whose mutability nothing solves.
fn unsolved_origin_type(ctx: &Context) -> TypeHandle {
    OriginType::get(ctx, OriginMutSlot::unsolved(ctx)).into()
}

/// The origin parameter `o<slot>` a function `f` declares in slot `slot`.
pub fn origin_binder(slot: usize) -> ParamRef {
    binder("f", slot, &format!("o{slot}"))
}

/// [`origin_binder`]'s origin.
pub fn own_origin(ctx: &Context, slot: usize) -> ParamKey {
    origin(ctx, &origin_binder(slot))
}

/// A reference to `referent` over `origin`, as mutable as `slot`, in the
/// address space `space`.
pub fn reference(
    ctx: &Context,
    referent: TypeHandle,
    origin: ParamKey,
    slot: OriginMutSlot,
    space: PayloadAddressSpace,
) -> TypeHandle {
    RefType::get(ctx, referent, mut_cast(ctx, origin, slot), space).into()
}

/// The `SIMDLength` the `Int` `count` converts to, the call of its
/// constructor.
pub fn length_of(ctx: &Context, count: ParamKey) -> ParamKey {
    let scalar = storage(ctx, Dtype::Int, 1);
    let field = struct_value::field(ctx, count, MLIR_VALUE_FIELD, scalar).expect("a storage read");
    let index = CastToBuiltinAttr::get(ctx, field).expect("an index");
    let length = named_types::simd_length(ctx);
    let constructor = format!("{}.__init__", LangItem::SimdLength.name());
    let spelling = struct_value::apply(ctx, &constructor, vec![count], length);
    let fields = [PayloadField {
        name: MLIR_VALUE_FIELD.to_string(),
        value: index,
    }];
    struct_value::struct_value(ctx, &fields, spelling)
}

/// `key` as its source and its type, or why there is none.
pub fn shown(ctx: &Context, result: &Result<ParamKey, ParamError>) -> String {
    match result {
        Ok(key) => {
            let ty = source(ctx, ParameterType(key.ty(ctx)));
            format!("{} : {ty}", source(ctx, *key))
        }
        Err(error) => format!("error: {error}"),
    }
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

/// The samples of `file`.
fn parsed<T>(ctx: &mut Context, file: &str) -> Vec<Sample<T>>
where
    T: Parsable<Arg = (), Parsed = T> + 'static,
{
    let mut aliases: Vec<(String, String)> = Vec::new();
    let mut samples = Vec::new();
    for line in file.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((name, text)) = line.split_once(" = ").filter(|_| line.starts_with('!')) {
            aliases.push((name.to_string(), text.to_string()));
            continue;
        }
        let (text, spelling) = line.split_once(" //").expect("a node and its source");
        // A later alias may name an earlier one.
        let text = (aliases.iter().rev()).fold(text.to_string(), |text, (name, node)| {
            text.replace(name, node)
        });
        let node = parse_from_str(T::parser(()), ctx, &text)
            .unwrap_or_else(|error| panic!("`{text}` does not parse: {error}"));
        samples.push(Sample {
            node,
            spelling: spelling.trim_start().to_string(),
        });
    }
    samples
}
