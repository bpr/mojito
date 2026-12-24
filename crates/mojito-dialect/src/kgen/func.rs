//! MIR's callable types as upstream KGEN's: a function type ([`FuncTy`]) is
//! `!kgen.func`, and a generic function's or a generator's declared
//! parameters over what applying them yields are `!kgen.generator`.
//!
//! A `!kgen.func` holds upstream's three slots:
//!
//! - `values`: a `builtin.function` from the inputs, in call order, to the
//!   one result. The inputs are the regular arguments, the positional
//!   collector where the keyword-only arguments start, the keyword
//!   collector, and, for a typed `raises`, upstream's implicit
//!   `byref_error` argument `__error__`, typed by the error itself where
//!   upstream types it `!lit.ref<E, o>`.
//! - `metadata` ([`FnMetadata`]): one convention per input, the effects
//!   (`throws`, `refresult`), and `#lit.fn_origin_metadata`
//!   ([`FnOriginMetadata`]).
//! - `argListAttrs` ([`PogList`]): one pog per input, whose passing kinds
//!   hold the `/` and `*` markers and whose variadic kinds mark the
//!   collectors.
//!
//! A `!kgen.generator` holds one input type and one pog per declaration,
//! the `where` constraints as body constraints, and what a declaration
//! keeps beyond those ([`DeclExtra`]). Its body is a `!kgen.func` exactly
//! when it is a generic function's (`GenericFunc`): a `Generator` yielding
//! a function type is refused, since the two would be one type.
//!
//! Import refuses a shape export would not give back, so a round trip is
//! exact.

use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::ArgConvention;
use mojito_types::origin::{Mutability, OriginParamId};
use mojito_types::param_expr::ParamId;
use mojito_types::types::{
    FuncTy, GenericConstraint, LitOriginMut, OriginMutability, ParamDecl, TyKind,
};

use super::pog::{
    BodyConstraint, ConstraintOwner, DeclExtra, OptionalBinder, OptionalNumber, OptionalType,
    PassingKind, PogDefault, PogList, PogMetadata, VariadicKind, export_callable_default,
    export_constraint, import_callable_default, import_constraint,
};
use super::types::{FuncType, GeneratorType};
use crate::kgen::param::{PayloadBinder, export_key, import_key};
use crate::lit::origin::{binder_slot, export_origin_type, origin_type};
use crate::lit::signature::FnOriginMetadata;
use crate::lit::types::{OriginSetType, OriginType, TraitType};
use crate::types::{ExportContext, export_type, import_type};

/// The name upstream gives a raising function's implicit error argument.
pub const ERROR_ARG: &str = "__error__";

/// `#kgen.fn_metadata<[argConventions], fnEffects, metadata>`.
#[format("`<[` vec($conventions, CharSpace(`,`)) `], ` $effects `, ` $origins `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct FnMetadata {
    pub conventions: Vec<PayloadConvention>,
    pub effects: FnEffects,
    pub origins: FnOriginMetadata,
}

/// Upstream's `FnEffects` bits a MIR function type holds: `throws`, and
/// `refresult` for a `ref` result.
#[format("`<` $throws `, ` $refresult `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct FnEffects {
    pub throws: bool,
    pub refresult: bool,
}

/// An input's convention, upstream's `ArgConvention`.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadConvention {
    /// No spelled convention, which upstream's parser resolves to `imm` or
    /// `imm_mem` by the argument's register-passability. A keyword
    /// collector's convention, which a MIR function type does not keep, is
    /// this one too.
    Unspelled,
    /// `imm`, spelled.
    Imm,
    /// `mut`.
    Mut,
    /// `ref`.
    Ref,
    /// `owned_in_mem`: `var`.
    OwnedInMem,
    /// `deinit_mem`: `deinit`.
    DeinitMem,
    /// `byref_result`: `out`.
    ByrefResult,
    /// `byref_error`: the implicit error argument.
    ByrefError,
}

