//! `sroa`: upstream's `SROA` (`SROA.cpp`), nested on each `kgen.generator`
//! and each `kgen.func`.
//!
//! It replaces an aggregate allocation by one allocation per part, so that
//! `mem-2-reg` can promote each part a body reads and writes.
//!
//! Which parts a type splits into is the question
//! `mojito_mir::mir::aggregate_parts` answers for MIR's pass and this one
//! alike; what follows asks the allocation's users.
//!
//! - A struct allocation (`ReplaceStructs`) splits into one allocation per
//!   field when every user is a `kgen.struct_gep`, a `pop.load`, or a
//!   `pop.store` of a value of the struct's type through it, and one reads
//!   it. Each GEP becomes its field's allocation. A store becomes one
//!   extraction and one store per field. A load becomes one load per field
//!   its users extract, and a `kgen.struct_create` of every field's load
//!   for any other user. An elaborated instance that shares its template's
//!   declaration splits only where its own GEPs reach every field at the
//!   declaration's type, and no struct splits whose part would name a
//!   parameter `remove-unused-params` removed from the body. An allocation
//!   only stored to is dead, for `mem-2-reg` to erase whole.
//! - A `!pop.array` allocation (`ReplaceArray`) splits into one allocation
//!   per element when every user is a load, a store, or a `pop.array_gep`
//!   at a constant in-bounds index whose own users are only GEPs, loads,
//!   and stores through it.
//! - Any other allocation a bitcast takes (`ReplaceStack`'s
//!   `foldRoundTrips`), a struct that does not split among them, keeps its
//!   storage, and each bitcast that only round trips back to the
//!   allocation's own pointer type, through offset-zero GEPs, to load or
//!   store it, folds into the allocation.
//!
//! The pass repeats until nothing splits, at most `loopLimit` times, so a
//! nested struct splits one level a round. As MIR's pass, a round names
//! the values it makes in two phases: each split's part allocations and
//! its loads' part loads as it plans, then each store's extractions as it
//! rewrites the body.

use pliron::context::{Context, Ptr};
use pliron::location::Location;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::utils::table::{HMap, HSet};
use pliron::value::Value;
use std::collections::{HashMap, HashSet};

use mojito_common::timing;
use mojito_mir::mir::Const;
use mojito_mir::mir::aggregate_parts::{Extract, LOOP_LIMIT, Part, Shape, shape};
use mojito_types::ct::CtValue;
use mojito_types::param_expr::ParamId;
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind, lit_lowered_type, names_any_binder};

use super::callees::Callees;
use super::pointer_uses::{PointerUse, pointee, pointer_use};
use super::run_folding;
use super::trivial_types::TrivialTypes;
use crate::export::{param_id, value_register};
use crate::fold::{FoldAdaptor, defining_constant};
use crate::kgen::aggregate::{StructCreateOp, StructExtractOp};
use crate::kgen::constant::{Constant, export_constant, import_constant};
use crate::mojito::aggregate::FieldGetOp;
use crate::mojito::{ATTR_KEY_MOJITO_BODY, BodyAttr, IndexType};
use crate::pop::array::{ArrayCreateOp, ArrayGetOp};
use crate::pop::memory::{
    LoadOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp, StackAllocationOp, StoreOp,
};
use crate::rewriter::{PatternRewriter, error_slots, nested_ops, operands};
use crate::types::import_type;

/// The pass's name, upstream's flag spelling.
pub const PASS_NAME: &str = "sroa";

/// `sroa` over one function op of a `builtin.module`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SroaPass;

impl Pass for SroaPass {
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
            replace_aggregates(ctx, op, types, callees)
        })
    }
}

/// The one result of `op`.
fn result(ctx: &Context, op: Ptr<Operation>) -> Value {
    op.deref(ctx).get_result(0)
}

/// The op defining `value`, one the pass made or found.
fn defining(value: Value) -> Result<Ptr<Operation>> {
    value.defining_op().map_or_else(
        || pliron::input_err_noloc!("`sroa` splits only an op's result"),
        Ok,
    )
}

