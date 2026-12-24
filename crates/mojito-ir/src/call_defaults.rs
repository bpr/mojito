//! What a call's omitted arguments take, and the bindings they close over.
//!
//! Upstream's call binding writes every argument a call leaves out into
//! the call, as the callee's default attribute evaluated in the caller,
//! while it emits the call. A default closes over the arguments the call
//! binds the callee's binders to, and those of the scopes around the
//! callee ([`DefaultBindings`], [`bindings_of`]): a literal default is its
//! constant, a recorded conversion of one runs its constructor, and any
//! other is the compile-time application of the lifted default function
//! (`$default$f$x`) to the arguments of the binders it declares
//! ([`OmittedDefault`]). [`omitted_arguments`] binds each slot a call
//! leaves out, and [`passes_positionally`] says where the filled operand
//! goes. The emitter builds the default's ops by these rules.

use crate::Const;
use mojito_ast::ast::ArgConvention;
use mojito_ast::call::{ArgSlot, CallVariadics, match_call_slots};
use mojito_checked::checked::CheckedConst;
use mojito_checked::declaration::{FunctionDeclaration, TraitRequirement};
use mojito_checked::declarations::{Declarations, receiver_value_ty};
use mojito_types::ct::FuncSymbolRef;
use mojito_types::param_expr::{MetaTy, ParamBindings, ParamContext, ParamError, ParamExpr};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    ParamDecl, Ty, TyArg, TyKind, TyRewrite, mentions, names_binder, replace_argument_parameters,
    replace_parameters, rewrite_ty,
};

use crate::call_shape::ShapedCallee;

/// The arguments a call binds the callee's binders, and those in scope
/// around it, to; at a call of a requirement, the receiver's value type
/// its abstract `Self` stands for.
#[derive(Debug, Clone, Default)]
pub struct DefaultBindings {
    pub bound: Vec<(ParamDecl, TyArg)>,
    pub self_type: Option<Ty>,
}

impl DefaultBindings {
    /// `ty`, a parameter type of the callee, under the call's bindings
    /// ([`close_parameter_type`]), a requirement's abstract `Self` the
    /// receiver's type.
    pub fn close_parameter_type(&self, ty: &Ty) -> Option<Ty> {
        let ty = match &self.self_type {
            Some(receiver) => replace_abstract_self(ty, receiver)?,
            None => ty.clone(),
        };
        close_parameter_type(&ty, &self.bound)
    }
}

/// One omitted argument, bound: the parameter it fills and the value its
/// default takes.
#[derive(Debug, Clone)]
pub struct Omitted {
    pub slot: usize,
    pub name: String,
    pub ty: Ty,
    pub owned: bool,
    /// The callee's declared parameter takes the argument's storage
    /// ([`crate::call_bindings::by_address_parameter`]), so the call
    /// passes the address of the temporary the default is bound to.
    pub by_address: bool,
    pub default: OmittedDefault,
}

/// The value an omitted argument's default takes.
#[derive(Debug, Clone)]
pub enum OmittedDefault {
    /// A compile-time application the elaborator evaluates once per
    /// instance, materialized at the call.
    Applied(ParamExpr),
    /// A literal, or a recorded conversion of one.
    Constant(CheckedConst),
}

/// The compile-time argument a call passes for the declared parameter at
/// an index of the callee's own parameters `decls`, when it passes one.
pub type PassedArgument<'a> = &'a dyn Fn(&[ParamDecl], usize) -> Option<TyArg>;

/// The arguments a call leaves out of `callee`, in slot order.
///
/// The call passes `positional` operands and the keyword operands
/// `keywords` names after the callee's first `leading` parameters; each
/// slot it leaves out takes its default under `bindings`, and an error
/// names the first slot the call cannot fill.
///
/// # Errors
///
/// The operands do not bind the callee's slots, or a slot they leave out
/// takes no default the call can evaluate ([`omitted_argument`]'s
/// reasons).
pub fn omitted_arguments(
    callee: ShapedCallee<'_>,
    bindings: &DefaultBindings,
    (leading, positional, keywords): (usize, usize, &[&str]),
    declarations: &Declarations,
) -> Result<Vec<Omitted>, String> {
    let matched = callee.shape().match_slots(leading, positional, keywords)?;
    matched
        .slots
        .iter()
        .enumerate()
        .filter(|(_, kind)| matches!(kind, ArgSlot::Default))
        .map(|(slot, _)| omitted_argument(callee, bindings, slot + leading, declarations))
        .collect()
}

