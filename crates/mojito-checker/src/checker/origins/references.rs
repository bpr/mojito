//! The `ref` types of a call's callee, read as the call substitutes its
//! operands into them.
//!
//! A signature types each argument it takes by address, and its `ref` result,
//! as upstream's `!lit.ref<T, o>`, where `o` names the signature's implicit
//! origins and origin parameters. A call puts its operands' origins in those,
//! as upstream's `substituteImplicitOriginsIntoValues` does. An origin
//! parameter is deduced from the `ref` arguments typed over it, so it is
//! read here as one more implicit origin of each.

use mojito_checked::ast_type::{AstType, SignatureTypes, SpelledContract};
use mojito_dialect::kgen::declared_params::{DeclaredParam, DeclaredParams};
use mojito_dialect::kgen::param::binder::ParamRef;
use mojito_dialect::kgen::param::boolean::read_binder;
use mojito_dialect::kgen::param::order;
use mojito_dialect::kgen::parameter_evaluator::ParameterEvaluator;
use mojito_dialect::kgen::parameter_replacer::Replacing;
use mojito_dialect::lit::origin::{
    OriginKey, OriginPayload, OwnerId, PayloadSeg, cast_to, implicit_origin, mut_cast, place_owner,
    root_and_path, self_origin, substitute_implicit, union,
};
use mojito_dialect::lit::types::{OriginMutSlot, RefType};
use pliron::context::Context;

use super::{
    ArgConvention, CalleeType, HashMap, MethodSig, SolvedValues, TableParams, bind_origin_operands,
    rebase_self_origin, substitute_origin_params,
};

/// One argument of a callee.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::checker) enum CalleeArgument {
    Receiver,
    /// The regular argument at this position.
    Regular(usize),
}

/// What a call puts in one of its callee's implicit origins.
#[derive(Debug, Clone)]
pub(in crate::checker) struct OriginOperand {
    pub origin: OriginKey,
    /// How mutable the call lends it. `None` where the origin itself decides.
    pub mutability: Option<OriginMutSlot>,
}

/// What a call binds an origin parameter of its callee to before its
/// operands are read; `None` for one it does not.
pub(in crate::checker) type BoundOriginParameters<'b> =
    &'b dyn Fn(ParamRef) -> Option<OriginOperand>;

/// The `!lit.ref` type of each `ref` argument of a call's callee, and of its
/// `ref` result, every origin the callee declares named as an implicit one.
#[derive(Debug, Clone, Default)]
pub(in crate::checker) struct CallReferences {
    /// A `ref` receiver's.
    pub receiver: Option<RefType>,
    /// Each regular argument's. `None` for one that is no `ref`.
    pub arguments: Vec<Option<RefType>>,
    pub result: Option<RefType>,
    /// The origin parameter the callee declares for its positional collector.
    pub collector: Option<ParamRef>,
    /// The argument each implicit origin is the own one of.
    owners: HashMap<u32, CalleeArgument>,
    /// What the call bound an implicit origin to that is an origin
    /// parameter's.
    bound: HashMap<u32, OriginOperand>,
    /// How many implicit origins there are.
    count: u32,
}

impl CallReferences {
    /// Those of the function type `callee` over the parameters `params`
    /// ([`Self::of_signature`]).
    pub(in crate::checker) fn of(
        ctx: &Context,
        callee: &CalleeType,
        params: &TableParams,
        open: &dyn Fn(ParamRef) -> bool,
        bound: BoundOriginParameters<'_>,
    ) -> Self {
        let arguments = (callee.conventions.iter().enumerate())
            .map(|(at, convention)| (callee.ref_argument(ctx, at), *convention))
            .collect();
        Self::of_signature(
            ctx,
            &Signature {
                receiver: None,
                arguments,
                result: callee.ref_result(ctx),
                names: &callee.shape.names,
                params,
                implicit_origins: callee.implicit_origins,
            },
            open,
            bound,
        )
    }

