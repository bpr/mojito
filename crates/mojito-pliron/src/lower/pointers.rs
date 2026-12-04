//! Pointer indexing/dereference guards and aggregate copy/fork.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

impl FnLowering<'_> {
    /// A pointer retyped (`pop.pointer.bitcast`, a `Pointer`/`!kgen.pointer`/
    /// `!lit.ref` conversion): the one `ptr` within its address space,
    /// upstream's `addrspacecast` from one space to another.
    pub(super) fn lower_pointer_retype(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        value: Reg,
    ) -> Result<(), PlironError> {
        let space = |reg: Reg| {
            self.func
                .reg_types
                .get(&reg.0)
                .and_then(address_space_slot)
                .and_then(|space| space.known())
        };
        match (space(value), space(dest)) {
            (Some(from), Some(to)) if from != to => {
                let source = self.reg_value(ctx, value, ScalarTy::Ptr(from))?;
                let cast = AddrSpaceCastOp::new(ctx, source, ScalarTy::Ptr(to).handle(ctx));
                self.define(ctx, dest, cast.get_operation(), cast.get_result(ctx))
            }
            _ => self.lower_copy_value(ctx, dest, value, None),
        }
    }

    /// `pointer + index * sizeof(element)` as an opaque address.
    pub(super) fn pointer_element_address(
        &mut self,
        ctx: &mut Context,
        pointer: Value,
        index: Reg,
        element: &Ty,
        dest: Reg,
    ) -> Result<Value, PlironError> {
        let index_value = self.reg_value(ctx, index, ScalarTy::Int)?;
        self.pointer_offset_address(ctx, pointer, index_value, element, dest)
    }

    /// [`Self::pointer_element_address`] over an already-lowered `Int`
    /// index value.
    pub(super) fn pointer_offset_address(
        &mut self,
        ctx: &mut Context,
        pointer: Value,
        index_value: Value,
        element: &Ty,
        dest: Reg,
    ) -> Result<Value, PlironError> {
        let element_layout = self.layout.layout_of(element).map_err(|error| {
            self.unsupported_reg(format!("pointer element layout ({error})"), dest)
        })?;
        // A zero-size element access touches no memory, so it is never a
        // dangling or freed dereference — as the VM elides a field-less
        // read and upstream emits no load. The aligned sentinel a
        // zero-size `mjrt_alloc` returns is therefore never checked.
        if element_layout.size != 0 {
            self.guard_pointer_dereference(ctx, pointer, dest)?;
        }
        let size = self.uint_constant(ctx, element_layout.size);
        let bytes = MulOp::new_with_overflow_flag(ctx, index_value, size, no_overflow_flags());
        self.append(ctx, bytes.get_operation(), Some(dest));
        let i8_ty: TypeHandle = IntegerType::get(ctx, 8, Signedness::Signless).into();
        let gep = GetElementPtrOp::new(
            ctx,
            pointer,
            vec![GepIndex::Value(bytes.get_result(ctx))],
            i8_ty,
        );
        self.append(ctx, gep.get_operation(), Some(dest));
        Ok(gep.get_result(ctx))
    }

    /// `pointer` as the runtime's generic `ptr`: an address in another
    /// space goes through an `addrspacecast`.
    pub(super) fn generic_address(
        &mut self,
        ctx: &mut Context,
        pointer: Value,
        span: Reg,
    ) -> Value {
        if value_address_space(ctx, pointer) == 0 {
            return pointer;
        }
        let cast = AddrSpaceCastOp::new(ctx, pointer, ScalarTy::PTR.handle(ctx));
        self.append(ctx, cast.get_operation(), Some(span));
        cast.get_result(ctx)
    }

    /// Classify a raw-pointer dereference through the runtime allocation
    /// registry before LLVM touches the address.
    pub(super) fn guard_pointer_dereference(
        &mut self,
        ctx: &mut Context,
        pointer: Value,
        span: Reg,
    ) -> Result<(), PlironError> {
        let pointer = self.generic_address(ctx, pointer, span);
        let status_ty = self.shared.ensure_rt(ctx, "mjrt_pointer_status");
        let call = CallOp::new(
            ctx,
            CallOpCallable::Direct("mjrt_pointer_status".try_into().expect("valid identifier")),
            status_ty,
            vec![pointer],
        );
        self.append(ctx, call.get_operation(), Some(span));
        let status = call.get_result(ctx);
        let dangling = self.tag_constant(ctx, 1);
        let is_dangling = ICmpOp::new(ctx, ICmpPredicateAttr::EQ, status, dangling);
        self.append(ctx, is_dangling.get_operation(), Some(span));
        self.emit_trap_guard(
            ctx,
            is_dangling.get_result(ctx),
            TrapCategory::PointerDangling,
            span,
        )?;
        let freed = self.tag_constant(ctx, 2);
        let is_freed = ICmpOp::new(ctx, ICmpPredicateAttr::EQ, status, freed);
        self.append(ctx, is_freed.get_operation(), Some(span));
        self.emit_trap_guard(
            ctx,
            is_freed.get_result(ctx),
            TrapCategory::PointerUseAfterFree,
            span,
        )
    }

    /// An owned bit copy of an aggregate in fresh storage: a copy naming
    /// no constructor, which concrete verification admits only of a value
    /// whose copy runs no code, as upstream copies such a value.
    pub(super) fn copy_aggregate(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        ty: &Ty,
        layout: Layout,
        src_ptr: Value,
    ) {
        let storage = self.value_storage(ctx, ty, layout);
        self.copy_value(ctx, storage, src_ptr, ty, layout, dest);
        self.reg_values.insert(dest.0, storage);
    }

    /// Copy the aggregate at `src_ptr` into fresh owned storage for `dest`
    /// by running `constructor`, the copy constructor the copy names; a
    /// copy naming none copies as [`Self::copy_aggregate`].
    pub(super) fn copy_named_aggregate(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        ty: &Ty,
        layout: Layout,
        src_ptr: Value,
        constructor: Option<&str>,
    ) -> Result<(), PlironError> {
        let Some(copyinit) = constructor else {
            self.copy_aggregate(ctx, dest, ty, layout, src_ptr);
            return Ok(());
        };
        let storage = self.value_storage(ctx, ty, layout);
        self.emit_constructor_call(ctx, copyinit, storage, src_ptr, dest)?;
        self.reg_values.insert(dest.0, storage);
        Ok(())
    }

    /// Run the compiled copy or move constructor `constructor` a copy or
    /// move names, `(out self, source)`, from `src` into `dst`.
    pub(super) fn emit_constructor_call(
        &mut self,
        ctx: &mut Context,
        constructor: &str,
        dst: Value,
        src: Value,
        span: Reg,
    ) -> Result<(), PlironError> {
        let Some(signature) = self.signatures.get(constructor) else {
            return Err(
                self.unsupported_reg(format!("copy or move via uncompiled `{constructor}`"), span)
            );
        };
        if signature.outcome.is_some() {
            return Err(self.unsupported_reg(
                format!("raising copy or move constructor `{constructor}`"),
                span,
            ));
        }
        let callee: Identifier = signature
            .mangled
            .as_str()
            .try_into()
            .expect("mangled names are identifier-safe");
        let func_ty = signature.func_ty;
        // The constructor's slots are generic `ptr`s: a source or
        // destination in another address space goes through generic
        // storage, a byte copy either side of the call.
        let staged = match signature.params.get(1) {
            Some(LowerTy::Aggregate { ty, layout }) => Some((ty.clone(), *layout)),
            _ => None,
        };
        let stage = |this: &mut Self, ctx: &mut Context, value: Value| match &staged {
            Some((ty, layout)) if value_address_space(ctx, value) != 0 => {
                Some((this.value_storage(ctx, ty, *layout), ty.clone(), *layout))
            }
            _ => None,
        };
        let src = match stage(self, ctx, src) {
            Some((storage, ty, layout)) => {
                self.copy_value(ctx, storage, src, &ty, layout, span);
                storage
            }
            None => src,
        };
        let dst_stage = stage(self, ctx, dst);
        let call_dst = dst_stage.as_ref().map_or(dst, |(storage, _, _)| *storage);
        let source = match (signature.params.get(1), signature.ref_params.get(1)) {
            (Some(LowerTy::Scalar(scalar)), by_ref) if !by_ref.copied().unwrap_or(false) => {
                let handle = scalar.handle(ctx);
                let load = LoadOp::new(ctx, src, handle);
                self.append(ctx, load.get_operation(), Some(span));
                load.get_result(ctx)
            }
            _ => src,
        };
        // A by-value zero-sized slot (an empty struct's `out self` or
        // source) keeps no physical argument, as the signature lowers it.
        let operands = [call_dst, source]
            .into_iter()
            .enumerate()
            .filter(|(index, _)| {
                signature.ref_params.get(*index).copied().unwrap_or(false)
                    || !matches!(signature.params.get(*index), Some(LowerTy::ZeroSized))
            })
            .map(|(_, operand)| operand)
            .collect();
        let call = CallOp::new(ctx, CallOpCallable::Direct(callee), func_ty, operands);
        self.append(ctx, call.get_operation(), Some(span));
        if let Some((storage, ty, layout)) = dst_stage {
            self.copy_value(ctx, dst, storage, &ty, layout, span);
        }
        Ok(())
    }
}
