//! A generator applied to its parameters, upstream's `BindParamsAttr::get`.
//!
//! An origin argument binds its declaration's binder in the one
//! [`ParameterEvaluator`] the values do.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use super::binder::{CONTRACT_BINDER_OWNER, ParamId};
use super::conversion::constant_as;
use super::domain::{is_type, spellable_type, spelled, value_type};
use super::error::ParamError;
use super::order::same_type;
use super::renaming::{Renamed, Renaming, positional_name};
use super::type_attrs::BindParamsAttr;
use super::type_value::{open_type, resolve};
use super::value::{PayloadValue, constant, constant_of, is_symbolic, spelled_constant};
use super::{ParamKey, PayloadNode, PayloadSlot};
use crate::kgen::constraint::condition_and_message;
use crate::kgen::parameter_evaluation_context::Evaluation;
use crate::kgen::parameter_evaluator::{
    ParameterEvaluator, folded, outside_one_signature, type_within_one_signature,
    within_one_signature,
};
use crate::kgen::pog::{ConstraintOwner, DeclExtra, PassingKind, PogDefault, PogList, PogMetadata};
use crate::kgen::types::{FuncType, GeneratorType};
use crate::kgen::utils::is_elaborated_parametric;
use crate::lit::origin::cast_to;
use crate::lit::types::{OriginSetType, OriginType, StructType, TraitType};
use crate::type_facts::{erase_origins, literal_materializes_to};
use crate::types::{PayloadTyArg, dyn_cast, isa};

