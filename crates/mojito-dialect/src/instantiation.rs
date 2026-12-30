//! What a call binds of its callee's compile-time parameters before
//! elaboration.
//!
//! Upstream's `inlineGeneratorCall` reads it off the call's parameter
//! application: the callee's own binders, which the call's
//! compile-time arguments bind ([`Arguments`]), and its struct's, which
//! the type of the receiver or constructed value binds ([`call_owner`],
//! [`owner_instance`]).
//!
//! The dialects' `inline-parametric` (`transforms::inline_parametric`)
//! reads these rules before elaboration. [`binding_of`] is its early
//! answer: a call binding nothing splices the generator itself.
//!
//! A call that binds its callee's parameters splices the generator's
//! instance, the call's parameter application substituted through it, as
//! upstream's substitution through MLIR's `AttrTypeReplacer` does.
//! [`Instantiation`] binds the arguments in a
//! [`ParameterEvaluator`] and is that substitution's policy at each site
//! ([`Replacement`]), which the dialects' replacer
//! (`transforms::instantiation`) applies to every value type and attribute
//! of a cloned generator, where the parameter constants it closed fold and
//! a decided `comptime if` purges.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::lang_items::LangItem;
use mojito_symbol::symbol::{is_initializer_symbol, split_method_symbol};

use crate::attr_type_replacer::Replacement;
use crate::call_bindings::entry_value;
use crate::call_contract::CalleeResults;
use crate::kgen::declared_params::{
    DeclaredParam, DeclaredParams, holds_place, lone_pack_arguments,
};
use crate::kgen::module::{Callee, KgenModule};
use crate::kgen::param::attrs::ParamListTabulateAttr;
use crate::kgen::param::boolean::{bool_constant, read_binder};
use crate::kgen::param::conversion::constant_as;
use crate::kgen::param::domain::{BoolDomain, LiteralKind, is_function, literal_slot, spelled};
use crate::kgen::param::error::ParamError;
use crate::kgen::param::list::{known_types, listed, selection, type_list};
use crate::kgen::param::type_attrs::TypeParamAttr;
use crate::kgen::param::value::{PayloadValue, constant_of};
use crate::kgen::param::{ParamKey, PayloadBinder, spelled_param};
use crate::kgen::parameter_evaluator::{ParameterEvaluator, parameter_references, spread_list};
use crate::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use crate::kgen::pog::{DeclExtra, PogDefault, PogMetadata};
use crate::kgen::types::{
    self as kgen, GeneratorType, ParamListType, ParamType, ParamTypeBody, PointerType, VariantType,
};
use crate::lit::application::application;
use crate::lit::origin::{
    OriginKey, OriginParamId, OriginPayload, is_binder_projection, pointer_parts,
    reference_mutability, static_mutability,
};
use crate::lit::types::{OriginMutSlot, OriginType, StructType};
use crate::mojito::param::ParamListIndexOfAttr;
use crate::mojito::slot::peeled;
use crate::mojito::{RuntimePackType, VariadicPackType};
use crate::named_types;
use crate::splice::ParamIdentity;
use crate::types::{PayloadTyArg, dyn_cast, isa};

/// What a call binds its callee's owner's compile-time parameters to.
pub enum Owner {
    /// Nothing: the owner has none, or the call's type is `Self` in a body
    /// of its own member, whose binders are the callee's too.
    Unbound,
    Applied(OwnerInstance),
}

/// The parametric struct a callee is a member of, at the type a call
/// instantiates it.
pub struct OwnerInstance {
    /// The arguments of the call's receiver or result type, an application of
    /// the struct.
    arguments: Vec<PayloadTyArg>,
    /// The struct's parameters, which `arguments` follow.
    generator: GeneratorType,
}

/// A call's compile-time arguments, as the call's instantiated arguments
/// carry them.
pub struct Arguments<'a> {
    pub compile_time: &'a [PayloadTyArg],
}

