//! The profile-to-pipeline table: the single owner of native optimization
//! policy. Both profiles share the pliron cleanup stage (per-function
//! punned-slot pinning, mem2reg, dead block arguments, then DCE, run
//! between module verifications by `compile`);
//! profiles diverge only at the LLVM stage, where `release` runs the pinned
//! `default<O1>` pipeline through an external `opt` over emitted bitcode
//! (pliron-llvm 0.17 keeps its raw `LLVMModuleRef` private, so the
//! new-pass-manager is unreachable in-process). Changing a pass list, the
//! LLVM pipeline string, or the `opt` invocation shape is a reviewed policy
//! change and must update the snapshot tests below.

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::TypeAttr;
use pliron::builtin::op_interfaces::{BranchOpInterface, OneResultInterface};
use pliron::builtin::ops::ModuleOp;
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::{Context, Ptr};
use pliron::graph::dominance::DomInfo;
use pliron::irbuild::IRStatus;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::{Op, op_cast, op_impls};
use pliron::operation::Operation;
use pliron::opts::dce::BlockArgRemoval;
use pliron::pass::{AnalysisManager, NestedOpsPass, OpPass, Pass, PassResult, Passes};
use pliron::printable::Printable;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron_llvm::op_interfaces::PointerTypeResult;
use pliron_llvm::ops::{AllocaOp, GepIndex, GetElementPtrOp, LoadOp, StoreOp};

use super::{OptLevel, PlironError, PlironErrorKind};

/// Run `work` as one phase of the `--timings` report (the bench driver's
/// per-phase compile-timing channel, keyed by this leaf name).
/// Instrumentation stays inert unless measurement is requested.
pub fn timing<T>(phase: &'static str, work: impl FnOnce() -> T) -> T {
    let _span = mojito_common::timing::span(phase);
    work()
}

/// One profile's complete optimization policy: the pliron cleanup stage plus
/// the profile's LLVM pipeline selection.
pub struct Pipeline {
    profile: OptLevel,
}

impl Pipeline {
    pub(super) const fn for_profile(profile: OptLevel) -> Self {
        Self { profile }
    }

    /// Run the profile-independent pliron cleanup stage: rebuild SSA out of
    /// the variable-slot allocas and drop the dead scaffolding. The pass
    /// construction must stay in sync with [`PLIRON_FUNCTION_PASSES`].
    pub(super) fn run_pliron_passes(
        context: &mut Context,
        module: ModuleOp,
    ) -> Result<(), PlironError> {
        let mut module_passes = OpPass::<ModuleOp, Passes>::default();
        let mut per_func = Passes::default();
        per_func.add_pass(OpPass::<pliron_llvm::ops::FuncOp, PinPunnedSlots>::default());
        per_func.add_pass(OpPass::<
            pliron_llvm::ops::FuncOp,
            pliron::opts::mem2reg::Mem2RegPass,
        >::default());
        per_func.add_pass(OpPass::<pliron_llvm::ops::FuncOp, EraseDeadBlockArgs>::default());
        per_func
            .add_pass(OpPass::<pliron_llvm::ops::FuncOp, pliron::opts::dce::DCEPass>::default());
        module_passes.add_pass(NestedOpsPass::new(per_func));
        let mut analyses = AnalysisManager::default();
        // The instrumented lane: verify around every individual pass, not
        // just the whole pipeline (`compile` always verifies before and
        // after). Off unless requested — verification is quadratic-ish.
        if std::env::var_os("MOJITO_PLIRON_VERIFY_EACH_PASS").is_some() {
            analyses.set_config(pliron::pass::PMConfig {
                verify_before_all: true,
                verify_after_all: true,
                ..Default::default()
            });
        }
        module_passes
            .run(module.get_operation(), context, &mut analyses)
            .map_err(|error| PlironError {
                function: None,
                kind: PlironErrorKind::Emit(format!(
                    "cleanup pass pipeline failed: {}",
                    error.disp(context)
                )),
                location: None,
            })?;
        Ok(())
    }

