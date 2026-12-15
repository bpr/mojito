//! Error-path plumbing: traces, error allocations, raise edges, the
//! propagate block, and `raise` lowering.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;

impl FnLowering<'_> {
    /// `mjrt_trace(kind, data, len)` — one ordered lifecycle event (test
    /// lane only; callers guard on `trace_lifecycle`).
    pub(super) fn emit_trace(&mut self, ctx: &mut Context, kind: u32, data: Value, len: Value) {
        let trace_ty = self.shared.ensure_rt(ctx, "mjrt_trace");
        let kind_value = self.tag_constant(ctx, kind);
        let call = CallOp::new(
            ctx,
            CallOpCallable::Direct("mjrt_trace".try_into().expect("valid identifier")),
            trace_ty,
            vec![kind_value, data, len],
        );
        self.append(ctx, call.get_operation(), None);
    }

    /// A lifecycle event with a compile-time payload (a type name).
    pub(super) fn emit_trace_text(&mut self, ctx: &mut Context, kind: u32, text: &str) {
        // Lifecycle events name types as the VM logs them: both run the
        // elaborator's concrete MIR, so a struct is its instance name
        // (`Array$mono$TUInt8$V65`).
        let global = self.shared.intern_string(ctx, text.as_bytes());
        let data = self.global_address(ctx, &global, Reg(u32::MAX));
        let len = self.uint_constant(ctx, text.len() as u64);
        self.emit_trace(ctx, kind, data, len);
    }

    /// A lifecycle event carrying the message of the `MjError` at `storage`.
    pub(super) fn emit_trace_error(&mut self, ctx: &mut Context, kind: u32, storage: Value) {
        let (data, size) = self.nominal_string_parts(ctx, storage, Reg(u32::MAX));
        self.emit_trace(ctx, kind, data, size);
    }

    /// The entry-block `MjError` staging slot of the error a raise out of
    /// the function hands out: the storage of its error allocation
    /// ([`mojito_mir::mir::MirFunction::error_slot`]). An allocation
    /// holding an `Error` (or a String) is that storage itself, as a
    /// `try`'s is, so a load of it — a `finally` that swallows the pending
    /// error destroys it field by field — sees what the raise staged; only
    /// a typed error's allocation, of no fields, stages apart.
    pub(super) fn ensure_err_slot(&mut self, ctx: &mut Context) -> Value {
        if let Some(slot) = self.err_slot {
            return slot;
        }
        let slot = match self.func.error_slot.and_then(ErrorSlot::address) {
            Some(allocation) if self.holds_message(allocation) => self
                .reg_values
                .get(&allocation.0)
                .copied()
                .unwrap_or_else(|| self.entry_alloca(ctx, 24, 8)),
            _ => self.entry_alloca(ctx, 24, 8),
        };
        self.err_slot = Some(slot);
        slot
    }

    /// The per-function propagate block of a raising function: move the
    /// staged error into the outcome's error slot, tag the outcome, and
    /// return. Each raise edge's own drops destroyed what it held before
    /// reaching it. A `raises Never` function has the nonraising ABI, and
    /// its propagate block, which no raise reaches, is unreachable.
    pub(super) fn ensure_propagate_block(
        &mut self,
        ctx: &mut Context,
    ) -> Result<Ptr<BasicBlock>, PlironError> {
        if let Some(block) = self.propagate_block {
            return Ok(block);
        }
        let outcome = self.signatures[self.name].outcome.clone();
        if outcome.is_none() && !self.signature.raises() {
            return Err(self.unsupported(
                "raise propagation out of a nonraising function".into(),
                None,
            ));
        }
        let region = self.region.expect("lowering is inside a function");
        let block = BasicBlock::new(ctx, None, vec![]);
        block.insert_at_back(region, ctx);
        let saved = self.current;
        self.current = Some(block);
        let Some(outcome) = outcome else {
            let unreachable = UnreachableOp::new(ctx);
            self.append(ctx, unreachable.get_operation(), None);
            self.current = saved;
            self.propagate_block = Some(block);
            return Ok(block);
        };
        let outcome_ptr = self
            .outcome_ptr
            .expect("raising functions receive an outcome pointer");
        let err_slot = self.ensure_err_slot(ctx);
        let err_address = self.offset_address(ctx, outcome_ptr, outcome.err_offset);
        self.mem_copy(ctx, err_address, err_slot, 24, Reg(u32::MAX));
        let tag = self.tag_constant(ctx, mojito_native::native::rt_abi::MJ_TAG_ERR);
        let store = StoreOp::new(ctx, tag, outcome_ptr);
        self.append(ctx, store.get_operation(), None);
        let ret = ReturnOp::new(ctx, None);
        self.append(ctx, ret.get_operation(), None);
        self.current = saved;
        self.propagate_block = Some(block);
        Ok(block)
    }

    /// Materialize the register a `raise` names as an owned `MjError` in
    /// `storage`: a compile-time message is a static String over its
    /// interned bytes, a runtime string copies into an owned buffer (freeing
    /// one the raise consumes), a String register MIR owns (which the raise
    /// consumes) moves, any other nominal String copies its bytes, and an
    /// error value moves.
    pub(super) fn store_error_into(
        &mut self,
        ctx: &mut Context,
        storage: Value,
        src: Reg,
    ) -> Result<(), PlironError> {
        if let Some(descriptor) = self.str_runtime.get(&src.0).copied() {
            self.store_owned_string_copy(ctx, storage, descriptor.data, descriptor.len, src);
            if descriptor.owned {
                self.emit_free(ctx, descriptor.data);
            }
            return Ok(());
        }
        if let Some(bytes) = self.string_constant(src) {
            self.store_static_message(ctx, storage, &bytes, src);
            return Ok(());
        }
        match self.func.reg_types.get(&src.0).map(Ty::kind) {
            Some(struct_ty)
                if let Some((name, _)) = struct_ty.as_non_simd_struct()
                    && mojito_symbol::symbol::is_stdlib_string_struct(name) =>
            {
                let ptr = self.reg_ptr(ctx, src)?;
                if self.mir_owned.contains(&src.0) {
                    // An owned register the raise consumes moves, in any
                    // form: its three words, as the `Error` arm moves.
                    self.mem_copy(ctx, storage, ptr, 24, src);
                } else {
                    let (data, size) = self.nominal_string_parts(ctx, ptr, src);
                    self.store_owned_string_copy(ctx, storage, data, size, src);
                }
                Ok(())
            }
            Some(kind) if kind.is_error() => {
                let ptr = self.reg_ptr(ctx, src)?;
                self.mem_copy(ctx, storage, ptr, 24, src);
                Ok(())
            }
            // A nullary error struct (`raise StopIteration()`) carries no
            // runtime payload; its owned message is the VM's `Display` of the
            // value, `Name()`. Structs with fields keep rejecting: their
            // display embeds runtime field values.
            Some(struct_ty)
                if let Some((name, _)) = struct_ty.as_non_simd_struct()
                    && self
                        .layout
                        .layout_of(&self.func.reg_types[&src.0])
                        .is_ok_and(|layout| layout.size == 0) =>
            {
                let message = format!("{name}()").into_bytes();
                self.store_static_message(ctx, storage, &message, src);
                Ok(())
            }
            _ => Err(self.unsupported_reg(format!("raised value in register %r{}", src.0), src)),
        }
    }

    /// `base + offset`, skipping the GEP for offset 0.
    pub(super) fn offset_address(&mut self, ctx: &mut Context, base: Value, offset: u64) -> Value {
        if offset == 0 {
            base
        } else {
            self.gep_byte_unspanned(ctx, base, offset)
        }
    }

    /// Emit the i32 tag constant of a tagged outcome.
    pub(super) fn tag_constant(&mut self, ctx: &mut Context, tag: u32) -> Value {
        let i32_int = IntegerType::get(ctx, 32, Signedness::Signless);
        let attr = IntegerAttr::new(i32_int, APInt::from_u64(u64::from(tag), bw(32)));
        let op = ConstantOp::new(ctx, Box::new(attr));
        self.append(ctx, op.get_operation(), None);
        op.get_result(ctx)
    }

    /// A `lit.error_return`: jump to the raising function's propagate
    /// block, the raise having stored its error into the function's error
    /// allocation first ([`Self::stage_error`]).
    pub(super) fn lower_error_return(&mut self, ctx: &mut Context) -> Result<(), PlironError> {
        let target = self.ensure_propagate_block(ctx)?;
        let jump = BrOp::new(ctx, target, Vec::new());
        self.append(ctx, jump.get_operation(), None);
        Ok(())
    }

    /// A `try.raise`: jump to the landing block of handler `handler` of
    /// the `try` labelled `label`, carrying `values` into that handler's
    /// arguments. The raise stored its error into the handler's allocation
    /// first ([`Self::stage_error`]).
    pub(super) fn lower_try_raise(
        &mut self,
        ctx: &mut Context,
        label: TryLabel,
        handler: u32,
        values: &[Reg],
    ) -> Result<(), PlironError> {
        let landing = self.raise_target(label, handler)?;
        let operands = self.carry(ctx, landing, values)?;
        let jump = BrOp::new(ctx, self.carrier_block(landing), operands);
        self.append(ctx, jump.get_operation(), None);
        Ok(())
    }

    /// The store of the raised register `src` through the error address
    /// `address`, which a raise makes before its `lit.error_return` or
    /// `lit.try.raise`. The function's own allocation stages the error, as
    /// an owned `MjError`, in the slot the propagate block hands out. A
    /// `try`'s allocation holding an `Error` (or a String, which a raise
    /// converts to one) holds the raised error as an owned `MjError` too,
    /// logging the catch; a typed error is the value itself, of no fields.
    pub(super) fn stage_error(
        &mut self,
        ctx: &mut Context,
        address: ErrorAddress,
        src: Reg,
    ) -> Result<(), PlironError> {
        if !address.caught {
            let err_slot = self.ensure_err_slot(ctx);
            return self.store_raised(ctx, err_slot, src);
        }
        if self.holds_message(address.allocation) {
            let slot = self.reg_value(ctx, address.allocation, ScalarTy::PTR)?;
            self.store_raised(ctx, slot, src)?;
            if self.trace_lifecycle {
                self.emit_trace_error(ctx, mojito_native::native::rt_abi::TRACE_CATCH, slot);
            }
            return Ok(());
        }
        self.fieldless_error(address.allocation, src)
    }

    /// Land the error the callee of the raise edge `raises` raised, the
    /// `MjError` its outcome's error area held, copied to `storage`, at
    /// the edge's error address, as upstream's callee writes its
    /// `ByRefError` argument: the function's staged error, or an
    /// allocation holding an `Error` (or a String), takes it whole, a
    /// `try`'s logging the catch; a typed error is the value itself, of no
    /// fields, and the `MjError` naming its type is released on arrival.
    /// An address no `try` and not the function names is an edge's own
    /// error allocation, which its error region reads.
    pub(super) fn land_edge_error(
        &mut self,
        ctx: &mut Context,
        raises: &Raises,
        storage: Value,
    ) -> Result<(), PlironError> {
        let Some(target) = raises.error.address() else {
            return Err(self.unsupported_reg(
                "a raise edge into an error slot `lower-memory` left".to_string(),
                raises.flag,
            ));
        };
        let address = self
            .error_addresses
            .get(&target.0)
            .copied()
            .unwrap_or(ErrorAddress {
                allocation: target,
                caught: false,
            });
        if !address.caught && self.is_function_error(address.allocation) {
            let err_slot = self.ensure_err_slot(ctx);
            self.mem_copy(ctx, err_slot, storage, 24, raises.flag);
            return Ok(());
        }
        if self.holds_message(target) {
            let slot = self.reg_value(ctx, target, ScalarTy::PTR)?;
            self.mem_copy(ctx, slot, storage, 24, raises.flag);
            if self.trace_lifecycle && address.caught {
                self.emit_trace_error(ctx, mojito_native::native::rt_abi::TRACE_CATCH, slot);
            }
            return Ok(());
        }
        self.fieldless_error(target, raises.flag)?;
        self.emit_drop_value(ctx, storage, &Ty::error())
    }

    /// The type of the error the address `allocation` addresses.
    fn error_ty(&self, allocation: Reg) -> Ty {
        self.func
            .reg_types
            .get(&allocation.0)
            .and_then(|ty| ty.kind().address_parts())
            .map_or_else(Ty::error, |(element, _)| element.clone())
    }

    /// Whether the error allocation `allocation` holds its error as an
    /// owned `MjError`: an `Error`, or a String, which a raise converts to
    /// one.
    fn holds_message(&self, allocation: Reg) -> bool {
        match self.error_ty(allocation).kind() {
            kind if kind.is_error() => true,
            struct_ty if let Some((name, _)) = struct_ty.as_non_simd_struct() => {
                mojito_symbol::symbol::is_stdlib_string_struct(name)
            }
            _ => false,
        }
    }

    /// Refuse an error allocation `allocation` holding a typed error with
    /// fields, which the error ABI carries no value of, at the register
    /// `at`.
    fn fieldless_error(&self, allocation: Reg, at: Reg) -> Result<(), PlironError> {
        let ty = self.error_ty(allocation);
        if self
            .layout
            .layout_of(&ty)
            .is_ok_and(|layout| layout.size == 0)
        {
            Ok(())
        } else {
            Err(self.unsupported_reg(format!("a caught error of type `{ty}` with fields"), at))
        }
    }

    /// Materialize the raised register `src` as an owned `MjError` in
    /// `storage`, converting it as [`Self::store_error_into`] converts it
    /// and logging the raise.
    fn store_raised(
        &mut self,
        ctx: &mut Context,
        storage: Value,
        src: Reg,
    ) -> Result<(), PlironError> {
        self.store_error_into(ctx, storage, src)?;
        // The VM's lifecycle log records only raises of `Error` (a raised
        // string converts to one); another error struct (`raise
        // StopIteration()`) stays silent there.
        let struct_raise = self
            .func
            .reg_types
            .get(&src.0)
            .and_then(|ty| ty.kind().as_non_simd_struct())
            .is_some_and(|(name, _)| {
                !mojito_symbol::symbol::is_stdlib_string_struct(name)
                    && name != LangItem::Error.linked()
            });
        if self.trace_lifecycle && !struct_raise {
            self.emit_trace_error(ctx, mojito_native::native::rt_abi::TRACE_RAISE, storage);
        }
        Ok(())
    }

    /// The landing carrier of handler `handler` of the nearest enclosing
    /// `try` body carrying `label`, which a raise naming them enters, as
    /// `lit.try.raise` branches to its `try`'s `exceptRegions[handler]`.
    fn raise_target(&self, label: TryLabel, handler: u32) -> Result<usize, PlironError> {
        let frame = self
            .try_frames
            .iter()
            .rev()
            .find(|frame| frame.label == label)
            .ok_or_else(|| {
                self.unsupported(
                    format!("a raise naming try{}, which does not enclose it", label.0),
                    None,
                )
            })?;
        frame
            .landings
            .get(handler as usize)
            .copied()
            .ok_or_else(|| {
                self.unsupported(
                    format!(
                        "a raise naming handler {handler} of try{}, which has {} handlers",
                        label.0,
                        frame.landings.len()
                    ),
                    None,
                )
            })
    }

    /// Store a compile-time `message` as the static String over its interned
    /// bytes, as the library's literal constructor builds one.
    fn store_static_message(&mut self, ctx: &mut Context, storage: Value, message: &[u8], at: Reg) {
        let global = self.shared.intern_string(ctx, message);
        let data = self.global_address(ctx, &global, at);
        let len = self.uint_constant(ctx, message.len() as u64);
        self.store_static_string(ctx, storage, data, len, at);
    }

    /// Whether `allocation` is the function's own error allocation.
    fn is_function_error(&self, allocation: Reg) -> bool {
        self.func.error_slot.and_then(ErrorSlot::address) == Some(allocation)
    }
}
