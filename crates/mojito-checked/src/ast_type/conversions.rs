//! What a type converts to with no call of a declared initializer but the ones
//! the literals and `SIMD` take: upstream's zero-cost conversions
//! (`MojoParser/ExprConversions.cpp`) over its `ASTType`.

use mojito_ast::ast::Dtype;
use mojito_dialect::call_contract::{reference_contracts, value_types};
use mojito_dialect::kgen::declared_params::DeclaredParams;
use mojito_dialect::kgen::func::PayloadConvention;
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::param::attrs::UnknownAttr;
use mojito_dialect::kgen::param::generator::{
    contract_identity, declared_type, same_signature, yielded,
};
use mojito_dialect::kgen::param::order::{
    same, same_argument, same_constraint, same_origin, same_type,
};
use mojito_dialect::kgen::pog::{PogDefault, PogMetadata, VariadicKind};
use mojito_dialect::kgen::types::{
    FuncType, GeneratorType, NeverType, NoneType, ParamType, ParamTypeBody, PointerType,
    SimdDtypeSlot, SimdType, SimdWidthSlot, StructType as LiteralStructType, VariantType,
};
use mojito_dialect::lit::origin::{self, OriginKey, OriginPayload};
use mojito_dialect::lit::signature::PayloadEnvironment;
use mojito_dialect::lit::types::{OriginSetType, RefPackType, RefType, StructType};
use mojito_dialect::mangling;
use mojito_dialect::mojito::ComptimeListType;
use mojito_dialect::mojito::param::HoleAttr;
use mojito_dialect::type_facts::{environment_coerces, same_space};
use mojito_dialect::types::{PayloadDtype, PayloadTyArg, isa};
use pliron::context::Context;
use pliron::r#type::{Type, TypeHandle};

use super::{AstType, same_dtype};

/// Values.
impl AstType {
    /// Whether a value of the type is one of the type `to`, or becomes it with
    /// no declared conversion chosen.
    ///
    /// - A numeric literal, a `Bool`, or a vector fills a vector.
    /// - A pointer or a reference converts where its origin does
    ///   ([`origin::provenance_coerces`]).
    /// - A struct application converts argument by argument, and storage,
    ///   packs, and variants element by element.
    /// - A function converts to a type that raises what it raises, over the
    ///   same arguments, result, and collectors. Names and defaults are the
    ///   type's own that a call goes through, so neither is compared.
    /// - A function whose parameters are all origins is a value too, and
    ///   converts so to one that declares the same origins by position.
    ///
    /// Any other two types are one type.
    #[must_use]
    pub fn coerces(self, ctx: &Context, to: Self) -> bool {
        if self.is_equal_canon(ctx, to) {
            return true;
        }
        if let Some(vector) = to.simd(ctx) {
            return self.coerces_to_simd(ctx, &vector);
        }
        if let Some((from, to)) = self.pointer_lit_ref(ctx).zip(to.pointer_lit_ref(ctx)) {
            return reference_coerces(ctx, &from, &to);
        }
        if let Some((from, expected)) = self.pair::<StructType>(ctx, to) {
            return !self.is_pointer(ctx)
                && !to.is_pointer(ctx)
                && from.symbol == expected.symbol
                && arguments_coerce(ctx, &from.args, &expected.args, origin::coerces_to);
        }
        if let Some((from, to)) = self.pair::<ParamType>(ctx, to) {
            return parameter_coerces(ctx, &from.0, &to.0);
        }
        if let Some((from, to)) = self.pair::<RefType>(ctx, to) {
            return reference_coerces(ctx, &from, &to);
        }
        if let Some((from, to)) = self.pair::<PointerType>(ctx, to) {
            return same_space(ctx, &from.address_space, &to.address_space)
                && Self(from.element).coerces(ctx, Self(to.element));
        }
        if let Some((from, to)) = self.pair::<RefPackType>(ctx, to) {
            return elements_coerce(ctx, &from.elements, &to.elements)
                && origin::provenance_coerces(ctx, &from.origin, &to.origin);
        }
        if let Some((from, to)) = self.pair::<FuncType>(ctx, to) {
            return function_coerces(ctx, &from, &to);
        }
        if let Some((from, to)) = self
            .origin_generic_value(ctx)
            .zip(to.origin_generic_value(ctx))
        {
            return declared_list(ctx, &from).is_equal_canon(ctx, declared_list(ctx, &to))
                && Self(from.body).coerces(ctx, Self(to.body));
        }
        if let Some((from, expected)) = self.pair::<GeneratorType>(ctx, to) {
            // A generator value's type spells its parameters, where a
            // generator argument's does not.
            let named = |ty: &GeneratorType| {
                let names = ty.params.pogs.iter().map(|pog| pog.name.clone());
                names.collect::<Vec<_>>()
            };
            return named(&from) == named(&expected) && self.generator_converts(ctx, to);
        }
        if let Some((from, to)) = self.pair::<ComptimeListType>(ctx, to) {
            return Self(from.0).coerces(ctx, Self(to.0));
        }
        if let Some((from, to)) = self.pair::<LiteralStructType>(ctx, to) {
            return elements_coerce(ctx, &from.0, &to.0);
        }
        self.pair::<VariantType>(ctx, to)
            .is_some_and(|(from, to)| elements_coerce(ctx, &from.0, &to.0))
    }

