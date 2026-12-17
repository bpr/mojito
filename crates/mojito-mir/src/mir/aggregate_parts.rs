//! The parts upstream's `SROA` (`SROA.cpp`) splits an allocation into.
//!
//! Both copies of `sroa`, MIR's and the dialects', ask it of an
//! allocation's element type before they look at its users.
//!
//! A struct splits into its fields (`ReplaceStructs`), as its declaration
//! lays them out at its arguments, and a `!pop.array` of a known size of
//! at most [`MAX_NUM_ELEMENTS`] into its elements (`ReplaceArray`). A
//! struct whose field list its arguments leave open (`Tuple[*Ts]`) stays
//! whole, as do a runtime pack (upstream's `getIsParamPack`) and a larger
//! array. Any other type is a scalar, whose round-trip bitcasts the pass
//! folds (`ReplaceStack`'s `foldRoundTrips`).

use super::MirDeclarations;
use mojito_types::types::{
    ArraySize, Ty, TyKind, list_spread, literal_struct_elements, pack_spread, simd_storage,
};

/// Upstream's `loopLimit`: the most rounds one run of `sroa` splits.
pub const LOOP_LIMIT: usize = 10;

/// The limit on the elements of an array upstream's `SROA` splits, its
/// `max-num-elements` option's default.
pub const MAX_NUM_ELEMENTS: u64 = 256;

/// How upstream's `SROA` treats an allocation of one type.
pub enum Shape {
    /// A struct or array it splits into these parts, if its users allow,
    /// and, when it is an elaborated instance `shared` its template's
    /// declaration ([`shares_template_declaration`]), only where its own
    /// GEPs witness every part's type.
    Aggregate { parts: Vec<Part>, shared: bool },
    /// A struct or array it leaves whole: one whose fields or size the
    /// type's arguments leave open, a runtime pack, or an array of more
    /// than [`MAX_NUM_ELEMENTS`].
    Whole,
    /// Any other type, whose round-trip bitcasts it folds.
    Scalar,
}

/// One part of a split aggregate: its type, the suffix its allocation's
/// name takes, how a whole value's part is extracted, and whether the
/// aggregate is an array.
#[derive(Clone, Debug)]
pub struct Part {
    pub ty: Ty,
    pub label: String,
    pub extract: Extract,
    pub array: bool,
}

/// How a part is extracted from a whole value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Extract {
    /// `field.get` of a declared struct's field.
    Field(String),
    /// `struct.extract` of a literal struct's element, or `pop.array.get`
    /// of an array's.
    Element(i64),
}

/// The [`Shape`] of an allocation of `ty`.
pub fn shape(ty: &Ty, declarations: &MirDeclarations) -> Shape {
    if matches!(ty.kind(), TyKind::RuntimePack(_)) {
        return Shape::Whole;
    }
    if let TyKind::PopArray { size, element } = ty.kind() {
        return match size {
            ArraySize::Known(size) if *size <= MAX_NUM_ELEMENTS => Shape::Aggregate {
                parts: (0..*size)
                    .map(|index| Part {
                        ty: element.clone(),
                        label: index.to_string(),
                        extract: Extract::Element(index as i64),
                        array: true,
                    })
                    .collect(),
                shared: false,
            },
            _ => Shape::Whole,
        };
    }
    let Some(fields) = declarations.struct_gep_fields(ty) else {
        return Shape::Scalar;
    };
    // A runtime pack stays whole, and so does a field list spreading a
    // pack or list still open (`Tuple[*Ts]`), whose length only
    // elaboration closes.
    if fields.iter().any(|field| {
        matches!(field.kind(), TyKind::RuntimePack(_))
            || pack_spread(std::slice::from_ref(field)).is_some()
            || list_spread(field).is_some()
    }) {
        return Shape::Whole;
    }
    // A struct whose declaration is not at hand has no field to name, and
    // only a literal struct's elements extract by index.
    let names = declarations.field_types(ty);
    if names.is_none() && literal_struct_elements(ty).is_none() {
        return Shape::Scalar;
    }
    let parts = fields
        .into_iter()
        .enumerate()
        .map(|(index, ty)| {
            let name = names
                .as_ref()
                .and_then(|names| names.get(index))
                .map(|(name, _)| name.clone());
            Part {
                ty,
                label: name.clone().unwrap_or_else(|| index.to_string()),
                extract: name.map_or(Extract::Element(index as i64), Extract::Field),
                array: false,
            }
        })
        .collect();
    Shape::Aggregate {
        parts,
        shared: shares_template_declaration(ty, declarations),
    }
}

/// Whether `ty`, a struct applied to arguments, is an elaborated instance
/// that keeps its template's name.
///
/// The elaborator declares one such instance for every application alike
/// but in pointer element types, so its fields type no other application's
/// parts exactly. A `SIMD` splits into its storage, which its own type
/// spells.
pub fn shares_template_declaration(ty: &Ty, declarations: &MirDeclarations) -> bool {
    simd_storage(ty).is_none()
        && declarations
            .struct_instance(ty)
            .is_some_and(|(declaration, arguments)| {
                !arguments.is_empty() && declaration.argument_binders().next().is_none()
            })
}
