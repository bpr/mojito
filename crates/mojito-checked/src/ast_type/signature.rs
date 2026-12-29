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
        declared(ctx, self.signature(ctx))
    }

    /// The signature [`Self::function`] is the type of.
    fn signature(&self, ctx: &Context) -> FuncType {
        let (pogs, inputs): (Vec<PogMetadata>, Vec<TypeHandle>) = (self
            .arguments
            .iter()
            .map(|ty| (VariadicKind::NotVararg, ty)))
        .chain(
            self.collector
                .iter()
                .map(|ty| (VariadicKind::PosVararg, ty)),
        )
        .chain(self.keywords.iter().map(|ty| (VariadicKind::KwVararg, ty)))
        .map(|(variadic, ty)| (PassingKind::PosOrKw, variadic, ty))
        .chain((self.error.iter()).map(|ty| (PassingKind::Implicit, VariadicKind::NotVararg, ty)))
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

/// What a function-type expression spells beside the types of its signature
/// ([`SignatureTypes`]).
#[derive(Clone, Debug)]
pub struct SpelledContract {
    /// Each regular argument's name and convention.
    pub arguments: Vec<(String, Option<ArgConvention>)>,
    /// The positional collector's convention.
    pub collector: Option<ArgConvention>,
    /// Whether its result is a `ref` one, typed `!lit.ref`.
    pub returns_reference: bool,
    pub origins: FnOriginMetadata,
}

/// The type of the function whose signature is `func`.
fn declared(ctx: &Context, func: FuncType) -> TypeHandle {
    FuncType::get(ctx, func.values, func.metadata, func.args).into()
}

impl AstType {
    /// The function type a function-type expression spells, of the declared
    /// types `spelled` under `contract`: a by-address argument's and a `ref`
    /// result's is its `!lit.ref`.
    #[must_use]
    pub fn function(ctx: &Context, spelled: &SignatureTypes, contract: SpelledContract) -> Self {
        let mut func = spelled.signature(ctx);
        let mut regular = contract.arguments.into_iter();
        let conventions = &mut func.metadata.conventions;
        for (pog, convention) in func.args.pogs.iter_mut().zip(conventions) {
            match (pog.passing, pog.variadic) {
                (PassingKind::Implicit, _) => {
                    pog.name = ERROR_ARG.to_string();
                    *convention = PayloadConvention::ByrefError;
                }
                (_, VariadicKind::NotVararg) => {
                    if let Some((name, declared)) = regular.next() {
                        pog.name = name;
                        *convention = PayloadConvention::import(declared);
                    }
                }
                (_, VariadicKind::PosVararg) => {
                    *convention = PayloadConvention::import(contract.collector);
                }
                (_, VariadicKind::KwVararg | VariadicKind::PackVararg) => {}
            }
        }
        func.metadata.effects.refresult = contract.returns_reference;
        func.metadata.origins = contract.origins;
        Self(declared(ctx, func))
    }

    /// Whether two generic functions take arguments of the same types over the
    /// same parameters, so that a call could not tell them apart; false when
    /// either is no generic function.
    #[must_use]
    pub fn takes_same_arguments(self, ctx: &Context, other: Self) -> bool {
        let generic = |ty: Self| {
            let generator = ty.generic_func(ctx)?.clone();
            let taken = SignatureTypes::taken(ctx, &*Self(generator.body).dyn_cast(ctx)?);
            Some((generator, taken))
        };
        generic(self).zip(generic(other)).is_some_and(
            |((declared, taken), (other_declared, other_taken))| {
                taken.are_same_over(ctx, &declared, (&other_taken, &other_declared))
            },
        )
    }
}
