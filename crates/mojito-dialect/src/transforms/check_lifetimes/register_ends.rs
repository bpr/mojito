//! Owned values and the operands that end them, read off a body's ops.
//!
//! Upstream's `CheckLifetimes` tracks an owned SSA value beside memory
//! values in one `ValueSet`, one bit each: the op defining it initializes
//! it, and an operand that takes ownership (a `var`/`deinit` argument, a
//! store, an aggregate's element) consumes it, as does its destructor
//! call. [`RegisterEnds`] answers both questions for one generator of the
//! parametric import, as MIR's `RegisterEnds` answers them for the
//! function the generator stands for: which values hold an owned value,
//! and which operands each op and each terminator take ownership of. An
//! argument binds its parameter through the callee's
//! [`ParameterContract`], the one binder MIR's copy reads.

use std::collections::{HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::op_cast;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::value::Value;

use mojito_ir::Const;
use mojito_ir::call_bindings::passes_receiver;
use mojito_ir::call_contract::{
    ArgumentBinding, Callee, ParameterContract, callable_contract, owned_convention, owned_register,
};

use mojito_checked::declarations::receiver_value_ty;
use mojito_types::types::{Ty, TyKind};

use super::facts::{Body, Reader};
use crate::export::{ScalarForm, mir_ordered_ops, scalar_form, value_register};
use crate::hlcf::ops::{ComptimeForOp, ComptimeIfOp, IfElifCondYieldOp, IfOp, LoopOp, MatchOp};
use crate::kgen::aggregate::{StructConcatOp, StructCreateOp};
use crate::kgen::call::{
    CallIndirectOp, CallOp, CallOpInterface, CallOperands, CallParamOp, RaiseEdgeInterface,
};
use crate::kgen::comptime::RebindOp;
use crate::kgen::constant::{ParamConstantOp, export_constant};
use crate::kgen::variant::VariantCreateOp;
use crate::lit::ops::TryOp;
use crate::lit::pack::{RefPackConcatOp, RefPackCreateOp};
use crate::lit::var::{Access, LoadConsumeOp, RefLoadOp, RefStoreOp};
use crate::mojito::aggregate::ClosureMakeOp;
use crate::mojito::call::{CallMethodOp, name_of, spread_position};
use crate::mojito::constant::StoreToMemOp;
use crate::mojito::lifecycle::{DropRegOp, PointerTakeOp, ValueCopyOp, ValueMoveOp};
use crate::mojito::scalar::OperatorCallOp;
use crate::mojito::variant::{VariantCopyOp, VariantTakeOp};
use crate::pop::array::{ArrayCreateOp, ArrayGetOp, ArrayRepeatOp, ArrayReplaceOp};
use crate::rewriter::{operands, region_blocks};

/// The owned values of one generator and the operands that end them.
///
/// A value is owned when it holds a fresh owned value whose drop runs code
/// (an op's owned result, [`owned_register`]) or is a region argument of
/// such a type, is no compile-time argument a call passes as a parameter
/// (a parameter value, upstream's attribute, not an SSA value), and is not
/// a borrowed pack: a `kgen.struct_create`, `pop.array_create`, or
/// reference pack one of whose elements is an owned-typed value that is
/// not owned (a shallow read), upstream's non-owned `VariadicPack` of
/// references. A borrowed pack takes ownership of no element; its owned
/// elements outlive it.
pub struct RegisterEnds {
    owned: HashSet<Value>,
    /// The owned values, by the register each stands for.
    ordered: Vec<Value>,
    borrowed_packs: HashSet<Value>,
    consumed: HashMap<Ptr<Operation>, Vec<Value>>,
    positions: HashMap<Ptr<Operation>, Vec<usize>>,
    forwarded: HashMap<Ptr<Operation>, Vec<Value>>,
    ended: HashMap<Ptr<Operation>, Vec<Value>>,
}

impl RegisterEnds {
    /// Whether `value` holds an owned value whose end matters.
    pub fn owned(&self, value: Value) -> bool {
        self.owned.contains(&value)
    }

    /// Whether the generator has no owned value.
    pub fn is_empty(&self) -> bool {
        self.owned.is_empty()
    }

    /// The owned values in the order of the registers they stand for,
    /// MIR's root order.
    pub fn owned_values(&self) -> &[Value] {
        &self.ordered
    }

    /// Whether `value` is a borrowed pack.
    pub fn is_borrowed_pack(&self, value: Value) -> bool {
        self.borrowed_packs.contains(&value)
    }

    /// The operands `op` takes ownership of: a stored value, an argument
    /// an owned parameter or collector binds, a receiver the call takes
    /// `var` or `deinit` and passes by value, an owned pack's element, a
    /// storage's initial value, a variant a payload is taken out of, a
    /// variant's new payload, a loop's operands, a rebind's or a value
    /// move's operand, and a destroyed value.
    pub fn consumed(&self, op: Ptr<Operation>) -> &[Value] {
        self.consumed.get(&op).map_or(&[], Vec::as_slice)
    }

    /// The operands `op` hands its callee by storage: an argument an owned
    /// parameter binds by value, a receiver taken `var` or `deinit` by
    /// value, and an operator's owned operand.
    pub fn forwarded(&self, op: Ptr<Operation>) -> &[Value] {
        self.forwarded.get(&op).map_or(&[], Vec::as_slice)
    }

    /// The values the terminator `op` takes ownership of: every value it
    /// carries out of its region and a raised error; an `elif` condition
    /// is only read.
    pub fn consumed_by(&self, op: Ptr<Operation>) -> &[Value] {
        self.ended.get(&op).map_or(&[], Vec::as_slice)
    }

    /// Where among its operands `op`, a terminator or not, holds those it
    /// takes ownership of ([`Self::consumed`], [`Self::consumed_by`]).
    pub fn positions(&self, op: Ptr<Operation>) -> &[usize] {
        self.positions.get(&op).map_or(&[], Vec::as_slice)
    }

    /// Classify the values of the generator `function`, every region's
    /// included, read through `reader`.
    ///
    /// # Errors
    ///
    /// A type that does not export, a value not named after its register,
    /// or a by-address operand whose place the readers do not read.
    pub(super) fn of(ctx: &Context, function: Ptr<Operation>, body: &Body<'_>) -> Result<Self> {
        let ends = Ends {
            ctx,
            body,
            reader: body.reader,
        };
        let ordered_ops = mir_ordered_ops(ctx, function);
        let mut owned = HashSet::new();
        let mut borrowed_packs = HashSet::new();
        let mut parameters = HashSet::new();
        for &op in &ordered_ops {
            parameters.extend(call_split(ctx, op).map_or_else(Vec::new, |split| split.registers));
            let mut defined = ends.owned_results(op)?;
            defined.extend(region_arguments(ctx, op));
            if pack(ctx, op) {
                let mut borrowed = false;
                for element in operands(ctx, op) {
                    if ends.owned_typed(element)? && !owned.contains(&element) {
                        borrowed = true;
                    }
                }
                if borrowed {
                    let result = op.deref(ctx).get_result(0);
                    borrowed_packs.insert(result);
                    defined.retain(|value| *value != result);
                }
            }
            for value in defined {
                if ends.owned_typed(value)? {
                    owned.insert(value);
                }
            }
        }
        owned.retain(|value| !parameters.contains(value));
        let mut ordered = owned
            .iter()
            .map(|value| value_register(ctx, *value).map(|register| (register, *value)))
            .collect::<Result<Vec<_>>>()?;
        ordered.sort_unstable_by_key(|(register, _)| *register);
        let mut consumed = HashMap::new();
        let mut forwarded = HashMap::new();
        let mut ended = HashMap::new();
        let mut positions = HashMap::new();
        for &op in &ordered_ops {
            let all = operands(ctx, op);
            let values = |at: &[usize]| at.iter().map(|at| all[*at]).collect::<Vec<_>>();
            if terminator(ctx, op) {
                let read = usize::from(Operation::is_op::<IfElifCondYieldOp>(op, ctx));
                let taken: Vec<usize> = (read..all.len()).collect();
                if !taken.is_empty() {
                    ended.insert(op, values(&taken));
                    positions.insert(op, taken);
                }
                continue;
            }
            let taken = ends.consumed(op, &borrowed_packs)?;
            if !taken.is_empty() {
                consumed.insert(op, values(&taken));
                positions.insert(op, taken);
            }
            let mut handed = Vec::new();
            ends.taken(op, false, &mut handed)?;
            if !handed.is_empty() {
                forwarded.insert(op, values(&handed));
            }
        }
        Ok(Self {
            owned,
            ordered: ordered.into_iter().map(|(_, value)| value).collect(),
            borrowed_packs,
            consumed,
            positions,
            forwarded,
            ended,
        })
    }
}

/// Whether `op` ends its block.
pub(super) fn terminator(ctx: &Context, op: Ptr<Operation>) -> bool {
    op.deref(ctx)
        .get_parent_block()
        .and_then(|block| block.deref(ctx).get_tail())
        == Some(op)
}

/// The arguments of each block of each region of `op`.
pub(super) fn region_arguments(ctx: &Context, op: Ptr<Operation>) -> Vec<Value> {
    region_blocks(ctx, op)
        .into_iter()
        .flat_map(|block: Ptr<BasicBlock>| block.deref(ctx).arguments().collect::<Vec<_>>())
        .collect()
}

/// Which results of an op are fresh owned values ([`owned_results_of`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnedResults {
    All,
    Last,
    None,
    /// A `kgen.param_constant`'s, unless it names a function.
    Constant,
}

