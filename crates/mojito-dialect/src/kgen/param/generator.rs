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

use mojito_types::param_expr::ParamError;
use mojito_types::types::GENERATOR_BINDER_OWNER;

use super::domain::{is_type, spelled, value_type};
use super::operator::get;
use super::type_value::{resolve, type_member};
use super::value::{PayloadValue, constant, constant_of, is_symbolic, spelled_value};
use super::{ParamKey, ParamPayload, PayloadBinder, PayloadNode, PayloadSlot};
use crate::kgen::parameter_evaluator::ParameterEvaluator;
use crate::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing, ScopedBinder};
use crate::kgen::pog::{ConstraintOwner, DeclExtra, PogList};
use crate::kgen::types::{FuncType, GeneratorType, ParamType, ParamTypeBody, TypeType};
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
pub fn bind_params(
    ctx: &Context,
    generator: ParamKey,
    args: &[PayloadSlot],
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
    let bindings = bindings(ctx, &ty.decls, args);
    match (&payload.node, &complete) {
        (PayloadNode::Constant(PayloadValue::FuncSymbol { symbol, arguments }), Some(complete))
            if function && arguments.is_empty() && closed =>
        {
            let specialized = PayloadValue::FuncSymbol {
                symbol: symbol.clone(),
                arguments: complete.iter().map(|arg| argument(ctx, *arg)).collect(),
            };
            let instance = bindings.rebound_type(ctx, ty.body)?;
            return if is_symbolic(ctx, &specialized) {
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
            let bindings = self::bindings(ctx, &own.decls, args);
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
            let result = value_type(ctx, bindings.rebound_type(ctx, ty.body)?);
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
                .map_or_default(|inner| self::bindings(ctx, &inner.decls, &filled));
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
            return bind_params(ctx, *inner, &merged);
        }
        _ => {}
    }
    let ty = if complete.is_some() {
        value_type(ctx, bindings.rebound_type(ctx, ty.body)?)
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
    let positions = signature.decls.iter().zip(0..);
    let owned = positions
        .clone()
        .all(|(decl, position)| declared(decl) == (GENERATOR_BINDER_OWNER, position));
    if owned || isa::<FuncType>(ctx, signature.body) {
        return declared_type(ctx, signature);
    }
    let renaming = Reowned {
        slots: positions
            .map(|(decl, position)| {
                let (owner, slot) = declared(decl);
                ((owner.to_string(), slot), position)
            })
            .collect(),
    };
    let mut renamed = Replacing::new(ctx, &renaming)
        .signature(&signature)
        .unwrap_or(signature);
    for (decl, position) in renamed.decls.iter_mut().zip(0..) {
        let (DeclExtra::Type { owner, slot, .. }
        | DeclExtra::Value { owner, slot }
        | DeclExtra::Origin { owner, slot, .. }) = decl;
        (*owner, *slot) = (GENERATOR_BINDER_OWNER.to_string(), position);
    }
    declared_type(ctx, renamed)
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

/// The signature of a generator, or of a generic function, of the type `ty`.
pub fn signature_of(ctx: &Context, ty: TypeHandle) -> Option<GeneratorType> {
    dyn_cast::<GeneratorType>(ctx, ty).map(|generator| generator.clone())
}

/// The declarations of `decls` bound to `args`, an unbound one left open.
fn bindings(ctx: &Context, decls: &[DeclExtra], args: &[PayloadSlot]) -> ParameterEvaluator {
    let mut bindings = ParameterEvaluator::new();
    for (decl, value) in decls.iter().zip(args) {
        let Some(value) = slot_value(value) else {
            continue;
        };
        let (owner, slot) = declared(decl);
        bindings.set_decl_binding(owner, slot, value);
        if let DeclExtra::Origin { origin, .. } = decl
            && let PayloadNode::Origin(value) = value.get(ctx).node
        {
            bindings.set_origin_binding(*origin, value);
        }
    }
    bindings
}

/// `signature` over the parameters `args` leaves unbound. A `where` clause of
/// a bound one goes with its declaration.
fn unbound(signature: &GeneratorType, args: &[PayloadSlot]) -> GeneratorType {
    let open: Vec<usize> = args
        .iter()
        .enumerate()
        .filter(|(_, slot)| **slot == PayloadSlot::Unbound)
        .map(|(position, _)| position)
        .collect();
    let constraints = signature.params.body_constraints.iter();
    let body_constraints = constraints
        .filter_map(|body| {
            let mut body = body.clone();
            if let ConstraintOwner::Decl(owner) = &mut body.decl {
                let kept = open.iter().position(|open| *open as u64 == *owner)?;
                *owner = kept as u64;
            }
            Some(body)
        })
        .collect();
    GeneratorType {
        inputs: open.iter().map(|at| signature.inputs[*at]).collect(),
        body: signature.body,
        params: PogList {
            pogs: open
                .iter()
                .map(|at| signature.params.pogs[*at].clone())
                .collect(),
            body_constraints,
        },
        decls: open.iter().map(|at| signature.decls[*at].clone()).collect(),
    }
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

/// `key` rebuilt through the folding constructors, so an operator left
/// unfolded over parameters that are now bound takes its value.
fn folded(ctx: &Context, key: ParamKey) -> Result<ParamKey, ParamError> {
    Replacing::new(ctx, &Folding).param(key)
}

/// Whether no parameter, index, or hole occurs in `key`.
fn is_closed(ctx: &Context, key: ParamKey) -> bool {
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

const fn slot_value(slot: &PayloadSlot) -> Option<ParamKey> {
    match slot {
        PayloadSlot::Bound(value) => Some(*value),
        PayloadSlot::Unbound => None,
    }
}

/// The identity of the parameter `decl` declares.
const fn declared(decl: &DeclExtra) -> (&str, u64) {
    let (DeclExtra::Type { owner, slot, .. }
    | DeclExtra::Value { owner, slot }
    | DeclExtra::Origin { owner, slot, .. }) = decl;
    (owner.as_str(), *slot)
}

/// Folds each operator, those kept as written among them. A type is left as it
/// is.
struct Folding;

impl ParameterReplacer for Folding {
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        let ctx = walk.context();
        let PayloadNode::Op { op, operands } = &key.get(ctx).node else {
            return Ok(None);
        };
        let operands = operands
            .iter()
            .map(|operand| walk.param(*operand))
            .collect::<Result<Vec<_>, _>>()?;
        get(ctx, op.0, &operands).map(Some)
    }

    fn try_replace_type(
        &self,
        _walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        Ok(Some(ty))
    }
}

/// Renames the parameters of a generator type to its own, each to the one at
/// its position.
struct Reowned {
    slots: HMap<(String, u64), u64>,
}

impl Reowned {
    fn renamed(&self, walk: &Replacing<'_, Self>, binder: &PayloadBinder) -> Option<PayloadBinder> {
        let slot = *self.slots.get(&(binder.owner.clone(), binder.slot))?;
        let own = ScopedBinder::Param {
            owner: binder.owner.clone(),
            slot: binder.slot,
        };
        (!walk.hides(&own)).then(|| PayloadBinder {
            owner: GENERATOR_BINDER_OWNER.to_string(),
            slot,
            name: binder.name.clone(),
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
