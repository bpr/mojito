//! The types and arguments of a declaration at an instance, as upstream's
//! elaborator rewrites an op's types through its `ParameterEvaluator`.
//!
//! [`InstanceTypes`] is the replacer: each parameter a type holds is
//! [`super::evaluator`]'s, a parameter's own type is the one the instance
//! binds, and an associated type is read from its struct's declaration op.
//! What Mojito adds to upstream's replacement is an instance's own form:
//!
//! - A concrete application of a generic struct takes its instance symbol,
//!   and a literal type among its arguments is the type it materializes to.
//! - An argument naming a parameter the instance removed is erased
//!   ([`PayloadValue::RemovedArg`]), as upstream's generator spells
//!   `_REMOVED_ARG`, and so is an origin's `mut=` argument nothing decides.
//!
//! An instance's origin parameters stay unspecialized, as upstream keeps
//! them, so an origin closes only in the mutability a cast reads.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;
use mojito_dialect::instantiation::default_literal;
use mojito_dialect::kgen::declared_params::computed_spread;
use mojito_dialect::kgen::param::PayloadNode;
use mojito_dialect::kgen::param::boolean::bool_constant;
use mojito_dialect::kgen::param::conversion::bool_at;
use mojito_dialect::kgen::param::domain::{BoolDomain, declared_struct, is_struct, literal_slot};
use mojito_dialect::kgen::param::error::ParamError;
use mojito_dialect::kgen::param::list::{elements, known_types, type_list};
use mojito_dialect::kgen::param::type_value::{open_type, resolve};
use mojito_dialect::kgen::param::value::constant_of;
use mojito_dialect::kgen::parameter_evaluator::parameter_references;
use mojito_dialect::kgen::parameter_replacer::{
    ParameterReplacer, Replaced, Replacing, is_pack_value,
};
use mojito_dialect::kgen::pog::{
    ArgDefaultKey, ArgDefaultPayload, DeclExtra, OptionalType, PogDefault, PogList,
};
use mojito_dialect::kgen::types::{
    FuncType, GeneratorType, NoneType, ParamType, ParamTypeBody, PointerType,
};
use mojito_dialect::kgen::utils::{function, is_elaborated_parametric, positional_elements};
use mojito_dialect::library_names::binds_pack_elementwise;
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::origin::{OriginKey, TypedOrigin, static_mutability};
use mojito_dialect::lit::types::{
    MetaType, OriginMutSlot, OriginType, RefPackType, RefType, StructType,
};
use mojito_dialect::mangling::instance_symbol;
use mojito_dialect::mojito::InferType;
use mojito_dialect::mojito::slot::peeled;
use mojito_dialect::pliron::builtin::type_interfaces::FunctionTypeInterface;
use mojito_dialect::pliron::builtin::types::FunctionType;
use mojito_dialect::pop::memory::pointer_struct;
use mojito_dialect::pop::types::ArrayType;
use mojito_dialect::type_facts::erases_an_argument;
use mojito_dialect::types::isa;

/// The type `ty` at the instance.
pub(super) fn close_type(
    ctx: &Context,
    ty: TypeHandle,
    bindings: &Bindings,
) -> Result<TypeHandle, MonoError> {
    InstanceTypes::closing(bindings, |types| Replacing::new(ctx, types).ty(ty))
}

/// [`close_type`], each proposition a parameter of `ty` asks answered by
/// `propositions`.
pub(super) fn close_type_answering(
    ctx: &Context,
    ty: TypeHandle,
    bindings: &Bindings,
    propositions: &PropositionAnswer<'_>,
) -> Result<TypeHandle, MonoError> {
    InstanceTypes::answering(bindings, Some(propositions), |types| {
        Replacing::new(ctx, types).ty(ty)
    })
}

/// The parameter argument `argument` at the instance.
pub(super) fn close_argument(
    ctx: &Context,
    argument: &PayloadTyArg,
    bindings: &Bindings,
) -> Result<PayloadTyArg, MonoError> {
    InstanceTypes::closing(bindings, |types| {
        types.argument(&mut Replacing::new(ctx, types), argument)
    })
}