/// Which results of `op` are fresh owned values.
///
/// Some later operand consumes each, or drop elaboration destroys it:
/// a call's value result, an operator's, resolved or built-in, a copy, a
/// slot's copying, moving, or forwarding use, a moved place, a constructed
/// aggregate, variant, or closure, a `pop` array op's value, a payload
/// taken out of storage or a variant, a constant, a region op's result,
/// and a rebind. A shallow read, a reference, and the result of a `pop` op
/// that is no operator are not owned.
pub fn owned_results_of(ctx: &Context, op: Ptr<Operation>) -> OwnedResults {
    if Operation::is_op::<CallOp>(op, ctx) || Operation::is_op::<CallIndirectOp>(op, ctx) {
        return OwnedResults::Last;
    }
    let returns_reference = Operation::get_op::<CallMethodOp>(op, ctx)
        .map(|call| call.gap(ctx).is_some_and(|gap| gap.refresult))
        .or_else(|| {
            Operation::get_op::<CallParamOp>(op, ctx)
                .map(|call| call.gap(ctx).is_some_and(|gap| gap.refresult))
        });
    if let Some(returns_reference) = returns_reference {
        return if returns_reference {
            OwnedResults::None
        } else {
            OwnedResults::Last
        };
    }
    if Operation::is_op::<ParamConstantOp>(op, ctx) {
        return OwnedResults::Constant;
    }
    if Operation::is_op::<RefLoadOp>(op, ctx) || Operation::is_op::<LoadConsumeOp>(op, ctx) {
        let consumes = Operation::is_op::<LoadConsumeOp>(op, ctx);
        let owned = match &Access::carried(ctx, op)[..] {
            [Access::Use(attr)] => {
                consumes || matches!(attr.mode.export(), mojito_ir::UseMode::Copy)
            }
            [Access::Place(_)] => consumes,
            _ => false,
        };
        return if owned {
            OwnedResults::All
        } else {
            OwnedResults::None
        };
    }
    let owning = Operation::is_op::<ValueCopyOp>(op, ctx)
        || Operation::is_op::<ValueMoveOp>(op, ctx)
        || Operation::is_op::<VariantCopyOp>(op, ctx)
        || Operation::is_op::<VariantCreateOp>(op, ctx)
        || Operation::is_op::<VariantTakeOp>(op, ctx)
        || Operation::is_op::<ClosureMakeOp>(op, ctx)
        || Operation::is_op::<ArrayRepeatOp>(op, ctx)
        || Operation::is_op::<ArrayGetOp>(op, ctx)
        || Operation::is_op::<ArrayReplaceOp>(op, ctx)
        || Operation::is_op::<PointerTakeOp>(op, ctx)
        || Operation::is_op::<RebindOp>(op, ctx)
        || Operation::is_op::<OperatorCallOp>(op, ctx)
        || matches!(
            scalar_form(ctx, op),
            Some(ScalarForm::Binary(_) | ScalarForm::Unary(_))
        )
        || pack(ctx, op)
        || Operation::is_op::<IfOp>(op, ctx)
        || Operation::is_op::<LoopOp>(op, ctx)
        || Operation::is_op::<ComptimeIfOp>(op, ctx)
        || Operation::is_op::<ComptimeForOp>(op, ctx)
        || Operation::is_op::<MatchOp>(op, ctx)
        || Operation::is_op::<TryOp>(op, ctx);
    if owning {
        OwnedResults::All
    } else {
        OwnedResults::None
    }
}

