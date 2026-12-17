//! `lower-control-flow`, upstream's pass of the lowering to LLVM that turns
//! structured control flow into a CFG
//! (`Mojo/lib/KGENToLLVM/LowerControlFlow.cpp`).
//!
//! It runs on each `llvm.func` after `lower-kgen-to-llvm`. Every
//! control-flow node whose parent is not one is a root. Each root's tree
//! ([`ControlFlowTree`]) is built before anything is rewritten, and the
//! tree is lowered top-down, as upstream's `lowerNode` lowers it:
//!
//! - The node's block splits at the node. Each region's blocks are inlined
//!   before the `after` block, their arguments retyped to their converted
//!   types and cast back for their uses. The node's results become
//!   arguments of `after`.
//! - The node becomes a branch: an `hlcf.if` an `llvm.cond_br` on its
//!   condition to its `then` region and to its `else` region or first elif
//!   condition, and every other node (`hlcf.loop`, `hlcf.match`,
//!   `lit.try`) an `llvm.br` to its one entry target. A node with other
//!   than one entry target is refused.
//! - Each branching terminator becomes an `llvm.br` to the target the tree
//!   resolved for it, a region's entry block or a node's `after` block,
//!   and `hlcf.if_elifcond_yield` an `llvm.cond_br` on its condition.
//!
//! Unreachable blocks are then erased, as upstream's pass ends: a
//! `lit.try`'s `finally` region, a handler no raise enters, and the
//! `after` block of a loop that never breaks.
//!
//! Each `mojito.trap_if` left, a check the lowering's passes write and
//! upstream has none of, then becomes an `llvm.cond_br` at the check's
//! location, to the function's trap block for its category or on to the ops
//! after it. A trap block calls `mjrt_trap` with the category and has no
//! location, as no one check owns it: the MIR lowering's `trap_block`.
//!
//! Every value along an edge takes its converted type, the type converter
//! the whole lowering shares. An aggregate converts to its storage's
//! pointer (`docs/notes/dialect-lowering.md`, decision 4), so an edge
//! carrying one copies its bytes into the target argument's staging
//! storage, and the target block copies the argument into fresh storage
//! of its own, as the MIR lowering's region carriers copy it. A `continue`
//! that permutes its loop's arguments stays a parallel copy, and a value
//! never aliases storage a later iteration rewrites.
//!
//! `hlcf.return`, `hlcf.unreachable`, and `lit.error_return`, which
//! upstream's pass also lowers as a fallback, are lowered by
//! `lower-kgen-to-llvm`; the tree skips any left over, and the legality
//! check names it. A compile-time region op (`hlcf.comptime_if`,
//! `hlcf.comptime_for`), which elaboration removes from every concrete
//! body, is refused by name.

use std::collections::HashMap;
use std::rc::Rc;

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::IntegerAttr;
use pliron::builtin::op_interfaces::{
    CallOpCallable, OneOpdInterface, OneResultInterface, SymbolOpInterface,
};
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::irbuild::inserter::{BlockInsertionPoint, Inserter, OpInsertionPoint};
use pliron::irbuild::listener::DummyListener;
use pliron::irbuild::rewriter::{IRRewriter, Rewriter};
use pliron::linked_list::ContainsLinkedList;
use pliron::location::Location;
use pliron::op::{Op, op_cast, op_impls};
use pliron::operation::Operation;
use pliron::opts::simplify_cfg::remove_blocks_inside_op;
use pliron::pass::{AnalysisManager, NestedOpsPass, OpGuard, OpPass, Pass, PassResult};
use pliron::region::Region;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::utils::table::HMap;
use pliron::value::Value;
use pliron_llvm::ops::{BrOp, CallOp, CondBrOp, ConstantOp, FuncOp, UnreachableOp};

use mojito_dialect::hlcf::control_flow_tree::ControlFlowTree;
use mojito_dialect::hlcf::interfaces::{ControlFlowNode, ReturnLikeInterface, op_name};
use mojito_dialect::hlcf::ops::{
    ComptimeForOp, ComptimeIfOp, IfElifCondYieldOp, IfOp, UnreachableOp as HlcfUnreachableOp,
};
use mojito_dialect::mojito::trap::TrapIfOp;
use mojito_native::native::layout::Layout;

