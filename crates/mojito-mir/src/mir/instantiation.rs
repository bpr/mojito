//! What a call binds of its callee's compile-time parameters before
//! elaboration.
//!
//! Upstream's `inlineGeneratorCall` reads it off the call's parameter
//! application: the callee's own binders, which the call's
//! compile-time arguments bind ([`Arguments`]), and its struct's, which
//! the type of the receiver or constructed value binds ([`call_owner`],
//! [`owner_instance`]).
//!
//! Both inliners before elaboration read these rules, MIR's
//! `inline-parametric` and the dialects' (`transforms::inline_parametric`),
//! so the two splice the same calls. [`binding_of`] is the early answer
//! both give: a call binding nothing splices the generator itself.
//!
//! A call that binds its callee's parameters splices the generator's
//! instance, the call's parameter application substituted through it, as
//! upstream's substitution through MLIR's `AttrTypeReplacer` does.
//! [`Instantiation`] is that substitution's policy at each site, a
//! [`MutTypeVisitor`]: MIR's walk applies it to a body, and the dialects'
//! replacer (`transforms::instantiation`) to every value type and
//! attribute of a cloned generator. The binding's reads follow, each a
//! per-instruction rule both read: a selecting bound recorded before the
//! substitution ([`record_selecting_bound`]), the parameter constants it
//! closed folded and a decided `comptime if` purged
//! ([`fold_parameter_constant`], [`closed_comptime_condition`]), each
//! witness lookup it closed folded ([`fold_witness_at`]), and the bounds a
//! substituted receiver spells forgotten and a generic callee's binders
//! adopted ([`forget_spelled_bound`], [`adopt_callee_binders_of`]).

use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::BuildHasher;

use mojito_checked::checked::{CheckedResultAdapter, ComptimeSequence};
use mojito_types::ct::CtValue;
use mojito_types::origin::Origin;
use mojito_types::param_expr::{
    MetaTy, ParamBindings, ParamContext, ParamError, ParamExpr, ParamId, ParamKind, ParamRef,
};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    FieldIndex, LaneMask, ParamDecl, Ty, TyArg, TyKind, TyRewrite, VariantIndex, default_literal,
    names_binder, nominal_parts, pack_spread, replace_argument_parameters, replace_parameters,
    replace_value_parameters, rewrite_ty, rewrite_tyargs,
};

use super::splice::caller_scope;
use super::visit::{MutTypeVisitor, ParamArgSite, ParamDeclSite, TySite};
use super::{
    Const, ConstructionTypes, MirBlock, MirDeclarations, MirFunction, MirFunctionDeclaration,
    MirInstr, MirParamArg, MirRefinedBound, MirTerm, Proj, TypeConstructionError,
    dunder_method_call, instruction_regions_mut, instruction_subscript_call,
    instruction_subscript_call_mut, member_receiver_ty, operator_method, passes_receiver,
    receiver_value_ty, returns_out_self,
};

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
    /// The struct's fields, which a member read of the same spelling names
    /// rather than a binder.
    pub fields: &'c [(String, Ty)],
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
    declaration: &MirFunctionDeclaration,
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
    (declaration, full): (&'t MirFunctionDeclaration, &MirFunctionDeclaration),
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
    declarations: &'d MirDeclarations,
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
                fields: &structure.fields,
            }))
        }
        _ => None,
    }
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
    /// A value binder's argument.
    Value(ParamExpr),
    /// A callable value binder's argument: a function, which binds the
    /// binder's parameter constant.
    Callable,
}

