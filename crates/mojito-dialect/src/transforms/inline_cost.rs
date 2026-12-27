//! The inliners' price of a callee over a `kgen.func` or a
//! `kgen.generator`: upstream's `KGEN::getNumOperations`
//! (`InliningUtils.cpp`), calibrated against the pin.
//!
//! It walks a body's ops and asks `crate::inline_cost` the price of each
//! fact they state. Each fact the price reads has an op-level reading:
//!
//! - a register the body reads is a value with a use;
//! - a `kgen.source_loc`'s tuple, and a `mojito.field_get` of it, is
//!   located, so a field read of it costs nothing;
//! - an allocation is a `pop.stack_allocation` other than an error slot,
//!   which `mojito.body` and each `lit.try` name by register; one
//!   addressing a zero-size array of references, with each pointer
//!   conversion or bitcast of it, is an empty list's;
//! - a result slot is a `kgen.call`'s `byref_result` operand, beside the
//!   value its first `pop.load` reads;
//! - an in-place result is a `kgen.call`'s value, or its result slot's,
//!   whose type is not register-passable, but in the arms of an `hlcf.if`
//!   on a raising call's flag;
//! - an owned temporary is the source of a pointer conversion an owned
//!   operand of a call is.
//!
//! A `kgen.func` is priced elaborated, as `automatic-inline` reads it, and
//! a `kgen.generator` before elaboration, as `inline-parametric` reads it,
//! upstream's `AutomaticInline` meeting only the one and
//! `InlineParametric` only the other. Before elaboration a body returning a
//! value costs one less, a `kgen.param_assert` on a condition still naming
//! a parameter one, and a register-passable owned operand its temporary,
//! a call through a witness or a method included.
//!
//! A generator `inline-parametric` spliced into in the same run is priced
//! with the records of those splices ([`FreshSplice`], [`fresh_splice`]):
//! the pin's `InlineParametric` measures such a body as its splices left
//! it, uncleaned until the round's `SROA`, `Mem2Reg`, and `Canonicalizer`
//! run.
//! The pass keeps the records itself, over the values of the bodies it
//! rewrites, for the run alone. A record's value is only ever compared and
//! looked up, never dereferenced: it may name a value a later step of the
//! run erased.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};

use pliron::basic_block::BasicBlock;
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::op_cast;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_checked::declarations::Signature as DeclaredSignature;
use mojito_symbol::symbol::is_initializer_symbol;
use mojito_types::param_expr::ParamId;
use mojito_types::types::{Ty, is_symbolic, referenced_binders};

use super::callees::Callees;
use super::trivial_types::TrivialTypes;
use crate::attr_type_walker::{AttrPart, attribute_parts};
use crate::call_bindings::{
    owned_method_operand_positions, owned_operand_positions, owned_signature_operand_positions,
    owned_witness_operand_positions,
};
use crate::export::value_register;
use crate::hlcf::interfaces::parent_node;
use crate::hlcf::ops::{
    BreakOp, ComptimeForBreakOp, ComptimeForContinueOp, ComptimeForOp, ComptimeIfOp,
    ComptimeYieldOp, ContinueOp, IfElifCondYieldOp, IfOp, LoopOp, MatchCompleteOp, MatchNextOp,
    MatchOp, ReturnOp, YieldOp,
};
use crate::inline_cost::{
    COMPTIME_FOR_ITERATIONS, FreshSplice, LIFETIME_END_COST, LIFETIME_START_COST, NOT_COST,
    NULL_REFERENCE, RAISING_CALL_COST, SpliceFacts, SymbolicReads, TRY_COST, closed_condition,
    constant_key, empty_reference_array, exits_cost, fresh_surcharge, is_address, open_condition,
    owned_temporary_cost, returns_value, struct_create_cost, verifier_assert,
};
use crate::kgen::aggregate::{StructCreateOp, StructExtractOp};
use crate::kgen::call::{CallIndirectOp, CallOp, CallOpInterface, CallParamOp, RaiseEdgeInterface};
use crate::kgen::comptime::ParamAssertOp;
use crate::kgen::constant::{ParamConstantOp, SourceLocOp, export_const, export_constant};
use crate::kgen::memory::StructGepOp;
use crate::kgen::ops::{FuncOp, GeneratorOp, Signature};
use crate::kgen::pog::OptionalType;
use crate::lit::ops::{ErrorReturnOp, TryOp};
use crate::lit::pointer::RefToPointerOp;
use crate::mojito::aggregate::FieldGetOp;
use crate::mojito::call::{CallMethodOp, name_of, spread_position};
use crate::mojito::memory::PointerConvertOp;
use crate::mojito::scalar::NotOp;
use crate::mojito::{ATTR_KEY_MOJITO_BODY, BodyAttr};
use crate::pop::memory::{
    LoadOp, PointerBitcastOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp,
    StackAllocationOp, StoreOp,
};
use crate::rewriter::{arguments, error_slots, operands, region_block, region_blocks, results};
use crate::value::Const;

/// The cost of the `kgen.func` or `kgen.generator` `function`.
///
/// A `kgen.func` is priced once elaborated and a `kgen.generator` before
/// elaboration: what its ops cost, each reached `continue`, and its exits
/// ([`exits_cost`]), less one for a generator returning a value
/// ([`returns_value`]). A generator is priced with `fresh`, the records of
/// the splices into it since its last `mem-2-reg` ([`fresh_splice`]): what
/// they cost beyond its ops ([`fresh_surcharge`]), each closed `comptime
/// assert` one, and nothing for a variable whose address only a splice
/// took and dropped, nor for a register-passable initializer result a
/// splice built, nor for the loads and stores through either.
///
/// # Errors
///
/// An op that is no function op, a function the module's callees do not
/// declare, a call op of another dialect, and a type or constant export
/// refuses.
pub fn inline_cost(
    ctx: &Context,
    function: Ptr<Operation>,
    types: &TrivialTypes,
    callees: &Callees,
    fresh: &[FreshSplice<Value>],
) -> Result<usize> {
    let elaborated = Operation::is_op::<FuncOp>(function, ctx);
    if !elaborated && !Operation::is_op::<GeneratorOp>(function, ctx) {
        return input_err_noloc!("a price is a `kgen.func`'s or a `kgen.generator`'s");
    }
    let symbol = Signature::of(ctx, function)?.symbol;
    let Some(callee) = callees.callee(ctx, &symbol)? else {
        return input_err_noloc!("`{symbol}` has no declaration to price it by");
    };
    let signature = DeclaredSignature::of(Some(&callee.declaration));
    let body = region_block(ctx, function, 0);
    let pricing = Pricing::new(ctx, (types, callees), elaborated);
    let fresh = if elaborated { &[][..] } else { fresh };
    let facts = pricing.body_facts(function, body, (!fresh.is_empty()).then_some((fresh, None)))?;
    let error_returns = error_returns(ctx, body);
    let mut walk = ContinueWalk {
        ctx,
        frames: Vec::new(),
        weight: 1,
        back_edges: 0,
    };
    walk.region(body);
    let value_offset = usize::from(!elaborated && returns_value(signature));
    Ok((fresh_surcharge(fresh)
        + pricing.block_cost(body, &facts, &mut BTreeSet::new())?
        + walk.back_edges
        + exits_cost(
            signature.raises(),
            !signature.ret_ty().is_none_type(),
            error_returns,
            single_raise_exits(ctx, body),
        ))
    .saturating_sub(value_offset))
}

