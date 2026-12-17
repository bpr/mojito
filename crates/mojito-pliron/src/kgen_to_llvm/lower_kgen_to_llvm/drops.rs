//! The drop glue `lower-kgen-to-llvm` runs by type, as the MIR lowering's
//! `emit_drop_value` does: concrete bodies hold no drop, since the
//! elaborator writes each as its value's destructor calls, so only an
//! `MjError` the native error ABI releases on a raise edge
//! ([`super::calls`]) is destroyed here.
//!
//! A struct with a compiled `__deinit__`, the member its declaration's
//! table records and the module defines, is destroyed by an `llvm.call`
//! of it; any other struct by destroying each field that needs it, in
//! declaration order.

use pliron::builtin::op_interfaces::{CallOpCallable, OneResultInterface};
use pliron::context::Context;
use pliron::identifier::Identifier;
use pliron::irbuild::dialect_conversion::DialectConversionRewriter;
use pliron::location::Location;
use pliron::op::Op;
use pliron::result::Result;
use pliron::value::Value;
use pliron_llvm::ops::{CallOp, LoadOp};

use mojito_types::types::Ty;

use super::{FunctionAbi, KgenToLlvm, refusal};
use crate::kgen_to_llvm::llvm_lowering_utils::{byte_offset, insert};
use crate::lower::{FnSignature, LowerTy};

impl KgenToLlvm<'_> {
    /// Destroy the value of type `ty` at `ptr` in the function
    /// `function`: a call of its struct's compiled `__deinit__`, whose
    /// body destroys the receiver's fields, else each field that needs it.
    pub(super) fn drop_value(
        &self,
        ctx: &mut Context,
        rewriter: &mut DialectConversionRewriter,
        loc: &Location,
        function: &str,
        ptr: Value,
        ty: &Ty,
    ) -> Result<()> {
        let Some((name, _)) = ty.kind().as_non_simd_struct() else {
            return Ok(());
        };
        if let Some(destructor) = self.destructor(ty) {
            return call_destructor(ctx, rewriter, loc, function, destructor, ptr);
        }
        let declarations = self.converter.declarations();
        let Some(declaration) = declarations.structure(name.as_str()) else {
            return Ok(());
        };
        let fields: Vec<Ty> = declaration
            .fields
            .iter()
            .map(|(_, ty)| ty.clone())
            .collect();
        let composed = self
            .converter
            .layout()
            .struct_layout(&fields)
            .map_err(|error| {
                refusal(
                    loc,
                    function,
                    format!("the drop of a `{ty}` in `{function}` ({error})"),
                )
            })?;
        for (field, offset) in fields.iter().zip(composed.offsets) {
            if self.needs_drop(field) {
                let address = byte_offset(ctx, rewriter, loc, ptr, offset);
                self.drop_value(ctx, rewriter, loc, function, address, field)?;
            }
        }
        Ok(())
    }

    /// The ABI of the compiled `__deinit__` the member table of `ty`'s
    /// struct records, the first the module defines.
    fn destructor(&self, ty: &Ty) -> Option<&FunctionAbi> {
        let (name, _) = ty.kind().as_non_simd_struct()?;
        self.converter
            .declarations()
            .structure(name.as_str())?
            .members_of("__deinit__")
            .find_map(|member| self.abis.get(&member.symbol))
    }

    /// Whether dropping a value of `ty` does any work: a struct with a
    /// compiled `__deinit__`, the built-in error, whose message buffer
    /// frees on drop, or a struct one of whose fields does.
    fn needs_drop(&self, ty: &Ty) -> bool {
        self.destructor(ty).is_some()
            || ty.kind().is_error()
            || ty.kind().as_non_simd_struct().is_some_and(|(name, _)| {
                self.converter
                    .declarations()
                    .structure(name.as_str())
                    .is_some_and(|declaration| {
                        declaration
                            .fields
                            .iter()
                            .any(|(_, field)| self.needs_drop(field))
                    })
            })
    }
}

/// The operands passing the value at `ptr` as the first parameter of
/// `signature` takes it: a scalar loaded, an empty register-passable one
/// not at all, as upstream's `D::__deinit__()` takes none, and any other by
/// its address.
pub(super) fn passed_from(
    ctx: &mut Context,
    rewriter: &mut DialectConversionRewriter,
    loc: &Location,
    signature: &FnSignature,
    ptr: Value,
) -> Vec<Value> {
    let by_reference = signature.ref_params.first().copied().unwrap_or(false);
    match signature.params.first() {
        Some(LowerTy::Scalar(scalar)) if !by_reference => {
            let handle = scalar.handle(ctx);
            let load = LoadOp::new(ctx, ptr, handle);
            insert(ctx, rewriter, load.get_operation(), loc);
            vec![load.get_result(ctx)]
        }
        Some(param) if !param.has_slot(by_reference) => Vec::new(),
        _ => vec![ptr],
    }
}

/// The `llvm.call` of `destructor` on the value at `ptr`, its receiver
/// passed as its signature takes it ([`passed_from`]).
fn call_destructor(
    ctx: &mut Context,
    rewriter: &mut DialectConversionRewriter,
    loc: &Location,
    function: &str,
    destructor: &FunctionAbi,
    ptr: Value,
) -> Result<()> {
    let signature = &destructor.signature;
    if signature.outcome.is_some() {
        return Err(refusal(
            loc,
            function,
            format!("the raising destructor `{}`", destructor.symbol),
        ));
    }
    let operands = passed_from(ctx, rewriter, loc, signature, ptr);
    let callee = Identifier::try_from(signature.mangled.as_str())?;
    let call = CallOp::new(
        ctx,
        CallOpCallable::Direct(callee),
        signature.func_ty,
        operands,
    );
    insert(ctx, rewriter, call.get_operation(), loc);
    Ok(())
}
