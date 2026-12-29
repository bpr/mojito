//! Callable types as upstream KGEN's: a function type ([`FuncTy`]) is
//! `!kgen.func`, and a generic function's or a generator's declared parameters
//! over what applying them yields are `!kgen.generator`.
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
//! when it is a generic function's. One that yields a function type is over
//! a generator of no parameters over that function
//! ([`crate::kgen::param::generator::body_of`]).
//!
//! Import refuses a shape the type does not keep.

use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::ArgConvention;
use mojito_types::origin::Mutability;
use mojito_types::types::{FuncTy, LitOriginMut, OriginMutability, ParamDecl, Ty};

use super::pog::{
    BodyConstraint, ConstraintOwner, DeclExtra, OptionalBinder, OptionalNumber, OptionalType,
    PassingKind, PogDefault, PogList, PogMetadata, VariadicKind, import_callable_default,
    import_constraint,
};
use super::types::{FuncType, GeneratorType};
use crate::kgen::param::{PayloadBinder, import_key};
use crate::lit::origin::origin_type;
use crate::lit::signature::FnOriginMetadata;
use crate::lit::types::{OriginSetType, RefType, TraitType};
use crate::types::{PayloadTyArg, dyn_cast, import_ty_args, import_type, isa};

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

/// Upstream's `FnEffects` bits a function type holds: `throws`, and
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
    /// `imm_mem` by the argument's register-passability. A keyword collector's
    /// convention, which a function type does not keep, is this one too.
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
    /// The convention an argument is declared with, spelled or not.
    pub const fn import(convention: Option<ArgConvention>) -> Self {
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

    /// The convention an argument spells, if any: the way back of
    /// [`Self::import`].
    ///
    /// # Errors
    ///
    /// The implicit error argument's, which no argument spells.
    pub fn export(self) -> Result<Option<ArgConvention>> {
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

impl FuncType {
    /// The function type with each type of its signature rewritten by `f`: the
    /// arguments, collectors and a typed `raises` among them, then the result,
    /// then the types a declared default's function is applied to.
    ///
    /// Its environment and the origins it captures are kept.
    pub fn try_map_types<E>(
        &self,
        ctx: &Context,
        mut f: impl FnMut(TypeHandle) -> std::result::Result<TypeHandle, E>,
    ) -> std::result::Result<TypeHandle, E> {
        let mut map = |types: Vec<TypeHandle>| types.into_iter().map(&mut f).collect();
        let values = match dyn_cast::<FunctionType>(ctx, self.values) {
            Some(values) => {
                let inputs = map(values.arg_types())?;
                let results: std::result::Result<_, E> = map(values.res_types());
                FunctionType::get(ctx, inputs, results?).into()
            }
            None => self.values,
        };
        let mut args = self.args.clone();
        for pog in &mut args.pogs {
            if let PogDefault::Declared { arguments, .. } = &mut pog.default {
                for argument in arguments {
                    if let PayloadTyArg::Ty(ty) = argument {
                        *ty = f(*ty)?;
                    }
                }
            }
        }
        Ok(Self::get(ctx, values, self.metadata.clone(), args).into())
    }
}

/// A function's signature over the types of its inputs, before
/// [`Self::build`] orders them as a `!kgen.func`'s.
#[derive(Debug, Clone)]
pub struct FuncSignature {
    /// The regular arguments, a method's receiver first.
    pub arguments: Vec<RegularArgument>,
    /// The positional collector's element type and convention.
    pub variadic: Option<(TypeHandle, PayloadConvention)>,
    /// The keyword collector's.
    pub kw_variadic: Option<(TypeHandle, PayloadConvention)>,
    pub positional_only: Option<usize>,
    /// Where the keyword-only arguments start, and a positional collector
    /// sits; the collector trails every argument when there is none.
    pub keyword_only: Option<usize>,
    pub result: TypeHandle,
    pub effects: FnEffects,
    /// What a typed `raises` names.
    pub error: Option<TypeHandle>,
    pub origins: FnOriginMetadata,
}

/// One regular argument of a [`FuncSignature`].
#[derive(Debug, Clone)]
pub struct RegularArgument {
    pub name: String,
    pub ty: TypeHandle,
    pub convention: PayloadConvention,
    pub default: PogDefault,
}

impl FuncSignature {
    /// The `!kgen.func` of the signature, its slots yet to be uniqued.
    ///
    /// # Errors
    ///
    /// A shape the type does not keep, refused by name.
    pub fn build(self, ctx: &Context) -> Result<FuncType> {
        let count = self.arguments.len();
        let reference = |ty| isa::<RefType>(ctx, ty);
        if (self.arguments.iter()).any(|argument| {
            argument.convention == PayloadConvention::Ref && !reference(argument.ty)
        }) {
            return input_err_noloc!("a function type types its `ref` argument by its value");
        }
        if self.effects.refresult && !reference(self.result) {
            return input_err_noloc!("a function type types its `ref` result by its value");
        }
        if self.positional_only == Some(0) || self.positional_only.is_some_and(|at| at > count) {
            return input_err_noloc!(
                "a positional-only marker follows at least one parameter, and no more than there are"
            );
        }
        if self.keyword_only.is_some_and(|at| at >= count) {
            return input_err_noloc!("a keyword-only marker precedes at least one parameter");
        }
        if let (Some(positional), Some(keyword)) = (self.positional_only, self.keyword_only)
            && positional > keyword
        {
            return input_err_noloc!("no parameter is both positional-only and keyword-only");
        }
        if self.error.is_some() && !self.effects.throws {
            return input_err_noloc!("a function type's error type comes with `raises`");
        }
        let (positional_only, keyword_only) = (self.positional_only, self.keyword_only);
        let passing = |index: usize| {
            if positional_only.is_some_and(|at| index < at) {
                PassingKind::Pos
            } else if keyword_only.is_some_and(|at| index >= at) {
                PassingKind::Kw
            } else {
                PassingKind::PosOrKw
            }
        };
        let collector = |variadic, (ty, convention)| {
            let pog = PogMetadata {
                name: String::new(),
                passing: PassingKind::PosOrKw,
                variadic,
                default: PogDefault::Absent,
            };
            (ty, pog, convention)
        };
        let mut slots: Vec<(TypeHandle, PogMetadata, PayloadConvention)> = (self.arguments)
            .into_iter()
            .enumerate()
            .map(|(index, argument)| {
                let pog = PogMetadata {
                    name: argument.name,
                    passing: passing(index),
                    variadic: VariadicKind::NotVararg,
                    default: argument.default,
                };
                (argument.ty, pog, argument.convention)
            })
            .collect();
        if let Some(held) = self.variadic {
            let at = keyword_only.unwrap_or(count);
            slots.insert(at, collector(VariadicKind::PosVararg, held));
        }
        slots.extend((self.kw_variadic).map(|held| collector(VariadicKind::KwVararg, held)));
        slots.extend(self.error.map(|error| {
            let pog = PogMetadata {
                name: ERROR_ARG.to_string(),
                passing: PassingKind::Implicit,
                variadic: VariadicKind::NotVararg,
                default: PogDefault::Absent,
            };
            (error, pog, PayloadConvention::ByrefError)
        }));
        let (mut inputs, mut pogs, mut conventions) = (Vec::new(), Vec::new(), Vec::new());
        for (ty, pog, convention) in slots {
            inputs.push(ty);
            pogs.push(pog);
            conventions.push(convention);
        }
        Ok(FuncType {
            values: FunctionType::get(ctx, inputs, vec![self.result]).into(),
            metadata: FnMetadata {
                conventions,
                effects: self.effects,
                origins: self.origins,
            },
            args: PogList {
                pogs,
                body_constraints: Vec::new(),
            },
        })
    }
}

/// The `!kgen.func` standing for `func` in `ctx`. A shape the
/// type does not keep is refused by name.
pub fn import_func(ctx: &Context, func: &FuncTy) -> Result<TypeHandle> {
    let count = func.params.len();
    if [
        func.names.len(),
        func.required.len(),
        func.conventions.len(),
    ] != [count; 3]
    {
        return input_err_noloc!(
            "a function type holds one name, `required` flag, and convention per parameter"
        );
    }
    if func.variadic.is_none() && func.variadic_convention.is_some() {
        return input_err_noloc!("a positional collector's convention comes with a collector");
    }
    let default = |required| -> Result<_> {
        if required {
            return Ok(PogDefault::Absent);
        }
        func.defaults
            .as_deref()
            .map_or(Ok(PogDefault::Elided), |source| {
                Ok(PogDefault::Declared {
                    symbol: source.symbol.to_string(),
                    arguments: import_ty_args(ctx, &source.arguments)?,
                })
            })
    };
    let arguments = (func.params.iter().zip(&func.names))
        .zip(func.required.iter().zip(&func.conventions))
        .map(|((ty, name), (required, convention))| {
            Ok(RegularArgument {
                name: name.clone(),
                ty: import_type(ctx, ty)?,
                convention: PayloadConvention::import(*convention),
                default: default(*required)?,
            })
        })
        .collect::<Result<_>>()?;
    let optional = |ty: &Option<Ty>| ty.as_ref().map(|ty| import_type(ctx, ty)).transpose();
    let signature = FuncSignature {
        arguments,
        variadic: optional(&func.variadic)?
            .map(|ty| (ty, PayloadConvention::import(func.variadic_convention))),
        kw_variadic: optional(&func.kw_variadic)?.map(|ty| (ty, PayloadConvention::Unspelled)),
        positional_only: func.positional_only,
        keyword_only: func.keyword_only,
        result: import_type(ctx, &func.ret)?,
        effects: FnEffects {
            throws: func.raises,
            refresult: func.returns_reference,
        },
        error: optional(&func.error)?,
        origins: FnOriginMetadata::import(ctx, &func.environment, func.implicit_origins)?,
    };
    let func = signature.build(ctx)?;
    Ok(FuncType::get(ctx, func.values, func.metadata, func.args).into())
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

#[cfg(test)]
pub(crate) mod tests;
