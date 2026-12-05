//! SSA emission plumbing: constants, op append/define, register
//! values, numeric-literal materialization, and diagnostics.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::types::AddressSpaceSlot;

impl FnLowering<'_> {
    /// Mask a shift amount with `& 63`, matching the VM's
    /// `wrapping_shl`/`wrapping_shr` modulo-width semantics.
    pub(super) fn masked_shift_amount(
        &mut self,
        ctx: &mut Context,
        amount: Value,
        dest: Reg,
    ) -> Value {
        let mask = self.int_constant(ctx, 63);
        let masked = AndOp::new(ctx, amount, mask);
        self.append(ctx, masked.get_operation(), Some(dest));
        masked.get_result(ctx)
    }

    /// Emit an i64 constant in the current block and return its value.
    pub(super) fn int_constant(&mut self, ctx: &mut Context, value: i64) -> Value {
        let i64_ty = IntegerType::get(ctx, 64, Signedness::Signless);
        let attr = IntegerAttr::new(i64_ty, APInt::from_u64(value as u64, bw(64)));
        let op = ConstantOp::new(ctx, Box::new(attr));
        self.append(ctx, op.get_operation(), None);
        op.get_result(ctx)
    }

    /// Emit an i64 constant carrying `value`'s unsigned bits.
    pub(super) fn uint_constant(&mut self, ctx: &mut Context, value: u64) -> Value {
        let i64_ty = IntegerType::get(ctx, 64, Signedness::Signless);
        let attr = IntegerAttr::new(i64_ty, APInt::from_u64(value, bw(64)));
        let op = ConstantOp::new(ctx, Box::new(attr));
        self.append(ctx, op.get_operation(), None);
        op.get_result(ctx)
    }

    /// Emit an f64 constant in the current block and return its value.
    pub(super) fn float_constant(&mut self, ctx: &mut Context, value: f64) -> Value {
        let attr = FPDoubleAttr::from(value);
        let op = ConstantOp::new(ctx, Box::new(attr));
        self.append(ctx, op.get_operation(), None);
        op.get_result(ctx)
    }

    /// Emit an f32 constant in the current block and return its value.
    pub(super) fn f32_constant(&mut self, ctx: &mut Context, value: f32) -> Value {
        let attr = FPSingleAttr::from(value);
        let op = ConstantOp::new(ctx, Box::new(attr));
        self.append(ctx, op.get_operation(), None);
        op.get_result(ctx)
    }

    /// Emit a narrow float lane constant from its exact f64 view (a value
    /// `Dtype::round_lane` already produced).
    pub(super) fn narrow_float_constant(
        &mut self,
        ctx: &mut Context,
        dtype: Dtype,
        value: f64,
    ) -> Value {
        if dtype != Dtype::Float16 {
            return self.f32_constant(ctx, value as f32);
        }
        let attr = FPHalfAttr(pliron::utils::apfloat::f64_to_half(value));
        let op = ConstantOp::new(ctx, Box::new(attr));
        self.append(ctx, op.get_operation(), None);
        op.get_result(ctx)
    }

    /// Emit an integer constant at a sized lane width, carrying `value`'s
    /// low `bits` bits.
    pub(super) fn sized_int_constant(
        &mut self,
        ctx: &mut Context,
        dtype: Dtype,
        value: u64,
    ) -> Value {
        let (bits, _) = mojito_vm::runtime::integer_dtype_bits(dtype)
            .expect("sized_int_constant takes integer dtypes only");
        let masked = if bits == 64 {
            value
        } else {
            value & ((1u64 << bits) - 1)
        };
        let int_ty = IntegerType::get(ctx, bits, Signedness::Signless);
        let attr = IntegerAttr::new(int_ty, APInt::from_u64(masked, bw(bits as usize)));
        let op = ConstantOp::new(ctx, Box::new(attr));
        self.append(ctx, op.get_operation(), None);
        op.get_result(ctx)
    }

    /// Emit a `DType` value: its one-byte upstream code.
    pub(super) fn dtype_constant(&mut self, ctx: &mut Context, dtype: Dtype) -> Value {
        self.sized_int_constant(ctx, Dtype::UInt8, u64::from(dtype.code()))
    }

    /// Emit an i1 constant in the current block and return its value.
    pub(super) fn bool_constant(&mut self, ctx: &mut Context, value: bool) -> Value {
        let i1 = IntegerType::get(ctx, 1, Signedness::Signless);
        let attr = IntegerAttr::new(i1, APInt::from_u64(u64::from(value), bw(1)));
        let op = ConstantOp::new(ctx, Box::new(attr));
        self.append(ctx, op.get_operation(), None);
        op.get_result(ctx)
    }

    /// Append `op` to the current block, stamping the span of `span_reg`
    /// (usually the instruction's dest) as its location when available.
    #[allow(
        clippy::needless_pass_by_ref_mut,
        reason = "Op construction mutates the context"
    )]
    pub(super) fn append(&mut self, ctx: &Context, op: Ptr<Operation>, span_reg: Option<Reg>) {
        let block = self.current.expect("lowering is inside a block");
        op.insert_at_back(block, ctx);
        if let Some(reg) = span_reg
            && let Some((span, _)) = self.func.spans.0.get(&reg.0)
            && let Some(location) = self.locator.locate(span)
        {
            op.deref_mut(ctx).set_loc(location);
        }
    }

    /// Append a value-producing op and record its result for `dest`.
    #[allow(
        clippy::unnecessary_wraps,
        reason = "TODO: drop the Result once callers stop using ?"
    )]
    #[allow(
        clippy::needless_pass_by_ref_mut,
        reason = "Op construction mutates the context"
    )]
    pub(super) fn define(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        op: Ptr<Operation>,
        result: Value,
    ) -> Result<(), PlironError> {
        self.append(ctx, op, Some(dest));
        self.reg_values.insert(dest.0, result);
        Ok(())
    }

    /// The SSA value of `reg`, a numeric literal's materialized at
    /// `expected` from the number its type carries.
    pub(super) fn reg_value(
        &mut self,
        ctx: &mut Context,
        reg: Reg,
        expected: ScalarTy,
    ) -> Result<Value, PlironError> {
        if let Some(value) = self.reg_values.get(&reg.0) {
            return Ok(*value);
        }
        if let Some(literal) = self.register_literal(reg) {
            let value = self.materialize_exact(ctx, &literal, expected, reg)?;
            self.cache_lazy(reg, value);
            return Ok(value);
        }
        let construct = if self.is_string_constant(reg) {
            format!(
                "string constant in register %r{} outside the supported constant contexts",
                reg.0
            )
        } else if self.erased.contains(&reg.0) {
            format!("read of erased analysis register %r{}", reg.0)
        } else {
            format!("read of undefined register %r{}", reg.0)
        };
        Err(self.unsupported(construct, self.reg_span(reg)))
    }

    /// An arithmetic operand's value: a register holding a handle to scalar
    /// storage reads its referent, as the VM's place load does; every other
    /// register is its own value.
    pub(super) fn operand_value(
        &mut self,
        ctx: &mut Context,
        reg: Reg,
        expected: ScalarTy,
    ) -> Result<Value, PlironError> {
        if self.referent_scalar_ty(reg)?.is_none() {
            return self.reg_value(ctx, reg, expected);
        }
        let pointer = self.reg_value(ctx, reg, ScalarTy::PTR)?;
        let load = LoadOp::new(ctx, pointer, expected.handle(ctx));
        self.append(ctx, load.get_operation(), Some(reg));
        Ok(load.get_result(ctx))
    }

    /// Fold an exact number into one constant of the target scalar type
    /// with the materializer's exact semantics
    /// (`mojito_native_core::materialize`): integers wrap modulo 2^64,
    /// floats convert exactly.
    pub(super) fn materialize_exact(
        &mut self,
        ctx: &mut Context,
        literal: &ExactNum,
        expected: ScalarTy,
        span_reg: Reg,
    ) -> Result<Value, PlironError> {
        match (literal, expected) {
            (ExactNum::Int(literal), ScalarTy::Int) => {
                let value = literal.wrapping_signed(64).ok_or_else(|| {
                    self.literal_out_of_range(
                        literal.as_bigint().to_string(),
                        "Int (i64)",
                        span_reg,
                    )
                })?;
                Ok(self.int_constant(ctx, value))
            }
            (ExactNum::Int(literal), ScalarTy::UInt) => {
                let value = literal.wrapping_unsigned(64).ok_or_else(|| {
                    self.literal_out_of_range(
                        literal.as_bigint().to_string(),
                        "UInt (u64)",
                        span_reg,
                    )
                })?;
                Ok(self.uint_constant(ctx, value))
            }
            (ExactNum::Int(literal), ScalarTy::Float64) => {
                let value = literal.to_f64().ok_or_else(|| {
                    self.literal_out_of_range(
                        literal.as_bigint().to_string(),
                        "Float64 (f64)",
                        span_reg,
                    )
                })?;
                Ok(self.float_constant(ctx, value))
            }
            (ExactNum::Float(literal), ScalarTy::Float64) => {
                let value = literal.to_f64().ok_or_else(|| {
                    self.literal_out_of_range(literal.to_string(), "Float64 (f64)", span_reg)
                })?;
                Ok(self.float_constant(ctx, value))
            }
            // Sized lanes materialize with the VM's exact conversions:
            // integers wrap at the lane width, narrow floats round correctly
            // from the exact literal (never through an f64 intermediate).
            (ExactNum::Int(literal), ScalarTy::Sized(dtype)) if dtype.is_narrow_float() => {
                let value = dtype
                    .float_literal_lane(&FloatLiteral::from_int(literal))
                    .ok_or_else(|| {
                        self.literal_out_of_range(
                            literal.as_bigint().to_string(),
                            narrow_float_target(dtype),
                            span_reg,
                        )
                    })?;
                Ok(self.narrow_float_constant(ctx, dtype, value))
            }
            (ExactNum::Float(literal), ScalarTy::Sized(dtype)) if dtype.is_narrow_float() => {
                let value = dtype.float_literal_lane(literal).ok_or_else(|| {
                    self.literal_out_of_range(
                        literal.to_string(),
                        narrow_float_target(dtype),
                        span_reg,
                    )
                })?;
                Ok(self.narrow_float_constant(ctx, dtype, value))
            }
            (ExactNum::Int(literal), ScalarTy::Sized(dtype)) => {
                let (bits, signed) =
                    mojito_vm::runtime::integer_dtype_bits(dtype).ok_or_else(|| {
                        self.unsupported(
                            format!("literal materialization to `{}`", expected.name()),
                            self.reg_span(span_reg),
                        )
                    })?;
                let value = if signed {
                    literal.wrapping_signed(bits).map(|value| value as u64)
                } else {
                    literal.wrapping_unsigned(bits)
                }
                .ok_or_else(|| {
                    self.literal_out_of_range(
                        literal.as_bigint().to_string(),
                        ScalarTy::Sized(dtype).name(),
                        span_reg,
                    )
                })?;
                Ok(self.sized_int_constant(ctx, dtype, value))
            }
            (ExactNum::Float(literal), other) => Err(self.unsupported(
                format!(
                    "float literal `{literal}` materialization to `{}`",
                    other.name()
                ),
                self.reg_span(span_reg),
            )),
            // `#pop.int_literal_convert` at a `bool` lane is whether the
            // literal is nonzero, as `CtLane::of_int_literal` folds it.
            (ExactNum::Int(literal), ScalarTy::Bool) => {
                Ok(self.bool_constant(ctx, !literal.is_zero()))
            }
            (ExactNum::Int(literal), ScalarTy::Ptr(_) | ScalarTy::Dtype) => Err(self.unsupported(
                format!(
                    "integer literal `{}` used as {}",
                    literal.as_bigint(),
                    expected.name()
                ),
                self.reg_span(span_reg),
            )),
        }
    }

    pub(super) fn literal_out_of_range(
        &self,
        literal: String,
        target: &'static str,
        span_reg: Reg,
    ) -> PlironError {
        PlironError {
            function: Some(self.name.to_string()),
            kind: PlironErrorKind::LiteralOutOfRange { literal, target },
            location: self.reg_span(span_reg),
        }
    }

    /// Both operands' shared scalar kind: the first concrete operand type
    /// wins (the checker rejects mixing concrete kinds). An operator over
    /// numeric literals never reaches here ([`Self::lower_literal_binop`]),
    /// and the verifier rejects a literal beside any other operand.
    pub(super) fn binop_operand_ty(&self, a: Reg, b: Reg) -> Result<ScalarTy, PlironError> {
        for operand in [a, b] {
            if let Some(ty) = self.referent_scalar_ty(operand)? {
                return Ok(ty);
            }
            if let Some(ty) = self.concrete_scalar_ty(operand)? {
                return Ok(ty);
            }
        }
        Err(self.unsupported(
            format!(
                "operator over the literal registers %r{} and %r{}",
                a.0, b.0
            ),
            self.reg_span(a),
        ))
    }

    /// `reg`'s scalar type, or `None` when it is a numeric literal, whose
    /// consumer decides the scalar it converts at.
    pub(super) fn concrete_scalar_ty(&self, reg: Reg) -> Result<Option<ScalarTy>, PlironError> {
        let Some(ty) = self.func.reg_types.get(&reg.0) else {
            return Err(self.unsupported(format!("untyped register %r{}", reg.0), None));
        };
        if ty.kind().is_numeric_literal() {
            return Ok(None);
        }
        scalar_type(self.name, ty, self.reg_span(reg)).map(Some)
    }

    /// The scalar a by-address operand `reg` of a builtin operator
    /// addresses, or `None` when `reg` is no reference or its referent is a
    /// pointer or an aggregate, which stay handles. A builtin takes no
    /// reference, so a reference operand is a by-address one
    /// ([`mojito_mir::mir::addressed_receiver`]).
    pub(super) fn referent_scalar_ty(&self, reg: Reg) -> Result<Option<ScalarTy>, PlironError> {
        let Some(reference) = self
            .func
            .reg_types
            .get(&reg.0)
            .and_then(mojito_mir::mir::addressed_receiver)
        else {
            return Ok(None);
        };
        match reference.referent.kind() {
            kind if kind.is_int() || kind.is_uint() || kind.is_float64() || kind.is_bool() => {
                scalar_type(self.name, &reference.referent, self.reg_span(reg)).map(Some)
            }
            referent if scalar_simd_dtype(referent).is_some() => {
                scalar_type(self.name, &reference.referent, self.reg_span(reg)).map(Some)
            }
            _ => Ok(None),
        }
    }

    pub(super) fn var_lower_ty(&self, var: u32) -> Result<LowerTy, PlironError> {
        let Some(ty) = self.func.var_tys.get(&var) else {
            return Err(self.unsupported(
                format!(
                    "untyped variable `{}`",
                    self.func
                        .var_names
                        .get(var as usize)
                        .map_or("?", String::as_str)
                ),
                None,
            ));
        };
        lower_ty(self.name, ty, &self.layout, self.mir_declarations, None)
    }

    /// Whether `reg` is typed as a held struct (one field,
    /// `TrivialRegisterPassable`) that `lower_ty` classifies as its scalar
    /// or zero-sized field, so the register is that value, never storage.
    pub(super) fn holds_struct_value(&self, reg: Reg) -> bool {
        self.func.reg_types.get(&reg.0).is_some_and(|ty| {
            ty.kind()
                .as_non_simd_struct()
                .is_some_and(|(name, _)| self.mir_declarations.register_field(name).is_some())
                && !matches!(
                    lower_ty(self.name, ty, &self.layout, self.mir_declarations, None),
                    Ok(LowerTy::Aggregate { .. }) | Err(_)
                )
        })
    }

    /// Record `value` as `reg`'s, materialized on demand at the position
    /// being lowered: the region block it sits in forgets it when it ends
    /// ([`FnLowering::lazy_values`]).
    pub(super) fn cache_lazy(&mut self, reg: Reg, value: Value) {
        let previous = self.reg_values.insert(reg.0, value);
        self.lazy_values.push((reg.0, previous));
    }

    pub(super) fn reg_span(&self, reg: Reg) -> Option<SourceSpan> {
        self.func.spans.0.get(&reg.0).map(|(span, _)| span.clone())
    }

    pub(super) fn unsupported(
        &self,
        construct: String,
        location: Option<SourceSpan>,
    ) -> PlironError {
        PlironError {
            function: Some(self.name.to_string()),
            kind: PlironErrorKind::Unsupported { construct },
            location,
        }
    }

    pub(super) fn unsupported_reg(&self, construct: String, dest: Reg) -> PlironError {
        self.unsupported(construct, self.reg_span(dest))
    }

    /// Reject the pointer `value` of `reg` at an ABI boundary whose MIR
    /// records no address space (a `ref`/`mut` parameter, a `ref` result,
    /// an `external_call` pointer): there the boundary is a generic `ptr`,
    /// where upstream passes the operand's `ptr addrspace(N)` (R2432). The
    /// lowered value is read rather than the register's type, which a
    /// reference formed over a place does not give its space (R2434).
    pub(super) fn require_generic_at_boundary(
        &self,
        ctx: &Context,
        value: Value,
        reg: Reg,
        boundary: &str,
    ) -> Result<Value, PlironError> {
        match value_address_space(ctx, value) {
            0 => Ok(value),
            space => Err(self.unsupported_reg(
                format!(
                    "a pointer or reference in {} at {boundary}, whose native ABI records no \
                     address space (R2432)",
                    AddressSpaceSlot::Known(space)
                ),
                reg,
            )),
        }
    }

    /// The lowered type of the pointer or reference `ty`, upstream's
    /// `ptr addrspace(N)` in its space: what a load of a pointer held in
    /// memory produces.
    pub(super) fn pointer_handle(
        &self,
        ctx: &Context,
        ty: &Ty,
        at: Reg,
    ) -> Result<TypeHandle, PlironError> {
        let space = address_space_slot(ty).ok_or_else(|| {
            self.unsupported_reg(format!("a pointer load of the non-pointer `{ty}`"), at)
        })?;
        Ok(pointer_scalar(self.name, ty, &space, self.reg_span(at))?.handle(ctx))
    }
}

/// A narrow float lane's name in an out-of-range literal diagnostic.
const fn narrow_float_target(dtype: Dtype) -> &'static str {
    match dtype {
        Dtype::Float16 => "Float16 (f16)",
        _ => "Float32 (f32)",
    }
}
