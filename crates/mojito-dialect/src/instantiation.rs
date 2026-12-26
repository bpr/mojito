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

use std::borrow::Cow;

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use mojito_ast::lang_items::LangItem;
use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::Declarations;
use mojito_types::ct::CtValue;
use mojito_types::origin::Origin;
use mojito_types::param_expr::domain::BoolDomain;
use mojito_types::param_expr::{MetaTy, ParamContext, ParamError, ParamExpr};
use mojito_types::types::{
    ParamDecl, Ty, TyArg, TyKind, TyRewrite, default_literal, nominal_parts, pack_spread,
    rewrite_ty, struct_template,
};

use crate::attr_type_replacer::Replacement;
use crate::call_bindings::passes_receiver;
use crate::kgen::declared_params::DeclaredParams;
use crate::kgen::module::KgenModule;
use crate::kgen::param::boolean::{bool_constant, read_binder};
use crate::kgen::param::conversion::constant_as;
use crate::kgen::param::domain::spelled;
use crate::kgen::param::list::type_list;
use crate::kgen::param::value::{PayloadValue, import_value};
use crate::kgen::param::{
    ParamKey, ParamPayload, PayloadBinder, PayloadNode, import_key, spelled_param,
};
use crate::kgen::parameter_evaluator::{ParameterEvaluator, parameter_references};
use crate::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use crate::kgen::types::{ParamType, ParamTypeBody};
use crate::lit::application::application;
use crate::lit::origin::{
    OriginKey, OriginPayload, import_origin, is_binder_projection, pointer_parts,
    reference_mutability,
};
use crate::lit::types::{OriginMutSlot, OriginType, StructType};
use crate::slots::returns_out_self;
use crate::splice::caller_scope;
use crate::types::{ExportContext, PayloadTyArg, dyn_cast, export_type, import_type};

/// What a call binds its callee's owner's compile-time parameters to.
pub enum Owner<'c> {
    /// Nothing: the owner has none, or the call's type is `Self` in a body
    /// of its own member, whose binders are the callee's too.
    Unbound,
    Applied(OwnerInstance<'c>),
}

/// The parametric struct a callee is a member of, at the type a call
/// instantiates it.
pub struct OwnerInstance<'c> {
    /// The call's receiver or result type, an application of `template`.
    pub ty: Ty,
    pub decls: Cow<'c, [ParamDecl]>,
    /// The struct's whole declared list, which `ty`'s arguments follow.
    pub declared: &'c [ParamDecl],
}

/// A call's compile-time arguments, as the call's instantiated arguments
/// carry them.
pub struct Arguments<'a> {
    pub compile_time: &'a [TyArg],
}

impl Arguments<'_> {
    /// The arguments that bind a binder of `decls`, the callee's whole
    /// declared list, each with its function: the call holds one for every
    /// declared parameter, and its origin binders bind nothing an inlined
    /// body reads, their origins erased; their `mut=` binders bind apart
    /// ([`Self::mutabilities`]).
    pub fn binding(&self, decls: &[ParamDecl]) -> Vec<&TyArg> {
        let whole = self.compile_time.len() == decls.len();
        self.compile_time
            .iter()
            .enumerate()
            .filter(
                |(index, argument)| match decls.get(*index).filter(|_| whole) {
                    Some(decl) => decl.is_argument_binder(decls),
                    None => !matches!(argument, TyArg::Origin(..)),
                },
            )
            .map(|(_, argument)| argument)
            .collect()
    }

    /// The value each origin `mut=` binder of `decls`, the callee's whole
    /// declared list, takes, where the call decides it: a body's types
    /// read it beside the origin.
    pub fn mutabilities<'a>(
        &'a self,
        decls: &'a [ParamDecl],
    ) -> impl Iterator<Item = (&'a ParamDecl, &'a TyArg)> + 'a {
        (self.compile_time.len() == decls.len())
            .then(|| {
                decls
                    .iter()
                    .zip(self.compile_time.iter())
                    .filter(move |(decl, argument)| {
                        decl.is_origin_mutability_binder(decls) && !argument.leaves_open(decl)
                    })
            })
            .into_iter()
            .flatten()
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

