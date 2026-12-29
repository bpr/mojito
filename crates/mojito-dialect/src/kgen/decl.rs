//! A function declaration as its generator's signature.
//!
//! The declaration crosses as upstream's slots wherever one holds it:
//!
//! - `funcTypeGenerator`, a `!kgen.generator` of its `param_list` over the
//!   `!kgen.func` of its signature ([`super::func`]). A method's receiver is
//!   the function's first input, named `self` and typed as it is declared, or
//!   `kgen.param<Self>` when it declares no type of its own, as upstream's
//!   method signature holds it. Each argument default is its pog's
//!   default ([`PogDefault::Argument`]), and an optional argument whose value
//!   the declaration keeps elsewhere (a defaulted trait requirement's) an
//!   elided one ([`PogDefault::Elided`]); each collector's convention its
//!   input's, and a `ref` result its `!lit.ref` under the effects'
//!   `refresult`. A struct member's `where` clauses are the generator's
//!   function-level body constraints ([`ConstraintOwner::Function`]). A declaration passing its result in
//!   memory (`byref_result`) returns `None` and takes the result as its last
//!   input, an implicit one named [`BYREF_RESULT`] of convention
//!   `byref_result` after any `__error__`, as upstream's `out` argument is;
//!   Mojito types it by the result itself, as it types `__error__` by the
//!   error.
//! - `inlineLevel`, upstream's `InlineLevel` number.
//!
//! What has no upstream slot is the `mojito.fn_decl` gap ([`FnDeclAttr`]).
//! A field the signature decides is not stored a second time, and import
//! refuses, by name, a declaration whose fields break the derivation:
//! `variadic_index` is the `keyword_only` a positional collector always sets (the parameter count
//! when the collector trails every parameter, which the function type spells
//! as no keyword-only argument).

use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::context::Context;
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use crate::declaration::{
    DeclaredCollector, DeclaredFunction, FunctionDeclaration, FunctionProvenance, FunctionTypes,
    InlineLevel, ReceiverPassing,
};
use mojito_ast::ast::ArgConvention;
use mojito_common::slot::VarId;
use mojito_types::types::FuncTy;

use super::func::{FnEffects, FuncSignature, PayloadConvention, RegularArgument};
use super::ops::{Signature, signature_func};
use super::param::generator::{declared_type, signature_of};
use super::param_list::ParamList;
use super::pog::{
    BodyConstraint, ConstraintKey, ConstraintOwner, PassingKind, PogDefault, PogMetadata,
    VariadicKind,
};
use super::types::{FuncType, GeneratorType, NoneType};
use crate::lit::signature::{FnOriginMetadata, PayloadEnvironment};
use crate::lit::types::RefType;
use crate::mojito::{FnDeclAttr, OptionalName};
use crate::types::dyn_cast;

/// The name of a method signature's receiver input.
pub const RECEIVER: &str = "self";

/// The name of a signature's `byref_result` input: every declaration that
/// passes its result in memory is an initializer's, whose `out self`
/// upstream names so.
pub const BYREF_RESULT: &str = "self";

/// What the `kgen.extern_generator` of a declaration holds, before the op is
/// made, as a package's record holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionForm {
    pub signature: Signature,
    pub extra: FnDeclAttr,
}

impl FunctionForm {
    /// The form of `declared`.
    ///
    /// # Errors
    ///
    /// As [`import_declaration`].
    pub fn of(ctx: &Context, declared: &DeclaredFunction) -> Result<Self> {
        let (signature, extra) = import_declaration(ctx, declared)?;
        Ok(Self { signature, extra })
    }

    /// The types `declaration` is declared with, whose form this is: what
    /// [`Self::of`] made the form of.
    ///
    /// # Errors
    ///
    /// A signature that is not `declaration`'s.
    pub fn types(&self, ctx: &Context, declaration: &FunctionDeclaration) -> Result<FunctionTypes> {
        Ok(FunctionTypes {
            region_binders: self.extra.region_binders,
            ..signature_types(ctx, &self.signature, declaration)?
        })
    }
}

/// Whether the generator `signature` signs a function taking a
/// `byref_result` input, its last.
pub fn passes_byref_result(ctx: &Context, signature: TypeHandle) -> bool {
    dyn_cast::<GeneratorType>(ctx, signature)
        .and_then(|generator| dyn_cast::<FuncType>(ctx, generator.body))
        .is_some_and(|func| {
            func.metadata.conventions.last() == Some(&PayloadConvention::ByrefResult)
                && func
                    .args
                    .pogs
                    .last()
                    .is_some_and(|pog| pog.passing == PassingKind::Implicit)
        })
}

