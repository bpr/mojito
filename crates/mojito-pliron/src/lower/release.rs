//! String parts: the pointer and length a nominal string's fields hold.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

/// Emit, through `append`, the `(data, size)` of the nominal String (or the
/// message of the `MjError`) at `ptr`, as the library's `unsafe_ptr` and
/// `byte_length` read them: an inline String
/// (`MJ_STRING_FLAG_IS_INLINE` in `cap`) holds its bytes at `ptr` itself and
/// its length in `cap`'s top byte; a static or owned one points at them.
/// Branch-free, so the executable wrapper's error report shares it.
pub(super) fn emit_nominal_string_parts(
    ctx: &mut Context,
    ptr: Value,
    mut append: impl FnMut(&Context, Ptr<Operation>),
) -> (Value, Value) {
    use mojito_native::native::rt_abi::{MJ_STRING_FLAG_IS_INLINE, MJ_STRING_INLINE_LENGTH_START};
    let ptr_handle = ScalarTy::PTR.handle(ctx);
    let i8_handle: TypeHandle = IntegerType::get(ctx, 8, Signedness::Signless).into();
    let i64_ty = IntegerType::get(ctx, 64, Signedness::Signless);
    let i64_handle: TypeHandle = i64_ty.into();
    let mut constant = |ctx: &mut Context, value: i64| {
        let attr = IntegerAttr::new(i64_ty, APInt::from_u64(value as u64, bw(64)));
        let op = ConstantOp::new(ctx, Box::new(attr));
        append(ctx, op.get_operation());
        op.get_result(ctx)
    };
    let flag = constant(ctx, MJ_STRING_FLAG_IS_INLINE);
    let zero = constant(ctx, 0);
    let shift = constant(ctx, MJ_STRING_INLINE_LENGTH_START);
    let mask = constant(ctx, 0b1_1111);
    let mut word = |ctx: &mut Context, offset: u32, handle: TypeHandle| {
        let address = if offset == 0 {
            ptr
        } else {
            let gep = GetElementPtrOp::new(ctx, ptr, vec![GepIndex::Constant(offset)], i8_handle);
            append(ctx, gep.get_operation());
            gep.get_result(ctx)
        };
        let load = LoadOp::new(ctx, address, handle);
        append(ctx, load.get_operation());
        load.get_result(ctx)
    };
    let data = word(ctx, 0, ptr_handle);
    let size = word(ctx, 8, i64_handle);
    let cap = word(ctx, 16, i64_handle);
    let flagged = AndOp::new(ctx, cap, flag);
    append(ctx, flagged.get_operation());
    let inline = ICmpOp::new(ctx, ICmpPredicateAttr::NE, flagged.get_result(ctx), zero);
    append(ctx, inline.get_operation());
    let shifted = LShrOp::new(ctx, cap, shift);
    append(ctx, shifted.get_operation());
    let length = AndOp::new(ctx, shifted.get_result(ctx), mask);
    append(ctx, length.get_operation());
    let data = SelectOp::new(ctx, inline.get_result(ctx), ptr, data);
    append(ctx, data.get_operation());
    let size = SelectOp::new(ctx, inline.get_result(ctx), length.get_result(ctx), size);
    append(ctx, size.get_operation());
    (data.get_result(ctx), size.get_result(ctx))
}
