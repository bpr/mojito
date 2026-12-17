//! `external_call` lowering: the op's allowlisted libc callee
//! (`mojito_types::ffi::CALLEES`) becomes a real C call against an
//! on-demand `llvm.func` declaration. Integer operands and results resize
//! between the checked scalar width and the C width; pointer operands are
//! the checked `Pointer` value or the single pointer field of a
//! `CStringSpan` view.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::ffi::{self, CType, FfiCallee};

/// The LLVM function type of the libc callee `row`, by its C prototype.
pub fn c_function_type(ctx: &Context, row: &FfiCallee) -> TypedHandle<FuncType> {
    let ret = c_type(ctx, row.ret);
    let params = row.params.iter().map(|kind| c_type(ctx, *kind)).collect();
    FuncType::get(ctx, ret, params, row.variadic())
}

/// The LLVM type of a C parameter/return kind.
pub fn c_type(ctx: &Context, kind: CType) -> TypeHandle {
    match kind {
        CType::Int | CType::UInt => IntegerType::get(ctx, 32, Signedness::Signless).into(),
        CType::SizeT | CType::SSizeT | CType::OffT => {
            IntegerType::get(ctx, 64, Signedness::Signless).into()
        }
        CType::Double => FP64Type::get(ctx).into(),
        CType::ConstCharPtr | CType::CharPtr | CType::VoidPtr | CType::IntPtr => {
            PointerType::get(ctx, 0).into()
        }
        CType::Void => VoidType::get(ctx).to_handle(),
    }
}

/// Whether the C result kind `kind` is signed, which the result's resize
/// to its destination's width extends by.
pub const fn c_result_signed(kind: CType) -> bool {
    matches!(kind, CType::Int | CType::SSizeT | CType::OffT)
}

/// Keep the row type nameable from the module-environment declaration
/// helper without re-importing the table there.
pub(super) type LibcCallee = FfiCallee;

