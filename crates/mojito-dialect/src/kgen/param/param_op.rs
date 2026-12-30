//! The opcodes of a parameter expression, upstream's `POC` enumeration of
//! `#kgen.param.expr`.

use mojito_ast::ast::InfixOp;

/// The primitive operators. An enum case does not make a source operation
/// supported: arity and operand domains are checked per opcode.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum ParamOp {
    Add,
    Mul,
    /// Unary `-` on a symbolic operand; an opaque atom, as the pin keeps it.
    Neg,
    /// Subtraction outside the integer domains, where no rewrite applies.
    Sub,
    Div,
    FloorDiv,
    Mod,
    /// The deferred power of an unresolved base or exponent. It is never
    /// expanded: the pin does not equate `n ** 2` with `n * n`.
    Pow,
    Shl,
    Shr,
    BitAnd,
    BitOr,
    BitXor,
    Eq,
    Lt,
    Le,
    BoolAnd,
    BoolOr,
    BoolXor,
    Cond,
    /// `pop.cast_to_builtin`, `Int.__mlir_index__()`: an `Int` as the
    /// `index` it stores. A ring isomorphism on the canonical polynomial, as
    /// the pin folds it: the cast of a sum or product is the sum or product
    /// of the casts, so only an atom is ever cast. At the `bool` pair,
    /// `Bool.__mlir_i1__()`, a `Bool`'s `!kgen.scalar<bool>` storage as the
    /// `i1` it holds.
    CastToBuiltin,
    /// `pop.cast_from_builtin`, `Int(mlir_value=i)`: an `index` as the `Int`
    /// whose storage it is, or an `i1` as a `Bool`'s storage;
    /// [`Self::CastToBuiltin`]'s inverse.
    CastFromBuiltin,
    /// KGEN's `data_to_str`: the `!kgen.string` whose text is the bytes a
    /// compile-time string view addresses, then those of each view in a
    /// list, concatenated (upstream's `_get_kgen_string`).
    DataToStr,
    /// `#pop.string_concat`: the `!kgen.string` of two `!kgen.string`s'
    /// texts, the left's first (upstream's `StringLiteral.__add__`).
    StringConcat,
    /// `pop.string.size`: the byte length of a `!kgen.string`, as an
    /// `Int`'s `!kgen.scalar<index>` storage (upstream's
    /// `StringLiteral.byte_length`).
    StringSize,
    /// `pop.string.address`: the address of a `!kgen.string`'s
    /// nul-terminated bytes, which live for the whole program (upstream's
    /// `StringLiteral.ptr`).
    StringAddress,
    /// `pop.simd.splat`: a one-lane value across every lane of the
    /// `!kgen.simd` storage type its first operand names, a type shape
    /// (upstream's `_type=`); the node is a value of that storage.
    SimdSplat,
    /// `pop.cast`: a one-lane value converted to the one-lane `!kgen.simd`
    /// storage type its first operand names, a type shape.
    Cast,
    /// KGEN's `target_get_field`: the field of a `!kgen.target` its second
    /// operand names, a `!kgen.string` ([`KgenTarget::field`](super::target::KgenTarget::field)).
    TargetGetField,
    /// KGEN's `target_has_feature`: whether a `!kgen.target`'s feature list
    /// enables the feature its second operand names, a `!kgen.string`
    /// ([`KgenTarget::has_feature`](super::target::KgenTarget::has_feature)).
    TargetHasFeature,
    /// KGEN's `get_env`: the compile-time define its operand names, a
    /// `!kgen.string`, read at the operator's type: whether it is defined (an
    /// `i1`), or its value as a `!kgen.string` or an `index`, which fails over
    /// an undefined name.
    GetEnv,
    /// `pop.dtype.to_ui8`: a `!kgen.dtype`'s code, the builtin `ui8`
    /// (upstream's `DType._as_ui8`), whose mask bits `DType`'s builtin
    /// predicates test. The checker builds it where a folded builtin body
    /// spells the op.
    DtypeToUi8,
    /// `pop.dtype.from_ui8`: the `!kgen.dtype` a builtin `ui8` code names
    /// (upstream's `DType._from_ui8`); a code no member has fails to fold.
    DtypeFromUi8,
    /// KGEN's `store_to_mem`: a reference to its operand stored in
    /// compile-time memory, which a compile-time call passes at a `ref`
    /// parameter, as upstream's `apply` does (`apply(f, store_to_mem(v))`).
    /// Over a constant it is the frozen reference
    /// ([`PayloadValue::StoreToMem`](super::value::PayloadValue)).
    StoreToMem,
    /// KGEN's `load_from_mem`: the value its operand, a reference into
    /// compile-time memory, designates, which reads a compile-time call's
    /// reference result where a value stands (`load_from_mem l[0]`). Over
    /// a frozen reference it is the referent.
    LoadFromMem,
    /// `#pop.int_literal_convert<v> : T`: a `!pop.int_literal`, the second
    /// operand, converted into every lane of the `!kgen.simd` storage type
    /// the first operand names, a type shape as [`ParamOp::SimdSplat`]'s is
    /// (upstream's `SIMD.__init__(IntLiteral)`, and
    /// `IntLiteral.__mlir_index__` at `!kgen.scalar<index>`). A lane wraps
    /// to its dtype, and a `bool` lane is whether the literal is nonzero
    /// ([`CtLane::of_int_literal`](super::lane::CtLane::of_int_literal)).
    IntLiteralConvert,
    /// `#pop<float_literal_convert<v>> : T`: a `!pop.float_literal`, the
    /// second operand, rounded once into every lane of the float
    /// `!kgen.simd` storage type the first operand names (upstream's
    /// `SIMD.__init__(FloatLiteral)`).
    FloatLiteralConvert,
    /// `#pop<int_to_float_literal>`: a `!pop.int_literal` as the
    /// `!pop.float_literal` of the same value (upstream's implicit
    /// `FloatLiteral` initializer from an `IntLiteral`).
    IntToFloatLiteral,
    /// `#pop<float_to_int_literal>`: a `!pop.float_literal` truncated toward
    /// zero to a `!pop.int_literal` (upstream's
    /// `FloatLiteral.__int_literal__`).
    FloatToIntLiteral,
    /// `#pop<float_literal_isa<nan>>`: whether a `!pop.float_literal` is
    /// not a number, an `i1`.
    FloatLiteralIsNan,
    /// `#pop<float_literal_isa<neg_zero>>`: whether a `!pop.float_literal`
    /// is negative zero, an `i1`.
    FloatLiteralIsNegZero,
    /// `#pop<float_literal_isa<normal>>`: whether a `!pop.float_literal` is
    /// no special value (neither not a number, an infinity, nor negative
    /// zero), an `i1`.
    FloatLiteralIsNormal,
    /// `pop.cmp` at `#kgen.cmp_pred<eq>`: the `bool` `!kgen.simd` mask of
    /// two storages of one `!kgen.simd` type, compared lane by lane
    /// (upstream's `SIMD.eq` body). Its operands are ordered, as equality
    /// commutes.
    SimdCmpEq,
    /// `pop.cmp` at `#kgen.cmp_pred<ne>`, [`Self::SimdCmpEq`]'s
    /// complement, which a NaN lane satisfies; operands ordered.
    SimdCmpNe,
    /// `pop.cmp` at `#kgen.cmp_pred<lt>`, the lanes' own ordering; `gt`
    /// is this predicate over the swapped operands.
    SimdCmpLt,
    /// `pop.cmp` at `#kgen.cmp_pred<le>`; `ge` is this predicate over the
    /// swapped operands.
    SimdCmpLe,
    /// `pop.simd.reduce_and` over a `bool` mask: whether every lane is set,
    /// a `!kgen.scalar<bool>` that `Bool(mlir_value=…)` creates its `Bool`
    /// from.
    SimdReduceAnd,
    /// `pop.simd.reduce_or` over a `bool` mask: whether some lane is set.
    /// Over one lane it is [`Self::SimdReduceAnd`], its canonical spelling.
    SimdReduceOr,
    /// `kgen.rebind` of a parameter value, upstream's
    /// `#kgen.param.expr<rebind, x> : T`: `x` itself once it is a value at
    /// `T`, and otherwise a node at `T`, which the instance that closes it
    /// judges as a `rebind` it inlines.
    Rebind,
    /// `#pop.variadic_to_array<:!kgen.param_list<T> list>`, over the
    /// element type `T` and `list`: the `!pop.array<n, T>` of the list's
    /// `n` values, in order (upstream's `POP_VariadicToArrayAttr`, which
    /// `ParameterList.get_span` maps into a `global_constant`).
    VariadicToArray,
    /// KGEN's `apply`: the compile-time application of its first operand, a
    /// function symbol, to the others. The elaborator runs it.
    Apply,
    /// KGEN's `current_target`: the compilation's `!kgen.target`, which the
    /// elaborator answers.
    CurrentTarget,
    /// KGEN's `get_sizeof`: the size of the type its first operand is, under
    /// the target its second is, an `index` the elaborator answers.
    GetSizeOf,
    /// KGEN's `get_alignof`: the alignment of a type, as [`Self::GetSizeOf`]
    /// its size.
    GetAlignOf,
}

