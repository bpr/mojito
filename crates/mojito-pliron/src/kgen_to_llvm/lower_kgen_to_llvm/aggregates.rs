//! The struct ops of `lower-kgen-to-llvm`, and the `mojito.field_get` and
//! `mojito.closure_make` gaps, each as the MIR lowering lowers the MIR
//! form it stands for (`lower/ctors.rs`, `lower/places.rs`,
//! `lower/closures.rs`), laid out by the native ABI.
//!
//! - `kgen.struct_create` is fresh storage holding each field at its
//!   offset; a register-passable struct of one field is that field, as
//!   upstream's `LowerKGENToLLVM` lowers a one-element struct, and a
//!   zero-sized struct the `llvm.undef` of its empty struct. A literal
//!   struct lays its elements out as that many fields.
//! - `kgen.struct_extract` reads a literal struct's element at its offset,
//!   and `mojito.field_get` a struct value's field by name, a
//!   register-passable struct of one field being that field.
//! - `kgen.struct_gep` is its container's address advanced to the field's
//!   offset, cast to the generic space MIR types it in (R3211); a
//!   symbolic field index, which elaboration closes, is refused.
//! - `mojito.closure_make` is the two-word `{ invoke, env }` callable: the
//!   `invoke` thunk of its callee over its captures ([`Thunks`]) and the
//!   environment record holding each captured address, null with none.
//!
//! The variant ops, which share this conversion, are [`variants`]'s.
//!
//! `kgen.struct_concat` and `kgen.struct_load_indirect`, which no concrete
//! program holds, as the MIR lowering lowers neither, stay for the
//! legality check to name.

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::irbuild::dialect_conversion::DialectConversionRewriter;
use pliron::irbuild::inserter::{Inserter, OpInsertionPoint};
use pliron::irbuild::rewriter::Rewriter;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron_llvm::op_interfaces::CastOpInterface;
use pliron_llvm::ops::{AddrSpaceCastOp, AddressOfOp, StoreOp, UndefOp, ZeroOp};

use mojito_dialect::hlcf::interfaces::op_name;
use mojito_dialect::kgen::aggregate::{StructCreateOp, StructExtractOp};
use mojito_dialect::kgen::constant::export_constant;
use mojito_dialect::kgen::memory::{GepIndex, StructGepOp};
use mojito_dialect::mojito::aggregate::{ClosureMakeOp, FieldGetOp};
use mojito_native::native::layout::{Layout, StructLayout};
use mojito_types::types::{Ty, TyKind, literal_struct_elements};

use super::super::llvm_lowering_utils::{
    byte_offset, cast, entry_block, entry_storage, insert, load_value, pointer, store_value,
};
use super::{KgenToLlvm, enclosing_function, refusal, variants};
use crate::lower::{LowerTy, contract_abi, contract_target_disagreement, lower_ty};

/// Whether `op` is one of the struct or variant ops or gaps the pass
/// converts.
pub(super) fn is_aggregate(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<StructCreateOp>(op, ctx)
        || Operation::is_op::<StructExtractOp>(op, ctx)
        || Operation::is_op::<StructGepOp>(op, ctx)
        || Operation::is_op::<FieldGetOp>(op, ctx)
        || Operation::is_op::<ClosureMakeOp>(op, ctx)
        || variants::is_variant(ctx, op)
}

