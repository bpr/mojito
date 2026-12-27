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
use pliron::r#type::TypeHandle;

use mojito_types::param_expr::{ParamError, ParamExpr, ParamId};
use mojito_types::types::{
    ParamDecl, Ty, TyArg, TyKind, TyRewrite, erase_origins, mentions, rewrite_ty, struct_template,
};

use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declarations::Declarations;

use crate::call_bindings::ParameterBinding;
use crate::kgen::param::order::same_type;
use crate::kgen::types::PointerType;
use crate::lit::types::RefType;
use crate::pop::memory::address_element;
use crate::type_facts::{accessible_as, erased_instance_of};
use crate::types::{import_type, isa};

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
    let is_address = |ty| isa::<PointerType>(ctx, ty) || isa::<RefType>(ctx, ty);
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
pub fn stored_ty(ty: &Ty) -> Ty {
    ty.kind()
        .address_parts()
        .map_or_else(|| ty.clone(), |(element, _)| element.clone())
}

/// The declaration of `name`, when every binder of the regions it, and
/// each declaration it is nested in, is declared in is in scope everywhere
/// in a call `caller` makes.
///
/// Such a binder is one of the caller's own scope or of a
/// `comptime for` region whose binder `loop_binders` holds, enclosing the
/// call. A body declared in a `comptime for` inlines only inside that
/// loop, whose binder the inlined body names itself.
pub fn scoped_declaration<'d>(
    declarations: &'d Declarations,
    caller: &str,
    loop_binders: &[ParamId],
    name: &str,
) -> Option<&'d FunctionDeclaration> {
    let declaration = declarations.function(name)?;
    let caller_scope = caller_scope(declarations, caller);
    let mut link = Some(declaration);
    while let Some(current) = link {
        if !current
            .region_binders
            .iter()
            .map(ParamDecl::id)
            .all(|id| caller_scope.contains(&id) || loop_binders.contains(id))
        {
            return None;
        }
        link = current
            .enclosing
            .as_deref()
            .and_then(|name| declarations.function(name));
    }
    Some(declaration)
}

/// The binders in scope everywhere in `caller`'s body: those of the
/// regions it, and each declaration it is nested in, is declared in, and
/// of the struct each is a member of.
pub fn caller_scope<'d>(declarations: &'d Declarations, caller: &str) -> Vec<&'d ParamId> {
    let mut scope = Vec::new();
    let mut link = Some(caller);
    while let Some(current) = link {
        if let Some(structure) = mojito_symbol::symbol::split_method_symbol(current)
            .and_then(|(owner, _)| declarations.structure(owner))
        {
            scope.extend(structure.param_decls.iter().map(ParamDecl::id));
        }
        let declaration = declarations.function(current);
        if let Some(declaration) = declaration {
            scope.extend(
                declaration
                    .argument_binders()
                    .chain(&declaration.region_binders)
                    .map(ParamDecl::id),
            );
        }
        link = declaration.and_then(|declaration| declaration.enclosing.as_deref());
    }
    scope
}

/// The erased struct instances a call binds to its caller's.
///
/// Of the `bound` pairs, each a callee's parameter or result type beside
/// the type the call passes or takes there, both as stored
/// ([`stored_ty`]), these are the erased struct instances (`S[_REMOVED_ARG]`) the call
/// binds to one instance of the caller's ([`erased_instance_of`]): an
/// erased instance bound to two of the caller's keeps its type, and so does
/// one whose callee holds another instance of its template that the
/// caller's does not lay out alike, which `held` answers of every type
/// the callee's values hold.
#[must_use]
pub fn caller_instances(
    ctx: &Context,
    bound: &[(Ty, Ty)],
    held: impl Fn(&dyn Fn(&Ty) -> bool) -> bool,
) -> CallerInstances {
    CallerInstances(
        bound
            .iter()
            .filter(|(erased, concrete)| {
                specializes(ctx, erased, concrete)
                    && bound.iter().all(|(other, instance)| {
                        erase_origins(other) != erase_origins(erased)
                            || erase_origins(instance) == erase_origins(concrete)
                    })
                    && !held(&|ty| {
                        mentions(ty, &|held| other_instance(ctx, held, erased, concrete))
                    })
            })
            .cloned()
            .collect(),
    )
}

/// The rewrite of each erased struct instance a call binds to its
/// caller's instance ([`caller_instances`]).
///
/// Wherever a type holds one, it becomes the caller's instance itself, or
/// that instance at the occurrence's own origins where those are not the
/// bound one's.
pub struct CallerInstances(Vec<(Ty, Ty)>);

impl CallerInstances {
    /// Whether the call binds no erased instance.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `ty` with each bound erased instance it holds the caller's.
    #[must_use]
    pub fn retyped(&mut self, ty: &Ty) -> Ty {
        rewrite_ty(ty, self).unwrap_or_else(|_| ty.clone())
    }
}

impl TyRewrite for CallerInstances {
    fn whole(&mut self, ty: &Ty) -> Option<Ty> {
        let (_, origins) = ty.kind().as_non_simd_struct()?;
        if let Some((_, concrete)) = self.0.iter().find(|(erased, _)| erased == ty) {
            return Some(concrete.clone());
        }
        let erased = erase_origins(ty);
        let (_, concrete) = self
            .0
            .iter()
            .find(|(bound, _)| erase_origins(bound) == erased)?;
        let (name, arguments) = concrete
            .kind()
            .as_non_simd_struct()
            .filter(|(_, arguments)| arguments.len() == origins.len())?;
        let arguments = arguments
            .iter()
            .zip(origins)
            .map(|(argument, own)| match own {
                TyArg::Origin(..) => own.clone(),
                _ => argument.clone(),
            })
            .collect();
        Some(concrete.reusing(TyKind::Struct(name.clone(), arguments)))
    }

    fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
        Ok(expr.clone())
    }

    fn visits_closed(&self) -> bool {
        true
    }
}

/// Whether `held` is an instance of the template of `erased` other than
/// `erased` and `concrete`, origins aside, that `concrete` does not
/// specialize ([`erased_instance_of`]).
fn other_instance(ctx: &Context, held: &Ty, erased: &Ty, concrete: &Ty) -> bool {
    let held_origins = erase_origins(held);
    template(held).is_some()
        && template(held) == template(erased)
        && held_origins != erase_origins(erased)
        && held_origins != erase_origins(concrete)
        && !specializes(ctx, held, concrete)
}

/// [`erased_instance_of`] of two types of the callee's and the caller's.
fn specializes(ctx: &Context, erased: &Ty, concrete: &Ty) -> bool {
    template(erased) == template(concrete)
        && import_type(ctx, erased)
            .and_then(|erased| Ok((erased, import_type(ctx, concrete)?)))
            .is_ok_and(|(erased, concrete)| erased_instance_of(ctx, erased, concrete))
}

/// The template of the struct `ty` is an instance of.
fn template(ty: &Ty) -> Option<&str> {
    let (name, _) = ty.kind().as_non_simd_struct()?;
    Some(struct_template(name.as_str()))
}
