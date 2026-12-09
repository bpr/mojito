//! Memory addressing: field offsets/layout, `GetField`, tuple
//! construction, the `!pop.array` ops, and the lowered memory ops'
//! allocations and GEPs.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_mir::mir::Const;
use mojito_types::types::TyKind;

impl FnLowering<'_> {
    /// The byte offset and checked type of `field` within struct type `ty`.
    pub(super) fn field_offset(
        &self,
        ty: &Ty,
        field: &str,
        dest: Reg,
    ) -> Result<(u64, Ty), PlironError> {
        let TyKind::Struct(name, _) = ty.kind() else {
            return Err(self.unsupported_reg(format!("field access on `{ty}`"), dest));
        };
        let Some((decl, _)) = self.mir_declarations.struct_instance(ty) else {
            return Err(
                self.unsupported_reg(format!("struct `{name}` without a declaration"), dest)
            );
        };
        let Some(position) = decl.fields.iter().position(|(n, _)| n == field) else {
            return Err(
                self.unsupported_reg(format!("struct `{name}` has no field `{field}`"), dest)
            );
        };
        let field_tys: Vec<Ty> = decl.fields.iter().map(|(_, t)| t.clone()).collect();
        let composed = self.struct_layout_of(&field_tys, dest)?;
        Ok((composed.offsets[position], field_tys[position].clone()))
    }

    /// The composed layout of `fields`, or a contextual rejection.
    pub(super) fn struct_layout_of(
        &self,
        fields: &[Ty],
        dest: Reg,
    ) -> Result<mojito_native::native::layout::StructLayout, PlironError> {
        self.layout
            .struct_layout(fields)
            .map_err(|error| self.unsupported_reg(format!("aggregate layout ({error})"), dest))
    }

    /// `GetField` on an aggregate-valued register (a field read through
    /// memory is a `kgen.struct.gep` and a `pop.load`).
    pub(super) fn lower_get_field(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        base: Reg,
        field: &str,
    ) -> Result<(), PlironError> {
        let Some(mut base_ty) = self.func.reg_types.get(&base.0).cloned() else {
            return Err(self.unsupported_reg(format!("untyped field base %r{}", base.0), dest));
        };
        // A held struct is its one field, so reading that field from a value
        // is the identity, as upstream's `LowerKGENToLLVM` lowers
        // `kgen.struct.extract` of a one-element register-passable struct.
        if self
            .mir_declarations
            .struct_instance(&base_ty)
            .is_some_and(|(decl, _)| self.mir_declarations.register_field(&decl.name).is_some())
        {
            match lower_ty(
                self.name,
                &base_ty,
                &self.layout,
                self.mir_declarations,
                self.reg_span(dest),
            )? {
                LowerTy::Scalar(scalar) => {
                    let value = self.reg_value(ctx, base, scalar)?;
                    self.reg_values.insert(dest.0, value);
                    return Ok(());
                }
                LowerTy::ZeroSized => {
                    self.erased.insert(dest.0);
                    return Ok(());
                }
                LowerTy::Aggregate { .. } => {}
            }
        }
        // An empty register-passable value holds nothing, so neither do its
        // fields.
        if matches!(
            lower_ty(
                self.name,
                &base_ty,
                &self.layout,
                self.mir_declarations,
                self.reg_span(dest),
            )?,
            LowerTy::ZeroSized
        ) {
            self.erased.insert(dest.0);
            return Ok(());
        }
        while let TyKind::Ref(reference) = base_ty.kind() {
            base_ty = reference.referent.clone();
        }
        let (offset, field_ty) = self.field_offset(&base_ty, field, dest)?;
        let base_ptr = self.reg_ptr(ctx, base)?;
        let address = if offset == 0 {
            base_ptr
        } else {
            self.gep_byte(ctx, base_ptr, offset, dest)
        };
        self.load_from(ctx, address, &field_ty, dest)
    }

    /// `array.create`: fresh `!pop.array` storage holding `elems` in order,
    /// laid out as that many fields of the element type are.
    pub(super) fn lower_array_create(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        elems: &[Reg],
    ) -> Result<(), PlironError> {
        let Some(TyKind::PopArray { element, .. }) = self.func.reg_types.get(&dest.0).map(Ty::kind)
        else {
            return Err(self.unsupported_reg("untyped array construction".into(), dest));
        };
        let elements = vec![element.clone(); elems.len()];
        let storage = self.collect_pack_elements(ctx, &elements, elems, dest)?;
        self.reg_values.insert(dest.0, storage);
        Ok(())
    }

    /// `struct.create` of a literal struct: fresh storage holding each of
    /// `elements` at its composed offset. A `!lit.ref.pack`'s elements are
    /// its references, one address each, the `!kgen.struct` of pointers
    /// upstream lowers it to.
    pub(super) fn lower_literal_struct_create(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        elements: &[Ty],
        fields: &[Reg],
    ) -> Result<(), PlironError> {
        let storage = self.collect_pack_elements(ctx, elements, fields, dest)?;
        self.reg_values.insert(dest.0, storage);
        Ok(())
    }

    /// `struct.extract`: element `index` of the literal struct `base`'s
    /// storage, read at its composed offset.
    pub(super) fn lower_struct_extract(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        base: Reg,
        index: &Const,
    ) -> Result<(), PlironError> {
        let Some(elements) = self
            .func
            .reg_types
            .get(&base.0)
            .and_then(mojito_types::types::literal_struct_elements)
        else {
            return Err(self.unsupported_reg("struct.extract of no literal struct".into(), dest));
        };
        let element = usize::try_from(self.array_index(index, dest)?)
            .ok()
            .filter(|element| *element < elements.len())
            .ok_or_else(|| self.unsupported_reg(format!("the struct element `{index:?}`"), dest))?;
        let composed = self.struct_layout_of(&elements, dest)?;
        let base_ptr = self.reg_ptr(ctx, base)?;
        let offset = composed.offsets[element];
        let address = if offset == 0 {
            base_ptr
        } else {
            self.gep_byte(ctx, base_ptr, offset, dest)
        };
        self.load_from(ctx, address, &elements[element], dest)
    }

    pub(super) fn emit_index_guard(
        &mut self,
        ctx: &mut Context,
        index: Reg,
        width: usize,
        dest: Reg,
    ) -> Result<(), PlironError> {
        let value = self.reg_value(ctx, index, ScalarTy::Int)?;
        let limit = self.int_constant(ctx, width as i64);
        self.emit_bound_guard(ctx, value, limit, dest)
    }

    /// Trap unless `0 <= index < limit` (one unsigned compare): the VM's
    /// `bounds_check`.
    pub(super) fn emit_bound_guard(
        &mut self,
        ctx: &mut Context,
        value: Value,
        limit: Value,
        dest: Reg,
    ) -> Result<(), PlironError> {
        let invalid = ICmpOp::new(ctx, ICmpPredicateAttr::UGE, value, limit);
        self.append(ctx, invalid.get_operation(), Some(dest));
        self.emit_trap_guard(
            ctx,
            invalid.get_result(ctx),
            TrapCategory::UnhandledError,
            dest,
        )
    }

    /// `array.repeat`: fresh `!pop.array` storage holding `value` at every
    /// element's stride.
    pub(super) fn lower_array_repeat(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        value: Reg,
    ) -> Result<(), PlironError> {
        let (element, size, stride) = self.array_shape(dest, dest)?;
        let storage = self.array_storage(ctx, dest)?;
        for at in 0..size {
            let address = self.offset_address(ctx, storage, stride * at);
            self.store_to(ctx, address, &element, value)?;
        }
        self.reg_values.insert(dest.0, storage);
        Ok(())
    }

    /// `array.get`: element `index` of `array`'s storage, read at its
    /// stride, as a constant element projection reads it.
    pub(super) fn lower_array_get(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        array: Reg,
        index: &Const,
    ) -> Result<(), PlironError> {
        let (element, _, stride) = self.array_shape(array, dest)?;
        let index = self.array_index(index, dest)?;
        let storage = self.reg_ptr(ctx, array)?;
        let address = self.offset_address(ctx, storage, stride * index);
        self.load_from(ctx, address, &element, dest)
    }

    /// `array.replace`: a fresh copy of `array`'s storage with `value`
    /// stored at element `index`.
    pub(super) fn lower_array_replace(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        array: Reg,
        value: Reg,
        index: &Const,
    ) -> Result<(), PlironError> {
        let (element, _, stride) = self.array_shape(array, dest)?;
        let index = self.array_index(index, dest)?;
        let storage = self.array_storage(ctx, dest)?;
        let ty = self.func.reg_types[&dest.0].clone();
        let layout = self
            .layout
            .layout_of(&ty)
            .map_err(|error| self.unsupported_reg(format!("array layout ({error})"), dest))?;
        let source = self.reg_ptr(ctx, array)?;
        self.copy_value(ctx, storage, source, &ty, layout, dest);
        let address = self.offset_address(ctx, storage, stride * index);
        self.store_to(ctx, address, &element, value)?;
        self.reg_values.insert(dest.0, storage);
        Ok(())
    }

    /// `array.gep`: the address of element `index` of the `!pop.array`
    /// `array` addresses, at the element's stride, as the pin's
    /// `pop.array.gep` neither reads nor bound-checks it.
    pub(super) fn lower_array_gep(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        array: Reg,
        index: Reg,
    ) -> Result<(), PlironError> {
        let Some(TyKind::KgenPointer {
            element: pointee, ..
        }) = self.func.reg_types.get(&array.0).map(Ty::kind)
        else {
            return Err(self.unsupported_reg("untyped array.gep operand".into(), dest));
        };
        let TyKind::PopArray { element, .. } = pointee.kind() else {
            return Err(self.unsupported_reg("array.gep over a non-array pointee".into(), dest));
        };
        let stride = self
            .layout
            .layout_of(element)
            .map_err(|error| self.unsupported_reg(format!("array element layout ({error})"), dest))?
            .size;
        let base = self.reg_value(ctx, array, ScalarTy::PTR)?;
        let index = self.reg_value(ctx, index, ScalarTy::Int)?;
        let size = self.uint_constant(ctx, stride);
        let bytes = MulOp::new_with_overflow_flag(ctx, index, size, no_overflow_flags());
        self.append(ctx, bytes.get_operation(), Some(dest));
        let i8_ty: TypeHandle = IntegerType::get(ctx, 8, Signedness::Signless).into();
        let gep = GetElementPtrOp::new(
            ctx,
            base,
            vec![GepIndex::Value(bytes.get_result(ctx))],
            i8_ty,
        );
        self.append(ctx, gep.get_operation(), Some(dest));
        self.reg_values.insert(dest.0, gep.get_result(ctx));
        Ok(())
    }

    /// `pop.stack_allocation`: entry storage for one value of the
    /// pointee, hoisted to the function's entry as a constant-size
    /// allocation may be. A `Never` pointee, the error slot of a
    /// `raises E` instance at `E = Never`, is zero-sized storage no raise
    /// writes, as `Never` lowers zero-sized.
    pub(super) fn lower_stack_allocation(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
    ) -> Result<(), PlironError> {
        let Some(TyKind::KgenPointer { element, .. }) =
            self.func.reg_types.get(&dest.0).map(Ty::kind)
        else {
            return Err(self.unsupported_reg("untyped pop.stack_allocation".into(), dest));
        };
        let element = element.clone();
        let layout = if element == TyKind::Never {
            Layout::new(0, 1)
        } else {
            self.layout.layout_of(&element).map_err(|error| {
                self.unsupported_reg(format!("stack allocation layout ({error})"), dest)
            })?
        };
        let storage = self.value_storage(ctx, &element, layout);
        self.reg_values.insert(dest.0, storage);
        Ok(())
    }

    /// `kgen.struct.gep`, `pop.variant.bitcast`, and
    /// `pop.variant.discr_gep`: the operand's address advanced to the
    /// field's offset in its struct's layout, the payload's in the
    /// variant's, or the tag's at offset 0. None reads memory.
    pub(super) fn lower_gep(
        &mut self,
        ctx: &mut Context,
        instruction: &MirInstr,
    ) -> Result<(), PlironError> {
        let (dest, pointer) = match instruction {
            MirInstr::StructGep {
                dest, container, ..
            } => (*dest, *container),
            MirInstr::VariantBitcast { dest, variant, .. }
            | MirInstr::VariantDiscrGep { dest, variant } => (*dest, *variant),
            _ => return Err(self.unsupported("a non-GEP op".into(), None)),
        };
        let Some(TyKind::KgenPointer {
            element: pointee, ..
        }) = self.func.reg_types.get(&pointer.0).map(Ty::kind)
        else {
            return Err(self.unsupported_reg("untyped GEP operand".into(), dest));
        };
        let pointee = pointee.clone();
        let offset = match (instruction, pointee.kind()) {
            (MirInstr::StructGep { index, .. }, _) => {
                let index = index.known().ok_or_else(|| {
                    self.unsupported_reg(format!("`{pointee}`'s symbolic field `{index}`"), dest)
                })?;
                let fields = self
                    .mir_declarations
                    .struct_gep_fields(&pointee)
                    .ok_or_else(|| {
                        self.unsupported_reg(format!("kgen.struct.gep over `{pointee}`"), dest)
                    })?;
                let offsets = self.struct_layout_of(&fields, dest)?.offsets;
                offsets.get(index).copied().ok_or_else(|| {
                    self.unsupported_reg(format!("`{pointee}`'s absent field {index}"), dest)
                })?
            }
            (MirInstr::VariantBitcast { .. }, TyKind::Variant(alternatives)) => {
                self.layout
                    .variant_layout(alternatives)
                    .map_err(|error| {
                        self.unsupported_reg(format!("Variant layout ({error})"), dest)
                    })?
                    .payload_offset
            }
            (MirInstr::VariantDiscrGep { .. }, TyKind::Variant(_)) => 0,
            _ => {
                return Err(self.unsupported_reg(format!("a variant GEP over `{pointee}`"), dest));
            }
        };
        let base = self.reg_value(ctx, pointer, ScalarTy::PTR)?;
        let address = if offset == 0 {
            base
        } else {
            self.gep_byte(ctx, base, offset, dest)
        };
        self.reg_values.insert(dest.0, address);
        Ok(())
    }

    /// The element type, element count, and element stride of the
    /// `!pop.array` register `array`.
    fn array_shape(&self, array: Reg, dest: Reg) -> Result<(Ty, u64, u64), PlironError> {
        let Some(TyKind::PopArray { size, element }) =
            self.func.reg_types.get(&array.0).map(Ty::kind)
        else {
            return Err(self.unsupported_reg("untyped array operand".into(), dest));
        };
        let size = size
            .known()
            .ok_or_else(|| self.unsupported_reg(format!("the array size `{size}`"), dest))?;
        let stride = self
            .layout
            .layout_of(element)
            .map_err(|error| self.unsupported_reg(format!("array element layout ({error})"), dest))?
            .size;
        Ok((element.clone(), size, stride))
    }

    /// Fresh storage for the `!pop.array` register `dest`, laid out as
    /// [`Self::lower_array_create`]'s.
    fn array_storage(&mut self, ctx: &mut Context, dest: Reg) -> Result<Value, PlironError> {
        let ty = self.func.reg_types[&dest.0].clone();
        let layout = self
            .layout
            .layout_of(&ty)
            .map_err(|error| self.unsupported_reg(format!("array layout ({error})"), dest))?;
        Ok(self.entry_alloca(ctx, layout.size.max(1), layout.align.max(1)))
    }

    /// The element a closed `array.get` or `array.replace` index names.
    fn array_index(&self, index: &Const, dest: Reg) -> Result<u64, PlironError> {
        index
            .index_attribute()
            .and_then(|index| u64::try_from(index).ok())
            .ok_or_else(|| self.unsupported_reg(format!("the array index `{index:?}`"), dest))
    }

    /// Relocate the registers `elems` into fresh pack storage laid out as
    /// `elements` (the VM's `Tuple(*args)`): `store_to` transfers owned
    /// temporaries and stores the rest as the MIR left them.
    fn collect_pack_elements(
        &mut self,
        ctx: &mut Context,
        elements: &[Ty],
        elems: &[Reg],
        dest: Reg,
    ) -> Result<Value, PlironError> {
        let composed = self.struct_layout_of(elements, dest)?;
        let storage = self.entry_alloca(
            ctx,
            composed.layout.size.max(1),
            composed.layout.align.max(1),
        );
        for ((elem, element), offset) in elems.iter().zip(elements).zip(&composed.offsets) {
            let address = if *offset == 0 {
                storage
            } else {
                self.gep_byte(ctx, storage, *offset, dest)
            };
            self.store_to(ctx, address, element, *elem)?;
        }
        Ok(storage)
    }
}
