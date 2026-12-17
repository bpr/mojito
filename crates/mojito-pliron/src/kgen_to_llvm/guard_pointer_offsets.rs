//! `guard-pointer-offsets`: the check of each pointer a `pop.offset`
//! moves, before an op that may access the address it computes.
//!
//! Upstream has no such pass: its GEP checks nothing. The VM, the
//! executable oracle, traps when a program accesses memory through a
//! dangling or freed pointer, and the MIR lowering keeps that trap by
//! asking the runtime's allocation registry about the pointer before the
//! access (`FnLowering::guard_offset_operands`). This pass inserts the
//! same check into each `kgen.func` before the lowering's other passes
//! run, while every `pop.offset` is still in the body, following the MIR
//! lowering's rules over the dialect's values:
//!
//! - A `pop.offset` over an element with a size is the root of its result;
//!   a zero-sized element is never accessed, so its offset is not one.
//! - A speculatable op ([`Effects::speculatable`]) only computes another
//!   address or reads one as an integer: it checks nothing, and its
//!   results that may hold an address (a type no lane holds) derive from
//!   its operands' roots. Any other op's results derive from none, as does
//!   a block argument, so an address a region carries checks nothing
//!   (the MIR lowering's `bind_carried`).
//! - Any other op checks the pointer of each root its operands derive
//!   from, but the value a `pop.store` stores, which it carries, not
//!   accesses. A block's terminator carries its operands out and checks
//!   nothing.
//! - A root checked earlier in the block is not checked again until an op
//!   that may call, or holds regions, runs; a block starts with none
//!   checked, as a loop body runs again after a call.
//!
//! A check calls `mjrt_pointer_status` on the generic address of the
//! offset's pointer and traps through `mjrt_trap` in an `hlcf.if` on a
//! dangling (1) or freed (2) status, with the VM's trap category;
//! `lower-control-flow` turns each `hlcf.if` into blocks. Both runtime
//! functions are declared once in the module.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::{CallOpCallable, SingleBlockRegionInterface};
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::identifier::Identifier;
use pliron::input_err;
use pliron::irbuild::inserter::{Inserter, OpInsertionPoint};
use pliron::irbuild::listener::Recorder;
use pliron::irbuild::rewriter::IRRewriter;
use pliron::linked_list::ContainsLinkedList;
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;
use pliron_llvm::attributes::ICmpPredicateAttr;
use pliron_llvm::op_interfaces::CastOpInterface;
use pliron_llvm::ops::{AddrSpaceCastOp, CallOp, ICmpOp};

use mojito_dialect::effects::MemoryEffectsInterface;
use mojito_dialect::hlcf::ops::IfOp;
use mojito_dialect::kgen::ops::{FuncOp as KgenFuncOp, Signature as KgenSignature};
use mojito_dialect::kgen::variant::VariantCreateOp;
use mojito_dialect::mojito::aggregate::FieldGetOp;
use mojito_dialect::mojito::variant::VariantCopyOp;
use mojito_dialect::pop::memory::StoreOp as PopStoreOp;
use mojito_dialect::pop::scalar::{OffsetOp, ScalarEffects};
use mojito_mir::mir::core::{Effects, lane_type};

use super::carried;
use super::llvm_lowering_utils::{
    cast, declare_runtime, insert, integer, pointer, runtime_type, yielding_block,
};
use super::type_converter::TypeConverter;
use crate::TrapCategory;
use crate::lower::value_address_space;

/// The pass's name.
pub const PASS_NAME: &str = "guard-pointer-offsets";

/// `guard-pointer-offsets` by the module's type converter `converter`.
pub struct GuardPointerOffsetsPass {
    converter: Rc<TypeConverter>,
}

impl GuardPointerOffsetsPass {
    pub const fn new(converter: Rc<TypeConverter>) -> Self {
        Self { converter }
    }
}