/// The types `declaration` is declared with, which `signature` signs: what
/// [`import_declaration`] made the signature of. It has no region binders, which
/// a signature does not hold.
///
/// # Errors
///
/// A signature that is not `declaration`'s.
pub fn signature_types(
    ctx: &Context,
    signature: &Signature,
    declaration: &FunctionDeclaration,
) -> Result<FunctionTypes> {
    let func = signature_func(ctx, signature.func_type_generator)?;
    let (mut inputs, results) = function_parts(ctx, func.values)?;
    let result = if declaration.byref_result() {
        inputs.pop()
    } else {
        results.first().copied()
    };
    let Some(result) = result else {
        return input_err_noloc!(
            "the signature of `{}` has no result",
            declaration.lowered_name
        );
    };
    let (param_list, availability) = declared_generics(ctx, signature.func_type_generator)?;
    let mut types = FunctionTypes {
        param_list,
        availability,
        ..FunctionTypes::positional(ctx, Vec::new(), result)
    };
    let slots = (func.args.pogs.iter().zip(&func.metadata.conventions)).zip(inputs);
    for ((pog, convention), ty) in slots {
        match pog.variadic {
            VariadicKind::PosVararg | VariadicKind::PackVararg => types.variadic = Some(ty),
            VariadicKind::KwVararg => types.kw_variadic = Some(ty),
            VariadicKind::NotVararg if *convention == PayloadConvention::ByrefError => {
                types.error = Some(ty);
            }
            VariadicKind::NotVararg if declaration.has_receiver && types.receiver.is_none() => {
                types.receiver = Some(ty);
            }
            VariadicKind::NotVararg => {
                types.parameters.push(ty);
                types.defaults.push(match &pog.default {
                    PogDefault::Argument(default) => Some(*default),
                    _ => None,
                });
            }
        }
    }
    Ok(types)
}

/// The signature and the `mojito.fn_decl` gap `declared` crosses as.
/// A shape the signature does not keep is refused by name.
pub fn import_declaration(
    ctx: &Context,
    declared: &DeclaredFunction,
) -> Result<(Signature, FnDeclAttr)> {
    let DeclaredFunction { declaration, types } = declared;
    let mut body = declared_signature(ctx, declaration, types)?.build(ctx)?;
    if declaration.byref_result() {
        let (mut inputs, results) = function_parts(ctx, body.values)?;
        inputs.extend(results);
        body.values = FunctionType::get(ctx, inputs, vec![NoneType::get(ctx).into()]).into();
        body.args.pogs.push(PogMetadata {
            name: BYREF_RESULT.to_string(),
            passing: PassingKind::Implicit,
            variadic: VariadicKind::NotVararg,
            default: PogDefault::Absent,
        });
        body.metadata
            .conventions
            .push(PayloadConvention::ByrefResult);
    }
    let body = FuncType::get(ctx, body.values, body.metadata, body.args).into();
    let Some(mut generator) = signature_of(ctx, types.param_list) else {
        return input_err_noloc!(
            "declaration `{}`'s compile-time parameters are a `!kgen.generator`",
            declaration.lowered_name
        );
    };
    let clauses = types.availability.iter().map(|clause| BodyConstraint {
        decl: ConstraintOwner::Function,
        constraint: *clause,
    });
    generator.params.body_constraints.extend(clauses);
    let func_type_generator = declared_type(ctx, GeneratorType { body, ..generator });
    let extra = FnDeclAttr {
        method: declaration.has_receiver,
        synthesized: declaration.provenance == FunctionProvenance::Synthesized,
        enclosing: declaration
            .enclosing
            .clone()
            .map_or(OptionalName::Absent, OptionalName::Some),
        region_binders: types.region_binders,
    };
    let signature = Signature {
        symbol: declaration.lowered_name.clone(),
        func_type_generator,
        inline: declaration.inline,
    };
    Ok((signature, extra))
}

/// How a signature takes the collector `declared`, of element type `ty`.
pub fn collector_input(
    ty: Option<TypeHandle>,
    declared: Option<DeclaredCollector>,
) -> Option<(TypeHandle, PayloadConvention)> {
    let convention = declared.and_then(|collector| collector.convention);
    ty.map(|ty| (ty, PayloadConvention::import(convention)))
}

