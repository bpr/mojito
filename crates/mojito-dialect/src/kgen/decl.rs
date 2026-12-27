//! A function declaration as its generator's signature.
//!
//! The declaration crosses as upstream's slots wherever one holds it:
//!
//! - `funcTypeGenerator`, a `!kgen.generator` of its `param_decls` over the
//!   `!kgen.func` of its signature ([`super::func`]). A method's receiver is
//!   the function's first input, named `self` and typed as it is declared, or
//!   `kgen.param<Self>` when it declares no type of its own, as upstream's
//!   method signature holds it. Each argument default is its pog's
//!   default ([`PogDefault::Argument`]), and an optional argument whose value
//!   the declaration keeps elsewhere (a defaulted trait requirement's) an
//!   elided one ([`PogDefault::Elided`]); each collector's convention its
//!   input's, and a `ref` result the effects' `refresult`. A struct member's
//!   `where` clauses are the generator's function-level body constraints
//!   ([`ConstraintOwner::Function`]). A declaration passing its result in
//!   memory (`byref_result`) returns `None` and takes the result as its last
//!   input, an implicit one named [`BYREF_RESULT`] of convention
//!   `byref_result` after any `__error__`, as upstream's `out` argument is;
//!   Mojito types it by the result itself, as it types `__error__` by the
//!   error.
//! - `inlineLevel`, upstream's `InlineLevel` number.
//!
//! What has no upstream slot is the `mojito.fn_decl` gap ([`FnDeclAttr`]).
//! Derived fields are derived again on export, and import refuses a
//! declaration whose fields break the derivation, by name, so a round trip is
//! exact: `ref_params` is the `mut`/`ref` conventions, and `variadic_index`
//! the `keyword_only` a positional collector always sets (the parameter count
//! when the collector trails every parameter, which the function type spells
//! as no keyword-only argument).

use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::context::Context;
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_checked::checked::ResultConvention;
use mojito_checked::declaration::{FunctionDeclaration, FunctionProvenance, InlineLevel};
use mojito_common::slot::VarId;
use mojito_types::origin::{CallableEnvironment, RefTy};
use mojito_types::types::{FuncTy, TransferSet, Ty, TyKind};

use super::func::{
    PayloadConvention, export_func, export_generator, import_func, import_generator,
};
use super::ops::Signature;
use super::pog::{
    BodyConstraint, ConstraintOwner, PassingKind, PogDefault, PogMetadata, VariadicKind,
    export_arg_default, export_constraint, import_arg_default, import_constraint,
};
use super::types::{FuncType, GeneratorType, NoneType};
use crate::mojito::{FnDeclAttr, OptionalName};
use crate::types::{ExportContext, dyn_cast, isa};

/// The name of a method signature's receiver input.
pub const RECEIVER: &str = "self";

/// The name of a signature's `byref_result` input: every declaration that
/// passes its result in memory is an initializer's, whose `out self`
/// upstream names so.
pub const BYREF_RESULT: &str = "self";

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