use super::carried;
use super::llvm_lowering_utils::{
    TRAP, cast, entry_storage, erase_converted, insert, mem_copy, pointer, replace_converted,
    replace_uses, runtime_type,
};
use super::type_converter::{TypeConverter, is_llvm_type};
use crate::lower::LowerTy;
use crate::{PlironError, PlironErrorKind};

/// The pass's name, upstream's.
pub const PASS_NAME: &str = "lower-control-flow";

/// `lower-control-flow` by the module's type converter `converter`, run on
/// one `llvm.func`.
pub struct LowerControlFlowPass {
    converter: Rc<TypeConverter>,
}

impl LowerControlFlowPass {
    pub const fn new(converter: Rc<TypeConverter>) -> Self {
        Self { converter }
    }

    /// The pass run on each `llvm.func` of a module, as upstream's pipeline
    /// nests it (`addNestedPass<LLVMFuncOp>`).
    pub fn nested(converter: Rc<TypeConverter>) -> NestedOpsPass {
        NestedOpsPass::new(OpPass::<FuncOp, _>::new(
            OpGuard::default(),
            Self::new(converter),
        ))
    }
}

impl Pass for LowerControlFlowPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(func) = Operation::get_op::<FuncOp>(op, ctx) else {
            return input_err!(op.deref(ctx).loc(), "`{PASS_NAME}` runs on an `llvm.func`");
        };
        let Some(entry) = func.get_entry_block(ctx) else {
            return Ok(PassResult::default());
        };
        let function = func.get_symbol_name(ctx).to_string();
        if let Some(found) = compile_time_op(ctx, op) {
            let construct = format!(
                "`{}`, which no pass of the lowering to LLVM converts",
                op_name(ctx, found)
            );
            return Err(refusal(
                found.deref(ctx).loc().clone(),
                &function,
                construct,
            ));
        }
        let mut roots = Vec::new();
        collect_roots(ctx, op, &mut roots);
        let lowers_nodes = !roots.is_empty();
        for root in roots {
            let tree = ControlFlowTree::new(ctx, root)?;
            let mut lowering = ControlFlowConverter {
                rewriter: IRRewriter::default(),
                tree: &tree,
                converter: &self.converter,
                function: &function,
                entry,
                blocks: Vec::with_capacity(tree.nodes.len()),
                staging: HashMap::new(),
                term_id: 0,
            };
            lowering.lower_node(ctx, root)?;
        }
        let mut rewriter = IRRewriter::<DummyListener>::default();
        if lowers_nodes {
            remove_blocks_inside_op(op, ctx, &mut rewriter);
        }
        let traps = lower_traps(ctx, &mut rewriter, op)?;
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::from(lowers_nodes || traps);
        Ok(result)
    }
}

/// How a value of one type crosses an edge: as its converted value, or,
/// for an aggregate, as a pointer to a copy of storage of its layout.
#[derive(Clone, Copy)]
enum Carrier {
    Value(TypeHandle),
    Aggregate(Layout),
}

impl Carrier {
    /// The type of the block argument the value arrives in.
    fn ty(self, ctx: &Context) -> TypeHandle {
        match self {
            Self::Value(ty) => ty,
            Self::Aggregate(_) => pointer(ctx),
        }
    }
}

/// The lowering of one control-flow tree, upstream's
/// `ControlFlowConverter`.
struct ControlFlowConverter<'a> {
    rewriter: IRRewriter<DummyListener>,
    tree: &'a ControlFlowTree,
    converter: &'a TypeConverter,
    /// The symbol of the `llvm.func` being lowered.
    function: &'a str,
    /// Its entry block, which holds every storage the lowering allocates.
    entry: Ptr<BasicBlock>,
    /// Each lowered node's region entry blocks and its `after` block, by
    /// its index in the tree.
    blocks: Vec<(Vec<Ptr<BasicBlock>>, Ptr<BasicBlock>)>,
    /// The staging storage of each aggregate block argument an edge
    /// enters, by its block and its index.
    staging: HashMap<(Ptr<BasicBlock>, usize), Value>,
    /// The index of the next terminator in the tree's `targets`.
    term_id: usize,
}

