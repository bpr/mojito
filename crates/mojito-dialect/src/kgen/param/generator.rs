//! A generator applied to its parameters, upstream's `BindParamsAttr::get`.
//!
//! `mojito_types::param_expr::ParamContext::bind_params` and
//! `mojito_types::types::Ty::generator` are the check's copies, and a change
//! to one goes in both. An origin argument binds its declaration's binder in
//! the one [`ParameterEvaluator`] the values do, which the check does apart
//! (`ParamContext::{bind_shape_origins, bind_value_origins}`).

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;
use pliron::utils::table::HMap;

use mojito_types::param_expr::{ParamError, signature_owner};
use mojito_types::types::CONTRACT_BINDER_OWNER;

use super::domain::{is_type, spelled, value_type};
use super::order::same_type;
use super::type_value::{resolve, type_member};
use super::value::{PayloadValue, constant, constant_of, is_symbolic, spelled_value};
use super::{ParamKey, ParamPayload, PayloadBinder, PayloadNode, PayloadSlot};
use crate::kgen::parameter_evaluation_context::Evaluation;
use crate::kgen::parameter_evaluator::{
    ParameterEvaluator, folded, outside_one_signature, type_within_one_signature,
    within_one_signature,
};
use crate::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing, ScopedBinder};
use crate::kgen::pog::{
    ConstraintKey, ConstraintOwner, ConstraintPayload, DeclExtra, PassingKind, PogDefault, PogList,
    PogMetadata,
};
use crate::kgen::types::{FuncType, GeneratorType, ParamType, ParamTypeBody, TypeType};
use crate::kgen::utils::is_elaborated_parametric;
use crate::lit::types::TraitType;
use crate::type_facts::{erase_origins, literal_materializes_to};
use crate::types::{PayloadOriginKind, PayloadTyArg, dyn_cast, isa};

