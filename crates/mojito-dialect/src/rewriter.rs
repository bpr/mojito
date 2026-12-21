//! What a canonicalization pattern edits a function with, upstream's
//! `PatternRewriter`, and the questions every pattern asks of an op.
//!
//! A rewrite applies at once, as upstream's does. A value or op it makes is
//! in the form of the function it is made in: in a module the round trip
//! reads ([`crate::import::import_concrete_program`]), each value is named
//! after its register and each op's location fuses its own with one per
//! result; in one placed for the lowering
//! ([`crate::lowering_detail::place_for_lowering`]), no value is named but
//! the error slots ([`error_slots`]) and an op has one location. The
//! elaborator's generators are placed as they are imported but keep their
//! names ([`crate::lowering_detail::Placement`]): a value made there is
//! named, and an op made at a placed op takes its one location.

use pliron::basic_block::BasicBlock;
use pliron::common_traits::Named;
use pliron::context::{Context, Ptr};
use pliron::linked_list::{ContainsLinkedList, LinkedList};
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::utils::table::HSet;
use pliron::value::{DefiningEntity, Value};

use mojito_ast::ast::Dtype;
use mojito_ir::Const;
use mojito_types::ct::{CtLane, CtValue};

use crate::export::value_register;
use crate::fold::{FoldAdaptor, defined_by, materialize_constant};
use crate::hlcf::ops::{ComptimeYieldOp, IfOp, MatchOp, YieldOp, new_op};
use crate::import::register_name;
use crate::kgen::aggregate::StructCreateOp;
use crate::lit::ops::{ELSE_REGION, FIRST_HANDLER_REGION, TryOp};
use crate::location::{
    is_placed, value_location, with_unknown_span, with_unknown_span_at, without_arguments,
    without_origin, without_results,
};
use crate::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_TRY_ERROR_SLOTS, BodyAttr, PayloadErrorSlot,
    TryErrorSlotsAttr,
};

/// A pattern over one op, under its `--timings` counter: it rewrites the op
/// and returns whether it did.
pub type Pattern = (
    &'static str,
    fn(&mut PatternRewriter<'_>, &mut Context, Ptr<Operation>) -> bool,
);

/// The edits of one function's patterns.
pub struct PatternRewriter<'a> {
    pub adaptor: FoldAdaptor<'a>,
    /// The register the next value made is named after; `None` in a module
    /// whose values have no names.
    next_register: Option<u32>,
}

impl<'a> PatternRewriter<'a> {
    /// The rewriter of `function`, whose new values take the registers after
    /// its last.
    pub fn new(ctx: &Context, function: Ptr<Operation>, adaptor: FoldAdaptor<'a>) -> Self {
        Self {
            adaptor,
            next_register: named_register_bound(ctx, function),
        }
    }

    /// The rewriter of a function whose new values take the registers from
    /// `first` on, as a body MIR counts past the registers it no longer
    /// names does; `None` names none.
    pub const fn numbered_from(adaptor: FoldAdaptor<'a>, first: Option<u32>) -> Self {
        Self {
            adaptor,
            next_register: first,
        }
    }

    /// Whether the function's values are named after their registers, as
    /// in a module the round trip reads.
    pub const fn names_values(&self) -> bool {
        self.next_register.is_some()
    }

    /// The register the next value made is named after.
    pub const fn next_register(&self) -> Option<u32> {
        self.next_register
    }

    /// Name the next value made after `register` at the least, once values
    /// made outside the rewriter have taken the registers before it; a
    /// module whose values have no names keeps none.
    pub fn resume_numbering_at(&mut self, register: u32) {
        if let Some(next) = &mut self.next_register {
            *next = (*next).max(register);
        }
    }

    /// The `Bool` `value` holds, as `m_Constant` matches one: a constant
    /// `Bool` or one-lane `bool` storage, or a `Bool` made of either.
    pub fn constant_bool(&self, ctx: &Context, value: Value) -> Option<bool> {
        if let Some(create) = defined_by::<StructCreateOp>(ctx, value) {
            let [field] = operands(ctx, create.get_operation())[..] else {
                return None;
            };
            return self.constant_bool(ctx, field);
        }
        match self.adaptor.constant(ctx, value)? {
            Const::Bool(value) => Some(value),
            Const::Value(CtValue::Simd {
                dtype: Dtype::Bool,
                lanes,
            }) => match lanes.as_slice() {
                [CtLane::Bool(value)] => Some(*value),
                _ => None,
            },
            _ => None,
        }
    }

