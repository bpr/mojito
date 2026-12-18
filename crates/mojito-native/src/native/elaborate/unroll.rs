//! Unrolling an `hlcf.comptime_for` where the elaborator's walk reaches
//! it, as upstream's `processComptimeForOp` (`Elaborator.cpp:1249`) and
//! `mono`'s `unroll.rs` do: the op becomes an `hlcf.loop` labeled
//! `param_for_outer` holding one unlabeled `hlcf.loop` per iterator the
//! protocol steps to, the exhausted one included, each holding a clone of
//! the body walked under its iterator's binding; `simplifyParamForLoop`
//! (`:1182`) then folds the loops the clones leave trivial.
//!
//! What upstream's output does not show follows `mono`, whose text every
//! accepted instance exports to: the iterations are elaborated first to
//! last, and each clone names the values it defines from the instance's
//! running register count, in the order `mono` mints them
//! ([`defined_values`]): the clone's own, then its nested clones', then
//! its initializer witnesses' reads, then its constructions, then its
//! loop's results.

use std::collections::{HashMap, HashSet};

use mojito_checked::checked::ComptimeSequence;
use mojito_dialect::export::{defined_values, value_register};
use mojito_dialect::hlcf::interfaces::parent_node;
use mojito_dialect::hlcf::ops::{
    BreakOp, ComptimeForBreakOp, ComptimeForContinueOp, ComptimeForOp, ComptimeIfOp, LoopOp,
    PARAM_FOR_OUTER, new_op, set_label,
};
use mojito_dialect::import::register_name;
use mojito_dialect::kgen::param::export_param;
use mojito_dialect::kgen::pog::OptionalNumber;
use mojito_dialect::lit::ops::TryOp;
use mojito_dialect::mojito::{ATTR_KEY_MOJITO_TRY_ERROR_SLOTS, TryErrorSlotsAttr};
use mojito_dialect::pliron::basic_block::BasicBlock;
use mojito_dialect::pliron::common_traits::Named;
use mojito_dialect::pliron::context::{Context, Ptr};
use mojito_dialect::pliron::irbuild::cloning::{IrMapping, clone_region_into};
use mojito_dialect::pliron::irbuild::listener::DummyListener;
use mojito_dialect::pliron::irbuild::rewriter::IRRewriter;
use mojito_dialect::pliron::linked_list::ContainsLinkedList;
use mojito_dialect::pliron::location::Location;
use mojito_dialect::pliron::op::Op;
use mojito_dialect::pliron::operation::Operation;
use mojito_dialect::pliron::r#type::{TypeHandle, Typed};
use mojito_dialect::pliron::value::Value;
use mojito_dialect::replace_with_region;
use mojito_mir::mir::Const;
use mojito_types::param_expr::ParamExpr;

use super::{Construct, Flow, Instantiation, may_leave, nested_ops};
use crate::native::mono::{Bindings, MonoError, Specializer};

