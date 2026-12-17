//! The LLVM-building helpers the passes of the lowering to LLVM share,
//! upstream's `LLVMLoweringUtils`, over any Pliron [`Rewriter`].

use std::cmp::Ordering;

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::{IntegerAttr, StringAttr};
use pliron::builtin::op_interfaces::{
    OneResultInterface, SingleBlockRegionInterface, SymbolOpInterface,
};
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::irbuild::inserter::OpInsertionPoint;
use pliron::irbuild::rewriter::Rewriter;
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed, TypedHandle};
use pliron::utils::apint::{APInt, bw};
use pliron::value::{DefiningEntity, Use, Value};
use pliron_llvm::op_interfaces::{AlignableOpInterface, CastOpInterface, CastOpWithNNegInterface};
use pliron_llvm::ops::{
    AllocaOp, CallIntrinsicOp, ConstantOp, FuncOp, GepIndex, GetElementPtrOp, LoadOp, SExtOp,
    StoreOp, TruncOp, UndefOp, ZExtOp,
};
use pliron_llvm::types::{FuncType, PointerType, VectorType, VectorTypeKind, VoidType};

use mojito_dialect::hlcf::ops::{YieldOp, new_op};
use mojito_dialect::mojito::cast::UnrealizedConversionCastOp;
use mojito_dialect::mojito::trap::TrapIfOp;
use mojito_native::native::layout::Layout;
use mojito_native::native::rt_abi;
use mojito_types::types::Ty;

use super::operand_reads::reads_uncast;
use super::type_converter::TypeConverter;
use crate::TrapCategory;
use crate::lower::{
    LowerTy, ScalarTy, c_abi_type, multi_lane_simd, scalar_bytes, value_address_space,
};

/// The runtime function a trap calls.
pub const TRAP: &str = "mjrt_trap";

/// Insert `op` at the rewriter's insertion point, at `loc`.
pub fn insert(ctx: &Context, rewriter: &mut impl Rewriter, op: Ptr<Operation>, loc: &Location) {
    op.deref_mut(ctx).set_loc(loc.clone());
    rewriter.insert_operation(ctx, op);
}

/// `value` as a `ty`.
///
/// That is the value `value` is a cast of, when it has that type, as MLIR's
/// `ConversionValueMapping` finds a converted operand, and otherwise the
/// value's one cast to `ty`. A cast is never of another cast, and sits where
/// its input is defined, as MLIR's driver materializes one
/// (`computeInsertPoint`), so every reader of the value at `ty` shares it.
pub fn cast(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    loc: &Location,
    value: Value,
    ty: TypeHandle,
) -> Value {
    let source = cast_source(ctx, value);
    if let Some(mapped) = value_at(ctx, source, ty) {
        return mapped;
    }
    let cast = UnrealizedConversionCastOp::new(ctx, vec![source], vec![ty]).get_operation();
    let point = rewriter.get_insertion_point();
    rewriter.set_insertion_point(definition_point(source));
    insert(ctx, rewriter, cast, loc);
    rewriter.set_insertion_point(point);
    cast.deref(ctx).get_result(0)
}

/// Give every reader of `old`, a converted op's result or a converted
/// block's argument, the value `value` it converts to
/// ([`replace_uses`]).
pub fn replace_converted(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    (converter, loc): (&TypeConverter, &Location),
    old: Value,
    value: Value,
) {
    let (uses, ty) = (old.uses(ctx), old.get_type(ctx));
    replace_uses(ctx, rewriter, (converter, loc), (old, uses, ty), value);
}

/// Give `uses`, readers of `old` at its type `ty`, the value `value` it
/// converts to.
///
/// A cast of `old` becomes one of what `value` itself is a cast of
/// ([`recast`]), so none stands between two others. Any other reader has
/// yet to convert, so it reads the one cast of `value` back to `ty`, as
/// MLIR's conversion materializes one for a reader it leaves, or the value
/// itself when its lowering reads no more of the type ([`reads_uncast`]).
/// [`erase_converted`] erases that cast with its last reader.
pub fn replace_uses(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    (converter, loc): (&TypeConverter, &Location),
    (old, uses, ty): (Value, Vec<Use<Value>>, TypeHandle),
    value: Value,
) {
    let source = cast_source(ctx, value);
    let mut left = Vec::new();
    for used in uses {
        let reader = used.user_op();
        if let Some((_, output)) = one_to_one_cast(ctx, reader) {
            recast(ctx, rewriter, (old, used), output, source);
        } else if reads_uncast(ctx, converter, reader, (old, ty), source) {
            old.replace_use_with(ctx, used, &source);
        } else {
            left.push(used);
        }
    }
    if !left.is_empty() {
        let defined = cast(ctx, rewriter, loc, source, ty);
        for used in left {
            old.replace_use_with(ctx, used, &defined);
        }
    }
    if value != source
        && let Some(unread) = value.defining_op()
        && !unread.deref(ctx).has_use()
    {
        step_past(ctx, rewriter, unread);
        rewriter.erase_operation(ctx, unread);
    }
    rewriter.mark_modified();
}

