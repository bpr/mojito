//! Constructor and `String` constructor/builtin lowering, plus `pop.load`
//! and `pop.store`.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::types::TyKind;

impl FnLowering<'_> {
    /// A `struct.create`: fresh storage of `dest`'s struct type with each
    /// field operand stored at its offset.
    pub(super) fn lower_struct_create(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        fields: &[Reg],
    ) -> Result<(), PlironError> {
        let Some(struct_ty) = self.func.reg_types.get(&dest.0).cloned() else {
            return Err(self.unsupported_reg("untyped struct creation".into(), dest));
        };
        if let Some(elements) = mojito_types::types::literal_struct_elements(&struct_ty) {
            return self.lower_literal_struct_create(ctx, dest, &elements, fields);
        }
        let TyKind::Struct(name, _) = struct_ty.kind() else {
            return Err(self.unsupported_reg(format!("struct creation of `{struct_ty}`"), dest));
        };
        let Some((decl, _)) = self.mir_declarations.struct_instance(&struct_ty) else {
            return Err(self.unsupported_reg(format!("struct creation of `{name}`"), dest));
        };
        let field_tys: Vec<Ty> = decl.fields.iter().map(|(_, t)| t.clone()).collect();
        let held = self.mir_declarations.register_field(&decl.name).is_some();
        match lower_ty(
            self.name,
            &struct_ty,
            &self.layout,
            self.mir_declarations,
            self.reg_span(dest),
        )? {
            // A held struct is its one field, so creating it is the identity,
            // as upstream's `LowerKGENToLLVM` lowers `kgen.struct.create`
            // of a one-element register-passable struct.
            LowerTy::Scalar(scalar) if held => {
                let value = self.reg_value(ctx, fields[0], scalar)?;
                self.reg_values.insert(dest.0, value);
                Ok(())
            }
            // A struct of no storage (a held one's erased field, or a
            // numeric literal's no fields) is the erased register, as
            // upstream's `kgen.struct.create` of no fields is no storage.
            LowerTy::ZeroSized => {
                self.erased.insert(dest.0);
                Ok(())
            }
            LowerTy::Aggregate { layout, .. } => {
                self.store_fields(ctx, dest, layout, &field_tys, fields)
            }
            LowerTy::Scalar(_) => {
                Err(self.unsupported_reg(format!("struct creation of `{name}`"), dest))
            }
        }
    }

    /// Fresh `layout` storage for `dest`, each of `values` stored at the
    /// offset of its field of type `field_tys`.
    fn store_fields(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        layout: Layout,
        field_tys: &[Ty],
        values: &[Reg],
    ) -> Result<(), PlironError> {
        let composed = self.struct_layout_of(field_tys, dest)?;
        let storage = self.entry_alloca(ctx, layout.size, layout.align);
        for ((value, field_ty), offset) in values.iter().zip(field_tys).zip(&composed.offsets) {
            let address = if *offset == 0 {
                storage
            } else {
                self.gep_byte(ctx, storage, *offset, dest)
            };
            self.store_to(ctx, address, field_ty, *value)?;
        }
        self.reg_values.insert(dest.0, storage);
        Ok(())
    }

    /// The `Error(x)` builtin. Before Stage 4's tagged outcomes the only
    /// consumer is a `raise`, which reads the message bytes and exits — so an
    /// error value lowers as its message string pair.
    /// The lowered function-return value kind: the reference pointer for a
    /// reference-returning function, else the checked return type's lowering.
    pub(super) fn return_value_lower(&self) -> Result<Option<LowerTy>, PlironError> {
        if self.signature.returns_reference() {
            return Ok(Some(LowerTy::Scalar(ScalarTy::PTR)));
        }
        match Some(self.signature.ret_ty()) {
            Some(ty) if ty != TyKind::None && ty != TyKind::Never => Ok(Some(lower_ty(
                self.name,
                &ty,
                &self.layout,
                self.mir_declarations,
                None,
            )?)),
            _ => Ok(None),
        }
    }

    /// `pop.load`: read the value behind an address. The read itself is a
    /// plain structural snapshot, as a move is; an explicit following
    /// `value.copy` owns user-visible copy construction.
    pub(super) fn lower_pop_load(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        reference: Reg,
    ) -> Result<(), PlironError> {
        let pointer = self.reg_value(ctx, reference, ScalarTy::PTR)?;
        let Some(ty) = self.func.reg_types.get(&dest.0).cloned() else {
            return Err(self.unsupported_reg("untyped pop.load".into(), dest));
        };
        self.load_moved_from(ctx, pointer, &ty, dest)
    }

    /// `pop.store`: write a value through an address into its storage. A
    /// store through an error address is a raise's, which stages the error
    /// ([`Self::stage_error`]).
    pub(super) fn lower_pop_store(
        &mut self,
        ctx: &mut Context,
        reference: Reg,
        value: Reg,
    ) -> Result<(), PlironError> {
        let pointer = self.reg_value(ctx, reference, ScalarTy::PTR)?;
        let Some(ty) = self.func.reg_types.get(&value.0).cloned() else {
            return Err(self.unsupported_reg("untyped pop.store".into(), value));
        };
        self.store_to(ctx, pointer, &ty, value)
    }
}