impl Instantiation<'_, '_, '_, '_> {
    /// Unroll the `hlcf.comptime_for` `op` under `bindings`: step its
    /// iterators, clone and walk its body once per iterator inside its
    /// `param_for_outer` loop ([`Self::unroll_iteration`]), then fold the
    /// loops left trivial ([`simplify_param_for_loop`]). A header that does
    /// not export, or one only running an application closes whose fragment
    /// reaches a refused instance, is refused, the op left; what follows it
    /// is undecided when an exit it holds may leave the block. Whether the
    /// walk goes on past it.
    pub(super) fn process_comptime_for(
        &mut self,
        op: ComptimeForOp,
        bindings: &Bindings,
    ) -> Result<Flow, MonoError> {
        let operation = op.get_operation();
        let undecided = |this: &Self| {
            if may_leave(this.ctx, operation) {
                Flow::Ends
            } else {
                Flow::Continues
            }
        };
        let Some((binder, source)) = self.comptime_for_header(op) else {
            self.refuse(
                Construct::NotAGeneratorOp,
                "an `hlcf.comptime_for` whose header does not export".to_string(),
            );
            return Ok(undecided(self));
        };
        let template = self.template.clone();
        let iterators = match self.answered(|specializer| {
            specializer.comptime_for_iterators(&template, &binder, &source, bindings)
        })? {
            Ok(iterators) => iterators,
            Err((construct, detail)) => {
                self.refuse(construct, format!("`hlcf.comptime_for`: {detail}"));
                return Ok(undecided(self));
            }
        };
        self.prime_registers(operation);
        let (outer, result_types) = outer_loop(self.ctx, operation);
        let outer_block = body_block(self.ctx, outer);
        let mut operands: Vec<Value> = operation.deref(self.ctx).operands().collect();
        let mut iterations = Vec::with_capacity(iterators.len());
        for iterator in iterators {
            let iteration = Specializer::iteration_bindings(bindings, &binder, iterator);
            let Some(looped) = self.unroll_iteration(
                operation,
                (outer_block, &result_types),
                &operands,
                (&source.next_value, &iteration),
            )?
            else {
                return Ok(Flow::Ends);
            };
            operands = looped.deref(self.ctx).results().collect();
            iterations.push(looped);
        }
        let ctx = &mut *self.ctx;
        let exit = new_op::<BreakOp>(ctx, Vec::new(), operands, 0).get_operation();
        set_label(ctx, exit, Some(PARAM_FOR_OUTER.to_string()));
        exit.insert_at_back(outer_block, ctx);
        let results: Vec<Value> = operation.deref(ctx).results().collect();
        let outer_results: Vec<Value> = outer.deref(ctx).results().collect();
        for (result, outer_result) in results.iter().zip(&outer_results) {
            outer_result.set_name(ctx, result.given_name(ctx));
            result.replace_all_uses_with(ctx, outer_result);
        }
        Operation::erase(operation, ctx);
        for looped in iterations {
            match simplify_param_for_loop(self.ctx, looped) {
                Simplified::Kept | Simplified::Spliced => {}
                Simplified::Breakless => {
                    self.erase_later_iterations(looped);
                    splice_body(self.ctx, looped, true);
                    break;
                }
            }
        }
        // A loop no break leaves stays, as upstream keeps it.
        let _ = simplify_param_for_loop(self.ctx, outer);
        Ok(Flow::Continues)
    }

    /// The binder and the sequence of the `comptime for` `op`, as `mono`
    /// reads them; `None` when one does not export.
    fn comptime_for_header(
        &self,
        op: ComptimeForOp,
    ) -> Option<(mojito_types::param_expr::ParamRef, ComptimeSequence)> {
        let sequence = op.sequence(self.ctx).ok()?;
        let param = |attr| export_param(self.ctx, self.params, attr).ok();
        Some((
            sequence.param_decl.reference().ok()?,
            ComptimeSequence {
                initial: param(&sequence.initial)?,
                has_next: param(&sequence.has_next)?,
                next_iter: param(&sequence.get_next_iter)?,
                next_value: param(&sequence.next_value)?,
            },
        ))
    }

