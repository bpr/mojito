//! The type facts the ops' verifiers ask, upstream's `LITUtils`.
//!
//! They ask whether two types agree for the verifier
//! ([`types_compatible`]), what a rebind, an access, or an atomic op judges
//! ([`rebound_types`], [`accessible_as`], [`atomic_holds`]), how an erased
//! struct instance lays out ([`erased_instance_of`]), what a place's steps
//! and the reference reaching it may do ([`indexed_place_element_types`],
//! [`reference_capability`]), and what LLVM translation rejects
//! ([`is_untranslatable`], [`llvm_index_finding`]). They ask for the
//! emitter whether a value owns storage ([`owns_droppable_storage`]) and
//! what it converts to ([`casts_to_scalar`], [`literal_materializes_to`]),
//! and what a requirement's type is at a call ([`replace_abstract_self`]). A
//! call's compile-time argument is held to no unbound origin
//! ([`nests_unbound_origin`]).

use std::cell::Cell;

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_types::llvm_intrinsic::{LlvmIntrinsic, SignatureForm, SignatureType};
use mojito_types::param_expr::domain::BoolDomain;
use mojito_types::types::{is_nominal_instance, struct_template};

use crate::call_contract::{reference_contracts, value_types};
use crate::kgen::declared_params::{is_removed, type_arguments};
use crate::kgen::func::PayloadConvention;
use crate::kgen::param::boolean::{bool_constant, read_binder};
use crate::kgen::param::domain::{
    LiteralKind, declared_struct, held_vector, is_bool_or_i1, is_numeric_literal, is_struct, known,
    known_dtype, known_width, literal_slot, spelled_type, storage, vector,
};
use crate::kgen::param::list::known_types;
use crate::kgen::param::order::{
    same, same_lowered, same_lowered_param, same_origin, same_type, same_value,
};
use crate::kgen::param::value::{PayloadLane, PayloadValue};
use crate::kgen::param::{ParamKey, PayloadBinder, PayloadNode};
use crate::kgen::parameter_evaluator::parameter_references;
use crate::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use crate::kgen::pog::{DeclExtra, PassingKind, PogDefault, VariadicKind};
use crate::kgen::types::{
    DeferredType, FuncType, GeneratorType, NeverType, NoneType, ParamType, ParamTypeBody,
    PointerType, SimdDtypeSlot, SimdType, SimdWidthSlot, StructType, TargetType, VariantType,
};
use crate::kgen::utils::{elements, function, mentions, positional_elements, signature_types};
use crate::lit::application::application;
use crate::lit::origin::{
    OriginKey, OriginPayload, TypedOrigin, is_static_storage, loan_origin, pointer_parts, static_at,
};
use crate::lit::signature::PayloadEnvironment;
use crate::lit::types::{self as lit, OriginMutSlot, OriginType, RefPackType, RefType};
use crate::mojito::{ComptimeListType, IndexType, InferType, RuntimePackType, VariadicPackType};
use crate::pop::memory::{address_element, address_space, pointer_struct};
use crate::pop::types::{ArraySizeSlot, ArrayType, FloatLiteralType, IntLiteralType};
use crate::types::{
    PayloadAddressSpace, PayloadDtype, PayloadOriginKind, PayloadTyArg, dyn_cast, isa,
};
use crate::value::IntrinsicSubscript;

/// The reference a value holds: what it addresses, and whether it may be
/// written through ([`reference_capability`]).
#[derive(Clone)]
pub struct ReferenceCapability {
    pub target: TypeHandle,
    pub permission: ReferencePermission,
}

/// Whether a reference may be written through.
#[derive(Clone)]
pub enum ReferencePermission {
    Immutable,
    Mutable,
    Param(PayloadBinder),
}

impl ReferencePermission {
    /// The permission of a reference whose origin is of the type `ty`, a
    /// `!lit.origin<m>`.
    ///
    /// `None` for an `m` that is no binder's read, which no reference has.
    pub fn of(ctx: &Context, ty: TypeHandle) -> Option<Self> {
        Some(match dyn_cast::<OriginType>(ctx, ty)?.0 {
            OriginMutSlot::Known(false) => Self::Immutable,
            OriginMutSlot::Known(true) => Self::Mutable,
            OriginMutSlot::Expr(read) => Self::Param(read_binder(ctx, read)?.clone()),
        })
    }

    pub const fn allows_write(&self) -> bool {
        !matches!(self, Self::Immutable)
    }

    /// Whether a reference of this permission may be taken as one of
    /// `target`. The check has already constrained a symbolic permission,
    /// so a generic body is never guessed to be mutable or immutable.
    pub fn satisfies(&self, target: &Self) -> bool {
        match target {
            Self::Immutable => true,
            Self::Mutable => self.allows_write(),
            Self::Param(target) => match self {
                Self::Mutable => true,
                Self::Param(found) => (&found.owner, found.slot) == (&target.owner, target.slot),
                Self::Immutable => false,
            },
        }
    }
}