/// Split each allocation of `function` that upstream's `SROA` would split,
/// and fold each round-trip bitcast of an allocation it would fold; returns
/// whether any was.
fn replace_aggregates(
    ctx: &mut Context,
    function: Ptr<Operation>,
    types: &TrivialTypes,
    callees: &Callees,
) -> Result<bool> {
    let constants = |_: &Context, _: Value| None;
    let adaptor = FoldAdaptor::new(types, callees, &constants);
    let mut rewriter = PatternRewriter::new(ctx, function, adaptor);
    let removed = removed_params(ctx, function);
    let mut changed = false;
    for _ in 0..LOOP_LIMIT {
        let census = Census::of(ctx, function, types);
        let mut rewrite = Rewrite::default();
        for &allocation in &census.allocations {
            let Some(element) = census.pointee(ctx, allocation) else {
                continue;
            };
            match shape(&element, types.declarations()) {
                Shape::Aggregate { parts, shared } => {
                    if census.splittable(ctx, allocation, &element, &parts)
                        && (!shared || census.gep_witnessed(ctx, allocation, &parts))
                        && !parts
                            .iter()
                            .any(|part| names_any_binder(&part.ty, &removed))
                    {
                        rewrite.split(ctx, &mut rewriter, &census, allocation, parts)?;
                    } else {
                        rewrite.fold_round_trips(ctx, &census, allocation);
                    }
                }
                Shape::Whole => {}
                Shape::Scalar => rewrite.fold_round_trips(ctx, &census, allocation),
            }
        }
        if rewrite.is_empty() {
            break;
        }
        rewrite.apply(ctx, &mut rewriter, &census)?;
        changed = true;
    }
    Ok(changed)
}

/// The compile-time parameters `remove-unused-params` removed from
/// `function`, which its `mojito.body` names.
fn removed_params(ctx: &Context, function: Ptr<Operation>) -> Vec<ParamId> {
    let op = function.deref(ctx);
    op.attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .map_or_else(Vec::new, |body| {
            body.removed_params.iter().map(param_id).collect()
        })
}

/// One round's view of a function: its ops in MIR's preorder, its
/// allocations in that order, and its error slots, which a raise hands
/// out.
struct Census<'a> {
    types: &'a TrivialTypes,
    ops: Vec<Ptr<Operation>>,
    order: HMap<Ptr<Operation>, usize>,
    allocations: Vec<Value>,
    error_slots: HSet<u32>,
}

impl<'a> Census<'a> {
    fn of(ctx: &Context, function: Ptr<Operation>, types: &'a TrivialTypes) -> Self {
        let ops = nested_ops(ctx, function);
        let order = ops.iter().enumerate().map(|(at, op)| (*op, at)).collect();
        let allocations = ops
            .iter()
            .filter(|op| Operation::is_op::<StackAllocationOp>(**op, ctx))
            .map(|op| op.deref(ctx).get_result(0))
            .collect();
        Self {
            types,
            ops,
            order,
            allocations,
            error_slots: error_slots(ctx, function),
        }
    }

    /// Each op using `value`, once per use, with how it uses it, in
    /// preorder: Pliron's use lists keep no program order.
    fn uses_of(&self, ctx: &Context, value: Value) -> Vec<(Ptr<Operation>, PointerUse)> {
        let mut uses: Vec<(Ptr<Operation>, usize)> = value
            .uses(ctx)
            .into_iter()
            .map(|used| (used.user_op(), used.find_index(ctx)))
            .collect();
        uses.sort_by_key(|(user, operand)| (self.order.get(user).copied(), *operand));
        uses.into_iter()
            .map(|(user, operand)| (user, pointer_use(ctx, user, operand)))
            .collect()
    }

    /// The MIR type of `value`.
    fn ty(&self, ctx: &Context, value: Value) -> Option<Ty> {
        self.types.export(ctx, value.get_type(ctx)).ok()
    }

    /// The MIR type of the element the `!kgen.pointer` `value` addresses.
    fn pointee(&self, ctx: &Context, value: Value) -> Option<Ty> {
        pointee(ctx, value).and_then(|ty| self.types.export(ctx, ty).ok())
    }

    /// Whether `value` holds a value of `ty` as upstream's types after
    /// `LowerLIT` see it: origins aside, and a reference as its pointer.
    fn typed(&self, ctx: &Context, value: Value, ty: &Ty) -> bool {
        self.ty(ctx, value)
            .is_some_and(|found| lit_lowered_type(&found) == lit_lowered_type(ty))
    }

    /// The closed index a constant defining `value` holds.
    fn constant(&self, ctx: &Context, value: Value) -> Option<i64> {
        match defining_constant(ctx, self.types, value)? {
            Const::Int(at) | Const::Value(CtValue::Int(at) | CtValue::Index(at)) => Some(at),
            _ => None,
        }
    }

