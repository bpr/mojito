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

use pliron::context::Context;
use pliron::input_err_noloc;
use pliron::result::Result as BuildResult;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::ArgConvention;
use mojito_ast::call::ArgSlot;
use mojito_dialect::call_bindings::by_address_parameter;
use mojito_dialect::declaration::{FunctionDeclaration, TraitRequirement};
use mojito_dialect::declarations::Declarations;
use mojito_dialect::kgen::declared_params::{DeclaredParam, DeclaredParams, holds_place};
use mojito_dialect::kgen::func::import_generator;
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::param::domain::{closed_type, declared_struct};
use mojito_dialect::kgen::param::struct_value::apply;
use mojito_dialect::kgen::param::type_value::type_shape;
use mojito_dialect::kgen::param::value::{float_literal, int_literal};
use mojito_dialect::kgen::parameter_evaluator::{ParameterEvaluator, parameter_references};
use mojito_dialect::kgen::pog::{
    ArgDefaultKey, ArgDefaultPayload, DeclExtra, OptionalType, PogDefault,
};
use mojito_dialect::kgen::types::{GeneratorType, NoneType, TypeType};
use mojito_dialect::lit::type_decl_info::TypeDeclInfo;
use mojito_dialect::lit::types::StructType;
use mojito_dialect::mojito::slot::referent;
use mojito_dialect::type_facts::{names_abstract_self, replace_abstract_self};
use mojito_dialect::types::{PayloadTyArg, dyn_cast, import_ty_args};
use mojito_dialect::value::Const;
use mojito_types::types::{ParamDecl, Ty};

use crate::call_shape::{CallShape, ShapedCallee};

/// The arguments a call binds the callee's binders, and those in scope
/// around it, to; at a call of a requirement, the receiver's value type
/// its abstract `Self` stands for.
#[derive(Debug, Clone, Default)]
pub struct DefaultBindings {
    pub bound: Vec<BoundParam>,
    pub self_type: Option<TypeHandle>,
}

/// One compile-time parameter, by its identity, and the argument a call binds
/// it to.
#[derive(Debug, Clone)]
pub struct BoundParam {
    pub owner: String,
    pub slot: u64,
    pub argument: PayloadTyArg,
    /// Whether `argument` is the parameter itself.
    pub own: bool,
}

impl BoundParam {
    /// `param` bound to `argument`.
    pub fn new(ctx: &Context, param: &DeclaredParam<'_>, argument: PayloadTyArg) -> Self {
        let (owner, slot) = param.id();
        Self {
            owner: owner.to_string(),
            slot,
            own: param.is_own(ctx, &argument),
            argument,
        }
    }

    /// Whether it is the parameter `owner` declares at `slot`.
    pub fn is(&self, (owner, slot): (&str, u64)) -> bool {
        (self.owner.as_str(), self.slot) == (owner, slot)
    }
}

impl DefaultBindings {
    /// `ty`, a parameter type of the callee, under the call's bindings
    /// ([`Self::close_type`]), a requirement's abstract `Self` the receiver's
    /// type.
    pub fn close_parameter_type(&self, ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
        let ty = self
            .self_type
            .map_or(ty, |receiver| replace_abstract_self(ctx, ty, receiver));
        self.close_type(ctx, ty)
    }

    /// `ty` under the call's bound arguments; `None` when it still names a
    /// binder they bind to anything but itself.
    pub fn close_type(&self, ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
        let closed = self.evaluator(ctx).rebound_type(ctx, ty).ok()?;
        let named = parameter_references(ctx, &PayloadTyArg::Ty(closed)).ok()?;
        (!self.bound.iter().any(|bound| {
            !bound.own
                && named
                    .iter()
                    .any(|binder| bound.is((&binder.owner, binder.slot)))
        }))
        .then_some(closed)
    }

    /// `argument`, an application a wrapper's declaration recorded over its own
    /// binders, under the call's bound arguments.
    fn close_argument(
        &self,
        ctx: &Context,
        argument: &PayloadTyArg,
    ) -> Result<PayloadTyArg, String> {
        self.evaluator(ctx)
            .rebound_argument(ctx, argument)
            .map_err(|error| format!("a default's argument does not close: {error}"))
    }

