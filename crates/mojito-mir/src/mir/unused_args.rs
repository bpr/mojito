//! A call's callee.

use crate::mir::{MirInstr, instruction_subscript_call};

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
