//! The core rows: each op concrete MIR may hold, the upstream op it is,
//! its effects, and its operand typing.
//!
//! The dialects' ops answer MLIR's `MemoryEffectOpInterface` from a row's
//! [`EffectRule`], and MIR's verifier and passes read the same rows
//! (`mojito_mir::mir::core`), as upstream's ops declare their effects once.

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
    /// Whatever an op may do: an op with no row, or one holding regions.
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

/// How an op's effects follow from its operands and attributes.
#[derive(Clone, Copy, Debug)]
pub enum EffectRule {
    /// The same effects for every instance.
    Fixed(Effects),
    /// `field.get`: pure of a value, a read through a reference.
    FieldRead,
    /// `binary` and `unary`: pure over built-in scalar or SIMD operands
    /// with no operator method, where a binary op other than the ones
    /// `binary_never_traps` lists may trap; a call otherwise.
    Operator,
    /// `pop`: pure, where a division or remainder may trap. `pop.offset`
    /// is pure address arithmetic, as upstream's GEP is: the access through
    /// its result checks the pointer.
    Pop,
    /// `llvm.intrinsic`: pure but trapping when declared without side
    /// effects, as MLIR reads `pop.call_llvm_intrinsic`'s
    /// `hasSideEffects`; anything otherwise.
    Intrinsic,
    /// `var.use`: a copy or a borrow reads the slot, and a move or forward
    /// also ends it. A copy naming its `__copyinit__` reads its source, which
    /// the constructor takes `read`.
    VarUse,
    /// An op that may name a constructor: these effects without one, and a
    /// call besides with one.
    Constructor(Effects),
    /// A lifetime marker: these effects on each allocation it names, and
    /// none when it names none, as upstream's `getEffects` adds one per
    /// operand.
    Markers(Effects),
}

/// What an op's operands and result must be in concrete MIR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typing {
    /// The shared structural verifier's rule for the op.
    Structural,
    /// Lanes of one scalar or SIMD storage type, or `Bool`.
    Lanes,
    /// A program function's operands in its call layout.
    Callee,
    /// The identity on a type whose copy is a bit copy, unless the op names
    /// its constructor.
    IdentityCopy,
}

/// The `mojito_types::mlir` evaluator that computes a pure op's lanes, the
/// one the dialects' folder (MIR's `fold`) and the VM both call, as
/// upstream's folder is its interpreter's semantics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evaluator {
    /// [`mojito_types::mlir::binary_lane`].
    Binary,
    /// [`mojito_types::mlir::unary_lane`].
    Unary,
    /// [`mojito_types::mlir::cast_lane`].
    Cast,
    /// [`mojito_types::mlir::splat_lane`].
    Splat,
}

/// One op concrete MIR may hold.
#[derive(Clone, Copy, Debug)]
pub struct CoreOp {
    pub mnemonic: &'static str,
    /// The upstream op it is, after `LowerLIT`.
    pub upstream: &'static str,
    pub effects: EffectRule,
    pub typing: Typing,
    /// The evaluator computing its lanes, for a pure lane op.
    pub evaluator: Option<Evaluator>,
}

impl CoreOp {
    /// This row, its lanes computed by `evaluator`.
    const fn evaluated(self, evaluator: Evaluator) -> Self {
        Self {
            evaluator: Some(evaluator),
            ..self
        }
    }
}