impl Arguments<'_> {
    /// The arguments that bind a parameter of `declared`, the callee's, each
    /// with its function: the call holds one for every declared parameter,
    /// whose origins and their `mut=` binders bind apart ([`Self::origins`],
    /// [`Self::mutabilities`]).
    pub fn binding(&self, declared: &DeclaredParams<'_>) -> Vec<&PayloadTyArg> {
        if self.is_whole(declared) {
            let paired = declared.params().iter().zip(self.compile_time);
            paired
                .filter(|(param, _)| param.is_argument())
                .map(|(_, argument)| argument)
                .collect()
        } else {
            self.compile_time
                .iter()
                .filter(|argument| !matches!(argument, PayloadTyArg::Origin { .. }))
                .collect()
        }
    }

    /// The value each origin `mut=` binder of `declared`, the callee's
    /// parameters, takes, where the call decides it: a body's types
    /// read it beside the origin.
    pub fn mutabilities<'a, 'g>(
        &'a self,
        ctx: &Context,
        declared: &'a DeclaredParams<'g>,
    ) -> Vec<(&'a DeclaredParam<'g>, &'a PayloadTyArg)> {
        if !self.is_whole(declared) {
            return Vec::new();
        }
        let paired = declared.params().iter().zip(self.compile_time);
        paired
            .filter(|(param, argument)| param.is_mutability && !param.leaves_open(ctx, argument))
            .collect()
    }

    /// The origin each origin parameter of `declared`, the callee's, takes, by
    /// the number the body's types name it by.
    pub fn origins(&self, declared: &DeclaredParams<'_>) -> Vec<(u32, OriginKey)> {
        if self.is_whole(declared) {
            declared.origins(self.compile_time).collect()
        } else {
            Vec::new()
        }
    }

    /// Whether the call holds an argument for every parameter of `declared`.
    fn is_whole(&self, declared: &DeclaredParams<'_>) -> bool {
        self.compile_time.len() == declared.params().len()
    }
}

/// What a call binds of its callee, before any substitution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding {
    /// Nothing: the callee is spliced as it is.
    Nothing,
    /// The call passes an argument the callee has no binder for, which
    /// keeps the call.
    Kept,
    /// The callee's own binders, or its owner's, which the splice
    /// substitutes.
    Parameters,
}

/// What a call passing `arguments` binds of the callee declaring `declared`,
/// whose owner it applies at `owner`.
///
/// [`Binding::Nothing`] when there is no applied owner, the callee
/// declares no argument binder, and the call binds no origin, decides no
/// `mut=` binder, and passes no argument binding one.
pub fn binding_of(
    ctx: &Context,
    declared: &DeclaredParams<'_>,
    owner: Option<&OwnerInstance>,
    arguments: &Arguments<'_>,
) -> Binding {
    if owner.is_some()
        || declared.arguments_params().next().is_some()
        || !arguments.mutabilities(ctx, declared).is_empty()
        || !arguments.origins(declared).is_empty()
    {
        Binding::Parameters
    } else if arguments.binding(declared).is_empty() {
        Binding::Nothing
    } else {
        Binding::Kept
    }
}

/// The type a call of `callee`, named `name`, binds its callee's owner at,
/// beside the owner's template when the callee takes no receiver; `None` when
/// the call keeps for want of the type.
///
/// The type is the call's `spelled` receiver when it spells one (the
/// `_REMOVED_ARG` clone of a method that removed its receiver, as
/// upstream's `k3(q::Holder)_REMOVED_ARG()`), else the type of the
/// `receiver` operand when the callee takes one, else the initialized
/// value's, `result_ty`, for an initializer returning `out self`.
pub fn call_owner(
    ctx: &Context,
    (name, callee): (&str, &Callee),
    spelled: Option<TypeHandle>,
    (receiver, result_ty): (Option<TypeHandle>, Option<TypeHandle>),
) -> Option<(Option<TypeHandle>, Option<String>)> {
    let template_of = |ty| dyn_cast::<StructType>(ctx, ty).map(|applied| applied.symbol.clone());
    if let Some(ty) = spelled {
        let ty = peeled(ctx, ty);
        return Some((Some(ty), template_of(ty)));
    }
    if callee.passes_receiver() {
        let receiver = receiver?;
        let owner = dyn_cast::<PointerType>(ctx, receiver)
            .map_or_else(|| peeled(ctx, receiver), |pointer| pointer.element);
        return Some((Some(owner), None));
    }
    if !is_initializer_symbol(name) {
        return Some((None, None));
    }
    // An initializer takes no receiver: its owner is the struct its
    // `out self` result declares.
    let owner = result_ty.filter(|_| callee.returns_out_self())?;
    Some((Some(owner), template_of(declared_result(ctx, callee)?)))
}

/// The struct whose method a callee is, instantiated at `ty`, the type of
/// a call's receiver or result ([`call_owner`]), the call made in
/// `caller`; `None` when `ty` is no application of it.
///
/// The struct is
/// `template` when the callee takes no receiver: the clone of a method
/// that removed it, whose call spells the receiver's type, or an
/// initializer, whose `out self` result names it; else the one the
/// callee's receiver parameter names, whose type `receiver_slot` gives.
pub fn owner_instance(
    ctx: &Context,
    module: &KgenModule,
    caller: &str,
    (template, receiver_slot): (Option<String>, impl FnOnce() -> Option<TypeHandle>),
    ty: TypeHandle,
) -> Option<Owner> {
    let template = match template {
        Some(template) => template,
        None => dyn_cast::<StructType>(ctx, receiver_slot()?)?
            .symbol
            .clone(),
    };
    let generator = module.lookup_struct(&template)?.generator(ctx)?;
    let declared = DeclaredParams::new(ctx, &generator);
    if declared.params().is_empty() {
        return Some(Owner::Unbound);
    }
    let applied = dyn_cast::<StructType>(ctx, ty).filter(|applied| applied.symbol == template)?;
    // Whether the caller is `template` or one of its members.
    let member_of = caller == template
        || split_method_symbol(caller).is_some_and(|(owner, _)| owner == template);
    // `Self` in a body of the struct's own member, the struct at its
    // own parameters (`SIMD[dtype, length]` included), binds them to
    // themselves: they are the callee's too.
    if member_of && declared.are_own(ctx, &applied.args) {
        return Some(Owner::Unbound);
    }
    let arguments = applied.args.clone();
    Some(Owner::Applied(OwnerInstance {
        arguments,
        generator,
    }))
}