    /// Whether storage of type `to` takes a value of the type.
    ///
    /// It takes what coerces to it, but for what a coercion would let slip out
    /// of loan tracking:
    ///
    /// - A reference takes a tracked origin for a tracked one, and for an
    ///   untracked one that origin alone. An immutable reference is stored as
    ///   no mutable one.
    /// - A pointer at a place binds a declared origin parameter, but only a
    ///   mutable place serves a parameter spelled `mut=True`.
    /// - A capturing function is stored as no plain `def(...)`. A call's
    ///   downward funarg keeps that coercion.
    #[must_use]
    pub fn storage_coerces(self, ctx: &Context, to: Self) -> bool {
        let untracked = |origin: OriginKey| {
            matches!(
                origin.get(ctx),
                OriginPayload::Untracked(_) | OriginPayload::Any(_)
            )
        };
        if let Some((from, to)) = self.pair::<RefType>(ctx, to) {
            return Self(from.referent).coerces(ctx, Self(to.referent))
                && (!to.is_mutable(ctx) || from.is_mutable(ctx))
                && if untracked(to.origin.origin) {
                    same_origin(ctx, from.origin.origin, to.origin.origin)
                } else {
                    !untracked(from.origin.origin)
                };
        }
        if let Some((from, to)) = self.pointer_lit_ref(ctx).zip(to.pointer_lit_ref(ctx)) {
            let binds_parameter = origin::place_owner(ctx, origin::uncast(ctx, from.origin.origin))
                .is_some()
                && origin::is_binder_projection(ctx, origin::uncast(ctx, to.origin.origin));
            return Self(from.referent).coerces(ctx, Self(to.referent))
                && if binds_parameter {
                    from.is_mutable(ctx) || !to.is_mutable(ctx)
                } else {
                    origin::provenance_coerces(ctx, &from.origin, &to.origin)
                };
        }
        if let Some((from, to)) = self.tuple_elements(ctx).zip(to.tuple_elements(ctx)) {
            return from.len() == to.len()
                && (from.iter().zip(to)).all(|(from, to)| from.storage_coerces(ctx, to));
        }
        if let Some((from, to)) = self.list_element(ctx).zip(to.list_element(ctx)) {
            return from.storage_coerces(ctx, to);
        }
        if let Some((from, to)) = self.pair::<FuncType>(ctx, to)
            && matches!(environment(&from), PayloadEnvironment::Capturing(_))
            && *environment(&to) == PayloadEnvironment::Default
        {
            return false;
        }
        self.coerces(ctx, to)
    }

    /// Whether a generator argument of the type converts to the generator type
    /// `to`: the two declare one signature, and the type's result coerces to
    /// `to`'s. False of a type that is no generator of a value.
    #[must_use]
    pub fn generator_converts(self, ctx: &Context, to: Self) -> bool {
        let Some((from, to)) = self.value_generator(ctx).zip(to.value_generator(ctx)) else {
            return false;
        };
        same_signature(ctx, &from, &to)
            && yielded(ctx, from.body)
                .ok()
                .zip(yielded(ctx, to.body).ok())
                .is_some_and(|(from, to)| Self(from).coerces(ctx, Self(to)))
    }