/// The signature `signature`, a declared function's, and its `extra`
/// without the inputs the body slots `removed` bind: slot *i* binds input
/// *i*, a method's receiver the first.
///
/// Every input left keeps its passing kind, so a `/` or `*` marker still
/// stands where it stood among them.
///
/// # Errors
///
/// A `signature` that is no function's.
pub fn without_arguments(
    ctx: &Context,
    signature: TypeHandle,
    extra: &FnDeclAttr,
    removed: &[VarId],
) -> Result<(TypeHandle, FnDeclAttr)> {
    let Some(generator) = dyn_cast::<GeneratorType>(ctx, signature).map(|ty| ty.clone()) else {
        return input_err_noloc!("a declaration's `funcTypeGenerator` is a `!kgen.generator`");
    };
    let Some(func) = dyn_cast::<FuncType>(ctx, generator.body).map(|ty| ty.clone()) else {
        return input_err_noloc!("a declaration's generator is over a `!kgen.func`");
    };
    let kept = |slot: usize| !removed.iter().any(|&removed| removed as usize == slot);
    let (inputs, results) = function_parts(ctx, func.values)?;
    let FuncType {
        mut metadata,
        mut args,
        ..
    } = func;
    let inputs = without_slots(inputs, kept);
    metadata.conventions = without_slots(metadata.conventions, kept);
    args.pogs = without_slots(args.pogs, kept);
    let values = FunctionType::get(ctx, inputs, results).into();
    let body = FuncType::get(ctx, values, metadata, args).into();
    let signature = GeneratorType::get(
        ctx,
        generator.inputs,
        body,
        generator.params,
        generator.decls,
    );
    let extra = FnDeclAttr {
        method: extra.method && kept(0),
        ..extra.clone()
    };
    Ok((signature.into(), extra))
}

/// The signature of a body no function is declared for (the module
/// initializer): no parameters, a `None` result, and no raise.
///
/// # Errors
///
/// A type that does not import.
pub fn undeclared_signature(ctx: &Context, name: &str) -> Result<Signature> {
    let func = FuncSignature {
        arguments: Vec::new(),
        variadic: None,
        kw_variadic: None,
        positional_only: None,
        keyword_only: None,
        result: NoneType::get(ctx).into(),
        effects: FnEffects {
            throws: false,
            refresult: false,
        },
        error: None,
        origins: FnOriginMetadata {
            implicit_origins: 0,
            environment: PayloadEnvironment::Default,
        },
    };
    let func = func.build(ctx)?;
    let func = FuncType::get(ctx, func.values, func.metadata, func.args).into();
    Ok(Signature {
        symbol: name.to_string(),
        func_type_generator: ParamList::new(ctx).over(ctx, func),
        inline: InlineLevel::default(),
    })
}

/// `items`, one per input, without those of the slots not `kept`.
fn without_slots<T>(items: Vec<T>, kept: impl Fn(usize) -> bool) -> Vec<T> {
    items
        .into_iter()
        .enumerate()
        .filter(|(slot, _)| kept(*slot))
        .map(|(_, item)| item)
        .collect()
}

/// The inputs and results of the `builtin.function` a `!kgen.func`'s
/// `values` is.
pub fn function_parts(
    ctx: &Context,
    values: TypeHandle,
) -> Result<(Vec<TypeHandle>, Vec<TypeHandle>)> {
    let Some(function) = dyn_cast::<FunctionType>(ctx, values) else {
        return input_err_noloc!("a `!kgen.func`'s values are a `builtin.function`");
    };
    Ok((function.arg_types(), function.res_types()))
}