/// The compile-time arguments a call through a requirement gives its
/// witness.
///
/// The requirement declares `contract` and takes `arguments`, and the
/// witness declares `witness`: each binder the call binds by position takes
/// the argument at its position among the requirement's, and the implicit pair of a
/// `ref` argument (`$self_is_mut`, `$self_is_origin`) takes the
/// requirement's binder of the same name, as each is solved from the same
/// operand. A witness that does not take the argument by `ref` declares no
/// pair, and its arguments leave the requirement's out. `None` when the
/// witness declares a pair the requirement does not, which the elaborator
/// solves where it resolves the dispatch. A list that does not cover
/// `contract` is kept as it is.
#[must_use]
pub fn witness_instantiation(
    contract: &GeneratorType,
    witness: &GeneratorType,
    arguments: &[PayloadTyArg],
) -> Option<Vec<PayloadTyArg>> {
    let (contract, witness) = (&contract.params.pogs, &witness.params.pogs);
    if arguments.len() != contract.len() {
        return Some(arguments.to_vec());
    }
    let implicit = |pog: &PogMetadata| mojito_ast::ast::ref_binder_owner(&pog.name).is_some();
    let mut positional = contract
        .iter()
        .zip(arguments)
        .filter(|(pog, _)| !implicit(pog))
        .map(|(_, argument)| argument);
    witness
        .iter()
        .map(|pog| {
            if implicit(pog) {
                contract
                    .iter()
                    .position(|candidate| candidate.name == pog.name)
                    .and_then(|index| arguments.get(index))
                    .cloned()
            } else {
                positional.next().cloned()
            }
        })
        .collect()
}

/// What a binder was bound to.
pub enum Bound {
    Type,
    /// A value binder, to its argument.
    Value,
    /// A callable value binder's argument: a function, which binds the
    /// binder's parameter constant.
    Callable,
}

/// A callee's compile-time parameters bound to a call's arguments, the
/// replacement of a cloned generator's types and attributes
/// ([`crate::attr_type_replacer`]).
pub struct Instantiation<'d> {
    /// The structs the call's program declares.
    module: &'d KgenModule,
    /// The callee's parameters, its owner's among them, and the origin each of
    /// their origin binders takes from the call or its type (a member's
    /// `Self.o`). Evaluated in the module's context, which closes an associated
    /// projection the substitution makes concrete.
    evaluator: ParameterEvaluator<'d>,
    /// The callee's type binders, which a site may name only to rename: each
    /// beside the binder it is bound to, if it is bound to one.
    types: Vec<(PayloadBinder, Option<PayloadBinder>)>,
    /// The owner's origin `mut=` binders the call leaves undecided, which a
    /// substituted type defers as their origins ([`DeferredMutabilities`]).
    open_mutabilities: Vec<PayloadBinder>,
}