    /// Put the constant `k` where `op`, whose one result it is, stands;
    /// returns the ops made for it.
    pub fn replace_by_constant(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        k: &Const,
    ) -> Result<Vec<Ptr<Operation>>> {
        let (result, loc) = (op.deref(ctx).get_result(0), op.deref(ctx).loc().clone());
        let mut made = Vec::new();
        let constant = materialize_constant(ctx, k, result.get_type(ctx), &mut |ctx, part| {
            part.deref_mut(ctx).set_loc(loc.clone());
            part.insert_before(ctx, op);
            made.push(part);
        })?;
        for part in &made {
            let part = part.deref(ctx).get_result(0);
            if part != constant {
                self.name(ctx, part);
            }
        }
        constant.set_name(ctx, result.given_name(ctx));
        result.replace_all_uses_with(ctx, &constant);
        Operation::erase(op, ctx);
        Ok(made)
    }

    /// The constant `k` of the type of `like`, whose span it takes, right
    /// before `op` and at its location; `None` for a type that holds none.
    pub fn constant_before(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        k: &Const,
        like: Value,
    ) -> Option<Value> {
        let location = self.location(ctx, op, vec![self.fresh_span(ctx, like)]);
        let constant = materialize_constant(ctx, k, like.get_type(ctx), &mut |ctx, made| {
            made.deref_mut(ctx).set_loc(location.clone());
            made.insert_before(ctx, op);
        })
        .ok()?;
        self.name(ctx, constant);
        Some(constant)
    }

    /// Name `value`, which a rewrite made and locates later, after a
    /// register of its own.
    pub fn name_fresh(&mut self, ctx: &Context, value: Value) {
        self.name(ctx, value);
    }

    /// Locate `made` at `own`, an op's own location
    /// ([`Self::own_location`]), each of its results without a span.
    pub fn locate_own_unspanned(&self, ctx: &Context, own: &Location, made: Ptr<Operation>) {
        let count = made.deref(ctx).get_num_results();
        let location = self.placed(own.clone(), vec![Location::Unknown; count]);
        made.deref_mut(ctx).set_loc(location);
    }

    /// Locate `made`, whose one result has the span of `like`, at `op`, and
    /// name that result.
    pub fn define_fresh(
        &mut self,
        ctx: &Context,
        op: Ptr<Operation>,
        made: Ptr<Operation>,
        like: Value,
    ) {
        let location = self.location(ctx, op, vec![self.fresh_span(ctx, like)]);
        made.deref_mut(ctx).set_loc(location);
        let result = made.deref(ctx).get_result(0);
        self.name(ctx, result);
    }

    /// Locate `made` at `op`, its one result with the span `span`, and name
    /// that result, leaving `made` unlinked.
    pub fn define_spanned(
        &mut self,
        ctx: &Context,
        op: Ptr<Operation>,
        made: Ptr<Operation>,
        span: Location,
    ) -> Value {
        let location = self.location(ctx, op, vec![span]);
        made.deref_mut(ctx).set_loc(location);
        let result = made.deref(ctx).get_result(0);
        self.name(ctx, result);
        result
    }

    /// Locate `made` at `op`, its one result without a span, and name that
    /// result, leaving `made` unlinked: a rewrite may name what it makes in
    /// one order and place it in another.
    pub fn define_unspanned(
        &mut self,
        ctx: &Context,
        op: Ptr<Operation>,
        made: Ptr<Operation>,
    ) -> Value {
        let location = self.location(ctx, op, vec![Location::Unknown]);
        made.deref_mut(ctx).set_loc(location);
        let result = made.deref(ctx).get_result(0);
        self.name(ctx, result);
        result
    }

