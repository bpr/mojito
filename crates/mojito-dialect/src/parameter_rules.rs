//! The rules of a function's parameters that the dialects' passes read.
//!
//! `remove-unused-params` reads whether a function has parameters to remove
//! ([`has_parameters`]), which a recursive call forwards as themselves
//! ([`RecursiveCall::forwarded_parameters`]), which a method's struct declares
//! ([`method_struct`]), and whether a pointer cast is a view
//! ([`is_view_cast`]); and, for the runtime arguments upstream's
//! `RemoveUnusedParams` removes first, which a function may lose
//! ([`argument_candidates`]), its declaration without them
//! ([`declaration_without_arguments`]), and the operands a call of it drops
//! ([`removed_call_operands`]).

use std::collections::BTreeSet;

use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::context::Context;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::ArgConvention;
use mojito_ast::call::{CallLayout, LayoutSlot};
use mojito_checked::declaration::{FunctionDeclaration, SlotParameter};
use mojito_common::slot::VarId;
use mojito_symbol::symbol::{
    is_initializer_member, lifted_owner, owns_binder, split_method_symbol,
};
use mojito_types::param_expr::ParamId;

use crate::call_bindings::{passes_receiver, signature_passes_receiver};
use crate::call_contract::CalleeSignature;
use crate::kgen::declared_params::{DeclaredParam, DeclaredParams};
use crate::kgen::func::PayloadConvention;
use crate::kgen::module::{Callee, KgenModule};
use crate::kgen::param::PayloadNode;
use crate::kgen::param::domain::declared_struct;
use crate::kgen::param::order::same_lowered;
use crate::kgen::parameter_replacer::is_pack_value;
use crate::kgen::pog::{DeclExtra, PassingKind, VariadicKind};
use crate::kgen::types::{FuncType, GeneratorType, ParamType, ParamTypeBody, PointerType};
use crate::kgen::utils::{function, mentions};
use crate::lit::origin::{OriginKey, OriginPayload};
use crate::lit::types::RefType;
use crate::mojito::call::{OptionalParam, PayloadParamArg, name_of};
use crate::mojito::slot::referent;
use crate::struct_reads::table_member;
use crate::types::{PayloadTyArg, dyn_cast};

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
    decls: &'i GeneratorType,
    arguments: &'i [PayloadParamArg],
    instantiated: &'i [PayloadTyArg],
}

