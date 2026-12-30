//! What the parameters a `!kgen.generator` declares ask of one another, and
//! of the arguments an application gives them.
//!
//! A struct's and a function's parameters are both a [`GeneratorType`]'s input
//! list. Upstream's application has one argument for each parameter, an
//! origin's among them. Mojito's may leave an origin, or an origin's `mut=`
//! parameter, out ([`DeclaredParams::aligned`]).
//!
//! Every phase asks each of these here.

use std::borrow::Cow;
use std::collections::HashSet;

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use mojito_ast::ast::{collector_origin_display, collector_origin_name};
use mojito_ast::call::CompileTimeParam;
use mojito_ast::lang_items::LangItem;

use super::param::boolean::read_binder;
use super::param::domain::{is_function, value_type};
use super::param::list::{known_types, type_list};
use super::param::value::{PayloadValue, constant, elaborated_constant, is_symbolic, origin_value};
use super::param::{ParamKey, PayloadBinder};
use super::parameter_evaluator::{
    ParameterEvaluator, origin_references, parameter_references, spread_list, type_pack_type,
};
use super::parameter_replacer::is_pack_value;
use super::pog::{
    BodyConstraint, ConstraintKey, ConstraintOwner, DeclExtra, OptionalBinder, OptionalNumber,
    OptionalType, PassingKind, PogDefault, PogMetadata, VariadicKind,
};
use super::types::{GeneratorType, ParamListType, ParamType, ParamTypeBody, TypeType};
use crate::kgen::param::attrs::{ParamDeclRefAttr, UnknownAttr};
use crate::kgen::param::binder::{ParamId, ParamRef};
use crate::kgen::param::boolean::bool_constant;
use crate::kgen::param::domain::BoolDomain;
use crate::library_names::binds_pack_elementwise;
use crate::lit::origin::{
    OriginKey, OriginParamId, OriginPayload, binder_origin, static_mutability,
};
use crate::lit::types::{OriginMutSlot, OriginSetType, OriginType, StructType, TraitType};
use crate::mojito::RuntimePackType;
use crate::types::{PayloadTyArg, dyn_cast, isa};

/// The parameters one generator declares, in order.
#[derive(Clone, Default)]
pub struct DeclaredParams<'g>(Vec<DeclaredParam<'g>>);

impl<'g> DeclaredParams<'g> {
    pub fn new(ctx: &Context, generator: &'g GeneratorType) -> Self {
        let mutabilities: Vec<&PayloadBinder> = generator
            .inputs
            .iter()
            .zip(&generator.decls)
            .filter(|(_, decl)| matches!(decl, DeclExtra::Origin { .. }))
            .filter_map(|(input, _)| {
                let OriginMutSlot::Expr(read) = dyn_cast::<OriginType>(ctx, *input)?.0 else {
                    return None;
                };
                read_binder(ctx, read)
            })
            .collect();
        Self(
            generator
                .inputs
                .iter()
                .zip(&generator.decls)
                .zip(&generator.params.pogs)
                .enumerate()
                .map(|(at, ((input, decl), pog))| {
                    let mut param = DeclaredParam {
                        input: *input,
                        decl,
                        pog,
                        is_mutability: false,
                        clauses: Clauses {
                            list: &generator.params.body_constraints,
                            at,
                        },
                    };
                    param.is_mutability = matches!(decl, DeclExtra::Value { .. })
                        && mutabilities.iter().any(|binder| param.is(binder));
                    param
                })
                .collect(),
        )
    }

    pub fn params(&self) -> &[DeclaredParam<'g>] {
        &self.0
    }

