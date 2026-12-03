//! Index-intrinsic lowering: an element read of compiler-private pack
//! storage.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::types::TyKind;

impl FnLowering<'_> {
    /// An intrinsic storage subscript: a constant index into heterogeneous
    /// (`TupleStorage`) or homogeneous (`VariadicStorage`) pack storage — the
    /// VM's `index_value` clone at a statically composed offset; a runtime
    /// index reads homogeneous storage at a strided offset.
    pub(super) fn lower_index_intrinsic(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        base: Reg,
        index: Reg,
        intrinsic: mojito_mir::mir::MirIntrinsicSubscript,
    ) -> Result<(), PlironError> {
        use mojito_mir::mir::MirIntrinsicSubscript as Sub;
        if !matches!(intrinsic, Sub::TupleStorage | Sub::VariadicStorage) {
            return Err(self.unsupported_reg("intrinsic subscript".into(), dest));
        }
        let elements = match self.func.reg_types.get(&base.0).map(Ty::kind) {
            Some(TyKind::Tuple(elements) | TyKind::RuntimePack(elements)) => elements.clone(),
            Some(TyKind::LitRefPack {
                elements,
                origin,
                mutability,
            }) => super::places::ref_pack_pointers(elements, origin, mutability.clone()),
            other => {
                return Err(self.unsupported_reg(
                    format!(
                        "intrinsic subscript on `{}`",
                        other
                            .map(std::string::ToString::to_string)
                            .unwrap_or_default()
                    ),
                    dest,
                ));
            }
        };
        let Some(element) = self.constant_pack_index(index, elements.len()) else {
            return self.lower_runtime_pack_index(ctx, dest, base, index, &elements);
        };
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

    /// The element a constant pack index selects, when it is in `0..len`.
    pub(super) fn constant_pack_index(&self, index: Reg, len: usize) -> Option<usize> {
        let value = match self.register_literal(index) {
            Some(ExactNum::Int(literal)) => literal.to_i64(),
            _ => self.int_consts.get(&index.0).copied(),
        }?;
        usize::try_from(value).ok().filter(|value| *value < len)
    }

    /// A runtime (or out-of-range literal) index into homogeneous pack
    /// storage: the VM's `bounds_check` as a trap on an index outside
    /// `0..len` (one unsigned compare), then the element at
    /// `index * stride`. A read the instance never executes must not
    /// reject it, so an empty pack's read compiles to the trap alone.
    pub(super) fn lower_runtime_pack_index(
        &mut self,
        ctx: &mut Context,
        dest: Reg,
        base: Reg,
        index: Reg,
        elements: &[Ty],
    ) -> Result<(), PlironError> {
        self.emit_index_guard(ctx, index, elements.len(), dest)?;
        let Some(element) = elements.first() else {
            return self.define_zeroed(ctx, dest);
        };
        let stride = self.homogeneous_pack_stride(elements, "runtime pack index", dest)?;
        let base_ptr = self.reg_ptr(ctx, base)?;
        let position = self.reg_value(ctx, index, ScalarTy::Int)?;
        let address = self.strided_element_address(ctx, base_ptr, position, stride, dest);
        self.load_from(ctx, address, element, dest)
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
}
