//! `pop.external_call` in `lower-global-pop-to-llvm`: a C call of the op's
//! libc callee (`mojito_types::ffi::CALLEES`), as `lower/externs.rs` lowers
//! MIR's `external_call`.
//!
//! The callee is an `llvm.func` the pass declares once in the module, as
//! upstream's `ConvertPOPExternalCall` does, by the runtime contract's row
//! for a runtime function and by its C prototype for any other. An integer
//! operand and the result resize between the value's width and the C kind's,
//! a `double` is the `f64` it is, and a pointer operand is a `Pointer`'s
//! address in the generic address space or the one pointer field of a view
//! struct (`CStringSpan`).

use pliron::builtin::op_interfaces::CallOpCallable;
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::Context;
use pliron::identifier::Identifier;
use pliron::op::Op;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron_llvm::ops::{CallOp, LoadOp};
use pliron_llvm::types::PointerType;

use mojito_dialect::pop::call::ExternalCallOp;
use mojito_native::native::rt_abi;
use mojito_types::ffi::{self, CType};
use mojito_types::types::{Ty, scalar_simd_dtype};

use super::super::llvm_lowering_utils::{
    byte_offset, cast, insert, pointer, resized, runtime_type,
};
use super::{Result, Site};
use crate::lower::{
    LowerTy, ScalarTy, address_space_slot, c_function_type, c_result_signed, value_address_space,
};

impl Site<'_, '_> {
    /// The C call `call` makes of its callee, its result resized to the
    /// op's result's width, `None` for an op with no result.
    pub(super) fn lower_external_call(
        &mut self,
        ctx: &mut Context,
        call: ExternalCallOp,
    ) -> Result<Option<Value>> {
        let args: Vec<Value> = self.op.deref(ctx).operands().collect();
        let symbol = call.callee(ctx)?;
        let Some(row) = ffi::callee(&symbol) else {
            return Err(self.refuse(ctx, &format!("of `{symbol}`, no allowlisted callee")));
        };
        let (min, max) = row.arity();
        if args.len() < min || args.len() > max {
            return Err(self.refuse(ctx, &format!("of `{}` at its argument count", row.name)));
        }
        let mut operands = Vec::with_capacity(args.len());
        for (index, arg) in args.iter().enumerate() {
            let Some(kind) = row.param(index) else {
                return Err(self.refuse(ctx, "past its callee's parameters"));
            };
            operands.push(match kind {
                kind if kind.is_integer() => self.c_integer(ctx, *arg, kind)?,
                CType::Double => {
                    let double = ScalarTy::Float64.handle(ctx);
                    cast(ctx, self.rewriter, &self.loc, *arg, double)
                }
                _ => self.c_pointer(ctx, *arg)?,
            });
        }
        let func_ty = if rt_abi::find_symbol(row.name).is_some() {
            runtime_type(ctx, row.name)
        } else {
            c_function_type(ctx, row)
        };
        self.externs.insert(row.name, func_ty);
        let callee = CallOpCallable::Direct(Identifier::try_from(row.name)?);
        let op = CallOp::new(ctx, callee, func_ty, operands).get_operation();
        let yields = self.op.deref(ctx).get_num_results() == 1;
        match (row.ret, yields) {
            (_, false) => {
                insert(ctx, self.rewriter, op, &self.loc);
                Ok(None)
            }
            (CType::Void, true) => Err(self.refuse(ctx, "of a `void` callee, with a result")),
            (kind, true) => {
                let result = self.push(ctx, op);
                if !kind.is_integer() {
                    return Ok(Some(result));
                }
                let width = self.c_result_width(ctx)?;
                let from = (kind.bits(), c_result_signed(kind));
                Ok(Some(self.resized(ctx, result, from, width)))
            }
        }
    }

    /// The integer `value` resized to the C kind's width, as
    /// `c_integer_operand` resizes it.
    fn c_integer(&mut self, ctx: &mut Context, value: Value, kind: CType) -> Result<Value> {
        let ty = value.get_type(ctx);
        let scalar = if self.converter.ty(ctx, ty)?.kind().is_numeric_literal() {
            ScalarTy::Int
        } else {
            match self.lowered(ctx, ty)? {
                LowerTy::Scalar(scalar) => scalar,
                _ => return Err(self.refuse(ctx, "of a non-scalar integer argument")),
            }
        };
        let from = match scalar {
            ScalarTy::Int => (64, true),
            ScalarTy::UInt => (64, false),
            ScalarTy::Bool => (1, false),
            ScalarTy::Sized(dtype) => mojito_vm::runtime::integer_dtype_bits(dtype)
                .ok_or_else(|| self.refuse(ctx, "of a floating-point argument"))?,
            ScalarTy::Ptr(_) | ScalarTy::Float64 | ScalarTy::Dtype => {
                return Err(self.refuse(ctx, "of a non-integer argument at an integer parameter"));
            }
        };
        let lane = scalar.handle(ctx);
        let value = cast(ctx, self.rewriter, &self.loc, value, lane);
        Ok(self.resized(ctx, value, from, kind.bits()))
    }

