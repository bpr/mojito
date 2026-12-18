//! `automatic-inline`: upstream's `AutomaticInline`
//! (`lib/Transforms/AutomaticInline.cpp`) over a module's `kgen.func` ops,
//! which its first optimization pipeline after elaboration runs.
//!
//! - **The call graph** (`CallGraphBase::build`) has a node per
//!   `kgen.func`, in module order, and an edge per op of a body, walked
//!   post-order, naming a function of the module: a `kgen.call`, and a
//!   function value a `kgen.param_constant` or a `mojito.closure_make`
//!   makes, upstream's `kgen.create_func_ptr`. A `kgen.call_indirect` is no
//!   edge.
//! - **The walk** is the graph's strongly connected components bottom-up
//!   (`mojito_mir::mir::call_graph`), the walk MIR's copy takes.
//! - **`canInlineCallee`**: a callee outside the caller's component, as MIR
//!   decides it.
//! - **`shouldInlineCallee`**: never a `@no_inline` callee, an undecorated
//!   one whose price (`transforms::inline_cost`) is below
//!   `AUTOMATIC_INLINE_SIZE_BOUND`, and any other.
//! - **Per function**, the module initializer aside, the callsites a
//!   post-order walk finds are spliced in order ([`inline_region`]), but
//!   for those a splice erased with the error region of the call it
//!   spliced, each single-exit scope folded at once ([`fold_trivial_loop`]),
//!   and then
//!   [`AUTOMATIC_INLINE_PIPELINE`] runs over the function, inlined into or
//!   not, as upstream's `completeFunctionProcessing` does.
//!
//! A function that records its callees' removed parameters
//! (`mojito.body`) gains a record for each function it calls once
//! something is spliced into it, as MIR's `record_lowered_callees` adds
//! them.

use std::collections::{HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{Analysis, AnalysisManager, Pass, PassResult};
use pliron::result::Result;

use mojito_checked::declaration::InlineLevel;
use mojito_common::timing;
use mojito_mir::mir::call_graph::{BottomUp, bottom_up};
use mojito_mir::mir::inline_cost::AUTOMATIC_INLINE_SIZE_BOUND;
use mojito_mir::mir::{Const, MODULE_INITIALIZER};

use super::callees::Callees;
use super::canonicalize::CanonicalizePass;
use super::cse::CsePass;
use super::hoist_trivial_invariants::HoistTrivialInvariantsPass;
use super::inline_cost::inline_cost;
use super::inlining_utils::{fold_trivial_loop, inline_region, record_callee_params};
use super::mem_2_reg::Mem2RegPass;
use super::simplify_cf::SimplifyCfPass;
use super::sroa::SroaPass;
use super::stack_reuse::StackReusePass;
use super::trivial_types::TrivialTypes;
use crate::kgen::call::{CallOp, CallOpInterface};
use crate::kgen::constant::{ParamConstantOp, export_constant};
use crate::kgen::ops::{FuncOp, Signature};
use crate::mojito::aggregate::ClosureMakeOp;
use crate::mojito::{ATTR_KEY_MOJITO_BODY, BodyAttr, CalleeParams};
use crate::rewriter::{named_register_bound, region_blocks};

/// The pass's name, upstream's flag spelling.
pub const PASS_NAME: &str = "automatic-inline";

/// The function pipeline upstream's `AutomaticInline` nests.
///
/// In order: `SimplifyCF`, `SROA`, `Mem2Reg`, `Canonicalizer`, `CSEPass`,
/// `HoistTrivialInvariants`, `Canonicalizer`, `SimplifyCF`, `SROA`,
/// `Mem2Reg`, `StackReuse`, `CSEPass`, and `Canonicalizer`.
pub const AUTOMATIC_INLINE_PIPELINE: &[fn() -> Box<dyn Pass>] = &[
    || Box::new(SimplifyCfPass),
    || Box::new(SroaPass),
    || Box::new(Mem2RegPass),
    || Box::new(CanonicalizePass),
    || Box::new(CsePass),
    || Box::new(HoistTrivialInvariantsPass),
    || Box::new(CanonicalizePass),
    || Box::new(SimplifyCfPass),
    || Box::new(SroaPass),
    || Box::new(Mem2RegPass),
    || Box::new(StackReusePass),
    || Box::new(CsePass),
    || Box::new(CanonicalizePass),
];

/// `automatic-inline` over a `builtin.module`.
#[derive(Debug, Default, Clone, Copy)]
pub struct AutomaticInlinePass;

impl Pass for AutomaticInlinePass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a `builtin.module`"
            );
        };
        // Splicing adds and removes no function, struct, or declaration, so
        // both stay what they are for the whole walk.
        let types = TrivialTypes::compute(op, ctx, analyses)?;
        let callees = Callees::compute(op, ctx, analyses)?;
        let graph = CallGraph::build(ctx, module, (&types, &callees))?;
        let walk = bottom_up(&graph.edges, &graph.followed);
        let mut changed = false;
        let mut spliced = 0;
        for &row in &walk.order {
            let (symbol, function) = &graph.nodes[row];
            if symbol == MODULE_INITIALIZER {
                continue;
            }
            let inlined = graph.inline_into(ctx, row, &walk, (&types, &callees))?;
            spliced += inlined;
            changed |= inlined > 0;
            for build in AUTOMATIC_INLINE_PIPELINE {
                let result = build().run(*function, ctx, analyses)?;
                changed |= matches!(result.ir_changed, IRStatus::Changed);
            }
        }
        timing::count("inlined_calls", spliced as u64);
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::from(changed);
        result.set_preserved::<TrivialTypes>();
        result.set_preserved::<Callees>();
        Ok(result)
    }
}