    /// Locate `made` at `op`, its one result with the whole span of `like`,
    /// and name that result, leaving `made` unlinked, as MIR gives a
    /// register a pass mints for a value it stands in for the span of that
    /// value's register.
    pub fn define_like(
        &mut self,
        ctx: &Context,
        op: Ptr<Operation>,
        made: Ptr<Operation>,
        like: Value,
    ) -> Value {
        let location = self.location(ctx, op, vec![self.span(ctx, like)]);
        made.deref_mut(ctx).set_loc(location);
        let result = made.deref(ctx).get_result(0);
        self.name(ctx, result);
        result
    }

    /// Locate `made` at `op`, each result with the whole span of the value
    /// at its position in `likes`. A result whose value is marked `true`
    /// stands in for it, taking its name and its readers; every other is
    /// named after a fresh register, in order, as MIR keeps a register a
    /// rewrite carries over and mints the rest.
    pub fn define_standing(
        &mut self,
        ctx: &Context,
        op: Ptr<Operation>,
        made: Ptr<Operation>,
        likes: &[(Value, bool)],
    ) -> Vec<Value> {
        let spans = likes
            .iter()
            .map(|(like, _)| self.span(ctx, *like))
            .collect();
        let location = self.location(ctx, op, spans);
        made.deref_mut(ctx).set_loc(location);
        let made_results = results(ctx, made);
        for (result, (like, stands)) in made_results.iter().zip(likes) {
            if *stands {
                result.set_name(ctx, like.given_name(ctx));
                like.replace_all_uses_with(ctx, result);
            } else {
                self.name(ctx, *result);
            }
        }
        made_results
    }

    /// Locate `made`, which has no result, at `op`.
    pub fn locate_at(&self, ctx: &Context, op: Ptr<Operation>, made: Ptr<Operation>) {
        let location = self.location(ctx, op, Vec::new());
        made.deref_mut(ctx).set_loc(location);
    }

    /// Locate `made`, which has no result, at `own`, an op's own location
    /// ([`Self::own_location`]).
    pub fn locate_own(&self, ctx: &Context, own: &Location, made: Ptr<Operation>) {
        let location = self.placed(own.clone(), Vec::new());
        made.deref_mut(ctx).set_loc(location);
    }

    /// Locate `made` at `own`, an op's own location
    /// ([`Self::own_location`]), and give `old`, a value it stands in for,
    /// its one result's place: its name, its span, and its readers.
    pub fn replace_value_at(
        &self,
        ctx: &Context,
        own: &Location,
        old: Value,
        made: Ptr<Operation>,
    ) {
        let location = self.placed(own.clone(), vec![self.span(ctx, old)]);
        made.deref_mut(ctx).set_loc(location);
        let new = made.deref(ctx).get_result(0);
        new.set_name(ctx, old.given_name(ctx));
        old.replace_all_uses_with(ctx, &new);
    }

    /// The location `op` has of its own, without its results' spans: where
    /// an op made at it is located. An op placed for the lowering has its
    /// own alone ([`is_placed`]).
    pub fn own_location(&self, ctx: &Context, op: Ptr<Operation>) -> Location {
        let own = match op.deref(ctx).loc().clone() {
            Location::Named { child_loc, .. } => *child_loc,
            own => own,
        };
        match own {
            own if is_placed(&own) => own,
            Location::Fused {
                metadata: None,
                locations,
            } if self.next_register.is_some() => {
                locations.into_iter().next().unwrap_or(Location::Unknown)
            }
            _ if self.next_register.is_some() => Location::Unknown,
            own => own,
        }
    }

    /// Locate `made` at `op` and give `old`, a result of `op`, its one
    /// result's place: its name, its span, and its readers.
    pub fn replace_result(
        &self,
        ctx: &Context,
        op: Ptr<Operation>,
        old: Value,
        made: Ptr<Operation>,
    ) {
        let location = self.location(ctx, op, vec![self.span(ctx, old)]);
        made.deref_mut(ctx).set_loc(location);
        let new = made.deref(ctx).get_result(0);
        new.set_name(ctx, old.given_name(ctx));
        old.replace_all_uses_with(ctx, &new);
    }

