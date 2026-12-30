//! What ends and copies storage whose type names no lifecycle member yet
//! runs code (`Variant` storage): the members its parts run.
//!
//! Upstream leaves no destroy or copy for a backend to interpret by type.
//! Destructor insertion calls the `__del__` of each dying value, a struct's
//! synthesized one destroys its fields, and a trivially destructible value
//! gets no call. `_DefaultVariantStorage.__deinit__` tests the discriminant
//! against each alternative and destroys the active payload through its
//! pointer; its `__init__(copy=)` copies the storage bit for bit where
//! every alternative is `IsTriviallyCopyable`, and otherwise writes the
//! active payload's copy in place under the same tests. The gap is the
//! bundled `Variant`'s intrinsic storage (R3206), so the elaborator decides
//! here what those members run ([`destruction`], [`payload_constructors`])
//! and the dialects write it as ops (`transforms/storage_parts.rs`).

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_symbol::symbol_ref::SymbolRef;

use crate::kgen::param::domain::declared_struct;
use crate::kgen::types::VariantType;
use crate::kgen::utils::positional_elements;
use crate::types::{dyn_cast, isa};

/// What [`destruction`] asks of the elaborator about a type.
pub trait DropParts {
    /// Whether the struct instance `ty` is `IsTriviallyDeinitable`, so its
    /// destroy calls nothing, as upstream calls no destructor whose
    /// `__unsafe_is_trivially_deinitable` witness holds.
    fn trivially_deinitable(&mut self, ty: TypeHandle) -> bool;
    /// The destructor instance of the struct `ty`, demanded, or `None` when
    /// it has none.
    fn destructor(&mut self, ty: TypeHandle) -> Option<SymbolRef>;
    /// The types of the fields of the struct `ty` at its arguments, in
    /// declaration order, or `None` when its layout is unknown.
    fn fields(&mut self, ty: TypeHandle) -> Option<Vec<TypeHandle>>;
    /// Whether a value of `ty` passes in a register, so its destructor
    /// takes the value read out of its storage rather than the address.
    fn passes_in_register(&mut self, ty: TypeHandle) -> bool;
}

/// What [`payload_constructors`] asks of the elaborator about a type.
pub trait CopyParts {
    /// Whether copying a value of `ty` runs no code, so it is a bit copy,
    /// as upstream's `IsTriviallyCopyable` answers.
    fn copy_runs_no_code(&mut self, ty: TypeHandle) -> bool;
    /// The copy constructor instance of the struct `ty`, demanded, or
    /// `None` when it has none.
    fn copy_constructor(&mut self, ty: TypeHandle) -> Option<SymbolRef>;
}

/// What destroying a value in storage runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destruction {
    /// No code.
    Nothing,
    /// The call of its destructor, on the value read out of the storage
    /// when `reading`, else on the storage's address.
    Call {
        destructor: SymbolRef,
        reading: bool,
    },
    /// The destroy of each element that runs code: a struct's fields, or
    /// the elements of compiler-private tuple and pack storage.
    Elements(Vec<DestroyedPart>),
    /// The destroy of the active payload, each alternative whose destroy
    /// runs code under a test of the discriminant.
    Alternatives(Vec<DestroyedPart>),
}

/// The element or alternative `index`, of type `ty`, whose destroy runs
/// code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DestroyedPart {
    pub index: usize,
    pub ty: TypeHandle,
    pub destruction: Destruction,
}

