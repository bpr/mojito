//! The memory, address, and `!pop.array` ops of `lower-pop-to-llvm`, each
//! as the MIR lowering lowers the MIR form it stands for
//! (`lower/places.rs`, `lower/ctors.rs`, `lower/pointers.rs`), laid out by
//! the native ABI.
//!
//! - `pop.stack_allocation` is byte storage of its element's layout at the
//!   start of the function's entry block, as `lower_stack_allocation`
//!   hoists it; a `Never` element, the error slot of a `raises Never`
//!   instance, is zero-sized storage no raise writes. Its lifetime markers
//!   lower to nothing, as the MIR lowering drops them (R3143).
//! - `pop.load` reads the value its address holds and `pop.store` writes
//!   one ([`load_value`], [`store_value`]): a scalar loaded or stored, an
//!   aggregate's bytes copied. An atomic access, one carrying an
//!   `ordering`, is [`super::atomics`]'s.
//! - `pop.array_gep` and `pop.offset` are the address `index` elements on,
//!   by an `i8` GEP of `index * size`, checking nothing, as upstream's GEP
//!   does not: an access through a `pop.offset` checks its pointer
//!   ([`super::super::guard_pointer_offsets`]). `pop.pointer_to_index` is
//!   the address as an `i64`.
//! - `pop.variant_bitcast` is the variant's address advanced to its
//!   payload, whichever alternative it names, reading no tag, as
//!   `lower_gep` does. `pop.variant_discr_gep`, which no concrete program
//!   holds, stays for the legality check to name.
//! - `pop.pointer_bitcast`, `lit.ref_to_pointer`, and the
//!   `mojito.pointer_convert` gap retype an address, one `ptr` within its
//!   address space or an `addrspacecast` between two, as
//!   `lower_pointer_retype` does.
//! - `pop.array_create`, `pop.array_repeat`, `pop.array_get`, and
//!   `pop.array_replace` build, read, and copy `!pop.array` storage, each
//!   element at its stride.

use pliron::context::Context;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron_llvm::op_interfaces::{CastOpInterface, IntBinArithOpWithOverflowFlag};
use pliron_llvm::ops::{AddrSpaceCastOp, GepIndex, GetElementPtrOp, MulOp, PtrToIntOp, UndefOp};
use pliron_llvm::types::PointerType;

use mojito_dialect::kgen::constant::export_constant;
use mojito_dialect::pop::array::{ArrayGetOp, ArrayReplaceOp};
use mojito_native::native::layout::Layout;
use mojito_types::types::{Ty, TyKind};

use super::super::carried;
use super::super::llvm_lowering_utils::{
    byte_offset, cast, entry_storage, integer, load_value, mem_copy, pointer, store_value,
};
use super::{Form, Result, Site};
use crate::lower::{LowerTy, ScalarTy, no_overflow_flags};