impl KgenToLlvm<'_> {
    /// Convert the struct or variant op or gap `op`, its result the value
    /// its form computes, cast back for the ops that read it.
    pub(super) fn convert_aggregate(
        &self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        op: Ptr<Operation>,
    ) -> Result<()> {
        let loc = op.deref(ctx).loc().clone();
        let entry = enclosing_function(ctx, op).and_then(|func| entry_block(ctx, func));
        let (Some(abi), Some(entry)) = (self.caller(ctx, op), entry) else {
            return Err(pliron::input_error!(
                loc,
                "`{}` converts a function before its struct and variant ops",
                super::PASS_NAME
            ));
        };
        rewriter.set_insertion_point(OpInsertionPoint::BeforeOperation(op));
        let mut site = AggregateSite {
            pass: self,
            rewriter,
            loc,
            function: abi.symbol.clone(),
            entry,
            op,
        };
        let operands: Vec<Value> = op.deref(ctx).operands().collect();
        let value = if Operation::is_op::<StructCreateOp>(op, ctx) {
            site.struct_create(ctx, &operands)?
        } else if Operation::is_op::<StructExtractOp>(op, ctx) {
            site.struct_extract(ctx, &operands)?
        } else if Operation::is_op::<StructGepOp>(op, ctx) {
            site.struct_gep(ctx, &operands)?
        } else if Operation::is_op::<FieldGetOp>(op, ctx) {
            site.field_get(ctx, &operands)?
        } else if variants::is_variant(ctx, op) {
            site.variant(ctx, &operands)?
        } else {
            site.closure_make(ctx, &operands)?
        };
        site.define(ctx, value)?;
        site.rewriter.erase_operation(ctx, op);
        Ok(())
    }
}

/// One struct or variant op or gap being converted in the function
/// `function`.
pub(super) struct AggregateSite<'a, 'r> {
    pub(super) pass: &'a KgenToLlvm<'a>,
    pub(super) rewriter: &'r mut DialectConversionRewriter,
    pub(super) loc: Location,
    pub(super) function: String,
    pub(super) entry: Ptr<BasicBlock>,
    pub(super) op: Ptr<Operation>,
}

impl AggregateSite<'_, '_> {
    /// `kgen.struct_create`, as the MIR lowering's `lower_struct_create`.
    fn struct_create(&mut self, ctx: &mut Context, fields: &[Value]) -> Result<Value> {
        let result = self.result_type(ctx);
        let ty = self.pass.converter.ty(ctx, result)?;
        if let Some(elements) = literal_struct_elements(&ty) {
            if matches!(self.lowered(&ty)?, LowerTy::ZeroSized) {
                return self.undef(ctx, result);
            }
            let composed = self.struct_layout(ctx, &elements)?;
            return self.store_fields(ctx, &composed, &elements, fields);
        }
        let declarations = self.pass.converter.declarations();
        let Some((declaration, _)) = declarations.struct_instance(&ty) else {
            return Err(self.refuse(ctx, &format!("of `{ty}`, which declares no struct")));
        };
        let field_tys: Vec<Ty> = declaration
            .fields
            .iter()
            .map(|(_, ty)| ty.clone())
            .collect();
        let held = declarations.register_field(&declaration.name).is_some();
        match self.lowered(&ty)? {
            LowerTy::Scalar(scalar) if held => match fields {
                [field] => {
                    let handle = scalar.handle(ctx);
                    Ok(cast(ctx, self.rewriter, &self.loc, *field, handle))
                }
                _ => Err(self.refuse(ctx, "of a held struct, which takes its one field")),
            },
            LowerTy::ZeroSized => self.undef(ctx, result),
            LowerTy::Aggregate { .. } => {
                let composed = self.struct_layout(ctx, &field_tys)?;
                self.store_fields(ctx, &composed, &field_tys, fields)
            }
            LowerTy::Scalar(_) => Err(self.refuse(ctx, &format!("of `{ty}`, held as a scalar"))),
        }
    }

    /// `kgen.struct_extract`: the literal struct's element at its offset,
    /// as the MIR lowering's `lower_struct_extract`.
    fn struct_extract(&mut self, ctx: &mut Context, operands: &[Value]) -> Result<Value> {
        let [base] = operands else {
            return Err(self.refuse(ctx, "which takes one struct"));
        };
        let ty = self.pass.converter.ty(ctx, base.get_type(ctx))?;
        let Some(elements) = literal_struct_elements(&ty) else {
            return Err(self.refuse(ctx, &format!("of `{ty}`, which is no literal struct")));
        };
        let index = Operation::get_op::<StructExtractOp>(self.op, ctx)
            .and_then(|extract| extract.index(ctx))
            .and_then(|index| export_constant(ctx, self.pass.converter.params(), &index).ok())
            .and_then(|index| index.index_attribute())
            .and_then(|index| usize::try_from(index).ok())
            .filter(|index| *index < elements.len());
        let Some(index) = index else {
            return Err(self.refuse(ctx, "whose element index names no element"));
        };
        let composed = self.struct_layout(ctx, &elements)?;
        self.read_at(ctx, *base, composed.offsets[index], &elements[index])
    }