    /// Give `op` results of `types` in place of its own, which nothing
    /// reads, each with the span of `like`, if any.
    pub fn new_results(
        &mut self,
        ctx: &Context,
        op: Ptr<Operation>,
        types: &[TypeHandle],
        like: Option<Value>,
    ) -> Vec<Value> {
        let span = like.map_or(Location::Unknown, |like| self.fresh_span(ctx, like));
        let count = op.deref(ctx).get_num_results();
        for index in (0..count).rev() {
            Operation::remove_result(op, ctx, index);
        }
        for ty in types {
            Operation::push_result(op, ctx, *ty);
        }
        let location = self.location(ctx, op, vec![span; types.len()]);
        op.deref_mut(ctx).set_loc(location);
        let new = results(ctx, op);
        for result in &new {
            self.name(ctx, *result);
        }
        new
    }

    /// Append a result of `ty`, with no span, to `op`, and name it.
    pub fn push_result(&mut self, ctx: &Context, op: Ptr<Operation>, ty: TypeHandle) -> Value {
        let position = Operation::push_result(op, ctx, ty);
        if self.next_register.is_some() {
            let location = with_unknown_span(op.deref(ctx).loc().clone(), position + 1);
            op.deref_mut(ctx).set_loc(location);
        }
        let result = op.deref(ctx).get_result(position);
        self.name(ctx, result);
        result
    }

    /// Name `argument`, an argument of its block which a rewrite added,
    /// and give it no span ([`Self::locate_argument`]).
    pub fn adopt_argument(&mut self, ctx: &Context, argument: Value) {
        self.locate_argument(ctx, argument);
        self.name(ctx, argument);
    }

    /// Give `argument`, an argument of its block which a rewrite added, no
    /// span, without naming it: a block's location that fuses one location
    /// per argument fuses `?` for it, as MLIR's `Block::addArgument` gives
    /// each argument a location. In a module whose values are named, a
    /// block located `?` comes to fuse one `?` per argument.
    pub fn locate_argument(&self, ctx: &Context, argument: Value) {
        let DefiningEntity::Block(block) = argument.defining_entity() else {
            return;
        };
        let location = block.deref(ctx).loc().clone();
        if self.next_register.is_none() && matches!(location, Location::Unknown) {
            return;
        }
        let position = argument.find_index(ctx);
        let count = block.deref(ctx).get_num_arguments();
        let location = with_unknown_span_at(location, count - 1, position);
        block.deref_mut(ctx).set_loc(location);
    }

    /// The constant `k` of type `ty`, with no span, right before `op` and at
    /// its location.
    pub fn typed_constant_before(
        &mut self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        k: &Const,
        ty: TypeHandle,
    ) -> Result<Value> {
        let location = self.location(ctx, op, vec![Location::Unknown]);
        let constant = materialize_constant(ctx, k, ty, &mut |ctx, made| {
            made.deref_mut(ctx).set_loc(location.clone());
            made.insert_before(ctx, op);
        })?;
        self.name(ctx, constant);
        Ok(constant)
    }

    /// A terminator `T` carrying `values`, at the location of `op`.
    pub fn terminator<T: Op>(
        &self,
        ctx: &mut Context,
        op: Ptr<Operation>,
        values: Vec<Value>,
    ) -> Ptr<Operation> {
        let made = new_op::<T>(ctx, Vec::new(), values, 0).get_operation();
        // The round trip gives a terminator no location.
        if self.next_register.is_none() {
            let location = op.deref(ctx).loc().clone();
            made.deref_mut(ctx).set_loc(location);
        }
        made
    }

    /// Replace the terminator `old` by an `hlcf.yield` of `values`.
    pub fn yield_instead(&self, ctx: &mut Context, old: Ptr<Operation>, values: Vec<Value>) {
        let made = self.terminator::<YieldOp>(ctx, old, values);
        made.insert_before(ctx, old);
        Operation::erase(old, ctx);
    }

    /// Name `value`, which a rewrite made, after a register of its own.
    fn name(&mut self, ctx: &Context, value: Value) {
        if let Some(next) = &mut self.next_register {
            value.set_name(ctx, Some(register_name(*next)));
            *next += 1;
        }
    }

