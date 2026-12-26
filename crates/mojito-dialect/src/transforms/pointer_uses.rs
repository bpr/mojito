//! The users of an address, by how each uses it.
//!
//! These are the use lists upstream's `SROA`, `Mem2Reg`, and `StackReuse`
//! walk from a `pop.stack_allocation` (`alloc->getUsers()`), and from the
//! GEPs, offsets, loads, and bitcasts of its address.

use pliron::context::{Context, Ptr};
use pliron::operation::Operation;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use crate::kgen::aggregate::StructExtractOp;
use crate::kgen::constant::Constant;
use crate::kgen::memory::{GepIndex, StructGepOp};
use crate::kgen::types::PointerType;
use crate::lit::pointer::RefToPointerOp;
use crate::mojito::aggregate::FieldGetOp;
use crate::mojito::memory::PointerConvertOp;
use crate::pop::array::ArrayGetOp;
use crate::pop::atomic::is_atomic_access;
use crate::pop::memory::{
    ArrayGepOp, LoadOp, PointerBitcastOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp,
    StoreOp,
};
use crate::pop::scalar::OffsetOp;
use crate::types::dyn_cast;

/// How one op uses an address.
#[derive(Debug, Clone)]
pub enum PointerUse {
    /// A `pop.load` through it.
    Load,
    /// A `pop.store` of `value` through it.
    Store { value: Value },
    /// A `kgen.struct_gep` of its field `index`, a known one.
    StructGep { index: u64 },
    /// A `pop.array_gep` of the element `index` names.
    ArrayGep { index: Value },
    /// A `pop.pointer_bitcast`, `mojito.pointer_convert`, or
    /// `lit.ref_to_pointer` of it: the same address at another pointer
    /// type, as `LowerLIT` makes a reference cast its operand.
    Bitcast,
    /// A `pop.offset` of it by `delta`.
    Offset { delta: Value },
    /// A `mojito.field_get` of its field `name`: upstream's
    /// `kgen.struct.extract` of a declared struct's field.
    Field { name: String },
    /// A `kgen.struct_extract` or `pop.array_get` of its element `index`.
    Element { index: Option<Constant> },
    /// A `pop.stack_alloc_lifetime_start` or `_end` naming it, which
    /// upstream's passes admit beside an allocation's loads and stores and
    /// erase with it: no escape.
    Lifetime,
    /// Any other use: an atomic access, a call's operand, a stored value,
    /// a terminator's.
    Other,
}

/// Each op using `value`, once per use, with how it uses it.
pub fn pointer_uses(ctx: &Context, value: Value) -> Vec<(Ptr<Operation>, PointerUse)> {
    value
        .uses(ctx)
        .into_iter()
        .map(|used| {
            let user = used.user_op();
            (user, pointer_use(ctx, user, used.find_index(ctx)))
        })
        .collect()
}

/// How `user` uses its operand `operand`, an address.
pub fn pointer_use(ctx: &Context, user: Ptr<Operation>, operand: usize) -> PointerUse {
    let operands: Vec<Value> = user.deref(ctx).operands().collect();
    let is = |found: bool, at: usize| found && operand == at;
    if Operation::is_op::<StackAllocLifetimeStartOp>(user, ctx)
        || Operation::is_op::<StackAllocLifetimeEndOp>(user, ctx)
    {
        return PointerUse::Lifetime;
    }
    let atomic = is_atomic_access(ctx, user);
    if is(Operation::is_op::<LoadOp>(user, ctx) && !atomic, 0) {
        return PointerUse::Load;
    }
    if is(Operation::is_op::<StoreOp>(user, ctx) && !atomic, 1) {
        return PointerUse::Store { value: operands[0] };
    }
    if let Some(gep) = Operation::get_op::<StructGepOp>(user, ctx) {
        return match gep.index(ctx) {
            Some(GepIndex::Known(index)) => PointerUse::StructGep { index },
            _ => PointerUse::Other,
        };
    }
    if is(Operation::is_op::<ArrayGepOp>(user, ctx), 0) {
        return PointerUse::ArrayGep { index: operands[1] };
    }
    if is(Operation::is_op::<OffsetOp>(user, ctx), 0) {
        return PointerUse::Offset { delta: operands[1] };
    }
    if Operation::is_op::<PointerBitcastOp>(user, ctx)
        || Operation::is_op::<PointerConvertOp>(user, ctx)
        || Operation::is_op::<RefToPointerOp>(user, ctx)
    {
        return PointerUse::Bitcast;
    }
    if let Some(field) = Operation::get_op::<FieldGetOp>(user, ctx) {
        return field
            .field(ctx)
            .map_or(PointerUse::Other, |name| PointerUse::Field { name });
    }
    if let Some(extract) = Operation::get_op::<StructExtractOp>(user, ctx) {
        return PointerUse::Element {
            index: extract.index(ctx),
        };
    }
    if let Some(get) = Operation::get_op::<ArrayGetOp>(user, ctx) {
        return PointerUse::Element {
            index: get.index(ctx),
        };
    }
    PointerUse::Other
}

/// The element type of the `!kgen.pointer` `value` holds.
pub fn pointee(ctx: &Context, value: Value) -> Option<TypeHandle> {
    dyn_cast::<PointerType>(ctx, value.get_type(ctx)).map(|pointer| pointer.element)
}
