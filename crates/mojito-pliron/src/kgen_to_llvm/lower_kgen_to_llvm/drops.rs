//! The drop glue `lower-kgen-to-llvm` runs by type: concrete bodies hold
//! no drop, since the elaborator writes each as its value's destructor
//! calls, so only an `MjError` the native error ABI releases on a raise
//! edge ([`super::calls`]) is destroyed here.
//!
//! A struct with a compiled `__deinit__`, the member its declaration's
//! table records and the module defines, is destroyed by an `llvm.call`
//! of it; any other struct by destroying each field that needs it, in
//! declaration order.

use std::rc::Rc;

use pliron::builtin::op_interfaces::{CallOpCallable, OneResultInterface};
use pliron::context::Context;
use pliron::identifier::Identifier;
use pliron::irbuild::dialect_conversion::DialectConversionRewriter;
use pliron::location::Location;
use pliron::op::Op;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::value::Value;
use pliron_llvm::ops::{CallOp, LoadOp};

use mojito_ast::lang_items::LangItem;
use mojito_dialect::display::source;
use mojito_dialect::kgen::param::domain::{declared_struct, is_struct};

use super::{FunctionAbi, KgenToLlvm, refusal};
use crate::kgen_to_llvm::llvm_lowering_utils::{byte_offset, insert};
use crate::kgen_to_llvm::type_converter::StructFields;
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
        ty: TypeHandle,
    ) -> Result<()> {
        if let Some(destructor) = self.destructor(ctx, ty) {
            return call_destructor(ctx, rewriter, loc, function, destructor, ptr);
        }
        let Some(declared) = self.declared_fields(ctx, ty) else {
            return Ok(());
        };
        let composed = self
            .converter
            .layout()
            .struct_layout(ctx, &declared.tys)
            .map_err(|error| {
                refusal(
                    loc,
                    function,
                    format!(
                        "the drop of a `{}` in `{function}` ({error})",
                        source(ctx, ty)
                    ),
                )
            })?;
        for (field, offset) in declared.tys.iter().zip(composed.offsets) {
            if self.needs_drop(ctx, *field) {
                let address = byte_offset(ctx, rewriter, loc, ptr, offset);
                self.drop_value(ctx, rewriter, loc, function, address, *field)?;
            }
        }
        Ok(())
    }

    /// The ABI of the compiled `__deinit__` the member table of `ty`'s
    /// struct records, the first the module defines.
    fn destructor(&self, ctx: &Context, ty: TypeHandle) -> Option<&FunctionAbi> {
        let name = declared_struct(ctx, ty)?.symbol.clone();
        let info = self.converter.type_decl_info();
        let members = info.module().lookup_struct(&name)?.members(ctx);
        members
            .iter()
            .filter(|(member, _)| member.split('$').next() == Some("__deinit__"))
            .find_map(|(_, symbol)| self.abis.get(symbol))
    }

    /// Whether dropping a value of `ty` does any work: a struct with a
    /// compiled `__deinit__`, the built-in error, whose message buffer
    /// frees on drop, or a struct one of whose fields does.
    fn needs_drop(&self, ctx: &Context, ty: TypeHandle) -> bool {
        self.destructor(ctx, ty).is_some()
            || is_struct(ctx, ty, LangItem::Error)
            || self.declared_fields(ctx, ty).is_some_and(|declared| {
                declared
                    .tys
                    .iter()
                    .any(|field| self.needs_drop(ctx, *field))
            })
    }

    /// The fields of the declared struct `ty` applies, any but a `SIMD`'s.
    fn declared_fields(&self, ctx: &Context, ty: TypeHandle) -> Option<Rc<StructFields>> {
        declared_struct(ctx, ty)?;
        self.converter.struct_fields(ctx, ty)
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