/// What a splice of a generator binds, read by [`fresh_splice`].
pub struct SplicedCallee<'a> {
    /// The generator spliced.
    pub template: Ptr<Operation>,
    /// The instance of `template` the splice clones: `template` itself for
    /// a call binding nothing.
    pub instance: Ptr<Operation>,
    /// The records of the splices into `instance` since its last
    /// `mem-2-reg`, over its values.
    pub records: &'a [FreshSplice<Value>],
    /// Each entry of `instance` taking an address, beside the caller's
    /// value holding that address and whether it is an initializer's `out
    /// self`.
    pub addresses: &'a [(Value, Value, bool)],
    /// Whether the call's value is `None`: the callee returns nothing, or
    /// initializes the call's result slot.
    pub returns_none: bool,
    /// The type of the register-passable initializer result the splice
    /// builds, if it builds one.
    pub register_result: Option<TypeHandle>,
}

/// The record of a splice of `spliced` into a caller by
/// `inline-parametric`.
///
/// `inner` holds the records of the callee's own fresh splices read into
/// the caller's values, which the record keeps beside its own
/// (`crate::inline_cost::fresh_splice`).
///
/// It touches each address the callee loads or stores through, and drops
/// each other one it takes; a value the callee computes and stores through
/// a parameter's address other than its `out self` costs one more, and
/// rebinding the generator's compile-time parameters
/// ([`SymbolicReads::rebinds`]) more still. It records whether the spliced
/// code leaves an operation the price counts, beside the storage and
/// traffic of a register-passable initializer result, whether that result
/// stays a `!kgen.struct`, and the constants the code holds.
///
/// # Errors
///
/// A type, constant, or op that does not export, and a function the
/// module's callees do not declare.
pub fn fresh_splice(
    ctx: &Context,
    spliced: &SplicedCallee<'_>,
    inner: &[FreshSplice<Value>],
    (types, callees): (&TrivialTypes, &Callees),
) -> Result<FreshSplice<Value>> {
    let SplicedCallee {
        template,
        instance,
        records,
        addresses,
        returns_none,
        register_result,
    } = *spliced;
    let body = region_block(ctx, instance, 0);
    let entries = arguments(ctx, body);
    let mut aliases: HashMap<Value, Value> = addresses
        .iter()
        .map(|(entry, _, _)| (*entry, *entry))
        .collect();
    let mut accessed = HashSet::new();
    let mut computed_writes = 0;
    pointer_traffic(ctx, body, &mut aliases, &mut |op, value, root| {
        accessed.insert(root);
        if Operation::is_op::<StoreOp>(op, ctx)
            && op.deref(ctx).get_operand(1) == value
            && !entries.contains(&op.deref(ctx).get_operand(0))
            && addresses
                .iter()
                .any(|(entry, _, out)| *entry == root && !out)
        {
            computed_writes += 1;
        }
    });
    let (touched, dropped): (Vec<_>, Vec<_>) = addresses
        .iter()
        .partition(|(entry, _, _)| accessed.contains(entry));
    let held = |bound: Vec<&(Value, Value, bool)>| -> Vec<Value> {
        bound.into_iter().map(|(_, held, _)| *held).collect()
    };
    let out = addresses.iter().find(|(_, _, out)| *out);
    let out_self = out
        .and_then(|(entry, _, _)| entries.iter().position(|value| value == entry))
        .and_then(|at| {
            arguments(ctx, region_block(ctx, template, 0))
                .get(at)
                .copied()
        });
    let result_storage = out.filter(|_| register_result.is_some());
    let pricing = Pricing::new(ctx, (types, callees), false);
    let mut constants = Vec::new();
    for op in nested(ctx, body) {
        if let Some(constant) = Operation::get_op::<ParamConstantOp>(op, ctx) {
            constants.push(pricing.constant_key(constant)?);
        }
    }
    let own = SpliceFacts {
        touched: held(touched),
        dropped: held(dropped),
        result_storage: result_storage.map(|(_, held, _)| *held),
        rebinds: pricing.binder_rebinds(template, out_self)?,
        computed_writes,
        returns_none,
        leaves_operation: pricing.leaves_operation(
            instance,
            records,
            result_storage.map(|(entry, _, _)| *entry),
        )?,
        opaque_result: match register_result {
            Some(ty) => !types.type_decl_info().flattened_singleton(ctx, ty)?,
            None => false,
        },
        constants,
    };
    Ok(crate::inline_cost::fresh_splice(own, inner))
}

/// Whether `op` converts or bitcasts a pointer: its result is its operand's
/// address.
pub(crate) fn is_pointer_conversion(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<PointerConvertOp>(op, ctx)
        || Operation::is_op::<RefToPointerOp>(op, ctx)
        || Operation::is_op::<PointerBitcastOp>(op, ctx)
}

/// What the price reads of the module beside the body.
struct Pricing<'a> {
    ctx: &'a Context,
    types: &'a TrivialTypes,
    callees: &'a Callees,
    /// Whether the body is a `kgen.func`'s, priced once elaborated.
    elaborated: bool,
    /// Each type exported so far.
    exported: RefCell<HashMap<TypeHandle, Ty>>,
}

impl<'a> Pricing<'a> {
    fn new(
        ctx: &'a Context,
        (types, callees): (&'a TrivialTypes, &'a Callees),
        elaborated: bool,
    ) -> Self {
        Self {
            ctx,
            types,
            callees,
            elaborated,
            exported: RefCell::default(),
        }
    }

    /// Whether `function`'s body, spliced, holds an op the price counts
    /// beside the storage and traffic of `out_self`, its entry for a
    /// register-passable initializer result, and of its own fresh splices'
    /// (`records`) register results, priced fresh before elaboration.
    fn leaves_operation(
        &self,
        function: Ptr<Operation>,
        records: &[FreshSplice<Value>],
        out_self: Option<Value>,
    ) -> Result<bool> {
        let body = region_block(self.ctx, function, 0);
        let facts = self.body_facts(function, body, Some((records, out_self)))?;
        Ok(self.block_cost(body, &facts, &mut BTreeSet::new())? > 0)
    }