/// `generator` with `args` bound to its parameters in declaration order.
///
/// - Every slot of a constant generator bound is its body at the arguments,
///   and some of them the generator over the rest.
/// - Every slot of a generic function's symbol bound is its specialization
///   (`twice[4]`).
/// - A binding of a partial binding binds the first's open slots.
/// - Any other generator is still a parameter (`G`, or a type's member
///   `T.get`) and stays a node, typed as the application's result or as the
///   generator over the open slots.
///
/// What the arguments replace is evaluated in `context`.
pub fn bind_params(
    ctx: &Context,
    generator: ParamKey,
    args: &[PayloadSlot],
    context: Evaluation<'_>,
) -> Result<ParamKey, ParamError> {
    let mismatch = |expected: String, found: String| ParamError::TypeMismatch {
        operation: "parameter binding".to_string(),
        expected,
        found,
    };
    let Some(ty) = signature_of(ctx, generator.ty(ctx)) else {
        let found = spelled(ctx, generator.ty(ctx));
        return Err(mismatch("a generator".to_string(), found));
    };
    let arity = || format!("{} argument(s)", ty.decls.len());
    if args.len() != ty.decls.len() {
        return Err(mismatch(arity(), args.len().to_string()));
    }
    let function = isa::<FuncType>(ctx, ty.body);
    let complete: Option<Vec<ParamKey>> = args.iter().map(PayloadSlot::value).collect();
    if function && complete.is_none() {
        return Err(mismatch(
            arity(),
            "a partial binding of a function".to_string(),
        ));
    }
    let closed = args
        .iter()
        .filter_map(PayloadSlot::value)
        .all(|arg| is_closed(ctx, arg));
    // The arguments are named outside the generator, whose parameter types and
    // body are its own scope, so each is bound as that scope names it and what
    // binding every parameter leaves is named outside again.
    let inner = args
        .iter()
        .map(|arg| match arg {
            PayloadSlot::Bound(value) => within_one_signature(ctx, *value).map(PayloadSlot::Bound),
            PayloadSlot::Unbound => Ok(PayloadSlot::Unbound),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let bindings = bindings(ctx, &ty.decls, &inner, context);
    let applied_type = || {
        let bound = bindings.rebound_type(ctx, yielded(ctx, ty.body)?)?;
        outside_one_signature(ctx, bound)
    };
    match (generator.node(ctx), &complete) {
        (
            Some(PayloadNode::Constant(PayloadValue::FuncSymbol { symbol, arguments })),
            Some(complete),
        ) if function && arguments.is_empty() && closed => {
            let specialized = PayloadValue::FuncSymbol {
                symbol: symbol.clone(),
                arguments: complete.iter().map(|arg| argument(ctx, *arg)).collect(),
            };
            let instance = applied_type()?;
            let specialized = constant(ctx, instance, specialized);
            return if is_symbolic(ctx, specialized, false) {
                Err(ParamError::NotConstant(spelled_constant(ctx, specialized)))
            } else {
                Ok(specialized)
            };
        }
        (Some(PayloadNode::Constant(PayloadValue::Generator { ty: own, body })), _) => {
            // The body names the value's own binders, where the type of the
            // value declares the positional ones.
            let Some(own) = signature_of(ctx, *own) else {
                return Err(mismatch("a generator".to_string(), spelled(ctx, *own)));
            };
            let bindings = self::bindings(ctx, &own.decls, args, context);
            let applied = || folded(ctx, bindings.rebound_param(ctx, *body)?);
            if complete.is_some() {
                return applied();
            }
            // A partial binding over a parameter still unbound stays a node,
            // so a later replacement reaches that argument.
            if closed {
                let rest = bindings.rebound_signature(ctx, &unbound(&own, args))?;
                let ty = declared_type(ctx, rest);
                let body = applied()?;
                return constant_of(ctx, PayloadValue::Generator { ty, body });
            }
        }
        _ if let Some(BindParamsAttr {
            generator: inner,
            params: bound,
            ..
        }) = generator.dyn_cast::<BindParamsAttr>(ctx) =>
        {
            // A bound slot may read an open one (`D[_]` over `D[a: Int, b:
            // Int = a]` binds `b` to `a`), so what fills the open ones is
            // replaced in it.
            let mut open = args.iter();
            let filled: Vec<PayloadSlot> = bound
                .iter()
                .map(|slot| match slot {
                    PayloadSlot::Unbound => open.next().cloned().unwrap_or(PayloadSlot::Unbound),
                    PayloadSlot::Bound(_) => PayloadSlot::Unbound,
                })
                .collect();
            let fresh = signature_of(ctx, inner.ty(ctx))
                .map_or_default(|inner| self::bindings(ctx, &inner.decls, &filled, context));
            let merged = bound
                .iter()
                .zip(filled)
                .map(|(slot, filled)| match slot {
                    PayloadSlot::Bound(value) => {
                        fresh.rebound_param(ctx, *value).map(PayloadSlot::Bound)
                    }
                    PayloadSlot::Unbound => Ok(filled),
                })
                .collect::<Result<Vec<_>, _>>()?;
            return bind_params(ctx, *inner, &merged, context);
        }
        _ => {}
    }
    let ty = if complete.is_some() {
        value_type(ctx, applied_type()?)
    } else {
        generator_type(ctx, bindings.rebound_signature(ctx, &unbound(&ty, args))?)
    };
    let params = args.to_vec();
    Ok(ParamKey::new(
        ctx,
        BindParamsAttr {
            generator,
            params,
            ty,
        },
    ))
}

/// The constant generator over the parameters `list` declares whose body is
/// `body`, upstream's `#kgen.gen`. It yields its body's type, a type-valued
/// body's `AnyType`.
pub fn generator_constant(
    ctx: &Context,
    list: &GeneratorType,
    body: ParamKey,
) -> Result<ParamKey, ParamError> {
    let yielded = spellable_type(ctx, body.ty(ctx))
        .unwrap_or_else(|| TraitType::get(ctx, vec!["AnyType".to_string()]).into());
    let ty = GeneratorType {
        body: body_of(ctx, yielded)?,
        ..list.clone()
    };
    let ty = declared_type(ctx, ty);
    constant_of(ctx, PayloadValue::Generator { ty, body })
}

/// The constant generator `value` read where the generator type `declared` is.
///
/// Its constant body is converted to the type `declared` yields: `8`, the body
/// of `comptime get[i: Int] = 8`, to the `Int` a trait's `get` yields. `None`
/// for any other value, and for a body that is of that type or does not convert.
pub fn generator_as(ctx: &Context, value: ParamKey, declared: TypeHandle) -> Option<ParamKey> {
    let PayloadValue::Generator { ty, body } = value.value(ctx)? else {
        return None;
    };
    let (own, declared) = (signature_of(ctx, *ty)?, signature_of(ctx, declared)?);
    let wanted = yielded(ctx, declared.body).ok()?;
    if is_type(ctx, wanted) || same_type(ctx, body.ty(ctx), wanted) {
        return None;
    }
    let body = constant_as(ctx, *body, wanted).ok()?;
    generator_constant(ctx, &own, body).ok()
}

/// The generator type of `signature`, which owns its parameters.
///
/// Each is the one at its position, whatever declared it, so two types that
/// differ only in where their parameters were declared are one type, as
/// upstream's positional `!kgen.generator` parameters are.
///
/// A generic function's type keeps the parameters its declaration owns.
pub fn generator_type(ctx: &Context, signature: GeneratorType) -> TypeHandle {
    let owned = (signature.decls.iter().zip(0..))
        .all(|(decl, position)| decl.id() == (CONTRACT_BINDER_OWNER, position));
    if owned || isa::<FuncType>(ctx, signature.body) {
        return declared_type(ctx, signature);
    }
    declared_type(ctx, closed(ctx, signature))
}

/// `signature` closed over its list: each parameter its own by position, whatever
/// declared it, with the spelling it was declared by.
///
/// A generator type is made so ([`generator_type`]), and so is the function type
/// a `def[...]` contract writes, which no declaration owns.
pub fn closed(ctx: &Context, signature: GeneratorType) -> GeneratorType {
    reowned(ctx, signature, false)
}

/// What the generic function type `signature` is as a contract: its parameters
/// its own by position, each spelled by it (`$0` the first).
///
/// A parameter's name, default, and inference marker govern a call through the
/// contract, and a clause's message and location its diagnostic, so none is
/// kept.
pub fn contract_identity(ctx: &Context, signature: GeneratorType) -> GeneratorType {
    let mut contract = reowned(ctx, signature, true);
    for (pog, position) in contract.params.pogs.iter_mut().zip(0..) {
        *pog = PogMetadata {
            name: positional_name(position),
            passing: PassingKind::PosOrKw,
            variadic: pog.variadic,
            default: PogDefault::Absent,
        };
    }
    for body in &mut contract.params.body_constraints {
        body.constraint = condition_and_message(ctx, body.constraint).0;
    }
    contract
}

/// The generator type of `signature` over the parameters as they were declared,
/// which the body of a generator value names.
pub fn declared_type(ctx: &Context, signature: GeneratorType) -> TypeHandle {
    let GeneratorType {
        inputs,
        body,
        params,
        decls,
    } = signature;
    GeneratorType::get(ctx, inputs, body, params, decls).into()
}

/// The body of a generator that yields a value of the type `yielded`, named in
/// the generator's own scope.
///
/// A function type is a generator of no parameters over it, where a generic
/// function's body is the function itself.
pub fn body_of(ctx: &Context, yielded: TypeHandle) -> Result<TypeHandle, ParamError> {
    if !isa::<FuncType>(ctx, yielded) {
        return Ok(yielded);
    }
    let body = type_within_one_signature(ctx, yielded)?;
    let params = PogList {
        pogs: Vec::new(),
        body_constraints: Vec::new(),
    };
    Ok(GeneratorType::get(ctx, Vec::new(), body, params, Vec::new()).into())
}

/// The type of the value a generator of the body `body` yields, in the
/// generator's own scope: the inverse of [`body_of`].
pub fn yielded(ctx: &Context, body: TypeHandle) -> Result<TypeHandle, ParamError> {
    dyn_cast::<GeneratorType>(ctx, body)
        .filter(|inner| inner.decls.is_empty() && isa::<FuncType>(ctx, inner.body))
        .map_or(Ok(body), |inner| outside_one_signature(ctx, inner.body))
}

/// The signature of a generator, or of a generic function, of the type `ty`.
pub fn signature_of(ctx: &Context, ty: TypeHandle) -> Option<GeneratorType> {
    dyn_cast::<GeneratorType>(ctx, ty).map(|generator| generator.clone())
}

/// Whether a generator of the type `found` converts to the generator type
/// `declared`, as upstream converts a generator argument.
///
/// The two declare the same signature, and `found`'s result is `declared`'s,
/// or a literal that materializes at it. A function it yields is compared
/// without the names and defaults of its positional arguments, which no
/// conversion of a function compares. The parameters of each are its own by
/// position ([`generator_type`]), so none is renamed to compare them, and no
/// origin of a result is compared, which the check has proved.
pub fn generator_converts(ctx: &Context, found: TypeHandle, declared: TypeHandle) -> bool {
    let generator =
        |ty| signature_of(ctx, ty).filter(|generator| !isa::<FuncType>(ctx, generator.body));
    let Some((found, declared)) = generator(found).zip(generator(declared)) else {
        return false;
    };
    let result = |generator: &GeneratorType| {
        without_positional_names(ctx, erase_origins(ctx, generator.body))
    };
    same_signature(ctx, &found, &declared)
        && (same_type(ctx, result(&found), result(&declared))
            || literal_materializes_to(ctx, found.body, declared.body))
}

/// `ty`, a function type, with no name or default of an argument passed by
/// position; any other type as it is. An argument passed by keyword alone
/// keeps its name.
fn without_positional_names(ctx: &Context, ty: TypeHandle) -> TypeHandle {
    if let Some(generator) = dyn_cast::<GeneratorType>(ctx, ty) {
        let body = without_positional_names(ctx, generator.body);
        let (inputs, params) = (generator.inputs.clone(), generator.params.clone());
        return GeneratorType::get(ctx, inputs, body, params, generator.decls.clone()).into();
    }
    let Some(func) = dyn_cast::<FuncType>(ctx, ty) else {
        return ty;
    };
    let mut args = func.args.clone();
    for pog in &mut args.pogs {
        if matches!(pog.passing, PassingKind::Pos | PassingKind::PosOrKw) {
            pog.name.clear();
            pog.passing = PassingKind::Pos;
        }
        pog.default = PogDefault::Absent;
    }
    FuncType::get(ctx, func.values, func.metadata.clone(), args).into()
}

/// Whether two generators declare the same parameters.
///
/// Position by position, they are of one kind, one type or set of bounds, and
/// the same infer-only and variadic markers. Names are the declarations' own
/// and take no part.
pub fn same_signature(ctx: &Context, left: &GeneratorType, right: &GeneratorType) -> bool {
    let bounds = |input| dyn_cast::<TraitType>(ctx, input);
    let inputs = |(left, right): (&TypeHandle, &TypeHandle)| match (bounds(*left), bounds(*right)) {
        (Some(left), Some(right)) => {
            left.0.len() == right.0.len() && left.0.iter().all(|bound| right.0.contains(bound))
        }
        _ => same_type(ctx, *left, *right),
    };
    let inferred = |pog: &PogMetadata| pog.passing == PassingKind::Inferred;
    let pogs = |(left, right): (&PogMetadata, &PogMetadata)| {
        inferred(left) == inferred(right) && left.variadic == right.variadic
    };
    let decls = |pair: (&DeclExtra, &DeclExtra)| match pair {
        (DeclExtra::Type { .. }, DeclExtra::Type { .. })
        | (DeclExtra::Value { .. }, DeclExtra::Value { .. }) => true,
        (
            DeclExtra::Origin {
                lit, mlir_origin, ..
            },
            DeclExtra::Origin {
                lit: more_lit,
                mlir_origin: more_mlir_origin,
                ..
            },
        ) => {
            lit == more_lit
                && match (mlir_origin.as_ref(), more_mlir_origin.as_ref()) {
                    (Some(left), Some(right)) => left.is_same(right),
                    (left, right) => left.is_none() && right.is_none(),
                }
        }
        _ => false,
    };
    left.decls.len() == right.decls.len()
        && left.decls.iter().zip(&right.decls).all(decls)
        && left.inputs.iter().zip(&right.inputs).all(inputs)
        && left.params.pogs.iter().zip(&right.params.pogs).all(pogs)
}

/// `signature` over its parameters at the ascending positions `kept` alone.
/// A `where` clause of another one goes with its declaration.
pub fn retaining(signature: &GeneratorType, kept: &[usize]) -> GeneratorType {
    let constraints = signature.params.body_constraints.iter();
    let body_constraints = constraints
        .filter_map(|body| {
            let mut body = body.clone();
            if let ConstraintOwner::Decl(owner) = &mut body.decl {
                *owner = kept.iter().position(|kept| *kept as u64 == *owner)? as u64;
            }
            Some(body)
        })
        .collect();
    GeneratorType {
        inputs: kept.iter().map(|at| signature.inputs[*at]).collect(),
        body: signature.body,
        params: PogList {
            pogs: kept
                .iter()
                .map(|at| signature.params.pogs[*at].clone())
                .collect(),
            body_constraints,
        },
        decls: kept.iter().map(|at| signature.decls[*at].clone()).collect(),
    }
}

/// Whether `key` is closed and applies a function below it: the unevaluated
/// application an instance is keyed by, as upstream's attribute holds
/// `#kgen.apply`.
pub fn is_closed_application(ctx: &Context, key: ParamKey) -> bool {
    applies(ctx, key) && is_closed(ctx, key)
}

/// Whether `key` resolves nothing more at an instance: no parameter, index,
/// or hole occurs in it, nor in a type it holds. An origin resolves nothing,
/// since an instance erases it.
pub fn names_no_parameter(ctx: &Context, key: ParamKey) -> bool {
    if key.is_origin(ctx) {
        return true;
    }
    let closed = |ty: TypeHandle| !is_elaborated_parametric(ctx, ty);
    if let Some(ty) = open_type(ctx, key) {
        return closed(ty);
    }
    if key.given_type(ctx).is_some_and(|ty| !closed(ty)) {
        return false;
    }
    match key.operands(ctx).as_slice() {
        [] => is_closed(ctx, key),
        parts => parts.iter().all(|part| names_no_parameter(ctx, *part)),
    }
}

/// Whether no parameter, index, or hole occurs in `key`.
pub fn is_closed(ctx: &Context, key: ParamKey) -> bool {
    key.expression(ctx).is_closed(ctx)
}

/// Whether `key`, or an operand below it, is an operator the elaborator
/// answers: a function's application, or a question about the target.
pub fn applies(ctx: &Context, key: ParamKey) -> bool {
    key.is_elaborated(ctx) || (key.operands(ctx).iter()).any(|part| applies(ctx, *part))
}

/// The declarations of `decls` bound to `args`, an unbound one left open.
fn bindings<'c>(
    ctx: &Context,
    decls: &[DeclExtra],
    args: &[PayloadSlot],
    context: Evaluation<'c>,
) -> ParameterEvaluator<'c> {
    let mut bindings = ParameterEvaluator::new();
    bindings.set_evaluation_context(context);
    for (decl, value) in decls.iter().zip(args) {
        let Some(value) = value.value() else {
            continue;
        };
        let (owner, slot) = decl.id();
        bindings.set_decl_binding(owner, slot, value);
        if let DeclExtra::Origin { .. } = decl
            && let Some(origin) = value.origin(ctx)
        {
            bindings.set_origin_binding(&ParamId::new(owner, slot as usize), origin);
        }
    }
    bindings
}

