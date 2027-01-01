//! Upstream LIT's `try` ops (`LITOps.td`): `lit.try`, `lit.try_yield`,
//! `lit.try_raise`, and `lit.error_return`, after `LowerSemanticCF` has
//! lowered every raise to a labeled `lit.try.raise` or to
//! `lit.error_return`.
//!
//! `lit.try`'s regions are upstream's, in its storage order: 0 `try`, 1
//! `else`, 2 `finally`, then one `except` region per handler. A
//! `kgen.generator`'s `lit.try` holds its `finally` until `lower-semantic-cf`
//! ([`crate::transforms::lower_semantic_cf`]) copies it before each exit of
//! the other parts and leaves one `hlcf.unreachable` block, which is all a
//! `kgen.func`'s holds. The parser always builds an `else`; a `try` without
//! one is built with upstream's stub, which passes its arguments through
//! ([`crate::import`]).

use pliron::builtin::attributes::{IntegerAttr, UnitAttr};
use pliron::builtin::op_interfaces::{
    IsTerminatorInterface, NResultsInterface, SingleBlockRegionInterface,
};
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::{Op, op_impls};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::utils::apint::APInt;
use pliron::value::Value;
use pliron::verify_err;

use crate::hlcf::interfaces::{
    ControlFlowNode, ControlFlowTarget, ControlFlowTerminator, ReturnLikeInterface,
    region_arguments, region_index_holding,
};
use crate::hlcf::ops::{
    UnreachableOp, enclosing_function, is_unreachable_block, label, new_op, set_label,
};
use crate::kgen::ops::{FuncOp, FunctionLikeInterface, Signature, signature_func};
use crate::kgen::param::ParamKey;
use crate::mojito::{
    ATTR_KEY_MOJITO_LOOP_STEP, ATTR_KEY_MOJITO_TRY_ERROR_SLOTS, TryErrorSlotsAttr,
};
use crate::place::TryLabel;

pliron::dict_key!(
    /// The key of a `lit.try_raise`'s handler index, an `i64`.
    ATTR_KEY_HANDLER_INDEX,
    "handlerIndex"
);

/// The region of a `lit.try` its `try` part is.
pub const TRY_REGION: usize = 0;
/// The region of a `lit.try` its `else` part is.
pub const ELSE_REGION: usize = 1;
/// The region of a `lit.try` its `finally` part is.
pub const FINALLY_REGION: usize = 2;
/// The region of a `lit.try` its first `except` handler is.
pub const FIRST_HANDLER_REGION: usize = 3;

/// `label`'s spelling, `LowerSemanticCF`'s `try<N>`.
pub fn try_label_name(label: TryLabel) -> String {
    format!("try<{}>", label.0)
}

/// The label `name` spells, the inverse of [`try_label_name`].
pub fn try_label(name: &str) -> Result<TryLabel> {
    name.strip_prefix("try<")
        .and_then(|rest| rest.strip_suffix('>'))
        .and_then(|number| number.parse().ok())
        .map(TryLabel)
        .map_or_else(
            || input_err_noloc!("`{name}` is not a try label, `try<N>`"),
            Ok,
        )
}

/// `lit.try`: run the `try` region; a `lit.try_raise` naming the op's
/// label enters an `except` region, and a `lit.try_yield` ending the `try`
/// region enters the `else` region. The `else` and `except` regions end in
/// `lit.try_yield`, whose values define the results.
///
/// `mojito_try_error_slots` names, per handler, the register holding the
/// address of the slot its raises fill, as `mojito.body`'s `error_slot`
/// does for the function: upstream's raise path names the
/// `__try_error__` declaration, and the op does not.
#[pliron_op(name = "lit.try", format, interfaces = [SingleBlockRegionInterface])]
pub struct TryOp;

impl TryOp {
    /// A `try` labeled `label` with `results` and `handlers` `except`
    /// regions, its regions empty. [`Self::set_error_slots`] names each
    /// handler's error slot.
    pub fn new(
        ctx: &mut Context,
        label: TryLabel,
        results: Vec<TypeHandle>,
        handlers: usize,
    ) -> Self {
        let op: Self = new_op(ctx, results, Vec::new(), FIRST_HANDLER_REGION + handlers);
        set_label(ctx, op.get_operation(), Some(try_label_name(label)));
        op
    }

