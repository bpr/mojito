//! Upstream HLCF's ops (`HLCFOps.td`), for the region forms Mojito has:
//! `hlcf.if`, `hlcf.loop`, `hlcf.match`, `hlcf.comptime_if`, and
//! `hlcf.comptime_for`, and the terminators that end their regions.
//!
//! Every region op is a [`ControlFlowNode`] with single-block regions
//! (upstream's `SizedRegion<1>`), and every terminator a
//! [`ControlFlowTerminator`]; [`crate::hlcf::interfaces`] checks the edges
//! between them. Pliron's op names are identifiers after the dialect, so an
//! upstream mnemonic's inner `.` is spelled `_` (`hlcf.if.elifcond.yield` is
//! `hlcf.if_elifcond_yield`). Upstream's `hlcf.for`, `hlcf.for.yield`,
//! `hlcf.switch`, and `hlcf.comptime.for.goto.else` have no op here.

use pliron::attribute::AttrObj;
use pliron::builtin::attr_interfaces::TypedAttrInterface;
use pliron::builtin::attributes::{StringAttr, VecAttr};
use pliron::builtin::op_interfaces::{
    IsTerminatorInterface, NResultsInterface, SingleBlockRegionInterface,
};
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::{Op, op_cast, op_impls};
use pliron::operation::Operation;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_ast::ast::Dtype;
use mojito_types::types::Ty;

use super::interfaces::{
    ControlFlowNode, ControlFlowTarget, ControlFlowTerminator, ReturnLikeInterface, op_name,
    parent_node, region_index_holding,
};
use crate::kgen::constant::constant_bool;
use crate::kgen::ops::{
    FuncOp, FunctionLikeInterface, GeneratorOp, body_function_type, returns_reference,
};
use crate::kgen::param::domain::spelled_type;
use crate::kgen::param::{ParamAttr, ParamDeclAttr};
use crate::kgen::types::{NoneType, SimdDtypeSlot, SimdType, SimdWidthSlot};
use crate::mojito::slot::referent;
use crate::place::LoopLabel;
use crate::type_facts::types_compatible;
use crate::types::{PayloadDtype, dyn_cast, import_type, isa};

pliron::dict_key!(
    /// The key of a loop's, a `break`'s, a `continue`'s, a `lit.try`'s, or
    /// a `lit.try_raise`'s label ([`StringAttr`]).
    ATTR_KEY_LABEL,
    "label"
);
pliron::dict_key!(
    /// The key of an `hlcf.comptime_if`'s conditions, a [`VecAttr`] of
    /// [`ParamAttr`]s.
    ATTR_KEY_CONDS,
    "conds"
);
pliron::dict_key!(
    /// The key of an `hlcf.comptime_for`'s initial iterator.
    ATTR_KEY_INITIAL,
    "initial"
);
pliron::dict_key!(
    /// The key of an `hlcf.comptime_for`'s `hasNext` test.
    ATTR_KEY_HAS_NEXT,
    "hasNext"
);
pliron::dict_key!(
    /// The key of an `hlcf.comptime_for`'s `getNextIter` step.
    ATTR_KEY_GET_NEXT_ITER,
    "getNextIter"
);
pliron::dict_key!(
    /// The key of an `hlcf.comptime_for`'s binder and of a `lit.alias_decl`'s
    /// member ([`ParamDeclAttr`]).
    ATTR_KEY_PARAM_DECL,
    "paramDecl"
);

/// The label upstream's `inline-parametric` gives the loop wrapping an
/// inlined body.
pub const INLINED_CF_SCOPE: &str = "inlined_cf_scope";
/// The label upstream's elaborator gives the loop of an unrolled
/// `comptime for`.
pub const PARAM_FOR_OUTER: &str = "param_for_outer";

/// `label`'s spelling: upstream's two reserved labels, or `loop<N>` for a
/// numbered source loop (a gap: upstream leaves source loops unlabeled).
pub fn loop_label_name(label: LoopLabel) -> String {
    match label {
        LoopLabel::INLINED_CF_SCOPE => INLINED_CF_SCOPE.to_string(),
        LoopLabel::PARAM_FOR_OUTER => PARAM_FOR_OUTER.to_string(),
        LoopLabel(number) => format!("loop<{number}>"),
    }
}

/// The label `name` spells, the inverse of [`loop_label_name`].
pub fn loop_label(name: &str) -> Result<LoopLabel> {
    match name {
        INLINED_CF_SCOPE => return Ok(LoopLabel::INLINED_CF_SCOPE),
        PARAM_FOR_OUTER => return Ok(LoopLabel::PARAM_FOR_OUTER),
        _ => {}
    }
    let number = name
        .strip_prefix("loop<")
        .and_then(|rest| rest.strip_suffix('>'))
        .and_then(|number| number.parse::<u32>().ok())
        .map(LoopLabel)
        .filter(|label| {
            *label != LoopLabel::INLINED_CF_SCOPE && *label != LoopLabel::PARAM_FOR_OUTER
        });
    number.map_or_else(|| input_err_noloc!("`{name}` is not a loop's label"), Ok)
}