impl ControlFlowConverter<'_> {
    /// `lowerNode`: inline `node`'s regions between its block and a new
    /// `after` block, lowering each region block's terminator, replace the
    /// node with a branch into them, and then lower the nested nodes.
    fn lower_node(&mut self, ctx: &mut Context, node: Ptr<Operation>) -> Result<()> {
        let loc = node.deref(ctx).loc().clone();
        let Some(before) = node.deref(ctx).get_parent_block() else {
            return input_err!(loc, "a control-flow node sits in a block");
        };
        let after =
            self.rewriter
                .split_block(ctx, before, OpInsertionPoint::BeforeOperation(node), None);
        let regions: Vec<Ptr<Region>> = node.deref(ctx).regions().collect();
        let Some(entries) = regions
            .iter()
            .map(|region| region.deref(ctx).get_head())
            .collect::<Option<Vec<_>>>()
        else {
            return input_err!(loc, "`{}` has an empty region", op_name(ctx, node));
        };
        self.blocks.push((entries.clone(), after));
        let mut nested = Vec::new();
        for region in regions {
            let blocks: Vec<Ptr<BasicBlock>> = region.deref(ctx).iter(ctx).collect();
            for block in blocks {
                self.convert_arguments(ctx, &loc, block)?;
                let terminator = block.deref(ctx).get_terminator(ctx);
                if let Some(terminator) = terminator.filter(|op| is_branching(ctx, *op)) {
                    self.lower_terminator(ctx, terminator)?;
                }
                nested.extend(block.deref(ctx).iter(ctx).filter(|op| is_node(ctx, *op)));
            }
            self.rewriter
                .inline_region(ctx, region, BlockInsertionPoint::BeforeBlock(after));
        }
        let results: Vec<Value> = node.deref(ctx).results().collect();
        for result in results {
            let ty = result.get_type(ctx);
            let carrier = self.carrier(ctx, ty)?;
            let index = BasicBlock::push_argument(after, ctx, carrier.ty(ctx));
            let argument = after.deref(ctx).get_argument(index);
            self.rewriter
                .set_insertion_point(OpInsertionPoint::BeforeOperation(node));
            let value = self.bind(ctx, &loc, argument, carrier);
            let at = (self.converter, &loc);
            replace_converted(ctx, &mut self.rewriter, at, result, value);
        }
        self.rewriter
            .set_insertion_point(OpInsertionPoint::AtBlockEnd(before));
        let branch = if Operation::is_op::<IfOp>(node, ctx) {
            let Some(cond) = node.deref(ctx).operands().next() else {
                return input_err!(loc, "`hlcf.if` takes its condition");
            };
            let cond = self.condition(ctx, &loc, cond)?;
            let on_false = if entries.len() > 2 { 2 } else { 1 };
            CondBrOp::new(
                ctx,
                cond,
                entries[0],
                Vec::new(),
                entries[on_false],
                Vec::new(),
            )
            .get_operation()
        } else {
            let node_op = Operation::get_op_dyn(node, ctx);
            let targets = op_cast::<dyn ControlFlowNode>(node_op.as_ref())
                .map_or_else(Vec::new, |interface| interface.entry_targets(ctx));
            let [target] = targets.as_slice() else {
                return Err(self.refuse(
                    &loc,
                    format!(
                        "`{}`, which has {} entry targets where `{PASS_NAME}` lowers a node of one",
                        op_name(ctx, node),
                        targets.len()
                    ),
                ));
            };
            let dest = target_block(&entries, after, target.region);
            let operands = self.edge_operands(ctx, &loc, dest, &target.inputs)?;
            BrOp::new(ctx, dest, operands).get_operation()
        };
        insert(ctx, &mut self.rewriter, branch, &loc);
        erase_converted(ctx, &mut self.rewriter, node);
        for node in nested {
            self.lower_node(ctx, node)?;
        }
        Ok(())
    }

    /// `lowerTerminator`: the branching terminator `terminator` becomes a
    /// branch to the target the tree resolved for it, carrying its
    /// operands; `hlcf.if_elifcond_yield` branches on its first.
    fn lower_terminator(&mut self, ctx: &mut Context, terminator: Ptr<Operation>) -> Result<()> {
        let loc = terminator.deref(ctx).loc().clone();
        let tree = self.tree;
        let Some((node, targets)) = tree.targets.get(self.term_id) else {
            return input_err!(
                loc,
                "`{}` has no target in its control-flow tree",
                op_name(ctx, terminator)
            );
        };
        self.term_id += 1;
        let Some((entries, after)) = self.blocks.get(*node).cloned() else {
            return input_err!(
                loc,
                "`{}` targets a node not yet lowered",
                op_name(ctx, terminator)
            );
        };
        self.rewriter
            .set_insertion_point(OpInsertionPoint::BeforeOperation(terminator));
        let operands: Vec<Value> = terminator.deref(ctx).operands().collect();
        let branch = if Operation::is_op::<IfElifCondYieldOp>(terminator, ctx) {
            let ([on_true, on_false], Some((cond, carried))) =
                (targets.as_slice(), operands.split_first())
            else {
                return Err(self.refuse(
                    &loc,
                    "an `hlcf.if_elifcond_yield` without its condition and its two targets"
                        .to_string(),
                ));
            };
            let cond = self.condition(ctx, &loc, *cond)?;
            let true_dest = target_block(&entries, after, on_true.region);
            let false_dest = target_block(&entries, after, on_false.region);
            let true_operands = self.edge_operands(ctx, &loc, true_dest, carried)?;
            let false_operands = self.edge_operands(ctx, &loc, false_dest, carried)?;
            CondBrOp::new(
                ctx,
                cond,
                true_dest,
                true_operands,
                false_dest,
                false_operands,
            )
            .get_operation()
        } else {
            let [target] = targets.as_slice() else {
                return Err(self.refuse(
                    &loc,
                    format!(
                        "`{}`, which has {} targets where `{PASS_NAME}` lowers a terminator of one",
                        op_name(ctx, terminator),
                        targets.len()
                    ),
                ));
            };
            let dest = target_block(&entries, after, target.region);
            let operands = self.edge_operands(ctx, &loc, dest, &operands)?;
            BrOp::new(ctx, dest, operands).get_operation()
        };
        insert(ctx, &mut self.rewriter, branch, &loc);
        erase_converted(ctx, &mut self.rewriter, terminator);
        Ok(())
    }

    /// Retype each argument of `block` to how its value arrives, and bind
    /// its readers to the value it stands for ([`Self::bind`]).
    fn convert_arguments(
        &mut self,
        ctx: &mut Context,
        loc: &Location,
        block: Ptr<BasicBlock>,
    ) -> Result<()> {
        let arguments: Vec<Value> = block.deref(ctx).arguments().collect();
        let Some(first) = block.deref(ctx).get_head() else {
            return input_err!(loc.clone(), "a control-flow region's block is not empty");
        };
        self.rewriter
            .set_insertion_point(OpInsertionPoint::BeforeOperation(first));
        for argument in arguments {
            let ty = argument.get_type(ctx);
            let carrier = self.carrier(ctx, ty)?;
            let uses = argument.uses(ctx);
            self.rewriter.set_value_type(ctx, argument, carrier.ty(ctx));
            let value = self.bind(ctx, loc, argument, carrier);
            let readers = (argument, uses, ty);
            replace_uses(
                ctx,
                &mut self.rewriter,
                (self.converter, loc),
                readers,
                value,
            );
        }
        Ok(())
    }

    /// The converted value the block argument `argument`, of `carrier`'s
    /// type, stands for: itself, or the fresh storage an aggregate is
    /// copied into at the insertion point, so the block owns its copy.
    fn bind(
        &mut self,
        ctx: &mut Context,
        loc: &Location,
        argument: Value,
        carrier: Carrier,
    ) -> Value {
        match carrier {
            Carrier::Value(_) => argument,
            Carrier::Aggregate(layout) => {
                let fresh = entry_storage(ctx, &mut self.rewriter, self.entry, layout);
                mem_copy(ctx, &mut self.rewriter, loc, fresh, argument, layout.size);
                fresh
            }
        }
    }

    /// The operands of an edge into `dest` carrying `values`, at the
    /// insertion point: each value cast to its converted type, or an
    /// aggregate copied into the staging storage of the argument it
    /// enters.
    fn edge_operands(
        &mut self,
        ctx: &mut Context,
        loc: &Location,
        dest: Ptr<BasicBlock>,
        values: &[Value],
    ) -> Result<Vec<Value>> {
        let mut operands = Vec::with_capacity(values.len());
        for (index, value) in values.iter().enumerate() {
            let operand = match self.carrier(ctx, value.get_type(ctx))? {
                Carrier::Value(converted) => self.cast_to(ctx, loc, *value, converted),
                Carrier::Aggregate(layout) => {
                    let address = self.cast_to(ctx, loc, *value, pointer(ctx));
                    let staged = if let Some(staged) = self.staging.get(&(dest, index)) {
                        *staged
                    } else {
                        let staged = entry_storage(ctx, &mut self.rewriter, self.entry, layout);
                        self.staging.insert((dest, index), staged);
                        staged
                    };
                    mem_copy(ctx, &mut self.rewriter, loc, staged, address, layout.size);
                    staged
                }
            };
            operands.push(operand);
        }
        Ok(operands)
    }

    /// The condition `cond`, cast to its converted type.
    fn condition(&mut self, ctx: &mut Context, loc: &Location, cond: Value) -> Result<Value> {
        let converted = self
            .converter
            .convert(ctx, self.function, cond.get_type(ctx))?;
        Ok(self.cast_to(ctx, loc, cond, converted))
    }

    /// How a value of type `ty` crosses an edge.
    fn carrier(&self, ctx: &Context, ty: TypeHandle) -> Result<Carrier> {
        if is_llvm_type(ctx, ty) {
            return Ok(Carrier::Value(ty));
        }
        Ok(match self.converter.lower(ctx, self.function, ty)? {
            LowerTy::Aggregate { layout, .. } => Carrier::Aggregate(layout),
            LowerTy::Scalar(_) | LowerTy::ZeroSized => {
                Carrier::Value(self.converter.convert(ctx, self.function, ty)?)
            }
        })
    }

    /// `value` cast to `ty` at the insertion point, unless it has that
    /// type.
    fn cast_to(
        &mut self,
        ctx: &mut Context,
        loc: &Location,
        value: Value,
        ty: TypeHandle,
    ) -> Value {
        if value.get_type(ctx) == ty {
            return value;
        }
        cast(ctx, &mut self.rewriter, loc, value, ty)
    }

    /// The refusal of `construct` in the function being lowered.
    fn refuse(&self, loc: &Location, construct: String) -> pliron::result::Error {
        refusal(loc.clone(), self.function, construct)
    }
}

