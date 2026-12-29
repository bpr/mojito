//! The `ref` contracts a call through a function type or a method solves, read
//! from the `!lit.ref` types its signature holds.
//!
//! The type names each origin as upstream's does: the binder or origin a
//! clause names, or an implicit origin of the signature. A call's solve names
//! the argument slots instead ([`RefSig`]), so it reads the origins back here.

use super::{
    ArgConvention, FuncTy, HashMap, MethodSig, ParamDecl, ParamExpr, Ty, bind_origin_operands,
    sig_origin_has_bound,
};

use mojito_types::origin::{Mutability, Origin, RefSig, RefTy, SigOrigin};

/// The `ref` contract of each argument, and of the `ref` result.
#[derive(Debug, Default)]
pub(in crate::checker) struct CallableContracts {
    /// A method's receiver's. `None` for one that is no `ref`, and of a
    /// function type, which takes no receiver.
    pub receiver: Option<RefSig>,
    /// Each regular argument's. `None` for one that is no `ref`.
    pub params: Vec<Option<RefSig>>,
    pub result: Option<RefSig>,
}

impl CallableContracts {
    /// The contracts of the function type `func` over the parameters `decls`.
    pub(in crate::checker) fn of(func: &FuncTy, decls: &[ParamDecl]) -> Self {
        ContractScope {
            receiver: None,
            arguments: (0..func.params.len())
                .map(|at| func.ref_argument(at))
                .collect(),
            names: &func.names,
            decls,
        }
        .contracts((None, &func.conventions), func.ref_result())
    }

    /// The contracts of the method `sig`.
    pub(in crate::checker) fn of_method(sig: &MethodSig) -> Self {
        ContractScope {
            receiver: sig.receiver_ref.as_ref(),
            arguments: (0..sig.arguments.len())
                .map(|at| sig.ref_argument(at))
                .collect(),
            names: &sig.names,
            decls: sig.declared.decls(),
        }
        .contracts((sig.self_convention, &sig.conventions), sig.ref_result())
    }
}

/// `func` with each interior tag and element index its reference types name
/// a declared binder by replaced by the operand `bound` binds it to
/// ([`bind_ref_sig_operands`] over a signature's types).
pub(in crate::checker) fn bind_reference_operands(
    mut func: FuncTy,
    bound: &dyn Fn(usize) -> Option<ParamExpr>,
) -> FuncTy {
    rewrite_references(&mut func, &|reference| {
        let mut reference = reference.clone();
        bind_origin_operands(&mut reference.origin, bound);
        reference
    });
    func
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

/// The signature a contract's origins are read in.
struct ContractScope<'s> {
    /// The receiver's `!lit.ref` type, when it is taken by address.
    receiver: Option<&'s RefTy>,
    /// Each regular argument's `!lit.ref` type, `None` for one typed by its
    /// value.
    arguments: Vec<Option<&'s RefTy>>,
    names: &'s [String],
    decls: &'s [ParamDecl],
}

/// The argument of a signature an origin is the one of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Owner {
    Receiver,
    Argument(usize),
}

impl From<Owner> for SigOrigin {
    fn from(owner: Owner) -> Self {
        match owner {
            Owner::Receiver => Self::Self_,
            Owner::Argument(at) => Self::Param(at),
        }
    }
}

impl ContractScope<'_> {
    /// The contract of each `ref` argument, passed by `receiver`'s convention
    /// and by `regular`'s, and of the `ref` result `result`.
    fn contracts(
        &self,
        (receiver, regular): (Option<ArgConvention>, &[Option<ArgConvention>]),
        result: Option<&RefTy>,
    ) -> CallableContracts {
        let contract = |reference: Option<&RefTy>, convention, own| {
            reference
                .filter(|_| convention == Some(ArgConvention::Ref))
                .map(|reference| self.contract(reference, Some(own)))
        };
        CallableContracts {
            receiver: contract(self.receiver, receiver, Owner::Receiver),
            params: (self.arguments.iter().zip(regular).enumerate())
                .map(|(at, (reference, convention))| {
                    contract(*reference, *convention, Owner::Argument(at))
                })
                .collect(),
            result: result.map(|reference| self.contract(reference, None)),
        }
    }

    /// The contract of the reference type `reference`, the argument `own`'s
    /// or the result's.
    fn contract(&self, reference: &RefTy, own: Option<Owner>) -> RefSig {
        let origin = self.origin(&reference.origin, own);
        RefSig {
            mutability: contract_mutability(&reference.mutability, &origin),
            origin,
            address_space: reference.address_space.clone(),
        }
    }

    /// The origin `origin` names, an argument's by its slot. The argument
    /// `own`'s own is the one its call infers.
    fn origin(&self, origin: &Origin, own: Option<Owner>) -> SigOrigin {
        match origin {
            Origin::Implicit { depth: 0, index } => match self.implicit_owner(*index) {
                Some(owner) if Some(owner) == own => SigOrigin::Infer,
                Some(owner) => owner.into(),
                None => SigOrigin::Bound(origin.clone()),
            },
            Origin::Param(id) => self
                .bare_reference(*id)
                .filter(|owner| Some(*owner) != own)
                .map_or_else(|| SigOrigin::Bound(origin.clone()), SigOrigin::from),
            Origin::SelfParam => SigOrigin::Self_,
            Origin::Unbound => SigOrigin::Infer,
            Origin::Static => SigOrigin::Static,
            Origin::Untracked { mutable } => SigOrigin::Untracked { mutable: *mutable },
            Origin::UnsafeAny { mutable } => SigOrigin::UnsafeAny { mutable: *mutable },
            Origin::Projected(base, path) => {
                SigOrigin::Projected(Box::new(self.origin(base, own)), path.clone())
            }
            Origin::Union(members) => {
                SigOrigin::union(members.iter().map(|member| self.origin(member, own)))
            }
            other => SigOrigin::Bound(other.clone()),
        }
    }

    /// The bare `ref` argument the origin binder `id` is the implicit one of
    /// (`x_is_origin`).
    fn bare_reference(&self, id: mojito_types::origin::OriginParamId) -> Option<Owner> {
        let decl = self
            .decls
            .iter()
            .find(|decl| matches!(decl, ParamDecl::Origin { origin, .. } if *origin == id))?;
        let owner = mojito_ast::ast::ref_binder_owner(decl.name())?;
        (self.names.iter())
            .position(|name| name == owner)
            .map(Owner::Argument)
            .or_else(|| (owner == "self").then_some(Owner::Receiver))
    }

    /// The argument typed over the implicit origin `*[0,index]`.
    fn implicit_owner(&self, index: u32) -> Option<Owner> {
        let over = |reference: &RefTy| reference.origin == Origin::Implicit { depth: 0, index };
        if self.receiver.is_some_and(over) {
            return Some(Owner::Receiver);
        }
        (self.arguments.iter())
            .position(|argument| argument.is_some_and(over))
            .map(Owner::Argument)
    }
}

/// The mutability of a contract over `origin`: a fixed one, the `Bool`
/// binder deciding it, else the one its origin's argument lends.
fn contract_mutability(mutability: &Mutability, origin: &SigOrigin) -> Mutability {
    match mutability {
        Mutability::Param(_) if !sig_origin_has_bound(origin) => Mutability::unsolved(),
        Mutability::Expr(_) => Mutability::unsolved(),
        decided => decided.clone(),
    }
}