    /// The parameter `name` spells, a pack's without its `*`.
    pub fn named(&self, name: &str) -> Option<&DeclaredParam<'g>> {
        (self.0.iter()).find(|param| param.pog.name.trim_start_matches('*') == name)
    }

    /// The origin parameter a signature names by the number `origin`.
    pub fn origin(&self, origin: u32) -> Option<&DeclaredParam<'g>> {
        (self.0.iter()).find(|param| {
            matches!(param.decl, DeclExtra::Origin { origin: number, .. } if *number == origin)
        })
    }

    /// The origin the positional collector `name` types its elements' references
    /// by, which the callable declares as an implicit parameter
    /// ([`collector_origin_name`]); [`OriginPayload::Unbound`] in a list that
    /// declares none.
    pub fn collector_origin(&self, ctx: &Context, name: &str) -> OriginKey {
        self.named(&collector_origin_name(name))
            .and_then(DeclaredParam::origin_number)
            .map_or_else(
                || Uniqued::new(ctx, OriginPayload::Unbound),
                |number| binder_origin(ctx, OriginParamId(number)),
            )
    }

    /// Whether `param` is a positional collector's origin
    /// ([`Self::collector_origin`]) or the raw binder that origin's type reads.
    pub fn is_collectors_origin(&self, param: &DeclaredParam<'_>) -> bool {
        param.is_collector_origin()
            || (self.raw_origin_source(param))
                .and_then(|source| self.origin(source))
                .is_some_and(DeclaredParam::is_collector_origin)
    }

    /// The implicit list (`vs.values`, `Ts.values`) of the pack whose visible
    /// parameter is `visible`; `None` for any other parameter.
    pub fn list_of(
        &self,
        ctx: &Context,
        visible: &DeclaredParam<'_>,
    ) -> Option<&DeclaredParam<'g>> {
        let list = visible.pack_list(ctx)?;
        self.0.iter().find(|param| param.is(&list))
    }

    /// The parameter `binder` names.
    pub fn declaring(&self, binder: &ParamId) -> Option<&DeclaredParam<'g>> {
        (self.0.iter()).find(|param| param.has_id(binder))
    }

    /// The list (`Ts.values`) of the type pack the list declares as `name`
    /// (`Ts` or `*Ts`), which a body's compile-time reads of the pack read.
    pub fn type_pack_list(&self, ctx: &Context, name: &str) -> Option<&DeclaredParam<'g>> {
        let name = name.trim_start_matches('*');
        let mut named = (self.0.iter()).filter(|param| param.keyword() == name);
        let pack = named.find(|param| param.is_visible_type_pack(ctx) || param.is_type_pack())?;
        if pack.is_type_pack() {
            return (!pack.is_pack_list()).then_some(pack);
        }
        self.list_of(ctx, pack)
    }

    /// The parameters past the first `count`, which another list restates.
    #[must_use]
    pub fn past(mut self, count: usize) -> Self {
        self.0.drain(..count.min(self.0.len()));
        self
    }

    /// Whether the list declares one type pack and nothing else
    /// ([`Self::sole_type_pack`]).
    pub fn is_sole_type_pack(&self, ctx: &Context) -> bool {
        self.sole_type_pack(ctx).is_some()
    }

    /// The type pack's list when the list declares it and nothing else, as
    /// `Tuple` and `Variant` do.
    pub fn sole_type_pack(&self, ctx: &Context) -> Option<&DeclaredParam<'g>> {
        match self.params() {
            [list] if list.is_type_pack() => Some(list),
            [list, visible] if list.is_type_pack() && visible.is_visible_type_pack(ctx) => {
                Some(list)
            }
            _ => None,
        }
    }

    /// Each parameter beside its argument among `arguments`, position by
    /// position.
    ///
    /// An application that carries no origin leaves its origin parameters out,
    /// and one of the arguments a call binds leaves out an origin's `mut=`
    /// parameter too.
    pub fn aligned<'a>(
        &self,
        arguments: &'a [PayloadTyArg],
    ) -> Vec<(&DeclaredParam<'g>, &'a PayloadTyArg)> {
        let declares_origins = self.0.iter().any(DeclaredParam::is_origin);
        let erased = declares_origins && !arguments.iter().any(is_origin);
        let mut paired: Vec<_> = self
            .0
            .iter()
            .filter(|param| !(erased && param.is_origin()))
            .collect();
        if paired.len() != arguments.len() {
            paired.retain(|param| !param.is_mutability);
        }
        let arguments = arguments
            .iter()
            .filter(|argument| declares_origins || !is_origin(argument));
        paired.into_iter().zip(arguments).collect()
    }

    /// The bindings an application to `arguments` makes: each type and value
    /// to its argument, and each origin to the one the application gives it.
    ///
    /// `None` when the arguments name no instance, or one of them is only the
    /// elaborator's to bind: a pack, a function, an open value. An origin's
    /// `mut=` parameter left open is bound to nothing.
    pub fn instance<'c>(
        &self,
        ctx: &Context,
        arguments: &[PayloadTyArg],
    ) -> Option<ParameterEvaluator<'c>> {
        let mut evaluator = self.origin_bindings(arguments);
        let erased = !arguments.iter().any(is_origin);
        if arguments.is_empty() && !self.0.is_empty()
            || erased && self.0.iter().any(DeclaredParam::is_origin)
        {
            return None;
        }
        let mut pairs = self.aligned(arguments);
        pairs.retain(|(param, _)| !param.is_origin());
        let count = |params: &mut dyn Iterator<Item = &DeclaredParam<'g>>| {
            params.filter(|param| param.is_argument()).count()
        };
        let spelled = arguments.iter().filter(|argument| !is_origin(argument));
        if count(&mut pairs.iter().map(|(param, _)| *param)) != count(&mut self.0.iter())
            || pairs.len() != spelled.count()
        {
            return None;
        }
        for (param, argument) in pairs {
            let open = param.leaves_open(ctx, argument);
            if open && param.is_mutability {
                continue;
            }
            if open || param.is_callable(ctx) || !param.bind(ctx, argument, &mut evaluator) {
                return None;
            }
        }
        Some(evaluator)
    }

    /// The bindings an application to `arguments` makes of the list's own
    /// origins alone.
    ///
    /// A type of the declaration is replaced by them before its other parameters
    /// are bound. An origin inside another argument is not the declaration's, and
    /// may have the number of one of its own.
    pub fn origin_bindings<'c>(&self, arguments: &[PayloadTyArg]) -> ParameterEvaluator<'c> {
        let mut evaluator = ParameterEvaluator::new();
        self.bind_origins(arguments, &mut evaluator);
        evaluator
    }

    /// Make the bindings of [`Self::origin_bindings`] in `evaluator`.
    pub fn bind_origins(&self, arguments: &[PayloadTyArg], evaluator: &mut ParameterEvaluator<'_>) {
        for (id, origin) in self.origins(arguments) {
            evaluator.set_origin_binding(id, origin);
        }
    }

    /// The bindings an application of the struct `name` to `arguments` makes for
    /// the types its declaration holds.
    ///
    /// Each parameter an argument gives a value is bound, one of the
    /// application's own scope included, and a type pack to its list, whichever
    /// way the application spells it. A removed argument, an origin's `mut=`
    /// parameter the application leaves open, a pack's visible parameter, and a
    /// pack given a list whose types are not known bind nothing.
    pub fn application<'c>(
        &self,
        ctx: &Context,
        name: &str,
        arguments: &[PayloadTyArg],
    ) -> Application<'c> {
        let mut evaluator = self.origin_bindings(arguments);
        if arguments.len() == self.0.len() {
            for (param, argument) in self.0.iter().zip(arguments) {
                if param.is_mutability
                    && !param.leaves_open(ctx, argument)
                    && !is_open(ctx, argument)
                {
                    param.bind(ctx, argument, &mut evaluator);
                }
            }
        }
        let params: Vec<_> = self.arguments_params().collect();
        let arguments =
            declared_pack_arguments(ctx, name, &params, self.view(arguments).into_owned());
        let own = params.len() == arguments.len()
            && params
                .iter()
                .zip(&arguments)
                .all(|(param, argument)| param.is_own(ctx, argument));
        if own {
            return Application {
                evaluator,
                unbound: Vec::new(),
            };
        }
        let mut unbound = Vec::new();
        for (position, param) in params.iter().enumerate() {
            let argument = arguments.get(position);
            if !argument.is_some_and(|argument| param.bind_open(ctx, argument, &mut evaluator)) {
                let (owner, slot) = param.id();
                unbound.push((owner.to_string(), slot));
            }
        }
        Application { evaluator, unbound }
    }

    /// The application that binds each parameter `named` names, a pack's without
    /// its `*`, to the argument paired with it.
    ///
    /// Each raw `_mlir_origin` binder is bound to the origin its sibling takes,
    /// any other origin to [`OriginPayload::Unbound`], and any other parameter
    /// to its own read. It is what the compiler spells when it builds an
    /// instance of a declaration it knows by its parameters' names.
    pub fn apply_named(&self, ctx: &Context, named: &[(&str, PayloadTyArg)]) -> Vec<PayloadTyArg> {
        let mut arguments: Vec<PayloadTyArg> = self
            .0
            .iter()
            .map(|param| {
                let name = param.pog.name.trim_start_matches('*');
                named
                    .iter()
                    .find(|(binder, _)| *binder == name)
                    .map_or_else(|| param.deferred(ctx), |(_, argument)| argument.clone())
            })
            .collect();
        self.place_raw_origins(&mut arguments);
        self.type_origins(ctx, &mut arguments);
        arguments
    }

    /// Give each raw origin binder the origin its sibling holds in `arguments`,
    /// one for each parameter, as upstream infers `o._mlir_origin` from `o`.
    pub fn place_raw_origins(&self, arguments: &mut [PayloadTyArg]) {
        if arguments.len() != self.0.len() {
            return;
        }
        for (index, param) in self.0.iter().enumerate() {
            let Some(number) = self.raw_origin_source(param) else {
                continue;
            };
            let source = self.0.iter().position(|candidate| {
                matches!(candidate.decl, DeclExtra::Origin { origin, .. } if *origin == number)
            });
            if let Some(origin) = source
                .map(|source| &arguments[source])
                .filter(|argument| is_origin(argument))
            {
                arguments[index] = origin.clone();
            }
        }
    }

    /// Give each origin among `arguments`, one argument for each parameter, the
    /// type its parameter has at them, as upstream's struct type and call hold
    /// it: `!lit.origin<m>`, `m` the argument of the `mut=` parameter that
    /// governs it.
    pub fn type_origins(&self, ctx: &Context, arguments: &mut [PayloadTyArg]) {
        if arguments.len() != self.0.len() {
            return;
        }
        for (index, param) in self.0.iter().enumerate() {
            if is_origin(&arguments[index]) {
                let expected = self.origin_type(ctx, param, arguments);
                if let PayloadTyArg::Origin { ty, .. } = &mut arguments[index] {
                    *ty = expected;
                }
            }
        }
    }

    /// The type of the origin parameter `param` at `arguments`, one for each
    /// parameter ([`Self::type_origins`]): its declared one where the
    /// parameter that governs it is not of this list, a method's
    /// `o: Origin[mut=Self.mut]`.
    pub fn origin_type(
        &self,
        ctx: &Context,
        param: &DeclaredParam<'_>,
        arguments: &[PayloadTyArg],
    ) -> TypeHandle {
        let Some(OriginMutSlot::Expr(declared)) =
            dyn_cast::<OriginType>(ctx, param.input).map(|ty| ty.0.clone())
        else {
            return param.input;
        };
        let governing = read_binder(ctx, declared)
            .and_then(|binder| self.0.iter().position(|param| param.is(binder)));
        governing.map_or(param.input, |position| {
            let slot = (arguments[position].as_key())
                .and_then(|argument| OriginMutSlot::of_argument(ctx, argument))
                .unwrap_or_else(|| OriginMutSlot::unsolved(ctx));
            OriginType::get(ctx, slot).into()
        })
    }

    /// The list of the parameters a call binds by position
    /// ([`DeclaredParam::is_argument`]) alone.
    #[must_use]
    pub fn argument_view(&self) -> Self {
        Self(self.arguments_params().copied().collect())
    }

    /// The list of the parameters an instance holds by position besides its
    /// origins ([`Self::instance_params`]) alone.
    #[must_use]
    pub fn instance_view(&self) -> Self {
        Self(self.instance_params().copied().collect())
    }

    /// The list of the parameters the leading `arguments` of an application of
    /// a function that declares this one bind.
    ///
    /// It is the whole list when they hold an origin at the position of each
    /// origin parameter, as upstream's application does and as one of a
    /// function lifted from a compile-time expression does here. An
    /// application of any other function leaves its origins out
    /// ([`Self::instance_view`]).
    #[must_use]
    pub fn applied_view(&self, ctx: &Context, arguments: &[ParamKey]) -> Self {
        let bound = self.0.len() <= arguments.len()
            && (self.0.iter().zip(arguments))
                .all(|(param, argument)| !param.is_origin() || argument.origin(ctx).is_some());
        if bound {
            self.clone()
        } else {
            self.instance_view()
        }
    }

    /// How many leading parameters of `member`, a method's list, restate this
    /// struct's: an `__init__` declares its struct's list before its own. All
    /// of them or none.
    pub fn restated_by(&self, member: &DeclaredParams<'_>) -> usize {
        let restated = !self.0.is_empty()
            && member.0.len() >= self.0.len()
            && self
                .0
                .iter()
                .zip(&member.0)
                .all(|(own, restated)| own.id() == restated.id());
        if restated { self.0.len() } else { 0 }
    }

    /// The type and value parameters an application's [`Self::view`] gives a
    /// value, position by position ([`DeclaredParam::is_argument`]).
    pub fn arguments_params(&self) -> impl Iterator<Item = &DeclaredParam<'g>> {
        self.0.iter().filter(|param| param.is_argument())
    }

    /// The parameters an instance holds by position besides its origins: every
    /// one but an origin, in declared order, an origin's `mut=` parameter
    /// included, as upstream's distinct `Q[True, o]` and `Q[False, o]`
    /// instances key it.
    pub fn instance_params(&self) -> impl Iterator<Item = &DeclaredParam<'g>> {
        self.0.iter().filter(|param| !param.is_origin())
    }

    /// The parameters an origin names as its mutability, in declared order.
    pub fn mutability_params(&self) -> impl Iterator<Item = &DeclaredParam<'g>> {
        self.0.iter().filter(|param| param.is_mutability)
    }

    /// The position of the origin whose mutability the `mut=` parameter
    /// `mutability` is: the first naming it that is no raw `_mlir_origin`
    /// binder, which only holds what its sibling origin decides.
    pub fn governed_origin_position(
        &self,
        ctx: &Context,
        mutability: &DeclaredParam<'_>,
    ) -> Option<usize> {
        self.0.iter().position(|param| {
            (param.mutability_binder(ctx)).is_some_and(|binder| mutability.is(binder))
                && self.raw_origin_source(param).is_none()
        })
    }

    /// The `mut=` parameter whose value is the mutability of the origin
    /// parameter `origin` (`m` of `o: Origin[mut=m]`). `None` when the list
    /// declares no such parameter.
    pub fn governing_mutability(
        &self,
        ctx: &Context,
        origin: &DeclaredParam<'_>,
    ) -> Option<&DeclaredParam<'g>> {
        let binder = origin.mutability_binder(ctx)?;
        self.mutability_params().find(|param| param.is(binder))
    }

    /// The number of each origin parameter, a set of origins included, in
    /// declared order.
    pub fn origin_numbers(&self) -> impl Iterator<Item = u32> {
        self.0.iter().filter_map(DeclaredParam::origin_number)
    }

    /// The first parameter a bare reference to the declaration leaves unbound.
    ///
    /// An origin is none: a function whose only unbound parameters are origins
    /// is a value of a function type. An origin's `mut=` parameter is one.
    pub fn first_unbound(&self) -> Option<&DeclaredParam<'g>> {
        (self.0.iter()).find(|param| !param.is_origin() && !param.is_pack_list())
    }

    /// The position among the arguments a call binds by position of the
    /// parameter at `index`; `None` when a call binds it otherwise
    /// ([`DeclaredParam::is_argument`]).
    pub fn argument_position(&self, index: usize) -> Option<usize> {
        self.0.get(index)?.is_argument().then(|| {
            (self.0[..index].iter())
                .filter(|param| param.is_argument())
                .count()
        })
    }

    /// The argument `arguments` gives the parameter at `index` as a source
    /// parameter reads it: a value pack's list, which its implicit list
    /// parameter holds, and any other's own.
    pub fn source_argument<'a>(
        &self,
        ctx: &Context,
        arguments: &'a [PayloadTyArg],
        index: usize,
    ) -> Option<&'a PayloadTyArg> {
        let aligned = self.aligned(arguments);
        let list = self.0.get(index)?.pack_list(ctx).and_then(|list| {
            let slot = self.0.iter().position(|param| param.is(&list))?;
            aligned.get(slot)
        });
        list.or_else(|| aligned.get(index))
            .map(|(_, argument)| *argument)
    }

    /// The pack's visible parameter whose implicit list (`vs.values`) is the
    /// parameter `list`; `None` for any other parameter.
    pub fn list_pack(&self, ctx: &Context, list: &DeclaredParam<'_>) -> Option<&DeclaredParam<'g>> {
        self.0
            .iter()
            .find(|param| param.pack_list(ctx).is_some_and(|binder| list.is(&binder)))
    }

    /// The arguments `arguments`, one for each parameter, give the
    /// [`Self::arguments_params`]; as they stand when they are no whole list.
    pub fn whole_view(&self, arguments: &[PayloadTyArg]) -> Vec<PayloadTyArg> {
        if arguments.len() != self.0.len() {
            return arguments.to_vec();
        }
        self.aligned(arguments)
            .into_iter()
            .filter(|(param, _)| param.is_argument())
            .map(|(_, argument)| argument.clone())
            .collect()
    }

    /// The parameters themselves as arguments, upstream's `Self`
    /// ([`Self::are_own`]): each by its [`DeclaredParam::own_argument`], and a
    /// raw origin binder at the origin its sibling holds.
    pub fn own_arguments(&self, ctx: &Context) -> Vec<PayloadTyArg> {
        let mut arguments: Vec<PayloadTyArg> =
            self.0.iter().map(|param| param.own_argument(ctx)).collect();
        self.place_raw_origins(&mut arguments);
        self.type_origins(ctx, &mut arguments);
        arguments
    }

    /// Whether `arguments` are the parameters themselves, upstream's `Self`:
    /// each type and value parameter its own, and each origin's its number, a
    /// raw `_mlir_origin` binder's that of the sibling naming it.
    pub fn are_own(&self, ctx: &Context, arguments: &[PayloadTyArg]) -> bool {
        arguments.len() == self.0.len()
            && self.0.iter().zip(arguments).all(|(param, argument)| {
                let DeclExtra::Origin { origin, .. } = param.decl else {
                    return param.is_own(ctx, argument);
                };
                let held = self.raw_origin_source(param).unwrap_or(*origin);
                matches!(argument, PayloadTyArg::Origin { origin, .. }
                    if *origin.get(ctx) == OriginPayload::Binder(held))
            })
    }

    /// The number of the origin parameter whose declared type names the raw
    /// binder `raw` as its `_mlir_origin`. `None` when no sibling names it, or
    /// `raw` is no raw origin binder.
    pub fn raw_origin_source(&self, raw: &DeclaredParam<'_>) -> Option<u32> {
        let DeclExtra::Origin {
            origin: raw,
            lit: true,
            ..
        } = raw.decl
        else {
            return None;
        };
        self.0.iter().find_map(|param| match param.decl {
            DeclExtra::Origin {
                origin,
                mlir_origin: OptionalNumber::Some(named),
                ..
            } if named == raw => Some(*origin),
            _ => None,
        })
    }

    /// The raw binder the declared type of the origin parameter `origin` names as
    /// its `_mlir_origin` ([`Self::raw_origin_source`]).
    pub fn raw_origin_of(&self, origin: &DeclaredParam<'_>) -> Option<&DeclaredParam<'g>> {
        match origin.decl {
            DeclExtra::Origin {
                mlir_origin: OptionalNumber::Some(raw),
                ..
            } => self.origin(*raw),
            _ => None,
        }
    }

    /// The parameters the type or expression `part` names, whoever declares them,
    /// but for an origin, which is named by its number in the list.
    pub fn named_in(&self, ctx: &Context, part: &PayloadTyArg) -> Vec<ParamId> {
        let origins = origin_references(ctx, part).unwrap_or_default();
        let binders = parameter_references(ctx, part).unwrap_or_default();
        (origins.into_iter())
            .filter_map(|origin| self.origin(origin))
            .map(DeclaredParam::param_id)
            .chain(binders.iter().map(PayloadBinder::param_id))
            .collect()
    }

    /// `named`, with each parameter the declaration of one of them names: those
    /// the type of its value does, an origin by its number, and the raw origin
    /// an origin is made of.
    pub fn with_named(&self, ctx: &Context, mut named: HashSet<ParamId>) -> HashSet<ParamId> {
        let declaration = |param: &DeclaredParam<'_>| {
            let ty = if param.is_origin() {
                Some(param.input)
            } else {
                param.element_type(ctx)
            };
            ty.map_or_default(|ty| self.named_in(ctx, &PayloadTyArg::Ty(ty)))
                .into_iter()
                .chain((self.raw_origin_of(param)).map(DeclaredParam::param_id))
        };
        loop {
            let known = named.len();
            for param in &self.0 {
                if named.contains(&param.param_id()) {
                    named.extend(declaration(param));
                }
            }
            if named.len() == known {
                return named;
            }
        }
    }

    /// The arguments an application's `arguments` give the type and value
    /// parameters: all but the origins and their `mut=` arguments.
    pub fn view<'a>(&self, arguments: &'a [PayloadTyArg]) -> Cow<'a, [PayloadTyArg]> {
        if self.0.iter().any(|param| param.is_mutability) {
            self.aligned(arguments)
                .into_iter()
                .filter(|(param, _)| param.is_argument())
                .map(|(_, argument)| argument.clone())
                .collect()
        } else if !arguments.iter().any(is_origin) {
            arguments.into()
        } else {
            arguments
                .iter()
                .filter(|argument| !is_origin(argument))
                .cloned()
                .collect()
        }
    }

    /// Each origin parameter's number beside the origin `arguments` binds it
    /// to, wherever the origins sit among them.
    pub(crate) fn origins<'a>(
        &'a self,
        arguments: &'a [PayloadTyArg],
    ) -> impl Iterator<Item = (u32, OriginKey)> + 'a {
        self.0
            .iter()
            .filter_map(|param| match param.decl {
                DeclExtra::Origin { origin, .. } => Some(*origin),
                _ => None,
            })
            .zip(arguments.iter().filter_map(|argument| match argument {
                PayloadTyArg::Origin { origin, .. } => Some(*origin),
                _ => None,
            }))
    }
}