/// A callee's compile-time parameters bound to a call's arguments, as an
/// environment of [`replace_parameters`].
pub struct Instantiation<'d> {
    context: ParamContext,
    /// What closes an associated projection the substitution made
    /// concrete.
    declarations: &'d MirDeclarations,
    bindings: ParamBindings,
    /// The origin each of the owner's origin binders takes from the call's
    /// type, keyed by the binder's id: a member's `Self.o`.
    origins: HashMap<u32, Origin>,
    /// Each owner value binder's spelling, which names the receiver's
    /// member a read of it loads, and its argument.
    members: Vec<(String, ParamExpr)>,
    /// The callee's type binders, which a site may name only to rename.
    types: Vec<ParamRef>,
    /// The owner's origin `mut=` binders the call leaves undecided, which a
    /// substituted type defers as their origins
    /// ([`mojito_types::types::defer_mutability_reads`]).
    open_mutabilities: Vec<ParamId>,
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
        declaration: &MirFunctionDeclaration,
        owner: Option<&OwnerInstance<'_>>,
        arguments: &Arguments<'_>,
        (declarations, caller): (&'d MirDeclarations, &str),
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
            bindings: ParamBindings::new(),
            origins: HashMap::new(),
            members: Vec::new(),
            types: Vec::new(),
            open_mutabilities: Vec::new(),
            context: ParamContext::detached(),
            declarations,
        };
        if let Some(owner) = owner {
            let (_, instance) = nominal_parts(&owner.ty)?;
            let owner_arguments = ParamDecl::instance_argument_view(owner.declared, &instance);
            let owner_arguments = owner_binder_arguments(&owner.decls, &owner_arguments)?;
            instantiation.origins = ParamDecl::instance_origins(owner.declared, &instance)
                .map(|(id, origin)| (id.0, origin.clone()))
                .collect();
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
                        instantiation.bind(decl, &argument);
                    }
                    None => instantiation.open_mutabilities.push(decl.id().clone()),
                }
            }
            for (decl, argument) in owner.decls.iter().zip(owner_arguments.iter()) {
                if identity(decl, argument) {
                    continue;
                }
                match instantiation.bind(decl, argument)? {
                    Bound::Value(value)
                        if !owner.fields.iter().any(|(field, _)| field == decl.name()) =>
                    {
                        instantiation.members.push((decl.name().to_string(), value));
                    }
                    Bound::Callable => return None,
                    Bound::Value(_) | Bound::Type => {}
                }
            }
        }
        for (decl, argument) in own.iter().zip(own_arguments) {
            if identity(decl, argument) {
                continue;
            }
            instantiation.bind(decl, argument)?;
        }
        for (decl, argument) in &mutabilities {
            instantiation.bind(decl, argument);
        }
        Some(instantiation)
    }

    /// Bind the binder `decl` to `argument`, a value binder of function
    /// type to the function symbol the call carries; `None` for a binder
    /// or argument this pass does not bind: a value only the elaborator
    /// folds (a deferred or marker value), a callable binder left open
    /// over the caller's, or an owner pack over a computed list.
    pub fn bind(&mut self, decl: &ParamDecl, argument: &TyArg) -> Option<Bound> {
        match (decl, argument) {
            (
                ParamDecl::Type {
                    id,
                    name,
                    variadic: false,
                    ..
                },
                TyArg::Ty(ty),
            ) => {
                // A parameter expression naming the binder (a thunk applied
                // to it) reads its type as a shape, closed or not.
                self.bindings
                    .bind(id.clone(), self.context.type_shape(ty.clone()));
                self.bindings.bind_type(id.clone(), ty.clone());
                self.types.push(ParamRef {
                    id: id.clone(),
                    name: name.as_str().into(),
                });
                Some(Bound::Type)
            }
            // A pack binds as the elaborator binds it: its element list as
            // a value, one over the caller's binders included, and as the
            // runtime pack a spread of it expands to; a
            // caller's own pack it forwards (`f[*Us]()`) binds as that pack.
            (
                ParamDecl::Type {
                    id, variadic: true, ..
                },
                argument,
            ) => {
                let (value, ty) = match argument {
                    argument if let Some(elements) = argument.type_list_elements() => (
                        self.context.type_list(elements.clone()),
                        TyKind::RuntimePack(elements).into(),
                    ),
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
                        let value = self.context.decl_ref(
                            binder.id.clone(),
                            binder.name.trim_start_matches('*'),
                            MetaTy::type_pack_of(bounds, trait_param.as_deref()),
                        );
                        (value, pack.clone())
                    }
                    _ => return None,
                };
                self.bindings.bind(id.clone(), value);
                self.bindings.bind_type(id.clone(), ty);
                self.types.push(decl.binder());
                Some(Bound::Type)
            }
            // A function symbol the call carries as a parameter attribute
            // binds the binder directly, as upstream substitutes the
            // parameter value. The function is typed at the binder's type
            // under the binders bound before it (`def(var Int) -> Int` for
            // `def(var T.Element) -> R`).
            (
                ParamDecl::Value {
                    id,
                    ty,
                    variadic: false,
                    callable_default: None,
                    ..
                },
                argument,
            ) if decl.binds_callables()
                && let Some(symbol @ CtValue::FuncSymbol(_)) = argument.as_value() =>
            {
                let value = self
                    .context
                    .constant_as(symbol.clone(), &self.instantiate(ty).ok()?)
                    .ok()?;
                self.bindings.bind(id.clone(), value);
                Some(Bound::Callable)
            }
            (
                ParamDecl::Value {
                    id,
                    callable_default: None,
                    ..
                },
                argument,
            ) if argument.is_value() && !decl.binds_callables() && !argument.leaves_open(decl) => {
                let value = self.context.intern(&argument.value_expr()?);
                self.bindings.bind(id.clone(), value.clone());
                Some(Bound::Value(value))
            }
            _ => None,
        }
    }

    /// `ty` with every bound binder replaced by its argument, the owner's
    /// origin binders by the call type's origins; an error when a bound
    /// binder survives the substitution (a pack queried under a loop
    /// binder, which only the elaborator's unrolling closes).
    pub fn instantiate(&self, ty: &Ty) -> Result<Ty, ParamError> {
        let ty = replace_parameters(&self.context, ty, &self.bindings, 0)?;
        let ty =
            mojito_types::types::defer_mutability_reads(&ty, &self.open_mutabilities, &|name| {
                self.declarations
                    .structure(name)
                    .map(|structure| structure.param_decls.as_slice())
            });
        let ty = mojito_types::types::bind_origin_params(&ty, &self.origins);
        let ty = rewrite_ty(&ty, &mut SelectedShapes)?;
        let ty = rewrite_ty(&ty, &mut ClosedProjections(self.declarations))?;
        if let Some(binder) = self.types.iter().find(|binder| names_binder(&ty, binder)) {
            return Err(ParamError::Unsupported(format!(
                "`{ty}` still names the bound binder `{}`",
                binder.name
            )));
        }
        Ok(ty)
    }

    /// Each owner value binder's spelling, which names the receiver's
    /// member a read of it loads, and its argument.
    pub fn members(&self) -> &[(String, ParamExpr)] {
        &self.members
    }

    /// `declaration`, the callee's, with its regular parameters, result,
    /// and error type bound, as upstream's instance generator binds its
    /// function type; `None` when a type still names a bound binder.
    pub fn declaration(
        &self,
        declaration: &MirFunctionDeclaration,
    ) -> Option<MirFunctionDeclaration> {
        let mut instance = declaration.clone();
        for ty in instance
            .param_types
            .iter_mut()
            .chain(std::iter::once(&mut instance.ret_ty))
            .chain(&mut instance.error_ty)
        {
            *ty = self.instantiate(ty).ok()?;
        }
        Some(instance)
    }
}