    /// Those of the method `sig` ([`Self::of_signature`]).
    pub(in crate::checker) fn of_method(
        ctx: &Context,
        sig: &MethodSig,
        open: &dyn Fn(ParamRef) -> bool,
        bound: BoundOriginParameters<'_>,
    ) -> Self {
        let arguments = (0..sig.arguments.len())
            .map(|at| {
                let convention = sig.conventions.get(at).copied().flatten();
                (sig.ref_argument(ctx, at), convention)
            })
            .collect();
        Self::of_signature(
            ctx,
            &Signature {
                receiver: (sig.receiver_ref.clone())
                    .map(|reference| (reference, sig.self_convention)),
                arguments,
                result: sig.ref_result(ctx),
                names: &sig.names,
                params: &sig.declared,
                implicit_origins: sig.implicit_origins,
            },
            open,
            bound,
        )
    }

    /// These with each origin parameter still named bound to what `bound`
    /// binds it to.
    pub(in crate::checker) fn binding(
        mut self,
        ctx: &Context,
        bound: BoundOriginParameters<'_>,
    ) -> Self {
        let (receiver, arguments, result) = (
            self.receiver.take(),
            std::mem::take(&mut self.arguments),
            self.result.take(),
        );
        let mut over = |reference: Option<RefType>| {
            reference.map(|reference| {
                let origin = self.bind(ctx, reference.origin.uncast(ctx), bound);
                at_origin(ctx, reference, origin)
            })
        };
        let receiver = over(receiver);
        let arguments = arguments.into_iter().map(&mut over).collect();
        let result = over(result);
        Self {
            receiver,
            arguments,
            result,
            ..self
        }
    }

    /// These with each reference type rewritten by `rewrite`.
    pub(in crate::checker) fn map(self, rewrite: &dyn Fn(RefType) -> RefType) -> Self {
        Self {
            receiver: self.receiver.map(rewrite),
            arguments: (self.arguments.into_iter())
                .map(|reference| reference.map(rewrite))
                .collect(),
            result: self.result.map(rewrite),
            ..self
        }
    }

    /// [`Self::map`] by a rewrite that may refuse a reference.
    ///
    /// # Errors
    ///
    /// What `rewrite` refuses.
    pub(in crate::checker) fn try_map(
        self,
        rewrite: &dyn Fn(RefType) -> Result<RefType, String>,
    ) -> Result<Self, String> {
        Ok(Self {
            receiver: self.receiver.map(rewrite).transpose()?,
            arguments: (self.arguments.into_iter())
                .map(|reference| reference.map(rewrite).transpose())
                .collect::<Result<_, _>>()?,
            result: self.result.map(rewrite).transpose()?,
            ..self
        })
    }

    /// The argument the implicit origin `index` is the own one of.
    pub(in crate::checker) fn owner(&self, index: u32) -> Option<CalleeArgument> {
        self.owners.get(&index).copied()
    }

    /// The implicit origin `argument`, typed `reference`, is lent at rather
    /// than checked against: its own.
    pub(in crate::checker) fn inferred_by(
        &self,
        ctx: &Context,
        argument: CalleeArgument,
        reference: &RefType,
    ) -> Option<u32> {
        match reference.origin.uncast(ctx).get(ctx) {
            OriginPayload::Implicit { depth: 0, index } if self.owner(*index) == Some(argument) => {
                Some(*index)
            }
            _ => None,
        }
    }

    /// Whether the callee reaches the regular argument at `index`, passed by
    /// `convention`, mutably. Only a `ref` whose own type is mutable
    /// (`ref[o] b` over `o: MutOrigin`) grants that: one whose mutability the
    /// call infers is an immutable access whatever it is passed, as at the
    /// pin, which runs `f(s, s)` over `f(ref b: String, c: String)`.
    pub(in crate::checker) fn writes_argument(
        &self,
        ctx: &Context,
        index: usize,
        convention: Option<ArgConvention>,
    ) -> bool {
        writes(
            ctx,
            convention,
            self.arguments.get(index).and_then(Option::as_ref),
        )
    }

    /// Whether the callee reaches its receiver, passed by `convention`,
    /// mutably ([`Self::writes_argument`]).
    pub(in crate::checker) fn writes_receiver(
        &self,
        ctx: &Context,
        convention: Option<ArgConvention>,
    ) -> bool {
        writes(ctx, convention, self.receiver.as_ref())
    }

    /// What the call bound before reading its operands, by implicit origin.
    pub(in crate::checker) const fn bound(&self) -> &HashMap<u32, OriginOperand> {
        &self.bound
    }