/// [`close_argument`], each proposition a parameter of `argument` asks
/// answered by `propositions`.
pub(super) fn close_argument_answering(
    ctx: &Context,
    argument: &PayloadTyArg,
    bindings: &Bindings,
    propositions: &PropositionAnswer<'_>,
) -> Result<PayloadTyArg, MonoError> {
    InstanceTypes::answering(bindings, Some(propositions), |types| {
        types.argument(&mut Replacing::new(ctx, types), argument)
    })
}

/// The function type of an instance, from the `!kgen.generator` `declared` of
/// its template's declaration, a method's when `method`: each type it holds,
/// and each a default's constructor names, at the instance, each proposition
/// one asks answered by `propositions`.
///
/// An instance's receiver is `Self`, whatever its template declares: only the
/// mutability and address space of its `!lit.ref` close.
pub(super) fn close_signature(
    ctx: &Context,
    (declared, method): (TypeHandle, bool),
    bindings: &Bindings,
    propositions: &PropositionAnswer<'_>,
) -> Result<FuncType, MonoError> {
    let values = |func: &FuncType| {
        dyn_cast::<FunctionType>(ctx, func.values)
            .map(|values| (values.arg_types(), values.res_types()))
    };
    let (mut func, (inputs, results)) = function(ctx, declared)
        .and_then(|func| values(&func).map(|values| (func, values)))
        .ok_or_else(|| MonoError {
            kind: MonoErrorKind::Unsupported,
            function: None,
            construct: format!("`{}` signs no function", source(ctx, declared)),
        })?;
    let inputs = inputs
        .into_iter()
        .enumerate()
        .map(|(at, input)| {
            if method && at == 0 {
                close_receiver(ctx, input, bindings)
            } else {
                close_type_answering(ctx, input, bindings, propositions)
            }
        })
        .collect::<Result<_, _>>()?;
    let results = results
        .into_iter()
        .map(|result| close_type_answering(ctx, result, bindings, propositions))
        .collect::<Result<_, _>>()?;
    func.values = FunctionType::get(ctx, inputs, results).into();
    for pog in &mut func.args.pogs {
        if let PogDefault::Argument(default) = &mut pog.default {
            *default = close_default(ctx, *default, bindings, propositions)?;
        }
    }
    Ok(func)
}

/// The type of an instance signed `func`: a `!kgen.generator` of no parameter.
pub(super) fn instance_generator(ctx: &Context, func: FuncType) -> TypeHandle {
    let params = PogList {
        pogs: Vec::new(),
        body_constraints: Vec::new(),
    };
    let body = FuncType::get(ctx, func.values, func.metadata, func.args).into();
    GeneratorType::get(ctx, Vec::new(), body, params, Vec::new()).into()
}

/// The type `ty` of a struct's field at the instance.
///
/// A pointer field whose pointee names a parameter the instance removed, or
/// erases an argument (`Optional[Entry[_REMOVED_ARG]]`), points to `None`, as
/// `LowerLIT` lowers a pointer field's pointee: the instance's layout holds
/// its address alone, and no layout of the pointee is needed.
pub(super) fn close_field(
    ctx: &Context,
    ty: TypeHandle,
    bindings: &Bindings,
) -> Result<TypeHandle, MonoError> {
    let to_none = |ty: TypeHandle| -> Option<TypeHandle> {
        let held = dyn_cast::<StructType>(ctx, ty)?;
        let none = NoneType::get(ctx).into();
        let mut args = held.args.clone();
        let pointee = args
            .iter_mut()
            .find(|argument| matches!(argument, PayloadTyArg::Ty(_)))?;
        *pointee = PayloadTyArg::Ty(none);
        Some(application(ctx, &held.symbol, args))
    };
    let Some(pointer) = pointer_struct(ctx, ty) else {
        return close_type(ctx, ty, bindings);
    };
    if names_removed(ctx, &PayloadTyArg::Ty(pointer.element), bindings) {
        return close_type(ctx, to_none(ty).unwrap_or(ty), bindings);
    }
    let closed = close_type(ctx, ty, bindings)?;
    let erased = pointer_struct(ctx, closed)
        .filter(|pointer| erases_an_argument(ctx, pointer.element))
        .and_then(|_| to_none(closed));
    Ok(erased.unwrap_or(closed))
}

