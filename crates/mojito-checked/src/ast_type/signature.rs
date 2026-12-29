//! What two declarations are compared by to be one overload, or a requirement
//! and its witness: their parameter lists and the types their signatures
//! spell, whatever declares and names the parameters.

use mojito_ast::ast::ArgConvention;
use mojito_dialect::call_contract::value_types;
use mojito_dialect::kgen::declared_params::{DeclaredParam, DeclaredParams};
use mojito_dialect::kgen::func::{ERROR_ARG, FnEffects, FnMetadata, PayloadConvention};
use mojito_dialect::kgen::param::generator::{contract_identity, declared_type, retaining};
use mojito_dialect::kgen::pog::{PassingKind, PogDefault, PogList, PogMetadata, VariadicKind};
use mojito_dialect::kgen::types::{FuncType, GeneratorType};
use mojito_dialect::lit::signature::{FnOriginMetadata, PayloadEnvironment};
use mojito_dialect::types::PayloadTyArg;
use pliron::builtin::types::FunctionType;
use pliron::context::Context;
use pliron::r#type::TypeHandle;

use super::AstType;

/// The types a signature spells, by what each types.
#[derive(Clone, Debug, Default)]
pub struct SignatureTypes {
    /// The regular arguments'.
    pub arguments: Vec<AstType>,
    /// The positional collector's.
    pub collector: Option<AstType>,
    /// The keyword collector's.
    pub keywords: Option<AstType>,
    pub error: Option<AstType>,
    pub result: Option<AstType>,
}

impl SignatureTypes {
    /// The types the function type `func` spells: the value's of an argument
    /// or a result it types as an address.
    #[must_use]
    pub fn of(ctx: &Context, func: &FuncType) -> Self {
        let mut spelled = Self::default();
        let mut types = value_types(ctx, func).into_iter().map(AstType);
        let conventions = &func.metadata.conventions;
        for ((pog, convention), ty) in (func.args.pogs.iter().zip(conventions)).zip(&mut types) {
            match pog.variadic {
                _ if *convention == PayloadConvention::ByrefError => spelled.error = Some(ty),
                VariadicKind::NotVararg => spelled.arguments.push(ty),
                VariadicKind::KwVararg => spelled.keywords = Some(ty),
                VariadicKind::PosVararg | VariadicKind::PackVararg => spelled.collector = Some(ty),
            }
        }
        spelled.result = types.next();
        spelled
    }

    /// Whether the types over the parameters `declared` lists are `other`'s
    /// over `other_declared`'s, each parameter standing for the other list's
    /// at its position.
    ///
    /// The parameters are those a call binds by position. An origin, and an
    /// origin's `mut=` parameter, is told apart only where a type names it.
    /// What a parameter is named, its default, and how a bracket passes it are
    /// no part of either ([`contract_identity`]).
    #[must_use]
    pub fn are_same_over(
        &self,
        ctx: &Context,
        declared: &GeneratorType,
        (other, other_declared): (&Self, &GeneratorType),
    ) -> bool {
        self.contract(ctx, declared)
            .is_equal_canon(ctx, other.contract(ctx, other_declared))
    }

    /// The types the function type `func` takes, without what it raises and
    /// returns.
    fn taken(ctx: &Context, func: &FuncType) -> Self {
        Self {
            error: None,
            result: None,
            ..Self::of(ctx, func)
        }
    }

    /// The function of these types, generic over the parameters of `declared`
    /// a call binds by position, each its own by its position.
    fn contract(&self, ctx: &Context, declared: &GeneratorType) -> AstType {
        let bound: Vec<usize> = (DeclaredParams::new(ctx, declared).params().iter())
            .enumerate()
            .filter(|(_, param)| DeclaredParam::is_argument(param))
            .map(|(position, _)| position)
            .collect();
        let signature = GeneratorType {
            body: self.function(ctx),
            ..retaining(declared, &bound)
        };
        AstType(declared_type(ctx, contract_identity(ctx, signature)))
    }

    /// The function type of these types that says nothing else of them.
    pub(super) fn function(&self, ctx: &Context) -> TypeHandle {
        declared(ctx, self.signature(ctx, self.arguments.len()))
    }

