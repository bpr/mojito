//! Pointer indexing/dereference guards, aggregate copy/fork, `value.copy`,
//! and `select`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

impl FnLowering<'_> {
    /// `CopyValue` — materialize an owned copy of a register: scalars and
    /// compile-time literals alias (their SSA values are already owned);
    /// an aggregate runs the `constructor` the copy names, else copies its
    /// bytes.
    pub(super) fn lower_copy_value(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        value: Reg,
        constructor: Option<&str>,
    ) -> Result<(), PlironError> {
        // A literal is zero-sized: its copy is the same type.
        if self.register_literal(value).is_some() || self.register_string_literal(value).is_some() {
            return Ok(());
        }
        if let Some(bytes) = self.str_consts.get(&value.0).cloned() {
            self.str_consts.insert(dest.0, bytes);
            return Ok(());
        }
        let Some(ty) = self.func.reg_types.get(&value.0).cloned() else {
            return Err(self.unsupported_reg(format!("untyped copy source %r{}", value.0), dest));
        };
        match lower_ty(
            self.name,
            &ty,
            &self.layout,
            self.mir_declarations,
            self.reg_span(dest),
        )? {
            LowerTy::Scalar(scalar) => {
                if constructor.is_some() && ty.kind().as_non_simd_struct().is_some() {
                    return Err(self.unsupported_reg(
                        "copy of a held struct naming its constructor".into(),
                        dest,
                    ));
                }
                let copied = self.reg_value(ctx, value, scalar)?;
                self.reg_values.insert(dest.0, copied);
                Ok(())
            }
            LowerTy::Aggregate { ty, layout } => {
                let src = self.reg_ptr(ctx, value)?;
                self.copy_named_aggregate(ctx, dest, &ty, layout, src, constructor)
            }
            LowerTy::ZeroSized => {
                self.erased.insert(dest.0);
                Ok(())
            }
        }
    }

    /// `select` — one `select` over two scalar cases, or over the
    /// addresses of two aggregate cases, the chosen one then copied as a
    /// trivially register-passable value is.
    pub(super) fn lower_select(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        condition: Reg,
        yes: Reg,
        no: Reg,
    ) -> Result<(), PlironError> {
        let Some(ty) = self.func.reg_types.get(&dest.0).cloned() else {
            return Err(self.unsupported_reg("untyped select result".into(), dest));
        };
        let condition = self.reg_value(ctx, condition, ScalarTy::Bool)?;
        match lower_ty(
            self.name,
            &ty,
            &self.layout,
            self.mir_declarations,
            self.reg_span(dest),
        )? {
            LowerTy::Scalar(scalar) => {
                let yes = self.reg_value(ctx, yes, scalar)?;
                let no = self.reg_value(ctx, no, scalar)?;
                let select = SelectOp::new(ctx, condition, yes, no);
                self.define(ctx, dest, select.get_operation(), select.get_result(ctx))
            }
            LowerTy::Aggregate { ty, layout } => {
                let yes = self.reg_ptr(ctx, yes)?;
                let no = self.reg_ptr(ctx, no)?;
                let select = SelectOp::new(ctx, condition, yes, no);
                self.append(ctx, select.get_operation(), Some(dest));
                self.copy_aggregate(ctx, dest, &ty, layout, select.get_result(ctx));
                Ok(())
            }
            LowerTy::ZeroSized => {
                self.erased.insert(dest.0);
                Ok(())
            }
        }
    }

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

    /// `pointer + index * sizeof(element)` as an opaque address, the
    /// already-lowered `Int` index value `index_value` scaled. The address
    /// arithmetic checks nothing, as upstream's GEP does not: an access
    /// through the result checks `pointer` ([`Self::guard_offset_operands`]).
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
            self.offset_bases.insert(dest.0, pointer);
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

    /// Check the pointer of each `pop.offset` an address in `operands`
    /// derives from, before an instruction that may access it lowers, as
    /// the VM checks an access rather than its address arithmetic: a
    /// speculatable instruction (`speculatable`) only computes another
    /// address or reads one as an integer, so it checks nothing and a
    /// `pop.offset` hoisted out of the arm that uses it does not trap. A
    /// terminator carrying the address out of its region checks nothing
    /// either, as a stale address carried but never accessed does not trap
    /// on the VM. An offset a guard checked earlier in the block, with no
    /// call since, is not checked again. Returns the offsets the operands
    /// derive from.
    pub(super) fn guard_offset_operands(
        &mut self,
        ctx: &mut Context,
        operands: &[Reg],
        speculatable: bool,
    ) -> Result<Vec<u32>, PlironError> {
        let mut roots: Vec<u32> = operands
            .iter()
            .filter_map(|operand| self.offset_roots.get(&operand.0))
            .flatten()
            .copied()
            .collect();
        roots.sort_unstable();
        roots.dedup();
        if speculatable {
            return Ok(roots);
        }
        for &root in &roots {
            if let Some(&base) = self.offset_bases.get(&root)
                && self.checked_offsets.insert(root)
            {
                self.guard_pointer_dereference(ctx, base, Reg(root))?;
            }
        }
        Ok(roots)
    }

    /// Record the offsets each of `results` derives from once a
    /// speculatable instruction (`speculatable`) over operands deriving
    /// from `roots` defines it, when the result may hold an address, and
    /// forget any other definition's. A `pop.offset` over an element with
    /// a size is a root of its own result.
    pub(super) fn track_offset_results(
        &mut self,
        results: &[Reg],
        speculatable: bool,
        roots: &[u32],
    ) {
        for result in results {
            let mut derived = if speculatable {
                roots.to_vec()
            } else {
                Vec::new()
            };
            if self.offset_bases.contains_key(&result.0) {
                derived.push(result.0);
            }
            let holds_address = self
                .func
                .reg_types
                .get(&result.0)
                .is_none_or(|ty| !mojito_mir::mir::core::lane_type(ty));
            if derived.is_empty() || !holds_address {
                self.offset_roots.remove(&result.0);
            } else {
                self.offset_roots.insert(result.0, derived);
            }
        }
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
    /// move names, `(source) -> Self`, from `src` into `dst`.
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
        let source_param = signature.params.first().cloned();
        let source_by_ref = signature.ref_params.first().copied().unwrap_or(false);
        // The constructor's slots are generic `ptr`s: a source or
        // destination in another address space goes through generic
        // storage, a byte copy either side of the call.
        let staged = match &source_param {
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
        let source = match source_param {
            Some(LowerTy::Scalar(scalar)) if !source_by_ref => {
                let handle = scalar.handle(ctx);
                let load = LoadOp::new(ctx, src, handle);
                self.append(ctx, load.get_operation(), Some(span));
                load.get_result(ctx)
            }
            // A by-value zero-sized source keeps no physical argument, as
            // the signature lowers it.
            Some(LowerTy::ZeroSized) if !source_by_ref => {
                self.emit_initializer_into(ctx, constructor, call_dst, Vec::new(), span)?;
                if let Some((storage, ty, layout)) = dst_stage {
                    self.copy_value(ctx, dst, storage, &ty, layout, span);
                }
                return Ok(());
            }
            _ => src,
        };
        self.emit_initializer_into(ctx, constructor, call_dst, vec![source], span)?;
        if let Some((storage, ty, layout)) = dst_stage {
            self.copy_value(ctx, dst, storage, &ty, layout, span);
        }
        Ok(())
    }

    /// Call the compiled initializer `name` with the physical `operands` of
    /// its arguments, initializing the storage `dst` addresses: its
    /// `byref_result` input when it passes its result in memory, else the
    /// sret out-pointer of an aggregate result or the store of a scalar
    /// one, as upstream's `__init__` returns a register-passable value.
    pub(super) fn emit_initializer_into(
        &mut self,
        ctx: &mut Context,
        name: &str,
        dst: Value,
        mut operands: Vec<Value>,
        span: Reg,
    ) -> Result<(), PlironError> {
        let Some(signature) = self.signatures.get(name) else {
            return Err(self.unsupported_reg(format!("initializer `{name}` is not compiled"), span));
        };
        if signature.outcome.is_some() {
            return Err(self.unsupported_reg(format!("raising initializer `{name}`"), span));
        }
        let callee: Identifier = signature
            .mangled
            .as_str()
            .try_into()
            .expect("mangled names are identifier-safe");
        let func_ty = signature.func_ty;
        let returns_value = signature.returns_value;
        if signature.byref_result {
            let index = signature.params.len() - 1;
            let by_ref = signature.ref_params.get(index).copied().unwrap_or(false);
            if signature.params[index].has_slot(by_ref) {
                operands.push(dst);
            }
        } else if signature.sret.is_some() {
            operands.insert(0, dst);
        }
        let call = CallOp::new(ctx, CallOpCallable::Direct(callee), func_ty, operands);
        self.append(ctx, call.get_operation(), Some(span));
        if returns_value {
            let store = StoreOp::new(ctx, call.get_result(ctx), dst);
            self.append(ctx, store.get_operation(), Some(span));
        }
        Ok(())
    }
}