/// The label `op` carries, if any.
pub fn label(ctx: &Context, op: Ptr<Operation>) -> Option<String> {
    op.deref(ctx)
        .attributes
        .get::<StringAttr>(&ATTR_KEY_LABEL)
        .map(|label| label.as_str().to_string())
}

/// Give `op` the label `label`, or none.
pub fn set_label(ctx: &Context, op: Ptr<Operation>, label: Option<String>) {
    if let Some(label) = label {
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_LABEL.clone(), StringAttr::new(label));
    }
}

/// Whether `ty` is upstream's `BoolScalar`, `!kgen.scalar<bool>`.
pub fn is_bool_scalar(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<SimdType>(ctx, ty).is_some_and(|simd| {
        simd.width == SimdWidthSlot::Known(1)
            && simd.dtype == SimdDtypeSlot::Known(PayloadDtype(Dtype::Bool))
    })
}

/// Whether `ty` types a condition: upstream's `!kgen.scalar<bool>`, or, as a
/// gap, the `Bool` struct or the `i1` an inlined `-> Bool` body returns, which
/// Mojito's conditions are.
pub fn is_condition(ctx: &Context, ty: TypeHandle) -> bool {
    is_bool_scalar(ctx, ty)
        || import_type(ctx, &Ty::bool()).is_ok_and(|bool| bool == ty)
        || IntegerType::get(ctx, 1, Signedness::Signless).to_handle() == ty
}

/// A new op of `T` with `results`, `operands`, and `regions` empty
/// regions.
pub fn new_op<T: Op>(
    ctx: &mut Context,
    results: Vec<TypeHandle>,
    operands: Vec<Value>,
    regions: usize,
) -> T {
    T::from_operation(Operation::new(
        ctx,
        T::get_concrete_op_info(),
        results,
        operands,
        vec![],
        regions,
    ))
}

/// `hlcf.if`: run region 0 (`then`) when the condition holds, else try
/// each elif's condition region (2, 4, …, ended by
/// `hlcf.if_elifcond_yield`) and its `then` (3, 5, …), else region 1
/// (`else`). Arms end in `hlcf.yield`, whose values define the results.
#[pliron_op(name = "hlcf.if", format, interfaces = [SingleBlockRegionInterface])]
pub struct IfOp;

impl IfOp {
    /// An `if` on `cond` with `results` and `elifs` elif arms, its regions
    /// empty.
    pub fn new(ctx: &mut Context, cond: Value, results: Vec<TypeHandle>, elifs: usize) -> Self {
        new_op(ctx, results, vec![cond], 2 + 2 * elifs)
    }

    /// The number of elif arms.
    pub fn elifs(&self, ctx: &Context) -> usize {
        self.get_operation()
            .deref(ctx)
            .num_regions()
            .saturating_sub(2)
            / 2
    }
}

#[op_interface_impl]
impl ControlFlowNode for IfOp {
    fn entry_targets(
        &self,
        ctx: &Context,
        operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget> {
        let next_on_false = if self.elifs(ctx) == 0 { 1 } else { 2 };
        selected_targets(
            ctx,
            operands,
            [
                ControlFlowTarget::region(0, Vec::new()),
                ControlFlowTarget::region(next_on_false, Vec::new()),
            ],
        )
    }
}

impl Verify for IfOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation().deref(ctx);
        let operands: Vec<Value> = op.operands().collect();
        let [cond] = operands.as_slice() else {
            return verify_err!(self.loc(ctx), "`hlcf.if` takes one condition");
        };
        verify_condition(ctx, self.get_operation(), *cond)?;
        let regions = op.num_regions();
        if regions < 2 || !(regions - 2).is_multiple_of(2) {
            return verify_err!(
                self.loc(ctx),
                "`hlcf.if`'s elif conditions do not match the number of elif regions"
            );
        }
        Ok(())
    }
}

/// `hlcf.loop`: run region 0 (`body`) until an `hlcf.break` leaves it; an
/// `hlcf.continue` starts the next iteration. The operands enter the
/// body's arguments, and each `continue` defines them for the next.
#[pliron_op(
    name = "hlcf.loop",
    format,
    interfaces = [SingleBlockRegionInterface],
    verifier = "succ"
)]
pub struct LoopOp;

impl LoopOp {
    /// A loop over `operands` with `results`, labeled `label`, its body
    /// empty.
    pub fn new(
        ctx: &mut Context,
        operands: Vec<Value>,
        results: Vec<TypeHandle>,
        label: Option<String>,
    ) -> Self {
        let op: Self = new_op(ctx, results, operands, 1);
        set_label(ctx, op.get_operation(), label);
        op
    }
}

