//! What two declarations are compared by to be one overload, or a requirement
//! and its witness: their parameter lists and the types their signatures
//! spell, whatever declares and names the parameters.

use mojito_dialect::kgen::declared_params::{DeclaredParam, DeclaredParams};
use mojito_dialect::kgen::func::{FnEffects, FnMetadata, PayloadConvention};
use mojito_dialect::kgen::param::generator::{contract_identity, declared_type, retaining};
use mojito_dialect::kgen::pog::{PassingKind, PogDefault, PogList, PogMetadata, VariadicKind};
use mojito_dialect::kgen::types::{FuncType, GeneratorType};
use mojito_dialect::kgen::utils::signature_types;
use mojito_dialect::lit::signature::{FnOriginMetadata, PayloadEnvironment, PayloadRefArg};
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
    /// The types the function type `func` spells.
    #[must_use]
    pub fn of(ctx: &Context, func: &FuncType) -> Self {
        let mut spelled = Self::default();
        let mut types = signature_types(ctx, func).into_iter().map(AstType);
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
                environment: PayloadEnvironment::Default,
                ref_args: vec![PayloadRefArg::Plain; self.arguments.len()],
                ref_result: PayloadRefArg::Plain,
            },
        };
        let results = self.result.iter().map(|ty| ty.0).collect();
        let args = PogList {
            pogs,
            body_constraints: Vec::new(),
        };
        FuncType::get(
            ctx,
            FunctionType::get(ctx, inputs, results).into(),
            metadata,
            args,
        )
        .into()
    }
}

impl AstType {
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