/// What destroying storage of type `ty` runs; `None` when a struct's
/// layout is unknown.
///
/// A struct calls its destructor, and one with none destroys its fields.
/// Tuple and pack storage destroys its elements, and `Variant` storage its
/// active payload. Any other type runs no code.
pub fn destruction(
    ctx: &Context,
    ty: TypeHandle,
    parts: &mut dyn DropParts,
) -> Option<Destruction> {
    let elements = if declared_struct(ctx, ty).is_some() {
        if parts.trivially_deinitable(ty) {
            return Some(Destruction::Nothing);
        }
        if let Some(destructor) = parts.destructor(ty) {
            return Some(Destruction::Call {
                destructor,
                reading: parts.passes_in_register(ty),
            });
        }
        parts.fields(ty)?
    } else {
        positional_elements(ctx, ty).unwrap_or_default()
    };
    let destroyed = elements
        .into_iter()
        .enumerate()
        .map(|(index, ty)| {
            destruction(ctx, ty, parts).map(|destruction| DestroyedPart {
                index,
                ty,
                destruction,
            })
        })
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .filter(|part| part.destruction != Destruction::Nothing)
        .collect::<Vec<_>>();
    Some(if destroyed.is_empty() {
        Destruction::Nothing
    } else if isa::<VariantType>(ctx, ty) {
        Destruction::Alternatives(destroyed)
    } else {
        Destruction::Elements(destroyed)
    })
}

