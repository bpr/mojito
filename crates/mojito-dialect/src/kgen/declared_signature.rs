//! What the signature of a declared function holds, which the verifier of
//! each op carrying one checks: a `kgen.generator`, a
//! `kgen.extern_generator`, a `kgen.func`'s source declaration, and a
//! trait's `lit.fn`; and what the parameters a struct, a trait, or an
//! associated value declares hold.
//!
//! [`super::decl`] builds such a signature. A function *type* has the same
//! form with contracts of its own, which no op declares.

use pliron::context::Context;
use pliron::location::Location;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::verify_err;

use super::decl::{BYREF_RESULT, RECEIVER, function_parts};
use super::func::{ERROR_ARG, PayloadConvention};
use super::ops::{Signature, signature_func};
use super::param::boolean::read_binder;
use super::pog::{ConstraintOwner, DeclExtra, PassingKind, PogDefault, PogMetadata, VariadicKind};
use super::types::{FuncType, GeneratorType, NoneType};
use super::utils::signature_types;
use crate::lit::origin::{ImplicitOriginRefAttr, implicit_origins};
use crate::lit::signature::PayloadEnvironment;
use crate::lit::types::{OriginMutSlot, OriginSetType, OriginType, RefType, TraitType};
use crate::mojito::FnDeclAttr;
use crate::types::{dyn_cast, isa};

/// Check that `signature` is a declared function's and `extra` its
/// declaration's. `loc` is the op's that carries them.
pub fn verify_declaration(
    ctx: &Context,
    loc: &Location,
    signature: &Signature,
    extra: &FnDeclAttr,
) -> Result<()> {
    verify_declared_signature(ctx, loc, signature, extra.method)?;
    let binders = dyn_cast::<GeneratorType>(ctx, extra.region_binders)
        .filter(|binders| isa::<NoneType>(ctx, binders.body));
    let Some(binders) = binders else {
        return verify_err!(
            loc.clone(),
            "declaration `{}`'s region binders are a `!kgen.generator` over `kgen.none`",
            signature.symbol
        );
    };
    verify_parameters(ctx, loc, &signature.symbol, &binders)
}

/// Check that `signature` is a declared function's, a method's when
/// `method`. `loc` is the op's that carries it.
pub fn verify_declared_signature(
    ctx: &Context,
    loc: &Location,
    signature: &Signature,
    method: bool,
) -> Result<()> {
    let name = &signature.symbol;
    let func = signature_func(ctx, signature.func_type_generator)?;
    if let Some(generator) = dyn_cast::<GeneratorType>(ctx, signature.func_type_generator) {
        verify_parameters(ctx, loc, name, &generator)?;
    }
    let (inputs, results) = function_parts(ctx, func.values)?;
    let [returned] = results.as_slice() else {
        return verify_err!(loc.clone(), "`{name}`'s signature has one result");
    };
    let pogs = &func.args.pogs;
    if func.metadata.conventions.len() != inputs.len() || pogs.len() != inputs.len() {
        return verify_err!(
            loc.clone(),
            "`{name}`'s signature holds one convention and one pog per input"
        );
    }
    if !func.args.body_constraints.is_empty() {
        return verify_err!(
            loc.clone(),
            "`{name}`'s argument list holds no body constraints"
        );
    }
    if method && !pogs.first().is_some_and(is_receiver) {
        return verify_err!(
            loc.clone(),
            "method `{name}`'s first input is its receiver, `{RECEIVER}`"
        );
    }
    let regular = pogs
        .iter()
        .position(|pog| pog.passing == PassingKind::Implicit)
        .unwrap_or(pogs.len());
    verify_arguments(loc, name, &func, regular)?;
    verify_addresses(ctx, loc, name, &func, &inputs[..regular])?;
    verify_implicit_arguments(ctx, loc, name, &func, regular, *returned)?;
    if func.metadata.effects.refresult && !isa::<RefType>(ctx, *returned) {
        return verify_err!(
            loc.clone(),
            "`{name}` types its `ref` result by its value, not as a `!lit.ref`"
        );
    }
    verify_contracts(ctx, loc, name, &func)
}