impl<'i> RecursiveCall<'i> {
    /// The call supplying `arguments` for the parameters `decls` declares,
    /// its application `instantiated`.
    #[must_use]
    pub const fn new(
        decls: &'i GeneratorType,
        arguments: &'i [PayloadParamArg],
        instantiated: &'i [PayloadTyArg],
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
    ///
    /// # Errors
    ///
    /// As [`method_struct`].
    pub fn forwarded_parameters(
        &self,
        ctx: &Context,
        name: &str,
        receiver: Option<TypeHandle>,
        module: &KgenModule,
    ) -> Result<Vec<ParamId>> {
        let declared = DeclaredParams::new(ctx, self.decls);
        let params = declared.params();
        let mut itself: Vec<ParamId> = supplied_parameter_arguments(self.decls, self.arguments)
            .into_iter()
            .filter(|(param, argument)| {
                matches!(&self.arguments[*argument].expr, OptionalParam::Some(expr)
                    if matches!(&expr.get(ctx).node, PayloadNode::DeclRef(binder)
                        if params[*param].is(binder)))
            })
            .map(|(param, _)| params[param].param_id())
            .collect();
        if self.instantiated.len() == params.len() {
            itself.extend(own_arguments(ctx, params, self.instantiated));
        }
        if let Some(receiver) = receiver {
            itself.extend(receiver_forwarded_owner_params(
                ctx, name, receiver, module,
            )?);
        }
        // A parameter both spelled and inferred is supplied once.
        let mut seen = BTreeSet::new();
        itself.retain(|id| seen.insert(id.clone()));
        Ok(itself)
    }
}

/// Whether `remove-unused-params` follows a call into the function
/// `callee`.
///
/// It does when the function has a parameter a call of it may pass on: a
/// runtime argument, a receiver, or a compile-time parameter of its own or,
/// as a method, its struct's; or is nested in another, whose parameters it
/// may read; or is lifted and declares binders, which its application
/// binds.
///
/// # Errors
///
/// As [`method_struct`].
pub fn has_parameters(ctx: &Context, callee: &Callee, module: &KgenModule) -> Result<bool> {
    let declaration = &callee.declaration;
    let name = &declaration.lowered_name;
    if declaration.has_receiver
        || !declaration.param_names.is_empty()
        || declaration.enclosing.is_some()
    {
        return Ok(true);
    }
    if let Some(own) = dyn_cast::<GeneratorType>(ctx, callee.signature) {
        let lifted = lifted_owner(name).is_some();
        let declared = DeclaredParams::new(ctx, &own);
        if declared
            .arguments_params()
            .any(|param| lifted || owns_binder(name, param.id().0))
        {
            return Ok(true);
        }
    }
    Ok(method_struct(ctx, name, module)?.is_some_and(|(_, params)| !params.decls.is_empty()))
}

/// The struct or trait `name` is a method of, by its spelling, with the
/// compile-time parameters it declares.
///
/// Upstream's method generator lists them before its own. A nested function
/// is asked for the outermost declaration it is nested in. `None` for a
/// function that is no method.
///
/// # Errors
///
/// As [`KgenModule::declaration`] and [`KgenModule::lookup_trait`].
pub fn method_struct(
    ctx: &Context,
    name: &str,
    module: &KgenModule,
) -> Result<Option<(String, GeneratorType)>> {
    let Some((owner, _)) = split_method_symbol(module.outermost(ctx, name)?) else {
        return Ok(None);
    };
    let params = match module.lookup_struct(owner) {
        Some(structure) => structure.generator(ctx),
        None => module
            .lookup_trait(owner)?
            .and_then(|declaration| declaration.generator(ctx)),
    };
    Ok(params.map(|params| (owner.to_string(), params)))
}

/// Each compile-time argument of `arguments` that names a parameter `decls`
/// declares, as the parameter's position beside the argument's own.
///
/// A closed value or type argument with no register, and an erased origin
/// argument, is included; an argument naming no parameter is dropped.
pub fn supplied_parameter_arguments(
    decls: &GeneratorType,
    arguments: &[PayloadParamArg],
) -> Vec<(usize, usize)> {
    arguments
        .iter()
        .enumerate()
        .filter_map(|(position, argument)| {
            let name = name_of(&argument.name)?;
            let mut declared = decls.params.pogs.iter();
            let param = declared.position(|pog| pog.name.trim_start_matches('*') == name)?;
            Some((param, position))
        })
        .collect()
}

/// Whether a `pop.pointer_bitcast` from `from` to `to` is a view.
///
/// That is a cast between types `LowerLIT` makes one, or between addresses
/// of one struct at other arguments, as `lower-memory` casts the address a
/// load or store reads through. Its operand is the view after `LowerLIT`,
/// so it reads its types' layout alone.
pub fn is_view_cast(ctx: &Context, to: TypeHandle, from: TypeHandle) -> bool {
    let pointee = |ty: TypeHandle| {
        let element = dyn_cast::<PointerType>(ctx, ty)?.element;
        Some(declared_struct(ctx, element)?.symbol.clone())
    };
    same_lowered(ctx, to, from) || pointee(to).is_some_and(|name| pointee(from) == Some(name))
}

/// Whether `callee` is the `__copyinit__` or `__moveinit__` the member
/// table of the struct `constructed` records: the call a copy or move of
/// that struct lowers to.
pub fn is_lifecycle_constructor_call(
    ctx: &Context,
    module: &KgenModule,
    callee: &str,
    constructed: Option<TypeHandle>,
) -> bool {
    constructed
        .and_then(|ty| module.lookup_struct(&declared_struct(ctx, ty)?.symbol))
        .is_some_and(|structure| {
            ["__copyinit__", "__moveinit__"]
                .iter()
                .any(|member| structure.member(ctx, member).as_deref() == Some(callee))
        })
}

/// The parameter slots of `name`, so declared, that the pass may remove if
/// nothing uses them, ascending.
///
/// `signature` is the function's `!kgen.generator`, and `entries` type the
/// values its body's slots bind, its receiver's and collectors' among them.
///
/// Every function but a constructor, a lifecycle member, and a member a
/// backend reaches from a value's type ([`table_member`]),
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
    ctx: &Context,
    name: &str,
    (signature, declaration): (TypeHandle, &FunctionDeclaration),
    entries: &[TypeHandle],
) -> Vec<VarId> {
    let Some(func) = function(ctx, signature) else {
        return Vec::new();
    };
    let operands = CalleeSignature::of_declaration(ctx, signature, declaration.has_receiver)
        .filter(|operands| operands.slot_count() == entries.len());
    let Some(operands) =
        operands.filter(|_| reducible(name, declaration) && !ties_a_place(ctx, &func, declaration))
    else {
        return Vec::new();
    };
    entries
        .iter()
        .enumerate()
        .filter(|(slot, entry)| {
            operands.slot(*slot).is_some_and(|(parameter, input)| {
                parameter != SlotParameter::Result
                    && input.convention != Some(ArgConvention::Deinit)
                    && !operands
                        .slot_ty(*slot, Some(**entry))
                        .is_some_and(|ty| mentions(ctx, ty, &|ty| is_callable(ctx, ty)))
            })
        })
        .map(|(slot, _)| slot as VarId)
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
                declaration.receiver_ty = None;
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
    let bound = |slot| Some(declaration.slot_parameter(slot));
    removed_operands(&declaration.call_layout(), bound, removed, positional)
}