/// What a call passing `arguments` binds of the callee so declared, whose
/// owner it applies at `owner`.
///
/// [`Binding::Nothing`] when there is no applied owner, the callee
/// declares no argument binder, and the call decides no `mut=` binder and
/// passes no argument binding one.
pub fn binding_of(
    declaration: &FunctionDeclaration,
    owner: Option<&OwnerInstance<'_>>,
    arguments: &Arguments<'_>,
) -> Binding {
    if owner.is_some()
        || declaration.argument_binders().next().is_some()
        || arguments
            .mutabilities(&declaration.param_decls)
            .next()
            .is_some()
    {
        Binding::Parameters
    } else if arguments.binding(&declaration.param_decls).is_empty() {
        Binding::Nothing
    } else {
        Binding::Kept
    }
}

/// The type a call of `name` binds its callee's owner at, beside the
/// owner's template when the callee takes no receiver; `None` when the
/// call keeps for want of the type.
///
/// The type is the call's `spelled` receiver when it spells one (the
/// `_REMOVED_ARG` clone of a method that removed its receiver, as
/// upstream's `k3(q::Holder)_REMOVED_ARG()`), else the type of the
/// `receiver` operand when `full`, the callee's declaration before its
/// removed arguments went, passes one, else the initialized value's,
/// `result_ty`, for an initializer returning `out self`. `declaration` is
/// the callee's as the call names it.
pub fn call_owner<'t>(
    name: &str,
    (declaration, full): (&'t FunctionDeclaration, &FunctionDeclaration),
    spelled: Option<&'t Ty>,
    (receiver, result_ty): (Option<&'t Ty>, Option<&'t Ty>),
) -> Option<(Option<&'t Ty>, Option<&'t str>)> {
    let spelled = spelled.map(|ty| (peel_refs(ty), nominal_parts(peel_refs(ty))));
    let owner_ty = if let Some((ty, _)) = spelled {
        Some(ty)
    } else if passes_receiver(full) {
        let receiver = receiver?;
        Some(match receiver.kind() {
            TyKind::KgenPointer { element, .. } => element,
            _ => peel_refs(receiver),
        })
    } else if mojito_symbol::symbol::is_initializer_symbol(name) {
        Some(
            returns_out_self(name, declaration)
                .then_some(result_ty)
                .flatten()?,
        )
    } else {
        None
    };
    // An initializer takes no receiver: its owner is the struct its
    // `out self` result declares.
    let template = match spelled {
        Some((_, parts)) => parts.map(|(template, _)| template),
        None if !passes_receiver(full) && returns_out_self(name, declaration) => {
            nominal_parts(&declaration.ret_ty).map(|(template, _)| template)
        }
        None => None,
    };
    Some((owner_ty, template))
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
pub fn owner_instance<'d>(
    caller: &str,
    template: Option<&str>,
    receiver_slot: impl FnOnce() -> Option<Ty>,
    ty: &Ty,
    declarations: &'d Declarations,
) -> Option<Owner<'d>> {
    let receiver;
    let template = if let Some(template) = template {
        template
    } else {
        receiver = receiver_slot()?;
        nominal_parts(&receiver)?.0
    };
    let structure = declarations.structure(template)?;
    let decls = structure.argument_view();
    // An origin's `mut=` binder is no argument binder, but `Self` holds
    // it, so a body's types may read it.
    if decls.is_empty()
        && ParamDecl::mutability_binders(&structure.param_decls)
            .next()
            .is_none()
    {
        return Some(Owner::Unbound);
    }
    // Whether the caller is `template` or one of its members.
    let member_of = caller == template
        || mojito_symbol::symbol::split_method_symbol(caller)
            .is_some_and(|(owner, _)| owner == template);
    match ty.kind() {
        // `Self` in a body of the struct's own member, the struct at its
        // own parameters (`SIMD[dtype, length]` included), binds them to
        // themselves: they are the callee's too.
        _ if let Some((name, arguments)) = nominal_parts(ty)
            && name == template
            && member_of
            && *arguments == *ParamDecl::self_arguments(&structure.param_decls) =>
        {
            Some(Owner::Unbound)
        }
        _ if nominal_parts(ty).is_some_and(|(name, _)| name == template) => {
            Some(Owner::Applied(OwnerInstance {
                ty: ty.clone(),
                decls,
                declared: &structure.param_decls,
            }))
        }
        _ => None,
    }
}