/// What one application of a struct binds ([`DeclaredParams::application`]).
pub struct Application<'c> {
    evaluator: ParameterEvaluator<'c>,
    /// The struct's parameters the application binds nothing to.
    unbound: Vec<(String, u64)>,
}

impl Application<'_> {
    /// The type `ty` of the declaration at the application's arguments; `None`
    /// where they leave a parameter it names open.
    pub fn rebound_type(&self, ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
        if !self.unbound.is_empty() {
            let named = parameter_references(ctx, &PayloadTyArg::Ty(ty)).ok()?;
            let open = named.iter().any(|binder| {
                let id = (binder.owner.as_str(), binder.slot);
                self.unbound
                    .iter()
                    .any(|(owner, slot)| id == (owner.as_str(), *slot))
            });
            if open {
                return None;
            }
        }
        self.evaluator.rebound_type(ctx, ty).ok()
    }
}

/// One declared parameter: its type, its place in the list, and what the
/// declaration keeps beside them.
#[derive(Clone, Copy)]
pub struct DeclaredParam<'g> {
    pub input: TypeHandle,
    pub decl: &'g DeclExtra,
    pub pog: &'g PogMetadata,
    /// Whether an origin parameter beside it names it as its mutability
    /// (`mut` in `mut: Bool, //, o: Origin[mut=mut]`).
    pub is_mutability: bool,
    pub(super) clauses: Clauses<'g>,
}