/// Check that `generator` is the parameters of the struct, trait, or
/// associated value `name`, which has no constraint of its own beside each
/// parameter's. `loc` is the op's that carries them.
pub fn verify_declared_parameters(
    ctx: &Context,
    loc: &Location,
    name: &str,
    generator: &GeneratorType,
) -> Result<()> {
    let constraints = &generator.params.body_constraints;
    if constraints
        .iter()
        .any(|constraint| constraint.decl == ConstraintOwner::Function)
    {
        return verify_err!(
            loc.clone(),
            "`{name}`'s body constraints each name one of its parameters"
        );
    }
    verify_parameters(ctx, loc, name, generator)
}

/// Check the parameters `generator` declares for `name`: each one's input
/// type, pog, and declaration are of one kind, and each constraint is one
/// parameter's, in their order, or the function's.
fn verify_parameters(
    ctx: &Context,
    loc: &Location,
    name: &str,
    generator: &GeneratorType,
) -> Result<()> {
    let GeneratorType {
        inputs,
        params,
        decls,
        ..
    } = generator;
    if params.pogs.len() != inputs.len() || decls.len() != inputs.len() {
        return verify_err!(
            loc.clone(),
            "`{name}`'s generator holds one pog and one declaration per input type"
        );
    }
    let constrained: Vec<u64> = params
        .body_constraints
        .iter()
        .filter_map(|constraint| match constraint.decl {
            ConstraintOwner::Decl(at) => Some(at),
            ConstraintOwner::Function => None,
        })
        .collect();
    if !constrained.is_sorted()
        || constrained
            .last()
            .is_some_and(|&last| last >= inputs.len() as u64)
    {
        return verify_err!(
            loc.clone(),
            "`{name}`'s body constraints name its parameters in their order"
        );
    }
    for (index, ((input, pog), decl)) in inputs.iter().zip(&params.pogs).zip(decls).enumerate() {
        if matches!(pog.passing, PassingKind::Pos | PassingKind::Implicit) {
            return verify_err!(
                loc.clone(),
                "`{name}`'s parameter `{}` cannot be passed `{:?}`",
                pog.name,
                pog.passing
            );
        }
        let constrained = constrained.contains(&(index as u64));
        if !is_of_one_kind(ctx, *input, pog, decl, constrained) {
            return verify_err!(
                loc.clone(),
                "`{name}`'s parameter `{}`'s input type, pog, and declaration disagree on its kind",
                pog.name
            );
        }
    }
    Ok(())
}

/// Whether a parameter's `input` type and `pog` are of the kind `decl`
/// declares. An origin's is a set, or an origin of a known mutability or of
/// the one a `Bool` parameter decides, `constrained` by nothing.
fn is_of_one_kind(
    ctx: &Context,
    input: TypeHandle,
    pog: &PogMetadata,
    decl: &DeclExtra,
    constrained: bool,
) -> bool {
    match decl {
        DeclExtra::Type { .. } => {
            isa::<TraitType>(ctx, input)
                && matches!(pog.default, PogDefault::Absent | PogDefault::Type(_))
                && matches!(
                    pog.variadic,
                    VariadicKind::NotVararg | VariadicKind::PackVararg
                )
        }
        DeclExtra::Value { .. } => {
            matches!(
                pog.default,
                PogDefault::Absent | PogDefault::Value(_) | PogDefault::Callable(_)
            ) && matches!(
                pog.variadic,
                VariadicKind::NotVararg | VariadicKind::PosVararg
            )
        }
        DeclExtra::Origin { .. } => {
            let decided = dyn_cast::<OriginType>(ctx, input).is_some_and(|ty| match &ty.0 {
                OriginMutSlot::Known(_) => true,
                OriginMutSlot::Expr(read) => read_binder(ctx, *read).is_some(),
            });
            (decided || isa::<OriginSetType>(ctx, input))
                && pog.default == PogDefault::Absent
                && pog.variadic == VariadicKind::NotVararg
                && !constrained
        }
    }
}