    /// One iteration of the `comptime for` `op`: an unlabeled `hlcf.loop`
    /// appended to `outer_block`, typed by `result_types`, holding a clone
    /// of the body whose arguments read `operands`, as upstream's
    /// `replaceArgs` remaps them. The clone keeps the arm of its leading
    /// `has_next` test the `iteration` takes, the element application
    /// answered first for the suite; names the values it defines from the
    /// instance's count; turns its exits into breaks of its loop and of
    /// the outer one (`makeCompletion`); and is walked under `iteration`,
    /// with a type cache, initializer witnesses, and constructions of its
    /// own, folded and then minted once the walk ends. The loop's results
    /// are named last. `None` when the test is
    /// refused, the iteration left unfinished.
    fn unroll_iteration(
        &mut self,
        operation: Ptr<Operation>,
        (outer_block, result_types): (Ptr<BasicBlock>, &[TypeHandle]),
        operands: &[Value],
        (element, iteration): (&ParamExpr, &Bindings),
    ) -> Result<Option<Ptr<Operation>>, MonoError> {
        let ctx = &mut *self.ctx;
        let location = operation.deref(ctx).loc().clone();
        let looped = LoopOp::new(ctx, Vec::new(), result_types.to_vec(), None).get_operation();
        looped.deref_mut(ctx).set_loc(location);
        looped.insert_at_back(outer_block, ctx);
        let source = operation.deref(ctx).get_region(0);
        let into = looped.deref(ctx).get_region(0);
        clone_region_into(
            source,
            into,
            ctx,
            &mut IRRewriter::<DummyListener>::default(),
            &mut IrMapping::new(),
        );
        let block = body_block(ctx, looped);
        let mut renamed = replace_arguments(ctx, block, operands);
        if !self.take_test_arm(block, element, iteration)? {
            return Ok(None);
        }
        let ctx = &mut *self.ctx;
        let mut next = self.next_register.unwrap_or(0);
        for value in defined_values(ctx, block) {
            let Ok(old) = value_register(ctx, value) else {
                continue;
            };
            let new = *renamed.entry(old).or_insert_with(|| {
                next += 1;
                next - 1
            });
            value.set_name(ctx, Some(register_name(new)));
        }
        self.next_register = Some(next);
        rename_error_slots(ctx, block, &renamed);
        retarget_comptime_exits(ctx, block);
        let types = std::mem::take(&mut self.types);
        let pending = std::mem::take(&mut self.pending);
        let initializers = std::mem::take(&mut self.initializers);
        let walked = self.walk_block(block, iteration);
        let constructions = std::mem::replace(&mut self.pending, pending);
        let folds = std::mem::replace(&mut self.initializers, initializers);
        let minted = walked
            .and_then(|()| self.fold_clone_initializers(folds))
            .and_then(|()| self.mint_constructions(constructions));
        self.types = types;
        minted?;
        let ctx = &*self.ctx;
        let mut next = self.next_register.unwrap_or(0);
        let results: Vec<Value> = looped.deref(ctx).results().collect();
        for result in results {
            result.set_name(ctx, Some(register_name(next)));
            next += 1;
        }
        self.next_register = Some(next);
        Ok(Some(looped))
    }

    /// Decide the `has_next` test a clone's `block` opens with under
    /// `iteration`, as `mono` does before it renames the clone: the suite's
    /// element application answered, the taken arm spliced unwalked.
    /// Whether it was decided; a test the instance does not decide, or one
    /// only a refused instance answers, is refused.
    fn take_test_arm(
        &mut self,
        block: Ptr<BasicBlock>,
        element: &ParamExpr,
        iteration: &Bindings,
    ) -> Result<bool, MonoError> {
        let test = block
            .deref(self.ctx)
            .get_head()
            .and_then(|head| Operation::get_op::<ComptimeIfOp>(head, self.ctx));
        let conds = test.and_then(|test| {
            test.conds(self.ctx)?
                .iter()
                .map(|cond| {
                    mojito_dialect::kgen::constant::export_const(self.ctx, self.params, cond).ok()
                })
                .collect::<Option<Vec<Const>>>()
        });
        let (Some(test), Some(conds)) = (test, conds) else {
            self.refuse(
                Construct::NotAGeneratorOp,
                "an `hlcf.comptime_for` body that does not open with its `hasNext` test"
                    .to_string(),
            );
            return Ok(false);
        };
        let template = self.template.clone();
        let suite = match self
            .answered(|specializer| specializer.decide_comptime_if(&template, &conds, iteration))?
        {
            Ok(arm) => arm.is_some(),
            Err((construct, detail)) => {
                self.refuse(construct, format!("`hlcf.comptime_for`'s test: {detail}"));
                return Ok(false);
            }
        };
        if suite
            && let Err((construct, detail)) = self.answered(|specializer| {
                specializer.answer_comptime_for_element(&template, element, iteration)
            })?
        {
            self.refuse(
                construct,
                format!("`hlcf.comptime_for`'s element: {detail}"),
            );
            return Ok(false);
        }
        let operation = test.get_operation();
        let arm = operation
            .deref(self.ctx)
            .get_region(usize::from(!suite))
            .deref(self.ctx)
            .get_head();
        let Some(arm) = arm else {
            self.refuse(
                Construct::NotAGeneratorOp,
                "an `hlcf.comptime_for` test without its arm".to_string(),
            );
            return Ok(false);
        };
        replace_with_region(self.ctx, operation, arm);
        Ok(true)
    }