impl<'d> Instantiation<'d> {
    /// The binding of `owner`'s binders to its type's arguments, and of
    /// the parameters `callee` declares to `arguments`, one per binder in
    /// declaration order, which may restate the owner's first; `None` for a
    /// binder or argument this pass does not bind. `caller_scope` is the
    /// call's own ([`caller_scope`](crate::splice::caller_scope)).
    ///
    /// A binder's constraints, the declaration's `where` clauses, and its
    /// availability as a conditional member bind nothing: the checker
    /// judged them at the call, as the pin judges a clause there (a call
    /// from a generic caller without the evidence is rejected as "lacking
    /// evidence to prove correctness"), so the inlined body carries none.
    pub fn new(
        ctx: &Context,
        module: &'d KgenModule,
        callee: &GeneratorType,
        owner: Option<&OwnerInstance>,
        arguments: &Arguments<'_>,
        caller_scope: &[ParamIdentity],
    ) -> Option<Self> {
        // An argument that is the binder's own reference, where the binder
        // is in scope in the caller, names the caller's binder: the caller
        // is a member of the callee's struct, at its own parameters or at
        // another instance keeping one of them (`SIMD[DType.bool, length]`
        // in a `SIMD` member). The binding is the identity, as upstream's
        // substitution of a declaration's parameters by references to
        // themselves is, so the body keeps naming it.
        let identity = |param: &DeclaredParam<'_>, argument: &PayloadTyArg| {
            let (owner, slot) = param.id();
            param.leaves_open(ctx, argument)
                && caller_scope
                    .iter()
                    .any(|(scope, held)| (scope.as_str(), *held) == (owner, slot))
        };
        let declared = DeclaredParams::new(ctx, callee);
        let params: Vec<_> = declared.arguments_params().collect();
        let owner_params = owner.map(|owner| DeclaredParams::new(ctx, &owner.generator));
        let covered = owner_params.as_ref().map_or(0, |owner| {
            restated_owner_binders(&owner.arguments_params().collect::<Vec<_>>(), &params)
        });
        let own = &params[covered..];
        let binding = arguments.binding(&declared);
        let own_arguments = if binding.len() == params.len() {
            &binding[covered..]
        } else if binding.len() == own.len() {
            binding.as_slice()
        } else {
            return None;
        };
        let mut evaluator = ParameterEvaluator::new();
        evaluator.set_evaluation_context(Some(module));
        let mut instantiation = Self {
            module,
            evaluator,
            types: Vec::new(),
            open_mutabilities: Vec::new(),
        };
        if let (Some(owner), Some(declared)) = (owner, &owner_params) {
            instantiation.bind_owner(ctx, declared, &owner.arguments, &identity)?;
        }
        for (param, argument) in own.iter().zip(own_arguments) {
            if !identity(param, argument) {
                instantiation.bind(ctx, param, argument)?;
            }
        }
        for (param, argument) in arguments.mutabilities(ctx, &declared) {
            instantiation.bind(ctx, param, argument);
        }
        for (id, origin) in arguments.origins(&declared) {
            instantiation.evaluator.set_origin_binding(id, origin);
        }
        Some(instantiation)
    }

    /// Bind the parameter `param` to `argument`, a value parameter of function
    /// type to the function symbol the call carries; `None` for a parameter
    /// or argument this pass does not bind: a value only the elaborator
    /// folds (a deferred or marker value), a callable binder left open
    /// over the caller's, or an owner pack over a computed list.
    pub fn bind(
        &mut self,
        ctx: &Context,
        param: &DeclaredParam<'_>,
        argument: &PayloadTyArg,
    ) -> Option<Bound> {
        let (owner, slot) = param.id();
        let binder = PayloadBinder {
            owner: owner.to_string(),
            slot,
            name: param.pog.name.clone(),
        };
        match (param.decl, argument) {
            // A pack binds as the elaborator binds it: its element list as a
            // value, one over the caller's binders included, which a spread of
            // it expands; a caller's own pack it forwards (`f[*Us]()`) binds as
            // that pack.
            (DeclExtra::Type { .. }, argument) if param.is_variadic() => {
                let (list, forwarded) = match argument {
                    PayloadTyArg::Val(list) => {
                        (type_list(ctx, &known_types(ctx, *list, None)?), None)
                    }
                    PayloadTyArg::Ty(pack) => (spread_list(ctx, *pack)?, named_binder(ctx, *pack)),
                    PayloadTyArg::Origin { .. } => return None,
                };
                self.evaluator.set_decl_binding(owner, slot, list);
                self.types.push((binder, forwarded));
                Some(Bound::Type)
            }
            // A parameter expression naming the binder (a thunk applied to it)
            // reads its type as a shape, closed or not.
            (DeclExtra::Type { .. }, PayloadTyArg::Ty(ty)) => {
                self.evaluator.set_type_binding(ctx, (owner, slot), *ty);
                self.types.push((binder, named_binder(ctx, *ty)));
                Some(Bound::Type)
            }
            (DeclExtra::Value { .. }, PayloadTyArg::Val(key))
                if !matches!(param.pog.default, PogDefault::Callable(_)) =>
            {
                if !binds_functions(ctx, param) {
                    if param.leaves_open(ctx, argument) || holds_place(ctx, *key) {
                        return None;
                    }
                    self.evaluator.set_decl_binding(owner, slot, *key);
                    return Some(Bound::Value);
                }
                // A function symbol the call carries as a parameter attribute
                // binds the binder directly, as upstream substitutes the
                // parameter value. The function is typed at the binder's type
                // under the binders bound before it (`def(var Int) -> Int` for
                // `def(var T.Element) -> R`).
                let symbol = key.value(ctx).filter(|value| {
                    !param.is_variadic() && matches!(value, PayloadValue::FuncSymbol { .. })
                })?;
                let ty = self.ty(ctx, param.input).ok()?;
                let value = constant_as(ctx, symbol, ty).ok()?;
                self.evaluator.set_decl_binding(owner, slot, value);
                Some(Bound::Callable)
            }
            _ => None,
        }
    }

    /// Bind the origin the callee's positional collector declares to the one
    /// the call's collector has, `parameters` holding each entry type of the
    /// callee's body beside the type of the operand the call passes there.
    pub fn bind_collector(&mut self, ctx: &Context, parameters: &[(TypeHandle, TypeHandle)]) {
        let origin = (parameters.iter())
            .find_map(|(entry, operand)| collector_origin(ctx, *entry, *operand));
        if let Some(origin) = origin {
            let id = OriginParamId::pack_binder().0;
            self.evaluator.set_origin_binding(id, origin);
        }
    }

    /// What `callee` gives back at the binding, as upstream's instance
    /// generator binds its function type; `None` when the type of a regular
    /// parameter, of the result, or of the error still names a bound binder.
    pub fn results(&self, ctx: &Context, callee: &Callee) -> Option<CalleeResults> {
        let results = CalleeResults::of(ctx, callee.signature)?;
        for input in callee
            .operands
            .parameters
            .iter()
            .chain(&callee.operands.result)
        {
            self.ty(ctx, input.ty).ok()?;
        }
        Some(CalleeResults {
            returned: self.ty(ctx, results.returned).ok()?,
            error: results.error.map(|ty| self.ty(ctx, ty)).transpose().ok()?,
            ..results
        })
    }

    /// Bind each parameter of the callee's owner, `declared`, to its argument
    /// in the owner's application to `arguments`, but where `identity` says it
    /// is the caller's own; `None` as [`Self::bind`].
    fn bind_owner(
        &mut self,
        ctx: &Context,
        declared: &DeclaredParams<'_>,
        arguments: &[PayloadTyArg],
        identity: &dyn Fn(&DeclaredParam<'_>, &PayloadTyArg) -> bool,
    ) -> Option<()> {
        let params: Vec<_> = declared.arguments_params().collect();
        let view = declared.view(arguments);
        let bound = owner_arguments(ctx, &params, &view)?;
        for (id, origin) in declared.origins(arguments) {
            self.evaluator.set_origin_binding(id, origin);
        }
        // Each origin `mut=` binder takes the instance's argument, else
        // the mutability the instance's governed origin decides alone;
        // one neither decides is deferred wherever a type reads it, as
        // its origin is.
        for (param, argument) in declared.aligned(arguments) {
            if !param.is_mutability {
                continue;
            }
            let decided = if param.leaves_open(ctx, argument) {
                governed_origin(ctx, declared, param, arguments)
                    .and_then(|origin| static_mutability(ctx, origin))
                    .map(|mutable| PayloadTyArg::Val(bool_constant(ctx, BoolDomain::Bool, mutable)))
            } else {
                Some(argument.clone())
            };
            if let Some(argument) = decided {
                self.bind(ctx, param, &argument);
            } else {
                let (owner, slot) = param.id();
                self.open_mutabilities.push(PayloadBinder {
                    owner: owner.to_string(),
                    slot,
                    name: param.pog.name.clone(),
                });
            }
        }
        for (param, argument) in params.iter().zip(&bound) {
            if identity(param, argument) {
                continue;
            }
            if matches!(self.bind(ctx, param, argument)?, Bound::Callable) {
                return None;
            }
        }
        Some(())
    }

    /// Whether `binder` is one of the callee's type binders.
    fn binds_type(&self, binder: &PayloadBinder) -> bool {
        self.types
            .iter()
            .any(|(bound, _)| same_binder(bound, binder))
    }
}