/// The signature of `declaration`, whose types are `types`, without the input
/// a `byref_result` adds.
fn declared_signature(
    ctx: &Context,
    declaration: &FunctionDeclaration,
    types: &FunctionTypes,
) -> Result<FuncSignature> {
    let name = &declaration.lowered_name;
    let count = types.parameters.len();
    let lengths = [
        declaration.param_names.len(),
        types.defaults.len(),
        declaration.required.len(),
        declaration.param_conventions.len(),
    ];
    if lengths != [count; 4] {
        return input_err_noloc!(
            "declaration `{name}` holds one name, default, `required` flag, and convention per parameter"
        );
    }
    if (declaration.required.iter().zip(&types.defaults))
        .any(|(required, default)| *required && default.is_some())
    {
        return input_err_noloc!("declaration `{name}` requires a parameter with a default");
    }
    if (
        declaration.variadic.is_some(),
        declaration.kw_variadic.is_some(),
    ) != (types.variadic.is_some(), types.kw_variadic.is_some())
    {
        return input_err_noloc!("declaration `{name}` types the collectors it declares");
    }
    if declaration.variadic.is_some() && declaration.keyword_only.is_none()
        || declaration.variadic_index != declaration.variadic.and(declaration.keyword_only)
    {
        return input_err_noloc!(
            "declaration `{name}`'s positional collector marks where its keyword-only parameters start"
        );
    }
    if !declaration.has_receiver && declaration.receiver_convention.is_some() {
        return input_err_noloc!("declaration `{name}` has a receiver convention and no receiver");
    }
    if declaration.has_receiver != types.receiver.is_some() {
        return input_err_noloc!("declaration `{name}` types the receiver it declares");
    }
    // A bare marker no parameter follows stays, for the signature to refuse.
    let keyword_only = if declaration.variadic.is_some() {
        FuncTy::keyword_only_start(declaration.keyword_only, count)
    } else {
        declaration.keyword_only
    };
    let receiver = types
        .receiver
        .map(|ty| -> Result<_> {
            Ok(RegularArgument {
                name: RECEIVER.to_string(),
                ty: receiver_input(ctx, declaration, ty)?,
                convention: PayloadConvention::import(declaration.receiver_convention),
                default: PogDefault::Absent,
            })
        })
        .transpose()?;
    let regular = (types.parameters.iter().zip(&types.defaults))
        .zip(declaration.param_names.iter().zip(&declaration.required))
        .zip(&declaration.param_conventions)
        .map(
            |(((ty, default), (name, required)), convention)| RegularArgument {
                name: name.clone(),
                ty: *ty,
                convention: PayloadConvention::import(*convention),
                default: match default {
                    Some(default) => PogDefault::Argument(*default),
                    None if *required => PogDefault::Absent,
                    None => PogDefault::Elided,
                },
            },
        );
    let bound = usize::from(declaration.has_receiver);
    Ok(FuncSignature {
        arguments: receiver.into_iter().chain(regular).collect(),
        variadic: collector_input(types.variadic, declaration.variadic),
        kw_variadic: collector_input(types.kw_variadic, declaration.kw_variadic),
        positional_only: declaration.positional_only.map(|at| at + bound),
        keyword_only: keyword_only.map(|at| at + bound),
        result: types.result,
        effects: FnEffects {
            throws: declaration.raises,
            refresult: declaration.returns_reference,
        },
        error: types.error,
        origins: FnOriginMetadata {
            implicit_origins: declaration.implicit_origins,
            environment: PayloadEnvironment::Default,
        },
    })
}

/// The compile-time parameters the generator `signature` declares, over
/// nothing, and the function's own `where` clauses.
fn declared_generics(
    ctx: &Context,
    signature: TypeHandle,
) -> Result<(TypeHandle, Vec<ConstraintKey>)> {
    let Some(mut generator) = signature_of(ctx, signature) else {
        return input_err_noloc!("a declaration's `funcTypeGenerator` is a `!kgen.generator`");
    };
    let constraints = std::mem::take(&mut generator.params.body_constraints);
    let (own, declared): (Vec<_>, Vec<_>) =
        (constraints.into_iter()).partition(|held| held.decl == ConstraintOwner::Function);
    generator.params.body_constraints = declared;
    let list = ParamList::of(&generator).over(ctx, NoneType::get(ctx).into());
    Ok((list, own.into_iter().map(|held| held.constraint).collect()))
}

/// The input the receiver of `declaration`, of the type `ty`, is, refused when
/// it is taken by address and `ty` is no `!lit.ref`, or one a receiver other
/// than a `ref` does not have.
fn receiver_input(
    ctx: &Context,
    declaration: &FunctionDeclaration,
    ty: TypeHandle,
) -> Result<TypeHandle> {
    if declaration.receiver_passing == ReceiverPassing::Value {
        return Ok(ty);
    }
    let name = &declaration.lowered_name;
    let Some(reference) = dyn_cast::<RefType>(ctx, ty) else {
        return input_err_noloc!(
            "declaration `{name}` types a receiver taken by address as no `!lit.ref`"
        );
    };
    if declaration.receiver_convention != Some(ArgConvention::Ref)
        && !reference.over_implicit_origin(ctx)
    {
        return input_err_noloc!(
            "declaration `{name}` types a receiver that is not a `ref` as a `!lit.ref` over no implicit origin"
        );
    }
    Ok(ty)
}
