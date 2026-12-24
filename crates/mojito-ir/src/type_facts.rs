//! The type facts the verifiers of MIR's instructions and of the dialects'
//! ops both ask.
//!
//! They ask whether two types agree for the verifier
//! ([`types_compatible`]), what a rebind, an access, or an atomic op judges
//! ([`rebound_types`], [`accessible_as`], [`atomic_holds`]), how an erased
//! struct instance lays out ([`erased_instance_of`]), what a place's steps
//! and the reference reaching it may do ([`indexed_place_element_types`],
//! [`reference_capability`]), and what LLVM translation rejects
//! ([`is_untranslatable`], [`llvm_index_finding`]).

use crate::value::{Const, MirIntrinsicSubscript};
use mojito_types::ct::CtValue;
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::param_expr::ParamId;
use mojito_types::types::{
    FuncTy, Ty, TyArg, TyKind, has_no_llvm_type, literal_struct_elements, tuple_elements,
};

/// The reference a value holds: what it addresses, and whether it may be
/// written through ([`reference_capability`]).
#[derive(Clone)]
pub struct ReferenceCapability<'a> {
    pub target: &'a Ty,
    pub permission: ReferencePermission,
}

/// Whether a reference may be written through.
#[derive(Clone, PartialEq, Eq)]
pub enum ReferencePermission {
    Immutable,
    Mutable,
    Param(ParamId),
}

impl ReferencePermission {
    pub fn from_mutability(mutability: &Mutability) -> Self {
        match mutability {
            Mutability::Immutable => Self::Immutable,
            Mutability::Mutable => Self::Mutable,
            Mutability::Param(parameter) => Self::Param(parameter.id.clone()),
        }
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
                Self::Param(found) => found == target,
                Self::Immutable => false,
            },
        }
    }
}