    /// The location of an op made at `op`, its results' spans `spans`: a
    /// named allocation's name is its own.
    fn location(&self, ctx: &Context, op: Ptr<Operation>, spans: Vec<Location>) -> Location {
        self.placed(self.own_location(ctx, op), spans)
    }

    /// The location of an op made at `own`, an op's own location, its
    /// results' spans `spans`: `own` alone when it is placed for the
    /// lowering ([`is_placed`]).
    fn placed(&self, own: Location, spans: Vec<Location>) -> Location {
        if self.next_register.is_some() && !is_placed(&own) {
            Location::Fused {
                metadata: None,
                locations: std::iter::once(own).chain(spans).collect(),
            }
        } else {
            own
        }
    }

    /// The span of `value`.
    fn span(&self, ctx: &Context, value: Value) -> Location {
        self.next_register
            .map_or(Location::Unknown, |_| value_location(ctx, value))
    }

    /// The span a new register takes from `value`'s: the variable a value
    /// originates in is not the new one's.
    fn fresh_span(&self, ctx: &Context, value: Value) -> Location {
        without_origin(self.span(ctx, value))
    }
}

/// The register the next value made in `function` is named after.
///
/// It is one past the highest register a value of `function` is named
/// after, or an error slot it names is; `None` in a module whose values
/// have no names, or for a function with no value. A body's error slot stands for upstream's `byref_error` argument, a
/// value of the function op whether or not an op still defines its
/// register, so it is counted as MIR's `register_bound` counts it.
pub fn named_register_bound(ctx: &Context, function: Ptr<Operation>) -> Option<u32> {
    let registers: Vec<u32> = named_values(ctx, function)
        .into_iter()
        .map(|(reg, _)| reg)
        .collect();
    // A module placed for the lowering names the error slots alone. One the
    // round trip reads leaves unnamed only what stands for no register:
    // the arguments of an `else` a `try` does not have.
    let slots = error_slot_registers(ctx, function);
    let named = registers.iter().any(|reg| !slots.contains(reg));
    registers
        .iter()
        .chain(&slots)
        .max()
        .filter(|_| named)
        .map(|last| last + 1)
}

/// Each value of `function` named after a register, `r<N>`, beside its
/// register: the function op's results, and every block argument and op
/// result in its regions.
pub fn named_values(ctx: &Context, function: Ptr<Operation>) -> Vec<(u32, Value)> {
    let mut values = Vec::new();
    for op in std::iter::once(function).chain(nested_ops(ctx, function)) {
        values.extend(results(ctx, op));
        for block in region_blocks(ctx, op) {
            values.extend(arguments(ctx, block));
        }
    }
    values
        .into_iter()
        .filter_map(|value| value_register(ctx, value).ok().map(|reg| (reg, value)))
        .collect()
}

/// Unname each value of `function`, a function of a module for the
/// lowering, that is named after a register no error slot is: the slot of a
/// `lit.try` a pass removed, which nothing names as a slot any longer. The
/// function then names its error slots alone, as the import names them and
/// [`named_register_bound`] reads a module for the lowering.
pub fn forget_removed_slots(ctx: &Context, function: Ptr<Operation>) {
    let slots = error_slot_registers(ctx, function);
    for op in nested_ops(ctx, function) {
        for value in results(ctx, op) {
            if value_register(ctx, value).is_ok_and(|reg| !slots.contains(&reg)) {
                value.set_name(ctx, None);
            }
        }
    }
}

/// Rename the error slot each `lit.try` among `ops`, at any depth, names
/// by its register through `renamed`, so a handler's error address follows
/// a clone's registers.
pub fn rename_error_slots<S: std::hash::BuildHasher>(
    ctx: &Context,
    ops: &[Ptr<Operation>],
    renamed: &std::collections::HashMap<u32, u32, S>,
) {
    for op in ops
        .iter()
        .flat_map(|&op| std::iter::once(op).chain(nested_ops(ctx, op)))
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
                    PayloadErrorSlot::Some(reg) => {
                        PayloadErrorSlot::Some(renamed.get(&reg).copied().unwrap_or(reg))
                    }
                    other => other,
                })
                .collect(),
        );
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_TRY_ERROR_SLOTS.clone(), slots);
    }
}