/// The explicit failure of a read of a parameter an erased struct instance
/// does not bind: its layout or a member's body needs an argument the
/// instance's generator removed.
pub(super) fn removed_parameter_read(binder: &ParamRef) -> String {
    format!(
        "parameter `{}` is read, but an instance that removed it erased its \
         struct argument (`_REMOVED_ARG`)",
        binder.name
    )
}

/// The type of an instance's receiver, from the type `ty` its template
/// declares: `Self`, or a `!lit.ref` of it.
fn close_receiver(
    ctx: &Context,
    ty: TypeHandle,
    bindings: &Bindings,
) -> Result<TypeHandle, MonoError> {
    let own = ParamType::get(ctx, ParamTypeBody::SelfType).into();
    let Some(held) = dyn_cast::<RefType>(ctx, ty) else {
        return Ok(own);
    };
    let none = NoneType::get(ctx).into();
    let reference = RefType::get(ctx, none, held.origin.clone(), held.address_space.clone());
    let closed = close_type(ctx, reference.into(), bindings)?;
    Ok(dyn_cast::<RefType>(ctx, closed).map_or(own, |closed| {
        RefType::get(
            ctx,
            own,
            closed.origin.clone(),
            closed.address_space.clone(),
        )
        .into()
    }))
}

/// The argument default `default`, the type a constructor builds and the
/// arguments it was selected at closed at the instance, each proposition one
/// asks answered by `propositions`.
fn close_default(
    ctx: &Context,
    default: ArgDefaultKey,
    bindings: &Bindings,
    propositions: &PropositionAnswer<'_>,
) -> Result<ArgDefaultKey, MonoError> {
    let ArgDefaultPayload::Construct {
        target,
        arg,
        parameter,
        arguments,
    } = default.get(ctx)
    else {
        return Ok(default);
    };
    let parameter = match parameter {
        OptionalType::Some(ty) => {
            OptionalType::Some(close_type_answering(ctx, *ty, bindings, propositions)?)
        }
        OptionalType::Absent => OptionalType::Absent,
    };
    let arguments = arguments
        .iter()
        .map(|argument| close_argument_answering(ctx, argument, bindings, propositions))
        .collect::<Result<_, _>>()?;
    let closed = ArgDefaultPayload::Construct {
        target: target.clone(),
        arg: *arg,
        parameter,
        arguments,
    };
    Ok(ArgDefaultKey::new(ctx, closed))
}

/// Whether `part` names a parameter the instance removed.
pub(super) fn names_removed(ctx: &Context, part: &PayloadTyArg, bindings: &Bindings) -> bool {
    !bindings.removed.is_empty()
        && parameter_references(ctx, part).is_ok_and(|named| {
            named
                .iter()
                .filter_map(|binder| binder.reference().ok())
                .any(|binder| bindings.removed.contains(&binder))
        })
}

/// The replacer of a type at one instance.
struct InstanceTypes<'b> {
    bindings: &'b Bindings,
    propositions: Option<&'b PropositionAnswer<'b>>,
    /// Why a type does not close, which a [`ParamError`] cannot hold.
    failure: RefCell<Option<MonoError>>,
}

impl<'b> InstanceTypes<'b> {
    fn closing<T>(
        bindings: &'b Bindings,
        close: impl FnOnce(&Self) -> Result<T, ParamError>,
    ) -> Result<T, MonoError> {
        Self::answering(bindings, None, close)
    }

    fn answering<T>(
        bindings: &'b Bindings,
        propositions: Option<&'b PropositionAnswer<'b>>,
        close: impl FnOnce(&Self) -> Result<T, ParamError>,
    ) -> Result<T, MonoError> {
        let types = Self {
            bindings,
            propositions,
            failure: RefCell::default(),
        };
        close(&types).map_err(|error| {
            let failure = types.failure.take();
            failure.unwrap_or_else(|| evaluator::unsupported(&error))
        })
    }