    /// `kgen.struct_gep`: the container's address advanced to the field's
    /// offset, as the MIR lowering's `lower_gep`.
    fn struct_gep(&mut self, ctx: &mut Context, operands: &[Value]) -> Result<Value> {
        let [container] = operands else {
            return Err(self.refuse(ctx, "which takes one address"));
        };
        let index = Operation::get_op::<StructGepOp>(self.op, ctx).and_then(|gep| gep.index(ctx));
        let Some(GepIndex::Known(index)) = index else {
            return Err(self.refuse(ctx, "of a symbolic field, which elaboration closes"));
        };
        let pointee = self.pointee(ctx, container.get_type(ctx))?;
        let Some(fields) = self
            .pass
            .converter
            .declarations()
            .struct_gep_fields(&pointee)
        else {
            return Err(self.refuse(ctx, &format!("over `{pointee}`, which has no fields")));
        };
        let offsets = self.struct_layout(ctx, &fields)?.offsets;
        let offset = usize::try_from(index)
            .ok()
            .and_then(|index| offsets.get(index).copied());
        let Some(offset) = offset else {
            return Err(self.refuse(ctx, &format!("of `{pointee}`'s absent field {index}")));
        };
        let base = self.operand(ctx, *container)?;
        let address = byte_offset(ctx, self.rewriter, &self.loc, base, offset);
        let result = self
            .pass
            .converter
            .convert(ctx, &self.function, self.result_type(ctx))?;
        if result == address.get_type(ctx) {
            return Ok(address);
        }
        // MIR types the field's address in the generic space whatever its
        // container's (R3211), where upstream's keeps the container's.
        let generic = AddrSpaceCastOp::new(ctx, address, result).get_operation();
        Ok(self.push(ctx, generic))
    }

    /// `mojito.field_get`: the named field of a struct value, as the MIR
    /// lowering's `lower_get_field`.
    fn field_get(&mut self, ctx: &mut Context, operands: &[Value]) -> Result<Value> {
        let [base] = operands else {
            return Err(self.refuse(ctx, "which takes one struct"));
        };
        let Some(field) =
            Operation::get_op::<FieldGetOp>(self.op, ctx).and_then(|get| get.field(ctx))
        else {
            return Err(self.refuse(ctx, "which names no field"));
        };
        let result = self.result_type(ctx);
        let mut base_ty = self.pass.converter.ty(ctx, base.get_type(ctx))?;
        let declarations = self.pass.converter.declarations();
        let held = declarations
            .struct_instance(&base_ty)
            .is_some_and(|(declaration, _)| {
                declarations.register_field(&declaration.name).is_some()
            });
        match self.lowered(&base_ty)? {
            LowerTy::Scalar(scalar) if held => {
                let handle = scalar.handle(ctx);
                return Ok(cast(ctx, self.rewriter, &self.loc, *base, handle));
            }
            LowerTy::ZeroSized => return self.undef(ctx, result),
            _ => {}
        }
        while let TyKind::Ref(reference) = base_ty.kind() {
            base_ty = reference.referent.clone();
        }
        let Some((declaration, _)) = declarations.struct_instance(&base_ty) else {
            return Err(self.refuse(ctx, &format!("of `{base_ty}`, which declares no struct")));
        };
        let Some(position) = declaration
            .fields
            .iter()
            .position(|(name, _)| *name == field)
        else {
            return Err(self.refuse(ctx, &format!("of `{base_ty}`, which has no `{field}`")));
        };
        let field_tys: Vec<Ty> = declaration
            .fields
            .iter()
            .map(|(_, ty)| ty.clone())
            .collect();
        let offset = self.struct_layout(ctx, &field_tys)?.offsets[position];
        self.read_at(ctx, *base, offset, &field_tys[position])
    }

