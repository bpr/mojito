//! The `__mlir_op` operations Mojito admits beyond the ownership markers.
//!
//! These are upstream's elementwise `pop` ops over `!kgen.simd` storage
//! (`pop.max` and `pop.min` among them, and `pop.cast` to and from `bool`
//! lanes), its `pop.bitcast` reinterpretation, its `pop.select` of one of two register-passable values, its `pop.simd`
//! lane ops (select, extract, insert, and the `bool`
//! reductions), the `index` ops over `__mlir_type.index`, and the
//! `pop.cast_from_builtin` and `pop.cast_to_builtin` casts between `index`
//! and its `!kgen.scalar<index>` storage and between `i1` and its
//! `!kgen.scalar<bool>` storage, and the `lit.mojo.version` ops that fold
//! to the language version ([`MojoVersionOp`]), with the
//! `__mlir_attr` spellings their attributes take. The checker verifies an op's operands
//! as upstream's op verifier does and records the [`MlirOp`]. The emitter
//! reads [`MlirOp::lowering`], and the backends compute a [`PopOp`] lane by
//! [`pop_int_lane`], [`pop_float_lane`], and [`pop_bool_lane`].
//!
//! The pure core ops' lanes are computed here once: [`binary_lane`],
//! [`unary_lane`], [`cast_lane`], and [`splat_lane`] are the evaluators of
//! `binary`, `unary`, `simd.cast`, and `simd.make`, which the folder and the
//! VM both call, as upstream's folder is its interpreter's semantics.

use mojito_ast::ast::{Dtype, InfixOp, PrefixOp};

/// One admitted `pop` or `index` operation, named after upstream's
/// spelling; a compare carries its predicate attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum MlirOp {
    PopAdd,
    PopSub,
    PopMul,
    PopDiv,
    PopFloorDiv,
    PopRem,
    PopNeg,
    PopAbs,
    PopShl,
    PopShr,
    PopCmp(CmpPredicate),
    PopCast,
    PopBitcast,
    PopSplat,
    PopAnd,
    PopOr,
    PopXor,
    PopRound,
    PopFloor,
    PopCeil,
    PopTrunc,
    PopFma,
    PopMax,
    PopMin,
    PopSelect,
    PopSimdSelect,
    PopSimdExtractElement,
    PopSimdInsertElement,
    PopSimdReduceAnd,
    PopSimdReduceOr,
    PopCastFromBuiltin,
    PopCastToBuiltin,
    IndexAdd,
    IndexSub,
    IndexMul,
    IndexDivs,
    IndexFloorDivs,
    IndexAnd,
    IndexShrs,
    IndexCmp(CmpPredicate),
    PopStringSize,
    PopStringAddress,
    PopDtypeToUi8,
    PopDtypeFromUi8,
}

/// Why an `__mlir_op` spelling names no admitted operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MlirOpError {
    /// A name outside the admitted `pop` and `index` ops.
    Unknown,
    /// A compare without its `pred` attribute.
    MissingPredicate,
    /// A `pred` attribute on an op that takes none.
    UnexpectedPredicate,
    /// A `pred` attribute that is not the op's predicate kind, or names
    /// a predicate outside the admitted set.
    BadPredicate(String),
}

impl MlirOp {
    /// The operation spelled `name`, with the `pred` attribute's text
    /// (`#kgen.cmp_pred<lt>`, `#index.cmp_predicate<slt>`) when the call
    /// gave one.
    pub fn parse(name: &str, predicate: Option<&str>) -> Result<Self, MlirOpError> {
        let compare = |parse: fn(&str) -> Option<CmpPredicate>| {
            let attribute = predicate.ok_or(MlirOpError::MissingPredicate)?;
            parse(attribute).ok_or_else(|| MlirOpError::BadPredicate(attribute.to_string()))
        };
        let op = match name {
            "pop.cmp" => return compare(CmpPredicate::parse_kgen).map(Self::PopCmp),
            "index.cmp" => return compare(CmpPredicate::parse_index).map(Self::IndexCmp),
            "pop.add" => Self::PopAdd,
            "pop.sub" => Self::PopSub,
            "pop.mul" => Self::PopMul,
            "pop.div" => Self::PopDiv,
            "pop.floordiv" => Self::PopFloorDiv,
            "pop.rem" => Self::PopRem,
            "pop.neg" => Self::PopNeg,
            "pop.abs" => Self::PopAbs,
            "pop.shl" => Self::PopShl,
            "pop.shr" => Self::PopShr,
            "pop.cast" => Self::PopCast,
            "pop.bitcast" => Self::PopBitcast,
            "pop.simd.splat" => Self::PopSplat,
            "pop.simd.and" => Self::PopAnd,
            "pop.simd.or" => Self::PopOr,
            "pop.simd.xor" => Self::PopXor,
            "pop.round" => Self::PopRound,
            "pop.floor" => Self::PopFloor,
            "pop.ceil" => Self::PopCeil,
            "pop.trunc" => Self::PopTrunc,
            "pop.fma" => Self::PopFma,
            "pop.max" => Self::PopMax,
            "pop.min" => Self::PopMin,
            "pop.select" => Self::PopSelect,
            "pop.simd.select" => Self::PopSimdSelect,
            "pop.simd.extractelement" => Self::PopSimdExtractElement,
            "pop.simd.insertelement" => Self::PopSimdInsertElement,
            "pop.simd.reduce_and" => Self::PopSimdReduceAnd,
            "pop.simd.reduce_or" => Self::PopSimdReduceOr,
            "pop.cast_from_builtin" => Self::PopCastFromBuiltin,
            "pop.cast_to_builtin" => Self::PopCastToBuiltin,
            "pop.string.size" => Self::PopStringSize,
            "pop.string.address" => Self::PopStringAddress,
            "pop.dtype.to_ui8" => Self::PopDtypeToUi8,
            "pop.dtype.from_ui8" => Self::PopDtypeFromUi8,
            "index.add" => Self::IndexAdd,
            "index.sub" => Self::IndexSub,
            "index.mul" => Self::IndexMul,
            "index.divs" => Self::IndexDivs,
            "index.floordivs" => Self::IndexFloorDivs,
            "index.and" => Self::IndexAnd,
            "index.shrs" => Self::IndexShrs,
            _ => return Err(MlirOpError::Unknown),
        };
        match predicate {
            Some(_) => Err(MlirOpError::UnexpectedPredicate),
            None => Ok(op),
        }
    }