/// Whether the default filling `slot` of `callee` goes positionally.
///
/// It does, after the `leading` parameters bound already and the
/// `positional` operands placed so far, when every earlier slot is filled
/// by position and the slot is neither keyword-only nor after the
/// positional collector; otherwise it is passed by name.
pub fn passes_positionally(
    callee: ShapedCallee<'_>,
    leading: usize,
    positional: usize,
    slot: usize,
) -> bool {
    let declared = callee.param_names().len();
    let positional_limit = callee.keyword_only().unwrap_or(declared).min(declared);
    slot == leading + positional
        && slot < positional_limit
        && callee
            .variadic_index()
            .is_none_or(|collector| slot < collector)
}

/// Whether a call of `callee` passing `positional` arguments and the
/// `keywords` leaves a slot out.
pub fn omits_any(callee: ShapedCallee<'_>, positional: usize, keywords: &[&str]) -> bool {
    match_call_slots(
        callee.param_names(),
        callee.required(),
        callee.positional_only(),
        callee.keyword_only(),
        positional,
        keywords,
        CallVariadics {
            positional: callee.variadic().is_some(),
            keyword: callee.kw_variadic().is_some(),
        },
    )
    .is_ok_and(|matched| {
        matched
            .slots
            .iter()
            .any(|slot| matches!(slot, ArgSlot::Default))
    })
}

