//! The call graph's strongly connected components, bottom-up.
//!
//! This is the walk upstream's inliners take over `CallGraphBase` with
//! `llvm::scc_iterator`, which the dialects' `automatic-inline` and
//! `remove-unused-params` and MIR's call-graph passes take.
//!
//! A node is a function by its row, and `edges[row]` lists the rows it
//! names: by a call, or by a function value it makes, as upstream's
//! `kgen.create_func_ptr` is an edge beside its `kgen.call`. The walk is
//! Tarjan's, whose components come out callees first.

use std::collections::HashSet;
use std::hash::BuildHasher;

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