impl Pass for GuardPointerOffsetsPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a `builtin.module`"
            );
        };
        let functions: Vec<KgenFuncOp> = module
            .get_body(ctx, 0)
            .deref(ctx)
            .iter(ctx)
            .filter_map(|op| Operation::get_op::<KgenFuncOp>(op, ctx))
            .collect();
        let mut guarded = false;
        for func in functions {
            let symbol = KgenSignature::of(ctx, func.get_operation())?.symbol;
            let mut guards = Guards {
                converter: &self.converter,
                function: symbol,
                roots: HashMap::new(),
                bases: Vec::new(),
                rewriter: IRRewriter::default(),
                guarded: false,
            };
            guards.block(ctx, func.body(ctx))?;
            guarded |= guards.guarded;
        }
        if guarded {
            declare_runtime(ctx, module, STATUS)?;
            declare_runtime(ctx, module, TRAP)?;
        }
        let mut result = PassResult::default();
        result.ir_changed = guarded.into();
        Ok(result)
    }
}

/// The runtime function a check asks about a pointer.
const STATUS: &str = "mjrt_pointer_status";

/// The runtime function a failed check calls.
const TRAP: &str = "mjrt_trap";

/// The guard of one function, `function`.
struct Guards<'a> {
    converter: &'a TypeConverter,
    function: String,
    /// The roots, indices into [`Self::bases`], each value derives from.
    roots: HashMap<Value, Vec<usize>>,
    /// The pointer of each root `pop.offset`, in the order they ran.
    bases: Vec<Value>,
    rewriter: IRRewriter<Recorder>,
    guarded: bool,
}