impl MutTypeVisitor for Instantiation<'_> {
    type Error = ParamError;

    fn visit_ty(&mut self, ty: &mut Ty, _: TySite) -> Result<(), ParamError> {
        *ty = self.instantiate(ty)?;
        Ok(())
    }

    /// A value argument's binders are replaced, and the projections its
    /// declared type then holds closed, as [`Instantiation::instantiate`]
    /// closes a type's.
    fn visit_ty_arg(&mut self, arg: &mut TyArg) -> Result<(), ParamError> {
        *arg = if let TyArg::Ty(ty) = arg {
            TyArg::Ty(self.instantiate(ty)?)
        } else {
            let replaced = replace_argument_parameters(&self.context, arg, &self.bindings)?;
            rewrite_tyargs(&[replaced], &mut ClosedProjections(self.declarations))?.remove(0)
        };
        Ok(())
    }

    fn visit_variant_alternatives(&mut self, alternatives: &mut Vec<Ty>) -> Result<(), ParamError> {
        for ty in alternatives {
            *ty = self.instantiate(ty)?;
        }
        Ok(())
    }

    /// An index into a bound pack's alternatives closes only through the
    /// elaborator's pack logic, so one left open keeps the call.
    fn visit_variant_index(&mut self, index: &mut VariantIndex) -> Result<(), ParamError> {
        *index = index.try_map_expr(|expr| self.context.replace(expr, &self.bindings))?;
        match index {
            VariantIndex::Expr(expr)
                if matches!(expr.kind(), ParamKind::PackQuery { pack, .. }
                if pack.as_decl_ref().is_none_or(|pack| {
                    self.types.iter().any(|bound| bound.id == pack.id)
                })) =>
            {
                Err(ParamError::Unsupported(format!(
                    "an index into the bound pack of `{expr}`"
                )))
            }
            _ => Ok(()),
        }
    }

    fn visit_field_index(&mut self, index: &mut FieldIndex) -> Result<(), ParamError> {
        *index = index.try_map_expr(|expr| self.context.replace(expr, &self.bindings))?;
        Ok(())
    }

    /// A symbolic field step's index over the bound parameters; the
    /// elaborator names the field once the base struct is closed.
    fn visit_field_step(&mut self, step: &mut Proj, _: Option<&Ty>) -> Result<(), ParamError> {
        if let Proj::FieldAt(index) = step {
            *index = self.context.replace(index, &self.bindings)?;
        }
        Ok(())
    }

    fn visit_lane_mask(&mut self, mask: &mut LaneMask) -> Result<(), ParamError> {
        *mask = mask.try_map_exprs(&mut |expr| self.context.replace(expr, &self.bindings))?;
        Ok(())
    }

    fn visit_param_arg(
        &mut self,
        arg: &mut MirParamArg,
        _: ParamArgSite,
    ) -> Result<(), ParamError> {
        if let Some(expr) = &mut arg.expr {
            *expr = self.context.replace(expr, &self.bindings)?;
        }
        Ok(())
    }

    /// A contract's own binders are bound by its callee, as the elaborator
    /// leaves them.
    fn visit_param_decls(
        &mut self,
        _: &mut [ParamDecl],
        _: ParamDeclSite,
    ) -> Result<(), ParamError> {
        Ok(())
    }

    /// A compile-time application over a bound type pack (`Tuple.reverse`'s
    /// reversed element list) is applied to the bound list, which the
    /// elaborator evaluates in the caller's instance.
    fn visit_constant(&mut self, constant: &mut Const) -> Result<(), ParamError> {
        match constant {
            Const::Param(expr) => *expr = self.context.replace(expr, &self.bindings)?,
            Const::Value(value) => {
                *value = replace_value_parameters(&self.context, value, &self.bindings)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// A constructed type binder renames to the binder it is bound to; at
    /// any other binding the construction is the bound type's own, which
    /// [`instantiated`] writes.
    fn visit_param_ref(&mut self, param: &mut ParamRef) -> Result<(), ParamError> {
        if self.types.contains(param)
            && let Some(TyKind::Param { binder, .. }) =
                self.bindings.types().get(&param.id).map(Ty::kind)
        {
            *param = binder.clone();
        }
        Ok(())
    }

    /// A `comptime for` sequence closes over the bindings as a lane mask
    /// does; its loop binder stays the body's own, which the elaborator
    /// unrolls by identity in the caller as it would in the callee.
    fn visit_sequence(&mut self, source: &mut ComptimeSequence) -> Result<(), ParamError> {
        *source = source.try_map_exprs(&mut |expr| self.context.replace(expr, &self.bindings))?;
        Ok(())
    }
}

/// An initializer witness call in an inlined body names the bound type
/// already: the walk substituted the binding, in the caller's terms, so the
/// witness's type closes as it is.
impl ConstructionTypes for Instantiation<'_> {
    type Error = TypeConstructionError;

    fn close(&self, ty: &Ty) -> Result<Ty, TypeConstructionError> {
        Ok(ty.clone())
    }
}

/// The constant a read of the parameter value `value` at `ty` is: its
/// typed constant when closed, the parameter expression otherwise.
pub fn parameter_constant(value: &ParamExpr, ty: Option<&Ty>) -> Const {
    value
        .as_constant()
        .and_then(|constant| Const::of_parameter_value(constant, ty))
        .unwrap_or_else(|| Const::Param(value.clone()))
}

/// Fold each `Const::Param` of `blocks` the substitution closed, as
/// [`fold_parameter_constant`] folds one instruction's, each `comptime if`
/// whose one condition closed first purged ([`purge_closed_comptime_arm`]).
pub fn fold_parameter_constants<S: BuildHasher>(
    block: &mut MirBlock,
    reg_types: &HashMap<u32, Ty, S>,
) {
    for instruction in &mut block.instrs {
        purge_closed_comptime_arm(instruction);
        for region in instruction_regions_mut(instruction) {
            fold_parameter_constants(region, reg_types);
        }
        fold_parameter_constant(instruction, reg_types);
    }
}

/// Fold the closed `Const::Param`s of `instruction` into values.
///
/// A constant becomes the value its register reads it as, by `reg_types`;
/// an LLVM intrinsic call's name and side-effect flag, an atomic access's
/// orderings and scope, and a `pop` op's fast-math flag become plain values.
pub fn fold_parameter_constant<S: BuildHasher>(
    instruction: &mut MirInstr,
    reg_types: &HashMap<u32, Ty, S>,
) {
    if let MirInstr::Const { dest, k } = instruction
        && let Const::Param(expr) = k
        && expr.as_constant().is_some()
    {
        *k = parameter_constant(expr, reg_types.get(&dest.0));
    }
    let constants: Vec<&mut Const> = match instruction {
        MirInstr::CallLlvmIntrinsic {
            intrinsic,
            has_side_effect,
            ..
        } => vec![intrinsic, has_side_effect],
        MirInstr::Atomic {
            ordering,
            failure_ordering,
            syncscope,
            ..
        } => std::iter::once(ordering)
            .chain(failure_ordering.as_mut())
            .chain(syncscope.as_mut())
            .collect(),
        other => other.fastmath_mut().into_iter().collect(),
    };
    for k in constants {
        fold_closed_value(k);
    }
}

/// `k` as the value it closed to, when it is a closed `Const::Param`: an
/// LLVM intrinsic call's name and side-effect flag, an atomic ordering or
/// scope, a fast-math flag.
pub fn fold_closed_value(k: &mut Const) {
    if let Const::Param(expr) = k
        && let Some(value) = expr.as_constant()
    {
        *k = Const::Value(value.clone());
    }
}

/// Close a decided `comptime if` and make its dead arm `unreachable`.
///
/// The one condition the substitution decided closes
/// ([`closed_comptime_condition`]), and the dead arm becomes one
/// `unreachable` block, as its canonicalizer leaves it: the dead arm was
/// written for other bindings, and its types need not hold at these.
pub fn purge_closed_comptime_arm(instruction: &mut MirInstr) {
    let MirInstr::ComptimeIf {
        values,
        arms,
        orelse,
        ..
    } = instruction
    else {
        return;
    };
    let Some(closed) = closed_comptime_condition(values) else {
        return;
    };
    let dead = if closed { &mut **orelse } else { &mut arms[0] };
    *dead = MirBlock {
        instrs: Vec::new(),
        term: MirTerm::Unreachable,
    };
}

/// The value of a `comptime if`'s one condition among `values`, when the
/// substitution decided it, the condition then closed to it; `None` for
/// several conditions or an open one.
pub fn closed_comptime_condition(values: &mut [Const]) -> Option<bool> {
    let [value] = values else {
        return None;
    };
    let closed = match value {
        Const::Bool(closed) => *closed,
        Const::Param(expr) => expr.as_bool()?,
        _ => return None,
    };
    *value = Const::Bool(closed);
    Some(closed)
}

/// Record on each call in `block` through a bound its receiver's type
/// parameter spells the bound itself ([`record_selecting_bound`]).
pub fn record_selecting_bounds<S: BuildHasher>(
    block: &mut MirBlock,
    reg_types: &HashMap<u32, Ty, S>,
    declarations: &MirDeclarations,
) {
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            record_selecting_bounds(region, reg_types, declarations);
        }
        record_selecting_bound(instruction, reg_types, declarations);
    }
}