    /// Name each handler's error slot, in the handlers' order.
    pub fn set_error_slots(&self, ctx: &Context, error_slots: TryErrorSlotsAttr) {
        self.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_TRY_ERROR_SLOTS.clone(), error_slots);
    }

    /// Make the `try` a `for` loop's step ([`ATTR_KEY_MOJITO_LOOP_STEP`]).
    pub fn mark_loop_step(&self, ctx: &Context) {
        self.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_LOOP_STEP.clone(), UnitAttr::new());
    }

    /// Whether the `try` is a `for` loop's step, whose raise ends the loop.
    pub fn is_loop_step(&self, ctx: &Context) -> bool {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<UnitAttr>(&ATTR_KEY_MOJITO_LOOP_STEP)
            .is_some()
    }

    /// The number of `except` regions.
    pub fn handlers(&self, ctx: &Context) -> usize {
        self.get_operation()
            .deref(ctx)
            .num_regions()
            .saturating_sub(FIRST_HANDLER_REGION)
    }

    /// Whether the `else` region is upstream's stub, one `lit.try_yield`
    /// passing its arguments on, which stands for no `else`.
    pub fn has_stub_else(&self, ctx: &Context) -> bool {
        let region = self.get_operation().deref(ctx).get_region(ELSE_REGION);
        let Some(block) = region.deref(ctx).get_head() else {
            return false;
        };
        let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
        let arguments: Vec<Value> = block.deref(ctx).arguments().collect();
        matches!(ops.as_slice(), [only]
            if Operation::is_op::<TryYieldOp>(*only, ctx)
                && only.deref(ctx).operands().collect::<Vec<_>>() == arguments)
    }

    /// Whether the `finally` region holds a `finally`, upstream's
    /// `hasFinally`: its block is not one opening with `hlcf.unreachable`,
    /// which stands for none.
    pub fn has_finally(&self, ctx: &Context) -> bool {
        let region = self.get_operation().deref(ctx).get_region(FINALLY_REGION);
        region.deref(ctx).get_head().is_some_and(|block| {
            block
                .deref(ctx)
                .get_head()
                .is_none_or(|first| !Operation::is_op::<UnreachableOp>(first, ctx))
        })
    }

    /// Whether the `finally` is absent or one `lit.try_yield`, upstream's
    /// `hasTrivialFinally`: nothing to copy before an exit.
    pub fn has_trivial_finally(&self, ctx: &Context) -> bool {
        if !self.has_finally(ctx) {
            return true;
        }
        let region = self.get_operation().deref(ctx).get_region(FINALLY_REGION);
        region.deref(ctx).get_head().is_some_and(|block| {
            let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
            matches!(ops.as_slice(), [only] if Operation::is_op::<TryYieldOp>(*only, ctx))
        })
    }

    /// Each handler's error slot.
    pub fn error_slots(&self, ctx: &Context) -> Option<TryErrorSlotsAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<TryErrorSlotsAttr>(&ATTR_KEY_MOJITO_TRY_ERROR_SLOTS)
            .cloned()
    }
}

#[op_interface_impl]
impl ControlFlowNode for TryOp {
    fn entry_targets(
        &self,
        ctx: &Context,
        _operands: &[Option<ParamKey>],
    ) -> Vec<ControlFlowTarget> {
        let arguments = region_arguments(ctx, self.get_operation(), TRY_REGION);
        vec![ControlFlowTarget::region(TRY_REGION, arguments)]
    }
}