    /// Whether every place the `ref` result names is rooted at the callee's
    /// own `self` (`ref[self]`, `ref[origin_of(self.xs)]`, a projection such
    /// as `._get_owned_interior["element"]`, or a union of those).
    pub(in crate::checker) fn result_is_self_rooted(&self, ctx: &Context) -> bool {
        (self.result.as_ref())
            .is_some_and(|reference| self.is_self_rooted(ctx, reference.origin.uncast(ctx)))
    }

    /// The origin the `ref` result is at, at a receiver whose own is
    /// `receiver`.
    pub(in crate::checker) fn result_at(
        &self,
        ctx: &Context,
        receiver: OriginKey,
    ) -> Option<OriginKey> {
        let reference = self.result.as_ref()?;
        Some(substitute_implicit(
            ctx,
            reference.origin.uncast(ctx),
            &|index| (self.owner(index) == Some(CalleeArgument::Receiver)).then_some(receiver),
        ))
    }

    /// The `ref` result as the callee's body names it, the receiver's own
    /// origin `origin_of(self)`. Its mutability is unsolved where only its
    /// origin decides it: where it is an expression, or reads a parameter
    /// whose origin the arguments stand for.
    pub(in crate::checker) fn receiver_result(&self, ctx: &Context) -> Option<RefType> {
        let declared = self.result.as_ref()?;
        let receiver = (self.receiver.as_ref()).map_or_else(
            || OriginMutSlot::unsolved(ctx),
            |receiver| or_unsolved(ctx, receiver),
        );
        let origin = self.result_at(ctx, self_origin(ctx, receiver))?;
        let mutability = declared.origin.mutability(ctx)?;
        let decided = mutability.known().is_some()
            || (mutability.reads_binder(ctx) && names_parameter(ctx, origin));
        let mutability = if decided {
            mutability
        } else {
            OriginMutSlot::unsolved(ctx)
        };
        Some(RefType {
            referent: AstType::none(ctx).0,
            origin: mut_cast(ctx, origin, mutability),
            address_space: declared.address_space.clone(),
        })
    }

    /// The `ref` result a body returning it is judged by, `parameters` the
    /// owners its regular arguments are bound at and `receiver` its `self`'s:
    /// at the `place` of each argument its origin names, and of each other
    /// `ref` one whose own origin lies within that
    /// (`ref a: T, ref [a] b: T` under `-> ref [a] T`), whose operand the
    /// call already converted to it.
    pub(in crate::checker) fn body_result(
        &self,
        ctx: &Context,
        parameters: &[OwnerId],
        receiver: Option<OwnerId>,
        owner_place: &dyn Fn(OwnerId) -> OriginKey,
    ) -> Option<RefType> {
        let declared = self.result.as_ref()?;
        let place = |argument: CalleeArgument| {
            let root = match argument {
                CalleeArgument::Receiver => receiver?,
                CalleeArgument::Regular(at) => *parameters.get(at)?,
            };
            Some(owner_place(root))
        };
        let result = declared.origin.uncast(ctx);
        let named = substitute_implicit(ctx, result, &|index| place(self.owner(index)?));
        let within = (self.arguments.iter().enumerate())
            .filter(|(_, argument)| {
                (argument.as_ref())
                    .is_some_and(|argument| holds_field(ctx, argument.origin.uncast(ctx), result))
            })
            .filter_map(|(at, _)| place(CalleeArgument::Regular(at)));
        Some(at_origin(
            ctx,
            declared.clone(),
            union(ctx, std::iter::once(named).chain(within)),
        ))
    }

    /// These with each value parameter their origins read replaced by what
    /// `bound` binds it to ([`bind_origin_operands`]).
    pub(in crate::checker) fn with_operands(self, ctx: &Context, bound: &SolvedValues) -> Self {
        if bound.is_empty() {
            return self;
        }
        self.map(&|reference| {
            let origin = bind_origin_operands(ctx, reference.origin.uncast(ctx), bound);
            at_origin(ctx, reference, origin)
        })
    }

