//! What an op does to memory, as upstream's ops declare MLIR's
//! `MemoryEffectOpInterface` and `Pure`.
//!
//! An op declares its [`Effects`] by [`MemoryEffectsInterface`], and
//! [`op_effects`] answers any op's. [`side_effects`] is the answer Pliron's
//! dead-code pass asks (`pliron::opts::dce::SideEffects`): an op that writes
//! nothing is dead when its results are, as MLIR's `wouldOpBeTriviallyDead`
//! reads a read or an allocation. A lifetime marker's allocation or free
//! falls on its operands instead, so only a marker naming none is dead.
//! [`would_be_trivially_dead`] asks it of any op.

use pliron::context::{Context, Ptr};
use pliron::derive::op_interface;
use pliron::op::{Op, op_cast};
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_ast::lang_items::LangItem;

use crate::kgen::param::domain::{is_struct, storage, vector};
use crate::lit::type_decl_info::is_machine_scalar;
use crate::place::UseMode;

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

/// An op that declares what it does to memory: MLIR's
/// `MemoryEffectOpInterface`.
#[op_interface]
pub trait MemoryEffectsInterface {
    /// What the op may do besides computing its results.
    fn effects(&self, ctx: &Context) -> Effects;

    fn verify(_op: &dyn Op, _ctx: &Context) -> Result<()>
    where
        Self: Sized,
    {
        Ok(())
    }
}

/// What `op` may do besides computing its results: [`Effects::ANY`] for an
/// op that declares none, a call or a region op among them.
pub fn op_effects(ctx: &Context, op: Ptr<Operation>) -> Effects {
    let dynamic = Operation::get_op_dyn(op, ctx);
    op_cast::<dyn MemoryEffectsInterface>(dynamic.as_ref())
        .map_or(Effects::ANY, |op| op.effects(ctx))
}

/// Whether `op` only computes its results, or reads memory to, so it is
/// dead when they are: MLIR's `wouldOpBeTriviallyDead`, as Pliron's
/// dead-code pass asks it. An op that does not say so has side effects.
pub fn would_be_trivially_dead(ctx: &Context, op: Ptr<Operation>) -> bool {
    let dynamic = Operation::get_op_dyn(op, ctx);
    op_cast::<dyn SideEffects>(dynamic.as_ref()).is_some_and(|op| !op.has_side_effects(ctx))
}

/// Whether an op of `effects` may change what the program observes when
/// it runs: it writes, or it calls.
pub const fn side_effects(effects: Effects) -> bool {
    !effects.writes_nothing()
}

/// Whether `ty` is lanes of one scalar or SIMD storage type, or `Bool`.
pub fn lane_type(ctx: &Context, ty: TypeHandle) -> bool {
    is_struct(ctx, ty, LangItem::Bool)
        || vector(ctx, ty).is_some()
        || storage(ctx, ty).is_some()
        || is_machine_scalar(ctx, ty)
}

/// What a use of a slot in `mode` may do: a copy or a borrow reads the
/// slot, and a move or a forward also ends it.
pub const fn var_use_effects(mode: UseMode) -> Effects {
    match mode {
        UseMode::Move | UseMode::Forward => Effects::READS.with(Effects::WRITES),
        UseMode::Copy | UseMode::BorrowShared | UseMode::BorrowMut => Effects::READS,
    }
}

/// Declare what ops do to memory, whoever their operands are, and that each is
/// dead when its results are unless it writes ([`side_effects`]):
///
/// ```ignore
/// declare_effects! {
///     ArrayCreateOp => Effects::PURE,
///     ArrayGetOp => Effects::MAY_TRAP,
/// }
/// ```
///
/// An op whose effects depend on it implements [`MemoryEffectsInterface`]
/// itself, and [`derive_side_effects`] declares the rest.
macro_rules! declare_effects {
    ($($op:ident => $effects:expr),+ $(,)?) => {
        $(
            impl $crate::effects::MemoryEffectsInterface for $op {
                fn effects(&self, _: &::pliron::context::Context) -> $crate::effects::Effects {
                    $effects
                }
            }
        )+

        $crate::effects::derive_side_effects!($($op),+);
    };
}
pub(crate) use declare_effects;

/// Register each op's [`MemoryEffectsInterface`], and answer Pliron's
/// dead-code pass from it by [`side_effects`].
macro_rules! derive_side_effects {
    ($($op:ident),+ $(,)?) => {
        $(
            impl ::pliron::opts::dce::SideEffects for $op {
                fn has_side_effects(&self, ctx: &::pliron::context::Context) -> bool {
                    $crate::effects::side_effects(
                        $crate::effects::MemoryEffectsInterface::effects(self, ctx),
                    )
                }
            }
        )+

        $crate::registration::register_op_interfaces! {
            $crate::effects::MemoryEffectsInterface => [$($op),+],
            ::pliron::opts::dce::SideEffects => [$($op),+],
        }
    };
}
pub(crate) use derive_side_effects;

#[cfg(test)]
pub(crate) mod tests {
    use pliron::op::Op;

    use super::{Effects, op_effects, would_be_trivially_dead};
    use crate::hlcf::interfaces::op_name;
    use crate::print::tests::verifier_case;
    use crate::rewriter::nested_ops;

    /// Check each op of the clean case `case` ([`verifier_case`]) against
    /// `expected` of its name: what it may do besides computing its results,
    /// and whether it is dead when nothing reads them.
    pub fn case_declares(case: &str, expected: impl Fn(&str) -> (Effects, bool)) {
        let (ctx, module) = verifier_case(case);
        for op in nested_ops(&ctx, module.get_operation()) {
            let name = op_name(&ctx, op);
            if ["kgen.generator", "hlcf.return"].contains(&name.as_str()) {
                continue;
            }
            assert_eq!(
                (op_effects(&ctx, op), would_be_trivially_dead(&ctx, op)),
                expected(&name),
                "`{name}`"
            );
        }
    }
}