    /// The index an extraction's attribute names, when it is a closed one.
    fn element_index(&self, ctx: &Context, index: Option<&Constant>) -> Option<i64> {
        export_constant(ctx, self.types.params(), index?)
            .ok()?
            .index_attribute()
    }

    /// Whether `allocation` is an error slot, which a raise hands out.
    fn escapes(&self, ctx: &Context, allocation: Value) -> bool {
        value_register(ctx, allocation).is_ok_and(|reg| self.error_slots.contains(&reg))
    }

    /// Whether every user of `allocation`, holding an `element` that splits
    /// into `parts`, is one upstream's `canRun` accepts, and one reads it.
    ///
    /// An allocation only stored to is dead, which `mem-2-reg` erases
    /// whole: split, the spill of a parameter `remove-unused-params`
    /// removed would read the parameter's entry value into each part.
    fn splittable(&self, ctx: &Context, allocation: Value, element: &Ty, parts: &[Part]) -> bool {
        let array = parts.first().is_some_and(|part| part.array);
        let uses = self.uses_of(ctx, allocation);
        !self.escapes(ctx, allocation)
            && !uses
                .iter()
                .all(|(_, used)| matches!(used, PointerUse::Store { .. } | PointerUse::Lifetime))
            && uses.iter().all(|(user, used)| match used {
                PointerUse::StructGep { index } => {
                    !array && usize::try_from(*index).is_ok_and(|at| at < parts.len())
                }
                PointerUse::ArrayGep { index } => {
                    array
                        && self
                            .constant(ctx, *index)
                            .is_some_and(|at| usize::try_from(at).is_ok_and(|at| at < parts.len()))
                        && self.element_users_safe(ctx, result(ctx, *user))
                }
                PointerUse::Load => self.typed(ctx, result(ctx, *user), element),
                PointerUse::Store { value } => self.typed(ctx, *value, element),
                PointerUse::Lifetime => true,
                _ => false,
            })
    }

    /// Whether the GEPs through `allocation` reach every one of `parts` and
    /// each addresses its part at the part's own type: the declaration an
    /// elaborated instance shares with applications alike but in pointer
    /// element types then types this application's parts exactly.
    fn gep_witnessed(&self, ctx: &Context, allocation: Value, parts: &[Part]) -> bool {
        let mut witnessed = vec![false; parts.len()];
        self.uses_of(ctx, allocation)
            .iter()
            .all(|(user, used)| match used {
                PointerUse::StructGep { index } => {
                    let at = usize::try_from(*index).unwrap_or(usize::MAX);
                    let exact = parts
                        .get(at)
                        .zip(self.pointee(ctx, result(ctx, *user)))
                        .is_some_and(|(part, found)| {
                            lit_lowered_type(&found) == lit_lowered_type(&part.ty)
                        });
                    if exact {
                        witnessed[at] = true;
                    }
                    exact
                }
                _ => true,
            })
            && witnessed.iter().all(|seen| *seen)
    }

    /// Whether every user of the element address `gep` is a GEP, a load,
    /// or a store through it (upstream's `areAllGEPUsersSafeToPromote`): no
    /// `pop.offset` computes a neighbor's address from it.
    fn element_users_safe(&self, ctx: &Context, gep: Value) -> bool {
        self.uses_of(ctx, gep).iter().all(|(_, used)| {
            matches!(
                used,
                PointerUse::StructGep { .. }
                    | PointerUse::ArrayGep { .. }
                    | PointerUse::Load
                    | PointerUse::Store { .. }
            )
        })
    }

    /// Whether `pointer` reaches the allocation of pointer type `slot` only
    /// through offset-zero bitcasts and GEPs, and is used solely to load
    /// and store at `slot`'s own type (upstream's `isRoundTripAlias`), or
    /// is itself of `slot`'s type: `LowerLIT` makes each reference cast its
    /// operand, so a chain of casts back to the allocation's type is the
    /// allocation, whatever then uses it.
    fn round_trips(&self, ctx: &Context, pointer: Value, slot: &Ty) -> bool {
        if self.returns_to(ctx, pointer, slot) {
            return true;
        }
        let own = self.addresses_alike(ctx, pointer, slot);
        self.uses_of(ctx, pointer)
            .iter()
            .all(|(user, used)| match used {
                PointerUse::Load | PointerUse::Store { .. } => own,
                PointerUse::Bitcast | PointerUse::StructGep { index: 0 } => {
                    self.round_trips(ctx, result(ctx, *user), slot)
                }
                PointerUse::ArrayGep { index } => {
                    self.constant(ctx, *index) == Some(0)
                        && self.round_trips(ctx, result(ctx, *user), slot)
                }
                _ => false,
            })
    }

