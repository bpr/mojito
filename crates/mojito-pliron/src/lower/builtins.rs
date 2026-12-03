//! The method intrinsics of compiler-private receivers: rounding methods
//! and pointer methods.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

impl FnLowering<'_> {
    /// Pointer-receiver method intrinsics — the VM's `Value::Pointer` method
    /// dispatch: `copy` is the pointer itself, as a register copy is, and
    /// `__int__` is the address (0 for null on both backends). A member the
    /// elaborator resolved to a declared body never reaches here; anything
    /// else stays unsupported.
    pub(super) fn lower_pointer_method(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        recv: Reg,
        method: &str,
        args: &[Reg],
    ) -> Result<(), PlironError> {
        match method {
            "copy" if args.is_empty() => self.lower_copy_value(ctx, dest, recv, None),
            "__int__" if args.is_empty() => {
                let ptr = self.reg_value(ctx, recv, ScalarTy::PTR)?;
                let i64_ty: TypeHandle = IntegerType::get(ctx, 64, Signedness::Signless).into();
                let cast = PtrToIntOp::new(ctx, ptr, i64_ty);
                self.define(ctx, dest, cast.get_operation(), cast.get_result(ctx))
            }
            other => Err(self.unsupported_reg(format!("Pointer method `{other}`"), dest)),
        }
    }

    /// `__floor__`/`__ceil__`/`__trunc__` on an integer receiver — the
    /// VM's `builtin_round_dir`: the value is already whole (identity).
    /// A `SIMD`'s are its declared members.
    pub(super) fn lower_round_dir(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        recv: Reg,
        recv_ty: &Ty,
        method: &str,
    ) -> Result<(), PlironError> {
        let scalar = match recv_ty.kind() {
            kind if kind.is_int() => ScalarTy::Int,
            kind if kind.is_uint() => ScalarTy::UInt,
            _ => {
                return Err(
                    self.unsupported_reg(format!("`{method}` over a non-integer receiver"), dest)
                );
            }
        };
        let value = self.reg_value(ctx, recv, scalar)?;
        self.reg_values.insert(dest.0, value);
        Ok(())
    }
}