#[op_interface_impl]
impl ControlFlowNode for LoopOp {
    fn entry_targets(
        &self,
        ctx: &Context,
        _operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget> {
        let operands = self.get_operation().deref(ctx).operands().collect();
        vec![ControlFlowTarget::region(0, operands)]
    }
}

/// `hlcf.match`: run the case regions (1, 2, …) in order until one
/// completes; region 0 (`else`) runs when none did. A case ends in
/// `hlcf.match_next` or `hlcf.match_complete`, the else region in
/// `hlcf.yield`.
#[pliron_op(name = "hlcf.match", format, interfaces = [SingleBlockRegionInterface])]
pub struct MatchOp;

impl MatchOp {
    /// A match with `results` and `cases` case regions, its regions empty.
    pub fn new(ctx: &mut Context, results: Vec<TypeHandle>, cases: usize) -> Self {
        new_op(ctx, results, Vec::new(), 1 + cases)
    }

    /// The number of case regions.
    pub fn cases(&self, ctx: &Context) -> usize {
        self.get_operation()
            .deref(ctx)
            .num_regions()
            .saturating_sub(1)
    }
}

#[op_interface_impl]
impl ControlFlowNode for MatchOp {
    fn entry_targets(
        &self,
        _ctx: &Context,
        _operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget> {
        vec![ControlFlowTarget::region(1, Vec::new())]
    }
}

impl Verify for MatchOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if self.cases(ctx) == 0 {
            return verify_err!(
                self.loc(ctx),
                "`hlcf.match` requires at least one case region"
            );
        }
        Ok(())
    }
}

/// `hlcf.comptime_if`: elaborate the arm of the first condition that
/// holds, else the last region. Each condition is a compile-time
/// `!kgen.scalar<bool>` attribute; arms end in `hlcf.comptime_yield`.
#[pliron_op(name = "hlcf.comptime_if", format, interfaces = [SingleBlockRegionInterface])]
pub struct ComptimeIfOp;

impl ComptimeIfOp {
    /// A compile-time `if` on `conds` with `results`, one empty arm per
    /// condition and an empty else.
    pub fn new(ctx: &mut Context, results: Vec<TypeHandle>, conds: Vec<ParamAttr>) -> Self {
        let count = conds.len();
        let op: Self = new_op(ctx, results, Vec::new(), count + 1);
        let conds: Vec<AttrObj> = conds.into_iter().map(Into::into).collect();
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_CONDS.clone(), VecAttr::new(conds));
        op
    }

    /// The conditions, `None` when one is not a `kgen.param_expr`.
    pub fn conds(&self, ctx: &Context) -> Option<Vec<ParamAttr>> {
        let op = self.get_operation().deref(ctx);
        let conds = op.attributes.get::<VecAttr>(&ATTR_KEY_CONDS)?;
        conds
            .0
            .iter()
            .map(|cond| cond.downcast_ref::<ParamAttr>().cloned())
            .collect()
    }
}

#[op_interface_impl]
impl ControlFlowNode for ComptimeIfOp {
    /// The first arm whose condition is a constant `true`; every arm from
    /// the first symbolic condition on; or the else region when every
    /// condition is a constant `false`.
    fn entry_targets(
        &self,
        ctx: &Context,
        _operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget> {
        let regions = self.get_operation().deref(ctx).num_regions();
        for (index, cond) in self.conds(ctx).unwrap_or_default().iter().enumerate() {
            match constant_bool(ctx, cond) {
                Some(true) => return vec![ControlFlowTarget::region(index, Vec::new())],
                Some(false) => {}
                None => {
                    return (index..regions)
                        .map(|arm| ControlFlowTarget::region(arm, Vec::new()))
                        .collect();
                }
            }
        }
        vec![ControlFlowTarget::region(
            regions.saturating_sub(1),
            Vec::new(),
        )]
    }
}

impl Verify for ComptimeIfOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(conds) = self.conds(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`hlcf.comptime_if`'s conditions are `kgen.param_expr` attributes"
            );
        };
        if conds.is_empty() {
            return verify_err!(
                self.loc(ctx),
                "`hlcf.comptime_if` requires at least one condition"
            );
        }
        let regions = self.get_operation().deref(ctx).num_regions();
        if regions != conds.len() + 1 {
            return verify_err!(
                self.loc(ctx),
                "`hlcf.comptime_if` expected {} regions (one then per condition plus else), but got {regions}",
                conds.len() + 1
            );
        }
        if let Some(cond) = conds
            .iter()
            .find(|cond| !is_condition(ctx, cond.get_type(ctx)))
        {
            return verify_err!(
                self.loc(ctx),
                "`hlcf.comptime_if` conditions must be !kgen.scalar<bool> typed attributes, not {}",
                cond.get_type(ctx).disp(ctx)
            );
        }
        Ok(())
    }
}