    /// `mojito.closure_make`: the `{ invoke, env }` callable of its callee
    /// over the captured addresses `captures`, as the MIR lowering's
    /// `lower_make_closure`.
    fn closure_make(&mut self, ctx: &mut Context, captures: &[Value]) -> Result<Value> {
        let Some(callee) =
            Operation::get_op::<ClosureMakeOp>(self.op, ctx).and_then(|make| make.callee(ctx))
        else {
            return Err(self.refuse(ctx, "which names no callee"));
        };
        let result = self.result_type(ctx);
        let contract = self.pass.converter.ty(ctx, result)?;
        let layout = self.pass.converter.layout();
        let abi = contract_abi(
            ctx,
            &self.function,
            &contract,
            &layout,
            self.pass.converter.declarations(),
        )
        .map_err(|error| super::carried(self.loc.clone(), error))?;
        let Some(target) = self.pass.abis.get(&callee.symbol) else {
            return Err(self.refuse(
                ctx,
                &format!(
                    "of `{}`, which the module defines no `kgen.func` for",
                    callee.symbol
                ),
            ));
        };
        if let Some(disagreement) =
            contract_target_disagreement(&abi, &target.signature, captures.len(), &callee.symbol)
        {
            return Err(self.refuse(ctx, &disagreement));
        }
        let ptr = pointer(ctx);
        let environment = if captures.is_empty() {
            let null = ZeroOp::new(ctx, ptr).get_operation();
            self.push(ctx, null)
        } else {
            let record = Layout {
                size: 8 * captures.len() as u64,
                align: 8,
            };
            let record = entry_storage(ctx, self.rewriter, self.entry, &self.loc, record);
            for (index, capture) in captures.iter().enumerate() {
                let slot = byte_offset(ctx, self.rewriter, &self.loc, record, 8 * index as u64);
                let address = cast(ctx, self.rewriter, &self.loc, *capture, ptr);
                let store = StoreOp::new(ctx, address, slot);
                insert(ctx, self.rewriter, store.get_operation(), &self.loc);
            }
            record
        };
        let thunk = self
            .pass
            .thunks
            .borrow_mut()
            .ensure(ctx, &callee.symbol, captures.len())?;
        let Some(thunk) = thunk else {
            return Err(self.refuse(ctx, "whose callee has no native signature"));
        };
        let storage = entry_storage(
            ctx,
            self.rewriter,
            self.entry,
            &self.loc,
            Layout { size: 16, align: 8 },
        );
        let invoke = AddressOfOp::new(ctx, thunk, 0).get_operation();
        let invoke = self.push(ctx, invoke);
        let store = StoreOp::new(ctx, invoke, storage);
        insert(ctx, self.rewriter, store.get_operation(), &self.loc);
        let environment_slot = byte_offset(ctx, self.rewriter, &self.loc, storage, 8);
        let store = StoreOp::new(ctx, environment, environment_slot);
        insert(ctx, self.rewriter, store.get_operation(), &self.loc);
        Ok(storage)
    }

    /// Fresh storage of `composed`'s layout holding each of `values`, of
    /// the types `tys`, at its offset.
    fn store_fields(
        &mut self,
        ctx: &mut Context,
        composed: &StructLayout,
        tys: &[Ty],
        values: &[Value],
    ) -> Result<Value> {
        if values.len() != tys.len() {
            return Err(self.refuse(ctx, "of other than one value per field"));
        }
        let storage = entry_storage(ctx, self.rewriter, self.entry, &self.loc, composed.layout);
        for ((value, ty), offset) in values.iter().zip(tys).zip(&composed.offsets) {
            let lowered = self.lowered(ty)?;
            let value = self.operand(ctx, *value)?;
            let address = byte_offset(ctx, self.rewriter, &self.loc, storage, *offset);
            store_value(ctx, self.rewriter, &self.loc, value, address, &lowered);
        }
        Ok(storage)
    }

