//! Parameter references replaced by their bound values.
//!
//! This is upstream's `ParameterEvaluator` (`ParameterEvaluator.h`), beside the
//! raising of a parameter's free signature indices, its `IndexDepthAdjuster`
//! (`KGENParameters.h`).
//!
//! [`ParameterEvaluator`] binds a declared parameter by its identity and a
//! signature's slot by its position. A type parameter is bound to the parameter
//! that is its type, a pack to its list, and an origin parameter to its origin.
//!
//! What answers the queries among the parameters it rebuilds is its
//! [`parameter_evaluation_context`](super::parameter_evaluation_context), and
//! it replaces only the arm of a conditional that is taken.

use std::cell::RefCell;

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::utils::table::HMap;

use super::param::boolean::{cond, truth};
use super::param::conversion::{bool_at, constant_as};
use super::param::domain::{
    LiteralKind, holds_value, is_function, is_list_of, is_type, is_unresolved_struct, literal_slot,
    same_kind, spelled, typed_by_binder,
};
use super::param::generator::generator_converts;
use super::param::list::{elements, list_at};
use super::param::struct_value::{frozen, struct_value};
use super::param::type_value::{resolve, type_shape};
use super::param::value::{PayloadValue, constant_of};
use super::param::{ParamKey, PayloadBinder, PayloadNode, order, spelled_param};
use super::parameter_evaluation_context::{CallEvaluation, Evaluation, refolded};
use super::parameter_replacer::{ParameterReplacer, Replaced, Replacing, ScopedBinder};
use super::types::{GeneratorType, ParamListType, ParamType, ParamTypeBody, TypeType};
use crate::conformance::trait_set;
use crate::kgen::param::attrs::{ParamDeclRefAttr, ParamIndexRefAttr};
use crate::kgen::param::binder::{ParamId, signature_depth, signature_owner};
use crate::kgen::param::error::ParamError;
use crate::kgen::param::param_op::ParamOp;
use crate::lit::attrs::{LITStructAttr, PayloadField};
use crate::lit::origin::{OriginKey, OriginPayload, origin_of, renamed_binder};
use crate::lit::types::{MetaType, StructType, TraitType};
use crate::mojito::RuntimePackType;
use crate::types::{PayloadTyArg, dyn_cast, isa};

/// The values bound to parameters, which a type's or a parameter's references
/// to them are replaced by, and the context that answers what is left.
#[derive(Default)]
pub struct ParameterEvaluator<'c> {
    decls: HMap<(String, u64), ParamKey>,
    origins: HMap<ParamId, OriginKey>,
    /// One frame per signature, the outermost first.
    frames: Vec<Vec<Option<ParamKey>>>,
    context: Evaluation<'c>,
}