    /// The call's bindings as an evaluator's: a type and a value each to its
    /// argument, and an origin, which no default reads, to nothing.
    fn evaluator(&self, ctx: &Context) -> ParameterEvaluator<'static> {
        let mut evaluator = ParameterEvaluator::new();
        for bound in &self.bound {
            let id = (bound.owner.as_str(), bound.slot);
            match &bound.argument {
                PayloadTyArg::Ty(ty) => evaluator.set_type_binding(ctx, id, *ty),
                PayloadTyArg::Val(key) if !holds_place(ctx, *key) => {
                    evaluator.set_decl_binding(id.0, id.1, *key);
                }
                PayloadTyArg::Val(_) | PayloadTyArg::Origin { .. } => {}
            }
        }
        evaluator
    }
}

/// One omitted argument, bound: the parameter it fills and the value its
/// default takes.
#[derive(Debug, Clone)]
pub struct Omitted {
    pub slot: usize,
    pub name: String,
    pub ty: TypeHandle,
    pub owned: bool,
    /// The callee's declared parameter takes the argument's storage
    /// ([`by_address_parameter`]), so the call passes the address of the
    /// temporary the default is bound to.
    pub by_address: bool,
    pub default: OmittedDefault,
}

/// The value an omitted argument's default takes.
#[derive(Debug, Clone, Copy)]
pub enum OmittedDefault {
    /// A compile-time application the elaborator evaluates once per
    /// instance, materialized at the call.
    Applied(ParamKey),
    /// A literal, or a recorded conversion of one.
    Constant(ArgDefaultKey),
}

/// What the program and its module declare, which the rules read.
#[derive(Clone, Copy)]
pub struct Declared<'a> {
    pub declarations: &'a Declarations,
    pub types: &'a TypeDeclInfo,
}

/// The arguments a call leaves out of a callee of `shape`, in slot order.
///
/// The call passes `positional` operands and the keyword operands
/// `keywords` names; each slot it leaves out takes its default under
/// `bindings`, and an error names the first slot the call cannot fill.
///
/// # Errors
///
/// The operands do not bind the callee's slots, or a slot they leave out
/// takes no default the call can evaluate ([`omitted_argument`]'s
/// reasons).
pub fn omitted_arguments(
    ctx: &Context,
    shape: &CallShape,
    bindings: &DefaultBindings,
    (positional, keywords): (usize, &[&str]),
    declared: Declared<'_>,
) -> Result<Vec<Omitted>, String> {
    let matched = shape.match_slots(0, positional, keywords)?;
    matched
        .slots
        .iter()
        .enumerate()
        .filter(|(_, kind)| matches!(kind, ArgSlot::Default))
        .map(|(slot, _)| omitted_argument(ctx, shape, bindings, slot, declared))
        .collect()
}

/// Whether the default filling `slot` of a callee of `shape` goes
/// positionally.
///
/// It does, after the `positional` operands placed so far, when every earlier
/// slot is filled by position and the slot is not keyword-only, as each is
/// after the positional collector; otherwise it is passed by name.
pub fn passes_positionally(shape: &CallShape, positional: usize, slot: usize) -> bool {
    slot == positional && slot < shape.keyword_only.unwrap_or(shape.names.len())
}

