//! The lowered form of `mem-2-reg`: upstream's `Mem2Reg.cpp` over a body
//! `lower-memory` lowered, whose allocations are `pop.stack_allocation`s.
//!
//! An allocation is promoted when every user is a `pop.load` through it or
//! a `pop.store` through it of a value other than its address
//! (`canPromote`), each of the allocation's type, origins aside, and each
//! stored value defined once or an entry register, as a lowered body's
//! registers are. Upstream asks nothing of the type, and neither does this
//! form: the slot form's test of a trivially register-passable type guards
//! a read that runs a copy constructor, which a load never does.
//!
//! The walk is the slot form's [`Promoter`], upstream's `processRegion`:
//! the allocation is a declaration, after which it holds nothing; a store
//! binds its current value; and a load's every use reads that value
//! instead (`replaceAllUsesWith`), or an `uninitmem` constant where it
//! holds nothing (`currValueOrUndef`). A store inside a region op makes
//! the allocation variant across each op between the store and the
//! allocation's own region, whose value the op's region arguments, init
//! operands, and results carry. Every region op is a control-flow node, so
//! no user crosses an opaque region (`userCrossesFunctionCFG`).

use super::{Mention, Promoter, collect_regions};
use crate::analysis::canonicalize::definition_counts;
use crate::analysis::pointer_uses::{Census, PointerUse, pointee, typed};
use mojito_mir::mir::{MirFunction, MirInstr, replace_register_reads, resolve_replacements};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

/// Promote each allocation of the lowered `function` that upstream's
/// `Mem2Reg` would promote to registers, and remove it; returns whether
/// any was.
pub(super) fn mem_2_reg(function: &mut MirFunction) -> bool {
    let census = Census::of(function);
    let definitions = definition_counts(&mut function.body, function.n_regs);
    let entry: HashSet<u32> = function.entry_regs.iter().map(|reg| reg.0).collect();
    let mut regions = Vec::new();
    collect_regions(&function.body, None, &mut regions, &mut 0);
    let mut promoted = BTreeSet::new();
    let mut types = HashMap::new();
    let mut variants: HashMap<usize, Vec<u32>> = HashMap::new();
    for &(allocation, home) in &census.allocations {
        let Some(element) = pointee(function, allocation) else {
            continue;
        };
        let uses = census.uses_of(allocation);
        let promotable = uses.iter().all(|(_, used)| match used {
            PointerUse::Load { dest } => typed(function, *dest, &element),
            PointerUse::Store { value } => {
                typed(function, *value, &element)
                    && (entry.contains(&value.0) || definitions.get(value.0 as usize) == Some(&1))
            }
            _ => false,
        });
        if !promotable {
            continue;
        }
        let mut crossed = BTreeSet::new();
        for &(region, ref used) in uses {
            if !matches!(used, PointerUse::Store { .. }) {
                continue;
            }
            let mut at = region;
            while at != home {
                let Some((holder, op)) = regions[at].parent else {
                    break;
                };
                crossed.insert(op);
                at = holder;
            }
        }
        for op in crossed {
            variants.entry(op).or_default().push(allocation.0);
        }
        promoted.insert(allocation.0);
        types.insert(allocation.0, element);
    }
    if promoted.is_empty() {
        return false;
    }
    let mention = |instruction: &MirInstr| match instruction {
        MirInstr::StackAllocation { dest, .. } => Some((dest.0, Mention::Declare)),
        MirInstr::PopLoad { dest, pointer } => Some((pointer.0, Mention::Read { dest: *dest })),
        MirInstr::PopStore { value, pointer } => Some((pointer.0, Mention::Store(*value))),
        _ => None,
    };
    let mut blocks = std::mem::take(&mut function.body);
    let mut promoter = Promoter {
        var_tys: &types,
        slots: &promoted,
        mention: &mention,
        replaced: Some(HashMap::new()),
        variants,
        scopes: Vec::new(),
        frames: Vec::new(),
        next_op: 0,
        n_regs: function.n_regs,
        fresh: Vec::new(),
        erased_results: HashSet::new(),
        erased: 0,
    };
    promoter.walk_region(&mut blocks, None, &Rc::from([]), &[]);
    let Promoter {
        replaced,
        n_regs,
        fresh,
        erased_results,
        erased,
        ..
    } = promoter;
    replace_register_reads(
        &mut blocks,
        &resolve_replacements(&replaced.unwrap_or_default()),
    );
    function.body = blocks;
    function.n_regs = n_regs;
    function.reg_types.extend(fresh);
    function
        .reg_types
        .retain(|reg, _| !erased_results.contains(reg));
    function
        .spans
        .0
        .retain(|reg, _| !erased_results.contains(reg));
    mojito_common::timing::count("promoted_allocations", promoted.len() as u64);
    mojito_common::timing::count("erased_allocation_instructions", erased as u64);
    true
}
