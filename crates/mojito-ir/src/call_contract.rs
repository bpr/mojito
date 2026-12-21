//! The parameters a call binds its arguments to, and which of them take
//! ownership.
//!
//! Upstream's `lit.call` carries its callee's argument conventions; MIR's
//! calls and the dialects' ops name a callee instead, a declared
//! function, a trait requirement, or a `def(...)` bound's signature
//! ([`Callee`]), whose [`ParameterContract`] binds each argument
//! ([`ArgumentBinding`]). An argument a `var` or `deinit` parameter takes
//! ([`owned_convention`]) ends an owned register ([`owned_register`]), as
//! both MIR's and the dialects' lifetime checks read it.

use crate::value::{MirWitness, Reg};
use mojito_ast::ast::ArgConvention;
use mojito_ast::call::{CallLayout, LayoutSlot};
use mojito_checked::declaration::{FunctionDeclaration, TraitRequirement};
use mojito_checked::declarations::{Declarations, receiver_value_ty};
use mojito_symbol::symbol::is_callable_contract_dispatch;
use mojito_types::types::{FuncTy, Ty, TyKind};
use std::collections::HashMap;
use std::hash::BuildHasher;

/// What a call binds: a declared function, a requirement a call through
/// a trait bound selects, or the one `__call__` requirement of a
/// `def(...)` bound, which its signature spells.
#[derive(Clone, Copy)]
pub enum Callee<'a> {
    Declared(&'a FunctionDeclaration),
    Required(&'a TraitRequirement),
    Contract(&'a FuncTy),
}

impl<'a> Callee<'a> {
    /// The declaration a direct call of `callee` binds.
    pub fn direct(declarations: &'a Declarations, callee: &str) -> Option<Self> {
        declarations.function(callee).map(Self::Declared)
    }

    /// The callee a method, operator, or subscript call of `target` binds
    /// over a receiver of type `receiver`: its declaration, or for a call
    /// through a bound, the requirement the bound trait or a parent
    /// declares. The bound is the one the call records it was selected
    /// through (`refined_bound`, upstream's downcast receiver), else the
    /// receiver type parameter's own, or its `def(...)` bound.
    pub fn resolve(
        declarations: &'a Declarations,
        target: &str,
        receiver: Option<&'a Ty>,
        refined_bound: Option<&[String]>,
    ) -> Option<Self> {
        declarations
            .function(target)
            .map(Self::Declared)
            .or_else(|| {
                declarations
                    .call_requirement(target, receiver, refined_bound)
                    .map(Self::Required)
            })
            .or_else(|| callable_bound_requirement(receiver?, target).map(Self::Contract))
    }

    /// The requirement a `call.param` of `witness` binds.
    pub fn witness(declarations: &'a Declarations, witness: &MirWitness) -> Option<Self> {
        declarations
            .witness_requirement(&witness.trait_name, &witness.requirement)
            .map(Self::Required)
    }

    /// The parameters the call binds its arguments to.
    pub fn contract(self) -> ParameterContract<'a> {
        match self {
            Self::Declared(declaration) => declaration.into(),
            Self::Required(requirement) => requirement.into(),
            Self::Contract(function) => function.into(),
        }
    }

    /// The receiver convention a declaration or a requirement declares; a
    /// function type's callee is no receiver.
    pub const fn receiver_convention(self) -> Option<ArgConvention> {
        match self {
            Self::Declared(declaration) => declaration.receiver_convention,
            Self::Required(requirement) => requirement.receiver_convention,
            Self::Contract(_) => None,
        }
    }
}

/// A call receiver's type: the value its operand passes, the referent of
/// a reference, as upstream's call reads its receiver operand's SSA type.
pub fn receiver_ty<S: BuildHasher>(
    receiver: Reg,
    register_types: &HashMap<u32, Ty, S>,
) -> Option<&Ty> {
    register_types.get(&receiver.0).map(receiver_value_ty)
}

/// The parameters a call binds its arguments to, as a declaration, a
/// requirement, or a function type spells them.
pub struct ParameterContract<'c> {
    pub names: &'c [String],
    pub types: &'c [Ty],
    pub conventions: &'c [Option<ArgConvention>],
    /// The first positional argument the variadic collector takes.
    pub collector: Option<usize>,
    /// The convention the variadic collector takes its arguments by.
    pub collector_convention: Option<ArgConvention>,
    /// Whether a keyword collector (`var **kwargs`) takes every keyword
    /// argument naming no parameter; Mojo's is always owned.
    pub keyword_collector: bool,
    /// The operand layout a call passes ([`CallLayout`]).
    pub layout: CallLayout,
}