/// The copy constructor each alternative of `ty` runs over its payload, in
/// order, `None` for one whose copy runs no code.
///
/// `None` for a copy that stays: of no `Variant` storage, of storage whose
/// copy runs no code, or of storage an alternative of which runs code in
/// its copy but names no constructor.
pub fn payload_constructors(
    ctx: &Context,
    ty: TypeHandle,
    parts: &mut dyn CopyParts,
) -> Option<Vec<Option<SymbolRef>>> {
    let alternatives = dyn_cast::<VariantType>(ctx, ty)?.0.clone();
    if parts.copy_runs_no_code(ty) {
        return None;
    }
    alternatives
        .into_iter()
        .map(|alternative| {
            let constructor = parts.copy_constructor(alternative);
            (constructor.is_some() || parts.copy_runs_no_code(alternative)).then_some(constructor)
        })
        .collect::<Option<Vec<_>>>()
        .filter(|constructors| !constructors.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kgen::types::StringType;
    use crate::lit::types::StructType;
    use crate::mojito::IndexType;

    /// `Noisy` names a destructor and a copy constructor, `Small` is a
    /// `Noisy` passed in a register, `Plain` holds a `Noisy` field and no
    /// destructor, `Empty` is trivially deinitable though it names one,
    /// `Open` has no known layout, and `Bare` runs code in its copy but
    /// names no constructor.
    struct Parts<'c>(&'c Context);

    impl DropParts for Parts<'_> {
        fn trivially_deinitable(&mut self, ty: TypeHandle) -> bool {
            named(self.0, ty).as_deref() == Some("Empty")
        }

        fn destructor(&mut self, ty: TypeHandle) -> Option<SymbolRef> {
            named(self.0, ty)
                .filter(|name| matches!(name.as_str(), "Noisy" | "Small" | "Empty"))
                .map(|name| SymbolRef::new(format!("{name}.__deinit__")))
        }

        fn fields(&mut self, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
            match named(self.0, ty)?.as_str() {
                "Plain" => Some(vec![scalar(self.0), structure(self.0, "Noisy")]),
                "Open" => None,
                _ => Some(Vec::new()),
            }
        }

        fn passes_in_register(&mut self, ty: TypeHandle) -> bool {
            named(self.0, ty).as_deref() == Some("Small")
        }
    }

    impl CopyParts for Parts<'_> {
        fn copy_runs_no_code(&mut self, ty: TypeHandle) -> bool {
            positional_elements(self.0, ty).map_or_else(
                || !matches!(named(self.0, ty).as_deref(), Some("Noisy" | "Bare")),
                |alternatives| {
                    alternatives
                        .into_iter()
                        .all(|alternative| self.copy_runs_no_code(alternative))
                },
            )
        }

        fn copy_constructor(&mut self, ty: TypeHandle) -> Option<SymbolRef> {
            (named(self.0, ty).as_deref() == Some("Noisy"))
                .then(|| SymbolRef::new("Noisy.__copyinit__"))
        }
    }

    fn named(ctx: &Context, ty: TypeHandle) -> Option<String> {
        declared_struct(ctx, ty).map(|applied| applied.symbol.clone())
    }

    fn scalar(ctx: &Context) -> TypeHandle {
        IndexType::get(ctx).into()
    }

    fn structure(ctx: &Context, name: &str) -> TypeHandle {
        StructType::get(ctx, name.to_string(), Vec::new()).into()
    }

    fn variant(ctx: &Context, alternatives: Vec<TypeHandle>) -> TypeHandle {
        VariantType::get(ctx, alternatives).into()
    }

    fn call(name: &str, reading: bool) -> Destruction {
        Destruction::Call {
            destructor: SymbolRef::new(format!("{name}.__deinit__")),
            reading,
        }
    }

    fn part(index: usize, ty: TypeHandle, destruction: Destruction) -> DestroyedPart {
        DestroyedPart {
            index,
            ty,
            destruction,
        }
    }

    #[test]
    fn a_destroy_running_no_code_is_nothing() {
        let ctx = Context::new();
        for ty in [
            scalar(&ctx),
            StringType::get(&ctx).into(),
            structure(&ctx, "Empty"),
            structure(&ctx, "Fieldless"),
            variant(&ctx, vec![scalar(&ctx), structure(&ctx, "Empty")]),
        ] {
            assert_eq!(
                destruction(&ctx, ty, &mut Parts(&ctx)),
                Some(Destruction::Nothing)
            );
        }
    }

    #[test]
    fn a_struct_without_a_destructor_destroys_its_fields() {
        let ctx = Context::new();
        let fields = Destruction::Elements(vec![part(
            1,
            structure(&ctx, "Noisy"),
            call("Noisy", false),
        )]);
        assert_eq!(
            destruction(&ctx, structure(&ctx, "Plain"), &mut Parts(&ctx)),
            Some(fields)
        );
    }

    #[test]
    fn variant_storage_destroys_each_payload_that_runs_code() {
        let ctx = Context::new();
        let ty = variant(
            &ctx,
            vec![
                scalar(&ctx),
                structure(&ctx, "Noisy"),
                structure(&ctx, "Small"),
            ],
        );
        let payloads = Destruction::Alternatives(vec![
            part(1, structure(&ctx, "Noisy"), call("Noisy", false)),
            part(2, structure(&ctx, "Small"), call("Small", true)),
        ]);
        assert_eq!(destruction(&ctx, ty, &mut Parts(&ctx)), Some(payloads));
    }

    #[test]
    fn a_part_of_unknown_layout_leaves_the_destroy() {
        let ctx = Context::new();
        let ty = variant(
            &ctx,
            vec![structure(&ctx, "Noisy"), structure(&ctx, "Open")],
        );
        assert_eq!(destruction(&ctx, ty, &mut Parts(&ctx)), None);
    }

    #[test]
    fn a_copy_names_the_constructor_of_each_payload_that_runs_code() {
        let ctx = Context::new();
        let ty = variant(&ctx, vec![scalar(&ctx), structure(&ctx, "Noisy")]);
        assert_eq!(
            payload_constructors(&ctx, ty, &mut Parts(&ctx)),
            Some(vec![None, Some(SymbolRef::new("Noisy.__copyinit__"))])
        );
    }

    #[test]
    fn a_copy_that_runs_no_code_or_names_no_constructor_stays() {
        let ctx = Context::new();
        for ty in [
            structure(&ctx, "Noisy"),
            variant(&ctx, vec![scalar(&ctx), structure(&ctx, "Empty")]),
            variant(&ctx, vec![scalar(&ctx), structure(&ctx, "Bare")]),
        ] {
            assert_eq!(payload_constructors(&ctx, ty, &mut Parts(&ctx)), None);
        }
    }
}
