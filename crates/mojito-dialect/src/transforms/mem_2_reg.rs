//! `mem-2-reg`: upstream's `Mem2Reg` (`Mem2Reg.cpp`), which promotes a
//! stack allocation to SSA values when every user is a load or a store, and
//! which upstream nests on each `kgen.generator` and each `kgen.func`.
//!
//! An allocation is promoted when every user is a `pop.load` through it, a
//! `pop.store` through it of a value other than its address, or a lifetime
//! marker, none across an op that is no control-flow node (`canPromote`,
//! [`user_crosses_function_cfg`]). As MIR's pass, it also asks that each
//! load and stored value be of the allocation's type, origins aside, and
//! that no error slot be the allocation, since `mojito.body` and
//! `lit.try` name theirs by register.
//!
//! The walk is upstream's `processRegion`: an allocation holds nothing
//! after it; a store binds its current value; a load's every use reads that
//! value instead, or an `#interp.uninitmem` constant where it holds nothing
//! (`currValueOrUndef`). A store beneath a node makes the allocation
//! variant across it, and the node's edges then carry its value: each
//! region a terminator enters takes an argument (`insertArgumentToRegion`),
//! each terminator an operand, the node an init operand when it enters
//! such a region itself (`insertVariants`), and a result, all found from
//! the function's [`CfgAnalysis`].
//!
//! The init operands are made before a region's arguments, as MIR's pass
//! makes them, so the two name the values they make alike. As MIR's pass
//! does, a body that promoted an allocation loses each lifetime marker left
//! naming none, where upstream's keeps the empty marker.

use std::rc::Rc;

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::{Op, op_cast};
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::utils::table::{HMap, HSet};
use pliron::value::Value;

use mojito_common::timing;
use mojito_mir::mir::Const;
use mojito_types::types::{lit_lowered_type, ref_pack_pointers};

use super::callees::Callees;
use super::control_flow_utils::user_crosses_function_cfg;
use super::pointer_uses::{PointerUse, pointee, pointer_uses};
use super::run_folding;
use super::trivial_types::TrivialTypes;
use crate::export::value_register;
use crate::fold::FoldAdaptor;
use crate::hlcf::cfg::CfgAnalysis;
use crate::hlcf::interfaces::{ControlFlowNode, ControlFlowTerminator};
use crate::lit::ops::{ELSE_REGION, TryOp};
use crate::mojito::lifecycle::ValueCopyOp;
use crate::pop::atomic::is_atomic_access;
use crate::pop::memory::{
    LoadOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp, StackAllocationOp, StoreOp,
};
use crate::rewriter::{
    PatternRewriter, error_slots, indexed_region_blocks, nested_ops, operands, region_blocks,
    remove_operands,
};

/// The pass's name, upstream's flag spelling.
pub const PASS_NAME: &str = "mem-2-reg";

/// `mem-2-reg` over one function op of a `builtin.module`.
#[derive(Debug, Default, Clone, Copy)]
pub struct Mem2RegPass;

impl Pass for Mem2RegPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        run_folding(PASS_NAME, op, ctx, analyses, |ctx, types, callees| {
            promote(ctx, op, types, callees)
        })
    }
}

/// Promote each allocation of `function` upstream's `Mem2Reg` would, and
/// erase it; returns whether any was.
fn promote(
    ctx: &mut Context,
    function: Ptr<Operation>,
    types: &TrivialTypes,
    callees: &Callees,
) -> Result<bool> {
    let cfg = CfgAnalysis::new(ctx, function);
    let constants = |_: &Context, _: Value| None;
    let adaptor = FoldAdaptor::new(types, callees, &constants);
    let mut state = PromotionState {
        cfg: &cfg,
        types,
        error_slots: error_slots(ctx, function),
        rewriter: PatternRewriter::new(ctx, function, adaptor),
        scopes: Vec::new(),
        promoted: Vec::new(),
        elements: HMap::default(),
        term_variants: HMap::default(),
        node_variants: HMap::default(),
        elided: 0,
        erased: 0,
    };
    for block in region_blocks(ctx, function) {
        state.term_variants.clear();
        state.node_variants.clear();
        state.open_scope();
        state.process_block(ctx, block)?;
        state.close_scope(ctx);
    }
    if state.elided > 0 {
        erase_empty_markers(ctx, function);
    }
    timing::count("promoted_allocations", state.elided as u64);
    timing::count("erased_allocation_instructions", state.erased as u64);
    Ok(state.elided > 0)
}