impl<'c> ParameterEvaluator<'c> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Ask `context` of each parameter and each type whose parts are replaced.
    pub fn set_evaluation_context(&mut self, context: Evaluation<'c>) {
        self.context = context;
    }

    /// Bind the parameter `owner` declares at `slot` to `value`.
    pub fn set_decl_binding(&mut self, owner: &str, slot: u64, value: ParamKey) {
        self.decls.insert((owner.to_string(), slot), value);
    }

    /// Bind the type parameter `owner` declares at `slot` to the type `ty`.
    pub fn set_type_binding(&mut self, ctx: &Context, (owner, slot): (&str, u64), ty: TypeHandle) {
        self.set_decl_binding(owner, slot, type_shape(ctx, ty, TypeType::get(ctx).into()));
    }

    /// Bind the origin parameter `id` to `origin`.
    pub fn set_origin_binding(&mut self, id: &ParamId, origin: OriginKey) {
        self.origins.insert(id.clone(), origin);
    }

    /// Bind the slots of a signature inside every one already bound.
    pub fn append_index_binding(&mut self, slots: Vec<Option<ParamKey>>) {
        self.frames.push(slots);
    }

    /// The type `ty` at the bound values.
    pub fn rebound_type(&self, ctx: &Context, ty: TypeHandle) -> Result<TypeHandle, ParamError> {
        Replacing::new(ctx, self).ty(ty)
    }

    /// The parameter `key` at the bound values.
    pub fn rebound_param(&self, ctx: &Context, key: ParamKey) -> Result<ParamKey, ParamError> {
        Replacing::new(ctx, self).param(key)
    }

    /// The origin `origin` at the bound values.
    pub fn rebound_origin(
        &self,
        ctx: &Context,
        origin: OriginKey,
    ) -> Result<OriginKey, ParamError> {
        Replacing::new(ctx, self).origin(origin)
    }

    /// The parameter `key` at the bound values where its value is needed: each
    /// operator over constants takes its value, and so do the length of a
    /// constant list and a construction whose spelling is a constant. A call
    /// (`Int(4) // 2`) stays one, which only a context that knows its
    /// callee answers.
    pub fn evaluated_param(&self, ctx: &Context, key: ParamKey) -> Result<ParamKey, ParamError> {
        let mut calls = ParameterEvaluator::new();
        calls.set_evaluation_context(Some(&CallEvaluation));
        calls.rebound_param(ctx, folded(ctx, self.rebound_param(ctx, key)?)?)
    }

    /// The compile-time value `value` at the bound values.
    pub fn rebound_value(
        &self,
        ctx: &Context,
        value: &PayloadValue,
    ) -> Result<PayloadValue, ParamError> {
        Replacing::new(ctx, self).value(value)
    }

    /// The parameter argument `argument` at the bound values.
    pub fn rebound_argument(
        &self,
        ctx: &Context,
        argument: &PayloadTyArg,
    ) -> Result<PayloadTyArg, ParamError> {
        Replacing::new(ctx, self).ty_arg(argument)
    }

    /// The declarations and the body of `generator` at the bound values, its own
    /// parameters among those bound.
    pub fn rebound_signature(
        &self,
        ctx: &Context,
        generator: &GeneratorType,
    ) -> Result<GeneratorType, ParamError> {
        Replacing::new(ctx, self).signature(generator)
    }

    /// The value of the binder a part names, unless a signature around the
    /// part redeclares it.
    fn declared(&self, walk: &Replacing<'_, Self>, binder: &PayloadBinder) -> Option<ParamKey> {
        let binder = walk.outside(binder)?;
        self.decls.get(&(binder.owner, binder.slot)).copied()
    }

    /// The value of slot `index` of the signature `outer` scopes out of the
    /// innermost bound one.
    fn indexed(&self, outer: u32, index: u32) -> Option<ParamKey> {
        let innermost = self.frames.len().checked_sub(1)?;
        let frame = innermost.checked_sub(usize::try_from(outer).ok()?)?;
        *self.frames[frame].get(usize::try_from(index).ok()?)?
    }

    /// The parameter bound to the reference `key`, and the taken arm of a
    /// conditional; `None` for any other parameter.
    fn bound_param(&self, walk: &mut Replacing<'_, Self>, key: ParamKey) -> Replaced<ParamKey> {
        let ctx = walk.context();
        let value = if let Some(binder) = key.decl_ref(ctx) {
            self.declared(walk, binder)
        } else if let Some(read) = key.dyn_cast::<ParamIndexRefAttr>(ctx) {
            (read.depth.checked_sub(walk.depth())).and_then(|outer| self.indexed(outer, read.index))
        } else {
            return narrowed_cond(walk, key);
        };
        value.map(|value| bound(walk, key, value)).transpose()
    }

    /// The type bound to the binder `ty` reads. A type binder's reference is
    /// the type it is bound to, and a pack's the types of its list, held
    /// together until the spread naming them.
    fn bound_type(&self, walk: &Replacing<'_, Self>, ty: TypeHandle) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        let value = match dyn_cast::<ParamType>(ctx, ty).as_deref() {
            Some(ParamType(ParamTypeBody::Binder { binder, .. })) => self.declared(walk, binder),
            _ => None,
        };
        let Some(value) = value else {
            return Ok(None);
        };
        let value = raised_into(walk, value)?;
        let held = value.ty(ctx);
        if holds_value(ctx, held) || is_type(ctx, held) {
            return Ok(Some(resolve(ctx, value)));
        }
        Ok(Some(
            if let Some(types) = elements(ctx, value, self.context)? {
                let types = types.into_iter().map(|ty| resolve(ctx, ty)).collect();
                RuntimePackType::get(ctx, types).into()
            } else {
                let body = spread(ctx, value).unwrap_or(ParamTypeBody::Expr(value));
                ParamType::get(ctx, body).into()
            },
        ))
    }
}