impl Guards<'_> {
    /// Guard the ops of `block`, none of its roots checked at its start.
    fn block(&mut self, ctx: &mut Context, block: Ptr<BasicBlock>) -> Result<()> {
        let ops: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
        let terminator = ops.last().copied();
        let mut checked = HashSet::new();
        for op in ops {
            let effects = effects(ctx, op);
            let speculatable = effects.speculatable();
            let mut operands: Vec<Value> = op.deref(ctx).operands().collect();
            if Operation::is_op::<PopStoreOp>(op, ctx) {
                operands.remove(0);
            }
            let mut roots: Vec<usize> = operands
                .iter()
                .filter_map(|operand| self.roots.get(operand))
                .flatten()
                .copied()
                .collect();
            roots.sort_unstable();
            roots.dedup();
            if !speculatable && Some(op) != terminator {
                for &root in &roots {
                    if checked.insert(root) {
                        self.check(ctx, op, self.bases[root])?;
                    }
                }
            }
            let regions: Vec<_> = op.deref(ctx).regions().collect();
            for region in &regions {
                let blocks: Vec<_> = region.deref(ctx).iter(ctx).collect();
                for nested in blocks {
                    self.block(ctx, nested)?;
                }
            }
            self.track(ctx, op, speculatable, &roots)?;
            if !regions.is_empty() || effects.contains(Effects::CALLS) {
                checked.clear();
            }
        }
        Ok(())
    }

    /// Record the roots each result of `op` derives from, once `op`,
    /// `speculatable` or not, over operands deriving from `roots`,
    /// defines it.
    fn track(
        &mut self,
        ctx: &Context,
        op: Ptr<Operation>,
        speculatable: bool,
        roots: &[usize],
    ) -> Result<()> {
        let own = self.offset_root(ctx, op)?;
        let results: Vec<Value> = op.deref(ctx).results().collect();
        for result in results {
            let mut derived = if speculatable {
                roots.to_vec()
            } else {
                Vec::new()
            };
            derived.extend(own);
            let holds_address = self
                .converter
                .ty(ctx, result.get_type(ctx))
                .map_or(true, |ty| !lane_type(&ty));
            if !derived.is_empty() && holds_address {
                self.roots.insert(result, derived);
            }
        }
        Ok(())
    }

    /// The root `op` is, when it is a `pop.offset` over an element with a
    /// size.
    fn offset_root(&mut self, ctx: &Context, op: Ptr<Operation>) -> Result<Option<usize>> {
        if !Operation::is_op::<OffsetOp>(op, ctx) {
            return Ok(None);
        }
        let pointer = op.deref(ctx).get_operand(0);
        let ty = self.converter.ty(ctx, pointer.get_type(ctx))?;
        let Some((element, _)) = ty.kind().address_parts() else {
            return Ok(None);
        };
        let size = self
            .converter
            .layout()
            .layout_of(element)
            .map_err(|error| {
                carried(
                    op.deref(ctx).loc().clone(),
                    crate::PlironError {
                        function: Some(self.function.clone()),
                        kind: crate::PlironErrorKind::Unsupported {
                            construct: format!(
                                "`pop.offset` in `{}` over `{element}`, of no layout ({error})",
                                self.function
                            ),
                        },
                        location: None,
                    },
                )
            })?
            .size;
        if size == 0 {
            return Ok(None);
        }
        self.bases.push(pointer);
        Ok(Some(self.bases.len() - 1))
    }

    /// Check `base`, the pointer of a root, before `op`: trap when the
    /// runtime's registry finds it dangling or freed.
    fn check(&mut self, ctx: &mut Context, op: Ptr<Operation>, base: Value) -> Result<()> {
        let loc = op.deref(ctx).loc().clone();
        self.rewriter
            .set_insertion_point(OpInsertionPoint::BeforeOperation(op));
        let ty = self
            .converter
            .convert(ctx, &self.function, base.get_type(ctx))?;
        let mut address = cast(ctx, &mut self.rewriter, &loc, base, ty);
        if value_address_space(ctx, address) != 0 {
            let generic = pointer(ctx);
            let op = AddrSpaceCastOp::new(ctx, address, generic).get_operation();
            insert(ctx, &mut self.rewriter, op, &loc);
            address = op.deref(ctx).get_result(0);
        }
        let status = CallOp::new(
            ctx,
            CallOpCallable::Direct(Identifier::try_from(STATUS)?),
            runtime_type(ctx, STATUS),
            vec![address],
        );
        insert(ctx, &mut self.rewriter, status.get_operation(), &loc);
        let status = status.get_operation().deref(ctx).get_result(0);
        for (code, category) in [
            (1, TrapCategory::PointerDangling),
            (2, TrapCategory::PointerUseAfterFree),
        ] {
            let code = integer(ctx, &mut self.rewriter, &loc, 32, code);
            let failed = ICmpOp::new(ctx, ICmpPredicateAttr::EQ, status, code).get_operation();
            insert(ctx, &mut self.rewriter, failed, &loc);
            let failed = failed.deref(ctx).get_result(0);
            self.trap_if(ctx, failed, category, &loc)?;
        }
        self.guarded = true;
        Ok(())
    }

    /// Trap with `category` when `condition` holds: an `hlcf.if` on it
    /// whose `then` region calls `mjrt_trap`, inserted at the rewriter's
    /// insertion point, which it leaves after the `hlcf.if`.
    fn trap_if(
        &mut self,
        ctx: &mut Context,
        condition: Value,
        category: TrapCategory,
        loc: &Location,
    ) -> Result<()> {
        let point = self.rewriter.get_insertion_point();
        let guard = IfOp::new(ctx, condition, Vec::new(), 0).get_operation();
        let then_yield = yielding_block(ctx, guard, 0, loc);
        yielding_block(ctx, guard, 1, loc);
        insert(ctx, &mut self.rewriter, guard, loc);
        self.rewriter
            .set_insertion_point(OpInsertionPoint::BeforeOperation(then_yield));
        let code = integer(ctx, &mut self.rewriter, loc, 32, u64::from(category.code()));
        let call = CallOp::new(
            ctx,
            CallOpCallable::Direct(Identifier::try_from(TRAP)?),
            runtime_type(ctx, TRAP),
            vec![code],
        );
        insert(ctx, &mut self.rewriter, call.get_operation(), loc);
        self.rewriter.set_insertion_point(point);
        Ok(())
    }
}

/// What `op` may do besides computing its results, as the core row of the
/// MIR form it stands for says: [`Effects::ANY`] for an op that declares
/// none, a call or a region op among them.
fn effects(ctx: &Context, op: Ptr<Operation>) -> Effects {
    if let Some(get) = Operation::get_op::<FieldGetOp>(op, ctx) {
        return get.effects(ctx);
    }
    if let Some(create) = Operation::get_op::<VariantCreateOp>(op, ctx) {
        return create.effects(ctx);
    }
    if let Some(copy) = Operation::get_op::<VariantCopyOp>(op, ctx) {
        return copy.effects(ctx);
    }
    let dynamic = Operation::get_op_dyn(op, ctx);
    pliron::op::op_cast::<dyn MemoryEffectsInterface>(dynamic.as_ref())
        .map(MemoryEffectsInterface::effects)
        .or_else(|| {
            pliron::op::op_cast::<dyn ScalarEffects>(dynamic.as_ref()).map(ScalarEffects::effects)
        })
        .unwrap_or(Effects::ANY)
}