/// Erase each lifetime marker of `function` that names no allocation, as
/// MIR's pass erases them from a body it promoted in
/// (`mojito_mir::mir::erase_lifetime_markers`).
fn erase_empty_markers(ctx: &mut Context, function: Ptr<Operation>) {
    let empty: Vec<_> = nested_ops(ctx, function)
        .into_iter()
        .filter(|&op| {
            (Operation::is_op::<StackAllocLifetimeStartOp>(op, ctx)
                || Operation::is_op::<StackAllocLifetimeEndOp>(op, ctx))
                && op.deref(ctx).get_num_operands() == 0
        })
        .collect();
    for op in empty {
        Operation::erase(op, ctx);
    }
}

/// Upstream's `PromotionState` and the maps `processRegion` threads: the
/// promoted allocations visible at the walk's point, each region's
/// bindings in a scope of its own, innermost last.
struct PromotionState<'a> {
    cfg: &'a CfgAnalysis,
    types: &'a TrivialTypes,
    error_slots: HSet<u32>,
    rewriter: PatternRewriter<'a>,
    scopes: Vec<Scope>,
    /// Each allocation promoted, in order; a scope's are those above its
    /// watermark.
    promoted: Vec<Value>,
    /// The type each promoted allocation holds.
    elements: HMap<Value, TypeHandle>,
    /// The variant allocations each terminator carries.
    term_variants: HMap<Ptr<Operation>, Rc<[Value]>>,
    /// The promoted allocations variant across each node not yet walked,
    /// in promotion order.
    node_variants: HMap<Ptr<Operation>, Vec<Value>>,
    elided: usize,
    erased: usize,
}

/// One region's bindings: each allocation's current value, `None` while it
/// holds nothing.
struct Scope {
    bindings: HMap<Value, Option<Value>>,
    watermark: usize,
}

