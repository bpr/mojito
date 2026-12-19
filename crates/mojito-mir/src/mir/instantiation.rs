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

use std::borrow::Cow;

use mojito_types::types::{ParamDecl, Ty, TyArg, TyKind, nominal_parts};

use super::{MirDeclarations, MirFunctionDeclaration, passes_receiver, returns_out_self};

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
