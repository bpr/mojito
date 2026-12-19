//! `atomic`: `std.atomic`'s atomic `pop` ops, lowered to the LLVM
//! dialect's `atomic_load`, `atomic_store`, `atomicrmw`, `cmpxchg`, and
//! `fence` through the element's address. An `unordered` access lowers
//! `monotonic`, a strengthening LLVM permits and the dialect's one spelling
//! of it, and a weak cmpxchg lowers strong, which a weak one may always
//! be. A load or store at `not_atomic` is the plain access it is.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::ct::CtValue;
use mojito_types::mlir::{AtomicBinOp, AtomicOrdering};
use pliron_llvm::attributes::{AtomicOrderingAttr, AtomicRmwKindAttr, SyncScopeAttr};

/// The ordering a closed `ordering` constant names, `None` for any other.
pub fn closed_ordering(ordering: &MirConst) -> Option<AtomicOrdering> {
    match ordering {
        MirConst::Value(CtValue::MlirAttr(attribute)) => AtomicOrdering::parse(attribute),
        _ => None,
    }
}

/// The LLVM scope of an atomic op's `syncscope`: the system's when it has
/// none or an empty one, `None` for a scope no string names.
pub fn sync_scope(syncscope: Option<&MirConst>) -> Option<SyncScopeAttr> {
    match syncscope {
        None => Some(SyncScopeAttr::System),
        Some(MirConst::Value(CtValue::KgenString(scope))) => Some(match scope.as_str() {
            "" => SyncScopeAttr::System,
            "singlethread" => SyncScopeAttr::SingleThread,
            named => SyncScopeAttr::NamedScope(StringAttr::new(named.to_string())),
        }),
        Some(_) => None,
    }
}

/// The LLVM ordering of an atomic `ordering`: `unordered` strengthens to
/// `monotonic`, which the dialect spells for both.
pub const fn llvm_ordering(ordering: AtomicOrdering) -> AtomicOrderingAttr {
    match ordering {
        AtomicOrdering::NotAtomic | AtomicOrdering::Unordered | AtomicOrdering::Monotonic => {
            AtomicOrderingAttr::Monotonic
        }
        AtomicOrdering::Acquire => AtomicOrderingAttr::Acquire,
        AtomicOrdering::Release => AtomicOrderingAttr::Release,
        AtomicOrdering::AcqRel => AtomicOrderingAttr::AcqRel,
        AtomicOrdering::SeqCst => AtomicOrderingAttr::SeqCst,
    }
}

/// The natural alignment of `scalar`, its byte width, which LLVM requires
/// an atomic load or store to name.
pub fn scalar_bytes(scalar: ScalarTy) -> u32 {
    match scalar {
        ScalarTy::Int | ScalarTy::UInt | ScalarTy::Float64 | ScalarTy::Ptr(_) => 8,
        ScalarTy::Bool | ScalarTy::Dtype => 1,
        ScalarTy::Sized(Dtype::Float16) => 2,
        ScalarTy::Sized(Dtype::Float32) => 4,
        ScalarTy::Sized(dtype) => {
            mojito_vm::runtime::integer_dtype_bits(dtype).map_or(8, |(bits, _)| bits / 8)
        }
    }
}

/// The `atomicrmw` kind of `bin_op` over `scalar`, by its floatness and
/// signedness.
pub fn rmw_kind(bin_op: AtomicBinOp, scalar: ScalarTy) -> AtomicRmwKindAttr {
    let float = matches!(
        scalar,
        ScalarTy::Float64 | ScalarTy::Sized(Dtype::Float16 | Dtype::Float32)
    );
    let unsigned = scalar.int_shape().is_some_and(|(_, signed)| !signed);
    match (bin_op, float, unsigned) {
        (AtomicBinOp::Xchg, ..) => AtomicRmwKindAttr::Xchg,
        (AtomicBinOp::Add, true, _) => AtomicRmwKindAttr::FAdd,
        (AtomicBinOp::Add, false, _) => AtomicRmwKindAttr::Add,
        (AtomicBinOp::Sub, true, _) => AtomicRmwKindAttr::FSub,
        (AtomicBinOp::Sub, false, _) => AtomicRmwKindAttr::Sub,
        (AtomicBinOp::Max, true, _) => AtomicRmwKindAttr::FMax,
        (AtomicBinOp::Max, false, true) => AtomicRmwKindAttr::UMax,
        (AtomicBinOp::Max, false, false) => AtomicRmwKindAttr::Max,
        (AtomicBinOp::Min, true, _) => AtomicRmwKindAttr::FMin,
        (AtomicBinOp::Min, false, true) => AtomicRmwKindAttr::UMin,
        (AtomicBinOp::Min, false, false) => AtomicRmwKindAttr::Min,
    }
}

/// Whether LLVM's atomics take a `scalar` element: any but a `Bool` or a
/// `DType`.
pub const fn atomic_element(scalar: ScalarTy) -> bool {
    !matches!(scalar, ScalarTy::Bool | ScalarTy::Dtype)
}