    /// Stop the walk with `error`.
    fn fail(&self, error: MonoError) -> ParamError {
        let stopped = ParamError::Unsupported(error.construct.clone());
        self.failure.borrow_mut().get_or_insert(error);
        stopped
    }

    fn open(&self, construct: String) -> ParamError {
        self.fail(MonoError {
            kind: MonoErrorKind::Unsupported,
            function: None,
            construct,
        })
    }

    /// The parameter `key` at the instance ([`evaluator::folded`]).
    fn folded(&self, ctx: &Context, key: ParamKey) -> Result<ParamKey, MonoError> {
        evaluator::folded(
            ctx,
            key,
            self.bindings,
            Reach::Substituted,
            self.propositions,
        )
    }

    /// The argument the parameter `key` closes to
    /// ([`closed_argument`]).
    fn closed_argument(&self, ctx: &Context, key: ParamKey) -> Result<ParamKey, MonoError> {
        evaluator::closed_argument_answering(ctx, key, self.bindings, self.propositions)
    }

    /// The parameter `key` in a slot of a type (a width, a size, a
    /// mutability): the constant or struct value it closes to, and itself
    /// where it does not, for whoever needs the type concrete to name.
    fn slot(&self, ctx: &Context, key: ParamKey) -> ParamKey {
        self.folded(ctx, key)
            .ok()
            .filter(|folded| evaluator::settled(ctx, *folded).is_some())
            .unwrap_or(key)
    }

    /// The type the instance binds, or solves, `ty` to, `held` a parameter.
    fn parameter(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
        held: &ParamTypeBody,
    ) -> Result<TypeHandle, ParamError> {
        let ctx = walk.context();
        match held {
            ParamTypeBody::SelfType => Err(self.unresolved(ctx, ty)),
            ParamTypeBody::Binder { binder, .. } => {
                let binder = binder
                    .reference()
                    .map_err(|error| ParamError::Unsupported(error.disp(ctx).to_string()))?;
                if let Some(bound) = self.bindings.types.get(&binder) {
                    return Ok(*bound);
                }
                Err(if self.bindings.removed.contains(&binder) {
                    self.fail(MonoError {
                        kind: MonoErrorKind::Instantiation,
                        function: None,
                        construct: removed_parameter_read(&binder),
                    })
                } else {
                    self.open(format!("unresolved type parameter `{}`", binder.name))
                })
            }
            ParamTypeBody::Assoc { base, name, args } => {
                self.associated_type(walk, ty, (*base, name), args)
            }
            ParamTypeBody::Expr(key) => {
                if let Some(list) = computed_spread(ctx, ty) {
                    let types = self.listed(walk, list)?.ok_or_else(|| {
                        self.open(format!(
                            "spread list `{}` has no concrete elements",
                            source(ctx, list)
                        ))
                    })?;
                    return Ok(RuntimePackType::get(ctx, types).into());
                }
                let folded = self.folded(ctx, *key).map_err(|error| self.fail(error))?;
                let resolved = resolve(ctx, folded);
                match dyn_cast::<ParamType>(ctx, resolved).as_deref() {
                    Some(ParamType(ParamTypeBody::Expr(_))) => Err(self.open(format!(
                        "dependent type `{}` has no concrete declaration fact",
                        source(ctx, ty)
                    ))),
                    _ => walk.ty(resolved),
                }
            }
        }
    }