    /// Whether a value of the type fills the vector `vector` through one of the
    /// `@implicit` initializers `SIMD` declares.
    fn coerces_to_simd(self, ctx: &Context, vector: &SimdType) -> bool {
        let inferred = infers_width(ctx, vector);
        if vector.width == SimdWidthSlot::Known(1) && self.splats_to(ctx, &vector.dtype) {
            return true;
        }
        if self.is_bool(ctx) {
            return vector.dtype == SimdDtypeSlot::Known(PayloadDtype(Dtype::Bool)) && !inferred;
        }
        if self.is_numeric_literal(ctx) {
            return !inferred && self.splats_to(ctx, &vector.dtype);
        }
        self.simd(ctx).is_some_and(|held| {
            inferred
                && same_dtype(ctx, &held.dtype, &vector.dtype)
                && !matches!(held.width, SimdWidthSlot::Known(lanes) if lanes <= 0)
        })
    }

    /// The type and `other` as a `T` each, when both are one.
    fn pair<T: Type + Clone>(self, ctx: &Context, other: Self) -> Option<(T, T)> {
        self.dyn_cast::<T>(ctx)
            .zip(other.dyn_cast::<T>(ctx))
            .map(|(left, right)| (left.clone(), right.clone()))
    }
}

/// Callable contracts.
impl AstType {
    /// Whether a function of the type fulfills the `def(...)` trait
    /// `contract`.
    ///
    /// The rule runs one way: a function that raises nothing or only reads an
    /// argument serves a contract that raises or lets it be written. Every
    /// `where` clause of a generic function is one the contract states, or a
    /// call through the contract could break it.
    #[must_use]
    pub fn callable_bound_accepts(self, ctx: &Context, contract: Self) -> bool {
        match (self.contract_identity(ctx), contract.contract_identity(ctx)) {
            (Some(actual), Some(contract)) => {
                same_declarations(ctx, &actual, &contract)
                    && states_constraints(ctx, &contract, &actual)
                    && Self(actual.body).callable_bound_accepts(ctx, Self(contract.body))
            }
            (None, None) => self
                .pair::<FuncType>(ctx, contract)
                .is_some_and(|(actual, contract)| function_fulfills(ctx, &actual, &contract)),
            _ => false,
        }
    }

    /// Whether the two function types are one contract: over one list of
    /// parameters, whatever declares and spells each, their signatures convert
    /// to each other.
    #[must_use]
    pub fn is_same_contract(self, ctx: &Context, other: Self) -> bool {
        let converts =
            |left: Self, right: Self| left.coerces(ctx, right) && right.coerces(ctx, left);
        match (self.contract_identity(ctx), other.contract_identity(ctx)) {
            (Some(left), Some(right)) => {
                declared_list(ctx, &left).is_equal_canon(ctx, declared_list(ctx, &right))
                    && converts(Self(left.body), Self(right.body))
            }
            (None, None) => converts(self, other),
            _ => false,
        }
    }

    /// Whether the two are one generic function's type but for what declares
    /// and spells their parameters.
    #[must_use]
    pub fn same_generic_callable(self, ctx: &Context, other: Self) -> bool {
        self.generic_func(ctx).is_some()
            && other.generic_func(ctx).is_some()
            && self
                .canonical_generic_callable(ctx)
                .is_equal_canon(ctx, other.canonical_generic_callable(ctx))
    }

    /// A generic function's type with its parameters spelled by position (`$0`
    /// the first), whichever declaration owns them; any other type itself.
    #[must_use]
    pub fn canonical_generic_callable(self, ctx: &Context) -> Self {
        Self(mangling::canonical_generic_callable(ctx, self.0))
    }

    /// Whether two function types name and pass their arguments alike, leave
    /// out the same ones, and take each default from one function as far as
    /// both name it; true of any other types.
    #[must_use]
    pub fn declares_same_arguments(self, ctx: &Context, other: Self) -> bool {
        let Some((from, to)) = self.callable(ctx).zip(other.callable(ctx)) else {
            return true;
        };
        let (from, to) = (Signature::of(ctx, &from), Signature::of(ctx, &to));
        from.arguments.len() == to.arguments.len()
            && from.arguments.iter().zip(&to.arguments).all(|(from, to)| {
                from.pog.name == to.pog.name
                    && from.pog.passing == to.pog.passing
                    && same_default(ctx, &from.pog.default, &to.pog.default)
            })
    }

