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

use mojito_types::types::{
    Ty, TyKind, list_spread, literal_struct_elements, pack_spread, variadic_list_element,
    variadic_pack_owned,
};

/// How the instruction defining a spread pack, in the call's block before
/// the call, reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpreadRead {
    /// A read of the caller's collector: a place load or move, or a
    /// variable use.
    Collector,
    /// A `kgen.struct_create`; `tuple` when it creates a literal struct of
    /// values (a `TyKind::Tuple`).
    Create { tuple: bool },
}

/// What an instance does with a call spreading a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpreadExpansion {
    /// The call passes the pack itself.
    Whole,
    /// An intrinsic takes each element, extracted from the pack.
    Extract(Vec<Ty>),
    /// An intrinsic takes the fields of the `kgen.struct_create` defining the
    /// pack.
    Fields,
    /// An intrinsic takes each element, read from the collector's place.
    Collector(Vec<Ty>),
}

/// What an instance does with a call, an LLVM intrinsic call when
/// `intrinsic`, spreading a pack typed `pack` and defined by `read`, if an
/// instruction of the call's block before it defines it.
///
/// # Errors
///
/// The construct a pack the bindings leave open is, or a pack no
/// collector read gives an intrinsic.
pub fn spread_expansion(
    pack: Option<&Ty>,
    intrinsic: bool,
    read: Option<SpreadRead>,
) -> Result<SpreadExpansion, &'static str> {
    let elements = pack.and_then(|ty| match ty.kind() {
        TyKind::Tuple(elements) => Some(elements),
        _ => None,
    });
    let literal_tuple = read == Some(SpreadRead::Create { tuple: true });
    if let Some(elements) = elements
        && intrinsic
        && !literal_tuple
        && read != Some(SpreadRead::Collector)
    {
        return Ok(SpreadExpansion::Extract(elements.clone()));
    }
    let Some(read) = read else {
        return Ok(SpreadExpansion::Whole);
    };
    if intrinsic && literal_tuple {
        return Ok(SpreadExpansion::Fields);
    }
    if literal_tuple
        || pack.is_some_and(|ty| {
            variadic_list_element(ty).is_some() || variadic_pack_owned(ty).is_some()
        })
    {
        return Ok(SpreadExpansion::Whole);
    }
    let Some(elements) = elements else {
        return Err("a spread's pack is still a parameter");
    };
    if !intrinsic {
        return Ok(SpreadExpansion::Whole);
    }
    match read {
        SpreadRead::Collector => Ok(SpreadExpansion::Collector(elements.clone())),
        SpreadRead::Create { .. } => Err("a spread reads no collector"),
    }
}

/// The elements of each operand of a `kgen.struct.concat`, typed
/// `operands`, once every one is a literal struct no element of which is
/// still a spread pack or list; `None` while one is open.
pub fn concat_operand_elements(operands: &[Option<&Ty>]) -> Option<Vec<Vec<Ty>>> {
    operands
        .iter()
        .map(|operand| {
            let elements = literal_struct_elements((*operand)?)?;
            let open = elements.iter().any(|element| {
                let element = match element.kind() {
                    TyKind::KgenPointer { element, .. } => element,
                    TyKind::Ref(reference) => &reference.referent,
                    _ => element,
                };
                pack_spread(std::slice::from_ref(element)).is_some()
                    || list_spread(element).is_some()
            });
            (!open).then_some(elements)
        })
        .collect()
}