/// Record on `instruction`, when it calls through a bound its receiver's
/// type parameter spells, the bound itself, as its `refined_bound`.
///
/// Upstream's call names `@Trait::method` whatever its receiver's type,
/// and substitution rewrites only the witness's type: a receiver the
/// substitution makes a pack element (`Ts[i]`), a conditional type, or any
/// other type spelling no bound still binds the requirement through the
/// bound recorded here. [`forget_spelled_bound`] drops it again where the
/// substituted receiver's own bounds bind the requirement.
pub fn record_selecting_bound<S: BuildHasher>(
    instruction: &mut MirInstr,
    reg_types: &HashMap<u32, Ty, S>,
    declarations: &MirDeclarations,
) {
    let (MirInstr::MethodCall {
        recv: receiver,
        resolved: Some(target),
        refined_bound: refined_bound @ None,
        ..
    }
    | MirInstr::BinOp {
        a: receiver,
        resolved: Some(target),
        refined_bound: refined_bound @ None,
        ..
    }) = instruction
    else {
        return;
    };
    let receiver = reg_types.get(&receiver.0);
    if declarations
        .call_requirement(target, receiver, None)
        .is_none()
    {
        return;
    }
    if let Some(TyKind::Param { bounds, .. }) =
        receiver.map(|receiver| receiver_value_ty(receiver).kind())
    {
        *refined_bound = Some(MirRefinedBound::boxed(bounds.clone()));
    }
}