    /// The upstream spelling of this operation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::PopAdd => "pop.add",
            Self::PopSub => "pop.sub",
            Self::PopMul => "pop.mul",
            Self::PopDiv => "pop.div",
            Self::PopFloorDiv => "pop.floordiv",
            Self::PopRem => "pop.rem",
            Self::PopNeg => "pop.neg",
            Self::PopAbs => "pop.abs",
            Self::PopShl => "pop.shl",
            Self::PopShr => "pop.shr",
            Self::PopCmp(_) => "pop.cmp",
            Self::PopCast => "pop.cast",
            Self::PopBitcast => "pop.bitcast",
            Self::PopSplat => "pop.simd.splat",
            Self::PopAnd => "pop.simd.and",
            Self::PopOr => "pop.simd.or",
            Self::PopXor => "pop.simd.xor",
            Self::PopRound => "pop.round",
            Self::PopFloor => "pop.floor",
            Self::PopCeil => "pop.ceil",
            Self::PopTrunc => "pop.trunc",
            Self::PopFma => "pop.fma",
            Self::PopMax => "pop.max",
            Self::PopMin => "pop.min",
            Self::PopSelect => "pop.select",
            Self::PopSimdSelect => "pop.simd.select",
            Self::PopSimdExtractElement => "pop.simd.extractelement",
            Self::PopSimdInsertElement => "pop.simd.insertelement",
            Self::PopSimdReduceAnd => "pop.simd.reduce_and",
            Self::PopSimdReduceOr => "pop.simd.reduce_or",
            Self::PopCastFromBuiltin => "pop.cast_from_builtin",
            Self::PopCastToBuiltin => "pop.cast_to_builtin",
            Self::IndexAdd => "index.add",
            Self::IndexSub => "index.sub",
            Self::IndexMul => "index.mul",
            Self::IndexDivs => "index.divs",
            Self::IndexFloorDivs => "index.floordivs",
            Self::IndexAnd => "index.and",
            Self::IndexShrs => "index.shrs",
            Self::IndexCmp(_) => "index.cmp",
            Self::PopStringSize => "pop.string.size",
            Self::PopStringAddress => "pop.string.address",
            Self::PopDtypeToUi8 => "pop.dtype.to_ui8",
            Self::PopDtypeFromUi8 => "pop.dtype.from_ui8",
        }
    }

    /// Whether this is an `index` op, whose operands are
    /// `__mlir_type.index` values rather than `!kgen.simd` storage.
    pub const fn is_index(self) -> bool {
        matches!(
            self,
            Self::IndexAdd
                | Self::IndexSub
                | Self::IndexMul
                | Self::IndexDivs
                | Self::IndexFloorDivs
                | Self::IndexAnd
                | Self::IndexShrs
                | Self::IndexCmp(_)
        )
    }

    /// Whether this is a `pop.simd` lane op, whose operands are not all of
    /// one vector type: a `bool` mask, a lane, or an `index` position.
    pub const fn is_lane(self) -> bool {
        matches!(
            self.lowering(),
            MlirLowering::SimdSelect
                | MlirLowering::Extract
                | MlirLowering::Insert
                | MlirLowering::Reduce(_)
        )
    }

    /// Whether this is `pop.cast_from_builtin` or `pop.cast_to_builtin`,
    /// which convert between an MLIR builtin type and its `!kgen.scalar`
    /// storage.
    pub const fn is_builtin_cast(self) -> bool {
        matches!(self, Self::PopCastFromBuiltin | Self::PopCastToBuiltin)
    }

    /// Whether this is `pop.dtype.to_ui8` or `pop.dtype.from_ui8`, which
    /// convert between a `!kgen.dtype` and its `ui8` code.
    pub const fn is_dtype_code(self) -> bool {
        matches!(self, Self::PopDtypeToUi8 | Self::PopDtypeFromUi8)
    }

    /// Whether the op takes a `fastmathFlags` attribute: upstream's
    /// `pop.add`, `pop.sub`, `pop.mul`, `pop.fma`, and `pop.cast` hold it as
    /// an inherent attribute, and every other op rejects it.
    pub const fn takes_fastmath_flags(self) -> bool {
        matches!(
            self,
            Self::PopAdd | Self::PopSub | Self::PopMul | Self::PopFma | Self::PopCast
        )
    }

    /// Whether the op takes the unit `isExact` attribute: upstream's
    /// `pop.div` holds it as an inherent attribute, a promise that the
    /// division leaves no remainder, so the quotient it names is the
    /// plain one.
    pub const fn takes_exact_flag(self) -> bool {
        matches!(self, Self::PopDiv)
    }

    /// Whether the op names its result type with a `_type` attribute.
    pub const fn takes_result_type(self) -> bool {
        matches!(
            self,
            Self::PopCast
                | Self::PopBitcast
                | Self::PopSplat
                | Self::PopCastFromBuiltin
                | Self::PopCastToBuiltin
        )
    }

    /// The number of operands the op takes.
    pub const fn arity(self) -> usize {
        match self.lowering() {
            MlirLowering::Binary(_) => 2,
            MlirLowering::Negate
            | MlirLowering::Splat
            | MlirLowering::Cast
            | MlirLowering::Bitcast
            | MlirLowering::BuiltinCast
            | MlirLowering::Reduce(_) => 1,
            MlirLowering::Extract => 2,
            MlirLowering::Select | MlirLowering::SimdSelect | MlirLowering::Insert => 3,
            MlirLowering::Pop(op) => op.arity(),
        }
    }

    /// The dtypes an operand's lanes may hold, as upstream's verifier
    /// states them: `None` for an op whose lanes are unconstrained (a
    /// compare, a cast, a splat, or an `index` op).
    pub const fn lanes(self) -> Option<LaneKinds> {
        Some(match self {
            Self::PopShl | Self::PopShr => LaneKinds::Integral,
            Self::PopMax | Self::PopMin => LaneKinds::NumericOrBool,
            Self::PopAnd | Self::PopOr | Self::PopXor => LaneKinds::IntegralOrBool,
            Self::PopRound
            | Self::PopFloor
            | Self::PopCeil
            | Self::PopTrunc
            | Self::PopFma
            | Self::PopAdd
            | Self::PopSub
            | Self::PopMul
            | Self::PopDiv
            | Self::PopFloorDiv
            | Self::PopRem
            | Self::PopNeg
            | Self::PopAbs => LaneKinds::Numeric,
            _ => return None,
        })
    }

    /// The op that computes this op.
    pub const fn lowering(self) -> MlirLowering {
        match self {
            Self::PopAdd | Self::IndexAdd => MlirLowering::Binary(InfixOp::Add),
            Self::PopSub | Self::IndexSub => MlirLowering::Binary(InfixOp::Sub),
            Self::PopMul | Self::IndexMul => MlirLowering::Binary(InfixOp::Mul),
            Self::PopDiv | Self::IndexDivs => MlirLowering::Binary(InfixOp::Div),
            Self::PopFloorDiv | Self::IndexFloorDivs => MlirLowering::Binary(InfixOp::FloorDiv),
            Self::PopShl => MlirLowering::Binary(InfixOp::Shl),
            Self::PopShr | Self::IndexShrs => MlirLowering::Binary(InfixOp::Shr),
            Self::PopAnd | Self::IndexAnd => MlirLowering::Binary(InfixOp::BitAnd),
            Self::PopOr => MlirLowering::Binary(InfixOp::BitOr),
            Self::PopXor => MlirLowering::Binary(InfixOp::BitXor),
            Self::PopCmp(predicate) | Self::IndexCmp(predicate) => predicate.lowering(),
            Self::PopNeg => MlirLowering::Negate,
            Self::PopSplat => MlirLowering::Splat,
            Self::PopCast => MlirLowering::Cast,
            Self::PopBitcast => MlirLowering::Bitcast,
            Self::PopCastFromBuiltin | Self::PopCastToBuiltin => MlirLowering::BuiltinCast,
            Self::PopRem => MlirLowering::Pop(PopOp::Rem),
            Self::PopAbs => MlirLowering::Pop(PopOp::Abs),
            Self::PopRound => MlirLowering::Pop(PopOp::Round),
            Self::PopFloor => MlirLowering::Pop(PopOp::Floor),
            Self::PopCeil => MlirLowering::Pop(PopOp::Ceil),
            Self::PopTrunc => MlirLowering::Pop(PopOp::Trunc),
            Self::PopFma => MlirLowering::Pop(PopOp::Fma),
            Self::PopMax => MlirLowering::Pop(PopOp::Max),
            Self::PopMin => MlirLowering::Pop(PopOp::Min),
            Self::PopStringSize => MlirLowering::Pop(PopOp::StringSize),
            Self::PopStringAddress => MlirLowering::Pop(PopOp::StringAddress),
            Self::PopDtypeToUi8 => MlirLowering::Pop(PopOp::DtypeToUi8),
            Self::PopDtypeFromUi8 => MlirLowering::Pop(PopOp::DtypeFromUi8),
            Self::PopSelect => MlirLowering::Select,
            Self::PopSimdSelect => MlirLowering::SimdSelect,
            Self::PopSimdExtractElement => MlirLowering::Extract,
            Self::PopSimdInsertElement => MlirLowering::Insert,
            Self::PopSimdReduceAnd => MlirLowering::Reduce(SimdReduction::And),
            Self::PopSimdReduceOr => MlirLowering::Reduce(SimdReduction::Or),
        }
    }
}

/// The lane dtypes an op's verifier admits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneKinds {
    /// Integer or float lanes.
    Numeric,
    /// Integer lanes.
    Integral,
    /// Integer or `bool` lanes.
    IntegralOrBool,
    /// Integer, float, or `bool` lanes.
    NumericOrBool,
}

impl LaneKinds {
    /// Whether a lane of `dtype` is admitted.
    pub const fn admits(self, dtype: Dtype) -> bool {
        match self {
            Self::Numeric => !matches!(dtype, Dtype::Bool),
            Self::Integral => !matches!(dtype, Dtype::Bool) && !dtype.is_float(),
            Self::IntegralOrBool => !dtype.is_float(),
            Self::NumericOrBool => true,
        }
    }

    /// How upstream's verifier names the admitted lanes.
    pub const fn describe(self) -> &'static str {
        match self {
            Self::Numeric => "integer or float",
            Self::Integral => "integral",
            Self::IntegralOrBool => "integral or bool",
            Self::NumericOrBool => "integer, float, or bool",
        }
    }
}

