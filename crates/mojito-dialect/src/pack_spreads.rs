//! What an instance makes of a pack a call spreads, or a
//! `kgen.struct.concat` concatenates, once its bindings close the pack's
//! type: the one decision both elaborators take per site.
//!
//! A call passes a pack whole, as upstream's call passes the
//! `VariadicPack`; an LLVM intrinsic call takes the pack's elements, as
//! upstream's `LowerPOPToLLVM` expands a `pop.call_llvm_intrinsic`'s
//! `expandPackOperandIdx` operand (`getCallLikeOperands`). A concatenation
//! of closed literal structs is their elements' struct, as upstream's
//! `LowerCallingConventions` expands a `kgen.struct.concat`.

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::lang_items::LangItem;
use mojito_symbol::symbol::struct_template;

use crate::kgen::aggregate::value_elements;
use crate::kgen::declared_params::is_spread;
use crate::kgen::types::{PointerType, StructType};
use crate::lit::types as lit;
use crate::mojito::slot::referent;
use crate::types::dyn_cast;

/// What an instance does with a call spreading a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpreadExpansion {
    /// The call passes the pack itself.
    Whole,
    /// An intrinsic takes each element, extracted from the pack.
    Extract(Vec<TypeHandle>),
    /// An intrinsic takes the fields of the `kgen.struct_create` defining the
    /// pack.
    Fields,
}

/// What an instance does with a call, an LLVM intrinsic call when
/// `intrinsic`, spreading a pack typed `pack`, `created` by a
/// `kgen.struct_create` of the call's block or not.
///
/// # Errors
///
/// The construct a created pack the bindings leave open is.
pub fn spread_expansion(
    ctx: &Context,
    pack: TypeHandle,
    intrinsic: bool,
    created: bool,
) -> Result<SpreadExpansion, &'static str> {
    let elements = dyn_cast::<StructType>(ctx, pack).map(|literal| literal.0.clone());
    match elements {
        Some(_) if intrinsic && created => Ok(SpreadExpansion::Fields),
        Some(elements) if intrinsic => Ok(SpreadExpansion::Extract(elements)),
        None if created && !is_collector(ctx, pack) => Err("a spread's pack is still a parameter"),
        _ => Ok(SpreadExpansion::Whole),
    }
}

/// The elements of each operand of a `kgen.struct.concat`, typed
/// `operands`, once every one is a literal struct no element of which is
/// still a spread pack or list; `None` while one is open.
pub fn concat_operand_elements(
    ctx: &Context,
    operands: &[TypeHandle],
) -> Option<Vec<Vec<TypeHandle>>> {
    operands
        .iter()
        .map(|operand| {
            let elements = value_elements(ctx, *operand)?;
            let open = elements.iter().any(|element| {
                let addressed = dyn_cast::<PointerType>(ctx, *element)
                    .map(|pointer| pointer.element)
                    .or_else(|| referent(ctx, *element));
                is_spread(ctx, addressed.unwrap_or(*element))
            });
            (!open).then_some(elements)
        })
        .collect()
}

/// Whether `ty` is the `VariadicList` or `VariadicPack` a collector binds.
fn is_collector(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<lit::StructType>(ctx, ty).is_some_and(|applied| {
        let template = struct_template(&applied.symbol);
        [LangItem::VariadicList, LangItem::VariadicPack]
            .iter()
            .any(|collector| collector.linked() == template)
    })
}