impl PromotionState<'_> {
    /// Walk the ops of `block`, promoting each allocation it can.
    fn process_block(&mut self, ctx: &mut Context, block: Ptr<BasicBlock>) -> Result<()> {
        let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
        for op in ops {
            let atomic = is_atomic_access(ctx, op);
            if Operation::is_op::<StackAllocationOp>(op, ctx) {
                self.promote(ctx, op);
            } else if Operation::is_op::<LoadOp>(op, ctx) && !atomic {
                self.elide_load(ctx, op)?;
            } else if Operation::is_op::<StackAllocLifetimeStartOp>(op, ctx)
                || Operation::is_op::<StackAllocLifetimeEndOp>(op, ctx)
            {
                self.erase_markers(ctx, op);
            } else if Operation::is_op::<StoreOp>(op, ctx) && !atomic {
                let (value, pointer) = {
                    let store = op.deref(ctx);
                    (store.get_operand(0), store.get_operand(1))
                };
                if self.contains(pointer) {
                    self.bind(pointer, Some(value));
                    Operation::erase(op, ctx);
                    self.erased += 1;
                }
            } else {
                self.process_op(ctx, op)?;
            }
        }
        Ok(())
    }

    /// Carry the variant values along the edges of `op`, a terminator, or
    /// walk its regions.
    fn process_op(&mut self, ctx: &mut Context, op: Ptr<Operation>) -> Result<()> {
        let dynamic = Operation::get_op_dyn(op, ctx);
        if let Some(terminator) = op_cast::<dyn ControlFlowTerminator>(dynamic.as_ref()) {
            let Some(variant) = self.term_variants.get(&op).cloned() else {
                return Ok(());
            };
            let values = self.current_values(ctx, &variant, op)?;
            terminator.insert_variants(ctx, &values);
            return Ok(());
        }
        if op.deref(ctx).num_regions() == 0 {
            return Ok(());
        }
        let Some(node) = op_cast::<dyn ControlFlowNode>(dynamic.as_ref()) else {
            // `can_promote` refused each allocation used across the op, so
            // its regions share the walk's state.
            for block in region_blocks(ctx, op) {
                self.process_block(ctx, block)?;
            }
            return Ok(());
        };
        self.process_node(ctx, op, node)
    }

    /// Walk the regions of the node `op`, carrying the allocations variant
    /// across it through its regions' arguments, its init operands, and its
    /// results.
    fn process_node(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        node: &dyn ControlFlowNode,
    ) -> Result<()> {
        let variant: Rc<[Value]> = self.node_variants.remove(&op).unwrap_or_default().into();
        let regions = op.deref(ctx).num_regions();
        let mut region_preds = vec![false; regions];
        let mut parent_preds = vec![false; regions];
        if !variant.is_empty() {
            for &pred in self.cfg.predecessors_of((op, None)) {
                self.term_variants
                    .entry(pred)
                    .or_insert_with(|| Rc::clone(&variant));
            }
            for index in 0..regions {
                for &pred in self.cfg.predecessors_of((op, Some(index))) {
                    if pred == op {
                        parent_preds[index] = true;
                    } else {
                        self.term_variants
                            .entry(pred)
                            .or_insert_with(|| Rc::clone(&variant));
                        region_preds[index] = true;
                    }
                }
            }
        }
        // A stub `else` stands for no region: it takes the variant values
        // whether or not the `try` region yields, so it still passes its
        // arguments on, and they name no register.
        let stub = Operation::get_op::<TryOp>(op, ctx)
            .is_some_and(|try_op| try_op.has_stub_else(ctx))
            .then_some(ELSE_REGION);
        if let Some(index) = stub {
            region_preds[index] = true;
        }
        let mut parent_has_init = false;
        for (index, block) in indexed_region_blocks(ctx, op) {
            let mut arguments = Vec::new();
            if !variant.is_empty() && region_preds[index] {
                if !parent_has_init && parent_preds[index] {
                    parent_has_init = true;
                    let init = self.current_values(ctx, &variant, op)?;
                    node.insert_variants(ctx, &init);
                }
                for &alloc in variant.iter() {
                    let ty = self.element(alloc)?;
                    let argument = node.insert_argument_to_region(ctx, ty, index);
                    if stub != Some(index) {
                        self.rewriter.adopt_argument(ctx, argument);
                    }
                    arguments.push(argument);
                }
            }
            self.open_scope();
            for (&alloc, argument) in variant.iter().zip(arguments) {
                self.bind(alloc, Some(argument));
            }
            self.process_block(ctx, block)?;
            self.close_scope(ctx);
        }
        for &alloc in variant.iter() {
            let ty = self.element(alloc)?;
            let result = self.rewriter.push_result(ctx, op, ty);
            self.bind(alloc, Some(result));
        }
        Ok(())
    }

    /// Start tracking the allocation `op`, which holds nothing yet, when it
    /// can be promoted (`canPromote`).
    fn promote(&mut self, ctx: &Context, op: Ptr<Operation>) {
        let alloc = op.deref(ctx).get_result(0);
        if let Some(element) = self.promotable(ctx, op, alloc) {
            self.elements.insert(alloc, element);
            self.bind(alloc, None);
            self.promoted.push(alloc);
        }
    }

    /// The type the allocation `op`, defining `alloc`, holds, when it can
    /// be promoted; it is then recorded as variant across each node a store
    /// of it is beneath.
    fn promotable(
        &mut self,
        ctx: &Context,
        op: Ptr<Operation>,
        alloc: Value,
    ) -> Option<TypeHandle> {
        let named = value_register(ctx, alloc).is_ok_and(|reg| self.error_slots.contains(&reg));
        let pointee = pointee(ctx, alloc).filter(|_| !named)?;
        let element = lit_lowered_type(&self.types.export(ctx, pointee).ok()?);
        let typed = |value: Value| {
            self.types
                .export(ctx, value.get_type(ctx))
                .is_ok_and(|ty| lit_lowered_type(&ty) == element)
        };
        let mut variant_nodes: Vec<Ptr<Operation>> = Vec::new();
        let mut enclosing = Vec::new();
        for (user, used) in pointer_uses(ctx, alloc) {
            match used {
                PointerUse::Lifetime => {}
                PointerUse::Load => {
                    let loaded = user.deref(ctx).get_result(0);
                    if user_crosses_function_cfg(ctx, op, user, None) || !typed(loaded) {
                        return None;
                    }
                }
                PointerUse::Store { value } => {
                    enclosing.clear();
                    if !typed(value)
                        || user_crosses_function_cfg(ctx, op, user, Some(&mut enclosing))
                    {
                        return None;
                    }
                    for &node in &enclosing {
                        if !variant_nodes.contains(&node) {
                            variant_nodes.push(node);
                        }
                    }
                }
                _ => return None,
            }
        }
        for node in variant_nodes {
            self.node_variants.entry(node).or_default().push(alloc);
        }
        Some(pointee)
    }

    /// Give each use of the load `op` through a promoted allocation the
    /// allocation's current value, and erase it.
    fn elide_load(&mut self, ctx: &mut Context, op: Ptr<Operation>) -> Result<()> {
        let pointer = op.deref(ctx).get_operand(0);
        if !self.contains(pointer) {
            return Ok(());
        }
        let value = self.current_or_undef(ctx, pointer, op)?;
        let loaded = op.deref(ctx).get_result(0);
        // A reference pack's slot read at the `!kgen.struct` of pointers it
        // lowers to (a discharged `get_as_kgen_pack` rebind) is a copy at
        // that type.
        let element = pointee(ctx, pointer).and_then(|ty| self.types.export(ctx, ty).ok());
        let pointers = element.as_ref().and_then(ref_pack_pointers);
        let read = self.types.export(ctx, loaded.get_type(ctx)).ok();
        if pointers.is_some() && pointers == read {
            let ty = loaded.get_type(ctx);
            let copy = ValueCopyOp::new(ctx, value, ty).get_operation();
            copy.insert_before(ctx, op);
            self.rewriter.replace_result(ctx, op, loaded, copy);
        } else {
            loaded.replace_all_uses_with(ctx, &value);
        }
        Operation::erase(op, ctx);
        self.erased += 1;
        Ok(())
    }

    /// Remove each promoted allocation from the lifetime marker `op`, and
    /// erase the marker when it names no other.
    fn erase_markers(&self, ctx: &mut Context, op: Ptr<Operation>) {
        let named = operands(ctx, op);
        let promoted: Vec<usize> = (0..named.len())
            .filter(|&index| self.contains(named[index]))
            .collect();
        if promoted.is_empty() {
            return;
        }
        if promoted.len() == named.len() {
            Operation::erase(op, ctx);
        } else {
            remove_operands(ctx, op, &promoted);
        }
    }

    /// The current value of each of `allocs` at `user`.
    fn current_values(
        &mut self,
        ctx: &mut Context,
        allocs: &[Value],
        user: Ptr<Operation>,
    ) -> Result<Vec<Value>> {
        allocs
            .iter()
            .map(|&alloc| self.current_or_undef(ctx, alloc, user))
            .collect()
    }

    /// The current value of `alloc`, or an `#interp.uninitmem` constant made
    /// before `user` and bound in the innermost scope when it holds nothing
    /// (`currValueOrUndef`).
    fn current_or_undef(
        &mut self,
        ctx: &mut Context,
        alloc: Value,
        user: Ptr<Operation>,
    ) -> Result<Value> {
        let bound = self
            .scopes
            .iter()
            .rev()
            .find_map(|scope| scope.bindings.get(&alloc))
            .copied()
            .flatten();
        if let Some(value) = bound {
            return Ok(value);
        }
        let ty = self.element(alloc)?;
        let undef = self
            .rewriter
            .typed_constant_before(ctx, user, &Const::UninitMem, ty)?;
        self.bind(alloc, Some(undef));
        Ok(undef)
    }

    /// Whether `value` is a promoted allocation visible here.
    fn contains(&self, value: Value) -> bool {
        self.scopes
            .iter()
            .any(|scope| scope.bindings.contains_key(&value))
    }

    /// The type the promoted allocation `alloc` holds.
    fn element(&self, alloc: Value) -> Result<TypeHandle> {
        self.elements.get(&alloc).copied().map_or_else(
            || input_err_noloc!("`mem-2-reg` carries only an allocation it promoted"),
            Ok,
        )
    }

    /// Bind `alloc` to `value` in the innermost scope (`forWrite`).
    fn bind(&mut self, alloc: Value, value: Option<Value>) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.bindings.insert(alloc, value);
        }
    }

    fn open_scope(&mut self) {
        self.scopes.push(Scope {
            bindings: HMap::default(),
            watermark: self.promoted.len(),
        });
    }

    /// Close the innermost scope, erasing each allocation promoted within
    /// it.
    fn close_scope(&mut self, ctx: &mut Context) {
        let Some(scope) = self.scopes.pop() else {
            return;
        };
        for alloc in self.promoted.split_off(scope.watermark) {
            if let Some(op) = alloc.defining_op() {
                Operation::erase(op, ctx);
                self.elided += 1;
                self.erased += 1;
            }
        }
    }
}