/// Compatibility for verification purposes.
///
/// Lowering emits checker-approved conversions before values flow, so
/// remaining differences are representational (erased origins, generic
/// instantiation), not errors to re-litigate. A literal, string or
/// numeric, is never one of them: it is compatible only with its own type.
/// A type mentioning an unsubstituted parameter is not compared —
/// instantiation is the checker's domain and the verifier never
/// re-derives it.
pub fn types_compatible(ctx: &Context, found: TypeHandle, expected: TypeHandle) -> bool {
    if same_type(ctx, found, expected) {
        return true;
    }
    let open = || contains_type_param(ctx, found) || contains_type_param(ctx, expected);
    // A literal is used only at its own type, as upstream's
    // `StringLiteral[v]`, `IntLiteral[v]`, and `FloatLiteral[v]` are: two
    // texts are two types, and a numeric conversion is an explicit
    // `mojito.literal_materialize` (`#pop.int_literal_convert`). A side
    // mentioning a parameter is the instance's to bind, possibly to the
    // literal itself.
    if literal_slot(ctx, found).is_some() || literal_slot(ctx, expected).is_some() {
        return open();
    }
    let functions = function(ctx, found).zip(function(ctx, expected));
    // Environment differences are semantic, not a representational detail
    // that lowering may erase. In particular, an inference/default
    // contract is not a general wildcard for a concrete capture set. Once
    // the environments agree the rest of the contract compares structurally: a
    // capturing closure stored in the unqualified callable storage of a
    // specialized instance is one value.
    if let Some((found, expected)) = &functions
        && !environment_coerces(ctx, environment(found), environment(expected))
    {
        return false;
    }
    // Two residual sizes over the same binders are one type only when they
    // are one canonical expression: a parameter occurring in both does not
    // make `Buf[n + 1]` and `Buf[n + 2]` interchangeable.
    if residual_arguments_conflict(ctx, found, expected) {
        return false;
    }
    if open() {
        return true;
    }
    // A vector whose lane dtype or width is still a parameter expression is
    // a generator's pattern: it stands for every vector whose known slots
    // agree with its known ones, a native scalar (`Int`, `Float64`, a
    // `Bool` lane) included.
    if let Some(compatible) = symbolic_simd_compatible(ctx, found, expected)
        .or_else(|| symbolic_simd_compatible(ctx, expected, found))
    {
        return compatible;
    }
    // So is an array whose size is still a parameter expression.
    if let (Some(found), Some(expected)) = (
        dyn_cast::<ArrayType>(ctx, found),
        dyn_cast::<ArrayType>(ctx, expected),
    ) {
        let sizes = match (&found.size, &expected.size) {
            (ArraySizeSlot::Known(found), ArraySizeSlot::Known(expected)) => found == expected,
            _ => true,
        };
        return sizes && types_compatible(ctx, found.element, expected.element);
    }
    // Two pointers in different known address spaces are distinct types;
    // only a `pop.pointer.bitcast` moves a pointer between them.
    let spaces = address_space(ctx, found).zip(address_space(ctx, expected));
    if let Some((PayloadAddressSpace::Known(found), PayloadAddressSpace::Known(expected))) = spaces
        && found != expected
    {
        return false;
    }
    // A `!kgen.pointer` is its element's address.
    if let (Some(found), Some(expected)) = (
        dyn_cast::<PointerType>(ctx, found),
        dyn_cast::<PointerType>(ctx, expected),
    ) {
        return types_compatible(ctx, found.element, expected.element);
    }
    // Pointer provenance erases from the runtime ABI: `unsafe_origin_cast` retypes
    // a pointer without any runtime operation (lowering forwards the
    // receiver register), so ABI compatibility compares elements only. The
    // checker and ownership analysis own origin discipline.
    if let (Some(found), Some(expected)) =
        (pointer_struct(ctx, found), pointer_struct(ctx, expected))
    {
        return types_compatible(ctx, found.element, expected.element);
    }
    // So do a callable's signature origins: a function value specialized at
    // a caller's origin (`borrow[origin_of(x)]`) and one relative to its
    // argument slots are one runtime value. So does a generator over origin
    // binders alone, the runtime closure a reference to such a function is:
    // its binders erase like any origin.
    if let Some((found_function, expected_function)) = &functions {
        let generic = isa::<GeneratorType>(ctx, found);
        return generic == isa::<GeneratorType>(ctx, expected)
            && (!generic || binds_only_origins(ctx, found) && binds_only_origins(ctx, expected))
            && signatures_agree(ctx, found_function, expected_function);
    }
    // So does a reference's: a specialized instance erases the origins of
    // its type arguments, so a `ref T` element slot holds a reference of any
    // origin in the same address space at no more than the permission held.
    // A symbolic `mut` binder on either side is the instance's to bind, as
    // an origin is.
    if let (Some(found), Some(expected)) = (
        dyn_cast::<RefType>(ctx, found),
        dyn_cast::<RefType>(ctx, expected),
    ) {
        return same_space(ctx, &found.address_space, &expected.address_space)
            && (mutability_weakens(ctx, found.origin.ty, expected.origin.ty)
                || found.origin.origin == expected.origin.origin)
            && types_compatible(ctx, found.referent, expected.referent);
    }
    // So do the elements' origins, element by element.
    if let Some((found, expected)) = paired_elements(ctx, found, expected) {
        return found.len() == expected.len()
            && found
                .iter()
                .zip(&expected)
                .all(|(found, expected)| types_compatible(ctx, *found, *expected));
    }
    if let (Some(found_struct), Some(expected_struct)) =
        (declared_struct(ctx, found), declared_struct(ctx, expected))
    {
        // The origin arguments erase from the runtime ABI like a pointer
        // origin: the checker owns origin identity, so two
        // instantiations that differ only in their origin arguments, or spell
        // them on one side alone (an instance's own spelling holds none), are
        // one type here.
        let agree = found_struct.symbol == expected_struct.symbol
            && every_pair(
                &kept_arguments(&found_struct.args),
                &kept_arguments(&expected_struct.args),
                |found, expected| match (found, expected) {
                    (PayloadTyArg::Ty(found), PayloadTyArg::Ty(expected)) => {
                        types_compatible(ctx, *found, *expected)
                    }
                    (PayloadTyArg::Val(found), PayloadTyArg::Val(expected)) => {
                        arguments_compatible(ctx, *found, *expected)
                    }
                    _ => false,
                },
            );
        return agree || erased_struct_agrees(ctx, found, expected);
    }
    // A struct may nominally conform to a `def(...)` callable trait; the
    // conformance is checker-verified and not yet recorded in declarations, so
    // the verifier does not re-check it here.
    if declared_struct(ctx, found).is_some() && isa::<FuncType>(ctx, expected) {
        return true;
    }
    // Upstream's `@implicit SIMD.__init__(out self: SIMD[.bool, Self.length],
    // value: Bool)` takes a `Bool` into a mask.
    let masks = |scalar, mask| {
        is_struct(ctx, scalar, LangItem::Bool)
            && vector(ctx, mask).and_then(|mask| known_dtype(ctx, &mask)) == Some(Dtype::Bool)
    };
    masks(found, expected) || masks(expected, found)
}

/// Whether two types agree for the elaborator's judge of an instance's
/// `rebind`.
///
/// They agree as the verifier compares them (`types_compatible`), or are
/// a `SIMD` and its `!kgen.simd` storage, which the pin's `rebind` takes
/// across (`rebind[Scalar[dtype]]` of a `#kgen.simd<…> : !kgen.scalar<…>`
/// attribute in `std.utils.numerics.nan`), or a `!lit.ref.pack` and the
/// `!kgen.struct` of `!kgen.pointer`s it lowers to
/// (`VariadicPack.get_as_kgen_pack`'s `rebind`).
pub fn types_agree(ctx: &Context, found: TypeHandle, expected: TypeHandle) -> bool {
    let lowered =
        |ty: TypeHandle| ref_pack_pointers(ctx, ty).unwrap_or_else(|| storage_type(ctx, ty));
    types_compatible(ctx, found, expected)
        || types_compatible(ctx, lowered(found), lowered(expected))
}

/// The `!kgen.struct` of `!kgen.pointer`s a `!lit.ref.pack` lowers to, one
/// for each element, as upstream's LIT lowering turns the pack's references
/// into pointers. `None` for any other type.
pub fn ref_pack_pointers(ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
    let pack = dyn_cast::<RefPackType>(ctx, ty)?;
    let elements = pack.elements.iter();
    let pointers = elements
        .map(|element| PointerType::get(ctx, *element, PayloadAddressSpace::Known(0)).into());
    Some(StructType::get(ctx, pointers.collect()).into())
}

/// The types a `kgen.rebind` from `input` to `result` judges.
///
/// They are a rebound `!kgen.pointer`'s elements, the storage
/// `lower-memory` lowers a place's rebind step to address, a rebound
/// `!lit.ref`'s referents, which `LowerLIT` makes the elements of the
/// `!kgen.pointer` the pin judges, so origins and their `mut=` are not
/// compared, or the value's own types.
pub fn rebound_types(
    ctx: &Context,
    input: TypeHandle,
    result: TypeHandle,
) -> (TypeHandle, TypeHandle) {
    let element = |ty| dyn_cast::<PointerType>(ctx, ty).map(|pointer| pointer.element);
    let referent = |ty| dyn_cast::<RefType>(ctx, ty).map(|reference| reference.referent);
    element(input)
        .zip(element(result))
        .or_else(|| referent(input).zip(referent(result)))
        .unwrap_or((input, result))
}

/// Whether a `pop.load` or `pop.store` moves a value of type `found`
/// through an address of `element`, or a `kgen.struct.gep` addresses a
/// field of type `element` as `found`.
///
/// Upstream compares its lowered types, which hold no origins, by identity.
/// Mojito's keep their origins, so it does when the types agree as the
/// verifier compares them (`types_compatible`), or when `LowerLIT` makes them
/// one type ([`same_lowered`]). A pointer whose pointee an
/// erased struct instance removed is any pointer in its address space:
/// the elaborator lays out such a field as a pointer to `None`, since the
/// layout holds the address alone, while a register keeps the pointee,
/// origin, and mutability its template spells.
pub fn accessible_as(ctx: &Context, found: TypeHandle, element: TypeHandle) -> bool {
    let reference = |ty| pointer_struct(ctx, ty)?.reference(ctx);
    let erased_pointee = |field, other| {
        reference(field)
            .filter(|field| isa::<NoneType>(ctx, field.referent))
            .zip(reference(other))
            .is_some_and(|(field, other)| {
                same_space(ctx, &field.address_space, &other.address_space)
            })
    };
    types_compatible(ctx, found, element)
        || same_lowered(ctx, found, element)
        || erased_pointee(element, found)
        || erased_pointee(found, element)
}

/// `ty` with every struct origin argument unbound and every pointer's and
/// reference's origin static, what an instance's key and its bindings share.
///
/// Origins erase from the runtime ABI and from an instance's symbol. A
/// pointer's static origin keeps the closed mutability its origin carries,
/// since that is the struct's `mut` parameter, and an undecided one erases to
/// immutable. A function, a generator, and a parameter's type keep theirs.
///
/// `mojito_types::types::erase_origins` is the check's copy, and a change to
/// one goes in both.
pub fn erase_origins(ctx: &Context, ty: TypeHandle) -> TypeHandle {
    Replacing::new(ctx, &ErasedOrigins).ty(ty).unwrap_or(ty)
}

/// `ty` with every struct origin argument unbound, and nothing else changed.
///
/// A pointer keeps its origin and every struct keeps its mutability, so
/// `Pointer[T, _]` is not `Pointer[T, origin]`: two overloads of a method that
/// take one each are told apart by it. A function, a generator, a parameter's
/// type, and a parameter value keep theirs.
///
/// `mojito_types::types::erase_origin_arguments` is the check's copy, and a
/// change to one goes in both.
pub fn erase_origin_arguments(ctx: &Context, ty: TypeHandle) -> TypeHandle {
    Replacing::new(ctx, &UnboundOriginArguments)
        .ty(ty)
        .unwrap_or(ty)
}