/// The reader of one body's ends.
struct Ends<'a> {
    ctx: &'a Context,
    body: &'a Body<'a>,
    reader: &'a Reader<'a>,
}

impl Ends<'_> {
    /// Whether `value`'s type holds an owned value whose end matters.
    fn owned_typed(&self, value: Value) -> Result<bool> {
        let ty = self.ty(value)?;
        Ok(owned_register(&ty, self.reader.types.declarations()))
    }

    /// The MIR type of `value`.
    fn ty(&self, value: Value) -> Result<Ty> {
        self.reader.types.export(self.ctx, value.get_type(self.ctx))
    }

    /// Whether a call passes `value` by address.
    fn placed(&self, value: Value) -> Result<bool> {
        Ok(self.body.addressed(value)?.is_some())
    }

    /// The results of `op` that are fresh owned values
    /// ([`owned_results_of`]); a callable binder's parameter constant,
    /// which names the function it is bound to, is not one, as upstream
    /// destroys no `kgen.param.constant`.
    fn owned_results(&self, op: Ptr<Operation>) -> Result<Vec<Value>> {
        let ctx = self.ctx;
        let results = || op.deref(ctx).results().collect::<Vec<_>>();
        Ok(match owned_results_of(ctx, op) {
            OwnedResults::All => results(),
            OwnedResults::Last => results().last().copied().into_iter().collect(),
            OwnedResults::None => Vec::new(),
            OwnedResults::Constant => {
                let result = op.deref(ctx).get_result(0);
                if self.owned_typed(result)?
                    && let Some(constant) = Operation::get_op::<ParamConstantOp>(op, ctx)
                    && let Some(k) = constant.constant(ctx)
                    && let Const::Param(value) =
                        export_constant(ctx, self.reader.types.params(), &k)?
                    && value.meta().as_value().is_some_and(|ty| {
                        matches!(ty.kind(), TyKind::Func(_) | TyKind::GenericFunc(_))
                    })
                {
                    Vec::new()
                } else {
                    vec![result]
                }
            }
        })
    }

    /// The positions of the operands `op` takes ownership of
    /// ([`RegisterEnds::consumed`]).
    fn consumed(&self, op: Ptr<Operation>, borrowed_packs: &HashSet<Value>) -> Result<Vec<usize>> {
        let ctx = self.ctx;
        let all = || (0..op.deref(ctx).get_num_operands()).collect::<Vec<_>>();
        if Operation::is_op::<RefStoreOp>(op, ctx)
            || Operation::is_op::<StoreToMemOp>(op, ctx)
            || Operation::is_op::<RebindOp>(op, ctx)
            || Operation::is_op::<ValueMoveOp>(op, ctx)
            || Operation::is_op::<VariantTakeOp>(op, ctx)
            || Operation::is_op::<VariantCreateOp>(op, ctx)
            || Operation::is_op::<DropRegOp>(op, ctx)
        {
            return Ok(vec![0]);
        }
        if pack(ctx, op) && !borrowed_packs.contains(&op.deref(ctx).get_result(0)) {
            return Ok(all());
        }
        if Operation::is_op::<LoopOp>(op, ctx) || Operation::is_op::<ComptimeForOp>(op, ctx) {
            return Ok(all());
        }
        let mut out = Vec::new();
        self.taken(op, true, &mut out)?;
        Ok(out)
    }

    /// Push the positions of the operands a call or a resolved operator
    /// `op` takes ownership of, with the arguments an owning collector
    /// binds when `collectors` holds.
    fn taken(&self, op: Ptr<Operation>, collectors: bool, out: &mut Vec<usize>) -> Result<()> {
        let ctx = self.ctx;
        let declarations = self.reader.types.declarations();
        if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
            let (Some(callee), Some(gap), Some(split)) =
                (call.callee(ctx), call.gap(ctx), call_split(ctx, op))
            else {
                return Ok(());
            };
            let Some(declaration) = declarations.function(&callee.symbol) else {
                return Ok(());
            };
            let mut arguments = (0, split.arguments.as_slice());
            let mut spread = spread_position(&gap.spread);
            if passes_receiver(declaration)
                && let Some((receiver, rest)) = arguments.1.split_first()
            {
                if !self.placed(*receiver)? && owned_convention(declaration.receiver_convention) {
                    out.push(0);
                }
                arguments = (1, rest);
                spread = spread.and_then(|position| position.checked_sub(1));
            }
            return self.arguments(arguments, spread, &declaration.into(), collectors, out);
        }
        if let Some(call) = Operation::get_op::<CallIndirectOp>(op, ctx) {
            let (Some(gap), Some(split)) = (call.gap(ctx), call_split(ctx, op)) else {
                return Ok(());
            };
            let Some(callee) = split.leading else {
                return Ok(());
            };
            let spread = spread_position(&gap.spread);
            let contract = match gap.instantiated_contract {
                crate::kgen::pog::OptionalType::Some(ty) => {
                    Some(self.reader.types.export(ctx, ty)?)
                }
                crate::kgen::pog::OptionalType::Absent => None,
            };
            let callee_ty = self.ty(callee)?;
            if let Some(function) = contract
                .as_ref()
                .or(Some(&callee_ty))
                .and_then(callable_contract)
            {
                let arguments = (1, split.arguments.as_slice());
                return self.arguments(arguments, spread, &function.into(), collectors, out);
            }
            if let Some(name) = name_of(&gap.resolved)
                && let Some(target) = Callee::resolve(
                    declarations,
                    &name,
                    Some(receiver_value_ty(&callee_ty)),
                    None,
                )
            {
                if owned_convention(target.receiver_convention()) {
                    out.push(0);
                }
                return self.arguments(
                    (1, &split.arguments),
                    spread,
                    &target.contract(),
                    collectors,
                    out,
                );
            }
            return Ok(());
        }
        if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
            let (Some(gap), Some(split)) = (call.gap(ctx), call_split(ctx, op)) else {
                return Ok(());
            };
            let Some(receiver) = split.leading else {
                return Ok(());
            };
            if !self.placed(receiver)? && owned_convention(gap.receiver_convention.export()?) {
                out.push(0);
            }
            let receiver_ty = self.ty(receiver)?;
            let bound = gap.refined_bound.export();
            if let Some(name) = name_of(&gap.resolved)
                && let Some(callee) = Callee::resolve(
                    declarations,
                    &name,
                    Some(receiver_value_ty(&receiver_ty)),
                    bound.as_deref().map(|bound| bound.traits.as_slice()),
                )
            {
                let spread = spread_position(&gap.spread);
                return self.arguments(
                    (1, &split.arguments),
                    spread,
                    &callee.contract(),
                    collectors,
                    out,
                );
            }
            return Ok(());
        }
        if let Some(call) = Operation::get_op::<CallParamOp>(op, ctx) {
            let (Some(witness), Some(gap), Some(split)) =
                (call.callee(ctx), call.gap(ctx), call_split(ctx, op))
            else {
                return Ok(());
            };
            if let Some(receiver) = split.leading
                && !self.placed(receiver)?
                && owned_convention(gap.receiver_convention.export()?)
            {
                out.push(0);
            }
            let witness = witness.export(ctx, self.reader.types.params())?;
            if let Some(callee) = Callee::witness(declarations, &witness) {
                let spread = spread_position(&gap.spread);
                return self.arguments(
                    (usize::from(split.leading.is_some()), &split.arguments),
                    spread,
                    &callee.contract(),
                    collectors,
                    out,
                );
            }
            return Ok(());
        }
        if let Some(call) = Operation::get_op::<OperatorCallOp>(op, ctx) {
            let Some(gap) = call.gap(ctx) else {
                return Ok(());
            };
            let [a, _] = operands(ctx, op)[..] else {
                return Ok(());
            };
            let receiver_ty = self.ty(a)?;
            let bound = gap.refined_bound.export();
            if let Some(callee) = Callee::resolve(
                declarations,
                &gap.resolved,
                Some(receiver_value_ty(&receiver_ty)),
                bound.as_deref().map(|bound| bound.traits.as_slice()),
            ) {
                if owned_convention(callee.receiver_convention()) {
                    out.push(0);
                }
                if callee.contract().consumes(0) {
                    out.push(1);
                }
            }
        }
        Ok(())
    }

    /// Push the positions of those of a call's `arguments`, its operands
    /// from the one at `first` on, that `contract` takes ownership of
    /// ([`ParameterContract::takes`]). The one at `spread` is spread.
    fn arguments(
        &self,
        (first, arguments): (usize, &[Value]),
        spread: Option<usize>,
        contract: &ParameterContract<'_>,
        collectors: bool,
        out: &mut Vec<usize>,
    ) -> Result<()> {
        let bindings: Vec<ArgumentBinding> = contract.bind_arguments(arguments.len(), spread);
        for ((at, argument), binding) in (first..).zip(arguments).zip(bindings) {
            if contract.takes(binding, self.placed(*argument)?, collectors) {
                out.push(at);
            }
        }
        Ok(())
    }
}

/// The split operands of the call `op`; `None` for any other op.
fn call_split(ctx: &Context, op: Ptr<Operation>) -> Option<CallOperands> {
    let dynamic = Operation::get_op_dyn(op, ctx);
    op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref())?.call_operands(ctx)
}

/// Whether `op` packs its operands into one aggregate: a struct, a
/// struct concatenation, an array, or a reference pack.
fn pack(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<StructCreateOp>(op, ctx)
        || Operation::is_op::<StructConcatOp>(op, ctx)
        || Operation::is_op::<ArrayCreateOp>(op, ctx)
        || Operation::is_op::<RefPackCreateOp>(op, ctx)
        || Operation::is_op::<RefPackConcatOp>(op, ctx)
}