    /// Those of `signature`. A `ref` argument typed over an origin parameter
    /// `open` admits, or over the one a bare `ref` declares for it, infers
    /// that parameter. Each other mention of a parameter names what `bound`
    /// binds it to, else the arguments that infer it, else itself; one of a
    /// bare `ref`'s always names that argument.
    fn of_signature(
        ctx: &Context,
        signature: &Signature<'_>,
        open: &dyn Fn(ParamRef) -> bool,
        bound: BoundOriginParameters<'_>,
    ) -> Self {
        let typed: Vec<(CalleeArgument, &RefType, bool)> = (signature.receiver.iter())
            .map(|(reference, convention)| (CalleeArgument::Receiver, reference, *convention))
            .chain((signature.arguments.iter().enumerate()).filter_map(
                |(at, (reference, convention))| {
                    Some((
                        CalleeArgument::Regular(at),
                        reference.as_ref()?,
                        *convention,
                    ))
                },
            ))
            .map(|(argument, reference, convention)| {
                let clause = convention == Some(ArgConvention::Ref);
                (argument, reference, clause)
            })
            .collect();
        let params = signature.params.generator(ctx);
        let collector = (DeclaredParams::new(ctx, &params).params().iter())
            .find(|param| param.is_collector_origin())
            .and_then(DeclaredParam::origin_reference);
        let mut references = Self {
            collector,
            count: signature.implicit_origins,
            ..Self::default()
        };
        // An implicit origin is the argument's typed over it that is no
        // `ref`, or a bare `ref`'s own where none is.
        for clause in [false, true] {
            for (argument, reference, _) in typed.iter().filter(|(.., own)| *own == clause) {
                if let OriginPayload::Implicit { depth: 0, index } =
                    reference.origin.uncast(ctx).get(ctx)
                {
                    references.owners.entry(*index).or_insert(*argument);
                }
            }
        }
        let mut inferred = HashMap::<ParamRef, Vec<OriginKey>>::new();
        let mut own = Vec::new();
        for (argument, reference, _) in typed.iter().filter(|(.., clause)| *clause) {
            let OriginPayload::Binder(id) = reference.origin.uncast(ctx).get(ctx) else {
                continue;
            };
            let id = ParamRef::from(id);
            let infers = signature
                .bare_reference(ctx, &id)
                .map_or_else(|| open(id.clone()), |owner| owner == *argument);
            if infers {
                let origin = references.implicit(ctx, or_unsolved(ctx, reference));
                references.owners.insert(references.count - 1, *argument);
                inferred.entry(id).or_default().push(origin);
                own.push((*argument, origin));
            }
        }
        let receiver_mutability = (signature.receiver.as_ref()).map_or_else(
            || OriginMutSlot::unsolved(ctx),
            |(reference, _)| or_unsolved(ctx, reference),
        );
        let receiver = (references.owners.iter())
            .find(|(_, owner)| **owner == CalleeArgument::Receiver)
            .map(|(index, _)| *index)
            .map_or_else(
                || {
                    let origin = references.implicit(ctx, receiver_mutability.clone());
                    (references.owners).insert(references.count - 1, CalleeArgument::Receiver);
                    origin
                },
                |index| implicit_origin(ctx, 0, index, receiver_mutability.clone()),
            );
        let bound = |id| match signature.bare_reference(ctx, &id) {
            Some(_) => None,
            None => bound(id),
        };
        let mut over = |reference: &RefType, argument: Option<CalleeArgument>| {
            let inferring =
                (own.iter()).find(|(inferring, _)| argument.is_some_and(|at| at == *inferring));
            let origin = if let Some((_, origin)) = inferring {
                *origin
            } else {
                let origin = references.bind(ctx, reference.origin.uncast(ctx), &bound);
                let origin = substitute_origin_params(ctx, origin, &|id| {
                    (inferred.get(&id)).map(|origins| union(ctx, origins.iter().copied()))
                });
                rebase_self_origin(ctx, origin, receiver)
            };
            at_origin(ctx, reference.clone(), origin)
        };
        let mut arguments = vec![None; signature.arguments.len()];
        let mut receiver_reference = None;
        for (argument, reference, _) in typed.iter().filter(|(.., clause)| *clause) {
            let reference = over(reference, Some(*argument));
            match argument {
                CalleeArgument::Receiver => receiver_reference = Some(reference),
                CalleeArgument::Regular(at) => arguments[*at] = Some(reference),
            }
        }
        let result = (signature.result.as_ref()).map(|reference| over(reference, None));
        Self {
            receiver: receiver_reference,
            arguments,
            result,
            ..references
        }
    }