/// `signature` over parameters its own by position, each spelled by it when
/// `spelled`.
fn reowned(ctx: &Context, signature: GeneratorType, spelled: bool) -> GeneratorType {
    let renaming = Renaming::new((signature.decls.iter().zip(0..)).map(|(decl, position)| {
        let (owner, slot) = decl.id();
        ((owner.to_string(), slot), Renamed::Slot(position))
    }));
    let renaming = if spelled {
        renaming.spelled_by_slot()
    } else {
        renaming
    };
    let mut reowned = renaming.signature(ctx, &signature).unwrap_or(signature);
    for (decl, position) in reowned.decls.iter_mut().zip(0..) {
        decl.set_id((CONTRACT_BINDER_OWNER.to_string(), position));
    }
    reowned
}

/// `signature` over the parameters `args` leaves unbound.
fn unbound(signature: &GeneratorType, args: &[PayloadSlot]) -> GeneratorType {
    let open: Vec<usize> = args
        .iter()
        .enumerate()
        .filter(|(_, slot)| **slot == PayloadSlot::Unbound)
        .map(|(position, _)| position)
        .collect();
    retaining(signature, &open)
}

/// The argument of an origin parameter the origin value `origin`, of the type
/// `ty`, is: a raw `!lit.origin<m>`, or an `Origin` value's own one.
fn origin_argument(ctx: &Context, origin: ParamKey, ty: TypeHandle) -> PayloadTyArg {
    if isa::<OriginType>(ctx, ty) || isa::<OriginSetType>(ctx, ty) {
        return PayloadTyArg::Origin(cast_to(ctx, origin, ty));
    }
    let held = dyn_cast::<StructType>(ctx, ty);
    let own = (held.iter())
        .flat_map(|held| &held.args)
        .find(|argument| matches!(argument, PayloadTyArg::Origin(_)));
    own.map_or_else(
        || PayloadTyArg::Origin(origin),
        |own| own.with_origin(ctx, origin),
    )
}

/// The parameter argument `value` is in a function symbol's bracket.
fn argument(ctx: &Context, value: ParamKey) -> PayloadTyArg {
    match value.node(ctx) {
        _ if let Some(origin) = value.origin(ctx) => origin_argument(ctx, origin, value.ty(ctx)),
        _ if is_type(ctx, value.ty(ctx)) => PayloadTyArg::Ty(resolve(ctx, value)),
        _ => PayloadTyArg::Val(value),
    }
}
