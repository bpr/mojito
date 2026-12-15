//! The per-function driver: block walk plus the [`MirInstr`] dispatch.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

impl FnLowering<'_> {
    pub(super) fn run(&mut self, ctx: &mut Context, func_op: FuncOp) -> Result<(), PlironError> {
        let entry = func_op.get_or_create_entry_block(ctx);
        let region = func_op
            .get_operation()
            .deref(ctx)
            .regions()
            .next()
            .expect("llvm.func has a body region");
        self.region = Some(region);
        self.entry = Some(entry);
        let func = self.func;
        let body_block = &func.body;
        // The body lowers into a block of its own, after the entry block's
        // storage.
        let body = BasicBlock::new(ctx, None, vec![]);
        body.insert_at_back(region, ctx);

        // Entry: each parameter's entry register binds its incoming
        // argument, then a jump to the body. An aggregate-returning function
        // receives its sret out-pointer as argument 0, shifting every
        // parameter right by one.
        self.current = Some(entry);
        let signature = &self.signatures[self.name];
        if signature.outcome.is_some() {
            self.outcome_ptr = Some(entry.deref(ctx).get_argument(0));
        } else if signature.sret.is_some() {
            self.sret_ptr = Some(entry.deref(ctx).get_argument(0));
        }
        self.bind_entry_registers(ctx, entry)?;
        let jump = BrOp::new(ctx, body, vec![]);
        self.append(ctx, jump.get_operation(), None);

        self.current = Some(body);
        self.lower_body_block(ctx, body_block)
    }

    /// Lower `instr`, first checking the pointer of each `pop.offset` an
    /// operand's address derives from when `instr` may access it
    /// ([`Self::guard_offset_operands`]).
    pub(super) fn lower_instr(
        &mut self,
        ctx: &mut Context,
        instr: &MirInstr,
    ) -> Result<(), PlironError> {
        let effects = mojito_mir::mir::core::effects(instr, &self.func.reg_types);
        let mut operands = Vec::new();
        mojito_mir::mir::verify::instruction_operand_regs(instr, &mut operands);
        // A `pop.store` accesses its pointer, not the value it stores: an
        // address stored into memory is carried, not accessed.
        if let MirInstr::PopStore { value, .. } = instr {
            operands.retain(|operand| operand != value);
        }
        let roots = self.guard_offset_operands(ctx, &operands, effects.speculatable())?;
        let mut results = Vec::new();
        mojito_mir::mir::verify::instruction_result_regs(instr, &mut results);
        for result in &results {
            self.offset_bases.remove(&result.0);
        }
        self.lower_instr_edge(ctx, instr)?;
        self.track_offset_results(&results, effects.speculatable(), &roots);
        if effects.contains(mojito_mir::mir::core::Effects::CALLS) {
            self.checked_offsets.clear();
        }
        Ok(())
    }

    /// Lower `instr` and, when it raises, its raise edge: its call's
    /// outcome branch lands the callee's error in the edge's storage, and
    /// both paths join, the flag telling them apart, once the instruction's
    /// post-call effects have run on the normal one, as upstream's throwing
    /// call returns its error flag. What follows the instruction, up to its
    /// error region's `if`, runs on both paths, as in MIR.
    fn lower_instr_edge(&mut self, ctx: &mut Context, instr: &MirInstr) -> Result<(), PlironError> {
        let Some(raises) = instr.raise_edge() else {
            return self.lower_instr_body(ctx, instr);
        };
        let storage = self.entry_alloca(ctx, 24, 8);
        self.open_edge = Some(OpenEdge {
            raises: raises.clone(),
            storage,
            error_block: None,
        });
        let lowered = self.lower_instr_body(ctx, instr);
        let edge = self.open_edge.take();
        lowered?;
        let mut results = Vec::new();
        mojito_mir::mir::verify::instruction_result_regs(instr, &mut results);
        match edge {
            Some(edge) => self.close_edge(ctx, edge, &results),
            None => Ok(()),
        }
    }

    /// Join the paths of `edge`'s instruction, whose result registers are
    /// `results`: the values the normal path defined for the results cross
    /// the join, the raise path, having landed the callee's error in the
    /// edge's slot ([`Self::land_edge_error`]), passing poison, and the
    /// join's first argument is the flag. A callee with no outcome never
    /// raises: its raise path is a branch on a false constant, so the slot
    /// is written on a path as on every edge's, and its storage is never
    /// promoted to a value no store defines.
    fn close_edge(
        &mut self,
        ctx: &mut Context,
        edge: OpenEdge,
        results: &[Reg],
    ) -> Result<(), PlironError> {
        let OpenEdge {
            raises,
            storage,
            error_block,
        } = edge;
        let region = self.region.expect("lowering is inside a function");
        let error_block = error_block.unwrap_or_else(|| {
            let never = self.bool_constant(ctx, false);
            let raised = BasicBlock::new(ctx, None, vec![]);
            raised.insert_at_back(region, ctx);
            let completed = BasicBlock::new(ctx, None, vec![]);
            completed.insert_at_back(region, ctx);
            let branch = CondBrOp::new(ctx, never, raised, vec![], completed, vec![]);
            self.append(ctx, branch.get_operation(), Some(raises.flag));
            self.current = Some(completed);
            raised
        });
        let results: Vec<Reg> = results
            .iter()
            .copied()
            .filter(|result| *result != raises.flag)
            .collect();
        let mut normal = vec![self.bool_constant(ctx, false)];
        for result in &results {
            normal.extend(self.reg_values.get(&result.0).copied());
            if let Some(string) = self.str_runtime.get(&result.0).copied() {
                normal.extend([string.data, string.len]);
            }
        }
        let types: Vec<TypeHandle> = normal.iter().map(|value| value.get_type(ctx)).collect();
        let join = BasicBlock::new(ctx, None, types.clone());
        join.insert_at_back(region, ctx);
        let completed = BrOp::new(ctx, join, normal);
        self.append(ctx, completed.get_operation(), Some(raises.flag));
        self.current = Some(error_block);
        self.land_edge_error(ctx, &raises, storage)?;
        let mut raised = vec![self.bool_constant(ctx, true)];
        for ty in &types[1..] {
            let poison = PoisonOp::new(ctx, *ty);
            self.append(ctx, poison.get_operation(), Some(raises.flag));
            raised.push(poison.get_result(ctx));
        }
        let jump = BrOp::new(ctx, join, raised);
        self.append(ctx, jump.get_operation(), Some(raises.flag));
        self.current = Some(join);
        let mut arguments = (0..types.len()).map(|index| join.deref(ctx).get_argument(index));
        if let Some(flag) = arguments.next() {
            self.reg_values.insert(raises.flag.0, flag);
        }
        for result in &results {
            if self.reg_values.contains_key(&result.0)
                && let Some(value) = arguments.next()
            {
                self.reg_values.insert(result.0, value);
            }
            if let Some(string) = self.str_runtime.get_mut(&result.0)
                && let (Some(data), Some(len)) = (arguments.next(), arguments.next())
            {
                string.data = data;
                string.len = len;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_lines, reason = "TODO: split this pass")]
    fn lower_instr_body(&mut self, ctx: &mut Context, instr: &MirInstr) -> Result<(), PlironError> {
        match instr {
            MirInstr::Const { dest, k } => self.lower_const(ctx, *dest, k),
            MirInstr::ParamListAddress { dest, values } => {
                self.lower_param_list_address(ctx, *dest, values)
            }
            MirInstr::GlobalConstant { dest, value } => {
                self.lower_global_constant(ctx, *dest, value)
            }
            // Only a lifted compile-time evaluation holds one, and no run-time
            // call reaches it.
            MirInstr::StoreToMem { dest, .. } => Err(self.unsupported_reg(
                "compile-time memory has no run-time form".to_string(),
                *dest,
            )),
            MirInstr::MaterializeLiteral {
                dest,
                value,
                target,
            } => self.lower_materialize(ctx, *dest, *value, target),
            // `index` and its `Int` storage are one i64, `i1` and a
            // `Bool`'s `!kgen.scalar<bool>` storage one i1, and `ui8` and a
            // `UInt8`'s `!kgen.scalar<ui8>` storage one i8.
            MirInstr::BuiltinCast { dest, value } => {
                self.lower_copy_value(ctx, *dest, *value, None)
            }
            // A `Pointer`, its `!kgen.pointer`, and a `!lit.ref` are one
            // `ptr`; LLVM's pointers are opaque, so `pop.pointer.bitcast`
            // retypes it, across address spaces with an `addrspacecast`.
            MirInstr::PointerConvert { dest, value } | MirInstr::PointerBitcast { dest, value } => {
                self.lower_pointer_retype(ctx, *dest, *value)
            }
            MirInstr::Pop {
                dest,
                op,
                operands,
                fastmath,
            } => self.lower_pop(ctx, *dest, *op, operands, fastmath_attr(fastmath.as_ref())),
            // The compiled program never runs in the comptime interpreter.
            MirInstr::IsRunInComptimeInterpreter { dest } => {
                self.lower_const(ctx, *dest, &MirConst::Bool(false))
            }
            MirInstr::CallLlvmIntrinsic {
                dest,
                intrinsic,
                args,
                ..
            } => match intrinsic.llvm_intrinsic() {
                Some(called) => self.lower_llvm_intrinsic(ctx, *dest, called, args),
                None => Err(self.unsupported(
                    format!("the LLVM intrinsic `{intrinsic:?}` outside the subset"),
                    dest.and_then(|dest| self.reg_span(dest)),
                )),
            },
            MirInstr::ExternalCall { dest, symbol, args } => {
                self.lower_external_call(ctx, *dest, symbol, args)
            }
            MirInstr::Atomic {
                dest,
                op,
                reference,
                operands,
                ordering,
                failure_ordering,
                syncscope,
            } => self.lower_atomic(
                ctx,
                *dest,
                *op,
                *reference,
                operands,
                (ordering, failure_ordering.as_ref(), syncscope.as_ref()),
            ),
            MirInstr::UnOp { op, dest, a, .. } => self.lower_unop(ctx, *op, *dest, *a),
            MirInstr::BinOp {
                op,
                dest,
                a,
                b,
                resolved,
                fastmath,
                ..
            } => match resolved {
                Some(target) => {
                    Err(self
                        .unsupported_reg(format!("nominal operator overload `{target}`"), *dest))
                }
                None => {
                    self.lower_binop(ctx, *op, *dest, (*a, *b), fastmath_attr(fastmath.as_ref()))
                }
            },
            MirInstr::GetField {
                dest, base, field, ..
            } => self.lower_get_field(ctx, *dest, *base, field),
            MirInstr::MakeStruct { dest, fields } => self.lower_struct_create(ctx, *dest, fields),
            MirInstr::MakeArray { dest, elems } => self.lower_array_create(ctx, *dest, elems),
            MirInstr::StructExtract { dest, base, index } => {
                self.lower_struct_extract(ctx, *dest, *base, index)
            }
            MirInstr::ArrayRepeat { dest, value } => self.lower_array_repeat(ctx, *dest, *value),
            MirInstr::ArrayGet { dest, array, index } => {
                self.lower_array_get(ctx, *dest, *array, index)
            }
            MirInstr::ArrayReplace {
                dest,
                array,
                value,
                index,
            } => self.lower_array_replace(ctx, *dest, *array, *value, index),
            MirInstr::ArrayGep { dest, array, index } => {
                self.lower_array_gep(ctx, *dest, *array, *index)
            }
            MirInstr::StackAllocation { dest, .. } => self.lower_stack_allocation(ctx, *dest),
            // The alloca lives its whole frame; LLVM's lifetime markers
            // are R3143.
            MirInstr::StackAllocLifetimeStart { .. } | MirInstr::StackAllocLifetimeEnd { .. } => {
                Ok(())
            }
            MirInstr::StructGep { .. }
            | MirInstr::VariantBitcast { .. }
            | MirInstr::VariantDiscrGep { .. } => self.lower_gep(ctx, instr),
            MirInstr::PopLoad { dest, pointer } => self.lower_pop_load(ctx, *dest, *pointer),
            MirInstr::PopStore { value, pointer } => match self.error_addresses.get(&pointer.0) {
                Some(address) => self.stage_error(ctx, *address, *value),
                None => self.lower_pop_store(ctx, *pointer, *value),
            },
            MirInstr::Call {
                dest,
                func,
                raises,
                args,
                capture_accesses,
                param_arg_regs: _,
                receiver: _,
                instantiated_args: _,
                spread: _,
                result,
            } => {
                // The callee's compiled signature is authoritative for the
                // raising ABI.
                let _ = raises;
                // Capture accesses are static ownership facts execution
                // erases; verified concrete MIR carries no compile-time
                // argument slots. A by-address operand is the reference the
                // call passes.
                let _ = capture_accesses;
                self.lower_call(ctx, *dest, &func.0, args, *result)
            }
            MirInstr::CopyValue {
                dest,
                value,
                constructor,
            } => self.lower_copy_value(ctx, *dest, *value, constructor.as_deref()),
            MirInstr::MakeClosure {
                dest,
                function,
                captured,
                ..
            } => self.lower_make_closure(ctx, *dest, function, captured),
            MirInstr::CallIndirect {
                dest,
                callee,
                resolved,
                raises,
                args,
                capture_accesses,
                param_arg_regs: _,
                param_decls,
                instantiated_contract,
                instantiated_args,
                spread: _,
            } => {
                // The contract is authoritative for the raising ABI; the
                // checker-selected nominal target is consumed by
                // monomorphization's devirtualization; capture accesses are
                // static facts execution erases; the callable value itself
                // needs no stable storage natively — its environment record
                // is the stable storage.
                let _ = (resolved, raises, capture_accesses, instantiated_args);
                // A generic-callable contract that still carries unresolved
                // declarations at lowering is outside the monomorphized
                // subset.
                if !param_decls.is_empty() {
                    return Err(
                        self.unsupported_reg("generic callable value invocation".into(), *dest)
                    );
                }
                self.lower_call_indirect(ctx, *dest, *callee, args, instantiated_contract.as_ref())
            }
            MirInstr::MakeVariant {
                dest,
                alternatives,
                index,
                value,
                constructor,
            } => {
                let index = self.known_variant_index(index)?;
                self.lower_make_variant(
                    ctx,
                    *dest,
                    alternatives,
                    index,
                    *value,
                    constructor.as_deref(),
                )
            }
            MirInstr::VariantIs {
                dest,
                variant,
                index,
            } => {
                let index = self.known_variant_index(index)?;
                self.lower_variant_is(ctx, *dest, *variant, index)
            }
            MirInstr::VariantGet {
                dest,
                variant,
                index,
            } => {
                let index = self.known_variant_index(index)?;
                self.lower_variant_get(ctx, *dest, *variant, index, true)
            }
            MirInstr::VariantTag { dest, variant } => self.lower_variant_tag(ctx, *dest, *variant),
            MirInstr::VariantTake {
                dest,
                variant,
                index,
            } => {
                let index = self.known_variant_index(index)?;
                self.lower_variant_take(ctx, *dest, *variant, index)
            }
            MirInstr::VariantCopy {
                dest,
                variant,
                index,
                constructor,
            } => {
                let index = self.known_variant_index(index)?;
                self.lower_variant_copy(ctx, *dest, *variant, index, constructor.as_deref())
            }
            MirInstr::MakeSimd {
                dest,
                dtype,
                width,
                elems,
            } => {
                let (dtype, width) = self.concrete_simd_slots(*dest, dtype, width)?;
                self.lower_make_simd(ctx, *dest, dtype, width, elems)
            }
            // A `pop.cast`'s fast-math flags are checked and dropped, as
            // upstream's LLVM lowering writes no flags on a cast.
            MirInstr::SimdCast {
                dest,
                value,
                dtype,
                width,
                ..
            } => {
                let (dtype, width) = self.concrete_simd_slots(*dest, dtype, width)?;
                self.lower_simd_cast(ctx, *dest, *value, dtype, width)
            }
            MirInstr::SimdBitcast {
                dest,
                value,
                dtype,
                width,
            } => {
                let (dtype, width) = self.concrete_simd_slots(*dest, dtype, width)?;
                self.lower_simd_bitcast(ctx, *dest, *value, dtype, width)
            }
            MirInstr::SimdShuffle {
                dest,
                value,
                other,
                mask,
            } => match mask.known() {
                Some(mask) => self.lower_simd_shuffle(ctx, *dest, *value, *other, mask),
                None => {
                    Err(self.unsupported_reg(format!("the symbolic lane mask `{mask}`"), *dest))
                }
            },
            MirInstr::Select {
                dest,
                condition,
                on_true,
                on_false,
            } => self.lower_select(ctx, *dest, *condition, *on_true, *on_false),
            MirInstr::SimdSelect {
                dest,
                mask,
                on_true,
                on_false,
            } => self.lower_simd_select(ctx, *dest, *mask, *on_true, *on_false),
            MirInstr::SimdExtract { dest, value, index } => {
                self.lower_simd_extract(ctx, *dest, *value, *index)
            }
            MirInstr::SimdInsert {
                dest,
                value,
                element,
                index,
            } => self.lower_simd_insert(ctx, *dest, *value, *element, *index),
            MirInstr::SimdReduce { dest, value, op } => {
                let Some((dtype, width)) = self.func.reg_types.get(&value.0).and_then(simd_dims)
                else {
                    return Err(self.unsupported_reg("SIMD reduction operand type".into(), *dest));
                };
                self.lower_simd_reduce(ctx, *dest, *value, dtype, width as usize, *op)
            }
            MirInstr::If {
                results,
                cond,
                then,
                elifs,
                else_args,
                orelse,
            } => self.lower_if(ctx, results, *cond, (then, elifs), (else_args, orelse)),
            MirInstr::Loop {
                label,
                operands,
                args,
                results,
                body,
            } => self.lower_loop(ctx, *label, (operands, args, results), body),
            MirInstr::Match {
                results,
                cases,
                else_args,
                orelse,
            } => self.lower_match(ctx, results, cases, (else_args, orelse)),
            // Concrete verification refuses every op with no core row, the
            // lowered verifier every op naming a slot or a place, and every
            // variant is named so a new op forces a decision here.
            MirInstr::DeclareVar { .. }
            | MirInstr::UseVar { .. }
            | MirInstr::DefVar { .. }
            | MirInstr::LoadPlace { .. }
            | MirInstr::MovePlace { .. }
            | MirInstr::Store { .. }
            | MirInstr::StoreRef { .. }
            | MirInstr::MakeRef { .. }
            | MirInstr::ReadRef { .. }
            | MirInstr::WriteRef { .. }
            | MirInstr::EstablishLoans { .. }
            | MirInstr::InvalidateInteriors { .. }
            | MirInstr::MarkInitialized { .. }
            | MirInstr::MarkDestroyed { .. }
            | MirInstr::ConsumeVar { .. }
            | MirInstr::KeepAlive { .. }
            | MirInstr::Rebind { .. }
            | MirInstr::MoveValue { .. }
            | MirInstr::ScalarCast { .. }
            | MirInstr::MethodCall { .. }
            | MirInstr::CallParam { .. }
            | MirInstr::PointerStorageTake { .. }
            | MirInstr::PointerStorageDestroy { .. }
            | MirInstr::Index { .. }
            | MirInstr::MultiIndex { .. }
            | MirInstr::MultiSet { .. }
            | MirInstr::MakeTuple { .. }
            | MirInstr::MakeRefPack { .. }
            | MirInstr::ConcatRefPack { .. }
            | MirInstr::StructConcat { .. }
            | MirInstr::LoadIndirect { .. }
            | MirInstr::ComptimeIf { .. }
            | MirInstr::ComptimeFor { .. }
            | MirInstr::ComptimeAssert { .. }
            | MirInstr::Drop { .. }
            | MirInstr::DropVar { .. }
            | MirInstr::DropPlace { .. } => {
                Err(self.unsupported(mojito_mir::mir::core::verifier_bypass(instr), None))
            }
            MirInstr::Try {
                label,
                results,
                body,
                handlers,
                else_args,
                orelse,
            } => self.lower_try(
                ctx,
                (*label, results, body),
                handlers,
                (else_args, orelse.as_deref()),
            ),
            MirInstr::SourceLoc { .. } => Err(self.unsupported(
                "a `kgen.source_loc` the driver did not resolve".to_string(),
                None,
            )),
            MirInstr::Unsupported(message) => {
                Err(self.unsupported(format!("lowering-marked construct: {message}"), None))
            }
        }
    }

    /// Bind each parameter's entry register to its incoming argument in
    /// `entry`, as `mir::parameter_bindings` binds it.
    ///
    /// A by-address (or `out self`) entry register is the incoming
    /// pointer; a by-value one the incoming value, an aggregate's being
    /// its pointer, which `lower-memory`'s entry store copies into the
    /// parameter's own allocation. A parameter of no physical argument (a
    /// by-value zero-sized one) erases its value, but its address is
    /// one-byte storage, never a null pointer a dereference guard would
    /// classify as dangling. A by-address parameter whose signature passes
    /// the value spills it to an allocation of its own, and a by-value one
    /// whose signature passes a pointer loads it.
    fn bind_entry_registers(
        &mut self,
        ctx: &mut Context,
        entry: Ptr<BasicBlock>,
    ) -> Result<(), PlironError> {
        let func = self.func;
        let signature = &self.signatures[self.name];
        let params = signature.params.clone();
        let ref_params = signature.ref_params.clone();
        let mut argument = usize::from(signature.sret.is_some() || signature.outcome.is_some());
        let bindings = mojito_mir::mir::parameter_bindings(self.name, func, self.mir_declarations);
        for (index, param) in params.iter().enumerate() {
            let by_reference = ref_params.get(index).copied().unwrap_or(false);
            let incoming = param.has_slot(by_reference).then(|| {
                let value = entry.deref(ctx).get_argument(argument);
                argument += 1;
                value
            });
            let Some(&reg) = func.entry_regs.get(index) else {
                continue;
            };
            let by_pointer = by_reference || matches!(param, LowerTy::Aggregate { .. });
            let binding = bindings
                .get(index)
                .copied()
                .unwrap_or(mojito_mir::mir::ParameterBinding::Value);
            let value = match (binding, param, incoming) {
                (mojito_mir::mir::ParameterBinding::Value, _, None) => {
                    self.erased.insert(reg.0);
                    continue;
                }
                (
                    mojito_mir::mir::ParameterBinding::Value,
                    LowerTy::Scalar(scalar),
                    Some(value),
                ) if by_reference => {
                    let load = LoadOp::new(ctx, value, scalar.handle(ctx));
                    self.append(ctx, load.get_operation(), None);
                    load.get_result(ctx)
                }
                (mojito_mir::mir::ParameterBinding::Value, _, Some(value)) => value,
                (_, _, None) => self.entry_alloca(ctx, 0, 1),
                (_, _, Some(value)) if by_pointer => value,
                (_, LowerTy::Scalar(scalar), Some(value)) => {
                    let one = self.int_constant(ctx, 1);
                    let handle = scalar.handle(ctx);
                    let alloca = AllocaOp::new(ctx, handle, one, 0);
                    self.append(ctx, alloca.get_operation(), None);
                    let slot = alloca.get_result(ctx);
                    let store = StoreOp::new(ctx, value, slot);
                    self.append(ctx, store.get_operation(), None);
                    slot
                }
                (_, _, Some(_)) => {
                    return Err(self.unsupported_reg(
                        format!("the by-address parameter {index} its signature passes by value"),
                        reg,
                    ));
                }
            };
            self.reg_values.insert(reg.0, value);
        }
        Ok(())
    }
}
