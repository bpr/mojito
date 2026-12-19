//! The call graph's strongly connected components, bottom-up.
//!
//! This is the walk upstream's inliners take over `CallGraphBase` with
//! `llvm::scc_iterator`, shared by MIR's call-graph passes and the
//! dialects' `automatic-inline` and `remove-unused-params`.
//!
//! A node is a function by its row, and `edges[row]` lists the rows it
//! names: by a call, or by a function value it makes, as upstream's
//! `kgen.create_func_ptr` is an edge beside its `kgen.call`. The walk is
//! Tarjan's, whose components come out callees first.
//!
//! The callees a pre-elaboration body names ([`followed_callees`],
//! [`call_targets`], [`nested_bodies`], [`direct_callers`]) are read here
//! for both copies of a call-graph pass, MIR's and the dialects', which
//! reads them off the body each generator stands for.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::BuildHasher;

use crate::mir::{
    Const, MirBlock, MirDeclarations, MirFunction, MirInstr, direct_call_target,
    instruction_regions, instruction_subscript_call, lifecycle_callees, named_lifted_bodies,
};

/// The rows of a call graph callees first, and what each component says.
pub struct BottomUp {
    /// Every row, each component's members together, callees first.
    pub order: Vec<usize>,
    /// The `followed` rows on a cycle of edges: in a component of more
    /// than one, or naming themselves.
    pub cyclic: HashSet<usize>,
    /// The `followed` rows whose edges reach such a cycle, the cyclic rows
    /// included.
    pub reaching: HashSet<usize>,
    /// The strongly connected component of each row, by the row of one of
    /// its members.
    pub components: Vec<usize>,
}

/// The rows of the graph `edges` lays out, callees first along its edges,
/// the `followed` rows on a cycle, the `followed` rows reaching one, and
/// each row's component.
#[must_use]
pub fn bottom_up<S: BuildHasher>(edges: &[Vec<usize>], followed: &HashSet<usize, S>) -> BottomUp {
    let rows = edges.len();
    let mut tarjan = Tarjan {
        edges,
        index: vec![None; rows],
        lowlink: vec![0; rows],
        on_stack: vec![false; rows],
        stack: Vec::new(),
        next: 0,
        order: Vec::with_capacity(rows),
        cyclic: HashSet::new(),
        reaching: HashSet::new(),
        components: vec![0; rows],
        followed: &|row| followed.contains(&row),
    };
    for row in 0..rows {
        if tarjan.index[row].is_none() {
            tarjan.visit(row);
        }
    }
    BottomUp {
        order: tarjan.order,
        cyclic: tarjan.cyclic,
        reaching: tarjan.reaching,
        components: tarjan.components,
    }
}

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

struct Tarjan<'a> {
    edges: &'a [Vec<usize>],
    index: Vec<Option<usize>>,
    lowlink: Vec<usize>,
    on_stack: Vec<bool>,
    stack: Vec<usize>,
    next: usize,
    order: Vec<usize>,
    cyclic: HashSet<usize>,
    reaching: HashSet<usize>,
    components: Vec<usize>,
    followed: &'a dyn Fn(usize) -> bool,
}

impl Tarjan<'_> {
    fn visit(&mut self, row: usize) {
        self.index[row] = Some(self.next);
        self.lowlink[row] = self.next;
        self.next += 1;
        self.stack.push(row);
        self.on_stack[row] = true;
        for &callee in &self.edges[row] {
            match self.index[callee] {
                None => {
                    self.visit(callee);
                    self.lowlink[row] = self.lowlink[row].min(self.lowlink[callee]);
                }
                Some(index) if self.on_stack[callee] => {
                    self.lowlink[row] = self.lowlink[row].min(index);
                }
                Some(_) => {}
            }
        }
        if Some(self.lowlink[row]) == self.index[row] {
            let mut component = Vec::new();
            while let Some(member) = self.stack.pop() {
                self.on_stack[member] = false;
                self.components[member] = row;
                component.push(member);
                if member == row {
                    break;
                }
            }
            let on_cycle = component.len() > 1 || self.edges[row].contains(&row);
            let followed: Vec<usize> = component
                .iter()
                .copied()
                .filter(|member| (self.followed)(*member))
                .collect();
            if on_cycle {
                self.cyclic.extend(followed.iter().copied());
            }
            // Every callee outside the component popped first, so its
            // answer is final.
            if on_cycle
                || component.iter().any(|member| {
                    self.edges[*member]
                        .iter()
                        .any(|callee| self.reaching.contains(callee))
                })
            {
                self.reaching.extend(followed);
            }
            self.order.extend(component);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every(rows: usize) -> HashSet<usize> {
        (0..rows).collect()
    }

    #[test]
    fn a_self_call_is_a_cycle_of_one() {
        let walk = bottom_up(&[vec![0], vec![0]], &every(2));
        assert_eq!(walk.order, [0, 1]);
        assert_eq!(walk.cyclic, HashSet::from([0]));
        assert_eq!(walk.reaching, HashSet::from([0, 1]));
    }

    #[test]
    fn two_callers_of_each_other_share_a_component() {
        let walk = bottom_up(&[vec![1], vec![0], vec![]], &every(3));
        assert_eq!(walk.components[0], walk.components[1]);
        assert_ne!(walk.components[0], walk.components[2]);
        assert_eq!(walk.cyclic, HashSet::from([0, 1]));
    }

    #[test]
    fn a_chain_into_a_cycle_reaches_it() {
        // 0 calls 1, which calls 2, which calls 1 back; 3 calls 0 too.
        let walk = bottom_up(&[vec![1], vec![2], vec![1], vec![0]], &every(4));
        assert_eq!(walk.cyclic, HashSet::from([1, 2]));
        assert_eq!(walk.reaching, HashSet::from([0, 1, 2, 3]));
        let unfollowed = bottom_up(&[vec![1], vec![2], vec![1], vec![0]], &HashSet::from([0]));
        assert!(unfollowed.cyclic.is_empty());
        assert!(unfollowed.reaching.is_empty());
    }

    #[test]
    fn callees_come_first() {
        // 0 calls 2 and 1; 1 calls 2.
        let walk = bottom_up(&[vec![2, 1], vec![2], vec![]], &every(3));
        assert_eq!(walk.order, [2, 1, 0]);
        assert!(walk.cyclic.is_empty());
    }
}