/// `hlcf.comptime_for`: elaborate region 0 (`body`) once per iterator the
/// compile-time sequence steps through, binding it to `paramDecl`. The
/// body opens with an `hlcf.comptime_if` on `hasNext` and ends in
/// `hlcf.unreachable`; region 1 (`else`) is one `hlcf.unreachable`, as
/// after upstream's `LowerSemanticCF`. The loop-carried operands enter the
/// body's arguments; `hlcf.comptime_for_break` defines the results.
///
/// `initial`, `hasNext`, and `getNextIter` are `kgen.param_expr`
/// attributes, where upstream's two functions are `!kgen.generator`
/// symbols; the loop variable's value over the binder is the
/// `mojito_next_value` gap ([`crate::mojito::ATTR_KEY_MOJITO_NEXT_VALUE`]).
#[pliron_op(name = "hlcf.comptime_for", format, interfaces = [SingleBlockRegionInterface])]
pub struct ComptimeForOp;

/// What an `hlcf.comptime_for` steps through: its iterator's start, test,
/// and step, the binder, and the loop variable's value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComptimeForSequence {
    pub initial: ParamAttr,
    pub has_next: ParamAttr,
    pub get_next_iter: ParamAttr,
    pub param_decl: ParamDeclAttr,
    pub next_value: ParamAttr,
}

impl ComptimeForOp {
    /// A compile-time loop over `operands` with `results` stepping through
    /// `sequence`, its two regions empty.
    pub fn new(
        ctx: &mut Context,
        operands: Vec<Value>,
        results: Vec<TypeHandle>,
        sequence: ComptimeForSequence,
    ) -> Self {
        let op: Self = new_op(ctx, results, operands, 2);
        let attributes = &mut op.get_operation().deref_mut(ctx).attributes;
        attributes.set(ATTR_KEY_INITIAL.clone(), sequence.initial);
        attributes.set(ATTR_KEY_HAS_NEXT.clone(), sequence.has_next);
        attributes.set(ATTR_KEY_GET_NEXT_ITER.clone(), sequence.get_next_iter);
        attributes.set(ATTR_KEY_PARAM_DECL.clone(), sequence.param_decl);
        attributes.set(
            crate::mojito::ATTR_KEY_MOJITO_NEXT_VALUE.clone(),
            sequence.next_value,
        );
        op
    }

    /// The sequence the loop steps through, refused by name when a slot is
    /// missing.
    pub fn sequence(&self, ctx: &Context) -> Result<ComptimeForSequence> {
        let op = self.get_operation().deref(ctx);
        let param = |key: &pliron::identifier::Identifier| {
            op.attributes.get::<ParamAttr>(key).cloned().map_or_else(
                || verify_err!(op.loc(), "`hlcf.comptime_for` carries its `{}`", key),
                Ok,
            )
        };
        let Some(param_decl) = op.attributes.get::<ParamDeclAttr>(&ATTR_KEY_PARAM_DECL) else {
            return verify_err!(op.loc(), "`hlcf.comptime_for` carries its `paramDecl`");
        };
        Ok(ComptimeForSequence {
            initial: param(&ATTR_KEY_INITIAL)?,
            has_next: param(&ATTR_KEY_HAS_NEXT)?,
            get_next_iter: param(&ATTR_KEY_GET_NEXT_ITER)?,
            param_decl: param_decl.clone(),
            next_value: param(&crate::mojito::ATTR_KEY_MOJITO_NEXT_VALUE)?,
        })
    }

    /// Type the binder as the sequence's initial value is typed, once a
    /// replacement has retyped the sequence.
    ///
    /// # Errors
    ///
    /// A missing slot, as [`Self::sequence`] refuses it.
    pub fn retype_binder(&self, ctx: &Context) -> Result<()> {
        let ComptimeForSequence {
            initial,
            param_decl,
            ..
        } = self.sequence(ctx)?;
        let ty = initial.get_type(ctx);
        if param_decl.ty != ty {
            self.get_operation().deref_mut(ctx).attributes.set(
                ATTR_KEY_PARAM_DECL.clone(),
                ParamDeclAttr { ty, ..param_decl },
            );
        }
        Ok(())
    }
}