    /// The type of a function whose parameters are all origins
    /// ([`DeclaredParams::first_unbound`]), its parameters its own by position.
    fn origin_generic_value(self, ctx: &Context) -> Option<GeneratorType> {
        let generic = self.generic_func(ctx)?;
        (DeclaredParams::new(ctx, &generic).first_unbound().is_none())
            .then(|| contract_identity(ctx, generic.clone()))
    }

    fn contract_identity(self, ctx: &Context) -> Option<GeneratorType> {
        let generic = self.generic_func(ctx)?.clone();
        Some(contract_identity(ctx, generic))
    }
}

/// Whether `vector` leaves its width for its value to infer.
pub(super) fn infers_width(ctx: &Context, vector: &SimdType) -> bool {
    matches!(&vector.width, SimdWidthSlot::Expr(width)
        if width.isa::<HoleAttr>(ctx))
}

/// A function type's inputs by what each is.
struct Signature {
    arguments: Vec<Argument>,
    /// The positional collector, beside how many arguments it follows.
    collector: Option<(usize, Argument)>,
    /// The keyword collector.
    keywords: Option<Argument>,
    error: Option<AstType>,
    result: Option<AstType>,
}

struct Argument {
    ty: AstType,
    pog: PogMetadata,
    convention: PayloadConvention,
}

impl Signature {
    fn of(ctx: &Context, func: &FuncType) -> Self {
        let mut types = value_types(ctx, func).into_iter().map(AstType);
        let mut signature = Self {
            arguments: Vec::new(),
            collector: None,
            keywords: None,
            error: None,
            result: None,
        };
        let conventions = func.metadata.conventions.iter();
        for ((pog, convention), ty) in func.args.pogs.iter().zip(conventions).zip(&mut types) {
            if *convention == PayloadConvention::ByrefError {
                signature.error = Some(ty);
                continue;
            }
            let argument = Argument {
                ty,
                pog: pog.clone(),
                convention: *convention,
            };
            match pog.variadic {
                VariadicKind::NotVararg => signature.arguments.push(argument),
                VariadicKind::KwVararg => signature.keywords = Some(argument),
                VariadicKind::PosVararg | VariadicKind::PackVararg => {
                    signature.collector = Some((signature.arguments.len(), argument));
                }
            }
        }
        signature.result = types.next();
        signature
    }

    /// Whether the two take arguments of the same types, and `alike` holds of
    /// each two at one position.
    fn takes_as(
        &self,
        ctx: &Context,
        other: &Self,
        alike: impl Fn(&Argument, &Argument) -> bool,
    ) -> bool {
        self.arguments.len() == other.arguments.len()
            && (self.arguments.iter().zip(&other.arguments))
                .all(|(left, right)| left.ty.is_equal_canon(ctx, right.ty) && alike(left, right))
    }

    /// Whether the two collect keywords of one type, or neither collects any.
    fn collects_same_keywords(&self, ctx: &Context, other: &Self) -> bool {
        match (&self.keywords, &other.keywords) {
            (Some(left), Some(right)) => left.ty.is_equal_canon(ctx, right.ty),
            (None, None) => true,
            _ => false,
        }
    }

    /// Whether the error this raises is one a caller of `other` expects.
    fn raises_as(&self, ctx: &Context, other: &Self) -> bool {
        match (self.error, other.error) {
            (None, _) => true,
            (Some(raised), None) => raised.isa::<NeverType>(ctx),
            (Some(raised), Some(expected)) if expected.is_error(ctx) => {
                !raised.isa::<NeverType>(ctx)
            }
            (Some(raised), Some(expected)) => raised.is_equal_canon(ctx, expected),
        }
    }
}

fn elements_coerce(ctx: &Context, from: &[TypeHandle], to: &[TypeHandle]) -> bool {
    from.len() == to.len()
        && from
            .iter()
            .zip(to)
            .all(|(from, to)| AstType(*from).coerces(ctx, AstType(*to)))
}

const fn environment(func: &FuncType) -> &PayloadEnvironment {
    &func.metadata.origins.environment
}