    /// The associated type `ty` its base's struct declares.
    fn associated_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
        (base, name): (TypeHandle, &str),
        args: &[PayloadTyArg],
    ) -> Result<TypeHandle, ParamError> {
        let ctx = walk.context();
        let base = peeled(ctx, walk.ty(base)?);
        let args = args
            .iter()
            .map(|argument| self.argument(walk, argument))
            .collect::<Result<Vec<_>, _>>()?;
        let arguments =
            dyn_cast::<StructType>(ctx, base).map_or_default(|applied| applied.args.clone());
        evaluator::struct_instance(ctx, base, self.bindings)
            .map_err(|error| self.fail(error))?
            .and_then(|instance| instance.associated_type(ctx, (&arguments, name), &args))
            .ok_or_else(|| {
                self.open(format!(
                    "associated type `{}` has no concrete declaration fact",
                    source(ctx, ty)
                ))
            })?
            .map_err(|error| self.fail(error))
    }

    /// The types of the computed list `list` at the instance; `None` while
    /// its length is open.
    fn listed(
        &self,
        walk: &mut Replacing<'_, Self>,
        list: ParamKey,
    ) -> Result<Option<Vec<TypeHandle>>, ParamError> {
        let ctx = walk.context();
        let list = self.folded(ctx, list).map_err(|error| self.fail(error))?;
        let Some(types) = elements(ctx, list, None)? else {
            return Ok(None);
        };
        types
            .into_iter()
            .map(|ty| walk.ty(resolve(ctx, ty)))
            .collect::<Result<_, _>>()
            .map(Some)
    }

    /// The types `ty` stands for in an argument list, when it spreads a pack
    /// or a computed list.
    fn spread(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Result<Option<Vec<TypeHandle>>, ParamError> {
        let ctx = walk.context();
        match computed_spread(ctx, ty) {
            Some(list) => self.listed(walk, list),
            None => walk.spread(ty),
        }
    }

    /// The application `held` of a struct that is no vector, literal, or
    /// pointer, under its instance's symbol once it is concrete.
    ///
    /// A checker-specialized struct, and one an instance already names, keeps
    /// its name.
    fn application(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
        held: &StructType,
    ) -> Result<TypeHandle, ParamError> {
        let ctx = walk.context();
        let name = held.symbol.as_str();
        let elementwise = binds_pack_elementwise(name);
        if held.args.is_empty() {
            // `Tuple` applied to no element is the empty tuple's instance,
            // not the template.
            return Ok(
                if elementwise && self.bindings.structs.is_generic(ctx, name) {
                    application(ctx, &instance_symbol(ctx, name, &[]), Vec::new())
                } else {
                    ty
                },
            );
        }
        let mut args = Vec::with_capacity(held.args.len());
        for argument in self.erased_arguments(ctx, held) {
            if let PayloadTyArg::Ty(pack) = &argument
                && let Some(types) = self.spread(walk, *pack)?
            {
                if elementwise {
                    args.extend(types.into_iter().map(PayloadTyArg::Ty));
                } else {
                    args.push(PayloadTyArg::Val(type_list(ctx, &types)));
                }
            } else if !(elementwise && is_pack_value(ctx, &argument)) {
                args.push(self.argument(walk, &argument)?);
            }
        }
        for argument in &mut args {
            if let PayloadTyArg::Ty(ty) = argument {
                *ty = default_literal(ctx, *ty);
            }
        }
        self.bindings.structs.type_origins(ctx, name, &mut args);
        let instantiates =
            nominal_template(name) == name && self.bindings.structs.is_generic(ctx, name);
        let keys = instantiates
            .then(|| instance_keys(ctx, &args))
            .flatten()
            .map(|keys| instance_symbol(ctx, name, &keys));
        let named = keys.as_deref().unwrap_or(name);
        Ok(if named == name && args == held.args {
            ty
        } else {
            application(ctx, named, args)
        })
    }

    /// The arguments of `held`, those the instance's generator removed erased
    /// whole, and each origin's `mut=` argument closed for the instance it
    /// keys ([`StructCatalog::closed_mutability`]): one its origin decides is
    /// that origin's mutability, one over a binder the instance binds takes
    /// the bound value, and one no binder decides is erased. A struct type
    /// argument erases its own arguments instead.
    fn erased_arguments(&self, ctx: &Context, held: &StructType) -> Vec<PayloadTyArg> {
        let slotted = self.bindings.structs.closed_mutability(
            ctx,
            &held.symbol,
            &held.args,
            |argument, origin| {
                let PayloadTyArg::Val(key) = argument else {
                    return None;
                };
                if self.erases_whole(ctx, argument) {
                    return Some(removed_argument(ctx));
                }
                if let Some(mutable) = origin.and_then(|origin| static_mutability(ctx, origin)) {
                    let mutable = bool_constant(ctx, BoolDomain::Bool, mutable);
                    return Some(PayloadTyArg::Val(mutable));
                }
                // A raw `x_is_mut`'s binding fills the `Bool` slot as the
                // `Bool` it creates.
                if let Some(binder) = key.decl_ref(ctx) {
                    let bound = *self.bindings.values.get(&binder.reference().ok()?)?;
                    let bound = bool_at(ctx, bound, key.ty(ctx)).unwrap_or(bound);
                    return Some(PayloadTyArg::Val(bound));
                }
                self.closed_argument(ctx, *key).ok().map(PayloadTyArg::Val)
            },
        );
        slotted
            .into_iter()
            .map(|argument| {
                if self.erases_whole(ctx, &argument) {
                    removed_argument(ctx)
                } else {
                    argument
                }
            })
            .collect()
    }

    /// Whether the struct argument `argument` names a parameter the instance
    /// removed ([`Bindings::removed`]) other than inside a struct type it
    /// holds, whose own arguments erase where they name one.
    fn erases_whole(&self, ctx: &Context, argument: &PayloadTyArg) -> bool {
        if self.bindings.removed.is_empty() {
            return false;
        }
        match argument {
            PayloadTyArg::Ty(ty) => self.names_removed_outside_structs(ctx, *ty),
            // A pack bound as one list of types is never erased whole: each
            // type closes as a tuple's element does.
            PayloadTyArg::Val(key)
                if known_types(ctx, *key, None).is_some_and(|types| !types.is_empty()) =>
            {
                false
            }
            PayloadTyArg::Val(_) => names_removed(ctx, argument, self.bindings),
            PayloadTyArg::Origin { .. } => false,
        }
    }

    fn names_removed_outside_structs(&self, ctx: &Context, ty: TypeHandle) -> bool {
        let within = |ty: TypeHandle| self.names_removed_outside_structs(ctx, ty);
        if let Some(pointer) = pointer_struct(ctx, ty) {
            return within(pointer.element);
        }
        if declared_struct(ctx, ty).is_some() {
            return false;
        }
        let element = dyn_cast::<PointerType>(ctx, ty)
            .map(|held| held.element)
            .or_else(|| Some(dyn_cast::<RefType>(ctx, ty)?.referent))
            .or_else(|| Some(dyn_cast::<ArrayType>(ctx, ty)?.element));
        if let Some(element) = element {
            return within(element);
        }
        let held = positional_elements(ctx, ty)
            .or_else(|| Some(dyn_cast::<RefPackType>(ctx, ty)?.elements.clone()));
        match held {
            Some(types) => types.into_iter().any(within),
            None => names_removed(ctx, &PayloadTyArg::Ty(ty), self.bindings),
        }
    }

    /// The argument `argument` of a struct, a specialization, or an
    /// associated type.
    fn argument(
        &self,
        walk: &mut Replacing<'_, Self>,
        argument: &PayloadTyArg,
    ) -> Result<PayloadTyArg, ParamError> {
        let ctx = walk.context();
        let key = match argument {
            PayloadTyArg::Ty(ty) => return walk.ty(*ty).map(PayloadTyArg::Ty),
            PayloadTyArg::Origin { origin, ty } => {
                let origin = self.cast_origin(ctx, *origin)?;
                let ty = walk.ty(*ty)?;
                return Ok(PayloadTyArg::Origin { origin, ty });
            }
            PayloadTyArg::Val(key) => *key,
        };
        // A pack bound as one list of types closes type by type, each
        // materialized as an elementwise argument is.
        if let Some(types) = known_types(ctx, key, None) {
            let types = types
                .into_iter()
                .map(|ty| walk.ty(ty).map(|ty| default_literal(ctx, ty)))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(PayloadTyArg::Val(type_list(ctx, &types)));
        }
        let closed = match key.node(ctx) {
            None if let Some(ty) = open_type(ctx, key) => {
                let ty = walk.ty(ty)?;
                constant_of(ctx, PayloadValue::Type(ty))?
            }
            // A specialization's arguments close under the instance too
            // (`twice[k]`).
            Some(PayloadNode::Constant(PayloadValue::FuncSymbol { symbol, arguments })) => {
                let arguments = arguments
                    .iter()
                    .map(|argument| self.argument(walk, argument))
                    .collect::<Result<_, _>>()?;
                let value = PayloadValue::FuncSymbol {
                    symbol: symbol.clone(),
                    arguments,
                };
                ParamKey::constant(ctx, key.ty(ctx), value)
            }
            Some(PayloadNode::Constant(_)) => key,
            // A `Bool` binder's read the instance leaves unbound (an origin's
            // `mut=` binder its key erases) stays the read, as the unbound
            // origin beside it does.
            None if let Some(binder) = key.decl_ref(ctx)
                && is_struct(ctx, key.ty(ctx), LangItem::Bool)
                && binder
                    .reference()
                    .is_ok_and(|binder| !self.bindings.values.contains_key(&binder)) =>
            {
                key
            }
            _ => self
                .closed_argument(ctx, key)
                .map_err(|error| self.fail(error))?,
        };
        Ok(PayloadTyArg::Val(closed))
    }

    /// `origin` with each mutability a cast in it reads
    /// (`#lit.origin.mutcast<o> : !lit.origin<dest_mut>`), and each interior
    /// tag and element index, at the instance.
    fn cast_origin(&self, ctx: &Context, origin: OriginKey) -> Result<OriginKey, ParamError> {
        Replacing::new(ctx, &OriginSlots(self)).origin(origin)
    }

    /// The root `origin` of the type it has at the instance, whose mutability
    /// nothing solves where the instance removed the parameter it reads;
    /// `None` for an origin made of others.
    fn root(&self, ctx: &Context, origin: OriginKey) -> Option<OriginKey> {
        if !origin.get(ctx).is_root() {
            return None;
        }
        let Some(OriginMutSlot::Expr(read)) = origin.mutability(ctx) else {
            return Some(origin);
        };
        let slot = if names_removed(ctx, &PayloadTyArg::Val(read), self.bindings) {
            OriginMutSlot::unsolved(ctx)
        } else {
            let read = self.slot(ctx, read);
            OriginMutSlot::of_argument(ctx, read).unwrap_or(OriginMutSlot::Expr(read))
        };
        Some(origin.retyped(ctx, OriginType::get(ctx, slot).into()))
    }

    fn unresolved(&self, ctx: &Context, ty: TypeHandle) -> ParamError {
        self.open(format!("unresolved type `{}`", source(ctx, ty)))
    }
}

