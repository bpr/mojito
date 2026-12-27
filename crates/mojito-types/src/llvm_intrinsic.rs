//! The LLVM intrinsics `pop.call_llvm_intrinsic` reaches in Mojito.
//!
//! Upstream's `std.sys.intrinsics.llvm_intrinsic[name, T]` calls any LLVM
//! intrinsic by name, and LLVM translation rejects a name it does not know
//! or a signature the intrinsic does not take. Mojito computes a table of
//! them: the checker rejects a closed name outside it, and the elaborator a
//! reached instance's and a signature [`LlvmIntrinsic::signature_error`]
//! refuses. A shuffle's index operand
//! ([`LlvmIntrinsic::index_operand`]) must hold a value
//! [`LlvmIntrinsic::index_error`] admits. Both VM engines compute a call
//! by [`evaluate`], over [`int_lane`], [`float_lane`], [`reduce_ints`],
//! [`reduce_floats`], [`LlvmIntrinsic::shuffle_sources`], [`step_lanes`],
//! [`scalef_lane`], and [`LlvmIntrinsic::table_lookup`], and the native
//! backend calls the intrinsic, mangled by [`LlvmIntrinsic::overloads`].

use crate::mlir::Lane;
use crate::types::{SimdDtype, SimdWidth, Ty, TyKind, canonical_simd_ty, storage_ty};
use mojito_ast::ast::Dtype;

/// One LLVM intrinsic in the table, named after its LLVM spelling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum LlvmIntrinsic {
    Ctlz,
    Cttz,
    Ctpop,
    Bitreverse,
    Bswap,
    Fshl,
    Fshr,
    Copysign,
    Sqrt,
    FloatMath(FloatMath),
    IntMath(IntMath),
    Abs,
    Expect,
    IsFpclass,
    Donothing,
    Assume,
    Trap,
    VectorReduce(VectorReduction),
    VectorExtract,
    VectorInsert,
    VectorSplice(SpliceDirection),
    VectorInterleave2,
    VectorDeinterleave2,
    Stepvector,
    X86Avx512MaskScalefPs512,
    X86Ssse3PshufB128,
    Aarch64NeonTbl1,
}

/// The end of `llvm.vector.splice.left`/`right`'s operands' concatenation
/// its offset counts from: the left one's first lane, or the right one's
/// last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SpliceDirection {
    Left,
    Right,
}

/// An `llvm.vector.reduce.*` reduction of a vector to one lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum VectorReduction {
    And,
    Or,
    Smax,
    Smin,
    Umax,
    Umin,
    Fmax,
    Fmin,
}

/// An elementwise float intrinsic of `math`'s family: LLVM's spelling is
/// `llvm.` and the variant's lowercase name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum FloatMath {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sinh,
    Cosh,
    Tanh,
    Exp,
    Exp2,
    Log,
    Log2,
    Log10,
    Fabs,
    Floor,
    Ceil,
    Trunc,
    Round,
    Roundeven,
    Rint,
    Nearbyint,
    Pow,
    Atan2,
    Minnum,
    Maxnum,
    Minimum,
    Maximum,
    Fma,
    Fmuladd,
}

impl FloatMath {
    /// Every float intrinsic of the family.
    pub const ALL: [Self; 30] = [
        Self::Sin,
        Self::Cos,
        Self::Tan,
        Self::Asin,
        Self::Acos,
        Self::Atan,
        Self::Sinh,
        Self::Cosh,
        Self::Tanh,
        Self::Exp,
        Self::Exp2,
        Self::Log,
        Self::Log2,
        Self::Log10,
        Self::Fabs,
        Self::Floor,
        Self::Ceil,
        Self::Trunc,
        Self::Round,
        Self::Roundeven,
        Self::Rint,
        Self::Nearbyint,
        Self::Pow,
        Self::Atan2,
        Self::Minnum,
        Self::Maxnum,
        Self::Minimum,
        Self::Maximum,
        Self::Fma,
        Self::Fmuladd,
    ];

    /// The intrinsic's LLVM spelling.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sin => "llvm.sin",
            Self::Cos => "llvm.cos",
            Self::Tan => "llvm.tan",
            Self::Asin => "llvm.asin",
            Self::Acos => "llvm.acos",
            Self::Atan => "llvm.atan",
            Self::Sinh => "llvm.sinh",
            Self::Cosh => "llvm.cosh",
            Self::Tanh => "llvm.tanh",
            Self::Exp => "llvm.exp",
            Self::Exp2 => "llvm.exp2",
            Self::Log => "llvm.log",
            Self::Log2 => "llvm.log2",
            Self::Log10 => "llvm.log10",
            Self::Fabs => "llvm.fabs",
            Self::Floor => "llvm.floor",
            Self::Ceil => "llvm.ceil",
            Self::Trunc => "llvm.trunc",
            Self::Round => "llvm.round",
            Self::Roundeven => "llvm.roundeven",
            Self::Rint => "llvm.rint",
            Self::Nearbyint => "llvm.nearbyint",
            Self::Pow => "llvm.pow",
            Self::Atan2 => "llvm.atan2",
            Self::Minnum => "llvm.minnum",
            Self::Maxnum => "llvm.maxnum",
            Self::Minimum => "llvm.minimum",
            Self::Maximum => "llvm.maximum",
            Self::Fma => "llvm.fma",
            Self::Fmuladd => "llvm.fmuladd",
        }
    }

    /// The number of lane operands the intrinsic takes.
    pub const fn arity(self) -> usize {
        match self {
            Self::Pow
            | Self::Atan2
            | Self::Minnum
            | Self::Maxnum
            | Self::Minimum
            | Self::Maximum => 2,
            Self::Fma | Self::Fmuladd => 3,
            _ => 1,
        }
    }

    /// Whether LLVM's constant folder leaves the intrinsic alone, so the
    /// pin's comptime interpreter cannot call it: `tan`, `asin`, `acos`,
    /// `tanh`, and `atan2`.
    pub const fn folds(self) -> bool {
        !matches!(
            self,
            Self::Tan | Self::Asin | Self::Acos | Self::Tanh | Self::Atan2
        )
    }

    /// One lane over `lanes`, computed at `f64` for a `float64` lane and at
    /// `f32` otherwise, as LLVM promotes a `half` operation to `float`:
    /// the transcendental functions call the C library's, as LLVM's
    /// lowering does, `rint` and `nearbyint` round to nearest even (the
    /// default rounding mode), `minnum`/`maxnum` pass over a NaN and
    /// `minimum`/`maximum` give it, all four ordering `-0` below `+0` as
    /// LLVM's constant folder does, and
    /// `fmuladd` fuses as `fma` does.
    fn lane(self, dtype: Dtype, lanes: &[f64]) -> Option<f64> {
        macro_rules! compute {
            ($float:ty) => {{
                let lanes: Vec<$float> = lanes.iter().map(|lane| *lane as $float).collect();
                let lane: $float = match (self, lanes.as_slice()) {
                    (Self::Sin, [a]) => a.sin(),
                    (Self::Cos, [a]) => a.cos(),
                    (Self::Tan, [a]) => a.tan(),
                    (Self::Asin, [a]) => a.asin(),
                    (Self::Acos, [a]) => a.acos(),
                    (Self::Atan, [a]) => a.atan(),
                    (Self::Sinh, [a]) => a.sinh(),
                    (Self::Cosh, [a]) => a.cosh(),
                    (Self::Tanh, [a]) => a.tanh(),
                    (Self::Exp, [a]) => a.exp(),
                    (Self::Exp2, [a]) => a.exp2(),
                    (Self::Log, [a]) => a.ln(),
                    (Self::Log2, [a]) => a.log2(),
                    (Self::Log10, [a]) => a.log10(),
                    (Self::Fabs, [a]) => a.abs(),
                    (Self::Floor, [a]) => a.floor(),
                    (Self::Ceil, [a]) => a.ceil(),
                    (Self::Trunc, [a]) => a.trunc(),
                    (Self::Round, [a]) => a.round(),
                    (Self::Roundeven | Self::Rint | Self::Nearbyint, [a]) => a.round_ties_even(),
                    (Self::Pow, [a, b]) => a.powf(*b),
                    (Self::Atan2, [a, b]) => a.atan2(*b),
                    (Self::Minnum | Self::Maxnum, [a, b]) if a.is_nan() => *b,
                    (Self::Minnum | Self::Maxnum, [a, b]) if b.is_nan() => *a,
                    (Self::Minimum | Self::Maximum, [a, b]) if a.is_nan() || b.is_nan() => {
                        <$float>::NAN
                    }
                    (Self::Minnum | Self::Minimum, [a, b]) => {
                        if a.total_cmp(b).is_le() {
                            *a
                        } else {
                            *b
                        }
                    }
                    (Self::Maxnum | Self::Maximum, [a, b]) => {
                        if a.total_cmp(b).is_ge() {
                            *a
                        } else {
                            *b
                        }
                    }
                    (Self::Fma | Self::Fmuladd, [a, b, c]) => a.mul_add(*b, *c),
                    _ => return None,
                };
                f64::from(lane)
            }};
        }
        let lane = if dtype == Dtype::Float64 {
            compute!(f64)
        } else {
            compute!(f32)
        };
        Some(dtype.round_lane(lane))
    }
}

/// An elementwise two-operand integer intrinsic: a saturating sum or
/// difference, or a lane-wise maximum or minimum. The `u`/`s` prefix
/// names how the lane bits are read, whatever the dtype's signedness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum IntMath {
    UaddSat,
    UsubSat,
    SaddSat,
    SsubSat,
    Smax,
    Smin,
    Umax,
    Umin,
}

