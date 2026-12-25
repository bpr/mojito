//! An instance's lifecycle ops lowered to their member's call.
//!
//! They are the calls drop elaboration writes
//! (`LifetimeCheck::emit_destructor_calls`,
//! `LifetimeCheck::lower_copies_and_moves`) and the specializer's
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
//!   as drop elaboration reads it ([`copy_source`], [`lower_copy`]), a value held
//!   in a register of a memory-only type spilled to storage the call reads
//!   ([`spill_copied_value`]);
//! - a site whose member runs no code is the value itself ([`forward`]);
//! - a `kgen.call_param` of `Deinitable.__deinit__`'s witness, upstream's
//!   destructor call through a bound, mints the index constant its folded
//!   destroy reads ([`fold_destroy_witness`]), then is its destructor's
//!   `kgen.call` on the reference or on the element read through it, or
//!   `none`, as upstream's `concretizeCallee` makes it the member's call
//!   ([`lower_destroy`]).
//!
//! Every op made sits at the site's location, and each value it mints is
//! named after a fresh register in MIR's minting order, so the instance
//! exports to the specializer's text.

use pliron::builtin::op_interfaces::{OneOpdInterface, OneResultInterface};
use pliron::context::{Context, Ptr};
use pliron::linked_list::LinkedList;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_ir::Const;
use mojito_ir::call_bindings::addressed_operand;
use mojito_ir::consumes::is_destroy_requirement;

use mojito_checked::declarations::Declarations;
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::types::{AddressSpaceSlot, Ty, TyArg, TyKind, is_symbolic, lit_lowered_type};

use crate::effects::op_effects;
use crate::fold::materialize_constant;
use crate::kgen::call::{CallOp, CallOpInterface, CallParamOp, FuncSymbolAttr, RaiseEdgeInterface};
use crate::kgen::constant::{ParamConstantOp, export_constant};
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::kgen::types::NoneType;
use crate::lit::types::RefType;
use crate::mojito::call::CallAttr;
use crate::mojito::constant::SourceSitesAttr;
use crate::mojito::lifecycle::{DestroyOp, DropRegOp, ValueCopyOp, ValueMoveOp};
use crate::mojito::memory::PointerConvertOp;
use crate::pop::memory::{
    LoadOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp, StackAllocationOp, StoreOp,
};
use crate::rewriter::PatternRewriter;
use crate::transforms::callees::declared_signature;
use crate::types::{ExportContext, export_type, import_ty_args, import_type, read};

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

/// What a destroy through `Deinitable.__deinit__`'s witness lowers to
/// ([`lower_destroy`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destroy {
    /// The call of `destructor`, on the reference or, `reading`, on the
    /// element read through it.
    Call {
        destructor: FuncSymbolAttr,
        reading: bool,
    },
    /// `none`: destroying the element runs no code.
    Nothing,
    /// The element read through the reference and dropped, then `none`.
    ReadAndDrop,
}

/// What [`lower_destroy`] made of a destroy: the destructor's call, or the
/// drop of the element it read.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LoweredDestroy {
    Call(CallOp),
    Nothing,
    Drop(DropRegOp),
}

/// The call of `destructor` ending the value `op` drops, which it takes as
/// its `deinit self`, in place of `op`, as drop elaboration writes a dying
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
    SourceSitesAttr::pass_call_site(ctx, site, call.get_operation());
    call.get_operation().insert_before(ctx, site);
    Operation::erase(site, ctx);
    Ok(call)
}

/// The call of `destructor` ending the slot or place `op` destroys, in
/// place of `op`, as drop elaboration writes a dying slot's or part's.
///
/// First comes `receiver`, the op handing the call its `deinit self` (a
/// forwarding load of a register-passable value, or a mutable reference to
/// a memory-only one's storage), its result with the span `span`, then the
/// call, its `None` result with the receiver's span.
///
/// # Errors
///
/// When the `None` type does not import.
pub fn lower_destroy_death(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    op: DestroyOp,
    destructor: FuncSymbolAttr,
    (receiver, span): (Ptr<Operation>, Location),
) -> Result<CallOp> {
    let site = op.get_operation();
    let value = rewriter.define_spanned(ctx, site, receiver, span);
    receiver.insert_before(ctx, site);
    let none = import_type(ctx, &Ty::none())?;
    let call = CallOp::new(ctx, destructor, plain_gap(), vec![value], vec![none]);
    rewriter.define_fresh(ctx, site, call.get_operation(), value);
    SourceSitesAttr::pass_call_site(ctx, site, call.get_operation());
    call.get_operation().insert_before(ctx, site);
    Operation::erase(site, ctx);
    Ok(call)
}

