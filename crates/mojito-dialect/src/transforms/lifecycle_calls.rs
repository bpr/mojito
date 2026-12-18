//! An instance's lifecycle ops lowered to their member's call: MIR's
//! `lower_drops`, `lower_copies_and_moves`, and the specializer's
//! `address_copied_values` over the register sites a lowered body holds.
//!
//! Upstream's destructor and copy/move insertion leaves a witness call at
//! each site of a type parameter's value, which its elaborator concretizes
//! into a direct call of the instance's member (`processCallOp`). A
//! lowered body keeps such a site as a lifecycle op
//! ([`crate::mojito::lifecycle`]); the elaborator names the member each
//! instance runs and lowers the op here, one function per op:
//!
//! - a `mojito.drop_reg` is the destructor's call taking the dying value
//!   as its `deinit self`, operand 0 ([`lower_drop`]);
//! - a `mojito.value_move` is the `__moveinit__`'s call taking the moved
//!   value ([`lower_move`]);
//! - a `mojito.value_copy` is the `__copyinit__`'s call taking its source
//!   as MIR's rule reads it ([`copy_source`], [`lower_copy`]), a value held
//!   in a register of a memory-only type spilled to storage the call reads
//!   ([`spill_copied_value`]);
//! - a site whose member runs no code is the value itself ([`forward`]).
//!
//! Every op made sits at the site's location, and each value it mints is
//! named after a fresh register in MIR's minting order, so the instance
//! exports to the specializer's text.

use pliron::builtin::op_interfaces::{OneOpdInterface, OneResultInterface};
use pliron::context::{Context, Ptr};
use pliron::linked_list::LinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_mir::mir::addressed_operand;
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind, lit_lowered_type};

use crate::effects::op_effects;
use crate::kgen::call::{CallOp, CallOpInterface, FuncSymbolAttr};
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::mojito::call::CallAttr;
use crate::mojito::lifecycle::{DropRegOp, ValueCopyOp, ValueMoveOp};
use crate::mojito::memory::PointerConvertOp;
use crate::pop::memory::{
    LoadOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp, StackAllocationOp, StoreOp,
};
use crate::rewriter::PatternRewriter;
use crate::types::import_type;

/// What a copy constructor's call passes for the value a
/// `mojito.value_copy` copies ([`copy_source`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopySource {
    /// The copied register itself.
    Register,
    /// The reference the copied value was loaded through.
    Reference(Value),
    /// The `!kgen.pointer` the copied value was loaded from, lent through
    /// an untracked immutable reference.
    Pointer(Value),
}

/// The call of `destructor` ending the value `op` drops, which it takes as
/// its `deinit self`, in place of `op`, as `lower_drops` writes a dying
/// register's: its `None` result has the value's span.
///
/// # Errors
///
/// When the `None` type does not import.
pub fn lower_drop(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    op: DropRegOp,
    destructor: FuncSymbolAttr,
) -> Result<CallOp> {
    let site = op.get_operation();
    let value = op.get_operand(ctx);
    let none = import_type(ctx, &Ty::none())?;
    let call = CallOp::new(ctx, destructor, plain_gap(), vec![value], vec![none]);
    rewriter.define_fresh(ctx, site, call.get_operation(), value);
    call.get_operation().insert_before(ctx, site);
    Operation::erase(site, ctx);
    Ok(call)
}

/// The call of `constructor` moving the value `op` moves, in place of
/// `op`: its result is the move's, as MIR's `value.move` naming its
/// constructor is the call initializing its register.
pub fn lower_move(
    ctx: &mut Context,
    rewriter: &PatternRewriter<'_>,
    op: ValueMoveOp,
    constructor: FuncSymbolAttr,
) -> CallOp {
    let site = op.get_operation();
    let (value, result) = (op.get_operand(ctx), op.get_result(ctx));
    let call = CallOp::new(
        ctx,
        constructor,
        plain_gap(),
        vec![value],
        vec![result.get_type(ctx)],
    );
    rewriter.replace_result(ctx, site, result, call.get_operation());
    call.get_operation().insert_before(ctx, site);
    Operation::erase(site, ctx);
    call
}

/// What MIR's `lower_copies_and_moves` passes for the value `op` copies.
///
/// A value `pop.load`ed in `op`'s block with no op that may write between
/// them passes what it was loaded through, a reference as itself and a
/// `!kgen.pointer` whose element lowers as the value does through a
/// reference to it; any other value passes its register.
pub fn copy_source(ctx: &Context, rewriter: &PatternRewriter<'_>, op: ValueCopyOp) -> CopySource {
    let value = op.get_operand(ctx);
    let Some(load) = value
        .defining_op()
        .and_then(|load| Operation::get_op::<LoadOp>(load, ctx))
    else {
        return CopySource::Register;
    };
    let load_op = load.get_operation();
    let site = op.get_operation();
    if load_op.deref(ctx).get_parent_block() != site.deref(ctx).get_parent_block() {
        return CopySource::Register;
    }
    let mut between = load_op.deref(ctx).get_next();
    while let Some(next) = between {
        if next == site {
            break;
        }
        if !op_effects(ctx, next).writes_nothing() {
            return CopySource::Register;
        }
        between = next.deref(ctx).get_next();
    }
    if between.is_none() {
        return CopySource::Register;
    }
    let pointer = load_op.deref(ctx).get_operand(0);
    let (Some(pointer_ty), Some(value_ty)) = (
        rewriter.adaptor.ty(ctx, pointer),
        rewriter.adaptor.ty(ctx, value),
    ) else {
        return CopySource::Register;
    };
    if addressed_operand(&pointer_ty, &value_ty).is_some() {
        return CopySource::Reference(pointer);
    }
    match pointer_ty.kind() {
        TyKind::KgenPointer { element, .. }
            if lit_lowered_type(element) == lit_lowered_type(&value_ty) =>
        {
            CopySource::Pointer(pointer)
        }
        _ => CopySource::Register,
    }
}

