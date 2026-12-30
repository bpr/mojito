//! The kinds the literal attributes are of, upstream's `POPEnums.td`: which
//! arithmetic or comparison an attribute applies, and which special value it
//! tests for.
//!
//! Each kind of an arithmetic or a comparison is the source operator
//! ([`InfixOp`]) whose exact rule folds it and whose spelling shows it.

use pliron::derive::{CloneIntoContext, StableHash, format};

use mojito_ast::ast::InfixOp;

use crate::kgen::param::param_op::{OperationPlace, ParamOp};

/// The arithmetic of two `!pop.int_literal`s, upstream's `IntLiteralBinKind`.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum IntLiteralBinKind {
    Add,
    Sub,
    Mul,
    FloorDiv,
    Mod,
    Lshift,
    Rshift,
    And,
    Or,
    Xor,
    Pow,
}

/// The comparison of two `!pop.int_literal`s, upstream's `IntLiteralCmpPred`.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum IntLiteralCmpPred {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// The arithmetic of two `!pop.float_literal`s, upstream's
/// `FloatLiteralBinKind`.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum FloatLiteralBinKind {
    Add,
    Sub,
    Mul,
    TrueDiv,
    FloorDiv,
}

/// The comparison of two `!pop.float_literal`s, upstream's
/// `FloatLiteralCmpPred`.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum FloatLiteralCmpPred {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// The special values a literal is tested for, upstream's
/// `FloatLiteralSpecialValues`. The infinities, whose tests no library function
/// spells, are not among them.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum FloatLiteralSpecialValues {
    Normal,
    NegZero,
    Nan,
}

impl FloatLiteralSpecialValues {
    /// The value as the attribute's text spells it.
    pub const fn mnemonic(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::NegZero => "neg_zero",
            Self::Nan => "nan",
        }
    }
}

/// The spelling, the source operator, and the place in the canonical order of
/// each kind of a literal's arithmetic or comparison.
macro_rules! literal_kinds {
    ($($class:ident { $($kind:ident $mnemonic:literal $infix:ident $place:path,)* })*) => { $(
        impl $class {
            /// Every kind.
            pub const ALL: &'static [Self] = &[$(Self::$kind),*];

            /// The kind as the attribute's text spells it.
            pub const fn mnemonic(self) -> &'static str {
                match self {
                    $(Self::$kind => $mnemonic,)*
                }
            }

            /// The inverse of [`Self::mnemonic`].
            pub fn from_mnemonic(text: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|kind| kind.mnemonic() == text)
            }

            /// The source operator the kind is.
            pub const fn infix(self) -> InfixOp {
                match self {
                    $(Self::$kind => InfixOp::$infix,)*
                }
            }

            /// The kind's place among the operations in the canonical order.
            pub const fn place(self) -> u8 {
                match self {
                    $(Self::$kind => $place as u8,)*
                }
            }
        }
    )* };
}

literal_kinds! {
    IntLiteralBinKind {
        Add "add" Add ParamOp::Add,
        Sub "sub" Sub OperationPlace::SimdSub,
        Mul "mul" Mul ParamOp::Mul,
        FloorDiv "floordiv" FloorDiv ParamOp::FloorDiv,
        Mod "mod" Mod ParamOp::Mod,
        Lshift "lshift" Shl ParamOp::Shl,
        Rshift "rshift" Shr ParamOp::Shr,
        And "and" BitAnd ParamOp::BitAnd,
        Or "or" BitOr ParamOp::BitOr,
        Xor "xor" BitXor ParamOp::BitXor,
        Pow "pow" Pow OperationPlace::IntLiteralPow,
    }
    IntLiteralCmpPred {
        Eq "eq" Eq ParamOp::Eq,
        Ne "ne" Ne OperationPlace::LiteralNe,
        Lt "lt" Lt ParamOp::Lt,
        Le "le" Le ParamOp::Le,
        Gt "gt" Gt OperationPlace::LiteralGt,
        Ge "ge" Ge OperationPlace::LiteralGe,
    }
    FloatLiteralBinKind {
        Add "add" Add ParamOp::Add,
        Sub "sub" Sub OperationPlace::SimdSub,
        Mul "mul" Mul ParamOp::Mul,
        TrueDiv "truediv" Div ParamOp::Div,
        FloorDiv "floordiv" FloorDiv ParamOp::FloorDiv,
    }
    FloatLiteralCmpPred {
        Eq "eq" Eq ParamOp::Eq,
        Ne "ne" Ne OperationPlace::LiteralNe,
        Lt "lt" Lt ParamOp::Lt,
        Le "le" Le ParamOp::Le,
        Gt "gt" Gt OperationPlace::LiteralGt,
        Ge "ge" Ge OperationPlace::LiteralGe,
    }
}
