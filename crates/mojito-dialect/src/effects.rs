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

use mojito_ir::effects::Effects;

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

#[cfg(test)]
pub(crate) mod tests {
    use pliron::op::Op;

    use mojito_ir::effects::Effects;

    use super::{op_effects, would_be_trivially_dead};
    use crate::hlcf::interfaces::op_name;
    use crate::print::tests::verifier_case;
    use crate::rewriter::nested_ops;

    /// Check each op of the clean case `case` ([`verifier_case`]) against
    /// `expected` of its name: what it may do besides computing its results,
    /// and whether it is dead when nothing reads them.
    pub(crate) fn case_declares(case: &str, expected: impl Fn(&str) -> (Effects, bool)) {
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