/// Compatibility for verification purposes: either direction of the checker's
/// coercion predicate.
///
/// Lowering emits checker-approved conversions before values flow, so
/// remaining differences are representational (erased origins, generic
/// instantiation), not errors to re-litigate. A literal, string or
/// numeric, is never one of them: it is compatible only with its own type.
/// A type mentioning an unsubstituted parameter is not compared —
/// instantiation is the checker's domain and the verifier never
/// re-derives it.
pub fn types_compatible(found: &Ty, expected: &Ty) -> bool {
    pub(super) fn callable_environment(
        ty: &Ty,
    ) -> Option<&mojito_types::origin::CallableEnvironment> {
        ty.callable().map(|func| &func.environment)
    }
    // Some semantic-only sum types (notably unresolved overload sets) are not
    // ordinary value-coercion sources or destinations. Identity is still the
    // strongest possible compatibility proof and must precede those structural
    // special cases.
    if found == expected {
        return true;
    }
    // A literal is used only at its own type, as upstream's
    // `StringLiteral[v]`, `IntLiteral[v]`, and `FloatLiteral[v]` are: two
    // texts are two types, and a numeric conversion is an explicit
    // `literal.materialize` (`#pop.int_literal_convert`). A side mentioning
    // a parameter is the instance's to bind, possibly to the literal
    // itself.
    let is_literal = |ty: &Ty| ty.is_numeric_literal() || ty.is_string_literal();
    if is_literal(found) || is_literal(expected) {
        return contains_type_param(found) || contains_type_param(expected);
    }
    if let (Some(found), Some(expected)) =
        (callable_environment(found), callable_environment(expected))
        && !mojito_types::types::callable_environment_coerces(found, expected)
    {
        // Environment differences are semantic, not a representational detail
        // that lowering may erase. In particular, an inference/default contract
        // is not a general MIR-level wildcard for a concrete capture set.
        // This is deliberately the permissive bound-channel predicate: the
        // checker's strict value-coercion rule (no capturing closure into an
        // unqualified `def(...)` value) has already run, and comptime callable
        // bounds legitimately ground `Capturing` values against `Default`
        // contracts here.
        return false;
    }
    // Once the environments agree by that predicate, the rest of the
    // contract compares structurally: a capturing closure stored in the
    // unqualified callable storage of a specialized instance is one value.
    if let (Some(found_environment), Some(expected_environment)) =
        (callable_environment(found), callable_environment(expected))
        && found_environment != expected_environment
    {
        let mut respelled = found.clone();
        respelled.update(|kind| {
            if let Some(func) = kind.callable_mut() {
                func.environment = expected_environment.clone();
            }
        });
        return types_compatible(&respelled, expected);
    }
    // Two residual sizes over the same binders are one type only when they
    // are one canonical expression: a parameter occurring in both does not
    // make `Buf[n + 1]` and `Buf[n + 2]` interchangeable.
    if !found.is_simd() && !expected.is_simd() && residual_arguments_conflict(found, expected) {
        return false;
    }
    if contains_type_param(found) || contains_type_param(expected) {
        return true;
    }
    // A vector whose lane dtype or width is still a parameter expression is
    // a generator's pattern: it stands for every vector whose known slots
    // agree with its known ones, a native scalar (`Int`, `Float64`, a
    // `Bool` lane) included.
    if let Some(compatible) = symbolic_simd_compatible(found, expected)
        .or_else(|| symbolic_simd_compatible(expected, found))
    {
        return compatible;
    }
    // So is an array whose size is still a parameter expression.
    if let (
        TyKind::PopArray {
            size: found_size,
            element: found_element,
        },
        TyKind::PopArray {
            size: expected_size,
            element: expected_element,
        },
    ) = (found.kind(), expected.kind())
    {
        return (found_size.is_symbolic()
            || expected_size.is_symbolic()
            || found_size.known() == expected_size.known())
            && types_compatible(found_element, expected_element);
    }
    // Two pointers in different known address spaces are distinct types;
    // only a `pop.pointer.bitcast` moves a pointer between them.
    if let (Some(found_space), Some(expected_space)) = (
        found.kind().pointer_address_space(),
        expected.kind().pointer_address_space(),
    ) && let (Some(found_space), Some(expected_space)) =
        (found_space.known(), expected_space.known())
        && found_space != expected_space
    {
        return false;
    }
    // A `!kgen.pointer` is its element's address.
    if let (
        TyKind::KgenPointer {
            element: found_element,
            ..
        },
        TyKind::KgenPointer {
            element: expected_element,
            ..
        },
    ) = (found.kind(), expected.kind())
    {
        return types_compatible(found_element, expected_element);
    }
    // Pointer provenance erases from the runtime ABI: `unsafe_origin_cast` retypes
    // a pointer without any runtime operation (lowering forwards the
    // receiver register), so ABI compatibility compares elements only. The
    // checker and ownership analysis own origin discipline.
    if let (Some(found_element), Some(expected_element)) = (
        found.pointer_layout().map(|(element, _)| element),
        expected.pointer_layout().map(|(element, _)| element),
    ) {
        return types_compatible(found_element, expected_element);
    }
    // So do a callable's signature origins: a function value specialized at
    // a caller's origin (`borrow[origin_of(x)]`) and one relative to its
    // argument slots are one runtime value.
    if let (TyKind::Func(_), TyKind::Func(_)) = (found.kind(), expected.kind())
        && signature_origins_erased(found) == signature_origins_erased(expected)
    {
        return true;
    }
    // So does a generator over origin binders alone, the runtime closure a
    // reference to such a function is: its binders erase like any origin,
    // so two whose signatures agree slot by slot are one value.
    if let (Some(found), Some(expected)) = (
        origin_generator_signature(found),
        origin_generator_signature(expected),
    ) {
        return types_compatible(&found, &expected);
    }
    // So does a reference's: a specialized instance erases the origins of
    // its type arguments, so a `ref T` element slot holds a reference of any
    // origin in the same address space at no more than the permission held.
    // A symbolic `mut` binder on either side is the instance's to bind, as
    // an origin is.
    if let (Some(found_reference), Some(expected_reference)) =
        (reference_record(found), reference_record(expected))
        && mutability_weakens(&found_reference.mutability, &expected_reference.mutability)
        && found_reference.address_space == expected_reference.address_space
    {
        return types_compatible(&found_reference.referent, &expected_reference.referent);
    }
    // So do a tuple's elements' origins, element by element.
    if let (TyKind::Tuple(found_elements), TyKind::Tuple(expected_elements))
    | (TyKind::RuntimePack(found_elements), TyKind::RuntimePack(expected_elements))
    | (
        TyKind::LitRefPack {
            elements: found_elements,
            ..
        },
        TyKind::LitRefPack {
            elements: expected_elements,
            ..
        },
    ) = (found.kind(), expected.kind())
        && found_elements.len() == expected_elements.len()
        && found_elements
            .iter()
            .zip(expected_elements)
            .all(|(found, expected)| types_compatible(found, expected))
    {
        return true;
    }
    // The origin arguments erase from the runtime ABI like a pointer
    // origin: the checker owns origin identity, so two
    // instantiations that differ only in their origin arguments, or spell
    // them on one side alone (an instance's own spelling holds none), are
    // one type here.
    if let (Some((found_name, found_args)), Some((expected_name, expected_args))) = (
        found.kind().as_non_simd_struct(),
        expected.kind().as_non_simd_struct(),
    ) && found_name == expected_name
    {
        let binding = |arguments: &'_ [TyArg]| {
            arguments
                .iter()
                .filter(|argument| !matches!(argument, TyArg::Origin(..)))
                .cloned()
                .collect::<Vec<_>>()
        };
        let (found_args, expected_args) = (binding(found_args), binding(expected_args));
        if found_args.len() == expected_args.len()
            && found_args
                .iter()
                .zip(&expected_args)
                .all(|(found, expected)| match (found, expected) {
                    (TyArg::Ty(found), TyArg::Ty(expected)) => types_compatible(found, expected),
                    (TyArg::Val(_), TyArg::Val(_)) => arguments_compatible(found, expected),
                    _ => false,
                })
        {
            return true;
        }
    }
    if erased_struct_agrees(found, expected) {
        return true;
    }
    // A contextual selection narrows an overload set to one member.
    if let TyKind::Overload(members) = found.kind() {
        return members
            .iter()
            .any(|member| types_compatible(member, expected));
    }
    // A struct may nominally conform to a `def(...)` callable trait; the
    // conformance is checker-verified and not yet recorded in MIR
    // declarations, so the verifier does not re-check it here.
    if found.kind().is_non_simd_struct() && matches!(expected.kind(), TyKind::Func(_)) {
        return true;
    }
    mojito_types::types::value_coerces(found, expected)
        || mojito_types::types::value_coerces(expected, found)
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
pub fn types_agree(found: &Ty, expected: &Ty) -> bool {
    let lowered = |ty: &Ty| {
        mojito_types::types::ref_pack_pointers(ty)
            .unwrap_or_else(|| mojito_types::types::storage_ty(ty))
    };
    types_compatible(found, expected) || types_compatible(&lowered(found), &lowered(expected))
}

