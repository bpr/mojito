//! `external_call` lowering: the op's allowlisted libc callee
//! (`mojito_dialect::ffi::CALLEES`) becomes a real C call against an
//! on-demand `llvm.func` declaration. Integer operands and results resize
//! between the checked scalar width and the C width; pointer operands are
//! the checked `Pointer` value or the single pointer field of a
//! `CStringSpan` view.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::ffi::{CType, FfiCallee};

/// The LLVM function type of the libc callee `row`, by its C prototype.
pub fn c_function_type(ctx: &Context, row: &FfiCallee) -> TypedHandle<FuncType> {
    let ret = c_type(ctx, row.ret);
    let params = row.params.iter().map(|kind| c_type(ctx, *kind)).collect();
    FuncType::get(ctx, ret, params, row.variadic())
}

/// The LLVM type of a C parameter/return kind.
pub fn c_type(ctx: &Context, kind: CType) -> TypeHandle {
    match kind {
        CType::Int | CType::UInt => IntegerType::get(ctx, 32, Signedness::Signless).into(),
        CType::SizeT | CType::SSizeT | CType::OffT => {
            IntegerType::get(ctx, 64, Signedness::Signless).into()
        }
        CType::Double => FP64Type::get(ctx).into(),
        CType::ConstCharPtr | CType::CharPtr | CType::VoidPtr | CType::IntPtr => {
            PointerType::get(ctx, 0).into()
        }
        CType::Void => VoidType::get(ctx).to_handle(),
    }
}

/// Whether the C result kind `kind` is signed, which the result's resize
/// to its destination's width extends by.
pub const fn c_result_signed(kind: CType) -> bool {
    matches!(kind, CType::Int | CType::SSizeT | CType::OffT)
}
