//! Upstream's `POPToLLVMTypeConverter`, built on the MIR lowering's
//! [`lower_ty`].
//!
//! A `kgen`, `pop`, or `lit` type exports to the MIR type it stands for,
//! which the native ABI lays out (`docs/native-abi.md`), so both lowerings
//! give every value the same representation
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

use mojito_dialect::export::export_declarations;
use mojito_dialect::types::export_type;
use mojito_mir::mir::MirDeclarations;
use mojito_native::native::layout::{LayoutCx, StructFieldIndex};
use mojito_native::native::target::NativeTarget;
use mojito_types::param_expr::ParamContext;
use mojito_types::types::Ty;

use crate::PlironError;
use crate::lower::{LowerTy, lower_ty};

/// The type converter of one module: its declarations, which the layout
/// of a struct type reads, and the target that lays it out.
///
/// Each type exports and lowers once, as MLIR's `TypeConverter` caches its
/// conversions: a type handle is unique to its type in one context.
pub struct TypeConverter {
    declarations: MirDeclarations,
    params: ParamContext,
    structs: StructFieldIndex,
    target: NativeTarget,
    exported: RefCell<HMap<TypeHandle, Ty>>,
    lowered: RefCell<HMap<TypeHandle, LowerTy>>,
    /// The same, by the MIR type a field or a lane has.
    lowered_mir: RefCell<HMap<Ty, LowerTy>>,
    /// The fields of each struct type, `None` for a type no struct declares.
    fields: RefCell<HMap<Ty, Option<Rc<StructFields>>>>,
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
            exported: RefCell::default(),
            lowered: RefCell::default(),
            lowered_mir: RefCell::default(),
            fields: RefCell::default(),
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
        if let Some(exported) = self.exported.borrow().get(&ty) {
            return Ok(exported.clone());
        }
        let exported = export_type(ctx, &self.params, ty)?;
        self.exported.borrow_mut().insert(ty, exported.clone());
        Ok(exported)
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
            .lower_mir(function, &self.ty(ctx, ty)?)
            .map_err(|error| super::carried(Location::Unknown, error))?;
        self.lowered.borrow_mut().insert(ty, lowered.clone());
        Ok(lowered)
    }

    /// How the native ABI represents a value of the MIR type `ty` in the
    /// function `function` ([`lower_ty`]).
    pub fn lower_mir(&self, function: &str, ty: &Ty) -> Result<LowerTy, PlironError> {
        if let Some(lowered) = self.lowered_mir.borrow().get(ty) {
            return Ok(lowered.clone());
        }
        let lowered = lower_ty(function, ty, &self.layout(), &self.declarations, None)?;
        self.lowered_mir
            .borrow_mut()
            .insert(ty.clone(), lowered.clone());
        Ok(lowered)
    }

    /// The fields of the struct the MIR type `ty` is an instance of.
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
    /// `function`: a scalar's own, a pointer to an aggregate's storage, as
    /// the MIR lowering holds an aggregate register, and the empty struct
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
    /// ([`MirDeclarations::register_field`]).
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
