//! What an op does to memory, read from the core row of the MIR form it
//! stands for (`mojito_ir::effects`), as upstream's ops declare MLIR's
//! `MemoryEffectOpInterface` and `Pure`.
//!
//! [`MemoryEffectsInterface`] names an op's row and answers its
//! [`Effects`], and [`op_effects`] answers any op's. [`side_effects`] is the
//! answer Pliron's dead-code pass asks (`pliron::opts::dce::SideEffects`): an
//! op that writes nothing is dead when its results are, as MLIR's
//! `wouldOpBeTriviallyDead` reads a read or an allocation. A lifetime
//! marker's allocation or free falls on its operands instead, so only a
//! marker naming none is dead. [`would_be_trivially_dead`] asks it of any
//! op.

use pliron::context::{Context, Ptr};
use pliron::derive::op_interface;
use pliron::op::{Op, op_cast};
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::result::Result;
use pliron::verify_err;

use mojito_ir::effects::{EffectRule, Effects, core_op};

use crate::hlcf::interfaces::op_name;
use crate::kgen::variant::VariantCreateOp;
use crate::lit::var::{LoadConsumeOp, RefLoadOp, RefStoreOp};
use crate::mojito::aggregate::FieldGetOp;
use crate::mojito::lifecycle::ValueCopyOp;
use crate::mojito::variant::VariantCopyOp;
use crate::pop::call::CallLlvmIntrinsicOp;
use crate::pop::memory::{
    LoadOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp, StoreOp, access_effects,
};
use crate::pop::scalar::ScalarEffects;

/// An op whose effects are its core row's fixed effects.
#[op_interface]
pub trait MemoryEffectsInterface {
    /// The MIR mnemonic of the core row the op stands for.
    fn core_mnemonic(&self) -> &'static str;

    /// What the op may do besides computing its results.
    fn effects(&self) -> Effects {
        core_effects(self.core_mnemonic())
    }

    fn verify(op: &dyn Op, ctx: &Context) -> Result<()>
    where
        Self: Sized,
    {
        let Some(effects) = op_cast::<dyn MemoryEffectsInterface>(op) else {
            return Ok(());
        };
        let mnemonic = effects.core_mnemonic();
        if fixed_effects(mnemonic).is_none() {
            return verify_err!(
                op.loc(ctx),
                "`{}` stands for `{mnemonic}`, which has no core row of fixed effects",
                op_name(ctx, op.get_operation())
            );
        }
        Ok(())
    }
}

/// What `op` may do besides computing its results, as the core row of the
/// MIR form it stands for says: [`Effects::ANY`] for an op that declares
/// none, a call or a region op among them.
///
/// An op whose effects follow from its operands or attributes answers by
/// them: an access carrying an ordering is an atomic one.
pub fn op_effects(ctx: &Context, op: Ptr<Operation>) -> Effects {
    if Operation::is_op::<LoadOp>(op, ctx) || Operation::is_op::<StoreOp>(op, ctx) {
        return access_effects(ctx, op);
    }
    if let Some(get) = Operation::get_op::<FieldGetOp>(op, ctx) {
        return get.effects(ctx);
    }
    if let Some(start) = Operation::get_op::<StackAllocLifetimeStartOp>(op, ctx) {
        return start.effects(ctx);
    }
    if let Some(end) = Operation::get_op::<StackAllocLifetimeEndOp>(op, ctx) {
        return end.effects(ctx);
    }
    if let Some(create) = Operation::get_op::<VariantCreateOp>(op, ctx) {
        return create.effects(ctx);
    }
    if let Some(copy) = Operation::get_op::<VariantCopyOp>(op, ctx) {
        return copy.effects(ctx);
    }
    if let Some(call) = Operation::get_op::<CallLlvmIntrinsicOp>(op, ctx) {
        return call.effects(ctx);
    }
    if let Some(copy) = Operation::get_op::<ValueCopyOp>(op, ctx) {
        return copy.effects(ctx);
    }
    if let Some(load) = Operation::get_op::<RefLoadOp>(op, ctx) {
        return load.effects(ctx);
    }
    if let Some(consume) = Operation::get_op::<LoadConsumeOp>(op, ctx) {
        return consume.effects(ctx);
    }
    if let Some(store) = Operation::get_op::<RefStoreOp>(op, ctx) {
        return store.effects(ctx);
    }
    let dynamic = Operation::get_op_dyn(op, ctx);
    op_cast::<dyn MemoryEffectsInterface>(dynamic.as_ref())
        .map(MemoryEffectsInterface::effects)
        .or_else(|| op_cast::<dyn ScalarEffects>(dynamic.as_ref()).map(ScalarEffects::effects))
        .unwrap_or(Effects::ANY)
}

/// Whether `op` only computes its results, or reads memory to, so it is
/// dead when they are: MLIR's `wouldOpBeTriviallyDead`, as Pliron's
/// dead-code pass asks it. An op that does not say so has side effects.
pub fn would_be_trivially_dead(ctx: &Context, op: Ptr<Operation>) -> bool {
    let dynamic = Operation::get_op_dyn(op, ctx);
    op_cast::<dyn SideEffects>(dynamic.as_ref()).is_some_and(|op| !op.has_side_effects(ctx))
}

/// The fixed effects of the core row of `mnemonic`, or [`Effects::ANY`]
/// when the row is missing or its effects follow from its operands.
pub fn core_effects(mnemonic: &str) -> Effects {
    fixed_effects(mnemonic).unwrap_or(Effects::ANY)
}

/// Whether an op of `effects` may change what the program observes when
/// it runs: it writes, or it calls.
pub const fn side_effects(effects: Effects) -> bool {
    !effects.writes_nothing()
}

/// The fixed effects of the core row of `mnemonic`; `None` when the row is
/// missing or its effects follow from its operands.
fn fixed_effects(mnemonic: &str) -> Option<Effects> {
    match core_op(mnemonic)?.effects {
        EffectRule::Fixed(effects) => Some(effects),
        _ => None,
    }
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