/// One past the highest register any value of `function` is named after,
/// an error slot's included, which [`named_register_bound`] leaves out of a
/// module for the lowering; `None` for a function with no named value.
pub fn any_register_bound(ctx: &Context, function: Ptr<Operation>) -> Option<u32> {
    let mut last = None;
    for op in std::iter::once(function).chain(nested_ops(ctx, function)) {
        let mut values = results(ctx, op);
        for block in region_blocks(ctx, op) {
            values.extend(arguments(ctx, block));
        }
        for reg in values
            .into_iter()
            .filter_map(|value| value_register(ctx, value).ok())
        {
            last = last.max(Some(reg));
        }
    }
    last.map(|last| last + 1)
}

/// Upstream's `replaceOpWithRegion`: move the ops of `block`, the one block
/// of a region of `op`, before `op`, and erase `op`.
///
/// A yield gives the results of `op` its values. Any other terminator ends
/// the block holding `op`, whose ops after it go.
pub fn replace_with_region(ctx: &mut Context, op: Ptr<Operation>, block: Ptr<BasicBlock>) {
    let term = terminator(ctx, block);
    let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
    for inner in ops {
        if inner != term {
            inner.unlink(ctx);
            inner.insert_before(ctx, op);
        }
    }
    if Operation::is_op::<YieldOp>(term, ctx) || Operation::is_op::<ComptimeYieldOp>(term, ctx) {
        replace_results(ctx, op, &operands(ctx, term));
    } else {
        erase_ops_after(ctx, op);
        term.unlink(ctx);
        term.insert_after(ctx, op);
    }
    Operation::erase(op, ctx);
}

/// Give the readers of each result of `op` the one of `values` at its
/// position.
pub fn replace_results(ctx: &Context, op: Ptr<Operation>, values: &[Value]) {
    for (result, value) in results(ctx, op).into_iter().zip(values) {
        result.replace_all_uses_with(ctx, value);
    }
}

/// Upstream's `eraseOpsAfter`: erase each op after `op` in its block, its
/// terminator too.
pub fn erase_ops_after(ctx: &mut Context, op: Ptr<Operation>) {
    for after in ops_after(ctx, op).into_iter().rev() {
        Operation::erase(after, ctx);
    }
}

/// The ops after `op` in its block, in order.
pub fn ops_after(ctx: &Context, op: Ptr<Operation>) -> Vec<Ptr<Operation>> {
    std::iter::successors(op.deref(ctx).get_next(), |after| {
        after.deref(ctx).get_next()
    })
    .collect()
}

/// Remove the results of `op` at the ascending `positions`, which nothing
/// reads.
pub fn remove_results(ctx: &Context, op: Ptr<Operation>, positions: &[usize]) {
    for index in positions.iter().rev() {
        Operation::remove_result(op, ctx, *index);
    }
    let location = without_results(op.deref(ctx).loc().clone(), positions);
    op.deref_mut(ctx).set_loc(location);
}

/// Remove the operands of `op` at the ascending `positions`.
pub fn remove_operands(ctx: &Context, op: Ptr<Operation>, positions: &[usize]) {
    for index in positions.iter().rev() {
        Operation::remove_operand(op, ctx, *index);
    }
}

/// Remove the arguments of `block` at the ascending `positions`, which
/// nothing reads.
pub fn remove_arguments(ctx: &Context, block: Ptr<BasicBlock>, positions: &[usize]) {
    for index in positions.iter().rev() {
        BasicBlock::remove_argument(block, ctx, *index);
    }
    let location = without_arguments(block.deref(ctx).loc().clone(), positions);
    block.deref_mut(ctx).set_loc(location);
}

/// The positions of those of `values` nothing reads.
pub fn unused(ctx: &Context, values: &[Value]) -> Vec<usize> {
    values
        .iter()
        .enumerate()
        .filter_map(|(at, value)| (!value.is_used(ctx)).then_some(at))
        .collect()
}