/// The parameter `key` with the origins erased from the types it holds and
/// from its type ([`erase_origins`]). A function's application holds its
/// arguments erased, and any other expression keeps its own.
pub fn erase_param_origins(ctx: &Context, key: ParamKey) -> ParamKey {
    Replacing::new(ctx, &ErasedOrigins)
        .param(key)
        .unwrap_or(key)
}

/// `ty` with the captures of every function type in it erased, but not
/// `thin`.
///
/// A capture set has no runtime ABI, so two capture sets over different places
/// name one closure value and no instance is keyed by one. `thin` is part of
/// the type, as upstream's is. A generator's body and a parameter's bound keep
/// theirs.
pub fn erase_captures(ctx: &Context, ty: TypeHandle) -> TypeHandle {
    Replacing::new(ctx, &ErasedCaptures).ty(ty).unwrap_or(ty)
}

/// `ty`, a type a trait requirement spells over the abstract `Self`, with
/// `Self` the type `receiver` a call is made on.
pub fn replace_abstract_self(ctx: &Context, ty: TypeHandle, receiver: TypeHandle) -> TypeHandle {
    Replacing::new(ctx, &SelfAs(receiver)).ty(ty).unwrap_or(ty)
}

/// Whether `ty` is the abstract `Self` of a trait.
pub fn is_abstract_self(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<ParamType>(ctx, ty).is_some_and(|param| matches!(param.0, ParamTypeBody::SelfType))
}

/// Whether `ty` is, or a type nested in it, the abstract `Self` of a trait.
pub fn names_abstract_self(ctx: &Context, ty: TypeHandle) -> bool {
    mentions(ctx, ty, &|held| is_abstract_self(ctx, held))
}

/// Whether the parameter argument `argument` holds an unbound origin below its
/// own top level.
///
/// Those are the origins of the struct applications, associated types, and
/// references within it, its constants' and its known lists' among them. An
/// argument that is itself unbound is its reader's to judge, and so is what an
/// expression no argument has decided computes.
pub fn nests_unbound_origin(ctx: &Context, argument: &PayloadTyArg) -> bool {
    if let PayloadTyArg::Origin { origin, .. } = argument {
        return *origin.get(ctx) != OriginPayload::Unbound && names_unbound(ctx, *origin);
    }
    let finder = UnboundOrigins(Cell::new(false));
    // The walk replaces nothing, so only what it found matters.
    let _ = Replacing::new(ctx, &finder).ty_arg(argument);
    finder.0.get()
}

/// Whether an atomic op's value or result of type `found` is held at an
/// address of `element`.
///
/// It is when it is accessed as the element ([`accessible_as`]), or is the
/// element's storage: the pin's `Atomic` passes a `Scalar`'s `_mlir_value`
/// through a pointer to the `Scalar`, a one-field struct `LowerLIT` flattens
/// to that field.
pub fn atomic_holds(ctx: &Context, found: TypeHandle, element: TypeHandle) -> bool {
    accessible_as(ctx, found, element) || same_storage(ctx, found, element)
}

/// Whether values of the types `left` and `right` are held as one type.
///
/// Their storage is one type ([`simd_storage`], or the type itself), or they
/// are function values whose signatures differ only in their arguments' names
/// and defaults. Upstream's function value types are positional: two values
/// declared `def(Int) thin -> Int` are one type at the pin, and a function
/// converts to one whatever its arguments are named and whichever have a
/// default. A call through a function value names its keywords' slots and
/// fills its defaults before this is asked, so no later phase reads either.
pub fn held_alike(ctx: &Context, left: TypeHandle, right: TypeHandle) -> bool {
    let unnamed = |ty| {
        Some(without_argument_names(
            ctx,
            &*dyn_cast::<FuncType>(ctx, ty)?,
        ))
    };
    same_storage(ctx, left, right)
        || unnamed(left)
            .zip(unnamed(right))
            .is_some_and(|(left, right)| same_type(ctx, left, right))
}

/// The function type `func` with no argument's name, passing kind, or default.
pub fn without_argument_names(ctx: &Context, func: &FuncType) -> TypeHandle {
    let mut args = func.args.clone();
    for pog in &mut args.pogs {
        if pog.passing != PassingKind::Implicit {
            pog.name.clear();
            pog.passing = PassingKind::PosOrKw;
        }
        pog.default = PogDefault::Absent;
    }
    FuncType::get(ctx, func.values, func.metadata.clone(), args).into()
}

/// Whether the erased struct instance `erased` (`_REMOVED_ARG`) and
/// `concrete` are one type after `LowerLIT`.
///
/// `concrete` instantiates the same template, erasing no argument
/// `erased` keeps and keeping one it erases. The elaborator declares an
/// erased instance only where no field reads an erased argument, so it
/// lays out as every instance agreeing on its kept arguments, as the pin's
/// lowered struct is its fields' `!kgen.struct`.
pub fn erased_instance_of(ctx: &Context, erased: TypeHandle, concrete: TypeHandle) -> bool {
    !same_lowered(ctx, erased, concrete)
        && erases_an_argument(ctx, erased)
        && keeps_every_argument_of(ctx, erased, concrete)
        && erased_struct_agrees(ctx, erased, concrete)
}

/// Whether two instances of one struct template agree once either side's
/// erased arguments are set aside, at any depth.
///
/// An instance whose
/// generator removed a parameter takes the struct with each argument naming
/// it erased ([`PayloadValue::RemovedArg`], upstream's `_REMOVED_ARG`), which the
/// elaborator declares only where no field reads an erased argument, so it
/// lays out as every instance agreeing on the kept ones. Origin arguments
/// erase from the layout, and an instance that removed every parameter
/// keeps none. A kept type argument agrees either way round: the reduced generator is keyed by the
/// elaborator's instance identity, which spells a callable without its
/// environment, so its `self` holds the struct a `thin` instance names.
pub fn erased_struct_agrees(ctx: &Context, found: TypeHandle, expected: TypeHandle) -> bool {
    // A symbolic `SIMD` pattern is judged slot-wise
    // (`symbolic_simd_compatible`).
    let (Some(found_struct), Some(expected_struct)) =
        (declared_struct(ctx, found), declared_struct(ctx, expected))
    else {
        return false;
    };
    struct_template(&found_struct.symbol) == struct_template(&expected_struct.symbol)
        && (erases_an_argument(ctx, found) || erases_an_argument(ctx, expected))
        && every_pair(
            &kept_arguments(&found_struct.args),
            &kept_arguments(&expected_struct.args),
            |found, expected| match (found, expected) {
                _ if is_removed(ctx, found) || is_removed(ctx, expected) => true,
                (PayloadTyArg::Ty(found), PayloadTyArg::Ty(expected)) => {
                    types_compatible(ctx, *found, *expected)
                        || types_compatible(ctx, *expected, *found)
                }
                (PayloadTyArg::Val(found), PayloadTyArg::Val(expected)) => {
                    same_lowered_param(ctx, *found, *expected)
                }
                _ => false,
            },
        )
}

/// Whether two instantiations of one struct hold, in the same slot, distinct
/// residual expressions over the same set of parameters.
///
/// An instance binding
/// maps both alike, so they can never become equal; residuals over different
/// binders (a caller's `n + 1` against a callee's `m + 1`) are not judged,
/// and neither is one over a type that is still a pattern (`G[k].f()`
/// against `G[2].f()`), whose binders sit inside the type. Two that differ in
/// the origins of the types they hold are one: an instance's key erases an
/// application's origins, and its call keeps them.
pub fn residual_arguments_conflict(ctx: &Context, found: TypeHandle, expected: TypeHandle) -> bool {
    // A symbolic `SIMD` pattern is judged slot-wise
    // (`symbolic_simd_compatible`).
    let (Some(found), Some(expected)) =
        (declared_struct(ctx, found), declared_struct(ctx, expected))
    else {
        return false;
    };
    found.symbol == expected.symbol
        && found.args.len() == expected.args.len()
        && found
            .args
            .iter()
            .zip(&expected.args)
            .any(|pair| match pair {
                (PayloadTyArg::Ty(left), PayloadTyArg::Ty(right)) => {
                    residual_arguments_conflict(ctx, *left, *right)
                }
                (PayloadTyArg::Val(left), PayloadTyArg::Val(right)) => {
                    let judged = |key: ParamKey| {
                        key.get(ctx).node.as_constant().is_none() && !over_type_pattern(ctx, key)
                    };
                    judged(*left)
                        && judged(*right)
                        && !same_lowered_param(ctx, *left, *right)
                        && named_parameters(ctx, *left) == named_parameters(ctx, *right)
                }
                _ => false,
            })
}

