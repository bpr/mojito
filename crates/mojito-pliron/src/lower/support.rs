//! Free helpers: thunk bodies, C-ABI types, MIR scans, scalar
//! predicates, and instruction metadata.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::types::{SimdDtype, SimdWidth, TyKind};

/// Emit the body of an `invoke` thunk (see [`ModuleShared::ensure_thunk`]):
/// load the capture arguments out of the environment record, forward
/// the out-pointer and every user argument unchanged, call the lifted
/// target directly, and return its result. A target's `byref_result`, its
/// last parameter, is the thunk's out-pointer, or storage the thunk reads
/// its scalar result back from ([`ThunkReceiver`]).
pub fn emit_thunk_body(
    ctx: &mut Context,
    func: FuncOp,
    target: &FnSignature,
    (captures, receiver): (usize, ThunkReceiver),
    has_out: bool,
) {
    let entry = func.get_or_create_entry_block(ctx);
    let ptr_ty: TypeHandle = PointerType::get(ctx, 0).into();
    let i8_ty: TypeHandle = IntegerType::get(ctx, 8, Signedness::Signless).into();
    let mut next_argument = 0;
    let argument = |ctx: &Context, next: &mut usize| {
        let value = entry.deref(ctx).get_argument(*next);
        *next += 1;
        value
    };
    let mut operands = Vec::new();
    let out = has_out.then(|| argument(ctx, &mut next_argument));
    if receiver != ThunkReceiver::OutPointer {
        operands.extend(out);
    }
    let env = argument(ctx, &mut next_argument);
    // Each slot stores a captured place's address, which the lifted body
    // takes as a leading reference parameter.
    for index in 0..captures {
        let slot = if index == 0 {
            env
        } else {
            let offset = u32::try_from(index * 8).expect("environment offsets fit u32");
            let gep = GetElementPtrOp::new(ctx, env, vec![GepIndex::Constant(offset)], i8_ty);
            gep.get_operation().insert_at_back(entry, ctx);
            gep.get_result(ctx)
        };
        let load = LoadOp::new(ctx, slot, ptr_ty);
        load.get_operation().insert_at_back(entry, ctx);
        operands.push(load.get_result(ctx));
    }
    let storage = match receiver {
        ThunkReceiver::Forwarded => None,
        ThunkReceiver::OutPointer => out,
        // Every native scalar fits one 8-byte slot.
        ThunkReceiver::Scalar(_) => {
            let i64_int = IntegerType::get(ctx, 64, Signedness::Signless);
            let attr = IntegerAttr::new(i64_int, APInt::from_u64(8, bw(64)));
            let count = ConstantOp::new(ctx, Box::new(attr));
            count.get_operation().insert_at_back(entry, ctx);
            let alloca = AllocaOp::new(ctx, i8_ty, count.get_result(ctx), 0);
            alloca.set_alignment(ctx, 8);
            alloca.get_operation().insert_at_back(entry, ctx);
            Some(alloca.get_result(ctx))
        }
    };
    let forwarded = target.params.len() - usize::from(receiver != ThunkReceiver::Forwarded);
    let mut remaining = target
        .params
        .iter()
        .enumerate()
        .take(forwarded)
        .skip(captures)
        .filter(|(index, param)| {
            param.has_slot(target.ref_params.get(*index).copied().unwrap_or(false))
        })
        .count();
    while remaining > 0 {
        operands.push(argument(ctx, &mut next_argument));
        remaining -= 1;
    }
    operands.extend(storage);
    let callee: Identifier = target
        .mangled
        .as_str()
        .try_into()
        .expect("mangled names are identifier-safe");
    let call = CallOp::new(
        ctx,
        CallOpCallable::Direct(callee),
        target.func_ty,
        operands,
    );
    call.get_operation().insert_at_back(entry, ctx);
    let result = match (receiver, storage) {
        (ThunkReceiver::Scalar(scalar), Some(storage)) => {
            let handle = scalar.handle(ctx);
            let load = LoadOp::new(ctx, storage, handle);
            load.get_operation().insert_at_back(entry, ctx);
            Some(load.get_result(ctx))
        }
        _ => target.returns_value.then(|| call.get_result(ctx)),
    };
    let ret = ReturnOp::new(ctx, result);
    ret.get_operation().insert_at_back(entry, ctx);
}