    /// What the pin's splice of `function`, a generator, holds for
    /// rebinding its compile-time parameters ([`SymbolicReads::rebinds`]),
    /// building an initializer's result, through `out_self`, its `out self`
    /// entry, or as the value it returns, only reading the values it holds.
    fn binder_rebinds(&self, function: Ptr<Operation>, out_self: Option<Value>) -> Result<usize> {
        let ctx = self.ctx;
        let body = region_block(ctx, function, 0);
        let mut built: HashMap<Value, Value> = out_self.iter().map(|out| (*out, *out)).collect();
        if is_initializer_symbol(&Signature::of(ctx, function)?.symbol) {
            built.extend(created_results(ctx, body).map(|created| (created, created)));
        }
        result_uses(ctx, body, &mut built, &mut HashSet::new());
        let entries = arguments(ctx, body);
        let mut symbolic = Vec::new();
        for entry in &entries {
            if Some(*entry) != out_self && is_symbolic(&self.export(entry.get_type(ctx))?) {
                symbolic.push(*entry);
            }
        }
        let mut reads = SymbolicReads::of(symbolic);
        self.symbolic_reads(body, (&entries, &built), &mut reads)?;
        Ok(reads.rebinds())
    }

    /// Record in `reads` what the ops of `block` and their regions read of
    /// values typed over the generator's compile-time parameters, its
    /// `entries` beside it; an access through `built`, the initializer
    /// result and its addresses, only names what it reads.
    fn symbolic_reads(
        &self,
        block: Ptr<BasicBlock>,
        (entries, built): (&[Value], &HashMap<Value, Value>),
        reads: &mut SymbolicReads<Value>,
    ) -> Result<()> {
        let ctx = self.ctx;
        for op in body_ops(ctx, block) {
            let read = operands(ctx, op);
            let derived = derived_address(ctx, op);
            let builds = match derived {
                Some((_, base)) => built.contains_key(&base),
                None if Operation::is_op::<StructCreateOp>(op, ctx) => {
                    built.contains_key(&op.deref(ctx).get_result(0))
                }
                None => {
                    Operation::is_op::<StoreOp>(op, ctx)
                        && built.contains_key(&op.deref(ctx).get_operand(1))
                }
            };
            self.named_binders(&read, built, &mut reads.binders)?;
            self.carried_binders(op, &mut reads.binders)?;
            if let Some((dest, base)) = derived
                && let Some(&entry) = reads.entries.get(&base)
            {
                reads.entries.insert(dest, entry);
            } else if !builds {
                let params: Vec<Value> = read
                    .iter()
                    .filter_map(|value| reads.entries.get(value).copied())
                    .collect();
                reads.read_params.extend(params);
            }
            for region in region_blocks(ctx, op) {
                self.symbolic_reads(region, (entries, built), reads)?;
            }
        }
        let Some(terminator) = block.deref(ctx).get_terminator(ctx) else {
            return Ok(());
        };
        let returned = operands(ctx, terminator);
        self.named_binders(&returned, built, &mut reads.binders)?;
        if Operation::is_op::<ReturnOp>(terminator, ctx) {
            for value in returned {
                if !entries.contains(&value)
                    && !built.contains_key(&value)
                    && is_symbolic(&self.export(value.get_type(ctx))?)
                {
                    reads.computed_result = true;
                }
            }
        }
        Ok(())
    }

    /// Add to `binders` the binders the type of each of `values` but
    /// `built`'s names.
    fn named_binders(
        &self,
        values: &[Value],
        built: &HashMap<Value, Value>,
        binders: &mut BTreeSet<ParamId>,
    ) -> Result<()> {
        for value in values.iter().filter(|value| !built.contains_key(value)) {
            binders.extend(referenced_binders(&self.export(value.get_type(self.ctx))?));
        }
        Ok(())
    }

    /// Add to `binders` the binders the compile-time values `op` carries
    /// name: a constant's, a compile-time condition's, and a fast-math
    /// flag's.
    ///
    /// A call's bracket arguments are types, no attribute the spliced body
    /// reads, and stay out ([`SymbolicReads::binders`]).
    fn carried_binders(&self, op: Ptr<Operation>, binders: &mut BTreeSet<ParamId>) -> Result<()> {
        for part in attribute_parts(self.ctx, self.types.params(), op)? {
            if let AttrPart::Constant(Const::Param(value)) = part
                && !value.is_closed()
            {
                binders.extend(value.free_parameters().into_iter().map(|param| param.id));
            }
        }
        Ok(())
    }

    /// The key the price counts the constant `constant` by.
    fn constant_key(&self, constant: ParamConstantOp) -> Result<String> {
        let Some(constant) = constant.constant(self.ctx) else {
            return input_err_noloc!("a `kgen.param_constant` holds its value");
        };
        let k = export_constant(self.ctx, self.types.params(), &constant)?;
        Ok(constant_key(&k))
    }

    /// What the non-terminator ops of `block` and their regions cost, beside
    /// `facts` and `constants`, the constant values counted so far in its
    /// scope.
    fn block_cost(
        &self,
        block: Ptr<BasicBlock>,
        facts: &BodyFacts,
        constants: &mut BTreeSet<String>,
    ) -> Result<usize> {
        let mut cost = 0;
        for op in body_ops(self.ctx, block) {
            cost += self.own_cost(op, facts, constants)?
                + self.raise_edge_cost(op, facts)
                + self.owned_temporaries_cost(op, facts)?
                + self.regions_cost(op, facts, constants)?;
        }
        Ok(cost)
    }