/// The refusal of `construct` in the function `function`, at `loc`.
fn refusal(loc: Location, function: &str, construct: String) -> pliron::result::Error {
    carried(
        loc,
        PlironError {
            function: Some(function.to_string()),
            kind: PlironErrorKind::Unsupported { construct },
            location: None,
        },
    )
}

/// Whether `op` is a control-flow node.
fn is_node(ctx: &Context, op: Ptr<Operation>) -> bool {
    op_impls::<dyn ControlFlowNode>(Operation::get_op_dyn(op, ctx).as_ref())
}

/// `getTargetBlock`: the entry block of region `index` of a node, or its
/// `after` block for `None`.
fn target_block(
    entries: &[Ptr<BasicBlock>],
    after: Ptr<BasicBlock>,
    index: Option<usize>,
) -> Ptr<BasicBlock> {
    index
        .and_then(|index| entries.get(index).copied())
        .unwrap_or(after)
}

/// Whether `terminator` branches within its tree: a control-flow
/// terminator other than a return and `hlcf.unreachable`, as the tree
/// records one.
fn is_branching(ctx: &Context, terminator: Ptr<Operation>) -> bool {
    let op = Operation::get_op_dyn(terminator, ctx);
    op_impls::<dyn mojito_dialect::hlcf::interfaces::ControlFlowTerminator>(op.as_ref())
        && !op_impls::<dyn ReturnLikeInterface>(op.as_ref())
        && !Operation::is_op::<HlcfUnreachableOp>(terminator, ctx)
}