/// `generator` with `args` bound to its parameters in declaration order.
///
/// - Every slot of a constant generator bound is its body at the arguments,
///   and some of them the generator over the rest.
/// - Every slot of a generic function's symbol bound is its specialization
///   (`twice[4]`), and of a type's member read unapplied (`T.get`) the
///   member's application (`T.get[4]`).
/// - A binding of a partial binding binds the first's open slots.
/// - Any other generator is still a parameter and stays a node, typed as the
///   application's result or as the generator over the open slots.
///
/// What the arguments replace is evaluated in `context`.
pub fn bind_params(
    ctx: &Context,
    generator: ParamKey,
    args: &[PayloadSlot],
    context: Evaluation<'_>,
) -> Result<ParamKey, ParamError> {
    let payload = generator.get(ctx);
    let mismatch = |expected: String, found: String| ParamError::TypeMismatch {
        operation: "parameter binding".to_string(),
        expected,
        found,
    };
    let Some(ty) = signature_of(ctx, payload.ty) else {
        let found = spelled(ctx, payload.ty);
        return Err(mismatch("a generator".to_string(), found));
    };
    let arity = || format!("{} argument(s)", ty.decls.len());
    if args.len() != ty.decls.len() {
        return Err(mismatch(arity(), args.len().to_string()));
    }
    let function = isa::<FuncType>(ctx, ty.body);
    let complete: Option<Vec<ParamKey>> = args.iter().map(slot_value).collect();
    if function && complete.is_none() {
        return Err(mismatch(
            arity(),
            "a partial binding of a function".to_string(),
        ));
    }
    let closed = args
        .iter()
        .filter_map(slot_value)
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
    match (&payload.node, &complete) {
        (PayloadNode::Constant(PayloadValue::FuncSymbol { symbol, arguments }), Some(complete))
            if function && arguments.is_empty() && closed =>
        {
            let specialized = PayloadValue::FuncSymbol {
                symbol: symbol.clone(),
                arguments: complete.iter().map(|arg| argument(ctx, *arg)).collect(),
            };
            let instance = applied_type()?;
            return if is_symbolic(ctx, &specialized, false) {
                Err(ParamError::NotConstant(spelled_value(ctx, &specialized)))
            } else {
                Ok(constant(ctx, instance, specialized))
            };
        }
        (PayloadNode::Constant(PayloadValue::Generator { ty: own, body }), _) => {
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
        (
            PayloadNode::TypeMember {
                subject,
                name,
                args: applied,
            },
            Some(complete),
        ) if applied.is_empty() => {
            let result = value_type(ctx, applied_type()?);
            return Ok(type_member(ctx, *subject, name, complete.clone(), result));
        }
        (
            PayloadNode::BindParams {
                generator: inner,
                args: bound,
            },
            _,
        ) => {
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
            let fresh = signature_of(ctx, inner.get(ctx).ty)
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
    let node = PayloadNode::BindParams {
        generator,
        args: args.to_vec(),
    };
    Ok(Uniqued::new(ctx, ParamPayload { ty, node }))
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
    declared_type(ctx, reowned(ctx, signature, false))
}

/// What the generic function type `signature` is as a contract: its parameters
/// its own by position, each spelled by it (`$0` the first).
///
/// A parameter's name, default, and inference marker govern a call through the
/// contract, and a clause's message and location its diagnostic, so none is
/// kept. `mojito_types::types::erase_generic_callable_binders` is the check's
/// copy.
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
        body.constraint = condition(ctx, body.constraint);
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
/// `mojito_types::types::GeneratorTy::body_of` is the check's copy.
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
/// or a literal that materializes at it. The parameters of each are its own by
/// position ([`generator_type`]), so none is renamed to compare them, and no
/// origin of a result is compared, which the check has proved.
/// `mojito_types::types::generator_converts` is the check's copy.
pub fn generator_converts(ctx: &Context, found: TypeHandle, declared: TypeHandle) -> bool {
    let generator =
        |ty| signature_of(ctx, ty).filter(|generator| !isa::<FuncType>(ctx, generator.body));
    let Some((found, declared)) = generator(found).zip(generator(declared)) else {
        return false;
    };
    let result = |generator: &GeneratorType| erase_origins(ctx, generator.body);
    same_signature(ctx, &found, &declared)
        && (same_type(ctx, result(&found), result(&declared))
            || literal_materializes_to(ctx, found.body, declared.body))
}

/// Whether two generators declare the same parameters.
///
/// Position by position, they are of one kind, one type or set of bounds, and
/// the same infer-only and variadic markers. Names are the declarations' own
/// and take no part.
/// `mojito_types::types::same_generator_signature` is the check's copy.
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
        ) => lit == more_lit && mlir_origin == more_mlir_origin,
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
/// or hole occurs in it, nor in a type it holds.
pub fn names_no_parameter(ctx: &Context, key: ParamKey) -> bool {
    match &key.get(ctx).node {
        PayloadNode::DeclRef(_)
        | PayloadNode::IndexRef { .. }
        | PayloadNode::Hole { .. }
        | PayloadNode::Unsolved => false,
        PayloadNode::TypeShape(ty) => !is_elaborated_parametric(ctx, *ty),
        node => node
            .operands()
            .iter()
            .all(|part| names_no_parameter(ctx, *part)),
    }
}

/// Whether no parameter, index, or hole occurs in `key`.
pub fn is_closed(ctx: &Context, key: ParamKey) -> bool {
    let node = &key.get(ctx).node;
    !matches!(
        node,
        PayloadNode::DeclRef(_)
            | PayloadNode::IndexRef { .. }
            | PayloadNode::Hole { .. }
            | PayloadNode::Unsolved
            | PayloadNode::TypeShape(_)
            | PayloadNode::PackQuery { .. }
    ) && node.operands().iter().all(|part| is_closed(ctx, *part))
}

/// Whether `key`, or an operand below it, applies a function.
pub fn applies(ctx: &Context, key: ParamKey) -> bool {
    let node = &key.get(ctx).node;
    matches!(node, PayloadNode::Apply { .. })
        || node.operands().iter().any(|part| applies(ctx, *part))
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
        let Some(value) = slot_value(value) else {
            continue;
        };
        let (owner, slot) = decl.id();
        bindings.set_decl_binding(owner, slot, value);
        if let DeclExtra::Origin { origin, .. } = decl
            && let PayloadNode::Origin(value) = value.get(ctx).node
        {
            bindings.set_origin_binding(*origin, value);
        }
    }
    bindings
}

/// `signature` over parameters its own by position, each spelled by it when
/// `spelled`.
fn reowned(ctx: &Context, signature: GeneratorType, spelled: bool) -> GeneratorType {
    let slots = (signature.decls.iter().zip(0..))
        .map(|(decl, position)| {
            let (owner, slot) = decl.id();
            ((owner.to_string(), slot), position)
        })
        .collect();
    let mut reowned = Replacing::new(ctx, &Reowned { slots, spelled })
        .signature(&signature)
        .unwrap_or(signature);
    for (decl, position) in reowned.decls.iter_mut().zip(0..) {
        let (DeclExtra::Type { owner, slot, .. }
        | DeclExtra::Value { owner, slot }
        | DeclExtra::Origin { owner, slot, .. }) = decl;
        (*owner, *slot) = (CONTRACT_BINDER_OWNER.to_string(), position);
    }
    reowned
}

/// The spelling of the parameter at `position` that no declaration names.
fn positional_name(position: u64) -> String {
    format!("${position}")
}

/// The condition a `where` clause states, without its location and its message.
fn condition(ctx: &Context, clause: ConstraintKey) -> ConstraintKey {
    match clause.get(ctx) {
        ConstraintPayload::Located { clause, .. } => condition(ctx, *clause),
        ConstraintPayload::WithMessage { condition, .. } => *condition,
        _ => clause,
    }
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

/// The parameter argument `value` is in a function symbol's bracket.
fn argument(ctx: &Context, value: ParamKey) -> PayloadTyArg {
    let payload = value.get(ctx);
    match &payload.node {
        PayloadNode::Origin(origin) => PayloadTyArg::Origin {
            origin: *origin,
            kind: PayloadOriginKind::Origin,
        },
        _ if is_type(ctx, payload.ty) => PayloadTyArg::Ty(resolve(ctx, value)),
        _ => PayloadTyArg::Val(value),
    }
}

const fn slot_value(slot: &PayloadSlot) -> Option<ParamKey> {
    match slot {
        PayloadSlot::Bound(value) => Some(*value),
        PayloadSlot::Unbound => None,
    }
}

/// Renames the parameters of a generator type to its own, each to the slot at
/// its position, which a signature inside the type names a depth further out.
struct Reowned {
    slots: HMap<(String, u64), u64>,
    /// Whether each is spelled by its position, or as it was declared.
    spelled: bool,
}

impl Reowned {
    fn renamed(&self, walk: &Replacing<'_, Self>, binder: &PayloadBinder) -> Option<PayloadBinder> {
        let named = walk.outside(binder)?;
        let slot = *self.slots.get(&(named.owner, named.slot))?;
        Some(PayloadBinder {
            owner: signature_owner(walk.signatures()).into_owned(),
            slot,
            name: if self.spelled {
                positional_name(slot)
            } else {
                named.name
            },
        })
    }
}

impl ParameterReplacer for Reowned {
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        let ctx = walk.context();
        let payload = key.get(ctx);
        let PayloadNode::DeclRef(binder) = &payload.node else {
            return Ok(None);
        };
        self.renamed(walk, binder)
            .map(|binder| {
                let ty = walk.declared(payload.ty)?;
                let node = PayloadNode::DeclRef(binder);
                Ok(Uniqued::new(ctx, ParamPayload { ty, node }))
            })
            .transpose()
    }

    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        let Some(ParamTypeBody::Binder {
            binder,
            bounds,
            callable_bound,
            trait_param,
        }) = dyn_cast::<ParamType>(ctx, ty).map(|held| held.0.clone())
        else {
            return Ok(None);
        };
        let Some(renamed) = self.renamed(walk, &binder) else {
            return Ok(None);
        };
        let body = ParamTypeBody::Binder {
            binder: renamed,
            bounds,
            callable_bound: callable_bound.map(|bound| walk.ty(bound)).transpose()?,
            trait_param: trait_param.map(|binder| self.renamed(walk, &binder).unwrap_or(binder)),
        };
        Ok(Some(ParamType::get(ctx, body).into()))
    }

    fn try_replace_binder(
        &self,
        walk: &mut Replacing<'_, Self>,
        binder: &PayloadBinder,
    ) -> Replaced<ParamKey> {
        let ctx = walk.context();
        Ok(self.renamed(walk, binder).map(|binder| {
            // The constraint reads the binder alone, whatever types it.
            let ty = TypeType::get(ctx).into();
            let node = PayloadNode::DeclRef(binder);
            Uniqued::new(ctx, ParamPayload { ty, node })
        }))
    }

    fn binds(&self, binder: &ScopedBinder) -> bool {
        matches!(binder, ScopedBinder::Param { owner, slot }
            if self.slots.contains_key(&(owner.clone(), *slot)))
    }
}