/// Upstream's `CallGraphBase` over a module's `kgen.func` ops.
struct CallGraph {
    /// Each function, by its symbol, in module order.
    nodes: Vec<(String, Ptr<Operation>)>,
    rows: HashMap<String, usize>,
    /// The rows of the functions MIR declares, the only ones a call may
    /// splice.
    followed: HashSet<usize>,
    /// The rows each function names, in the order a post-order walk of its
    /// body meets them, each once.
    edges: Vec<Vec<usize>>,
}

impl CallGraph {
    fn build(
        ctx: &Context,
        module: ModuleOp,
        (types, callees): (&TrivialTypes, &Callees),
    ) -> Result<Self> {
        let mut nodes = Vec::new();
        for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
            if Operation::is_op::<FuncOp>(op, ctx) {
                nodes.push((Signature::of(ctx, op)?.symbol, op));
            }
        }
        let rows: HashMap<String, usize> = nodes
            .iter()
            .enumerate()
            .map(|(row, (symbol, _))| (symbol.clone(), row))
            .collect();
        let mut followed = HashSet::new();
        for (row, (symbol, _)) in nodes.iter().enumerate() {
            if callees.callee(ctx, symbol)?.is_some() {
                followed.insert(row);
            }
        }
        let mut edges = Vec::with_capacity(nodes.len());
        for (_, function) in &nodes {
            let mut named = Vec::new();
            for op in post_order(ctx, *function) {
                if let Some(symbol) = function_named(ctx, op, types)?
                    && let Some(&row) = rows.get(&symbol)
                    && followed.contains(&row)
                    && !named.contains(&row)
                {
                    named.push(row);
                }
            }
            edges.push(named);
        }
        Ok(Self {
            nodes,
            rows,
            followed,
            edges,
        })
    }

    /// Splice into the function at `row` each call of a callee
    /// `canInlineCallee` and `shouldInlineCallee` admit, and record what
    /// the splices leave it calling; returns how many calls it spliced.
    fn inline_into(
        &self,
        ctx: &mut Context,
        row: usize,
        walk: &BottomUp,
        analyses: (&TrivialTypes, &Callees),
    ) -> Result<usize> {
        let function = self.nodes[row].1;
        let mut next = named_register_bound(ctx, function);
        let calls: Vec<CallOp> = post_order(ctx, function)
            .into_iter()
            .filter_map(|op| Operation::get_op::<CallOp>(op, ctx))
            .collect();
        let mut spliced = 0;
        let mut erased = HashSet::new();
        for call in calls {
            if erased.contains(&call.get_operation()) {
                continue;
            }
            let Some(callee) = call
                .callee(ctx)
                .and_then(|callee| self.readable(row, &callee.symbol, walk))
            else {
                continue;
            };
            if !should_inline_callee(ctx, self.nodes[callee].1, analyses)? {
                continue;
            }
            if let Some(scope) =
                inline_region(ctx, call, self.nodes[callee].1, &mut next, analyses)?
            {
                erased.extend(scope.erased);
                if scope.single_exit {
                    fold_trivial_loop(ctx, scope.scope);
                }
                spliced += 1;
            }
        }
        if spliced > 0 {
            self.record_lowered_callees(ctx, row, walk);
        }
        Ok(spliced)
    }

    /// The row of the callee `symbol` a call of the function at `row` may
    /// splice (`canInlineCallee`): a function MIR declares, outside the
    /// caller's strongly connected component.
    fn readable(&self, row: usize, symbol: &str, walk: &BottomUp) -> Option<usize> {
        let &callee = self.rows.get(symbol)?;
        (self.followed.contains(&callee) && walk.components[callee] != walk.components[row])
            .then_some(callee)
    }

    /// Record in the `mojito.body` of the function at `row` the removed
    /// parameters of each function it calls that it records none for and
    /// whose body it could splice, as MIR's `record_lowered_callees` does
    /// after a splice.
    fn record_lowered_callees(&self, ctx: &Context, row: usize, walk: &BottomUp) {
        let function = self.nodes[row].1;
        let recorded: HashSet<String> =
            body_attr(ctx, function).map_or_else(HashSet::new, |body| {
                body.callee_removed_params
                    .into_iter()
                    .map(|entry| entry.callee)
                    .collect()
            });
        let mut added: Vec<CalleeParams> = Vec::new();
        for op in post_order(ctx, function) {
            let Some(symbol) =
                Operation::get_op::<CallOp>(op, ctx).and_then(|call| call.callee(ctx))
            else {
                continue;
            };
            let symbol = symbol.symbol;
            if recorded.contains(&symbol) || added.iter().any(|entry| entry.callee == symbol) {
                continue;
            }
            let Some(callee) = self.readable(row, &symbol, walk) else {
                continue;
            };
            let params = body_attr(ctx, self.nodes[callee].1)
                .map_or_else(Vec::new, |body| body.removed_params);
            added.push(CalleeParams {
                callee: symbol,
                params,
            });
        }
        record_callee_params(ctx, function, &added);
    }
}

