//! `lower-arg-conventions`: the caller half of upstream's
//! `LowerArgConventions` (`LowerArgConventions.cpp`), which upstream nests
//! on each `kgen.func` straight after the elaborator's symbol passes.
//!
//! At each `kgen.call`, an argument passing a `!lit.ref` where the
//! instance's callee takes the parameter by value (upstream's `imm_mem`
//! lowered to `imm`, a `read x: T` at `T = Int`) is loaded through with a
//! `pop.load`, as is a `deinit` receiver the instance makes
//! register-passable. Then each owned argument of a type kept in memory
//! is stored into a temporary of its own, whose address it passes, and
//! whose lifetime ends after the call (upstream's `owned_in_mem`).
//!
//! Which arguments are MIR's rule ([`loaded_call_operands`] and
//! [`spilled_call_operands`]), read from the callee's declaration and the
//! arguments' types. Every load comes before every temporary, function
//! wide, as MIR's two walks mint their registers. Every op made is at the
//! call's location, and each value it makes has the span of the argument
//! it stands in for.
//!
//! A call through a bound, a function value, or a method op is never
//! rewritten after elaboration, so only `kgen.call` is read.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_mir::mir::{
    MirDeclarations, MirFunctionDeclaration, loaded_call_operands, spilled_call_operands,
};
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind};

use super::callees::Callees;
use super::run_folding;
use super::trivial_types::TrivialTypes;
use crate::fold::FoldAdaptor;
use crate::kgen::call::{CallOp, CallOpInterface};
use crate::mojito::call::spread_position;
use crate::mojito::memory::PointerConvertOp;
use crate::pop::memory::{
    LoadOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp, StackAllocationOp, StoreOp,
    address_element,
};
use crate::rewriter::{PatternRewriter, nested_ops};
use crate::types::import_type;

/// MIR's rule picking a direct call's arguments by its callee's
/// declaration and their types ([`loaded_call_operands`]).
type CallRule = fn(&MirFunctionDeclaration, &[Ty], Option<usize>, &MirDeclarations) -> Vec<usize>;

/// The pass's name, upstream's flag spelling.
pub const PASS_NAME: &str = "lower-arg-conventions";

/// `lower-arg-conventions` over one function op of a `builtin.module`.
#[derive(Debug, Default, Clone, Copy)]
pub struct LowerArgConventionsPass;

impl Pass for LowerArgConventionsPass {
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
            lower(ctx, op, types, callees)
        })
    }
}

/// Lower the arguments of each `kgen.call` of `function`; returns whether
/// any changed.
fn lower(
    ctx: &mut Context,
    function: Ptr<Operation>,
    types: &TrivialTypes,
    callees: &Callees,
) -> Result<bool> {
    let constants = |_: &Context, _: Value| None;
    let adaptor = FoldAdaptor::new(types, callees, &constants);
    let mut rewriter = PatternRewriter::new(ctx, function, adaptor);
    let calls: Vec<CallOp> = nested_ops(ctx, function)
        .into_iter()
        .filter_map(|op| Operation::get_op::<CallOp>(op, ctx))
        .collect();
    let declarations = types.declarations();
    let mut changed = false;
    for &call in &calls {
        for position in arguments_by(ctx, &rewriter, call, declarations, loaded_call_operands)? {
            changed |= load_argument(ctx, &mut rewriter, call, position);
        }
    }
    for &call in &calls {
        let spilled = arguments_by(ctx, &rewriter, call, declarations, spilled_call_operands)?;
        if spilled.is_empty() {
            continue;
        }
        let mut temporaries = Vec::with_capacity(spilled.len());
        for position in spilled {
            temporaries.push(spill_argument(ctx, &mut rewriter, call, position, types)?);
        }
        let op = call.get_operation();
        let end = StackAllocLifetimeEndOp::new(ctx, temporaries).get_operation();
        rewriter.locate_at(ctx, op, end);
        end.insert_after(ctx, op);
        changed = true;
    }
    Ok(changed)
}

/// The rule `rule` of the MIR pass over `call`'s arguments: the positions
/// it picks, in its order; none for a callee the module does not declare.
fn arguments_by(
    ctx: &Context,
    rewriter: &PatternRewriter<'_>,
    call: CallOp,
    declarations: &MirDeclarations,
    rule: CallRule,
) -> Result<Vec<usize>> {
    let Some(symbol) = call.callee(ctx) else {
        return Ok(Vec::new());
    };
    let Some(callee) = rewriter.adaptor.callee(ctx, &symbol.symbol)? else {
        return Ok(Vec::new());
    };
    let Some(gap) = call.gap(ctx) else {
        return Ok(Vec::new());
    };
    let Some(operand_tys) = call
        .arguments(ctx)
        .into_iter()
        .map(|argument| rewriter.adaptor.ty(ctx, argument))
        .collect::<Option<Vec<Ty>>>()
    else {
        return Ok(Vec::new());
    };
    let spread = spread_position(&gap.spread);
    Ok(rule(
        &callee.declaration,
        &operand_tys,
        spread,
        declarations,
    ))
}

/// Load `call`'s argument `position` through the reference it passes, and
/// pass the value loaded instead; returns whether it was a reference.
fn load_argument(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    call: CallOp,
    position: usize,
) -> bool {
    let op = call.get_operation();
    let reference = op.deref(ctx).get_operand(position);
    let Some(referent) = address_element(ctx, reference.get_type(ctx)) else {
        return false;
    };
    let made = LoadOp::new(ctx, reference, referent).get_operation();
    let loaded = rewriter.define_like(ctx, op, made, reference);
    made.insert_before(ctx, op);
    Operation::replace_operand(op, ctx, position, loaded);
    true
}

/// Store `call`'s argument `position` into a temporary of its own, and pass
/// a mutable reference to it instead; returns the temporary, whose lifetime
/// the call ends.
///
/// The reference is named before the temporary, as MIR mints its register
/// first.
fn spill_argument(
    ctx: &mut Context,
    rewriter: &mut PatternRewriter<'_>,
    call: CallOp,
    position: usize,
    types: &TrivialTypes,
) -> Result<Value> {
    let op = call.get_operation();
    let value = op.deref(ctx).get_operand(position);
    let ty = types.export(ctx, value.get_type(ctx))?;
    let reference = Ty::from(TyKind::Ref(RefTy {
        referent: ty.clone(),
        origin: Origin::Untracked { mutable: true },
        mutability: Mutability::Mutable,
        address_space: AddressSpaceSlot::GENERIC,
    }));
    let reference = import_type(ctx, &reference)?;
    let pointer = import_type(ctx, &Ty::kgen_pointer(ty, AddressSpaceSlot::GENERIC))?;
    let allocation = StackAllocationOp::new(ctx, pointer).get_operation();
    let address = allocation.deref(ctx).get_result(0);
    let convert = PointerConvertOp::new(ctx, address, reference).get_operation();
    let passed = rewriter.define_like(ctx, op, convert, value);
    rewriter.define_like(ctx, op, allocation, value);
    let start = StackAllocLifetimeStartOp::new(ctx, vec![address]).get_operation();
    rewriter.locate_at(ctx, op, start);
    let store = StoreOp::new(ctx, value, address).get_operation();
    rewriter.locate_at(ctx, op, store);
    for made in [allocation, start, store, convert] {
        made.insert_before(ctx, op);
    }
    Operation::replace_operand(op, ctx, position, passed);
    Ok(address)
}