    /// Erase each op after the iteration loop `looped` in the outer loop's
    /// body, the iterations its breakless body erases with the outer loop's
    /// break, and forget what the walk recorded of them: their calls,
    /// lifecycle sites, and constructions. The instances their calls
    /// demanded stay demanded, as `mono`'s worklist keeps them.
    fn erase_later_iterations(&mut self, looped: Ptr<Operation>) {
        let ctx = &*self.ctx;
        let later = mojito_dialect::ops_after(ctx, looped);
        let erased: HashSet<Ptr<Operation>> = later
            .iter()
            .flat_map(|&op| std::iter::once(op).chain(nested_ops(ctx, op)))
            .collect();
        self.calls
            .retain(|(call, _)| !erased.contains(&call.get_operation()));
        self.lifecycle.retain(|site| !erased.contains(site));
        self.postludes
            .retain(|postlude| !erased.contains(&postlude.call().get_operation()));
        self.constructions
            .retain(|built| !erased.contains(&built.constant.get_operation()));
        self.pending
            .retain(|pending| !erased.contains(&pending.constant.get_operation()));
        for op in later.into_iter().rev() {
            Operation::erase(op, self.ctx);
        }
    }
}

/// What `simplifyParamForLoop` made of a loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Simplified {
    /// The loop stays.
    Kept,
    /// Its one break ended its body: the body stands where the loop stood,
    /// the loop's results read as the break's values.
    Spliced,
    /// No break leaves it: its body, terminator and all, may stand for the
    /// loop and all that follows it, which the caller splices.
    Breakless,
}

/// Upstream's `simplifyParamForLoop` on the `hlcf.loop` `looped`, counting
/// the breaks that leave it as [`parent_node`] resolves them, as `mono`'s
/// `loop_breaks_mut` does: a loop whose one break ends its body is
/// spliced where it stood, and one no break leaves is breakless, left for
/// the caller; any other stays.
fn simplify_param_for_loop(ctx: &mut Context, looped: Ptr<Operation>) -> Simplified {
    let block = body_block(ctx, looped);
    let breaks: Vec<Ptr<Operation>> = nested_ops(ctx, looped)
        .into_iter()
        .filter(|&op| Operation::is_op::<BreakOp>(op, ctx) && parent_node(ctx, op) == Some(looped))
        .collect();
    let has_arguments = block.deref(ctx).get_num_arguments() > 0;
    if has_arguments {
        return Simplified::Kept;
    }
    match breaks.as_slice() {
        [] => Simplified::Breakless,
        [only] if block.deref(ctx).get_tail() == Some(*only) => {
            splice_body(ctx, looped, false);
            Simplified::Spliced
        }
        _ => Simplified::Kept,
    }
}

/// Move the ops of the loop `looped`'s body before it and erase it: with
/// the terminator when `breakless`, the body then ending the block; else
/// without its break, whose values the loop's results read as.
fn splice_body(ctx: &mut Context, looped: Ptr<Operation>, breakless: bool) {
    let block = body_block(ctx, looped);
    let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    let terminator = ops.last().copied();
    for op in ops {
        if breakless || Some(op) != terminator {
            op.unlink(ctx);
            op.insert_before(ctx, looped);
        }
    }
    if !breakless && let Some(terminator) = terminator {
        let values: Vec<Value> = terminator.deref(ctx).operands().collect();
        let results: Vec<Value> = looped.deref(ctx).results().collect();
        for (result, value) in results.iter().zip(&values) {
            result.replace_all_uses_with(ctx, value);
        }
    }
    Operation::erase(looped, ctx);
}