/// Whether `ty` still holds a type or a struct argument an instance binds. An
/// origin, a size, and an address space are none: each erases or is judged
/// where it stands.
pub fn contains_type_param(ctx: &Context, ty: TypeHandle) -> bool {
    let any = |held: &[TypeHandle]| held.iter().any(|ty| contains_type_param(ctx, *ty));
    if isa::<ParamType>(ctx, ty) {
        return true;
    }
    if let Some(element) = address_element(ctx, ty) {
        return contains_type_param(ctx, element);
    }
    if let Some(applied) = declared_struct(ctx, ty) {
        return applied.args.iter().any(|argument| match argument {
            PayloadTyArg::Ty(held) => contains_type_param(ctx, *held),
            // A symbolic value argument (`Counter[Self.length]` in an erased
            // method's signature) is an ABI slot the instance binds.
            PayloadTyArg::Val(key) => match &key.get(ctx).node {
                PayloadNode::Constant(PayloadValue::Type(held)) | PayloadNode::TypeShape(held) => {
                    contains_type_param(ctx, *held)
                }
                node => node.as_constant().is_none(),
            },
            PayloadTyArg::Origin { .. } => false,
        });
    }
    if let Some(func) = function(ctx, ty) {
        return any(&signature_types(ctx, &func));
    }
    held_types(ctx, ty).is_some_and(|held| any(&held))
}

/// Whether a value of type `ty` owns storage that destruction must release.
///
/// That is an aggregate (a struct with a destructor or owning fields, the
/// built-in tuple/pack storage, a variant, or a still-abstract parameter
/// type). A struct whose copy is its operand (a numeric literal, upstream's
/// `TrivialRegisterPassable` `IntLiteral[v]`/`FloatLiteral[v]`, or a
/// `Pointer`) owns none. Drop elaboration refines it by
/// [`TypeDeclInfo::copy_is_identity`](crate::lit::type_decl_info::TypeDeclInfo::copy_is_identity).
pub fn owns_droppable_storage(ctx: &Context, ty: TypeHandle) -> bool {
    if declared_struct(ctx, ty).is_some() {
        return pointer_struct(ctx, ty).is_none() && !is_numeric_literal(ctx, ty);
    }
    isa::<StructType>(ctx, ty)
        || isa::<RuntimePackType>(ctx, ty)
        || isa::<VariantType>(ctx, ty)
        || isa::<ComptimeListType>(ctx, ty)
        || dyn_cast::<ParamType>(ctx, ty).is_some_and(|param| {
            matches!(
                param.0,
                ParamTypeBody::Binder { .. } | ParamTypeBody::Assoc { .. }
            )
        })
}

/// The `!kgen.simd` storage a `SIMD` vector `ty` holds, its `_mlir_value`'s
/// type; `None` for any other type.
pub fn simd_storage(ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
    let SimdType { width, dtype } = vector(ctx, ty)?;
    Some(SimdType::get(ctx, width, dtype).into())
}

/// The element types of a public `Tuple` application spelled element by
/// element.
pub fn tuple_elements(ctx: &Context, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
    let applied = declared_struct(ctx, ty)?;
    is_nominal_instance(&applied.symbol, LangItem::Tuple.linked())
        .then(|| type_arguments(&applied.args))
        .flatten()
}

/// The type `ty` of an LLVM intrinsic call's signature, as LLVM translation
/// sees it ([`SignatureType`], whose `of` is the check's copy).
pub fn signature_type(ctx: &Context, ty: TypeHandle) -> SignatureType {
    let ty = signature_storage(ctx, ty);
    SignatureType {
        form: signature_form(ctx, ty),
        spelled: spelled_type(ctx, ty),
    }
}

/// Whether a value of type `ty` converts to a scalar as a cast: a numeric
/// literal, a `Bool`, or a vector of one lane.
pub fn casts_to_scalar(ctx: &Context, ty: TypeHandle) -> bool {
    is_numeric_literal(ctx, ty)
        || is_struct(ctx, ty, LangItem::Bool)
        || has_lane_count(ctx, ty, |lanes| lanes == 1)
}

/// Whether a literal of type `found` materializes at type `target` as a
/// written literal argument does: a numeric literal at a scalar, or at a
/// vector it splats to.
pub fn literal_materializes_to(ctx: &Context, found: TypeHandle, target: TypeHandle) -> bool {
    let is_float = || {
        vector(ctx, target)
            .and_then(|target| known_dtype(ctx, &target))
            .is_some_and(Dtype::is_float)
    };
    match literal_slot(ctx, found) {
        Some((LiteralKind::Int, _)) => {
            has_lane_count(ctx, target, |lanes| lanes == 1)
                || vector(ctx, target)
                    .is_some_and(|target| known(ctx, &target).is_some_and(|(_, lanes)| lanes > 1))
        }
        Some((LiteralKind::Float, _)) => {
            has_lane_count(ctx, target, |lanes| lanes >= 1) && is_float()
        }
        _ => false,
    }
}

/// The reference a value of type `ty` holds.
///
/// It is a reference's own record, or a `Pointer`'s `!lit.ref` at the
/// permission its `mut` argument declares, whatever its origin but the
/// static one: static storage holds no frame or slot handle.
pub fn reference_capability(ctx: &Context, ty: TypeHandle) -> Option<ReferenceCapability> {
    let held = dyn_cast::<RefType>(ctx, ty).map(|reference| reference.clone());
    let reference = held.or_else(|| {
        let reference = pointer_struct(ctx, ty)?.reference(ctx)?;
        (!is_static_storage(ctx, reference.origin.origin)).then_some(reference)
    })?;
    Some(ReferenceCapability {
        target: reference.referent,
        permission: ReferencePermission::of(ctx, reference.origin.ty)?,
    })
}

/// The element types an index step off storage of type `base` may select;
/// `None` for storage no step indexes.
///
/// A nominal collection's subscript is the call of its accessor, never a
/// step. A public `Tuple` is accepted for the storage bridge a projected
/// place already is.
pub fn indexed_place_element_types(ctx: &Context, base: TypeHandle) -> Option<Vec<TypeHandle>> {
    if let Some(elements) = struct_elements(ctx, base).or_else(|| pack_elements(ctx, base)) {
        return Some(elements);
    }
    collected_element(ctx, base)
        .or_else(|| comptime_element(ctx, base))
        .or_else(|| pointer_struct(ctx, base).map(|pointer| pointer.element))
        .map(|element| vec![element])
        .or_else(|| tuple_elements(ctx, base))
}

/// The element types a read of the `intrinsic` storage of type `base` may have.
///
/// A `!lit.ref.pack` yields the references it holds. `None` when `base` is no
/// such storage. An elaborated `*args` is the tuple its call site collected,
/// and an empty one keeps no element type.
pub fn storage_element_types(
    ctx: &Context,
    intrinsic: IntrinsicSubscript,
    base: TypeHandle,
) -> Option<Vec<TypeHandle>> {
    let tuple = || struct_elements(ctx, base).or_else(|| pack_elements(ctx, base));
    match intrinsic {
        IntrinsicSubscript::TupleStorage => tuple()
            .or_else(|| dyn_cast::<RefPackType>(ctx, base).map(|pack| pack.references(ctx)))
            .or_else(|| tuple_elements(ctx, base)),
        IntrinsicSubscript::VariadicStorage => collected_element(ctx, base)
            .map(|element| vec![element])
            .or_else(tuple),
        IntrinsicSubscript::ComptimeList => {
            comptime_element(ctx, base).map(|element| vec![element])
        }
    }
}

/// Whether `ty` holds a `RuntimePack`, the type of a heterogeneous `*args`
/// in a signature alone: a body binds it as the tuple of its elements.
pub fn contains_runtime_pack(ctx: &Context, ty: TypeHandle) -> bool {
    mentions(ctx, ty, &|held| isa::<RuntimePackType>(ctx, held))
}

