//! The rules of a function's parameters that both MIR and the dialects
//! read.
//!
//! MIR's unused-parameter pass and the dialects' `remove-unused-params`
//! read whether a function has parameters to remove ([`has_parameters`]),
//! which a recursive call forwards as themselves
//! ([`RecursiveCall::forwarded_parameters`]), which a method's struct
//! declares ([`method_owner_params`]), and whether a pointer cast is a
//! view ([`is_view_cast`]); and, for the runtime arguments upstream's
//! `RemoveUnusedParams` removes first, which a function may lose
//! ([`argument_candidates`]), its declaration without them
//! ([`declaration_without_arguments`]), and the operands a call of it
//! drops ([`removed_call_operands`]).

use crate::value::{MirParamArg, Reg};
use mojito_ast::call::LayoutSlot;
use mojito_checked::declaration::FunctionDeclaration;
use mojito_checked::declaration::SlotParameter;
use mojito_checked::declarations::Declarations;
use mojito_checked::declarations::Signature;
use mojito_hir::hir::VarId;
use mojito_types::origin::Origin;
use mojito_types::param_expr::{ParamId, ParamKind};
use mojito_types::types::{ParamDecl, Ty, TyArg, TyKind, mentions};
use std::collections::BTreeSet;

/// The parameters a body's census found unread, and the member
/// callees, called or run by a drop, copy, or move, whose removals the walk
/// relied on.
#[derive(Debug, Default)]
pub struct UnreadParameters {
    pub params: Vec<ParamId>,
    pub member_callees: BTreeSet<String>,
}

/// The runtime operands of one call, with the position of the positional
/// collector it passes.
pub struct CallOperands<'c, T> {
    pub args: &'c mut Vec<T>,
    pub spread: &'c mut Option<usize>,
}

impl<T> CallOperands<'_, T> {
    /// Remove the operands at the `positional` indexes, the collector's
    /// position following its operand, or leaving with it; gives the
    /// operands removed.
    pub fn remove(&mut self, positional: &BTreeSet<usize>) -> Vec<T> {
        *self.spread = self.spread.and_then(|spread| {
            (!positional.contains(&spread)).then(|| spread - positional.range(..spread).count())
        });
        positional
            .iter()
            .rev()
            .map(|&index| self.args.remove(index))
            .collect()
    }
}

/// The removals of a body the function being analyzed names, by its name:
/// `None` when its analysis is not at hand.
pub type Removals<'a> = dyn Fn(&str) -> Option<&'a [ParamId]> + 'a;

/// A body's unread compile-time parameters once its calls pass none for
/// their callees' removed parameters, beside the callees that relied on.
///
/// The callees are sorted, each with the removals relied on: upstream's
/// `RemoveUnusedParams` reads a generator so once its walk callees first
/// has rewritten each call.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ForwardedParameters {
    pub unread: Vec<ParamId>,
    pub discounted: Vec<(String, Vec<ParamId>)>,
}

/// A call of a function by itself: a direct call, a resolved method call,
/// a resolved operator, or a subscript read of its accessor.
pub struct RecursiveCall<'i> {
    decls: &'i [ParamDecl],
    arguments: &'i [MirParamArg],
    instantiated: &'i [TyArg],
}

impl<'i> RecursiveCall<'i> {
    /// The call supplying `arguments` for the binders `decls`, its
    /// application `instantiated`.
    #[must_use]
    pub const fn new(
        decls: &'i [ParamDecl],
        arguments: &'i [MirParamArg],
        instantiated: &'i [TyArg],
    ) -> Self {
        Self {
            decls,
            arguments,
            instantiated,
        }
    }