/// Erase `op`, which has converted, and each cast it was the last to read,
/// with the casts up that cast's chain.
pub fn erase_converted(ctx: &mut Context, rewriter: &mut impl Rewriter, op: Ptr<Operation>) {
    let mut unread = Vec::new();
    queue_input_casts(ctx, op, &mut unread);
    rewriter.erase_operation(ctx, op);
    while let Some(cast) = unread.pop() {
        if cast.deref(ctx).has_use() {
            continue;
        }
        queue_input_casts(ctx, cast, &mut unread);
        rewriter.erase_operation(ctx, cast);
    }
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

/// The integer `value` of width and signedness `from` resized to `to`'s
/// width at `to`'s type, an integer or a vector of them: truncated, sign-
/// or zero-extended, or itself.
pub fn resized(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    loc: &Location,
    value: Value,
    (bits, signed): (u32, bool),
    (to, ty): (u32, TypeHandle),
) -> Value {
    let op = match to.cmp(&bits) {
        Ordering::Equal => return value,
        Ordering::Less => TruncOp::new(ctx, value, ty).get_operation(),
        Ordering::Greater if signed => SExtOp::new(ctx, value, ty).get_operation(),
        Ordering::Greater => ZExtOp::new_with_nneg(ctx, value, ty, false).get_operation(),
    };
    insert(ctx, rewriter, op, loc);
    op.deref(ctx).get_result(0)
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
/// one byte for a stable address. It has no location, as it runs before
/// the op it is for: a function's first located op, its subprogram's
/// line, is its body's.
pub fn entry_storage(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    entry: Ptr<BasicBlock>,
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
    rewriter.insert_operation(ctx, alloca.get_operation());
    rewriter.insert_operation(ctx, count.get_operation());
    rewriter.set_insertion_point(point);
    alloca.get_result(ctx)
}

/// `size` bytes copied from `src` to `dest` by `llvm.memcpy`, its overload
/// named by each operand's address space, as the MIR lowering's
/// `mem_copy` copies them; nothing for none.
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
    let i64_ty = IntegerType::get(ctx, 64, Signedness::Signless).into();
    let i1_ty = IntegerType::get(ctx, 1, Signedness::Signless).into();
    let (dest_ty, src_ty) = (dest.get_type(ctx), src.get_type(ctx));
    let memcpy_ty = FuncType::get(ctx, void, vec![dest_ty, src_ty, i64_ty, i1_ty], false);
    let name = format!(
        "llvm.memcpy.p{}.p{}.i64",
        value_address_space(ctx, dest),
        value_address_space(ctx, src)
    );
    let memcpy = CallIntrinsicOp::new(
        ctx,
        StringAttr::new(name),
        memcpy_ty,
        vec![dest, src, length, volatile],
    );
    insert(ctx, rewriter, memcpy.get_operation(), loc);
}

/// The value at `address` of a value the native ABI holds as `lowered`.
///
/// As the MIR lowering's `load_from` reads it: a scalar loaded, an
/// aggregate copied into fresh storage at the start of the entry block
/// `entry` ([`copy_value`]), and a zero-sized value the `llvm.undef` of
/// its type `empty`.
pub fn load_value(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    (entry, loc): (Ptr<BasicBlock>, &Location),
    address: Value,
    lowered: &LowerTy,
    empty: TypeHandle,
) -> Value {
    match lowered {
        LowerTy::Scalar(scalar) => {
            let ty = scalar.handle(ctx);
            let load = LoadOp::new(ctx, address, ty);
            insert(ctx, rewriter, load.get_operation(), loc);
            load.get_result(ctx)
        }
        LowerTy::Aggregate { ty, layout } => {
            let storage = entry_storage(ctx, rewriter, entry, *layout);
            copy_value(ctx, rewriter, loc, (storage, address), ty, *layout);
            storage
        }
        LowerTy::ZeroSized => {
            let undef = UndefOp::new(ctx, empty);
            insert(ctx, rewriter, undef.get_operation(), loc);
            undef.get_result(ctx)
        }
    }
}

/// Store `value`, a value the native ABI holds as `lowered`, at `address`.
///
/// As the MIR lowering's `store_to` writes it: a scalar stored, an
/// aggregate copied from its storage ([`copy_value`]), and nothing for a
/// zero-sized value.
pub fn store_value(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    loc: &Location,
    value: Value,
    address: Value,
    lowered: &LowerTy,
) {
    match lowered {
        LowerTy::Scalar(_) => {
            let store = StoreOp::new(ctx, value, address);
            insert(ctx, rewriter, store.get_operation(), loc);
        }
        LowerTy::Aggregate { ty, layout } => {
            copy_value(ctx, rewriter, loc, (address, value), ty, *layout);
        }
        LowerTy::ZeroSized => {}
    }
}

/// A value of type `ty` and layout `layout` copied from `src` to `dest`,
/// as the MIR lowering's `copy_value` copies it.
///
/// A multi-lane `SIMD` value moves as one vector load and store at its
/// lane's alignment, which touches a `bool` vector's packed bytes alone,
/// as the pin's `<N x i1>` store does; any other value moves its bytes.
pub fn copy_value(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    loc: &Location,
    (dest, src): (Value, Value),
    ty: &Ty,
    layout: Layout,
) {
    let Some((dtype, width)) = multi_lane_simd(ty) else {
        mem_copy(ctx, rewriter, loc, dest, src, layout.size);
        return;
    };
    let lane = ScalarTy::of_dtype(dtype);
    let width = u32::try_from(width).unwrap_or(u32::MAX);
    let vector: TypeHandle =
        VectorType::get(ctx, lane.handle(ctx), width, VectorTypeKind::Fixed).into();
    let load = LoadOp::new(ctx, src, vector);
    load.set_alignment(ctx, scalar_bytes(lane));
    insert(ctx, rewriter, load.get_operation(), loc);
    let store = StoreOp::new(ctx, load.get_result(ctx), dest);
    store.set_alignment(ctx, scalar_bytes(lane));
    insert(ctx, rewriter, store.get_operation(), loc);
}

/// The entry block of the `llvm.func` `func`, if it has one.
pub fn entry_block(ctx: &Context, func: Ptr<Operation>) -> Option<Ptr<BasicBlock>> {
    Operation::get_op::<FuncOp>(func, ctx).and_then(|func| func.get_entry_block(ctx))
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

/// Trap with `category` when `condition`, an `i1`, holds.
///
/// A `mojito.trap_if` on it is inserted at the rewriter's insertion point.
/// `lower-control-flow` branches from it to the function's one block that
/// calls [`TRAP`] with `category`, and the caller declares [`TRAP`] in the
/// module.
pub fn trap_if(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    loc: &Location,
    condition: Value,
    category: TrapCategory,
) {
    let trap = TrapIfOp::new(ctx, condition, u32::from(category.code()));
    insert(ctx, rewriter, trap.get_operation(), loc);
}

/// The `llvm.func` enclosing `op`, if any.
pub fn enclosing_function(ctx: &Context, op: Ptr<Operation>) -> Option<Ptr<Operation>> {
    std::iter::successors(op.deref(ctx).get_parent_op(ctx), |parent| {
        parent.deref(ctx).get_parent_op(ctx)
    })
    .find(|parent| Operation::is_op::<FuncOp>(*parent, ctx))
}

/// The LLVM type of the runtime function `symbol`, by its runtime
/// contract row.
pub fn runtime_type(ctx: &Context, symbol: &str) -> TypedHandle<FuncType> {
    let signature = rt_abi::find_symbol(symbol);
    let ret = signature
        .and_then(|signature| signature.ret)
        .map_or_else(|| VoidType::get(ctx).into(), |ty| c_abi_type(ctx, ty));
    let params = signature.map_or_default(|signature| {
        signature
            .params
            .iter()
            .map(|(_, ty)| c_abi_type(ctx, *ty))
            .collect()
    });
    FuncType::get(ctx, ret, params, false)
}

/// Declare the runtime function `symbol` in `module` unless the module
/// already holds a function of that name, and return whether it did.
pub fn declare_runtime(ctx: &mut Context, module: ModuleOp, symbol: &str) -> Result<bool> {
    let func_ty = runtime_type(ctx, symbol);
    declare_function(ctx, module, symbol, func_ty)
}

/// Declare the external function `symbol` of type `func_ty` in `module`
/// unless the module already holds a function of that name, and return
/// whether it did.
pub fn declare_function(
    ctx: &mut Context,
    module: ModuleOp,
    symbol: &str,
    func_ty: TypedHandle<FuncType>,
) -> Result<bool> {
    if declares(ctx, module, symbol) {
        return Ok(false);
    }
    let name = Identifier::try_from(symbol)?;
    let func = FuncOp::new(ctx, name, func_ty);
    module.append_operation(ctx, func.get_operation(), 0);
    Ok(true)
}

/// Whether `module` holds a function named `symbol`.
pub fn declares(ctx: &Context, module: ModuleOp, symbol: &str) -> bool {
    module
        .get_body(ctx, 0)
        .deref(ctx)
        .iter(ctx)
        .filter_map(|op| Operation::get_op::<FuncOp>(op, ctx))
        .any(|func| func.get_symbol_name(ctx).to_string() == symbol)
}

/// The symbol name of the `llvm.func` `func`.
pub fn symbol_name(ctx: &Context, func: Ptr<Operation>) -> String {
    Operation::get_op::<FuncOp>(func, ctx)
        .map_or_default(|func| func.get_symbol_name(ctx).to_string())
}

/// Move the rewriter's insertion point off `op`, about to be erased, to
/// the op after it.
fn step_past(ctx: &Context, rewriter: &mut impl Rewriter, op: Ptr<Operation>) {
    if !matches!(rewriter.get_insertion_point(), OpInsertionPoint::BeforeOperation(at) if at == op)
    {
        return;
    }
    let (next, block) = (op.deref(ctx).get_next(), op.deref(ctx).get_parent_block());
    let point = next
        .map(OpInsertionPoint::BeforeOperation)
        .or_else(|| block.map(OpInsertionPoint::AtBlockEnd));
    rewriter.set_insertion_point(point.unwrap_or(OpInsertionPoint::Unset));
}

/// Add each cast that defines an operand of `op` to `queue`, once.
fn queue_input_casts(ctx: &Context, op: Ptr<Operation>, queue: &mut Vec<Ptr<Operation>>) {
    for operand in op.deref(ctx).operands() {
        if let Some(defining) = operand.defining_op()
            && Operation::is_op::<UnrealizedConversionCastOp>(defining, ctx)
            && !queue.contains(&defining)
        {
            queue.push(defining);
        }
    }
}

/// Make the cast `output` of `old`, which reads it by `used`, one of
/// `source`: `source` itself or its cast to the same type when there is one,
/// and otherwise the same op, moved to where `source` is defined.
fn recast(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    (old, used): (Value, Use<Value>),
    output: Value,
    source: Value,
) {
    let cast = used.user_op();
    let mapped = value_at(ctx, source, output.get_type(ctx));
    if mapped == Some(output) {
        return;
    }
    step_past(ctx, rewriter, cast);
    if let Some(mapped) = mapped {
        output.replace_all_uses_with(ctx, &mapped);
        rewriter.erase_operation(ctx, cast);
    } else {
        old.replace_use_with(ctx, used, &source);
        rewriter.move_operation(ctx, cast, definition_point(source));
    }
}

/// `source` at the type `ty`: itself, or the output of its cast to `ty`, if
/// it has one.
fn value_at(ctx: &Context, source: Value, ty: TypeHandle) -> Option<Value> {
    if source.get_type(ctx) == ty {
        return Some(source);
    }
    source
        .uses(ctx)
        .into_iter()
        .filter_map(|used| one_to_one_cast(ctx, used.user_op()))
        .map(|(_, output)| output)
        .find(|output| output.get_type(ctx) == ty)
}

/// Where a cast of `value` sits: after the op that defines it, or at the
/// start of the block it is an argument of.
fn definition_point(value: Value) -> OpInsertionPoint {
    match value.defining_entity() {
        DefiningEntity::Op(op) => OpInsertionPoint::AfterOperation(op),
        DefiningEntity::Block(block) => OpInsertionPoint::AtBlockStart(block),
    }
}

/// The value `value` is a cast of, or `value` itself.
fn cast_source(ctx: &Context, value: Value) -> Value {
    value
        .defining_op()
        .and_then(|op| one_to_one_cast(ctx, op))
        .map_or(value, |(input, _)| input)
}

/// The input and the output of `op`, if it is a cast of one value to one.
fn one_to_one_cast(ctx: &Context, op: Ptr<Operation>) -> Option<(Value, Value)> {
    if !Operation::is_op::<UnrealizedConversionCastOp>(op, ctx) {
        return None;
    }
    let cast = op.deref(ctx);
    (cast.get_num_operands() == 1 && cast.get_num_results() == 1)
        .then(|| (cast.get_operand(0), cast.get_result(0)))
}
