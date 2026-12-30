//! Conformance to a built-in trait: the traits the compiler knows by name, how
//! each refines another, which of a struct's answers its declaration gives,
//! and how a compiler-known type conforms.
//!
//! A struct answers by its declaration and a type parameter by its bounds,
//! which whoever holds those reads. What is left (scalars, vectors, literal
//! structs, functions) conforms by its shape alone.
//!
//! The check asks these through `mojito_checked::ast_type`, and the elaborator
//! asks them of an instance's types.

use std::borrow::Cow;

use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::r#type::TypeHandle;

use mojito_ast::lang_items::LangItem;

use crate::kgen::param::domain::{
    declared_struct, is_host_scalar, is_numeric_literal, is_struct, vector,
};
use crate::kgen::types::{
    DTypeType, DeferredType, FuncType, GeneratorType, NoneType, ParamListType, ParamType,
    PointerType, SimdType, StringType, TargetType, TypeType, VariantType,
};
use crate::kgen::utils::{function, positional_elements};
use crate::lit::signature::PayloadEnvironment;
use crate::lit::type_decl_info::{is_machine_scalar, is_string_literal};
use crate::lit::types::{MetaType, RefPackType, RefType, TraitType};
use crate::mojito::{ComptimeListType, InferType, RuntimePackType, VariadicPackType};
use crate::pop::memory::holds_reference;
use crate::pop::types::{FloatLiteralType, IntLiteralType};
use crate::types::{dyn_cast, isa};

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

/// The bound of a type binder whose type is upstream's `!kgen.type`
/// ([`TypeType`](crate::kgen::types::TypeType)), the name the pin prints for it: every type
/// satisfies it, and it implies no trait, not even `AnyType`.
pub const TYPE_OF_ALL_TYPES: &str = "__TypeOfAllTypes";

/// The lifecycle facet queried by the
/// `IsTrivially{Movable,Copyable,Deinitable}[T]` comptime predicates.
///
/// The type conforms to `TrivialRegisterPassable`, or the base capability
/// holds and the corresponding lifecycle operation is compiler-generated with
/// recursively trivial fields (a bitwise move/copy or a no-op destructor).
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum TrivialLifecycle {
    Movable,
    Copyable,
    Deinitable,
}

/// Recognize an `IsTrivially*` comptime-predicate name.
///
/// These are Bool-valued predicates, not traits: they are valid in `where`
/// clauses, conformance conditions, and `comptime if`, but not as
/// type-parameter bounds.
pub fn trivial_predicate_name(name: &str) -> Option<TrivialLifecycle> {
    match name {
        "IsTriviallyMovable" => Some(TrivialLifecycle::Movable),
        "IsTriviallyCopyable" => Some(TrivialLifecycle::Copyable),
        "IsTriviallyDeinitable" => Some(TrivialLifecycle::Deinitable),
        _ => None,
    }
}

/// The predicate spelling of a [`TrivialLifecycle`] facet.
///
/// The inverse of [`trivial_predicate_name`], used to record a `where
/// IsTrivially*[T]` fact as a body-side assumption and to look it up during
/// capability queries.
pub const fn trivial_predicate_spelling(kind: TrivialLifecycle) -> &'static str {
    match kind {
        TrivialLifecycle::Movable => "IsTriviallyMovable",
        TrivialLifecycle::Copyable => "IsTriviallyCopyable",
        TrivialLifecycle::Deinitable => "IsTriviallyDeinitable",
    }
}

/// The `comptime` member through which a struct decides a
/// [`TrivialLifecycle`] facet itself.
///
/// These are upstream's `__unsafe_is_trivially_deinitable`,
/// `__unsafe_is_trivially_copyable`, and `__unsafe_is_trivially_movable`
/// witnesses: a struct that declares one is trivial for the facet exactly
/// where its value is `True` at the instance's arguments (`comptime
/// __unsafe_is_trivially_deinitable: Bool = not Self.is_owned`), whatever its
/// lifecycle members and fields. A member spelled with a name upstream
/// retired (`__del__is_trivial`) is an ordinary member, as at the pin.
pub const fn trivial_hook_name(kind: TrivialLifecycle) -> &'static str {
    match kind {
        TrivialLifecycle::Movable => "__unsafe_is_trivially_movable",
        TrivialLifecycle::Copyable => "__unsafe_is_trivially_copyable",
        TrivialLifecycle::Deinitable => "__unsafe_is_trivially_deinitable",
    }
}