impl ParamOp {
    /// The stable spelling used by canonical text.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Mul => "mul",
            Self::Neg => "neg",
            Self::Sub => "sub",
            Self::Div => "div",
            Self::FloorDiv => "floordiv",
            Self::Mod => "mod",
            Self::Pow => "pow",
            Self::Shl => "shl",
            Self::Shr => "shr",
            Self::BitAnd => "and",
            Self::BitOr => "or",
            Self::BitXor => "xor",
            Self::Eq => "eq",
            Self::Lt => "lt",
            Self::Le => "le",
            Self::BoolAnd => "bool_and",
            Self::BoolOr => "bool_or",
            Self::BoolXor => "bool_xor",
            Self::Cond => "cond",
            Self::CastToBuiltin => "cast_to_builtin",
            Self::CastFromBuiltin => "cast_from_builtin",
            Self::DataToStr => "data_to_str",
            Self::StringConcat => "string_concat",
            Self::StringSize => "string_size",
            Self::StringAddress => "string_address",
            Self::SimdSplat => "simd_splat",
            Self::Cast => "cast",
            Self::TargetGetField => "target_get_field",
            Self::TargetHasFeature => "target_has_feature",
            Self::GetEnv => "get_env",
            Self::DtypeToUi8 => "dtype_to_ui8",
            Self::DtypeFromUi8 => "dtype_from_ui8",
            Self::StoreToMem => "store_to_mem",
            Self::LoadFromMem => "load_from_mem",
            Self::IntLiteralConvert => "int_literal_convert",
            Self::FloatLiteralConvert => "float_literal_convert",
            Self::IntToFloatLiteral => "int_to_float_literal",
            Self::FloatToIntLiteral => "float_to_int_literal",
            Self::FloatLiteralIsNan => "float_literal_isa_nan",
            Self::FloatLiteralIsNegZero => "float_literal_isa_neg_zero",
            Self::FloatLiteralIsNormal => "float_literal_isa_normal",
            Self::SimdCmpEq => "simd_cmp_eq",
            Self::SimdCmpNe => "simd_cmp_ne",
            Self::SimdCmpLt => "simd_cmp_lt",
            Self::SimdCmpLe => "simd_cmp_le",
            Self::SimdReduceAnd => "simd_reduce_and",
            Self::SimdReduceOr => "simd_reduce_or",
            Self::Rebind => "rebind",
            Self::VariadicToArray => "variadic_to_array",
            Self::Apply => "apply",
            Self::CurrentTarget => "current_target",
            Self::GetSizeOf => "get_sizeof",
            Self::GetAlignOf => "get_alignof",
        }
    }

    /// How tightly source binds the operator; an operand binding less is
    /// parenthesized.
    pub const fn precedence(self) -> u8 {
        match self {
            Self::Cond => 1,
            Self::BoolOr => 2,
            Self::BoolAnd => 3,
            Self::BoolXor => 4,
            Self::Eq | Self::Lt | Self::Le => 5,
            Self::BitOr => 6,
            Self::BitXor => 7,
            Self::BitAnd => 8,
            Self::Shl | Self::Shr => 9,
            Self::Add | Self::Sub => 10,
            Self::Mul | Self::Div | Self::FloorDiv | Self::Mod => 11,
            Self::Neg => 12,
            Self::Pow => 13,
            Self::CastToBuiltin
            | Self::CastFromBuiltin
            | Self::DataToStr
            | Self::StringConcat
            | Self::StringSize
            | Self::StringAddress
            | Self::SimdSplat
            | Self::Cast
            | Self::TargetGetField
            | Self::TargetHasFeature
            | Self::GetEnv
            | Self::DtypeToUi8
            | Self::DtypeFromUi8
            | Self::StoreToMem
            | Self::LoadFromMem
            | Self::IntLiteralConvert
            | Self::FloatLiteralConvert
            | Self::IntToFloatLiteral
            | Self::FloatToIntLiteral
            | Self::FloatLiteralIsNan
            | Self::FloatLiteralIsNegZero
            | Self::FloatLiteralIsNormal
            | Self::SimdCmpEq
            | Self::SimdCmpNe
            | Self::SimdCmpLt
            | Self::SimdCmpLe
            | Self::SimdReduceAnd
            | Self::SimdReduceOr
            | Self::Rebind
            | Self::VariadicToArray
            | Self::Apply
            | Self::CurrentTarget
            | Self::GetSizeOf
            | Self::GetAlignOf => 14,
        }
    }

    /// The operator, or the name of the call, source spells it with.
    pub const fn source_operator(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::FloorDiv => "//",
            Self::Mod => "%",
            Self::Pow => "**",
            Self::Shl => "<<",
            Self::Shr => ">>",
            Self::BitAnd => "&",
            Self::BitOr => "|",
            Self::BitXor | Self::BoolXor => "^",
            Self::Eq => "==",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::BoolAnd => "and",
            Self::BoolOr => "or",
            Self::Neg => "-",
            Self::Cond => "if",
            Self::CastToBuiltin => ".__mlir_index__()",
            Self::CastFromBuiltin => Self::CastFromBuiltin.name(),
            Self::DataToStr => "data_to_str",
            Self::StringConcat => "pop.string_concat",
            Self::StringSize => "pop.string.size",
            Self::StringAddress => "pop.string.address",
            Self::SimdSplat => "pop.simd.splat",
            Self::Cast => "pop.cast",
            Self::TargetGetField => "target_get_field",
            Self::TargetHasFeature => "target_has_feature",
            Self::GetEnv => "get_env",
            Self::DtypeToUi8 => "pop.dtype.to_ui8",
            Self::DtypeFromUi8 => "pop.dtype.from_ui8",
            Self::StoreToMem => "store_to_mem",
            Self::LoadFromMem => "load_from_mem",
            Self::IntLiteralConvert => "pop.int_literal_convert",
            Self::FloatLiteralConvert => "pop.float_literal_convert",
            Self::IntToFloatLiteral => "pop.int_to_float_literal",
            Self::FloatToIntLiteral => "pop.float_to_int_literal",
            Self::FloatLiteralIsNan => "pop.float_literal_isa<nan>",
            Self::FloatLiteralIsNegZero => "pop.float_literal_isa<neg_zero>",
            Self::FloatLiteralIsNormal => "pop.float_literal_isa<normal>",
            Self::SimdCmpEq => "eq",
            Self::SimdCmpNe => "ne",
            Self::SimdCmpLt => "lt",
            Self::SimdCmpLe => "le",
            Self::SimdReduceAnd => "reduce_and",
            Self::SimdReduceOr => "reduce_or",
            Self::Rebind => "rebind",
            Self::VariadicToArray => "pop.variadic_to_array",
            Self::Apply => "apply",
            Self::CurrentTarget => "kgen.current_target",
            Self::GetSizeOf => "kgen.get_sizeof",
            Self::GetAlignOf => "kgen.get_alignof",
        }
    }

    /// The inverse of [`Self::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|op| op.name() == name)
    }

    /// Whether this operator is an opaque atom of the canonical polynomial:
    /// it has no algebra, and type identity never re-folds it.
    pub const fn is_atom(self) -> bool {
        matches!(
            self,
            Self::Neg
                | Self::Sub
                | Self::Div
                | Self::FloorDiv
                | Self::Mod
                | Self::Pow
                | Self::Shl
                | Self::Shr
                | Self::BitAnd
                | Self::BitOr
                | Self::BitXor
        )
    }

    /// Whether the pin keeps this operator's application unfolded over
    /// constants: its `SIMD` dunder (`__floordiv__`, `__mod__`, `__pow__`)
    /// is not `@always_inline("builtin")`, so a type argument or a `where`
    /// clause holds the call. Every other atom is a builtin `pop` op, which
    /// the pin simplifies.
    pub const fn is_unfolded_call(self) -> bool {
        matches!(self, Self::FloorDiv | Self::Mod | Self::Pow)
    }

    /// Whether this is a lane-wise arithmetic `pop` op (`pop.add`,
    /// `pop.neg`, `pop.and`, …), which also takes a `SIMD`'s
    /// `!kgen.simd` storage and computes what the operator over the
    /// vectors does. A comparison is not one: `pop.cmp` gives a lane mask
    /// ([`Self::SimdCmpLt`]).
    pub const fn is_lane_arithmetic(self) -> bool {
        matches!(
            self,
            Self::Add
                | Self::Mul
                | Self::Sub
                | Self::Neg
                | Self::Div
                | Self::FloorDiv
                | Self::Mod
                | Self::Shl
                | Self::Shr
                | Self::BitAnd
                | Self::BitOr
                | Self::BitXor
        )
    }

    /// Whether the operator's type is given to it, its operands not deciding
    /// it.
    pub const fn is_typed_apart(self) -> bool {
        matches!(self, Self::Rebind | Self::GetEnv) || self.is_elaborated()
    }

    /// Whether the elaborator answers this operator, which no constructor
    /// folds: a compile-time call, or a question about the target.
    pub const fn is_elaborated(self) -> bool {
        matches!(
            self,
            Self::Apply | Self::CurrentTarget | Self::GetSizeOf | Self::GetAlignOf
        )
    }

    /// Whether evaluation can fail on well-typed operands.
    pub const fn is_partial(self) -> bool {
        matches!(
            self,
            Self::Div | Self::FloorDiv | Self::Mod | Self::Pow | Self::Shl | Self::Shr
        )
    }

    /// Every operator.
    pub const ALL: [Self; 54] = [
        Self::Add,
        Self::Mul,
        Self::Neg,
        Self::Sub,
        Self::Div,
        Self::FloorDiv,
        Self::Mod,
        Self::Pow,
        Self::Shl,
        Self::Shr,
        Self::BitAnd,
        Self::BitOr,
        Self::BitXor,
        Self::Eq,
        Self::Lt,
        Self::Le,
        Self::BoolAnd,
        Self::BoolOr,
        Self::BoolXor,
        Self::Cond,
        Self::CastToBuiltin,
        Self::CastFromBuiltin,
        Self::DataToStr,
        Self::StringConcat,
        Self::StringSize,
        Self::StringAddress,
        Self::SimdSplat,
        Self::Cast,
        Self::TargetGetField,
        Self::TargetHasFeature,
        Self::GetEnv,
        Self::DtypeToUi8,
        Self::DtypeFromUi8,
        Self::StoreToMem,
        Self::LoadFromMem,
        Self::IntLiteralConvert,
        Self::FloatLiteralConvert,
        Self::IntToFloatLiteral,
        Self::FloatToIntLiteral,
        Self::FloatLiteralIsNan,
        Self::FloatLiteralIsNegZero,
        Self::FloatLiteralIsNormal,
        Self::SimdCmpEq,
        Self::SimdCmpNe,
        Self::SimdCmpLt,
        Self::SimdCmpLe,
        Self::SimdReduceAnd,
        Self::SimdReduceOr,
        Self::Rebind,
        Self::VariadicToArray,
        Self::Apply,
        Self::CurrentTarget,
        Self::GetSizeOf,
        Self::GetAlignOf,
    ];

    /// Whether the operator takes `arity` operands.
    pub const fn accepts_arity(self, arity: usize) -> bool {
        match self {
            Self::Neg
            | Self::CastToBuiltin
            | Self::CastFromBuiltin
            | Self::StringSize
            | Self::StringAddress
            | Self::DtypeToUi8
            | Self::DtypeFromUi8
            | Self::StoreToMem
            | Self::LoadFromMem
            | Self::IntToFloatLiteral
            | Self::FloatToIntLiteral
            | Self::FloatLiteralIsNan
            | Self::FloatLiteralIsNegZero
            | Self::FloatLiteralIsNormal
            | Self::SimdReduceAnd
            | Self::SimdReduceOr
            | Self::Rebind
            | Self::GetEnv => arity == 1,
            Self::CurrentTarget => arity == 0,
            Self::Apply => arity >= 1,
            Self::Cond => arity == 3,
            Self::Add
            | Self::Mul
            | Self::BoolAnd
            | Self::BoolOr
            | Self::BoolXor
            | Self::BitAnd
            | Self::BitOr => arity >= 2,
            _ => arity == 2,
        }
    }

    /// The source operator whose scalar rule folds this one, if any.
    pub const fn infix(self) -> Option<InfixOp> {
        Some(match self {
            Self::Add => InfixOp::Add,
            Self::Mul => InfixOp::Mul,
            Self::Sub => InfixOp::Sub,
            Self::Div => InfixOp::Div,
            Self::FloorDiv => InfixOp::FloorDiv,
            Self::Mod => InfixOp::Mod,
            Self::Pow => InfixOp::Pow,
            Self::Shl => InfixOp::Shl,
            Self::Shr => InfixOp::Shr,
            Self::BitAnd => InfixOp::BitAnd,
            Self::BitOr => InfixOp::BitOr,
            Self::BitXor | Self::BoolXor => InfixOp::BitXor,
            Self::Eq => InfixOp::Eq,
            Self::Lt => InfixOp::Lt,
            Self::Le => InfixOp::Le,
            Self::BoolAnd => InfixOp::And,
            Self::BoolOr => InfixOp::Or,
            Self::Neg
            | Self::Cond
            | Self::CastToBuiltin
            | Self::CastFromBuiltin
            | Self::DataToStr
            | Self::StringConcat
            | Self::StringSize
            | Self::StringAddress
            | Self::SimdSplat
            | Self::Cast
            | Self::TargetGetField
            | Self::TargetHasFeature
            | Self::GetEnv
            | Self::DtypeToUi8
            | Self::DtypeFromUi8
            | Self::StoreToMem
            | Self::LoadFromMem
            | Self::IntLiteralConvert
            | Self::FloatLiteralConvert
            | Self::IntToFloatLiteral
            | Self::FloatToIntLiteral
            | Self::FloatLiteralIsNan
            | Self::FloatLiteralIsNegZero
            | Self::FloatLiteralIsNormal
            | Self::SimdCmpEq
            | Self::SimdCmpNe
            | Self::SimdCmpLt
            | Self::SimdCmpLe
            | Self::SimdReduceAnd
            | Self::SimdReduceOr
            | Self::Rebind
            | Self::VariadicToArray
            | Self::Apply
            | Self::CurrentTarget
            | Self::GetSizeOf
            | Self::GetAlignOf => return None,
        })
    }
}