impl Site<'_, '_> {
    /// The value a memory form computes, `None` for a form with no
    /// result.
    pub(super) fn lower_memory(
        &mut self,
        ctx: &mut Context,
        form: Form,
        operands: &[Value],
    ) -> Result<Option<Value>> {
        let value = match (form, operands) {
            (Form::StackAllocation, []) => self.stack_allocation(ctx)?,
            (Form::LifetimeMarker, _) => return Ok(None),
            (Form::Load, [address]) => {
                let address = self.address(ctx, *address)?;
                self.load_result(ctx, address)?
            }
            (Form::Store, [value, address]) => {
                let address = self.address(ctx, *address)?;
                let lowered = self.lowered(ctx, value.get_type(ctx))?;
                let value = self.operand(ctx, *value)?;
                store_value(ctx, self.rewriter, &self.loc, value, address, &lowered);
                return Ok(None);
            }
            (Form::ArrayGep, [array, index]) => {
                let element = self.array_of(ctx, *array)?.0;
                let base = self.address(ctx, *array)?;
                self.element_address(ctx, base, *index, &element)?
            }
            (Form::VariantBitcast, [variant]) => {
                let pointee = self.pointee(ctx, variant.get_type(ctx))?;
                let TyKind::Variant(alternatives) = pointee.kind() else {
                    return Err(self.refuse(ctx, "over an address of no `!kgen.variant`"));
                };
                let layout = self.converter.layout().variant_layout(alternatives);
                let offset = layout
                    .map_err(|error| self.refuse(ctx, &format!("of no layout ({error})")))?
                    .payload_offset;
                let base = self.address(ctx, *variant)?;
                byte_offset(ctx, self.rewriter, &self.loc, base, offset)
            }
            (Form::Offset, [pointer, index]) => {
                let element = self.pointee(ctx, pointer.get_type(ctx))?;
                let base = self.address(ctx, *pointer)?;
                self.element_address(ctx, base, *index, &element)?
            }
            (Form::PointerToIndex, [pointer]) => {
                let address = self.address(ctx, *pointer)?;
                let result = self.op.deref(ctx).get_result(0).get_type(ctx);
                let int = self.convert(ctx, result)?;
                let op = PtrToIntOp::new(ctx, address, int).get_operation();
                self.push(ctx, op)
            }
            (Form::Retype, [value]) => self.retype(ctx, *value)?,
            (Form::ArrayCreate, elements) => self.array_create(ctx, elements)?,
            (Form::ArrayRepeat, [value]) => self.array_repeat(ctx, *value)?,
            (Form::ArrayGet, [array]) => {
                let index = self.array_index(ctx)?;
                let (_, stride) = self.array_of_value(ctx, *array)?;
                let storage = self.operand(ctx, *array)?;
                let address = byte_offset(ctx, self.rewriter, &self.loc, storage, stride * index);
                self.load_result(ctx, address)?
            }
            (Form::ArrayReplace, [value, array]) => self.array_replace(ctx, *value, *array)?,
            _ => return Err(self.refuse(ctx, "whose operands its form does not take")),
        };
        Ok(Some(value))
    }

    /// `value` cast to the type the converter gives it.
    pub(super) fn operand(&mut self, ctx: &mut Context, value: Value) -> Result<Value> {
        let ty = self.convert(ctx, value.get_type(ctx))?;
        Ok(cast(ctx, self.rewriter, &self.loc, value, ty))
    }

    /// The address `value` holds, cast to its `ptr`.
    pub(super) fn address(&mut self, ctx: &mut Context, value: Value) -> Result<Value> {
        let address = self.operand(ctx, value)?;
        if address
            .get_type(ctx)
            .deref(ctx)
            .downcast_ref::<PointerType>()
            .is_none()
        {
            return Err(self.refuse(ctx, "through a value no address holds"));
        }
        Ok(address)
    }

    /// How the native ABI holds a value of the dialect type `ty`.
    pub(super) fn lowered(&self, ctx: &Context, ty: TypeHandle) -> Result<LowerTy> {
        self.converter.lower(ctx, &self.function, ty)
    }

    /// `pop.stack_allocation`: entry storage of its element's layout.
    fn stack_allocation(&mut self, ctx: &mut Context) -> Result<Value> {
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        let element = self.pointee(ctx, result)?;
        let layout = if element == TyKind::Never {
            Layout::ZERO
        } else {
            self.layout_of(ctx, &element)?
        };
        if self.convert(ctx, result)? != pointer(ctx) {
            return Err(self.refuse(ctx, "of storage outside the generic address space"));
        }
        let entry = self.entry(ctx)?;
        Ok(entry_storage(ctx, self.rewriter, entry, &self.loc, layout))
    }

    /// The op's result, the value at `address`, read as its type lowers.
    fn load_result(&mut self, ctx: &mut Context, address: Value) -> Result<Value> {
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        let lowered = self.lowered(ctx, result)?;
        let empty = self.convert(ctx, result)?;
        let entry = self.entry(ctx)?;
        Ok(load_value(
            ctx,
            self.rewriter,
            (entry, &self.loc),
            address,
            &lowered,
            empty,
        ))
    }

    /// The address `index` elements of type `element` past `base`.
    fn element_address(
        &mut self,
        ctx: &mut Context,
        base: Value,
        index: Value,
        element: &Ty,
    ) -> Result<Value> {
        let size = self.layout_of(ctx, element)?.size;
        let index = self.scalar(ctx, index, ScalarTy::Int);
        let size = integer(ctx, self.rewriter, &self.loc, 64, size);
        let bytes = MulOp::new_with_overflow_flag(ctx, index, size, no_overflow_flags());
        let bytes = self.push(ctx, bytes.get_operation());
        let byte = ScalarTy::Sized(mojito_ast::ast::Dtype::UInt8).handle(ctx);
        let gep = GetElementPtrOp::new(ctx, base, vec![GepIndex::Value(bytes)], byte);
        Ok(self.push(ctx, gep.get_operation()))
    }