/// Drop each `refined_bound` in `block` that no longer selects anything
/// ([`forget_spelled_bound`]).
pub fn forget_spelled_bounds<S: BuildHasher>(
    block: &mut MirBlock,
    reg_types: &HashMap<u32, Ty, S>,
    declarations: &MirDeclarations,
) {
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            forget_spelled_bounds(region, reg_types, declarations);
        }
        forget_spelled_bound(instruction, reg_types, declarations);
    }
}

/// Drop `instruction`'s `refined_bound` when it no longer selects anything.
///
/// That holds on a call [`fold_witnesses`] named its witness's member, and
/// where its receiver's own type parameter bounds already answer it, as
/// the check records one only where it differs from what the receiver
/// spells.
pub fn forget_spelled_bound<S: BuildHasher>(
    instruction: &mut MirInstr,
    reg_types: &HashMap<u32, Ty, S>,
    declarations: &MirDeclarations,
) {
    let (MirInstr::MethodCall {
        recv: receiver,
        resolved: Some(target),
        refined_bound: refined_bound @ Some(_),
        ..
    }
    | MirInstr::BinOp {
        a: receiver,
        resolved: Some(target),
        refined_bound: refined_bound @ Some(_),
        ..
    }) = instruction
    else {
        return;
    };
    if !mojito_symbol::symbol::is_trait_dispatch_symbol(target)
        || declarations
            .call_requirement(target, reg_types.get(&receiver.0), None)
            .is_some()
    {
        *refined_bound = None;
    }
}