impl DeclaredParam<'_> {
    /// The parameter with the type `input`, what its own is once the
    /// parameters it names are solved.
    #[must_use]
    pub const fn with_input(self, input: TypeHandle) -> Self {
        Self { input, ..self }
    }

    /// The parameter as `other` is spelled: a type pack's list by the name of
    /// its visible parameter.
    #[must_use]
    pub const fn spelled_as(self, other: &Self) -> Self {
        Self {
            pog: other.pog,
            ..self
        }
    }

    /// The declaration that owns the parameter, and its slot there.
    pub fn id(&self) -> (&str, u64) {
        self.decl.id()
    }

    /// [`Self::id`], as a body's record of its removals names a parameter.
    pub fn param_id(&self) -> ParamId {
        let (owner, slot) = self.id();
        ParamId::new(owner, slot as usize)
    }

    /// The type of the parameter's own value, which each read of it has.
    ///
    /// A type parameter's is `!kgen.type`, a type pack's its list's, an
    /// origin's the `Origin` over it, and any other's the type it is declared
    /// with ([`value_type`]).
    pub fn value_type(&self, ctx: &Context) -> TypeHandle {
        match self.decl {
            DeclExtra::Value { .. } => value_type(ctx, self.input),
            DeclExtra::Type { trait_param, .. } if self.is_variadic() => {
                let bounds = dyn_cast::<TraitType>(ctx, self.input);
                let trait_param = match trait_param {
                    OptionalBinder::Some(binder) => Some(binder),
                    OptionalBinder::Absent => None,
                };
                let bounds = bounds.as_ref().map_or(&[][..], |bounds| &bounds.0);
                type_pack_type(ctx, bounds, trait_param)
            }
            DeclExtra::Type { .. } => TypeType::get(ctx).into(),
            DeclExtra::Origin { lit: true, .. } => self.input,
            DeclExtra::Origin { origin, .. } => {
                dyn_cast::<OriginType>(ctx, self.input).map_or(self.input, |ty| {
                    let mutability = ty.0.argument(ctx);
                    let own = self.origin_argument(binder_origin(ctx, OriginParamId(*origin)));
                    let name = LangItem::Origin.linked().to_string();
                    StructType::get(ctx, name, vec![PayloadTyArg::Val(mutability), own]).into()
                })
            }
        }
    }

    /// The type each value the parameter binds has: a value pack's element, and
    /// any other value parameter's own type. `None` for a type parameter, a type
    /// pack's visible one, and an origin.
    pub fn element_type(&self, ctx: &Context) -> Option<TypeHandle> {
        if !self.is_value() || self.is_visible_type_pack(ctx) {
            return None;
        }
        if !self.is_variadic() {
            return Some(self.input);
        }
        if let Some(list) = dyn_cast::<ParamListType>(ctx, self.input) {
            return Some(list.0);
        }
        let list = dyn_cast::<StructType>(ctx, self.input)
            .filter(|list| list.symbol == LangItem::ParameterList.linked());
        match list.as_ref().and_then(|list| list.args.first()) {
            Some(PayloadTyArg::Ty(element)) => Some(*element),
            _ => Some(self.input),
        }
    }

    /// Whether each value the parameter binds is a function, as a pack of them
    /// (`*fs: def()`) binds too.
    pub fn takes_function(&self, ctx: &Context) -> bool {
        (self.element_type(ctx)).is_some_and(|element| is_function(ctx, element))
    }

    /// The traits a type parameter's argument conforms to; `None` for any other
    /// parameter.
    pub fn bounds(&self, ctx: &Context) -> Option<Vec<String>> {
        if !matches!(self.decl, DeclExtra::Type { .. }) {
            return None;
        }
        dyn_cast::<TraitType>(ctx, self.input).map(|bounds| bounds.0.clone())
    }

    /// The type of the parameter's own value ([`Self::value_type`]) when the
    /// origin parameter is bound to `origin`: its `_mlir_origin` is `origin`,
    /// and its mutability the one `origin` alone decides, else still the
    /// `mut=` parameter's. `None` for any other parameter.
    pub fn origin_argument_type(&self, ctx: &Context, origin: OriginKey) -> Option<TypeHandle> {
        let DeclExtra::Origin { origin: number, .. } = self.decl else {
            return None;
        };
        let mut evaluator = ParameterEvaluator::new();
        evaluator.set_origin_binding(*number, origin);
        if let Some(mutable) = static_mutability(ctx, origin)
            && let Some(binder) = self.mutability_binder(ctx)
        {
            let decided = bool_constant(ctx, BoolDomain::Bool, mutable);
            evaluator.set_decl_binding(&binder.owner, binder.slot, decided);
        }
        evaluator.rebound_type(ctx, self.value_type(ctx)).ok()
    }

    /// The `where` clauses the parameter carries.
    pub fn clauses(&self) -> impl Iterator<Item = ConstraintKey> + '_ {
        (self.clauses.list.iter())
            .filter(|held| held.decl == ConstraintOwner::Decl(self.clauses.at as u64))
            .map(|held| held.constraint)
    }

    /// The reference a use of the parameter carries: its identity, with its
    /// spelling. A type pack's list (`Ts.values`) is spelled as its spread,
    /// `*Ts`, which every type a body names it by is.
    pub fn reference(&self) -> ParamRef {
        ParamRef {
            id: self.param_id(),
            name: self.spelling().into(),
        }
    }

    /// Whether the parameter is the origin a positional collector's elements'
    /// references have ([`DeclaredParams::collector_origin`]).
    pub fn is_collector_origin(&self) -> bool {
        self.is_origin() && collector_origin_display(&self.pog.name).is_some()
    }

    /// Whether the parameter is the one `id` identifies.
    pub fn has_id(&self, id: &ParamId) -> bool {
        let (owner, slot) = self.id();
        *id.owner == *owner && u64::try_from(id.slot) == Ok(slot)
    }

    /// Whether the parameter is one of `ids`.
    pub fn is_among(&self, ids: &[ParamId]) -> bool {
        ids.iter().any(|id| self.has_id(id))
    }

    /// Whether `binder` names the parameter.
    pub fn is(&self, binder: &PayloadBinder) -> bool {
        self.id() == (binder.owner.as_str(), binder.slot)
    }

    pub const fn is_origin(&self) -> bool {
        matches!(self.decl, DeclExtra::Origin { .. })
    }

    /// Whether an application binds the parameter by its position among the
    /// arguments a call spells: a type or a value that is no origin's
    /// mutability.
    pub const fn is_argument(&self) -> bool {
        !self.is_origin() && !self.is_mutability
    }

    pub const fn is_variadic(&self) -> bool {
        !matches!(self.pog.variadic, VariadicKind::NotVararg)
    }

    /// Whether the parameter's values are functions, or it has one as its
    /// default.
    pub fn is_callable(&self, ctx: &Context) -> bool {
        matches!(self.decl, DeclExtra::Value { .. })
            && (matches!(self.pog.default, PogDefault::Callable(_)) || is_function(ctx, self.input))
    }

    /// Whether `argument` leaves the parameter open: it is the parameter's own
    /// read.
    pub fn leaves_open(&self, ctx: &Context, argument: &PayloadTyArg) -> bool {
        reads(ctx, argument, self.id())
    }

    /// Bind the parameter to `argument` in `evaluator`; whether it did. A
    /// pack, an origin, an argument of another kind, and one that holds a
    /// placeholder's place bind nothing.
    pub fn bind(
        &self,
        ctx: &Context,
        argument: &PayloadTyArg,
        evaluator: &mut ParameterEvaluator<'_>,
    ) -> bool {
        let (owner, slot) = self.id();
        match (self.decl, argument) {
            _ if self.is_variadic() => return false,
            (DeclExtra::Type { .. }, PayloadTyArg::Ty(ty)) => {
                evaluator.set_type_binding(ctx, (owner, slot), *ty);
            }
            (DeclExtra::Value { .. }, PayloadTyArg::Val(key)) if !holds_place(ctx, *key) => {
                evaluator.set_decl_binding(owner, slot, *key);
            }
            _ => return false,
        }
        true
    }

    /// Whether the parameter is a type pack's list (`*Ts`), and not its visible
    /// parameter.
    pub const fn is_type_pack(&self) -> bool {
        self.is_variadic() && matches!(self.decl, DeclExtra::Type { .. })
    }

    /// Whether the parameter is a type pack's visible one, whose value is the
    /// field-less `TypeList` its list is the type of.
    pub fn is_visible_type_pack(&self, ctx: &Context) -> bool {
        self.is_variadic()
            && matches!(self.decl, DeclExtra::Value { .. })
            && dyn_cast::<StructType>(ctx, self.input)
                .is_some_and(|list| list.symbol == LangItem::TypeList.linked())
    }

    /// The implicit list parameter (`vs.values`, `Ts.values`) a pack's
    /// visible parameter is declared over, which its `ParameterList` or
    /// `TypeList` type reads. `None` for any other parameter.
    pub fn pack_list(&self, ctx: &Context) -> Option<PayloadBinder> {
        if !self.is_variadic() || !matches!(self.decl, DeclExtra::Value { .. }) {
            return None;
        }
        let list = dyn_cast::<StructType>(ctx, self.input).filter(|list| {
            [
                LangItem::ParameterList.linked(),
                LangItem::TypeList.linked(),
            ]
            .contains(&list.symbol.as_str())
        })?;
        match list.args.as_slice() {
            [_, PayloadTyArg::Val(read)] => read_binder(ctx, *read).cloned(),
            _ => None,
        }
    }

    /// Whether the parameter is a pack's implicit list (`vs.values`,
    /// `Ts.values`), whose dotted name no source parameter can spell.
    pub fn is_pack_list(&self) -> bool {
        !self.is_origin() && self.pog.name.contains('.')
    }

    /// The value a pack's visible parameter always has: the field-less
    /// `ParameterList` or `TypeList` whose type carries the list. `None` for
    /// any other parameter.
    pub fn pack_value(&self, ctx: &Context) -> Option<PayloadValue> {
        self.pack_list(ctx)?;
        let list = dyn_cast::<StructType>(ctx, self.input)?;
        Some(PayloadValue::Struct {
            name: list.symbol.clone(),
            fields: Vec::new(),
        })
    }

    /// [`Self::pack_value`] as the argument that holds it.
    pub fn pack_argument(&self, ctx: &Context) -> Option<PayloadTyArg> {
        elaborated_constant(ctx, self.pack_value(ctx)?).map(PayloadTyArg::Val)
    }

    /// The value a type pack's visible parameter holds, its `TypeList`.
    pub fn visible_pack(&self, ctx: &Context) -> PayloadTyArg {
        let list = PayloadValue::Struct {
            name: LangItem::TypeList.linked().to_string(),
            fields: Vec::new(),
        };
        PayloadTyArg::Val(constant(ctx, self.input, list))
    }

    /// The argument that is the parameter itself ([`Self::is_own`]): a type
    /// parameter as the type it stands for, an origin as its number, a pack's
    /// visible parameter as its value, and any other value as its own read.
    pub fn own_argument(&self, ctx: &Context) -> PayloadTyArg {
        match self.decl {
            DeclExtra::Type {
                trait_param,
                callable_bound,
                ..
            } => {
                let (owner, slot) = self.id();
                let own = ParamTypeBody::Binder {
                    binder: PayloadBinder {
                        owner: owner.to_string(),
                        slot,
                        name: self.spelling().into_owned(),
                    },
                    bounds: dyn_cast::<TraitType>(ctx, self.input)
                        .map_or_default(|bounds| bounds.0.clone()),
                    callable_bound: match callable_bound {
                        OptionalType::Some(bound) => Some(*bound),
                        OptionalType::Absent => None,
                    },
                    trait_param: match trait_param {
                        OptionalBinder::Some(binder) => Some(binder.clone()),
                        OptionalBinder::Absent => None,
                    },
                };
                PayloadTyArg::Ty(ParamType::get(ctx, own).into())
            }
            DeclExtra::Origin { origin, .. } => {
                self.origin_argument(Uniqued::new(ctx, OriginPayload::Binder(*origin)))
            }
            DeclExtra::Value { .. } => {
                (self.pack_argument(ctx)).unwrap_or_else(|| PayloadTyArg::Val(self.own_read(ctx)))
            }
        }
    }

    /// A use of the parameter's value in its declaration, of the type
    /// [`Self::value_type`]: a pack without its `*`, and a type pack's list by
    /// its pack's name.
    pub fn read(&self, ctx: &Context) -> ParamKey {
        let (owner, slot) = self.id();
        let binder = PayloadBinder {
            owner: owner.to_string(),
            slot,
            name: self.read_name().to_string(),
        };
        ParamDeclRefAttr::get(ctx, binder, self.value_type(ctx))
    }

    /// The number a signature names the origin parameter by. `None` for any
    /// other parameter.
    pub const fn origin_number(&self) -> Option<u32> {
        match self.decl {
            DeclExtra::Origin { origin, .. } => Some(*origin),
            _ => None,
        }
    }

    /// How mutable the origin parameter's type says it is: `m` of `o:
    /// Origin[mut=m]`. `None` for an origin set, a `mut=` that names no
    /// parameter, and any other parameter.
    pub fn declared_mutability(&self, ctx: &Context) -> Option<OriginMutSlot> {
        if !self.is_origin() {
            return None;
        }
        let slot = dyn_cast::<OriginType>(ctx, self.input)?.0.clone();
        let unbound = matches!(&slot, OriginMutSlot::Expr(read)
            if read_binder(ctx, *read).is_none_or(PayloadBinder::is_unbound));
        (!unbound).then_some(slot)
    }

    /// The `mut=` parameter the origin parameter's type names as its mutability
    /// ([`Self::declared_mutability`]). `None` for a mutability the type fixes.
    pub fn mutability_binder<'c>(&self, ctx: &'c Context) -> Option<&'c PayloadBinder> {
        self.declared_mutability(ctx)?.binder(ctx)
    }

    /// The parameter's own read, which its slot holds while no argument
    /// decides it.
    pub fn own_read(&self, ctx: &Context) -> ParamKey {
        let (owner, slot) = self.id();
        let binder = PayloadBinder {
            owner: owner.to_string(),
            slot,
            name: self.pog.name.trim_start_matches('*').to_string(),
        };
        ParamDeclRefAttr::get(ctx, binder, self.input)
    }

    /// The value the parameter is in an application's arguments: an origin as
    /// its attribute, of the type its value has ([`Self::value_type`]), and any
    /// other as its own read.
    pub fn applied(&self, ctx: &Context) -> ParamKey {
        self.origin_number().map_or_else(
            || self.read(ctx),
            |origin| {
                let origin = binder_origin(ctx, OriginParamId(origin));
                origin_value(ctx, origin, self.value_type(ctx))
            },
        )
    }

    /// Whether `argument`, one of an application, is the parameter itself
    /// ([`Self::applied`]).
    pub fn is_applied(&self, ctx: &Context, argument: ParamKey) -> bool {
        match argument.origin(ctx).map(|origin| origin.get(ctx)) {
            Some(OriginPayload::Binder(id)) => self.origin_number() == Some(*id),
            Some(_) => false,
            None => read_binder(ctx, argument).is_some_and(|binder| self.is(binder)),
        }
    }

    /// The argument that leaves the parameter for a later phase to bind: its own
    /// read, or for an origin [`OriginPayload::Unbound`].
    pub fn deferred(&self, ctx: &Context) -> PayloadTyArg {
        if !self.is_origin() {
            return PayloadTyArg::Val(self.own_read(ctx));
        }
        self.origin_argument(Uniqued::new(ctx, OriginPayload::Unbound))
    }

    /// The argument that leaves the parameter for a later argument to decide
    /// ([`is_open`]).
    pub fn unsolved(&self, ctx: &Context) -> PayloadTyArg {
        PayloadTyArg::Val(UnknownAttr::get(ctx, self.input))
    }

    /// Whether the parameter is a value one, an origin's `mut=` included.
    pub const fn is_value(&self) -> bool {
        matches!(self.decl, DeclExtra::Value { .. })
    }

    /// Whether the parameter takes a set of origins.
    pub fn is_origin_set(&self, ctx: &Context) -> bool {
        isa::<OriginSetType>(ctx, self.input)
    }

    /// Whether the parameter is an origin's raw `!lit.origin<m>` attribute.
    pub const fn is_raw_origin(&self) -> bool {
        matches!(self.decl, DeclExtra::Origin { lit: true, .. })
    }

    /// `origin` as the origin parameter's argument, of the type it is declared
    /// with, which [`DeclaredParams::type_origins`] gives the application's
    /// `mut=` argument.
    pub const fn origin_argument(&self, origin: OriginKey) -> PayloadTyArg {
        PayloadTyArg::Origin {
            origin,
            ty: self.input,
        }
    }

    /// Bind the parameter to `argument`, one that is not closed included, and
    /// answer whether it could be: a removed argument binds nothing, and neither
    /// does a pack's visible parameter or a list whose types are not known.
    pub fn bind_open(
        &self,
        ctx: &Context,
        argument: &PayloadTyArg,
        evaluator: &mut ParameterEvaluator<'_>,
    ) -> bool {
        let (owner, slot) = self.id();
        match (self.decl, argument) {
            (DeclExtra::Type { .. }, _) if self.is_variadic() => {
                let Some(list) = pack_list(ctx, argument) else {
                    return false;
                };
                evaluator.set_decl_binding(owner, slot, list);
            }
            _ if self.is_variadic() => return false,
            (DeclExtra::Type { .. }, PayloadTyArg::Ty(ty)) => {
                evaluator.set_type_binding(ctx, (owner, slot), *ty);
            }
            (DeclExtra::Value { .. }, PayloadTyArg::Val(key)) if !is_removed(ctx, argument) => {
                evaluator.set_decl_binding(owner, slot, *key);
            }
            _ => return false,
        }
        true
    }

    /// Whether `argument` is the parameter itself: a type parameter's own type,
    /// a value parameter's own read, or a pack's visible parameter's value.
    pub fn is_own(&self, ctx: &Context, argument: &PayloadTyArg) -> bool {
        match (self.decl, argument) {
            (DeclExtra::Type { .. }, PayloadTyArg::Ty(ty)) => dyn_cast::<ParamType>(ctx, *ty)
                .is_some_and(|held| {
                    matches!(&held.0, ParamTypeBody::Binder { binder, .. } if self.is(binder))
                }),
            (DeclExtra::Value { .. }, PayloadTyArg::Val(_)) => {
                self.leaves_open(ctx, argument)
                    || self.is_variadic() && is_pack_value(ctx, argument)
            }
            _ => false,
        }
    }

    /// The name a read of the parameter's value spells: a pack without its `*`,
    /// and a type pack's list by its pack's name.
    pub fn read_name(&self) -> &str {
        let name = self.keyword();
        if self.is_type_pack() {
            name.strip_suffix(".values").unwrap_or(name)
        } else {
            name
        }
    }

    /// The name a use of the parameter spells ([`Self::reference`]).
    fn spelling(&self) -> Cow<'_, str> {
        self.pog
            .name
            .strip_suffix(".values")
            .filter(|_| self.is_type_pack())
            .map_or(Cow::Borrowed(&self.pog.name), |pack| {
                Cow::Owned(format!("*{pack}"))
            })
    }
}

