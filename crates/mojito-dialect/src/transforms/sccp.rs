//! `sccp`: upstream's `SCCP`, MLIR's sparse conditional constant
//! propagation, which upstream nests on each `kgen.generator` and each
//! `kgen.func`.
//!
//! Each value takes a lattice element: unknown, one constant, or
//! overdefined, as a function's arguments are. The walk enters a region only
//! where control can, as each op's and terminator's targets say
//! ([`ControlFlowNode`], [`ControlFlowTerminator`]):
//!
//! - an `hlcf.if` enters the arm its condition selects, or both, and a
//!   condition not known yet neither; an `hlcf.if_elifcond_yield` goes on the
//!   same way;
//! - an `hlcf.match` enters its first case, and an `hlcf.match_next` the next;
//!   its results are overdefined;
//! - an `hlcf.loop` enters its body, and an `hlcf.continue` enters it again;
//! - every region of any other op is entered, its arguments and the op's
//!   results overdefined, as upstream's generic path leaves them.
//!
//! An edge meets each value it defines with the one it carries. An op's one
//! result is the constant its fold ([`FoldInterface`](crate::fold::FoldInterface))
//! gives over its operands' elements, unknown while an operand is, and
//! overdefined otherwise. The walk repeats until nothing changes.
//!
//! Each op that folds over the final lattice then becomes a constant, at its
//! region's entry once per value ([`OperationFolder`]). No region op and no
//! terminator is rewritten: the `canonicalize` after the pass decides an `if`
//! on a constant.
//!
//! Upstream's own walk differs from this one (R1262).

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::{op_cast, op_impls};
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::utils::table::{HMap, HSet};
use pliron::value::Value;

use mojito_common::timing;

use super::callees::Callees;
use super::fold_utils::OperationFolder;
use super::run_folding;
use super::trivial_types::TrivialTypes;
use crate::fold::{FoldAdaptor, FoldInterface, FoldResult, defining_constant, fold};
use crate::hlcf::interfaces::{
    ControlFlowNode, ControlFlowTarget, ControlFlowTerminator, parent_node,
};
use crate::hlcf::ops::{IfElifCondYieldOp, IfOp, LoopOp, MatchOp};
use crate::kgen::constant::ParamConstantOp;
use crate::kgen::param::ParamKey;
use crate::kgen::param::order::same_value;
use crate::rewriter::{
    PatternRewriter, arguments, nested_ops, operands, region_block, region_blocks, results,
};

/// The pass's name, MLIR's.
pub const PASS_NAME: &str = "sccp";

/// `sccp` over one function op of a `builtin.module`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SccpPass;

impl Pass for SccpPass {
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
            propagate(ctx, op, types, callees)
        })
    }
}

/// Propagate the constants of `function` over its executable regions and
/// replace each op they decide by its constant; returns whether any was.
fn propagate(
    ctx: &mut Context,
    function: Ptr<Operation>,
    types: &TrivialTypes,
    callees: &Callees,
) -> Result<bool> {
    let mut solver = Solver {
        types,
        callees,
        lattice: HMap::default(),
        executable: HSet::default(),
        changed: true,
    };
    while std::mem::take(&mut solver.changed) {
        solver.visit_every_region(ctx, function);
    }
    let constants = |_: &Context, value| solver.constant(value);
    let adaptor = FoldAdaptor::new(types, callees, &constants);
    let folded: Vec<_> = nested_ops(ctx, function)
        .into_iter()
        .filter_map(|op| match fold(ctx, op, &adaptor)? {
            FoldResult::Constant(k) => Some((op, k)),
            FoldResult::Operand(_) | FoldResult::RetypedOperand(_) => None,
        })
        .collect();
    timing::count("folded_constants", folded.len() as u64);
    if folded.is_empty() {
        return Ok(false);
    }
    let mut rewriter = PatternRewriter::new(ctx, function, adaptor);
    let mut created = HSet::default();
    for (op, k) in folded {
        created.extend(rewriter.replace_by_constant(ctx, op, k)?);
    }
    OperationFolder::materialize(ctx, function, types, Some(&created))?;
    Ok(true)
}

/// A value's element of the lattice, above the unknown one, which a value
/// without an element has.
#[derive(Clone)]
enum Element {
    Constant(ParamKey),
    Overdefined,
}

/// The fixpoint's state: each value's element, the blocks control can enter,
/// and whether a walk added to either.
struct Solver<'a> {
    types: &'a TrivialTypes,
    callees: &'a Callees,
    lattice: HMap<Value, Element>,
    executable: HSet<Ptr<BasicBlock>>,
    changed: bool,
}