    fn is_self_rooted(&self, ctx: &Context, origin: OriginKey) -> bool {
        match root_and_path(ctx, origin.uncast(ctx)).0.get(ctx) {
            OriginPayload::Implicit { depth: 0, index } => {
                self.owner(*index) == Some(CalleeArgument::Receiver)
            }
            OriginPayload::Union(members) => {
                !members.is_empty()
                    && (members.iter()).all(|member| self.is_self_rooted(ctx, *member))
            }
            _ => false,
        }
    }

    /// One more implicit origin, as mutable as `mutability`.
    fn implicit(&mut self, ctx: &Context, mutability: OriginMutSlot) -> OriginKey {
        self.count += 1;
        implicit_origin(ctx, 0, self.count - 1, mutability)
    }

    /// `origin` with each origin parameter `bound` binds named as an implicit
    /// origin the call bound.
    fn bind(
        &mut self,
        ctx: &Context,
        origin: OriginKey,
        bound: BoundOriginParameters<'_>,
    ) -> OriginKey {
        let this = std::cell::RefCell::new(self);
        substitute_origin_params(ctx, origin, &|id| {
            let operand = bound(id)?;
            let mut this = this.borrow_mut();
            let mutability = (operand.mutability.clone())
                .or_else(|| operand.origin.mutability(ctx))
                .unwrap_or_else(|| OriginMutSlot::unsolved(ctx));
            let origin = this.implicit(ctx, mutability);
            let index = this.count - 1;
            this.bound.insert(index, operand);
            Some(origin)
        })
    }
}

/// Type each bare `ref` argument of the signature `types` and `spelled` over an
/// implicit origin of its own at a mutability its call lends, as a function type
/// spells it ([`ImplicitOrigins::with_bare_references`]), where a method types it
/// over the parameters of `declared` it declares (`x_is_mut`, `x_is_origin`).
///
/// # Errors
///
/// A reference the evaluator refuses.
pub(in crate::checker) fn infer_bare_references(
    ctx: &Context,
    (types, spelled): (&mut SignatureTypes, &mut SpelledContract),
    declared: &DeclaredParams<'_>,
) -> Result<(), String> {
    let mut own = ParameterEvaluator::new();
    let mut bare = false;
    for param in declared.params() {
        if !param.is_origin() || mojito_ast::ast::ref_binder_owner(&param.pog.name).is_none() {
            continue;
        }
        bare = true;
        let implicit = &mut spelled.origins.implicit_origins;
        let mutability = (param.declared_mutability(ctx))
            .filter(|declared| declared.known().is_some())
            .unwrap_or_else(|| OriginMutSlot::unsolved(ctx));
        let origin = implicit_origin(ctx, 0, *implicit, mutability);
        own.set_origin_binding(&param.param_id(), origin);
        *implicit += 1;
        if let Some(OriginMutSlot::Expr(read)) = param.declared_mutability(ctx)
            && let Some(binder) = read_binder(ctx, read)
        {
            let unsolved = OriginMutSlot::unsolved(ctx).argument(ctx);
            own.set_decl_binding(&binder.owner, binder.slot, unsolved);
        }
    }
    if !bare {
        return Ok(());
    }
    let inferred = |ty: &mut AstType| {
        let Some(reference) = ty.dyn_cast::<RefType>(ctx).map(|held| held.clone()) else {
            return Ok(());
        };
        let origin = Replacing::new(ctx, &own)
            .origin(reference.origin.uncast(ctx))
            .map_err(|error| error.to_string())?;
        let mutability = match reference.origin.mutability(ctx) {
            Some(OriginMutSlot::Expr(read)) => (own.rebound_param(ctx, read).ok())
                .and_then(|read| OriginMutSlot::of_argument(ctx, read)),
            _ => None,
        };
        let reference = match mutability {
            Some(mutability) => RefType {
                origin: mut_cast(ctx, origin, mutability),
                ..reference
            },
            None => at_origin(ctx, reference, origin),
        };
        *ty = AstType(reference.handle(ctx));
        Ok::<_, String>(())
    };
    for (ty, argument) in types.arguments.iter_mut().zip(&spelled.arguments) {
        if argument.convention == Some(ArgConvention::Ref) {
            inferred(ty)?;
        }
    }
    if spelled.returns_reference {
        types.result.as_mut().map_or(Ok(()), inferred)?;
    }
    Ok(())
}