impl ParameterReplacer for ParameterEvaluator<'_> {
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        let bound = self.bound_param(walk, key)?;
        let Some(context) = self.context else {
            return Ok(bound);
        };
        let constructed = match bound {
            None if context.runs_applications() => constructed(walk, key)?,
            bound => bound,
        };
        let replaced = constructed.map_or_else(|| walk.param_parts(key), Ok)?;
        let answer = context.evaluate_expression(walk.context(), replaced)?;
        Ok(Some(answer.unwrap_or(replaced)))
    }

    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let bound = self.bound_type(walk, ty)?;
        let Some(context) = self.context else {
            return Ok(bound);
        };
        if let Some(whole) = isa::<StructType>(walk.context(), ty)
            .then(|| context.evaluate_struct(walk.context(), ty))
            .flatten()
        {
            return Ok(Some(whole));
        }
        let replaced = bound.map_or_else(|| walk.type_parts(ty), Ok)?;
        let answer = context.evaluate_type(walk.context(), replaced);
        Ok(Some(answer.unwrap_or(replaced)))
    }

    fn try_replace_origin(
        &self,
        walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        let ctx = walk.context();
        let (binder, place) = match origin.get(ctx) {
            OriginPayload::Binder(binder) => (binder, false),
            OriginPayload::OriginOf(binder) => (binder, true),
            _ => return Ok(None),
        };
        walk.outside(binder)
            .and_then(|binder| self.origins.get(&binder.param_id()))
            .map(|bound| {
                let bound = origin_raised_into(walk, *bound)?;
                Ok(if place { origin_of(ctx, bound) } else { bound })
            })
            .transpose()
    }

    fn try_replace_binder(
        &self,
        walk: &mut Replacing<'_, Self>,
        binder: &PayloadBinder,
    ) -> Replaced<ParamKey> {
        self.declared(walk, binder)
            .map(|value| raised_into(walk, value))
            .transpose()
    }

    fn binds(&self, binder: &ScopedBinder) -> bool {
        let ScopedBinder { owner, slot } = binder;
        self.decls.contains_key(&(owner.clone(), *slot))
            || (self.origins).contains_key(&ParamId::new(owner, *slot as usize))
    }

    fn evaluation_context(&self) -> Evaluation<'_> {
        self.context
    }
}

/// Each declared parameter the type or expression `part` names that no
/// signature within it declares, an origin's among them, upstream's
/// `collectParameterReferences`.
///
/// # Errors
///
/// A type of no kind the replacer lists.
pub fn parameter_references(
    ctx: &Context,
    part: &PayloadTyArg,
) -> Result<Vec<PayloadBinder>, ParamError> {
    let references = References::default();
    Replacing::new(ctx, &references).ty_arg(part)?;
    Ok(references.found.into_inner())
}

/// Each of [`parameter_references`] but an origin's.
///
/// # Errors
///
/// A type of no kind the replacer lists.
pub fn value_parameter_references(
    ctx: &Context,
    part: &PayloadTyArg,
) -> Result<Vec<PayloadBinder>, ParamError> {
    let references = References {
        skips_origins: true,
        ..References::default()
    };
    Replacing::new(ctx, &references).ty_arg(part)?;
    Ok(references.found.into_inner())
}

