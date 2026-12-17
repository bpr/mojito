//! Upstream's `POPToLLVMTypeConverter`, built on the MIR lowering's
//! [`lower_ty`].
//!
//! A `kgen`, `pop`, or `lit` type exports to the MIR type it stands for,
//! which the native ABI lays out (`docs/native-abi.md`), so both lowerings
//! give every value the same representation
//! (`docs/notes/dialect-lowering.md`, decision 4).

use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::location::Location;
use pliron::r#type::TypeHandle;
use pliron_llvm::types::{PointerType, StructLayout, StructType};

use mojito_dialect::export::export_declarations;
use mojito_dialect::types::export_type;
use mojito_mir::mir::MirDeclarations;
use mojito_native::native::layout::{LayoutCx, StructFieldIndex};
use mojito_native::native::target::NativeTarget;
use mojito_types::param_expr::ParamContext;
use mojito_types::types::Ty;

use crate::lower::{LowerTy, lower_ty};

/// The type converter of one module: its declarations, which the layout
/// of a struct type reads, and the target that lays it out.
pub struct TypeConverter {
    declarations: MirDeclarations,
    params: ParamContext,
    structs: StructFieldIndex,
    target: NativeTarget,
}

impl TypeConverter {
    /// The converter of `module`, whose declarations it exports
    /// ([`export_declarations`]), for `target`. A concrete module imports
    /// no package.
    pub fn from_module(
        ctx: &Context,
        module: ModuleOp,
        target: &NativeTarget,
    ) -> pliron::result::Result<Self> {
        let params = ParamContext::detached();
        let declarations = export_declarations(ctx, &params, module, &|_| None)?;
        let structs = mojito_mir::mir::struct_field_index(&declarations);
        Ok(Self {
            declarations,
            params,
            structs,
            target: target.clone(),
        })
    }

    /// The module's declarations.
    pub const fn declarations(&self) -> &MirDeclarations {
        &self.declarations
    }

    /// The parameter context the module's types and constants export
    /// under.
    pub const fn params(&self) -> &ParamContext {
        &self.params
    }

    /// The layout context of the module's struct types on its target.
    pub const fn layout(&self) -> LayoutCx<'_> {
        LayoutCx {
            target: &self.target,
            structs: &self.structs,
        }
    }

    /// The MIR type the dialect type `ty` stands for.
    pub fn ty(&self, ctx: &Context, ty: TypeHandle) -> pliron::result::Result<Ty> {
        export_type(ctx, &self.params, ty)
    }

    /// How the native ABI represents a value of the dialect type `ty` in
    /// the function `function`.
    pub fn lower(
        &self,
        ctx: &Context,
        function: &str,
        ty: TypeHandle,
    ) -> pliron::result::Result<LowerTy> {
        let exported = self.ty(ctx, ty)?;
        lower_ty(
            function,
            &exported,
            &self.layout(),
            &self.declarations,
            None,
        )
        .map_err(|error| super::carried(Location::Unknown, error))
    }

    /// The LLVM type of a value of the dialect type `ty` in the function
    /// `function`: a scalar's own, a pointer to an aggregate's storage, as
    /// the MIR lowering holds an aggregate register, and the empty struct
    /// for a zero-sized type, which upstream's signature conversion drops
    /// ([`is_empty`]). An `llvm` type is its own, as MLIR's
    /// `LLVMTypeConverter` keeps an LLVM-compatible type.
    pub fn convert(
        &self,
        ctx: &Context,
        function: &str,
        ty: TypeHandle,
    ) -> pliron::result::Result<TypeHandle> {
        if is_llvm_type(ctx, ty) {
            return Ok(ty);
        }
        Ok(match self.lower(ctx, function, ty)? {
            LowerTy::Scalar(scalar) => scalar.handle(ctx),
            LowerTy::Aggregate { .. } => PointerType::get(ctx, 0).into(),
            LowerTy::ZeroSized => empty_struct(ctx),
        })
    }
}

/// Whether `ty` is the empty struct a zero-sized value converts to:
/// upstream's `isEmptyType`, which `dropEmptyStructArguments` drops from a
/// signature.
pub fn is_empty(ctx: &Context, ty: TypeHandle) -> bool {
    ty == empty_struct(ctx)
}

/// Whether `ty` is an `llvm` dialect type, which converts to itself.
pub fn is_llvm_type(ctx: &Context, ty: TypeHandle) -> bool {
    ty.deref(ctx).get_type_id().dialect.to_string() == "llvm"
}

/// `!llvm.struct<()>`.
fn empty_struct(ctx: &Context) -> TypeHandle {
    StructType::get_unnamed(ctx, (Vec::new(), StructLayout::Unpacked)).into()
}