impl PayloadConvention {
    pub(crate) const fn import(convention: Option<ArgConvention>) -> Self {
        match convention {
            None => Self::Unspelled,
            Some(ArgConvention::Imm) => Self::Imm,
            Some(ArgConvention::Mut) => Self::Mut,
            Some(ArgConvention::Ref) => Self::Ref,
            Some(ArgConvention::Var) => Self::OwnedInMem,
            Some(ArgConvention::Deinit) => Self::DeinitMem,
            Some(ArgConvention::Out) => Self::ByrefResult,
        }
    }

    pub(crate) fn export(self) -> Result<Option<ArgConvention>> {
        Ok(match self {
            Self::Unspelled => None,
            Self::Imm => Some(ArgConvention::Imm),
            Self::Mut => Some(ArgConvention::Mut),
            Self::Ref => Some(ArgConvention::Ref),
            Self::OwnedInMem => Some(ArgConvention::Var),
            Self::DeinitMem => Some(ArgConvention::Deinit),
            Self::ByrefResult => Some(ArgConvention::Out),
            Self::ByrefError => {
                return input_err_noloc!("`byref_error` is the implicit error argument's alone");
            }
        })
    }
}

/// The `!kgen.func` standing for `func` in `ctx`. A signature export would
/// not give back is refused by name.
pub fn import_func(ctx: &Context, func: &FuncTy) -> Result<TypeHandle> {
    let count = func.params.len();
    if [
        func.names.len(),
        func.required.len(),
        func.conventions.len(),
        func.ref_params.len(),
    ] != [count; 4]
    {
        return input_err_noloc!(
            "a function type holds one name, `required` flag, convention, and `ref` contract per parameter"
        );
    }
    if func.positional_only == Some(0) || func.positional_only.is_some_and(|at| at > count) {
        return input_err_noloc!(
            "a positional-only marker follows at least one parameter, and no more than there are"
        );
    }
    if func.keyword_only.is_some_and(|at| at >= count) {
        return input_err_noloc!("a keyword-only marker precedes at least one parameter");
    }
    if let (Some(positional), Some(keyword)) = (func.positional_only, func.keyword_only)
        && positional > keyword
    {
        return input_err_noloc!("no parameter is both positional-only and keyword-only");
    }
    if func.error.is_some() && !func.raises {
        return input_err_noloc!("a function type's error type comes with `raises`");
    }
    if func.variadic.is_none() && func.variadic_convention.is_some() {
        return input_err_noloc!("a positional collector's convention comes with a collector");
    }
    let passing = |index: usize| {
        if func.positional_only.is_some_and(|at| index < at) {
            PassingKind::Pos
        } else if func.keyword_only.is_some_and(|at| index >= at) {
            PassingKind::Kw
        } else {
            PassingKind::PosOrKw
        }
    };
    let mut inputs = Vec::new();
    let mut pogs = Vec::new();
    let mut conventions = Vec::new();
    let mut push = |ty, pog, convention| {
        inputs.push(ty);
        pogs.push(pog);
        conventions.push(convention);
    };
    let collector = |variadic| PogMetadata {
        name: String::new(),
        passing: PassingKind::PosOrKw,
        variadic,
        default: PogDefault::Absent,
    };
    let variadic_at = func
        .variadic
        .as_ref()
        .map(|ty| (func.keyword_only.unwrap_or(count), ty));
    for index in 0..=count {
        if let Some((at, ty)) = variadic_at
            && at == index
        {
            push(
                import_type(ctx, ty)?,
                collector(VariadicKind::PosVararg),
                PayloadConvention::import(func.variadic_convention),
            );
        }
        if index == count {
            break;
        }
        push(
            import_type(ctx, &func.params[index])?,
            PogMetadata {
                name: func.names[index].clone(),
                passing: passing(index),
                variadic: VariadicKind::NotVararg,
                default: if func.required[index] {
                    PogDefault::Absent
                } else {
                    PogDefault::Elided
                },
            },
            PayloadConvention::import(func.conventions[index]),
        );
    }
    if let Some(ty) = &func.kw_variadic {
        push(
            import_type(ctx, ty)?,
            collector(VariadicKind::KwVararg),
            PayloadConvention::Unspelled,
        );
    }
    if let Some(error) = &func.error {
        push(
            import_type(ctx, error)?,
            PogMetadata {
                name: ERROR_ARG.to_string(),
                passing: PassingKind::Implicit,
                variadic: VariadicKind::NotVararg,
                default: PogDefault::Absent,
            },
            PayloadConvention::ByrefError,
        );
    }
    let values = FunctionType::get(ctx, inputs, vec![import_type(ctx, &func.ret)?]).into();
    let metadata = FnMetadata {
        conventions,
        effects: FnEffects {
            throws: func.raises,
            refresult: func.ref_return.is_some(),
        },
        origins: FnOriginMetadata::import(
            ctx,
            &func.environment,
            &func.ref_params,
            func.ref_return.as_deref(),
            &func.transfers,
        )?,
    };
    let args = PogList {
        pogs,
        body_constraints: Vec::new(),
    };
    Ok(FuncType::get(ctx, values, metadata, args).into())
}