/// How a view result and a transfer effect name `argument`, as mutable as
/// `mutability`, of the callable that declares them: the implicit origin at its
/// [`slot_index`], whether or not the signature gives the argument an implicit
/// origin of its own.
pub(in crate::checker) fn argument_slot(
    ctx: &Context,
    argument: CalleeArgument,
    mutability: OriginMutSlot,
) -> OriginKey {
    implicit_origin(ctx, 0, slot_index(argument), mutability)
}

/// The index of `argument`'s [`argument_slot`]: 0 for the receiver, and
/// `i + 1` for the `i`-th regular argument.
pub(in crate::checker) const fn slot_index(argument: CalleeArgument) -> u32 {
    match argument {
        CalleeArgument::Receiver => 0,
        CalleeArgument::Regular(at) => at as u32 + 1,
    }
}

/// The argument `origin` is the [`argument_slot`] of. `None` for any other
/// origin, a projection of a slot among them.
pub(in crate::checker) fn slot_argument(
    ctx: &Context,
    origin: OriginKey,
) -> Option<CalleeArgument> {
    match origin.get(ctx) {
        OriginPayload::Implicit { depth: 0, index: 0 } => Some(CalleeArgument::Receiver),
        OriginPayload::Implicit { depth: 0, index } => {
            Some(CalleeArgument::Regular(*index as usize - 1))
        }
        _ => None,
    }
}

/// `reference` at `origin`, as mutable as it is.
pub(in crate::checker) fn at_origin(
    ctx: &Context,
    reference: RefType,
    origin: OriginKey,
) -> RefType {
    RefType {
        origin: cast_to(ctx, origin, reference.origin.ty(ctx)),
        ..reference
    }
}

/// The signature [`CallReferences`] reads.
struct Signature<'s> {
    /// The receiver's `!lit.ref` type and convention, when it is taken by
    /// address.
    receiver: Option<(RefType, Option<ArgConvention>)>,
    /// Each regular argument's `!lit.ref` type, `None` for one typed by its
    /// value, and its convention.
    arguments: Vec<(Option<RefType>, Option<ArgConvention>)>,
    result: Option<RefType>,
    names: &'s [String],
    params: &'s TableParams,
    implicit_origins: u32,
}

impl Signature<'_> {
    /// The bare `ref` argument the origin parameter `id` is the implicit one
    /// of (`x_is_origin`).
    fn bare_reference(&self, ctx: &Context, id: &ParamRef) -> Option<CalleeArgument> {
        let params = self.params.generator(ctx);
        let params = DeclaredParams::new(ctx, &params);
        let owner = mojito_ast::ast::ref_binder_owner(&params.declaring(&id.id)?.pog.name)?;
        (self.names.iter())
            .position(|name| name == owner)
            .map(CalleeArgument::Regular)
            .or_else(|| (owner == "self").then_some(CalleeArgument::Receiver))
    }
}

/// Whether an argument passed by `convention`, of type `reference` when it is
/// a `ref` one, is reached mutably.
fn writes(ctx: &Context, convention: Option<ArgConvention>, reference: Option<&RefType>) -> bool {
    match convention {
        Some(ArgConvention::Mut) => true,
        Some(ArgConvention::Ref) => reference.is_some_and(|reference| reference.is_mutable(ctx)),
        _ => false,
    }
}

/// Whether `origin` names an origin parameter, whose own `mut=` a reference
/// over it reads.
fn names_parameter(ctx: &Context, origin: OriginKey) -> bool {
    match root_and_path(ctx, origin).0.get(ctx) {
        OriginPayload::Binder(_) | OriginPayload::OriginOf(_) => true,
        OriginPayload::MutCast(operand) => names_parameter(ctx, *operand),
        OriginPayload::Union(members) => {
            (members.iter()).any(|member| names_parameter(ctx, *member))
        }
        _ => false,
    }
}