/// The compile-time arguments a call through a requirement gives its
/// witness.
///
/// The requirement declares `contract` and takes `arguments`, and the
/// witness declares `decls`: each binder the call binds by position takes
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
    contract: &[ParamDecl],
    decls: &[ParamDecl],
    arguments: &[TyArg],
) -> Option<Vec<TyArg>> {
    if arguments.len() != contract.len() {
        return Some(arguments.to_vec());
    }
    let implicit = |decl: &ParamDecl| mojito_ast::ast::ref_binder_owner(decl.name()).is_some();
    let mut positional = contract
        .iter()
        .zip(arguments)
        .filter(|(decl, _)| !implicit(decl))
        .map(|(_, argument)| argument);
    decls
        .iter()
        .map(|decl| {
            if implicit(decl) {
                contract
                    .iter()
                    .position(|candidate| candidate.name() == decl.name())
                    .and_then(|index| arguments.get(index))
                    .cloned()
            } else {
                positional.next().cloned()
            }
        })
        .collect()
}

/// The referent behind any number of reference layers.
pub fn peel_refs(ty: &Ty) -> &Ty {
    let mut ty = ty;
    while let TyKind::Ref(reference) = ty.kind() {
        ty = &reference.referent;
    }
    ty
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
    /// The structs whose declarations close an associated projection the
    /// substitution made concrete.
    module: &'d KgenModule,
    /// The callee's parameters, its owner's among them, and the origin each of
    /// the owner's origin binders takes from the call's type (a member's
    /// `Self.o`).
    evaluator: ParameterEvaluator,
    /// The callee's type binders, which a site may name only to rename: each
    /// beside the binder it is bound to, if it is bound to one.
    types: Vec<(PayloadBinder, Option<PayloadBinder>)>,
    /// The owner's origin `mut=` binders the call leaves undecided, which a
    /// substituted type defers as their origins ([`DeferredMutabilities`]).
    open_mutabilities: Vec<PayloadBinder>,
}