/// The function type `func` stands for, its expressions into `params`.
pub fn export_func(ctx: &Context, params: &ExportContext, func: &FuncType) -> Result<FuncTy> {
    let (inputs, results) = {
        let values = func.values.deref(ctx);
        let Some(values) = values.downcast_ref::<FunctionType>() else {
            return input_err_noloc!("a `!kgen.func`'s values are a `builtin.function`");
        };
        (values.arg_types(), values.res_types())
    };
    let [ret] = results.as_slice() else {
        return input_err_noloc!("a `!kgen.func`'s values have one result");
    };
    let FnMetadata {
        conventions,
        effects,
        origins,
    } = &func.metadata;
    if conventions.len() != inputs.len() || func.args.pogs.len() != inputs.len() {
        return input_err_noloc!("a `!kgen.func` holds one convention and one pog per input");
    }
    if !func.args.body_constraints.is_empty() {
        return input_err_noloc!("a function's argument list holds no body constraints");
    }
    let mut out = FuncTy {
        environment: origins.environment(ctx, params)?,
        params: Vec::new(),
        names: Vec::new(),
        ret: export_type(ctx, params, *ret)?,
        required: Vec::new(),
        variadic: None,
        variadic_convention: None,
        kw_variadic: None,
        positional_only: None,
        keyword_only: None,
        raises: effects.throws,
        error: None,
        conventions: Vec::new(),
        ref_params: origins.ref_params(ctx, params)?,
        ref_return: origins.ref_return(ctx, params)?.map(Box::new),
        transfers: origins.transfers(ctx, params)?,
        defaults: None,
    };
    let mut positional = 0;
    let mut variadic_at = None;
    for ((ty, pog), convention) in inputs.iter().zip(&func.args.pogs).zip(conventions) {
        let ty = export_type(ctx, params, *ty)?;
        if out.error.is_some() {
            return input_err_noloc!("the implicit error argument is a function's last input");
        }
        let collector = pog.name.is_empty()
            && pog.passing == PassingKind::PosOrKw
            && pog.default == PogDefault::Absent;
        match pog.variadic {
            VariadicKind::NotVararg if pog.passing == PassingKind::Implicit => {
                if pog.name != ERROR_ARG
                    || pog.default != PogDefault::Absent
                    || *convention != PayloadConvention::ByrefError
                    || !out.raises
                {
                    return input_err_noloc!(
                        "a function's one implicit argument is a raising function's `{ERROR_ARG}`"
                    );
                }
                out.error = Some(ty);
            }
            VariadicKind::NotVararg => {
                if out.kw_variadic.is_some() {
                    return input_err_noloc!("the keyword collector follows every argument");
                }
                let index = out.params.len();
                match pog.passing {
                    PassingKind::Pos if positional == index => positional += 1,
                    PassingKind::Kw => {
                        out.keyword_only.get_or_insert(index);
                    }
                    PassingKind::PosOrKw if out.keyword_only.is_none() => {}
                    passing => {
                        return input_err_noloc!(
                            "argument `{}` cannot be `{passing:?}` here: positional-only arguments lead, keyword-only ones trail",
                            pog.name
                        );
                    }
                }
                out.required.push(match pog.default {
                    PogDefault::Absent => true,
                    PogDefault::Elided => false,
                    _ => {
                        return input_err_noloc!(
                            "a function type keeps only whether argument `{}` has a default",
                            pog.name
                        );
                    }
                });
                out.params.push(ty);
                out.names.push(pog.name.clone());
                out.conventions.push(convention.export()?);
            }
            VariadicKind::PosVararg
                if collector && out.variadic.is_none() && out.kw_variadic.is_none() =>
            {
                variadic_at = Some(out.params.len());
                out.variadic = Some(ty);
                out.variadic_convention = convention.export()?;
            }
            VariadicKind::KwVararg
                if collector
                    && *convention == PayloadConvention::Unspelled
                    && out.kw_variadic.is_none() =>
            {
                out.kw_variadic = Some(ty);
            }
            variadic => {
                return input_err_noloc!(
                    "a function type holds no `{variadic:?}` argument `{}` here",
                    pog.name
                );
            }
        }
    }
    let count = out.params.len();
    out.positional_only = (positional > 0).then_some(positional);
    if variadic_at.is_some_and(|at| Some(at) != out.keyword_only.or(Some(count))) {
        return input_err_noloc!(
            "the positional collector stands where keyword-only arguments start"
        );
    }
    if out.ref_params.len() != count {
        return input_err_noloc!("a function type holds one `ref` contract per regular argument");
    }
    if effects.refresult != out.ref_return.is_some() {
        return input_err_noloc!(
            "`refresult` marks exactly a function with a `ref` result's contract"
        );
    }
    Ok(out)
}