#[op_interface_impl]
impl ControlFlowNode for ComptimeForOp {
    fn entry_targets(
        &self,
        ctx: &Context,
        _operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget> {
        let operands = self.get_operation().deref(ctx).operands().collect();
        vec![ControlFlowTarget::region(0, operands)]
    }
}

impl Verify for ComptimeForOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let operation = self.get_operation();
        let op = operation.deref(ctx);
        if op.num_regions() != 2 {
            return verify_err!(
                self.loc(ctx),
                "`hlcf.comptime_for` has a body and an else region"
            );
        }
        if op.get_num_operands() != op.get_num_results() {
            return verify_err!(
                self.loc(ctx),
                "`hlcf.comptime_for` has {} operands but {} results; it should be the same",
                op.get_num_operands(),
                op.get_num_results()
            );
        }
        for (index, (operand, result)) in op.operands().zip(op.results()).enumerate() {
            let (found, expected) = (operand.get_type(ctx), result.get_type(ctx));
            if found != expected {
                return verify_err!(
                    self.loc(ctx),
                    "`hlcf.comptime_for` operand #{index} has type {} but corresponding result has type {}",
                    found.disp(ctx),
                    expected.disp(ctx)
                );
            }
        }
        let sequence = self.sequence(ctx)?;
        if sequence.param_decl.ty != sequence.initial.get_type(ctx) {
            return verify_err!(
                self.loc(ctx),
                "`hlcf.comptime_for`'s `paramDecl` is typed as its `initial`"
            );
        }
        let body = self.get_body(ctx, 0);
        let opens_with_test = body.deref(ctx).get_head().is_some_and(|first| {
            Operation::get_op::<ComptimeIfOp>(first, ctx)
                .and_then(|test| test.conds(ctx))
                .is_some_and(|conds| conds == [sequence.has_next.clone()])
        });
        let ends_unreachable = body
            .deref(ctx)
            .get_tail()
            .is_some_and(|last| Operation::is_op::<UnreachableOp>(last, ctx));
        if !opens_with_test || !ends_unreachable {
            return verify_err!(
                self.loc(ctx),
                "`hlcf.comptime_for`'s body does not open with its `hasNext` test and end in `hlcf.unreachable`"
            );
        }
        if !is_unreachable_block(ctx, operation, 1) {
            return verify_err!(
                self.loc(ctx),
                "`hlcf.comptime_for`'s else region is not one `hlcf.unreachable` block"
            );
        }
        Ok(())
    }
}

/// `hlcf.yield`: end an `hlcf.if` arm or an `hlcf.match`'s else region,
/// its values defining the op's results.
#[pliron_op(
    name = "hlcf.yield",
    format,
    interfaces = [IsTerminatorInterface, NResultsInterface<0>],
    verifier = "succ"
)]
pub struct YieldOp;

#[op_interface_impl]
impl ControlFlowTerminator for YieldOp {
    /// An `hlcf.if`, or an `hlcf.match` whose case regions do not hold the
    /// yield: a case ends in `match_next` or `match_complete`.
    fn is_parent_node(&self, ctx: &Context, node: Ptr<Operation>) -> bool {
        Operation::is_op::<IfOp>(node, ctx)
            || (Operation::is_op::<MatchOp>(node, ctx)
                && region_index_holding(ctx, self.get_operation(), node) == Some(0))
    }

    fn branch_targets(
        &self,
        ctx: &Context,
        _operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget> {
        vec![ControlFlowTarget::after(operands(
            ctx,
            self.get_operation(),
        ))]
    }
}

/// `hlcf.if_elifcond_yield`: end an elif's condition region with the
/// condition (operand 0) and the values entering the arm it selects and
/// the next condition region, or the else region after the last.
#[pliron_op(
    name = "hlcf.if_elifcond_yield",
    format,
    interfaces = [IsTerminatorInterface, NResultsInterface<0>]
)]
pub struct IfElifCondYieldOp;

impl IfElifCondYieldOp {
    /// The index of the condition region holding the op, when an `hlcf.if`
    /// holds it directly.
    fn condition_region(self, ctx: &Context) -> Option<(Ptr<Operation>, usize)> {
        let operation = self.get_operation();
        let parent = operation.deref(ctx).get_parent_op(ctx)?;
        if !Operation::is_op::<IfOp>(parent, ctx) {
            return None;
        }
        let index = region_index_holding(ctx, operation, parent)?;
        (index >= 2 && index.is_multiple_of(2)).then_some((parent, index))
    }
}

#[op_interface_impl]
impl ControlFlowTerminator for IfElifCondYieldOp {
    fn is_parent_node(&self, ctx: &Context, node: Ptr<Operation>) -> bool {
        Operation::is_op::<IfOp>(node, ctx)
    }