/// The bits `!kgen.simd` storage of `width` `dtype` lanes occupies, as
/// `pop.bitcast` counts them: a `bool` lane is one bit, and `Int` and
/// `UInt` lanes are 64. A bitcast keeps this total.
pub fn storage_bits(dtype: Dtype, width: i64) -> i64 {
    i64::from(dtype.bit_width()) * width
}

/// The op an [`MlirOp`] lowers to.
///
/// That is the built-in operator whose lane semantics are the op's
/// (`binary`/`unary`), a construction, cast, or bitcast carrying the
/// `_type` attribute's slots, the `pop` op no operator computes, the
/// `pop.select` of one of two register values, the `pop.simd_select`,
/// `pop.simd_extractelement`, `pop.simd_insertelement`, or
/// `pop.simd_reduce_*` lane op, or the `pop.cast_to_builtin` that retypes an
/// `index` as its `!kgen.scalar<index>` storage or back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MlirLowering {
    Binary(InfixOp),
    Negate,
    Splat,
    Cast,
    Bitcast,
    BuiltinCast,
    Pop(PopOp),
    Select,
    SimdSelect,
    Extract,
    Insert,
    Reduce(SimdReduction),
}

/// A lane reduction over integer or `bool` lanes: `pop.simd.reduce_and`
/// (the lanes' bitwise and; every `bool` lane is set) or
/// `pop.simd.reduce_or` (their bitwise or; some `bool` lane is).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SimdReduction {
    And,
    Or,
}

impl SimdReduction {
    /// The reduction's name after `pop.simd.reduce_`, its spelling in an
    /// artifact.
    pub const fn mnemonic(self) -> &'static str {
        match self {
            Self::And => "and",
            Self::Or => "or",
        }
    }

    /// The reduction spelled `mnemonic`.
    pub fn from_mnemonic(mnemonic: &str) -> Option<Self> {
        [Self::And, Self::Or]
            .into_iter()
            .find(|reduction| reduction.mnemonic() == mnemonic)
    }

    /// The reduction of `bool` lanes.
    pub fn reduce_bools(self, mut lanes: impl Iterator<Item = bool>) -> bool {
        match self {
            Self::And => lanes.all(|lane| lane),
            Self::Or => lanes.any(|lane| lane),
        }
    }

    /// The reduction of integer lanes, each held sign- or zero-extended:
    /// the bitwise fold keeps that extension.
    pub fn reduce_ints(self, lanes: impl Iterator<Item = i128>) -> i128 {
        match self {
            Self::And => lanes.fold(-1, |acc, lane| acc & lane),
            Self::Or => lanes.fold(0, |acc, lane| acc | lane),
        }
    }
}

/// A compare predicate of `pop.cmp` or `index.cmp`.
///
/// `#kgen.cmp_pred<…>`'s ordering follows the lanes' signedness;
/// `#index.cmp_predicate<…>` names a signed (`slt`, as `Lt`) or unsigned
/// (`ult`) ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CmpPredicate {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Ult,
    Ule,
    Ugt,
    Uge,
}

impl CmpPredicate {
    /// The predicate of `#kgen.cmp_pred<p>`.
    pub fn parse_kgen(attribute: &str) -> Option<Self> {
        let name = attribute
            .strip_prefix("#kgen.cmp_pred<")?
            .strip_suffix('>')?;
        Self::named(name, ["eq", "ne", "lt", "le", "gt", "ge"])
    }

    /// The name of the predicate in `#kgen.cmp_pred<p>`, or, for an unsigned
    /// one, in `#index.cmp_predicate<p>`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Eq => "eq",
            Self::Ne => "ne",
            Self::Lt => "lt",
            Self::Le => "le",
            Self::Gt => "gt",
            Self::Ge => "ge",
            Self::Ult => "ult",
            Self::Ule => "ule",
            Self::Ugt => "ugt",
            Self::Uge => "uge",
        }
    }

    /// The predicate of `#index.cmp_predicate<p>`: equality, or a signed or
    /// unsigned ordering.
    pub fn parse_index(attribute: &str) -> Option<Self> {
        let name = attribute
            .strip_prefix("#index.cmp_predicate<")?
            .strip_suffix('>')?;
        Self::named(name, ["eq", "ne", "slt", "sle", "sgt", "sge"]).or_else(|| {
            [
                ("ult", Self::Ult),
                ("ule", Self::Ule),
                ("ugt", Self::Ugt),
                ("uge", Self::Uge),
            ]
            .into_iter()
            .find_map(|(spelling, predicate)| (spelling == name).then_some(predicate))
        })
    }

    /// The instruction computing this compare: the infix compare, whose
    /// ordering is the operands' own, or the `pop` instruction's unsigned
    /// compare.
    pub const fn lowering(self) -> MlirLowering {
        MlirLowering::Binary(match self {
            Self::Eq => InfixOp::Eq,
            Self::Ne => InfixOp::Ne,
            Self::Lt => InfixOp::Lt,
            Self::Le => InfixOp::Le,
            Self::Gt => InfixOp::Gt,
            Self::Ge => InfixOp::Ge,
            Self::Ult => return MlirLowering::Pop(PopOp::Ult),
            Self::Ule => return MlirLowering::Pop(PopOp::Ule),
            Self::Ugt => return MlirLowering::Pop(PopOp::Ugt),
            Self::Uge => return MlirLowering::Pop(PopOp::Uge),
        })
    }

    fn named(name: &str, spellings: [&str; 6]) -> Option<Self> {
        let all = [Self::Eq, Self::Ne, Self::Lt, Self::Le, Self::Gt, Self::Ge];
        spellings
            .iter()
            .position(|spelling| *spelling == name)
            .map(|index| all[index])
    }
}

/// The `pop` ops over lanes.
///
/// These are the `pop` lane ops whose semantics no built-in operator has
/// (`div` and `rem` truncate, `abs` wraps, the rounding ops, `fma`, and
/// `max` and `min`), `index.cmp`'s unsigned compares, the reads of a
/// run-time `!kgen.string`: `pop.string.size`, its byte length as an
/// `index`, and `pop.string.address`, the address of its bytes, and the
/// conversions of a `!kgen.dtype` to and from its `ui8` code,
/// `pop.dtype.to_ui8` and `pop.dtype.from_ui8`, and the address of a
/// `!kgen.pointer` as an `index`, `pop.pointer_to_index`, and the pointer
/// an `index` count of elements on from one, `pop.offset`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum PopOp {
    Div,
    Rem,
    Abs,
    Round,
    Floor,
    Ceil,
    Trunc,
    Fma,
    Max,
    Min,
    Ult,
    Ule,
    Ugt,
    Uge,
    StringSize,
    StringAddress,
    DtypeToUi8,
    DtypeFromUi8,
    PointerToIndex,
    Offset,
}

impl PopOp {
    /// Every operation, in declaration order.
    pub const ALL: [Self; 20] = [
        Self::Div,
        Self::Rem,
        Self::Abs,
        Self::Round,
        Self::Floor,
        Self::Ceil,
        Self::Trunc,
        Self::Fma,
        Self::Max,
        Self::Min,
        Self::Ult,
        Self::Ule,
        Self::Ugt,
        Self::Uge,
        Self::StringSize,
        Self::StringAddress,
        Self::DtypeToUi8,
        Self::DtypeFromUi8,
        Self::PointerToIndex,
        Self::Offset,
    ];

    /// The number of operands.
    pub const fn arity(self) -> usize {
        match self {
            Self::Abs
            | Self::Round
            | Self::Floor
            | Self::Ceil
            | Self::Trunc
            | Self::StringSize
            | Self::StringAddress
            | Self::DtypeToUi8
            | Self::DtypeFromUi8
            | Self::PointerToIndex => 1,
            Self::Fma => 3,
            _ => 2,
        }
    }

    /// Whether this is an unsigned compare, whose result is an `i1`
    /// (`Bool`) rather than its operands' type.
    pub const fn is_compare(self) -> bool {
        matches!(self, Self::Ult | Self::Ule | Self::Ugt | Self::Uge)
    }

    /// Whether this reads a `!kgen.string` operand, whose result is an
    /// `index` or a pointer rather than lanes of the operand's type.
    pub const fn is_string_read(self) -> bool {
        matches!(self, Self::StringSize | Self::StringAddress)
    }

    /// Whether this converts a `!kgen.dtype` to or from its `ui8` code.
    pub const fn is_dtype_code(self) -> bool {
        matches!(self, Self::DtypeToUi8 | Self::DtypeFromUi8)
    }