    /// A `Pointer`'s address, or the pointer field of a view struct
    /// (`CStringSpan`), loaded from its storage unless the value is the
    /// field, as `c_pointer_operand` reads it. An address outside the
    /// generic address space is refused, as the native ABI records none at
    /// the C boundary (R2432).
    fn c_pointer(&mut self, ctx: &mut Context, value: Value) -> Result<Value> {
        let ty = self.converter.ty(ctx, value.get_type(ctx))?;
        if ty.is_pointer_layout() {
            let address = self.address(ctx, value)?;
            return match value_address_space(ctx, address) {
                0 => Ok(address),
                _ => Err(self.refuse(ctx, &boundary_space(&ty))),
            };
        }
        let field = ty
            .kind()
            .as_non_simd_struct()
            .and_then(|_| self.converter.declarations().struct_instance(&ty))
            .and_then(|(declaration, _)| {
                let fields: Vec<Ty> = declaration
                    .fields
                    .iter()
                    .map(|(_, ty)| ty.clone())
                    .collect();
                let position = fields.iter().position(|field| field.is_pointer_layout())?;
                Some((fields, position))
            });
        let Some((fields, position)) = field else {
            return Err(self.refuse(ctx, &format!("of `{ty}`, no pointer-carrying view")));
        };
        if address_space_slot(&fields[position]).is_some_and(|space| !space.is_generic()) {
            return Err(self.refuse(ctx, &boundary_space(&fields[position])));
        }
        match self.lowered(ctx, value.get_type(ctx))? {
            LowerTy::Scalar(ScalarTy::Ptr(_)) => self.address(ctx, value),
            LowerTy::Aggregate { .. } => {
                let offset = self
                    .converter
                    .layout()
                    .struct_layout(&fields)
                    .map_err(|error| self.refuse(ctx, &format!("of no layout ({error})")))?
                    .offsets[position];
                let storage = self.address(ctx, value)?;
                let address = byte_offset(ctx, self.rewriter, &self.loc, storage, offset);
                let ty: TypeHandle = pointer(ctx);
                let load = LoadOp::new(ctx, address, ty).get_operation();
                Ok(self.push(ctx, load))
            }
            _ => Err(self.refuse(ctx, &format!("of `{ty}`, no pointer-carrying view"))),
        }
    }

    /// The address `value` holds, cast to its `ptr`.
    fn address(&mut self, ctx: &mut Context, value: Value) -> Result<Value> {
        let ty = self
            .converter
            .convert(ctx, &self.function, value.get_type(ctx))?;
        if ty.deref(ctx).downcast_ref::<PointerType>().is_none() {
            return Err(self.refuse(ctx, "through a value no address holds"));
        }
        Ok(cast(ctx, self.rewriter, &self.loc, value, ty))
    }

    /// The integer `value` of `from`'s width, resized to `to` bits
    /// ([`resized`]).
    fn resized(&mut self, ctx: &mut Context, value: Value, from: (u32, bool), to: u32) -> Value {
        let ty = IntegerType::get(ctx, to, Signedness::Signless).into();
        resized(ctx, self.rewriter, &self.loc, value, from, (to, ty))
    }

    /// How the native ABI holds a value of the dialect type `ty`.
    fn lowered(&self, ctx: &Context, ty: TypeHandle) -> Result<LowerTy> {
        self.converter.lower(ctx, &self.function, ty)
    }

    /// The width of the op's integer result, as `c_integer_result` reads
    /// its destination's.
    fn c_result_width(&self, ctx: &Context) -> Result<u32> {
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        let ty = self.converter.ty(ctx, result)?;
        match ty.kind() {
            kind if kind.is_int() || kind.is_uint() => Ok(64),
            kind => scalar_simd_dtype(kind)
                .and_then(mojito_vm::runtime::integer_dtype_bits)
                .map(|(bits, _)| bits)
                .ok_or_else(|| self.refuse(ctx, &format!("into `{ty}`, no integer"))),
        }
    }
}

/// Why an address of `ty` outside the generic address space stops at the
/// C boundary.
fn boundary_space(ty: &Ty) -> String {
    format!(
        "of a pointer `{ty}` outside the generic address space, which the native ABI records \
         none of at the C boundary (R2432)"
    )
}