impl ParameterReplacer for InstanceTypes<'_> {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        if isa::<InferType>(ctx, ty) {
            return Err(self.unresolved(ctx, ty));
        }
        if isa::<MetaType>(ctx, ty) {
            return Ok(Some(ty));
        }
        if let Some(held) = dyn_cast::<ParamType>(ctx, ty) {
            return self.parameter(walk, ty, &held.0).map(Some);
        }
        if let Some(held) = dyn_cast::<StructType>(ctx, ty) {
            // A vector's slots and a literal's value close as slots.
            return if held.symbol == LangItem::Simd.linked() || literal_slot(ctx, ty).is_some() {
                Ok(None)
            } else if held.symbol == LangItem::Pointer.linked() {
                pointer(walk, &held).map(Some)
            } else {
                self.application(walk, ty, &held).map(Some)
            };
        }
        if let Some(held) = dyn_cast::<GeneratorType>(ctx, ty) {
            // A generic callable stays a transient storage type until its
            // statically named producer and dependent call sites are
            // rewritten. One over origin binders alone is a runtime closure's
            // type, and its origins erase: the instance holds its signature.
            let origins_only = isa::<FuncType>(ctx, held.body)
                && held
                    .decls
                    .iter()
                    .all(|decl| matches!(decl, DeclExtra::Origin { .. }));
            return if origins_only {
                walk.ty(held.body).map(Some)
            } else {
                Ok(Some(ty))
            };
        }
        if let Some(held) = dyn_cast::<FuncType>(ctx, ty) {
            let held = type_facts::without_argument_names(ctx, &held);
            return walk.type_parts(held).map(Some);
        }
        if let Some(held) = dyn_cast::<RefType>(ctx, ty) {
            let origin = reference_origin(ctx, &held.origin);
            let held = RefType::get(ctx, held.referent, origin, held.address_space.clone());
            return walk.type_parts(held.into()).map(Some);
        }
        if let Some(held) = dyn_cast::<RefPackType>(ctx, ty) {
            let origin = reference_origin(ctx, &held.origin);
            let held = RefPackType::get(ctx, held.elements.clone(), origin);
            return walk.type_parts(held.into()).map(Some);
        }
        Ok(None)
    }

    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        let ctx = walk.context();
        let slot = self.slot(ctx, key);
        Ok(Some(match known_types(ctx, slot, None) {
            Some(types) => {
                let types = types
                    .into_iter()
                    .map(|ty| walk.ty(ty))
                    .collect::<Result<Vec<_>, _>>()?;
                type_list(ctx, &types)
            }
            None => slot,
        }))
    }

    /// A template's origin is its own binder or a place its body owns, which
    /// the bindings carry none of ([`Bindings::erase_origins`]): its type
    /// alone closes.
    fn try_replace_origin(
        &self,
        walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        Ok(self.root(walk.context(), origin))
    }
}

