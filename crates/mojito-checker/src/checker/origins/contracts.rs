//! The `ref` contracts a call through a function type solves, read from the
//! `!lit.ref` types its signature holds.
//!
//! The type names each origin as upstream's does: the binder or origin a
//! clause names, or an implicit origin of the signature. A call's solve names
//! the argument slots instead ([`RefSig`]), so it reads the origins back here.

use super::{
    ArgConvention, FuncTy, HashMap, ParamDecl, ParamExpr, Ty, bind_origin_operands,
    sig_origin_has_bound, unsolved_mutability,
};

use mojito_types::origin::{Mutability, Origin, RefSig, RefTy, SigMutability, SigOrigin};

/// Each regular argument's `ref` contract and the `ref` result's.
#[derive(Debug, Default)]
pub(in crate::checker) struct CallableContracts {
    /// `None` for an argument that is no `ref`.
    pub params: Vec<Option<RefSig>>,
    pub result: Option<RefSig>,
}

impl CallableContracts {
    /// The contracts of the function type `func` over the parameters `decls`.
    pub(in crate::checker) fn of(func: &FuncTy, decls: &[ParamDecl]) -> Self {
        let scope = ContractScope { func, decls };
        Self {
            params: (0..func.params.len())
                .map(|at| {
                    func.ref_argument(at)
                        .filter(|_| func.conventions.get(at) == Some(&Some(ArgConvention::Ref)))
                        .map(|reference| scope.contract(reference, Some(at)))
                })
                .collect(),
            result: func
                .ref_result()
                .map(|reference| scope.contract(reference, None)),
        }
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
            mutabilities.bind(binder.id.clone(), unsolved_mutability().mut_argument());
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
    func: &'s FuncTy,
    decls: &'s [ParamDecl],
}

impl ContractScope<'_> {
    /// The contract of the reference type `reference`, the `own`-th
    /// argument's or the result's.
    fn contract(&self, reference: &RefTy, own: Option<usize>) -> RefSig {
        let origin = self.origin(&reference.origin, own);
        RefSig {
            mutability: self.mutability(&reference.mutability, &origin),
            origin,
            address_space: reference.address_space.clone(),
        }
    }

    /// The origin `origin` names, an argument's by its slot. The `own`-th
    /// argument's own is the one its call infers.
    fn origin(&self, origin: &Origin, own: Option<usize>) -> SigOrigin {
        match origin {
            Origin::Implicit { depth: 0, index } => match self.func.implicit_owner(*index) {
                Some(owner) if Some(owner) == own => SigOrigin::Infer,
                Some(owner) => SigOrigin::Param(owner),
                None => SigOrigin::Bound(origin.clone()),
            },
            Origin::Param(id) => self
                .bare_reference(*id)
                .filter(|owner| Some(*owner) != own)
                .map_or_else(|| SigOrigin::Bound(origin.clone()), SigOrigin::Param),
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

    /// The mutability of a contract over `origin`: a fixed one, the `Bool`
    /// binder deciding it by its declared index, else the one its origin's
    /// argument lends.
    fn mutability(&self, mutability: &Mutability, origin: &SigOrigin) -> SigMutability {
        match mutability {
            Mutability::Immutable => SigMutability::Immutable,
            Mutability::Mutable => SigMutability::Mutable,
            Mutability::Param(binder) if sig_origin_has_bound(origin) => self
                .decls
                .iter()
                .filter(|decl| !decl.is_pack_list())
                .position(|decl| *decl.id() == binder.id)
                .map_or(SigMutability::Infer, SigMutability::BoolParam),
            Mutability::Param(_) | Mutability::Expr(_) => SigMutability::Infer,
        }
    }

    /// The bare `ref` argument the origin binder `id` is the implicit one of
    /// (`x_is_origin`).
    fn bare_reference(&self, id: mojito_types::origin::OriginParamId) -> Option<usize> {
        let decl = self
            .decls
            .iter()
            .find(|decl| matches!(decl, ParamDecl::Origin { origin, .. } if *origin == id))?;
        let owner = mojito_ast::ast::ref_binder_owner(decl.name())?;
        self.func.names.iter().position(|name| name == owner)
    }
}
