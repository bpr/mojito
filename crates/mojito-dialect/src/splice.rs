//! What the inliner's splice decides of a call by its types alone, which
//! the dialects' `inlineRegion` (`transforms::inlining_utils`) reads to
//! bind a callee's entry.
//!
//! - [`entry_bindings`]: how each entry of the callee binds an operand of the
//!   call, as MLIR's inliner maps each block argument to a call operand.
//! - [`caller_instances`]: each erased struct instance the call binds to an
//!   instance of the caller's, which the inlined body is retyped to
//!   ([`CallerInstances`]), as the pin's `LowerLIT` makes both one
//!   `!kgen.struct`.
//! - [`scoped_declaration`]: whether a callee declared in a region is in
//!   scope at the call.

use pliron::context::Context;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_types::types::struct_template;

use crate::call_bindings::ParameterBinding;
use crate::inline_cost::is_address;
use crate::kgen::declared_params::DeclaredParams;
use crate::kgen::module::{Callee, KgenModule};
use crate::kgen::param::domain::declared_struct;
use crate::kgen::param::order::same_type;
use crate::kgen::param::{ParamKey, PayloadBinder};
use crate::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use crate::kgen::pog::DeclExtra;
use crate::kgen::types::GeneratorType;
use crate::kgen::utils::mentions;
use crate::lit::application::application;
use crate::pop::memory::address_element;
use crate::type_facts::{accessible_as, erase_origins, erased_instance_of};
use crate::types::{PayloadTyArg, dyn_cast};

/// How the splice binds one entry of a callee, to an operand `T` of the
/// call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryBinding<T> {
    /// The caller's allocation for an initializer's result.
    Out,
    /// The operand itself.
    Operand(T),
    /// The address the operand holds, converted to the parameter's type.
    Converted(T),
    /// A fresh allocation of the caller's, which the owned operand is
    /// stored into.
    Stored(T),
}