    /// What `op` itself costs, beside its regions.
    fn own_cost(
        &self,
        op: Ptr<Operation>,
        facts: &BodyFacts,
        constants: &mut BTreeSet<String>,
    ) -> Result<usize> {
        let ctx = self.ctx;
        let result = || op.deref(ctx).get_result(0);
        let operand = |index: usize| op.deref(ctx).get_operand(index);
        let markers = |each: usize| {
            each * usize::from(operands(ctx, op).iter().any(|value| facts.priced(*value)))
        };
        Ok(if Operation::is_op::<StackAllocationOp>(op, ctx) {
            let dest = result();
            if facts.register_results.contains(&dest)
                || facts.result_slots.contains_key(&dest)
                || facts.untouched.contains(&dest)
            {
                0
            } else if facts.allocations.contains(&dest) {
                1
            } else if Some(dest) == facts.own_error_slot {
                0
            } else if facts.empty_lists.contains(&dest) {
                usize::from(constants.insert(NULL_REFERENCE.to_owned()))
            } else {
                1
            }
        } else if Operation::is_op::<StructGepOp>(op, ctx) {
            usize::from(!facts.register_results.contains(&result()))
        } else if Operation::is_op::<LoadOp>(op, ctx) {
            let pointer = operand(0);
            usize::from(
                !(facts.register_results.contains(&pointer)
                    || facts.result_slots.contains_key(&pointer)
                    || facts.untouched.contains(&pointer)),
            )
        } else if Operation::is_op::<StackAllocLifetimeStartOp>(op, ctx) {
            markers(LIFETIME_START_COST)
        } else if Operation::is_op::<StackAllocLifetimeEndOp>(op, ctx) {
            markers(LIFETIME_END_COST)
        } else if Operation::is_op::<StoreOp>(op, ctx) {
            let (value, pointer) = (operand(0), operand(1));
            usize::from(
                !facts.register_results.contains(&pointer)
                    && !facts.untouched.contains(&pointer)
                    && !facts.empty_lists.contains(&pointer)
                    && !((facts.error_slots.contains(&pointer)
                        || facts.owned_temporaries.contains(&pointer))
                        && facts.in_place.contains(&value)),
            )
        } else if let Some(constant) = Operation::get_op::<ParamConstantOp>(op, ctx) {
            usize::from(constants.insert(self.constant_key(constant)?))
        } else if Operation::is_op::<NotOp>(op, ctx) {
            NOT_COST
        } else if Operation::is_op::<StructCreateOp>(op, ctx) {
            let ty = self.export(result().get_type(ctx))?;
            let flattened = self.flattened_singleton(result())?;
            struct_create_cost(&ty, flattened)
        } else if Operation::is_op::<FieldGetOp>(op, ctx) {
            let base = operand(0);
            usize::from(!self.flattened_singleton(base)? && !facts.located.contains(&base))
        } else if Operation::is_op::<StructExtractOp>(op, ctx) {
            usize::from(!facts.located.contains(&operand(0)))
        } else if Operation::is_op::<SourceLocOp>(op, ctx)
            || Operation::is_op::<PointerConvertOp>(op, ctx)
            || Operation::is_op::<RefToPointerOp>(op, ctx)
            || Operation::is_op::<PointerBitcastOp>(op, ctx)
            || Operation::is_op::<MatchOp>(op, ctx)
        {
            0
        } else if Operation::is_op::<ParamAssertOp>(op, ctx) {
            usize::from(!self.elaborated && self.counted_assert(op, facts.fresh)?)
        } else if Operation::is_op::<ComptimeIfOp>(op, ctx) {
            1 + (0..op.deref(ctx).num_regions())
                .map(|index| arm_exit_cost(ctx, region_block(ctx, op, index)))
                .sum::<usize>()
        } else if Operation::is_op::<ComptimeForOp>(op, ctx) {
            1
        } else if Operation::is_op::<TryOp>(op, ctx) {
            TRY_COST
        } else if Operation::is_op::<IfOp>(op, ctx) {
            let regions = op.deref(ctx).num_regions();
            let arms = std::iter::once(0)
                .chain(std::iter::once(1))
                .chain((3..regions).step_by(2));
            1 + (regions - 2) / 2
                + arms
                    .map(|index| arm_exit_cost(ctx, region_block(ctx, op, index)))
                    .sum::<usize>()
        } else {
            1
        })
    }

    /// What the regions of `op` cost: a `hlcf.comptime_for`'s body, its
    /// terminator included, [`COMPTIME_FOR_ITERATIONS`] times, and each arm
    /// of a `hlcf.comptime_if` and part of a `hlcf.comptime_for` a scope of
    /// its own for constants, as the folder materializes them there.
    fn regions_cost(
        &self,
        op: Ptr<Operation>,
        facts: &BodyFacts,
        constants: &mut BTreeSet<String>,
    ) -> Result<usize> {
        let ctx = self.ctx;
        let regions = op.deref(ctx).num_regions();
        if Operation::is_op::<ComptimeForOp>(op, ctx) {
            let (body, orelse) = (region_block(ctx, op, 0), region_block(ctx, op, 1));
            return Ok(COMPTIME_FOR_ITERATIONS
                * (self.block_cost(body, facts, &mut BTreeSet::new())?
                    + arm_exit_cost(ctx, body))
                + self.block_cost(orelse, facts, &mut BTreeSet::new())?);
        }
        let scoped = Operation::is_op::<ComptimeIfOp>(op, ctx);
        let mut cost = 0;
        for block in (0..regions).filter_map(|index| region_head(ctx, op, index)) {
            cost += if scoped {
                self.block_cost(block, facts, &mut BTreeSet::new())?
            } else {
                self.block_cost(block, facts, constants)?
            };
        }
        Ok(cost)
    }