/// The `!kgen.generator` of `decls` over `body`, which is a `!kgen.func`
/// for a generic function.
pub fn import_generator(
    ctx: &Context,
    decls: &[ParamDecl],
    body: TypeHandle,
) -> Result<TypeHandle> {
    let mut inputs = Vec::new();
    let mut pogs = Vec::new();
    let mut extras = Vec::new();
    let mut body_constraints = Vec::new();
    for (index, decl) in decls.iter().enumerate() {
        let (input, default, variadic, extra, constraints) = match decl {
            ParamDecl::Type {
                id,
                bounds,
                trait_param,
                callable_bound,
                default,
                variadic,
                constraints,
                ..
            } => (
                TraitType::get(ctx, bounds.clone()).into(),
                default
                    .as_ref()
                    .map(|ty| import_type(ctx, ty).map(PogDefault::Type))
                    .transpose()?,
                if *variadic {
                    VariadicKind::PackVararg
                } else {
                    VariadicKind::NotVararg
                },
                DeclExtra::Type {
                    owner: id.owner.to_string(),
                    slot: id.slot as u64,
                    trait_param: trait_param
                        .as_ref()
                        .map_or(OptionalBinder::Absent, |binder| {
                            OptionalBinder::Some(PayloadBinder::from_ref(binder))
                        }),
                    callable_bound: match callable_bound {
                        Some(bound) => OptionalType::Some(import_type(ctx, bound)?),
                        None => OptionalType::Absent,
                    },
                },
                constraints.as_slice(),
            ),
            ParamDecl::Value {
                id,
                ty,
                default,
                callable_default,
                variadic,
                constraints,
                ..
            } => (
                import_type(ctx, ty)?,
                match (default, callable_default) {
                    (Some(_), Some(_)) => {
                        return input_err_noloc!(
                            "parameter `{}` has one default, a value or a callable",
                            decl.name()
                        );
                    }
                    (Some(default), None) => Some(PogDefault::Value(import_key(ctx, default)?)),
                    (None, Some(default)) => {
                        Some(PogDefault::Callable(import_callable_default(ctx, default)?))
                    }
                    (None, None) => None,
                },
                if *variadic {
                    VariadicKind::PosVararg
                } else {
                    VariadicKind::NotVararg
                },
                DeclExtra::Value {
                    owner: id.owner.to_string(),
                    slot: id.slot as u64,
                },
                constraints.as_slice(),
            ),
            ParamDecl::Origin {
                id,
                origin,
                mutability,
                lit,
                mlir_origin,
                ..
            } => (
                match mutability {
                    OriginMutability::Fixed(mutable) => {
                        origin_type(ctx, &LitOriginMut::Known(*mutable))?
                    }
                    OriginMutability::Binder(binder) => origin_type(
                        ctx,
                        &LitOriginMut::Expr(Mutability::param(binder.clone()).mut_argument()),
                    )?,
                    OriginMutability::Set => OriginSetType::get(ctx).into(),
                },
                None,
                VariadicKind::NotVararg,
                DeclExtra::Origin {
                    owner: id.owner.to_string(),
                    slot: id.slot as u64,
                    origin: origin.0,
                    lit: *lit,
                    mlir_origin: mlir_origin
                        .map_or(OptionalNumber::Absent, |id| OptionalNumber::Some(id.0)),
                },
                &[][..],
            ),
        };
        let (infer_only, keyword_only) = decl_passing(decl);
        let passing = match (infer_only, keyword_only) {
            (true, true) => {
                return input_err_noloc!(
                    "parameter `{}` is either infer-only or keyword-only",
                    decl.name()
                );
            }
            (true, false) => PassingKind::Inferred,
            (false, true) => PassingKind::Kw,
            (false, false) => PassingKind::PosOrKw,
        };
        inputs.push(input);
        pogs.push(PogMetadata {
            name: decl.name().to_string(),
            passing,
            variadic,
            default: default.unwrap_or(PogDefault::Absent),
        });
        extras.push(extra);
        for constraint in constraints {
            body_constraints.push(BodyConstraint {
                decl: ConstraintOwner::Decl(index as u64),
                constraint: import_constraint(ctx, constraint)?,
            });
        }
    }
    let params = PogList {
        pogs,
        body_constraints,
    };
    Ok(GeneratorType::get(ctx, inputs, body, params, extras).into())
}