/// A trait composition read without the trait table: each trait once, in
/// the order spelled.
///
/// Canonicalizing it needs that table, both to drop a trait another one
/// implies and to order the rest by fully qualified symbol, as upstream's
/// `sortAndDeduplicateTraitSymbols` does, so the checker's
/// `canonical_trait_set` owns the canonical set.
pub fn trait_set<I: IntoIterator<Item = String>>(names: I) -> Vec<String> {
    let mut traits: Vec<String> = Vec::new();
    for name in names {
        if !traits.contains(&name) {
            traits.push(name);
        }
    }
    traits
}

/// What answers for a component of an aggregate: whether it conforms to the
/// named trait, unknown where only an instance decides.
pub type ElementAnswer<'a> = dyn FnMut(TypeHandle, &str) -> Conformance + 'a;

/// Whether the shape of `ty` alone decides its conformance to the built-in
/// trait `trait_name`, and how.
///
/// `None` for a type whose answer is a declaration's: a struct, a type
/// parameter, or an associated or dependent type.
pub fn leaf_conforms(
    ctx: &Context,
    ty: TypeHandle,
    trait_name: &str,
    element: &mut ElementAnswer<'_>,
) -> Option<Conformance> {
    let declared = declared_struct(ctx, ty).is_some() && !holds_reference(ctx, ty);
    if declared || isa::<ParamType>(ctx, ty) || isa::<InferType>(ctx, ty) {
        return None;
    }
    Some(match trait_name {
        // An MLIR array is bit-copied and never destroys its elements, so it
        // holds every lifecycle trait whatever its element.
        "Copyable" | "ImplicitlyCopyable" | "Movable" | "Deinitable" => {
            if let Some(item) = dyn_cast::<ComptimeListType>(ctx, ty).map(|list| list.0) {
                element(item, trait_name)
            } else {
                every(positional_elements(ctx, ty), trait_name, element)
                    .unwrap_or(Conformance::Proven)
            }
        }
        // `AnyType`, and the layout markers that stay shallow.
        _ => Conformance::Proven,
    })
}

/// Whether the compiler-modeled type `ty` conforms to the library trait
/// `trait_name`, as the upstream struct it stands in for declares.
///
/// A tuple's storage, a pack, and a variant declare what `element` answers of
/// each of their elements. The trait of a struct with a declaration, as
/// `SIMD`, `Bool`, and a numeric literal have, is that declaration's to list,
/// which the caller reads first.
pub fn modeled_declares(
    ctx: &Context,
    ty: TypeHandle,
    trait_name: &str,
    element: &mut ElementAnswer<'_>,
) -> Conformance {
    let elements = || positional_elements(ctx, ty);
    let is_variant = isa::<VariantType>(ctx, ty);
    let declares = match LangItem::of_linked(trait_name) {
        Some(LangItem::Boolable) => is_string_literal(ctx, ty),
        Some(LangItem::Writable) => {
            if let Some(held) = every(elements(), trait_name, element) {
                return held;
            }
            is_writable_leaf(ctx, ty)
        }
        Some(LangItem::Defaultable) => {
            let storage = elements().filter(|_| !is_variant);
            if let Some(held) = every(storage, trait_name, element) {
                return held;
            }
            is_numeric(ctx, ty) || is_string_literal(ctx, ty)
        }
        Some(LangItem::TrivialRegisterPassable) => {
            let storage = elements().filter(|_| !is_variant && !isa::<RuntimePackType>(ctx, ty));
            if let Some(held) = every(storage, trait_name, element) {
                return held;
            }
            is_trivially_register_passable(ctx, ty)
        }
        Some(LangItem::RegisterPassable) => {
            let storage = elements().filter(|_| !is_variant);
            if let Some(held) = every(storage, trait_name, element) {
                return held;
            }
            is_trivially_register_passable(ctx, ty)
        }
        Some(LangItem::Sized) => {
            elements().is_some() && !is_variant
                || isa::<VariadicPackType>(ctx, ty)
                || isa::<ComptimeListType>(ctx, ty)
        }
        _ => false,
    };
    declares.into()
}

