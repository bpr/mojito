//! Conformance of a compiler-known type to a built-in trait.
//!
//! A struct answers by its declaration and a type parameter by its bounds;
//! both belong to whoever holds those. What is left — the scalars, SIMD
//! values, tuples, callables — conforms by its shape alone, so the checker
//! and the elaborator ask the same predicate here.

use std::borrow::Cow;

use crate::types::TyKind;
use crate::types::{Ty, default_literal, simd_shape, trivial_predicate_name};
use mojito_ast::lang_items::LangItem;

/// Mojo's built-in traits the compiler knows by name. A program may also
/// declare a trait of one of these names; its declaration then decides.
pub const COMPILER_TRAITS: &[&str] = &[
    "AnyType",
    "Deinitable",
    "Movable",
    "Copyable",
    "ImplicitlyCopyable",
];

/// A conformance query's answer, upstream's `TriBool`: an archetype whose
/// bounds neither provide nor exclude a trait is unknown, not refuted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conformance {
    Proven,
    Refuted,
    Unknown,
}

impl Conformance {
    pub fn is_proven(self) -> bool {
        self == Self::Proven
    }

    /// Both hold: a refutation decides, then an unknown.
    #[must_use]
    pub const fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Refuted, _) | (_, Self::Refuted) => Self::Refuted,
            (Self::Proven, Self::Proven) => Self::Proven,
            _ => Self::Unknown,
        }
    }

    /// Either holds: a proof decides, then an unknown.
    #[must_use]
    pub const fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Proven, _) | (_, Self::Proven) => Self::Proven,
            (Self::Refuted, Self::Refuted) => Self::Refuted,
            _ => Self::Unknown,
        }
    }
}

impl From<bool> for Conformance {
    fn from(holds: bool) -> Self {
        if holds { Self::Proven } else { Self::Refuted }
    }
}

/// The traits a struct's declaration answers beside its declared list.
///
/// The lifecycle traits, which its methods and fields decide as well, and
/// the `IsTrivially*` spelling of each trivial facet.
pub const LIFECYCLE_TRAITS: [&str; 7] = [
    "Copyable",
    "ImplicitlyCopyable",
    "Movable",
    "Deinitable",
    "IsTriviallyCopyable",
    "IsTriviallyMovable",
    "IsTriviallyDeinitable",
];

/// How a struct's conformance to a trait is decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StructTraitRule {
    /// By the struct's synthesized lifecycle answer.
    Lifecycle,
    /// By its declared conformances: a declared trait that is the trait or
    /// refines it, under that declaration's condition.
    Declared,
    /// Always: `AnyType`, which every type conforms to.
    Always,
}

/// The rule deciding whether a struct conforms to `trait_name`, which the
/// program declares when `declared_by_program`.
pub fn struct_trait_rule(trait_name: &str, declared_by_program: bool) -> StructTraitRule {
    if trivial_predicate_name(trait_name).is_some() {
        return StructTraitRule::Lifecycle;
    }
    if declared_by_program || !COMPILER_TRAITS.contains(&trait_name) {
        return StructTraitRule::Declared;
    }
    match trait_name {
        "AnyType" => StructTraitRule::Always,
        "Copyable" | "ImplicitlyCopyable" | "Movable" | "Deinitable" => StructTraitRule::Lifecycle,
        _ => StructTraitRule::Declared,
    }
}

/// The parents upstream's `std.traits` declares for the compiler-known
/// lifecycle trait `name`, which no declaration answers here:
/// `Copyable(Movable)` and `ImplicitlyCopyable(Copyable)`.
pub fn compiler_trait_parents(name: &str) -> &'static [&'static str] {
    match name {
        "Copyable" => &["Movable"],
        "ImplicitlyCopyable" => &["Copyable"],
        _ => &[],
    }
}

/// Whether the trait `candidate` refines `required`, directly or through
/// its parents.
///
/// `parents` answers a declared trait's parents and
/// [`compiler_trait_parents`] a compiler-known one's. A refinement cycle
/// proves nothing.
pub fn refines<'a>(
    parents: &dyn Fn(&str) -> Option<Cow<'a, [String]>>,
    candidate: &str,
    required: &str,
) -> bool {
    fn walk<'a>(
        parents: &dyn Fn(&str) -> Option<Cow<'a, [String]>>,
        candidate: &str,
        required: &str,
        visiting: &mut std::collections::HashSet<String>,
    ) -> bool {
        if !visiting.insert(candidate.to_string()) {
            return false;
        }
        let mut reaches =
            |parent: &str| parent == required || walk(parents, parent, required, visiting);
        match parents(candidate) {
            Some(declared) => declared.iter().any(|parent| reaches(parent)),
            None => compiler_trait_parents(candidate)
                .iter()
                .any(|parent| reaches(parent)),
        }
    }
    walk(
        parents,
        candidate,
        required,
        &mut std::collections::HashSet::new(),
    )
}

