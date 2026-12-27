//! Upstream's `POPToLLVMTypeConverter`, built on [`lower_ty`].
//!
//! A `kgen`, `pop`, or `lit` type exports to the [`Ty`] it stands for, which
//! the native ABI lays out (`docs/native-abi.md`), so every value takes the
//! representation the native ABI gives its type
//! (`docs/notes/dialect-lowering.md`, decision 4).

use std::cell::RefCell;
use std::rc::Rc;

use pliron::builtin::ops::ModuleOp;
use pliron::builtin::type_interfaces::FloatTypeInterface;
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::Context;
use pliron::location::Location;
use pliron::r#type::{TypeHandle, type_impls};
use pliron::utils::table::HMap;
use pliron_llvm::types::{PointerType, StructLayout, StructType};

use mojito_checked::declarations::Declarations;
use mojito_dialect::export::export_type_declarations;
use mojito_dialect::layout::{LayoutCx, StructFieldIndex, TyLayoutCx};
use mojito_dialect::lit::type_decl_info::TypeDeclInfo;
use mojito_dialect::types::{ExportContext, export_type};
use mojito_native::native::target::NativeTarget;
use mojito_types::types::Ty;

use crate::PlironError;
use crate::lower::{LowerTy, lower_ty};

/// The type converter of one module: its struct and trait declarations,
/// which the layout of a struct type and what it says of an operand's type
/// read, and the target that lays it out.
///
/// Each type exports and lowers once, as MLIR's `TypeConverter` caches its
/// conversions: a type handle is unique to its type in one context.
pub struct TypeConverter {
    declarations: Declarations,
    info: TypeDeclInfo,
    params: ExportContext,
    structs: StructFieldIndex,
    target: NativeTarget,
    lowered: RefCell<HMap<TypeHandle, LowerTy>>,
    /// The same, by the [`Ty`] a field or a lane has.
    lowered_types: RefCell<HMap<Ty, LowerTy>>,
    /// The fields of each struct type, `None` for a type no struct declares.
    fields: RefCell<HMap<Ty, Option<Rc<StructFields>>>>,
}

impl TypeConverter {
    /// The converter of `module`, whose struct and trait declarations it
    /// exports ([`export_type_declarations`]), for `target`.
    pub fn from_module(
        ctx: &Context,
        module: ModuleOp,
        target: &NativeTarget,
    ) -> pliron::result::Result<Self> {
        let params = ExportContext::default();
        let declarations = export_type_declarations(ctx, &params, module)?;
        Ok(Self {
            declarations,
            info: TypeDeclInfo::of(ctx, module)?,
            params,
            structs: StructFieldIndex::of(ctx, module)?,
            target: target.clone(),
            lowered: RefCell::default(),
            lowered_types: RefCell::default(),
            fields: RefCell::default(),
        })
    }

    /// The module's struct and trait declarations.
    pub const fn declarations(&self) -> &Declarations {
        &self.declarations
    }

    /// What the module's struct and trait declarations say of a type.
    pub const fn type_decl_info(&self) -> &TypeDeclInfo {
        &self.info
    }

    /// Where the module's types and constants export, each once.
    pub const fn params(&self) -> &ExportContext {
        &self.params
    }

    /// The target the module's values are laid out for.
    pub const fn target(&self) -> &NativeTarget {
        &self.target
    }

    /// The layout context of the module's struct types on its target.
    pub const fn layout<'a>(&'a self, ctx: &'a Context) -> TyLayoutCx<'a> {
        LayoutCx {
            target: &self.target,
            structs: &self.structs,
        }
        .over_ty(ctx)
    }

    /// The [`Ty`] the dialect type `ty` stands for.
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
        if let Some(lowered) = self.lowered.borrow().get(&ty) {
            return Ok(lowered.clone());
        }
        let lowered = self
            .lower_ty(ctx, function, &self.ty(ctx, ty)?)
            .map_err(|error| super::carried(Location::Unknown, error))?;
        self.lowered.borrow_mut().insert(ty, lowered.clone());
        Ok(lowered)
    }

    /// How the native ABI represents a value of the [`Ty`] `ty` in the
    /// function `function` ([`lower_ty`]).
    pub fn lower_ty(&self, ctx: &Context, function: &str, ty: &Ty) -> Result<LowerTy, PlironError> {
        if let Some(lowered) = self.lowered_types.borrow().get(ty) {
            return Ok(lowered.clone());
        }
        let lowered = lower_ty(function, ty, self.layout(ctx), &self.declarations, None)?;
        self.lowered_types
            .borrow_mut()
            .insert(ty.clone(), lowered.clone());
        Ok(lowered)
    }

    /// The fields of the struct the [`Ty`] `ty` is an instance of.
    pub fn struct_fields(&self, ty: &Ty) -> Option<Rc<StructFields>> {
        if let Some(fields) = self.fields.borrow().get(ty) {
            return fields.clone();
        }
        let fields = self
            .declarations
            .struct_instance(ty)
            .map(|(declaration, _)| {
                let (names, tys) = declaration.fields.iter().cloned().unzip();
                Rc::new(StructFields {
                    names,
                    tys,
                    held: self
                        .declarations
                        .register_field(&declaration.name)
                        .is_some(),
                })
            });
        self.fields.borrow_mut().insert(ty.clone(), fields.clone());
        fields
    }

    /// The LLVM type of a value of the dialect type `ty` in the function
    /// `function`: a scalar's own, a pointer to an aggregate's storage,
    /// which holds an aggregate value, and the empty struct
    /// for a zero-sized type, which upstream's signature conversion drops
    /// ([`is_empty`]). An LLVM type is its own, as MLIR's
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

/// The fields of a declared struct, which upstream's `!kgen.struct` type
/// holds itself.
pub struct StructFields {
    pub names: Vec<String>,
    pub tys: Vec<Ty>,
    /// Whether a value of the struct is its one field
    /// ([`Declarations::register_field`]).
    pub held: bool,
}

/// Whether `ty` is the empty struct a zero-sized value converts to:
/// upstream's `isEmptyType`, which `dropEmptyStructArguments` drops from a
/// signature.
pub fn is_empty(ctx: &Context, ty: TypeHandle) -> bool {
    ty == empty_struct(ctx)
}

/// Whether `ty` is an LLVM type, which converts to itself: an `llvm`
/// dialect type, a float, or a signless integer, MLIR's
/// `isCompatibleType`.
pub fn is_llvm_type(ctx: &Context, ty: TypeHandle) -> bool {
    let ty = ty.deref(ctx);
    ty.get_type_id().dialect.as_ref() == "llvm"
        || type_impls::<dyn FloatTypeInterface>(&*ty)
        || ty
            .downcast_ref::<IntegerType>()
            .is_some_and(|integer| integer.signedness() == Signedness::Signless)
}

/// `!llvm.struct<()>`.
fn empty_struct(ctx: &Context) -> TypeHandle {
    StructType::get_unnamed(ctx, (Vec::new(), StructLayout::Unpacked)).into()
}