/// `key` inside `by` more parameter scopes: each signature index free in it
/// names a scope that many further out.
pub fn raised(ctx: &Context, key: ParamKey, by: u32) -> Result<ParamKey, ParamError> {
    raised_by(by).map_or(Ok(key), |adjuster| {
        Replacing::new(ctx, &adjuster).param(key)
    })
}

/// `key`, named outside a signature, as a part of that signature names it.
pub fn within_one_signature(ctx: &Context, key: ParamKey) -> Result<ParamKey, ParamError> {
    Replacing::new(ctx, &IndexDepthAdjuster::INTO).param(key)
}

/// `ty`, named outside a signature, as a part of that signature names it.
pub fn type_within_one_signature(ctx: &Context, ty: TypeHandle) -> Result<TypeHandle, ParamError> {
    Replacing::new(ctx, &IndexDepthAdjuster::INTO).ty(ty)
}

/// `ty`, a part of a signature that names none of its own parameters, as it is
/// named outside that signature.
pub fn outside_one_signature(ctx: &Context, ty: TypeHandle) -> Result<TypeHandle, ParamError> {
    Replacing::new(ctx, &IndexDepthAdjuster::OUT_OF).ty(ty)
}

/// `key` rebuilt through the folding constructors, so an operator
/// over parameters that are now bound takes its value. A type `key`
/// holds is left as it is.
pub fn folded(ctx: &Context, key: ParamKey) -> Result<ParamKey, ParamError> {
    Replacing::new(ctx, &Folding).param(key)
}

/// `key`, a parameter from outside `walk`, as the part `walk` is at names it.
pub fn raised_into<R: ParameterReplacer + ?Sized>(
    walk: &Replacing<'_, R>,
    key: ParamKey,
) -> Result<ParamKey, ParamError> {
    adjuster_into(walk).map_or(Ok(key), |adjuster| {
        Replacing::new(walk.context(), &adjuster).param(key)
    })
}

/// [`raised_into`] for an origin.
pub fn origin_raised_into<R: ParameterReplacer + ?Sized>(
    walk: &Replacing<'_, R>,
    origin: OriginKey,
) -> Result<OriginKey, ParamError> {
    adjuster_into(walk).map_or(Ok(origin), |adjuster| {
        Replacing::new(walk.context(), &adjuster).origin(origin)
    })
}

/// The list of the pack `pack` spreads (`*Us`), typed by the pack's bound: what a parameter pack the spread is passed
/// to is bound to. `None` for any other type.
pub fn spread_list(ctx: &Context, pack: TypeHandle) -> Option<ParamKey> {
    let held = dyn_cast::<ParamType>(ctx, pack)?;
    let ParamTypeBody::Binder {
        binder,
        bounds,
        trait_param,
        ..
    } = &held.0
    else {
        return None;
    };
    let name = binder.name.strip_prefix('*')?.to_string();
    let list = PayloadBinder {
        name,
        ..binder.clone()
    };
    let ty = type_pack_type(ctx, bounds, trait_param.as_ref());
    Some(ParamDeclRefAttr::get(ctx, list, ty))
}

/// The type of the list a type pack binds: a list of the types that meet `bounds`, or the trait `trait_param`
/// is.
pub fn type_pack_type(
    ctx: &Context,
    bounds: &[String],
    trait_param: Option<&PayloadBinder>,
) -> TypeHandle {
    let traits = if bounds.is_empty() {
        vec![ANY_TYPE.to_string()]
    } else {
        trait_set(bounds.iter().cloned())
    };
    let element = TraitType::get(ctx, traits).into();
    let element = trait_param.map_or(element, |bound| {
        let ty = MetaType::get(ctx, element).into();
        let bound = ParamDeclRefAttr::get(ctx, bound.clone(), ty);
        ParamType::get(ctx, ParamTypeBody::Expr(bound)).into()
    });
    ParamListType::get(ctx, element).into()
}

/// The trait bounding a pack that declares no bound.
const ANY_TYPE: &str = "AnyType";