    /// The compile-time parameters of `name` the call supplies as
    /// themselves, its receiver of type `receiver` included, each once.
    ///
    /// A parameter is supplied by an explicit argument or, inferred, by
    /// the call's solved argument when those align with the callee's
    /// binders; a method's struct's, by the receiver's argument at it, or
    /// every one when the receiver is `Self`.
    #[must_use]
    pub fn forwarded_parameters(
        &self,
        name: &str,
        receiver: Option<&Ty>,
        declarations: &Declarations,
    ) -> Vec<ParamId> {
        let mut itself: Vec<ParamId> = supplied_parameter_arguments(self.decls, self.arguments)
            .into_iter()
            .filter(|(decl, argument)| {
                argument.expr.as_ref().is_some_and(|expr| {
                    matches!(expr.kind(), ParamKind::DeclRef(reference) if reference.id == *decl.id())
                })
            })
            .map(|(decl, _)| decl.id().clone())
            .collect();
        if self.instantiated.len() == self.decls.len() {
            itself.extend(
                self.decls
                    .iter()
                    .zip(self.instantiated)
                    .filter(|(decl, argument)| names_parameter(argument, decl))
                    .map(|(decl, _)| decl.id().clone()),
            );
        }
        itself.extend(receiver.map_or_else(Vec::new, |receiver| {
            receiver_forwarded_owner_params(name, receiver, declarations)
        }));
        // A parameter both spelled and inferred is supplied once.
        let mut seen = BTreeSet::new();
        itself.retain(|id| seen.insert(id.clone()));
        itself
    }
}

/// Whether `remove-unused-params` follows a call into the function so
/// declared.
///
/// It does when the function has a parameter a call of it may pass on: a
/// runtime argument, a receiver, or a compile-time parameter of its own or,
/// as a method, its struct's; or is nested in another, whose parameters it
/// may read; or is lifted and declares binders, which its application
/// binds.
pub fn has_parameters(declaration: &FunctionDeclaration, declarations: &Declarations) -> bool {
    declaration.has_receiver
        || !declaration.param_names.is_empty()
        || declaration.enclosing.is_some()
        || (declaration.argument_binders().next().is_some()
            && mojito_symbol::symbol::lifted_owner(&declaration.lowered_name).is_some())
        || declaration.argument_binders().any(|decl| {
            mojito_symbol::symbol::owns_binder(&declaration.lowered_name, &decl.id().owner)
        })
        || !method_owner_params(&declaration.lowered_name, declarations).is_empty()
}

/// The compile-time parameters of the struct whose method `name`, or the
/// method `name` is nested in, is: upstream's method generator lists them
/// before its own. Empty for a function that is no method.
pub fn method_owner_params<'a>(
    name: &'a str,
    declarations: &'a Declarations,
) -> Vec<&'a ParamDecl> {
    method_struct(name, declarations).map_or_else(Vec::new, |(_, decls)| decls)
}

/// The struct whose method `name`, or the outermost declaration `name` is
/// nested in, is, by its spelling, with its compile-time parameters.
pub fn method_struct<'a>(
    name: &'a str,
    declarations: &'a Declarations,
) -> Option<(&'a str, Vec<&'a ParamDecl>)> {
    let mut root = name;
    while let Some(enclosing) = declarations
        .function(root)
        .and_then(|declaration| declaration.enclosing.as_deref())
    {
        root = enclosing;
    }
    let (owner, _) = mojito_symbol::symbol::split_method_symbol(root)?;
    declarations
        .structure(owner)
        .map(|structure| &structure.param_decls)
        .or_else(|| {
            declarations
                .trait_declaration(owner)
                .map(|declaration| &declaration.param_decls)
        })
        .map(|decls| (owner, decls.iter().collect()))
}

/// Each supplied compile-time argument paired with the declaration of
/// `decls` it names ([`MirParamArg::declaration_index`]).
///
/// A closed value or type argument with no register, and an erased origin
/// argument, is included; an argument naming no declaration is dropped.
pub fn supplied_parameter_arguments<'a>(
    decls: &'a [ParamDecl],
    arguments: &'a [MirParamArg],
) -> Vec<(&'a ParamDecl, &'a MirParamArg)> {
    arguments
        .iter()
        .filter_map(|argument| Some((&decls[argument.declaration_index(decls)?], argument)))
        .collect()
}

