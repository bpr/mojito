//! Conformance of a compiler-known type to a built-in trait.
//!
//! A struct answers by its declaration and a type parameter by its bounds,
//! which whoever holds those reads. What is left (scalars, vectors, literal
//! structs, functions) conforms by its shape alone.
//!
//! `mojito_types::conformance` holds the check's copies, and a change to one
//! goes in both.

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
/// each of their elements.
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
    use crate::types::import_type;
    use mojito_types::conformance::{COMPILER_TRAITS, leaf_conformance, modeled_conformance};
    use mojito_types::param_expr::ParamContext;
    use mojito_types::types::{Ty, TyKind};

    /// A type of each kind conforms as the check has it, whatever its
    /// components answer.
    #[test]
    fn a_type_conforms_as_the_check_has_it() {
        let mut ctx = Context::new();
        crate::register(&mut ctx).expect("registers");
        let params = ParamContext::shared();
        let mut samples = crate::types::tests::samples(&params);
        samples.extend(crate::kgen::func::tests::samples(&params));
        for ty in samples
            .iter()
            .filter(|ty| !matches!(ty.kind(), TyKind::Overload(_)))
        {
            let handle =
                import_type(&ctx, ty).unwrap_or_else(|error| panic!("imports `{ty}`: {error}"));
            assert_eq!(
                reflects_no_conformance(&ctx, handle),
                mojito_types::conformance::reflects_no_conformance(ty),
                "a raw MLIR type is `{ty}`"
            );
            for answer in [
                Conformance::Proven,
                Conformance::Refuted,
                Conformance::Unknown,
            ] {
                let checked = &mut |_: &Ty, _: &str| answer;
                let held = &mut |_, _: &str| answer;
                for name in COMPILER_TRAITS {
                    assert_eq!(
                        leaf_conforms(&ctx, handle, name, held),
                        leaf_conformance(ty, name, checked),
                        "`{ty}` is `{name}`, a component answering {answer:?}"
                    );
                }
                for item in [
                    LangItem::Boolable,
                    LangItem::Writable,
                    LangItem::Defaultable,
                    LangItem::TrivialRegisterPassable,
                    LangItem::RegisterPassable,
                    LangItem::Sized,
                ] {
                    let name = item.linked();
                    if leaf_conforms(&ctx, handle, name, held).is_none() {
                        continue;
                    }
                    assert_eq!(
                        modeled_declares(&ctx, handle, name, held),
                        modeled_conformance(ty, name, checked),
                        "`{ty}` is `{name}`, a component answering {answer:?}"
                    );
                }
            }
        }
    }
}
