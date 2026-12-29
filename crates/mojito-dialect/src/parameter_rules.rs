//! The rules of a function's parameters that the dialects' passes read.
//!
//! `remove-unused-params` reads whether a function has parameters to remove
//! ([`has_parameters`]), which a recursive call forwards as themselves
//! ([`RecursiveCall::forwarded_parameters`]), which a method's struct declares
//! ([`method_struct`]), and whether a pointer cast is a view
//! ([`is_view_cast`]); and, for the runtime arguments upstream's
//! `RemoveUnusedParams` removes first, which a function may lose
//! ([`argument_candidates`]) and the operands a call of it drops
//! ([`removed_call_operands`]).

use std::collections::BTreeSet;

use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::context::Context;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use crate::declaration::SlotParameter;
use mojito_ast::ast::ArgConvention;
use mojito_ast::call::LayoutSlot;
use mojito_common::slot::VarId;
use mojito_symbol::symbol::{
    is_initializer_member, lifted_owner, owns_binder, split_method_symbol,
};
use mojito_types::param_expr::ParamId;

use crate::call_bindings::signature_passes_receiver;
use crate::call_contract::CalleeSignature;
use crate::kgen::declared_params::{DeclaredParam, DeclaredParams};
use crate::kgen::func::PayloadConvention;
use crate::kgen::module::{Callee, KgenModule};
use crate::kgen::param::PayloadNode;
use crate::kgen::param::domain::declared_struct;
use crate::kgen::param::order::same_lowered;
use crate::kgen::parameter_replacer::is_pack_value;
use crate::kgen::pog::{DeclExtra, PassingKind, VariadicKind};
use crate::kgen::types::{GeneratorType, ParamType, ParamTypeBody, PointerType};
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
    let name = &callee.symbol;
    if callee.operands.receiver.is_some()
        || !callee.operands.parameters.is_empty()
        || callee.enclosing.is_some()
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
/// As [`KgenModule::callee`] and [`KgenModule::lookup_trait`].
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

/// The parameter slots of `callee` that the pass may remove if nothing uses
/// them, ascending.
///
/// `entries` type the values its body's slots bind, its receiver's and
/// collectors' among them.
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
pub fn argument_candidates(ctx: &Context, callee: &Callee, entries: &[TypeHandle]) -> Vec<VarId> {
    let operands = &callee.operands;
    if operands.slot_count() != entries.len() || !reducible(callee) || ties_a_place(ctx, callee) {
        return Vec::new();
    }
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

/// The operand indexes that bind the `removed` slots of a function of
/// `signature` in a call passing `positional` operands, its receiver aside.
///
/// They are the operands upstream's rewritten call of the generator
/// without those slots passes none of. A call passes its operands in the
/// callee's layout, so a removed slot's operand is the one at its
/// position; a removed slot the call omits, whose default is never
/// evaluated, binds none.
pub fn removed_argument_operands(
    signature: &CalleeSignature,
    removed: &[VarId],
    positional: usize,
) -> BTreeSet<usize> {
    removed
        .iter()
        .filter_map(|&slot| {
            let slot = match signature.slot(slot as usize)?.0 {
                SlotParameter::Position(position) => LayoutSlot::Regular(position),
                SlotParameter::Variadic => LayoutSlot::Variadic,
                SlotParameter::KwVariadic => LayoutSlot::KwVariadic,
                SlotParameter::Receiver | SlotParameter::Result => return None,
            };
            signature
                .layout
                .position(slot)
                .filter(|&at| at < positional)
        })
        .collect()
}

/// The operand indexes of a `kgen.call` of the function `symbol`, whose
/// signature is `signature`, passing `operands` operands, that bind its
/// `removed` slots.
///
/// A call that passes its callee's receiver as operand 0
/// ([`signature_passes_receiver`]) binds slot *i* at operand *i*: the
/// receiver's slot at 0 and each other slot one past its
/// [`removed_argument_operands`] position.
pub fn removed_call_operands(
    (symbol, signature): (&str, &CalleeSignature),
    removed: &[VarId],
    operands: usize,
) -> BTreeSet<usize> {
    if !signature_passes_receiver(symbol, signature) {
        return removed_argument_operands(signature, removed, operands);
    }
    let receiver = (operands > 0 && removed.contains(&0)).then_some(0);
    receiver
        .into_iter()
        .chain(
            removed_argument_operands(signature, removed, operands.saturating_sub(1))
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

/// Whether `callee` is a function whose arguments the pass may remove
/// ([`argument_candidates`]).
fn reducible(callee: &Callee) -> bool {
    let name = callee.symbol.as_str();
    name != "__toplevel__"
        && (callee.enclosing.is_some()
            || split_method_symbol(name).is_none_or(|(_, method)| {
                !is_initializer_member(member_base(method)) && table_member(method).is_none()
            }))
        && !callee.results.returns_reference
}

/// The method spelling `method` before any overload qualifier.
fn member_base(method: &str) -> &str {
    method.split('$').next().unwrap_or(method)
}

/// Whether the function type of `callee` names a place, which may be a
/// parameter's, in a regular parameter's type or its result's.
fn ties_a_place(ctx: &Context, callee: &Callee) -> bool {
    let Some(func) = function(ctx, callee.signature) else {
        return false;
    };
    let Some(values) = dyn_cast::<FunctionType>(ctx, func.values) else {
        return false;
    };
    let receiver = usize::from(callee.operands.receiver.is_some());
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
        | OriginPayload::Unbound
        | OriginPayload::Implicit { .. } => false,
    }
}