/// The `where` clauses of the parameter a list declares at a position.
#[derive(Clone, Copy)]
pub(super) struct Clauses<'g> {
    pub(super) list: &'g [BodyConstraint],
    pub(super) at: usize,
}

/// A bracket binds an origin by its position alone, and does not yet refuse a
/// keyword-only parameter given one.
impl CompileTimeParam for DeclaredParam<'_> {
    fn keyword(&self) -> &str {
        self.pog.name.trim_start_matches('*')
    }

    fn infer_only(&self) -> bool {
        self.pog.passing == PassingKind::Inferred
    }

    fn variadic(&self) -> bool {
        self.is_variadic() && !self.is_origin()
    }
}

/// Whether `argument` is exactly the read of the parameter `owner` declares at
/// `slot`.
pub fn reads(ctx: &Context, argument: &PayloadTyArg, (owner, slot): (&str, u64)) -> bool {
    matches!(argument, PayloadTyArg::Val(key)
        if read_binder(ctx, *key)
            .is_some_and(|binder| (binder.owner.as_str(), binder.slot) == (owner, slot)))
}

/// Whether the argument `key` is a placeholder's constant or a removed
/// argument's, neither of which is a value.
pub fn holds_place(ctx: &Context, key: ParamKey) -> bool {
    match key.value(ctx) {
        None | Some(PayloadValue::Type(_)) => false,
        Some(PayloadValue::RemovedArg) => true,
        Some(value) => is_symbolic(ctx, value, false),
    }
}