    /// Whether `pointer` is of the allocation's own pointer type `slot`,
    /// origins aside.
    fn returns_to(&self, ctx: &Context, pointer: Value, slot: &Ty) -> bool {
        self.ty(ctx, pointer).is_some_and(|found| {
            matches!(found.kind(), TyKind::KgenPointer { .. })
                && lit_lowered_type(&found) == lit_lowered_type(slot)
        })
    }

    /// Whether a load or store through `pointer` accesses the element of
    /// the allocation of pointer type `slot`, once `LowerLIT` types both: a
    /// reference cast of an address is that address, and a `Pointer` is its
    /// one `!kgen.pointer` field (`SingletonTypeHelper`).
    fn addresses_alike(&self, ctx: &Context, pointer: Value, slot: &Ty) -> bool {
        let element = |ty: &Ty| {
            ty.kind()
                .address_parts()
                .map(|(element, space)| (lit_lowered_type(element), space))
        };
        self.ty(ctx, pointer)
            .as_ref()
            .and_then(element)
            .is_some_and(|found| Some(found) == element(slot))
    }
}

/// One round's rewrite of a function.
#[derive(Default)]
struct Rewrite {
    /// Each split allocation's parts and their allocations, made but not
    /// yet placed.
    splits: HMap<Value, Split>,
    /// Each load through a split allocation: the part loads it becomes,
    /// made but not yet placed, and whether it is rebuilt whole.
    loads: HMap<Ptr<Operation>, LoadSplit>,
    /// The ops that go: the GEPs and extractions the split replaces, the
    /// bitcasts and GEPs a fold replaces, and the split allocations and
    /// their loads.
    erased: HashSet<Ptr<Operation>>,
    /// The values that go, by the value each read of one reads instead.
    replaced: HashMap<Value, Value>,
}

/// A split allocation.
struct Split {
    parts: Vec<Part>,
    allocations: Vec<Value>,
}

/// A load through a split allocation.
struct LoadSplit {
    /// Each part loaded, beside the value it loads into, by part.
    parts: Vec<(usize, Value)>,
    /// Whether some user reads the whole value, which the part loads then
    /// rebuild.
    whole: bool,
}

impl Rewrite {
    fn is_empty(&self) -> bool {
        self.splits.is_empty() && self.erased.is_empty()
    }

    /// Plan the split of `allocation` into `parts`: one allocation per
    /// part, each GEP replaced by its part's, and each load's part loads.
    fn split(
        &mut self,
        ctx: &mut Context,
        rewriter: &mut PatternRewriter<'_>,
        census: &Census<'_>,
        allocation: Value,
        parts: Vec<Part>,
    ) -> Result<()> {
        let at = defining(allocation)?;
        let name = match at.deref(ctx).loc() {
            Location::Named { name, .. } => Some(name.clone()),
            _ => None,
        };
        let mut allocations = Vec::with_capacity(parts.len());
        for part in &parts {
            let pointer = Ty::kgen_pointer(part.ty.clone(), AddressSpaceSlot::GENERIC);
            let ty = import_type(ctx, &pointer)?;
            let made = StackAllocationOp::new(ctx, ty).get_operation();
            allocations.push(rewriter.define_unspanned(ctx, at, made));
            if let Some(name) = &name {
                let child_loc = Box::new(made.deref(ctx).loc().clone());
                made.deref_mut(ctx).set_loc(Location::Named {
                    name: format!("{name}.{}", part.label),
                    child_loc,
                });
            }
        }
        for (user, used) in census.uses_of(ctx, allocation) {
            let at = match used {
                PointerUse::StructGep { index } => usize::try_from(index).ok(),
                PointerUse::ArrayGep { index } => census
                    .constant(ctx, index)
                    .and_then(|at| usize::try_from(at).ok()),
                PointerUse::Load => {
                    let split =
                        self.load_split(ctx, rewriter, census, user, &parts, &allocations)?;
                    self.loads.insert(user, split);
                    None
                }
                _ => None,
            };
            if let Some(part) = at.and_then(|at| allocations.get(at)) {
                self.erased.insert(user);
                self.replaced.insert(result(ctx, user), *part);
            }
        }
        self.splits.insert(allocation, Split { parts, allocations });
        Ok(())
    }