/// What LLVM translation rejects in a call of `called` returning
/// `result`, each of whose `operands` is its type and the integer a
/// constant defines it as ([`integer_constant`]).
///
/// It rejects an `immarg` index no constant defines, and an index
/// [`LlvmIntrinsic::index_error`] refuses.
pub fn llvm_index_finding(
    ctx: &Context,
    called: LlvmIntrinsic,
    result: Option<TypeHandle>,
    operands: &[(Option<TypeHandle>, Option<i128>)],
) -> Option<String> {
    let (position, _) = called.index_operand()?;
    let head = format!("'{}'", called.name());
    let Some(index) = operands.get(position).and_then(|(_, constant)| *constant) else {
        return called
            .index_is_immediate()
            .then(|| format!("{head}: immarg operand has non-immediate parameter"));
    };
    let width = |ty: TypeHandle| usize::try_from(known_width(ctx, &held_vector(ctx, ty)?)?).ok();
    let widths = operands
        .iter()
        .enumerate()
        .filter(|(operand, _)| *operand != position)
        .map(|(_, (ty, _))| ty.and_then(width))
        .collect::<Option<Vec<_>>>()?;
    called
        .index_error(result.and_then(width)?, &widths, index)
        .map(|reason| format!("{head}: {reason}"))
}

/// The integer a constant of one integer lane holds.
pub fn integer_constant(value: &PayloadValue) -> Option<i128> {
    match value {
        PayloadValue::Int(value) => Some(i128::from(*value)),
        PayloadValue::Simd { lanes, .. } => match lanes.as_slice() {
            [PayloadLane::Int(value)] => Some(value.0),
            _ => None,
        },
        PayloadValue::UInt(value) => Some(i128::from(*value)),
        _ => None,
    }
}

/// Whether `ty` mentions a type LLVM has none for: one whose values are
/// attributes only, which upstream's LLVM type converter does not convert.
pub fn is_untranslatable(ctx: &Context, ty: TypeHandle) -> bool {
    mentions(ctx, ty, &|held| has_no_llvm_type(ctx, held))
}

/// Whether LLVM has no type for `ty` itself ([`is_untranslatable`]).
pub fn has_no_llvm_type(ctx: &Context, ty: TypeHandle) -> bool {
    isa::<DeferredType>(ctx, ty)
        || isa::<TargetType>(ctx, ty)
        || isa::<IntLiteralType>(ctx, ty)
        || isa::<FloatLiteralType>(ctx, ty)
}

/// The `!lit.ref` a `Pointer` holds, or a `!lit.ref` whose origin and
/// mutability a pointer could hold.
pub fn pointer_or_lit_ref(ctx: &Context, ty: TypeHandle) -> Option<RefType> {
    match dyn_cast::<RefType>(ctx, ty) {
        Some(reference) => holdable_by_pointer(ctx, &reference.origin).then(|| reference.clone()),
        None => pointer_struct(ctx, ty)?.reference(ctx),
    }
}

/// The loan-tracked origins `ty` names.
///
/// They are a pointer's or a reference's tracked provenance and each struct
/// origin argument, through type arguments, tuples, and referents. A value of
/// the type keeps the storage these origins name live, as upstream's lifetime
/// checking keeps an origin's memory live while a value whose type names it is.
pub fn named_origins(ctx: &Context, ty: TypeHandle) -> Vec<OriginKey> {
    let mut origins = Vec::new();
    collect_named_origins(ctx, ty, &mut origins);
    origins
}

/// Whether a value of `ty` can hold a reference to storage outside itself.
///
/// Its copy then carries its source's loans: a reference, a pointer, a
/// callable (its captures), a type not yet bound, or an aggregate one of
/// whose arguments names an origin or such a type.
#[must_use]
pub fn carries_references(ctx: &Context, ty: TypeHandle) -> bool {
    if isa::<RefType>(ctx, ty)
        || isa::<RefPackType>(ctx, ty)
        || isa::<ParamType>(ctx, ty)
        || isa::<InferType>(ctx, ty)
        || function(ctx, ty).is_some()
    {
        return true;
    }
    if let Some(applied) = declared_struct(ctx, ty) {
        return applied.args.iter().any(|argument| match argument {
            PayloadTyArg::Ty(held) => carries_references(ctx, *held),
            PayloadTyArg::Origin { .. } => true,
            PayloadTyArg::Val(_) => false,
        });
    }
    elements(ctx, ty).is_some_and(|elements| {
        elements
            .iter()
            .any(|element| carries_references(ctx, *element))
    })
}

/// Whether a callable of the environment `found` satisfies a contract of the
/// environment `expected`.
///
/// This is deliberately the permissive bound-channel predicate: the
/// checker's strict value-coercion rule (no capturing closure into an
/// unqualified `def(...)` value) has already run, and comptime callable
/// bounds legitimately ground capturing values against unqualified
/// contracts. A non-capturing callable satisfies every `capturing[...]`
/// contract, its capture set being empty.
///
/// `mojito_types::types::callable_environment_coerces` is the check's copy.
pub fn environment_coerces(
    ctx: &Context,
    found: &PayloadEnvironment,
    expected: &PayloadEnvironment,
) -> bool {
    match (found, expected) {
        (_, PayloadEnvironment::Default)
        | (PayloadEnvironment::Thin, PayloadEnvironment::Thin | PayloadEnvironment::Capturing(_)) => {
            true
        }
        (PayloadEnvironment::Capturing(found), PayloadEnvironment::Capturing(expected)) => {
            found.iter().all(|capture| {
                expected.iter().any(|allowed| {
                    capture.write == allowed.write
                        && same_origin(ctx, capture.origin, allowed.origin)
                })
            })
        }
        _ => false,
    }
}

/// Whether two address spaces are one.
pub fn same_space(
    ctx: &Context,
    found: &PayloadAddressSpace,
    expected: &PayloadAddressSpace,
) -> bool {
    match (found, expected) {
        (PayloadAddressSpace::Known(found), PayloadAddressSpace::Known(expected)) => {
            found == expected
        }
        (PayloadAddressSpace::Expr(found), PayloadAddressSpace::Expr(expected)) => {
            same(ctx, *found, *expected)
        }
        _ => false,
    }
}

/// Whether a struct type in `ty`, itself or nested, has an argument its
/// instance's generator erased ([`PayloadValue::RemovedArg`]).
pub fn erases_an_argument(ctx: &Context, ty: TypeHandle) -> bool {
    mentions(ctx, ty, &|held| {
        dyn_cast::<crate::lit::types::StructType>(ctx, held)
            .is_some_and(|applied| applied.args.iter().any(|held| is_removed(ctx, held)))
    })
}

/// [`named_origins`], into `out`.
fn collect_named_origins(ctx: &Context, ty: TypeHandle, out: &mut Vec<OriginKey>) {
    if let Some(reference) = pointer_or_lit_ref(ctx, ty) {
        out.extend(loan_origin(ctx, reference.origin.origin));
        collect_named_origins(ctx, reference.referent, out);
    } else if let Some(reference) = dyn_cast::<RefType>(ctx, ty) {
        out.push(reference.origin.origin);
        collect_named_origins(ctx, reference.referent, out);
    } else if let Some(pack) = dyn_cast::<RefPackType>(ctx, ty) {
        if holdable_by_pointer(ctx, &pack.origin) {
            out.extend(loan_origin(ctx, pack.origin.origin));
        }
        for element in &pack.elements {
            collect_named_origins(ctx, *element, out);
        }
    } else if let Some(applied) = declared_struct(ctx, ty) {
        for argument in &applied.args {
            match argument {
                PayloadTyArg::Ty(held) => collect_named_origins(ctx, *held, out),
                PayloadTyArg::Origin { origin, .. } => out.push(*origin),
                PayloadTyArg::Val(key) => {
                    if let PayloadNode::TypeShape(held)
                    | PayloadNode::Constant(PayloadValue::Type(held)) = &key.get(ctx).node
                    {
                        collect_named_origins(ctx, *held, out);
                    }
                }
            }
        }
    } else if !isa::<VariantType>(ctx, ty)
        && let Some(elements) = positional_elements(ctx, ty)
    {
        for element in elements {
            collect_named_origins(ctx, element, out);
        }
    }
}

/// Whether a pointer can hold `origin` at the mutability its type gives it
/// ([`pointer_parts`]).
fn holdable_by_pointer(ctx: &Context, origin: &TypedOrigin) -> bool {
    origin
        .mutability(ctx)
        .is_some_and(|mutability| pointer_parts(ctx, origin.origin, mutability).is_some())
}