    /// The LLVM pass pipeline the external `opt` runs over emitted bitcode,
    /// when the profile has one.
    pub(super) const fn llvm_pipeline(&self) -> Option<&'static str> {
        match self.profile {
            OptLevel::O0 => None,
            OptLevel::Release => Some("default<O1>"),
        }
    }

    /// Stable rendering of the profile's full pipeline policy, pinned by the
    /// snapshot tests below so policy changes are always deliberate diffs.
    /// Test-only until the toolchain report surfaces it on the CLI.
    #[cfg(test)]
    #[allow(
        clippy::format_push_string,
        reason = "TODO: write! into the buffer instead"
    )]
    pub(super) fn describe(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("profile: {}\n", self.profile_name()));
        out.push_str(&format!(
            "pliron function passes: {}\n",
            PLIRON_FUNCTION_PASSES.join(", ")
        ));
        match self.llvm_pipeline() {
            None => out.push_str("llvm opt pipeline: (none)\n"),
            Some(passes) => {
                out.push_str(&format!("llvm opt pipeline: {passes}\n"));
                out.push_str(&format!(
                    "opt argv template: opt -passes={passes} <bitcode> -o <bitcode>\n"
                ));
            }
        }
        out
    }

    #[cfg(test)]
    const fn profile_name(&self) -> &'static str {
        match self.profile {
            OptLevel::O0 => "O0",
            OptLevel::Release => "release (alias: 1)",
        }
    }
}

/// Keep each stack slot whose loads and stores access it at more than one
/// type in memory, as LLVM's `isAllocaPromotable` keeps it, and type each
/// slot only ever accessed at one type by that type, as LLVM's SROA
/// rewrites a byte alloca to the type its accesses share.
///
/// pliron-llvm 0.20.0's `LoadOp` and `StoreOp` report a promotable use
/// whatever their access type, so its mem2reg forwards an `i64` stored
/// into a slot to a `ptr` load from it — upstream's
/// `Pointer(to=address).unsafe_bitcast[Pointer[...]]()[]`, an `Int` slot
/// read as a pointer. Each access at a type other than the slot's own
/// then addresses the slot through a zero-offset GEP, which is no
/// promotable use, so the slot stays an alloca and the access reads or
/// writes its bytes. mem2reg also types the block argument that joins a
/// slot's stores, and the poison read before any store, by the slot's
/// allocated type, so a byte slot every access reads and writes as one
/// `i64` would join its stores in an `i8`; such a slot, when its loads and
/// stores are its only uses, takes the access type as its own.
#[derive(Default)]
struct PinPunnedSlots;

impl Pass for PinPunnedSlots {
    fn name(&self) -> &'static str {
        "pin-punned-slots"
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> pliron::result::Result<PassResult> {
        let mut result = PassResult::default();
        for alloca in allocas(op, ctx) {
            let slot = alloca.get_result(ctx);
            let element = alloca.result_pointee_type(ctx);
            let accesses: Vec<(Ptr<Operation>, usize, TypeHandle)> = slot
                .uses(ctx)
                .into_iter()
                .filter_map(|r#use| {
                    let user = r#use.user_op();
                    let index = r#use.find_index(ctx);
                    access_type(user, index, ctx).map(|access| (user, index, access))
                })
                .collect();
            let Some(&(_, _, first)) = accesses.first() else {
                continue;
            };
            if accesses.iter().all(|(_, _, access)| *access == first) {
                if first != element && accesses.len() == slot.num_uses(ctx) {
                    alloca.set_attr_llvm_alloca_element_type(ctx, TypeAttr::new(first));
                    result.ir_changed = IRStatus::Changed;
                }
                continue;
            }
            let punned = accesses
                .into_iter()
                .filter(|(_, _, access)| *access != element);
            let i8_ty: TypeHandle = IntegerType::get(ctx, 8, Signedness::Signless).into();
            let view = GetElementPtrOp::new(ctx, slot, vec![GepIndex::Constant(0)], i8_ty);
            view.get_operation()
                .insert_after(ctx, alloca.get_operation());
            let address = view.get_result(ctx);
            for (user, index, _) in punned {
                Operation::replace_operand(user, ctx, index, address);
            }
            result.ir_changed = IRStatus::Changed;
        }
        result.set_preserved::<DomInfo>();
        Ok(result)
    }
}

/// Erase each block argument nothing reads, to a fixpoint, as pliron's
/// `DCEPass` would, before that pass runs.
///
/// pliron 0.20.0's DCE queues a value once per edge forwarding it to a dead
/// block argument, so a block argument forwarded on two edges to one dead
/// argument (a dead phi `[%a, %x], [%a, %y]`) is erased twice, which
/// panics. mem2reg leaves such phis wherever one slot is stored the same
/// value on two edges and never read after, as a `match`'s unread case
/// argument is; erasing the dead arguments here leaves DCE none to start
/// from.
#[derive(Default)]
struct EraseDeadBlockArgs;