/// Whether a call of `callee` is inlined (`shouldInlineCallee`), as MIR's
/// `Admission::Automatic` decides: never a `@no_inline` callee, an
/// undecorated one whose price is below `AUTOMATIC_INLINE_SIZE_BOUND`, and
/// any other.
fn should_inline_callee(
    ctx: &Context,
    callee: Ptr<Operation>,
    (types, callees): (&TrivialTypes, &Callees),
) -> Result<bool> {
    let symbol = Signature::of(ctx, callee)?.symbol;
    let Some(declared) = callees.callee(ctx, &symbol)? else {
        return Ok(false);
    };
    Ok(match declared.declaration.inline {
        InlineLevel::Never => false,
        InlineLevel::Automatic => {
            inline_cost(ctx, callee, types, callees)? < AUTOMATIC_INLINE_SIZE_BOUND
        }
        InlineLevel::Always | InlineLevel::NoDebug | InlineLevel::Builtin => true,
    })
}

/// The function `op` names, upstream's `KGENCallOpInterface` edge: a
/// `kgen.call`'s callee, a `mojito.closure_make`'s, or the function a
/// `kgen.param_constant` holds.
fn function_named(
    ctx: &Context,
    op: Ptr<Operation>,
    types: &TrivialTypes,
) -> Result<Option<String>> {
    if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
        return Ok(call.callee(ctx).map(|callee| callee.symbol));
    }
    if let Some(closure) = Operation::get_op::<ClosureMakeOp>(op, ctx) {
        return Ok(closure.callee(ctx).map(|callee| callee.symbol));
    }
    let Some(constant) =
        Operation::get_op::<ParamConstantOp>(op, ctx).and_then(|constant| constant.constant(ctx))
    else {
        return Ok(None);
    };
    Ok(match export_constant(ctx, types.params(), &constant)? {
        Const::Function(function) | Const::FunctionInstance { function, .. } => {
            Some(function.to_string())
        }
        _ => None,
    })
}

/// Every op in the body of `function`, each after the ops of its regions,
/// as MLIR's `region.walk` visits them.
fn post_order(ctx: &Context, function: Ptr<Operation>) -> Vec<Ptr<Operation>> {
    fn walk(ctx: &Context, block: Ptr<BasicBlock>, out: &mut Vec<Ptr<Operation>>) {
        for op in block.deref(ctx).iter(ctx) {
            for region in region_blocks(ctx, op) {
                walk(ctx, region, out);
            }
            out.push(op);
        }
    }
    let mut ops = Vec::new();
    for block in region_blocks(ctx, function) {
        walk(ctx, block, &mut ops);
    }
    ops
}

/// The `mojito.body` of `function`.
fn body_attr(ctx: &Context, function: Ptr<Operation>) -> Option<BodyAttr> {
    function
        .deref(ctx)
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .cloned()
}
