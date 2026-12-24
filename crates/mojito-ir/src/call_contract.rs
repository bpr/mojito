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

use crate::binder_scopes::nested_application_scope;
use crate::instantiation::peel_refs;
use crate::value::{MirWitness, Reg};
use mojito_ast::ast::ArgConvention;
use mojito_ast::call::{CallLayout, LayoutSlot};
use mojito_checked::declaration::{FunctionDeclaration, TraitRequirement};
use mojito_checked::declarations::{Declarations, receiver_value_ty};
use mojito_symbol::symbol::{callable_requirement_target, is_callable_contract_dispatch};
use mojito_types::origin::{Mutability, Origin, RefSig, RefTy, SigMutability, SigOrigin};
use mojito_types::param_expr::ParamExpr;
use mojito_types::types::{FuncTy, ParamDecl, Ty, TyArg, TyKind, struct_instance_types};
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
            collector_convention: function.variadic_convention,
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

/// Whether `ty`, through any references, is a type parameter with a
/// `def(...)` bound.
pub fn is_callable_bound(ty: &Ty) -> bool {
    matches!(
        peel_refs(ty).kind(),
        TyKind::Param {
            callable_bound: Some(_),
            ..
        }
    )
}

/// The requirement a call through a value of type `callee` calls, when the
/// check resolved it to `resolved`: a `def(...)` bound's `__call__`.
///
/// `None` for a callee that is no such bound's, or a call resolved to
/// another function, which calls the value itself.
pub fn called_bound_requirement(callee: &Ty, resolved: Option<&str>) -> Option<String> {
    is_callable_bound(callee)
        .then(|| callable_requirement_target(peel_refs(callee)))
        .flatten()
        .filter(|requirement| resolved.is_none_or(|target| target == requirement))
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

/// Whether the reference `returned` by a call through a function type has the
/// permission its `ref` result `signature` spells.
pub fn contract_permits_mutability(signature: &RefSig, returned: &RefTy) -> bool {
    match signature.mutability {
        SigMutability::Immutable => returned.mutability == Mutability::Immutable,
        SigMutability::Mutable => returned.mutability == Mutability::Mutable,
        SigMutability::BoolParam(_) | SigMutability::Infer => true,
    }
}

/// Whether the reference `returned` by a call through a function type has the
/// origin its `ref` result `signature` spells.
///
/// An origin binder of the function type itself is the call's to bind, so
/// any origin meets it.
pub fn contract_permits_origin(signature: &RefSig, returned: &RefTy) -> bool {
    match &signature.origin {
        SigOrigin::Bound(Origin::Param(_)) => true,
        SigOrigin::Bound(origin) => returned.origin == *origin,
        SigOrigin::Static => returned.origin == Origin::Static,
        SigOrigin::Untracked { mutable } => {
            returned.origin == Origin::Untracked { mutable: *mutable }
        }
        SigOrigin::UnsafeAny { .. }
        | SigOrigin::Self_
        | SigOrigin::Param(_)
        | SigOrigin::Projected(_, _)
        | SigOrigin::Union(_)
        | SigOrigin::Infer
        | SigOrigin::Carried(_) => true,
    }
}

/// The signature a call of `method`, resolved to `target`, binds on a
/// receiver of a function's inflated type.
///
/// It is the type's `INFLATED_CALLEE` signature, as its declaration records
/// it, at the receiver's application. Upstream's `#__CALL__#` is the
/// inflated type's `__call__` witness, so a `def(...)` bound's requirement
/// call binds its callee's signature. The arguments of a callee nested in
/// another body lead with the binders in scope where it is declared
/// ([`nested_application_scope`]), which the signature names by identity and
/// the application replaces. `None` for any other call, or a receiver whose
/// signature the application does not close.
pub fn inflated_bound_contract(
    receiver: &Ty,
    method: &str,
    target: &str,
    declarations: &Declarations,
) -> Option<Ty> {
    if method != "__call__" || !is_callable_contract_dispatch(target) {
        return None;
    }
    let receiver = peel_refs(receiver);
    let callee = mojito_symbol::symbol::inflated_callee(receiver)?;
    let (name, _) = receiver.kind().as_non_pointer_struct()?;
    let ParamDecl::Value { ty: signature, .. } =
        declarations.structure(name)?.param_decls.first()?
    else {
        return None;
    };
    let scope = nested_application_scope(
        &callee.symbol,
        |name| declarations.function(name),
        |name| declarations.structure(name),
        |name| declarations.trait_declaration(name),
    );
    let arguments = callee.arguments.get(..scope.len())?;
    struct_instance_types(&scope, arguments, std::slice::from_ref(signature))?.pop()
}

/// Whether a call of `method`, resolved to `target`, on a receiver of
/// type `receiver` calls a `def(...)` bound's `__call__` requirement,
/// which its bound's signature binds rather than a trait's witness.
pub fn calls_bound_callee(receiver: &Ty, method: &str, target: &str) -> bool {
    method == "__call__" && callable_bound_requirement(receiver, target).is_some()
}

/// The witness a method call through a trait bound calls.
///
/// The call is of `method`, resolved to the requirement dispatch symbol
/// `dispatch`, on a receiver of type `receiver`, as upstream's call
/// through a bound is a `kgen.call_param` of `#kgen.get_witness`. It names the receiver's type through any reference, the trait
/// declaring the requirement among the bound the call was selected
/// through (`refined_bound`, upstream's downcast receiver) or the receiver
/// type parameter's own bounds, and the dispatch symbol. `None` for a
/// target that is no dispatch symbol, a `def(...)` bound's `__call__`
/// ([`calls_bound_callee`]), and a requirement no bound declares.
pub fn method_witness(
    receiver: &Ty,
    (method, dispatch): (&str, &str),
    refined_bound: Option<&[String]>,
    declarations: &Declarations,
) -> Option<MirWitness> {
    if !mojito_symbol::symbol::is_trait_dispatch_symbol(dispatch)
        || calls_bound_callee(receiver, method, dispatch)
    {
        return None;
    }
    let ty = receiver_value_ty(receiver);
    let bounds = match (refined_bound, ty.kind()) {
        (Some(bound), _) => bound,
        (None, TyKind::Param { bounds, .. }) => bounds.as_slice(),
        _ => return None,
    };
    let (trait_name, _) = declarations.declaring_trait(bounds, dispatch)?;
    Some(MirWitness {
        ty: ty.clone(),
        trait_name,
        requirement: mojito_types::symbol_ref::SymbolRef::new(dispatch),
    })
}

/// The expression a subscript's compile-time index denotes, as a call of
/// an accessor taking no run-time index carries it beside the solved
/// argument ([`index_parameter`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexParameter {
    /// The expression the check's solved argument denotes, none when the
    /// attribute it is closes it.
    Solved(Option<ParamExpr>),
    /// The expression the enclosing binders build, which the check
    /// records no argument for.
    Rebuilt,
}