/// The `param_for_outer` loop standing for the `comptime for` `operation`,
/// before it at its location and typed by its results, with an empty body
/// block; and those result types.
fn outer_loop(ctx: &mut Context, operation: Ptr<Operation>) -> (Ptr<Operation>, Vec<TypeHandle>) {
    let result_types: Vec<TypeHandle> = operation
        .deref(ctx)
        .results()
        .map(|result| result.get_type(ctx))
        .collect();
    let location = operation.deref(ctx).loc().clone();
    let outer = LoopOp::new(
        ctx,
        Vec::new(),
        result_types.clone(),
        Some(PARAM_FOR_OUTER.to_string()),
    )
    .get_operation();
    outer.deref_mut(ctx).set_loc(location);
    let block = BasicBlock::new(ctx, None, Vec::new());
    block.insert_at_back(outer.deref(ctx).get_region(0), ctx);
    outer.insert_before(ctx, operation);
    (outer, result_types)
}

/// The one block of the loop `looped`'s body.
fn body_block(ctx: &Context, looped: Ptr<Operation>) -> Ptr<BasicBlock> {
    looped
        .deref(ctx)
        .get_region(0)
        .deref(ctx)
        .get_head()
        .expect("a loop's body has its block")
}

/// Give each reader of an argument of the clone's `block` the operand at
/// its position, and remove the arguments, as upstream's `replaceArgs`
/// does; the register of each argument and its operand.
fn replace_arguments(
    ctx: &Context,
    block: Ptr<BasicBlock>,
    operands: &[Value],
) -> HashMap<u32, u32> {
    let arguments: Vec<Value> = block.deref(ctx).arguments().collect();
    let mut renamed = HashMap::new();
    for (argument, operand) in arguments.iter().zip(operands) {
        if let (Ok(old), Ok(new)) = (
            value_register(ctx, *argument),
            value_register(ctx, *operand),
        ) {
            renamed.insert(old, new);
        }
        argument.replace_all_uses_with(ctx, operand);
    }
    for index in (0..arguments.len()).rev() {
        BasicBlock::remove_argument(block, ctx, index);
    }
    block.deref_mut(ctx).set_loc(Location::Unknown);
    renamed
}

/// Rename the error slot each `lit.try` of the clone's `block` names by its
/// register through `renamed`, as `mono` renames a handler's error address
/// with the clone's registers.
fn rename_error_slots(ctx: &Context, block: Ptr<BasicBlock>, renamed: &HashMap<u32, u32>) {
    let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    for op in ops
        .into_iter()
        .flat_map(|op| std::iter::once(op).chain(nested_ops(ctx, op)))
    {
        let Some(slots) = Operation::get_op::<TryOp>(op, ctx).and_then(|op| op.error_slots(ctx))
        else {
            continue;
        };
        let slots = TryErrorSlotsAttr(
            slots
                .0
                .into_iter()
                .map(|slot| match slot {
                    OptionalNumber::Some(reg) => {
                        OptionalNumber::Some(renamed.get(&reg).copied().unwrap_or(reg))
                    }
                    OptionalNumber::Absent => OptionalNumber::Absent,
                })
                .collect(),
        );
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_TRY_ERROR_SLOTS.clone(), slots);
    }
}

/// Turn the clone's `hlcf.comptime_for_continue`s into breaks of its
/// iteration loop and its `hlcf.comptime_for_break`s into breaks of the
/// outer loop, as `makeCompletion` does, skipping each `hlcf.comptime_for`
/// nested in it, whose own they are.
fn retarget_comptime_exits(ctx: &mut Context, block: Ptr<BasicBlock>) {
    let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    for op in ops {
        let label = if Operation::is_op::<ComptimeForContinueOp>(op, ctx) {
            None
        } else if Operation::is_op::<ComptimeForBreakOp>(op, ctx) {
            Some(PARAM_FOR_OUTER.to_string())
        } else {
            if !Operation::is_op::<ComptimeForOp>(op, ctx) {
                let blocks: Vec<Ptr<BasicBlock>> = op
                    .deref(ctx)
                    .regions()
                    .flat_map(|region| region.deref(ctx).iter(ctx).collect::<Vec<_>>())
                    .collect();
                for inner in blocks {
                    retarget_comptime_exits(ctx, inner);
                }
            }
            continue;
        };
        let values: Vec<Value> = op.deref(ctx).operands().collect();
        let location = op.deref(ctx).loc().clone();
        let exit = new_op::<BreakOp>(ctx, Vec::new(), values, 0).get_operation();
        set_label(ctx, exit, label);
        exit.deref_mut(ctx).set_loc(location);
        exit.insert_before(ctx, op);
        Operation::erase(op, ctx);
    }
}

