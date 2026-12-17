//! The variant ops of `lower-kgen-to-llvm`, and the `mojito.variant_tag`,
//! `mojito.variant_take`, and `mojito.variant_copy` gaps, each as the MIR
//! lowering lowers the MIR form it stands for (`lower/variants.rs`): a
//! `!kgen.variant` is storage holding its `i32` tag at offset 0 and its
//! payload past it, laid out by the native ABI.
//!
//! - `kgen.variant_create` is fresh storage of its tag and its payload, an
//!   aggregate payload moved in by the `__moveinit__` it names, when the
//!   module defines it, and by its bytes otherwise.
//! - `kgen.variant_is` compares the tag, and `mojito.variant_tag` is the
//!   tag as an `Int`.
//! - `kgen.variant_get` traps through `mjrt_trap` on another tag and reads
//!   the payload, and `mojito.variant_take` reads it whatever the tag.
//! - `mojito.variant_copy` is fresh storage of its tag and a copy of its
//!   operand's payload, by the `__copyinit__` it names or by its bytes.

use pliron::builtin::op_interfaces::{CallOpCallable, OneResultInterface};
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron_llvm::attributes::ICmpPredicateAttr;
use pliron_llvm::op_interfaces::CastOpWithNNegInterface;
use pliron_llvm::ops::{CallOp, ICmpOp, LoadOp, StoreOp, ZExtOp};

use mojito_dialect::kgen::memory::{GepIndex, gep_index};
use mojito_dialect::kgen::variant::{VariantCreateOp, VariantGetOp, VariantIsOp};
use mojito_dialect::mojito::variant::{VariantCopyOp, VariantTagOp, VariantTakeOp, constructor};
use mojito_native::native::layout::VariantLayout;
use mojito_types::types::{Ty, TyKind};

use super::super::llvm_lowering_utils::{
    byte_offset, copy_value, entry_storage, insert, integer, store_value, trap_if,
};
use super::aggregates::AggregateSite;
use super::drops::passed_from;
use crate::TrapCategory;
use crate::lower::{LowerTy, ScalarTy};

/// Whether `op` is one of the variant ops or gaps the pass converts.
pub(super) fn is_variant(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<VariantCreateOp>(op, ctx)
        || Operation::is_op::<VariantIsOp>(op, ctx)
        || Operation::is_op::<VariantGetOp>(op, ctx)
        || Operation::is_op::<VariantTagOp>(op, ctx)
        || Operation::is_op::<VariantTakeOp>(op, ctx)
        || Operation::is_op::<VariantCopyOp>(op, ctx)
}

impl AggregateSite<'_, '_> {
    /// The value the variant op or gap computes from `operands`.
    pub(super) fn variant(&mut self, ctx: &mut Context, operands: &[Value]) -> Result<Value> {
        let [operand] = operands else {
            return Err(self.refuse(ctx, "which takes one operand"));
        };
        if Operation::is_op::<VariantCreateOp>(self.op, ctx) {
            return self.variant_create(ctx, *operand);
        }
        let (alternatives, layout) = self.variant_shape(ctx, operand.get_type(ctx))?;
        let storage = self.operand(ctx, *operand)?;
        if Operation::is_op::<VariantTagOp>(self.op, ctx) {
            let tag = self.load_tag(ctx, storage);
            let int = ScalarTy::Int.handle(ctx);
            let wide = ZExtOp::new_with_nneg(ctx, tag, int, false).get_operation();
            return Ok(self.push(ctx, wide));
        }
        let (index, selected) = self.selected(ctx, &alternatives)?;
        if Operation::is_op::<VariantIsOp>(self.op, ctx) {
            return Ok(self.compare_tag(ctx, storage, index, ICmpPredicateAttr::EQ));
        }
        if Operation::is_op::<VariantCopyOp>(self.op, ctx) {
            return self.variant_copy(ctx, storage, (index, selected), layout);
        }
        if Operation::is_op::<VariantGetOp>(self.op, ctx) {
            let mismatch = self.compare_tag(ctx, storage, index, ICmpPredicateAttr::NE);
            let category = TrapCategory::VariantTagMismatch;
            trap_if(ctx, self.rewriter, &self.loc, mismatch, category)?;
            self.pass.traps.set(true);
        }
        self.read_at(ctx, *operand, layout.payload_offset, selected)
    }

    /// `kgen.variant_create` of `payload`, as the MIR lowering's
    /// `lower_make_variant`.
    fn variant_create(&mut self, ctx: &mut Context, payload: Value) -> Result<Value> {
        let (alternatives, layout) = self.variant_shape(ctx, self.result_type(ctx))?;
        let (index, selected) = self.selected(ctx, &alternatives)?;
        let lowered = self.lowered(selected)?;
        let storage = self.tagged_storage(ctx, index, layout);
        let address = self.payload_address(ctx, storage, layout);
        let value = self.operand(ctx, payload)?;
        let moved_by = constructor(ctx, self.op)
            .map(|member| member.symbol)
            .filter(|member| self.pass.abis.contains_key(member));
        match (&lowered, moved_by) {
            (LowerTy::Aggregate { .. }, Some(member)) => {
                self.construct(ctx, &member, address, value)?;
            }
            _ => store_value(ctx, self.rewriter, &self.loc, value, address, &lowered),
        }
        Ok(storage)
    }