/// Whether `pog` is a method's receiver: `self`, required and passed by
/// position.
fn is_receiver(pog: &PogMetadata) -> bool {
    pog.name == RECEIVER
        && pog.default == PogDefault::Absent
        && pog.variadic == VariadicKind::NotVararg
        && matches!(pog.passing, PassingKind::Pos | PassingKind::PosOrKw)
}

/// Check the order of the first `regular` inputs of `func`: positional-only
/// arguments, those passed either way, a positional collector, keyword-only
/// arguments, then a keyword collector.
fn verify_arguments(loc: &Location, name: &str, func: &FuncType, regular: usize) -> Result<()> {
    let mut last = Place::PositionalOnly;
    let conventions = &func.metadata.conventions;
    let arguments = func.args.pogs[..regular].iter().zip(conventions);
    for (index, (pog, convention)) in arguments.enumerate() {
        let Some(place) = Place::of(pog) else {
            return verify_err!(
                loc.clone(),
                "`{name}`'s signature holds no `{:?}` argument `{}` passed `{:?}`",
                pog.variadic,
                pog.name,
                pog.passing
            );
        };
        let follows = match place {
            Place::PositionalCollector | Place::KeywordCollector => place > last,
            _ => place >= last,
        };
        if !follows {
            return verify_err!(
                loc.clone(),
                "`{name}`'s input #{index} is out of place: positional-only arguments lead, a \
                 positional collector stands where keyword-only ones start, and a keyword \
                 collector is last"
            );
        }
        last = place;
        if !matches!(
            pog.default,
            PogDefault::Absent | PogDefault::Elided | PogDefault::Argument(_)
        ) {
            return verify_err!(
                loc.clone(),
                "a declared argument's default is its value, `{}`'s is not",
                pog.name
            );
        }
        if *convention == PayloadConvention::ByrefError {
            return verify_err!(
                loc.clone(),
                "`byref_error` is the implicit error argument's alone, not `{}`'s",
                pog.name
            );
        }
    }
    Ok(())
}

/// Check the arguments `func` types over its own implicit origins, among
/// its first `inputs`: each `mut` one, and a `read` or a consumed one, as
/// mutable as its convention says, over the origins in their order.
fn verify_addresses(
    ctx: &Context,
    loc: &Location,
    name: &str,
    func: &FuncType,
    inputs: &[TypeHandle],
) -> Result<()> {
    let mut last = None;
    for ((ty, pog), convention) in inputs
        .iter()
        .zip(&func.args.pogs)
        .zip(&func.metadata.conventions)
    {
        let implicit = dyn_cast::<RefType>(ctx, *ty).and_then(|reference| {
            let origin = reference.origin.uncast(ctx);
            let implicit = origin.dyn_cast::<ImplicitOriginRefAttr>(ctx)?;
            let mutability = reference.origin.mutability(ctx);
            Some((implicit.depth, implicit.index, mutability))
        });
        let regular = pog.variadic == VariadicKind::NotVararg;
        let mutable = match convention {
            PayloadConvention::Mut if regular => true,
            PayloadConvention::Unspelled | PayloadConvention::Imm if regular => false,
            PayloadConvention::OwnedInMem | PayloadConvention::DeinitMem
                if regular && implicit.is_some() =>
            {
                true
            }
            // A `ref` argument's origin is the one its clause names.
            PayloadConvention::Ref => continue,
            _ if implicit.is_none() => continue,
            _ => {
                return verify_err!(
                    loc.clone(),
                    "`{name}` types its argument `{}`, a collector or an `out` one, over an \
                     implicit origin",
                    pog.name
                );
            }
        };
        let Some((depth, index, mutability)) = implicit else {
            if mutable {
                return verify_err!(
                    loc.clone(),
                    "`{name}` types its `mut` argument `{}` by its value, not over its implicit \
                     origin",
                    pog.name
                );
            }
            continue;
        };
        if mutability != Some(OriginMutSlot::Known(mutable)) {
            return verify_err!(
                loc.clone(),
                "`{name}`'s argument `{}` is not as mutable as its convention says",
                pog.name
            );
        }
        if depth != 0 || last.is_some_and(|last| last >= index) {
            return verify_err!(
                loc.clone(),
                "`{name}`'s argument `{}` is not over an implicit origin of its own, `*[{depth},{index}]`",
                pog.name
            );
        }
        last = Some(index);
    }
    Ok(())
}