/// The arguments a call of `callee`, resolved as `name`, binds its binders,
/// and those in scope around it, to.
///
/// They are its own ([`passed_bindings`]). For a declared one, they are then a
/// method's struct's from `receiver`, the receiver's type (`Self`'s binders
/// standing for themselves), a trait member's trait's `_Self` from it, and a
/// nested body's enclosing declarations', standing for themselves inside the
/// function declaring them, when `caller`, the body making the call, is one of
/// them. For a requirement, they are its trait's `_Self`, which its lifted
/// defaults read as their `Self`, and its abstract `Self` the receiver's value
/// type.
///
/// # Errors
///
/// A declaration around the callee whose parameters have no dialect form.
pub fn bindings_of(
    ctx: &Context,
    (name, callee, shape): (&str, ShapedCallee<'_>, &CallShape),
    receiver: Option<TypeHandle>,
    instantiated: &[PayloadTyArg],
    caller: &str,
    declarations: &Declarations,
) -> BuildResult<DefaultBindings> {
    let receiver = receiver.map(|ty| referent(ctx, ty).unwrap_or(ty));
    let own = shape.params.as_ref().map_or_default(|params| {
        passed_bindings(ctx, &DeclaredParams::new(ctx, params), instantiated)
    });
    Ok(match callee {
        ShapedCallee::Declared(declaration) => {
            let around = around_bindings(ctx, (name, declaration), receiver, caller, declarations)?;
            DefaultBindings {
                bound: [own, around].concat(),
                self_type: None,
            }
        }
        ShapedCallee::Required(requirement) => {
            let of_trait = match receiver {
                Some(receiver) => {
                    requirement_self_bindings(ctx, requirement, receiver, declarations)?
                }
                None => Vec::new(),
            };
            DefaultBindings {
                bound: [own, of_trait].concat(),
                self_type: receiver,
            }
        }
    })
}

/// The arguments a call through a function value binds in the defaults of
/// `function`.
///
/// `function` is the one whose defaults the value's type holds
/// ([`mojito_types::types::FuncTy::defaults`]), and `declaration`, of `shape`,
/// declares it. Its own binders are bound, and those in scope around it.
///
/// They are the `arguments` the type names: the last ones the function's
/// own, and those before them its struct's or its enclosing function's.
///
/// # Errors
///
/// As [`bindings_of`].
pub fn value_bindings(
    ctx: &Context,
    (function, arguments): (&str, &[PayloadTyArg]),
    (declaration, shape): (&FunctionDeclaration, &CallShape),
    caller: &str,
    declarations: &Declarations,
) -> BuildResult<DefaultBindings> {
    let around = arguments
        .len()
        .saturating_sub(declaration.param_decls.len());
    let (around, own) = arguments.split_at(around);
    let receiver = mojito_symbol::symbol::split_method_symbol(function)
        .filter(|(owner, _)| declarations.structure(owner).is_some())
        .map(|(owner, _)| StructType::get(ctx, owner.to_string(), around.to_vec()).into());
    bindings_of(
        ctx,
        (function, ShapedCallee::Declared(declaration), shape),
        receiver,
        own,
        caller,
        declarations,
    )
}

/// The arguments a call binds the callee's own parameters `params` to.
///
/// They are its `instantiated` arguments when it records them, else each
/// value parameter's own default.
pub fn passed_bindings(
    ctx: &Context,
    params: &DeclaredParams<'_>,
    instantiated: &[PayloadTyArg],
) -> Vec<BoundParam> {
    if !instantiated.is_empty() {
        return params
            .params()
            .iter()
            .zip(instantiated)
            .map(|(param, argument)| BoundParam::new(ctx, param, argument.clone()))
            .collect();
    }
    let mut bindings = DefaultBindings::default();
    for param in params.params() {
        if let (DeclExtra::Value { .. }, PogDefault::Value(default)) =
            (param.decl, &param.pog.default)
            && let Ok(argument) = bindings.close_argument(ctx, &PayloadTyArg::Val(*default))
        {
            bindings.bound.push(BoundParam::new(ctx, param, argument));
        }
    }
    bindings.bound
}

/// The type a literal default's constant has before conversion; an error's
/// type for a default that is no literal.
///
/// # Errors
///
/// A number whose text is no literal.
pub fn literal_type(ctx: &Context, literal: ArgDefaultKey) -> BuildResult<TypeHandle> {
    let ty = match literal.get(ctx) {
        ArgDefaultPayload::Int(digits) => Ty::int_literal_of(&int_literal(digits)?),
        ArgDefaultPayload::Float(text) => Ty::float_literal_of(&float_literal(text)?),
        ArgDefaultPayload::Bool(_) => Ty::bool(),
        ArgDefaultPayload::String(text) => Ty::string_literal_of(text),
        ArgDefaultPayload::None => Ty::none(),
        ArgDefaultPayload::Construct { .. } | ArgDefaultPayload::Evaluate { .. } => Ty::error(),
    };
    Ok(closed_type(ctx, &ty))
}

/// The constant a literal default writes.
///
/// # Errors
///
/// As [`literal_type`].
pub fn literal_constant(ctx: &Context, literal: ArgDefaultKey) -> BuildResult<Const> {
    Ok(match literal.get(ctx) {
        ArgDefaultPayload::Int(digits) => Const::IntLiteral(int_literal(digits)?),
        ArgDefaultPayload::Float(text) => Const::FloatLiteral(float_literal(text)?),
        ArgDefaultPayload::Bool(value) => Const::Bool(*value),
        ArgDefaultPayload::String(value) => Const::Str(value.clone()),
        ArgDefaultPayload::None
        | ArgDefaultPayload::Construct { .. }
        | ArgDefaultPayload::Evaluate { .. } => Const::None,
    })
}

/// The arguments a call of `constructor` binds when it builds `ty`, an
/// instance of its struct: the instance's, then each further parameter the
/// constructor declares left for the elaborated call to bind
/// ([`DeclaredParam::deferred`]).
///
/// # Errors
///
/// As [`declared_params`].
pub fn constructed_arguments(
    ctx: &Context,
    constructor: &str,
    ty: TypeHandle,
    declarations: &Declarations,
) -> BuildResult<Vec<PayloadTyArg>> {
    let Some(instance) = declared_struct(ctx, ty) else {
        return Ok(Vec::new());
    };
    let mut arguments = instance.args.clone();
    if let Some(declaration) = declarations.function(constructor) {
        let params = declared_params(ctx, &declaration.param_decls)?;
        let further = DeclaredParams::new(ctx, &params);
        let further = further.params().iter().skip(arguments.len());
        arguments.extend(further.map(|param| param.deferred(ctx)));
    }
    Ok(arguments)
}

/// The compile-time parameters `decls` declare, as the input list of a
/// generator.
///
/// # Errors
///
/// A parameter whose type or default has no dialect form.
pub fn declared_params(ctx: &Context, decls: &[ParamDecl]) -> BuildResult<GeneratorType> {
    let generator = import_generator(ctx, decls, NoneType::get(ctx).into())?;
    match dyn_cast::<GeneratorType>(ctx, generator) {
        Some(params) => Ok(params.clone()),
        None => input_err_noloc!("parameter declarations import as a `!kgen.generator`"),
    }
}

/// The default a callee of `shape` declares at `slot`, bound by `bindings`.
fn omitted_argument(
    ctx: &Context,
    shape: &CallShape,
    bindings: &DefaultBindings,
    slot: usize,
    Declared {
        declarations,
        types,
    }: Declared<'_>,
) -> Result<Omitted, String> {
    let (Some(name), Some(input)) = (shape.names.get(slot), shape.operands.parameters.get(slot))
    else {
        return Err(format!("slot {slot} names no parameter"));
    };
    let Some(Some(default)) = shape.defaults.get(slot) else {
        return Err(format!("parameter '{name}' declares no lowered default"));
    };
    let convention = input.convention;
    if ArgConvention::is_reference(convention) || matches!(convention, Some(ArgConvention::Out)) {
        return Err(format!(
            "parameter '{name}' is passed by reference, which no default fills"
        ));
    }
    let ty = bindings
        .close_parameter_type(ctx, input.ty)
        .ok_or_else(|| {
            format!("the type of '{name}' names a binder the call binds no argument for")
        })?;
    let default = match default.get(ctx) {
        ArgDefaultPayload::Evaluate {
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
                            .find(|bound| bound.is(declared_id(decl)))
                            .map(|bound| bound.argument.clone())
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
                    .map(|argument| bindings.close_argument(ctx, argument))
                    .collect::<Result<Vec<_>, _>>()?
            };
            OmittedDefault::Applied(default_application(ctx, function, &closed, ty).map_err(
                |error| format!("the default of '{name}' applies to no argument: {error}"),
            )?)
        }
        ArgDefaultPayload::Construct {
            target,
            arg,
            parameter,
            arguments,
        } => OmittedDefault::Constant(ArgDefaultKey::new(
            ctx,
            ArgDefaultPayload::Construct {
                target: target.clone(),
                arg: *arg,
                arguments: arguments
                    .iter()
                    .map(|argument| bindings.close_argument(ctx, argument))
                    .collect::<Result<Vec<_>, _>>()?,
                parameter: match parameter {
                    OptionalType::Absent => OptionalType::Absent,
                    OptionalType::Some(parameter) => OptionalType::Some(
                        bindings.close_parameter_type(ctx, *parameter).ok_or_else(|| {
                            format!(
                                "the default of '{name}' converts at a parameter naming a binder the call binds no argument for"
                            )
                        })?,
                    ),
                },
            },
        )),
        _ => OmittedDefault::Constant(*default),
    };
    if names_abstract_self(ctx, ty) {
        return Err(format!("the type of '{name}' names `Self`"));
    }
    let by_address = by_address_parameter(ctx, &shape.operands, slot, ty, types)
        .map_err(|error| error.err.to_string())?
        .is_some();
    Ok(Omitted {
        slot,
        name: name.clone(),
        owned: matches!(convention, Some(ArgConvention::Var | ArgConvention::Deinit)),
        by_address,
        ty,
        default,
    })
}

