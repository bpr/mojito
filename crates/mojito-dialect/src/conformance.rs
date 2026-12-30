//! Conformance of a compiler-known type to a built-in trait.
//!
//! A struct answers by its declaration and a type parameter by its bounds,
//! which whoever holds those reads. What is left (scalars, vectors, literal
//! structs, functions) conforms by its shape alone.
//!
//! The check asks these through `mojito_checked::ast_type`, and the elaborator
//! asks them of an instance's types.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::lang_items::LangItem;
use mojito_types::conformance::Conformance;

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
    use mojito_ast::ast::Dtype;
    use mojito_types::conformance::COMPILER_TRAITS;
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