/// The signature and the `mojito.fn_decl` gap `declaration` crosses as.
/// A shape export would not give back is refused by name.
pub fn import_declaration(
    ctx: &Context,
    declaration: &FunctionDeclaration,
) -> Result<(Signature, FnDeclAttr)> {
    let count = declaration.param_types.len();
    let lengths = [
        declaration.param_names.len(),
        declaration.defaults.len(),
        declaration.required.len(),
        declaration.param_conventions.len(),
        declaration.ref_params.len(),
    ];
    if lengths != [count; 5] {
        return input_err_noloc!(
            "declaration `{}` holds one name, default, `required` flag, convention, and `ref` flag per parameter",
            declaration.lowered_name
        );
    }
    if declaration
        .required
        .iter()
        .zip(&declaration.defaults)
        .any(|(required, default)| *required && default.is_some())
    {
        return input_err_noloc!(
            "declaration `{}` requires a parameter with a default",
            declaration.lowered_name
        );
    }
    if declaration.ref_params != declaration.conventions_mask() {
        return input_err_noloc!(
            "declaration `{}`'s `ref` flags are its `mut` and `ref` conventions",
            declaration.lowered_name
        );
    }
    if declaration.variadic.is_some() && declaration.keyword_only.is_none()
        || declaration.variadic_index != declaration.variadic.as_ref().and(declaration.keyword_only)
    {
        return input_err_noloc!(
            "declaration `{}`'s positional collector marks where its keyword-only parameters start",
            declaration.lowered_name
        );
    }
    // A bare marker no parameter follows stays, for the function type's
    // import to refuse.
    let keyword_only = if declaration.variadic.is_some() {
        FuncTy::keyword_only_start(declaration.keyword_only, count)
    } else {
        declaration.keyword_only
    };
    if !declaration.has_receiver && declaration.receiver_convention.is_some() {
        return input_err_noloc!(
            "declaration `{}` has a receiver convention and no receiver",
            declaration.lowered_name
        );
    }
    let receiver = usize::from(declaration.has_receiver);
    let mut func = FuncTy {
        environment: CallableEnvironment::default(),
        params: Vec::new(),
        names: Vec::new(),
        ret: declaration.ret_ty.clone(),
        required: Vec::new(),
        variadic: declaration.variadic.clone(),
        variadic_convention: declaration.variadic_convention,
        kw_variadic: declaration.kw_variadic.clone(),
        positional_only: declaration.positional_only.map(|at| at + receiver),
        keyword_only: keyword_only.map(|at| at + receiver),
        raises: declaration.raises,
        error: declaration.error_ty.clone(),
        conventions: Vec::new(),
        ref_params: vec![None; count + receiver],
        ref_return: None,
        transfers: TransferSet::default(),
        defaults: None,
    };
    if declaration.receiver_ref.is_some()
        && declaration.receiver_convention != Some(mojito_ast::ast::ArgConvention::Ref)
    {
        return input_err_noloc!(
            "declaration `{}` types a receiver that is not a `ref` as a `!lit.ref`",
            declaration.lowered_name
        );
    }
    if !declaration.has_receiver && declaration.receiver_ty.is_some() {
        return input_err_noloc!(
            "declaration `{}` has a receiver type and no receiver",
            declaration.lowered_name
        );
    }
    if declaration.has_receiver {
        let receiver = declaration
            .receiver_ty
            .clone()
            .unwrap_or_else(|| Ty::new(TyKind::SelfType));
        func.params.push(match declaration.receiver_ref.clone() {
            Some(reference) => Ty::lit_ref(RefTy {
                referent: receiver,
                ..reference
            }),
            None => receiver,
        });
        func.names.push(RECEIVER.to_string());
        func.required.push(true);
        func.conventions.push(declaration.receiver_convention);
    }
    func.params.extend(declaration.param_types.iter().cloned());
    func.names.extend(declaration.param_names.iter().cloned());
    func.required.extend(declaration.required.iter().copied());
    func.conventions
        .extend(declaration.param_conventions.iter().copied());
    let Some(mut body) = dyn_cast::<FuncType>(ctx, import_func(ctx, &func)?).map(|ty| ty.clone())
    else {
        return input_err_noloc!("a function type imports as a `!kgen.func`");
    };
    let mut regular = 0usize;
    for (pog, convention) in body
        .args
        .pogs
        .iter_mut()
        .zip(body.metadata.conventions.iter_mut())
    {
        match pog.variadic {
            VariadicKind::KwVararg => {
                *convention = PayloadConvention::import(declaration.kw_variadic_convention);
            }
            VariadicKind::NotVararg if pog.passing != PassingKind::Implicit => {
                if let Some(default) = regular
                    .checked_sub(receiver)
                    .and_then(|index| declaration.defaults[index].as_ref())
                {
                    pog.default = PogDefault::Argument(import_arg_default(ctx, default)?);
                }
                regular += 1;
            }
            VariadicKind::NotVararg | VariadicKind::PosVararg | VariadicKind::PackVararg => {}
        }
    }
    body.metadata.effects.refresult = declaration.returns_reference;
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
    let generator = import_generator(ctx, &declaration.param_decls, body)?;
    let func_type_generator = if declaration.availability.is_empty() {
        generator
    } else {
        let Some(mut generator) = dyn_cast::<GeneratorType>(ctx, generator).map(|ty| ty.clone())
        else {
            return input_err_noloc!("parameter declarations import as a `!kgen.generator`");
        };
        for constraint in &declaration.availability {
            generator.params.body_constraints.push(BodyConstraint {
                decl: ConstraintOwner::Function,
                constraint: import_constraint(ctx, constraint)?,
            });
        }
        GeneratorType::get(
            ctx,
            generator.inputs,
            generator.body,
            generator.params,
            generator.decls,
        )
        .into()
    };
    let extra = FnDeclAttr {
        method: declaration.has_receiver,
        synthesized: declaration.provenance == FunctionProvenance::Synthesized,
        enclosing: declaration
            .enclosing
            .clone()
            .map_or(OptionalName::Absent, OptionalName::Some),
        region_binders: import_generator(
            ctx,
            &declaration.region_binders,
            NoneType::get(ctx).into(),
        )?,
    };
    let signature = Signature {
        symbol: declaration.lowered_name.clone(),
        func_type_generator,
        inline: declaration.inline,
    };
    Ok((signature, extra))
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
    // A `ref` contract stands for each regular argument alone.
    let mut contracts = args
        .pogs
        .iter()
        .enumerate()
        .filter(|(_, pog)| {
            pog.variadic == VariadicKind::NotVararg && pog.passing != PassingKind::Implicit
        })
        .map(|(slot, _)| kept(slot));
    metadata
        .origins
        .ref_args
        .retain(|_| contracts.next().unwrap_or(true));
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
    let func = FuncTy {
        environment: CallableEnvironment::default(),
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
        transfers: TransferSet::default(),
        defaults: None,
    };
    Ok(Signature {
        symbol: name.to_string(),
        func_type_generator: import_generator(ctx, &[], import_func(ctx, &func)?)?,
        inline: InlineLevel::default(),
    })
}