    /// The op's name after `pop.`, its spelling in an artifact.
    pub const fn mnemonic(self) -> &'static str {
        match self {
            Self::Div => "div",
            Self::Rem => "rem",
            Self::Abs => "abs",
            Self::Round => "round",
            Self::Floor => "floor",
            Self::Ceil => "ceil",
            Self::Trunc => "trunc",
            Self::Fma => "fma",
            Self::Max => "max",
            Self::Min => "min",
            Self::Ult => "ult",
            Self::Ule => "ule",
            Self::Ugt => "ugt",
            Self::Uge => "uge",
            Self::StringSize => "string.size",
            Self::StringAddress => "string.address",
            Self::DtypeToUi8 => "dtype.to_ui8",
            Self::DtypeFromUi8 => "dtype.from_ui8",
            Self::PointerToIndex => "pointer_to_index",
            Self::Offset => "offset",
        }
    }

    /// The operation spelled `mnemonic`.
    pub fn from_mnemonic(mnemonic: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|op| op.mnemonic() == mnemonic)
    }
}

/// A `#pop.fmf<flags>` fast-math attribute, upstream's
/// `POP_FastmathFlagsAttr` over a `FastmathFlags` set.
///
/// The `fastmathFlags` property of `pop.add`, `pop.sub`, `pop.mul`,
/// `pop.fma`, and `pop.cast` holds it: one flag (`#pop.fmf<contract>`),
/// `none`, `fast` (every flag), or several joined by `|`
/// (`#pop.fmf<nnan | ninf>`).
///
/// A flag permits, never requires, a relaxed result, so the VM's exact
/// arithmetic implements every set; a native backend writes it on the LLVM
/// instruction the op lowers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FastMathFlags(u8);

impl FastMathFlags {
    pub const NONE: Self = Self(0);
    pub const NNAN: Self = Self(1);
    pub const NINF: Self = Self(1 << 1);
    pub const NSZ: Self = Self(1 << 2);
    pub const ARCP: Self = Self(1 << 3);
    pub const CONTRACT: Self = Self(1 << 4);
    pub const AFN: Self = Self(1 << 5);
    pub const REASSOC: Self = Self(1 << 6);
    pub const FAST: Self = Self((1 << 7) - 1);

    /// The set `attribute` spells (`#pop.fmf<nnan | ninf>`), or `None` when
    /// it is not a `#pop.fmf<…>` attribute of admitted flags.
    pub fn parse(attribute: &str) -> Option<Self> {
        attribute
            .strip_prefix(FASTMATH_ATTRIBUTE_PREFIX)?
            .strip_suffix('>')?
            .split('|')
            .try_fold(Self::NONE, |set, name| {
                let flag = match name.trim() {
                    "none" => Self::NONE,
                    "fast" => Self::FAST,
                    "nnan" => Self::NNAN,
                    "ninf" => Self::NINF,
                    "nsz" => Self::NSZ,
                    "arcp" => Self::ARCP,
                    "contract" => Self::CONTRACT,
                    "afn" => Self::AFN,
                    "reassoc" => Self::REASSOC,
                    _ => return None,
                };
                Some(Self(set.0 | flag.0))
            })
    }

    /// Whether every flag of `other` is in the set.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

/// One of upstream's ops over a `!kgen.pointer` or a `!lit.ref`, which the
/// bodies of its `struct Pointer` are written in.
///
/// `lit.ref.to_pointer` and `lit.ref.from_pointer` retype one address
/// between a `!lit.ref` and a `!kgen.pointer`, `pop.pointer.bitcast` retypes
/// a `!kgen.pointer`'s element, `pop.offset` moves it by an `index` count of
/// elements, `pop.pointer_to_index` reads its address as an `index`, and
/// `pop.load` and `pop.store` read and write the register-passable element
/// it addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum PointerOp {
    LitRefToPointer,
    LitRefFromPointer,
    Bitcast,
    Offset,
    PointerToIndex,
    Load,
    Store,
}

impl PointerOp {
    /// Every operation, in declaration order.
    pub const ALL: [Self; 7] = [
        Self::LitRefToPointer,
        Self::LitRefFromPointer,
        Self::Bitcast,
        Self::Offset,
        Self::PointerToIndex,
        Self::Load,
        Self::Store,
    ];

    /// The op spelled `name`, if it is one of these.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|op| op.name() == name)
    }

    /// The upstream spelling of this operation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::LitRefToPointer => "lit.ref.to_pointer",
            Self::LitRefFromPointer => "lit.ref.from_pointer",
            Self::Bitcast => "pop.pointer.bitcast",
            Self::Offset => "pop.offset",
            Self::PointerToIndex => "pop.pointer_to_index",
            Self::Load => "pop.load",
            Self::Store => "pop.store",
        }
    }

    /// The number of operands the op takes.
    pub const fn arity(self) -> usize {
        match self {
            Self::Offset | Self::Store => 2,
            _ => 1,
        }
    }

    /// The attributes the op holds, each paired with whether its verifier
    /// requires it: `_type` names a result type, `name` a `!lit.ref`'s
    /// debug name, `alignment` an `index`, the memory flags an `i1`, and
    /// an atomic access's `ordering` and `syncscope` its
    /// `#pop.atomic_ordering<…>` and `!kgen.string`.
    pub const fn attributes(self) -> &'static [(&'static str, bool)] {
        match self {
            Self::LitRefFromPointer => &[("_type", true), ("name", true)],
            Self::Bitcast => &[("_type", true)],
            Self::Load => &[
                ("alignment", false),
                ("isInvariant", true),
                ("isNonTemporal", true),
                ("isVolatile", true),
                ("ordering", false),
                ("syncscope", false),
            ],
            Self::Store => &[
                ("alignment", false),
                ("isNonTemporal", true),
                ("isVolatile", true),
                ("ordering", false),
                ("syncscope", false),
            ],
            Self::LitRefToPointer | Self::Offset | Self::PointerToIndex => &[],
        }
    }
}

/// A `#pop.atomic_ordering<…>` attribute: the memory ordering of an
/// atomic `pop` op, upstream's `Ordering.__mlir_attr()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum AtomicOrdering {
    NotAtomic,
    Unordered,
    Monotonic,
    Acquire,
    Release,
    AcqRel,
    SeqCst,
}

impl AtomicOrdering {
    /// Every ordering, weakest first.
    pub const ALL: [Self; 7] = [
        Self::NotAtomic,
        Self::Unordered,
        Self::Monotonic,
        Self::Acquire,
        Self::Release,
        Self::AcqRel,
        Self::SeqCst,
    ];

    /// The ordering the attribute `#pop.atomic_ordering<mnemonic>` names.
    pub fn parse(attribute: &str) -> Option<Self> {
        let mnemonic = attribute
            .strip_prefix(ATOMIC_ORDERING_ATTRIBUTE_PREFIX)?
            .strip_suffix('>')?;
        Self::ALL
            .into_iter()
            .find(|ordering| ordering.mnemonic() == mnemonic)
    }

    /// The attribute's mnemonic (`seq_cst`).
    pub const fn mnemonic(self) -> &'static str {
        match self {
            Self::NotAtomic => "not_atomic",
            Self::Unordered => "unordered",
            Self::Monotonic => "monotonic",
            Self::Acquire => "acquire",
            Self::Release => "release",
            Self::AcqRel => "acq_rel",
            Self::SeqCst => "seq_cst",
        }
    }
}

/// The spelling every `#pop.atomic_ordering<…>` attribute starts with.
pub const ATOMIC_ORDERING_ATTRIBUTE_PREFIX: &str = "#pop.atomic_ordering<";

/// A `pop.atomic.rmw`'s `bin_op` attribute (`#pop.bin_op<add>`): how the
/// op combines the held value with its operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum AtomicBinOp {
    Xchg,
    Add,
    Sub,
    Max,
    Min,
}

impl AtomicBinOp {
    /// Every combination, in declaration order.
    pub const ALL: [Self; 5] = [Self::Xchg, Self::Add, Self::Sub, Self::Max, Self::Min];

    /// The combination the attribute `#pop.bin_op<mnemonic>` names.
    pub fn parse(attribute: &str) -> Option<Self> {
        let mnemonic = attribute.strip_prefix("#pop.bin_op<")?.strip_suffix('>')?;
        Self::ALL.into_iter().find(|op| op.mnemonic() == mnemonic)
    }

