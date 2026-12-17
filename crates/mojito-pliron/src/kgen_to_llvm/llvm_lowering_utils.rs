//! The LLVM-building helpers the passes of the lowering to LLVM share,
//! upstream's `LLVMLoweringUtils`, over any Pliron [`Rewriter`].

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::{IntegerAttr, StringAttr};
use pliron::builtin::op_interfaces::OneResultInterface;
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::{Context, Ptr};
use pliron::irbuild::inserter::OpInsertionPoint;
use pliron::irbuild::rewriter::Rewriter;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::TypeHandle;
use pliron::utils::apint::{APInt, bw};
use pliron::value::Value;
use pliron_llvm::op_interfaces::AlignableOpInterface;
use pliron_llvm::ops::{AllocaOp, CallIntrinsicOp, ConstantOp, GepIndex, GetElementPtrOp};
use pliron_llvm::types::{FuncType, PointerType, VoidType};

use mojito_dialect::hlcf::ops::{YieldOp, new_op};
use mojito_dialect::mojito::cast::UnrealizedConversionCastOp;
use mojito_native::native::layout::Layout;

/// Insert `op` at the rewriter's insertion point, at `loc`.
pub fn insert(ctx: &Context, rewriter: &mut impl Rewriter, op: Ptr<Operation>, loc: &Location) {
    op.deref_mut(ctx).set_loc(loc.clone());
    rewriter.insert_operation(ctx, op);
}

/// `value` cast to `ty`, inserted at the rewriter's insertion point.
pub fn cast(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    loc: &Location,
    value: Value,
    ty: TypeHandle,
) -> Value {
    let cast = UnrealizedConversionCastOp::new(ctx, vec![value], vec![ty]);
    insert(ctx, rewriter, cast.get_operation(), loc);
    cast.get_operation().deref(ctx).get_result(0)
}

/// The generic `ptr`.
pub fn pointer(ctx: &Context) -> TypeHandle {
    PointerType::get(ctx, 0).into()
}

/// The `llvm.constant` `value` of a `width`-bit integer.
pub fn integer(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    loc: &Location,
    width: u32,
    value: u64,
) -> Value {
    let ty = IntegerType::get(ctx, width, Signedness::Signless);
    let attr = IntegerAttr::new(ty, APInt::from_u64(value, bw(width as usize)));
    let constant = ConstantOp::new(ctx, Box::new(attr));
    insert(ctx, rewriter, constant.get_operation(), loc);
    constant.get_result(ctx)
}

/// The address `offset` bytes past `base`.
pub fn byte_offset(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    loc: &Location,
    base: Value,
    offset: u64,
) -> Value {
    if offset == 0 {
        return base;
    }
    let index = integer(ctx, rewriter, loc, 64, offset);
    let i8_ty: TypeHandle = IntegerType::get(ctx, 8, Signedness::Signless).into();
    let gep = GetElementPtrOp::new(ctx, base, vec![GepIndex::Value(index)], i8_ty);
    insert(ctx, rewriter, gep.get_operation(), loc);
    gep.get_result(ctx)
}

/// Fresh byte storage of `layout` at the start of the entry block
/// `entry`.
///
/// The MIR lowering's `entry_alloca` hoists it the same way, so a block
/// that runs repeatedly reuses one slot; zero-sized storage still takes
/// one byte for a stable address.
pub fn entry_storage(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    entry: Ptr<BasicBlock>,
    loc: &Location,
    layout: Layout,
) -> Value {
    let point = rewriter.get_insertion_point();
    rewriter.set_insertion_point(OpInsertionPoint::AtBlockStart(entry));
    let i64_ty = IntegerType::get(ctx, 64, Signedness::Signless);
    let size = APInt::from_u64(layout.size.max(1), bw(64));
    let count = ConstantOp::new(ctx, Box::new(IntegerAttr::new(i64_ty, size)));
    let i8_ty: TypeHandle = IntegerType::get(ctx, 8, Signedness::Signless).into();
    let alloca = AllocaOp::new(ctx, i8_ty, count.get_result(ctx), 0);
    alloca.set_alignment(ctx, layout.align as u32);
    insert(ctx, rewriter, alloca.get_operation(), loc);
    insert(ctx, rewriter, count.get_operation(), loc);
    rewriter.set_insertion_point(point);
    alloca.get_result(ctx)
}

/// `size` bytes copied from `src` to `dest` by `llvm.memcpy`, as the MIR
/// lowering's `mem_copy` copies them; nothing for none.
pub fn mem_copy(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    loc: &Location,
    dest: Value,
    src: Value,
    size: u64,
) {
    if size == 0 {
        return;
    }
    let length = integer(ctx, rewriter, loc, 64, size);
    let volatile = integer(ctx, rewriter, loc, 1, 0);
    let void = VoidType::get(ctx).into();
    let ptr = pointer(ctx);
    let i64_ty = IntegerType::get(ctx, 64, Signedness::Signless).into();
    let i1_ty = IntegerType::get(ctx, 1, Signedness::Signless).into();
    let memcpy_ty = FuncType::get(ctx, void, vec![ptr, ptr, i64_ty, i1_ty], false);
    let memcpy = CallIntrinsicOp::new(
        ctx,
        StringAttr::new("llvm.memcpy.p0.p0.i64".to_string()),
        memcpy_ty,
        vec![dest, src, length, volatile],
    );
    insert(ctx, rewriter, memcpy.get_operation(), loc);
}

/// Give region `index` of `op` one block ending in `hlcf.yield`, and
/// return the yield.
pub fn yielding_block(
    ctx: &mut Context,
    op: Ptr<Operation>,
    index: usize,
    loc: &Location,
) -> Ptr<Operation> {
    let region = op.deref(ctx).get_region(index);
    let block = BasicBlock::new(ctx, None, Vec::new());
    block.insert_at_back(region, ctx);
    let yield_op = new_op::<YieldOp>(ctx, Vec::new(), Vec::new(), 0).get_operation();
    yield_op.deref_mut(ctx).set_loc(loc.clone());
    yield_op.insert_at_back(block, ctx);
    yield_op
}