    /// What `op` costs for its raise edge, beyond its call and the `if` on
    /// its flag: [`RAISING_CALL_COST`], and one more when the body reads its
    /// result, the value its result slot holds for a call passing one.
    fn raise_edge_cost(&self, op: Ptr<Operation>, facts: &BodyFacts) -> usize {
        let ctx = self.ctx;
        let dynamic = Operation::get_op_dyn(op, ctx);
        let Some(call) = op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref()) else {
            return 0;
        };
        let Some(flag) = call.raise_flag(ctx) else {
            return 0;
        };
        let slot_value = call
            .call_operands(ctx)
            .and_then(|operands| operands.result_slot)
            .and_then(|slot| facts.result_value(slot));
        let read = results(ctx, op)
            .into_iter()
            .chain(slot_value)
            .any(|result| result != flag && result.is_used(ctx));
        RAISING_CALL_COST + usize::from(read)
    }

    /// Whether the `kgen.param_assert` `op` costs one before elaboration:
    /// its condition still names a parameter ([`open_condition`]), or, in a
    /// `fresh` body, is closed ([`closed_condition`]), which only the
    /// canonicalizer erases; and it stands for no `pop` operation's verifier
    /// ([`verifier_assert`]).
    fn counted_assert(&self, op: Ptr<Operation>, fresh: bool) -> Result<bool> {
        let (ctx, params) = (self.ctx, self.types.params());
        let Some((assert, cond)) = Operation::get_op::<ParamAssertOp>(op, ctx)
            .and_then(|assert| assert.cond(ctx).map(|cond| (assert, cond)))
        else {
            return input_err_noloc!("a `kgen.param_assert` carries its condition");
        };
        let value = export_const(ctx, params, &cond)?;
        let message = assert
            .message(ctx)
            .map(|message| export_constant(ctx, params, &message))
            .transpose()?;
        Ok(
            (fresh && closed_condition(&value) || open_condition(&value))
                && !verifier_assert(message.as_ref()),
        )
    }

    /// What the temporaries upstream's caller materializes for the owned
    /// operands of `op` cost: nothing for a register-passable one once
    /// elaborated, which `LowerArgConventions` passes as the value.
    fn owned_temporaries_cost(&self, op: Ptr<Operation>, facts: &BodyFacts) -> Result<usize> {
        let mut cost = 0;
        for operand in self.owned_operands(op)? {
            let ty = self.export(operand.get_type(self.ctx))?;
            cost += owned_temporary_cost(
                Some(&ty),
                self.elaborated && self.register_passable(operand)?,
                facts.in_place.contains(&operand),
            );
        }
        Ok(cost)
    }

    /// Each operand the call `op` passes to an owned (`var`) parameter,
    /// receiver, or keyword collector; none for any other op.
    fn owned_operands(&self, op: Ptr<Operation>) -> Result<Vec<Value>> {
        let ctx = self.ctx;
        let dynamic = Operation::get_op_dyn(op, ctx);
        let Some(edge) = op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref()) else {
            return Ok(Vec::new());
        };
        let Some(split) = edge.call_operands(ctx) else {
            return Ok(Vec::new());
        };
        let mut arguments = split.arguments;
        let positions = if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
            let Some(callee) = call.callee(ctx) else {
                return Ok(Vec::new());
            };
            let spread = call.gap(ctx).and_then(|gap| spread_position(&gap.spread));
            match self.callees.callee(ctx, &callee.symbol)? {
                Some(callee) => {
                    owned_operand_positions(&callee.declaration, arguments.len(), spread)
                }
                // A package callee, which a generator's module holds no op
                // for, is declared beside the program's own.
                None => match self.types.module().declaration(ctx, &callee.symbol)? {
                    Some(declaration) => {
                        owned_operand_positions(declaration, arguments.len(), spread)
                    }
                    None => return Ok(Vec::new()),
                },
            }
        } else if let Some(call) = Operation::get_op::<CallIndirectOp>(op, ctx) {
            let contract = match call.gap(ctx).map(|gap| gap.instantiated_contract) {
                Some(OptionalType::Some(ty)) => ty,
                _ => match split.leading {
                    Some(callee) => callee.get_type(ctx),
                    None => return Ok(Vec::new()),
                },
            };
            owned_signature_operand_positions(&self.export(contract)?, arguments.len())
        } else if let Some(gap) =
            Operation::get_op::<CallMethodOp>(op, ctx).and_then(|call| call.gap(ctx))
        {
            let (Some(method), Some(receiver), None) = (
                name_of(&gap.resolved),
                split.leading,
                spread_position(&gap.spread),
            ) else {
                return Ok(Vec::new());
            };
            let bound = gap.refined_bound.export();
            let count = arguments.len();
            arguments.insert(0, receiver);
            owned_method_operand_positions(
                &method,
                &self.export(receiver.get_type(ctx))?,
                bound.as_ref().map(|bound| bound.traits.as_slice()),
                count,
                self.types.declarations(),
            )
        } else if let Some((witness, gap)) = Operation::get_op::<CallParamOp>(op, ctx)
            .and_then(|call| call.callee(ctx).zip(call.gap(ctx)))
        {
            if spread_position(&gap.spread).is_some() {
                return Ok(Vec::new());
            }
            let count = arguments.len();
            arguments.splice(0..0, split.leading);
            owned_witness_operand_positions(
                (&witness.trait_symbol, &witness.witness_name),
                split.leading.is_some(),
                count,
                self.types.declarations(),
            )
        } else {
            return Ok(Vec::new());
        };
        Ok(positions
            .into_iter()
            .filter_map(|position| arguments.get(position).copied())
            .collect())
    }

    /// What the price reads of `function`'s body `body` beside its ops,
    /// `fresh` holding, for a body priced with its fresh splices, their
    /// records and the entry of a register-passable initializer result the
    /// body builds itself.
    fn body_facts(
        &self,
        function: Ptr<Operation>,
        body: Ptr<BasicBlock>,
        fresh: Option<(&[FreshSplice<Value>], Option<Value>)>,
    ) -> Result<BodyFacts> {
        let ctx = self.ctx;
        let named_slots = error_slots(ctx, function);
        let own_slot = function
            .deref(ctx)
            .attributes
            .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
            .and_then(|body| body.error_slot.register());
        let mut facts = BodyFacts {
            fresh: fresh.is_some(),
            ..BodyFacts::default()
        };
        let mut conversions = HashMap::new();
        let mut owned_addresses = Vec::new();
        for op in nested(ctx, body) {
            let op_results = results(ctx, op);
            let operand = |index: usize| op.deref(ctx).get_operand(index);
            let located = Operation::is_op::<SourceLocOp>(op, ctx)
                || (Operation::is_op::<FieldGetOp>(op, ctx) && facts.located.contains(&operand(0)));
            if located {
                facts.located.extend(op_results.iter().copied());
            }
            if Operation::is_op::<StackAllocationOp>(op, ctx) {
                let dest = op_results[0];
                let slot = value_register(ctx, dest)
                    .ok()
                    .filter(|reg| named_slots.contains(reg));
                if let Some(reg) = slot {
                    facts.error_slots.insert(dest);
                    if Some(reg) == own_slot {
                        facts.own_error_slot = Some(dest);
                    }
                } else if empty_reference_array(&self.export(dest.get_type(ctx))?) {
                    facts.empty_lists.insert(dest);
                } else {
                    facts.allocations.insert(dest);
                }
            } else if is_pointer_conversion(ctx, op) {
                let (dest, source) = (op_results[0], operand(0));
                if facts.empty_lists.contains(&source) {
                    facts.empty_lists.insert(dest);
                }
                if !Operation::is_op::<PointerBitcastOp>(op, ctx) {
                    conversions.insert(dest, source);
                }
            }
            if let Some(call) = Operation::get_op::<CallOp>(op, ctx)
                && let Some(slot) = call
                    .call_operands(ctx)
                    .and_then(|operands| operands.result_slot)
            {
                facts.result_slots.entry(slot).or_insert(None);
            } else if Operation::is_op::<LoadOp>(op, ctx)
                && let Some(value) = facts.result_slots.get_mut(&operand(0))
            {
                value.get_or_insert(op_results[0]);
            }
            for owned in self.owned_operands(op)? {
                if is_address(&self.export(owned.get_type(ctx))?) {
                    owned_addresses.push(owned);
                }
            }
        }
        facts.owned_temporaries = owned_addresses
            .into_iter()
            .filter_map(|operand| conversions.get(&operand).copied())
            .collect();
        self.in_place_results(body, &mut facts)?;
        if let Some((records, out_self)) = fresh {
            untouched_slots(ctx, body, records, &mut facts);
            register_results(ctx, body, (records, out_self), &mut facts);
        }
        Ok(facts)
    }

    /// Add to `facts` the value of each `kgen.call` of `block` and its
    /// regions whose type is not register-passable, except in a raising
    /// call's error region: upstream's call takes such a result's storage
    /// as its `ByRefResult` argument. A call passing its result slot has the
    /// value the slot holds as its value.
    fn in_place_results(&self, block: Ptr<BasicBlock>, facts: &mut BodyFacts) -> Result<()> {
        let ctx = self.ctx;
        let mut flags = HashSet::new();
        for op in body_ops(ctx, block) {
            if let Some(call) = Operation::get_op::<CallOp>(op, ctx) {
                let value = match call.call_operands(ctx).and_then(|split| split.result_slot) {
                    Some(slot) => facts.result_value(slot),
                    None => call.value_result(ctx),
                };
                if let Some(value) = value
                    && !self.register_passable(value)?
                {
                    facts.in_place.insert(value);
                }
            }
            if Operation::is_op::<IfOp>(op, ctx) && flags.contains(&op.deref(ctx).get_operand(0)) {
                continue;
            }
            let dynamic = Operation::get_op_dyn(op, ctx);
            if let Some(flag) = op_cast::<dyn RaiseEdgeInterface>(dynamic.as_ref())
                .and_then(|call| call.raise_flag(ctx))
            {
                flags.insert(flag);
            }
            for index in 0..op.deref(ctx).num_regions() {
                if let Some(region) = region_head(ctx, op, index) {
                    self.in_place_results(region, facts)?;
                }
            }
        }
        Ok(())
    }

    /// The [`Ty`] `ty` stands for.
    /// Whether `value` is its one field once `LowerLIT` has run
    /// ([`TypeDeclInfo::flattened_singleton`](crate::lit::type_decl_info::TypeDeclInfo::flattened_singleton)).
    fn flattened_singleton(&self, value: Value) -> Result<bool> {
        let info = self.types.type_decl_info();
        info.flattened_singleton(self.ctx, value.get_type(self.ctx))
    }

    /// Whether `value` is passed in registers.
    fn register_passable(&self, value: Value) -> Result<bool> {
        let info = self.types.type_decl_info();
        info.register_passable(self.ctx, value.get_type(self.ctx))
    }

    fn export(&self, ty: TypeHandle) -> Result<Ty> {
        if let Some(exported) = self.exported.borrow().get(&ty) {
            return Ok(exported.clone());
        }
        let exported = self.types.export(self.ctx, ty)?;
        self.exported.borrow_mut().insert(ty, exported.clone());
        Ok(exported)
    }
}