    /// The loads the load `load` through a split allocation becomes: one
    /// per part an extraction reads, which replaces the extraction, and
    /// every part's when any other user reads the whole value.
    fn load_split(
        &mut self,
        ctx: &mut Context,
        rewriter: &mut PatternRewriter<'_>,
        census: &Census<'_>,
        load: Ptr<Operation>,
        parts: &[Part],
        allocations: &[Value],
    ) -> Result<LoadSplit> {
        let mut loaded: Vec<(usize, Value)> = Vec::new();
        let mut part_load = |ctx: &mut Context, at: usize| -> Result<Value> {
            if let Some((_, value)) = loaded.iter().find(|(part, _)| *part == at) {
                return Ok(*value);
            }
            let ty = import_type(ctx, &parts[at].ty)?;
            let made = LoadOp::new(ctx, allocations[at], ty).get_operation();
            let value = rewriter.define_unspanned(ctx, load, made);
            loaded.push((at, value));
            Ok(value)
        };
        let mut whole = false;
        for (user, used) in census.uses_of(ctx, result(ctx, load)) {
            let extracted = match &used {
                PointerUse::Field { name } => parts.iter().position(
                    |part| matches!(&part.extract, Extract::Field(field) if field == name),
                ),
                PointerUse::Element { index } => {
                    census.element_index(ctx, index.as_ref()).and_then(|index| {
                        parts.iter().position(
                            |part| matches!(part.extract, Extract::Element(at) if at == index),
                        )
                    })
                }
                _ => None,
            };
            match extracted {
                Some(at) => {
                    let value = part_load(ctx, at)?;
                    self.erased.insert(user);
                    self.replaced.insert(result(ctx, user), value);
                }
                None => whole = true,
            }
        }
        if whole {
            for at in 0..parts.len() {
                part_load(ctx, at)?;
            }
        }
        loaded.sort_unstable_by_key(|&(at, _)| at);
        Ok(LoadSplit {
            parts: loaded,
            whole,
        })
    }

    /// Plan the fold of each bitcast of `allocation` that round trips back
    /// to it (upstream's `foldRoundTrips`).
    fn fold_round_trips(&mut self, ctx: &Context, census: &Census<'_>, allocation: Value) {
        let Some(slot) = census.ty(ctx, allocation) else {
            return;
        };
        let puns: Vec<Ptr<Operation>> = census
            .uses_of(ctx, allocation)
            .into_iter()
            .filter_map(|(user, used)| {
                (matches!(used, PointerUse::Bitcast)
                    && census.round_trips(ctx, result(ctx, user), &slot))
                .then_some(user)
            })
            .collect();
        for pun in puns {
            self.rewrite_round_trip(ctx, census, result(ctx, pun), allocation, &slot);
            self.erased.insert(pun);
        }
    }

    /// Point the round trip from `pointer` at `target`, of pointer type
    /// `slot`: each bitcast and GEP along it goes, and each address of
    /// `target`'s type is `target` (upstream's `rewriteRoundTrip`).
    fn rewrite_round_trip(
        &mut self,
        ctx: &Context,
        census: &Census<'_>,
        pointer: Value,
        target: Value,
        slot: &Ty,
    ) {
        if census.returns_to(ctx, pointer, slot) {
            self.replaced.insert(pointer, target);
            return;
        }
        for (user, used) in census.uses_of(ctx, pointer) {
            if let PointerUse::Bitcast
            | PointerUse::StructGep { .. }
            | PointerUse::ArrayGep { .. } = used
            {
                self.rewrite_round_trip(ctx, census, result(ctx, user), target, slot);
                self.erased.insert(user);
            }
        }
        if census.addresses_alike(ctx, pointer, slot) {
            self.replaced.insert(pointer, target);
        }
    }