    /// The attribute's mnemonic (`add`).
    pub const fn mnemonic(self) -> &'static str {
        match self {
            Self::Xchg => "xchg",
            Self::Add => "add",
            Self::Sub => "sub",
            Self::Max => "max",
            Self::Min => "min",
        }
    }
}

/// One of upstream's atomic `pop` ops, which `std.atomic` is written in.
///
/// They are a `pop.load` or `pop.store` carrying an `ordering`,
/// `pop.atomic.rmw`, `pop.atomic.cmpxchg` (strong, or `weak` and allowed
/// to fail spuriously), and `pop.fence`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum AtomicOp {
    Load,
    Store,
    Rmw(AtomicBinOp),
    Cmpxchg { weak: bool },
    Fence,
}

impl AtomicOp {
    /// The upstream spelling of this operation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Load => "pop.load",
            Self::Store => "pop.store",
            Self::Rmw(_) => "pop.atomic.rmw",
            Self::Cmpxchg { .. } => "pop.atomic.cmpxchg",
            Self::Fence => "pop.fence",
        }
    }

    /// The mnemonic (`rmw.add`, `cmpxchg.weak`).
    pub fn mnemonic(self) -> String {
        match self {
            Self::Load => "load".to_string(),
            Self::Store => "store".to_string(),
            Self::Rmw(op) => format!("rmw.{}", op.mnemonic()),
            Self::Cmpxchg { weak: false } => "cmpxchg".to_string(),
            Self::Cmpxchg { weak: true } => "cmpxchg.weak".to_string(),
            Self::Fence => "fence".to_string(),
        }
    }

    /// The op the mnemonic `mnemonic` names.
    pub fn parse_mnemonic(mnemonic: &str) -> Option<Self> {
        Some(match mnemonic {
            "load" => Self::Load,
            "store" => Self::Store,
            "cmpxchg" => Self::Cmpxchg { weak: false },
            "cmpxchg.weak" => Self::Cmpxchg { weak: true },
            "fence" => Self::Fence,
            _ => Self::Rmw(
                AtomicBinOp::ALL
                    .into_iter()
                    .find(|op| mnemonic.strip_prefix("rmw.") == Some(op.mnemonic()))?,
            ),
        })
    }

    /// The number of value operands the op takes beside its address: a
    /// store's value, an rmw's operand, and a cmpxchg's expected and
    /// desired values.
    pub const fn value_arity(self) -> usize {
        match self {
            Self::Load | Self::Fence => 0,
            Self::Store | Self::Rmw(_) => 1,
            Self::Cmpxchg { .. } => 2,
        }
    }

    /// Why the op refuses `ordering` (a cmpxchg's success ordering) with a
    /// cmpxchg's `failure` ordering, or `None` when it takes them. A load
    /// or store at `not_atomic` is a plain access, which takes no
    /// `syncscope`. The load, store, and fence rules are upstream's
    /// verifiers'; the rmw and cmpxchg rules are LLVM's, which the pin
    /// reaches only in translation.
    pub fn ordering_error(
        self,
        ordering: AtomicOrdering,
        failure: Option<AtomicOrdering>,
        syncscope: bool,
    ) -> Option<String> {
        use AtomicOrdering::{AcqRel, Acquire, Monotonic, NotAtomic, Release, SeqCst, Unordered};
        let name = self.name();
        match self {
            Self::Load | Self::Store => {
                let (kind, valid, invalid) = if self == Self::Load {
                    (
                        "load",
                        "unordered, monotonic, acquire, seq_cst",
                        [Release, AcqRel],
                    )
                } else {
                    (
                        "store",
                        "unordered, monotonic, release, seq_cst",
                        [Acquire, AcqRel],
                    )
                };
                if ordering == NotAtomic {
                    return syncscope.then(|| {
                        format!("'{name}' op cannot specify syncscope without an atomic {kind}")
                    });
                }
                invalid.contains(&ordering).then(|| {
                    format!(
                        "'{name}' op invalid atomic ordering '{}' for {kind} operation. Valid \
                         orderings are: {valid}",
                        ordering.mnemonic()
                    )
                })
            }
            Self::Fence => (!matches!(ordering, Acquire | Release | AcqRel | SeqCst)).then(|| {
                format!(
                    "'{name}' op can be given only acquire, release, acq_rel, and seq_cst \
                     orderings"
                )
            }),
            Self::Rmw(_) => match ordering {
                NotAtomic => Some("atomicrmw instructions must be atomic.".to_string()),
                Unordered => Some("atomicrmw instructions cannot be unordered.".to_string()),
                _ => None,
            },
            Self::Cmpxchg { .. } => {
                let failure = failure.unwrap_or(Monotonic);
                if ordering == NotAtomic || failure == NotAtomic {
                    Some("cmpxchg instructions must be atomic.".to_string())
                } else if ordering == Unordered || failure == Unordered {
                    Some("cmpxchg instructions cannot be unordered.".to_string())
                } else if matches!(failure, Release | AcqRel) {
                    Some("cmpxchg failure ordering cannot include release semantics".to_string())
                } else {
                    None
                }
            }
        }
    }
}

/// One of upstream's `lit.mojo.version.major`, `.minor`, and `.patch` ops.
///
/// Each takes no operands or attributes and folds to that component of the
/// Mojo language version the compilation follows, an `index`
/// ([`MOJO_VERSION`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MojoVersionOp {
    Major,
    Minor,
    Patch,
}

impl MojoVersionOp {
    /// The op spelled `name`, if it is one of the three.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "lit.mojo.version.major" => Some(Self::Major),
            "lit.mojo.version.minor" => Some(Self::Minor),
            "lit.mojo.version.patch" => Some(Self::Patch),
            _ => None,
        }
    }

    /// The version component the op folds to.
    pub const fn value(self) -> i64 {
        let (major, minor, patch) = MOJO_VERSION;
        match self {
            Self::Major => major,
            Self::Minor => minor,
            Self::Patch => patch,
        }
    }
}

/// The Mojo language version Mojito follows, as `(major, minor, patch)`:
/// the pinned build's (`conformance/parity.tsv`'s `reference-version`).
pub const MOJO_VERSION: (i64, i64, i64) = (1, 4, 0);

/// The spelling every `#pop.fmf<flag>` attribute starts with.
pub const FASTMATH_ATTRIBUTE_PREFIX: &str = "#pop.fmf<";

/// Whether `attribute` is a `#pop.fmf<…>` fast-math attribute
/// ([`FastMathFlags::parse`]).
pub fn is_fastmath_attribute(attribute: &str) -> bool {
    FastMathFlags::parse(attribute).is_some()
}

/// One integer lane of `op` over lanes of `dtype`, each held sign- or
/// zero-extended, as upstream's `pop` op computes it, or `None` for a zero
/// divisor (undefined upstream).
///
/// `div` and `rem` truncate toward zero, `abs` wraps (`int8 -128` stays
/// `-128`) and is the identity on an unsigned lane, the rounding ops are
/// the identity, `fma` wraps `a * b + c`, `max` and `min` order the lanes
/// by their signedness, and an unsigned compare reads both lanes'
/// `dtype`-wide bits unsigned and gives 1 or 0.
pub fn pop_int_lane(op: PopOp, dtype: Dtype, lanes: &[i128]) -> Option<i128> {
    let unsigned = |lane: i128| lane & ((1i128 << dtype.bit_width()) - 1);
    let lane = match (op, lanes) {
        (PopOp::Div | PopOp::Rem, [_, 0]) => return None,
        (PopOp::Div, [a, b]) => a.wrapping_div(*b),
        (PopOp::Rem, [a, b]) => a.wrapping_rem(*b),
        (PopOp::Abs, [a]) => a.wrapping_abs(),
        (PopOp::Round | PopOp::Floor | PopOp::Ceil | PopOp::Trunc, [a]) => *a,
        (PopOp::Fma, [a, b, c]) => a.wrapping_mul(*b).wrapping_add(*c),
        (PopOp::Max, [a, b]) => *a.max(b),
        (PopOp::Min, [a, b]) => *a.min(b),
        (PopOp::Ult, [a, b]) => return Some(i128::from(unsigned(*a) < unsigned(*b))),
        (PopOp::Ule, [a, b]) => return Some(i128::from(unsigned(*a) <= unsigned(*b))),
        (PopOp::Ugt, [a, b]) => return Some(i128::from(unsigned(*a) > unsigned(*b))),
        (PopOp::Uge, [a, b]) => return Some(i128::from(unsigned(*a) >= unsigned(*b))),
        _ => return None,
    };
    Some(crate::kgen::param::lane::wrap_lane(dtype, lane))
}