    /// The signature [`Self::function`] is the type of, its positional
    /// collector ahead of the regular argument at `collector`.
    fn signature(&self, ctx: &Context, collector: usize) -> FuncType {
        let regular = |ty| (VariadicKind::NotVararg, ty);
        let (before, after) = self.arguments.split_at(collector);
        let (pogs, inputs): (Vec<PogMetadata>, Vec<TypeHandle>) = (before.iter().map(regular))
            .chain(
                self.collector
                    .iter()
                    .map(|ty| (VariadicKind::PosVararg, ty)),
            )
            .chain(after.iter().map(regular))
            .chain(self.keywords.iter().map(|ty| (VariadicKind::KwVararg, ty)))
            .map(|(variadic, ty)| (PassingKind::PosOrKw, variadic, ty))
            .chain(
                (self.error.iter()).map(|ty| (PassingKind::Implicit, VariadicKind::NotVararg, ty)),
            )
            .map(|(passing, variadic, ty)| {
                let pog = PogMetadata {
                    name: String::new(),
                    passing,
                    variadic,
                    default: PogDefault::Absent,
                };
                (pog, ty.0)
            })
            .unzip();
        let metadata = FnMetadata {
            conventions: vec![PayloadConvention::Unspelled; inputs.len()],
            effects: FnEffects {
                throws: self.error.is_some(),
                refresult: false,
            },
            origins: FnOriginMetadata {
                implicit_origins: 0,
                environment: PayloadEnvironment::Default,
            },
        };
        let results = self.result.iter().map(|ty| ty.0).collect();
        let args = PogList {
            pogs,
            body_constraints: Vec::new(),
        };
        FuncType {
            values: FunctionType::get(ctx, inputs, results).into(),
            metadata,
            args,
        }
    }
}

/// What a signature spells of a regular argument beside its type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpelledArgument {
    pub name: String,
    pub convention: Option<ArgConvention>,
    /// How a call passes it.
    pub passing: PassingKind,
    /// Whether a call passes it, for want of a default.
    pub required: bool,
}

impl SpelledArgument {
    /// The regular arguments of the names, conventions, and `required` flags
    /// given, those before the position `positional_only` passed by position
    /// alone and those from `keyword_only` by name alone.
    #[must_use]
    pub fn list(
        names: &[String],
        conventions: &[Option<ArgConvention>],
        required: &[bool],
        (positional_only, keyword_only): (Option<usize>, Option<usize>),
    ) -> Vec<Self> {
        (names.iter().zip(conventions).zip(required).enumerate())
            .map(|(at, ((name, convention), required))| Self {
                name: name.clone(),
                convention: *convention,
                passing: if positional_only.is_some_and(|end| at < end) {
                    PassingKind::Pos
                } else if keyword_only.is_some_and(|start| at >= start) {
                    PassingKind::Kw
                } else {
                    PassingKind::PosOrKw
                },
                required: *required,
            })
            .collect()
    }
}

/// What a signature spells beside its types ([`SignatureTypes`]).
#[derive(Clone, Debug)]
pub struct SpelledContract {
    pub arguments: Vec<SpelledArgument>,
    /// The positional collector's convention.
    pub collector: Option<ArgConvention>,
    pub raises: bool,
    /// Whether its result is a `ref` one, typed `!lit.ref`.
    pub returns_reference: bool,
    pub origins: FnOriginMetadata,
}

/// The type of the function whose signature is `func`.
fn declared(ctx: &Context, func: FuncType) -> TypeHandle {
    FuncType::get(ctx, func.values, func.metadata, func.args).into()
}

impl AstType {
    /// The function type of the declared types `spelled` under `contract`, a
    /// function-type expression's or a declaration's: a by-address argument's
    /// and a `ref` result's is its `!lit.ref`.
    ///
    /// The arguments after a positional collector are those passed by name
    /// alone.
    #[must_use]
    pub fn function(ctx: &Context, spelled: &SignatureTypes, contract: SpelledContract) -> Self {
        let collector = (contract.arguments.iter())
            .position(|argument| argument.passing == PassingKind::Kw)
            .unwrap_or(spelled.arguments.len());
        let mut func = spelled.signature(ctx, collector);
        let mut regular = contract.arguments.into_iter();
        let conventions = &mut func.metadata.conventions;
        for (pog, convention) in func.args.pogs.iter_mut().zip(conventions) {
            match (pog.passing, pog.variadic) {
                (PassingKind::Implicit, _) => {
                    pog.name = ERROR_ARG.to_string();
                    *convention = PayloadConvention::ByrefError;
                }
                (_, VariadicKind::NotVararg) => {
                    if let Some(argument) = regular.next() {
                        pog.name = argument.name;
                        pog.passing = argument.passing;
                        pog.default = if argument.required {
                            PogDefault::Absent
                        } else {
                            PogDefault::Elided
                        };
                        *convention = PayloadConvention::import(argument.convention);
                    }
                }
                (_, VariadicKind::PosVararg) => {
                    *convention = PayloadConvention::import(contract.collector);
                }
                (_, VariadicKind::KwVararg | VariadicKind::PackVararg) => {}
            }
        }
        func.metadata.effects = FnEffects {
            throws: contract.raises,
            refresult: contract.returns_reference,
        };
        func.metadata.origins = contract.origins;
        Self(declared(ctx, func))
    }

