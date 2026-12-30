//! The nodes the tests are over: samples as the dialects print them
//! (`samples/*.txt`), and short constructors for the rest.
//!
//! A sample file holds one node a line, with the source that spells it after
//! ` // `, below aliases that stand for a text wherever a later line names
//! them, as MLIR's own do.

use mojito_ast::ast::ArgConvention;
use mojito_dialect::kgen::func::{FnEffects, FuncSignature, PayloadConvention, RegularArgument};
use mojito_dialect::kgen::param::attrs::ParamDeclRefAttr;
use mojito_dialect::kgen::param::binder::{ParamId, ParamRef};
use mojito_dialect::kgen::param::value::{PayloadValue, constant_of};
use mojito_dialect::kgen::param::{ParamKey, PayloadBinder};
use mojito_dialect::kgen::pog::PogDefault;
use mojito_dialect::kgen::types::{FuncType, NoneType, ParamType, ParamTypeBody};
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::origin::{OriginKey, TypedOrigin, binder_origin};
use mojito_dialect::lit::signature::{FnOriginMetadata, PayloadEnvironment};
use mojito_dialect::lit::types::{OriginMutSlot, OriginType, RefType};
use mojito_dialect::types::{PayloadAddressSpace, PayloadTyArg};
use pliron::context::Context;
use pliron::parsable::{Parsable, parse_from_str};

use super::super::AstType;

/// A type and the source that spells it.
#[derive(Clone, Debug)]
pub struct Sample {
    pub ty: AstType,
    pub spelling: String,
}

/// Types on which each query answers yes at least once and no at least once.
pub fn types(ctx: &mut Context) -> Vec<Sample> {
    sampled(ctx, include_str!("samples/types.txt"))
}

/// Vectors, associated types, and aggregates whose parts convert or do not.
pub fn shapes(ctx: &mut Context) -> Vec<Sample> {
    sampled(ctx, include_str!("samples/shapes.txt"))
}

/// Function types that differ in one part each.
pub fn functions(ctx: &mut Context) -> Vec<Sample> {
    sampled(ctx, include_str!("samples/functions.txt"))
}

/// Generic functions over parameters of one owner or another, spelled,
/// defaulted, and constrained one way or another.
pub fn generics(ctx: &mut Context) -> Vec<Sample> {
    sampled(ctx, include_str!("samples/generics.txt"))
}

/// Generators of a value: of a type, of a literal, and of a function.
pub fn generators(ctx: &mut Context) -> Vec<Sample> {
    sampled(ctx, include_str!("samples/generators.txt"))
}

/// An origin of each form, projections, casts, and unions among them.
pub fn origins(ctx: &mut Context) -> Vec<OriginKey> {
    let rows = parsed(ctx, include_str!("samples/origins.txt"));
    rows.into_iter().map(|(origin, _)| origin).collect()
}

/// `Int` as a sample.
pub fn int(ctx: &Context) -> Sample {
    Sample {
        ty: AstType::int(ctx),
        spelling: "Int".to_string(),
    }
}

/// The parameter `name` in slot `slot` of `owner`.
pub fn binder(owner: &str, slot: usize, name: &str) -> ParamRef {
    ParamRef {
        id: ParamId::new(owner, slot),
        name: name.into(),
    }
}

/// The `Copyable` type parameter in slot `slot` of `owner`, bounded by the
/// function type `callable_bound` beside.
pub fn type_parameter(
    ctx: &Context,
    parameter: &ParamRef,
    callable_bound: Option<AstType>,
) -> AstType {
    let body = ParamTypeBody::Binder {
        binder: PayloadBinder::from_ref(parameter),
        bounds: vec!["Copyable".to_string()],
        callable_bound: callable_bound.map(|bound| bound.0),
        trait_param: None,
    };
    AstType(ParamType::get(ctx, body).into())
}

/// A read of the parameter `parameter` of the type `ty`.
pub fn read(ctx: &Context, parameter: &ParamRef, ty: AstType) -> ParamKey {
    ParamDeclRefAttr::get(ctx, PayloadBinder::from_ref(parameter), ty.0)
}

/// The constant `value`, typed by itself.
pub fn held(ctx: &Context, value: PayloadValue) -> ParamKey {
    constant_of(ctx, value).expect("a constant names no parameter")
}

/// The struct `name` applied to `arguments`.
pub fn applied(ctx: &Context, name: &str, arguments: Vec<PayloadTyArg>) -> AstType {
    AstType(application(ctx, name, arguments))
}

/// The struct `name` applied to the types `arguments`.
pub fn over(ctx: &Context, name: &str, arguments: &[AstType]) -> AstType {
    let arguments = arguments.iter().map(|ty| PayloadTyArg::Ty(ty.0));
    applied(ctx, name, arguments.collect())
}