#[cfg(test)]
mod tests {
    use mojito_dialect::hlcf::ops::{IfOp, ReturnOp, YieldOp, label};
    use mojito_dialect::pliron::builtin::types::{IntegerType, Signedness};

    use super::*;

    fn context() -> Context {
        let mut ctx = Context::new();
        mojito_dialect::register(&mut ctx).unwrap();
        ctx
    }

    /// A detached block with one `i64` argument, the value the tests' ops
    /// carry.
    fn holder(ctx: &mut Context) -> (Ptr<BasicBlock>, Value) {
        let ty = IntegerType::get(ctx, 64, Signedness::Signless).to_handle();
        let block = BasicBlock::new(ctx, None, vec![ty]);
        let argument = block.deref(ctx).get_argument(0);
        (block, argument)
    }

    /// A loop labeled `label` with `results`, appended to `at`, and its
    /// empty body block.
    fn looped(
        ctx: &mut Context,
        label: Option<&str>,
        results: Vec<TypeHandle>,
        at: Ptr<BasicBlock>,
    ) -> (Ptr<Operation>, Ptr<BasicBlock>) {
        let op = LoopOp::new(ctx, Vec::new(), results, label.map(str::to_string)).get_operation();
        let body = BasicBlock::new(ctx, None, Vec::new());
        body.insert_at_back(op.deref(ctx).get_region(0), ctx);
        op.insert_at_back(at, ctx);
        (op, body)
    }

    /// A terminator of `T` over `values`, labeled `label`, appended to `at`.
    fn terminator<T: Op>(
        ctx: &mut Context,
        label: Option<&str>,
        values: Vec<Value>,
        at: Ptr<BasicBlock>,
    ) -> Ptr<Operation> {
        let op = new_op::<T>(ctx, Vec::new(), values, 0).get_operation();
        set_label(ctx, op, label.map(str::to_string));
        op.insert_at_back(at, ctx);
        op
    }

    /// The name of each op of `block`.
    fn op_names(ctx: &Context, block: Ptr<BasicBlock>) -> Vec<String> {
        block
            .deref(ctx)
            .iter(ctx)
            .map(|op| Operation::get_opid(op, ctx).to_string())
            .collect()
    }

    #[test]
    fn a_loop_its_one_break_ends_is_spliced() {
        let mut ctx = context();
        let (block, value) = holder(&mut ctx);
        let ty = value.get_type(&ctx);
        let (inner, body) = looped(&mut ctx, None, vec![ty], block);
        terminator::<BreakOp>(&mut ctx, None, vec![value], body);
        let result = inner.deref(&ctx).get_result(0);
        let returned = ReturnOp::new(&mut ctx, Some(result)).get_operation();
        returned.insert_at_back(block, &ctx);
        assert_eq!(
            simplify_param_for_loop(&mut ctx, inner),
            Simplified::Spliced
        );
        assert_eq!(op_names(&ctx, block), ["hlcf.return"]);
        assert_eq!(returned.deref(&ctx).get_operand(0), value);
    }

    #[test]
    fn a_loop_no_break_leaves_is_breakless() {
        // The exhausted iteration's stop arm leaves the outer loop, not its
        // own: its body, terminator and all, stands for what follows.
        let mut ctx = context();
        let (block, _) = holder(&mut ctx);
        let (_, outer) = looped(&mut ctx, Some(PARAM_FOR_OUTER), Vec::new(), block);
        let (inner, body) = looped(&mut ctx, None, Vec::new(), outer);
        terminator::<BreakOp>(&mut ctx, Some(PARAM_FOR_OUTER), Vec::new(), body);
        assert_eq!(
            simplify_param_for_loop(&mut ctx, inner),
            Simplified::Breakless
        );
        assert_eq!(op_names(&ctx, outer), ["hlcf.loop"]);
    }