/// What the price reads of a body beside its ops ([the module docs](self)).
#[derive(Default)]
struct BodyFacts {
    /// A `kgen.source_loc`'s values and the field reads of them.
    located: HashSet<Value>,
    /// The allocations but the error slots and the empty lists' arrays.
    allocations: HashSet<Value>,
    /// The addresses of the zero-size arrays empty `VariadicList`s are
    /// built over.
    empty_lists: HashSet<Value>,
    /// The function's and each `lit.try` handler's error slot.
    error_slots: HashSet<Value>,
    /// The function's own error slot, upstream's error argument.
    own_error_slot: Option<Value>,
    /// The results a call returns in memory.
    in_place: HashSet<Value>,
    /// Each result slot a call passes, by the value loaded from it.
    result_slots: HashMap<Value, Option<Value>>,
    /// The temporaries an owned operand is stored into, whose address the
    /// call passes.
    owned_temporaries: HashSet<Value>,
    /// Whether the body is priced with its fresh splices.
    fresh: bool,
    /// The allocations no fresh splice touches, which a `mem-2-reg` would
    /// promote, and the pointer conversions of each ([`untouched_slots`]).
    untouched: HashSet<Value>,
    /// The allocations of a register-passable initializer result a fresh
    /// splice built, and the addresses into each ([`register_results`]).
    register_results: HashSet<Value>,
}

impl BodyFacts {
    /// Whether the allocation `value` is priced with its lifetime markers:
    /// a variable whose address escapes, upstream's `lit.var.decl`, but no
    /// untouched slot or register-passable initializer result.
    fn priced(&self, value: Value) -> bool {
        self.allocations.contains(&value)
            && !self.untouched.contains(&value)
            && !self.register_results.contains(&value)
            && !self.result_slots.contains_key(&value)
    }

    /// The value the result slot `slot` holds once its call returns.
    fn result_value(&self, slot: Value) -> Option<Value> {
        self.result_slots.get(&slot).copied().flatten()
    }
}

/// The walk counting each reached `continue`: the frames enclosing the
/// region being walked, innermost last, each the loop, `comptime for`, or
/// `match` it belongs to beside whether a reached terminator leaves it and
/// whether one resumes it, and how many times they count an op of that
/// region. A terminator's frame is the node it names (`getParentNode`).
struct ContinueWalk<'a> {
    ctx: &'a Context,
    frames: Vec<(Ptr<Operation>, bool, bool)>,
    weight: usize,
    back_edges: usize,
}