    /// This function type, generic or not, of the capture environment
    /// `environment`; any other type itself.
    #[must_use]
    pub fn in_environment(self, ctx: &Context, environment: PayloadEnvironment) -> Self {
        let Some(mut func) = self.callable(ctx) else {
            return self;
        };
        func.metadata.origins.environment = environment;
        self.with_signature(ctx, declared(ctx, func))
    }

    /// This function type, generic or not, with each type of its signature what
    /// `f` makes of it ([`FuncType::try_map_types`]); any other type itself.
    ///
    /// # Errors
    ///
    /// What `f` refuses.
    pub fn try_map_signature<E>(
        self,
        ctx: &Context,
        mut f: impl FnMut(Self) -> Result<Self, E>,
    ) -> Result<Self, E> {
        let Some(func) = self.callable(ctx) else {
            return Ok(self);
        };
        let body = func.try_map_types(ctx, |ty| f(Self(ty)).map(|ty| ty.0))?;
        Ok(self.with_signature(ctx, body))
    }

    /// Whether a call of a value of this function type may leave an argument
    /// out whose default the type does not say the function of.
    #[must_use]
    pub fn elides_defaults(self, ctx: &Context) -> bool {
        self.callable(ctx).is_some_and(|func| {
            (func.args.pogs.iter()).any(|pog| pog.default == PogDefault::Elided)
        })
    }

    /// The function whose defaults the arguments a call of a value of this type
    /// leaves out take, and what it is applied to; `None` for a type that names
    /// none.
    #[must_use]
    pub fn declared_defaults(self, ctx: &Context) -> Option<(String, Vec<PayloadTyArg>)> {
        (self.callable(ctx)?.args.pogs.into_iter()).find_map(|pog| match pog.default {
            PogDefault::Declared { symbol, arguments } => Some((symbol, arguments)),
            _ => None,
        })
    }

    /// This function type with each default whose function it does not say the
    /// one `symbol` declares, applied to `arguments`.
    #[must_use]
    pub fn declaring_defaults(
        self,
        ctx: &Context,
        symbol: &str,
        arguments: &[PayloadTyArg],
    ) -> Self {
        let Some(mut func) = self.callable(ctx) else {
            return self;
        };
        for pog in &mut func.args.pogs {
            if pog.default == PogDefault::Elided {
                pog.default = PogDefault::Declared {
                    symbol: symbol.to_string(),
                    arguments: arguments.to_vec(),
                };
            }
        }
        self.with_signature(ctx, declared(ctx, func))
    }

    /// The function type `body` over the parameters this function type, generic
    /// or not, declares.
    fn with_signature(self, ctx: &Context, body: TypeHandle) -> Self {
        Self(self.generic_func(ctx).map_or(body, |generator| {
            declared_type(
                ctx,
                GeneratorType {
                    body,
                    ..generator.clone()
                },
            )
        }))
    }

    /// Whether two functions take arguments of the same types, two generic ones
    /// over the same parameters, so that a call could not tell them apart; false
    /// when either is no function, or one alone is generic.
    #[must_use]
    pub fn takes_same_arguments(self, ctx: &Context, other: Self) -> bool {
        let taken = |ty: Self| Some(SignatureTypes::taken(ctx, &ty.callable(ctx)?));
        let Some((taken, other_taken)) = taken(self).zip(taken(other)) else {
            return false;
        };
        match (self.generic_func(ctx), other.generic_func(ctx)) {
            (Some(declared), Some(other_declared)) => {
                taken.are_same_over(ctx, &declared, (&other_taken, &other_declared))
            }
            (None, None) => {
                Self(taken.function(ctx)).is_equal_canon(ctx, Self(other_taken.function(ctx)))
            }
            _ => false,
        }
    }
}