/// The declarations `generator` holds, its expressions into `params`.
pub fn export_generator(
    ctx: &Context,
    params: &ExportContext,
    generator: &GeneratorType,
) -> Result<Vec<ParamDecl>> {
    let GeneratorType {
        inputs,
        params: list,
        decls: extras,
        ..
    } = generator;
    if list.pogs.len() != inputs.len() || extras.len() != inputs.len() {
        return input_err_noloc!(
            "a `!kgen.generator` holds one pog and one declaration per input type"
        );
    }
    let mut constraints = vec![Vec::new(); inputs.len()];
    let mut last = 0;
    for BodyConstraint { decl, constraint } in &list.body_constraints {
        let ConstraintOwner::Decl(decl) = decl else {
            return input_err_noloc!(
                "a function's own `where` clauses are its declaration's, not its parameters'"
            );
        };
        let decl = binder_slot(*decl)?;
        if decl < last || decl >= inputs.len() {
            return input_err_noloc!(
                "a body constraint names a declaration in order, of those the generator holds"
            );
        }
        last = decl;
        constraints[decl].push(export_constraint(ctx, params, *constraint)?);
    }
    inputs
        .iter()
        .zip(&list.pogs)
        .zip(extras)
        .zip(constraints)
        .map(|(((input, pog), extra), constraints)| {
            export_decl(ctx, params, *input, pog, extra, constraints)
        })
        .collect()
}

/// The MIR type of a `!kgen.generator`: a generic function's over a
/// `!kgen.func` body, a generator's over any other.
pub fn export_generator_kind(
    ctx: &Context,
    params: &ExportContext,
    generator: &GeneratorType,
) -> Result<TyKind> {
    let decls = export_generator(ctx, params, generator)?;
    let body = generator
        .body
        .deref(ctx)
        .downcast_ref::<FuncType>()
        .cloned();
    Ok(match body {
        Some(func) => TyKind::GenericFunc(Box::new(mojito_types::types::GenericFuncTy {
            decls,
            func: export_func(ctx, params, &func)?,
        })),
        None => TyKind::Generator(Box::new(mojito_types::types::GeneratorTy {
            params: decls,
            result: export_type(ctx, params, generator.body)?,
        })),
    })
}

const fn decl_passing(decl: &ParamDecl) -> (bool, bool) {
    match decl {
        ParamDecl::Type {
            infer_only,
            keyword_only,
            ..
        }
        | ParamDecl::Value {
            infer_only,
            keyword_only,
            ..
        }
        | ParamDecl::Origin {
            infer_only,
            keyword_only,
            ..
        } => (*infer_only, *keyword_only),
    }
}