/// The declaration `signature` and `extra` stand for, its expressions into
/// `params`.
pub fn export_declaration(
    ctx: &Context,
    params: &ExportContext,
    signature: &Signature,
    extra: &FnDeclAttr,
) -> Result<FunctionDeclaration> {
    let Some(mut generator) =
        dyn_cast::<GeneratorType>(ctx, signature.func_type_generator).map(|ty| ty.clone())
    else {
        return input_err_noloc!("a declaration's `funcTypeGenerator` is a `!kgen.generator`");
    };
    let (function_level, own): (Vec<_>, Vec<_>) =
        std::mem::take(&mut generator.params.body_constraints)
            .into_iter()
            .partition(|constraint| constraint.decl == ConstraintOwner::Function);
    generator.params.body_constraints = own;
    let availability = function_level
        .into_iter()
        .map(|constraint| export_constraint(ctx, params, constraint.constraint))
        .collect::<Result<Vec<_>>>()?;
    let param_decls = export_generator(ctx, params, &generator)?;
    let Some(mut body) = dyn_cast::<FuncType>(ctx, generator.body).map(|ty| ty.clone()) else {
        return input_err_noloc!("a declaration's generator is over a `!kgen.func`");
    };
    let returns_reference = std::mem::replace(&mut body.metadata.effects.refresult, false);
    let byref_result = body.args.pogs.last().is_some_and(|pog| {
        pog.passing == PassingKind::Implicit
            && pog.name == BYREF_RESULT
            && pog.variadic == VariadicKind::NotVararg
            && pog.default == PogDefault::Absent
    }) && body.metadata.conventions.last()
        == Some(&PayloadConvention::ByrefResult);
    if byref_result {
        body.args.pogs.pop();
        body.metadata.conventions.pop();
        let (mut inputs, results) = function_parts(ctx, body.values)?;
        let none: TypeHandle = NoneType::get(ctx).into();
        let (Some(result), [returned]) = (inputs.pop(), results.as_slice()) else {
            return input_err_noloc!("a `!kgen.func` has one result and an input per pog");
        };
        if *returned != none || returns_reference {
            return input_err_noloc!(
                "declaration `{}` passing its result in memory returns `None`",
                signature.symbol
            );
        }
        body.values = FunctionType::get(ctx, inputs, vec![result]).into();
    }
    let mut defaults = Vec::new();
    let mut kw_variadic_convention = None;
    for (pog, convention) in body
        .args
        .pogs
        .iter_mut()
        .zip(body.metadata.conventions.iter_mut())
    {
        match pog.variadic {
            VariadicKind::KwVararg => {
                kw_variadic_convention =
                    std::mem::replace(convention, PayloadConvention::Unspelled).export()?;
            }
            VariadicKind::NotVararg if pog.passing != PassingKind::Implicit => {
                defaults.push(match &pog.default {
                    PogDefault::Absent | PogDefault::Elided => None,
                    PogDefault::Argument(key) => {
                        let default = export_arg_default(ctx, params, *key)?;
                        pog.default = PogDefault::Elided;
                        Some(default)
                    }
                    _ => {
                        return input_err_noloc!(
                            "a declared argument's default is its value, `{}`'s is not",
                            pog.name
                        );
                    }
                });
            }
            VariadicKind::NotVararg | VariadicKind::PosVararg | VariadicKind::PackVararg => {}
        }
    }
    let mut func = export_func(ctx, params, &body)?;
    if func.environment != CallableEnvironment::default()
        || func.ref_params.iter().any(Option::is_some)
        || func.ref_return.is_some()
        || !func.transfers.0.is_empty()
    {
        return input_err_noloc!(
            "declaration `{}`'s signature holds no environment, `ref` contract, or transfer",
            signature.symbol
        );
    }
    let mut receiver_convention = None;
    let mut receiver_ty = None;
    let mut receiver_ref = None;
    if extra.method {
        let is_receiver = func.names.first().is_some_and(|name| name == RECEIVER)
            && func.required.first() == Some(&true)
            && func.keyword_only != Some(0);
        if !is_receiver {
            return input_err_noloc!(
                "method `{}`'s first input is its receiver, `self`",
                signature.symbol
            );
        }
        let mut receiver = func.params.remove(0);
        if let TyKind::Ref(reference) = receiver.kind() {
            let referent = reference.referent.clone();
            receiver_ref = Some(RefTy {
                referent: Ty::new(TyKind::SelfType),
                ..reference.clone()
            });
            receiver = referent;
        }
        receiver_ty = Some(receiver).filter(|ty| !matches!(ty.kind(), TyKind::SelfType));
        func.names.remove(0);
        func.required.remove(0);
        defaults.remove(0);
        receiver_convention = func.conventions.remove(0);
        func.positional_only = func.positional_only.map(|at| at - 1);
        func.keyword_only = func.keyword_only.map(|at| at - 1);
    }
    let count = func.params.len();
    let keyword_only = if func.variadic.is_some() {
        Some(func.keyword_only.unwrap_or(count))
    } else {
        func.keyword_only
    };
    let mut declaration = FunctionDeclaration {
        lowered_name: signature.symbol.clone(),
        param_names: func.names,
        param_types: func.params,
        required: func.required,
        defaults,
        variadic_index: func.variadic.as_ref().and(keyword_only),
        variadic: func.variadic,
        variadic_convention: func.variadic_convention,
        kw_variadic: func.kw_variadic,
        kw_variadic_convention,
        positional_only: func.positional_only,
        keyword_only,
        param_decls,
        has_receiver: extra.method,
        receiver_convention,
        result_convention: ResultConvention::slot_if(byref_result),
        param_conventions: func.conventions,
        ret_ty: func.ret,
        returns_reference,
        raises: func.raises,
        error_ty: func.error,
        ref_params: Vec::new(),
        receiver_ty,
        receiver_ref,
        availability,
        enclosing: match &extra.enclosing {
            OptionalName::Some(name) => Some(name.clone()),
            OptionalName::Absent => None,
        },
        region_binders: region_binders(ctx, params, extra.region_binders)?,
        inline: signature.inline,
        provenance: if extra.synthesized {
            FunctionProvenance::Synthesized
        } else {
            FunctionProvenance::Source
        },
    };
    declaration.ref_params = declaration.conventions_mask();
    Ok(declaration)
}

fn region_binders(
    ctx: &Context,
    params: &ExportContext,
    handle: TypeHandle,
) -> Result<Vec<mojito_types::types::ParamDecl>> {
    let Some(generator) = dyn_cast::<GeneratorType>(ctx, handle) else {
        return input_err_noloc!("a declaration's region binders are a `!kgen.generator`");
    };
    if !isa::<NoneType>(ctx, generator.body) {
        return input_err_noloc!("a declaration's region binders are over `kgen.none`");
    }
    export_generator(ctx, params, &generator)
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
pub(super) fn function_parts(
    ctx: &Context,
    values: TypeHandle,
) -> Result<(Vec<TypeHandle>, Vec<TypeHandle>)> {
    let Some(function) = dyn_cast::<FunctionType>(ctx, values) else {
        return input_err_noloc!("a `!kgen.func`'s values are a `builtin.function`");
    };
    Ok((function.arg_types(), function.res_types()))
}