/// A call's binding: a contract's own declarations stay its callee's.
impl Replacement for Instantiation<'_> {
    /// A value's type is settled before it is instantiated.
    fn value_ty(&self, ctx: &Context, ty: TypeHandle) -> Result<TypeHandle, ParamError> {
        self.ty(ctx, Replacing::new(ctx, &SettledCasts).ty(ty)?)
    }

    /// `ty` with every bound binder replaced by its argument, each
    /// origin binder by its origin; an error when a bound
    /// binder survives the substitution (a pack queried under a loop
    /// binder, which only the elaborator's unrolling closes).
    fn ty(&self, ctx: &Context, ty: TypeHandle) -> Result<TypeHandle, ParamError> {
        let mut ty = self.evaluator.rebound_type(ctx, ty)?;
        if !self.open_mutabilities.is_empty() {
            ty = Replacing::new(ctx, &DeferredMutabilities(self)).ty(ty)?;
        }
        let named = parameter_references(ctx, &PayloadTyArg::Ty(ty))?;
        if let Some(binder) = named.iter().find(|binder| self.binds_type(binder)) {
            return Err(ParamError::Unsupported(format!(
                "`{}` still names the bound binder `{}`",
                spelled(ctx, ty),
                binder.name
            )));
        }
        Ok(ty)
    }

    fn param(&self, ctx: &Context, key: ParamKey) -> Result<ParamKey, ParamError> {
        self.evaluator.rebound_param(ctx, key)
    }

    /// A compile-time application over a bound type pack (`Tuple.reverse`'s
    /// reversed element list) is applied to the bound list, which the
    /// elaborator evaluates in the caller's instance.
    fn value(&self, ctx: &Context, value: &PayloadValue) -> Result<PayloadValue, ParamError> {
        self.evaluator.rebound_value(ctx, value)
    }

    /// An index into a bound pack's alternatives closes only through the
    /// elaborator's pack logic, so one left open keeps the call.
    fn variant_index(&self, ctx: &Context, index: ParamKey) -> Result<ParamKey, ParamError> {
        let index = self.param(ctx, index)?;
        let open = index
            .dyn_cast::<ParamListIndexOfAttr>(ctx)
            .is_some_and(|position| {
                read_binder(ctx, position.param_list).is_none_or(|pack| self.binds_type(pack))
            });
        if open {
            return Err(ParamError::Unsupported(format!(
                "an index into the bound pack of `{}`",
                spelled_param(ctx, index)
            )));
        }
        Ok(index)
    }

    /// A constructed type binder renames to the binder it is bound to; at
    /// any other binding the construction is the bound type's own, which
    /// the construction's instantiation writes.
    fn binder(&self, _: &Context, binder: &PayloadBinder) -> Option<PayloadBinder> {
        self.types
            .iter()
            .find(|(bound, _)| same_binder(bound, binder))
            .and_then(|(_, renamed)| renamed.clone())
    }

    fn ty_arg(&self, ctx: &Context, argument: &PayloadTyArg) -> Result<PayloadTyArg, ParamError> {
        if let PayloadTyArg::Ty(ty) = argument {
            return self.ty(ctx, *ty).map(PayloadTyArg::Ty);
        }
        self.evaluator.rebound_argument(ctx, argument)
    }
}