/// A replacer that replaces nothing and keeps each parameter it is asked of.
#[derive(Default)]
struct References {
    found: RefCell<Vec<PayloadBinder>>,
    /// Whether an origin parameter, and the type of an origin, is left out.
    skips_origins: bool,
}

impl References {
    fn note(&self, walk: &Replacing<'_, Self>, binder: &PayloadBinder) {
        self.found.borrow_mut().extend(walk.outside(binder));
    }
}

impl ParameterReplacer for References {
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        if let Some(binder) = key.decl_ref(walk.context()) {
            self.note(walk, binder);
        }
        Ok(None)
    }

    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        if let Some(ParamType(ParamTypeBody::Binder { binder, .. })) =
            dyn_cast::<ParamType>(walk.context(), ty).as_deref()
        {
            self.note(walk, binder);
        }
        Ok(None)
    }

    fn try_replace_binder(
        &self,
        walk: &mut Replacing<'_, Self>,
        binder: &PayloadBinder,
    ) -> Replaced<ParamKey> {
        self.note(walk, binder);
        Ok(None)
    }

    fn try_replace_origin(
        &self,
        walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        let node = origin.get(walk.context());
        if self.skips_origins {
            return Ok(node.is_root().then_some(origin));
        }
        if let OriginPayload::Binder(binder) | OriginPayload::OriginOf(binder) = node {
            self.note(walk, binder);
        }
        Ok(None)
    }

    fn binds(&self, _binder: &ScopedBinder) -> bool {
        true
    }
}

/// Upstream's `IndexDepthAdjuster`: raises the depth of each reference by
/// position free in what it walks.
struct IndexDepthAdjuster {
    /// By how many scopes an index reference is raised.
    by: i32,
    /// By how many signatures a signature's slot is.
    signatures: i32,
}

impl IndexDepthAdjuster {
    /// The raise of a part moved into a signature.
    const INTO: Self = Self {
        by: 1,
        signatures: 1,
    };
    /// The lowering of a part moved out of the signature around it.
    const OUT_OF: Self = Self {
        by: -1,
        signatures: -1,
    };

    /// The slot `binder` raised, `None` where it stays.
    fn slot(&self, walk: &Replacing<'_, Self>, binder: &PayloadBinder) -> Option<PayloadBinder> {
        let depth = signature_depth(&binder.owner)
            .filter(|depth| self.signatures != 0 && *depth >= walk.signatures())?;
        Some(PayloadBinder {
            owner: signature_owner(depth.checked_add_signed(self.signatures)?).into_owned(),
            ..binder.clone()
        })
    }
}

impl ParameterReplacer for IndexDepthAdjuster {
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        let ctx = walk.context();
        if let Some(binder) = key.decl_ref(ctx) {
            let Some(slot) = self.slot(walk, binder) else {
                return Ok(None);
            };
            let ty = walk.declared(key.ty(ctx))?;
            return Ok(Some(ParamDeclRefAttr::get(ctx, slot, ty)));
        }
        let Some(read) = key.dyn_cast::<ParamIndexRefAttr>(ctx) else {
            return Ok(None);
        };
        if read.depth < walk.depth() {
            return Ok(Some(key));
        }
        let ty = walk.declared(read.ty)?;
        let depth = read.depth.saturating_add_signed(self.by);
        Ok(Some(ParamIndexRefAttr::get(ctx, depth, read.index, ty)))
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
        let Some(slot) = self.slot(walk, &binder) else {
            return Ok(None);
        };
        let body = ParamTypeBody::Binder {
            binder: slot,
            bounds,
            callable_bound: callable_bound.map(|bound| walk.ty(bound)).transpose()?,
            trait_param: trait_param.map(|binder| self.slot(walk, &binder).unwrap_or(binder)),
        };
        Ok(Some(ParamType::get(ctx, body).into()))
    }

    fn try_replace_binder(
        &self,
        walk: &mut Replacing<'_, Self>,
        binder: &PayloadBinder,
    ) -> Replaced<ParamKey> {
        let ctx = walk.context();
        Ok(self.slot(walk, binder).map(|slot| {
            // The constraint reads the binder alone, whatever types it.
            let ty = TypeType::get(ctx).into();
            ParamDeclRefAttr::get(ctx, slot, ty)
        }))
    }

    fn try_replace_origin(
        &self,
        walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        let ctx = walk.context();
        renamed_binder(ctx, origin, |binder| self.slot(walk, binder))
            .map(|renamed| walk.root_type(renamed))
            .transpose()
    }
}

