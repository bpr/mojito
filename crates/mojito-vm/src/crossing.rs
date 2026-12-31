//! The value crossing between compile-time values and the VM.
//!
//! A compile-time evaluation hands the VM its arguments as the dialects'
//! constants, which the one materializer (`mojito_dialect::materialize`)
//! writes as bytes at the native layout, and takes the result back as one,
//! frozen from its typed bytes (`crate::machine`). What both directions
//! share lives here: the fuel every compile-time evaluation burns, a
//! literal's value read from its type, and the nominal `Tuple` a value of
//! which freezes as its elements.

use mojito_ast::lang_items::LangItem;
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::param::domain::literal_slot;
use mojito_dialect::kgen::param::value::{PayloadValue, nested};
use mojito_dialect::pliron::context::Context;
use mojito_dialect::pliron::r#type::TypeHandle;

/// The quota of compile-time execution steps per compilation: elaboration
/// entries, instructions executed, frames entered. A hard bound, so
/// compile-time execution cannot hang the compiler.
pub const CTFE_FUEL: usize = 1_000_000;

/// The value of a literal register of the type `ty`.
///
/// The register holds the empty literal struct, so its number or text is
/// the type's `value` parameter. `None` when `ty` is no closed literal type.
pub(crate) fn literal_value(ctx: &Context, ty: TypeHandle) -> Option<ParamKey> {
    let (_, slot) = literal_slot(ctx, ty)?;
    let value = match slot.value(ctx)? {
        PayloadValue::KgenString(text) => PayloadValue::Str(text.clone()),
        PayloadValue::PopIntLiteral(digits) => PayloadValue::IntLiteral(digits.clone()),
        PayloadValue::PopFloatLiteral(text) => PayloadValue::FloatLiteral(text.clone()),
        _ => return None,
    };
    nested(ctx, value).ok()
}

/// Whether the struct `name` is an instance of the nominal `Tuple`.
pub(crate) fn is_nominal_tuple(name: &str) -> bool {
    let template = name.split_once("$mono$").map_or(name, |(base, _)| base);
    template
        .strip_suffix(LangItem::Tuple.linked())
        .is_some_and(|module| module.is_empty() || module.ends_with('$'))
}