    /// Rewrite the function as planned, walking the ops `census` found in
    /// preorder.
    fn apply(
        mut self,
        ctx: &mut Context,
        rewriter: &mut PatternRewriter<'_>,
        census: &Census<'_>,
    ) -> Result<()> {
        for &op in &census.ops {
            if Operation::is_op::<StackAllocationOp>(op, ctx) {
                if let Some(split) = self.splits.get(&result(ctx, op)) {
                    for part in &split.allocations {
                        defining(*part)?.insert_before(ctx, op);
                    }
                    self.erased.insert(op);
                }
            } else if Operation::is_op::<StackAllocLifetimeStartOp>(op, ctx)
                || Operation::is_op::<StackAllocLifetimeEndOp>(op, ctx)
            {
                self.split_marker(ctx, op);
            } else if Operation::is_op::<StoreOp>(op, ctx) {
                self.split_store(ctx, rewriter, op)?;
            } else if let Some(load) = self.loads.get(&op) {
                for (_, value) in &load.parts {
                    defining(*value)?.insert_before(ctx, op);
                }
                if load.whole {
                    let values = load.parts.iter().map(|(_, value)| *value).collect();
                    let loaded = result(ctx, op);
                    let ty = loaded.get_type(ctx);
                    let array = census
                        .ty(ctx, loaded)
                        .is_some_and(|ty| matches!(ty.kind(), TyKind::PopArray { .. }));
                    let made = if array {
                        ArrayCreateOp::new(ctx, values, ty).get_operation()
                    } else {
                        StructCreateOp::new(ctx, values, ty).get_operation()
                    };
                    made.insert_before(ctx, op);
                    rewriter.replace_result(ctx, op, loaded, made);
                }
                self.erased.insert(op);
            }
        }
        for (&from, &to) in &self.replaced {
            let mut to = to;
            for _ in 0..self.replaced.len() {
                match self.replaced.get(&to) {
                    Some(next) => to = *next,
                    None => break,
                }
            }
            from.replace_all_uses_with(ctx, &to);
        }
        let mut erased: Vec<Ptr<Operation>> = self.erased.into_iter().collect();
        erased.sort_unstable_by_key(|op| std::cmp::Reverse(census.order.get(op).copied()));
        for op in erased {
            Operation::erase(op, ctx);
        }
        timing::count("sroa_lowered_allocations", self.splits.len() as u64);
        Ok(())
    }

    /// Name each part of a split allocation in the lifetime marker `op`,
    /// in order, in place of the allocation, as upstream's `SROA` replaces
    /// the operand.
    fn split_marker(&self, ctx: &mut Context, op: Ptr<Operation>) {
        let values = operands(ctx, op);
        if !values.iter().any(|value| self.splits.contains_key(value)) {
            return;
        }
        let parts: Vec<Value> = values
            .iter()
            .flat_map(|value| {
                self.splits
                    .get(value)
                    .map_or_else(|| vec![*value], |split| split.allocations.clone())
            })
            .collect();
        let made = if Operation::is_op::<StackAllocLifetimeStartOp>(op, ctx) {
            StackAllocLifetimeStartOp::new(ctx, parts).get_operation()
        } else {
            StackAllocLifetimeEndOp::new(ctx, parts).get_operation()
        };
        let location = op.deref(ctx).loc().clone();
        made.deref_mut(ctx).set_loc(location);
        made.insert_before(ctx, op);
        Operation::erase(op, ctx);
    }

    /// Store each part of the value the store `op` stores to a split
    /// allocation through that part's allocation.
    fn split_store(
        &self,
        ctx: &mut Context,
        rewriter: &mut PatternRewriter<'_>,
        op: Ptr<Operation>,
    ) -> Result<()> {
        let [value, pointer] = operands(ctx, op)[..] else {
            return Ok(());
        };
        let Some(split) = self.splits.get(&pointer) else {
            return Ok(());
        };
        let location = op.deref(ctx).loc().clone();
        for (part, allocation) in split.parts.iter().zip(&split.allocations) {
            let made = extraction(ctx, part, value)?;
            let element = rewriter.define_unspanned(ctx, op, made);
            made.insert_before(ctx, op);
            let store = StoreOp::new(ctx, element, *allocation).get_operation();
            store.deref_mut(ctx).set_loc(location.clone());
            store.insert_before(ctx, op);
        }
        Operation::erase(op, ctx);
        Ok(())
    }
}

/// The extraction of `part` of the whole `value`, unplaced.
fn extraction(ctx: &mut Context, part: &Part, value: Value) -> Result<Ptr<Operation>> {
    let ty = import_type(ctx, &part.ty)?;
    Ok(match &part.extract {
        Extract::Field(field) => FieldGetOp::new(ctx, value, field, ty).get_operation(),
        Extract::Element(index) => {
            let index = import_constant(ctx, &Const::Int(*index), IndexType::get(ctx).into())?;
            if part.array {
                ArrayGetOp::new(ctx, value, index, ty).get_operation()
            } else {
                StructExtractOp::new(ctx, value, index, ty).get_operation()
            }
        }
    })
}