/// The `kgen.call_param` of `Deinitable.__deinit__`'s witness `op` is,
/// upstream's destructor call through a bound; `None` for any other op.
pub fn destroy_witness(ctx: &Context, op: Ptr<Operation>) -> Option<CallParamOp> {
    Operation::get_op::<CallParamOp>(op, ctx).filter(|call| {
        call.callee(ctx)
            .is_some_and(|witness| is_destroy_requirement(&witness.witness_name))
    })
}

/// Mint, right before the destroy witness call `call`, the `Int` 0 the
/// destroy it folds to reads as its index, its register's span the call
/// result's.
///
/// # Errors
///
/// When `call` has no result, or the `Int` type does not import.
pub fn fold_destroy_witness(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    call: CallParamOp,
) -> Result<()> {
    let site = call.get_operation();
    let Some(result) = call.value_result(ctx) else {
        return pliron::input_err_noloc!("a destroy witness call without its result");
    };
    let int = import_type(ctx, &Ty::int())?;
    let mut made = Vec::new();
    materialize_constant(ctx, &Const::Int(0), int, &mut |_, op| made.push(op))?;
    let [constant] = made[..] else {
        return pliron::input_err_noloc!("an `Int` constant made of several ops");
    };
    rewriter.define_fresh(ctx, site, constant, result);
    constant.insert_before(ctx, site);
    Ok(())
}

/// Whether `op` is the index constant [`fold_destroy_witness`] minted for
/// the destroy witness call at a closed type right after it.
///
/// It is the `Int` 0 the folded destroy reads as its index between the
/// inliner's binding and `name_spliced_lifecycles`, so only the inliner's
/// sweep, over the constants its own run minted, counts it as read.
/// Outside that window nothing reads it, and the constant left once the
/// destroy is lowered is dead (R3142).
///
/// # Errors
///
/// When the constant or the witness's type does not export.
pub fn is_destroy_index(ctx: &Context, params: &ExportContext, op: Ptr<Operation>) -> Result<bool> {
    let Some(constant) =
        Operation::get_op::<ParamConstantOp>(op, ctx).and_then(|constant| constant.constant(ctx))
    else {
        return Ok(false);
    };
    let Some(witness) = op
        .deref(ctx)
        .get_next()
        .and_then(|next| destroy_witness(ctx, next))
        .and_then(|call| call.callee(ctx))
    else {
        return Ok(false);
    };
    Ok(
        matches!(export_constant(ctx, params, &constant)?, Const::Int(0))
            && !is_symbolic(&export_type(ctx, params, witness.type_value)?),
    )
}

/// The destroy `call` lowered as `destroy` says, in its place.
///
/// `call` is a `kgen.call_param` of `Deinitable.__deinit__`'s witness on
/// the reference to its element. A destructor's call takes the call's
/// result. A read of the element through the reference is a `pop.load`, its
/// register minted with the result's span. `none` stands for the result where no call is made, after
/// the read element's drop.
///
/// # Errors
///
/// When the receiver is no `!lit.ref`, or the call has no witness or
/// result.
pub fn lower_destroy(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    call: CallParamOp,
    destroy: Destroy,
) -> Result<LoweredDestroy> {
    let site = call.get_operation();
    let (Some(witness), Some(result), Some(operands)) = (
        call.callee(ctx),
        call.value_result(ctx),
        call.call_operands(ctx),
    ) else {
        return pliron::input_err_noloc!("a destroy witness call without its witness or result");
    };
    let Some(reference) = operands
        .leading
        .filter(|reference| read::<RefType>(ctx, reference.get_type(ctx)).is_some())
    else {
        return pliron::input_err_noloc!("a destroy witness call whose receiver is no reference");
    };
    let read_element = |ctx: &mut Context, rewriter: &mut PatternRewriter<'_>| {
        let load = LoadOp::new(ctx, reference, witness.type_value).get_operation();
        rewriter.define_fresh(ctx, site, load, result);
        load.insert_before(ctx, site);
        load.deref(ctx).get_result(0)
    };
    let lowered = match destroy {
        Destroy::Call {
            destructor,
            reading,
        } => {
            let receiver = if reading {
                read_element(ctx, rewriter)
            } else {
                reference
            };
            let call = CallOp::new(
                ctx,
                destructor,
                plain_gap(),
                vec![receiver],
                vec![result.get_type(ctx)],
            );
            rewriter.replace_result(ctx, site, result, call.get_operation());
            SourceSitesAttr::pass_call_site(ctx, site, call.get_operation());
            call.get_operation().insert_before(ctx, site);
            LoweredDestroy::Call(call)
        }
        Destroy::Nothing | Destroy::ReadAndDrop => {
            let drop = (destroy == Destroy::ReadAndDrop).then(|| {
                let value = read_element(ctx, rewriter);
                let drop = DropRegOp::new(ctx, value);
                rewriter.locate_at(ctx, site, drop.get_operation());
                drop.get_operation().insert_before(ctx, site);
                drop
            });
            let mut made = Vec::new();
            materialize_constant(ctx, &Const::None, result.get_type(ctx), &mut |_, op| {
                made.push(op);
            })?;
            let [none] = made[..] else {
                return pliron::input_err_noloc!("a `None` constant made of several ops");
            };
            rewriter.replace_result(ctx, site, result, none);
            none.insert_before(ctx, site);
            drop.map_or(LoweredDestroy::Nothing, LoweredDestroy::Drop)
        }
    };
    Operation::erase(site, ctx);
    Ok(lowered)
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
    SourceSitesAttr::pass_call_site(ctx, site, call.get_operation());
    call.get_operation().insert_before(ctx, site);
    Operation::erase(site, ctx);
    call
}

