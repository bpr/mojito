//! Conformance to a built-in trait.
//!
//! The traits the compiler knows by name, how each refines another, and which
//! of a struct's answers its declaration gives. How a type conforms by its
//! shape alone is `mojito_dialect::conformance`'s.

use std::borrow::Cow;

use crate::types::TyKind;
use crate::types::{Ty, trivial_predicate_name};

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

    /// Whether it conforms; `None` where that is unknown.
    #[must_use]
    pub const fn known(self) -> Option<bool> {
        match self {
            Self::Proven => Some(true),
            Self::Refuted => Some(false),
            Self::Unknown => None,
        }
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
/// `mojito_dialect::conformance` holds the rule over a handle, and a change to
/// one goes in both.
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

/// Whether `ty` is a non-numeric scalar value type — what `==`/`!=` compare once
/// the numeric cases are out of the way.
pub fn is_scalar(ty: &Ty) -> bool {
    ty.is_bool() || ty.is_string_literal()
}

/// Whether `ty` is a numeric type (concrete or literal).
pub fn is_numeric(ty: &Ty) -> bool {
    ty.is_numeric_literal() || crate::types::has_host_scalar_value(ty.kind())
}