fn export_decl(
    ctx: &Context,
    params: &ExportContext,
    input: TypeHandle,
    pog: &PogMetadata,
    extra: &DeclExtra,
    constraints: Vec<GenericConstraint>,
) -> Result<ParamDecl> {
    let name = pog.name.clone();
    let (infer_only, keyword_only) = match pog.passing {
        PassingKind::Inferred => (true, false),
        PassingKind::Kw => (false, true),
        PassingKind::PosOrKw => (false, false),
        passing => {
            return input_err_noloc!("parameter `{name}` cannot be passed `{passing:?}`");
        }
    };
    let id = |owner: &str, slot: u64| binder_slot(slot).map(|slot| ParamId::new(owner, slot));
    let refused = || {
        input_err_noloc!(
            "parameter `{}`'s input type, pog, and declaration disagree on its kind",
            pog.name
        )
    };
    Ok(match extra {
        DeclExtra::Type {
            owner,
            slot,
            trait_param,
            callable_bound,
        } => {
            let Some(TraitType(bounds)) = input.deref(ctx).downcast_ref::<TraitType>().cloned()
            else {
                return refused();
            };
            let default = match &pog.default {
                PogDefault::Absent => None,
                PogDefault::Type(ty) => Some(export_type(ctx, params, *ty)?),
                _ => return refused(),
            };
            ParamDecl::Type {
                id: id(owner, *slot)?,
                name,
                bounds,
                trait_param: match trait_param {
                    OptionalBinder::Absent => None,
                    OptionalBinder::Some(binder) => Some(binder.reference()?),
                },
                callable_bound: match callable_bound {
                    OptionalType::Absent => None,
                    OptionalType::Some(bound) => Some(export_type(ctx, params, *bound)?),
                },
                default,
                infer_only,
                keyword_only,
                variadic: match pog.variadic {
                    VariadicKind::NotVararg => false,
                    VariadicKind::PackVararg => true,
                    _ => return refused(),
                },
                constraints,
            }
        }
        DeclExtra::Value { owner, slot } => {
            let (default, callable_default) = match &pog.default {
                PogDefault::Absent => (None, None),
                PogDefault::Value(key) => (Some(export_key(ctx, params, *key)?), None),
                PogDefault::Callable(key) => {
                    (None, Some(export_callable_default(ctx, params, *key)?))
                }
                _ => return refused(),
            };
            ParamDecl::Value {
                id: id(owner, *slot)?,
                name,
                ty: export_type(ctx, params, input)?,
                default,
                callable_default,
                infer_only,
                keyword_only,
                variadic: match pog.variadic {
                    VariadicKind::NotVararg => false,
                    VariadicKind::PosVararg => true,
                    _ => return refused(),
                },
                constraints,
            }
        }
        DeclExtra::Origin {
            owner,
            slot,
            origin,
            lit,
            mlir_origin,
        } => {
            if pog.default != PogDefault::Absent
                || pog.variadic != VariadicKind::NotVararg
                || !constraints.is_empty()
            {
                return refused();
            }
            let input_ty = input.deref(ctx);
            let mutability = if input_ty.is::<OriginSetType>() {
                OriginMutability::Set
            } else if input_ty.is::<OriginType>() {
                drop(input_ty);
                match export_origin_type(ctx, params, input)? {
                    LitOriginMut::Known(mutable) => OriginMutability::Fixed(mutable),
                    LitOriginMut::Expr(read) => match Mutability::of_mut_argument(&read) {
                        Some(Mutability::Param(binder))
                            if Mutability::Param(binder.clone()).mut_argument() == read =>
                        {
                            OriginMutability::Binder(*binder)
                        }
                        _ => {
                            return input_err_noloc!(
                                "origin parameter `{name}`'s type `!lit.origin<{read}>` reads no `Bool` binder"
                            );
                        }
                    },
                }
            } else {
                return refused();
            };
            ParamDecl::Origin {
                id: id(owner, *slot)?,
                name,
                origin: OriginParamId(*origin),
                mutability,
                infer_only,
                keyword_only,
                lit: *lit,
                mlir_origin: match mlir_origin {
                    OptionalNumber::Absent => None,
                    OptionalNumber::Some(id) => Some(OriginParamId(*id)),
                },
            }
        }
    })
}

#[cfg(test)]
mod tests;
