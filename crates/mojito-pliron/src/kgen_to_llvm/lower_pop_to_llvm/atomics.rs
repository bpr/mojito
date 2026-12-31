//! The atomic ops of `lower-pop-to-llvm`, each LLVM's atomic through the
//! element's address.
//!
//! An atomic `pop.load` is an `llvm.load atomic` and an atomic `pop.store`
//! an `llvm.store atomic`, each aligned to its element's width;
//! `pop.atomic_rmw` is an `llvm.atomicrmw` of the kind its combination
//! takes over its element; `pop.atomic_cmpxchg` is an `llvm.cmpxchg`,
//! whose `{ value, i1 }` pair is stored into fresh storage of its
//! `!kgen.struct` result; and `pop.fence` is an `llvm.fence`. An
//! `unordered` access lowers `monotonic` and a weak exchange strong, and a
//! load or store at `not_atomic` is the plain access it is
//! ([`super::memory`]).

use pliron::context::Context;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::Typed;
use pliron::value::Value;
use pliron_llvm::attributes::SyncScopeAttr;
use pliron_llvm::op_interfaces::AlignableOpInterface;
use pliron_llvm::ops::{
    AtomicCmpxchgOp, AtomicLoadOp, AtomicRmwOp, AtomicStoreOp, ExtractValueOp, FenceOp, StoreOp,
};

use mojito_dialect::display::source;
use mojito_dialect::kgen::types::StructType;
use mojito_dialect::mlir::AtomicOrdering;
use mojito_dialect::pop::atomic::{
    AtomicCmpxchgOp as PopAtomicCmpxchgOp, AtomicRmwOp as PopAtomicRmwOp, FenceOp as PopFenceOp,
    Ordering, ordering, syncscope,
};
use mojito_dialect::pop::memory::{LoadOp as PopLoadOp, StoreOp as PopStoreOp};
use mojito_dialect::types::dyn_cast;

use super::super::constants::spelled_attribute;
use super::super::llvm_lowering_utils::{byte_offset, entry_storage, insert};
use super::{Form, Result, Site};
use crate::lower::{
    LowerTy, ScalarTy, atomic_element, llvm_ordering, rmw_kind, scalar_bytes, sync_scope,
};

impl Site<'_, '_> {
    /// The value an atomic op computes over `operands`, `None` for a
    /// store or a fence.
    pub(super) fn lower_atomic(
        &mut self,
        ctx: &mut Context,
        operands: &[Value],
    ) -> Result<Option<Value>> {
        let scope = self.scope(ctx)?;
        if Operation::is_op::<PopFenceOp>(self.op, ctx) {
            let fence = self.ordering(ctx, ordering(ctx, self.op))?;
            let op = FenceOp::new(ctx, llvm_ordering(fence), scope).get_operation();
            insert(ctx, self.rewriter, op, &self.loc);
            return Ok(None);
        }
        if let Some(rmw) = Operation::get_op::<PopAtomicRmwOp>(self.op, ctx) {
            let [address, value] = operands else {
                return Err(self.refuse(ctx, "whose operands its form does not take"));
            };
            let Some(bin_op) = rmw.bin_op(ctx) else {
                return Err(self.refuse(ctx, "of no `bin_op`"));
            };
            let success = self.ordering(ctx, ordering(ctx, self.op))?;
            let result = self.op.deref(ctx).get_result(0);
            let scalar = self.element(ctx, result)?;
            let pointer = self.address(ctx, *address)?;
            let value = self.scalar(ctx, *value, scalar);
            let kind = rmw_kind(bin_op, scalar);
            let op = AtomicRmwOp::new(ctx, pointer, value, kind, llvm_ordering(success), scope)
                .get_operation();
            return Ok(Some(self.push(ctx, op)));
        }
        if let Some(cmpxchg) = Operation::get_op::<PopAtomicCmpxchgOp>(self.op, ctx) {
            let [address, expected, desired] = operands else {
                return Err(self.refuse(ctx, "whose operands its form does not take"));
            };
            let success = self.ordering(ctx, cmpxchg.success_ordering(ctx))?;
            let failure = self.ordering(ctx, cmpxchg.failure_ordering(ctx))?;
            let scalar = self.element(ctx, *expected)?;
            let pointer = self.address(ctx, *address)?;
            let expected = self.scalar(ctx, *expected, scalar);
            let desired = self.scalar(ctx, *desired, scalar);
            let op = AtomicCmpxchgOp::new(
                ctx,
                pointer,
                expected,
                desired,
                llvm_ordering(success),
                llvm_ordering(failure),
                scope,
            )
            .get_operation();
            let pair = self.push(ctx, op);
            return self.store_pair(ctx, pair).map(Some);
        }
        self.atomic_access(ctx, operands, scope)
    }