/// Each supplied compile-time argument with a run-time register paired
/// with the declaration it names, and that register.
pub fn matched_parameter_arguments<'a>(
    decls: &'a [ParamDecl],
    arguments: &'a [MirParamArg],
) -> Vec<(&'a ParamDecl, Reg, &'a MirParamArg)> {
    supplied_parameter_arguments(decls, arguments)
        .into_iter()
        .filter_map(|(declaration, argument)| {
            argument
                .value
                .map(|value_reg| (declaration, value_reg, argument))
        })
        .collect()
}

/// Whether a `pointer.bitcast` from `from` to `to` is a view.
///
/// That is a cast between types `LowerLIT` makes one, or between addresses
/// of one struct at other arguments, as `lower-memory` casts the address a
/// load or store reads through. Its operand is the view after `LowerLIT`,
/// so it reads its types' layout alone.
pub fn is_view_cast(to: &Ty, from: &Ty) -> bool {
    let struct_name = |ty: &Ty| match ty.kind() {
        TyKind::KgenPointer { element, .. } => element
            .kind()
            .as_non_simd_struct()
            .map(|(name, _)| name.to_string()),
        _ => None,
    };
    mojito_types::types::lit_lowered_type(to) == mojito_types::types::lit_lowered_type(from)
        || struct_name(to).is_some_and(|name| struct_name(from).as_ref() == Some(&name))
}

/// Whether `callee` is the `__copyinit__` or `__moveinit__` the member
/// table of the struct `constructed` records: the call a copy or move of
/// that struct lowers to.
pub fn is_lifecycle_constructor_call(
    declarations: &Declarations,
    callee: &str,
    constructed: Option<&Ty>,
) -> bool {
    let Some((name, _)) = constructed.and_then(|ty| ty.kind().as_non_simd_struct()) else {
        return false;
    };
    ["__copyinit__", "__moveinit__"]
        .iter()
        .any(|member| declarations.lifecycle_member(name, member) == Some(callee))
}

/// The parameter slots of `name`, so declared, that the pass may remove if
/// nothing uses them, ascending.
///
/// The body binds `n_params` slots, and `entry` types its receiver and
/// collectors, as [`Signature::param_ty_with`] takes it.
///
/// Every function but a constructor, a lifecycle member, and a member a
/// backend reaches from a value's type ([`crate::struct_reads::table_member`]),
/// which keep every argument, and
/// one whose signature ties an origin or a returned reference to a
/// parameter, has candidates: a free function, a nested one, and a method
/// a method call, an operator, a protocol's call (`len`, `in`, `for`,
/// `==`), a subscript read, or a subscript store names, the callees whose
/// every demand the elaborator reduces. A nested body's calls by name are
/// direct calls, one declared in a `comptime for` too, which each unrolled
/// copy makes, and its captures are leading arguments like any other. A
/// `deinit` parameter and a callable one are never candidates; a method's
/// receiver is one like any other argument, an accessor's and a setter's
/// too, and the call of a generator without it passes none. A collector is
/// one too, whose elements the rewritten call passes none of, but an owned
/// collector's drop runs code, so it is a use.
pub fn argument_candidates(
    name: &str,
    n_params: usize,
    declaration: &FunctionDeclaration,
    entry: impl Fn(usize) -> Option<Ty>,
) -> Vec<VarId> {
    if !reducible(name, n_params, declaration) {
        return Vec::new();
    }
    let signature = Signature::of(Some(declaration));
    (0..n_params)
        .filter(|&slot| {
            slot < signature.slot_count()
                && signature.result_slot() != Some(slot)
                && !signature.is_deinit(slot)
                && !signature.param_ty_with(slot, &entry).is_some_and(|ty| {
                    mentions(&ty, &|ty| {
                        matches!(
                            ty.kind(),
                            TyKind::Func(_)
                                | TyKind::GenericFunc(_)
                                | TyKind::Param {
                                    callable_bound: Some(_),
                                    ..
                                }
                        )
                    })
                })
        })
        .map(|slot| slot as VarId)
        .collect()
}