    /// An address retyped: the same `ptr`, or an `addrspacecast` between
    /// two address spaces. A value held in storage is copied, as the MIR
    /// lowering's `lower_copy_value` copies it.
    fn retype(&mut self, ctx: &mut Context, value: Value) -> Result<Value> {
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        let to = self.convert(ctx, result)?;
        let from = self.convert(ctx, value.get_type(ctx))?;
        let input = cast(ctx, self.rewriter, &self.loc, value, from);
        if from == to {
            return match self.lowered(ctx, result)? {
                LowerTy::Aggregate { layout, .. } => {
                    let entry = self.entry(ctx)?;
                    let storage = entry_storage(ctx, self.rewriter, entry, &self.loc, layout);
                    mem_copy(ctx, self.rewriter, &self.loc, storage, input, layout.size);
                    Ok(storage)
                }
                _ => Ok(input),
            };
        }
        let is_pointer = |ty: TypeHandle| ty.deref(ctx).downcast_ref::<PointerType>().is_some();
        if !is_pointer(from) || !is_pointer(to) {
            return Err(self.refuse(ctx, "between two types that are not both addresses"));
        }
        let op = AddrSpaceCastOp::new(ctx, input, to).get_operation();
        Ok(self.push(ctx, op))
    }

    /// `pop.array_create`: fresh storage holding each of `elements` at
    /// its offset, as the MIR lowering's `collect_pack_elements` lays out
    /// that many fields of the element type.
    fn array_create(&mut self, ctx: &mut Context, elements: &[Value]) -> Result<Value> {
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        let Some(element) = self.array_ty(ctx, result)?.map(|(element, _)| element) else {
            return Err(self.refuse(ctx, "of no `!pop.array`"));
        };
        if matches!(self.lowered(ctx, result)?, LowerTy::ZeroSized) {
            return self.undef(ctx, result);
        }
        let fields = vec![element.clone(); elements.len()];
        let composed = self
            .converter
            .layout()
            .struct_layout(&fields)
            .map_err(|error| self.refuse(ctx, &format!("of no layout ({error})")))?;
        let lowered = self.lowered_ty(&element)?;
        let entry = self.entry(ctx)?;
        let storage = entry_storage(ctx, self.rewriter, entry, &self.loc, composed.layout);
        for (value, offset) in elements.iter().zip(&composed.offsets) {
            let value = self.operand(ctx, *value)?;
            let address = byte_offset(ctx, self.rewriter, &self.loc, storage, *offset);
            store_value(ctx, self.rewriter, &self.loc, value, address, &lowered);
        }
        Ok(storage)
    }

    /// `pop.array_repeat`: fresh storage holding `value` at every
    /// element's stride.
    fn array_repeat(&mut self, ctx: &mut Context, value: Value) -> Result<Value> {
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        let LowerTy::Aggregate { layout, .. } = self.lowered(ctx, result)? else {
            return self.undef(ctx, result);
        };
        let (element, size, stride) = self.array_shape(ctx, result)?;
        let lowered = self.lowered_ty(&element)?;
        let entry = self.entry(ctx)?;
        let storage = entry_storage(ctx, self.rewriter, entry, &self.loc, layout);
        let value = self.operand(ctx, value)?;
        for at in 0..size {
            let address = byte_offset(ctx, self.rewriter, &self.loc, storage, stride * at);
            store_value(ctx, self.rewriter, &self.loc, value, address, &lowered);
        }
        Ok(storage)
    }

    /// `pop.array_replace`: a fresh copy of `array`'s storage with `value`
    /// stored at the op's element.
    fn array_replace(&mut self, ctx: &mut Context, value: Value, array: Value) -> Result<Value> {
        let result = self.op.deref(ctx).get_result(0).get_type(ctx);
        let LowerTy::Aggregate { layout, .. } = self.lowered(ctx, result)? else {
            return self.undef(ctx, result);
        };
        let index = self.array_index(ctx)?;
        let (element, stride) = self.array_of_value(ctx, array)?;
        let lowered = self.lowered_ty(&element)?;
        let entry = self.entry(ctx)?;
        let storage = entry_storage(ctx, self.rewriter, entry, &self.loc, layout);
        let source = self.operand(ctx, array)?;
        mem_copy(ctx, self.rewriter, &self.loc, storage, source, layout.size);
        let value = self.operand(ctx, value)?;
        let address = byte_offset(ctx, self.rewriter, &self.loc, storage, stride * index);
        store_value(ctx, self.rewriter, &self.loc, value, address, &lowered);
        Ok(storage)
    }