/// Whether a closed `conforms_to(ty, Tr)` is `False` for every trait: `ty` is a
/// raw MLIR type, as `!kgen.none` or `index` is.
///
/// A trait-bounded binder still binds one, and `conforms_to` over that binder
/// answers by the type's shape.
pub fn reflects_no_conformance(ctx: &Context, ty: TypeHandle) -> bool {
    is_register_value(ctx, ty)
        || isa::<StringType>(ctx, ty)
        || isa::<IntLiteralType>(ctx, ty)
        || isa::<FloatLiteralType>(ctx, ty)
        || isa::<DeferredType>(ctx, ty)
        || isa::<TargetType>(ctx, ty)
}

/// Whether every one of `items` conforms to `trait_name`, as `element` answers
/// each; `None` for a type of no elements.
fn every(
    items: Option<Vec<TypeHandle>>,
    trait_name: &str,
    element: &mut ElementAnswer<'_>,
) -> Option<Conformance> {
    let answer = items?
        .into_iter()
        .try_fold(Conformance::Proven, |all, item| {
            match all.and(element(item, trait_name)) {
                Conformance::Refuted => None,
                all => Some(all),
            }
        })
        .unwrap_or(Conformance::Refuted);
    Some(answer)
}

/// Whether `ty`, which has no elements, is `Writable`: a value of an upstream
/// struct, and no pointer, function, type, or raw MLIR value.
fn is_writable_leaf(ctx: &Context, ty: TypeHandle) -> bool {
    !(holds_reference(ctx, ty)
        || isa::<FuncType>(ctx, ty)
        || isa::<GeneratorType>(ctx, ty)
        || isa::<StringType>(ctx, ty)
        || isa::<MetaType>(ctx, ty)
        || isa::<TraitType>(ctx, ty)
        || isa::<TypeType>(ctx, ty)
        || is_register_value(ctx, ty))
}

/// Whether `ty`, which has no elements, is a type upstream gives
/// `TrivialRegisterPassable`: a vector, a `Bool`, a numeric literal, an
/// address, a thin function, or a raw MLIR value.
fn is_trivially_register_passable(ctx: &Context, ty: TypeHandle) -> bool {
    is_numeric(ctx, ty)
        || vector(ctx, ty).is_some()
        || function(ctx, ty)
            .is_some_and(|func| func.metadata.origins.environment == PayloadEnvironment::Thin)
        || is_struct(ctx, ty, LangItem::Bool)
        || holds_reference(ctx, ty)
        || isa::<StringType>(ctx, ty)
        || isa::<DeferredType>(ctx, ty)
        || isa::<TargetType>(ctx, ty)
        || isa::<ParamListType>(ctx, ty)
        || is_register_value(ctx, ty)
}

/// Whether `ty` is a numeric literal's type or one a host scalar holds.
fn is_numeric(ctx: &Context, ty: TypeHandle) -> bool {
    is_numeric_literal(ctx, ty) || vector(ctx, ty).is_some() && is_host_scalar(ctx, ty)
}