/// `declaration` with the parameter slots `removed` gone.
pub fn declaration_without_arguments(
    declaration: &FunctionDeclaration,
    removed: &[VarId],
) -> FunctionDeclaration {
    let mut declaration = declaration.clone();
    let parameters: Vec<SlotParameter> = removed
        .iter()
        .map(|&slot| declaration.slot_parameter(slot as usize))
        .collect();
    let positions: BTreeSet<usize> = parameters
        .iter()
        .filter_map(|parameter| match parameter {
            SlotParameter::Position(position) => Some(*position),
            _ => None,
        })
        .collect();
    let below = |limit: usize| positions.range(..limit).count();
    declaration.variadic_index = declaration.variadic_index.map(|index| index - below(index));
    for parameter in &parameters {
        match parameter {
            SlotParameter::Receiver => {
                declaration.has_receiver = false;
                declaration.receiver_convention = None;
                declaration.receiver_ref = None;
            }
            SlotParameter::Variadic => {
                declaration.variadic = None;
                declaration.variadic_convention = None;
                declaration.variadic_index = None;
            }
            SlotParameter::KwVariadic => {
                declaration.kw_variadic = None;
                declaration.kw_variadic_convention = None;
            }
            SlotParameter::Position(_) | SlotParameter::Result => {}
        }
    }
    for &position in positions.iter().rev() {
        let remove = |length: usize| position < length;
        if remove(declaration.param_names.len()) {
            declaration.param_names.remove(position);
        }
        if remove(declaration.param_types.len()) {
            declaration.param_types.remove(position);
        }
        if remove(declaration.defaults.len()) {
            declaration.defaults.remove(position);
        }
        if remove(declaration.required.len()) {
            declaration.required.remove(position);
        }
        if remove(declaration.param_conventions.len()) {
            declaration.param_conventions.remove(position);
        }
        if remove(declaration.ref_params.len()) {
            declaration.ref_params.remove(position);
        }
    }
    // A marker no kept parameter stands behind goes, but a positional
    // collector's, which marks where the keyword-only parameters start.
    let shifted = |limit: usize| limit - below(limit);
    let count = declaration.param_types.len();
    declaration.positional_only = declaration
        .positional_only
        .map(shifted)
        .filter(|&at| at > 0);
    declaration.keyword_only = declaration
        .keyword_only
        .map(shifted)
        .filter(|&at| declaration.variadic.is_some() || at < count);
    declaration
}

/// The operand indexes that bind the `removed` slots of `declaration`'s
/// function in a call passing `positional` operands.
///
/// They are the operands upstream's rewritten call of the generator
/// without those slots passes none of. A call passes its operands in the
/// callee's layout, so a removed slot's operand is the one at its
/// position; a removed slot the call omits, whose default is never
/// evaluated, binds none.
pub fn removed_argument_operands(
    declaration: &FunctionDeclaration,
    removed: &[VarId],
    positional: usize,
) -> BTreeSet<usize> {
    let layout = declaration.call_layout();
    removed
        .iter()
        .filter_map(|&slot| {
            let slot = match declaration.slot_parameter(slot as usize) {
                SlotParameter::Position(position) => LayoutSlot::Regular(position),
                SlotParameter::Variadic => LayoutSlot::Variadic,
                SlotParameter::KwVariadic => LayoutSlot::KwVariadic,
                SlotParameter::Receiver | SlotParameter::Result => return None,
            };
            layout.position(slot).filter(|&at| at < positional)
        })
        .collect()
}

