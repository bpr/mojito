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
//! offset's pointer and traps by a `mojito.trap_if` on a dangling (1) or
//! freed (2) status, with the VM's trap category; `lower-control-flow`
//! branches from each to the function's one block for its category, which
//! calls `mjrt_trap`. Both runtime functions are declared once in the
//! module.

use std::collections::HashSet;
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
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::utils::table::HMap;
use pliron::value::Value;
use pliron_llvm::attributes::ICmpPredicateAttr;
use pliron_llvm::op_interfaces::CastOpInterface;
use pliron_llvm::ops::{AddrSpaceCastOp, CallOp, ICmpOp};

use mojito_dialect::effects::MemoryEffectsInterface;
use mojito_dialect::kgen::ops::{FuncOp as KgenFuncOp, Signature as KgenSignature};
use mojito_dialect::kgen::variant::VariantCreateOp;
use mojito_dialect::mojito::aggregate::FieldGetOp;
use mojito_dialect::mojito::variant::VariantCopyOp;
use mojito_dialect::pop::memory::StoreOp as PopStoreOp;
use mojito_dialect::pop::scalar::{OffsetOp, ScalarEffects};
use mojito_mir::mir::core::{Effects, lane_type};

use super::carried;
use super::llvm_lowering_utils::{
    TRAP, cast, declare_runtime, insert, integer, pointer, runtime_type, trap_if,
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
                roots: HMap::default(),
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

/// The guard of one function, `function`.
struct Guards<'a> {
    converter: &'a TypeConverter,
    function: String,
    /// The roots, indices into [`Self::bases`], each value derives from.
    roots: HMap<Value, Vec<usize>>,
    /// The pointer of each root `pop.offset`, in the order they ran.
    bases: Vec<Value>,
    rewriter: IRRewriter<Recorder>,
    guarded: bool,
}

impl Guards<'_> {
    /// Guard the ops of `block`, none of its roots checked at its start.
    ///
    /// An op none of whose operands derive from a root checks nothing and
    /// derives nothing, so its effects are read only where a check earlier
    /// in the block may end at it.
    fn block(&mut self, ctx: &mut Context, block: Ptr<BasicBlock>) -> Result<()> {
        let mut checked = HashSet::new();
        let mut next = block.deref(ctx).get_head();
        while let Some(op) = next {
            let roots = self.operand_roots(ctx, op);
            next = op.deref(ctx).get_next();
            let effects = if roots.is_empty() && checked.is_empty() {
                Effects::PURE
            } else {
                effects(ctx, op)
            };
            let speculatable = effects.speculatable();
            if !speculatable && next.is_some() {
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
            let derived = if speculatable { roots } else { Vec::new() };
            self.track(ctx, op, derived)?;
            if !regions.is_empty() || effects.contains(Effects::CALLS) {
                checked.clear();
            }
        }
        Ok(())
    }

    /// The roots the operands of `op` derive from, in the order they ran,
    /// but those of the value a `pop.store` stores.
    fn operand_roots(&self, ctx: &Context, op: Ptr<Operation>) -> Vec<usize> {
        if self.roots.is_empty() {
            return Vec::new();
        }
        let carried = usize::from(Operation::is_op::<PopStoreOp>(op, ctx));
        let mut roots: Vec<usize> = op
            .deref(ctx)
            .operands()
            .skip(carried)
            .filter_map(|operand| self.roots.get(&operand))
            .flatten()
            .copied()
            .collect();
        roots.sort_unstable();
        roots.dedup();
        roots
    }

    /// Record that each result of `op` that may hold an address derives
    /// from `derived`, and from `op` itself when it is a root.
    fn track(&mut self, ctx: &Context, op: Ptr<Operation>, mut derived: Vec<usize>) -> Result<()> {
        derived.extend(self.offset_root(ctx, op)?);
        if derived.is_empty() {
            return Ok(());
        }
        for result in op.deref(ctx).results() {
            let holds_address = self
                .converter
                .ty(ctx, result.get_type(ctx))
                .map_or(true, |ty| !lane_type(&ty));
            if holds_address {
                self.roots.insert(result, derived.clone());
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
            trap_if(ctx, &mut self.rewriter, &loc, failed, category);
        }
        self.guarded = true;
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