/// The arguments a call binds `callee`'s binders, and those in scope
/// around it, to.
///
/// They are its own ([`passed_bindings`]), then a method's struct's from
/// `receiver`, the receiver instance's type (`Self`'s binders standing for
/// themselves), a trait member's trait's `_Self` from it, and a nested
/// body's enclosing declarations', standing for themselves inside the
/// function declaring them, when `caller`, the body making the call, is
/// one of them.
pub fn bindings_of(
    callee: &str,
    declaration: &FunctionDeclaration,
    (instantiated, passed): (&[TyArg], PassedArgument<'_>),
    receiver: Option<&Ty>,
    caller: &str,
    declarations: &Declarations,
) -> Vec<(ParamDecl, TyArg)> {
    let mut bound = passed_bindings(&declaration.param_decls, instantiated, passed);
    if let Some(enclosing) = declaration.enclosing.as_deref()
        && declared_within(caller, enclosing, declarations)
    {
        bound.extend(
            scope_binders(callee, declaration, declarations)
                .into_iter()
                .map(|decl| {
                    let argument = decl.own_argument();
                    (decl, argument)
                }),
        );
    }
    if let Some((name, arguments)) = receiver.and_then(|ty| ty.kind().as_non_simd_struct())
        && let Some(owner) = declarations.structure(name)
    {
        let view = owner.argument_view();
        bound.extend(
            ParamDecl::aligned_pairs(&view, &owner.view_arguments(arguments))
                .map(|(decl, argument)| (decl.clone(), argument.clone())),
        );
    }
    // A trait member's receiver binds its trait's `_Self`, which its
    // defaults read as a method's read its struct's binders.
    if let Some(receiver) = receiver
        && let Some(owner) = mojito_symbol::symbol::split_method_symbol(callee)
            .and_then(|(owner, _)| declarations.trait_declaration(owner))
    {
        bound.extend(
            owner
                .param_decls
                .iter()
                .map(|decl| (decl.clone(), TyArg::Ty(receiver_value_ty(receiver).clone()))),
        );
    }
    bound
}

/// The arguments a call through a function value binds in the defaults of
/// `function`.
///
/// `function` is the one whose defaults the value's type holds
/// ([`mojito_types::types::FuncTy::defaults`]), and `declaration` declares
/// it. Its own binders are bound, and those in scope around it.
///
/// They are the arguments the type names: the last ones the function's
/// own, and those before them its struct's or its enclosing function's.
pub fn value_bindings(
    function: &FuncSymbolRef,
    declaration: &FunctionDeclaration,
    caller: &str,
    declarations: &Declarations,
) -> Vec<(ParamDecl, TyArg)> {
    let around = function
        .arguments
        .len()
        .saturating_sub(declaration.param_decls.len());
    let (around, own) = function.arguments.split_at(around);
    let receiver = mojito_symbol::symbol::split_method_symbol(&function.symbol)
        .filter(|(owner, _)| declarations.structure(owner).is_some())
        .map(|(owner, _)| TyKind::Struct(SymbolRef::new(owner), around.to_vec()).into());
    bindings_of(
        &function.symbol,
        declaration,
        (own, &|_, _| None),
        receiver.as_ref(),
        caller,
        declarations,
    )
}

/// The arguments a call binds the callee's own binders `decls` to.
///
/// They are its `instantiated` arguments when it records them, else, as a
/// call through a bound does, each compile-time argument it `passed`, else
/// the binder's own default.
pub fn passed_bindings(
    decls: &[ParamDecl],
    instantiated: &[TyArg],
    passed: PassedArgument<'_>,
) -> Vec<(ParamDecl, TyArg)> {
    if !instantiated.is_empty() {
        return decls
            .iter()
            .cloned()
            .zip(instantiated.iter().cloned())
            .collect();
    }
    let mut bound: Vec<(ParamDecl, TyArg)> = Vec::new();
    for (index, decl) in decls.iter().enumerate() {
        let argument = passed(decls, index).or_else(|| match decl {
            ParamDecl::Value {
                default: Some(default),
                ..
            } => substitute_argument(&TyArg::expr(default.clone()), &bound).ok(),
            _ => None,
        });
        if let Some(argument) = argument {
            bound.push((decl.clone(), argument));
        }
    }
    bound
}

/// The binding of the `_Self` of the trait declaring `requirement` to
/// `receiver`'s value type.
///
/// The requirement's lifted defaults read it as their `Self`, as a trait
/// member's receiver binds its trait's ([`bindings_of`]).
pub fn requirement_self_bindings(
    requirement: &TraitRequirement,
    receiver: &Ty,
    declarations: &Declarations,
) -> Vec<(ParamDecl, TyArg)> {
    let receiver = receiver_value_ty(receiver);
    declarations
        .trait_declarations()
        .find(|declaration| {
            declaration
                .requirements
                .iter()
                .any(|own| std::ptr::eq(own, requirement))
        })
        .map_or_default(|declaration| {
            declaration
                .param_decls
                .iter()
                .map(|decl| (decl.clone(), TyArg::Ty(receiver.clone())))
                .collect()
        })
}

/// `ty`, a parameter type of the callee, under the call's `bound`
/// arguments; `None` when it still names a binder they bind to anything but
/// itself.
pub fn close_parameter_type(ty: &Ty, bound: &[(ParamDecl, TyArg)]) -> Option<Ty> {
    let (context, bindings) = param_bindings(bound);
    let closed = replace_parameters(&context, ty, &bindings, 0).ok()?;
    (!bound.iter().any(|(decl, argument)| {
        *argument != decl.own_argument() && names_binder(&closed, &decl.binder())
    }))
    .then_some(closed)
}

/// `ty`, a requirement's type spelled over the abstract `Self`, with
/// `Self` the type `replacement`: its trait's `_Self` where the
/// requirement's defaults are lifted, a receiver's type at a call.
pub fn replace_abstract_self(ty: &Ty, replacement: &Ty) -> Option<Ty> {
    rewrite_ty(ty, &mut SelfAs(replacement)).ok()
}

/// The type a literal default's constant has before conversion.
pub fn literal_type(literal: &CheckedConst) -> Ty {
    match literal {
        CheckedConst::Int(value) => Ty::int_literal_of(value),
        CheckedConst::Float(value) => Ty::float_literal_of(value),
        CheckedConst::Bool(_) => Ty::bool(),
        CheckedConst::String(text) => Ty::string_literal_of(text),
        CheckedConst::None => Ty::none(),
        CheckedConst::Construct { .. } | CheckedConst::Evaluate { .. } => Ty::error(),
    }
}

/// The constant a literal default writes.
pub fn literal_constant(literal: &CheckedConst) -> Const {
    match literal {
        CheckedConst::Int(value) => Const::IntLiteral(value.clone()),
        CheckedConst::Float(value) => Const::FloatLiteral(value.clone()),
        CheckedConst::Bool(value) => Const::Bool(*value),
        CheckedConst::String(value) => Const::Str(value.clone()),
        CheckedConst::None | CheckedConst::Construct { .. } | CheckedConst::Evaluate { .. } => {
            Const::None
        }
    }
}

/// The arguments a call of `constructor` binds when it builds `ty`, an
/// instance of its struct: a value for each declared parameter
/// ([`ParamDecl::constructor_call_arguments`]).
pub fn constructed_arguments(
    constructor: &str,
    ty: &Ty,
    declarations: &Declarations,
) -> Vec<TyArg> {
    let Some((_, arguments)) = ty.kind().as_non_simd_struct() else {
        return Vec::new();
    };
    declarations.function(constructor).map_or_else(
        || arguments.clone(),
        |declaration| ParamDecl::constructor_call_arguments(&declaration.param_decls, arguments),
    )
}

/// The default `callee` declares at `slot`, bound by `bindings`.
fn omitted_argument(
    callee: ShapedCallee<'_>,
    bindings: &DefaultBindings,
    slot: usize,
    declarations: &Declarations,
) -> Result<Omitted, String> {
    let name = callee
        .param_names()
        .get(slot)
        .cloned()
        .ok_or_else(|| format!("slot {slot} names no parameter"))?;
    let Some(Some(default)) = callee.defaults().get(slot) else {
        return Err(format!("parameter '{name}' declares no lowered default"));
    };
    let convention = callee.param_conventions().get(slot).copied().flatten();
    if ArgConvention::is_reference(convention) || matches!(convention, Some(ArgConvention::Out)) {
        return Err(format!(
            "parameter '{name}' is passed by reference, which no default fills"
        ));
    }
    let default = match default {
        CheckedConst::Evaluate {
            function,
            arguments,
        } => {
            let thunk = declarations
                .function(function)
                .ok_or_else(|| format!("default function '{function}' is not declared"))?;
            if thunk.raises {
                return Err(format!("the default of '{name}' raises"));
            }
            let closed = if arguments.is_empty() {
                thunk
                    .application_view()
                    .iter()
                    .map(|decl| {
                        bindings
                            .bound
                            .iter()
                            .find(|(own, _)| own.id() == decl.id())
                            .map(|(_, argument)| argument.clone())
                            .ok_or_else(|| {
                                format!(
                                    "the default of '{name}' reads `{}`, which the call binds no argument for",
                                    decl.name()
                                )
                            })
                    })
                    .collect::<Result<Vec<_>, _>>()?
            } else {
                arguments
                    .iter()
                    .map(|argument| substitute_argument(argument, &bindings.bound))
                    .collect::<Result<Vec<_>, _>>()?
            };
            let ty = callee
                .param_types()
                .get(slot)
                .and_then(|ty| bindings.close_parameter_type(ty))
                .ok_or_else(|| {
                    format!("the type of '{name}' names a binder the call binds no argument for")
                })?;
            OmittedDefault::Applied(default_application(function, &closed, &ty).map_err(
                |error| format!("the default of '{name}' applies to no argument: {error}"),
            )?)
        }
        CheckedConst::Construct {
            target,
            arg,
            parameter,
            instantiated_args,
        } => OmittedDefault::Constant(CheckedConst::Construct {
            target: target.clone(),
            arg: arg.clone(),
            instantiated_args: instantiated_args
                .iter()
                .map(|argument| substitute_argument(argument, &bindings.bound))
                .collect::<Result<Vec<_>, _>>()?,
            parameter: parameter
                .as_ref()
                .map(|parameter| {
                    bindings.close_parameter_type(parameter).ok_or_else(|| {
                        format!(
                            "the default of '{name}' converts at a parameter naming a binder the call binds no argument for"
                        )
                    })
                })
                .transpose()?,
        }),
        default => OmittedDefault::Constant(default.clone()),
    };
    let ty = callee
        .param_types()
        .get(slot)
        .ok_or_else(|| format!("parameter '{name}' has no type"))
        .and_then(|ty| {
            bindings.close_parameter_type(ty).ok_or_else(|| {
                format!("the type of '{name}' names a binder the call binds no argument for")
            })
        })?;
    if mentions(&ty, &|inner| matches!(inner.kind(), TyKind::SelfType)) {
        return Err(format!("the type of '{name}' names `Self`"));
    }
    Ok(Omitted {
        slot,
        name,
        owned: matches!(convention, Some(ArgConvention::Var | ArgConvention::Deinit)),
        by_address: callee.by_address(slot, &ty, declarations),
        ty,
        default,
    })
}

/// `argument`, an application a wrapper's declaration recorded over its own
/// binders, under the call's `bound` arguments.
fn substitute_argument(argument: &TyArg, bound: &[(ParamDecl, TyArg)]) -> Result<TyArg, String> {
    let (context, bindings) = param_bindings(bound);
    replace_argument_parameters(&context, argument, &bindings)
        .map_err(|error| format!("a default's argument does not close: {error}"))
}

/// The bindings `bound` spells as replacement bindings.
fn param_bindings(bound: &[(ParamDecl, TyArg)]) -> (ParamContext, ParamBindings) {
    let context = ParamContext::detached();
    let mut bindings = ParamBindings::new();
    for (decl, argument) in bound {
        match argument {
            TyArg::Ty(argument) => bindings.bind_type(decl.id().clone(), argument.clone()),
            TyArg::Val(_) => {
                if let Some(value) = argument.value_expr() {
                    bindings.bind(decl.id().clone(), value);
                }
            }
            TyArg::Origin(..) => {}
        }
    }
    (context, bindings)
}

/// The compile-time application of the lifted default function `thunk` to
/// `arguments`, the closed arguments of its binders, typed at the
/// parameter type `ty`: the value the elaborator evaluates once per
/// instance and each call materializes, as upstream's call binding writes
/// the default's parameter expression into the call.
fn default_application(thunk: &str, arguments: &[TyArg], ty: &Ty) -> Result<ParamExpr, String> {
    let context = ParamContext::detached();
    let applied = arguments
        .iter()
        .map(|argument| match argument {
            TyArg::Ty(ty) => Ok(context.type_shape(ty.clone())),
            TyArg::Val(_) => argument
                .value_expr()
                .ok_or_else(|| ParamError::NotConstant(argument.to_string()).to_string()),
            TyArg::Origin(..) => Err("an origin binder, which no application binds".to_string()),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(context.apply(thunk, &applied, MetaTy::value(ty.clone())))
}

/// The binders in scope around `callee`, the function `name`, beside its
/// own: its struct's, for a method, and for a nested function each
/// enclosing function's and its struct's, innermost first.
fn scope_binders(
    name: &str,
    callee: &FunctionDeclaration,
    declarations: &Declarations,
) -> Vec<ParamDecl> {
    let mut binders = Vec::new();
    let mut scope = Some((name, callee));
    while let Some((name, declaration)) = scope {
        if !std::ptr::eq(declaration, callee) {
            binders.extend(declaration.argument_binders().cloned());
        }
        if let Some(owner) = mojito_symbol::symbol::split_method_symbol(name)
            .and_then(|(owner, _)| declarations.structure(owner))
        {
            binders.extend(owner.argument_binders().cloned());
        }
        scope = declaration.enclosing.as_deref().and_then(|enclosing| {
            declarations
                .function(enclosing)
                .map(|declaration| (enclosing, declaration))
        });
    }
    binders
}

/// Whether `caller` is the function `enclosing` or a body nested under it,
/// where `enclosing`'s binders stand for themselves.
fn declared_within(caller: &str, enclosing: &str, declarations: &Declarations) -> bool {
    let mut scope = Some(caller);
    while let Some(name) = scope {
        if name == enclosing {
            return true;
        }
        scope = declarations
            .function(name)
            .and_then(|declaration| declaration.enclosing.as_deref());
    }
    false
}

/// The rewrite of a requirement's abstract `Self` to another type.
struct SelfAs<'a>(&'a Ty);

impl TyRewrite for SelfAs<'_> {
    fn whole(&mut self, ty: &Ty) -> Option<Ty> {
        matches!(ty.kind(), TyKind::SelfType).then(|| self.0.clone())
    }

    fn expr(&mut self, expr: &ParamExpr) -> Result<ParamExpr, ParamError> {
        Ok(expr.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        DefaultBindings, OmittedDefault, literal_constant, literal_type, omitted_arguments,
        passes_positionally,
    };
    use crate::Const;
    use crate::call_shape::ShapedCallee;
    use mojito_checked::checked::CheckedConst;
    use mojito_checked::declaration::FunctionDeclaration;
    use mojito_checked::declarations::Declarations;
    use mojito_common::literal::IntLiteral;
    use mojito_types::types::Ty;

    /// `def name(a: Int, b: Int = 2, c: Int = 3)`, its first `positional_only`
    /// parameters positional-only and those from `keyword_only` on
    /// keyword-only.
    fn declaration(
        name: &str,
        positional_only: Option<usize>,
        keyword_only: Option<usize>,
    ) -> FunctionDeclaration {
        let two = CheckedConst::Int(IntLiteral::from(2));
        let three = CheckedConst::Int(IntLiteral::from(3));
        FunctionDeclaration {
            lowered_name: name.to_string(),
            param_names: vec!["a".into(), "b".into(), "c".into()],
            param_types: vec![Ty::int(); 3],
            defaults: vec![None, Some(two), Some(three)],
            required: vec![true, false, false],
            variadic: None,
            variadic_convention: None,
            variadic_index: None,
            kw_variadic: None,
            kw_variadic_convention: None,
            positional_only,
            keyword_only,
            param_decls: Vec::new(),
            has_receiver: false,
            receiver_convention: None,
            param_conventions: vec![None; 3],
            ret_ty: Ty::int(),
            returns_reference: false,
            result_convention: mojito_checked::checked::ResultConvention::Direct,
            raises: false,
            error_ty: None,
            ref_params: Vec::new(),
            receiver_ref: None,
            availability: Vec::new(),
            enclosing: None,
            region_binders: Vec::new(),
            inline: mojito_checked::declaration::InlineLevel::default(),
            provenance: mojito_checked::declaration::FunctionProvenance::default(),
        }
    }

    #[test]
    fn each_slot_left_out_takes_its_literal_default_at_its_type() {
        let f = declaration("f", None, None);
        let declarations = Declarations::default();
        let omitted = omitted_arguments(
            ShapedCallee::Declared(&f),
            &DefaultBindings::default(),
            (0, 1, &["c"]),
            &declarations,
        )
        .expect("the call binds");
        let [default] = omitted.as_slice() else {
            panic!("one slot is left out, not {}", omitted.len());
        };
        assert_eq!((default.slot, default.name.as_str()), (1, "b"));
        assert_eq!(default.ty, Ty::int());
        assert!(!default.owned);
        let OmittedDefault::Constant(literal) = &default.default else {
            panic!("a literal default is a constant");
        };
        assert_eq!(
            literal_type(literal),
            Ty::int_literal_of(&IntLiteral::from(2))
        );
        assert!(matches!(literal_constant(literal), Const::IntLiteral(_)));
    }

    #[test]
    fn operands_that_do_not_bind_are_an_error() {
        let f = declaration("f", None, None);
        let declarations = Declarations::default();
        let bound = omitted_arguments(
            ShapedCallee::Declared(&f),
            &DefaultBindings::default(),
            (0, 1, &["z"]),
            &declarations,
        );
        assert!(bound.is_err());
    }

    #[test]
    fn a_default_goes_positionally_only_after_every_earlier_positional_slot() {
        let f = declaration("f", Some(3), None);
        let callee = ShapedCallee::Declared(&f);
        assert!(passes_positionally(callee, 0, 1, 1));
        assert!(!passes_positionally(callee, 0, 1, 2));
        let g = declaration("g", None, Some(1));
        assert!(!passes_positionally(ShapedCallee::Declared(&g), 0, 1, 1));
    }
}