impl Pass for EraseDeadBlockArgs {
    fn name(&self) -> &'static str {
        "erase-dead-block-args"
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> pliron::result::Result<PassResult> {
        let mut result = PassResult::default();
        loop {
            let dead = dead_block_args(op, ctx);
            if dead.is_empty() {
                break;
            }
            for arg in dead {
                erase_block_arg(arg, ctx);
            }
            result.ir_changed = IRStatus::Changed;
        }
        result.set_preserved::<DomInfo>();
        Ok(result)
    }
}

/// The `alloca`s in `op`'s regions.
fn allocas(op: Ptr<Operation>, ctx: &Context) -> Vec<AllocaOp> {
    op.deref(ctx)
        .regions()
        .flat_map(|region| region.deref(ctx).iter(ctx).collect::<Vec<_>>())
        .flat_map(|block| block.deref(ctx).iter(ctx).collect::<Vec<_>>())
        .filter_map(|op| Operation::get_op::<AllocaOp>(op, ctx))
        .collect()
}

/// The type `user` reads or writes through its operand `index` when that
/// operand is the address of a load or store, as mem2reg promotes one.
fn access_type(user: Ptr<Operation>, index: usize, ctx: &Context) -> Option<TypeHandle> {
    if let Some(load) = Operation::get_op::<LoadOp>(user, ctx) {
        return (index == 0).then(|| load.get_operation().deref(ctx).get_type(0));
    }
    let store = Operation::get_op::<StoreOp>(user, ctx)?;
    (index == 1).then(|| {
        store
            .get_operation()
            .deref(ctx)
            .get_operand(0)
            .get_type(ctx)
    })
}

/// The block arguments of `op`'s regions nothing reads that DCE may erase:
/// the region's op allows it and every predecessor's terminator branches.
fn dead_block_args(op: Ptr<Operation>, ctx: &Context) -> Vec<Value> {
    let mut dead = Vec::new();
    let op_dyn = Operation::get_op_dyn(op, ctx);
    let Some(removal) = op_cast::<dyn BlockArgRemoval>(&*op_dyn) else {
        return dead;
    };
    for region in op.deref(ctx).regions() {
        for block in region.deref(ctx).iter(ctx) {
            if !removal.can_remove_block_args(ctx, block)
                || !block.preds(ctx).iter().all(|pred| {
                    pred.deref(ctx)
                        .get_terminator(ctx)
                        .is_some_and(|terminator| {
                            op_impls::<dyn BranchOpInterface>(&*Operation::get_op_dyn(
                                terminator, ctx,
                            ))
                        })
                })
            {
                continue;
            }
            dead.extend(block.deref(ctx).arguments().filter(|arg| !arg.is_used(ctx)));
        }
    }
    dead
}

/// Erase the block argument `arg` and the operand each predecessor
/// forwards to it.
fn erase_block_arg(arg: Value, ctx: &mut Context) {
    let Some(block) = arg.defining_block() else {
        return;
    };
    let index = arg.find_index(ctx);
    for edge in block.uses(ctx) {
        let successor = edge.find_index(ctx);
        let terminator = Operation::get_op_dyn(edge.user_op(), ctx);
        if let Some(branch) = op_cast::<dyn BranchOpInterface>(&*terminator) {
            branch.remove_successor_operand(ctx, successor, index);
        }
    }
    BasicBlock::remove_argument(block, ctx, index);
}

/// The pliron cleanup stage's ordered per-function pass names, as rendered by
/// [`Pipeline::describe`]. Kept adjacent to [`Pipeline::run_pliron_passes`],
/// which constructs exactly this sequence.
#[cfg(test)]
const PLIRON_FUNCTION_PASSES: &[&str] = &[
    "pin-punned-slots",
    "mem2reg",
    "erase-dead-block-args",
    "dce",
];

#[cfg(test)]
mod tests {
    use super::*;
    use expect_test::expect;
    use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
    use pliron::context::Ptr;
    use pliron::irbuild::IRStatus;
    use pliron::linked_list::ContainsLinkedList;
    use pliron::operation::Operation;
    use pliron::pass::{Analysis, PassResult};

