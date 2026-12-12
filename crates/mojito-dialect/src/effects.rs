//! What an op does to memory, read from the core row of the MIR form it
//! stands for (`mojito_mir::mir::core`), as upstream's ops declare MLIR's
//! `MemoryEffectOpInterface` and `Pure`.
//!
//! [`MemoryEffectsInterface`] names an op's row and answers its
//! [`Effects`]; [`side_effects`] is the answer Pliron's dead-code pass
//! asks (`pliron::opts::dce::SideEffects`): an op that writes nothing is
//! dead when its results are, as MLIR's `wouldOpBeTriviallyDead` reads a
//! read or an allocation.

use pliron::context::Context;
use pliron::derive::op_interface;
use pliron::op::Op;
use pliron::result::Result;
use pliron::verify_err;

use mojito_mir::mir::core::{EffectRule, Effects, core_op};

use crate::hlcf::interfaces::op_name;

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
        let Some(effects) = pliron::op::op_cast::<dyn MemoryEffectsInterface>(op) else {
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