/// Whether a closed `conforms_to(ty, Tr)` is `False` for every trait.
///
/// The pin answers so for an MLIR type (`!kgen.none`, `!kgen.string`,
/// `!kgen.deferred`, `index`, `i1`, `!kgen.simd`, `!kgen.pointer`, `!lit.ref`), not even
/// `AnyType`. A trait-bounded binder still binds one, and `conforms_to` over
/// that binder answers by the type's shape, as at the pin.
pub fn reflects_no_conformance(ty: &Ty) -> bool {
    matches!(
        ty.kind(),
        TyKind::None
            | TyKind::KgenString
            | TyKind::PopIntLiteral
            | TyKind::PopFloatLiteral
            | TyKind::KgenDeferred
            | TyKind::KgenTarget
            | TyKind::Index
            | TyKind::I1
            | TyKind::Ui8
            | TyKind::KgenDtype
            | TyKind::KgenSimd { .. }
            | TyKind::KgenAddressSimd { .. }
            | TyKind::KgenPointer { .. }
            | TyKind::Ref { .. }
            | TyKind::LitRefPack { .. }
    )
}

/// Whether the shape of `ty` alone decides its conformance to the built-in
/// trait `trait_name`, and how.
///
/// `None` for a type whose answer is a declaration's: a struct, a type
/// parameter, an associated or dependent type. `element` answers for a
/// component of an aggregate, which may be such a type.
pub fn leaf_conformance(
    ty: &Ty,
    trait_name: &str,
    element: &mut dyn FnMut(&Ty, &str) -> Conformance,
) -> Option<Conformance> {
    if ty.kind().is_non_pointer_struct()
        || matches!(
            ty.kind(),
            TyKind::Param { .. }
                | TyKind::Assoc { .. }
                | TyKind::Dependent(_)
                | TyKind::SelfType
                | TyKind::Infer
        )
    {
        return None;
    }
    Some(match trait_name {
        "Copyable" | "ImplicitlyCopyable" | "Movable" | "Deinitable" => match ty.kind() {
            TyKind::ComptimeList(item) => element(item, trait_name),
            // An MLIR array is bit-copied and never destroys its elements,
            // so it holds every lifecycle trait whatever its element, as at
            // the pin.
            TyKind::PopArray { .. } => Conformance::Proven,
            TyKind::Tuple(items) | TyKind::RuntimePack(items) | TyKind::Variant(items) => {
                every(items, trait_name, element)
            }
            _ => Conformance::Proven,
        },
        // `AnyType`, and the layout markers that stay shallow.
        _ => Conformance::Proven,
    })
}

/// [`leaf_conformance`] where only a proof counts.
pub fn leaf_conforms(
    ty: &Ty,
    trait_name: &str,
    element: &mut dyn FnMut(&Ty, &str) -> bool,
) -> Option<bool> {
    leaf_conformance(ty, trait_name, &mut |item, trait_name| {
        element(item, trait_name).into()
    })
    .map(Conformance::is_proven)
}