fn reference_coerces(ctx: &Context, from: &RefType, to: &RefType) -> bool {
    same_space(ctx, &from.address_space, &to.address_space)
        && AstType(from.referent).coerces(ctx, AstType(to.referent))
        && origin::provenance_coerces(ctx, &from.origin, &to.origin)
}

/// Whether a type parameter is the parameter `to`, or an associated type of one
/// base that of another. An origin of an associated type's application converts
/// to no other.
fn parameter_coerces(ctx: &Context, from: &ParamTypeBody, to: &ParamTypeBody) -> bool {
    match (from, to) {
        (ParamTypeBody::Binder { binder: from, .. }, ParamTypeBody::Binder { binder: to, .. }) => {
            (&from.owner, from.slot) == (&to.owner, to.slot)
        }
        (
            ParamTypeBody::Assoc {
                base: from,
                name,
                args,
            },
            ParamTypeBody::Assoc {
                base: to,
                name: expected,
                args: expected_args,
            },
        ) => {
            name == expected
                && AstType(*from).coerces(ctx, AstType(*to))
                && arguments_coerce(ctx, args, expected_args, same_origin)
        }
        _ => false,
    }
}

/// Whether the arguments `from` of an application agree with `to`, position by
/// position, an origin by `origins`.
fn arguments_coerce(
    ctx: &Context,
    from: &[PayloadTyArg],
    to: &[PayloadTyArg],
    origins: fn(&Context, OriginKey, OriginKey) -> bool,
) -> bool {
    // An unsolved `mut=` slot agrees with any: the origin beside it decides.
    let unsolved = |key: &ParamKey| key.isa::<UnknownAttr>(ctx);
    from.len() == to.len()
        && from.iter().zip(to).all(|pair| match pair {
            // A function type's argument list is part of its identity, which
            // no conversion of an argument drops.
            (PayloadTyArg::Ty(from), PayloadTyArg::Ty(to)) => {
                let (from, to) = (AstType(*from), AstType(*to));
                from.coerces(ctx, to) && from.declares_same_arguments(ctx, to)
            }
            (PayloadTyArg::Val(from), PayloadTyArg::Val(to)) => {
                same(ctx, *from, *to) || unsolved(from) || unsolved(to)
            }
            (
                PayloadTyArg::Origin { origin, ty },
                PayloadTyArg::Origin {
                    origin: expected,
                    ty: expected_ty,
                },
            ) => match [ty, expected_ty].map(|ty| isa::<OriginSetType>(ctx, *ty)) {
                // The pin converts `C[s]` to `C[t]` whichever sets they hold.
                [true, true] => true,
                [false, false] => origins(ctx, *origin, *expected),
                _ => false,
            },
            _ => false,
        })
}

/// Whether a function of the type `from` converts to one of the type `to`.
fn function_coerces(ctx: &Context, from: &FuncType, to: &FuncType) -> bool {
    let (held, expected) = (Signature::of(ctx, from), Signature::of(ctx, to));
    let (from_environment, to_environment) = (environment(from), environment(to));
    // An unqualified `def(...)` names a trait, which only a value of its own
    // type has.
    let environments = if *to_environment == PayloadEnvironment::Default {
        *from_environment == PayloadEnvironment::Default
    } else {
        environment_coerces(ctx, from_environment, to_environment)
    };
    let collectors = match (&held.collector, &expected.collector) {
        (Some((at, held)), Some((expected_at, expected))) => {
            at == expected_at
                && held.ty.is_equal_canon(ctx, expected.ty)
                && spelled(held.convention) == spelled(expected.convention)
        }
        (None, None) => true,
        _ => false,
    };
    let results = held
        .result
        .zip(expected.result)
        .is_some_and(|(held, expected)| held.is_equal_canon(ctx, expected));
    environments
        && collectors
        && held.collects_same_keywords(ctx, &expected)
        && held.takes_as(ctx, &expected, |held, expected| {
            held.convention == expected.convention
        })
        && same_contracts(ctx, from, to)
        && (!from.metadata.effects.throws || to.metadata.effects.throws)
        && held.raises_as(ctx, &expected)
        && results
}