impl ContinueWalk<'_> {
    /// Walk `block`, a reached region's; returns whether its yield or elif
    /// condition's end is reached. A block's end is reached when each
    /// region op before it completes.
    fn region(&mut self, block: Ptr<BasicBlock>) -> bool {
        let ctx = self.ctx;
        if !body_ops(ctx, block)
            .into_iter()
            .all(|op| self.completes(op))
        {
            return false;
        }
        let Some(terminator) = block.deref(ctx).get_terminator(ctx) else {
            return false;
        };
        if let Some(resume) = region_exit(ctx, terminator) {
            let back_edge = Operation::is_op::<ContinueOp>(terminator, ctx)
                || Operation::is_op::<ComptimeForContinueOp>(terminator, ctx);
            if back_edge {
                self.back_edges += self.weight;
            }
            let node = parent_node(ctx, terminator);
            if let Some((_, left, resumed)) = self
                .frames
                .iter_mut()
                .rev()
                .find(|(frame, ..)| Some(*frame) == node)
            {
                *if resume { resumed } else { left } = true;
            }
        }
        Operation::is_op::<YieldOp>(terminator, ctx)
            || Operation::is_op::<ComptimeYieldOp>(terminator, ctx)
            || Operation::is_op::<IfElifCondYieldOp>(terminator, ctx)
    }

    /// Walk the reached `op`'s regions; returns whether control continues
    /// after it. An `hlcf.if` or `hlcf.comptime_if` completes when a reached
    /// arm yields, a loop when a reached `break` leaves it, and an
    /// `hlcf.match` when a reached case completes or its else region
    /// yields, a case reached when the one before it reaches
    /// `hlcf.match_next`.
    fn completes(&mut self, op: Ptr<Operation>) -> bool {
        let ctx = self.ctx;
        let block = |index| region_block(ctx, op, index);
        let regions = op.deref(ctx).num_regions();
        if Operation::is_op::<IfOp>(op, ctx) {
            let mut completes = self.region(block(0));
            let mut rest = true;
            for elif in (2..regions).step_by(2) {
                rest = rest && self.region(block(elif));
                completes |= rest && self.region(block(elif + 1));
            }
            (rest && self.region(block(1))) | completes
        } else if Operation::is_op::<ComptimeIfOp>(op, ctx) {
            (0..regions).fold(false, |completes, index| {
                self.region(block(index)) | completes
            })
        } else if Operation::is_op::<LoopOp>(op, ctx) {
            self.framed(op, block(0), false).0
        } else if Operation::is_op::<ComptimeForOp>(op, ctx) {
            self.framed(op, block(0), true).0
        } else if Operation::is_op::<MatchOp>(op, ctx) {
            let mut completes = false;
            for case in 1..regions {
                let (completed, next) = self.framed(op, block(case), false);
                completes |= completed;
                if !next {
                    return completes;
                }
            }
            self.region(block(0)) | completes
        } else {
            true
        }
    }

    /// Walk `block` under a fresh frame of `node`, a `comptime for`'s
    /// (`unrolled`) weighing each op [`COMPTIME_FOR_ITERATIONS`] times more;
    /// returns whether a reached terminator leaves it and whether one
    /// resumes it.
    fn framed(
        &mut self,
        node: Ptr<Operation>,
        block: Ptr<BasicBlock>,
        unrolled: bool,
    ) -> (bool, bool) {
        let weight = self.weight;
        if unrolled {
            self.weight *= COMPTIME_FOR_ITERATIONS;
        }
        self.frames.push((node, false, false));
        self.region(block);
        self.weight = weight;
        self.frames
            .pop()
            .map_or((false, false), |(_, left, resumed)| (left, resumed))
    }
}

/// The ops of `block` but its terminator.
fn body_ops(ctx: &Context, block: Ptr<BasicBlock>) -> Vec<Ptr<Operation>> {
    let terminator = block.deref(ctx).get_terminator(ctx);
    block
        .deref(ctx)
        .iter(ctx)
        .filter(|op| Some(*op) != terminator)
        .collect()
}

/// Every op in `block` and its regions, each before those in its own.
fn nested(ctx: &Context, block: Ptr<BasicBlock>) -> Vec<Ptr<Operation>> {
    let mut ops = Vec::new();
    for op in block.deref(ctx).iter(ctx) {
        ops.push(op);
        for region in crate::rewriter::region_blocks(ctx, op) {
            ops.extend(nested(ctx, region));
        }
    }
    ops
}

/// The block of region `index` of `op`, `None` for a region without one.
fn region_head(ctx: &Context, op: Ptr<Operation>, index: usize) -> Option<Ptr<BasicBlock>> {
    op.deref(ctx).get_region(index).deref(ctx).get_head()
}

/// The address `op` derives and the address it derives it from: a
/// `kgen.struct_gep`'s field address, or a pointer conversion or bitcast.
fn derived_address(ctx: &Context, op: Ptr<Operation>) -> Option<(Value, Value)> {
    (Operation::is_op::<StructGepOp>(op, ctx) || is_pointer_conversion(ctx, op))
        .then(|| (op.deref(ctx).get_result(0), op.deref(ctx).get_operand(0)))
}

/// Add to `aliases`, mapping each address of `block` and its regions to the
/// address it converts, a value `aliases` already holds, each pointer
/// conversion or bitcast of one, and call `access` with each other op
/// reading one, the value it reads, and the address that converts.
fn pointer_traffic(
    ctx: &Context,
    block: Ptr<BasicBlock>,
    aliases: &mut HashMap<Value, Value>,
    access: &mut dyn FnMut(Ptr<Operation>, Value, Value),
) {
    for op in body_ops(ctx, block) {
        if is_pointer_conversion(ctx, op) {
            if let Some(&root) = aliases.get(&op.deref(ctx).get_operand(0)) {
                aliases.insert(op.deref(ctx).get_result(0), root);
            }
        } else {
            for value in operands(ctx, op) {
                if let Some(&root) = aliases.get(&value) {
                    access(op, value, root);
                }
            }
        }
        for region in region_blocks(ctx, op) {
            pointer_traffic(ctx, region, aliases, access);
        }
    }
}

/// Each value `body`, an initializer's, returns that a `kgen.struct_create`
/// builds: its `out self`, when it is passed no slot for it.
fn created_results(ctx: &Context, body: Ptr<BasicBlock>) -> impl Iterator<Item = Value> {
    let mut read = Vec::new();
    terminator_reads(ctx, body, &mut read);
    read.into_iter().filter(|value| {
        value
            .defining_op()
            .is_some_and(|op| Operation::is_op::<StructCreateOp>(op, ctx))
    })
}

/// Add to `roots`, mapping each address of `block` and its regions to the
/// allocation it addresses, a value `roots` already holds, each field
/// address and pointer conversion or bitcast of one, and to `escaped` each
/// allocation an op reads an address of other than to load or store
/// through it.
fn result_uses(
    ctx: &Context,
    block: Ptr<BasicBlock>,
    roots: &mut HashMap<Value, Value>,
    escaped: &mut HashSet<Value>,
) {
    for op in body_ops(ctx, block) {
        if let Some((dest, base)) = derived_address(ctx, op)
            && let Some(&root) = roots.get(&base)
        {
            roots.insert(dest, root);
        } else {
            for value in operands(ctx, op) {
                let Some(&root) = roots.get(&value) else {
                    continue;
                };
                let through = if Operation::is_op::<LoadOp>(op, ctx) {
                    op.deref(ctx).get_operand(0) == value
                } else if Operation::is_op::<StoreOp>(op, ctx) {
                    op.deref(ctx).get_operand(1) == value
                } else {
                    Operation::is_op::<StackAllocLifetimeStartOp>(op, ctx)
                        || Operation::is_op::<StackAllocLifetimeEndOp>(op, ctx)
                };
                if !through {
                    escaped.insert(root);
                }
            }
        }
        for region in region_blocks(ctx, op) {
            result_uses(ctx, region, roots, escaped);
        }
    }
}

/// Add to `out` every value a terminator of `block` or its regions reads.
fn terminator_reads(ctx: &Context, block: Ptr<BasicBlock>, out: &mut Vec<Value>) {
    if let Some(terminator) = block.deref(ctx).get_terminator(ctx) {
        out.extend(operands(ctx, terminator));
    }
    for op in body_ops(ctx, block) {
        for region in region_blocks(ctx, op) {
            terminator_reads(ctx, region, out);
        }
    }
}