/// Whether `origin` is, or is built over, the unbound placeholder.
fn names_unbound(ctx: &Context, origin: OriginKey) -> bool {
    match origin.get(ctx) {
        OriginPayload::Unbound => true,
        OriginPayload::Union(members) => members.iter().any(|member| names_unbound(ctx, *member)),
        OriginPayload::MutCast { operand: base, .. }
        | OriginPayload::Field { base, .. }
        | OriginPayload::Element { base, .. }
        | OriginPayload::Interior { base, .. }
        | OriginPayload::Subtree(base)
        | OriginPayload::AnyIndex(base) => names_unbound(ctx, *base),
        OriginPayload::Binder(_)
        | OriginPayload::SelfRef
        | OriginPayload::Local(_)
        | OriginPayload::OriginOf(_)
        | OriginPayload::StaticRoot
        | OriginPayload::Untracked(_)
        | OriginPayload::Any(_)
        | OriginPayload::Implicit { .. } => false,
    }
}

/// The search [`nests_unbound_origin`] is, which notes what it finds.
struct UnboundOrigins(Cell<bool>);

impl ParameterReplacer for UnboundOrigins {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        let any = |arguments: &[PayloadTyArg]| {
            arguments.iter().any(|argument| {
                matches!(argument, PayloadTyArg::Origin { origin, .. }
                    if names_unbound(ctx, *origin))
            })
        };
        let found = if let Some(applied) = dyn_cast::<lit::StructType>(ctx, ty) {
            any(&applied.args)
        } else if let Some(reference) = dyn_cast::<RefType>(ctx, ty) {
            names_unbound(ctx, reference.origin.origin)
        } else if let Some(ParamType(ParamTypeBody::Assoc { args, .. })) =
            dyn_cast::<ParamType>(ctx, ty).as_deref()
        {
            any(args)
        } else {
            false
        };
        self.0.set(self.0.get() || found);
        Ok(self.0.get().then_some(ty))
    }

    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        let ctx = walk.context();
        match &key.get(ctx).node {
            PayloadNode::Constant(value) => {
                walk.value(value)?;
            }
            PayloadNode::TypeShape(ty) => {
                walk.ty(*ty)?;
            }
            _ => {
                for ty in known_types(ctx, key, None).unwrap_or_default() {
                    walk.ty(ty)?;
                }
            }
        }
        Ok(Some(key))
    }
}

/// The replacement [`replace_abstract_self`] is.
struct SelfAs(TypeHandle);

impl ParameterReplacer for SelfAs {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        Ok(is_abstract_self(walk.context(), ty).then_some(self.0))
    }
}

/// The type a value of `ty` has in an intrinsic call's signature: a vector's
/// storage, an `Int`'s for an `index`, a `Bool`'s for an `i1`, and a literal
/// struct of its elements' own.
fn signature_storage(ctx: &Context, ty: TypeHandle) -> TypeHandle {
    let scalar = |dtype| {
        let dtype = SimdDtypeSlot::Known(PayloadDtype(dtype));
        SimdType::get(ctx, SimdWidthSlot::Known(1), dtype).into()
    };
    if isa::<IndexType>(ctx, ty) {
        scalar(Dtype::Int)
    } else if is_bool_or_i1(ctx, ty) {
        scalar(Dtype::Bool)
    } else if let Some(held) = dyn_cast::<StructType>(ctx, ty) {
        let elements = held.0.iter();
        let elements = elements.map(|element| signature_storage(ctx, *element));
        StructType::get(ctx, elements.collect()).into()
    } else {
        simd_storage(ctx, ty).unwrap_or(ty)
    }
}

/// What a signature's rules read of `ty`, a [`signature_storage`].
fn signature_form(ctx: &Context, ty: TypeHandle) -> SignatureForm {
    if isa::<NoneType>(ctx, ty) {
        SignatureForm::Nothing
    } else if let Some(held) = dyn_cast::<StructType>(ctx, ty) {
        let elements = held.0.iter();
        SignatureForm::Struct(
            elements
                .map(|element| signature_form(ctx, *element))
                .collect(),
        )
    } else {
        storage(ctx, ty)
            .and_then(|vector| known(ctx, &vector))
            .map_or(SignatureForm::Other, |(dtype, width)| {
                SignatureForm::Vector(dtype, width)
            })
    }
}

/// The replacement [`erase_origins`] is.
struct ErasedOrigins;

impl ParameterReplacer for ErasedOrigins {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        if let Some(pointer) = pointer_struct(ctx, ty)
            && let Some(reference) = pointer.reference(ctx)
        {
            let mutable = reference
                .origin
                .mutability(ctx)
                .and_then(|slot| slot.known());
            let mutable = mutable == Some(true);
            let args = vec![
                PayloadTyArg::Val(bool_constant(ctx, BoolDomain::Bool, mutable)),
                PayloadTyArg::Ty(walk.ty(pointer.element)?),
                PayloadTyArg::Origin {
                    origin: static_at(ctx, mutable).origin,
                    kind: PayloadOriginKind::Origin,
                },
                pointer.address_space,
            ];
            return Ok(Some(application(ctx, LangItem::Pointer.linked(), args)));
        }
        if let Some(held) = dyn_cast::<lit::StructType>(ctx, ty) {
            let unbound = |kind| PayloadTyArg::Origin {
                origin: Uniqued::new(ctx, OriginPayload::Unbound),
                kind,
            };
            let args = held
                .args
                .iter()
                .map(|argument| match argument {
                    PayloadTyArg::Origin { kind, .. } => Ok(unbound(*kind)),
                    argument => walk.ty_arg(argument),
                })
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(Some(application(ctx, &held.symbol, args)));
        }
        if let Some(held) = dyn_cast::<RefType>(ctx, ty) {
            let mutable = held.origin.mutability(ctx).and_then(|slot| slot.known());
            let origin = static_at(ctx, mutable == Some(true));
            let referent = walk.ty(held.referent)?;
            let space = held.address_space.clone();
            return Ok(Some(RefType::get(ctx, referent, origin, space).into()));
        }
        if let Some(held) = dyn_cast::<RefPackType>(ctx, ty) {
            let elements = held
                .elements
                .iter()
                .map(|element| walk.ty(*element))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(Some(
                RefPackType::get(ctx, elements, static_at(ctx, false)).into(),
            ));
        }
        let keeps =
            isa::<FuncType>(ctx, ty) || isa::<GeneratorType>(ctx, ty) || isa::<ParamType>(ctx, ty);
        Ok(keeps.then_some(ty))
    }

    /// A type, a list of them, and a function's application hold theirs erased,
    /// and any other constant is of its erased type. Any other expression keeps
    /// its own.
    fn try_replace_param(
        &self,
        walk: &mut Replacing<'_, Self>,
        key: ParamKey,
    ) -> Replaced<ParamKey> {
        match &key.get(walk.context()).node {
            PayloadNode::TypeShape(_)
            | PayloadNode::Apply { .. }
            | PayloadNode::Constant(PayloadValue::Type(_) | PayloadValue::Tuple(_)) => Ok(None),
            PayloadNode::Constant(_) => walk.retyped(key).map(Some),
            _ => Ok(Some(key)),
        }
    }
}

/// The replacement [`erase_origin_arguments`] is.
struct UnboundOriginArguments;

impl ParameterReplacer for UnboundOriginArguments {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        if let Some(held) = dyn_cast::<lit::StructType>(ctx, ty) {
            let addresses = pointer_struct(ctx, ty).is_some();
            let args = (held.args.iter())
                .map(|argument| match argument {
                    PayloadTyArg::Origin { kind, .. } if !addresses => Ok(PayloadTyArg::Origin {
                        origin: Uniqued::new(ctx, OriginPayload::Unbound),
                        kind: *kind,
                    }),
                    PayloadTyArg::Ty(held) => walk.ty(*held).map(PayloadTyArg::Ty),
                    argument => Ok(argument.clone()),
                })
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(Some(application(ctx, &held.symbol, args)));
        }
        let keeps =
            isa::<FuncType>(ctx, ty) || isa::<GeneratorType>(ctx, ty) || isa::<ParamType>(ctx, ty);
        Ok(keeps.then_some(ty))
    }

    fn try_replace_param(&self, _: &mut Replacing<'_, Self>, key: ParamKey) -> Replaced<ParamKey> {
        Ok(Some(key))
    }
}

/// The replacement [`erase_captures`] is.
struct ErasedCaptures;