/// The types a `value.rebind` from `input` to `result` judges.
///
/// They are a rebound `!kgen.pointer`'s elements, the storage
/// `lower-memory` lowers a place's rebind step to address, a rebound
/// `!lit.ref`'s referents, which `LowerLIT` makes the elements of the
/// `!kgen.pointer` the pin judges, so origins and their `mut=` are not
/// compared, or the value's own types.
pub fn rebound_types<'a>(input: &'a Ty, result: &'a Ty) -> (&'a Ty, &'a Ty) {
    use mojito_types::origin::RefTy;
    use mojito_types::types::TyKind;
    match (input.kind(), result.kind()) {
        (
            TyKind::KgenPointer { element: input, .. },
            TyKind::KgenPointer {
                element: result, ..
            },
        )
        | (
            TyKind::Ref(RefTy {
                referent: input, ..
            }),
            TyKind::Ref(RefTy {
                referent: result, ..
            }),
        ) => (input, result),
        _ => (input, result),
    }
}

/// Whether a `pop.load` or `pop.store` moves a value of type `found`
/// through an address of `element`, or a `kgen.struct.gep` addresses a
/// field of type `element` as `found`.
///
/// It does when the types agree as the verifier compares them
/// (`types_compatible`), or when `LowerLIT` makes them one type
/// ([`mojito_types::types::lit_lowered_type`]). A pointer whose pointee an
/// erased struct instance removed is any pointer in its address space:
/// the elaborator lays out such a field as a pointer to `None`, since the
/// layout holds the address alone, while a register keeps the pointee,
/// origin, and mutability its template spells.
pub fn accessible_as(found: &Ty, element: &Ty) -> bool {
    use mojito_types::types::lit_lowered_type;
    let erased_pointee = |field: &Ty, other: &Ty| {
        field
            .pointer_lit_ref()
            .filter(|field| matches!(field.referent.kind(), mojito_types::types::TyKind::None))
            .zip(other.pointer_lit_ref())
            .is_some_and(|(field, other)| field.address_space == other.address_space)
    };
    types_compatible(found, element)
        || lit_lowered_type(found) == lit_lowered_type(element)
        || erased_pointee(element, found)
        || erased_pointee(found, element)
}