    fn branch_targets(
        &self,
        ctx: &Context,
        constants: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget> {
        let Some((parent, index)) = self.condition_region(ctx) else {
            return Vec::new();
        };
        let carried: Vec<Value> = operands(ctx, self.get_operation())
            .into_iter()
            .skip(1)
            .collect();
        let regions = parent.deref(ctx).num_regions();
        let next = if index + 2 >= regions { 1 } else { index + 2 };
        selected_targets(
            ctx,
            constants,
            [
                ControlFlowTarget::region(index + 1, carried.clone()),
                ControlFlowTarget::region(next, carried),
            ],
        )
    }
}

impl Verify for IfElifCondYieldOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let operation = self.get_operation();
        if self.condition_region(ctx).is_none() {
            return verify_err!(
                self.loc(ctx),
                "`hlcf.if_elifcond_yield` ends an elif condition region of an `hlcf.if`"
            );
        }
        let Some(cond) = operation.deref(ctx).operands().next() else {
            return verify_err!(
                self.loc(ctx),
                "`hlcf.if_elifcond_yield` takes its condition first"
            );
        };
        verify_condition(ctx, operation, cond)
    }
}

/// `hlcf.break`: leave the nearest enclosing `hlcf.loop`, or the nearest
/// carrying the label, its values defining that loop's results.
#[pliron_op(
    name = "hlcf.break",
    format,
    interfaces = [IsTerminatorInterface, NResultsInterface<0>],
    verifier = "succ"
)]
pub struct BreakOp;

#[op_interface_impl]
impl ControlFlowTerminator for BreakOp {
    fn is_parent_node(&self, ctx: &Context, node: Ptr<Operation>) -> bool {
        is_matching_loop(ctx, node, label(ctx, self.get_operation()).as_deref())
    }

    fn branch_targets(
        &self,
        ctx: &Context,
        _operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget> {
        vec![ControlFlowTarget::after(operands(
            ctx,
            self.get_operation(),
        ))]
    }
}

/// `hlcf.continue`: start the next iteration of the loop `hlcf.break`
/// would leave, its values defining the body's arguments.
#[pliron_op(
    name = "hlcf.continue",
    format,
    interfaces = [IsTerminatorInterface, NResultsInterface<0>],
    verifier = "succ"
)]
pub struct ContinueOp;

#[op_interface_impl]
impl ControlFlowTerminator for ContinueOp {
    fn is_parent_node(&self, ctx: &Context, node: Ptr<Operation>) -> bool {
        is_matching_loop(ctx, node, label(ctx, self.get_operation()).as_deref())
    }

    fn branch_targets(
        &self,
        ctx: &Context,
        _operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget> {
        vec![ControlFlowTarget::region(
            0,
            operands(ctx, self.get_operation()),
        )]
    }
}

/// `hlcf.match_next`: the nearest enclosing `hlcf.match` case did not
/// match; enter the next case region, or the else region after the last.
#[pliron_op(
    name = "hlcf.match_next",
    format,
    interfaces = [IsTerminatorInterface, NResultsInterface<0>],
    verifier = "succ"
)]
pub struct MatchNextOp;

#[op_interface_impl]
impl ControlFlowTerminator for MatchNextOp {
    fn is_parent_node(&self, ctx: &Context, node: Ptr<Operation>) -> bool {
        is_case_of(ctx, self.get_operation(), node)
    }

    fn branch_targets(
        &self,
        ctx: &Context,
        _operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget> {
        let operation = self.get_operation();
        let Some(node) = parent_node(ctx, operation) else {
            return Vec::new();
        };
        let Some(region) = region_index_holding(ctx, operation, node) else {
            return Vec::new();
        };
        let cases = node.deref(ctx).num_regions() - 1;
        let next = if region < cases { region + 1 } else { 0 };
        vec![ControlFlowTarget::region(next, operands(ctx, operation))]
    }
}

/// `hlcf.match_complete`: the nearest enclosing `hlcf.match` case ran;
/// leave the match, the values defining its results.
#[pliron_op(
    name = "hlcf.match_complete",
    format,
    interfaces = [IsTerminatorInterface, NResultsInterface<0>],
    verifier = "succ"
)]
pub struct MatchCompleteOp;

#[op_interface_impl]
impl ControlFlowTerminator for MatchCompleteOp {
    fn is_parent_node(&self, ctx: &Context, node: Ptr<Operation>) -> bool {
        is_case_of(ctx, self.get_operation(), node)
    }

    fn branch_targets(
        &self,
        ctx: &Context,
        _operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget> {
        vec![ControlFlowTarget::after(operands(
            ctx,
            self.get_operation(),
        ))]
    }
}

/// `hlcf.comptime_yield`: end an `hlcf.comptime_if` arm, its values
/// defining the op's results.
#[pliron_op(
    name = "hlcf.comptime_yield",
    format,
    interfaces = [IsTerminatorInterface, NResultsInterface<0>],
    verifier = "succ"
)]
pub struct ComptimeYieldOp;

#[op_interface_impl]
impl ControlFlowTerminator for ComptimeYieldOp {
    fn is_parent_node(&self, ctx: &Context, node: Ptr<Operation>) -> bool {
        Operation::is_op::<ComptimeIfOp>(node, ctx) || Operation::is_op::<ComptimeForOp>(node, ctx)
    }