/// The replacer of the parameters an origin argument reads, each of which must
/// close but those of a root's type.
struct OriginSlots<'t, 'b>(&'t InstanceTypes<'b>);

impl ParameterReplacer for OriginSlots<'_, '_> {
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        let ctx = walk.context();
        let value =
            evaluator::evaluate(ctx, key, self.0.bindings).map_err(|error| self.0.fail(error))?;
        constant_of(ctx, value).map(Some)
    }

    fn try_replace_origin(
        &self,
        walk: &mut Replacing<'_, Self>,
        origin: OriginKey,
    ) -> Replaced<OriginKey> {
        Ok(self.0.root(walk.context(), origin))
    }
}

/// `origin`, immutable where its own storage is (an immutable untracked or
/// the static one), which no binder's value makes writable.
fn reference_origin(ctx: &Context, origin: &TypedOrigin) -> TypedOrigin {
    let mut origin = origin.clone();
    if static_mutability(ctx, origin.origin) == Some(false) {
        origin.ty = OriginType::get(ctx, OriginMutSlot::Known(false)).into();
    }
    origin
}

/// The pointer `held`, over its own origin: an origin that alone decides
/// its mutability (an untracked or static one) gives it, and otherwise the
/// value the instance binds the `mut=` binder to does.
fn pointer(
    walk: &mut Replacing<'_, InstanceTypes<'_>>,
    held: &StructType,
) -> Result<TypeHandle, ParamError> {
    let ctx = walk.context();
    let decided = held.args.iter().find_map(|argument| match argument {
        PayloadTyArg::Origin { origin, .. } => static_mutability(ctx, *origin),
        _ => None,
    });
    let mut args = Vec::with_capacity(held.args.len());
    for (index, argument) in held.args.iter().enumerate() {
        args.push(match (argument, decided) {
            (PayloadTyArg::Origin { .. }, _) => argument.clone(),
            (PayloadTyArg::Val(_), Some(mutable)) if index == 0 => {
                PayloadTyArg::Val(bool_constant(ctx, BoolDomain::Bool, mutable))
            }
            _ => walk.ty_arg(argument)?,
        });
    }
    Ok(application(ctx, &held.symbol, args))
}

/// The arguments an instance applying `args` is keyed by, each value as an
/// elaborated binding; `None` while one is symbolic.
fn instance_keys(ctx: &Context, args: &[PayloadTyArg]) -> Option<Vec<PayloadTyArg>> {
    args.iter()
        .filter(|argument| !matches!(argument, PayloadTyArg::Origin { .. }))
        .map(|argument| match argument {
            PayloadTyArg::Ty(ty) if !is_elaborated_parametric(ctx, *ty) => Some(argument.clone()),
            PayloadTyArg::Val(key)
                if key.value(ctx).is_some() || symbolic::is_closed_residual(ctx, *key) =>
            {
                argument_binding(ctx, argument).map(PayloadTyArg::Val)
            }
            _ => None,
        })
        .collect()
}