/// Whether an atomic op's value or result of type `found` is held at an
/// address of `element`.
///
/// It is when the types agree as the verifier compares them
/// (`types_compatible`), or when `found` is the element's storage: the
/// pin's `Atomic` passes a `Scalar`'s `_mlir_value` through a pointer to
/// the `Scalar`, a one-field struct `LowerLIT` flattens to that field.
pub fn atomic_holds(found: &Ty, element: &Ty) -> bool {
    use mojito_types::types::storage_ty;
    types_compatible(found, element) || storage_ty(found) == storage_ty(element)
}

/// Whether the erased struct instance `erased` (`_REMOVED_ARG`) and
/// `concrete` are one type after `LowerLIT`.
///
/// `concrete` instantiates the same template, erasing no argument
/// `erased` keeps and keeping one it erases. The elaborator declares an
/// erased instance only where no field reads an erased argument, so it
/// lays out as every instance agreeing on its kept arguments, as the pin's
/// lowered struct is its fields' `!kgen.struct`.
pub fn erased_instance_of(erased: &Ty, concrete: &Ty) -> bool {
    use mojito_types::types::erase_origins;
    erase_origins(erased) != erase_origins(concrete)
        && mojito_types::types::erases_an_argument(erased)
        && keeps_every_argument_of(erased, concrete)
        && erased_struct_agrees(erased, concrete)
}

/// Whether two instances of one struct template agree once either side's
/// erased arguments are set aside, at any depth.
///
/// An instance whose
/// generator removed a parameter takes the struct with each argument naming
/// it erased ([`CtValue::RemovedArg`], upstream's `_REMOVED_ARG`), which the
/// elaborator declares only where no field reads an erased argument, so it
/// lays out as every instance agreeing on the kept ones. Origin arguments
/// erase from the layout, and an instance that removed every parameter
/// keeps none. A kept type argument agrees either way round: the reduced generator is keyed by the
/// elaborator's instance identity, which spells a callable without its
/// environment, so its `self` holds the struct a `thin` instance names.
pub fn erased_struct_agrees(found: &Ty, expected: &Ty) -> bool {
    // A symbolic `SIMD` pattern is judged slot-wise
    // (`symbolic_simd_compatible`).
    let (Some((found_name, found_args)), Some((expected_name, expected_args))) = (
        found.kind().as_non_simd_struct(),
        expected.kind().as_non_simd_struct(),
    ) else {
        return false;
    };
    let erased = TyArg::is_removed;
    let kept = |args: &'_ [TyArg]| -> Vec<TyArg> {
        args.iter()
            .filter(|arg| !matches!(arg, TyArg::Origin(..)))
            .cloned()
            .collect()
    };
    let (found_args, expected_args) = (kept(found_args), kept(expected_args));
    mojito_types::types::struct_template(found_name)
        == mojito_types::types::struct_template(expected_name)
        && found_args.len() == expected_args.len()
        && (mojito_types::types::erases_an_argument(found)
            || mojito_types::types::erases_an_argument(expected))
        && found_args
            .iter()
            .zip(&expected_args)
            .all(|(found, expected)| match (found, expected) {
                _ if erased(found) || erased(expected) => true,
                (TyArg::Ty(found), TyArg::Ty(expected)) => {
                    types_compatible(found, expected) || types_compatible(expected, found)
                }
                (TyArg::Val(_), TyArg::Val(_)) => found == expected,
                _ => false,
            })
}

