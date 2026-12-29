//! The `ref` types of a call's callee, read as the call substitutes its
//! operands into them.
//!
//! A signature types each argument it takes by address, and its `ref` result,
//! as upstream's `!lit.ref<T, o>`, where `o` names the signature's implicit
//! origins and origin parameters. A call puts its operands' origins in those,
//! as upstream's `substituteImplicitOriginsIntoValues` does. An origin
//! parameter is deduced from the `ref` arguments typed over it, so it is
//! numbered here as one more implicit origin of each.

use super::{
    ArgConvention, FuncTy, HashMap, MethodSig, ParamDecl, Ty, rebase_self_origin,
    substitute_origin_params,
};

use mojito_types::origin::{
    Mutability, Origin, OriginParamId, OriginPlace, OriginSeg, OwnerId, RefTy,
};
use mojito_types::param_expr::ParamBindings;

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
    pub origin: Origin,
    /// How mutable the call lends it. `None` where the origin itself decides.
    pub mutability: Option<Mutability>,
}

/// What a call binds an origin parameter of its callee to before its
/// operands are read; `None` for one it does not.
pub(in crate::checker) type BoundOriginParameters<'b> =
    &'b dyn Fn(OriginParamId) -> Option<OriginOperand>;

/// The `!lit.ref` type of each `ref` argument of a call's callee, and of its
/// `ref` result, every origin the callee declares named as an implicit one.
#[derive(Debug, Clone, Default)]
pub(in crate::checker) struct CallReferences {
    /// A `ref` receiver's.
    pub receiver: Option<RefTy>,
    /// Each regular argument's. `None` for one that is no `ref`.
    pub arguments: Vec<Option<RefTy>>,
    pub result: Option<RefTy>,
    /// The argument each implicit origin is the own one of.
    owners: HashMap<u32, CalleeArgument>,
    /// What the call bound an implicit origin to that is an origin
    /// parameter's.
    bound: HashMap<u32, OriginOperand>,
    /// How many implicit origins there are.
    count: u32,
}

impl CallReferences {
    /// Those of the function type `func` over the parameters `decls`
    /// ([`Self::of_signature`]).
    pub(in crate::checker) fn of(
        func: &FuncTy,
        decls: &[ParamDecl],
        open: &dyn Fn(OriginParamId) -> bool,
        bound: BoundOriginParameters<'_>,
    ) -> Self {
        let arguments = (0..func.params.len())
            .map(|at| {
                (
                    func.ref_argument(at),
                    func.conventions.get(at).copied().flatten(),
                )
            })
            .collect();
        Self::of_signature(
            &Signature {
                receiver: None,
                arguments,
                result: func.ref_result(),
                names: &func.names,
                decls,
                implicit_origins: func.implicit_origins,
            },
            open,
            bound,
        )
    }

    /// Those of the method `sig` ([`Self::of_signature`]).
    pub(in crate::checker) fn of_method(
        sig: &MethodSig,
        open: &dyn Fn(OriginParamId) -> bool,
        bound: BoundOriginParameters<'_>,
    ) -> Self {
        let arguments = (0..sig.arguments.len())
            .map(|at| {
                (
                    sig.ref_argument(at),
                    sig.conventions.get(at).copied().flatten(),
                )
            })
            .collect();
        Self::of_signature(
            &Signature {
                receiver: (sig.receiver_ref.as_ref())
                    .map(|reference| (reference, sig.self_convention)),
                arguments,
                result: sig.ref_result(),
                names: &sig.names,
                decls: sig.declared.decls(),
                implicit_origins: sig.implicit_origins,
            },
            open,
            bound,
        )
    }

    /// These with each origin parameter still named bound to what `bound`
    /// binds it to.
    pub(in crate::checker) fn binding(mut self, bound: BoundOriginParameters<'_>) -> Self {
        let (receiver, arguments, result) = (
            self.receiver.take(),
            std::mem::take(&mut self.arguments),
            self.result.take(),
        );
        let mut over = |reference: RefTy| RefTy {
            origin: self.bind(&reference.origin, bound),
            ..reference
        };
        let receiver = receiver.map(&mut over);
        let arguments = (arguments.into_iter())
            .map(|reference| reference.map(&mut over))
            .collect();
        let result = result.map(&mut over);
        Self {
            receiver,
            arguments,
            result,
            ..self
        }
    }

    /// These with each reference type rewritten by `rewrite`.
    pub(in crate::checker) fn map(self, rewrite: &dyn Fn(RefTy) -> RefTy) -> Self {
        Self {
            receiver: self.receiver.map(rewrite),
            arguments: (self.arguments.into_iter())
                .map(|reference| reference.map(rewrite))
                .collect(),
            result: self.result.map(rewrite),
            ..self
        }
    }