/// One `bool` lane of `op`: `max` is the lanes' or and `min` their and,
/// as over `i1`; `None` for an op `bool` lanes do not take.
pub const fn pop_bool_lane(op: PopOp, a: bool, b: bool) -> Option<bool> {
    match op {
        PopOp::Max => Some(a | b),
        PopOp::Min => Some(a & b),
        _ => None,
    }
}

/// One float lane of `op` over lanes of `dtype`, computed at double
/// precision and rounded once to the lane.
///
/// `rem` is the truncating remainder (`fmod`, exact), `round` rounds half
/// to even, `fma` rounds the fused product-sum once (a `float32` lane
/// fuses at single precision, as `llvm.fma.f32` does), and `max` and `min`
/// are `llvm.maxnum` and `llvm.minnum`: a NaN lane gives the other one,
/// and equal lanes (`0.0` and `-0.0`) give the first.
pub fn pop_float_lane(op: PopOp, dtype: Dtype, lanes: &[f64]) -> Option<f64> {
    let lane = match (op, lanes) {
        (PopOp::Div, [a, b]) => a / b,
        (PopOp::Rem, [a, b]) => a % b,
        (PopOp::Abs, [a]) => a.abs(),
        (PopOp::Round, [a]) => a.round_ties_even(),
        (PopOp::Floor, [a]) => a.floor(),
        (PopOp::Ceil, [a]) => a.ceil(),
        (PopOp::Trunc, [a]) => a.trunc(),
        (PopOp::Fma, [a, b, c]) if dtype == Dtype::Float32 => {
            f64::from((*a as f32).mul_add(*b as f32, *c as f32))
        }
        (PopOp::Fma, [a, b, c]) => a.mul_add(*b, *c),
        (PopOp::Max, [a, b]) if a.is_nan() || b > a => *b,
        (PopOp::Min, [a, b]) if a.is_nan() || b < a => *b,
        (PopOp::Max | PopOp::Min, [a, _]) => *a,
        _ => return None,
    };
    Some(dtype.round_lane(lane))
}

/// One lane of a pure core op's operand or result.
///
/// An integer lane is held sign- or zero-extended as its dtype reads it
/// ([`crate::kgen::param::lane::wrap_lane`]), a float lane at double precision, already
/// rounded to its dtype.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lane {
    Int(i128),
    Float(f64),
    Bool(bool),
}

/// Why a pure core op's evaluator computes no lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneFault {
    /// The op takes no lane of this kind, or names no `pop` op.
    Undefined,
    /// An integer division or remainder by a zero lane, which upstream
    /// leaves undefined: the VM traps, and the folder folds nothing.
    ZeroDivisor,
}

/// One lane of the `binary` op `op` over two lanes of `dtype`: the `pop` op
/// of `SIMD`'s operator body it stands for, as upstream's interpreter
/// computes it.
///
/// Integer `+ - *` wrap, `/` truncates (`pop.div`, wrapping `MIN / -1`),
/// `//` and `%` floor, and a shift masks its amount to the lane width (a
/// logical right shift for an unsigned lane); a zero divisor is
/// [`LaneFault::ZeroDivisor`], since `SIMD.__floordiv__` and `__mod__`
/// mask it before the op. A float lane is computed at double precision and
/// rounded once to the lane: `//` is `pop.floordiv`, the floor of the
/// lane-rounded quotient, and `%` the floored remainder. `bool` lanes take
/// `& | ^`, and `+ - *` as `i1`'s wrapping arithmetic. A comparison is
/// `pop.cmp`, a `bool` lane ([`crate::kgen::param::lane::lane_compare`]), and `**` is no
/// `pop` op.
pub fn binary_lane(op: InfixOp, dtype: Dtype, a: Lane, b: Lane) -> Result<Lane, LaneFault> {
    use crate::kgen::param::lane::lane_compare;
    let is_compare = matches!(
        op,
        InfixOp::Eq | InfixOp::Ne | InfixOp::Lt | InfixOp::Le | InfixOp::Gt | InfixOp::Ge
    );
    let compare = |order: Option<bool>| order.map(Lane::Bool).ok_or(LaneFault::Undefined);
    match (a, b) {
        (Lane::Int(a), Lane::Int(b)) if is_compare => compare(lane_compare(op, a, b)),
        (Lane::Float(a), Lane::Float(b)) if is_compare => compare(lane_compare(op, a, b)),
        (Lane::Bool(a), Lane::Bool(b)) if is_compare => compare(lane_compare(op, a, b)),
        (Lane::Int(a), Lane::Int(b)) => int_binary_lane(op, dtype, a, b).map(Lane::Int),
        (Lane::Float(a), Lane::Float(b)) => float_binary_lane(op, dtype, a, b).map(Lane::Float),
        (Lane::Bool(a), Lane::Bool(b)) => match op {
            InfixOp::BitAnd | InfixOp::Mul => Ok(Lane::Bool(a & b)),
            InfixOp::BitOr => Ok(Lane::Bool(a | b)),
            InfixOp::BitXor | InfixOp::Add | InfixOp::Sub => Ok(Lane::Bool(a ^ b)),
            _ => Err(LaneFault::Undefined),
        },
        _ => Err(LaneFault::Undefined),
    }
}

/// One lane of the `unary` op `op` over a lane of `dtype`.
///
/// `-` is `pop.neg` (an integer lane wraps, a float lane flips its sign), `~` an
/// integer lane's inversion, wrapped, or a `bool` lane's, and `not` a
/// `bool` lane's. `+` names no `pop` op, nor does `-` over `bool` lanes,
/// which `SIMD.__neg__`'s constraint refuses.
pub fn unary_lane(op: PrefixOp, dtype: Dtype, a: Lane) -> Result<Lane, LaneFault> {
    match (op, a) {
        (PrefixOp::Neg, Lane::Int(x)) => Ok(Lane::Int(crate::kgen::param::lane::wrap_lane(
            dtype,
            x.wrapping_neg(),
        ))),
        (PrefixOp::Neg, Lane::Float(x)) => Ok(Lane::Float(-x)),
        (PrefixOp::Invert, Lane::Int(x)) => {
            Ok(Lane::Int(crate::kgen::param::lane::wrap_lane(dtype, !x)))
        }
        (PrefixOp::Invert | PrefixOp::Not, Lane::Bool(x)) => Ok(Lane::Bool(!x)),
        _ => Err(LaneFault::Undefined),
    }
}

/// One lane of `simd.cast`, upstream's `pop.cast`, of a `source` lane to
/// `target`.
///
/// An integer target re-wraps at its width, a float target converts
/// numerically and rounds to the lane, and a float lane converts to an
/// integer one by truncating toward zero (saturating at the 128-bit
/// intermediate) and then wrapping. A conversion between float widths
/// quiets a signaling NaN, as `fpext` and `fptrunc` do. A `bool` lane
/// widens to 0 or 1, and a `bool` target takes the low bit (`trunc` to
/// `i1`) of the integer lane or of the float lane truncated.
pub fn cast_lane(source: Dtype, target: Dtype, a: Lane) -> Lane {
    use crate::kgen::param::lane::wrap_lane;
    match (a, target) {
        (Lane::Int(x), Dtype::Bool) => Lane::Bool(x & 1 != 0),
        (Lane::Float(x), Dtype::Bool) => Lane::Bool((x.trunc() as i128) & 1 != 0),
        (Lane::Bool(x), _) if target.is_float() => Lane::Float(f64::from(u8::from(x))),
        (Lane::Bool(x), Dtype::Bool) => Lane::Bool(x),
        (Lane::Bool(x), _) => Lane::Int(i128::from(x)),
        (Lane::Int(x), _) if target.is_float() => Lane::Float(target.round_lane(x as f64)),
        (Lane::Int(x), _) => Lane::Int(wrap_lane(target, x)),
        (Lane::Float(x), _) if !target.is_float() => {
            Lane::Int(wrap_lane(target, x.trunc() as i128))
        }
        (Lane::Float(x), _) if source == target => Lane::Float(x),
        (Lane::Float(x), _) => Lane::Float(target.round_lane(mojito_common::float::quiet_nan(x))),
    }
}