/// The types `arguments` are, when each is one.
pub fn type_arguments(arguments: &[PayloadTyArg]) -> Option<Vec<TypeHandle>> {
    arguments
        .iter()
        .map(|argument| match argument {
            PayloadTyArg::Ty(ty) => Some(*ty),
            PayloadTyArg::Val(_) | PayloadTyArg::Origin { .. } => None,
        })
        .collect()
}

/// Bind the parameter that `own`, an argument of a struct's `Self` type, reads
/// to `argument` in `evaluator`; whether `own` reads one.
///
/// `Self` spells each parameter by its own read, a pack's its `*Ts`, so no
/// declaration is asked for it. A removed argument, one of another kind, and a
/// list whose types are not known bind nothing.
pub fn bind_own_read(
    ctx: &Context,
    own: &PayloadTyArg,
    argument: &PayloadTyArg,
    evaluator: &mut ParameterEvaluator<'_>,
) -> bool {
    match (own, argument) {
        (PayloadTyArg::Ty(read), _) => {
            let Some(held) = dyn_cast::<ParamType>(ctx, *read) else {
                return false;
            };
            let ParamTypeBody::Binder { binder, .. } = &held.0 else {
                return false;
            };
            if binder.name.starts_with('*') {
                if let Some(list) = pack_list(ctx, argument) {
                    evaluator.set_decl_binding(&binder.owner, binder.slot, list);
                }
            } else if let PayloadTyArg::Ty(ty) = argument {
                evaluator.set_type_binding(ctx, (&binder.owner, binder.slot), *ty);
            }
            true
        }
        (PayloadTyArg::Val(read), _) => {
            let Some(binder) = read_binder(ctx, *read) else {
                return false;
            };
            if let PayloadTyArg::Val(key) = argument
                && !is_removed(ctx, argument)
            {
                evaluator.set_decl_binding(&binder.owner, binder.slot, *key);
            }
            true
        }
        (PayloadTyArg::Origin { .. }, _) => false,
    }
}