/// Whether two instantiations of one struct hold, in the same slot, distinct
/// residual expressions over the same set of parameters.
///
/// An instance binding
/// maps both alike, so they can never become equal; residuals over different
/// binders (a caller's `n + 1` against a callee's `m + 1`) are not judged,
/// and neither is one over a type that is still a pattern (`G[k].f()`
/// against `G[2].f()`), whose binders sit inside the type.
pub fn residual_arguments_conflict(found: &Ty, expected: &Ty) -> bool {
    use mojito_types::param_expr::{ParamExpr, ParamKind};
    use mojito_types::types::TyArg;
    fn over_type_pattern(expr: &ParamExpr) -> bool {
        let mut pattern = false;
        expr.visit(&mut |node| pattern |= matches!(node.kind(), ParamKind::TypeShape(_)));
        pattern
    }
    // A symbolic `SIMD` pattern is judged slot-wise
    // (`symbolic_simd_compatible`).
    let (Some((found_name, found_args)), Some((expected_name, expected_args))) = (
        found.kind().as_non_simd_struct(),
        expected.kind().as_non_simd_struct(),
    ) else {
        return false;
    };
    found_name == expected_name
        && found_args.len() == expected_args.len()
        && found_args.iter().zip(expected_args).any(|pair| match pair {
            (TyArg::Ty(left), TyArg::Ty(right)) => residual_arguments_conflict(left, right),
            (left, right) => match (left.as_residual(), right.as_residual()) {
                _ if left.as_type_value().is_some() || right.as_type_value().is_some() => false,
                (Some(left), Some(right)) => {
                    left != right
                        && left.free_parameters() == right.free_parameters()
                        && !over_type_pattern(left)
                        && !over_type_pattern(right)
                }
                _ => false,
            },
        })
}

pub fn contains_type_param(ty: &Ty) -> bool {
    match ty.kind() {
        TyKind::Param { .. } | TyKind::Assoc { .. } | TyKind::Dependent(_) => true,
        TyKind::ComptimeList(inner)
        | TyKind::ParamList(inner)
        | TyKind::VariadicPack(inner)
        | TyKind::PopArray { element: inner, .. }
        | TyKind::KgenPointer { element: inner, .. }
        | TyKind::Ref(mojito_types::origin::RefTy {
            referent: inner, ..
        }) => contains_type_param(inner),
        pointer if let Some((inner, _)) = pointer.pointer_layout() => contains_type_param(inner),
        TyKind::Tuple(elements)
        | TyKind::RuntimePack(elements)
        | TyKind::Variant(elements)
        | TyKind::LitRefPack { elements, .. } => elements.iter().any(contains_type_param),
        kind if let Some(value) = kind
            .string_literal_value()
            .or_else(|| kind.numeric_literal_slot()) =>
        {
            value.as_residual().is_some()
        }
        struct_ty if let Some((_, arguments)) = struct_ty.as_non_simd_struct() => {
            arguments.iter().any(|argument| match argument {
                mojito_types::types::TyArg::Ty(inner) => contains_type_param(inner),
                // A symbolic value argument (`Counter[Self.length]` in an erased
                // method's signature) is an ABI slot the instance binds.
                argument @ mojito_types::types::TyArg::Val(_) => argument
                    .as_type_value()
                    .map_or_else(|| argument.as_residual().is_some(), contains_type_param),
                mojito_types::types::TyArg::Origin(..) => false,
            })
        }
        TyKind::Func(_) | TyKind::GenericFunc(_) => ty
            .callable()
            .is_some_and(|func| func.types().any(contains_type_param)),
        _ => false,
    }
}

/// The reference record of a source `ref` or a `!lit.ref`.
///
/// Upstream spells both as the one `!lit.ref` type: every rule over a
/// reference type reads this record, and whether a slot binds a reference
/// from its declaration (a MIR function's `binds_reference`), never from the
/// tag.
pub fn reference_record(ty: &Ty) -> Option<&RefTy> {
    match ty.kind() {
        mojito_types::types::TyKind::Ref(reference) => Some(reference),
        _ => None,
    }
}