impl<'c> From<&'c FunctionDeclaration> for ParameterContract<'c> {
    fn from(declaration: &'c FunctionDeclaration) -> Self {
        Self {
            names: &declaration.param_names,
            types: &declaration.param_types,
            conventions: &declaration.param_conventions,
            collector: declaration.variadic_index,
            collector_convention: declaration.variadic_convention,
            keyword_collector: declaration.kw_variadic.is_some(),
            layout: declaration.call_layout(),
        }
    }
}

impl<'c> From<&'c TraitRequirement> for ParameterContract<'c> {
    fn from(requirement: &'c TraitRequirement) -> Self {
        Self {
            names: &requirement.param_names,
            types: &requirement.param_types,
            conventions: &requirement.param_conventions,
            collector: requirement.variadic_index,
            collector_convention: requirement.variadic_convention,
            keyword_collector: requirement.kw_variadic.is_some(),
            layout: requirement.call_layout(),
        }
    }
}

impl<'c> From<&'c FuncTy> for ParameterContract<'c> {
    fn from(function: &'c FuncTy) -> Self {
        let collector = function
            .variadic
            .as_ref()
            .map(|_| function.keyword_only.unwrap_or(function.params.len()));
        Self {
            names: &function.names,
            types: &function.params,
            conventions: &function.conventions,
            collector,
            collector_convention: collector
                .and_then(|slot| function.conventions.get(slot).copied().flatten()),
            keyword_collector: function.kw_variadic.is_some(),
            layout: function.call_layout(),
        }
    }
}

impl ParameterContract<'_> {
    /// Whether parameter `slot` takes ownership of its argument: a `var` or
    /// `deinit` convention, upstream's owned argument conventions.
    pub fn consumes(&self, slot: usize) -> bool {
        owned_convention(self.conventions.get(slot).copied().flatten())
    }

    /// Whether the argument `binding` binds is one its parameter takes
    /// ownership of.
    pub fn consumes_binding(&self, binding: ArgumentBinding) -> bool {
        match binding {
            ArgumentBinding::Slot(slot) => self.consumes(slot),
            ArgumentBinding::Collector => owned_convention(self.collector_convention),
            ArgumentBinding::Unbound => self.keyword_collector,
        }
    }

    /// The parameter each of `count` arguments binds: the slot of its
    /// position in the callee's layout, the spread pack at `spread` the
    /// positional collector, and the keyword collector's operand that
    /// collector. An operand past the layout, of a call whose overflow is
    /// not yet collected, binds the positional collector from its first
    /// slot on.
    pub fn bind_arguments(&self, count: usize, spread: Option<usize>) -> Vec<ArgumentBinding> {
        (0..count)
            .map(|index| match self.layout.slot(index) {
                _ if spread == Some(index) => ArgumentBinding::Collector,
                Some(LayoutSlot::Regular(slot)) => ArgumentBinding::Slot(slot),
                Some(LayoutSlot::Variadic) => ArgumentBinding::Collector,
                Some(LayoutSlot::KwVariadic) => ArgumentBinding::Unbound,
                None if self.collector.is_some_and(|collector| index >= collector) => {
                    ArgumentBinding::Collector
                }
                None => ArgumentBinding::Slot(index),
            })
            .collect()
    }

    /// Whether the call takes ownership of an argument bound by `binding`,
    /// passed by address when `placed`: one bound by value to an owned
    /// parameter, or with `collectors` to an owned collector.
    pub fn takes(&self, binding: ArgumentBinding, placed: bool, collectors: bool) -> bool {
        !placed
            && (collectors || matches!(binding, ArgumentBinding::Slot(_)))
            && self.consumes_binding(binding)
    }
}