    fn branch_targets(
        &self,
        ctx: &Context,
        _operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget> {
        vec![ControlFlowTarget::after(operands(
            ctx,
            self.get_operation(),
        ))]
    }
}

/// `hlcf.comptime_for_break`: leave the nearest enclosing
/// `hlcf.comptime_for`, its values defining the op's results.
#[pliron_op(
    name = "hlcf.comptime_for_break",
    format,
    interfaces = [IsTerminatorInterface, NResultsInterface<0>],
    verifier = "succ"
)]
pub struct ComptimeForBreakOp;

#[op_interface_impl]
impl ControlFlowTerminator for ComptimeForBreakOp {
    fn is_parent_node(&self, ctx: &Context, node: Ptr<Operation>) -> bool {
        Operation::is_op::<ComptimeForOp>(node, ctx)
    }

    fn branch_targets(
        &self,
        ctx: &Context,
        _operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget> {
        vec![ControlFlowTarget::after(operands(
            ctx,
            self.get_operation(),
        ))]
    }
}

/// `hlcf.comptime_for_continue`: end this iteration of the nearest
/// enclosing `hlcf.comptime_for`, its values defining the body's
/// arguments for the next.
#[pliron_op(
    name = "hlcf.comptime_for_continue",
    format,
    interfaces = [IsTerminatorInterface, NResultsInterface<0>],
    verifier = "succ"
)]
pub struct ComptimeForContinueOp;

#[op_interface_impl]
impl ControlFlowTerminator for ComptimeForContinueOp {
    fn is_parent_node(&self, ctx: &Context, node: Ptr<Operation>) -> bool {
        Operation::is_op::<ComptimeForOp>(node, ctx)
    }

    fn branch_targets(
        &self,
        ctx: &Context,
        _operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget> {
        vec![ControlFlowTarget::region(
            0,
            operands(ctx, self.get_operation()),
        )]
    }
}

/// `hlcf.return`: the values a function op returns.
///
/// It takes one operand per result of the enclosing function op, of that
/// result's type, as upstream's `checkOperandTypes` holds it to
/// (`ReturnOp::verify`). The two are compared by [`types_compatible`],
/// where upstream's are equal. A function op here has at most one result, and a
/// return from one whose result is `!kgen.none` may name no value. A
/// function returning a reference declares the type referred to.
#[pliron_op(
    name = "hlcf.return",
    format = "operands(CharSpace(`,`))",
    interfaces = [IsTerminatorInterface, NResultsInterface<0>, ReturnLikeInterface],
)]
pub struct ReturnOp;

impl ReturnOp {
    /// A return of `value`, or of nothing.
    pub fn new(ctx: &mut Context, value: Option<Value>) -> Self {
        new_op(ctx, Vec::new(), value.into_iter().collect(), 0)
    }

    /// The value returned, if any.
    pub fn value(&self, ctx: &Context) -> Option<Value> {
        self.get_operation().deref(ctx).operands().next()
    }
}

#[op_interface_impl]
impl ControlFlowTerminator for ReturnOp {
    fn is_parent_node(&self, ctx: &Context, node: Ptr<Operation>) -> bool {
        op_impls::<dyn FunctionLikeInterface>(Operation::get_op_dyn(node, ctx).as_ref())
    }

    fn branch_targets(
        &self,
        ctx: &Context,
        _operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget> {
        vec![ControlFlowTarget::after(operands(
            ctx,
            self.get_operation(),
        ))]
    }
}

impl Verify for ReturnOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if self.get_operation().deref(ctx).get_num_operands() > 1 {
            return verify_err!(self.loc(ctx), "`hlcf.return` returns at most one value");
        }
        let Some(function) = enclosing_function(ctx, self.get_operation()) else {
            return verify_err!(
                self.loc(ctx),
                "`hlcf.return` sits beneath a `kgen.generator` or a `kgen.func`"
            );
        };
        // A function op without a body type is its own verifier's to report.
        if body_function_type(ctx, function).is_none() {
            return Ok(());
        }
        let returned = operands(ctx, self.get_operation());
        let by_reference = returns_reference(ctx, function);
        let function = Operation::get_op_dyn(function, ctx);
        let results = op_cast::<dyn FunctionLikeInterface>(function.as_ref())
            .map_or_else(Vec::new, |function| function.result_types(ctx));
        if returned.is_empty()
            && let Some(result) = results
                .iter()
                .find(|result| !isa::<NoneType>(ctx, **result))
        {
            return verify_err!(
                self.loc(ctx),
                "`hlcf.return` returns no value, but its function returns {}",
                result.disp(ctx)
            );
        }
        if returned.len() > results.len() {
            return verify_err!(
                self.loc(ctx),
                "`hlcf.return` returns a value, but its function returns none"
            );
        }
        for (value, result) in returned.iter().zip(results) {
            let found = value.get_type(ctx);
            // The reference returned is over the place it is of, where the
            // declared result names an argument's origin or a binder.
            let result = referent(ctx, result)
                .filter(|_| by_reference)
                .unwrap_or(result);
            let returned = if by_reference {
                referent(ctx, found)
            } else {
                Some(found)
            };
            if !returned.is_some_and(|returned| types_compatible(ctx, returned, result)) {
                return verify_err!(
                    self.loc(ctx),
                    "`hlcf.return` returns a {}, but its function returns {}{}",
                    spelled_type(ctx, found),
                    if by_reference { "a reference to " } else { "" },
                    spelled_type(ctx, result)
                );
            }
        }
        Ok(())
    }
}

