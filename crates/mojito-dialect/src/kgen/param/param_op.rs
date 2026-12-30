//! The opcodes of a parameter expression, upstream's `POC` enumeration of
//! `#kgen.param.expr`.

use mojito_ast::ast::InfixOp;

/// The primitive operators. An enum case does not make a source operation
/// supported: arity and operand domains are checked per opcode.
///
/// A discriminant is the operator's place in the canonical order. The numbers
/// missing are of the operations that are classes of their own
/// ([`OperationPlace`]).
#[repr(u8)]
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum ParamOp {
    Add = 0,
    Mul = 1,
    /// Unary `-` on a symbolic operand; an opaque atom, as the pin keeps it.
    Neg = 2,
    /// Subtraction outside the integer domains, where no rewrite applies.
    Sub = 3,
    Div = 4,
    FloorDiv = 5,
    Mod = 6,
    /// The deferred power of an unresolved base or exponent. It is never
    /// expanded: the pin does not equate `n ** 2` with `n * n`.
    Pow = 7,
    Shl = 8,
    Shr = 9,
    BitAnd = 10,
    BitOr = 11,
    BitXor = 12,
    Eq = 13,
    Lt = 14,
    Le = 15,
    BoolAnd = 16,
    BoolOr = 17,
    BoolXor = 18,
    Cond = 19,
    /// KGEN's `data_to_str`: the `!kgen.string` whose text is the bytes a
    /// compile-time string view addresses, then those of each view in a
    /// list, concatenated (upstream's `_get_kgen_string`).
    DataToStr = 22,
    /// `pop.string.address`: the address of a `!kgen.string`'s
    /// nul-terminated bytes, which live for the whole program (upstream's
    /// `StringLiteral.ptr`).
    StringAddress = 25,
    /// KGEN's `target_get_field`: the field of a `!kgen.target` its second
    /// operand names, a `!kgen.string` ([`KgenTarget::field`](super::target::KgenTarget::field)).
    TargetGetField = 28,
    /// KGEN's `target_has_feature`: whether a `!kgen.target`'s feature list
    /// enables the feature its second operand names, a `!kgen.string`
    /// ([`KgenTarget::has_feature`](super::target::KgenTarget::has_feature)).
    TargetHasFeature = 29,
    /// KGEN's `get_env`: the compile-time define its operand names, a
    /// `!kgen.string`, read at the operator's type: whether it is defined (an
    /// `i1`), or its value as a `!kgen.string` or an `index`, which fails over
    /// an undefined name.
    GetEnv = 30,
    /// KGEN's `load_from_mem`: the value its operand, a reference into
    /// compile-time memory, designates, which reads a compile-time call's
    /// reference result where a value stands (`load_from_mem l[0]`). Over
    /// a frozen reference it is the referent.
    LoadFromMem = 34,
    /// `#pop<int_to_float_literal>`: a `!pop.int_literal` as the
    /// `!pop.float_literal` of the same value (upstream's implicit
    /// `FloatLiteral` initializer from an `IntLiteral`).
    IntToFloatLiteral = 37,
    /// `#pop<float_to_int_literal>`: a `!pop.float_literal` truncated toward
    /// zero to a `!pop.int_literal` (upstream's
    /// `FloatLiteral.__int_literal__`).
    FloatToIntLiteral = 38,
    /// `pop.cmp` at `#kgen.cmp_pred<eq>`: the `bool` `!kgen.simd` mask of
    /// two storages of one `!kgen.simd` type, compared lane by lane
    /// (upstream's `SIMD.eq` body). Its operands are ordered, as equality
    /// commutes.
    SimdCmpEq = 42,
    /// `pop.cmp` at `#kgen.cmp_pred<ne>`, [`Self::SimdCmpEq`]'s
    /// complement, which a NaN lane satisfies; operands ordered.
    SimdCmpNe = 43,
    /// `pop.cmp` at `#kgen.cmp_pred<lt>`, the lanes' own ordering; `gt`
    /// is this predicate over the swapped operands.
    SimdCmpLt = 44,
    /// `pop.cmp` at `#kgen.cmp_pred<le>`; `ge` is this predicate over the
    /// swapped operands.
    SimdCmpLe = 45,
    /// `kgen.rebind` of a parameter value, upstream's
    /// `#kgen.param.expr<rebind, x> : T`: `x` itself once it is a value at
    /// `T`, and otherwise a node at `T`, which the instance that closes it
    /// judges as a `rebind` it inlines.
    Rebind = 48,
    /// KGEN's `apply`: the compile-time application of its first operand, a
    /// function symbol, to the others. The elaborator runs it.
    Apply = 50,
    /// KGEN's `current_target`: the compilation's `!kgen.target`, which the
    /// elaborator answers.
    CurrentTarget = 51,
    /// KGEN's `get_sizeof`: the size of the type its first operand is, under
    /// the target its second is, an `index` the elaborator answers.
    GetSizeOf = 52,
    /// KGEN's `get_alignof`: the alignment of a type, as [`Self::GetSizeOf`]
    /// its size.
    GetAlignOf = 53,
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
            Self::DataToStr => "data_to_str",
            Self::StringAddress => "string_address",
            Self::TargetGetField => "target_get_field",
            Self::TargetHasFeature => "target_has_feature",
            Self::GetEnv => "get_env",
            Self::LoadFromMem => "load_from_mem",
            Self::IntToFloatLiteral => "int_to_float_literal",
            Self::FloatToIntLiteral => "float_to_int_literal",
            Self::SimdCmpEq => "simd_cmp_eq",
            Self::SimdCmpNe => "simd_cmp_ne",
            Self::SimdCmpLt => "simd_cmp_lt",
            Self::SimdCmpLe => "simd_cmp_le",
            Self::Rebind => "rebind",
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
            Self::DataToStr
            | Self::StringAddress
            | Self::TargetGetField
            | Self::TargetHasFeature
            | Self::GetEnv
            | Self::LoadFromMem
            | Self::IntToFloatLiteral
            | Self::FloatToIntLiteral
            | Self::SimdCmpEq
            | Self::SimdCmpNe
            | Self::SimdCmpLt
            | Self::SimdCmpLe
            | Self::Rebind
            | Self::Apply
            | Self::CurrentTarget
            | Self::GetSizeOf
            | Self::GetAlignOf => CALL_PRECEDENCE,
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
            Self::DataToStr => "data_to_str",
            Self::StringAddress => "pop.string.address",
            Self::TargetGetField => "target_get_field",
            Self::TargetHasFeature => "target_has_feature",
            Self::GetEnv => "get_env",
            Self::LoadFromMem => "load_from_mem",
            Self::IntToFloatLiteral => "pop.int_to_float_literal",
            Self::FloatToIntLiteral => "pop.float_to_int_literal",
            Self::SimdCmpEq => "eq",
            Self::SimdCmpNe => "ne",
            Self::SimdCmpLt => "lt",
            Self::SimdCmpLe => "le",
            Self::Rebind => "rebind",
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
    pub const ALL: [Self; 37] = [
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
        Self::DataToStr,
        Self::StringAddress,
        Self::TargetGetField,
        Self::TargetHasFeature,
        Self::GetEnv,
        Self::LoadFromMem,
        Self::IntToFloatLiteral,
        Self::FloatToIntLiteral,
        Self::SimdCmpEq,
        Self::SimdCmpNe,
        Self::SimdCmpLt,
        Self::SimdCmpLe,
        Self::Rebind,
        Self::Apply,
        Self::CurrentTarget,
        Self::GetSizeOf,
        Self::GetAlignOf,
    ];

    /// Whether the operator takes `arity` operands.
    pub const fn accepts_arity(self, arity: usize) -> bool {
        match self {
            Self::Neg
            | Self::StringAddress
            | Self::LoadFromMem
            | Self::IntToFloatLiteral
            | Self::FloatToIntLiteral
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
            | Self::DataToStr
            | Self::StringAddress
            | Self::TargetGetField
            | Self::TargetHasFeature
            | Self::GetEnv
            | Self::LoadFromMem
            | Self::IntToFloatLiteral
            | Self::FloatToIntLiteral
            | Self::SimdCmpEq
            | Self::SimdCmpNe
            | Self::SimdCmpLt
            | Self::SimdCmpLe
            | Self::Rebind
            | Self::Apply
            | Self::CurrentTarget
            | Self::GetSizeOf
            | Self::GetAlignOf => return None,
        })
    }
}

/// The place of each operation that is an attribute class of its own among the
/// operators ([`ParamOp`]) in the canonical order. Upstream orders two classes
/// by their names.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationPlace {
    CastToBuiltin = 20,
    CastFromBuiltin = 21,
    StringConcat = 23,
    StringSize = 24,
    SimdSplat = 26,
    Cast = 27,
    DTypeToUi8 = 31,
    DTypeFromUi8 = 32,
    StoreToMem = 33,
    IntLiteralConvert = 35,
    FloatLiteralConvert = 36,
    FloatLiteralIsNan = 39,
    FloatLiteralIsNegZero = 40,
    FloatLiteralIsNormal = 41,
    SimdReduceAnd = 46,
    SimdReduceOr = 47,
    VariadicToArray = 49,
}

/// How tightly source binds a call, a member read, or a subscript: tighter
/// than any operator.
pub const CALL_PRECEDENCE: u8 = 14;
