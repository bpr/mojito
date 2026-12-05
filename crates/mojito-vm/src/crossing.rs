//! The value crossing between compile-time values and the VM.
//!
//! A compile-time evaluation hands the VM its arguments as compile-time
//! values, which the one materializer (`mojito_native_core::materialize`)
//! writes as bytes at the native layout, and takes the result back frozen
//! from its typed bytes (`crate::machine`). What both directions share
//! lives here: the fuel every compile-time evaluation burns, a literal's
//! value read from its type, and the nominal `Tuple` a value of which
//! freezes as its elements.

use mojito_ast::lang_items::LangItem;
use mojito_types::ct::CtValue;

/// The quota of compile-time execution steps per compilation: elaboration
/// entries, instructions executed, frames entered. A hard bound, so
/// compile-time execution cannot hang the compiler.
pub const CTFE_FUEL: usize = 1_000_000;

/// The compile-time value of a literal register of the type `ty`.
///
/// The register holds the empty literal struct, so its number or text is
/// the type's `value` parameter. `None` when `ty` is no closed literal type.
pub fn literal_vm_to_ct(ty: &mojito_types::types::Ty) -> Option<CtValue> {
    if let Some(text) = ty.kind().string_literal_text() {
        return Some(CtValue::Str(text.to_string()));
    }
    Some(match crate::runtime::literal_of(ty)? {
        crate::runtime::ExactNum::Int(value) => CtValue::IntLiteral(value),
        crate::runtime::ExactNum::Float(value) => CtValue::FloatLiteral(value),
    })
}

/// Whether the struct `name` is an instance of the nominal `Tuple`.
pub(crate) fn is_nominal_tuple(name: &str) -> bool {
    let template = name.split_once("$mono$").map_or(name, |(base, _)| base);
    template
        .strip_suffix(LangItem::Tuple.linked())
        .is_some_and(|module| module.is_empty() || module.ends_with('$'))
}