/// The callee attribute of a call of the member instance `instance`, which
/// takes its instance's type once the elaborator rebuilds the module.
pub fn member_symbol(ctx: &Context, instance: &str) -> FuncSymbolAttr {
    FuncSymbolAttr {
        symbol: instance.to_string(),
        arguments: Vec::new(),
        signature: NoneType::get(ctx).into(),
    }
}

/// What a copy constructor's call passes for the value `op` copies.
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
    SourceSitesAttr::pass_call_site(ctx, site, call.get_operation());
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
    spill_first_argument(ctx, rewriter, call, ty, Mutability::Immutable)
}

/// Spill the `deinit` receiver of type `ty` the method's `call` takes in a
/// register to fresh storage, and pass an untracked mutable reference to it.
///
/// The receiver is the owned value a call through the method's value
/// passed, and upstream's call consumes the storage its `DeinitMem` operand
/// names. The specializer's `address_deinit_receiver` does this for a memory-only
/// value. The ops are [`spill_copied_value`]'s but the lifetime's end: the
/// call ends the storage.
///
/// # Errors
///
/// When the reference's or the storage's type does not import.
pub fn spill_deinit_receiver(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    call: CallOp,
    ty: &Ty,
) -> Result<()> {
    spill_first_argument(ctx, rewriter, call, ty, Mutability::Mutable)
}

/// Erase the copy or move `op`, its result read as its operand: a site
/// whose member runs no code, as upstream's elaborated trivial copy or move
/// is the value itself.
pub fn forward(ctx: &mut Context, op: Ptr<Operation>) {
    let (operand, result) = {
        let operation = op.deref(ctx);
        (operation.get_operand(0), operation.get_result(0))
    };
    result.replace_all_uses_with(ctx, &operand);
    Operation::erase(op, ctx);
}

/// The lifecycle member `symbol` as a call's callee, typed by its
/// declaration and passing `arguments`.
///
/// # Errors
///
/// When no declaration declares `symbol`, or an argument does not import.
pub(crate) fn lifecycle_member(
    ctx: &Context,
    declarations: &Declarations,
    symbol: &str,
    arguments: &[TyArg],
) -> Result<FuncSymbolAttr> {
    let Some(signature) = declared_signature(ctx, declarations, symbol)? else {
        return pliron::input_err_noloc!(
            "a lifecycle site names `{symbol}`, which no declaration declares"
        );
    };
    Ok(FuncSymbolAttr {
        symbol: symbol.to_string(),
        arguments: import_ty_args(ctx, arguments)?,
        signature,
    })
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

/// Spill the first argument of `call`, of type `ty`, to fresh storage and
/// pass an untracked reference of `mutability` to it: an immutable one, a
/// copy's source, whose storage ends after the call; a mutable one, a
/// `deinit` receiver, whose storage the call ends.
fn spill_first_argument(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    call: CallOp,
    ty: &Ty,
    mutability: Mutability,
) -> Result<()> {
    let site = call.get_operation();
    let Some(&value) = call.arguments(ctx).first() else {
        return Ok(());
    };
    let consumed = mutability == Mutability::Mutable;
    let reference = import_type(
        ctx,
        &Ty::from(TyKind::Ref(RefTy {
            referent: ty.clone(),
            origin: Origin::Untracked { mutable: consumed },
            mutability,
            address_space: AddressSpaceSlot::GENERIC,
        })),
    )?;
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
    let borrowed = convert.deref(ctx).get_result(0);
    Operation::replace_operand(site, ctx, position, borrowed);
    if !consumed {
        let end = StackAllocLifetimeEndOp::new(ctx, vec![address]).get_operation();
        rewriter.locate_at(ctx, site, end);
        end.insert_after(ctx, site);
    }
    Ok(())
}