impl Verify for TryOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if self.handlers(ctx) == 0 {
            return verify_err!(
                self.loc(ctx),
                "`lit.try` requires at least one except region"
            );
        }
        let in_func = enclosing_function(ctx, self.get_operation())
            .is_some_and(|function| Operation::is_op::<FuncOp>(function, ctx));
        if in_func && !is_unreachable_block(ctx, self.get_operation(), FINALLY_REGION) {
            return verify_err!(
                self.loc(ctx),
                "a `kgen.func`'s `lit.try`'s finally region is one `hlcf.unreachable` block"
            );
        }
        let label = label(ctx, self.get_operation());
        if label.as_deref().map(try_label).transpose().is_err() || label.is_none() {
            return verify_err!(self.loc(ctx), "`lit.try` carries a `try<N>` label");
        }
        if self
            .error_slots(ctx)
            .is_none_or(|slots| slots.0.len() != self.handlers(ctx))
        {
            return verify_err!(
                self.loc(ctx),
                "`lit.try` names one error slot per except region"
            );
        }
        Ok(())
    }
}

/// `lit.try_yield`: a part of a `lit.try` completed. From the `try` region
/// it enters the `else` region; from the `else` or an `except` region it
/// leaves the op, its values defining the results.
#[pliron_op(
    name = "lit.try_yield",
    format,
    interfaces = [IsTerminatorInterface, NResultsInterface<0>]
)]
pub struct TryYieldOp;

impl TryYieldOp {
    /// The region of the `lit.try` holding the op directly.
    fn region(self, ctx: &Context) -> Option<usize> {
        let operation = self.get_operation();
        let parent = operation.deref(ctx).get_parent_op(ctx)?;
        Operation::is_op::<TryOp>(parent, ctx)
            .then(|| region_index_holding(ctx, operation, parent))
            .flatten()
    }
}

#[op_interface_impl]
impl ControlFlowTerminator for TryYieldOp {
    fn is_parent_node(&self, ctx: &Context, node: Ptr<Operation>) -> bool {
        Operation::is_op::<TryOp>(node, ctx)
    }

    fn branch_targets(
        &self,
        ctx: &Context,
        _operands: &[Option<ParamKey>],
    ) -> Vec<ControlFlowTarget> {
        let values = self.get_operation().deref(ctx).operands().collect();
        match self.region(ctx) {
            Some(TRY_REGION) => vec![ControlFlowTarget::region(ELSE_REGION, values)],
            Some(FINALLY_REGION) | None => Vec::new(),
            Some(_) => vec![ControlFlowTarget::after(values)],
        }
    }
}

impl Verify for TryYieldOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if self.region(ctx).is_none() {
            return verify_err!(self.loc(ctx), "`lit.try_yield` expects parent op `lit.try`");
        }
        Ok(())
    }
}

/// `lit.try_raise`: enter `except` region `handlerIndex` of the nearest
/// enclosing `lit.try` carrying the label, leaving every region between,
/// its values defining that region's arguments.
#[pliron_op(
    name = "lit.try_raise",
    format,
    interfaces = [IsTerminatorInterface, NResultsInterface<0>]
)]
pub struct TryRaiseOp;

impl TryRaiseOp {
    /// A raise of `values` into handler `handler` of the `try` labeled
    /// `label`.
    pub fn new(ctx: &mut Context, label: TryLabel, handler: u32, values: Vec<Value>) -> Self {
        let op: Self = new_op(ctx, Vec::new(), values, 0);
        set_label(ctx, op.get_operation(), Some(try_label_name(label)));
        op.set_handler(ctx, handler);
        op
    }

    /// Route the raise to handler `handler`, upstream's
    /// `setHandlerIndexAttr`.
    pub fn set_handler(&self, ctx: &mut Context, handler: u32) {
        let index = handler_index(ctx, handler);
        self.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_HANDLER_INDEX.clone(), index);
    }

    /// The handler the raise enters.
    pub fn handler(&self, ctx: &Context) -> Option<u64> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<IntegerAttr>(&ATTR_KEY_HANDLER_INDEX)
            .map(|index| index.value().to_u64())
    }

    /// `getMatchingTry`: the nearest enclosing `lit.try` carrying the
    /// raise's label.
    pub fn matching_try(&self, ctx: &Context) -> Option<TryOp> {
        let wanted = label(ctx, self.get_operation())?;
        let mut parent = self.get_operation().deref(ctx).get_parent_op(ctx);
        while let Some(ancestor) = parent {
            if let Some(found) = Operation::get_op::<TryOp>(ancestor, ctx)
                && label(ctx, ancestor).as_deref() == Some(wanted.as_str())
            {
                return Some(found);
            }
            parent = ancestor.deref(ctx).get_parent_op(ctx);
        }
        None
    }
}