/// `hlcf.unreachable`: control never reaches here. It may end any region, a
/// generator's included. Upstream's `isAfterUnreachableCall` and
/// `fallthroughError` keep their defaults.
#[pliron_op(
    name = "hlcf.unreachable",
    format,
    interfaces = [IsTerminatorInterface, NResultsInterface<0>],
    verifier = "succ"
)]
pub struct UnreachableOp;

#[op_interface_impl]
impl ControlFlowTerminator for UnreachableOp {
    fn is_parent_node(&self, _ctx: &Context, _node: Ptr<Operation>) -> bool {
        true
    }

    fn branch_targets(
        &self,
        _ctx: &Context,
        _operands: &[Option<ParamAttr>],
    ) -> Vec<ControlFlowTarget> {
        Vec::new()
    }
}

/// The nearest `kgen.generator` or `kgen.func` holding `op`.
pub fn enclosing_function(ctx: &Context, op: Ptr<Operation>) -> Option<Ptr<Operation>> {
    let mut parent = op.deref(ctx).get_parent_op(ctx);
    while let Some(ancestor) = parent {
        if Operation::is_op::<GeneratorOp>(ancestor, ctx)
            || Operation::is_op::<FuncOp>(ancestor, ctx)
        {
            return Some(ancestor);
        }
        parent = ancestor.deref(ctx).get_parent_op(ctx);
    }
    None
}

/// Whether region `index` of `op` is one block holding only
/// `hlcf.unreachable`.
pub fn is_unreachable_block(ctx: &Context, op: Ptr<Operation>, index: usize) -> bool {
    let operation = op.deref(ctx);
    if index >= operation.num_regions() {
        return false;
    }
    let blocks: Vec<_> = operation.get_region(index).deref(ctx).iter(ctx).collect();
    let [block] = blocks.as_slice() else {
        return false;
    };
    let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
    matches!(ops.as_slice(), [only] if Operation::is_op::<UnreachableOp>(*only, ctx))
        && block.deref(ctx).arguments().next().is_none()
}

fn operands(ctx: &Context, op: Ptr<Operation>) -> Vec<Value> {
    op.deref(ctx).operands().collect()
}

/// Those of the targets a condition, operand 0, branches to when it holds
/// and when it does not: one of them where `constants` holds its constant.
fn selected_targets(
    ctx: &Context,
    constants: &[Option<ParamAttr>],
    [holds, fails]: [ControlFlowTarget; 2],
) -> Vec<ControlFlowTarget> {
    let condition = constants.first().and_then(Option::as_ref);
    match condition.and_then(|condition| condition.value(ctx)?.as_bool()) {
        Some(true) => vec![holds],
        Some(false) => vec![fails],
        None => vec![holds, fails],
    }
}

/// `isMatchingLoop`: `node` is an `hlcf.loop`, carrying `label` when the
/// terminator names one.
fn is_matching_loop(ctx: &Context, node: Ptr<Operation>, label: Option<&str>) -> bool {
    Operation::is_op::<LoopOp>(node, ctx)
        && label.is_none_or(|label| self::label(ctx, node).as_deref() == Some(label))
}

/// Whether `node` is an `hlcf.match` one of whose case regions holds
/// `terminator` (`containsInCaseRegion`).
fn is_case_of(ctx: &Context, terminator: Ptr<Operation>, node: Ptr<Operation>) -> bool {
    Operation::is_op::<MatchOp>(node, ctx)
        && region_index_holding(ctx, terminator, node).is_some_and(|index| index >= 1)
}

/// The condition `cond` of `op` is typed as [`is_condition`] allows.
fn verify_condition(ctx: &Context, op: Ptr<Operation>, cond: Value) -> Result<()> {
    let ty = cond.get_type(ctx);
    if is_condition(ctx, ty) {
        return Ok(());
    }
    verify_err!(
        op.deref(ctx).loc(),
        "`{}` condition has type {}, not `!kgen.scalar<bool>`",
        op_name(ctx, op),
        ty.disp(ctx)
    )
}