/// Whether `argument` is one the elaborator removed (upstream's
/// `_REMOVED_ARG`).
pub fn is_removed(ctx: &Context, argument: &PayloadTyArg) -> bool {
    matches!(argument, PayloadTyArg::Val(key)
        if matches!(key.value(ctx), Some(PayloadValue::RemovedArg)))
}

/// Whether `argument` is one the application leaves unsolved.
pub fn is_open(ctx: &Context, argument: &PayloadTyArg) -> bool {
    matches!(argument, PayloadTyArg::Val(key) if key.isa::<UnknownAttr>(ctx))
}

/// The list `ty` spreads, when it is one computed from packs still open
/// (`*Ts.reverse()`); a pack itself is [`spread_list`]'s.
pub fn computed_spread(ctx: &Context, ty: TypeHandle) -> Option<ParamKey> {
    match &dyn_cast::<ParamType>(ctx, ty)?.0 {
        ParamTypeBody::Expr(key) if isa::<ParamListType>(ctx, key.ty(ctx)) => Some(*key),
        _ => None,
    }
}

/// Whether the type `ty` stands for the types of an open list: a pack's, or
/// those of one computed from packs.
pub fn is_spread(ctx: &Context, ty: TypeHandle) -> bool {
    computed_spread(ctx, ty).is_some()
        || dyn_cast::<ParamType>(ctx, ty).is_some_and(|held| {
            matches!(&held.0, ParamTypeBody::Binder { binder, .. } if binder.name.starts_with('*'))
        })
}