/// Folds each operator, those kept as written among them, and leaves a type as
/// it is.
struct Folding;

impl ParameterReplacer for Folding {
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        let rebuilt = narrowed_cond(walk, key)?.map_or_else(|| walk.param_parts(key), Ok)?;
        let folded = refolded(walk.context(), rebuilt)?;
        Ok(Some(folded.unwrap_or(rebuilt)))
    }

    fn try_replace_type(
        &self,
        _walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        Ok(Some(ty))
    }
}

/// The conditional `key` with its parts replaced, `None` for any other
/// parameter, upstream's `ParameterEvaluator::narrowCondOp`.
///
/// Once the condition is constant only the arm it takes is replaced. The other
/// is left unevaluated, as it may have no value (`Ts[n]` for an `n` past the
/// list).
fn narrowed_cond<R: ParameterReplacer>(
    walk: &mut Replacing<'_, R>,
    key: ParamKey,
) -> Replaced<ParamKey> {
    let ctx = walk.context();
    let Some((ParamOp::Cond, [condition, then_value, else_value])) = key.operator(ctx) else {
        return Ok(None);
    };
    let replaced = walk.param(*condition)?;
    if let Some(taken) = truth(ctx, replaced) {
        return walk
            .param(if taken { *then_value } else { *else_value })
            .map(Some);
    }
    let replaced = [replaced, walk.param(*then_value)?, walk.param(*else_value)?];
    if replaced == [*condition, *then_value, *else_value] {
        return Ok(Some(key));
    }
    cond(ctx, replaced).map(Some)
}

/// The constant the construction `key` is over its replaced fields, whose
/// spelling is not entered. `None` while a field has no value, and for any
/// other parameter.
fn constructed<R: ParameterReplacer>(
    walk: &mut Replacing<'_, R>,
    key: ParamKey,
) -> Replaced<ParamKey> {
    let ctx = walk.context();
    let Some(held) = key.dyn_cast::<LITStructAttr>(ctx) else {
        return Ok(None);
    };
    let fields = (held.fields.iter())
        .map(|field| {
            Ok(PayloadField {
                name: field.name.clone(),
                value: walk.param(field.value)?,
            })
        })
        .collect::<Result<Vec<_>, ParamError>>()?;
    let built = struct_value(ctx, &fields, held.spelling);
    if built.value(ctx).is_some() {
        return Ok(Some(built));
    }
    frozen(ctx, built)
        .map(|value| constant_of(ctx, value))
        .transpose()
}

/// The adjuster raising by `by` scopes, `None` for none.
fn raised_by(by: u32) -> Option<IndexDepthAdjuster> {
    (by > 0).then_some(IndexDepthAdjuster {
        by: by.cast_signed(),
        signatures: 0,
    })
}

/// The raise that moves a parameter from outside `walk` to the part it is at.
fn adjuster_into<R: ParameterReplacer + ?Sized>(
    walk: &Replacing<'_, R>,
) -> Option<IndexDepthAdjuster> {
    (walk.depth() > 0).then(|| IndexDepthAdjuster {
        by: walk.depth().cast_signed(),
        signatures: walk.signatures().cast_signed(),
    })
}