/// One lane of `simd.make`, upstream's `pop.simd.splat`, from the lane `a`
/// of an element of dtype `element` into a vector of `target`.
///
/// The element is the `!pop.scalar<target>` the op's verifier requires (a
/// mask's a `Bool`), so its lane is the vector's own, [`cast_lane`] to its
/// own dtype. An element of another dtype, or a lane not of the dtype's
/// kind, is [`LaneFault::Undefined`]: a literal reaches the op through its
/// materialization, and another dtype through `pop.cast`.
pub fn splat_lane(element: Dtype, target: Dtype, a: Lane) -> Result<Lane, LaneFault> {
    let of_kind = match a {
        Lane::Int(_) => !target.is_float() && target != Dtype::Bool,
        Lane::Float(_) => target.is_float(),
        Lane::Bool(_) => target == Dtype::Bool,
    };
    (element == target && of_kind)
        .then(|| cast_lane(element, target, a))
        .ok_or(LaneFault::Undefined)
}

fn int_binary_lane(op: InfixOp, dtype: Dtype, a: i128, b: i128) -> Result<i128, LaneFault> {
    let lane = match op {
        InfixOp::Add => a.wrapping_add(b),
        InfixOp::Sub => a.wrapping_sub(b),
        // Two 64-bit lanes can overflow the i128 product; wrapping to the
        // dtype width keeps the wrapped product.
        InfixOp::Mul => a.wrapping_mul(b),
        InfixOp::Div | InfixOp::FloorDiv | InfixOp::Mod if b == 0 => {
            return Err(LaneFault::ZeroDivisor);
        }
        InfixOp::Div => a.wrapping_div(b),
        InfixOp::FloorDiv => {
            let quotient = a.wrapping_div(b);
            if a.wrapping_rem(b) != 0 && ((a < 0) != (b < 0)) {
                quotient - 1
            } else {
                quotient
            }
        }
        InfixOp::Mod => {
            let remainder = a.wrapping_rem(b);
            if remainder != 0 && ((remainder < 0) != (b < 0)) {
                remainder + b
            } else {
                remainder
            }
        }
        InfixOp::BitAnd => a & b,
        InfixOp::BitOr => a | b,
        InfixOp::BitXor => a ^ b,
        InfixOp::Shl | InfixOp::Shr => {
            let amount = (b as u32) & (dtype.bit_width() - 1);
            match op {
                InfixOp::Shl => a << amount,
                _ if dtype.is_unsigned() => ((a as u128) >> amount) as i128,
                _ => a >> amount,
            }
        }
        _ => return Err(LaneFault::Undefined),
    };
    Ok(crate::kgen::param::lane::wrap_lane(dtype, lane))
}