/// Push each root beneath `op`, a control-flow node whose parent op is
/// not one, in post-order, as upstream's walk collects them.
fn collect_roots(ctx: &Context, op: Ptr<Operation>, roots: &mut Vec<Ptr<Operation>>) {
    let regions: Vec<Ptr<Region>> = op.deref(ctx).regions().collect();
    for region in regions {
        for block in region.deref(ctx).iter(ctx) {
            for nested in block.deref(ctx).iter(ctx) {
                collect_roots(ctx, nested, roots);
                if is_node(ctx, nested) && !is_node(ctx, op) {
                    roots.push(nested);
                }
            }
        }
    }
}

/// The first compile-time region op beneath `op`, which elaboration
/// leaves in no concrete body.
fn compile_time_op(ctx: &Context, op: Ptr<Operation>) -> Option<Ptr<Operation>> {
    op.deref(ctx).regions().find_map(|region| {
        region.deref(ctx).iter(ctx).find_map(|block| {
            block.deref(ctx).iter(ctx).find_map(|nested| {
                (Operation::is_op::<ComptimeIfOp>(nested, ctx)
                    || Operation::is_op::<ComptimeForOp>(nested, ctx))
                .then_some(nested)
                .or_else(|| compile_time_op(ctx, nested))
            })
        })
    })
}