/// The spread of the pack whose list `list` names, which a forwarded pack
/// (`f[*Us]()`) binds: the inverse of [`spread_list`].
fn spread(ctx: &Context, list: ParamKey) -> Option<ParamTypeBody> {
    let pack = list.decl_ref(ctx)?;
    let element = dyn_cast::<ParamListType>(ctx, list.ty(ctx))?.0;
    let traits = |ty| dyn_cast::<TraitType>(ctx, ty).map(|traits| traits.0.clone());
    let (bounds, trait_param) = match dyn_cast::<ParamType>(ctx, element).as_deref() {
        Some(ParamType(ParamTypeBody::Expr(bound))) => {
            let binder = bound.decl_ref(ctx)?;
            let declared = dyn_cast::<MetaType>(ctx, bound.ty(ctx))?.0;
            (traits(declared)?, Some(binder.clone()))
        }
        _ => (traits(element)?, None),
    };
    Some(ParamTypeBody::Binder {
        binder: PayloadBinder {
            name: format!("*{}", pack.name),
            ..pack.clone()
        },
        bounds,
        callable_bound: None,
        trait_param,
    })
}

/// `value` where the reference `key` was: at the type the reference declares,
/// and raised past the scopes the walk is in.
///
/// A reference typed by an earlier parameter (`c: Scalar[dtype]`) is typed at
/// that one's value. One a type binder still types takes the value as it is
/// typed, since its declaration's application solved the type from it.
fn bound(
    walk: &mut Replacing<'_, ParameterEvaluator<'_>>,
    key: ParamKey,
    value: ParamKey,
) -> Result<ParamKey, ParamError> {
    let ctx = walk.context();
    let declared = walk.declared(key.ty(ctx))?;
    let value = if typed_by_binder(ctx, declared) {
        value
    } else {
        typed(ctx, key, value, declared)?
    };
    raised_into(walk, value)
}

/// `value` as a value of the type `declared` of the reference `key`.
fn typed(
    ctx: &Context,
    key: ParamKey,
    value: ParamKey,
    declared: TypeHandle,
) -> Result<ParamKey, ParamError> {
    let value = bool_at(ctx, value, declared)?;
    let literal = |ty| literal_slot(ctx, ty).map(|(kind, _)| kind);
    let value = match value.node(ctx) {
        // A literal bound at a literal's type is that literal, whose own type
        // carries the value the binding of the type's slot keys.
        Some(PayloadNode::Constant(held))
            if literal(declared).is_some_and(|kind| match held {
                PayloadValue::Str(_) => {
                    kind == LiteralKind::String && literal(value.ty(ctx)) == Some(kind)
                }
                PayloadValue::IntLiteral(_) => kind == LiteralKind::Int,
                PayloadValue::FloatLiteral(_) => kind == LiteralKind::Float,
                _ => false,
            }) =>
        {
            return Ok(value);
        }
        Some(PayloadNode::Constant(held)) => {
            let function_list = matches!(held, PayloadValue::Tuple(_))
                && dyn_cast::<ParamListType>(ctx, declared)
                    .is_some_and(|list| is_function(ctx, list.0));
            if (holds_value(ctx, declared) || function_list)
                && !order::same_type(ctx, value.ty(ctx), declared)
            {
                constant_as(ctx, held, declared)?
            } else {
                value
            }
        }
        _ => list_at(ctx, value, declared),
    };
    let found = value.ty(ctx);
    if converts(ctx, found, declared) {
        return Ok(value);
    }
    Err(ParamError::TypeMismatch {
        operation: format!("binding of '{}'", spelled_param(ctx, key)),
        expected: spelled(ctx, declared),
        found: spelled(ctx, found),
    })
}

/// Whether a parameter declared at the type `declared` holds a value of the
/// type `found`: one of its kind, a generator or a trait its own converts to,
/// a frozen struct named by its template, or a list of its elements.
fn converts(ctx: &Context, found: TypeHandle, declared: TypeHandle) -> bool {
    let trait_metatype =
        |ty| dyn_cast::<MetaType>(ctx, ty).is_some_and(|meta| isa::<TraitType>(ctx, meta.0));
    same_kind(ctx, found, declared)
        || is_unresolved_struct(ctx, found, declared)
        || is_list_of(ctx, found, declared)
        || trait_metatype(found) && trait_metatype(declared)
        || generator_converts(ctx, found, declared)
}