/// What an `invoke` thunk passes as its target's last parameter: the last
/// forwarded argument, or, for a target whose result is a `byref_result`
/// input, the storage the function value's result is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ThunkReceiver {
    /// No `byref_result`: every parameter forwards unchanged.
    Forwarded,
    /// An aggregate result: the thunk's sret out-pointer.
    OutPointer,
    /// A result held as a scalar: storage the thunk returns the value of.
    Scalar(ScalarTy),
}

impl ThunkReceiver {
    /// The result storage a function value of `target`, closing over
    /// `captures` places, passes. A zero-sized result passes nothing, so it
    /// forwards.
    pub fn of(target: &FnSignature, captures: usize) -> Self {
        if !target.byref_result || captures > 0 {
            return Self::Forwarded;
        }
        match target.params.last() {
            Some(LowerTy::Aggregate { .. }) => Self::OutPointer,
            Some(LowerTy::Scalar(scalar)) => Self::Scalar(*scalar),
            _ => Self::Forwarded,
        }
    }
}

/// The LLVM-dialect type of one runtime-contract primitive. LLVM integers
/// are signless, so `U64` and `I64` share `i64`; pointers are opaque.
pub fn c_abi_type(ctx: &Context, ty: mojito_native::native::rt_abi::CAbiTy) -> TypeHandle {
    use mojito_native::native::rt_abi::CAbiTy;
    match ty {
        CAbiTy::U32 => IntegerType::get(ctx, 32, Signedness::Signless).into(),
        CAbiTy::U64 | CAbiTy::I64 => IntegerType::get(ctx, 64, Signedness::Signless).into(),
        CAbiTy::F64 => FP64Type::get(ctx).into(),
        CAbiTy::PtrConstU8 | CAbiTy::PtrMutU8 => PointerType::get(ctx, 0).into(),
    }
}

/// The concrete lane dtype and width of a register type as LLVM
/// translation sees it: a `SIMD` struct is its `!kgen.simd` storage
/// (`types::storage_ty`), and the builtin `index` is held as the `Int` it
/// casts from. A symbolic slot never reaches lowering: the MIR verifier
/// refuses it.
pub fn simd_dims(ty: &Ty) -> Option<(Dtype, i64)> {
    match mojito_types::types::storage_ty(ty).kind() {
        TyKind::Index => Some((Dtype::Int, 1)),
        kind => {
            let (dtype, width) = mojito_types::types::kgen_simd_slots(kind)?;
            Some((dtype.known()?, width.known()?))
        }
    }
}

/// The lane type and width of a value that lowers to a whole LLVM vector,
/// a `SIMD` read as its `!kgen.simd` storage as LLVM translation sees it:
/// width-one aliases are scalars and never take the vector-storage path.
pub fn multi_lane_simd(ty: &Ty) -> Option<(Dtype, usize)> {
    match mojito_types::types::kgen_simd_slots(mojito_types::types::storage_ty(ty).kind()) {
        Some((SimdDtype::Known(dtype), SimdWidth::Known(width))) if width > 1 => {
            Some((dtype, width as usize))
        }
        _ => None,
    }
}

/// Map a checked type to its scalar lowering, or reject it.
pub fn scalar_type(
    function: &str,
    ty: &Ty,
    location: Option<SourceSpan>,
) -> Result<ScalarTy, PlironError> {
    match ty.kind() {
        kind if kind.is_bool() => Ok(ScalarTy::Bool),
        TyKind::I1 => Ok(ScalarTy::Bool),
        TyKind::KgenDtype => Ok(ScalarTy::Dtype),
        TyKind::Ui8 => Ok(ScalarTy::of_dtype(mojito_ast::ast::Dtype::UInt8)),
        TyKind::Index => Ok(ScalarTy::Int),
        kind if kind.is_simd() => {
            scalar_type(function, &mojito_types::types::storage_ty(ty), location)
        }
        TyKind::KgenSimd {
            dtype: SimdDtype::Known(dtype),
            width: SimdWidth::Known(1),
        } => Ok(ScalarTy::of_dtype(*dtype)),
        kind if matches!(kind, TyKind::Ref(_)) || kind.is_pointer_layout() => {
            let space = address_space_slot(ty).expect("a reference or pointer has a space");
            pointer_scalar(function, ty, &space, location)
        }
        other => Err(PlironError {
            function: Some(function.to_string()),
            kind: PlironErrorKind::Unsupported {
                construct: format!("type `{other:?}`"),
            },
            location,
        }),
    }
}

