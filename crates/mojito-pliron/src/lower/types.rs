//! Lowered type classification: [`ScalarTy`]/[`LowerTy`] helpers,
//! `lower_ty`, and address spaces.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;
use mojito_dialect::display::known_space;
use mojito_dialect::kgen::param::domain::{declared_struct, known, literal_slot, storage};
use mojito_dialect::kgen::types::{
    DTypeType, FuncType as KgenFuncType, GeneratorType, NeverType, NoneType, SimdType, StringType,
    StructType as KgenStructType, VariantType,
};
use mojito_dialect::lit::types::{self as lit, RefPackType};
use mojito_dialect::mojito::{IndexType, RuntimePackType};
use mojito_dialect::named_types::ScalarKind;
use mojito_dialect::pop::memory::address_space;
use mojito_dialect::pop::types::ArrayType as PopArrayType;
use pliron::printable::Printable;

impl ScalarTy {
    /// A pointer in the generic address space: every runtime-owned address
    /// (allocas, runtime buffers, the C ABI table's `ptr`).
    pub(super) const PTR: Self = Self::Ptr(0);

    /// The scalar lowering of a width-1 SIMD dtype.
    pub(crate) const fn of_dtype(dtype: Dtype) -> Self {
        match dtype {
            Dtype::Int => Self::Int,
            Dtype::UInt => Self::UInt,
            Dtype::Float64 => Self::Float64,
            Dtype::Bool => Self::Bool,
            sized => Self::Sized(sized),
        }
    }

    /// An integer scalar's `(bits, signed)` lane shape — `Int`/`UInt` are
    /// 64-bit signed/unsigned, sized integers use the VM's lane table — or
    /// `None` for floats, `Bool`, and `Ptr`.
    pub(crate) const fn int_shape(self) -> Option<(u32, bool)> {
        match self {
            Self::Int => Some((64, true)),
            Self::UInt => Some((64, false)),
            Self::Sized(dtype) => mojito_vm::runtime::integer_dtype_bits(dtype),
            _ => None,
        }
    }

    pub(crate) fn handle(self, ctx: &Context) -> TypeHandle {
        match self {
            Self::Int | Self::UInt => IntegerType::get(ctx, 64, Signedness::Signless).into(),
            Self::Float64 => FP64Type::get(ctx).into(),
            Self::Bool => IntegerType::get(ctx, 1, Signedness::Signless).into(),
            Self::Ptr(space) => PointerType::get(ctx, space).into(),
            Self::Dtype => IntegerType::get(ctx, 8, Signedness::Signless).into(),
            Self::Sized(Dtype::Float16) => FP16Type::get(ctx).into(),
            Self::Sized(Dtype::Float32) => FP32Type::get(ctx).into(),
            Self::Sized(dtype) => {
                let (bits, _) = mojito_vm::runtime::integer_dtype_bits(dtype)
                    .expect("of_dtype leaves only sized integers and narrow floats in Sized");
                IntegerType::get(ctx, bits, Signedness::Signless).into()
            }
        }
    }

    pub(super) const fn ret_kind(self) -> RetKind {
        match self {
            Self::Int => RetKind::I64,
            Self::UInt => RetKind::U64,
            Self::Float64 => RetKind::F64,
            Self::Bool => RetKind::Bool,
            Self::Ptr(_) => RetKind::Ptr,
            // The typed JIT harness reads a `DType` return as its code byte.
            Self::Dtype => RetKind::Sized(Dtype::UInt8),
            Self::Sized(dtype) => RetKind::Sized(dtype),
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Int => ScalarKind::Int.name(),
            Self::UInt => ScalarKind::UInt.name(),
            Self::Float64 => ScalarKind::Float64.name(),
            Self::Bool => ScalarKind::Bool.name(),
            Self::Ptr(_) => LangItem::Pointer.name(),
            Self::Dtype => LangItem::DType.name(),
            Self::Sized(dtype) => dtype.scalar_alias().unwrap_or_else(|| dtype.name()),
        }
    }
}