impl FnLowering<'_> {
    /// Lower the `external_call` op of the C function `symbol` over `args`
    /// (upstream's `pop.external_call`): the result type is the
    /// destination register's checked type, and a `void` callee has no
    /// destination. An argument's conversion to its C kind is located at
    /// the destination, or at the argument where the call yields nothing.
    pub(super) fn lower_external_call(
        &mut self,
        ctx: &mut Context,
        dest: Option<Reg>,
        symbol: &str,
        args: &[Reg],
    ) -> Result<(), PlironError> {
        let location = dest.and_then(|dest| self.reg_span(dest));
        let Some(row) = ffi::callee(symbol) else {
            return Err(self.unsupported(
                "external_call without an allowlisted callee".into(),
                location,
            ));
        };
        let (min, max) = row.arity();
        if args.len() < min || args.len() > max {
            return Err(self.unsupported(
                format!("external_call[\"{}\"] argument count", row.name),
                location,
            ));
        }
        let mut operands = Vec::with_capacity(args.len());
        for (index, reg) in args.iter().enumerate() {
            let kind = row.param(index).expect("arity checked above");
            let anchor = dest.unwrap_or(*reg);
            let operand = if kind.is_integer() {
                self.c_integer_operand(ctx, *reg, kind, anchor)?
            } else if kind == CType::Double {
                self.reg_value(ctx, *reg, ScalarTy::Float64)?
            } else {
                self.c_pointer_operand(ctx, *reg, anchor)?
            };
            operands.push(operand);
        }
        let func_ty = self.shared.ensure_extern(ctx, row);
        let identifier: Identifier = row
            .name
            .try_into()
            .expect("libc callee names are identifier-safe");
        let call = CallOp::new(ctx, CallOpCallable::Direct(identifier), func_ty, operands);
        self.append(ctx, call.get_operation(), dest);
        let Some(dest) = dest else {
            return Ok(());
        };
        let result = call.get_result(ctx);
        let value = if row.ret.is_integer() {
            self.c_integer_result(ctx, result, row.ret, dest)?
        } else {
            result
        };
        self.reg_values.insert(dest.0, value);
        Ok(())
    }

    /// A checked integer scalar (or literal) resized to the C kind's width,
    /// located at `dest`.
    fn c_integer_operand(
        &mut self,
        ctx: &mut Context,
        reg: Reg,
        kind: CType,
        dest: Reg,
    ) -> Result<Value, PlironError> {
        let to = kind.bits();
        let (value, from) = match self.concrete_scalar_ty(reg)? {
            None => (self.reg_value(ctx, reg, ScalarTy::Int)?, (64, true)),
            Some(ScalarTy::Int) => (self.reg_value(ctx, reg, ScalarTy::Int)?, (64, true)),
            Some(ScalarTy::UInt) => (self.reg_value(ctx, reg, ScalarTy::UInt)?, (64, false)),
            Some(ScalarTy::Bool) => (self.reg_value(ctx, reg, ScalarTy::Bool)?, (1, false)),
            Some(ScalarTy::Sized(dtype)) => {
                let Some(from) = mojito_vm::runtime::integer_dtype_bits(dtype) else {
                    return Err(self
                        .unsupported_reg("floating-point argument to external_call".into(), dest));
                };
                (self.reg_value(ctx, reg, ScalarTy::Sized(dtype))?, from)
            }
            Some(ScalarTy::Ptr(_) | ScalarTy::Float64 | ScalarTy::Dtype) => {
                return Err(self.unsupported_reg(
                    "non-integer argument at an integer external_call parameter".into(),
                    dest,
                ));
            }
        };
        Ok(self.resize_int(ctx, value, from, to, dest))
    }

    /// A checked `Pointer` value, or the pointer field of a one-pointer view
    /// struct (`CStringSpan`) loaded from its storage, located at `dest`.
    fn c_pointer_operand(
        &mut self,
        ctx: &mut Context,
        reg: Reg,
        dest: Reg,
    ) -> Result<Value, PlironError> {
        let ty = self.func.reg_types.get(&reg.0).cloned();
        match ty.as_ref() {
            Some(ty) if ty.is_pointer_layout() => {
                let pointer = self.reg_value(ctx, reg, ScalarTy::PTR)?;
                self.require_generic_at_boundary(
                    ctx,
                    pointer,
                    reg,
                    "an `external_call` pointer argument",
                )
            }
            Some(ty) if ty.kind().is_non_simd_struct() => {
                let Some((name, _)) = ty.kind().as_non_simd_struct() else {
                    unreachable!("matched above");
                };
                let field = self.struct_decls.get(name.as_str()).and_then(|decl| {
                    decl.fields
                        .iter()
                        .find(|(_, field_ty)| field_ty.is_pointer_layout())
                        .cloned()
                });
                let Some((field, field_ty)) = field else {
                    return Err(self.unsupported_reg(
                        format!("`{ty}` is not a pointer-carrying view for external_call"),
                        dest,
                    ));
                };
                if let Some(space) = address_space_slot(&field_ty).filter(|s| !s.is_generic()) {
                    return Err(self.unsupported_reg(
                        format!(
                            "a pointer or reference in {space} at an `external_call` pointer \
                             argument, whose native ABI records no address space (R2432)"
                        ),
                        dest,
                    ));
                }
                // A held view is its pointer field.
                if self.holds_struct_value(reg) {
                    return self.reg_value(ctx, reg, ScalarTy::PTR);
                }
                let storage = self.reg_ptr(ctx, reg)?;
                let (offset, _) = self.field_offset(ty, &field, dest)?;
                let address = self.gep_byte(ctx, storage, offset, dest);
                let ptr_handle = ScalarTy::PTR.handle(ctx);
                let load = LoadOp::new(ctx, address, ptr_handle);
                self.append(ctx, load.get_operation(), Some(dest));
                Ok(load.get_result(ctx))
            }
            _ => Err(self.unsupported_reg(
                "non-pointer argument at a pointer external_call parameter".into(),
                dest,
            )),
        }
    }

    /// The C integer result resized to the destination register's checked
    /// scalar width.
    fn c_integer_result(
        &mut self,
        ctx: &mut Context,
        result: Value,
        kind: CType,
        dest: Reg,
    ) -> Result<Value, PlironError> {
        let from = (kind.bits(), c_result_signed(kind));
        let to = match self.func.reg_types.get(&dest.0).map(Ty::kind) {
            Some(kind) if kind.is_int() || kind.is_uint() => 64,
            Some(ty) if let Some(dtype) = scalar_simd_dtype(ty) => {
                match mojito_vm::runtime::integer_dtype_bits(dtype) {
                    Some((bits, _)) => bits,
                    None => {
                        return Err(self
                            .unsupported_reg("floating-point external_call result".into(), dest));
                    }
                }
            }
            _ => {
                return Err(self.unsupported_reg(
                    "external_call result without an integer destination".into(),
                    dest,
                ));
            }
        };
        Ok(self.resize_int(ctx, result, from, to, dest))
    }
}
