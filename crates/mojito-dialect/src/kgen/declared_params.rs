//! What the parameters a `!kgen.generator` declares ask of one another, and
//! of the arguments an application gives them.
//!
//! A struct's and a function's parameters are both a [`GeneratorType`]'s input
//! list. Upstream's application has one argument for each parameter, an
//! origin's among them. Mojito's may leave an origin, or an origin's `mut=`
//! parameter, out ([`DeclaredParams::aligned`]).
//!
//! `mojito_types::types::ParamDecl` has the check's copies, and a change to
//! one goes in both.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use super::param::boolean::read_binder;
use super::param::domain::is_function;
use super::param::value::{PayloadValue, is_symbolic};
use super::param::{ParamKey, PayloadBinder};
use super::parameter_evaluator::ParameterEvaluator;
use super::pog::{DeclExtra, PogDefault, PogMetadata, VariadicKind};
use super::types::GeneratorType;
use crate::lit::origin::OriginKey;
use crate::lit::types::{OriginMutSlot, OriginType};
use crate::types::{PayloadTyArg, dyn_cast};

/// The parameters one generator declares, in order.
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
                .map(|((input, decl), pog)| {
                    let mut param = DeclaredParam {
                        input: *input,
                        decl,
                        pog,
                        is_mutability: false,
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
        let mut evaluator = ParameterEvaluator::new();
        for (id, origin) in self.origins(arguments) {
            evaluator.set_origin_binding(id, origin);
        }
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

    /// Each origin parameter's number beside the origin `arguments` binds it
    /// to, wherever the origins sit among them.
    pub fn origins<'a>(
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

/// One declared parameter: its type, its place in the list, and what the
/// declaration keeps beside them.
pub struct DeclaredParam<'g> {
    pub input: TypeHandle,
    pub decl: &'g DeclExtra,
    pub pog: &'g PogMetadata,
    /// Whether an origin parameter beside it names it as its mutability
    /// (`mut` in `mut: Bool, //, o: Origin[mut=mut]`).
    pub is_mutability: bool,
}

impl DeclaredParam<'_> {
    /// The declaration that owns the parameter, and its slot there.
    pub fn id(&self) -> (&str, u64) {
        let (DeclExtra::Type { owner, slot, .. }
        | DeclExtra::Value { owner, slot }
        | DeclExtra::Origin { owner, slot, .. }) = self.decl;
        (owner, *slot)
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
    match key.get(ctx).node.as_constant() {
        None | Some(PayloadValue::Type(_)) => false,
        Some(PayloadValue::RemovedArg) => true,
        Some(value) => is_symbolic(ctx, value),
    }
}

const fn is_origin(argument: &PayloadTyArg) -> bool {
    matches!(argument, PayloadTyArg::Origin { .. })
}

#[cfg(test)]
mod tests;