impl Solver<'_> {
    /// Visit the ops of the executable block `block`, with the executable
    /// regions of its region ops.
    fn visit_block(&mut self, ctx: &Context, block: Ptr<BasicBlock>) {
        for op in block.deref(ctx).iter(ctx) {
            let dynamic = Operation::get_op_dyn(op, ctx);
            if let Some(node) = op_cast::<dyn ControlFlowNode>(dynamic.as_ref()) {
                self.visit_node(ctx, op, node);
            } else if let Some(terminator) = op_cast::<dyn ControlFlowTerminator>(dynamic.as_ref())
            {
                self.visit_terminator(ctx, op, terminator);
            } else {
                self.visit_operation(ctx, op, op_impls::<dyn FoldInterface>(dynamic.as_ref()));
            }
        }
    }

    /// Enter the regions control reaches from the region op `op`, then visit
    /// each executable one.
    fn visit_node(&mut self, ctx: &Context, op: Ptr<Operation>, node: &dyn ControlFlowNode) {
        if !enters_by_target(ctx, op) {
            self.overdefine(ctx, results(ctx, op));
            return self.visit_every_region(ctx, op);
        }
        if Operation::is_op::<MatchOp>(op, ctx) {
            self.overdefine(ctx, results(ctx, op));
        }
        if !self.awaits_condition(ctx, op) {
            let constants = self.constants(ctx, op);
            self.enter(ctx, op, node.entry_targets(ctx, &constants));
        }
        for block in region_blocks(ctx, op) {
            if self.executable.contains(&block) {
                self.visit_block(ctx, block);
            }
        }
    }

    /// Follow the edges of the terminator `op` to the node it belongs to,
    /// unless that one's regions are all entered already.
    fn visit_terminator(
        &mut self,
        ctx: &Context,
        op: Ptr<Operation>,
        terminator: &dyn ControlFlowTerminator,
    ) {
        let node = parent_node(ctx, op).filter(|node| enters_by_target(ctx, *node));
        if let Some(node) = node
            && !self.awaits_condition(ctx, op)
        {
            let constants = self.constants(ctx, op);
            self.enter(ctx, node, terminator.branch_targets(ctx, &constants));
        }
    }

    /// Meet each result of `op` with the value it computes, which an op that
    /// `folds` computes once no operand is unknown.
    fn visit_operation(&mut self, ctx: &Context, op: Ptr<Operation>, folds: bool) {
        let results = results(ctx, op);
        let constant = if Operation::is_op::<ParamConstantOp>(op, ctx) {
            defining_constant(ctx, results[0])
        } else {
            let constants = |_: &Context, value| self.constant(value);
            let adaptor = FoldAdaptor::new(self.types, self.callees, &constants);
            match fold(ctx, op, &adaptor) {
                Some(FoldResult::Constant(k)) => Some(k),
                _ => None,
            }
        };
        if let (Some(k), [result]) = (constant, results.as_slice()) {
            return self.meet(ctx, *result, Element::Constant(k));
        }
        let waits = folds
            && operands(ctx, op)
                .iter()
                .any(|operand| !self.lattice.contains_key(operand));
        if !waits {
            self.overdefine(ctx, results);
        }
    }

    /// Visit every region of `op`, its arguments overdefined: upstream's
    /// generic path, and how it starts on a function.
    fn visit_every_region(&mut self, ctx: &Context, op: Ptr<Operation>) {
        for block in region_blocks(ctx, op) {
            self.overdefine(ctx, arguments(ctx, block));
            self.visit_block(ctx, block);
        }
    }

    /// Follow each of `targets`, edges of the region op `node`: the region it
    /// enters is executable, and each argument or result it defines meets the
    /// value it carries.
    fn enter(&mut self, ctx: &Context, node: Ptr<Operation>, targets: Vec<ControlFlowTarget>) {
        for target in targets {
            let defined = match target.region {
                Some(index) => {
                    let block = region_block(ctx, node, index);
                    self.changed |= self.executable.insert(block);
                    arguments(ctx, block)
                }
                None => results(ctx, node),
            };
            for (value, carried) in defined.into_iter().zip(target.inputs) {
                if let Some(element) = self.lattice.get(&carried).cloned() {
                    self.meet(ctx, value, element);
                }
            }
        }
    }

    /// Whether `op` branches on a condition, its first operand, whose element
    /// is unknown.
    fn awaits_condition(&self, ctx: &Context, op: Ptr<Operation>) -> bool {
        let conditional =
            Operation::is_op::<IfOp>(op, ctx) || Operation::is_op::<IfElifCondYieldOp>(op, ctx);
        conditional && !self.lattice.contains_key(&op.deref(ctx).get_operand(0))
    }

    /// The constant of each operand of `op`, where its element is one.
    fn constants(&self, ctx: &Context, op: Ptr<Operation>) -> Vec<Option<ParamKey>> {
        operands(ctx, op)
            .into_iter()
            .map(|operand| self.constant(operand))
            .collect()
    }

    /// The constant the element of `value` is.
    fn constant(&self, value: Value) -> Option<ParamKey> {
        match self.lattice.get(&value)? {
            Element::Constant(k) => Some(*k),
            Element::Overdefined => None,
        }
    }

    fn overdefine(&mut self, ctx: &Context, values: Vec<Value>) {
        for value in values {
            self.meet(ctx, value, Element::Overdefined);
        }
    }

    /// Raise the element of `value` to its meet with `element`. Two constants
    /// meet by their values, as an edge may carry one of a type held alike.
    fn meet(&mut self, ctx: &Context, value: Value, element: Element) {
        let met = match (self.lattice.get(&value), element) {
            (Some(Element::Overdefined), _) => return,
            (Some(Element::Constant(held)), Element::Constant(new))
                if same_value(ctx, *held, new) =>
            {
                return;
            }
            (Some(Element::Constant(_)), _) => Element::Overdefined,
            (None, element) => element,
        };
        self.lattice.insert(value, met);
        self.changed = true;
    }
}

/// Whether control enters the regions of `op` by its targets alone: an
/// `hlcf.if`, an `hlcf.match`, or an `hlcf.loop`.
fn enters_by_target(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<IfOp>(op, ctx)
        || Operation::is_op::<MatchOp>(op, ctx)
        || Operation::is_op::<LoopOp>(op, ctx)
}