pub const fn is_comparison(op: InfixOp) -> bool {
    matches!(
        op,
        InfixOp::Eq | InfixOp::Ne | InfixOp::Lt | InfixOp::Le | InfixOp::Gt | InfixOp::Ge
    )
}

pub fn signed_predicate(op: InfixOp) -> ICmpPredicateAttr {
    match op {
        InfixOp::Eq => ICmpPredicateAttr::EQ,
        InfixOp::Ne => ICmpPredicateAttr::NE,
        InfixOp::Lt => ICmpPredicateAttr::SLT,
        InfixOp::Le => ICmpPredicateAttr::SLE,
        InfixOp::Gt => ICmpPredicateAttr::SGT,
        InfixOp::Ge => ICmpPredicateAttr::SGE,
        other => unreachable!("`{other:?}` is not a comparison"),
    }
}

pub fn unsigned_predicate(op: InfixOp) -> ICmpPredicateAttr {
    match op {
        InfixOp::Eq => ICmpPredicateAttr::EQ,
        InfixOp::Ne => ICmpPredicateAttr::NE,
        InfixOp::Lt => ICmpPredicateAttr::ULT,
        InfixOp::Le => ICmpPredicateAttr::ULE,
        InfixOp::Gt => ICmpPredicateAttr::UGT,
        InfixOp::Ge => ICmpPredicateAttr::UGE,
        other => unreachable!("`{other:?}` is not a comparison"),
    }
}

/// The LLVM fast-math flags of a `pop` op's closed `fastmathFlags`
/// attribute (`#pop.fmf<nnan | ninf>`), as upstream's LLVM lowering copies
/// the property onto the instruction; none when the op has no attribute.
pub fn fastmath_attr(fastmath: Option<&MirConst>) -> FastmathFlagsAttr {
    use mojito_types::mlir::FastMathFlags as Flags;
    use pliron_llvm::attributes::FastmathFlags as Llvm;
    let set = fastmath
        .and_then(|flag| match flag {
            MirConst::Value(mojito_types::ct::CtValue::MlirAttr(attribute)) => {
                Flags::parse(attribute)
            }
            _ => None,
        })
        .unwrap_or_default();
    let llvm = [
        (Flags::NNAN, Llvm::NNAN),
        (Flags::NINF, Llvm::NINF),
        (Flags::NSZ, Llvm::NSZ),
        (Flags::ARCP, Llvm::ARCP),
        (Flags::CONTRACT, Llvm::CONTRACT),
        (Flags::AFN, Llvm::AFN),
        (Flags::REASSOC, Llvm::REASSOC),
    ]
    .into_iter()
    .filter(|(flag, _)| set.contains(*flag))
    .fold(Llvm::empty(), |flags, (_, flag)| flags | flag);
    FastmathFlagsAttr(llvm)
}

pub fn float_predicate(op: InfixOp) -> FCmpPredicateAttr {
    match op {
        InfixOp::Eq => FCmpPredicateAttr::OEQ,
        // `pop.cmp ne` is unordered: a NaN operand is unequal to everything.
        InfixOp::Ne => FCmpPredicateAttr::UNE,
        InfixOp::Lt => FCmpPredicateAttr::OLT,
        InfixOp::Le => FCmpPredicateAttr::OLE,
        InfixOp::Gt => FCmpPredicateAttr::OGT,
        InfixOp::Ge => FCmpPredicateAttr::OGE,
        other => unreachable!("`{other:?}` is not a comparison"),
    }
}

pub const fn no_overflow_flags() -> IntegerOverflowFlagsAttr {
    IntegerOverflowFlagsAttr {
        nsw: false,
        nuw: false,
    }
}

/// LLVM's overloaded-intrinsic suffix for a `<width x lane>` vector
/// (`v4i32`, `v8f32`, `v16i1`).
pub fn simd_mangle(dtype: Dtype, width: usize) -> String {
    format!("v{width}{}", lane_suffix(dtype))
}

/// LLVM's overloaded-intrinsic suffix for one lane of `dtype`.
pub fn lane_suffix(dtype: Dtype) -> String {
    match dtype {
        Dtype::Float16 => "f16".to_string(),
        Dtype::Float32 => "f32".to_string(),
        Dtype::Float64 => "f64".to_string(),
        Dtype::Bool => "i1".to_string(),
        integer => {
            let (bits, _) =
                mojito_vm::runtime::integer_dtype_bits(integer).expect("integer SIMD dtype");
            format!("i{bits}")
        }
    }
}