/// The argument `origin` of an immutable `Origin` parameter.
pub fn origin_argument(ctx: &Context, origin: OriginKey) -> PayloadTyArg {
    PayloadTyArg::origin(ctx, origin, OriginMutSlot::Known(false))
}

/// The reference to an `Int` over `origin`, as mutable as `mutability`.
pub fn referent(ctx: &Context, origin: OriginKey, mutability: OriginMutSlot) -> RefType {
    RefType {
        referent: AstType::int(ctx).0,
        origin: TypedOrigin::new(ctx, origin, mutability),
        address_space: PayloadAddressSpace::GENERIC,
    }
}

/// The `!lit.ref` `held` is.
pub fn reference(ctx: &Context, held: &RefType) -> AstType {
    let space = held.address_space.clone();
    AstType(RefType::get(ctx, held.referent, held.origin.clone(), space).into())
}

/// `def(x0: P0, …) raises error`.
pub fn signature(ctx: &Context, params: &[AstType], error: Option<AstType>) -> FuncSignature {
    FuncSignature {
        arguments: (params.iter().enumerate())
            .map(|(at, ty)| RegularArgument {
                name: format!("x{at}"),
                ty: ty.0,
                convention: PayloadConvention::Unspelled,
                default: PogDefault::Absent,
            })
            .collect(),
        variadic: None,
        kw_variadic: None,
        positional_only: None,
        keyword_only: None,
        result: NoneType::get(ctx).into(),
        effects: FnEffects {
            throws: error.is_some(),
            refresult: false,
        },
        error: error.map(|error| error.0),
        origins: FnOriginMetadata {
            implicit_origins: 0,
            environment: PayloadEnvironment::Default,
        },
    }
}

/// The type of the function whose signature is `signature`.
pub fn function(ctx: &Context, signature: FuncSignature) -> AstType {
    let func = signature.build(ctx).expect("the type keeps the signature");
    AstType(FuncType::get(ctx, func.values, func.metadata, func.args).into())
}

/// `def(x0: Int)`, the argument passed by `convention`.
pub fn passing(ctx: &Context, convention: ArgConvention) -> AstType {
    let mut signature = signature(ctx, &[AstType::int(ctx)], None);
    signature.arguments[0].convention = PayloadConvention::import(Some(convention));
    function(ctx, signature)
}

/// `def(x0: Int)` of the capture environment `environment`.
pub fn capturing(ctx: &Context, environment: PayloadEnvironment) -> AstType {
    let mut signature = signature(ctx, &[AstType::int(ctx)], None);
    signature.origins.environment = environment;
    function(ctx, signature)
}

/// Whether `asked` answers yes of each position, the positions that do as
/// ranges.
pub fn positions(answers: impl Iterator<Item = bool>) -> String {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for (at, _) in answers.enumerate().filter(|(_, answer)| *answer) {
        match ranges.last_mut() {
            Some((_, end)) if *end + 1 == at => *end = at,
            _ => ranges.push((at, at)),
        }
    }
    let ranges = ranges.iter().map(|(start, end)| match end - start {
        0 => format!(" {start}"),
        _ => format!(" {start}-{end}"),
    });
    ranges.collect()
}

fn sampled(ctx: &mut Context, file: &str) -> Vec<Sample> {
    let rows = parsed(ctx, file);
    rows.into_iter()
        .map(|(ty, spelling)| Sample {
            ty: AstType(ty),
            spelling,
        })
        .collect()
}

/// The nodes of `file`, each with its source.
fn parsed<T>(ctx: &mut Context, file: &str) -> Vec<(T, String)>
where
    T: Parsable<Arg = (), Parsed = T> + 'static,
{
    let mut aliases: Vec<(&str, &str)> = Vec::new();
    let mut rows = Vec::new();
    for line in file.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(alias) = line.split_once(" = ").filter(|_| line.starts_with('!')) {
            aliases.push(alias);
            continue;
        }
        let (text, spelling) = line.split_once(" // ").unwrap_or((line, ""));
        let text = (aliases.iter()).fold(text.to_string(), |text, (name, node)| {
            text.replace(name, node)
        });
        let node = parse_from_str(T::parser(()), ctx, &text)
            .unwrap_or_else(|error| panic!("`{text}` does not parse: {error}"));
        rows.push((node, spelling.to_string()));
    }
    rows
}

/// The origin parameter `binder` as an origin, whose `mut` nothing solves.
pub fn origin(ctx: &Context, binder: &ParamRef) -> OriginKey {
    let ty = OriginType::get(ctx, OriginMutSlot::unsolved(ctx)).into();
    binder_origin(ctx, binder, ty)
}