/// Set [`BodyFacts::untouched`] to each allocation of `body` that a
/// `mem-2-reg` would promote, every use a whole load or store through it or
/// a pointer conversion of it, whose address a fresh splice dropped
/// ([`FreshSplice::dropped`]) and none touches ([`FreshSplice::touched`]),
/// with each conversion of it.
///
/// Such a variable is one whose address the body passed to a callee its
/// splice then dropped. The pin's uncleaned splice holds neither the
/// variable nor its traffic: `var s = x; nop(s)` over a `nodebug` `nop(mut
/// a: Float64)` that is `pass` costs what `return x` costs there.
fn untouched_slots(
    ctx: &Context,
    body: Ptr<BasicBlock>,
    records: &[FreshSplice<Value>],
    facts: &mut BodyFacts,
) {
    let mut aliases: HashMap<Value, Value> = facts
        .allocations
        .iter()
        .map(|&allocation| (allocation, allocation))
        .collect();
    let mut escaped: Vec<Value> = records
        .iter()
        .flat_map(|splice| splice.touched.iter().copied())
        .collect();
    pointer_traffic(ctx, body, &mut aliases, &mut |op, value, root| {
        let whole = Operation::is_op::<LoadOp>(op, ctx)
            || Operation::is_op::<StackAllocLifetimeStartOp>(op, ctx)
            || Operation::is_op::<StackAllocLifetimeEndOp>(op, ctx)
            || (Operation::is_op::<StoreOp>(op, ctx) && op.deref(ctx).get_operand(1) == value);
        if !whole {
            escaped.push(root);
        }
    });
    terminator_reads(ctx, body, &mut escaped);
    let roots = |values: &mut dyn Iterator<Item = Value>| -> HashSet<Value> {
        values
            .filter_map(|value| aliases.get(&value).copied())
            .collect()
    };
    let escaped = roots(&mut escaped.into_iter());
    let dropped = roots(
        &mut records
            .iter()
            .flat_map(|splice| splice.dropped.iter().copied()),
    );
    facts.untouched = aliases
        .iter()
        .filter(|(_, root)| dropped.contains(root) && !escaped.contains(root))
        .map(|(&value, _)| value)
        .collect();
}

/// Set [`BodyFacts::register_results`] to each allocation of `body` holding
/// a register-passable initializer result a fresh splice built
/// ([`FreshSplice::register_results`]), and `out_self`, the entry of such a
/// result the body itself builds, and each address into either, when the
/// body only loads and stores through those addresses.
///
/// Upstream builds such a result as the value its initializer returns, so
/// the pin's uncleaned splice holds neither the storage nor its traffic.
/// An address the body passes on keeps its storage priced.
fn register_results(
    ctx: &Context,
    body: Ptr<BasicBlock>,
    (records, out_self): (&[FreshSplice<Value>], Option<Value>),
    facts: &mut BodyFacts,
) {
    let mut roots: HashMap<Value, Value> = records
        .iter()
        .flat_map(|splice| splice.register_results.iter().copied())
        .chain(out_self)
        .map(|value| (value, value))
        .collect();
    let mut escaped = HashSet::new();
    result_uses(ctx, body, &mut roots, &mut escaped);
    let mut terminators = Vec::new();
    terminator_reads(ctx, body, &mut terminators);
    escaped.extend(
        terminators
            .iter()
            .filter_map(|value| roots.get(value).copied()),
    );
    facts.register_results = roots
        .into_iter()
        .filter(|(_, root)| !escaped.contains(root))
        .map(|(value, _)| value)
        .collect();
}

/// Whether the terminator `terminator` resumes the frame it names (a
/// `continue`, `comptime_for_continue`, or `match_next`) or leaves it;
/// `None` for one naming no frame.
fn region_exit(ctx: &Context, terminator: Ptr<Operation>) -> Option<bool> {
    if Operation::is_op::<ContinueOp>(terminator, ctx)
        || Operation::is_op::<ComptimeForContinueOp>(terminator, ctx)
        || Operation::is_op::<MatchNextOp>(terminator, ctx)
    {
        Some(true)
    } else if Operation::is_op::<BreakOp>(terminator, ctx)
        || Operation::is_op::<ComptimeForBreakOp>(terminator, ctx)
        || Operation::is_op::<MatchCompleteOp>(terminator, ctx)
    {
        Some(false)
    } else {
        None
    }
}

/// What the terminator ending `arm`, an arm of an `hlcf.if` or
/// `hlcf.comptime_if` or a `hlcf.comptime_for`'s body, costs: none for a
/// raise out of the function or a `continue`, which the price counts
/// apart, else one.
fn arm_exit_cost(ctx: &Context, arm: Ptr<BasicBlock>) -> usize {
    arm.deref(ctx).get_terminator(ctx).map_or(1, |terminator| {
        usize::from(
            !(Operation::is_op::<ErrorReturnOp>(terminator, ctx)
                || Operation::is_op::<ContinueOp>(terminator, ctx)
                || Operation::is_op::<ComptimeForContinueOp>(terminator, ctx)),
        )
    })
}

/// How many raises out of the function, `lit.error_return`s, `block` and
/// its regions hold.
fn error_returns(ctx: &Context, block: Ptr<BasicBlock>) -> usize {
    nested(ctx, block)
        .into_iter()
        .filter(|op| Operation::is_op::<ErrorReturnOp>(*op, ctx))
        .count()
}

/// How many raises out of the function end an arm of a two-armed
/// `hlcf.if` of `body`'s own block whose other arm yields, the `if` holding
/// no other ([`exits_cost`]).
fn single_raise_exits(ctx: &Context, body: Ptr<BasicBlock>) -> usize {
    body_ops(ctx, body)
        .into_iter()
        .filter(|op| {
            if !Operation::is_op::<IfOp>(*op, ctx) || op.deref(ctx).num_regions() != 2 {
                return false;
            }
            let (then, orelse) = (region_block(ctx, *op, 0), region_block(ctx, *op, 1));
            let ends = |block: Ptr<BasicBlock>| block.deref(ctx).get_terminator(ctx);
            let raises = |terminator: Option<Ptr<Operation>>| {
                terminator.is_some_and(|op| Operation::is_op::<ErrorReturnOp>(op, ctx))
            };
            let yields = |terminator: Option<Ptr<Operation>>| {
                terminator.is_some_and(|op| Operation::is_op::<YieldOp>(op, ctx))
            };
            ((raises(ends(then)) && yields(ends(orelse)))
                || (yields(ends(then)) && raises(ends(orelse))))
                && error_returns(ctx, then) + error_returns(ctx, orelse) == 1
        })
        .count()
}