impl IntMath {
    /// Every integer intrinsic of the family.
    pub const ALL: [Self; 8] = [
        Self::UaddSat,
        Self::UsubSat,
        Self::SaddSat,
        Self::SsubSat,
        Self::Smax,
        Self::Smin,
        Self::Umax,
        Self::Umin,
    ];

    /// The intrinsic's LLVM spelling.
    pub const fn name(self) -> &'static str {
        match self {
            Self::UaddSat => "llvm.uadd.sat",
            Self::UsubSat => "llvm.usub.sat",
            Self::SaddSat => "llvm.sadd.sat",
            Self::SsubSat => "llvm.ssub.sat",
            Self::Smax => "llvm.smax",
            Self::Smin => "llvm.smin",
            Self::Umax => "llvm.umax",
            Self::Umin => "llvm.umin",
        }
    }

    const fn signed(self) -> bool {
        matches!(
            self,
            Self::SaddSat | Self::SsubSat | Self::Smax | Self::Smin
        )
    }

    /// One lane of `a` and `b`, the lane bits read at `width` as
    /// [`Self::signed`] says, a saturating result clamped to that range.
    fn lane(self, width: u32, a: i128, b: i128) -> i128 {
        let (min, max) = if self.signed() {
            (-(1i128 << (width - 1)), (1i128 << (width - 1)) - 1)
        } else {
            (0, lane_mask(width) as i128)
        };
        let (a, b) = (
            read_lane(a, width, self.signed()),
            read_lane(b, width, self.signed()),
        );
        match self {
            Self::UaddSat | Self::SaddSat => (a + b).clamp(min, max),
            Self::UsubSat | Self::SsubSat => (a - b).clamp(min, max),
            Self::Smax | Self::Umax => a.max(b),
            Self::Smin | Self::Umin => a.min(b),
        }
    }
}

/// A type of an intrinsic call's signature, as LLVM translation sees it.
///
/// A vector is its `!kgen.simd` storage, as upstream's `LowerKGENToLLVM` lowers
/// the `SIMD` struct to its field, the builtin `index` is the `Int` it casts
/// from, and the builtin `i1` and a `Bool` are the `!kgen.scalar<bool>` a `Bool`
/// holds, all `i1` in LLVM. A literal struct's elements translate each.
///
/// `mojito_dialect::type_facts::signature_type` is the dialects' copy of
/// [`Self::of`], and a change to one goes in both.
#[derive(Debug, Clone)]
pub struct SignatureType {
    pub form: SignatureForm,
    /// The translated type, for a diagnostic.
    pub spelled: String,
}

impl SignatureType {
    /// `ty` as LLVM translation sees it.
    pub fn of(ty: &Ty) -> Self {
        fn translated(ty: &Ty) -> Ty {
            match ty.kind() {
                TyKind::Index => storage_ty(&Ty::int()),
                TyKind::I1 => storage_ty(&canonical_simd_ty(Dtype::Bool, 1)),
                _ if ty.is_bool() => storage_ty(&canonical_simd_ty(Dtype::Bool, 1)),
                TyKind::Tuple(elements) => {
                    TyKind::Tuple(elements.iter().map(translated).collect()).into()
                }
                _ => storage_ty(ty),
            }
        }
        fn form(ty: &Ty) -> SignatureForm {
            match ty.kind() {
                TyKind::None => SignatureForm::Nothing,
                TyKind::KgenSimd {
                    dtype: SimdDtype::Known(dtype),
                    width: SimdWidth::Known(width),
                } => SignatureForm::Vector(*dtype, *width),
                TyKind::Tuple(elements) => {
                    SignatureForm::Struct(elements.iter().map(form).collect())
                }
                _ => SignatureForm::Other,
            }
        }
        let ty = translated(ty);
        Self {
            form: form(&ty),
            spelled: ty.to_string(),
        }
    }
}

/// What a signature's rules read of a [`SignatureType`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignatureForm {
    /// `None`, no value.
    Nothing,
    /// A vector of a known dtype and lane count, a scalar's one.
    Vector(Dtype, i64),
    /// A literal struct, `!kgen.struct<…>`.
    Struct(Vec<Self>),
    Other,
}

impl SignatureForm {
    /// The dtype and lane count of a vector.
    pub const fn lanes(&self) -> Option<(Dtype, i64)> {
        match self {
            Self::Vector(dtype, width) => Some((*dtype, *width)),
            _ => None,
        }
    }
}

/// A type an overloaded intrinsic's name is mangled by: its result's or
/// an operand's (`llvm.ctpop.v4i32`, `llvm.vector.reduce.smax.v4i32`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverloadSlot {
    Result,
    Operand(usize),
}

impl LlvmIntrinsic {
    /// Every intrinsic in the table.
    pub fn all() -> impl Iterator<Item = Self> {
        [
            Self::Ctlz,
            Self::Cttz,
            Self::Ctpop,
            Self::Bitreverse,
            Self::Bswap,
            Self::Fshl,
            Self::Fshr,
            Self::Copysign,
            Self::Sqrt,
            Self::Abs,
            Self::Expect,
            Self::IsFpclass,
            Self::Donothing,
            Self::Assume,
            Self::Trap,
            Self::VectorReduce(VectorReduction::And),
            Self::VectorReduce(VectorReduction::Or),
            Self::VectorReduce(VectorReduction::Smax),
            Self::VectorReduce(VectorReduction::Smin),
            Self::VectorReduce(VectorReduction::Umax),
            Self::VectorReduce(VectorReduction::Umin),
            Self::VectorReduce(VectorReduction::Fmax),
            Self::VectorReduce(VectorReduction::Fmin),
            Self::VectorExtract,
            Self::VectorInsert,
            Self::VectorSplice(SpliceDirection::Left),
            Self::VectorSplice(SpliceDirection::Right),
            Self::VectorInterleave2,
            Self::VectorDeinterleave2,
            Self::Stepvector,
            Self::X86Avx512MaskScalefPs512,
            Self::X86Ssse3PshufB128,
            Self::Aarch64NeonTbl1,
        ]
        .into_iter()
        .chain(FloatMath::ALL.map(Self::FloatMath))
        .chain(IntMath::ALL.map(Self::IntMath))
    }

    /// The intrinsic LLVM spells `name`, if it is in the table.
    pub fn parse(name: &str) -> Option<Self> {
        Self::all().find(|intrinsic| intrinsic.name() == name)
    }