/// The reference a value of type `ty` holds.
///
/// It is a reference's own record, or a `Pointer`'s `!lit.ref` at the
/// permission its `mut` argument declares, whatever its origin but the
/// static one: static storage holds no frame or slot handle.
pub fn reference_capability(ty: &Ty) -> Option<ReferenceCapability<'_>> {
    if let Some(reference) = reference_record(ty) {
        return Some(ReferenceCapability {
            target: &reference.referent,
            permission: ReferencePermission::from_mutability(&reference.mutability),
        });
    }
    let target = ty.pointer_element()?;
    let reference = ty.pointer_lit_ref()?;
    (!matches!(reference.origin.uncast(), Origin::Static)).then(|| ReferenceCapability {
        target,
        permission: ReferencePermission::from_mutability(&reference.mutability),
    })
}

/// The element types an index step off storage of type `base` may select;
/// `None` for storage no step indexes.
///
/// A nominal collection's subscript is the call of its accessor, never a
/// step. A public `Tuple` is accepted for the storage bridge a projected
/// place already is.
pub fn indexed_place_element_types(base: &Ty) -> Option<Vec<Ty>> {
    match base.kind() {
        TyKind::Tuple(elements) | TyKind::RuntimePack(elements) => Some(elements.clone()),
        TyKind::VariadicPack(element) | TyKind::ComptimeList(element) => {
            Some(vec![element.clone()])
        }
        pointer if let Some((element, _)) = pointer.pointer_layout() => Some(vec![element.clone()]),
        other => tuple_elements(other).map(|elements| elements.into_iter().cloned().collect()),
    }
}

/// The element types a read of the `intrinsic` storage of type `base` may have.
///
/// A `!lit.ref.pack` yields the references it holds. `None` when `base` is no
/// such storage. An elaborated `*args` is the tuple its call site collected,
/// and an empty one keeps no element type.
pub fn storage_element_types(intrinsic: MirIntrinsicSubscript, base: &Ty) -> Option<Vec<Ty>> {
    match (intrinsic, base.kind()) {
        (MirIntrinsicSubscript::TupleStorage, TyKind::RuntimePack(elements)) => {
            Some(elements.clone())
        }
        (MirIntrinsicSubscript::TupleStorage, _) => literal_struct_elements(base).or_else(|| {
            tuple_elements(base).map(|elements| elements.into_iter().cloned().collect())
        }),
        (MirIntrinsicSubscript::VariadicStorage, TyKind::VariadicPack(element))
        | (MirIntrinsicSubscript::ComptimeList, TyKind::ComptimeList(element)) => {
            Some(vec![element.clone()])
        }
        (
            MirIntrinsicSubscript::VariadicStorage,
            TyKind::Tuple(elements) | TyKind::RuntimePack(elements),
        ) => Some(elements.clone()),
        _ => None,
    }
}

/// Whether `ty` holds a `RuntimePack`, the type of a heterogeneous `*args`
/// in a signature alone: a body binds it as the tuple of its elements.
pub fn contains_runtime_pack(ty: &Ty) -> bool {
    match ty.kind() {
        TyKind::RuntimePack(_) => true,
        TyKind::ComptimeList(inner)
        | TyKind::PopArray { element: inner, .. }
        | TyKind::KgenPointer { element: inner, .. }
        | TyKind::Ref(RefTy {
            referent: inner, ..
        }) => contains_runtime_pack(inner),
        pointer if let Some((inner, _)) = pointer.pointer_layout() => contains_runtime_pack(inner),
        TyKind::Tuple(elements)
        | TyKind::Variant(elements)
        | TyKind::Overload(elements)
        | TyKind::LitRefPack { elements, .. } => elements.iter().any(contains_runtime_pack),
        struct_ty if let Some((_, arguments)) = struct_ty.as_non_simd_struct() => arguments
            .iter()
            .any(|argument| matches!(argument, TyArg::Ty(inner) if contains_runtime_pack(inner))),
        TyKind::Assoc { base, .. } => contains_runtime_pack(base),
        TyKind::Func(_) | TyKind::GenericFunc(_) => ty
            .callable()
            .is_some_and(|func| func.types().any(contains_runtime_pack)),
        _ => false,
    }
}