/// The runtime type an exact literal materializes to when no context selects
/// another (`IntLiteral` is `Int`, `FloatLiteral` is `Float64`), applied
/// through struct arguments, packs, and variants.
pub fn default_literal(ctx: &Context, ty: TypeHandle) -> TypeHandle {
    Replacing::new(ctx, &DefaultLiterals).ty(ty).unwrap_or(ty)
}

/// `ty` with each symbolic cast pointer (`Pointer[m, T,
/// o.unsafe_mut_cast[m]()]`) whose `m` a substitution left a binder's read
/// settled to the pointer to `o` at that binder's mutability
/// ([`SettledCasts`]).
pub fn settle_symbolic_cast_pointers(ctx: &Context, ty: TypeHandle) -> TypeHandle {
    Replacing::new(ctx, &SettledCasts).ty(ty).unwrap_or(ty)
}

/// `ty` with each literal type below it the type it materializes to
/// ([`default_literal`]). `ty` itself stays, a literal type or not.
pub fn materialize_nested_literals(ctx: &Context, ty: TypeHandle) -> TypeHandle {
    if literal_slot(ctx, ty).is_some() {
        return ty;
    }
    default_literal(ctx, ty)
}

/// The settling of each symbolic cast pointer (`Pointer[m, T,
/// o.unsafe_mut_cast[m]()]`) whose `m` stays a binder's read to the pointer to
/// `o` at that binder's mutability.
///
/// An `m` the substitution left symbolic (an argument over the caller's own
/// binders) drops the cast, as upstream's application is the pointer to `o` at
/// `m`. A cast over a place or the receiver, which carries no binder, stays
/// nominal.
struct SettledCasts;

impl ParameterReplacer for SettledCasts {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        let Some(held) = dyn_cast::<StructType>(ctx, ty)
            .filter(|held| held.symbol == LangItem::Pointer.linked())
        else {
            return Ok(None);
        };
        let [
            PayloadTyArg::Val(_),
            PayloadTyArg::Ty(element),
            PayloadTyArg::Origin { origin, .. },
            space @ PayloadTyArg::Val(_),
        ] = held.args.as_slice()
        else {
            return Ok(None);
        };
        let Some((origin, mutability)) = settled_cast(ctx, *origin) else {
            return Ok(None);
        };
        let args = vec![
            PayloadTyArg::Val(mutability),
            PayloadTyArg::Ty(walk.ty(*element)?),
            PayloadTyArg::undeclared_origin(ctx, origin),
            space.clone(),
        ];
        Ok(Some(application(ctx, &held.symbol, args)))
    }

    /// A cast within an expression is settled where the expression is read.
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        Ok((!holds_types(walk.context(), key)).then_some(key))
    }
}

/// The unsolving of each origin `mut=` argument that reads a mutability the
/// call leaves open, whose slot then follows the origin it governs.
struct DeferredMutabilities<'i>(&'i Instantiation<'i>);