/// The compile-time application of the lifted default function `thunk` to
/// `arguments`, the closed arguments of its binders, typed at the
/// parameter type `ty`: the value the elaborator evaluates once per
/// instance and each call materializes, as upstream's call binding writes
/// the default's parameter expression into the call.
fn default_application(
    ctx: &Context,
    thunk: &str,
    arguments: &[PayloadTyArg],
    ty: TypeHandle,
) -> Result<ParamKey, String> {
    let applied = arguments
        .iter()
        .map(|argument| match argument {
            PayloadTyArg::Ty(ty) => Ok(type_shape(ctx, *ty, TypeType::get(ctx).into())),
            PayloadTyArg::Val(key) if !holds_place(ctx, *key) => Ok(*key),
            PayloadTyArg::Val(_) => Err("an argument that is no value".to_string()),
            PayloadTyArg::Origin { .. } => {
                Err("an origin binder, which no application binds".to_string())
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(apply(ctx, thunk, applied, ty))
}

/// The arguments a call on a receiver of type `receiver` binds the binders in
/// scope around `declaration`, the function `name`, to ([`bindings_of`]).
fn around_bindings(
    ctx: &Context,
    (name, declaration): (&str, &FunctionDeclaration),
    receiver: Option<TypeHandle>,
    caller: &str,
    declarations: &Declarations,
) -> BuildResult<Vec<BoundParam>> {
    let mut bound = Vec::new();
    if let Some(enclosing) = declaration.enclosing.as_deref()
        && declared_within(caller, enclosing, declarations)
    {
        for binder in scope_binders(name, declaration, declarations) {
            let argument = import_ty_args(ctx, &[binder.own_argument()])?;
            let (owner, slot) = declared_id(binder);
            bound.extend(argument.into_iter().map(|argument| BoundParam {
                owner: owner.to_string(),
                slot,
                argument,
                own: true,
            }));
        }
    }
    let Some(receiver) = receiver else {
        return Ok(bound);
    };
    if let Some(instance) = declared_struct(ctx, receiver)
        && let Some(owner) = declarations.structure(&instance.symbol)
    {
        let params = declared_params(ctx, &owner.param_decls)?;
        let params = DeclaredParams::new(ctx, &params);
        bound.extend(
            params
                .arguments_params()
                .zip(params.view(&instance.args))
                .map(|(param, argument)| BoundParam::new(ctx, param, argument)),
        );
    }
    // A trait member's receiver binds its trait's `_Self`, which its
    // defaults read as a method's read its struct's binders.
    if let Some(owner) = mojito_symbol::symbol::split_method_symbol(name)
        .and_then(|(owner, _)| declarations.trait_declaration(owner))
    {
        bound.extend(trait_self_bindings(ctx, &owner.param_decls, receiver)?);
    }
    Ok(bound)
}

/// The binding of the `_Self` of the trait declaring `requirement` to
/// `receiver`, its receiver's value type.
fn requirement_self_bindings(
    ctx: &Context,
    requirement: &TraitRequirement,
    receiver: TypeHandle,
    declarations: &Declarations,
) -> BuildResult<Vec<BoundParam>> {
    declarations
        .trait_declarations()
        .find(|declaration| {
            declaration
                .requirements
                .iter()
                .any(|own| std::ptr::eq(own, requirement))
        })
        .map_or_else(
            || Ok(Vec::new()),
            |declaration| trait_self_bindings(ctx, &declaration.param_decls, receiver),
        )
}

/// The binding of `decls`, a trait's `_Self`, to the receiver type `ty`.
fn trait_self_bindings(
    ctx: &Context,
    decls: &[ParamDecl],
    ty: TypeHandle,
) -> BuildResult<Vec<BoundParam>> {
    let params = declared_params(ctx, decls)?;
    Ok(DeclaredParams::new(ctx, &params)
        .params()
        .iter()
        .map(|param| BoundParam::new(ctx, param, PayloadTyArg::Ty(ty)))
        .collect())
}

/// The identity of the parameter `decl` declares, as the dialects hold it.
fn declared_id(decl: &ParamDecl) -> (&str, u64) {
    let id = decl.id();
    (&id.owner, id.slot as u64)
}

/// The binders in scope around `callee`, the function `name`, beside its
/// own: its struct's, for a method, and for a nested function each
/// enclosing function's and its struct's, innermost first.
fn scope_binders<'d>(
    name: &'d str,
    callee: &'d FunctionDeclaration,
    declarations: &'d Declarations,
) -> Vec<&'d ParamDecl> {
    let mut binders = Vec::new();
    let mut scope = Some((name, callee));
    while let Some((name, declaration)) = scope {
        if !std::ptr::eq(declaration, callee) {
            binders.extend(declaration.argument_binders());
        }
        if let Some(owner) = mojito_symbol::symbol::split_method_symbol(name)
            .and_then(|(owner, _)| declarations.structure(owner))
        {
            binders.extend(owner.argument_binders());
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

#[cfg(test)]
mod tests {
    use super::{
        Declared, DefaultBindings, OmittedDefault, literal_constant, literal_type,
        omitted_arguments, passes_positionally,
    };
    use mojito_common::literal::IntLiteral;
    use mojito_dialect::declarations::Declarations;
    use mojito_dialect::kgen::param::domain::closed_type;
    use mojito_dialect::lit::type_decl_info::TypeDeclInfo;
    use mojito_dialect::value::Const;
    use mojito_types::types::Ty;

    use crate::call_shape::tests::{context, declaration, shape};

    const NAMES: [&str; 3] = ["a", "b", "c"];
    const REQUIRED: [bool; 3] = [true, false, false];

    #[test]
    fn each_slot_left_out_takes_its_literal_default_at_its_type() {
        let ctx = context();
        let shape = shape(&ctx, &declaration(&NAMES, &REQUIRED, None, false));
        let declared = Declared {
            declarations: &Declarations::default(),
            types: &TypeDeclInfo::default(),
        };
        let omitted = omitted_arguments(
            &ctx,
            &shape,
            &DefaultBindings::default(),
            (1, &["c"]),
            declared,
        )
        .expect("the call binds");
        let [default] = omitted.as_slice() else {
            panic!("one slot is left out, not {}", omitted.len());
        };
        assert_eq!((default.slot, default.name.as_str()), (1, "b"));
        assert_eq!(default.ty, closed_type(&ctx, &Ty::int()));
        assert!(!default.owned);
        let OmittedDefault::Constant(literal) = default.default else {
            panic!("a literal default is a constant");
        };
        assert_eq!(
            literal_type(&ctx, literal).expect("is a literal"),
            closed_type(&ctx, &Ty::int_literal_of(&IntLiteral::from(2)))
        );
        assert!(matches!(
            literal_constant(&ctx, literal),
            Ok(Const::IntLiteral(_))
        ));
    }

    #[test]
    fn operands_that_do_not_bind_are_an_error() {
        let ctx = context();
        let shape = shape(&ctx, &declaration(&NAMES, &REQUIRED, None, false));
        let declared = Declared {
            declarations: &Declarations::default(),
            types: &TypeDeclInfo::default(),
        };
        let bound = omitted_arguments(
            &ctx,
            &shape,
            &DefaultBindings::default(),
            (1, &["z"]),
            declared,
        );
        assert!(bound.is_err());
    }

    #[test]
    fn a_default_goes_positionally_only_after_every_earlier_positional_slot() {
        let ctx = context();
        let positional = shape(&ctx, &declaration(&NAMES, &REQUIRED, None, false));
        assert!(passes_positionally(&positional, 1, 1));
        assert!(!passes_positionally(&positional, 1, 2));
        let keyword = shape(&ctx, &declaration(&NAMES, &REQUIRED, Some(1), false));
        assert!(!passes_positionally(&keyword, 1, 1));
    }
}