    /// How the native ABI holds a value of the MIR type `ty`.
    fn lowered_ty(&self, ty: &Ty) -> Result<LowerTy> {
        crate::lower::lower_ty(
            &self.function,
            ty,
            &self.converter.layout(),
            self.converter.declarations(),
            None,
        )
        .map_err(|error| carried(self.loc.clone(), error))
    }

    /// The layout of the MIR type `ty`.
    fn layout_of(&self, ctx: &Context, ty: &Ty) -> Result<Layout> {
        self.converter
            .layout()
            .layout_of(ty)
            .map_err(|error| self.refuse(ctx, &format!("over `{ty}`, of no layout ({error})")))
    }

    /// The element an address of the dialect type `ty` addresses.
    fn pointee(&self, ctx: &Context, ty: TypeHandle) -> Result<Ty> {
        let ty = self.converter.ty(ctx, ty)?;
        ty.kind()
            .address_parts()
            .map(|(element, _)| element.clone())
            .ok_or_else(|| self.refuse(ctx, &format!("through `{ty}`, which is no address")))
    }

    /// The element type and element count of the dialect type `ty`, when
    /// it is a `!pop.array` of a known size.
    fn array_ty(&self, ctx: &Context, ty: TypeHandle) -> Result<Option<(Ty, Option<u64>)>> {
        let ty = self.converter.ty(ctx, ty)?;
        Ok(match ty.kind() {
            TyKind::PopArray { size, element } => Some((element.clone(), size.known())),
            _ => None,
        })
    }

    /// The element type, element count, and element stride of the
    /// `!pop.array` dialect type `ty`.
    fn array_shape(&self, ctx: &Context, ty: TypeHandle) -> Result<(Ty, u64, u64)> {
        let Some((element, Some(size))) = self.array_ty(ctx, ty)? else {
            return Err(self.refuse(ctx, "of no `!pop.array` of a known size"));
        };
        let stride = self.layout_of(ctx, &element)?.size;
        Ok((element, size, stride))
    }

    /// The element type and stride of the `!pop.array` value `array`.
    fn array_of_value(&self, ctx: &Context, array: Value) -> Result<(Ty, u64)> {
        let (element, _, stride) = self.array_shape(ctx, array.get_type(ctx))?;
        Ok((element, stride))
    }

    /// The element type of the `!pop.array` the address `array` addresses.
    fn array_of(&self, ctx: &Context, array: Value) -> Result<(Ty, u64)> {
        let pointee = self.pointee(ctx, array.get_type(ctx))?;
        let TyKind::PopArray { element, .. } = pointee.kind() else {
            return Err(self.refuse(ctx, "over an address of no `!pop.array`"));
        };
        let stride = self.layout_of(ctx, element)?.size;
        Ok((element.clone(), stride))
    }

    /// The element a `pop.array_get` or `pop.array_replace` names.
    fn array_index(&self, ctx: &Context) -> Result<u64> {
        let index = Operation::get_op::<ArrayGetOp>(self.op, ctx)
            .and_then(|get| get.index(ctx))
            .or_else(|| {
                Operation::get_op::<ArrayReplaceOp>(self.op, ctx)
                    .and_then(|replace| replace.index(ctx))
            });
        index
            .and_then(|index| export_constant(ctx, self.converter.params(), &index).ok())
            .and_then(|index| index.index_attribute())
            .and_then(|index| u64::try_from(index).ok())
            .ok_or_else(|| self.refuse(ctx, "whose element index is not a known integer"))
    }

    /// The `llvm.undef` of the zero-sized dialect type `ty`.
    fn undef(&mut self, ctx: &mut Context, ty: TypeHandle) -> Result<Value> {
        let empty = self.convert(ctx, ty)?;
        let op = UndefOp::new(ctx, empty).get_operation();
        Ok(self.push(ctx, op))
    }
}