/// Give each call of `block` whose callee the substitution made a generic
/// callable its callee's own compile-time parameter declarations
/// ([`adopt_callee_binders_of`]).
pub fn adopt_callee_binders<S: BuildHasher>(block: &mut MirBlock, reg_types: &HashMap<u32, Ty, S>) {
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            adopt_callee_binders(region, reg_types);
        }
        adopt_callee_binders_of(instruction, reg_types);
    }
}

/// Give a call through a substituted generic callable its callee's binders.
///
/// `instruction` is an indirect call whose callee the substitution made
/// a generic callable, or a `def[...]` bound's `__call__` whose receiver it
/// made another generic bound; it takes the callee's own compile-time
/// parameter declarations: a call through a callable binder named the contract's,
/// which the call's arguments bind by position as they bind the callee's,
/// so each argument takes the name of the callee's declaration at its
/// position, as upstream's substitution of the binder's type respells the
/// call's parameter list.
pub fn adopt_callee_binders_of<S: BuildHasher>(
    instruction: &mut MirInstr,
    reg_types: &HashMap<u32, Ty, S>,
) {
    let callee = match &*instruction {
        MirInstr::CallIndirect { callee, .. } => reg_types
            .get(&callee.0)
            .filter(|ty| matches!(ty.kind(), TyKind::GenericFunc(_))),
        MirInstr::MethodCall { .. } | MirInstr::CallParam { .. } => {
            crate::mir::bound_call_contract(instruction, reg_types)
                .zip(instruction.method_receiver())
                .and_then(|(_, recv)| reg_types.get(&recv.0))
                .map(receiver_value_ty)
                .and_then(mojito_types::types::callable_contract_ty)
        }
        _ => None,
    };
    let Some(TyKind::GenericFunc(generic)) = callee.map(Ty::kind) else {
        return;
    };
    let (MirInstr::CallIndirect {
        param_decls,
        param_arg_regs,
        ..
    }
    | MirInstr::MethodCall {
        param_decls,
        param_arg_regs,
        ..
    }
    | MirInstr::CallParam {
        param_decls,
        param_arg_regs,
        ..
    }) = instruction
    else {
        return;
    };
    if generic.argument_view().len() == ParamDecl::argument_view(param_decls).len() {
        crate::mir::witness_arguments(param_decls, &generic.decls, param_arg_regs);
        param_decls.clone_from(&generic.decls);
    }
}

/// Fold each witness lookup the substitution closed in `blocks`.
///
/// `blocks` is the body of `function`, whose own blocks are taken. A call
/// through a bound whose receiver the substitution made a struct, a `SIMD`
/// application included, is respelled to the member that struct's witness
/// table records for the call's requirement, as upstream's substitution
/// folds the witness lookup:
/// a method call takes the member's own compile-time parameter
/// declarations, which its arguments bind by position as they bound the
/// requirement's, the implicit pair of a `ref` argument by name
/// ([`witness_instantiation`]). A call whose result the checker adapts, or
/// whose result ABI or parameter count differs from the member's, keeps the
/// dispatch,
/// and so does a call on an inflated function type whose callee is a nested
/// body: its leading arguments apply the body's generator to the instance
/// it is declared in, which the elaborator names wherever the call lands.
pub fn fold_witnesses(
    block: &mut MirBlock,
    function: &MirFunction,
    declarations: &MirDeclarations,
) {
    for instruction in &mut block.instrs {
        for region in instruction_regions_mut(instruction) {
            fold_witnesses(region, function, declarations);
        }
        fold_witness_at(&mut instruction.instr, function, declarations);
    }
}