impl<'d> Instantiation<'d> {
    /// The binding of `owner`'s binders to its type's arguments, and of
    /// `declaration`'s own to `arguments`, one per binder in declaration
    /// order, which may restate the owner's first; `None` for a binder or
    /// argument this pass does not bind.
    ///
    /// A binder's constraints, the declaration's `where` clauses, and its
    /// availability as a conditional member bind nothing: the checker
    /// judged them at the call, as the pin judges a clause there (a call
    /// from a generic caller without the evidence is rejected as "lacking
    /// evidence to prove correctness"), so the inlined body carries none.
    pub fn new(
        ctx: &Context,
        declaration: &FunctionDeclaration,
        owner: Option<&OwnerInstance<'_>>,
        arguments: &Arguments<'_>,
        (module, declarations, caller): (&'d KgenModule, &Declarations, &str),
    ) -> Option<Self> {
        let caller_scope = caller_scope(declarations, caller);
        // An argument that is the binder's own reference, where the binder
        // is in scope in the caller, names the caller's binder: the caller
        // is a member of the callee's struct, at its own parameters or at
        // another instance keeping one of them (`SIMD[DType.bool, length]`
        // in a `SIMD` member). The binding is the identity, as upstream's
        // substitution of a declaration's parameters by references to
        // themselves is, so the body keeps naming it.
        let identity = |decl: &ParamDecl, argument: &TyArg| {
            argument.leaves_open(decl) && caller_scope.contains(&decl.id())
        };
        let decls = &declaration.argument_view();
        let covered = owner.map_or(0, |owner| restated_owner_binders(&owner.decls, decls));
        let own = &decls[covered..];
        let mutabilities: Vec<(ParamDecl, TyArg)> = arguments
            .mutabilities(&declaration.param_decls)
            .map(|(decl, argument)| (decl.clone(), argument.clone()))
            .collect();
        let arguments = arguments.binding(&declaration.param_decls);
        let own_arguments = if arguments.len() == decls.len() {
            &arguments[covered..]
        } else if arguments.len() == own.len() {
            arguments.as_slice()
        } else {
            return None;
        };
        let mut instantiation = Self {
            module,
            evaluator: ParameterEvaluator::new(),
            types: Vec::new(),
            open_mutabilities: Vec::new(),
        };
        if let Some(owner) = owner {
            let (_, instance) = nominal_parts(&owner.ty)?;
            let owner_arguments = ParamDecl::instance_argument_view(owner.declared, &instance);
            let owner_arguments = owner_binder_arguments(&owner.decls, &owner_arguments)?;
            for (id, origin) in ParamDecl::instance_origins(owner.declared, &instance) {
                let origin = import_origin(ctx, origin).ok()?;
                instantiation.evaluator.set_origin_binding(id.0, origin);
            }
            // Each origin `mut=` binder takes the instance's argument, else
            // the mutability the instance's governed origin decides alone;
            // one neither decides is deferred wherever a type reads it, as
            // its origin is.
            for (decl, argument) in ParamDecl::aligned_pairs(owner.declared, &instance) {
                if !decl.is_origin_mutability_binder(owner.declared) {
                    continue;
                }
                let decided = match argument {
                    argument if argument.leaves_open(decl) => {
                        governed_origin(owner.declared, decl, &instance)
                            .and_then(Origin::static_mutability)
                            .map(|mutable| TyArg::value(CtValue::Bool(mutable)))
                    }
                    argument => Some(argument.clone()),
                };
                match decided {
                    Some(argument) => {
                        instantiation.bind(ctx, decl, &argument);
                    }
                    None => instantiation
                        .open_mutabilities
                        .push(PayloadBinder::from_ref(&decl.binder())),
                }
            }
            for (decl, argument) in owner.decls.iter().zip(owner_arguments.iter()) {
                if identity(decl, argument) {
                    continue;
                }
                if matches!(instantiation.bind(ctx, decl, argument)?, Bound::Callable) {
                    return None;
                }
            }
        }
        for (decl, argument) in own.iter().zip(own_arguments) {
            if identity(decl, argument) {
                continue;
            }
            instantiation.bind(ctx, decl, argument)?;
        }
        for (decl, argument) in &mutabilities {
            instantiation.bind(ctx, decl, argument);
        }
        Some(instantiation)
    }

    /// Bind the binder `decl` to `argument`, a value binder of function
    /// type to the function symbol the call carries; `None` for a binder
    /// or argument this pass does not bind: a value only the elaborator
    /// folds (a deferred or marker value), a callable binder left open
    /// over the caller's, or an owner pack over a computed list.
    pub fn bind(&mut self, ctx: &Context, decl: &ParamDecl, argument: &TyArg) -> Option<Bound> {
        let binder = PayloadBinder::from_ref(&decl.binder());
        match (decl, argument) {
            // A parameter expression naming the binder (a thunk applied to it)
            // reads its type as a shape, closed or not.
            (
                ParamDecl::Type {
                    variadic: false, ..
                },
                TyArg::Ty(ty),
            ) => {
                let ty = import_type(ctx, ty).ok()?;
                self.evaluator
                    .set_type_binding(ctx, (&binder.owner, binder.slot), ty);
                self.types.push((binder, named_binder(ctx, ty)));
                Some(Bound::Type)
            }
            // A pack binds as the elaborator binds it: its element list as a
            // value, one over the caller's binders included, which a spread of
            // it expands; a caller's own pack it forwards (`f[*Us]()`) binds as
            // that pack.
            (ParamDecl::Type { variadic: true, .. }, argument) => {
                let (list, forwarded) = match argument {
                    argument if let Some(elements) = argument.type_list_elements() => {
                        let elements = elements
                            .iter()
                            .map(|ty| import_type(ctx, ty).ok())
                            .collect::<Option<Vec<_>>>()?;
                        (type_list(ctx, &elements), None)
                    }
                    TyArg::Ty(pack) => {
                        let TyKind::Param {
                            binder,
                            bounds,
                            trait_param,
                            ..
                        } = pack_spread(std::slice::from_ref(pack))?.kind()
                        else {
                            return None;
                        };
                        let list = ParamContext::detached().decl_ref(
                            binder.id.clone(),
                            binder.name.trim_start_matches('*'),
                            MetaTy::type_pack_of(bounds, trait_param.as_deref()),
                        );
                        let forwarded = PayloadBinder::from_ref(binder);
                        (import_key(ctx, &list).ok()?, Some(forwarded))
                    }
                    _ => return None,
                };
                self.evaluator
                    .set_decl_binding(&binder.owner, binder.slot, list);
                self.types.push((binder, forwarded));
                Some(Bound::Type)
            }
            // A function symbol the call carries as a parameter attribute
            // binds the binder directly, as upstream substitutes the
            // parameter value. The function is typed at the binder's type
            // under the binders bound before it (`def(var Int) -> Int` for
            // `def(var T.Element) -> R`).
            (
                ParamDecl::Value {
                    ty,
                    variadic: false,
                    callable_default: None,
                    ..
                },
                argument,
            ) if decl.binds_callables()
                && let Some(symbol @ CtValue::FuncSymbol(_)) = argument.as_value() =>
            {
                let ty = self.ty(ctx, import_type(ctx, ty).ok()?).ok()?;
                let value = constant_as(ctx, &import_value(ctx, symbol).ok()?, ty).ok()?;
                self.evaluator
                    .set_decl_binding(&binder.owner, binder.slot, value);
                Some(Bound::Callable)
            }
            (
                ParamDecl::Value {
                    callable_default: None,
                    ..
                },
                argument,
            ) if !decl.binds_callables() && !argument.leaves_open(decl) => {
                let value = import_key(ctx, &argument.value_expr()?).ok()?;
                self.evaluator
                    .set_decl_binding(&binder.owner, binder.slot, value);
                Some(Bound::Value)
            }
            _ => None,
        }
    }

    /// `declaration`, the callee's, with its regular parameters, result,
    /// and error type bound, as upstream's instance generator binds its
    /// function type; `None` when a type still names a bound binder.
    pub fn declaration(
        &self,
        ctx: &Context,
        declaration: &FunctionDeclaration,
    ) -> Option<FunctionDeclaration> {
        let params = ExportContext::default();
        let mut instance = declaration.clone();
        for ty in instance
            .param_types
            .iter_mut()
            .chain(std::iter::once(&mut instance.ret_ty))
            .chain(&mut instance.error_ty)
        {
            let held = import_type(ctx, ty).ok()?;
            let bound = self.ty(ctx, held).ok()?;
            if bound != held {
                *ty = export_type(ctx, &params, bound).ok()?;
            }
        }
        Some(instance)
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

    /// `ty` with every bound binder replaced by its argument, the owner's
    /// origin binders by the call type's origins; an error when a bound
    /// binder survives the substitution (a pack queried under a loop
    /// binder, which only the elaborator's unrolling closes).
    fn ty(&self, ctx: &Context, ty: TypeHandle) -> Result<TypeHandle, ParamError> {
        let mut ty = self.evaluator.rebound_type(ctx, ty)?;
        if !self.open_mutabilities.is_empty() {
            ty = Replacing::new(ctx, &DeferredMutabilities(self)).ty(ty)?;
        }
        let ty = Replacing::new(ctx, &ClosedProjections(self.module)).ty(ty)?;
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
        match &index.get(ctx).node {
            PayloadNode::PackQuery { pack, .. }
                if read_binder(ctx, *pack).is_none_or(|pack| self.binds_type(pack)) =>
            {
                Err(ParamError::Unsupported(format!(
                    "an index into the bound pack of `{}`",
                    spelled_param(ctx, index)
                )))
            }
            _ => Ok(index),
        }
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

    /// A value argument's binders are replaced, and the projections its
    /// declared type then holds closed, as [`Self::ty`] closes a type's.
    fn ty_arg(&self, ctx: &Context, argument: &PayloadTyArg) -> Result<PayloadTyArg, ParamError> {
        if let PayloadTyArg::Ty(ty) = argument {
            return self.ty(ctx, *ty).map(PayloadTyArg::Ty);
        }
        let argument = self.evaluator.rebound_argument(ctx, argument)?;
        Replacing::new(ctx, &ClosedProjections(self.module)).ty_arg(&argument)
    }
}

/// `ty`, a requirement's type spelled over the abstract `Self`, with
/// `Self` the type `replacement`: its trait's `_Self` where the
/// requirement's defaults are lifted, a receiver's type at a call.
pub fn replace_abstract_self(ty: &Ty, replacement: &Ty) -> Option<Ty> {
    rewrite_ty(ty, &mut SelfAs(replacement)).ok()
}

/// The settling of each symbolic cast pointer (`Pointer[m, T,
/// o.unsafe_mut_cast[m]()]`) whose `m` stays a binder's read to the pointer to
/// `o` at that binder's mutability.
///
/// An `m` the substitution left symbolic (an argument over the caller's own
/// binders) drops the cast, as upstream's application is the pointer to `o` at
/// `m`. A cast over a place or the receiver, which carries no binder, stays
/// nominal.
///
/// `mojito_types::types::settle_symbolic_cast_pointers` is the check's copy.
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
            PayloadTyArg::Origin { origin, kind },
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
            PayloadTyArg::Origin {
                origin,
                kind: *kind,
            },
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
///
/// `mojito_types::types::defer_mutability_reads` is the check's copy.
struct DeferredMutabilities<'i>(&'i Instantiation<'i>);

impl DeferredMutabilities<'_> {
    /// Whether `argument` reads an open mutability.
    fn reads_open(&self, ctx: &Context, argument: &PayloadTyArg) -> Result<bool, ParamError> {
        let PayloadTyArg::Val(key) = argument else {
            return Ok(false);
        };
        Ok(key.get(ctx).node.as_constant().is_none()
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
                deferred.push(open.then_some(param.input));
            }
            for (argument, input) in args.iter_mut().zip(deferred) {
                if let Some(ty) = input {
                    let node = PayloadNode::Unsolved;
                    *argument = PayloadTyArg::Val(Uniqued::new(ctx, ParamPayload { ty, node }));
                }
            }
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

/// The closing of an associated projection the substitution made concrete
/// (`T.IteratorType[o]` at `T = List[Int]`) to the type its struct declares
/// for it, inside out, as upstream's substitution resolves the alias from
/// the conformance's witness: one the struct does not declare closed keeps
/// its replaced base, for the elaborator to solve.
struct ClosedProjections<'d>(&'d KgenModule);

impl ParameterReplacer for ClosedProjections<'_> {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        let held = dyn_cast::<ParamType>(ctx, ty);
        let Some(ParamType(ParamTypeBody::Assoc { base, name, args })) = held.as_deref() else {
            return Ok(None);
        };
        let base = walk.ty(*base)?;
        let args = args
            .iter()
            .map(|argument| match argument {
                PayloadTyArg::Ty(ty) => walk.ty(*ty).map(PayloadTyArg::Ty),
                argument => Ok(argument.clone()),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let declared = dyn_cast::<StructType>(ctx, base)
            .filter(|base| base.symbol != LangItem::Simd.linked())
            .and_then(|base| {
                self.0
                    .lookup_struct(struct_template(&base.symbol))?
                    .associated_type(ctx, &base.args, name, &args)
            });
        Ok(Some(declared.unwrap_or_else(|| {
            let name = name.clone();
            ParamType::get(ctx, ParamTypeBody::Assoc { base, name, args }).into()
        })))
    }

    /// An expression is left for the elaborator but where it is a type, or a
    /// list of them.
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        Ok((!holds_types(walk.context(), key)).then_some(key))
    }
}

/// Whether `key` is a constant, a type, or an open list of types, whose types
/// are read as a type argument's are.
fn holds_types(ctx: &Context, key: ParamKey) -> bool {
    matches!(
        key.get(ctx).node,
        PayloadNode::Constant(_)
            | PayloadNode::TypeShape(_)
            | PayloadNode::ListTabulate { .. }
            | PayloadNode::Select { .. }
    )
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

/// `arguments`, an application's of a struct declaring `decls`, one per
/// binder: a struct keyed on its lone pack and applied element by element
/// (`Tuple[Int, String]`) binds the pack to the element list, as the
/// elaborator binds it, its literal-typed elements materialized; `None`
/// when the arguments do not cover the binders.
fn owner_binder_arguments<'a>(
    decls: &[ParamDecl],
    arguments: &'a [TyArg],
) -> Option<Cow<'a, [TyArg]>> {
    if let Some(mut declared) = mojito_types::types::lone_pack_arguments(decls, arguments) {
        if let Some(first) = declared.first_mut()
            && let Some(elements) = first.type_list_elements()
        {
            *first = TyArg::type_list(elements.iter().map(default_literal).collect());
        }
        return Some(Cow::Owned(declared));
    }
    let binding: Vec<TyArg> = without_origins(arguments).cloned().collect();
    (binding.len() == decls.len()).then_some(Cow::Owned(binding))
}

/// `arguments` without its origin arguments, which bind no binder: a
/// declaration's binders are its type and value parameters, and its
/// origin parameters stay symbolic in the body as in an instance of it.
fn without_origins(arguments: &[TyArg]) -> impl Iterator<Item = &TyArg> {
    arguments
        .iter()
        .filter(|argument| !matches!(argument, TyArg::Origin(..)))
}

/// The origin argument `instance` gives the origin binder whose `mut=`
/// binder `decl` is, among `declared`, the struct's whole list.
fn governed_origin<'a>(
    declared: &'a [ParamDecl],
    decl: &ParamDecl,
    instance: &'a [TyArg],
) -> Option<&'a Origin> {
    let governed = ParamDecl::governing_origin(declared, decl.id())?;
    ParamDecl::instance_origins(declared, instance)
        .find(|(id, _)| *id == governed)
        .map(|(_, origin)| origin)
}

fn restated_owner_binders(owner: &[ParamDecl], decls: &[ParamDecl]) -> usize {
    let restated = decls.len() >= owner.len()
        && owner
            .iter()
            .zip(decls)
            .all(|(owner, decl)| owner.id() == decl.id());
    if restated { owner.len() } else { 0 }
}

/// The rewrite of a requirement's abstract `Self` to another type.
struct SelfAs<'a>(&'a Ty);

impl TyRewrite for SelfAs<'_> {
    fn whole(&mut self, ty: &Ty) -> Option<Ty> {
        matches!(ty.kind(), TyKind::SelfType).then(|| self.0.clone())
    }

    fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
        Ok(expr.clone())
    }
}
