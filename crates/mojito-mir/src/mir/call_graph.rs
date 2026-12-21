//! The call graph of MIR bodies, whose components
//! [`mojito_ir::call_order`] orders bottom-up.
//!
//! The callees a pre-elaboration body names ([`followed_callees`],
//! [`call_targets`], [`nested_bodies`], [`direct_callers`]) are read here
//! for a call-graph pass, which reads them off the body each generator
//! stands for.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::mir::{
    Const, MirBlock, MirDeclarations, MirFunction, MirInstr, direct_call_target,
    instruction_regions, instruction_subscript_call, lifecycle_callees, named_lifted_bodies,
};

pub use mojito_ir::call_order::{BottomUp, bottom_up};

/// The edges a pre-elaboration call-graph pass walks from `function`, the
/// body of `name`: each callee `followed` accepts, once.
///
/// A callee is called directly, by a call, a resolved method call, a
/// subscript call, a resolved operator, or an iteration step, through a
/// closure or a function value the body makes, or as the declared
/// lifecycle member a drop, copy, or move runs ([`lifecycle_callees`]), in
/// its regions too; or is a lifted body it or its signature names
/// ([`named_lifted_bodies`]).
pub fn followed_callees(
    name: &str,
    function: &MirFunction,
    declarations: &MirDeclarations,
    followed: impl Fn(&str) -> bool,
) -> Vec<String> {
    fn walk(block: &MirBlock, out: &mut Vec<String>) {
        for instruction in &block.instrs {
            match &**instruction {
                MirInstr::Call { func, .. } => out.push(func.0.to_string()),
                MirInstr::MethodCall {
                    resolved: Some(target),
                    ..
                }
                | MirInstr::BinOp {
                    resolved: Some(target),
                    ..
                } => out.push(target.to_string()),
                MirInstr::MakeClosure { function, .. }
                | MirInstr::Const {
                    k: Const::Function(function) | Const::FunctionInstance { function, .. },
                    ..
                } => out.push(function.to_string()),
                _ => out.extend(
                    instruction_subscript_call(instruction).map(|call| call.target.to_string()),
                ),
            }
            for region in instruction_regions(instruction) {
                walk(region, out);
            }
        }
    }
    let mut callees = Vec::new();
    walk(&function.body, &mut callees);
    callees.extend(lifecycle_callees(function, declarations));
    callees.extend(named_lifted_bodies(name, function, declarations));
    let mut seen = HashSet::new();
    callees.retain(|callee| followed(callee) && seen.insert(callee.clone()));
    callees
}

/// Add to `targets` the callee of each call, resolved method call,
/// subscript call, resolved operator, and iteration step in `block` and
/// their regions, and the requirement each witness call names.
pub fn call_targets<'a>(block: &'a MirBlock, targets: &mut BTreeSet<&'a str>) {
    for instruction in &block.instrs {
        match &**instruction {
            MirInstr::Call { func, .. } => {
                targets.insert(&func.0);
            }
            MirInstr::MethodCall {
                resolved: Some(target),
                ..
            }
            | MirInstr::BinOp {
                resolved: Some(target),
                ..
            } => {
                targets.insert(target);
            }
            MirInstr::CallParam { callee, .. } => {
                targets.insert(&callee.requirement);
            }
            _ => {
                if let Some(call) = instruction_subscript_call(instruction) {
                    targets.insert(&call.target);
                }
            }
        }
        for region in instruction_regions(instruction) {
            call_targets(region, targets);
        }
    }
}

/// Add each nested function `block` and their regions name to `called`
/// when a direct call names it, and to `valued` when a closure or a
/// function value does.
pub fn nested_bodies<'a>(
    block: &'a MirBlock,
    declarations: &MirDeclarations,
    called: &mut BTreeSet<&'a str>,
    valued: &mut BTreeSet<&'a str>,
) {
    for instruction in &block.instrs {
        let (body, by_call) = match &**instruction {
            MirInstr::Call { func, .. } => (Some(func.0.as_str()), true),
            MirInstr::MakeClosure { function, .. }
            | MirInstr::Const {
                k: Const::Function(function) | Const::FunctionInstance { function, .. },
                ..
            } => (Some(function.as_str()), false),
            _ => (None, false),
        };
        if let Some(body) = body
            && declarations
                .function(body)
                .is_some_and(|declaration| declaration.enclosing.is_some())
        {
            let bodies: &mut BTreeSet<&'a str> = if by_call { called } else { valued };
            bodies.insert(body);
        }
        for region in instruction_regions(instruction) {
            nested_bodies(region, declarations, called, valued);
        }
    }
}

/// The rows of `functions` that call each callee directly
/// ([`direct_call_target`]), in their regions too, each row once,
/// ascending.
pub fn direct_callers<'a>(
    functions: impl IntoIterator<Item = &'a MirFunction>,
) -> HashMap<String, Vec<usize>> {
    fn walk(block: &MirBlock, row: usize, out: &mut HashMap<String, Vec<usize>>) {
        for instruction in &block.instrs {
            if let Some(callee) = direct_call_target(instruction) {
                let rows = out.entry(callee.to_string()).or_default();
                if rows.last() != Some(&row) {
                    rows.push(row);
                }
            }
            for region in instruction_regions(instruction) {
                walk(region, row, out);
            }
        }
    }
    let mut callers = HashMap::new();
    for (row, function) in functions.into_iter().enumerate() {
        walk(&function.body, row, &mut callers);
    }
    callers
}