/// Fold the witness lookup the substitution closed in `instruction`.
///
/// `instruction` is one of `function`'s, folded as [`fold_witnesses`]
/// folds each, its regions left. It may change kind: a witness call
/// through a bound becomes the method call of the member, an operator its
/// dunder call, and a call on an inflated function type the call of its
/// callee.
pub fn fold_witness_at(
    instruction: &mut MirInstr,
    function: &MirFunction,
    declarations: &MirDeclarations,
) {
    if let Some(recv) = instruction.method_receiver()
        && function
            .reg_types
            .get(&recv.0)
            .and_then(mojito_symbol::symbol::inflated_callee)
            .and_then(|callee| declarations.function(&callee.symbol))
            .is_some_and(|declaration| declaration.enclosing.is_some())
    {
        return;
    }
    // An inflated function type's witness is its callee.
    if let Some(bound) = crate::mir::direct_from_inflated_bound_call(instruction, function) {
        if let MirInstr::Call {
            func,
            param_arg_regs,
            ..
        } = instruction
            && let Some(declaration) = declarations.function(&func.0)
        {
            crate::mir::witness_arguments(&bound, &declaration.param_decls, param_arg_regs);
        }
        return;
    }
    let Some(member) = witness_of(instruction, function, declarations) else {
        return;
    };
    let Some(declaration) = declarations.function(&member) else {
        return;
    };
    // A witness call folds as the call of its requirement: one the
    // fold leaves naming the requirement stays the witness call.
    let witness_call = crate::mir::witness_method_call(instruction)
        .map(|method_call| std::mem::replace(instruction, method_call));
    fold_witness(instruction, &member, declaration);
    if let Some(witness_call) = witness_call
        && matches!(instruction, MirInstr::MethodCall { resolved: Some(target), .. }
            if mojito_symbol::symbol::is_trait_dispatch_symbol(target))
    {
        *instruction = witness_call;
    }
}

/// The rewrite of a dependent type the substitution selected from a pack
/// bound over the caller's binders (`Ts[0]` at `Ts = [A, B]`) to the type
/// it selected, which is the type itself.
struct SelectedShapes;

impl TyRewrite for SelectedShapes {
    fn whole(&mut self, ty: &Ty) -> Option<Ty> {
        let TyKind::Dependent(dependent) = ty.kind() else {
            return None;
        };
        let ParamKind::TypeShape(shape) = dependent.expr().kind() else {
            return None;
        };
        rewrite_ty(shape, self).ok()
    }

    fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
        Ok(expr.clone())
    }
}

/// The rewrite of an associated projection the substitution made concrete
/// (`T.IteratorType[o]` at `T = List[Int]`) to the type its struct declares
/// for it, inside out, as upstream's substitution resolves the alias from
/// the conformance's witness: one the struct does not declare closed keeps
/// its rewritten base, for the elaborator to solve.
struct ClosedProjections<'d>(&'d MirDeclarations);

impl TyRewrite for ClosedProjections<'_> {
    fn whole(&mut self, ty: &Ty) -> Option<Ty> {
        let TyKind::Assoc { base, name, args } = ty.kind() else {
            return None;
        };
        let base = rewrite_ty(base, self).ok()?;
        let args = args
            .iter()
            .map(|arg| match arg {
                TyArg::Ty(ty) => rewrite_ty(ty, self).map(TyArg::Ty),
                arg => Ok(arg.clone()),
            })
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        Some(
            self.0
                .associated_type(&base, name, &args)
                .unwrap_or_else(|| {
                    TyKind::Assoc {
                        base,
                        name: name.clone(),
                        args,
                    }
                    .into()
                }),
        )
    }

    fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
        Ok(expr.clone())
    }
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

/// The member `instruction`'s receiver's witness table records for the
/// requirement it calls through a bound, when it calls one.
fn witness_of(
    instruction: &MirInstr,
    function: &MirFunction,
    declarations: &MirDeclarations,
) -> Option<String> {
    let requirement = match instruction {
        MirInstr::MethodCall {
            resolved: Some(target),
            ..
        }
        | MirInstr::BinOp {
            resolved: Some(target),
            ..
        } => target,
        MirInstr::CallParam { callee, .. } if !crate::mir::is_destroy_witness(callee) => {
            &callee.requirement
        }
        MirInstr::CallParam { .. } => return None,
        instruction => &instruction_subscript_call(instruction)?.target,
    };
    if !mojito_symbol::symbol::is_trait_dispatch_symbol(requirement) {
        return None;
    }
    let receiver = member_receiver_ty(function, instruction)?;
    // A `def(...)` bound spelled over the callee's binders names its
    // requirement under a signature the struct's table never spells: its
    // conformance answers it.
    declarations
        .witness(receiver, requirement)
        .or_else(|| {
            mojito_symbol::symbol::is_callable_contract_dispatch(requirement)
                .then(|| declarations.callable_witness(receiver))
                .flatten()
        })
        .map(str::to_string)
}