/// The expression the compile-time index of a subscript denotes.
///
/// It is read from the compile-time arguments the check solved for the
/// accessor, `instantiated`, at the index parameter's `position` among
/// the accessor's own `count` parameters, which end `instantiated` (a
/// struct's parameters and a `ref self`'s binders come first). The index
/// is an integer literal when `literal_index`. A residual argument built
/// from the enclosing binders (`self[Self.Ts.length - 1 - i]`) is that
/// expression, which the elaborator evaluates per instance. A parameter
/// attribute the check closed from an operation (`t[N + 1]`) is its
/// value, as Mojo's call carries it. Any other index, and one the check
/// recorded no argument for, is rebuilt from its binders.
pub fn index_parameter(
    instantiated: &[TyArg],
    (position, count): (usize, usize),
    literal_index: bool,
) -> IndexParameter {
    let argument = instantiated
        .len()
        .checked_sub(count)
        .filter(|_| position < count)
        .and_then(|own| instantiated.get(own + position));
    match argument {
        Some(argument) if let Some(residual) = argument.as_residual() => {
            IndexParameter::Solved(Some(residual.clone()))
        }
        Some(argument) if argument.is_parameter_attribute() && !literal_index => {
            IndexParameter::Solved(argument.value_expr())
        }
        _ => IndexParameter::Rebuilt,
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
            variadic_convention: None,
            kw_variadic: None,
            positional_only: None,
            keyword_only: None,
            raises: false,
            error: None,
            conventions: Vec::new(),
            ref_params: Vec::new(),
            ref_return: None,
            transfers: mojito_types::types::TransferSet::default(),
            defaults: None,
        })));
        assert!(!owned_register(&thin, &declarations));
        assert!(!owned_register(&Ty::new(TyKind::TypeType), &declarations));
        assert!(!owned_register(
            &Ty::new(TyKind::ParamList(struct_ty.clone())),
            &declarations
        ));
        assert!(owned_register(&struct_ty, &declarations));
    }

    fn param(bounds: &[&str], callable_bound: Option<Ty>) -> Ty {
        Ty::new(TyKind::Param {
            binder: mojito_types::param_expr::ParamRef::unbound("T"),
            bounds: bounds.iter().map(ToString::to_string).collect(),
            callable_bound,
            trait_param: None,
        })
    }

    fn copy_dispatch() -> String {
        mojito_symbol::symbol::method_symbol(
            mojito_symbol::symbol::TRAIT_DISPATCH,
            "copy",
            &mojito_symbol::symbol::SignatureKey::from_tys([]),
        )
    }

    #[test]
    fn a_call_through_a_bound_calls_its_declaring_traits_witness() {
        let declarations = Declarations::default();
        let dispatch = copy_dispatch();
        let refined = vec!["ImplicitlyCopyable".to_string()];
        let concrete = Ty::new(TyKind::Struct(SymbolRef::new("S"), Vec::new()));
        let witness = method_witness(
            &concrete,
            ("copy", &dispatch),
            Some(&refined),
            &declarations,
        )
        .expect("the refined bound's parent declares `copy`");
        assert_eq!(witness.trait_name, "Copyable");
        assert_eq!(witness.ty, concrete);
        let own = method_witness(
            &param(&["Copyable"], None),
            ("copy", &dispatch),
            None,
            &declarations,
        )
        .expect("the parameter's own bound declares `copy`");
        assert_eq!(own.trait_name, "Copyable");
        assert_eq!(own.requirement.as_str(), dispatch);
        assert!(
            method_witness(&concrete, ("copy", &dispatch), None, &declarations).is_none(),
            "a concrete receiver selected through no bound has no witness"
        );
    }

    #[test]
    fn a_direct_target_and_a_callable_bounds_call_have_no_witness() {
        let declarations = Declarations::default();
        let receiver = param(&["Copyable"], None);
        assert!(method_witness(&receiver, ("copy", "S.copy"), None, &declarations).is_none());
        let signature = Ty::new(TyKind::Func(Box::new(FuncTy {
            environment: mojito_types::origin::CallableEnvironment::Thin,
            params: Vec::new(),
            names: Vec::new(),
            ret: Ty::none(),
            required: Vec::new(),
            variadic: None,
            variadic_convention: None,
            kw_variadic: None,
            positional_only: None,
            keyword_only: None,
            raises: false,
            error: None,
            conventions: Vec::new(),
            ref_params: Vec::new(),
            ref_return: None,
            transfers: mojito_types::types::TransferSet::default(),
            defaults: None,
        })));
        let callable = param(&[], Some(signature));
        let call = mojito_symbol::symbol::method_symbol(
            mojito_symbol::symbol::TRAIT_DISPATCH,
            "__call__",
            &mojito_symbol::symbol::SignatureKey::from_tys([]),
        );
        assert!(calls_bound_callee(&callable, "__call__", &call));
        assert!(method_witness(&callable, ("__call__", &call), None, &declarations).is_none());
    }

    #[test]
    fn a_compile_time_index_reads_its_solved_residual() {
        let residual = mojito_types::param_expr::ParamContext::detached().decl_ref(
            mojito_types::param_expr::ParamId::new("f", 0),
            "i",
            mojito_types::param_expr::MetaTy::Value(Ty::int()),
        );
        let solved = [TyArg::Val(residual.clone())];
        assert_eq!(
            index_parameter(&solved, (0, 1), false),
            IndexParameter::Solved(Some(residual.clone()))
        );
        assert_eq!(
            index_parameter(&solved, (0, 1), true),
            IndexParameter::Solved(Some(residual))
        );
    }

    #[test]
    fn a_compile_time_index_closed_from_an_operation_is_its_attribute() {
        let attribute = TyArg::Val(ParamExpr::of_value(mojito_types::ct::CtValue::Str(
            "a".into(),
        )));
        assert!(attribute.is_parameter_attribute());
        assert_eq!(
            index_parameter(std::slice::from_ref(&attribute), (0, 1), false),
            IndexParameter::Solved(attribute.value_expr())
        );
    }

    #[test]
    fn a_literal_or_unsolved_compile_time_index_is_rebuilt() {
        let attribute = TyArg::Val(ParamExpr::of_value(mojito_types::ct::CtValue::Str(
            "a".into(),
        )));
        assert_eq!(
            index_parameter(std::slice::from_ref(&attribute), (0, 1), true),
            IndexParameter::Rebuilt
        );
        assert_eq!(index_parameter(&[], (0, 1), false), IndexParameter::Rebuilt);
        assert_eq!(
            index_parameter(&[TyArg::Ty(Ty::int()), TyArg::Ty(Ty::int())], (0, 1), false),
            IndexParameter::Rebuilt
        );
    }

    #[test]
    fn a_compile_time_index_is_read_among_the_accessors_own_parameters() {
        let residual = mojito_types::param_expr::ParamContext::detached().decl_ref(
            mojito_types::param_expr::ParamId::new("f", 0),
            "i",
            mojito_types::param_expr::MetaTy::Value(Ty::int()),
        );
        let solved = [
            TyArg::Ty(Ty::int()),
            TyArg::Ty(Ty::bool()),
            TyArg::Val(residual.clone()),
        ];
        assert_eq!(
            index_parameter(&solved, (0, 1), false),
            IndexParameter::Solved(Some(residual.clone()))
        );
        assert_eq!(
            index_parameter(&solved, (1, 2), false),
            IndexParameter::Solved(Some(residual))
        );
        assert_eq!(
            index_parameter(&solved, (0, 2), false),
            IndexParameter::Rebuilt
        );
        assert_eq!(
            index_parameter(&solved, (0, 4), false),
            IndexParameter::Rebuilt
        );
    }
}