#[op_interface_impl]
impl ControlFlowTerminator for TryRaiseOp {
    fn is_parent_node(&self, ctx: &Context, node: Ptr<Operation>) -> bool {
        Operation::is_op::<TryOp>(node, ctx)
            && label(ctx, node).is_some()
            && label(ctx, node) == label(ctx, self.get_operation())
    }

    fn branch_targets(
        &self,
        ctx: &Context,
        _operands: &[Option<ParamKey>],
    ) -> Vec<ControlFlowTarget> {
        let (Some(found), Some(handler)) = (self.matching_try(ctx), self.handler(ctx)) else {
            return Vec::new();
        };
        let Ok(handler) = usize::try_from(handler) else {
            return Vec::new();
        };
        if handler >= found.handlers(ctx) {
            return Vec::new();
        }
        let values = self.get_operation().deref(ctx).operands().collect();
        vec![ControlFlowTarget::region(
            FIRST_HANDLER_REGION + handler,
            values,
        )]
    }
}

impl Verify for TryRaiseOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(found) = self.matching_try(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`lit.try_raise` does not reference an enclosing try"
            );
        };
        let in_range = self
            .handler(ctx)
            .and_then(|handler| usize::try_from(handler).ok())
            .is_some_and(|handler| handler < found.handlers(ctx));
        if !in_range {
            return verify_err!(
                self.loc(ctx),
                "`lit.try_raise`'s handler index is out of range"
            );
        }
        Ok(())
    }
}

/// `lit.error_return`: leave the function raising the error its error slot
/// holds.
///
/// Upstream's takes the raise flag (`emitRaise` builds `lit.error_return
/// %true`, which `LowerLIT` makes `hlcf.return %true`); Mojito leaves the flag
/// implicit, so this one takes no operand, and sits only in a generator whose
/// signature throws.
#[pliron_op(
    name = "lit.error_return",
    format,
    interfaces = [IsTerminatorInterface, NResultsInterface<0>, ReturnLikeInterface]
)]
pub struct ErrorReturnOp;

#[op_interface_impl]
impl ControlFlowTerminator for ErrorReturnOp {
    fn is_parent_node(&self, ctx: &Context, node: Ptr<Operation>) -> bool {
        op_impls::<dyn FunctionLikeInterface>(Operation::get_op_dyn(node, ctx).as_ref())
    }

    fn branch_targets(
        &self,
        _ctx: &Context,
        _operands: &[Option<ParamKey>],
    ) -> Vec<ControlFlowTarget> {
        vec![ControlFlowTarget::after(Vec::new())]
    }
}

impl Verify for ErrorReturnOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if self.get_operation().deref(ctx).get_num_operands() != 0 {
            return verify_err!(self.loc(ctx), "`lit.error_return` takes no operand");
        }
        let Some(function) = enclosing_function(ctx, self.get_operation()) else {
            return verify_err!(
                self.loc(ctx),
                "`lit.error_return` sits beneath a `kgen.generator` or a `kgen.func`"
            );
        };
        let signature = Signature::of(ctx, function)?;
        if !signature_func(ctx, signature.func_type_generator)?
            .metadata
            .effects
            .throws
        {
            return verify_err!(
                self.loc(ctx),
                "`lit.error_return` sits in a `kgen.generator` or `kgen.func` whose signature throws"
            );
        }
        Ok(())
    }
}

/// `handler` as upstream's `I64Attr`.
fn handler_index(ctx: &Context, handler: u32) -> IntegerAttr {
    IntegerAttr::new(
        IntegerType::get(ctx, 64, Signedness::Signless),
        APInt::from_u64(
            u64::from(handler),
            std::num::NonZero::new(64).expect("64 is no zero"),
        ),
    )
}