/// Whether a function of the type `actual`, which declares no parameter,
/// fulfills the contract `contract`.
fn function_fulfills(ctx: &Context, actual: &FuncType, contract: &FuncType) -> bool {
    let (held, expected) = (Signature::of(ctx, actual), Signature::of(ctx, contract));
    let has_default = |argument: &Argument| argument.pog.default != PogDefault::Absent;
    let never_raises = held.error.is_some_and(|error| error.isa::<NeverType>(ctx));
    environment_coerces(
        ctx,
        &actual.metadata.origins.environment,
        &contract.metadata.origins.environment,
    ) && held.collector.is_none()
        && expected.collector.is_none()
        && held.collects_same_keywords(ctx, &expected)
        && held.takes_as(ctx, &expected, |held, expected| {
            held.pog.passing == expected.pog.passing
                && (has_default(held) || !has_default(expected))
                && convention_accepts(held.convention, expected.convention)
        })
        && held
            .result
            .zip(expected.result)
            .is_some_and(|(held, expected)| held.coerces(ctx, expected))
        && same_contracts(ctx, actual, contract)
        && (!actual.metadata.effects.throws || contract.metadata.effects.throws)
        && (never_raises || held.raises_as(ctx, &expected))
}

/// Whether two function types have one `!lit.ref` for each `ref` argument and
/// for the result. Each names storage and a permission, so a conversion that
/// dropped it could rebase a result.
fn same_contracts(ctx: &Context, left: &FuncType, right: &FuncType) -> bool {
    let (left, right) = (
        reference_contracts(ctx, left),
        reference_contracts(ctx, right),
    );
    left.len() == right.len()
        && left.iter().zip(&right).all(|pair| match pair {
            (Some(left), Some(right)) => {
                same_origin(ctx, left.origin.origin, right.origin.origin)
                    && same_type(ctx, left.origin.ty, right.origin.ty)
                    && left.address_space == right.address_space
            }
            (None, None) => true,
            _ => false,
        })
}

/// Whether an argument a function takes by `actual` may be passed as
/// `contract` says: one it only reads may be one the contract lets it write.
fn convention_accepts(actual: PayloadConvention, contract: PayloadConvention) -> bool {
    let (actual, contract) = (spelled(actual), spelled(contract));
    actual == contract || (actual, contract) == (PayloadConvention::Imm, PayloadConvention::Mut)
}

/// `convention`, `imm` where none is spelled.
const fn spelled(convention: PayloadConvention) -> PayloadConvention {
    match convention {
        PayloadConvention::Unspelled => PayloadConvention::Imm,
        convention => convention,
    }
}

/// Whether two arguments are both left out by a caller or neither is, and take
/// their defaults from one function as far as both name it.
fn same_default(ctx: &Context, left: &PogDefault, right: &PogDefault) -> bool {
    match (left, right) {
        (
            PogDefault::Declared { symbol, arguments },
            PogDefault::Declared {
                symbol: expected,
                arguments: expected_arguments,
            },
        ) => {
            symbol == expected
                && arguments.len() == expected_arguments.len()
                && (arguments.iter().zip(expected_arguments))
                    .all(|(left, right)| same_argument(ctx, left, right))
        }
        _ => (*left == PogDefault::Absent) == (*right == PogDefault::Absent),
    }
}

/// Whether two contracts declare one list of parameters, their `where` clauses
/// aside.
fn same_declarations(ctx: &Context, left: &GeneratorType, right: &GeneratorType) -> bool {
    let declarations = |contract: &GeneratorType| {
        let mut contract = contract.clone();
        contract.params.body_constraints.clear();
        declared_list(ctx, &contract)
    };
    declarations(left).is_equal_canon(ctx, declarations(right))
}

/// The parameters `contract` declares, `where` clauses included, over no body.
fn declared_list(ctx: &Context, contract: &GeneratorType) -> AstType {
    let mut contract = contract.clone();
    contract.body = NoneType::get(ctx).into();
    AstType(declared_type(ctx, contract))
}

/// Whether `contract` states every `where` clause `actual` does, each on the
/// same parameter.
fn states_constraints(ctx: &Context, contract: &GeneratorType, actual: &GeneratorType) -> bool {
    actual.params.body_constraints.iter().all(|clause| {
        contract.params.body_constraints.iter().any(|stated| {
            stated.decl == clause.decl && same_constraint(ctx, stated.constraint, clause.constraint)
        })
    })
}