    /// Test analysis: the number of immediately nested operations.
    struct NestedOpCount {
        count: usize,
    }

    impl Analysis for NestedOpCount {
        fn name(&self) -> &'static str {
            "nested-op-count"
        }

        fn compute(
            op: Ptr<Operation>,
            ctx: &Context,
            _analyses: &mut AnalysisManager,
        ) -> pliron::result::Result<Self> {
            let mut count = 0;
            for region in op.deref(ctx).regions() {
                for block in region.deref(ctx).iter(ctx) {
                    count += block.deref(ctx).iter(ctx).count();
                }
            }
            Ok(Self { count })
        }
    }

    /// Test pass: computes [`NestedOpCount`], optionally appends a nested
    /// module (a real mutation), and reports the configured status and
    /// preservation — the knobs the invalidation contract turns on.
    struct ProbePass {
        target: ModuleOp,
        mutate: bool,
        report_changed: bool,
        preserve: bool,
    }

    impl Pass for ProbePass {
        fn name(&self) -> &'static str {
            "probe"
        }

        fn run(
            &mut self,
            op: Ptr<Operation>,
            ctx: &mut Context,
            analyses: &mut AnalysisManager,
        ) -> pliron::result::Result<PassResult> {
            analyses.get_analysis::<NestedOpCount>(op, ctx)?;
            if self.mutate {
                let child = ModuleOp::new(ctx, "child".try_into().expect("valid identifier"));
                self.target.append_operation(ctx, child.get_operation(), 0);
            }
            let mut result = PassResult::default();
            result.ir_changed = if self.report_changed {
                IRStatus::Changed
            } else {
                IRStatus::Unchanged
            };
            if self.preserve {
                result.set_preserved::<NestedOpCount>();
            }
            Ok(result)
        }
    }

    #[test]
    fn pliron_analysis_evicted_when_mutating_pass_does_not_preserve() {
        let mut ctx = Context::new();
        let module = ModuleOp::new(&mut ctx, "m".try_into().expect("valid identifier"));
        let mut passes = Passes::default();
        passes.add_pass(ProbePass {
            target: module,
            mutate: true,
            report_changed: true,
            preserve: false,
        });
        let mut analyses = AnalysisManager::default();
        passes
            .run(module.get_operation(), &mut ctx, &mut analyses)
            .expect("pipeline runs");
        assert!(
            analyses
                .try_get_analysis::<NestedOpCount>(module.get_operation())
                .is_none(),
            "a mutating pass that does not preserve the analysis must evict it"
        );
    }

    #[test]
    fn pliron_analysis_retained_when_preserved_or_unchanged() {
        for (mutate, report_changed, preserve) in [(true, true, true), (false, false, false)] {
            let mut ctx = Context::new();
            let module = ModuleOp::new(&mut ctx, "m".try_into().expect("valid identifier"));
            let mut passes = Passes::default();
            passes.add_pass(ProbePass {
                target: module,
                mutate,
                report_changed,
                preserve,
            });
            let mut analyses = AnalysisManager::default();
            passes
                .run(module.get_operation(), &mut ctx, &mut analyses)
                .expect("pipeline runs");
            assert!(
                analyses
                    .try_get_analysis::<NestedOpCount>(module.get_operation())
                    .is_some(),
                "preserved-or-unchanged (mutate={mutate}) must retain the analysis"
            );
        }
    }

    #[test]
    fn pliron_wrongly_preserved_analysis_serves_stale_data() {
        // The failure mode the invalidation contract exists to prevent: a
        // pass that mutates but wrongly preserves leaves a cached analysis
        // that no longer matches a fresh compute.
        let mut ctx = Context::new();
        let module = ModuleOp::new(&mut ctx, "m".try_into().expect("valid identifier"));
        let mut passes = Passes::default();
        passes.add_pass(ProbePass {
            target: module,
            mutate: true,
            report_changed: true,
            preserve: true,
        });
        let mut analyses = AnalysisManager::default();
        passes
            .run(module.get_operation(), &mut ctx, &mut analyses)
            .expect("pipeline runs");
        let stale = analyses
            .try_get_analysis::<NestedOpCount>(module.get_operation())
            .expect("wrongly preserved analysis is still cached")
            .count;
        let fresh = NestedOpCount::compute(module.get_operation(), &ctx, &mut analyses)
            .expect("fresh compute")
            .count;
        assert_eq!(stale, 0);
        assert_eq!(fresh, 1, "the mutation added one nested op");
        assert_ne!(stale, fresh, "the cached analysis is stale");
    }

    #[test]
    fn pliron_nested_pass_change_evicts_module_level_analyses() {
        // The production pipeline's exact composition: a module-level
        // OpPass<ModuleOp, Passes> around a NestedOpsPass. A change reported
        // inside the nested boundary must evict analyses cached for the
        // module op too (retain_preserved evicts by analysis type across
        // every op key).
        let mut ctx = Context::new();
        let module = ModuleOp::new(&mut ctx, "m".try_into().expect("valid identifier"));
        let child = ModuleOp::new(&mut ctx, "child".try_into().expect("valid identifier"));
        module.append_operation(&mut ctx, child.get_operation(), 0);

        let mut analyses = AnalysisManager::default();
        analyses
            .get_analysis::<NestedOpCount>(module.get_operation(), &ctx)
            .expect("precompute module-level analysis");

        let mut module_passes = OpPass::<ModuleOp, Passes>::default();
        let mut per_child = Passes::default();
        per_child.add_pass(OpPass::<ModuleOp, ProbePass>::new(
            pliron::pass::OpGuard::default(),
            ProbePass {
                target: child,
                mutate: true,
                report_changed: true,
                preserve: false,
            },
        ));
        module_passes.add_pass(NestedOpsPass::new(per_child));
        module_passes
            .run(module.get_operation(), &mut ctx, &mut analyses)
            .expect("nested pipeline runs");
        assert!(
            analyses
                .try_get_analysis::<NestedOpCount>(module.get_operation())
                .is_none(),
            "a nested change must evict module-level analyses"
        );
    }

    /// A byte slot every access reads and writes as one `i64`, stored on a
    /// loop's back edge, promotes to an `i64` block argument rather than to
    /// one typed by the slot's `i8` storage.
    #[test]
    fn byte_slot_accessed_at_one_type_promotes_at_that_type() {
        use pliron::irfmt::parsers::spaced;
        use pliron::parsable::parse_from_str;
        use pliron::result::ExpectOk;

        const LOOP: &str = "builtin.module @m
{
  ^entry():
    llvm.func @f: llvm.func <builtin.integer i64(builtin.integer i64) variadic = false>
      []
    {
      ^b0(a: builtin.integer i64):
        n = llvm.constant <builtin.integer <8: i64>> : builtin.integer i64;
        s = llvm.alloca [builtin.integer i8 x n] [align : 8] : llvm.ptr (0);
        llvm.store *s <- a ;
        llvm.br ^b1()

      ^b1():
        x = llvm.load s  : builtin.integer i64;
        c = llvm.icmp x <SLT> n : builtin.integer i1;
        llvm.cond_br if c ^b2() else ^b3()

      ^b2():
        y = llvm.add x, n <{nsw=false,nuw=false}>: builtin.integer i64;
        llvm.store *s <- y ;
        llvm.br ^b1()

      ^b3():
        llvm.return x
    }
}
";
        let mut ctx = Context::new();
        let module =
            parse_from_str(spaced(Operation::top_level_parser()), &mut ctx, LOOP).expect_ok(&ctx);
        let module = Operation::get_op::<ModuleOp>(module, &ctx).expect("a module");
        Pipeline::run_pliron_passes(&mut ctx, module).expect("cleanup runs");
        pliron::operation::verify_operation(module.get_operation(), &ctx).expect_ok(&ctx);
        let text = module.get_operation().disp(&ctx).to_string();
        assert!(!text.contains("llvm.alloca"), "the slot promotes:\n{text}");
    }

    #[test]
    fn pliron_pipeline_snapshot_o0() {
        expect![[r"
            profile: O0
            pliron function passes: pin-punned-slots, mem2reg, erase-dead-block-args, dce
            llvm opt pipeline: (none)
        "]]
        .assert_eq(&Pipeline::for_profile(OptLevel::O0).describe());
    }

    #[test]
    fn pliron_pipeline_snapshot_release() {
        expect![[r"
            profile: release (alias: 1)
            pliron function passes: pin-punned-slots, mem2reg, erase-dead-block-args, dce
            llvm opt pipeline: default<O1>
            opt argv template: opt -passes=default<O1> <bitcode> -o <bitcode>
        "]]
        .assert_eq(&Pipeline::for_profile(OptLevel::Release).describe());
    }
}