/// The one block of region `index` of `op`.
pub fn region_block(ctx: &Context, op: Ptr<Operation>, index: usize) -> Ptr<BasicBlock> {
    let region = op.deref(ctx).get_region(index);
    let block = region.deref(ctx).get_head();
    block.expect("a region op's regions hold one block each")
}

/// The terminator of `block`, its last op.
pub fn terminator(ctx: &Context, block: Ptr<BasicBlock>) -> Ptr<Operation> {
    let last = block.deref(ctx).get_tail();
    last.expect("a block ends in a terminator")
}

/// Whether `block` holds its terminator alone.
pub fn only_terminates(ctx: &Context, block: Ptr<BasicBlock>) -> bool {
    block.deref(ctx).get_head() == Some(terminator(ctx, block))
}

pub fn operands(ctx: &Context, op: Ptr<Operation>) -> Vec<Value> {
    op.deref(ctx).operands().collect()
}

pub fn operand_types(ctx: &Context, op: Ptr<Operation>) -> Vec<TypeHandle> {
    operands(ctx, op)
        .into_iter()
        .map(|value| value.get_type(ctx))
        .collect()
}

pub fn results(ctx: &Context, op: Ptr<Operation>) -> Vec<Value> {
    op.deref(ctx).results().collect()
}

pub fn arguments(ctx: &Context, block: Ptr<BasicBlock>) -> Vec<Value> {
    block.deref(ctx).arguments().collect()
}

/// The registers the error slots of `function` name by number: its own,
/// in `mojito.body`, and each of its `lit.try`s' handlers'. Every import
/// names these values after their registers.
pub fn error_slots(ctx: &Context, function: Ptr<Operation>) -> HSet<u32> {
    error_slot_registers(ctx, function).into_iter().collect()
}

/// Every op in the regions of `op`, at any depth, each before those in its
/// own.
pub fn nested_ops(ctx: &Context, op: Ptr<Operation>) -> Vec<Ptr<Operation>> {
    let mut ops = Vec::new();
    for block in region_blocks(ctx, op) {
        for inner in block.deref(ctx).iter(ctx) {
            ops.push(inner);
            ops.extend(nested_ops(ctx, inner));
        }
    }
    ops
}

/// The blocks of `op`'s regions, as the source orders them and MIR walks
/// them: the `else` of an `hlcf.if`, its region 1, follows its elifs, that of
/// an `hlcf.match`, its region 0, its cases, and that of a `lit.try`, its
/// handlers.
pub fn region_blocks(ctx: &Context, op: Ptr<Operation>) -> Vec<Ptr<BasicBlock>> {
    indexed_region_blocks(ctx, op)
        .into_iter()
        .map(|(_, block)| block)
        .collect()
}

/// [`region_blocks`], each beside the index of its region.
pub fn indexed_region_blocks(ctx: &Context, op: Ptr<Operation>) -> Vec<(usize, Ptr<BasicBlock>)> {
    let mut regions: Vec<_> = op.deref(ctx).regions().enumerate().collect();
    if Operation::is_op::<IfOp>(op, ctx) {
        regions[1..].rotate_left(1);
    } else if Operation::is_op::<MatchOp>(op, ctx) {
        regions.rotate_left(1);
    } else if Operation::is_op::<TryOp>(op, ctx) {
        regions[ELSE_REGION..].rotate_left(FIRST_HANDLER_REGION - ELSE_REGION);
    }
    regions
        .into_iter()
        .flat_map(|(index, region)| {
            region
                .deref(ctx)
                .iter(ctx)
                .map(|block| (index, block))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// [`error_slots`] in the order `function` names them.
fn error_slot_registers(ctx: &Context, function: Ptr<Operation>) -> Vec<u32> {
    let mut named = Vec::new();
    for op in nested_ops(ctx, function) {
        if let Some(slots) = Operation::get_op::<TryOp>(op, ctx).and_then(|op| op.error_slots(ctx))
        {
            named.extend(slots.0);
        }
    }
    let op = function.deref(ctx);
    let body = op.attributes.get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY);
    named.extend(body.map(|body| body.error_slot));
    named
        .into_iter()
        .filter_map(PayloadErrorSlot::register)
        .collect()
}