    /// An atomic `pop.load` or `pop.store`: at `not_atomic`, the plain
    /// access; otherwise the atomic one, aligned to its element's width.
    fn atomic_access(
        &mut self,
        ctx: &mut Context,
        operands: &[Value],
        scope: SyncScopeAttr,
    ) -> Result<Option<Value>> {
        let load = Operation::is_op::<PopLoadOp>(self.op, ctx);
        if !load && !Operation::is_op::<PopStoreOp>(self.op, ctx) {
            return Err(self.refuse(ctx, "which is no atomic op"));
        }
        let access = self.ordering(ctx, ordering(ctx, self.op))?;
        if access == AtomicOrdering::NotAtomic {
            let form = if load { Form::Load } else { Form::Store };
            return self.lower_memory(ctx, form, operands);
        }
        let access = llvm_ordering(access);
        match (load, operands) {
            (true, [address]) => {
                let result = self.op.deref(ctx).get_result(0);
                let scalar = self.element(ctx, result)?;
                let pointer = self.address(ctx, *address)?;
                let ty = scalar.handle(ctx);
                let op = AtomicLoadOp::new(ctx, pointer, ty, access, scope);
                op.set_alignment(ctx, scalar_bytes(scalar));
                Ok(Some(self.push(ctx, op.get_operation())))
            }
            (false, [value, address]) => {
                let scalar = self.element(ctx, *value)?;
                let pointer = self.address(ctx, *address)?;
                let value = self.scalar(ctx, *value, scalar);
                let op = AtomicStoreOp::new(ctx, value, pointer, access, scope);
                op.set_alignment(ctx, scalar_bytes(scalar));
                insert(ctx, self.rewriter, op.get_operation(), &self.loc);
                Ok(None)
            }
            _ => Err(self.refuse(ctx, "whose operands its form does not take")),
        }
    }

    /// The closed ordering `ordering` stands for.
    fn ordering(&self, ctx: &Context, ordering: Option<Ordering>) -> Result<AtomicOrdering> {
        let Some(ordering) = ordering else {
            return Err(self.refuse(ctx, "of no ordering"));
        };
        match ordering {
            Ordering::Known(ordering) => Ok(ordering),
            Ordering::Constant(constant) => {
                let ordering = spelled_attribute(ctx, &constant);
                Err(self.refuse(ctx, &format!("at the open ordering `{ordering}`")))
            }
        }
    }

    /// The LLVM scope of the op's `syncscope`, the system's when it has
    /// none.
    fn scope(&self, ctx: &Context) -> Result<SyncScopeAttr> {
        let scope = syncscope(ctx, self.op);
        sync_scope(ctx, scope.as_ref()).ok_or_else(|| {
            let scope = scope.map(|scope| spelled_attribute(ctx, &scope));
            self.refuse(
                ctx,
                &format!("at the scope `{}`", scope.unwrap_or_default()),
            )
        })
    }

    /// The scalar an atomic op's element `value` lowers to, an element
    /// LLVM's atomics take.
    fn element(&self, ctx: &Context, value: Value) -> Result<ScalarTy> {
        match self.lowered(ctx, value.get_type(ctx))? {
            LowerTy::Scalar(scalar) if atomic_element(scalar) => Ok(scalar),
            _ => {
                let ty = source(ctx, value.get_type(ctx));
                Err(self.refuse(ctx, &format!("of an atomic access to `{ty}`")))
            }
        }
    }

    /// A `cmpxchg`'s `{ value, i1 }` `pair` stored into fresh storage of
    /// the op's `!kgen.struct` of the value and its `!kgen.scalar<bool>`.
    fn store_pair(&mut self, ctx: &mut Context, pair: Value) -> Result<Value> {
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        let elements = dyn_cast::<StructType>(ctx, result).map(|pair| pair.0.clone());
        let Some(elements) = elements else {
            let ty = source(ctx, result);
            return Err(self.refuse(ctx, &format!("whose result `{ty}` is no pair")));
        };
        let composed = self
            .converter
            .layout()
            .struct_layout(ctx, &elements)
            .map_err(|error| self.refuse(ctx, &format!("of no layout ({error})")))?;
        let entry = self.entry(ctx)?;
        let storage = entry_storage(ctx, self.rewriter, entry, composed.layout);
        for (index, offset) in composed.offsets.iter().enumerate() {
            let position = u32::try_from(index).unwrap_or(u32::MAX);
            let extract = ExtractValueOp::new(ctx, pair, vec![position])
                .map_err(|error| self.refuse(ctx, &format!("of no pair ({error})")))?;
            let field = self.push(ctx, extract.get_operation());
            let address = byte_offset(ctx, self.rewriter, &self.loc, storage, *offset);
            let store = StoreOp::new(ctx, field, address).get_operation();
            insert(ctx, self.rewriter, store, &self.loc);
        }
        Ok(storage)
    }
}