/// What LLVM translation rejects in a call of `intrinsic` returning
/// `result`, each of whose `operands` is its type and the integer a
/// constant defines it as ([`integer_constant`]).
///
/// It rejects an `immarg` index no constant defines, and an index
/// [`LlvmIntrinsic::index_error`] refuses.
///
/// [`LlvmIntrinsic::index_error`]: mojito_types::llvm_intrinsic::LlvmIntrinsic::index_error
pub fn llvm_index_finding(
    intrinsic: &Const,
    result: Option<&Ty>,
    operands: &[(Option<Ty>, Option<i128>)],
) -> Option<String> {
    let called = intrinsic.llvm_intrinsic()?;
    let (position, _) = called.index_operand()?;
    let head = format!("'{}'", called.name());
    let Some(index) = operands.get(position).and_then(|(_, constant)| *constant) else {
        return called
            .index_is_immediate()
            .then(|| format!("{head}: immarg operand has non-immediate parameter"));
    };
    let width = |ty: &Ty| {
        mojito_types::types::kgen_simd_slots(mojito_types::types::storage_ty(ty).kind())
            .and_then(|(_, width)| width.known())
            .and_then(|width| usize::try_from(width).ok())
    };
    let widths = operands
        .iter()
        .enumerate()
        .filter(|(operand, _)| *operand != position)
        .map(|(_, (ty, _))| ty.as_ref().and_then(width))
        .collect::<Option<Vec<_>>>()?;
    called
        .index_error(result.and_then(width)?, &widths, index)
        .map(|reason| format!("{head}: {reason}"))
}

/// The integer a constant of one integer lane holds.
pub fn integer_constant(k: &Const) -> Option<i128> {
    use mojito_types::ct::{CtLane, CtValue};

    match k {
        Const::Int(value) => Some(i128::from(*value)),
        Const::Value(CtValue::Simd { lanes, .. }) => match lanes.as_slice() {
            [CtLane::Int(value)] => Some(*value),
            _ => None,
        },
        Const::Value(CtValue::UInt(value)) => Some(i128::from(*value)),
        _ => None,
    }
}

/// Whether `ty` mentions a type LLVM has none for ([`has_no_llvm_type`]).
pub fn is_untranslatable(ty: &Ty) -> bool {
    mojito_types::types::mentions(ty, &|ty| has_no_llvm_type(ty.kind()))
}

/// Whether a value of `ty` can hold a reference to storage outside itself.
///
/// Its copy then carries its source's loans: a reference, a pointer, a
/// callable (its captures), a type not yet bound, or an aggregate one of
/// whose arguments names an origin or such a type.
#[must_use]
pub fn carries_references(ty: &Ty) -> bool {
    match ty.kind() {
        TyKind::Ref { .. }
        | TyKind::LitRefPack { .. }
        | TyKind::Func(_)
        | TyKind::GenericFunc(_)
        | TyKind::Overload(_)
        | TyKind::Param { .. }
        | TyKind::Assoc { .. }
        | TyKind::Dependent(_)
        | TyKind::SelfType
        | TyKind::Infer => true,
        pointer if pointer.is_pointer() => true,
        struct_ty if let Some((_, args)) = struct_ty.as_non_simd_struct() => {
            args.iter().any(|arg| match arg {
                TyArg::Ty(ty) => carries_references(ty),
                TyArg::Origin(..) => true,
                TyArg::Val(_) => false,
            })
        }
        TyKind::Tuple(items) | TyKind::RuntimePack(items) | TyKind::Variant(items) => {
            items.iter().any(carries_references)
        }
        TyKind::VariadicPack(item)
        | TyKind::ComptimeList(item)
        | TyKind::PopArray { element: item, .. } => carries_references(item),
        _ => false,
    }
}

/// Whether two compile-time arguments are one value at run time: equal, or
/// a type or a list of them (a `VariadicPack`'s element types) that agrees
/// by [`types_compatible`], so the origins it erases inside a struct's
/// argument erase inside a type-valued one too.
fn arguments_compatible(found: &TyArg, expected: &TyArg) -> bool {
    if let (Some(found), Some(expected)) =
        (found.type_list_elements(), expected.type_list_elements())
    {
        return found.len() == expected.len()
            && found
                .iter()
                .zip(&expected)
                .all(|(found, expected)| types_compatible(found, expected));
    }
    if let (Some(found), Some(expected)) = (found.spelled_value(), expected.spelled_value()) {
        return values_compatible(&found, &expected);
    }
    found == expected
}