/// Lower each `mojito.trap_if` of `func`, its control flow now blocks, to a
/// branch to the function's trap block for its category, and return whether
/// there was one.
///
/// The last check lowers first, so a block of many checks splits from its
/// end and each op moves to a new block once.
fn lower_traps(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    func: Ptr<Operation>,
) -> Result<bool> {
    let mut checks = Vec::new();
    for region in func.deref(ctx).regions() {
        for block in region.deref(ctx).iter(ctx) {
            for op in block.deref(ctx).iter(ctx) {
                if let Some(trap) = Operation::get_op::<TrapIfOp>(op, ctx) {
                    checks.push((block, region, trap));
                }
            }
        }
    }
    let mut trap_blocks = HMap::default();
    let mut lowered = Vec::with_capacity(checks.len());
    for (block, region, trap) in checks {
        let loc = trap.loc(ctx);
        let Some(category) = trap.category(ctx) else {
            return input_err!(loc, "`mojito.trap_if` names its category");
        };
        let code = category.value().to_u64();
        let dest = if let Some(dest) = trap_blocks.get(&code) {
            *dest
        } else {
            let dest = trap_block(ctx, rewriter, region, category)?;
            trap_blocks.insert(code, dest);
            dest
        };
        lowered.push((block, trap, loc, dest));
    }
    for (block, trap, loc, dest) in lowered.iter().rev() {
        let check = trap.get_operation();
        let condition = trap.get_operand(ctx);
        let point = OpInsertionPoint::AfterOperation(check);
        let after = rewriter.split_block(ctx, *block, point, None);
        rewriter.set_insertion_point(OpInsertionPoint::AtBlockEnd(*block));
        let branch = CondBrOp::new(ctx, condition, *dest, Vec::new(), after, Vec::new());
        insert(ctx, rewriter, branch.get_operation(), loc);
        erase_converted(ctx, rewriter, check);
    }
    Ok(!lowered.is_empty())
}

/// A new block at the end of `region` that calls [`TRAP`] with `category`,
/// which does not return.
fn trap_block(
    ctx: &mut Context,
    rewriter: &mut impl Rewriter,
    region: Ptr<Region>,
    category: IntegerAttr,
) -> Result<Ptr<BasicBlock>> {
    let point = BlockInsertionPoint::AtRegionEnd(region);
    let block = rewriter.create_block(ctx, point, None, Vec::new());
    let code = ConstantOp::new(ctx, Box::new(category));
    let call = CallOp::new(
        ctx,
        CallOpCallable::Direct(Identifier::try_from(TRAP)?),
        runtime_type(ctx, TRAP),
        vec![code.get_result(ctx)],
    );
    let unreachable = UnreachableOp::new(ctx);
    rewriter.append_op(ctx, &code);
    rewriter.append_op(ctx, &call);
    rewriter.append_op(ctx, &unreachable);
    Ok(block)
}