/// [`removed_argument_operands`] of the function whose signature is
/// `signature`.
pub fn signature_removed_argument_operands(
    signature: &CalleeSignature,
    removed: &[VarId],
    positional: usize,
) -> BTreeSet<usize> {
    let bound = |slot| signature.slot(slot).map(|(parameter, _)| parameter);
    removed_operands(&signature.layout, bound, removed, positional)
}

/// The operand indexes of a `kgen.call` of `declaration`'s function, passing
/// `operands` operands, that bind its `removed` slots.
///
/// A call that passes its callee's receiver as operand 0
/// ([`passes_receiver`]) binds slot *i* at operand *i*: the
/// receiver's slot at 0 and each other slot one past its
/// [`removed_argument_operands`] position.
pub fn removed_call_operands(
    declaration: &FunctionDeclaration,
    removed: &[VarId],
    operands: usize,
) -> BTreeSet<usize> {
    let bound = |positional| removed_argument_operands(declaration, removed, positional);
    past_receiver(passes_receiver(declaration), bound, removed, operands)
}

/// [`removed_call_operands`] of a call of the function `symbol`, whose
/// signature is `signature`.
pub fn signature_removed_call_operands(
    (symbol, signature): (&str, &CalleeSignature),
    removed: &[VarId],
    operands: usize,
) -> BTreeSet<usize> {
    let bound = |positional| signature_removed_argument_operands(signature, removed, positional);
    let receives = signature_passes_receiver(symbol, signature);
    past_receiver(receives, bound, removed, operands)
}

/// The operand each of the `removed` slots, whose parameters `bound` gives,
/// binds in a call of `layout` passing `positional` operands.
fn removed_operands(
    layout: &CallLayout,
    bound: impl Fn(usize) -> Option<SlotParameter>,
    removed: &[VarId],
    positional: usize,
) -> BTreeSet<usize> {
    removed
        .iter()
        .filter_map(|&slot| {
            let slot = match bound(slot as usize)? {
                SlotParameter::Position(position) => LayoutSlot::Regular(position),
                SlotParameter::Variadic => LayoutSlot::Variadic,
                SlotParameter::KwVariadic => LayoutSlot::KwVariadic,
                SlotParameter::Receiver | SlotParameter::Result => return None,
            };
            layout.position(slot).filter(|&at| at < positional)
        })
        .collect()
}

/// The operands of a call passing `operands`, its receiver first when it
/// `receives` one, that bind the `removed` slots: `bound` gives those past the
/// receiver.
fn past_receiver(
    receives: bool,
    bound: impl Fn(usize) -> BTreeSet<usize>,
    removed: &[VarId],
    operands: usize,
) -> BTreeSet<usize> {
    if !receives {
        return bound(operands);
    }
    let receiver = (operands > 0 && removed.contains(&0)).then_some(0);
    receiver
        .into_iter()
        .chain(
            bound(operands.saturating_sub(1))
                .into_iter()
                .map(|position| position + 1),
        )
        .collect()
}

/// The parameters of the struct whose method `name` is that a call of
/// `name` on a `receiver` of that type passes as themselves: each the
/// receiver's argument at it names, every one when the receiver is `Self`.
fn receiver_forwarded_owner_params(
    ctx: &Context,
    name: &str,
    receiver: TypeHandle,
    module: &KgenModule,
) -> Result<Vec<ParamId>> {
    let receiver = referent(ctx, receiver).unwrap_or(receiver);
    let Some(applied) = declared_struct(ctx, receiver)
        .filter(|applied| {
            split_method_symbol(name).is_some_and(|(owner, _)| owner == applied.symbol)
        })
        .map(|applied| applied.clone())
    else {
        return Ok(Vec::new());
    };
    let Some((_, generator)) = method_struct(ctx, name, module)?
        .filter(|(_, params)| params.decls.len() == applied.args.len())
    else {
        return Ok(Vec::new());
    };
    let declared = DeclaredParams::new(ctx, &generator);
    Ok(own_arguments(ctx, declared.params(), &applied.args).collect())
}