impl DeferredMutabilities<'_> {
    /// Whether `argument` reads an open mutability.
    fn reads_open(&self, ctx: &Context, argument: &PayloadTyArg) -> Result<bool, ParamError> {
        let PayloadTyArg::Val(key) = argument else {
            return Ok(false);
        };
        Ok(key.value(ctx).is_none()
            && parameter_references(ctx, argument)?.iter().any(|named| {
                self.0
                    .open_mutabilities
                    .iter()
                    .any(|open| same_binder(open, named))
            }))
    }
}

impl ParameterReplacer for DeferredMutabilities<'_> {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        let Some(held) = dyn_cast::<StructType>(ctx, ty) else {
            return Ok(None);
        };
        let mut args = held
            .args
            .iter()
            .map(|argument| walk.ty_arg(argument))
            .collect::<Result<Vec<_>, _>>()?;
        let generator = (held.symbol != LangItem::Pointer.linked())
            .then(|| self.0.module.lookup_struct(&held.symbol)?.generator(ctx))
            .flatten();
        if let Some(generator) = &generator {
            let declared = DeclaredParams::new(ctx, generator);
            let pairs = declared.aligned(&args);
            let whole = pairs.len() == args.len();
            let mut deferred = Vec::new();
            for (param, argument) in pairs {
                let open = whole && param.is_mutability && self.reads_open(ctx, argument)?;
                deferred.push(open.then(|| param.unsolved(ctx)));
            }
            for (argument, unsolved) in args.iter_mut().zip(deferred) {
                if let Some(unsolved) = unsolved {
                    *argument = unsolved;
                }
            }
            declared.type_origins(ctx, &mut args);
        }
        Ok(Some(if args == held.args {
            ty
        } else {
            application(ctx, &held.symbol, args)
        }))
    }

    /// A read within an expression is the expression's own.
    fn try_replace_param(&self, _: &mut Replacing<'_, Self>, key: ParamKey) -> Replaced<ParamKey> {
        Ok(Some(key))
    }
}

/// Whether `key` is a constant, a type, an open list of types, or a selection
/// among listed ones, whose types are read as a type argument's are.
fn holds_types(ctx: &Context, key: ParamKey) -> bool {
    key.value(ctx).is_some()
        || key.isa::<TypeParamAttr>(ctx)
        || key.isa::<ParamListTabulateAttr>(ctx)
        || listed(ctx, key).is_some()
        || selection(ctx, key).is_some()
}

/// The binder the type `ty` is, if it is one.
fn named_binder(ctx: &Context, ty: TypeHandle) -> Option<PayloadBinder> {
    match dyn_cast::<ParamType>(ctx, ty).as_deref() {
        Some(ParamType(ParamTypeBody::Binder { binder, .. })) => Some(binder.clone()),
        _ => None,
    }
}

/// The origin and the mutability a pointer over the symbolic cast `origin` of
/// a binder's projection is settled to.
fn settled_cast(ctx: &Context, origin: OriginKey) -> Option<(OriginKey, ParamKey)> {
    let OriginPayload::MutCast { operand, ty } = origin.get(ctx) else {
        return None;
    };
    let OriginMutSlot::Expr(read) = dyn_cast::<OriginType>(ctx, *ty)?.0.clone() else {
        return None;
    };
    if !is_binder_projection(ctx, *operand) {
        return None;
    }
    let mutability = reference_mutability(ctx, read)?;
    let (origin, mutability) = pointer_parts(ctx, *operand, mutability)?;
    Some((
        origin,
        match mutability {
            OriginMutSlot::Known(mutable) => bool_constant(ctx, BoolDomain::Bool, mutable),
            OriginMutSlot::Expr(read) => read,
        },
    ))
}

/// Whether two references name one parameter, whatever spells it.
fn same_binder(left: &PayloadBinder, right: &PayloadBinder) -> bool {
    (left.slot, &left.owner) == (right.slot, &right.owner)
}

