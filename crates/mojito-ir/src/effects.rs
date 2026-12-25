//! What an op may do besides computing its results, as the dialects' ops
//! declare it, and the types an op's lanes may have.

use crate::place::UseMode;
use mojito_types::types::{Ty, TyKind};

/// What an op may do besides computing its results from its operands, as
/// MLIR's `MemoryEffectOpInterface` and speculatability declare it.
///
/// [`Effects::PURE`] is none of them: the op reads only its operands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effects(u8);

impl Effects {
    /// Reads only its operands, and cannot trap.
    pub const PURE: Self = Self(0);
    /// Reads storage, or through a reference.
    pub const READS: Self = Self(1);
    /// Writes storage, or ends a slot's value.
    pub const WRITES: Self = Self(2);
    /// May trap on some operands, so it is not speculatable.
    pub const MAY_TRAP: Self = Self(4);
    /// Runs a callee, which may read, write, and trap.
    pub const CALLS: Self = Self(8);
    /// Allocates fresh storage, so two such ops are never one: MLIR's
    /// `MemAlloc`. An unused allocation is still dead.
    pub const ALLOCATES: Self = Self(16);
    /// Ends the lifetime of the value its storage holds, so no read
    /// before it holds after it: MLIR's `MemFree`.
    pub const FREES: Self = Self(32);
    /// Whatever an op may do: one that declares nothing, or holds regions.
    pub const ANY: Self = Self(63);

    /// Both sets of effects.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether every effect of `other` is one of these.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether the op reads nothing but its operands, writes nothing,
    /// calls nothing, allocates nothing, and frees nothing, so a
    /// dominating identical op computes its value. It may still trap: the
    /// dominating one traps first.
    pub const fn free_of_effects(self) -> bool {
        self.0
            & (Self::READS.0 | Self::WRITES.0 | Self::CALLS.0 | Self::ALLOCATES.0 | Self::FREES.0)
            == 0
    }

    /// Whether the op is free of effects and cannot trap, so it may run
    /// where the program would not run it: MLIR's `isPure`.
    pub const fn speculatable(self) -> bool {
        self.0 == 0
    }

    /// Whether a value read before the op still holds after it.
    pub const fn writes_nothing(self) -> bool {
        self.0 & (Self::WRITES.0 | Self::CALLS.0 | Self::FREES.0) == 0
    }
}

/// Whether `ty` is lanes of one scalar or SIMD storage type, or `Bool`.
pub fn lane_type(ty: &Ty) -> bool {
    *ty == Ty::bool()
        || ty.is_simd()
        || matches!(
            ty.kind(),
            TyKind::KgenSimd { .. } | TyKind::Index | TyKind::I1 | TyKind::Ui8
        )
}

/// What a use of a slot in `mode` may do: a copy or a borrow reads the
/// slot, and a move or a forward also ends it.
pub const fn var_use_effects(mode: UseMode) -> Effects {
    match mode {
        UseMode::Move | UseMode::Forward => Effects::READS.with(Effects::WRITES),
        UseMode::Copy | UseMode::BorrowShared | UseMode::BorrowMut => Effects::READS,
    }
}