/// Whether `ty` is a raw MLIR value upstream holds in a register.
fn is_register_value(ctx: &Context, ty: TypeHandle) -> bool {
    isa::<NoneType>(ctx, ty)
        || is_machine_scalar(ctx, ty)
        || isa::<DTypeType>(ctx, ty)
        || isa::<SimdType>(ctx, ty)
        || isa::<PointerType>(ctx, ty)
        || isa::<RefType>(ctx, ty)
        || isa::<RefPackType>(ctx, ty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conformance::COMPILER_TRAITS;
    use mojito_ast::ast::Dtype;
    use pliron::printable::Printable;

    use crate::kgen::types::{
        DTypeType, DeferredType, NoneType, ParamListType, ParamType, ParamTypeBody, StringType,
        TargetType, TypeType, VariantType,
    };
    use crate::mojito::{ComptimeListType, IndexType, InferType, RuntimePackType};
    use crate::named_types;
    use crate::pop::types::{FloatLiteralType, IntLiteralType};
    use crate::samples::{literal, storage};

    const ANSWERS: [Conformance; 3] = [
        Conformance::Proven,
        Conformance::Refuted,
        Conformance::Unknown,
    ];

    fn context() -> Context {
        let mut ctx = Context::new();
        crate::register(&mut ctx).expect("registers");
        ctx
    }

    fn text(ctx: &Context) -> TypeHandle {
        named_types::string_literal_of(ctx, "a".to_string())
    }

    fn own_type(ctx: &Context) -> TypeHandle {
        ParamType::get(ctx, ParamTypeBody::SelfType).into()
    }

    /// `!kgen.param_list` of `!kgen.string`.
    fn raw_list(ctx: &Context) -> TypeHandle {
        ParamListType::get(ctx, StringType::get(ctx).into()).into()
    }

    /// A tuple's storage, a runtime pack, and a variant, each of one element.
    fn aggregates(ctx: &Context) -> [TypeHandle; 3] {
        let items = || vec![named_types::int(ctx)];
        [
            literal(ctx, items()),
            RuntimePackType::get(ctx, items()).into(),
            VariantType::get(ctx, items()).into(),
        ]
    }

    /// Whether `ty`, which has no elements, declares `item`.
    fn declares(ctx: &Context, ty: TypeHandle, item: LangItem) -> bool {
        let mut element = |_: TypeHandle, _: &str| unreachable!("a leaf has no element");
        modeled_declares(ctx, ty, item.linked(), &mut element).is_proven()
    }

    #[test]
    fn a_declaration_answers_for_a_struct_and_a_parameter() {
        let ctx = context();
        for ty in [
            named_types::none_type(&ctx),
            text(&ctx),
            own_type(&ctx),
            InferType::get(&ctx).into(),
        ] {
            for name in COMPILER_TRAITS {
                let answer = leaf_conforms(&ctx, ty, name, &mut |_, _| Conformance::Proven);
                assert_eq!(answer, None, "`{}` is `{name}`", ty.disp(&ctx));
            }
        }
    }

    /// An aggregate holds a lifecycle trait as its elements do, and every type
    /// is an `AnyType`.
    #[test]
    fn a_leaf_holds_each_lifecycle_trait_and_an_aggregate_its_elements() {
        let ctx = context();
        for name in COMPILER_TRAITS {
            for answer in ANSWERS {
                let conforms = |ty| leaf_conforms(&ctx, ty, name, &mut |_, _| answer);
                for leaf in [
                    NoneType::get(&ctx).into(),
                    IndexType::get(&ctx).into(),
                    StringType::get(&ctx).into(),
                ] {
                    assert_eq!(conforms(leaf), Some(Conformance::Proven));
                }
                let list = ComptimeListType::get(&ctx, named_types::int(&ctx)).into();
                let shallow = *name == "AnyType";
                let expected = if shallow { Conformance::Proven } else { answer };
                for ty in aggregates(&ctx).into_iter().chain([list]) {
                    assert_eq!(
                        conforms(ty),
                        Some(expected),
                        "`{}` is `{name}`",
                        ty.disp(&ctx)
                    );
                }
            }
        }
    }

    /// Which aggregates declare a library trait where their elements do: a
    /// variant is `Writable` alone, and a runtime pack is never trivial.
    #[test]
    fn an_aggregate_declares_a_library_trait_as_its_elements_do() {
        let ctx = context();
        let cases = [
            (LangItem::Writable, [true, true, true]),
            (LangItem::Defaultable, [true, true, false]),
            (LangItem::RegisterPassable, [true, true, false]),
            (LangItem::TrivialRegisterPassable, [true, false, false]),
        ];
        for (item, by_element) in cases {
            for (ty, by_element) in aggregates(&ctx).into_iter().zip(by_element) {
                for answer in ANSWERS {
                    let found = modeled_declares(&ctx, ty, item.linked(), &mut |_, _| answer);
                    let expected = if by_element {
                        answer
                    } else {
                        Conformance::Refuted
                    };
                    assert_eq!(found, expected, "`{}` is `{item:?}`", ty.disp(&ctx));
                }
            }
        }
    }

    #[test]
    fn a_leaf_declares_what_the_struct_it_stands_for_lists() {
        let ctx = context();
        let text = text(&ctx);
        assert!(declares(&ctx, text, LangItem::Boolable));
        assert!(declares(&ctx, text, LangItem::Writable));
        assert!(declares(&ctx, text, LangItem::Defaultable));
        assert!(!declares(&ctx, text, LangItem::RegisterPassable));
        let [storage, pack, variant] = aggregates(&ctx);
        assert!(declares(&ctx, storage, LangItem::Sized));
        assert!(declares(&ctx, pack, LangItem::Sized));
        assert!(!declares(&ctx, variant, LangItem::Sized));
        let number = named_types::int(&ctx);
        assert!(!declares(&ctx, number, LangItem::Boolable));
        assert!(declares(&ctx, number, LangItem::TrivialRegisterPassable));
    }

    /// A raw MLIR value, a parameter list among them, passes in a register and
    /// is not `Writable`. A type is neither.
    #[test]
    fn a_raw_value_is_trivially_register_passable() {
        let ctx = context();
        for ty in [
            NoneType::get(&ctx).into(),
            IndexType::get(&ctx).into(),
            StringType::get(&ctx).into(),
            DTypeType::get(&ctx).into(),
            DeferredType::get(&ctx).into(),
        ] {
            assert!(reflects_no_conformance(&ctx, ty));
            assert!(declares(&ctx, ty, LangItem::RegisterPassable));
            assert!(declares(&ctx, ty, LangItem::TrivialRegisterPassable));
        }
        let list = raw_list(&ctx);
        assert!(declares(&ctx, list, LangItem::RegisterPassable));
        assert!(declares(&ctx, list, LangItem::TrivialRegisterPassable));
        let ty = TypeType::get(&ctx).into();
        assert!(!declares(&ctx, ty, LangItem::TrivialRegisterPassable));
        assert!(!declares(&ctx, ty, LangItem::Writable));
        assert!(!declares(
            &ctx,
            IndexType::get(&ctx).into(),
            LangItem::Writable
        ));
    }

    /// A closed raw MLIR type conforms to nothing where a condition asks, and a
    /// struct, a type parameter, or a raw list is no such type.
    #[test]
    fn a_raw_type_reflects_no_conformance() {
        let ctx = context();
        for ty in [
            IntLiteralType::get(&ctx).into(),
            FloatLiteralType::get(&ctx).into(),
            TargetType::get(&ctx).into(),
            named_types::i1(&ctx),
            named_types::ui8(&ctx),
            storage(&ctx, Dtype::Int, 4),
        ] {
            assert!(reflects_no_conformance(&ctx, ty), "{}", ty.disp(&ctx));
        }
        for ty in [
            named_types::int(&ctx),
            named_types::bool(&ctx),
            named_types::none_type(&ctx),
            own_type(&ctx),
            raw_list(&ctx),
            literal(&ctx, vec![named_types::int(&ctx)]),
        ] {
            assert!(!reflects_no_conformance(&ctx, ty), "{}", ty.disp(&ctx));
        }
    }
}
