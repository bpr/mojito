//! Slot ends and the destroys the native ABI still runs by type.
//!
//! Concrete MIR holds no drop: the elaborator writes each as the destructor
//! calls of its value's parts. A `var.consume` ends a slot whose parts drop
//! elaboration has destroyed. A staged `Error` the error ABI releases, and
//! the payload an `uninit.destroy` ends, are destroyed here by their type.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::types::TyKind;

impl<'a> FnLowering<'a> {
    /// The symbol of the lifecycle member `member` (`__deinit__`,
    /// `__copyinit__`, `__moveinit__`) the struct `name` owns, from its
    /// declaration's member table, when the program declares it.
    pub(super) fn lifecycle_symbol(&self, name: &str, member: &str) -> Option<&'a str> {
        self.struct_member_symbols(name, member)
            .next()
            .map(|(_, symbol)| symbol)
    }

    /// The entries of the member `method` (`write_to`, `__eq__`) in the
    /// struct `name`'s member table, each overload and instance with its
    /// key, that the program declares.
    pub(super) fn struct_member_symbols(
        &self,
        name: &str,
        method: &str,
    ) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.struct_decls
            .get(name)
            .copied()
            .into_iter()
            .flat_map(move |declaration| declaration.members_of(method))
            .map(|entry| (entry.member.as_str(), entry.symbol.as_str()))
            .filter(|(_, symbol)| self.declarations.contains_key(*symbol))
    }

    /// Whether the body being lowered is one the compiler synthesized (a
    /// struct's fieldwise `__deinit__`), whose lifecycle events the trace
    /// leaves out, as the VM's does.
    pub(super) fn synthesized_body(&self) -> bool {
        self.declarations
            .get(self.name)
            .is_some_and(mojito_mir::mir::MirFunctionDeclaration::is_synthesized)
    }

    /// `ConsumeVar`: end the slot, upstream's exit `mark_destroyed`, which
    /// destroys nothing, as drop elaboration has destroyed every part the
    /// value still held.
    pub(super) fn lower_consume_var(
        &mut self,
        ctx: &mut Context,
        var: u32,
    ) -> Result<(), PlironError> {
        if self.trace_lifecycle
            && !matches!(self.var_lower_ty(var)?, LowerTy::ZeroSized)
            && !self.synthesized_body()
            && let Some(ty) = self.func.var_tys.get(&var).cloned()
            && let Some((name, _)) = ty.kind().as_non_simd_struct()
        {
            let name = name.clone();
            self.emit_trace_text(ctx, mojito_native::native::rt_abi::TRACE_CONSUME, &name);
        }
        Ok(())
    }

    /// Destroy the value of type `ty` at `ptr`, which no instruction names
    /// a destructor for (a released `Error`, a field of a struct without a
    /// destructor): [`Self::emit_drop`] with the `__deinit__` the member
    /// table of `ty`'s struct records.
    pub(super) fn emit_drop_value(
        &mut self,
        ctx: &mut Context,
        ptr: Value,
        ty: &Ty,
    ) -> Result<(), PlironError> {
        self.emit_drop(ctx, ptr, ty, self.type_destructor(ty))
    }

    /// Emit the drop of the value of type `ty` at `ptr`: a call of
    /// `destructor`, a struct's compiled `__deinit__` (its own body destroys
    /// the receiver's fields), else recurse into fields in
    /// declaration order.
    pub(super) fn emit_drop(
        &mut self,
        ctx: &mut Context,
        ptr: Value,
        ty: &Ty,
        destructor: Option<&str>,
    ) -> Result<(), PlironError> {
        match ty.kind() {
            struct_ty if let Some((name, _)) = struct_ty.as_non_simd_struct() => {
                if let Some(deinit) = destructor {
                    let Some(signature) = self.signatures.get(deinit) else {
                        return Err(
                            self.unsupported(format!("drop via uncompiled `{deinit}`"), None)
                        );
                    };
                    if signature.outcome.is_some() {
                        return Err(
                            self.unsupported(format!("raising destructor `{deinit}`"), None)
                        );
                    }
                    if self.trace_lifecycle
                        && !self
                            .declarations
                            .get(deinit)
                            .is_some_and(mojito_mir::mir::MirFunctionDeclaration::is_synthesized)
                    {
                        let name = name.clone();
                        self.emit_trace_text(ctx, mojito_native::native::rt_abi::TRACE_DROP, &name);
                    }
                    let callee: Identifier = signature
                        .mangled
                        .as_str()
                        .try_into()
                        .expect("mangled names are identifier-safe");
                    let func_ty = signature.func_ty;
                    // An empty register-passable receiver has no slot, as
                    // upstream's `D::__deinit__()` takes none.
                    let receiver_by_reference = signature.ref_params.first().copied();
                    let operands = match signature.params.first() {
                        Some(LowerTy::Scalar(scalar)) => {
                            let handle = scalar.handle(ctx);
                            let load = LoadOp::new(ctx, ptr, handle);
                            self.append(ctx, load.get_operation(), None);
                            vec![load.get_result(ctx)]
                        }
                        Some(receiver)
                            if !receiver.has_slot(receiver_by_reference.unwrap_or(false)) =>
                        {
                            Vec::new()
                        }
                        _ => vec![ptr],
                    };
                    let call = CallOp::new(ctx, CallOpCallable::Direct(callee), func_ty, operands);
                    self.append(ctx, call.get_operation(), None);
                    return Ok(());
                }
                let Some(decl) = self.struct_decls.get(name.as_str()).copied() else {
                    return Ok(());
                };
                let fields = decl.fields.clone();
                let field_tys: Vec<Ty> = fields.iter().map(|(_, t)| t.clone()).collect();
                let composed = self
                    .layout
                    .struct_layout(&field_tys)
                    .map_err(|error| self.unsupported(format!("drop layout ({error})"), None))?;
                for (position, (_, field_ty)) in fields.iter().enumerate() {
                    if !self.needs_drop(field_ty) {
                        continue;
                    }
                    let offset = composed.offsets[position];
                    let address = if offset == 0 {
                        ptr
                    } else {
                        self.gep_byte_unspanned(ctx, ptr, offset)
                    };
                    self.emit_drop_value(ctx, address, field_ty)?;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Whether dropping a value of `ty` performs any work: a struct with a
    /// `__deinit__`, the built-in error (its message buffer frees on drop),
    /// or a struct a transitive field of which does.
    pub(super) fn needs_drop(&self, ty: &Ty) -> bool {
        self.type_destructor(ty).is_some()
            || ty.kind().is_error()
            || ty.kind().as_non_simd_struct().is_some_and(|(name, _)| {
                self.struct_decls
                    .get(name.as_str())
                    .is_some_and(|decl| decl.fields.iter().any(|(_, field)| self.needs_drop(field)))
            })
    }

    /// The `__deinit__` the member table of `ty`'s struct records, for a
    /// destroy no instruction names a destructor for.
    pub(super) fn type_destructor(&self, ty: &Ty) -> Option<&'a str> {
        match ty.kind() {
            struct_ty if let Some((name, _)) = struct_ty.as_non_simd_struct() => {
                self.lifecycle_symbol(name, "__deinit__")
            }
            _ => None,
        }
    }

    /// Whether `ty` is a struct that owns the lifecycle member `method`.
    pub(super) fn has_lifecycle_method(&self, ty: &Ty, method: &str) -> bool {
        ty.kind()
            .as_non_simd_struct()
            .is_some_and(|(name, _)| self.lifecycle_symbol(name, method).is_some())
    }

    /// Whether `ty` or any transitive field declares `method`.
    pub(super) fn has_nested_lifecycle(&self, ty: &Ty, method: &str) -> bool {
        if self.has_lifecycle_method(ty, method) {
            return true;
        }
        match ty.kind() {
            struct_ty if let Some((name, _)) = struct_ty.as_non_simd_struct() => {
                self.struct_decls.get(name.as_str()).is_some_and(|decl| {
                    decl.fields
                        .iter()
                        .any(|(_, field)| self.has_nested_lifecycle(field, method))
                })
            }
            TyKind::Tuple(elements) | TyKind::RuntimePack(elements) => elements
                .iter()
                .any(|element| self.has_nested_lifecycle(element, method)),
            TyKind::Variant(alternatives) => alternatives
                .iter()
                .any(|alternative| self.has_nested_lifecycle(alternative, method)),
            _ => false,
        }
    }
}