/// Classify a type for lowering, through the type LLVM translation
/// sees ([`TypeDeclInfo::translated_type`]): a vector classifies as its
/// `!kgen.simd` storage, and a one-field `TrivialRegisterPassable` struct as
/// its field, as upstream's `LowerKGENToLLVM` type converter unwraps both;
/// scalars (a one-lane storage) stay SSA; `None`, the field-less literals,
/// and a register-passable struct or tuple of size zero are zero-sized, as
/// the converter lowers an empty register-passable `!kgen.struct` to a type
/// holding no bits; struct, tuple, and `!kgen.string`-descriptor aggregates take
/// their shared-engine layout, as does the two-word `{ invoke, env }`
/// retained-callable value. A multi-lane storage keeps the lane-aligned
/// aggregate as its storage and ABI form; the lane ops compute on it as an
/// LLVM fixed vector between the loads and stores.
pub fn lower_ty(
    ctx: &Context,
    function: &str,
    ty: TypeHandle,
    layout: LayoutCx<'_>,
    info: &TypeDeclInfo,
) -> Result<LowerTy, PlironError> {
    let refuse = |construct: String| PlironError {
        function: Some(function.to_string()),
        kind: PlironErrorKind::Unsupported { construct },
        location: None,
    };
    // A literal is upstream's field-less `IntLiteral[v]`,
    // `FloatLiteral[v]`, or `StringLiteral[v]`: its readers take the
    // number or text from the type.
    if literal_slot(ctx, ty).is_some() {
        return Ok(LowerTy::ZeroSized);
    }
    if isa::<lit::StructType>(ctx, ty) {
        let translated = info.translated_type(ctx, ty);
        if translated != ty {
            return lower_ty(ctx, function, translated, layout, info);
        }
    }
    if let Some(scalar) = held_scalar(ctx, ty) {
        return Ok(LowerTy::Scalar(scalar));
    }
    // Origins and ownership facts erase after validation; a pointer is
    // one opaque target pointer in its address space, upstream's
    // `ptr addrspace(N)`, regardless of its element type. A space
    // elaboration left symbolic is a broken invariant, reported rather than
    // guessed.
    if let Some(space) = address_space(ctx, ty) {
        let known = known_space(ctx, &space).ok_or_else(|| {
            refuse(format!(
                "a pointer in the unresolved address space {} (`{}`)",
                source(ctx, &space),
                source(ctx, ty)
            ))
        })?;
        return Ok(LowerTy::Scalar(ScalarTy::Ptr(known)));
    }
    // A `!kgen.generator` is a trivial register type that holds nothing,
    // and a `Never` register is never written: its call ends the block.
    let held_by_nothing = dyn_cast::<GeneratorType>(ctx, ty)
        .is_some_and(|generator| !isa::<KgenFuncType>(ctx, generator.body));
    if held_by_nothing || isa::<NoneType>(ctx, ty) || isa::<NeverType>(ctx, ty) {
        return Ok(LowerTy::ZeroSized);
    }
    let fields = isa::<KgenStructType>(ctx, ty) || declared_struct(ctx, ty).is_some();
    // A `!kgen.string`'s storage is the borrowed `MjStrDesc` descriptor.
    // A retained callable is the two-word `{ invoke, env }` value. A
    // vector of addresses is its `width` pointers.
    let laid_out = fields
        || isa::<SimdType>(ctx, ty)
        || isa::<PopArrayType>(ctx, ty)
        || isa::<RuntimePackType>(ctx, ty)
        || isa::<RefPackType>(ctx, ty)
        || isa::<VariantType>(ctx, ty)
        || isa::<StringType>(ctx, ty)
        || isa::<KgenFuncType>(ctx, ty);
    if !laid_out {
        return Err(refuse(format!("type `{}`", source(ctx, ty))));
    }
    let computed = layout
        .layout_of(ctx, ty)
        .map_err(|error| refuse(format!("type `{}` ({error})", source(ctx, ty))))?;
    // An empty register-passable `!kgen.struct` lowers to a type that holds
    // nothing, so it has no runtime representation.
    let empty = computed.size == 0
        && fields
        && info
            .register_passable(ctx, ty)
            .map_err(|error| refuse(error.disp(ctx).to_string()))?;
    Ok(if empty {
        LowerTy::ZeroSized
    } else {
        LowerTy::Aggregate {
            ty,
            layout: computed,
        }
    })
}

/// The address space of the pointer value `value`.
pub fn value_address_space(ctx: &Context, value: Value) -> u32 {
    dyn_cast::<PointerType>(ctx, value.get_type(ctx)).map_or(0, |pointer| pointer.address_space())
}

/// The scalar a builtin or storage type `ty` is: the `Bool`, `UInt8`, or
/// `Int` an MLIR `i1`, `ui8`, or `index` is held as, the one-byte code a
/// `!kgen.dtype` is, and the lane of a one-lane `!kgen.simd`, so an `Int`
/// stays an SSA `i64`.
fn held_scalar(ctx: &Context, ty: TypeHandle) -> Option<ScalarTy> {
    if isa::<DTypeType>(ctx, ty) {
        return Some(ScalarTy::Dtype);
    }
    if isa::<IndexType>(ctx, ty) {
        return Some(ScalarTy::Int);
    }
    if let Some(integer) = dyn_cast::<IntegerType>(ctx, ty) {
        return match integer.width() {
            1 => Some(ScalarTy::Bool),
            8 => Some(ScalarTy::of_dtype(Dtype::UInt8)),
            _ => None,
        };
    }
    match known(ctx, &storage(ctx, ty)?)? {
        (dtype, 1) => Some(ScalarTy::of_dtype(dtype)),
        _ => None,
    }
}
