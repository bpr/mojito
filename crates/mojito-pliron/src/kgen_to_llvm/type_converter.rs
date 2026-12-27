//! Upstream's `POPToLLVMTypeConverter`, built on [`lower_ty`].
//!
//! Every value of a `kgen`, `pop`, or `lit` type takes the representation the
//! native ABI (`docs/native-abi.md`) gives its type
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

use mojito_dialect::layout::{LayoutCx, StructFieldIndex};
use mojito_dialect::lit::type_decl_info::TypeDeclInfo;
use mojito_dialect::types::dyn_cast;
use mojito_native::native::target::NativeTarget;

use crate::PlironError;
use crate::lower::{LowerTy, lower_ty};

/// The type converter of one module: its struct and trait declarations,
/// which the layout of a struct type and what it says of an operand's type
/// read, and the target that lays it out.
///
/// The converter reads the module's declaration ops, so they stay in the
/// module until the last pass sharing it has run
/// ([`EraseTypeSymbolsPass`](super::erase_type_symbols::EraseTypeSymbolsPass)).
///
/// Each type lowers once, as MLIR's `TypeConverter` caches its conversions: a
/// type handle is unique to its type in one context.
pub struct TypeConverter {
    info: TypeDeclInfo,
    structs: StructFieldIndex,
    target: NativeTarget,
    lowered: RefCell<HMap<TypeHandle, LowerTy>>,
    /// The fields of each struct type, `None` for a type no struct declares.
    fields: RefCell<HMap<TypeHandle, Option<Rc<StructFields>>>>,
}

impl TypeConverter {
    /// The converter of `module`, by its struct and trait declarations, for
    /// `target`.
    pub fn from_module(
        ctx: &Context,
        module: ModuleOp,
        target: &NativeTarget,
    ) -> pliron::result::Result<Self> {
        Ok(Self {
            info: TypeDeclInfo::of(ctx, module)?,
            structs: StructFieldIndex::of(ctx, module)?,
            target: target.clone(),
            lowered: RefCell::default(),
            fields: RefCell::default(),
        })
    }

    /// What the module's struct and trait declarations say of a type.
    pub const fn type_decl_info(&self) -> &TypeDeclInfo {
        &self.info
    }

    /// The target the module's values are laid out for.
    pub const fn target(&self) -> &NativeTarget {
        &self.target
    }

    /// The layout context of the module's struct types on its target.
    pub const fn layout(&self) -> LayoutCx<'_> {
        LayoutCx {
            target: &self.target,
            structs: &self.structs,
        }
    }

    /// How the native ABI represents a value of the dialect type `ty` in
    /// the function `function`.
    pub fn lower(
        &self,
        ctx: &Context,
        function: &str,
        ty: TypeHandle,
    ) -> pliron::result::Result<LowerTy> {
        self.lower_ty(ctx, function, ty)
            .map_err(|error| super::carried(Location::Unknown, error))
    }

    /// [`Self::lower`], for a caller that places the refusal itself.
    pub fn lower_ty(
        &self,
        ctx: &Context,
        function: &str,
        ty: TypeHandle,
    ) -> Result<LowerTy, PlironError> {
        if let Some(lowered) = self.lowered.borrow().get(&ty) {
            return Ok(lowered.clone());
        }
        let lowered = lower_ty(ctx, function, ty, self.layout(), &self.info)?;
        self.lowered.borrow_mut().insert(ty, lowered.clone());
        Ok(lowered)
    }

    /// The fields of the struct the type `ty` is an instance of.
    pub fn struct_fields(&self, ctx: &Context, ty: TypeHandle) -> Option<Rc<StructFields>> {
        if let Some(fields) = self.fields.borrow().get(&ty) {
            return fields.clone();
        }
        let fields = self.info.struct_instance(ctx, ty).map(|(declaration, _)| {
            let (names, tys): (Vec<_>, Vec<_>) = declaration.fields(ctx).into_iter().unzip();
            let held = declaration.is_register_passable(ctx) && tys.len() == 1;
            Rc::new(StructFields { names, tys, held })
        });
        self.fields.borrow_mut().insert(ty, fields.clone());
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
    pub tys: Vec<TypeHandle>,
    /// Whether a value of the struct is its one field, as upstream's
    /// `LowerKGENToLLVM` lowers a register-passable struct of one.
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
    let held = ty.deref(ctx);
    held.get_type_id().dialect.as_ref() == "llvm"
        || type_impls::<dyn FloatTypeInterface>(&*held)
        || dyn_cast::<IntegerType>(ctx, ty)
            .is_some_and(|integer| integer.signedness() == Signedness::Signless)
}

/// `!llvm.struct<()>`.
fn empty_struct(ctx: &Context) -> TypeHandle {
    StructType::get_unnamed(ctx, (Vec::new(), StructLayout::Unpacked)).into()
}
