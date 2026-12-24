//! A call's callee, and the runtime operands a call of a function whose
//! arguments were removed keeps.

use crate::mir::{MirInstr, Reg, instruction_subscript_call};
use std::collections::BTreeSet;

/// The callee `instruction` calls directly, whose removed arguments its
/// operands bind: a call's, a resolved method call's, a resolved
/// operator's dunder, or a subscript read's accessor or store's setter.
pub fn direct_call_target(instruction: &MirInstr) -> Option<&str> {
    match instruction {
        MirInstr::Call { func, .. } => Some(func.0.as_str()),
        MirInstr::MethodCall { resolved, .. } => resolved.as_deref(),
        MirInstr::BinOp { op, resolved, .. } if op.operator_method().is_some() => {
            resolved.as_deref()
        }
        _ => instruction_subscript_call(instruction).map(|call| call.target.as_str()),
    }
}

/// The runtime operands of one call, with the position of
/// the positional collector it passes: MIR's registers, or any other
/// form's values of them.
pub struct CallOperands<'c, T = Reg> {
    pub args: &'c mut Vec<T>,
    pub spread: &'c mut Option<usize>,
}

impl<T> CallOperands<'_, T> {
    /// Remove the operands at the `positional` indexes, the collector's
    /// position following its operand, or leaving with it; gives the
    /// operands removed.
    pub fn remove(&mut self, positional: &BTreeSet<usize>) -> Vec<T> {
        *self.spread = self.spread.and_then(|spread| {
            (!positional.contains(&spread)).then(|| spread - positional.range(..spread).count())
        });
        positional
            .iter()
            .rev()
            .map(|&index| self.args.remove(index))
            .collect()
    }
}