/// The ops concrete MIR may hold, sorted by mnemonic.
pub static CORE_OPS: &[CoreOp] = &[
    core(
        "array.create",
        "pop.array.create",
        pure(),
        Typing::Structural,
    ),
    core("array.gep", "pop.array.gep", trapping(), Typing::Structural),
    core("array.get", "pop.array.get", trapping(), Typing::Structural),
    core(
        "array.repeat",
        "pop.array.repeat",
        pure(),
        Typing::Structural,
    ),
    core(
        "array.replace",
        "pop.array.replace",
        trapping(),
        Typing::Structural,
    ),
    core(
        "atomic",
        "pop.atomic.rmw, pop.atomic.cmpxchg, pop.fence, or an atomic pop.load or pop.store",
        fixed(Effects::READS.with(Effects::WRITES)),
        Typing::Structural,
    ),
    core(
        "binary",
        "the pop op of SIMD's operator body (pop.add, pop.cmp, ...)",
        EffectRule::Operator,
        Typing::Lanes,
    )
    .evaluated(Evaluator::Binary),
    core(
        "builtin.cast",
        "pop.cast_to_builtin or pop.cast_from_builtin",
        pure(),
        Typing::Structural,
    ),
    core("call", "kgen.call", fixed(Effects::ANY), Typing::Callee),
    core(
        "call.indirect",
        "kgen.call_indirect",
        fixed(Effects::ANY),
        Typing::Callee,
    ),
    core(
        "closure.make",
        "kgen.struct.create of the captured places' addresses",
        fixed(Effects::READS),
        Typing::Structural,
    ),
    core("const", "kgen.param.constant", pure(), Typing::Structural),
    core(
        "external_call",
        "pop.external_call",
        fixed(Effects::ANY),
        Typing::Structural,
    ),
    core(
        "field.get",
        "kgen.struct.extract, or a pop.load of a kgen.struct.gep",
        EffectRule::FieldRead,
        Typing::Structural,
    ),
    core("if", "hlcf.if", fixed(Effects::ANY), Typing::Structural),
    // Upstream's op declares no memory effects, so MLIR reads it as having
    // any: no pass erases, merges, or moves it.
    core(
        "is_run_in_comptime_interpreter",
        "kgen.is_run_in_comptime_interpreter",
        fixed(Effects::ANY),
        Typing::Structural,
    ),
    // Its value is its call-site chain, which the register's span holds
    // and an op's key omits, so it is not merged as a pure op is.
    core(
        "kgen.source_loc",
        "kgen.source_loc",
        fixed(Effects::READS),
        Typing::Structural,
    ),
    core(
        "kgen.struct.gep",
        "kgen.struct.gep",
        pure(),
        Typing::Structural,
    ),
    core(
        "literal.materialize",
        "kgen.param.constant of the literal at its scalar type",
        pure(),
        Typing::Structural,
    ),
    core(
        "llvm.intrinsic",
        "pop.call_llvm_intrinsic",
        EffectRule::Intrinsic,
        Typing::Structural,
    ),
    core("loop", "hlcf.loop", fixed(Effects::ANY), Typing::Structural),
    core(
        "match",
        "hlcf.match",
        fixed(Effects::ANY),
        Typing::Structural,
    ),
    core(
        "place.load",
        "pop.load of a kgen.struct.gep",
        fixed(Effects::READS),
        Typing::Structural,
    ),
    core(
        "place.move",
        "pop.load of a kgen.struct.gep, ending the place",
        fixed(Effects::READS.with(Effects::WRITES)),
        Typing::Structural,
    ),
    core(
        "place.store",
        "pop.store to a kgen.struct.gep",
        fixed(Effects::WRITES),
        Typing::Structural,
    ),
    core(
        "place.store_ref",
        "pop.store of an address",
        fixed(Effects::WRITES),
        Typing::Structural,
    ),
    core(
        "pointer.bitcast",
        "pop.pointer.bitcast",
        pure(),
        Typing::Structural,
    ),
    core(
        "pointer.convert",
        "lit.ref.to_pointer, or Pointer's kgen.struct.create and kgen.struct.extract",
        pure(),
        Typing::Structural,
    ),
    core(
        "pop",
        "the pop op it names",
        EffectRule::Pop,
        Typing::Structural,
    ),
    core(
        "pop.global_constant",
        "pop.global_constant",
        pure(),
        Typing::Structural,
    ),
    core(
        "pop.load",
        "pop.load",
        fixed(Effects::READS),
        Typing::Structural,
    ),
    core(
        "pop.stack_alloc.lifetime.end",
        "pop.stack_alloc.lifetime.end",
        EffectRule::Markers(Effects::FREES),
        Typing::Structural,
    ),
    core(
        "pop.stack_alloc.lifetime.start",
        "pop.stack_alloc.lifetime.start",
        EffectRule::Markers(Effects::ALLOCATES),
        Typing::Structural,
    ),
    core(
        "pop.stack_allocation",
        "pop.stack_allocation",
        fixed(Effects::ALLOCATES),
        Typing::Structural,
    ),
    core(
        "pop.store",
        "pop.store",
        fixed(Effects::WRITES),
        Typing::Structural,
    ),
    core(
        "pop.variant.bitcast",
        "pop.variant.bitcast",
        pure(),
        Typing::Structural,
    ),
    core(
        "pop.variant.discr_gep",
        "pop.variant.discr_gep",
        pure(),
        Typing::Structural,
    ),
    core(
        "ref.make",
        "the slot's pop.stack_allocation, or a kgen.struct.gep of it",
        fixed(Effects::READS),
        Typing::Structural,
    ),
    core(
        "ref.read",
        "pop.load",
        fixed(Effects::READS),
        Typing::Structural,
    ),
    core(
        "ref.write",
        "pop.store",
        fixed(Effects::WRITES),
        Typing::Structural,
    ),
    core("select", "pop.select", pure(), Typing::Structural),
    core("simd.bitcast", "pop.bitcast", pure(), Typing::Structural),
    core("simd.cast", "pop.cast", pure(), Typing::Structural).evaluated(Evaluator::Cast),
    core(
        "simd.extract",
        "pop.simd.extractelement",
        trapping(),
        Typing::Structural,
    ),
    core(
        "simd.insert",
        "pop.simd.insertelement",
        trapping(),
        Typing::Structural,
    ),
    core(
        "simd.make",
        "pop.simd.splat, or kgen.param.constant of the lanes",
        pure(),
        Typing::Structural,
    )
    .evaluated(Evaluator::Splat),
    core(
        "simd.reduce",
        "pop.simd.reduce_*",
        pure(),
        Typing::Structural,
    ),
    core("simd.select", "pop.simd.select", pure(), Typing::Structural),
    core(
        "simd.shuffle",
        "pop.simd.shuffle",
        trapping(),
        Typing::Structural,
    ),
    core(
        "store_to_mem",
        "#lit.store_to_mem, a compile-time evaluation's anchor",
        fixed(Effects::WRITES),
        Typing::Structural,
    ),
    core(
        "struct.create",
        "kgen.struct.create",
        pure(),
        Typing::Structural,
    ),
    core(
        "struct.extract",
        "kgen.struct.extract",
        pure(),
        Typing::Structural,
    ),
    core("try", "lit.try", fixed(Effects::ANY), Typing::Structural),
    core(
        "unary",
        "the pop op of SIMD's operator body (pop.neg, pop.xor, ...)",
        EffectRule::Operator,
        Typing::Lanes,
    )
    .evaluated(Evaluator::Unary),
    core(
        "unsupported",
        "none: an explicit later-phase boundary, which traps",
        fixed(Effects::ANY),
        Typing::Structural,
    ),
    core(
        "value.copy",
        "the value itself, or a kgen.call of its __copyinit__",
        EffectRule::Constructor(Effects::READS),
        Typing::IdentityCopy,
    ),
    core(
        "var.declare",
        "pop.stack_allocation",
        pure(),
        Typing::Structural,
    ),
    core(
        "var.store",
        "pop.store to the slot",
        fixed(Effects::WRITES),
        Typing::Structural,
    ),
    core(
        "var.use",
        "pop.load of the slot, or its address",
        EffectRule::VarUse,
        Typing::IdentityCopy,
    ),
    core(
        "variant.copy",
        "the payload's kgen.call of its __copyinit__ through pop.variant.bitcast",
        EffectRule::Constructor(Effects::READS),
        Typing::IdentityCopy,
    ),
    core(
        "variant.get",
        "kgen.variant.get",
        trapping(),
        Typing::Structural,
    ),
    core("variant.is", "kgen.variant.is", pure(), Typing::Structural),
    core(
        "variant.make",
        "kgen.variant.create",
        EffectRule::Constructor(Effects::PURE),
        Typing::Structural,
    ),
    core(
        "variant.tag",
        "pop.load of pop.variant.discr_gep",
        pure(),
        Typing::Structural,
    ),
    core(
        "variant.take",
        "the payload's pop.load through pop.variant.bitcast",
        fixed(Effects::READS.with(Effects::WRITES)),
        Typing::Structural,
    ),
];