/// How a call binds each entry of its callee.
///
/// The call passes `operands`, each beside its type, to a callee whose
/// entries `entry_tys` types and whose parameters it passes as `bindings`
/// says. `None` when an operand is missing or left over, or a reference
/// reaches a parameter the callee takes by value.
#[must_use]
pub fn entry_bindings<T: Copy>(
    ctx: &Context,
    bindings: &[ParameterBinding],
    entry_tys: &[TypeHandle],
    operands: &[(T, TypeHandle)],
) -> Option<Vec<EntryBinding<T>>> {
    let is_address = |ty| is_address(ctx, ty);
    let mut operands = operands.iter();
    let bound = bindings
        .iter()
        .zip(entry_tys)
        .map(|(binding, entry_ty)| {
            let entry_ty = *entry_ty;
            if *binding == ParameterBinding::Out {
                return Some(EntryBinding::Out);
            }
            let (operand, operand_ty) = *operands.next()?;
            Some(match binding {
                ParameterBinding::Value if is_address(operand_ty) && !is_address(entry_ty) => {
                    return None;
                }
                ParameterBinding::Value => accessible_as(ctx, operand_ty, entry_ty)
                    .then_some(EntryBinding::Operand(operand))?,
                _ if !is_address(operand_ty) => {
                    let storage = address_element(ctx, entry_ty)?;
                    accessible_as(ctx, operand_ty, storage)
                        .then_some(EntryBinding::Stored(operand))?
                }
                _ if same_type(ctx, operand_ty, entry_ty) => EntryBinding::Operand(operand),
                _ => EntryBinding::Converted(operand),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    (bound.len() == entry_tys.len() && operands.next().is_none()).then_some(bound)
}

/// The type a value of `ty` stores: the element of an address, else `ty`.
#[must_use]
pub fn stored_ty(ctx: &Context, ty: TypeHandle) -> TypeHandle {
    address_element(ctx, ty).unwrap_or(ty)
}

/// A compile-time parameter by its identity: the declaration that owns it,
/// and its slot there.
pub type ParamIdentity = (String, u64);

/// The function `name`, when every binder of the regions it, and each
/// declaration it is nested in, is declared in is in scope everywhere in a
/// call `caller` makes.
///
/// Such a binder is one of the caller's own scope or of a
/// `comptime for` region whose binder `loop_binders` holds, enclosing the
/// call. A body declared in a `comptime for` inlines only inside that
/// loop, whose binder the inlined body names itself.
///
/// # Errors
///
/// As [`KgenModule::callee`].
pub fn scoped_declaration<'m>(
    ctx: &Context,
    module: &'m KgenModule,
    caller: &str,
    loop_binders: &[PayloadBinder],
    name: &str,
) -> Result<Option<&'m Callee>> {
    let Some(declared) = module.callee(ctx, name)? else {
        return Ok(None);
    };
    let caller_scope = caller_scope(ctx, module, caller)?;
    let in_scope = |(owner, slot): &ParamIdentity| {
        caller_scope
            .iter()
            .any(|held| held == &(owner.clone(), *slot))
            || loop_binders
                .iter()
                .any(|binder| (&binder.owner, binder.slot) == (owner, *slot))
    };
    let mut link = Some(declared);
    while let Some(current) = link {
        if !region_binders(ctx, current).iter().all(in_scope) {
            return Ok(None);
        }
        link = match &current.declaration.enclosing {
            Some(name) => module.callee(ctx, name)?,
            None => None,
        };
    }
    Ok(Some(declared))
}

/// The binders in scope everywhere in `caller`'s body: those of the
/// regions it, and each declaration it is nested in, is declared in, and
/// of the struct each is a member of.
///
/// # Errors
///
/// As [`KgenModule::callee`].
pub fn caller_scope(
    ctx: &Context,
    module: &KgenModule,
    caller: &str,
) -> Result<Vec<ParamIdentity>> {
    let mut scope = Vec::new();
    let mut link = Some(caller);
    while let Some(current) = link {
        if let Some(structure) = mojito_symbol::symbol::split_method_symbol(current)
            .and_then(|(owner, _)| module.lookup_struct(owner)?.generator(ctx))
        {
            scope.extend(structure.decls.iter().map(identity));
        }
        let declared = module.callee(ctx, current)?;
        if let Some(callee) = declared {
            if let Some(generator) = dyn_cast::<GeneratorType>(ctx, callee.signature) {
                let params = DeclaredParams::new(ctx, &generator);
                scope.extend(params.arguments_params().map(|param| identity(param.decl)));
            }
            scope.extend(region_binders(ctx, callee));
        }
        link = declared.and_then(|callee| callee.declaration.enclosing.as_deref());
    }
    Ok(scope)
}

/// Whether two types are one, their origins aside.
pub fn same_instance(ctx: &Context, left: TypeHandle, right: TypeHandle) -> bool {
    left == right || same_type(ctx, erase_origins(ctx, left), erase_origins(ctx, right))
}

/// The erased struct instances a call binds to its caller's.
///
/// Of the `bound` pairs, each a callee's parameter or result type beside
/// the type the call passes or takes there, both as stored
/// ([`stored_ty`]), these are the erased struct instances (`S[_REMOVED_ARG]`) the call
/// binds to one instance of the caller's ([`erased_instance_of`]): an
/// erased instance bound to two of the caller's keeps its type, and so does
/// one whose callee holds, in a type among `held`, those of the callee's
/// values, another instance of its template that the caller's does not lay
/// out alike.
#[must_use]
pub fn caller_instances(
    ctx: &Context,
    bound: &[(TypeHandle, TypeHandle)],
    held: impl Fn() -> Vec<TypeHandle>,
) -> CallerInstances {
    let same = |left, right| same_instance(ctx, left, right);
    let mut instances: Vec<(TypeHandle, TypeHandle)> = bound
        .iter()
        .filter(|(erased, concrete)| {
            specializes(ctx, *erased, *concrete)
                && bound
                    .iter()
                    .all(|(other, instance)| !same(*other, *erased) || same(*instance, *concrete))
        })
        .copied()
        .collect();
    if !instances.is_empty() {
        let held = held();
        instances.retain(|(erased, concrete)| {
            let other = |ty| other_instance(ctx, ty, *erased, *concrete);
            !held.iter().any(|ty| mentions(ctx, *ty, &other))
        });
    }
    CallerInstances(instances)
}

/// The rewrite of each erased struct instance a call binds to its
/// caller's instance ([`caller_instances`]).
///
/// Wherever a type holds one, it becomes the caller's instance itself, or
/// that instance at the occurrence's own origins where those are not the
/// bound one's.
pub struct CallerInstances(Vec<(TypeHandle, TypeHandle)>);

impl CallerInstances {
    /// Whether the call binds no erased instance.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `ty` with each bound erased instance it holds the caller's.
    #[must_use]
    pub fn retyped(&self, ctx: &Context, ty: TypeHandle) -> TypeHandle {
        if self.is_empty() {
            return ty;
        }
        Replacing::new(ctx, self).ty(ty).unwrap_or(ty)
    }
}

impl ParameterReplacer for CallerInstances {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        let Some(held) = declared_struct(ctx, ty) else {
            return Ok(None);
        };
        let bound = |of: &dyn Fn(TypeHandle) -> bool| {
            let found = self.0.iter().find(|(erased, _)| of(*erased));
            found.map(|(_, concrete)| *concrete)
        };
        if let Some(concrete) = bound(&|erased| same_type(ctx, erased, ty)) {
            return Ok(Some(concrete));
        }
        Ok(bound(&|erased| same_instance(ctx, erased, ty))
            .and_then(|concrete| declared_struct(ctx, concrete))
            .filter(|concrete| concrete.args.len() == held.args.len())
            .map(|concrete| {
                let args = concrete
                    .args
                    .iter()
                    .zip(&held.args)
                    .map(|(argument, own)| match own {
                        PayloadTyArg::Origin { .. } => own.clone(),
                        _ => argument.clone(),
                    })
                    .collect();
                application(ctx, &concrete.symbol, args)
            }))
    }

    /// An expression keeps the instances it names.
    fn try_replace_param(&self, _: &mut Replacing<'_, Self>, key: ParamKey) -> Replaced<ParamKey> {
        Ok(Some(key))
    }
}

/// The identity of the parameter `decl` declares.
fn identity(decl: &DeclExtra) -> ParamIdentity {
    let (owner, slot) = decl.id();
    (owner.to_string(), slot)
}

/// The binders of the `comptime for` regions `callee` is declared in.
fn region_binders(ctx: &Context, callee: &Callee) -> Vec<ParamIdentity> {
    dyn_cast::<GeneratorType>(ctx, callee.region_binders).map_or_else(Vec::new, |regions| {
        regions.decls.iter().map(identity).collect()
    })
}

/// Whether `held` is an instance of the template of `erased` other than
/// `erased` and `concrete`, origins aside, that `concrete` does not
/// specialize ([`erased_instance_of`]).
fn other_instance(
    ctx: &Context,
    held: TypeHandle,
    erased: TypeHandle,
    concrete: TypeHandle,
) -> bool {
    same_struct_template(ctx, held, erased)
        && !same_instance(ctx, held, erased)
        && !same_instance(ctx, held, concrete)
        && !specializes(ctx, held, concrete)
}

/// [`erased_instance_of`] of two types of the callee's and the caller's.
fn specializes(ctx: &Context, erased: TypeHandle, concrete: TypeHandle) -> bool {
    same_struct_template(ctx, erased, concrete) && erased_instance_of(ctx, erased, concrete)
}

/// Whether both types are instances of one struct's template.
fn same_struct_template(ctx: &Context, left: TypeHandle, right: TypeHandle) -> bool {
    declared_struct(ctx, left)
        .zip(declared_struct(ctx, right))
        .is_some_and(|(left, right)| {
            struct_template(&left.symbol) == struct_template(&right.symbol)
        })
}