fn values_compatible(found: &CtValue, expected: &CtValue) -> bool {
    match (found, expected) {
        (CtValue::Type(found), CtValue::Type(expected)) => types_compatible(found, expected),
        (CtValue::Tuple(found), CtValue::Tuple(expected))
        | (CtValue::List(found), CtValue::List(expected)) => {
            found.len() == expected.len()
                && found
                    .iter()
                    .zip(expected)
                    .all(|(found, expected)| values_compatible(found, expected))
        }
        (found, expected) => found == expected,
    }
}

/// Whether `actual` fits the vector or `!kgen.simd` storage `pattern` when
/// one of the pattern's slots is symbolic, read in the pattern's own form:
/// a vector's slots off a vector (a `Bool` one lane of `bool`), a
/// storage's off a storage; `None` when the pattern is neither.
fn symbolic_simd_compatible(pattern: &Ty, actual: &Ty) -> Option<bool> {
    let storage = matches!(pattern.kind(), TyKind::KgenSimd { .. });
    let slots = |ty: &Ty| {
        if storage {
            mojito_types::types::kgen_simd_slots(ty.kind())
        } else {
            ty.kind().as_simd()
        }
    };
    let (dtype, width) = slots(pattern)?;

    if !dtype.is_symbolic() && !width.is_symbolic() {
        return None;
    }
    let (actual_dtype, actual_width) = match actual.kind() {
        kind if kind.is_bool() && !storage => (
            mojito_types::types::SimdDtype::Known(mojito_ast::ast::Dtype::Bool),
            mojito_types::types::SimdWidth::Known(1),
        ),
        _ => match slots(actual) {
            Some(slots) => slots,
            None => return Some(false),
        },
    };
    Some(
        slot_fits(dtype.known(), actual_dtype.known())
            && slot_fits(width.known(), actual_width.known()),
    )
}

/// Whether a reference held at `found` mutability may stand where one at
/// `expected` is declared: a mutable one weakens to an immutable one, and a
/// symbolic binder on either side is an instance's to bind.
const fn mutability_weakens(found: &Mutability, expected: &Mutability) -> bool {
    !matches!(
        (found, expected),
        (Mutability::Immutable, Mutability::Mutable)
    )
}

/// Whether `concrete` erases (`_REMOVED_ARG`) no struct argument
/// `erased` keeps, at any depth.
fn keeps_every_argument_of(erased: &Ty, concrete: &Ty) -> bool {
    use mojito_types::types::TyArg;
    let (Some((_, erased_args)), Some((_, concrete_args))) = (
        erased.kind().as_non_simd_struct(),
        concrete.kind().as_non_simd_struct(),
    ) else {
        return true;
    };
    erased_args
        .iter()
        .zip(concrete_args)
        .all(|(erased, concrete)| match (erased, concrete) {
            _ if concrete.is_removed() => erased.is_removed(),
            (TyArg::Ty(erased), TyArg::Ty(concrete)) => keeps_every_argument_of(erased, concrete),
            _ => true,
        })
}

/// `ty` with every reference origin in its callable signature spelled alike,
/// keeping each reference's mutability.
/// The signature of `ty` when it is a generator whose declared binders are
/// all origins, with binders numbered by position.
fn origin_generator_signature(ty: &Ty) -> Option<Ty> {
    let generic = ty.as_generic_func()?;
    generic
        .binds_only_origins()
        .then(|| TyKind::Func(Box::new(generic.func.clone())).into())
}

fn signature_origins_erased(ty: &Ty) -> Ty {
    let mut erased = ty.clone();
    if erased.as_func().is_none() {
        return erased;
    }
    erased.update(|kind| {
        if let Some(FuncTy {
            ref_params,
            ref_return,
            ..
        }) = kind.as_func_mut()
        {
            for signature in ref_params
                .iter_mut()
                .flatten()
                .chain(ref_return.iter_mut().map(AsMut::as_mut))
            {
                signature.origin = mojito_types::origin::SigOrigin::Static;
            }
        }
    });
    erased
}

/// Whether two vector slots agree where both are known.
fn slot_fits<T: PartialEq>(known: Option<T>, actual: Option<T>) -> bool {
    match (known, actual) {
        (Some(known), Some(actual)) => known == actual,
        _ => true,
    }
}