/// How the compiler-modeled type `ty` conforms to the library trait
/// `trait_name`, as the upstream struct it stands in for declares.
///
/// Upstream's `Tuple`, `VariadicPack`, and `TypeList` each list `Sized`,
/// and `DType` lists `Equatable`.
///
/// `StringLiteral` lists `Boolable`; none lists `Identifiable`. A
/// `Pointer`'s `Intable` and `Writable` are its declaration's in
/// `std.memory.pointer`, which the checker and the elaborator read instead. A numeric literal answers every trait as its declared
/// `IntLiteral` or `FloatLiteral` struct lists it, which the checker and
/// the elaborator read instead. `SIMD`'s `Boolable`, `Comparable`, `Equatable`,
/// `Intable`, `Indexer`, and `Sized` are its declaration's in `std.simd`,
/// and `Bool`'s `Boolable`, `Comparable`, `Defaultable`, `Equatable`,
/// `Floatable`, `Hashable`, and `Intable` its declaration's in
/// `std.builtin.bool`, which the checker and the elaborator read instead.
///
/// `SIMD` lists every `std.math` operation trait; its `Absable`,
/// `Ceilable`, `Floorable`, `Roundable`, and `Truncable` are its
/// declaration's, as are its `DivModable` and `CeilDivable`.
///
/// `StringLiteral` and `DType` list `Hashable`; none lists `Hasher`.
///
/// `SIMD` and the literals list `Defaultable`, and `SIMD`, `Bool`, the
/// numeric literals, and `DType` `TrivialRegisterPassable`, which refines `RegisterPassable`; `Tuple`
/// lists `Defaultable` and `RegisterPassable` where every element
/// conforms, which `element` answers. The tuple storage of an MLIR
/// literal struct (`!kgen.struct<:param_list<type> L>`) is
/// `TrivialRegisterPassable` where every item is, and a tabulated list's
/// item (`variadic_ptr_map` of a pack) is as its element is: the pin's
/// `!kgen.struct` of pointers is. A thin function is
/// `TrivialRegisterPassable`, and a closure's storage `RegisterPassable`
/// or `TrivialRegisterPassable` where each of its captures is.
///
/// Every modeled leaf but a callable, an MLIR type (`None` among them),
/// or a `Pointer` lists `Writable`; `Tuple` and
/// `Variant` list it where every element conforms, which `element` answers.
///
/// A struct (`NoneType` among them) or a type parameter answers by its own
/// declaration or bounds instead.
pub fn modeled_conformance(
    ty: &Ty,
    trait_name: &str,
    element: &mut dyn FnMut(&Ty, &str) -> Conformance,
) -> Conformance {
    let declares = match LangItem::of_linked(trait_name) {
        Some(LangItem::Boolable) => ty.is_string_literal(),
        Some(LangItem::Writable) => match ty.kind() {
            TyKind::Tuple(items) | TyKind::RuntimePack(items) | TyKind::Variant(items) => {
                return every(items, trait_name, element);
            }
            kind if kind.is_pointer() => false,
            TyKind::Func(_)
            | TyKind::GenericFunc(_)
            | TyKind::Overload(_)
            | TyKind::None
            | TyKind::Index
            | TyKind::I1
            | TyKind::Ui8
            | TyKind::KgenDtype
            | TyKind::KgenString
            | TyKind::KgenSimd { .. }
            | TyKind::KgenAddressSimd { .. }
            | TyKind::KgenPointer { .. }
            | TyKind::Ref { .. }
            | TyKind::LitRefPack { .. }
            | TyKind::Generator(_)
            | TyKind::AnyStruct(_)
            | TyKind::AnyTrait(_)
            | TyKind::Trait(_)
            | TyKind::TypeType => false,
            _ => true,
        },
        Some(LangItem::Defaultable) => match ty.kind() {
            TyKind::Tuple(items) | TyKind::RuntimePack(items) => {
                return every(items, trait_name, element);
            }
            _ => is_numeric_like(ty) || ty.is_string_literal(),
        },
        Some(LangItem::TrivialRegisterPassable) => match ty.kind() {
            TyKind::Tuple(items) => return every(items, trait_name, element),
            _ => modeled_trivial_register_passable(ty),
        },
        Some(LangItem::RegisterPassable) => match ty.kind() {
            TyKind::Tuple(items) | TyKind::RuntimePack(items) => {
                return every(items, trait_name, element);
            }
            _ => modeled_trivial_register_passable(ty),
        },
        Some(LangItem::Sized) => matches!(
            ty.kind(),
            TyKind::Tuple(_)
                | TyKind::RuntimePack(_)
                | TyKind::VariadicPack(_)
                | TyKind::ComptimeList(_)
        ),
        _ => false,
    };
    declares.into()
}

/// [`modeled_conformance`] where only a proof counts.
pub fn modeled_declares(
    ty: &Ty,
    trait_name: &str,
    element: &mut dyn FnMut(&Ty, &str) -> bool,
) -> bool {
    modeled_conformance(ty, trait_name, &mut |item, trait_name| {
        element(item, trait_name).into()
    })
    .is_proven()
}

/// Whether `ty` is a non-numeric scalar value type — what `==`/`!=` compare once
/// the numeric cases are out of the way.
pub fn is_scalar(ty: &Ty) -> bool {
    ty.is_bool() || ty.is_string_literal()
}