/// Whether `ty` is lanes of one scalar or SIMD storage type, or `Bool`:
/// an operand [`Typing::Lanes`] admits.
pub fn lane_type(ty: &Ty) -> bool {
    *ty == Ty::bool()
        || ty.is_simd()
        || matches!(
            ty.kind(),
            TyKind::KgenSimd { .. } | TyKind::Index | TyKind::I1 | TyKind::Ui8
        )
}

/// The core row of `mnemonic`.
pub fn core_op(mnemonic: &str) -> Option<&'static CoreOp> {
    CORE_OPS
        .binary_search_by(|row| row.mnemonic.cmp(mnemonic))
        .ok()
        .map(|index| &CORE_OPS[index])
}

/// What a `var.use` in `mode` may do, by [`EffectRule::VarUse`]: a copy
/// or a borrow reads the slot, and a move or a forward also ends it.
pub const fn var_use_effects(mode: UseMode) -> Effects {
    match mode {
        UseMode::Move | UseMode::Forward => Effects::READS.with(Effects::WRITES),
        UseMode::Copy | UseMode::BorrowShared | UseMode::BorrowMut => Effects::READS,
    }
}

const fn core(
    mnemonic: &'static str,
    upstream: &'static str,
    effects: EffectRule,
    typing: Typing,
) -> CoreOp {
    CoreOp {
        mnemonic,
        upstream,
        effects,
        typing,
        evaluator: None,
    }
}

const fn fixed(effects: Effects) -> EffectRule {
    EffectRule::Fixed(effects)
}

const fn pure() -> EffectRule {
    EffectRule::Fixed(Effects::PURE)
}

const fn trapping() -> EffectRule {
    EffectRule::Fixed(Effects::MAY_TRAP)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_rows_are_sorted_and_unique() {
        assert!(
            CORE_OPS
                .windows(2)
                .all(|pair| pair[0].mnemonic < pair[1].mnemonic),
            "CORE_OPS must be sorted by mnemonic, each once"
        );
    }
}