/// `arguments`, an application's of a struct whose type and value parameters
/// are `params`, one per parameter: a struct keyed on its lone pack and
/// applied element by element (`Tuple[Int, String]`) binds the pack to the
/// element list, as the elaborator binds it, its literal-typed elements
/// materialized; `None` when the arguments do not cover the parameters.
fn owner_arguments(
    ctx: &Context,
    params: &[&DeclaredParam<'_>],
    arguments: &[PayloadTyArg],
) -> Option<Vec<PayloadTyArg>> {
    let Some(mut declared) = lone_pack_arguments(ctx, params, arguments) else {
        return (arguments.len() == params.len()).then(|| arguments.to_vec());
    };
    if let Some(first) = declared.first_mut()
        && let PayloadTyArg::Val(list) = first
        && let Some(elements) = known_types(ctx, *list, None)
    {
        let materialized: Vec<_> = elements
            .into_iter()
            .map(|element| default_literal(ctx, element))
            .collect();
        *first = PayloadTyArg::Val(type_list(ctx, &materialized));
    }
    // The pack's visible parameter is declared over the list it holds, which
    // the struct's own parameter names, so its value is typed by itself.
    for (param, argument) in params.iter().zip(&mut declared) {
        if param.is_visible_type_pack(ctx)
            && let PayloadTyArg::Val(key) = argument
            && let Some(value) = key.value(ctx)
        {
            *key = constant_of(ctx, value.clone()).ok()?;
        }
    }
    Some(declared)
}

/// The origin `operand`, the type a call passes a parameter of type `entry`,
/// holds where `entry` holds its collector's own; `None` for a parameter that
/// is no positional collector.
fn collector_origin(ctx: &Context, entry: TypeHandle, operand: TypeHandle) -> Option<OriginKey> {
    let applied = |ty| dyn_cast::<StructType>(ctx, peeled(ctx, entry_value(ctx, ty)));
    let (entry, operand) = (applied(entry)?, applied(operand)?);
    let own = OriginPayload::Binder(OriginParamId::pack_binder().0);
    entry
        .args
        .iter()
        .zip(&operand.args)
        .find_map(|pair| match pair {
            (PayloadTyArg::Origin { origin: held, .. }, PayloadTyArg::Origin { origin, .. })
                if *held.get(ctx) == own =>
            {
                Some(*origin)
            }
            _ => None,
        })
}

/// The origin argument `arguments` gives the origin parameter among
/// `declared` whose mutability `mutability` is: the first naming it that is
/// no raw `_mlir_origin` binder, which only holds what its sibling decides.
fn governed_origin(
    ctx: &Context,
    declared: &DeclaredParams<'_>,
    mutability: &DeclaredParam<'_>,
    arguments: &[PayloadTyArg],
) -> Option<OriginKey> {
    let governed = declared.params().iter().find_map(|param| {
        let DeclExtra::Origin { origin, .. } = param.decl else {
            return None;
        };
        let OriginMutSlot::Expr(read) = dyn_cast::<OriginType>(ctx, param.input)?.0 else {
            return None;
        };
        let governs = read_binder(ctx, read).is_some_and(|binder| mutability.is(binder));
        (governs && declared.raw_origin_source(param).is_none()).then_some(*origin)
    })?;
    declared
        .origins(arguments)
        .find_map(|(id, origin)| (id == governed).then_some(origin))
}

/// How many of `params` restate the owner's parameters `owner`: all of them,
/// or none.
fn restated_owner_binders(owner: &[&DeclaredParam<'_>], params: &[&DeclaredParam<'_>]) -> usize {
    let restated = params.len() >= owner.len()
        && owner
            .iter()
            .zip(params)
            .all(|(owner, param)| owner.id() == param.id());
    if restated { owner.len() } else { 0 }
}

/// Whether the values the value parameter `param` binds are functions: its
/// own, or a pack's elements.
fn binds_functions(ctx: &Context, param: &DeclaredParam<'_>) -> bool {
    let element = param
        .is_variadic()
        .then(|| {
            dyn_cast::<ParamListType>(ctx, param.input)
                .map(|list| list.0)
                .or_else(|| {
                    let list = dyn_cast::<StructType>(ctx, param.input)?;
                    match list.args.first() {
                        Some(PayloadTyArg::Ty(element))
                            if list.symbol == LangItem::ParameterList.linked() =>
                        {
                            Some(*element)
                        }
                        _ => None,
                    }
                })
        })
        .flatten();
    is_function(ctx, element.unwrap_or(param.input))
}

/// The type `callee` declares it returns, one passed in memory included.
fn declared_result(ctx: &Context, callee: &Callee) -> Option<TypeHandle> {
    callee.operands.result.map_or_else(
        || Some(CalleeResults::of(ctx, callee.signature)?.returned),
        |result| Some(result.ty),
    )
}

/// The replacement [`default_literal`] is.
struct DefaultLiterals;

impl ParameterReplacer for DefaultLiterals {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        let materialized = match literal_slot(ctx, ty) {
            Some((LiteralKind::Int, _)) => named_types::int(ctx),
            Some((LiteralKind::Float, _)) => named_types::float64(ctx),
            _ => {
                let holds_values = dyn_cast::<StructType>(ctx, ty).is_some()
                    || isa::<RuntimePackType>(ctx, ty)
                    || isa::<VariadicPackType>(ctx, ty)
                    || isa::<kgen::StructType>(ctx, ty)
                    || isa::<VariantType>(ctx, ty);
                return Ok((!holds_values).then_some(ty));
            }
        };
        Ok(Some(materialized))
    }

    fn try_replace_param(&self, _: &mut Replacing<'_, Self>, key: ParamKey) -> Replaced<ParamKey> {
        Ok(Some(key))
    }
}