/// The call of `constructor` copying the value `op` copies from `source`,
/// in place of `op`.
///
/// The call's result is the copy's. A pointer source is lent through an
/// untracked immutable reference made before the call, whose register has
/// the copy's span.
///
/// # Errors
///
/// When the reference's type does not import.
pub fn lower_copy(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    op: ValueCopyOp,
    constructor: FuncSymbolAttr,
    source: CopySource,
) -> Result<CallOp> {
    let site = op.get_operation();
    let result = op.get_result(ctx);
    let passed = match source {
        CopySource::Register => op.get_operand(ctx),
        CopySource::Reference(reference) => reference,
        CopySource::Pointer(pointer) => {
            let element = rewriter
                .adaptor
                .ty(ctx, pointer)
                .and_then(|ty| match ty.kind() {
                    TyKind::KgenPointer { element, .. } => Some(element.clone()),
                    _ => None,
                });
            let Some(element) = element else {
                return pliron::input_err_noloc!("a copy's pointer source addresses no element");
            };
            let reference = import_type(ctx, &immutable_reference(element))?;
            let convert = PointerConvertOp::new(ctx, pointer, reference).get_operation();
            rewriter.define_fresh(ctx, site, convert, result);
            convert.insert_before(ctx, site);
            convert.deref(ctx).get_result(0)
        }
    };
    let call = CallOp::new(
        ctx,
        constructor,
        plain_gap(),
        vec![passed],
        vec![result.get_type(ctx)],
    );
    rewriter.replace_result(ctx, site, result, call.get_operation());
    call.get_operation().insert_before(ctx, site);
    Operation::erase(site, ctx);
    Ok(call)
}

/// Spill the value of type `ty` the copy constructor's `call` takes in a
/// register to fresh storage, and pass an untracked immutable reference to
/// it instead.
///
/// The specializer's `address_copied_values` does this for a memory-only
/// value. The ops are the storage's allocation, the start of its lifetime,
/// the store, and the reference, before the call, and the lifetime's end
/// after it. The reference is named before the storage, each with the
/// value's span.
///
/// # Errors
///
/// When the reference's or the storage's type does not import.
pub fn spill_copied_value(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    call: CallOp,
    ty: &Ty,
) -> Result<()> {
    let site = call.get_operation();
    let Some(&value) = call.arguments(ctx).first() else {
        return Ok(());
    };
    let reference = import_type(ctx, &immutable_reference(ty.clone()))?;
    let pointer = import_type(
        ctx,
        &Ty::kgen_pointer(ty.clone(), AddressSpaceSlot::GENERIC),
    )?;
    let allocation = StackAllocationOp::new(ctx, pointer).get_operation();
    let address = allocation.deref(ctx).get_result(0);
    let convert = PointerConvertOp::new(ctx, address, reference).get_operation();
    rewriter.define_fresh(ctx, site, convert, value);
    rewriter.define_fresh(ctx, site, allocation, value);
    let start = StackAllocLifetimeStartOp::new(ctx, vec![address]).get_operation();
    rewriter.locate_at(ctx, site, start);
    let store = StoreOp::new(ctx, value, address).get_operation();
    rewriter.locate_at(ctx, site, store);
    for made in [allocation, start, store, convert] {
        made.insert_before(ctx, site);
    }
    let position = site
        .deref(ctx)
        .operands()
        .position(|operand| operand == value)
        .unwrap_or_default();
    Operation::replace_operand(site, ctx, position, convert.deref(ctx).get_result(0));
    let end = StackAllocLifetimeEndOp::new(ctx, vec![address]).get_operation();
    rewriter.locate_at(ctx, site, end);
    end.insert_after(ctx, site);
    Ok(())
}

/// Erase the copy or move `op`, its result read as its operand, as MIR's
/// `forward_unnamed_moves` and `forward_trivial_copies` forward a site
/// whose member runs no code.
pub fn forward(ctx: &mut Context, op: Ptr<Operation>) {
    let (operand, result) = {
        let operation = op.deref(ctx);
        (operation.get_operand(0), operation.get_result(0))
    };
    result.replace_all_uses_with(ctx, &operand);
    Operation::erase(op, ctx);
}

/// The gap of a lifecycle member's call: no receiver, spread, or
/// compile-time argument, as an instance is its generator applied.
pub(crate) const fn plain_gap() -> CallAttr {
    CallAttr {
        receiver: OptionalType::Absent,
        spread: OptionalNumber::Absent,
        param_args: Vec::new(),
    }
}

/// An untracked immutable reference to `referent`, as a copy borrows its
/// source.
pub(crate) fn immutable_reference(referent: Ty) -> Ty {
    Ty::from(TyKind::Ref(RefTy {
        referent,
        origin: Origin::Untracked { mutable: false },
        mutability: Mutability::Immutable,
        address_space: AddressSpaceSlot::GENERIC,
    }))
}