impl ParameterReplacer for ErasedCaptures {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        if isa::<GeneratorType>(ctx, ty) || isa::<ParamType>(ctx, ty) {
            return Ok(Some(ty));
        }
        let Some(func) = dyn_cast::<FuncType>(ctx, ty)
            .filter(|func| {
                matches!(
                    func.metadata.origins.environment,
                    PayloadEnvironment::Capturing(_)
                )
            })
            .map(|func| func.clone())
        else {
            return Ok(None);
        };
        let FuncType {
            values,
            mut metadata,
            args,
        } = func;
        metadata.origins.environment = PayloadEnvironment::Default;
        walk.type_parts(FuncType::get(ctx, values, metadata, args).into())
            .map(Some)
    }

    fn try_replace_param(&self, _: &mut Replacing<'_, Self>, key: ParamKey) -> Replaced<ParamKey> {
        Ok(Some(key))
    }
}

/// The elements of a `!kgen.struct`.
fn struct_elements(ctx: &Context, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
    dyn_cast::<StructType>(ctx, ty).map(|held| held.0.clone())
}

/// The elements of a runtime pack.
fn pack_elements(ctx: &Context, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
    dyn_cast::<RuntimePackType>(ctx, ty).map(|held| held.0.clone())
}

/// The element type of a homogeneous `*args`.
fn collected_element(ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
    dyn_cast::<VariadicPackType>(ctx, ty).map(|held| held.0)
}

/// The element type of a compile-time list.
fn comptime_element(ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
    dyn_cast::<ComptimeListType>(ctx, ty).map(|held| held.0)
}

/// The types within the unnamed aggregate `ty`: its [`elements`], or the
/// referents of a `!lit.ref.pack`.
fn held_types(ctx: &Context, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
    let referents = || Some(dyn_cast::<RefPackType>(ctx, ty)?.elements.clone());
    elements(ctx, ty).or_else(referents)
}

/// The elements of two aggregates of one kind.
fn paired_elements(
    ctx: &Context,
    found: TypeHandle,
    expected: TypeHandle,
) -> Option<(Vec<TypeHandle>, Vec<TypeHandle>)> {
    let one_kind = found.deref(ctx).get_type_id() == expected.deref(ctx).get_type_id();
    one_kind
        .then(|| held_types(ctx, found).zip(held_types(ctx, expected)))
        .flatten()
}

/// The type LLVM translation sees for a vector, its `!kgen.simd` storage,
/// as upstream's `LowerKGENToLLVM` lowers the `SIMD` struct to its field;
/// any other type itself.
fn storage_type(ctx: &Context, ty: TypeHandle) -> TypeHandle {
    vector(ctx, ty).map_or(ty, |SimdType { width, dtype }| {
        SimdType::get(ctx, width, dtype).into()
    })
}

/// Whether LLVM translation sees one type for `left` and `right`
/// ([`storage_type`]).
fn same_storage(ctx: &Context, left: TypeHandle, right: TypeHandle) -> bool {
    same_type(ctx, storage_type(ctx, left), storage_type(ctx, right))
}

/// Whether a reference whose origin is of the type `found` may stand where one
/// of the type `expected` is declared: a mutable one weakens to an immutable
/// one, and a symbolic binder on either side is an instance's to bind.
fn mutability_weakens(ctx: &Context, found: TypeHandle, expected: TypeHandle) -> bool {
    let known = |ty| dyn_cast::<OriginType>(ctx, ty).and_then(|held| held.0.known());
    (known(found), known(expected)) != (Some(false), Some(true))
}

const fn environment(func: &FuncType) -> &PayloadEnvironment {
    &func.metadata.origins.environment
}

/// Whether the parameters the generator `ty` declares are all origins.
fn binds_only_origins(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<GeneratorType>(ctx, ty).is_some_and(|generator| {
        generator
            .decls
            .iter()
            .all(|decl| matches!(decl, DeclExtra::Origin { .. }))
    })
}

/// Whether two function types are one contract, their environments and the
/// origins of their arguments, results, and references aside.
///
/// A call through a function value names its keywords' slots and fills its
/// defaults before this is asked, so neither an argument's name nor its default
/// is compared, and a raising callable stands for one that does not raise.
fn signatures_agree(ctx: &Context, found: &FuncType, expected: &FuncType) -> bool {
    let (found_args, found_error) = passed(ctx, found);
    let (expected_args, expected_error) = passed(ctx, expected);
    let (found_references, expected_references) = (
        reference_contracts(ctx, found),
        reference_contracts(ctx, expected),
    );
    every_pair(&found_args, &expected_args, |found, expected| {
        found.convention == expected.convention
            && found.variadic == expected.variadic
            && same_lowered(ctx, found.ty, expected.ty)
    }) && errors_agree(ctx, found_error, expected_error)
        && every_pair(
            &found_references,
            &expected_references,
            |found, expected| references_agree(ctx, found.as_ref(), expected.as_ref()),
        )
}

/// An argument of a function type, or its result.
struct Passed {
    ty: TypeHandle,
    convention: PayloadConvention,
    variadic: VariadicKind,
}

/// The arguments of `func`, then its result, each by its value, beside the
/// type of the error it declares.
fn passed(ctx: &Context, func: &FuncType) -> (Vec<Passed>, Option<TypeHandle>) {
    let mut error = None;
    let conventions = func.metadata.conventions.iter().copied().map(Some);
    let variadics = func.args.pogs.iter().map(|pog| pog.variadic);
    let result = (
        Some(PayloadConvention::ByrefResult),
        VariadicKind::NotVararg,
    );
    let kinds = conventions.zip(variadics).chain(std::iter::once(result));
    let args = value_types(ctx, func)
        .into_iter()
        .zip(kinds)
        .filter_map(|(ty, (convention, variadic))| match convention {
            Some(PayloadConvention::ByrefError) => {
                error = Some(ty);
                None
            }
            // A collector with no spelled convention borrows.
            Some(PayloadConvention::Unspelled) if variadic != VariadicKind::NotVararg => {
                Some((ty, PayloadConvention::Imm, variadic))
            }
            convention => Some((ty, convention?, variadic)),
        })
        .map(|(ty, convention, variadic)| Passed {
            ty,
            convention,
            variadic,
        })
        .collect();
    (args, error)
}

/// Whether two declared errors are one, either is absent, or one is the
/// `Error` any other but `Never` converts to.
fn errors_agree(ctx: &Context, found: Option<TypeHandle>, expected: Option<TypeHandle>) -> bool {
    let (Some(found), Some(expected)) = (found, expected) else {
        return true;
    };
    let widens = |from, to| is_struct(ctx, to, LangItem::Error) && !isa::<NeverType>(ctx, from);
    same_type(ctx, found, expected) || widens(found, expected) || widens(expected, found)
}

/// Whether two arguments or results are both values, or both references of one
/// mutability in one address space.
fn references_agree(ctx: &Context, found: Option<&RefType>, expected: Option<&RefType>) -> bool {
    let known = |held: &RefType| held.origin.mutability(ctx).and_then(|slot| slot.known());
    match (found, expected) {
        (None, None) => true,
        (Some(found), Some(expected)) => {
            known(found) == known(expected)
                && same_space(ctx, &found.address_space, &expected.address_space)
        }
        _ => false,
    }
}

/// Whether `left` and `right` are as long and `holds` answers yes for each
/// pair.
fn every_pair<T>(left: &[T], right: &[T], holds: impl Fn(&T, &T) -> bool) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| holds(left, right))
}

/// The arguments but the origins, which erase from a struct's layout.
fn kept_arguments(arguments: &[PayloadTyArg]) -> Vec<PayloadTyArg> {
    arguments
        .iter()
        .filter(|argument| !matches!(argument, PayloadTyArg::Origin { .. }))
        .cloned()
        .collect()
}

/// Whether two compile-time arguments are one value at run time: equal, or
/// a type or a list of them (a `VariadicPack`'s element types) that agrees
/// by [`types_compatible`], so the origins it erases inside a struct's
/// argument erase inside a type-valued one and an application's too.
fn arguments_compatible(ctx: &Context, found: ParamKey, expected: ParamKey) -> bool {
    if let (Some(found), Some(expected)) = (
        known_types(ctx, found, None),
        known_types(ctx, expected, None),
    ) {
        return every_pair(&found, &expected, |found, expected| {
            types_compatible(ctx, *found, *expected)
        });
    }
    let spelled = |key: ParamKey| match &key.get(ctx).node {
        PayloadNode::Constant(value) => Some(value.clone()),
        PayloadNode::TypeShape(ty) => Some(PayloadValue::Type(*ty)),
        _ => None,
    };
    match (spelled(found), spelled(expected)) {
        (Some(found), Some(expected)) => values_compatible(ctx, &found, &expected),
        _ => same_lowered_param(ctx, found, expected),
    }
}