/// Where an argument stands in a declaration's list, in their order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    PositionalOnly,
    Either,
    PositionalCollector,
    KeywordOnly,
    KeywordCollector,
}

impl Place {
    /// The place of `pog`'s argument; `None` for a passing kind that is no
    /// regular argument's, or a collector that is named, has a default, or is
    /// not passed as one.
    fn of(pog: &PogMetadata) -> Option<Self> {
        if pog.variadic == VariadicKind::NotVararg {
            return match pog.passing {
                PassingKind::Pos => Some(Self::PositionalOnly),
                PassingKind::PosOrKw => Some(Self::Either),
                PassingKind::Kw => Some(Self::KeywordOnly),
                PassingKind::Implicit | PassingKind::Inferred => None,
            };
        }
        let collects = pog.name.is_empty()
            && pog.passing == PassingKind::PosOrKw
            && pog.default == PogDefault::Absent;
        collects.then_some(if pog.variadic == VariadicKind::KwVararg {
            Self::KeywordCollector
        } else {
            Self::PositionalCollector
        })
    }
}

/// Check the inputs of `func` past its first `regular`: a raising function's
/// error, then the result a function returning `None` passes in memory.
fn verify_implicit_arguments(
    ctx: &Context,
    loc: &Location,
    name: &str,
    func: &FuncType,
    regular: usize,
    returned: TypeHandle,
) -> Result<()> {
    let implicit = |pog: &PogMetadata, name: &str| {
        pog.name == name
            && pog.passing == PassingKind::Implicit
            && pog.variadic == VariadicKind::NotVararg
            && pog.default == PogDefault::Absent
    };
    let effects = &func.metadata.effects;
    let conventions = &func.metadata.conventions[regular..];
    let mut trailing = func.args.pogs[regular..].iter().zip(conventions).peekable();
    let error = trailing.next_if(|(pog, convention)| {
        implicit(pog, ERROR_ARG) && **convention == PayloadConvention::ByrefError
    });
    if error.is_some() && !effects.throws {
        return verify_err!(
            loc.clone(),
            "`{name}` takes an `{ERROR_ARG}`, but does not raise"
        );
    }
    let result = trailing.next_if(|(pog, convention)| {
        implicit(pog, BYREF_RESULT) && **convention == PayloadConvention::ByrefResult
    });
    if result.is_some() && (!isa::<NoneType>(ctx, returned) || effects.refresult) {
        return verify_err!(
            loc.clone(),
            "`{name}`, passing its result in memory, returns `None`"
        );
    }
    trailing.next().map_or(Ok(()), |(pog, _)| {
        verify_err!(
            loc.clone(),
            "`{name}`'s implicit inputs are its `{ERROR_ARG}`, then its result, not `{}`",
            pog.name
        )
    })
}

/// Check that `func` holds nothing a function *type* alone does, an
/// environment, and that every implicit origin its `!lit.ref` types name is
/// one it declares.
fn verify_contracts(ctx: &Context, loc: &Location, name: &str, func: &FuncType) -> Result<()> {
    let origins = &func.metadata.origins;
    if origins.environment != PayloadEnvironment::Default {
        return verify_err!(
            loc.clone(),
            "declaration `{name}`'s signature holds no environment"
        );
    }
    let named = signature_types(ctx, func)
        .into_iter()
        .filter_map(|ty| Some(dyn_cast::<RefType>(ctx, ty)?.origin.uncast(ctx)))
        .flat_map(|origin| implicit_origins(ctx, origin));
    match named.max() {
        Some(index) if index >= origins.implicit_origins => verify_err!(
            loc.clone(),
            "`{name}` names the implicit origin `*[0,{index}]`, of the {} it declares",
            origins.implicit_origins
        ),
        _ => Ok(()),
    }
}