fn float_binary_lane(op: InfixOp, dtype: Dtype, a: f64, b: f64) -> Result<f64, LaneFault> {
    let lane = match op {
        InfixOp::Add => a + b,
        InfixOp::Sub => a - b,
        InfixOp::Mul => a * b,
        InfixOp::Div => a / b,
        InfixOp::FloorDiv => dtype.round_lane(a / b).floor(),
        InfixOp::Mod => b.mul_add(-(a / b).floor(), a),
        _ => return Err(LaneFault::Undefined),
    };
    Ok(dtype.round_lane(lane))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upstream_spellings_parse() {
        for name in [
            "pop.add",
            "pop.sub",
            "pop.mul",
            "pop.div",
            "pop.floordiv",
            "pop.rem",
            "pop.neg",
            "pop.abs",
            "pop.shl",
            "pop.shr",
            "pop.cast",
            "pop.simd.splat",
            "pop.simd.and",
            "pop.simd.or",
            "pop.simd.xor",
            "pop.round",
            "pop.floor",
            "pop.ceil",
            "pop.trunc",
            "pop.fma",
            "pop.max",
            "pop.min",
            "pop.simd.select",
            "pop.simd.extractelement",
            "pop.simd.insertelement",
            "pop.simd.reduce_and",
            "pop.simd.reduce_or",
            "pop.cast_from_builtin",
            "pop.cast_to_builtin",
            "index.add",
            "index.sub",
            "index.mul",
            "index.divs",
            "index.floordivs",
            "index.and",
            "index.shrs",
        ] {
            let op = MlirOp::parse(name, None).expect(name);
            assert_eq!(op.name(), name);
        }
        for predicate in ["eq", "ne", "lt", "le", "gt", "ge"] {
            let attribute = format!("#kgen.cmp_pred<{predicate}>");
            assert!(matches!(
                MlirOp::parse("pop.cmp", Some(&attribute)),
                Ok(MlirOp::PopCmp(_))
            ));
        }
        for predicate in [
            "eq", "ne", "slt", "sle", "sgt", "sge", "ult", "ule", "ugt", "uge",
        ] {
            let attribute = format!("#index.cmp_predicate<{predicate}>");
            assert!(matches!(
                MlirOp::parse("index.cmp", Some(&attribute)),
                Ok(MlirOp::IndexCmp(_))
            ));
        }
        assert!(is_fastmath_attribute("#pop.fmf<fast>"));
        assert_eq!(
            FastMathFlags::parse("#pop.fmf<contract>"),
            Some(FastMathFlags::CONTRACT)
        );
        let set = FastMathFlags::parse("#pop.fmf<nnan | ninf>").expect("a joined set parses");
        assert!(set.contains(FastMathFlags::NNAN) && set.contains(FastMathFlags::NINF));
        assert!(!set.contains(FastMathFlags::NSZ));
        assert_eq!(
            FastMathFlags::parse("#pop.fmf<none>"),
            Some(FastMathFlags::NONE)
        );
        for op in [
            MlirOp::PopAdd,
            MlirOp::PopSub,
            MlirOp::PopMul,
            MlirOp::PopFma,
            MlirOp::PopCast,
        ] {
            assert!(op.takes_fastmath_flags(), "{}", op.name());
        }
        for op in [
            MlirOp::PopDiv,
            MlirOp::PopNeg,
            MlirOp::PopMax,
            MlirOp::IndexAdd,
        ] {
            assert!(!op.takes_fastmath_flags(), "{}", op.name());
        }
    }

    #[test]
    fn spellings_outside_the_subset_do_not_parse() {
        assert_eq!(
            MlirOp::parse("pop.int_literal_convert", None),
            Err(MlirOpError::Unknown)
        );
        assert!(matches!(
            MlirOp::parse("pop.cmp", Some("#kgen.cmp_pred<ult>")),
            Err(MlirOpError::BadPredicate(_))
        ));
        assert_eq!(
            MlirOp::parse("pop.cmp", None),
            Err(MlirOpError::MissingPredicate)
        );
        assert!(matches!(
            MlirOp::parse("pop.cmp", Some("#index.cmp_predicate<slt>")),
            Err(MlirOpError::BadPredicate(_))
        ));
        assert_eq!(
            MlirOp::parse("pop.add", Some("#kgen.cmp_pred<lt>")),
            Err(MlirOpError::UnexpectedPredicate)
        );
        assert!(!is_fastmath_attribute("#pop.fmf<bogus>"));
        assert!(!is_fastmath_attribute("#pop.fmf<nnan, ninf>"));
        assert!(!is_fastmath_attribute("#pop.fmf<nnan | bogus>"));
        assert!(!is_fastmath_attribute("#pop.fmf<>"));
    }

    #[test]
    fn lanes_follow_the_pin() {
        assert_eq!(pop_int_lane(PopOp::Div, Dtype::Int, &[-7, 2]), Some(-3));
        assert_eq!(pop_int_lane(PopOp::Rem, Dtype::Int, &[-7, 2]), Some(-1));
        assert_eq!(pop_int_lane(PopOp::Div, Dtype::UInt8, &[250, 3]), Some(83));
        assert_eq!(pop_int_lane(PopOp::Abs, Dtype::Int8, &[-128]), Some(-128));
        assert_eq!(pop_int_lane(PopOp::Div, Dtype::Int, &[1, 0]), None);
        assert_eq!(
            pop_float_lane(PopOp::Rem, Dtype::Float32, &[-7.5, 2.0]),
            Some(-1.5)
        );
        assert_eq!(
            pop_float_lane(PopOp::Round, Dtype::Float64, &[2.5]),
            Some(2.0)
        );
        assert_eq!(
            pop_float_lane(PopOp::Round, Dtype::Float64, &[-2.5]),
            Some(-2.0)
        );
        assert_eq!(
            pop_int_lane(PopOp::Max, Dtype::UInt8, &[200, 100]),
            Some(200)
        );
        assert_eq!(
            pop_int_lane(PopOp::Min, Dtype::Int8, &[-100, 100]),
            Some(-100)
        );
        assert_eq!(pop_int_lane(PopOp::Ult, Dtype::Int, &[-1, 3]), Some(0));
        assert_eq!(pop_int_lane(PopOp::Ugt, Dtype::Int, &[-1, 3]), Some(1));
        assert_eq!(
            pop_float_lane(PopOp::Max, Dtype::Float64, &[f64::NAN, 1.0]),
            Some(1.0)
        );
        assert_eq!(
            pop_float_lane(PopOp::Min, Dtype::Float64, &[2.0, f64::NAN]),
            Some(2.0)
        );
        assert_eq!(pop_bool_lane(PopOp::Max, true, false), Some(true));
    }

    #[test]
    fn pure_op_lanes_follow_the_pop_semantics() {
        let int = Lane::Int;
        assert_eq!(
            binary_lane(InfixOp::Add, Dtype::UInt8, int(250), int(10)),
            Ok(int(4))
        );
        assert_eq!(
            binary_lane(InfixOp::FloorDiv, Dtype::Int8, int(-7), int(2)),
            Ok(int(-4))
        );
        assert_eq!(
            binary_lane(InfixOp::Mod, Dtype::Int8, int(-7), int(2)),
            Ok(int(1))
        );
        assert_eq!(
            binary_lane(InfixOp::FloorDiv, Dtype::Int8, int(-128), int(-1)),
            Ok(int(-128))
        );
        assert_eq!(
            binary_lane(InfixOp::FloorDiv, Dtype::UInt8, int(7), int(0)),
            Err(LaneFault::ZeroDivisor)
        );
        assert_eq!(
            binary_lane(InfixOp::Shl, Dtype::UInt8, int(1), int(9)),
            Ok(int(2))
        );
        assert_eq!(
            binary_lane(InfixOp::Shr, Dtype::UInt8, int(255), int(4)),
            Ok(int(15))
        );
        assert_eq!(
            binary_lane(InfixOp::Pow, Dtype::Int8, int(2), int(2)),
            Err(LaneFault::Undefined)
        );
        assert_eq!(
            binary_lane(
                InfixOp::Add,
                Dtype::Float32,
                Lane::Float(f64::from(0.1f32)),
                Lane::Float(f64::from(0.2f32))
            ),
            Ok(Lane::Float(f64::from(0.1f32 + 0.2f32)))
        );
        assert_eq!(
            binary_lane(
                InfixOp::FloorDiv,
                Dtype::Float32,
                Lane::Float(7.5),
                Lane::Float(2.0)
            ),
            Ok(Lane::Float(3.0))
        );
        let nan = Lane::Float(f64::NAN);
        assert_eq!(
            binary_lane(InfixOp::Eq, Dtype::Float64, nan, nan),
            Ok(Lane::Bool(false))
        );
        assert_eq!(
            binary_lane(InfixOp::Ne, Dtype::Float64, nan, nan),
            Ok(Lane::Bool(true))
        );
        let bit = Lane::Bool;
        assert_eq!(
            binary_lane(InfixOp::Lt, Dtype::Bool, bit(false), bit(true)),
            Ok(bit(true))
        );
        assert_eq!(
            binary_lane(InfixOp::Add, Dtype::Bool, bit(true), bit(true)),
            Ok(bit(false))
        );
        assert_eq!(
            binary_lane(InfixOp::Div, Dtype::Bool, bit(true), bit(true)),
            Err(LaneFault::Undefined)
        );
        assert_eq!(
            unary_lane(PrefixOp::Neg, Dtype::Int8, int(-128)),
            Ok(int(-128))
        );
        assert_eq!(
            unary_lane(PrefixOp::Invert, Dtype::UInt8, int(0)),
            Ok(int(255))
        );
        assert_eq!(
            unary_lane(PrefixOp::Not, Dtype::Bool, bit(true)),
            Ok(bit(false))
        );
        assert_eq!(
            unary_lane(PrefixOp::Neg, Dtype::Bool, bit(true)),
            Err(LaneFault::Undefined)
        );
        assert_eq!(cast_lane(Dtype::Int, Dtype::UInt8, int(300)), int(44));
        assert_eq!(
            cast_lane(Dtype::Float64, Dtype::Int8, Lane::Float(-7.9)),
            int(-7)
        );
        assert_eq!(cast_lane(Dtype::Int, Dtype::Bool, int(6)), bit(false));
        assert_eq!(
            cast_lane(Dtype::Bool, Dtype::Float32, bit(true)),
            Lane::Float(1.0)
        );
        assert_eq!(splat_lane(Dtype::UInt8, Dtype::UInt8, int(7)), Ok(int(7)));
        assert_eq!(
            splat_lane(Dtype::Float32, Dtype::Float32, Lane::Float(0.5)),
            Ok(Lane::Float(0.5))
        );
        assert_eq!(
            splat_lane(Dtype::Bool, Dtype::Bool, bit(true)),
            Ok(bit(true))
        );
        assert_eq!(
            splat_lane(Dtype::Int32, Dtype::Float32, int(1)),
            Err(LaneFault::Undefined)
        );
        assert_eq!(
            splat_lane(Dtype::Float32, Dtype::Float32, int(1)),
            Err(LaneFault::Undefined)
        );
    }

    #[test]
    fn atomic_orderings_parse_from_their_attributes() {
        for ordering in AtomicOrdering::ALL {
            let attribute = format!("#pop.atomic_ordering<{}>", ordering.mnemonic());
            assert_eq!(AtomicOrdering::parse(&attribute), Some(ordering));
        }
        assert_eq!(AtomicOrdering::parse("#pop.atomic_ordering<weak>"), None);
        assert_eq!(
            AtomicBinOp::parse("#pop.bin_op<max>"),
            Some(AtomicBinOp::Max)
        );
        assert_eq!(AtomicBinOp::parse("#pop.bin_op<mul>"), None);
        for op in [
            AtomicOp::Load,
            AtomicOp::Store,
            AtomicOp::Rmw(AtomicBinOp::Sub),
            AtomicOp::Cmpxchg { weak: true },
            AtomicOp::Fence,
        ] {
            assert_eq!(AtomicOp::parse_mnemonic(&op.mnemonic()), Some(op));
        }
    }

    #[test]
    fn atomic_ordering_rules_follow_the_verifiers() {
        use AtomicOrdering::{AcqRel, Acquire, Monotonic, NotAtomic, Release, SeqCst, Unordered};
        let error = |op: AtomicOp, ordering, failure| op.ordering_error(ordering, failure, true);
        assert_eq!(
            error(AtomicOp::Load, Release, None).as_deref(),
            Some(
                "'pop.load' op invalid atomic ordering 'release' for load operation. Valid \
                 orderings are: unordered, monotonic, acquire, seq_cst"
            )
        );
        assert_eq!(
            error(AtomicOp::Store, Acquire, None).as_deref(),
            Some(
                "'pop.store' op invalid atomic ordering 'acquire' for store operation. Valid \
                 orderings are: unordered, monotonic, release, seq_cst"
            )
        );
        assert_eq!(
            error(AtomicOp::Load, NotAtomic, None).as_deref(),
            Some("'pop.load' op cannot specify syncscope without an atomic load")
        );
        assert_eq!(AtomicOp::Load.ordering_error(NotAtomic, None, false), None);
        assert!(error(AtomicOp::Fence, Monotonic, None).is_some());
        assert_eq!(error(AtomicOp::Fence, AcqRel, None), None);
        let rmw = AtomicOp::Rmw(AtomicBinOp::Add);
        assert_eq!(
            error(rmw, Unordered, None).as_deref(),
            Some("atomicrmw instructions cannot be unordered.")
        );
        assert_eq!(
            error(rmw, NotAtomic, None).as_deref(),
            Some("atomicrmw instructions must be atomic.")
        );
        assert_eq!(error(rmw, Monotonic, None), None);
        let cmpxchg = AtomicOp::Cmpxchg { weak: false };
        assert_eq!(
            error(cmpxchg, SeqCst, Some(Release)).as_deref(),
            Some("cmpxchg failure ordering cannot include release semantics")
        );
        assert_eq!(error(cmpxchg, SeqCst, Some(Acquire)), None);
        assert!(error(cmpxchg, NotAtomic, Some(Monotonic)).is_some());
    }
}