/// The arguments `arguments` of an application of the struct `name`, one for
/// each of `params`.
///
/// The types a struct that [`binds_pack_elementwise`] spells one by one
/// (`Tuple[Int, Bool]`) are gathered into the list its pack binds, beside its
/// visible parameter's `TypeList`. A spread stays the one argument it is, and
/// any other list is returned as it came.
pub fn declared_pack_arguments(
    ctx: &Context,
    name: &str,
    params: &[&DeclaredParam<'_>],
    arguments: Vec<PayloadTyArg>,
) -> Vec<PayloadTyArg> {
    if !binds_pack_elementwise(name)
        || arguments
            .iter()
            .any(|argument| is_pack_value(ctx, argument))
    {
        return arguments;
    }
    let visible = params
        .iter()
        .position(|param| param.is_visible_type_pack(ctx));
    let extra = usize::from(visible.is_some()) + 1;
    let (Some(position), Some(count)) = (
        params.iter().position(|param| param.is_type_pack()),
        (arguments.len() + extra).checked_sub(params.len()),
    ) else {
        return arguments;
    };
    let Some(elements) = arguments.get(position..position + count) else {
        return arguments;
    };
    let list = match elements {
        [spread @ PayloadTyArg::Ty(ty)] if is_spread(ctx, *ty) => spread.clone(),
        elements => {
            let Some(types) = type_arguments(elements) else {
                return arguments;
            };
            PayloadTyArg::Val(type_list(ctx, &types))
        }
    };
    let mut declared = arguments[..position].to_vec();
    declared.push(list);
    declared.extend_from_slice(&arguments[position + count..]);
    if let Some(visible) = visible.filter(|visible| *visible <= declared.len()) {
        declared.insert(visible, params[visible].visible_pack(ctx));
    }
    declared
}

/// The arguments of an application of a struct keyed on its lone type pack,
/// one for each of `params`, all it declares but its origins.
///
/// The origins are dropped, and the pack's list is a whole argument (a bound
/// list, a runtime pack, a spread) or the types spelled element by element
/// (`Tuple[Int, Bool]`) gathered into one, beside its visible parameter's
/// `TypeList`. `None` for another struct, or arguments already aligned.
pub fn lone_pack_arguments(
    ctx: &Context,
    params: &[&DeclaredParam<'_>],
    arguments: &[PayloadTyArg],
) -> Option<Vec<PayloadTyArg>> {
    let visible = match params {
        [list, visible] if list.is_type_pack() && visible.is_visible_type_pack(ctx) => {
            Some(visible)
        }
        [list] if list.is_type_pack() => None,
        _ => return None,
    };
    let arguments: Vec<PayloadTyArg> = arguments
        .iter()
        .filter(|argument| !matches!(argument, PayloadTyArg::Origin { .. }))
        .cloned()
        .collect();
    if arguments
        .iter()
        .any(|argument| is_pack_value(ctx, argument))
    {
        return None;
    }
    let whole = |ty| isa::<RuntimePackType>(ctx, ty) || is_spread(ctx, ty);
    let list = match arguments.as_slice() {
        [list @ PayloadTyArg::Val(_)] => list.clone(),
        [list @ PayloadTyArg::Ty(ty)] if whole(*ty) => list.clone(),
        elements => PayloadTyArg::Val(type_list(ctx, &type_arguments(elements)?)),
    };
    Some(
        std::iter::once(list)
            .chain(visible.map(|visible| visible.visible_pack(ctx)))
            .collect(),
    )
}

const fn is_origin(argument: &PayloadTyArg) -> bool {
    matches!(argument, PayloadTyArg::Origin { .. })
}

/// The list `argument` gives a type pack: its types' where each is known and
/// none spreads another pack, or the list of the one pack it spreads. `None` for
/// a list computed from packs still open.
fn pack_list(ctx: &Context, argument: &PayloadTyArg) -> Option<ParamKey> {
    let types = match argument {
        PayloadTyArg::Val(key) => known_types(ctx, *key, None)?,
        PayloadTyArg::Ty(ty) => match dyn_cast::<RuntimePackType>(ctx, *ty) {
            Some(pack) => pack.0.clone(),
            None => return spread_list(ctx, *ty),
        },
        PayloadTyArg::Origin { .. } => return None,
    };
    (!types.iter().any(|ty| spread_list(ctx, *ty).is_some())).then(|| type_list(ctx, &types))
}

#[cfg(test)]
mod tests;