/// Whether `ty` is a numeric type (concrete or literal).
pub fn is_numeric(ty: &Ty) -> bool {
    ty.is_numeric_literal() || crate::types::has_host_scalar_value(ty.kind())
}

pub fn is_numeric_like(ty: &Ty) -> bool {
    is_numeric(&default_literal(ty))
}

/// Whether `ty` is a SIMD value — a native scalar (a width-1 vector) or a
/// `SIMD[dtype, width]` — the types the hidden `$SIMD` bound admits.
pub fn simd_valued_ty(ty: &Ty) -> bool {
    ty.kind().is_simd() || simd_shape(ty).is_some()
}

/// Whether `ty` is a thin function's type, generic or not: a bare function
/// pointer, which upstream passes in a register and copies bitwise.
pub fn thin_callable(ty: &Ty) -> bool {
    ty.kind()
        .callable()
        .is_some_and(|func| matches!(func.environment, crate::origin::CallableEnvironment::Thin))
}

/// Whether the compiler-modeled `ty` stands in for an upstream struct
/// declaring `TrivialRegisterPassable`, or is a type upstream gives that
/// conformance: a `SIMD` value, `Bool`, a numeric literal, a `Pointer`, a
/// thin function, or an MLIR register type (`None`, `!kgen.string`,
/// `!kgen.deferred`, and a raw `KGENParamList` among them, which the pin
/// counts so as a pack's elements: `Tuple[__mlir_type.`!kgen.string`]` is
/// `RegisterPassable`, and `rebind` takes a pack's `values`).
fn modeled_trivial_register_passable(ty: &Ty) -> bool {
    is_numeric_like(ty)
        || simd_valued_ty(ty)
        || thin_callable(ty)
        || ty.is_bool()
        || ty.is_pointer()
        || matches!(
            ty.kind(),
            TyKind::None
                | TyKind::KgenString
                | TyKind::KgenDeferred
                | TyKind::KgenTarget
                | TyKind::Index
                | TyKind::I1
                | TyKind::Ui8
                | TyKind::KgenDtype
                | TyKind::KgenSimd { .. }
                | TyKind::KgenAddressSimd { .. }
                | TyKind::KgenPointer { .. }
                | TyKind::Ref { .. }
                | TyKind::LitRefPack { .. }
                | TyKind::ParamList(_)
        )
}

/// Whether every one of `items` conforms to `trait_name`, as `element`
/// answers each.
fn every(
    items: &[Ty],
    trait_name: &str,
    element: &mut dyn FnMut(&Ty, &str) -> Conformance,
) -> Conformance {
    items
        .iter()
        .try_fold(Conformance::Proven, |all, item| {
            match all.and(element(item, trait_name)) {
                Conformance::Refuted => None,
                all => Some(all),
            }
        })
        .unwrap_or(Conformance::Refuted)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A raw `KGENParamList` is a register type the pin passes to a
    /// `TrivialRegisterPassable` binder (`rebind[…](Ts.values)`), and so
    /// a `RegisterPassable` one, whatever its elements.
    #[test]
    fn a_raw_parameter_list_is_trivially_register_passable() {
        let list: Ty = TyKind::ParamList(TyKind::KgenString.into()).into();
        for item in [
            LangItem::TrivialRegisterPassable,
            LangItem::RegisterPassable,
        ] {
            assert!(modeled_declares(&list, item.linked(), &mut |_, _| false));
        }
    }

    /// The tuple storage of an MLIR literal struct is
    /// `TrivialRegisterPassable` where every item is, as the pin's
    /// `!kgen.struct` of pointers is, and not where an item is not.
    #[test]
    fn a_literal_struct_is_trivially_register_passable_by_its_items() {
        let trp = LangItem::TrivialRegisterPassable.linked();
        let items = &mut |item: &Ty, trait_name: &str| {
            modeled_declares(item, trait_name, &mut |_, _| false)
        };
        let registers: Ty =
            TyKind::Tuple(vec![TyKind::Index.into(), TyKind::KgenString.into()]).into();
        assert!(modeled_declares(&registers, trp, items));
        let with_type: Ty =
            TyKind::Tuple(vec![TyKind::Index.into(), TyKind::TypeType.into()]).into();
        assert!(!modeled_declares(&with_type, trp, items));
    }
}