    #[test]
    fn a_loop_broken_inside_a_runtime_if_stays() {
        let mut ctx = context();
        let (block, cond) = holder(&mut ctx);
        let (inner, body) = looped(&mut ctx, None, Vec::new(), block);
        let guarded = IfOp::new(&mut ctx, cond, Vec::new(), 0).get_operation();
        for (region, breaks) in [(0, true), (1, false)] {
            let arm = BasicBlock::new(&mut ctx, None, Vec::new());
            arm.insert_at_back(guarded.deref(&ctx).get_region(region), &ctx);
            if breaks {
                terminator::<BreakOp>(&mut ctx, None, Vec::new(), arm);
            } else {
                terminator::<YieldOp>(&mut ctx, None, Vec::new(), arm);
            }
        }
        guarded.insert_at_back(body, &ctx);
        terminator::<BreakOp>(&mut ctx, None, Vec::new(), body);
        assert_eq!(simplify_param_for_loop(&mut ctx, inner), Simplified::Kept);
        assert_eq!(op_names(&ctx, block), ["hlcf.loop"]);
    }

    #[test]
    fn a_nested_loops_break_does_not_leave_the_outer() {
        // The inner iteration loop's unlabeled break is its own, so the
        // outer loop's one break is its terminator.
        let mut ctx = context();
        let (block, _) = holder(&mut ctx);
        let (outer, body) = looped(&mut ctx, Some(PARAM_FOR_OUTER), Vec::new(), block);
        let (_, inner) = looped(&mut ctx, None, Vec::new(), body);
        terminator::<BreakOp>(&mut ctx, None, Vec::new(), inner);
        terminator::<BreakOp>(&mut ctx, Some(PARAM_FOR_OUTER), Vec::new(), body);
        assert_eq!(
            simplify_param_for_loop(&mut ctx, outer),
            Simplified::Spliced
        );
        let kept = block.deref(&ctx).get_head().expect("the inner loop stays");
        assert_eq!(op_names(&ctx, block), ["hlcf.loop"]);
        assert_eq!(label(&ctx, kept), None);
    }

    #[test]
    fn retargeting_leaves_a_nested_comptime_for_its_own_exits() {
        let mut ctx = context();
        let (block, value) = holder(&mut ctx);
        let nested = new_op::<ComptimeForOp>(&mut ctx, Vec::new(), Vec::new(), 2).get_operation();
        let nested_body = BasicBlock::new(&mut ctx, None, Vec::new());
        nested_body.insert_at_back(nested.deref(&ctx).get_region(0), &ctx);
        terminator::<ComptimeForContinueOp>(&mut ctx, None, Vec::new(), nested_body);
        nested.insert_at_back(block, &ctx);
        terminator::<ComptimeForBreakOp>(&mut ctx, None, vec![value], block);
        retarget_comptime_exits(&mut ctx, block);
        let exit = block.deref(&ctx).get_tail().expect("the block ends");
        assert!(Operation::is_op::<BreakOp>(exit, &ctx));
        assert_eq!(label(&ctx, exit).as_deref(), Some(PARAM_FOR_OUTER));
        assert_eq!(exit.deref(&ctx).get_operand(0), value);
        assert_eq!(op_names(&ctx, nested_body), ["hlcf.comptime_for_continue"]);
    }

    #[test]
    fn a_continue_breaks_its_iteration_loop() {
        let mut ctx = context();
        let (block, value) = holder(&mut ctx);
        terminator::<ComptimeForContinueOp>(&mut ctx, None, vec![value], block);
        retarget_comptime_exits(&mut ctx, block);
        let exit = block.deref(&ctx).get_tail().expect("the block ends");
        assert!(Operation::is_op::<BreakOp>(exit, &ctx));
        assert_eq!(label(&ctx, exit), None);
        assert_eq!(exit.deref(&ctx).get_operand(0), value);
    }
}