/// The parameters among `params` whose argument, of `arguments` position by
/// position, is the parameter itself.
fn own_arguments<'p>(
    ctx: &'p Context,
    params: &'p [DeclaredParam<'_>],
    arguments: &'p [PayloadTyArg],
) -> impl Iterator<Item = ParamId> + 'p {
    params
        .iter()
        .zip(arguments)
        .filter(|(param, argument)| names_parameter(ctx, argument, param))
        .map(|(param, _)| param.param_id())
}

/// Whether the argument `argument` is the parameter `param`
/// itself.
fn names_parameter(ctx: &Context, argument: &PayloadTyArg, param: &DeclaredParam<'_>) -> bool {
    match argument {
        PayloadTyArg::Ty(ty) => dyn_cast::<ParamType>(ctx, *ty).is_some_and(
            |held| matches!(&held.0, ParamTypeBody::Binder { binder, .. } if param.is(binder)),
        ),
        PayloadTyArg::Origin { origin, .. } => {
            matches!(param.decl, DeclExtra::Origin { origin: declared, .. }
                if *origin.get(ctx) == OriginPayload::Binder(*declared))
        }
        PayloadTyArg::Val(_) => {
            param.leaves_open(ctx, argument)
                || param.pack_list(ctx).is_some() && is_pack_value(ctx, argument)
        }
    }
}

/// Whether `name`, so declared, is a function whose arguments the pass may
/// remove ([`argument_candidates`]).
fn reducible(name: &str, declaration: &FunctionDeclaration) -> bool {
    name != "__toplevel__"
        && (declaration.enclosing.is_some()
            || split_method_symbol(name).is_none_or(|(_, method)| {
                !is_initializer_member(member_base(method)) && table_member(method).is_none()
            }))
        && !declaration.returns_reference
}

/// The method spelling `method` before any overload qualifier.
fn member_base(method: &str) -> &str {
    method.split('$').next().unwrap_or(method)
}

/// Whether the function type `func` of a function so declared names a place,
/// which may be a parameter's, in a regular parameter's type or its result's.
fn ties_a_place(ctx: &Context, func: &FuncType, declaration: &FunctionDeclaration) -> bool {
    let Some(values) = dyn_cast::<FunctionType>(ctx, func.values) else {
        return false;
    };
    let receiver = usize::from(declaration.has_receiver);
    values
        .arg_types()
        .into_iter()
        .zip(&func.args.pogs)
        .zip(&func.metadata.conventions)
        .skip(receiver)
        .filter(|((_, pog), convention)| {
            pog.variadic == VariadicKind::NotVararg
                && (pog.passing != PassingKind::Implicit
                    || **convention == PayloadConvention::ByrefResult)
        })
        .map(|((ty, _), _)| ty)
        .chain(values.res_types())
        .any(|ty| names_a_place(ctx, ty))
}

/// Whether `ty` is a callable's: a function type, or a type parameter bound
/// by one.
fn is_callable(ctx: &Context, ty: TypeHandle) -> bool {
    function(ctx, ty).is_some()
        || dyn_cast::<ParamType>(ctx, ty).is_some_and(|held| {
            matches!(
                &held.0,
                ParamTypeBody::Binder {
                    callable_bound: Some(_),
                    ..
                }
            )
        })
}

/// Whether `ty` holds an origin that names a place, which may be a
/// parameter's.
fn names_a_place(ctx: &Context, ty: TypeHandle) -> bool {
    mentions(ctx, ty, &|ty| {
        dyn_cast::<RefType>(ctx, ty).is_some_and(|reference| is_place(ctx, reference.origin.origin))
            || declared_struct(ctx, ty).is_some_and(|applied| {
                applied.args.iter().any(|argument| {
                    matches!(argument, PayloadTyArg::Origin { origin, .. }
                        if is_place(ctx, *origin))
                })
            })
    })
}

/// Whether `origin` is a local value's, a union naming one, or either behind a
/// mutability cast.
fn is_place(ctx: &Context, origin: OriginKey) -> bool {
    match origin.get(ctx) {
        OriginPayload::Local(_) => true,
        OriginPayload::Union(members) => members.iter().any(|member| is_place(ctx, *member)),
        OriginPayload::MutCast { operand: base, .. }
        | OriginPayload::Field { base, .. }
        | OriginPayload::Element { base, .. }
        | OriginPayload::Interior { base, .. }
        | OriginPayload::Subtree(base)
        | OriginPayload::AnyIndex(base) => is_place(ctx, *base),
        OriginPayload::Binder(_)
        | OriginPayload::SelfRef
        | OriginPayload::OriginOf(_)
        | OriginPayload::StaticRoot
        | OriginPayload::Untracked(_)
        | OriginPayload::Any(_)
        | OriginPayload::Unbound => false,
    }
}