/// Whether the place `origin` names is `allowed`'s or a field of it, each member
/// of a union one of the allowed ones.
fn holds_field(ctx: &Context, origin: OriginKey, allowed: OriginKey) -> bool {
    let (origin, allowed) = (origin.uncast(ctx), allowed.uncast(ctx));
    if order::same_origin(ctx, origin, allowed) {
        return !matches!(origin.get(ctx), OriginPayload::Unbound);
    }
    match (origin.get(ctx), allowed.get(ctx)) {
        (OriginPayload::Union(members), _) => {
            return (members.iter()).all(|member| holds_field(ctx, *member, allowed));
        }
        (_, OriginPayload::Union(allowed)) => {
            return (allowed.iter()).any(|allowed| holds_field(ctx, origin, *allowed));
        }
        _ => {}
    }
    let (root, path) = root_and_path(ctx, origin);
    !path.is_empty()
        && place_owner(ctx, root).is_none()
        && (path.iter()).all(|segment| matches!(segment, PayloadSeg::Field(_)))
        && holds_field(ctx, root, allowed)
}

/// How mutable `reference` is, unsolved where its type holds no mutability.
fn or_unsolved(ctx: &Context, reference: &RefType) -> OriginMutSlot {
    (reference.origin.mutability(ctx)).unwrap_or_else(|| OriginMutSlot::unsolved(ctx))
}

#[cfg(test)]
mod tests {
    use super::super::exclusivity::{ArgumentAccess, ArgumentSlot};
    use super::*;
    use crate::checker::Checker;
    use mojito_dialect::lit::origin::{owner_origin, step};
    use mojito_dialect::lit::signature::OriginAccessSet;
    use mojito_dialect::types::PayloadAddressSpace;

    /// Over `def f(mut self, x: Int, mut y: Int)`, whose `y` is its second
    /// regular argument and holds its second implicit origin, a contract's
    /// `*[0,1]` is the storage of `y`, where a view result's names `x`.
    #[test]
    fn a_contracts_implicit_root_is_the_storage_of_the_argument_it_belongs_to() {
        let ctx = &Context::new();
        let int = AstType::int(ctx).0;
        let over = |origin, mutable| RefType {
            referent: int,
            origin: mut_cast(ctx, origin, OriginMutSlot::Known(mutable)),
            address_space: PayloadAddressSpace::GENERIC,
        };
        let mutable = || OriginMutSlot::Known(true);
        let implicit = |index| implicit_origin(ctx, 0, index, mutable());
        let written = Some(ArgConvention::Mut);
        let signature = Signature {
            receiver: Some((over(implicit(0), true), written)),
            arguments: vec![(None, None), (Some(over(implicit(1), true)), written)],
            result: None,
            names: &["x".to_string(), "y".to_string()],
            params: &TableParams::empty(ctx),
            implicit_origins: 2,
        };
        let references = CallReferences::of_signature(ctx, &signature, &|_| true, &|_| None);
        let accesses = [
            (ArgumentSlot::Receiver, OwnerId(1)),
            (ArgumentSlot::Parameter(0), OwnerId(2)),
            (ArgumentSlot::Parameter(1), OwnerId(3)),
        ]
        .map(|(slot, owner)| ArgumentAccess {
            slot: Some(slot),
            own: vec![(owner_origin(ctx, owner, mutable()), true)],
            ..ArgumentAccess::default()
        });
        let checker = Checker::new(ctx);
        let below = |origin| step(ctx, origin, PayloadSeg::Field("items".to_string()));
        for (index, owner) in [(0, OwnerId(1)), (1, OwnerId(3))] {
            let root = implicit(index);
            let set = OriginAccessSet {
                root,
                accesses: vec![over(below(root), false).origin],
            };
            let set = checker.specialized_access_set(&set, &references, &accesses);
            let place = owner_origin(ctx, owner, mutable());
            assert!(set.storage);
            assert_eq!(set.root, [place]);
            assert_eq!(set.accesses, [(below(place), false)]);
        }
        let second = argument_slot(ctx, CalleeArgument::Regular(0), mutable());
        assert_eq!(second, implicit(1));
        assert_eq!(slot_argument(ctx, second), Some(CalleeArgument::Regular(0)));
        assert_eq!(slot_argument(ctx, below(second)), None);
    }
}