    /// The value of type `ty` at `offset` in the storage `base` addresses,
    /// read as its type lowers; a zero-sized one reads nothing.
    pub(super) fn read_at(
        &mut self,
        ctx: &mut Context,
        base: Value,
        offset: u64,
        ty: &Ty,
    ) -> Result<Value> {
        let result = self.result_type(ctx);
        let lowered = self.lowered(ty)?;
        if matches!(lowered, LowerTy::ZeroSized) {
            return self.undef(ctx, result);
        }
        let empty = self.pass.converter.convert(ctx, &self.function, result)?;
        let base = self.operand(ctx, base)?;
        let address = byte_offset(ctx, self.rewriter, &self.loc, base, offset);
        Ok(load_value(
            ctx,
            self.rewriter,
            (self.entry, &self.loc),
            address,
            &lowered,
            empty,
        ))
    }

    /// Give the op's result the value `value` computes, cast to the
    /// result's type for the ops that read it.
    fn define(&mut self, ctx: &mut Context, value: Value) -> Result<()> {
        let result = self.op.deref(ctx).get_result(0);
        let ty = result.get_type(ctx);
        if self.pass.converter.convert(ctx, &self.function, ty)? != value.get_type(ctx) {
            return Err(self.refuse(
                ctx,
                "whose result converts to other than the value it computes",
            ));
        }
        let defined = cast(ctx, self.rewriter, &self.loc, value, ty);
        self.rewriter.replace_value_uses_with(ctx, result, defined);
        Ok(())
    }

    /// `value` cast to the type the converter gives it.
    pub(super) fn operand(&mut self, ctx: &mut Context, value: Value) -> Result<Value> {
        let ty = self
            .pass
            .converter
            .convert(ctx, &self.function, value.get_type(ctx))?;
        Ok(cast(ctx, self.rewriter, &self.loc, value, ty))
    }

    /// The type of the op's result.
    pub(super) fn result_type(&self, ctx: &Context) -> TypeHandle {
        self.op.deref(ctx).get_result(0).get_type(ctx)
    }

    /// How the native ABI holds a value of the MIR type `ty`.
    pub(super) fn lowered(&self, ty: &Ty) -> Result<LowerTy> {
        lower_ty(
            &self.function,
            ty,
            &self.pass.converter.layout(),
            self.pass.converter.declarations(),
            None,
        )
        .map_err(|error| super::carried(self.loc.clone(), error))
    }

    /// The composed layout of fields of the types `fields`.
    fn struct_layout(&self, ctx: &Context, fields: &[Ty]) -> Result<StructLayout> {
        self.pass
            .converter
            .layout()
            .struct_layout(fields)
            .map_err(|error| self.refuse(ctx, &format!("of no layout ({error})")))
    }

    /// The element an address of the dialect type `ty` addresses.
    fn pointee(&self, ctx: &Context, ty: TypeHandle) -> Result<Ty> {
        let ty = self.pass.converter.ty(ctx, ty)?;
        ty.kind()
            .address_parts()
            .map(|(element, _)| element.clone())
            .ok_or_else(|| self.refuse(ctx, &format!("through `{ty}`, which is no address")))
    }

    /// The `llvm.undef` of the zero-sized dialect type `ty`.
    fn undef(&mut self, ctx: &mut Context, ty: TypeHandle) -> Result<Value> {
        let empty = self.pass.converter.convert(ctx, &self.function, ty)?;
        let undef = UndefOp::new(ctx, empty).get_operation();
        Ok(self.push(ctx, undef))
    }

    /// Insert `op` and return its one result.
    pub(super) fn push(&mut self, ctx: &Context, op: Ptr<Operation>) -> Value {
        insert(ctx, self.rewriter, op, &self.loc);
        op.deref(ctx).get_result(0)
    }

    /// The refusal of the op, `what` saying why.
    pub(super) fn refuse(&self, ctx: &Context, what: &str) -> pliron::result::Error {
        let name = op_name(ctx, self.op);
        refusal(
            &self.loc,
            &self.function,
            format!("`{name}` in `{}`, {what}", self.function),
        )
    }
}