    /// The argument the implicit origin `index` is the own one of.
    pub(in crate::checker) fn owner(&self, index: u32) -> Option<CalleeArgument> {
        self.owners.get(&index).copied()
    }

    /// The implicit origin `argument`, typed `reference`, is lent at rather
    /// than checked against: its own.
    pub(in crate::checker) fn inferred_by(
        &self,
        argument: CalleeArgument,
        reference: &RefTy,
    ) -> Option<u32> {
        match reference.origin {
            Origin::Implicit { depth: 0, index } if self.owner(index) == Some(argument) => {
                Some(index)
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
        index: usize,
        convention: Option<ArgConvention>,
    ) -> bool {
        writes(
            convention,
            self.arguments.get(index).and_then(Option::as_ref),
        )
    }

    /// Whether the callee reaches its receiver, passed by `convention`,
    /// mutably ([`Self::writes_argument`]).
    pub(in crate::checker) fn writes_receiver(&self, convention: Option<ArgConvention>) -> bool {
        writes(convention, self.receiver.as_ref())
    }

    /// What the call bound before reading its operands, by implicit origin.
    pub(in crate::checker) const fn bound(&self) -> &HashMap<u32, OriginOperand> {
        &self.bound
    }

    /// Whether every place the `ref` result names is rooted at the callee's
    /// own `self` (`ref[self]`, `ref[origin_of(self.xs)]`, a projection such
    /// as `._get_owned_interior["element"]`, or a union of those).
    pub(in crate::checker) fn result_is_self_rooted(&self) -> bool {
        (self.result.as_ref()).is_some_and(|reference| self.is_self_rooted(&reference.origin))
    }

    /// The origin the `ref` result is at, at a receiver whose own is
    /// `receiver`.
    pub(in crate::checker) fn result_at(&self, receiver: &Origin) -> Option<Origin> {
        let reference = self.result.as_ref()?;
        Some(reference.origin.substitute_implicit(&|index| {
            (self.owner(index) == Some(CalleeArgument::Receiver)).then(|| receiver.clone())
        }))
    }

    /// The `ref` result as the callee's body names it, the receiver's own
    /// origin `origin_of(self)`. Its mutability is unsolved where only its
    /// origin decides it: where it is an expression, or reads a parameter
    /// whose origin the arguments stand for.
    pub(in crate::checker) fn receiver_result(&self) -> Option<RefTy> {
        let declared = self.result.as_ref()?;
        let origin = self.result_at(&Origin::SelfParam)?;
        let mutability = match &declared.mutability {
            Mutability::Param(_) if !names_parameter(&origin) => Mutability::unsolved(),
            Mutability::Expr(_) => Mutability::unsolved(),
            decided => decided.clone(),
        };
        Some(RefTy {
            referent: Ty::none(),
            origin,
            mutability,
            address_space: declared.address_space.clone(),
        })
    }

    /// The `ref` result a body returning it is judged by, `parameters` the
    /// owners its regular arguments are bound at and `receiver` its `self`'s:
    /// at the place of each argument its origin names, and of each other
    /// `ref` one whose own origin lies within that
    /// (`ref a: T, ref [a] b: T` under `-> ref [a] T`), whose operand the
    /// call already converted to it.
    pub(in crate::checker) fn body_result(
        &self,
        parameters: &[OwnerId],
        receiver: Option<OwnerId>,
    ) -> Option<RefTy> {
        let declared = self.result.as_ref()?;
        let place = |argument: CalleeArgument| {
            let root = match argument {
                CalleeArgument::Receiver => receiver?,
                CalleeArgument::Regular(at) => *parameters.get(at)?,
            };
            Some(Origin::Place(OriginPlace {
                root,
                path: Vec::new(),
            }))
        };
        let named = (declared.origin).substitute_implicit(&|index| place(self.owner(index)?));
        let within = (self.arguments.iter().enumerate())
            .filter(|(_, argument)| {
                (argument.as_ref())
                    .is_some_and(|argument| holds_field(&argument.origin, &declared.origin))
            })
            .filter_map(|(at, _)| place(CalleeArgument::Regular(at)));
        Some(RefTy {
            origin: Origin::union(std::iter::once(named).chain(within)),
            ..declared.clone()
        })
    }

    /// These with each value parameter their origins read replaced by what
    /// `bound` binds it to ([`super::bind_origin_operands`]).
    pub(in crate::checker) fn with_operands(self, bound: &ParamBindings) -> Self {
        if bound.is_empty() {
            return self;
        }
        self.map(&|reference| RefTy {
            origin: super::bind_origin_operands(&reference.origin, bound),
            ..reference
        })
    }

    /// Those of `signature`. A `ref` argument typed over an origin parameter
    /// `open` admits, or over the one a bare `ref` declares for it, infers
    /// that parameter. Each other mention of a parameter names what `bound`
    /// binds it to, else the arguments that infer it, else itself; one of a
    /// bare `ref`'s always names that argument.
    fn of_signature(
        signature: &Signature<'_>,
        open: &dyn Fn(OriginParamId) -> bool,
        bound: BoundOriginParameters<'_>,
    ) -> Self {
        let typed: Vec<(CalleeArgument, &RefTy, bool)> = (signature.receiver)
            .map(|(reference, convention)| (CalleeArgument::Receiver, reference, convention))
            .into_iter()
            .chain((signature.arguments.iter().enumerate()).filter_map(
                |(at, (reference, convention))| {
                    Some((CalleeArgument::Regular(at), (*reference)?, *convention))
                },
            ))
            .map(|(argument, reference, convention)| {
                let clause = convention == Some(ArgConvention::Ref);
                (argument, reference, clause)
            })
            .collect();
        let mut references = Self {
            count: signature.implicit_origins,
            ..Self::default()
        };
        // An implicit origin is the argument's typed over it that is no
        // `ref`, or a bare `ref`'s own where none is.
        for clause in [false, true] {
            for (argument, reference, _) in typed.iter().filter(|(.., own)| *own == clause) {
                if let Origin::Implicit { depth: 0, index } = reference.origin {
                    references.owners.entry(index).or_insert(*argument);
                }
            }
        }
        let mut inferred = HashMap::<OriginParamId, Vec<Origin>>::new();
        let mut own = Vec::new();
        for (argument, reference, _) in typed.iter().filter(|(.., clause)| *clause) {
            let Origin::Param(id) = reference.origin else {
                continue;
            };
            let infers = signature
                .bare_reference(id)
                .map_or_else(|| open(id), |owner| owner == *argument);
            if infers {
                let origin = references.implicit();
                references.owners.insert(references.count - 1, *argument);
                inferred.entry(id).or_default().push(origin.clone());
                own.push((*argument, origin));
            }
        }
        let receiver = (references.owners.iter())
            .find(|(_, owner)| **owner == CalleeArgument::Receiver)
            .map(|(index, _)| *index)
            .map_or_else(
                || {
                    let origin = references.implicit();
                    (references.owners).insert(references.count - 1, CalleeArgument::Receiver);
                    origin
                },
                |index| Origin::Implicit { depth: 0, index },
            );
        let bound = |id| (signature.bare_reference(id).is_none().then(|| bound(id))).flatten();
        let mut over = |reference: &RefTy, argument: Option<CalleeArgument>| {
            let inferring =
                (own.iter()).find(|(inferring, _)| argument.is_some_and(|at| at == *inferring));
            RefTy {
                origin: inferring.map_or_else(
                    || {
                        let origin = references.bind(&reference.origin, &bound);
                        let origin = substitute_origin_params(origin, &|id| {
                            inferred.get(&id).cloned().map(Origin::union)
                        });
                        rebase_self_origin(&origin, &receiver)
                    },
                    |(_, origin)| origin.clone(),
                ),
                ..reference.clone()
            }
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
        let result = signature.result.map(|reference| over(reference, None));
        Self {
            receiver: receiver_reference,
            arguments,
            result,
            ..references
        }
    }

    fn is_self_rooted(&self, origin: &Origin) -> bool {
        match origin {
            Origin::Implicit { depth: 0, index } => {
                self.owner(*index) == Some(CalleeArgument::Receiver)
            }
            Origin::Projected(base, _) => self.is_self_rooted(base),
            Origin::Union(members) => {
                !members.is_empty() && members.iter().all(|member| self.is_self_rooted(member))
            }
            _ => false,
        }
    }

    /// One more implicit origin.
    const fn implicit(&mut self) -> Origin {
        self.count += 1;
        Origin::Implicit {
            depth: 0,
            index: self.count - 1,
        }
    }

    /// `origin` with each origin parameter `bound` binds named as an implicit
    /// origin the call bound.
    fn bind(&mut self, origin: &Origin, bound: BoundOriginParameters<'_>) -> Origin {
        let this = std::cell::RefCell::new(self);
        substitute_origin_params(origin.clone(), &|id| {
            let operand = bound(id)?;
            let mut this = this.borrow_mut();
            let origin = this.implicit();
            let index = this.count - 1;
            this.bound.insert(index, operand);
            Some(origin)
        })
    }
}

/// Type each bare `ref` argument of `func` over an implicit origin of its own
/// at a mutability its call lends, as a function type spells it
/// ([`ImplicitOrigins::with_bare_references`]), where a method types it over
/// the binders of `decls` it declares (`x_is_mut`, `x_is_origin`).
pub(in crate::checker) fn infer_bare_references(func: &mut FuncTy, decls: &[ParamDecl]) {
    let mut origins = HashMap::new();
    let mut mutabilities = mojito_types::param_expr::ParamBindings::new();
    for decl in decls {
        let ParamDecl::Origin {
            origin, mutability, ..
        } = decl
        else {
            continue;
        };
        if mojito_ast::ast::ref_binder_owner(decl.name()).is_none() {
            continue;
        }
        origins.insert(
            origin.0,
            Origin::Implicit {
                depth: 0,
                index: func.implicit_origins,
            },
        );
        func.implicit_origins += 1;
        if let mojito_types::types::OriginMutability::Binder(binder) = mutability {
            mutabilities.bind(binder.id.clone(), Mutability::unsolved().mut_argument());
        }
    }
    if origins.is_empty() {
        return;
    }
    let context = mojito_types::param_expr::ParamContext::shared();
    rewrite_references(func, &|reference| RefTy {
        origin: reference.origin.substitute_params(&origins),
        mutability: reference
            .mutability
            .replaced(|argument| context.replace(argument, &mutabilities).ok()),
        ..reference.clone()
    });
}

/// Replace each `ref` argument's `!lit.ref` type of `func`, and its `ref`
/// result's.
fn rewrite_references(func: &mut FuncTy, rewrite: &dyn Fn(&RefTy) -> RefTy) {
    for at in 0..func.params.len() {
        if let Some(ty) = func.ref_argument(at).map(rewrite) {
            func.params[at] = Ty::lit_ref(ty);
        }
    }
    if let Some(ty) = func.ref_result().map(rewrite) {
        func.ret = Ty::lit_ref(ty);
    }
}

/// The signature [`CallReferences`] reads.
struct Signature<'s> {
    /// The receiver's `!lit.ref` type and convention, when it is taken by
    /// address.
    receiver: Option<(&'s RefTy, Option<ArgConvention>)>,
    /// Each regular argument's `!lit.ref` type, `None` for one typed by its
    /// value, and its convention.
    arguments: Vec<(Option<&'s RefTy>, Option<ArgConvention>)>,
    result: Option<&'s RefTy>,
    names: &'s [String],
    decls: &'s [ParamDecl],
    implicit_origins: u32,
}

impl Signature<'_> {
    /// The bare `ref` argument the origin parameter `id` is the implicit one
    /// of (`x_is_origin`).
    fn bare_reference(&self, id: OriginParamId) -> Option<CalleeArgument> {
        let decl = self
            .decls
            .iter()
            .find(|decl| matches!(decl, ParamDecl::Origin { origin, .. } if *origin == id))?;
        let owner = mojito_ast::ast::ref_binder_owner(decl.name())?;
        (self.names.iter())
            .position(|name| name == owner)
            .map(CalleeArgument::Regular)
            .or_else(|| (owner == "self").then_some(CalleeArgument::Receiver))
    }
}

/// Whether an argument passed by `convention`, of type `reference` when it is
/// a `ref` one, is reached mutably.
fn writes(convention: Option<ArgConvention>, reference: Option<&RefTy>) -> bool {
    match convention {
        Some(ArgConvention::Mut) => true,
        Some(ArgConvention::Ref) => {
            reference.is_some_and(|reference| reference.mutability == Mutability::Mutable)
        }
        _ => false,
    }
}

/// Whether `origin` names an origin parameter, whose own `mut=` a reference
/// over it reads.
fn names_parameter(origin: &Origin) -> bool {
    match origin {
        Origin::Param(_) | Origin::Of(_) => true,
        Origin::Projected(base, _) | Origin::MutCast(base, _) => names_parameter(base),
        Origin::Union(members) => members.iter().any(names_parameter),
        _ => false,
    }
}

/// Whether `origin` is `allowed` or a field of it, each member of a union
/// one of the allowed ones.
fn holds_field(origin: &Origin, allowed: &Origin) -> bool {
    if origin == allowed {
        return *origin != Origin::Unbound;
    }
    match (origin, allowed) {
        (Origin::Union(members), _) => members.iter().all(|member| holds_field(member, allowed)),
        (_, Origin::Union(allowed)) => allowed.iter().any(|allowed| holds_field(origin, allowed)),
        (Origin::Projected(base, path), _) => {
            path.iter()
                .all(|segment| matches!(segment, OriginSeg::Field(_)))
                && holds_field(base, allowed)
        }
        _ => false,
    }
}