/// Name `member`, declared by `declaration`, the witness of the
/// requirement `instruction` calls through a bound, where the call's
/// result and compile-time arguments bind it ([`fold_witnesses`]).
fn fold_witness(instruction: &mut MirInstr, member: &str, declaration: &MirFunctionDeclaration) {
    match instruction {
        // An iteration step copies its element out of a reference
        // the member returns: one that returns the element itself
        // needs no adapter. The destination keeps the element's
        // value type either way.
        MirInstr::MethodCall {
            resolved,
            reference_result: None,
            result_adapter: result_adapter @ Some(_),
            receiver_convention,
            param_decls,
            param_arg_regs,
            instantiated_args,
            ..
        } if result_adapter
            .as_ref()
            .is_some_and(|adapter| adapter.kind == CheckedResultAdapter::CopyIteratorReference)
            && declaration.argument_view().len() == ParamDecl::argument_view(param_decls).len()
            && let Some(arguments) =
                witness_instantiation(param_decls, &declaration.param_decls, instantiated_args) =>
        {
            *resolved = Some(SymbolRef::new(member));
            *instantiated_args = arguments;
            crate::mir::witness_arguments(param_decls, &declaration.param_decls, param_arg_regs);
            param_decls.clone_from(&declaration.param_decls);
            if !declaration.returns_reference {
                *result_adapter = None;
            }
            if receiver_convention.is_none() {
                *receiver_convention = declaration.receiver_convention;
            }
        }
        MirInstr::MethodCall {
            resolved,
            reference_result,
            result_adapter: None,
            param_decls,
            param_arg_regs,
            instantiated_args,
            ..
        } if declaration.returns_reference == reference_result.is_some()
            && declaration.argument_view().len() == ParamDecl::argument_view(param_decls).len()
            && let Some(arguments) =
                witness_instantiation(param_decls, &declaration.param_decls, instantiated_args) =>
        {
            *resolved = Some(SymbolRef::new(member));
            *instantiated_args = arguments;
            crate::mir::witness_arguments(param_decls, &declaration.param_decls, param_arg_regs);
            param_decls.clone_from(&declaration.param_decls);
        }
        // An operator through a bound is its member's call once
        // the receiver is a struct, as a struct operator is.
        MirInstr::BinOp {
            op,
            dest,
            a,
            b,
            raises,
            ..
        } if declaration.argument_binders().next().is_none()
            && let Some(method) = operator_method(*op) =>
        {
            let mut call = dunder_method_call(
                *dest,
                *a,
                method,
                Some(SymbolRef::new(member)),
                raises.take(),
                vec![*b],
            );
            if let MirInstr::MethodCall {
                receiver_convention,
                ..
            }
            | MirInstr::CallParam {
                receiver_convention,
                ..
            } = &mut call
            {
                *receiver_convention = declaration.receiver_convention;
            }
            *instruction = call;
        }
        MirInstr::BinOp { resolved, .. } if declaration.argument_binders().next().is_none() => {
            *resolved = Some(SymbolRef::new(member));
        }
        instruction => {
            // The call's application keeps one argument per binder
            // of the witness it now names.
            if let Some(call) = instruction_subscript_call_mut(instruction)
                && declaration.argument_view().len()
                    == ParamDecl::argument_view(&call.param_decls).len()
                && declaration.param_decls.len() == call.instantiated_args.len()
            {
                call.target = SymbolRef::new(member);
                crate::mir::witness_arguments(
                    &call.param_decls,
                    &declaration.param_decls,
                    &mut call.param_arg_regs,
                );
                call.param_decls.clone_from(&declaration.param_decls);
            }
        }
    }
}

/// The compile-time arguments a call through a requirement declaring
/// `contract` gives the witness declaring `decls`, from the requirement's
/// `arguments`: each binder the call binds by position takes the argument
/// at its position among the requirement's, and the implicit pair of a
/// `ref` argument (`$self_is_mut`, `$self_is_origin`) takes the
/// requirement's binder of the same name, as each is solved from the same
/// operand. A witness that does not take the argument by `ref` declares no
/// pair, and its arguments leave the requirement's out. `None` when the
/// witness declares a pair the requirement does not, which the elaborator
/// solves where it resolves the dispatch. A list that does not cover
/// `contract` is kept as it is.
fn witness_instantiation(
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