    /// The intrinsic's LLVM spelling, before overload mangling.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ctlz => "llvm.ctlz",
            Self::Cttz => "llvm.cttz",
            Self::Ctpop => "llvm.ctpop",
            Self::Bitreverse => "llvm.bitreverse",
            Self::Bswap => "llvm.bswap",
            Self::Fshl => "llvm.fshl",
            Self::Fshr => "llvm.fshr",
            Self::Copysign => "llvm.copysign",
            Self::Sqrt => "llvm.sqrt",
            Self::FloatMath(math) => math.name(),
            Self::IntMath(math) => math.name(),
            Self::Abs => "llvm.abs",
            Self::Expect => "llvm.expect",
            Self::IsFpclass => "llvm.is.fpclass",
            Self::Donothing => "llvm.donothing",
            Self::Assume => "llvm.assume",
            Self::Trap => "llvm.trap",
            Self::VectorReduce(VectorReduction::And) => "llvm.vector.reduce.and",
            Self::VectorReduce(VectorReduction::Or) => "llvm.vector.reduce.or",
            Self::VectorReduce(VectorReduction::Smax) => "llvm.vector.reduce.smax",
            Self::VectorReduce(VectorReduction::Smin) => "llvm.vector.reduce.smin",
            Self::VectorReduce(VectorReduction::Umax) => "llvm.vector.reduce.umax",
            Self::VectorReduce(VectorReduction::Umin) => "llvm.vector.reduce.umin",
            Self::VectorReduce(VectorReduction::Fmax) => "llvm.vector.reduce.fmax",
            Self::VectorReduce(VectorReduction::Fmin) => "llvm.vector.reduce.fmin",
            Self::VectorExtract => "llvm.vector.extract",
            Self::VectorInsert => "llvm.vector.insert",
            Self::VectorSplice(SpliceDirection::Left) => "llvm.vector.splice.left",
            Self::VectorSplice(SpliceDirection::Right) => "llvm.vector.splice.right",
            Self::VectorInterleave2 => "llvm.vector.interleave2",
            Self::VectorDeinterleave2 => "llvm.vector.deinterleave2",
            Self::Stepvector => "llvm.stepvector",
            Self::X86Avx512MaskScalefPs512 => "llvm.x86.avx512.mask.scalef.ps.512",
            Self::X86Ssse3PshufB128 => "llvm.x86.ssse3.pshuf.b.128",
            Self::Aarch64NeonTbl1 => "llvm.aarch64.neon.tbl1",
        }
    }

    /// The names in the table, for a diagnostic.
    pub fn admitted_names() -> String {
        Self::all()
            .map(|intrinsic| format!("'{}'", intrinsic.name()))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The number of operands the intrinsic takes.
    pub const fn arity(self) -> usize {
        match self {
            Self::Donothing | Self::Trap | Self::Stepvector => 0,
            Self::FloatMath(math) => math.arity(),
            Self::Ctpop
            | Self::Assume
            | Self::Bitreverse
            | Self::Bswap
            | Self::Sqrt
            | Self::VectorReduce(_)
            | Self::VectorDeinterleave2 => 1,
            Self::Ctlz
            | Self::Cttz
            | Self::Copysign
            | Self::IntMath(_)
            | Self::Abs
            | Self::Expect
            | Self::IsFpclass
            | Self::VectorExtract
            | Self::VectorInterleave2
            | Self::X86Ssse3PshufB128
            | Self::Aarch64NeonTbl1 => 2,
            Self::Fshl | Self::Fshr | Self::VectorInsert | Self::VectorSplice(_) => 3,
            Self::X86Avx512MaskScalefPs512 => 5,
        }
    }

    /// The types the intrinsic's LLVM name is mangled by, in order.
    pub const fn overloads(self) -> &'static [OverloadSlot] {
        match self {
            Self::Donothing
            | Self::Assume
            | Self::Trap
            | Self::X86Avx512MaskScalefPs512
            | Self::X86Ssse3PshufB128 => &[],
            Self::VectorReduce(_) | Self::VectorDeinterleave2 | Self::IsFpclass => {
                &[OverloadSlot::Operand(0)]
            }
            Self::VectorExtract => &[OverloadSlot::Result, OverloadSlot::Operand(0)],
            Self::VectorInsert => &[OverloadSlot::Result, OverloadSlot::Operand(1)],
            _ => &[OverloadSlot::Result],
        }
    }

    /// The number of elements of the literal struct LLVM gives as the
    /// intrinsic's result: two, a vector of the even lanes and one of the
    /// odd, for `vector.deinterleave2`, and one, the result itself, for
    /// every other intrinsic.
    pub const fn result_elements(self) -> usize {
        match self {
            Self::VectorDeinterleave2 => 2,
            _ => 1,
        }
    }

    /// The position of the one-lane integer operand an intrinsic reads as
    /// an index or a mask rather than as lanes, with the bit width LLVM
    /// declares for it: the `i64` index of `vector.extract` and
    /// `vector.insert`, the `i32` offset of a splice, the `i32` class
    /// test of `is.fpclass`, and the `i32` rounding of `scalef`.
    pub const fn index_operand(self) -> Option<(usize, u32)> {
        match self {
            Self::VectorExtract => Some((1, 64)),
            Self::VectorInsert => Some((2, 64)),
            Self::VectorSplice(_) => Some((2, 32)),
            Self::IsFpclass => Some((1, 32)),
            Self::X86Avx512MaskScalefPs512 => Some((4, 32)),
            _ => None,
        }
    }

    /// Whether the [`Self::index_operand`] is an `immarg`, which LLVM
    /// translation requires a constant: an extract's or an insert's index,
    /// an `is.fpclass` test, and a `scalef` rounding, but not a splice's
    /// offset.
    pub const fn index_is_immediate(self) -> bool {
        matches!(
            self,
            Self::VectorExtract
                | Self::VectorInsert
                | Self::IsFpclass
                | Self::X86Avx512MaskScalefPs512
        )
    }

    /// Why LLVM translation rejects a call whose [`Self::index_operand`]
    /// is `index`, its result `result_width` lanes wide and its vector
    /// operands `widths`, or `None` when it accepts it. An extract's or an
    /// insert's index must be a multiple of the subvector's width that
    /// keeps the subvector inside the vector, as LLVM's verifier requires;
    /// a splice offset past the vector is a poison result, not an error.
    pub fn index_error(self, result_width: usize, widths: &[usize], index: i128) -> Option<String> {
        let index = index as u64;
        let fits = |vector: usize, subvector: usize| {
            usize::try_from(index)
                .ok()
                .and_then(|index| index.checked_add(subvector))
                .is_some_and(|end| end <= vector)
        };
        let (vector, subvector, misaligned, overrun) = match (self, widths) {
            (Self::VectorExtract, [vector]) => (
                *vector,
                result_width,
                "vector_extract index must be a constant multiple of the result type's known \
                 minimum vector length.",
                "vector_extract would overrun.",
            ),
            (Self::VectorInsert, [vector, subvector]) => (
                *vector,
                *subvector,
                "vector_insert index must be a constant multiple of the subvector's known \
                 minimum vector length.",
                "subvector operand of vector_insert would overrun the vector being inserted \
                 into.",
            ),
            _ => return None,
        };
        let reason = if index.is_multiple_of(subvector as u64) {
            (!fits(vector, subvector)).then_some(overrun)
        } else {
            Some(misaligned)
        };
        reason.map(str::to_string)
    }

    /// Where each lane of a shuffling intrinsic's `result_width`-lane
    /// result comes from: the position of a lane among its vector
    /// operands' lanes laid end to end (operands `widths` wide), or `None`
    /// for a lane a splice offset past the vector leaves poison, which
    /// Mojito computes as zero. `vector.deinterleave2`'s result is its
    /// [`Self::result_elements`], each `result_width` lanes, laid end to
    /// end. `index` is the [`Self::index_operand`]'s value; `None` is an
    /// intrinsic that does not shuffle.
    pub fn shuffle_sources(
        self,
        result_width: usize,
        widths: &[usize],
        index: i128,
    ) -> Option<Vec<Option<usize>>> {
        let offset = |lane: usize| {
            i128::try_from(lane)
                .ok()
                .and_then(|lane| lane.checked_add(index))
                .and_then(|source| usize::try_from(source).ok())
        };
        let sources = match (self, widths) {
            (Self::VectorExtract, [_]) => (0..result_width).map(offset).collect(),
            (Self::VectorInsert, [vector, subvector]) => (0..*vector)
                .map(|lane| {
                    let inserted = usize::try_from(index)
                        .ok()
                        .and_then(|start| lane.checked_sub(start))
                        .filter(|position| position < subvector);
                    Some(inserted.map_or(lane, |position| vector + position))
                })
                .collect(),
            (Self::VectorSplice(direction), [width, _]) => {
                let lanes = i128::try_from(*width).ok()?;
                let start = (0..=lanes).contains(&index).then(|| match direction {
                    SpliceDirection::Left => index as usize,
                    SpliceDirection::Right => (lanes - index) as usize,
                });
                (0..*width)
                    .map(|lane| start.map(|start| start + lane))
                    .collect()
            }
            (Self::VectorInterleave2, [width, _]) => (0..2 * width)
                .map(|lane| Some(lane / 2 + if lane % 2 == 0 { 0 } else { *width }))
                .collect(),
            (Self::VectorDeinterleave2, [_]) => (0..2 * result_width)
                .map(|lane| Some(lane % result_width * 2 + lane / result_width))
                .collect(),
            _ => return None,
        };
        Some(sources)
    }

    /// Whether operand `position` is the `i1` flag `ctlz`, `cttz`, and
    /// `abs` take (whether a zero operand, or `abs`'s of the most negative
    /// lane, is poison), rather than a lane vector.
    pub const fn is_flag(self, position: usize) -> bool {
        matches!(self, Self::Ctlz | Self::Cttz | Self::Abs) && position == 1
    }

    /// Why the intrinsic does not take `operands` and give `result`, as
    /// LLVM translation rejects the call, or `None` when it does. Every
    /// type must be closed. A lane vector is a `SIMD` type (a width-one
    /// one is the scalar); the elementwise intrinsics give their operand's
    /// type, the reductions one lane of a vector of at least two, the
    /// shuffles (`vector.extract`, `vector.insert`, the splices, and
    /// `vector.interleave2`) and `llvm.stepvector` a vector of at least two
    /// lanes, `vector.deinterleave2` a literal struct of two, and
    /// `llvm.donothing` and `llvm.assume`, over a `Bool`,
    /// `NoneType`. The integer intrinsics take no `bool`
    /// lanes but `vector.reduce.and` and `vector.reduce.or`, which reduce a
    /// `<N x i1>` mask as `SIMD.reduce_and` and `reduce_or` do.
    ///
    /// `result` is the type as LLVM translation sees it: a one-field
    /// register-passable struct is its field, as upstream's KGEN-to-LLVM
    /// lowering unwraps it, and the caller unwraps it before asking. A
    /// literal struct is a `TyKind::Tuple`, upstream's
    /// `!kgen.struct<…>`, which is never unwrapped. Each type translates as
    /// [`SignatureType::of`] says.
    pub fn signature_error(self, result: &Ty, operands: &[Ty]) -> Option<String> {
        let operands: Vec<_> = operands.iter().map(SignatureType::of).collect();
        self.translated_signature_error(&SignatureType::of(result), &operands)
    }

    /// [`Self::signature_error`] over the types LLVM translation sees.
    pub fn translated_signature_error(
        self,
        result: &SignatureType,
        operands: &[SignatureType],
    ) -> Option<String> {
        if operands.len() != self.arity() {
            return Some(format!(
                "'{}' takes {} operand(s), got {}",
                self.name(),
                self.arity(),
                operands.len()
            ));
        }
        let lanes = |ty: &SignatureType| ty.form.lanes();
        let mismatch = || {
            Some(format!(
                "the intrinsic signature of '{}' does not match: '{}' from ({})",
                self.name(),
                result.spelled,
                operands
                    .iter()
                    .map(|operand| operand.spelled.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        };
        match self {
            Self::Donothing | Self::Trap => {
                return (result.form != SignatureForm::Nothing)
                    .then(mismatch)
                    .flatten();
            }
            Self::Assume => {
                return (result.form != SignatureForm::Nothing
                    || operands
                        .iter()
                        .any(|operand| lanes(operand) != Some((Dtype::Bool, 1))))
                .then(mismatch)
                .flatten();
            }
            Self::Stepvector => {
                return match lanes(result) {
                    Some((Dtype::Bool, width)) if width >= 2 => Some(
                        "stepvector only supported for vectors of integers with a bitwidth of \
                         at least 8."
                            .to_string(),
                    ),
                    Some((dtype, width)) if width >= 2 && dtype.is_integral() => None,
                    _ => mismatch(),
                };
            }
            Self::VectorDeinterleave2 if !matches!(&result.form, SignatureForm::Struct(elements) if elements.len() == 2) =>
            {
                return Some(
                    "intrinsic return type expected literal non-packed struct with 2 elements"
                        .to_string(),
                );
            }
            Self::VectorExtract
            | Self::VectorInsert
            | Self::VectorSplice(_)
            | Self::VectorInterleave2
            | Self::VectorDeinterleave2 => {
                return (!self.shuffle_signature(result, operands))
                    .then(mismatch)
                    .flatten();
            }
            Self::IsFpclass => {
                let classified = matches!(
                    (operands.first().and_then(lanes), operands.get(1).and_then(lanes), lanes(result)),
                    (Some((dtype, width)), Some((test, 1)), Some((Dtype::Bool, result_width)))
                        if dtype.is_float()
                            && test.is_integral()
                            && test.bit_width() == 32
                            && result_width == width
                );
                return (!classified).then(mismatch).flatten();
            }
            Self::X86Avx512MaskScalefPs512 => {
                let vector = Some((Dtype::Float32, 16));
                let scaled = lanes(result) == vector
                    && operands[..3].iter().all(|operand| lanes(operand) == vector)
                    && lanes(&operands[3]) == Some((Dtype::Int16, 1))
                    && lanes(&operands[4]) == Some((Dtype::Int32, 1));
                return (!scaled).then(mismatch).flatten();
            }
            Self::X86Ssse3PshufB128 | Self::Aarch64NeonTbl1 => {
                let bytes = |ty: &SignatureType| {
                    lanes(ty)
                        .filter(|(dtype, _)| dtype.is_integral() && dtype.bit_width() == 8)
                        .map(|(_, width)| width)
                };
                let widths = (bytes(result), bytes(&operands[0]), bytes(&operands[1]));
                let looked_up = match self {
                    Self::X86Ssse3PshufB128 => widths == (Some(16), Some(16), Some(16)),
                    _ => matches!(
                        widths,
                        (Some(width), Some(16), Some(indices)) if width == indices && matches!(width, 8 | 16)
                    ),
                };
                return (!looked_up).then(mismatch).flatten();
            }
            _ => {}
        }
        let Some((dtype, width)) = operands.first().and_then(lanes) else {
            return mismatch();
        };
        let admitted = if self.takes_floats() {
            dtype.is_float()
        } else if dtype == Dtype::Bool {
            matches!(
                self,
                Self::VectorReduce(VectorReduction::And | VectorReduction::Or) | Self::Expect
            )
        } else {
            !dtype.is_float()
        };
        if !admitted {
            return Some(format!(
                "'{}' takes {} lanes, got '{}'",
                self.name(),
                if self.takes_floats() {
                    "float"
                } else {
                    "integer"
                },
                operands[0].spelled
            ));
        }
        if let Self::VectorReduce(_) = self {
            return (width < 2 || lanes(result) != Some((dtype, 1)))
                .then(mismatch)
                .flatten();
        }
        let elementwise = operands.iter().enumerate().all(|(position, operand)| {
            if self.is_flag(position) {
                lanes(operand) == Some((Dtype::Bool, 1))
            } else {
                lanes(operand) == Some((dtype, width))
            }
        });
        if !elementwise || lanes(result) != Some((dtype, width)) {
            return mismatch();
        }
        if self == Self::Bswap && (dtype.bit_width() < 16 || dtype.bit_width() % 16 != 0) {
            return Some("bswap must be an even number of bytes".to_string());
        }
        None
    }

    /// Whether a shuffling intrinsic takes `operands` and gives `result`.
    /// Its lanes are any dtype's, every vector at least two lanes wide (a
    /// width-one `SIMD` lowers to the scalar), and its
    /// [`Self::index_operand`] a one-lane integer of the width LLVM
    /// declares: `vector.extract` gives a vector of its operand's lanes,
    /// `vector.insert` its first operand's type from a vector of its lanes,
    /// a splice its two operands' type, `vector.interleave2` twice its two
    /// operands' width, and `vector.deinterleave2` two vectors of half its
    /// operand's width.
    fn shuffle_signature(self, result: &SignatureType, operands: &[SignatureType]) -> bool {
        let vector = |form: &SignatureForm| form.lanes().filter(|(_, width)| *width >= 2);
        let index = self.index_operand();
        if let Some((position, bits)) = index
            && !matches!(
                operands.get(position).and_then(|ty| ty.form.lanes()),
                Some((dtype, 1))
                    if dtype.is_integral() && dtype.bit_width() == bits
            )
        {
            return false;
        }
        let Some(vectors) = operands
            .iter()
            .enumerate()
            .filter(|(position, _)| index.map(|(index, _)| index) != Some(*position))
            .map(|(_, operand)| vector(&operand.form))
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        if let SignatureForm::Struct(halves) = &result.form {
            return self == Self::VectorDeinterleave2
                && match (halves.as_slice(), vectors.as_slice()) {
                    ([even, odd], [(lanes, width)]) => {
                        even == odd
                            && vector(even).is_some_and(|half| half == (*lanes, width / 2))
                            && width % 2 == 0
                    }
                    _ => false,
                };
        }
        let Some((dtype, width)) = vector(&result.form) else {
            return false;
        };
        match (self, vectors.as_slice()) {
            (Self::VectorExtract, [(lanes, _)]) => *lanes == dtype,
            (Self::VectorInsert, [vector, (lanes, _)]) => {
                *lanes == dtype && *vector == (dtype, width)
            }
            (Self::VectorSplice(_), [left, right]) => {
                *left == (dtype, width) && *right == (dtype, width)
            }
            (Self::VectorInterleave2, [left, right]) => {
                left == right && *left == (dtype, width / 2) && width % 2 == 0
            }
            _ => false,
        }
    }

    /// Why the comptime interpreter cannot call the intrinsic, or `None`
    /// when it can: it calls only what LLVM's constant folder folds, which
    /// leaves out `llvm.donothing` and `llvm.assume`, `llvm.expect`, the
    /// float intrinsics [`FloatMath::folds`] refuses, the float reductions, `vector.insert`,
    /// the splices, `llvm.stepvector`, and the target-specific `scalef`,
    /// `pshuf.b.128`, and `tbl1`, and it types no struct result, which leaves out
    /// `vector.deinterleave2`. It runs `llvm.trap`, whose trap fails the
    /// evaluation.
    pub fn compile_time_error(self) -> Option<String> {
        if self.result_elements() > 1 {
            return Some("LLVM intrinsic has unknown result type".to_string());
        }
        match self {
            Self::Donothing | Self::Assume => Some(format!(
                "cannot constant fold zero-result LLVM intrinsic: {}",
                self.name()
            )),
            Self::FloatMath(math) if !math.folds() => Some(format!(
                "LLVM could not constant fold intrinsic: {}",
                self.name()
            )),
            Self::Expect
            | Self::VectorReduce(VectorReduction::Fmax | VectorReduction::Fmin)
            | Self::VectorInsert
            | Self::VectorSplice(_)
            | Self::Stepvector
            | Self::X86Avx512MaskScalefPs512
            | Self::X86Ssse3PshufB128
            | Self::Aarch64NeonTbl1 => Some(format!(
                "LLVM could not constant fold intrinsic: {}",
                self.name()
            )),
            _ => None,
        }
    }

    /// Whether the intrinsic's lanes are floats rather than integers.
    pub const fn takes_floats(self) -> bool {
        matches!(
            self,
            Self::Copysign
                | Self::Sqrt
                | Self::FloatMath(_)
                | Self::IsFpclass
                | Self::VectorReduce(VectorReduction::Fmax | VectorReduction::Fmin)
                | Self::X86Avx512MaskScalefPs512
        )
    }

    /// The lanes a table-lookup intrinsic gives for byte `indices` into a
    /// sixteen-byte `table`, each lane held sign- or zero-extended and read
    /// as its low byte; `None` is an intrinsic that does not look up a
    /// table. SSSE3's `pshufb` zeroes a lane whose index has its high bit
    /// set and otherwise reads the table at the index's low four bits;
    /// NEON's `tbl1` zeroes a lane whose index is past the table.
    pub fn table_lookup(self, table: &[i128], indices: &[i128]) -> Option<Vec<i128>> {
        let lane = |index: &i128| {
            let index = (*index as u128 & 0xff) as usize;
            let source = match self {
                Self::X86Ssse3PshufB128 => (index & 0x80 == 0).then_some(index & 0x0f),
                _ => Some(index),
            };
            source
                .and_then(|source| table.get(source))
                .copied()
                .unwrap_or(0)
        };
        matches!(self, Self::X86Ssse3PshufB128 | Self::Aarch64NeonTbl1)
            .then(|| indices.iter().map(lane).collect())
    }
}

/// One integer lane of the elementwise `intrinsic` over lanes of `dtype`.
///
/// Each lane is held sign- or zero-extended and computed on its bits at the
/// dtype's width; `None` is an intrinsic that is not elementwise over
/// integers. `ctlz` and `cttz` of zero give the width, and `abs` of the
/// most negative lane gives it back, whatever the flag (a defined value
/// refines LLVM's poison); a funnel shift takes its amount modulo the
/// width, and `llvm.expect` gives its first operand.
pub fn int_lane(intrinsic: LlvmIntrinsic, dtype: Dtype, lanes: &[i128]) -> Option<i128> {
    let width = dtype.bit_width();
    let bits = |lane: i128| (lane as u128) & lane_mask(width);
    let lane = match (intrinsic, lanes) {
        (LlvmIntrinsic::Ctlz, [a, ..]) => {
            i128::from(bits(*a).leading_zeros() - (u128::BITS - width))
        }
        (LlvmIntrinsic::Cttz, [a, ..]) => i128::from(bits(*a).trailing_zeros().min(width)),
        (LlvmIntrinsic::Ctpop, [a]) => i128::from(bits(*a).count_ones()),
        (LlvmIntrinsic::Abs, [a, ..]) => read_lane(*a, width, true).abs(),
        (LlvmIntrinsic::Expect, [a, _]) => *a,
        (LlvmIntrinsic::IntMath(math), [a, b]) => math.lane(width, *a, *b),
        (LlvmIntrinsic::Bitreverse, [a]) => {
            (bits(*a).reverse_bits() >> (u128::BITS - width)) as i128
        }
        (LlvmIntrinsic::Bswap, [a]) => (bits(*a).swap_bytes() >> (u128::BITS - width)) as i128,
        (LlvmIntrinsic::Fshl, [a, b, shift]) => {
            let shift = bits(*shift) % u128::from(width);
            let joined = (bits(*a) << width) | bits(*b);
            ((joined << shift) >> width) as i128
        }
        (LlvmIntrinsic::Fshr, [a, b, shift]) => {
            let shift = bits(*shift) % u128::from(width);
            let joined = (bits(*a) << width) | bits(*b);
            (joined >> shift) as i128
        }
        _ => return None,
    };
    Some(crate::ct::wrap_lane(dtype, lane))
}

/// One float lane of the elementwise `intrinsic` over lanes of `dtype`,
/// rounded once to the lane; `None` for an intrinsic that is not
/// elementwise over floats.
pub fn float_lane(intrinsic: LlvmIntrinsic, dtype: Dtype, lanes: &[f64]) -> Option<f64> {
    let lane = match (intrinsic, lanes) {
        (LlvmIntrinsic::Copysign, [magnitude, sign]) => magnitude.copysign(*sign),
        (LlvmIntrinsic::Sqrt, [a]) => a.sqrt(),
        (LlvmIntrinsic::FloatMath(math), _) => return math.lane(dtype, lanes),
        _ => return None,
    };
    Some(dtype.round_lane(lane))
}

/// Whether a `lane` of `dtype` is in one of the classes `test` names,
/// as `llvm.is.fpclass` reads its mask.
///
/// The classes are `0x1` signaling NaN, `0x2` quiet
/// NaN, `0x4` negative infinity, `0x8` negative normal, `0x10` negative
/// subnormal, `0x20` negative zero, and `0x40` through `0x200` their
/// positive mirrors in reverse order. Normal and subnormal are judged at
/// the dtype's own exponent range, and a NaN lane, which carries no
/// payload here, is quiet.
pub fn fpclass_lane(dtype: Dtype, lane: f64, test: u32) -> bool {
    let negative = lane.is_sign_negative();
    let smallest_normal = match dtype {
        Dtype::Float16 => 2f64.powi(-14),
        Dtype::Float32 | Dtype::BFloat16 => f64::from(f32::MIN_POSITIVE),
        _ => f64::MIN_POSITIVE,
    };
    let class = if lane.is_nan() {
        0x2
    } else if lane.is_infinite() {
        if negative { 0x4 } else { 0x200 }
    } else if lane == 0.0 {
        if negative { 0x20 } else { 0x40 }
    } else if lane.abs() < smallest_normal {
        if negative { 0x10 } else { 0x80 }
    } else if negative {
        0x8
    } else {
        0x100
    };
    test & class != 0
}

/// One lane of AVX-512's `scalef` over `float32` lanes: `src1 ·
/// 2^floor(src2)`, computed exactly and rounded once to nearest.
///
/// The special cases are `VSCALEFPS`'s: a NaN operand gives NaN, as do
/// `±0 · 2^+inf` and `±inf · 2^-inf`; otherwise an infinite `src2` gives
/// `src1`'s signed infinity or zero.
pub fn scalef_lane(src1: f64, src2: f64) -> f64 {
    if src1.is_nan() || src2.is_nan() {
        return f64::NAN;
    }
    if src2.is_infinite() {
        return match (src2 > 0.0, src1 == 0.0, src1.is_infinite()) {
            (true, true, _) | (false, _, true) => f64::NAN,
            (true, false, _) => f64::INFINITY.copysign(src1),
            (false, _, false) => 0f64.copysign(src1),
        };
    }
    // Beyond ±400 every `float32` lane overflows or vanishes, and inside it
    // the product is an exact `f64`.
    let exponent = src2.floor().clamp(-400.0, 400.0) as i64;
    let scale = f64::from_bits(((exponent + 1023) as u64) << 52);
    Dtype::Float32.round_lane(src1 * scale)
}

/// The lanes of `llvm.stepvector` over `width` lanes of `dtype`: each its
/// own position, wrapped to the lane.
pub fn step_lanes(dtype: Dtype, width: usize) -> Vec<i128> {
    (0..width)
        .map(|lane| crate::ct::wrap_lane(dtype, lane as i128))
        .collect()
}

/// The integer reduction of `lanes` of `dtype`, each held sign- or
/// zero-extended.
///
/// `smax` and `smin` read the lane bits signed and `umax` and `umin`
/// unsigned, whatever the dtype's own signedness; `None` is a float
/// reduction or no lanes.
pub fn reduce_ints(reduction: VectorReduction, dtype: Dtype, lanes: &[i128]) -> Option<i128> {
    let pick: fn(i128, i128) -> i128 = match reduction {
        VectorReduction::And => |a, b| a & b,
        VectorReduction::Or => |a, b| a | b,
        VectorReduction::Smax | VectorReduction::Umax => i128::max,
        VectorReduction::Smin | VectorReduction::Umin => i128::min,
        VectorReduction::Fmax | VectorReduction::Fmin => return None,
    };
    let width = dtype.bit_width();
    let signed = matches!(reduction, VectorReduction::Smax | VectorReduction::Smin);
    let lane = lanes
        .iter()
        .map(|lane| read_lane(*lane, width, signed))
        .reduce(pick)?;
    Some(crate::ct::wrap_lane(dtype, lane))
}

/// The float reduction of `lanes`: `fmax` and `fmin` are LLVM's `maxnum`
/// and `minnum`, which pass over a NaN lane; `None` for an integer
/// reduction or no lanes.
pub fn reduce_floats(reduction: VectorReduction, lanes: &[f64]) -> Option<f64> {
    let pick: fn(f64, f64) -> f64 = match reduction {
        VectorReduction::Fmax => f64::max,
        VectorReduction::Fmin => f64::min,
        _ => return None,
    };
    lanes.iter().copied().reduce(pick)
}

/// Why [`evaluate`] computes no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntrinsicFault {
    /// The operands are not of the kinds the intrinsic takes.
    Mismatch,
    /// `llvm.trap`, which traps uncatchably.
    Trap,
    /// Why LLVM translation rejects the call's index operand, or a
    /// rounding `scalef` takes no other than to nearest.
    Rejected(String),
}

/// One vector operand or result of an intrinsic: its dtype and its lanes.
pub type LaneVector = (Dtype, Vec<Lane>);

/// The results of calling `intrinsic` over `operands`, as upstream's
/// interpreter computes them.
///
/// There are none for `llvm.donothing` and `llvm.assume`, the two vectors
/// of `vector.deinterleave2`'s literal struct, and one vector for every
/// other intrinsic.
/// `operands` are every operand in order, the `i1` flag
/// ([`LlvmIntrinsic::is_flag`]) and the index operand
/// ([`LlvmIntrinsic::index_operand`]) among them. `result` is the dtype
/// and width of the result (of each element of a literal struct result),
/// as LLVM translation types it, when it is a vector. An elementwise
/// intrinsic gives its first operand's dtype, `is.fpclass` a `bool` lane
/// per operand lane, `scalef` its masked lanes, `pshuf.b.128` and `tbl1`
/// the table lanes their indices name, a reduction one lane, a shuffle the
/// lanes its sources name, `llvm.stepvector` the result's lane positions,
/// and `llvm.expect` its first operand.
pub fn evaluate(
    intrinsic: LlvmIntrinsic,
    result: Option<(Dtype, usize)>,
    operands: &[LaneVector],
) -> Result<Vec<LaneVector>, IntrinsicFault> {
    use IntrinsicFault::Mismatch;
    match intrinsic {
        LlvmIntrinsic::Donothing | LlvmIntrinsic::Assume => return Ok(Vec::new()),
        LlvmIntrinsic::Trap => return Err(IntrinsicFault::Trap),
        LlvmIntrinsic::Expect => return operands.first().cloned().map(|a| vec![a]).ok_or(Mismatch),
        LlvmIntrinsic::Stepvector => {
            let (dtype, width) = result.ok_or(Mismatch)?;
            let lanes = step_lanes(dtype, width).into_iter().map(Lane::Int);
            return Ok(vec![(dtype, lanes.collect())]);
        }
        _ => {}
    }
    let index_position = intrinsic.index_operand().map(|(position, _)| position);
    let parts: Vec<&[Lane]> = operands
        .iter()
        .enumerate()
        .filter(|(position, _)| !intrinsic.is_flag(*position) && index_position != Some(*position))
        .map(|(_, (_, lanes))| lanes.as_slice())
        .collect();
    let (dtype, width) =
        match operands.iter().enumerate().find(|(position, _)| {
            !intrinsic.is_flag(*position) && index_position != Some(*position)
        }) {
            Some((_, (dtype, lanes))) => (*dtype, lanes.len()),
            None => return Err(Mismatch),
        };
    let index = match index_position {
        Some(position) => match operands.get(position).map(|(_, lanes)| lanes.as_slice()) {
            Some([Lane::Int(index)]) => *index,
            _ => return Err(Mismatch),
        },
        None => 0,
    };
    let result_width = result.map_or(width, |(_, width)| width);
    let widths: Vec<usize> = parts.iter().map(|lanes| lanes.len()).collect();
    if let Some(reason) = intrinsic.index_error(result_width, &widths, index) {
        return Err(IntrinsicFault::Rejected(reason));
    }
    if let Some(sources) = intrinsic.shuffle_sources(result_width, &widths, index) {
        let lanes = gather(&parts, &sources).ok_or(Mismatch)?;
        let element = lanes.len() / intrinsic.result_elements();
        return Ok(lanes
            .chunks(element.max(1))
            .map(|lanes| (dtype, lanes.to_vec()))
            .collect());
    }
    if let [table, indices] = parts.as_slice()
        && let (Some(table), Some(indices)) = (int_lanes(table), int_lanes(indices))
        && let Some(lanes) = intrinsic.table_lookup(&table, &indices)
    {
        let (dtype, _) = result.ok_or(Mismatch)?;
        return Ok(vec![(dtype, lanes.into_iter().map(Lane::Int).collect())]);
    }
    if intrinsic == LlvmIntrinsic::IsFpclass {
        let test = u32::try_from(index).map_err(|_| Mismatch)?;
        let lanes = float_lanes(parts[0]).ok_or(Mismatch)?;
        let lanes = lanes
            .iter()
            .map(|lane| Lane::Bool(fpclass_lane(dtype, *lane, test)));
        return Ok(vec![(Dtype::Bool, lanes.collect())]);
    }
    if intrinsic == LlvmIntrinsic::X86Avx512MaskScalefPs512 {
        if !matches!(index, 4 | 8) {
            return Err(IntrinsicFault::Rejected(format!(
                "'{}' rounding {index}: only rounding to nearest is supported",
                intrinsic.name()
            )));
        }
        let [src1, src2, passthrough, mask] = parts.as_slice() else {
            return Err(Mismatch);
        };
        let (Some(src1), Some(src2), Some(passthrough), Some(&[mask, ..])) = (
            float_lanes(src1),
            float_lanes(src2),
            float_lanes(passthrough),
            int_lanes(mask).as_deref(),
        ) else {
            return Err(Mismatch);
        };
        let lane = |lane: usize| {
            let scaled = mask >> lane & 1 == 1;
            let value = if scaled {
                src1.get(lane)
                    .zip(src2.get(lane))
                    .map(|(a, b)| scalef_lane(*a, *b))
            } else {
                passthrough.get(lane).copied()
            };
            value.map(Lane::Float).ok_or(Mismatch)
        };
        return Ok(vec![(
            dtype,
            (0..width).map(lane).collect::<Result<_, _>>()?,
        )]);
    }
    let first = parts[0];
    let lanes = match (intrinsic, first.first()) {
        (LlvmIntrinsic::VectorReduce(reduction), Some(Lane::Int(_))) => {
            let lanes = int_lanes(first).ok_or(Mismatch)?;
            vec![Lane::Int(
                reduce_ints(reduction, dtype, &lanes).ok_or(Mismatch)?,
            )]
        }
        (LlvmIntrinsic::VectorReduce(reduction), Some(Lane::Bool(_))) => {
            let lanes = first
                .iter()
                .map(|lane| match lane {
                    Lane::Bool(lane) => Some(i128::from(*lane)),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
                .ok_or(Mismatch)?;
            vec![Lane::Bool(
                reduce_ints(reduction, dtype, &lanes).ok_or(Mismatch)? != 0,
            )]
        }
        (LlvmIntrinsic::VectorReduce(reduction), Some(Lane::Float(_))) => {
            let lanes = float_lanes(first).ok_or(Mismatch)?;
            vec![Lane::Float(
                reduce_floats(reduction, &lanes).ok_or(Mismatch)?,
            )]
        }
        (_, Some(Lane::Int(_))) => {
            let parts = parts
                .iter()
                .map(|lanes| int_lanes(lanes))
                .collect::<Option<Vec<_>>>()
                .ok_or(Mismatch)?;
            zip_lanes(&parts, width, |lanes| {
                int_lane(intrinsic, dtype, lanes).map(Lane::Int)
            })?
        }
        (_, Some(Lane::Float(_))) => {
            let parts = parts
                .iter()
                .map(|lanes| float_lanes(lanes))
                .collect::<Option<Vec<_>>>()
                .ok_or(Mismatch)?;
            zip_lanes(&parts, width, |lanes| {
                float_lane(intrinsic, dtype, lanes).map(Lane::Float)
            })?
        }
        _ => return Err(Mismatch),
    };
    Ok(vec![(dtype, lanes)])
}

/// The lanes `sources` name among `parts`' lanes laid end to end, a `None`
/// source a zero lane; `None` when the parts' lanes differ in kind or a
/// source is past them.
fn gather(parts: &[&[Lane]], sources: &[Option<usize>]) -> Option<Vec<Lane>> {
    let concatenated = parts.concat();
    let zero = match concatenated.first()? {
        Lane::Int(_) => Lane::Int(0),
        Lane::Float(_) => Lane::Float(0.0),
        Lane::Bool(_) => Lane::Bool(false),
    };
    let kind = std::mem::discriminant(&zero);
    if concatenated
        .iter()
        .any(|lane| std::mem::discriminant(lane) != kind)
    {
        return None;
    }
    sources
        .iter()
        .map(|source| source.map_or(Some(zero), |source| concatenated.get(source).copied()))
        .collect()
}

/// Lane `index` of each of `parts`, computed by `lane` in operand order,
/// for each of `width` lanes; a short operand, or a lane `lane` computes
/// none of, is a [`IntrinsicFault::Mismatch`].
fn zip_lanes<T: Copy>(
    parts: &[Vec<T>],
    width: usize,
    lane: impl Fn(&[T]) -> Option<Lane>,
) -> Result<Vec<Lane>, IntrinsicFault> {
    (0..width)
        .map(|index| {
            let operands = parts
                .iter()
                .map(|lanes| lanes.get(index).copied())
                .collect::<Option<Vec<T>>>()
                .ok_or(IntrinsicFault::Mismatch)?;
            lane(&operands).ok_or(IntrinsicFault::Mismatch)
        })
        .collect()
}

/// `lanes` as integers, when every one is an integer lane.
fn int_lanes(lanes: &[Lane]) -> Option<Vec<i128>> {
    lanes
        .iter()
        .map(|lane| match lane {
            Lane::Int(value) => Some(*value),
            _ => None,
        })
        .collect()
}

/// `lanes` as floats, when every one is a float lane.
fn float_lanes(lanes: &[Lane]) -> Option<Vec<f64>> {
    lanes
        .iter()
        .map(|lane| match lane {
            Lane::Float(value) => Some(*value),
            _ => None,
        })
        .collect()
}

/// A lane's bits at `width`, read signed or unsigned.
const fn read_lane(lane: i128, width: u32, signed: bool) -> i128 {
    let unsigned = (lane as u128 & lane_mask(width)) as i128;
    let shift = 128 - width;
    if signed {
        (unsigned << shift) >> shift
    } else {
        unsigned
    }
}

const fn lane_mask(width: u32) -> u128 {
    if width >= u128::BITS {
        u128::MAX
    } else {
        (1 << width) - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upstream_spellings_parse() {
        for intrinsic in LlvmIntrinsic::all() {
            assert_eq!(LlvmIntrinsic::parse(intrinsic.name()), Some(intrinsic));
        }
        assert_eq!(LlvmIntrinsic::parse("llvm.no.such.thing"), None);
        assert_eq!(LlvmIntrinsic::parse("llvm.vector.reduce.add"), None);
    }

    #[test]
    fn table_lookups_zero_out_of_range_indices() {
        let table: Vec<i128> = (10..26).collect();
        let indices = [3, 0x80, 0x8f, 0x13, 15, -1];
        assert_eq!(
            LlvmIntrinsic::X86Ssse3PshufB128.table_lookup(&table, &indices),
            Some(vec![13, 0, 0, 13, 25, 0])
        );
        assert_eq!(
            LlvmIntrinsic::Aarch64NeonTbl1.table_lookup(&table, &indices),
            Some(vec![13, 0, 0, 0, 25, 0])
        );
        assert_eq!(LlvmIntrinsic::Ctpop.table_lookup(&table, &indices), None);
    }

    #[test]
    fn lanes_follow_the_pin() {
        let ctlz = |dtype, a| int_lane(LlvmIntrinsic::Ctlz, dtype, &[a, 0]);
        assert_eq!(ctlz(Dtype::Int32, 1), Some(31));
        assert_eq!(ctlz(Dtype::Int64, 1), Some(63));
        assert_eq!(ctlz(Dtype::Int8, -1), Some(0));
        assert_eq!(ctlz(Dtype::Int32, 0), Some(32));
        assert_eq!(
            int_lane(LlvmIntrinsic::Cttz, Dtype::UInt8, &[8, 0]),
            Some(3)
        );
        assert_eq!(int_lane(LlvmIntrinsic::Ctpop, Dtype::Int8, &[-1]), Some(8));
        assert_eq!(
            int_lane(LlvmIntrinsic::Bitreverse, Dtype::Int8, &[1]),
            Some(-128)
        );
        assert_eq!(
            int_lane(LlvmIntrinsic::Bswap, Dtype::UInt16, &[0x1234]),
            Some(0x3412)
        );
        assert_eq!(
            int_lane(LlvmIntrinsic::Fshl, Dtype::UInt8, &[0x81, 0x81, 9]),
            Some(3)
        );
        assert_eq!(
            int_lane(LlvmIntrinsic::Fshl, Dtype::Int, &[1, 2, 3]),
            Some(8)
        );
        assert_eq!(
            int_lane(LlvmIntrinsic::Fshr, Dtype::UInt8, &[0x01, 0x80, 1]),
            Some(0xC0)
        );
        assert_eq!(
            reduce_ints(VectorReduction::Smax, Dtype::UInt8, &[1, 200, 3, 4]),
            Some(4)
        );
        assert_eq!(
            reduce_ints(VectorReduction::Umax, Dtype::UInt8, &[1, 200, 3, 4]),
            Some(200)
        );
        assert_eq!(
            reduce_ints(VectorReduction::Umin, Dtype::Int8, &[-1, 3]),
            Some(3)
        );
        assert_eq!(
            reduce_floats(VectorReduction::Fmax, &[f64::NAN, 2.0]),
            Some(2.0)
        );
        assert_eq!(
            float_lane(LlvmIntrinsic::Copysign, Dtype::Float64, &[2.0, -0.0]),
            Some(-2.0)
        );
    }

    #[test]
    fn math_lanes_follow_the_pin() {
        let int = |math, dtype, a, b| int_lane(LlvmIntrinsic::IntMath(math), dtype, &[a, b]);
        assert_eq!(int(IntMath::UsubSat, Dtype::UInt8, 3, 200), Some(0));
        assert_eq!(int(IntMath::UaddSat, Dtype::UInt8, 200, 100), Some(255));
        assert_eq!(int(IntMath::UaddSat, Dtype::Int8, 100, -100), Some(-1));
        assert_eq!(int(IntMath::SaddSat, Dtype::Int8, -100, -100), Some(-128));
        assert_eq!(int(IntMath::SsubSat, Dtype::Int8, 100, -100), Some(127));
        assert_eq!(int(IntMath::Umax, Dtype::Int8, 100, -100), Some(-100));
        assert_eq!(int(IntMath::Smin, Dtype::UInt8, 1, 200), Some(200));
        assert_eq!(
            int_lane(LlvmIntrinsic::Abs, Dtype::Int8, &[-128, 0]),
            Some(-128)
        );
        assert_eq!(
            int_lane(LlvmIntrinsic::Expect, Dtype::Int, &[5, 3]),
            Some(5)
        );
        let float =
            |math, dtype, lanes: &[f64]| float_lane(LlvmIntrinsic::FloatMath(math), dtype, lanes);
        assert_eq!(float(FloatMath::Rint, Dtype::Float64, &[2.5]), Some(2.0));
        assert_eq!(float(FloatMath::Round, Dtype::Float64, &[2.5]), Some(3.0));
        assert_eq!(
            float(FloatMath::Sin, Dtype::Float32, &[0.1]),
            Some(f64::from(0.1f32.sin()))
        );
        assert_eq!(
            float(FloatMath::Minnum, Dtype::Float64, &[f64::NAN, 1.0]),
            Some(1.0)
        );
        assert!(
            float(FloatMath::Minimum, Dtype::Float64, &[f64::NAN, 1.0]).is_some_and(f64::is_nan)
        );
        assert!(
            float(FloatMath::Maxnum, Dtype::Float64, &[-0.0, 0.0])
                .is_some_and(f64::is_sign_positive)
        );
        assert!(
            float(FloatMath::Minimum, Dtype::Float64, &[0.0, -0.0])
                .is_some_and(f64::is_sign_negative)
        );
        assert_eq!(
            float(FloatMath::Fma, Dtype::Float64, &[0.5, 2.0, 3.0]),
            Some(4.0)
        );
        assert!(
            LlvmIntrinsic::FloatMath(FloatMath::Tan)
                .compile_time_error()
                .is_some()
        );
        assert!(LlvmIntrinsic::Expect.compile_time_error().is_some());
        assert_eq!(
            LlvmIntrinsic::FloatMath(FloatMath::Sin).compile_time_error(),
            None
        );
        let simd = canonical_simd_ty;
        let floats = simd(Dtype::Float32, 4);
        assert_eq!(
            LlvmIntrinsic::FloatMath(FloatMath::Fma)
                .signature_error(&floats, &[floats.clone(), floats.clone(), floats.clone()]),
            None
        );
        assert!(
            LlvmIntrinsic::FloatMath(FloatMath::Sin)
                .signature_error(&simd(Dtype::Int32, 4), &[simd(Dtype::Int32, 4)])
                .is_some()
        );
        assert_eq!(
            LlvmIntrinsic::Expect.signature_error(&Ty::bool(), &[Ty::bool(), Ty::bool()]),
            None
        );
        assert!(
            LlvmIntrinsic::IntMath(IntMath::Smax)
                .signature_error(
                    &simd(Dtype::Bool, 4),
                    &[simd(Dtype::Bool, 4), simd(Dtype::Bool, 4)]
                )
                .is_some()
        );
    }

    #[test]
    fn scalef_lanes_follow_the_pin() {
        let f32 = |lane: f64| f64::from(lane as f32);
        let cases = [
            (1.5, 2.7, 6.0),
            (0.0, 1.0, 0.0),
            (1.0, 1e30, f64::INFINITY),
            (1.0, -1e30, 0.0),
            (1.0, -2.5, 0.125),
            (0.0, 1e30, 0.0),
            (3.0, -1.0e-40, 1.5),
            (1.0, 0.5, 1.0),
            (1.0, -0.5, 0.5),
            (1.0, 200.0, f64::INFINITY),
            (1.0, -200.0, 0.0),
            (1.0, -149.0, f32(1e-45)),
            (1.0, -150.0, 0.0),
            (1.0, 127.0, 2f64.powi(127)),
            (1.0, 128.0, f64::INFINITY),
        ];
        for (src1, src2, expected) in cases {
            assert_eq!(
                scalef_lane(src1, f32(src2)).to_bits(),
                expected.to_bits(),
                "{src1}, {src2}"
            );
        }
        assert!(scalef_lane(-0.0, 1.0).is_sign_negative());
        assert!(scalef_lane(0.0, f64::INFINITY).is_nan());
        assert!(scalef_lane(f64::INFINITY, f64::NEG_INFINITY).is_nan());
    }

    #[test]
    fn signatures_follow_llvm() {
        let int8 = canonical_simd_ty(Dtype::Int8, 1);
        assert_eq!(
            LlvmIntrinsic::Bswap.signature_error(&int8, std::slice::from_ref(&int8)),
            Some("bswap must be an even number of bytes".to_string())
        );
        assert_eq!(
            LlvmIntrinsic::Ctpop.signature_error(&int8, std::slice::from_ref(&int8)),
            None
        );
        assert!(
            LlvmIntrinsic::Ctlz
                .signature_error(&int8, std::slice::from_ref(&int8))
                .is_some()
        );
        assert_eq!(
            LlvmIntrinsic::Ctlz.signature_error(&int8, &[int8.clone(), Ty::bool()]),
            None
        );
        assert!(
            LlvmIntrinsic::VectorReduce(VectorReduction::Smax)
                .signature_error(&int8, std::slice::from_ref(&int8))
                .is_some()
        );
        assert_eq!(
            LlvmIntrinsic::Donothing.signature_error(&Ty::none(), &[]),
            None
        );
        let simd = canonical_simd_ty;
        let mask = simd(Dtype::Bool, 4);
        for reduction in [VectorReduction::And, VectorReduction::Or] {
            assert_eq!(
                LlvmIntrinsic::VectorReduce(reduction)
                    .signature_error(&simd(Dtype::Bool, 1), std::slice::from_ref(&mask)),
                None
            );
        }
        assert!(
            LlvmIntrinsic::VectorReduce(VectorReduction::Smax)
                .signature_error(&simd(Dtype::Bool, 1), std::slice::from_ref(&mask))
                .is_some()
        );
        let test = simd(Dtype::UInt32, 1);
        assert_eq!(
            LlvmIntrinsic::IsFpclass.signature_error(
                &simd(Dtype::Bool, 4),
                &[simd(Dtype::Float32, 4), test.clone()]
            ),
            None
        );
        assert!(
            LlvmIntrinsic::IsFpclass
                .signature_error(
                    &simd(Dtype::Bool, 2),
                    &[simd(Dtype::Float32, 4), test.clone()]
                )
                .is_some()
        );
        assert!(
            LlvmIntrinsic::IsFpclass
                .signature_error(&simd(Dtype::Bool, 1), &[int8, test])
                .is_some()
        );
    }

    #[test]
    fn fpclass_lanes_follow_llvm() {
        let nan_test = 0x3;
        let inf_test = 0x204;
        let finite_test = 0x1F8;
        assert!(fpclass_lane(Dtype::Float32, f64::NAN, nan_test));
        assert!(!fpclass_lane(Dtype::Float32, 1.0, nan_test));
        assert!(fpclass_lane(Dtype::Float64, f64::NEG_INFINITY, inf_test));
        assert!(!fpclass_lane(Dtype::Float64, f64::INFINITY, finite_test));
        assert!(fpclass_lane(Dtype::Float16, -0.0, 0x20));
        assert!(!fpclass_lane(Dtype::Float16, -0.0, 0x40));
        assert!(fpclass_lane(Dtype::Float16, 2f64.powi(-15), 0x80));
        assert!(fpclass_lane(Dtype::Float16, 2f64.powi(-14), 0x100));
        assert!(fpclass_lane(Dtype::Float32, -(2f64.powi(-127)), 0x10));
        assert!(fpclass_lane(Dtype::Float64, -(2f64.powi(-127)), 0x8));
    }

    #[test]
    fn shuffles_follow_the_pin() {
        let sources = |intrinsic: LlvmIntrinsic, result, widths: &[usize], index| {
            intrinsic
                .shuffle_sources(result, widths, index)
                .map(|sources| sources.into_iter().collect::<Option<Vec<_>>>())
        };
        assert_eq!(
            sources(LlvmIntrinsic::VectorExtract, 4, &[8], 4),
            Some(Some(vec![4, 5, 6, 7]))
        );
        assert_eq!(
            sources(LlvmIntrinsic::VectorInsert, 8, &[8, 2], 2),
            Some(Some(vec![0, 1, 8, 9, 4, 5, 6, 7]))
        );
        let left = LlvmIntrinsic::VectorSplice(SpliceDirection::Left);
        let right = LlvmIntrinsic::VectorSplice(SpliceDirection::Right);
        assert_eq!(sources(left, 4, &[4, 4], 1), Some(Some(vec![1, 2, 3, 4])));
        assert_eq!(sources(right, 4, &[4, 4], 1), Some(Some(vec![3, 4, 5, 6])));
        assert_eq!(sources(right, 4, &[4, 4], 0), Some(Some(vec![4, 5, 6, 7])));
        assert_eq!(sources(left, 4, &[4, 4], 5), Some(None));
        assert_eq!(
            sources(LlvmIntrinsic::VectorInterleave2, 8, &[4, 4], 0),
            Some(Some(vec![0, 4, 1, 5, 2, 6, 3, 7]))
        );
        assert_eq!(
            sources(LlvmIntrinsic::VectorDeinterleave2, 4, &[8], 0),
            Some(Some(vec![0, 2, 4, 6, 1, 3, 5, 7]))
        );
        assert_eq!(sources(LlvmIntrinsic::Ctpop, 4, &[4], 0), None);
        assert_eq!(step_lanes(Dtype::UInt8, 3), vec![0, 1, 2]);
        assert!(
            LlvmIntrinsic::VectorExtract
                .index_error(4, &[8], 2)
                .is_some_and(|reason| reason.contains("constant multiple"))
        );
        assert_eq!(
            LlvmIntrinsic::VectorExtract.index_error(4, &[8], 8),
            Some("vector_extract would overrun.".to_string())
        );
        assert_eq!(LlvmIntrinsic::VectorInsert.index_error(8, &[8, 2], 6), None);
        assert_eq!(left.index_error(4, &[4, 4], 9), None);
    }

    #[test]
    fn shuffle_signatures_follow_llvm() {
        let simd = canonical_simd_ty;
        let (quad, octet) = (simd(Dtype::Int32, 4), simd(Dtype::Int32, 8));
        let (index, offset) = (simd(Dtype::Int64, 1), simd(Dtype::Int32, 1));
        assert_eq!(
            LlvmIntrinsic::VectorExtract.signature_error(&quad, &[octet.clone(), index.clone()]),
            None
        );
        assert!(
            LlvmIntrinsic::VectorExtract
                .signature_error(&quad, &[octet.clone(), offset.clone()])
                .is_some()
        );
        assert!(
            LlvmIntrinsic::VectorExtract
                .signature_error(&simd(Dtype::Int32, 1), &[octet.clone(), index.clone()])
                .is_some()
        );
        assert_eq!(
            LlvmIntrinsic::VectorInsert
                .signature_error(&octet, &[octet.clone(), quad.clone(), index]),
            None
        );
        let left = LlvmIntrinsic::VectorSplice(SpliceDirection::Left);
        assert_eq!(
            left.signature_error(&quad, &[quad.clone(), quad.clone(), offset]),
            None
        );
        assert_eq!(
            LlvmIntrinsic::VectorInterleave2.signature_error(&octet, &[quad.clone(), quad.clone()]),
            None
        );
        assert!(
            LlvmIntrinsic::VectorInterleave2
                .signature_error(&quad, &[quad.clone(), quad.clone()])
                .is_some()
        );
        let deinterleave = LlvmIntrinsic::VectorDeinterleave2;
        let halves = |half: &Ty| Ty::from(TyKind::Tuple(vec![half.clone(), half.clone()]));
        assert_eq!(
            deinterleave.signature_error(&halves(&quad), std::slice::from_ref(&octet)),
            None
        );
        assert!(
            deinterleave
                .signature_error(&quad, std::slice::from_ref(&octet))
                .is_some_and(|reason| reason.contains("expected literal non-packed struct"))
        );
        assert!(
            deinterleave
                .signature_error(&halves(&octet), std::slice::from_ref(&octet))
                .is_some()
        );
        assert!(
            deinterleave
                .signature_error(&halves(&simd(Dtype::Int32, 1)), &[simd(Dtype::Int32, 2)])
                .is_some()
        );
        assert!(
            LlvmIntrinsic::VectorInterleave2
                .signature_error(&halves(&quad), &[quad.clone(), quad.clone()])
                .is_some()
        );
        assert_eq!(LlvmIntrinsic::Stepvector.signature_error(&quad, &[]), None);
        assert!(
            LlvmIntrinsic::Stepvector
                .signature_error(&simd(Dtype::Bool, 4), &[])
                .is_some_and(|reason| reason.starts_with("stepvector only supported"))
        );
        assert!(
            LlvmIntrinsic::Stepvector
                .signature_error(&simd(Dtype::Float32, 4), &[])
                .is_some()
        );
    }

    #[test]
    fn compile_time_calls_follow_the_pin() {
        assert_eq!(LlvmIntrinsic::Ctpop.compile_time_error(), None);
        assert_eq!(LlvmIntrinsic::VectorExtract.compile_time_error(), None);
        assert_eq!(LlvmIntrinsic::VectorInterleave2.compile_time_error(), None);
        for intrinsic in [
            LlvmIntrinsic::Donothing,
            LlvmIntrinsic::VectorReduce(VectorReduction::Fmax),
            LlvmIntrinsic::VectorInsert,
            LlvmIntrinsic::VectorSplice(SpliceDirection::Right),
            LlvmIntrinsic::Stepvector,
            LlvmIntrinsic::VectorDeinterleave2,
        ] {
            assert!(intrinsic.compile_time_error().is_some());
        }
    }

    #[test]
    fn a_call_evaluates_over_its_operands_lanes() {
        let ints = |lanes: &[i128]| lanes.iter().copied().map(Lane::Int).collect::<Vec<_>>();
        let parse = |name: &str| LlvmIntrinsic::parse(name).unwrap();
        let vector = (Dtype::Int32, ints(&[10, 3, 7, 1]));
        assert_eq!(
            evaluate(parse("llvm.ctpop"), None, std::slice::from_ref(&vector)),
            Ok(vec![(Dtype::Int32, ints(&[2, 2, 3, 1]))])
        );
        assert_eq!(
            evaluate(
                parse("llvm.vector.deinterleave2"),
                Some((Dtype::Int32, 2)),
                std::slice::from_ref(&vector)
            ),
            Ok(vec![
                (Dtype::Int32, ints(&[10, 7])),
                (Dtype::Int32, ints(&[3, 1]))
            ])
        );
        let flag = (Dtype::Bool, vec![Lane::Bool(false)]);
        assert_eq!(
            evaluate(parse("llvm.ctlz"), None, &[(Dtype::Int, ints(&[1])), flag]),
            Ok(vec![(Dtype::Int, ints(&[63]))])
        );
        assert_eq!(
            evaluate(
                parse("llvm.vector.reduce.or"),
                None,
                &[(Dtype::Bool, vec![Lane::Bool(false), Lane::Bool(true)])]
            ),
            Ok(vec![(Dtype::Bool, vec![Lane::Bool(true)])])
        );
        assert_eq!(evaluate(parse("llvm.assume"), None, &[]), Ok(Vec::new()));
    }

    #[test]
    fn a_call_the_lanes_do_not_fit_faults() {
        let parse = |name: &str| LlvmIntrinsic::parse(name).unwrap();
        assert_eq!(
            evaluate(parse("llvm.trap"), None, &[]),
            Err(IntrinsicFault::Trap)
        );
        let mask = (Dtype::Bool, vec![Lane::Bool(true), Lane::Bool(false)]);
        assert_eq!(
            evaluate(parse("llvm.ctpop"), None, &[mask]),
            Err(IntrinsicFault::Mismatch)
        );
        let vector = (Dtype::Int32, vec![Lane::Int(0); 4]);
        assert!(matches!(
            evaluate(
                parse("llvm.vector.extract"),
                Some((Dtype::Int32, 2)),
                &[vector, (Dtype::Int, vec![Lane::Int(1)])]
            ),
            Err(IntrinsicFault::Rejected(_))
        ));
    }
}