fn values_compatible(ctx: &Context, found: &PayloadValue, expected: &PayloadValue) -> bool {
    match (found, expected) {
        (PayloadValue::Type(found), PayloadValue::Type(expected)) => {
            types_compatible(ctx, *found, *expected)
        }
        (PayloadValue::Tuple(found), PayloadValue::Tuple(expected))
        | (PayloadValue::List(found), PayloadValue::List(expected)) => {
            every_pair(found, expected, |found, expected| {
                values_compatible(ctx, found, expected)
            })
        }
        _ => same_value(ctx, found, expected),
    }
}

/// Whether `actual` fits the vector or `!kgen.simd` storage `pattern` when
/// one of the pattern's slots is symbolic, read in the pattern's own form:
/// a vector's slots off a vector (a `Bool` one lane of `bool`), a
/// storage's off a storage; `None` when the pattern is neither.
fn symbolic_simd_compatible(
    ctx: &Context,
    pattern: TypeHandle,
    actual: TypeHandle,
) -> Option<bool> {
    let stored = storage(ctx, pattern);
    let slots = |ty| {
        if stored.is_some() {
            storage(ctx, ty)
        } else {
            vector(ctx, ty)
        }
    };
    let pattern = slots(pattern)?;
    if !matches!(pattern.dtype, SimdDtypeSlot::Expr(_))
        && !matches!(pattern.width, SimdWidthSlot::Expr(_))
    {
        return None;
    }
    let (dtype, width) = if stored.is_none() && is_struct(ctx, actual, LangItem::Bool) {
        (Some(Dtype::Bool), Some(1))
    } else {
        let Some(actual) = slots(actual) else {
            return Some(false);
        };
        (known_dtype(ctx, &actual), known_width(ctx, &actual))
    };
    Some(
        slot_fits(known_dtype(ctx, &pattern), dtype)
            && slot_fits(known_width(ctx, &pattern), width),
    )
}

/// Whether two vector slots agree where both are known.
fn slot_fits<T: PartialEq>(known: Option<T>, actual: Option<T>) -> bool {
    match (known, actual) {
        (Some(known), Some(actual)) => known == actual,
        _ => true,
    }
}

/// Whether `concrete` erases (`_REMOVED_ARG`) no struct argument
/// `erased` keeps, at any depth.
fn keeps_every_argument_of(ctx: &Context, erased: TypeHandle, concrete: TypeHandle) -> bool {
    let (Some(erased), Some(concrete)) =
        (declared_struct(ctx, erased), declared_struct(ctx, concrete))
    else {
        return true;
    };
    erased
        .args
        .iter()
        .zip(&concrete.args)
        .all(|(erased, concrete)| match (erased, concrete) {
            _ if is_removed(ctx, concrete) => is_removed(ctx, erased),
            (PayloadTyArg::Ty(erased), PayloadTyArg::Ty(concrete)) => {
                keeps_every_argument_of(ctx, *erased, *concrete)
            }
            _ => true,
        })
}

/// Whether a type is written into the parameter `key`, an operand's included.
fn over_type_pattern(ctx: &Context, key: ParamKey) -> bool {
    let node = &key.get(ctx).node;
    matches!(node, PayloadNode::TypeShape(_))
        || node
            .operands()
            .iter()
            .any(|operand| over_type_pattern(ctx, *operand))
}

/// The identity of each declared parameter `key` names.
fn named_parameters(ctx: &Context, key: ParamKey) -> Vec<(String, u64)> {
    parameter_references(ctx, &PayloadTyArg::Val(key))
        .unwrap_or_default()
        .into_iter()
        .map(|binder| (binder.owner, binder.slot))
        .collect()
}

/// Whether `ty` is a vector whose lane count is known and `counts` holds of
/// it.
fn has_lane_count(ctx: &Context, ty: TypeHandle, counts: impl Fn(i64) -> bool) -> bool {
    vector(ctx, ty)
        .and_then(|vector| known_width(ctx, &vector))
        .is_some_and(counts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_types::ct::CtValue;
    use mojito_types::origin::{Mutability, Origin, OriginParamId};
    use mojito_types::param_expr::{MetaTy, ParamContext, ParamId, ParamRef};
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::{Ty, TyArg, TyKind};

    use crate::kgen::param::import_param;
    use crate::types::import_ty_args;

    fn nests(argument: TyArg) -> bool {
        let ctx = &Context::new();
        let arguments = import_ty_args(ctx, &[argument]).expect("imports");
        nests_unbound_origin(ctx, &arguments[0])
    }

    fn span(mutability: TyArg, origin: Origin) -> Ty {
        let args = vec![mutability, TyArg::Ty(Ty::int()), TyArg::origin(origin)];
        TyKind::Struct(SymbolRef::new("Span"), args).into()
    }

    fn list(element: Ty) -> Ty {
        TyKind::Struct(SymbolRef::new("List"), vec![TyArg::Ty(element)]).into()
    }

    fn immutable() -> TyArg {
        TyArg::value(CtValue::Bool(false))
    }

    /// `List[Span[Int, _]]` nests an unbound origin.
    #[test]
    fn an_unbound_origin_within_a_type_is_nested() {
        assert!(nests(TyArg::Ty(list(span(immutable(), Origin::Unbound)))));
    }

    /// A caller's declared `mut` read is open over the caller's binders.
    #[test]
    fn an_origin_over_the_callers_binders_is_no_placeholder() {
        let mutability = Mutability::param(ParamRef {
            id: ParamId::new("f", 0),
            name: "m".into(),
        });
        let origin = Origin::Param(OriginParamId(2));
        let ty = span(TyArg::expr(mutability.mut_argument()), origin);
        assert!(!nests(TyArg::Ty(ty)));
        assert!(!nests(TyArg::Ty(list(span(immutable(), Origin::Static)))));
    }

    /// A type pack bound whole (`Ts.values`) holds type positions.
    #[test]
    fn an_unbound_origin_within_a_packs_element_is_nested() {
        let element = CtValue::Type(span(immutable(), Origin::Unbound));
        assert!(nests(TyArg::value(CtValue::Tuple(vec![element]))));
    }

    /// `len(Span[Int, o](..))` keys one instance whatever `o` is.
    #[test]
    fn an_applications_arguments_erase_their_origins() {
        let ctx = &Context::new();
        let params = ParamContext::shared();
        let erased = |origin| {
            let shape = params.type_shape(span(immutable(), origin));
            let applied = params.apply("len", &[shape], MetaTy::value(Ty::int()));
            let key = import_param(ctx, &applied).expect("imports").0;
            (key, erase_param_origins(ctx, key))
        };
        let (left, left_erased) = erased(Origin::Static);
        let (right, right_erased) = erased(Origin::Param(OriginParamId(2)));
        assert_ne!(left, right);
        assert_eq!(left_erased, right_erased);
    }

    /// `Atomic[Int, scope]` holds `StringSpan("")` at its origins in a call and
    /// without them in its callee's instance.
    #[test]
    fn an_applications_origins_do_not_part_two_structs() {
        let ctx = &Context::new();
        let params = ParamContext::shared();
        let holding = |function: &str, origin| {
            let shape = params.type_shape(span(immutable(), origin));
            let applied = params.apply(function, &[shape], MetaTy::value(Ty::int()));
            let key = import_param(ctx, &applied).expect("imports").0;
            let argument = |key| vec![PayloadTyArg::Val(key)];
            let held: TypeHandle = application(ctx, "Atomic", argument(key));
            let erased = application(ctx, "Atomic", argument(erase_param_origins(ctx, key)));
            (held, erased)
        };
        let (call, callee) = holding("scope", Origin::Static);
        let (other, _) = holding("scope", Origin::Param(OriginParamId(2)));
        let (unlike, _) = holding("other", Origin::Static);
        assert!(!same_type(ctx, call, callee));
        assert!(types_compatible(ctx, call, callee));
        assert!(types_compatible(ctx, call, other));
        assert!(!types_compatible(ctx, call, unlike));
    }

    /// The argument's own top level is the caller's to judge.
    #[test]
    fn an_argument_that_is_unbound_nests_nothing() {
        assert!(!nests(TyArg::origin(Origin::Unbound)));
    }
}