/// The parameter an argument binds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArgumentBinding {
    /// The parameter at this slot.
    Slot(usize),
    /// The variadic collector.
    Collector,
    /// A keyword naming no declared parameter (a keyword collector's).
    Unbound,
}

/// Whether a register of type `ty` holds an owned value whose end matters.
///
/// It is no reference, no compile-time-only value (a parameter list, a
/// trait, a type), no function value, which owns nothing (upstream passes
/// a thin one as a register-passable trivial value and a closure is a
/// struct of pointers), and a type whose drop runs code.
pub fn owned_register(ty: &Ty, declarations: &Declarations) -> bool {
    let untracked = matches!(
        ty.kind(),
        TyKind::Ref(_)
            | TyKind::ParamList(_)
            | TyKind::AnyTrait(_)
            | TyKind::AnyStruct(_)
            | TyKind::Trait(_)
            | TyKind::TypeType
    ) || ty.is_runtime_function();
    !untracked && !declarations.drop_runs_no_code(ty)
}

/// Whether `convention` takes ownership of its argument.
pub const fn owned_convention(convention: Option<ArgConvention>) -> bool {
    matches!(convention, Some(ArgConvention::Var | ArgConvention::Deinit))
}

/// The signature a call through a value of type `ty` binds: a function
/// type, generic or not, or a type parameter's callable bound.
pub fn callable_contract(ty: &Ty) -> Option<&FuncTy> {
    match ty.kind() {
        TyKind::Param {
            callable_bound: Some(bound),
            ..
        } => callable_contract(bound),
        kind => kind.callable(),
    }
}

/// The signature a call of `target` on a receiver of type `receiver`
/// binds when it calls a `def(...)` bound's `__call__` requirement, over
/// a generic bound's own binders; `None` for any other call.
pub fn callable_bound_requirement<'t>(receiver: &'t Ty, target: &str) -> Option<&'t FuncTy> {
    if !is_callable_contract_dispatch(target) {
        return None;
    }
    match peel_refs(receiver).kind() {
        TyKind::Param {
            callable_bound: Some(bound),
            ..
        } => match bound.kind() {
            TyKind::Func(function) => Some(function),
            TyKind::GenericFunc(generic) => Some(&generic.func),
            _ => None,
        },
        _ => None,
    }
}

fn peel_refs(ty: &Ty) -> &Ty {
    match ty.kind() {
        TyKind::Ref(reference) => peel_refs(&reference.referent),
        _ => ty,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_types::symbol_ref::SymbolRef;

    #[test]
    fn compile_time_values_and_thin_functions_are_not_owned() {
        let declarations = Declarations::default();
        let struct_ty = Ty::new(TyKind::Struct(SymbolRef::new("S"), Vec::new()));
        let thin = Ty::new(TyKind::Func(Box::new(FuncTy {
            environment: mojito_types::origin::CallableEnvironment::Thin,
            params: Vec::new(),
            names: Vec::new(),
            ret: Ty::none(),
            required: Vec::new(),
            variadic: None,
            kw_variadic: None,
            positional_only: None,
            keyword_only: None,
            raises: false,
            error: None,
            conventions: Vec::new(),
            ref_params: Vec::new(),
            ref_return: None,
            transfers: mojito_types::types::TransferSet::default(),
        })));
        assert!(!owned_register(&thin, &declarations));
        assert!(!owned_register(&Ty::new(TyKind::TypeType), &declarations));
        assert!(!owned_register(
            &Ty::new(TyKind::ParamList(struct_ty.clone())),
            &declarations
        ));
        assert!(owned_register(&struct_ty, &declarations));
    }
}