/// The operand indexes of a `call` of `declaration`'s function, passing
/// `operands` operands, that bind its `removed` slots.
///
/// A call that passes its callee's receiver as operand 0
/// ([`crate::call_bindings::passes_receiver`]) binds slot *i* at operand *i*: the
/// receiver's slot at 0 and each other slot one past its
/// [`removed_argument_operands`] position.
pub fn removed_call_operands(
    declaration: &FunctionDeclaration,
    removed: &[VarId],
    operands: usize,
) -> BTreeSet<usize> {
    if !crate::call_bindings::passes_receiver(declaration) {
        return removed_argument_operands(declaration, removed, operands);
    }
    let receiver = (operands > 0 && removed.contains(&0)).then_some(0);
    receiver
        .into_iter()
        .chain(
            removed_argument_operands(declaration, removed, operands.saturating_sub(1))
                .into_iter()
                .map(|position| position + 1),
        )
        .collect()
}

/// The parameters of the struct whose method `name` is that a call of
/// `name` on a `receiver` of that type passes as themselves: each the
/// receiver's argument at it names, every one when the receiver is `Self`.
fn receiver_forwarded_owner_params(
    name: &str,
    receiver: &Ty,
    declarations: &Declarations,
) -> Vec<ParamId> {
    let receiver = match receiver.kind() {
        TyKind::Ref(reference) => &reference.referent,
        _ => receiver,
    };
    let Some((struct_name, arguments)) = receiver.kind().as_non_simd_struct() else {
        return Vec::new();
    };
    if mojito_symbol::symbol::split_method_symbol(name)
        .is_none_or(|(owner, _)| owner != *struct_name)
    {
        return Vec::new();
    }
    let decls = method_owner_params(name, declarations);
    if arguments.len() != decls.len() {
        return Vec::new();
    }
    decls
        .iter()
        .zip(arguments)
        .filter(|(decl, argument)| names_parameter(argument, decl))
        .map(|(decl, _)| decl.id().clone())
        .collect()
}

/// Whether the argument `argument` is the parameter `decl`
/// itself.
fn names_parameter(argument: &TyArg, decl: &ParamDecl) -> bool {
    let id = decl.id();
    match argument {
        TyArg::Ty(ty) => matches!(ty.kind(), TyKind::Param { binder, .. } if binder.id == *id),
        TyArg::Origin(mojito_types::origin::Origin::Param(origin), ..) => {
            matches!(decl, ParamDecl::Origin { origin: declared, .. } if declared == origin)
        }
        TyArg::Origin(..) => false,
        value @ TyArg::Val(_) => match value.as_decl_ref() {
            Some(binder) => binder.id == *id,
            None => decl
                .pack_value()
                .is_some_and(|pack| value.as_value() == Some(&pack)),
        },
    }
}

/// Whether `name`, so declared, is a function whose arguments the pass may
/// remove ([`argument_candidates`]).
fn reducible(name: &str, n_params: usize, declaration: &FunctionDeclaration) -> bool {
    name != "__toplevel__"
        && (declaration.enclosing.is_some()
            || mojito_symbol::symbol::split_method_symbol(name).is_none_or(|(_, method)| {
                !mojito_symbol::symbol::is_initializer_member(member_base(method))
                    && crate::struct_reads::table_member(method).is_none()
            }))
        && !declaration.returns_reference
        && Signature::of(Some(declaration)).slot_count() == n_params
        && !declaration
            .param_types
            .iter()
            .chain(std::iter::once(&declaration.ret_ty))
            .any(names_a_place)
}

/// The method spelling `method` before any overload qualifier.
fn member_base(method: &str) -> &str {
    method.split('$').next().unwrap_or(method)
}

/// Whether `ty` holds an origin that names a place, which may be a
/// parameter's.
fn names_a_place(ty: &Ty) -> bool {
    fn place(origin: &Origin) -> bool {
        match origin {
            Origin::Place(_) => true,
            Origin::Union(origins) => origins.iter().any(place),
            Origin::MutCast(inner, _) => place(inner),
            _ => false,
        }
    }
    mentions(ty, &|ty| match ty.kind() {
        TyKind::Ref(reference) => place(&reference.origin),
        struct_ty if let Some((_, arguments)) = struct_ty.as_non_simd_struct() => arguments
            .iter()
            .any(|argument| matches!(argument, TyArg::Origin(origin, ..) if place(origin))),
        _ => false,
    })
}