    /// `mojito.variant_copy` of the variant at `source`, holding the
    /// alternative `selected` at `index`, as the MIR lowering's
    /// `lower_variant_copy`.
    fn variant_copy(
        &mut self,
        ctx: &mut Context,
        source: Value,
        (index, selected): (u32, &Ty),
        layout: VariantLayout,
    ) -> Result<Value> {
        let storage = self.tagged_storage(ctx, index, layout);
        let source = self.payload_address(ctx, source, layout);
        let address = self.payload_address(ctx, storage, layout);
        if let Some(member) = constructor(ctx, self.op) {
            self.construct(ctx, &member.symbol, address, source)?;
            return Ok(storage);
        }
        let payload = self.pass.converter.layout().layout_of(selected);
        let payload = payload.map_err(|error| {
            self.refuse(ctx, &format!("over `{selected}`, of no layout ({error})"))
        })?;
        copy_value(
            ctx,
            self.rewriter,
            &self.loc,
            (address, source),
            selected,
            payload,
        );
        Ok(storage)
    }

    /// Run the copy or move constructor `member`, `(source) -> Self`, from
    /// the value at `source` into the storage at `dest`, as the MIR
    /// lowering's `emit_constructor_call`: its result written through its
    /// `byref_result` parameter or sret pointer, or stored when it returns
    /// a scalar. A variant's storage is in the generic address space, so
    /// neither address is staged.
    fn construct(
        &mut self,
        ctx: &mut Context,
        member: &str,
        dest: Value,
        source: Value,
    ) -> Result<()> {
        let pass = self.pass;
        let Some(abi) = pass.abis.get(member) else {
            return Err(self.refuse(
                ctx,
                &format!("running `{member}`, which the module defines no `kgen.func` for"),
            ));
        };
        let signature = &abi.signature;
        if signature.outcome.is_some() {
            return Err(self.refuse(ctx, &format!("running the raising `{member}`")));
        }
        let mut operands = passed_from(ctx, self.rewriter, &self.loc, signature, source);
        if signature.byref_result {
            let by_reference = signature.ref_params.last().copied().unwrap_or(false);
            if signature
                .params
                .last()
                .is_some_and(|result| result.has_slot(by_reference))
            {
                operands.push(dest);
            }
        } else if signature.sret.is_some() {
            operands.insert(0, dest);
        }
        let callee = Identifier::try_from(signature.mangled.as_str())?;
        let call = CallOp::new(
            ctx,
            CallOpCallable::Direct(callee),
            signature.func_ty,
            operands,
        );
        insert(ctx, self.rewriter, call.get_operation(), &self.loc);
        if signature.returns_value {
            let store = StoreOp::new(ctx, call.get_result(ctx), dest);
            insert(ctx, self.rewriter, store.get_operation(), &self.loc);
        }
        Ok(())
    }

    /// Fresh storage of a variant laid out as `layout`, holding the tag
    /// `index`.
    fn tagged_storage(&mut self, ctx: &mut Context, index: u32, layout: VariantLayout) -> Value {
        let storage = entry_storage(ctx, self.rewriter, self.entry, &self.loc, layout.layout);
        let tag = integer(ctx, self.rewriter, &self.loc, 32, u64::from(index));
        let store = StoreOp::new(ctx, tag, storage);
        insert(ctx, self.rewriter, store.get_operation(), &self.loc);
        storage
    }

    /// The address of the payload of the variant at `storage`.
    fn payload_address(
        &mut self,
        ctx: &mut Context,
        storage: Value,
        layout: VariantLayout,
    ) -> Value {
        let offset = layout.payload_offset;
        byte_offset(ctx, self.rewriter, &self.loc, storage, offset)
    }

    /// The `i1` comparing the tag of the variant at `storage` with `index`.
    fn compare_tag(
        &mut self,
        ctx: &mut Context,
        storage: Value,
        index: u32,
        predicate: ICmpPredicateAttr,
    ) -> Value {
        let tag = self.load_tag(ctx, storage);
        let expected = integer(ctx, self.rewriter, &self.loc, 32, u64::from(index));
        let compare = ICmpOp::new(ctx, predicate, tag, expected).get_operation();
        self.push(ctx, compare)
    }

    /// The `i32` tag of the variant at `storage`.
    fn load_tag(&mut self, ctx: &mut Context, storage: Value) -> Value {
        let ty: TypeHandle = IntegerType::get(ctx, 32, Signedness::Signless).into();
        let load = LoadOp::new(ctx, storage, ty).get_operation();
        self.push(ctx, load)
    }

    /// The alternative the op's index selects of `alternatives`, with its
    /// tag.
    fn selected<'t>(&self, ctx: &Context, alternatives: &'t [Ty]) -> Result<(u32, &'t Ty)> {
        let Some(GepIndex::Known(index)) = gep_index(ctx, self.op) else {
            return Err(self.refuse(ctx, "of a symbolic alternative, which elaboration closes"));
        };
        u32::try_from(index)
            .ok()
            .and_then(|tag| {
                alternatives
                    .get(tag as usize)
                    .map(|selected| (tag, selected))
            })
            .ok_or_else(|| self.refuse(ctx, &format!("of the absent alternative {index}")))
    }

    /// The alternatives and layout of the `!kgen.variant` dialect type
    /// `ty`.
    fn variant_shape(&self, ctx: &Context, ty: TypeHandle) -> Result<(Vec<Ty>, VariantLayout)> {
        let ty = self.pass.converter.ty(ctx, ty)?;
        let TyKind::Variant(alternatives) = ty.kind() else {
            return Err(self.refuse(ctx, &format!("of `{ty}`, which is no `!kgen.variant`")));
        };
        self.pass
            .converter
            .layout()
            .variant_layout(alternatives)
            .map(|layout| (alternatives.clone(), layout))
            .map_err(|error| self.refuse(ctx, &format!("of no layout ({error})")))
    }
}
