//! Upstream's `inlineRegion` (`lib/TransformUtils/InliningUtils.cpp`) with
//! `takeBody` false, which `AutomaticInline` splices a callee with, over a
//! `kgen.call` of a `kgen.func`.
//!
//! [`inline_region`] does what `CallOp::prepInline` and `inlineRegion` do:
//!
//! - it builds an `hlcf.loop` labeled `inlined_cf_scope` before the call,
//!   with the call's result type and no operands;
//! - it maps each argument of the callee's block to the call operand at
//!   its position, through an [`IrMapping`] seeded before any op is cloned,
//!   and clones each op of the block into the scope with
//!   [`clone_operation`], nested regions included;
//! - it walks the clone and rewrites each `hlcf.return`, at any depth, as
//!   an `hlcf.break` of the scope (`handleReturn`), and replaces the call by
//!   the scope's result. The splice is single-exit when one break leaves
//!   the scope and it ends the scope's body.
//!
//! [`fold_trivial_loop`] is upstream's `foldTrivialLoop`, which the caller
//! runs on a single-exit splice.
//!
//! The rest is what MIR's splice does beside upstream's, which the two
//! share where they can (`mojito_mir::mir::splice`):
//!
//! - an entry binds a call operand as MIR's `entry_bindings` decides: the
//!   operand itself, a pointer conversion of it, or a fresh allocation it is
//!   stored into, which the scope is bracketed by;
//! - an erased struct instance the call binds to an instance of the
//!   caller's is that instance throughout the clone, as `LowerLIT` makes
//!   both one `!kgen.struct` (`caller_instances`);
//! - each value the clone returns, and each value a region result it
//!   returns merges, takes the call's type;
//! - each clone's value, and each argument of a cloned block, is named after
//!   its callee register past the caller's last, and spans the call's
//!   result; each clone's own location is the callee's inlined at the call,
//!   or the call's for a `nodebug` or `builtin` callee; a `kgen.source_loc`
//!   gains the call's site, a `kgen.param_assert` is marked spliced, and a
//!   cloned `lit.try` names its handlers' slots after their clones;
//! - a value-less `hlcf.return` of a callee returning a value, the
//!   checker's unreachable fall-off, becomes `hlcf.unreachable`;
//! - a call passing its result slot gets a `None` constant for its value.
//!
//! A raise is MIR's, which upstream does not have: Mojito's
//! `lit.error_return` carries no flag (R3081), where upstream's has become
//! an `hlcf.return %true` that `handleReturn` breaks like any return. The
//! callee's error slot is the storage the call's raise edge writes, its
//! allocation and lifetime markers gone. When the call's error region, the
//! `hlcf.if` on its flag, follows it and leaves by its own raise alone,
//! each `lit.error_return` of the clone takes that region in place, a copy
//! with fresh values after the first; otherwise the scope carries the flag
//! after the value, each return breaking with `false` and each raise with
//! an `#interp.uninitmem` value and `true`, and a raise an earlier splice
//! placed inside a nested scope first leaves that scope by a flag of its
//! own, since a break from there would leave the nearer scope.
//!
//! The splice takes one of two modes ([`Splicing`]):
//!
//! - **Elaborated**, `automatic-inline`'s over `kgen.func` ops. A callee
//!   with compile-time parameters, a call passing compile-time registers,
//!   and a callee forwarding to removed arguments keep the call: no
//!   concrete program has one at the splice (`verify_concrete` refuses the
//!   first two, and the elaborator drops the third's forwards). The clones
//!   are numbered past every register the callee names.
//! - **Generator**, `inline-parametric`'s over `kgen.generator` ops, for a
//!   call the pass found binds nothing
//!   (`mojito_mir::mir::instantiation::binding_of`), or for a call binding
//!   the callee's own parameters, from the instance the pass built
//!   ([`Instance`]): the callee's declared parameters and the call's
//!   compile-time registers bind nothing in the clone, and what computed
//!   only those goes with the pass's sweep. An initializer's
//!   `out self` the call passes no slot for binds a fresh allocation of
//!   the caller's, as MIR's splice binds it: the scope is bracketed by its
//!   lifetime, and the call's value is a load of it past the scope, or
//!   past the call's error region when that stays. The clones are numbered
//!   past MIR's count of the callee's registers, which counts every one
//!   its own splices made, even one they dropped. The splice records
//!   itself for the price of the caller ([`InlinedScope::fresh`],
//!   `inline_cost::fresh_splice`), as MIR's records each splice before
//!   elaboration, holding each address the call binds to an address
//!   parameter at its root among the caller's pointer conversions, and
//!   the callee's own records read into the clones' values.
//!
//! In either mode a callee that removed arguments keeps the call, and so do
//! a raising callee called with no raise edge, which MIR's splices keep
//! too, and one whose error type is not the edge's.

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::UnitAttr;
use pliron::common_traits::Named;
use pliron::context::{Context, Ptr};
use pliron::irbuild::cloning::{IrMapping, clone_operation};
use pliron::irbuild::listener::DummyListener;
use pliron::irbuild::rewriter::IRRewriter;
use pliron::linked_list::ContainsLinkedList;
use pliron::location::{Location, Source};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::uniqued_any;
use pliron::value::Value;

use mojito_checked::declaration::InlineLevel;
use mojito_mir::mir::inline_cost::is_address;
use mojito_mir::mir::splice::{
    CallerInstances, EntryBinding, caller_instances, entry_bindings, stored_ty,
};
use mojito_mir::mir::{
    Const, FreshSplice, MirFunctionDeclaration, ParameterBinding, Signature as MirSignature,
    SourcePoint, entry_parameter_ty, parameter_bindings_of,
};
use mojito_types::types::{Ty, TyKind, erase_origins};
use std::collections::HashMap;

use super::callees::Callees;
use super::inline_cost::{SplicedCallee, fresh_splice};
use super::trivial_types::TrivialTypes;
use crate::fold::materialize_constant;
use crate::hlcf::interfaces::parent_node;
use crate::hlcf::ops::{
    BreakOp, ContinueOp, INLINED_CF_SCOPE, IfOp, LoopOp, ReturnOp, UnreachableOp, YieldOp, label,
    new_op, set_label,
};
use crate::import::{pointer_conversion, register_name};
use crate::kgen::call::{CallOp, CallOpInterface, RaiseEdgeInterface};
use crate::kgen::comptime::{ATTR_KEY_MOJITO_SPLICED, ParamAssertOp};
use crate::kgen::constant::SourceLocOp;
use crate::kgen::pog::OptionalNumber;
use crate::lit::ops::{ErrorReturnOp, TryOp, TryRaiseOp};
use crate::location::{inlined_location, location_span, value_location, without_origin};
use crate::mojito::constant::{
    ATTR_KEY_MOJITO_CALL_SITE, PayloadPoint, PayloadSite, SourceSitesAttr,
};
use crate::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_TRY_ERROR_SLOTS, BodyAttr, CalleeParams, PayloadParamId,
    TryErrorSlotsAttr,
};
use crate::pop::memory::{
    LoadOp, PointerBitcastOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp,
    StackAllocationOp, StoreOp,
};
use crate::pop::scalar::SelectOp;
use crate::rewriter::{
    any_register_bound, arguments, named_register_bound, nested_ops, operands, ops_after,
    region_block, region_blocks, remove_operands, results, terminator,
};
use crate::types::import_type;

/// The scope [`inline_region`] built in place of a call.
pub struct InlinedScope {
    /// The `hlcf.loop` labeled `inlined_cf_scope`.
    pub scope: Ptr<Operation>,
    /// Whether one break leaves the scope and it ends the scope's body, so
    /// the scope folds, as MIR's `fold_inlined_scopes` decides.
    pub single_exit: bool,
    /// The ops of the caller the splice erased beside the call: the call's
    /// error region and every op in it, which the clone's raises took in
    /// place or never reach. A walk over ops gathered before the splice
    /// skips them.
    pub erased: Vec<Ptr<Operation>>,
    /// The record of a generator splice, which the caller's price reads
    /// until its next `mem-2-reg` (`inline_cost::fresh_splice`); `None`
    /// for an elaborated one.
    pub fresh: Option<FreshSplice<Value>>,
}

/// Splice `callee`, the `kgen.func` `call` names, in place of `call`, as
/// upstream's `inlineRegion` does; `None`, the call kept, for a shape the
/// splice does not take (see [the module docs](self)).
///
/// `next` is the register the next value the splice makes is named after,
/// `None` in a module whose values have no names: the clones of the
/// callee's values are numbered from it, and it moves past them.
///
/// `slots` is, in a module whose values have no names, the register past
/// every one the caller's error slots name, `None` until the first splice
/// into the caller reads it from the caller: a cloned `lit.try`'s error
/// slots are numbered from it, and it moves past them, so a caller is read
/// once for all its splices.
///
/// `instance` is, for a call binding its callee's compile-time
/// parameters, the generator `callee` is an instance of and the instance's
/// declaration: the splice clones the instance, typed and bound as the
/// declaration says, and binds each call operand as the generator takes
/// it, as MIR's splice does.
///
/// # Errors
///
/// A type or declaration the module cannot export.
pub fn inline_region(
    ctx: &mut Context,
    (call, callee): (CallOp, Ptr<Operation>),
    (splicing, instance): (Splicing<'_>, Option<Instance<'_>>),
    (next, slots): (&mut Option<u32>, &mut Option<u32>),
    (types, callees): (&TrivialTypes, &Callees),
) -> Result<Option<InlinedScope>> {
    let Some(plan) = Splice::plan(
        ctx,
        call,
        (callee, instance),
        (*next, splicing),
        (types, callees),
    )?
    else {
        return Ok(None);
    };
    Ok(Some(plan.apply(ctx, (next, slots), (types, callees))?))
}

/// The generator a spliced instance binds, and the instance's declaration
/// ([`inline_region`]).
#[derive(Clone, Copy)]
pub struct Instance<'d> {
    pub template: Ptr<Operation>,
    pub declaration: &'d MirFunctionDeclaration,
}

/// Which inliner splices, and so what the splice binds
/// ([the module docs](self)).
#[derive(Clone, Copy)]
pub enum Splicing<'a> {
    /// `automatic-inline`'s, over a concrete callee.
    Elaborated,
    /// `inline-parametric`'s, over a generator the call binds nothing of,
    /// whose registers MIR counts `callee_registers`, beside what its
    /// record reads.
    Generator {
        callee_registers: u32,
        fresh: FreshContext<'a>,
    },
}

/// What the record of a generator splice reads beside the splice
/// ([`InlinedScope::fresh`]).
#[derive(Clone, Copy)]
pub struct FreshContext<'a> {
    /// The records of the splices into the callee since its last
    /// `mem-2-reg`, over the values of the op the splice clones.
    pub records: &'a [FreshSplice<Value>],
    /// The address each pointer conversion or bitcast of the caller
    /// converts, as the caller held them before the run spliced into it,
    /// by its value: a held address is recorded at its root.
    pub conversions: &'a HashMap<Value, Value>,
}

/// Upstream's `foldTrivialLoop`: move the body of `scope`, a loop its one
/// break ends, before it, and give its results the break's values.
pub fn fold_trivial_loop(ctx: &mut Context, scope: Ptr<Operation>) {
    let block = region_block(ctx, scope, 0);
    let term = terminator(ctx, block);
    let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
    for op in ops.into_iter().filter(|op| *op != term) {
        op.unlink(ctx);
        op.insert_before(ctx, scope);
    }
    let values: Vec<Value> = term.deref(ctx).operands().collect();
    for (result, value) in results(ctx, scope).into_iter().zip(values) {
        result.replace_all_uses_with(ctx, &value);
    }
    Operation::erase(scope, ctx);
}

/// What a call's value is once its callee is spliced.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Returned {
    /// What the callee returns.
    Value,
    /// `None`: the callee returns nothing, or initializes the call's result
    /// slot.
    None,
    /// The load of the allocation an initializer's `out self` binds, past
    /// the scope.
    Out,
}

/// One splice, decided before the IR changes.
struct Splice<'a> {
    call: Ptr<Operation>,
    callee: Ptr<Operation>,
    /// The generator `callee` is an instance of, `callee` itself but for an
    /// instance.
    template: Ptr<Operation>,
    symbol: String,
    inline: InlineLevel,
    block: Ptr<BasicBlock>,
    returned: Returned,
    returns_reference: bool,
    /// The call's value, and its MIR type.
    value: Option<(Value, Ty)>,
    /// How each argument of the callee's block binds, beside its type.
    bound: Vec<(Value, EntryBinding<Value>, Ty)>,
    instances: CallerInstances,
    /// The callee's error slot, the allocation defining it, and the storage
    /// the call's raise edge binds it to.
    error: Option<ErrorBinding>,
    /// The call's raise flag, when it has a raise edge.
    flag: Option<Value>,
    /// The call's error region, when each raise of the callee takes it in
    /// place.
    region: Option<ErrorRegion>,
    splicing: Splicing<'a>,
}

impl<'a> Splice<'a> {
    /// The splice of `callee` at `call`, or `None` when it keeps the call.
    fn plan(
        ctx: &Context,
        call: CallOp,
        (callee, instance): (Ptr<Operation>, Option<Instance<'_>>),
        (next, splicing): (Option<u32>, Splicing<'a>),
        (types, callees): (&TrivialTypes, &Callees),
    ) -> Result<Option<Self>> {
        let Some(symbol) = call.callee(ctx).map(|callee| callee.symbol) else {
            return Ok(None);
        };
        let Some(declared) = callees.callee(ctx, &symbol)? else {
            return Ok(None);
        };
        let declaration = instance.map_or(&declared.declaration, |instance| instance.declaration);
        let Some(operands) = call.call_operands(ctx) else {
            return Ok(None);
        };
        let body = callee
            .deref(ctx)
            .attributes
            .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
            .cloned();
        let error_slot = body.as_ref().and_then(|body| match body.error_slot {
            OptionalNumber::Some(slot) => Some(slot),
            OptionalNumber::Absent => None,
        });
        let elaborated = matches!(splicing, Splicing::Elaborated);
        if elaborated && (!declaration.param_decls.is_empty() || !operands.registers.is_empty())
            || body.is_some_and(|body| !body.removed_args.is_empty())
        {
            return Ok(None);
        }
        let block = region_block(ctx, callee, 0);
        let export = |value: Value| types.export(ctx, value.get_type(ctx));
        let entries = arguments(ctx, block);
        let entry_tys = entries
            .iter()
            .map(|entry| export(*entry))
            .collect::<Result<Vec<Ty>>>()?;
        let signature = MirSignature::of(Some(declaration));
        let error = match error_slot {
            None => None,
            Some(slot) => {
                let Some(storage) = operands.error_slot else {
                    return Ok(None);
                };
                let edge = export(storage)?;
                let edge = edge.kind().address_parts().map(|(element, _)| element);
                if signature.error_ty() != edge {
                    return Ok(None);
                }
                // The callee's own pipeline erases an allocation nothing
                // stores into, leaving no value to bind.
                slot_allocation(ctx, block, slot).map(|allocation| ErrorBinding {
                    allocation,
                    slot: allocation.deref(ctx).get_result(0),
                    storage,
                })
            }
        };
        let flag = call.raise_flag(ctx);
        let region = flag.and_then(|flag| raised_in_place(ctx, call.get_operation(), flag, block));
        // The call binds its operands as the generator takes them, which
        // an instance may take otherwise (an `Int` for a `T` read by
        // address).
        let (template_signature, template_tys) = match instance {
            Some(instance) => (
                MirSignature::of(Some(&declared.declaration)),
                arguments(ctx, region_block(ctx, instance.template, 0))
                    .into_iter()
                    .map(export)
                    .collect::<Result<Vec<Ty>>>()?,
            ),
            None => (signature, entry_tys.clone()),
        };
        let slot_tys: Vec<Option<Ty>> = (0..entries.len())
            .map(|slot| {
                template_signature.param_ty_with(slot, |slot| {
                    template_tys.get(slot).map(entry_parameter_ty).cloned()
                })
            })
            .collect();
        let mut bindings =
            parameter_bindings_of(template_signature, &slot_tys, types.declarations());
        let mut args = operands.arguments;
        match (operands.result_slot, bindings.last_mut()) {
            (Some(slot), Some(binding)) if *binding == ParameterBinding::Out => {
                *binding = ParameterBinding::Address;
                args.push(slot);
            }
            (Some(_), _) => return Ok(None),
            (None, _) => {}
        }
        let value = match call.value_result(ctx) {
            Some(value) => Some((value, export(value)?)),
            None => None,
        };
        let result_ty = value
            .as_ref()
            .filter(|_| operands.result_slot.is_none())
            .map(|(_, ty)| ty.clone());
        let mut returned = if operands.result_slot.is_some()
            || (!signature.returns_reference() && matches!(signature.ret_ty().kind(), TyKind::None))
        {
            Returned::None
        } else {
            Returned::Value
        };
        let operand_tys = args
            .iter()
            .map(|arg| export(*arg))
            .collect::<Result<Vec<Ty>>>()?;
        let mut concrete = operand_tys.iter();
        let mut bound: Vec<(Ty, Ty)> = bindings
            .iter()
            .zip(&entry_tys)
            .filter_map(|(binding, entry)| {
                let concrete = if *binding == ParameterBinding::Out {
                    result_ty.as_ref()
                } else {
                    concrete.next()
                };
                Some((stored_ty(entry), stored_ty(concrete?)))
            })
            .collect();
        if returned == Returned::Value
            && let Some(result_ty) = &result_ty
        {
            bound.push((stored_ty(&signature.ret_ty()), stored_ty(result_ty)));
        }
        let held = body_types(ctx, types, callee, &entries)?;
        let mut instances = caller_instances(&bound, |mentions| held.iter().any(mentions));
        let entry_tys: Vec<Ty> = entry_tys
            .iter()
            .map(|ty| retyped(&mut instances, ty))
            .collect();
        let typed_operands: Vec<(Value, Option<Ty>)> = args
            .iter()
            .copied()
            .zip(operand_tys.into_iter().map(Some))
            .collect();
        let optional_entries: Vec<Option<Ty>> = entry_tys.iter().cloned().map(Some).collect();
        let Some(bindings) = entry_bindings(&bindings, &optional_entries, &typed_operands) else {
            return Ok(None);
        };
        // An initializer's `out self` the call passes no slot for never
        // reaches a concrete call; a generator's call loads its value.
        if bindings.contains(&EntryBinding::Out) {
            if elaborated || result_ty.is_none() {
                return Ok(None);
            }
            returned = Returned::Out;
        }
        if (returned == Returned::Value && value.is_none())
            || (next.is_some() && entries.iter().any(|entry| entry.given_name(ctx).is_none()))
        {
            return Ok(None);
        }
        Ok(Some(Self {
            call: call.get_operation(),
            callee,
            template: instance.map_or(callee, |instance| instance.template),
            symbol,
            inline: declaration.inline,
            block,
            returned,
            returns_reference: signature.returns_reference(),
            value,
            bound: entries
                .into_iter()
                .zip(bindings)
                .zip(entry_tys)
                .map(|((entry, binding), ty)| (entry, binding, ty))
                .collect(),
            instances,
            error,
            flag,
            region,
            splicing,
        }))
    }

    /// Make the splice: the scope and the clones in it, the call's operands
    /// bound before it, and the call replaced by it.
    fn apply(
        mut self,
        ctx: &mut Context,
        (next, slots): (&mut Option<u32>, &mut Option<u32>),
        (types, callees): (&TrivialTypes, &Callees),
    ) -> Result<InlinedScope> {
        let base = *next;
        // A module for the lowering names the error slots alone: a cloned
        // `lit.try`'s are numbered past every register the caller names.
        let names = base.or_else(|| {
            let names = slots.or_else(|| {
                enclosing_function(ctx, self.call)
                    .map(|function| any_register_bound(ctx, function).unwrap_or(0))
            })?;
            *slots = Some(names + any_register_bound(ctx, self.callee).unwrap_or(0));
            Some(names)
        });
        if let Some(next) = next {
            *next += match self.splicing {
                Splicing::Elaborated => named_register_bound(ctx, self.callee).unwrap_or(0),
                Splicing::Generator {
                    callee_registers, ..
                } => callee_registers,
            };
        }
        let fresh = match self.splicing {
            Splicing::Elaborated => None,
            Splicing::Generator { fresh, .. } => Some(fresh),
        };
        // The address an operand holds, through the caller's conversions.
        let root = |mut value: Value| {
            while let Some(&source) = fresh.and_then(|fresh| fresh.conversions.get(&value)) {
                value = source;
            }
            value
        };
        let mut addresses = Vec::new();
        let at = CallSite::of(
            ctx,
            self.call,
            self.value.as_ref().map(|(value, _)| *value),
            base.is_some(),
        );
        let mut map = IrMapping::new();
        let mut stored = Vec::new();
        let mut out = None;
        for (entry, binding, entry_ty) in std::mem::take(&mut self.bound) {
            let name = base
                .zip(given_register(ctx, entry))
                .map(|(base, reg)| base + reg);
            let made = match binding {
                EntryBinding::Operand(operand) => {
                    if is_address(&entry_ty) {
                        addresses.push((entry, root(operand), false));
                    }
                    map.map_value(entry, operand);
                    continue;
                }
                EntryBinding::Converted(operand) => {
                    addresses.push((entry, root(operand), false));
                    let ty = import_type(ctx, &entry_ty)?;
                    let op = pointer_conversion(ctx, operand, ty);
                    at.place(ctx, op, vec![at.span.clone()]);
                    op.deref(ctx).get_result(0)
                }
                EntryBinding::Stored(operand) => {
                    let address = at.allocate(ctx, &entry_ty, name)?;
                    let operand_ty = types.export(ctx, operand.get_type(ctx))?;
                    let pointer = viewed_as(ctx, &at, (address, &entry_ty), &operand_ty, next)?;
                    let store = StoreOp::new(ctx, operand, pointer);
                    at.place(ctx, store.get_operation(), Vec::new());
                    stored.push(address);
                    addresses.push((entry, address, false));
                    map.map_value(entry, address);
                    continue;
                }
                EntryBinding::Out => {
                    let address = at.allocate(ctx, &entry_ty, name)?;
                    addresses.push((entry, address, true));
                    out = Some((address, entry_ty));
                    map.map_value(entry, address);
                    continue;
                }
            };
            name_value(ctx, made, name);
            map.map_value(entry, made);
        }
        // The view the call's value is loaded through is named before what
        // the exits make, as MIR's splice makes it before placing the body.
        let out = out
            .map(|(address, entry_ty)| self.out_load(ctx, (address, &entry_ty), next))
            .transpose()?;
        let carries_flag = self.flag.filter(|_| self.region.is_none());
        let mut result_types = Vec::new();
        let mut scope_spans = Vec::new();
        if let (Some((value, _)), Returned::Value) = (&self.value, self.returned) {
            result_types.push(value.get_type(ctx));
            scope_spans.push(at.value_span(ctx, *value));
        }
        if let Some(flag) = carries_flag {
            result_types.push(flag.get_type(ctx));
            scope_spans.push(at.value_span(ctx, flag));
        }
        let scope = LoopOp::new(
            ctx,
            Vec::new(),
            result_types,
            Some(INLINED_CF_SCOPE.to_string()),
        )
        .get_operation();
        at.place(ctx, scope, scope_spans);
        let scope_block = BasicBlock::new(ctx, None, Vec::new());
        scope_block.insert_at_front(scope.deref(ctx).get_region(0), ctx);
        let error = self.error.take();
        if let Some(error) = &error {
            map.map_value(error.slot, error.storage);
        }
        let ops: Vec<_> = self.block.deref(ctx).iter(ctx).collect();
        let mut emptied = Vec::new();
        for op in ops {
            if error.as_ref().is_some_and(|error| error.allocation == op) {
                continue;
            }
            let clone = clone_operation(
                op,
                ctx,
                &mut IRRewriter::<DummyListener>::default(),
                &mut map,
            );
            clone.insert_at_back(scope_block, ctx);
            for (original, made) in op_pairs(ctx, op, clone) {
                self.adapt(ctx, types, &at, (original, made), names)?;
                let slot = error.as_ref().map(|error| error.slot);
                if let Some(slot) = slot
                    && drop_slot(ctx, (original, made), slot)
                {
                    emptied.push(made);
                }
            }
        }
        for marker in emptied {
            Operation::erase(marker, ctx);
        }
        let record = match fresh {
            Some(fresh) => {
                let slot = error.as_ref().map(|error| error.slot);
                let inner: Vec<FreshSplice<Value>> = fresh
                    .records
                    .iter()
                    .map(|record| {
                        record.filter_map_registers(|value| {
                            (Some(value) != slot)
                                .then(|| map.lookup_value(value))
                                .flatten()
                        })
                    })
                    .collect();
                let register_result = self.value.as_ref().map(|(_, ty)| ty).filter(|ty| {
                    self.returned == Returned::Out && types.declarations().register_passable(ty)
                });
                let spliced = SplicedCallee {
                    template: self.template,
                    instance: self.callee,
                    records: fresh.records,
                    addresses: &addresses,
                    returns_none: self.returned == Returned::None,
                    register_result,
                };
                Some(fresh_splice(ctx, &spliced, &inner, (types, callees))?)
            }
            None => None,
        };
        if let (Returned::Value, Some((_, ty))) = (self.returned, &self.value) {
            self.retype_returned(ctx, types, scope_block, ty)?;
        }
        let mut exit = ScopeExit {
            returned: self.returned,
            value_ty: self.value.as_ref().map(|(value, _)| value.get_type(ctx)),
            flag_ty: carries_flag.map(|flag| flag.get_type(ctx)),
            raises: self.flag.is_some(),
            region: self.region.take(),
            placed: false,
            breaks: 0,
            ends_scope: false,
        };
        if let Some(flag_ty) = exit.flag_ty {
            lift_scoped_raises(ctx, &at, scope_block, flag_ty, next)?;
        }
        exit.rewrite_all(ctx, &at, scope_block, next)?;
        if !stored.is_empty() {
            let end = StackAllocLifetimeEndOp::new(ctx, stored).get_operation();
            at.place(ctx, end, Vec::new());
        }
        if let Some((value, _)) = self.value {
            match self.returned {
                Returned::Out => {
                    if let Some(load) = out {
                        // The initialized value is the call's on the normal
                        // path alone: past the call's error region.
                        let edge = carries_flag.and_then(|flag| {
                            ops_after(ctx, self.call).into_iter().find(|op| {
                                Operation::is_op::<IfOp>(*op, ctx)
                                    && operands(ctx, *op).first() == Some(&flag)
                            })
                        });
                        load.place(ctx, &at, value, edge);
                    }
                }
                Returned::Value => {
                    let result = scope.deref(ctx).get_result(0);
                    result.set_name(ctx, value.given_name(ctx));
                    value.replace_all_uses_with(ctx, &result);
                }
                Returned::None => {
                    let span = at.value_span(ctx, value);
                    let mut made = Vec::new();
                    let none = materialize_constant(
                        ctx,
                        &Const::None,
                        value.get_type(ctx),
                        &mut |_, op| made.push(op),
                    )?;
                    for op in made {
                        at.place(ctx, op, vec![span.clone()]);
                    }
                    none.set_name(ctx, value.given_name(ctx));
                    value.replace_all_uses_with(ctx, &none);
                }
            }
        }
        if let Some(flag) = carries_flag {
            let carried = results(ctx, scope).last().copied();
            if let Some(carried) = carried {
                carried.set_name(ctx, flag.given_name(ctx));
                flag.replace_all_uses_with(ctx, &carried);
            }
        }
        let mut erased = Vec::new();
        if let Some(region) = exit.region.take() {
            erased.push(region.edge);
            erased.extend(nested_ops(ctx, region.edge));
            Operation::erase(region.edge, ctx);
        }
        merge_callee_removals(ctx, self.call, self.callee);
        Operation::erase(self.call, ctx);
        Ok(InlinedScope {
            scope,
            single_exit: exit.breaks == 1 && exit.ends_scope,
            erased,
            fresh: record,
        })
    }

    /// The load of `address`, typed `address_ty`, the allocation an
    /// initializer's `out self` binds, as the call's value: through a
    /// `pop.pointer_bitcast` to the value's type, named after the next
    /// register, where the allocation's type spells it another way.
    fn out_load(
        &self,
        ctx: &mut Context,
        (address, address_ty): (Value, &Ty),
        next: &mut Option<u32>,
    ) -> Result<OutLoad> {
        let value_ty = match &self.value {
            Some((_, ty)) => ty.clone(),
            None => Ty::none(),
        };
        let view = match address_ty.kind() {
            TyKind::KgenPointer {
                element,
                address_space,
            } if *element != value_ty => {
                let viewed = Ty::kgen_pointer(value_ty, address_space.clone());
                let ty = import_type(ctx, &viewed)?;
                let op = PointerBitcastOp::new(ctx, address, ty).get_operation();
                name_value(ctx, op.deref(ctx).get_result(0), take_name(next));
                Some(op)
            }
            _ => None,
        };
        Ok(OutLoad {
            allocation: address,
            view,
        })
    }

    /// Name, locate, and retype `clone`, the clone of the callee's `op`, and
    /// the arguments of its blocks, as MIR's splice renumbers, relocates,
    /// and retypes the callee's body; `names` is the register the callee's
    /// first is renamed to.
    fn adapt(
        &mut self,
        ctx: &Context,
        types: &TrivialTypes,
        at: &CallSite,
        (op, clone): (Ptr<Operation>, Ptr<Operation>),
        names: Option<u32>,
    ) -> Result<()> {
        let pairs: Vec<(Value, Value)> = results(ctx, op)
            .into_iter()
            .zip(results(ctx, clone))
            .collect();
        for (original, made) in &pairs {
            self.rename(ctx, types, (*original, *made), names)?;
        }
        for (original, made) in region_blocks(ctx, op)
            .into_iter()
            .zip(region_blocks(ctx, clone))
        {
            let arguments: Vec<(Value, Value)> = arguments(ctx, original)
                .into_iter()
                .zip(arguments(ctx, made))
                .collect();
            for (original, made) in &arguments {
                self.rename(ctx, types, (*original, *made), names)?;
            }
            if at.fused {
                let location = if arguments.is_empty() {
                    Location::Unknown
                } else {
                    Location::Fused {
                        metadata: None,
                        locations: vec![at.span.clone(); arguments.len()],
                    }
                };
                made.deref_mut(ctx).set_loc(location);
            }
        }
        let location = clone.deref(ctx).loc().clone();
        let relocated = at.relocate(ctx, &location, (&self.symbol, self.inline), pairs.len());
        clone.deref_mut(ctx).set_loc(relocated);
        if Operation::is_op::<ParamAssertOp>(clone, ctx) {
            clone
                .deref_mut(ctx)
                .attributes
                .set(ATTR_KEY_MOJITO_SPLICED.clone(), UnitAttr::new());
        }
        if let Some(source) = Operation::get_op::<SourceLocOp>(clone, ctx)
            && let (Some(mut sites), Some(site)) = (source.sites(ctx), at.site.clone())
        {
            match self.inline {
                InlineLevel::NoDebug | InlineLevel::Builtin => sites.0 = vec![site],
                InlineLevel::Always | InlineLevel::Automatic | InlineLevel::Never => {
                    sites.0.push(site);
                }
            }
            clone.deref_mut(ctx).attributes.set(
                crate::mojito::constant::ATTR_KEY_MOJITO_SOURCE_SITES.clone(),
                sites,
            );
            // Upstream's inliner counts the op's `inlineCount` down by the
            // frame, whatever the level.
            let frames = source.inlined_frames(ctx).unwrap_or(0);
            source.set_inlined_frames(ctx, frames + 1);
        }
        if let (Some(names), Some(slots)) = (
            names,
            Operation::get_op::<TryOp>(clone, ctx).and_then(|clone| clone.error_slots(ctx)),
        ) {
            let renamed = TryErrorSlotsAttr(
                slots
                    .0
                    .into_iter()
                    .map(|slot| match slot {
                        OptionalNumber::Some(reg) => OptionalNumber::Some(names + reg),
                        OptionalNumber::Absent => OptionalNumber::Absent,
                    })
                    .collect(),
            );
            clone
                .deref_mut(ctx)
                .attributes
                .set(ATTR_KEY_MOJITO_TRY_ERROR_SLOTS.clone(), renamed);
        }
        Ok(())
    }

    /// Name `made`, the clone of the callee's `original`, after its register
    /// past `names`, and give it the caller's instances.
    fn rename(
        &mut self,
        ctx: &Context,
        types: &TrivialTypes,
        (original, made): (Value, Value),
        names: Option<u32>,
    ) -> Result<()> {
        let name = names
            .zip(given_register(ctx, original))
            .map(|(names, reg)| names + reg);
        name_value(ctx, made, name);
        if !self.instances.is_empty() {
            let exported = types.export(ctx, made.get_type(ctx))?;
            let retyped = self.instances.retyped(&exported);
            if retyped != exported {
                let ty = import_type(ctx, &retyped)?;
                made.set_type(ctx, ty);
            }
        }
        Ok(())
    }

    /// Give each value an `hlcf.return` of `scope`, the clone, returns, and
    /// each value a region result among them merges ([`carried_values`]),
    /// the call's type `ty`: every one when the callee returns a reference,
    /// and otherwise each whose type is `ty` with its origins erased, as
    /// MIR's `retype_returned` does.
    fn retype_returned(
        &self,
        ctx: &Context,
        types: &TrivialTypes,
        scope: Ptr<BasicBlock>,
        ty: &Ty,
    ) -> Result<()> {
        let mut values = Vec::new();
        for op in block_ops(ctx, scope) {
            if let Some(value) = Operation::get_op::<ReturnOp>(op, ctx).and_then(|op| op.value(ctx))
            {
                values.push(value);
            }
        }
        carried_values(ctx, scope, &mut values);
        let erased = erase_origins(ty);
        let imported = import_type(ctx, ty)?;
        for value in values {
            let own = types.export(ctx, value.get_type(ctx))?;
            if own != *ty && (self.returns_reference || erase_origins(&own) == erased) {
                value.set_type(ctx, imported);
            }
        }
        Ok(())
    }
}

/// The callee's error slot, bound to the storage the call's raise edge
/// writes.
struct ErrorBinding {
    /// The callee's `pop.stack_allocation` of the slot, which is not cloned.
    allocation: Ptr<Operation>,
    slot: Value,
    storage: Value,
}

/// The load of the allocation an initializer's `out self` binds, which the
/// call's value becomes, and the view of the allocation it loads through.
struct OutLoad {
    allocation: Value,
    /// The `pop.pointer_bitcast` to the value's type, not yet placed.
    view: Option<Ptr<Operation>>,
}

impl OutLoad {
    /// Load the call's `value` from the allocation, and end its lifetime,
    /// at the call: after `edge`, the call's error region, when it stays,
    /// else right before the call, past the scope. The load takes the
    /// value's name and uses.
    fn place(self, ctx: &mut Context, at: &CallSite, value: Value, edge: Option<Ptr<Operation>>) {
        let pointer = self
            .view
            .map_or(self.allocation, |view| view.deref(ctx).get_result(0));
        let load = LoadOp::new(ctx, pointer, value.get_type(ctx)).get_operation();
        let loaded = load.deref(ctx).get_result(0);
        loaded.set_name(ctx, value.given_name(ctx));
        let end = StackAllocLifetimeEndOp::new(ctx, vec![self.allocation]).get_operation();
        let mut placed = Vec::new();
        placed.extend(self.view.map(|view| (view, vec![at.span.clone()])));
        placed.push((load, vec![at.value_span(ctx, value)]));
        placed.push((end, Vec::new()));
        let mut previous = edge;
        for (op, spans) in placed {
            match previous {
                Some(before) => {
                    let location = at.located(at.own.clone(), spans);
                    op.deref_mut(ctx).set_loc(location);
                    op.insert_after(ctx, before);
                    previous = Some(op);
                }
                None => at.place(ctx, op, spans),
            }
        }
        value.replace_all_uses_with(ctx, &loaded);
    }
}

/// A call's error region a raise of the clone takes in place, MIR's
/// `PlacedRegion`: the `hlcf.if` on the call's flag, the then-block it
/// runs, and the lifetime markers between the call and it, which open the
/// region too.
struct ErrorRegion {
    edge: Ptr<Operation>,
    then: Ptr<BasicBlock>,
    markers: Vec<Ptr<Operation>>,
}

/// How the clone's exits leave the scope, MIR's `ReturnExit`.
struct ScopeExit {
    returned: Returned,
    /// The type of the call's value, which a raise's break carries
    /// uninitialized.
    value_ty: Option<TypeHandle>,
    /// The type of the call's raise flag, when the scope carries it after
    /// the value.
    flag_ty: Option<TypeHandle>,
    /// Whether the call has a raise edge, which a raise of the clone takes.
    raises: bool,
    region: Option<ErrorRegion>,
    /// Whether a raise took the region already, so the next takes a copy.
    placed: bool,
    breaks: usize,
    /// Whether the scope's own terminator became a break.
    ends_scope: bool,
}

impl ScopeExit {
    /// Rewrite each exit of `scope`, at any depth, as [`Self::rewrite`]
    /// does, in the order MIR's `break_returns` visits them: the regions of
    /// each op of a block, then the block's own terminator.
    fn rewrite_all(
        &mut self,
        ctx: &mut Context,
        at: &CallSite,
        scope: Ptr<BasicBlock>,
        next: &mut Option<u32>,
    ) -> Result<()> {
        let mut exits = Vec::new();
        block_exits(ctx, scope, &mut exits);
        let end = terminator(ctx, scope);
        for exit in exits {
            self.rewrite(ctx, at, (exit, exit == end), next)?;
        }
        Ok(())
    }

    /// Rewrite `term`, a terminator of the clone, as MIR's
    /// `ReturnExit::rewrite` does: a return breaks the scope, carrying the
    /// returned value when the scope has one, or is unreachable when it
    /// returns none there; a raise takes the call's error region in place,
    /// or breaks the scope with an uninitialized value; the flag follows
    /// when the scope carries it. Any other terminator stays.
    fn rewrite(
        &mut self,
        ctx: &mut Context,
        at: &CallSite,
        (term, ends_scope): (Ptr<Operation>, bool),
        next: &mut Option<u32>,
    ) -> Result<()> {
        let raised = Operation::is_op::<ErrorReturnOp>(term, ctx);
        if raised && self.region.is_some() {
            self.place_region(ctx, at, term, next);
            return Ok(());
        }
        let mut values = if let Some(returned) = Operation::get_op::<ReturnOp>(term, ctx) {
            match (self.returned, returned.value(ctx)) {
                (Returned::None | Returned::Out, _) => Vec::new(),
                (Returned::Value, Some(value)) => vec![value],
                (Returned::Value, None) => {
                    let unreachable = new_op::<UnreachableOp>(ctx, Vec::new(), Vec::new(), 0);
                    replace_exit(ctx, at, term, unreachable.get_operation());
                    return Ok(());
                }
            }
        } else if raised && self.raises {
            match (self.returned, self.value_ty) {
                (Returned::Value, Some(ty)) => {
                    vec![at.constant(ctx, term, &Const::UninitMem, ty, next)?]
                }
                _ => Vec::new(),
            }
        } else {
            return Ok(());
        };
        if let Some(flag_ty) = self.flag_ty {
            values.push(at.constant(ctx, term, &Const::Bool(raised), flag_ty, next)?);
        }
        let exit = new_op::<BreakOp>(ctx, Vec::new(), values, 0).get_operation();
        set_label(ctx, exit, Some(INLINED_CF_SCOPE.to_string()));
        replace_exit(ctx, at, term, exit);
        self.breaks += 1;
        self.ends_scope |= ends_scope;
        Ok(())
    }

    /// End the block `raise`, a `lit.error_return` of the clone, ends in the
    /// call's error region instead, as MIR's `PlacedRegion::next` gives it:
    /// the first raise takes the region's values as they are named, each
    /// later one fresh values numbered from `next` in the order they are
    /// defined. A placed op without a location takes its nearest located
    /// enclosing op's ([`CallSite::locate_unlocated`]).
    fn place_region(
        &mut self,
        ctx: &mut Context,
        at: &CallSite,
        raise: Ptr<Operation>,
        next: &mut Option<u32>,
    ) {
        let fresh = std::mem::replace(&mut self.placed, true);
        let Some(region) = &self.region else {
            return;
        };
        let sources: Vec<Ptr<Operation>> = region
            .markers
            .iter()
            .copied()
            .chain(region.then.deref(ctx).iter(ctx))
            .collect();
        let mut map = IrMapping::new();
        for op in sources {
            let clone = clone_operation(
                op,
                ctx,
                &mut IRRewriter::<DummyListener>::default(),
                &mut map,
            );
            clone.insert_before(ctx, raise);
            for (original, made) in op_pairs(ctx, op, clone) {
                at.locate_unlocated(ctx, made);
                let mut values: Vec<(Value, Value)> = results(ctx, original)
                    .into_iter()
                    .zip(results(ctx, made))
                    .collect();
                for (original, made) in region_blocks(ctx, original)
                    .into_iter()
                    .zip(region_blocks(ctx, made))
                {
                    values.extend(
                        arguments(ctx, original)
                            .into_iter()
                            .zip(arguments(ctx, made)),
                    );
                }
                for (original, made) in values {
                    if fresh {
                        name_value(ctx, made, take_name(next));
                    } else {
                        made.set_name(ctx, original.given_name(ctx));
                    }
                }
            }
        }
        Operation::erase(raise, ctx);
    }
}

/// Lift each `lit.error_return` an `inlined_cf_scope` loop of `block`
/// holds, at any depth, out of that loop, for a splice whose raises break
/// its own scope with the flag of type `flag_ty`, as MIR's
/// `lift_scoped_raises` does: a break of the scope from inside a nested one
/// would leave the nearer loop, which carries the same label.
///
/// The nested loop takes a flag result: each break of it carries `false`,
/// and each raise becomes a break carrying an `#interp.uninitmem` value
/// for each other result and `true`, these constants opening the loop's
/// body, named from `next` in that order after the flag. An `hlcf.if` on
/// the flag, at the loop's own location, raises after it, where the
/// splice's rewrite finds it. Inner loops go first, so a raise leaves each
/// scope between it and the splice's.
fn lift_scoped_raises(
    ctx: &mut Context,
    at: &CallSite,
    block: Ptr<BasicBlock>,
    flag_ty: TypeHandle,
    next: &mut Option<u32>,
) -> Result<()> {
    let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
    for op in ops {
        for region in region_blocks(ctx, op) {
            lift_scoped_raises(ctx, at, region, flag_ty, next)?;
        }
        if !Operation::is_op::<LoopOp>(op, ctx)
            || label(ctx, op).as_deref() != Some(INLINED_CF_SCOPE)
        {
            continue;
        }
        let body = region_block(ctx, op, 0);
        let raises: Vec<_> = block_ops(ctx, body)
            .into_iter()
            .filter(|inner| Operation::is_op::<ErrorReturnOp>(*inner, ctx))
            .collect();
        if raises.is_empty() {
            continue;
        }
        let breaks = loop_exits::<BreakOp>(ctx, op);
        let result_types: Vec<_> = results(ctx, op)
            .into_iter()
            .map(|result| result.get_type(ctx))
            .collect();
        let position = Operation::push_result(op, ctx, flag_ty);
        let flag = op.deref(ctx).get_result(position);
        name_value(ctx, flag, take_name(next));
        if at.fused
            && let Location::Fused {
                metadata: None,
                locations,
            } = ctx_loc(ctx, op)
        {
            let mut locations = locations;
            locations.push(at.span.clone());
            op.deref_mut(ctx).set_loc(Location::Fused {
                metadata: None,
                locations,
            });
        }
        let head = body
            .deref(ctx)
            .get_head()
            .unwrap_or_else(|| terminator(ctx, body));
        let normal = at.constant(ctx, head, &Const::Bool(false), flag_ty, next)?;
        let mut raised = Vec::new();
        for ty in result_types {
            raised.push(at.constant(ctx, head, &Const::UninitMem, ty, next)?);
        }
        raised.push(at.constant(ctx, head, &Const::Bool(true), flag_ty, next)?);
        for exit in breaks {
            Operation::push_operand(exit, ctx, normal);
        }
        for raise in raises {
            let exit = new_op::<BreakOp>(ctx, Vec::new(), raised.clone(), 0).get_operation();
            set_label(ctx, exit, Some(INLINED_CF_SCOPE.to_string()));
            replace_exit(ctx, at, raise, exit);
        }
        let edge = IfOp::new(ctx, flag, Vec::new(), 0).get_operation();
        let own = own_location(&ctx_loc(ctx, op), at.fused);
        let location = at.located(own, Vec::new());
        edge.deref_mut(ctx).set_loc(location);
        for (index, exit) in [
            new_op::<ErrorReturnOp>(ctx, Vec::new(), Vec::new(), 0).get_operation(),
            new_op::<YieldOp>(ctx, Vec::new(), Vec::new(), 0).get_operation(),
        ]
        .into_iter()
        .enumerate()
        {
            let arm = BasicBlock::new(ctx, None, Vec::new());
            arm.insert_at_front(edge.deref(ctx).get_region(index), ctx);
            exit.insert_at_back(arm, ctx);
        }
        edge.insert_after(ctx, op);
    }
    Ok(())
}

/// The name `next` gives the next value, advancing it.
const fn take_name(next: &mut Option<u32>) -> Option<u32> {
    let name = *next;
    if let Some(next) = next {
        *next += 1;
    }
    name
}

/// Put `exit` in place of `term`, an exit of the clone, at the call's
/// location in a module for the lowering.
fn replace_exit(ctx: &mut Context, at: &CallSite, term: Ptr<Operation>, exit: Ptr<Operation>) {
    if !at.fused {
        let loc = ctx_loc(ctx, at.call);
        exit.deref_mut(ctx).set_loc(loc);
    }
    exit.insert_before(ctx, term);
    Operation::erase(term, ctx);
}

/// The error region of the raising call `call`, whose flag is `flag`, when
/// each raise of `body`, the callee's block, can take it in place, as MIR's
/// `raised_in_place` decides: the `hlcf.if` on the flag opens the ops after
/// the call, past lifetime markers, with no result, no elif, and an empty
/// `else`; its then-block ends in a raise and leaves by its own raise alone,
/// naming no `lit.try` of `body`; and nothing else reads the flag.
fn raised_in_place(
    ctx: &Context,
    call: Ptr<Operation>,
    flag: Value,
    body: Ptr<BasicBlock>,
) -> Option<ErrorRegion> {
    let after = ops_after(ctx, call);
    let at = after.iter().position(|op| !is_lifetime_marker(ctx, *op))?;
    let edge = after[at];
    let if_op = Operation::get_op::<IfOp>(edge, ctx)?;
    let then = region_block(ctx, edge, 0);
    let orelse = region_block(ctx, edge, 1);
    let mut body_tries = Vec::new();
    for op in block_ops(ctx, body) {
        if Operation::is_op::<TryOp>(op, ctx) {
            body_tries.extend(label(ctx, op));
        }
    }
    let raise = terminator(ctx, then);
    let otherwise = terminator(ctx, orelse);
    let placeable = operands(ctx, edge) == [flag]
        && edge.deref(ctx).get_num_results() == 0
        && if_op.elifs(ctx) == 0
        && orelse.deref(ctx).get_head() == Some(otherwise)
        && Operation::is_op::<YieldOp>(otherwise, ctx)
        && operands(ctx, otherwise).is_empty()
        && (Operation::is_op::<ErrorReturnOp>(raise, ctx)
            || Operation::is_op::<TryRaiseOp>(raise, ctx))
        && leaves_by_raise(ctx, then, &body_tries)
        && flag.num_uses(ctx) == 1;
    placeable.then(|| ErrorRegion {
        edge,
        then,
        markers: after[..at].to_vec(),
    })
}

/// Whether `block` and its regions leave only by a raise naming none of
/// `tries`, and by no return, break, or continue, as MIR's
/// `leaves_by_raise` decides.
fn leaves_by_raise(ctx: &Context, block: Ptr<BasicBlock>, tries: &[String]) -> bool {
    let term = terminator(ctx, block);
    let own = if Operation::is_op::<TryRaiseOp>(term, ctx) {
        label(ctx, term).is_none_or(|label| !tries.contains(&label))
    } else {
        !(Operation::is_op::<ReturnOp>(term, ctx)
            || Operation::is_op::<BreakOp>(term, ctx)
            || Operation::is_op::<ContinueOp>(term, ctx))
    };
    own && block.deref(ctx).iter(ctx).all(|op| {
        region_blocks(ctx, op)
            .into_iter()
            .all(|region| leaves_by_raise(ctx, region, tries))
    })
}

/// Add to `returned` each value a region result among them merges, at any
/// depth, as MIR's `carried_values` does: what each break of a loop
/// carries for its result, each operand and continue value defining a loop
/// argument, what each arm of an `hlcf.if` yields for its result, and both
/// cases of a `pop.select`. Outer regions go first, so a nested region's
/// result an outer one merges brings its own values.
fn carried_values(ctx: &Context, block: Ptr<BasicBlock>, returned: &mut Vec<Value>) {
    for op in block.deref(ctx).iter(ctx) {
        if Operation::is_op::<LoopOp>(op, ctx) {
            for (at, result) in results(ctx, op).into_iter().enumerate() {
                if returned.contains(&result) {
                    for exit in loop_exits::<BreakOp>(ctx, op) {
                        returned.extend(operands(ctx, exit).get(at));
                    }
                }
            }
            let body = region_block(ctx, op, 0);
            for (at, argument) in arguments(ctx, body).into_iter().enumerate() {
                if returned.contains(&argument) {
                    returned.extend(operands(ctx, op).get(at));
                    for exit in loop_exits::<ContinueOp>(ctx, op) {
                        returned.extend(operands(ctx, exit).get(at));
                    }
                }
            }
        } else if Operation::is_op::<IfOp>(op, ctx) {
            for (at, result) in results(ctx, op).into_iter().enumerate() {
                if returned.contains(&result) {
                    for arm in region_blocks(ctx, op) {
                        let term = terminator(ctx, arm);
                        if Operation::is_op::<YieldOp>(term, ctx) {
                            returned.extend(operands(ctx, term).get(at));
                        }
                    }
                }
            }
        } else if let Some(select) = Operation::get_op::<SelectOp>(op, ctx)
            && returned.contains(&op.deref(ctx).get_result(0))
        {
            let operation = select.get_operation();
            returned.extend((1..3).map(|index| operation.deref(ctx).get_operand(index)));
        }
        for region in region_blocks(ctx, op) {
            carried_values(ctx, region, returned);
        }
    }
}

/// The terminators of kind `T` the loop `op` holds, at any depth, that
/// resolve to it.
fn loop_exits<T: Op>(ctx: &Context, op: Ptr<Operation>) -> Vec<Ptr<Operation>> {
    nested_ops(ctx, op)
        .into_iter()
        .filter(|inner| Operation::is_op::<T>(*inner, ctx) && parent_node(ctx, *inner) == Some(op))
        .collect()
}

/// Every op of `block` and its regions, each before those in its own.
fn block_ops(ctx: &Context, block: Ptr<BasicBlock>) -> Vec<Ptr<Operation>> {
    let mut ops = Vec::new();
    for op in block.deref(ctx).iter(ctx) {
        ops.push(op);
        ops.extend(nested_ops(ctx, op));
    }
    ops
}

/// Add to `out` the terminator of each block of the regions of `block`'s
/// ops, at any depth, then `block`'s own, MIR's `break_returns` order.
fn block_exits(ctx: &Context, block: Ptr<BasicBlock>, out: &mut Vec<Ptr<Operation>>) {
    for op in block.deref(ctx).iter(ctx) {
        for region in region_blocks(ctx, op) {
            block_exits(ctx, region, out);
        }
    }
    out.push(terminator(ctx, block));
}

/// `op` and each op its regions hold, at any depth, beside its clone
/// `clone`, each before those in its own regions.
fn op_pairs(
    ctx: &Context,
    op: Ptr<Operation>,
    clone: Ptr<Operation>,
) -> Vec<(Ptr<Operation>, Ptr<Operation>)> {
    let mut pairs = vec![(op, clone)];
    for (original, made) in region_blocks(ctx, op)
        .into_iter()
        .zip(region_blocks(ctx, clone))
    {
        let inner: Vec<_> = original
            .deref(ctx)
            .iter(ctx)
            .zip(made.deref(ctx).iter(ctx))
            .collect();
        for (original, made) in inner {
            pairs.extend(op_pairs(ctx, original, made));
        }
    }
    pairs
}

/// Drop the callee's error slot `slot` from `made`, the clone of the
/// lifetime marker `original`, as MIR's `remove_allocation` does; returns
/// whether the marker is left naming nothing, to be erased.
fn drop_slot(
    ctx: &Context,
    (original, made): (Ptr<Operation>, Ptr<Operation>),
    slot: Value,
) -> bool {
    if !is_lifetime_marker(ctx, original) {
        return false;
    }
    let named = operands(ctx, original);
    let dropped: Vec<usize> = (0..named.len())
        .filter(|&index| named[index] == slot)
        .collect();
    if dropped.is_empty() {
        return false;
    }
    if dropped.len() == named.len() {
        return true;
    }
    remove_operands(ctx, made, &dropped);
    false
}

/// Whether `op` starts or ends allocations' lifetimes.
fn is_lifetime_marker(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<StackAllocLifetimeStartOp>(op, ctx)
        || Operation::is_op::<StackAllocLifetimeEndOp>(op, ctx)
}

/// The `pop.stack_allocation` of `block`, the callee's, whose address is
/// named after the register `slot`, its error slot.
fn slot_allocation(ctx: &Context, block: Ptr<BasicBlock>, slot: u32) -> Option<Ptr<Operation>> {
    block.deref(ctx).iter(ctx).find(|op| {
        Operation::is_op::<StackAllocationOp>(*op, ctx)
            && given_register(ctx, op.deref(ctx).get_result(0)) == Some(slot)
    })
}

/// Where a splice puts what it makes: right before the call, at the call's
/// own location, each value spanning the call's result.
struct CallSite {
    call: Ptr<Operation>,
    /// Whether the module's ops fuse their own location with one per result,
    /// as the round trip's do.
    fused: bool,
    /// The call's own location.
    own: Location,
    /// The span a made value takes: the call's result's, without the
    /// variable it originates in.
    span: Location,
    /// The site a `kgen.source_loc` of the callee gains: the result's span,
    /// or, in a module placed for the lowering, the call's own site
    /// (`mojito_call_site`).
    site: Option<PayloadSite>,
}

impl CallSite {
    fn of(ctx: &Context, call: Ptr<Operation>, value: Option<Value>, fused: bool) -> Self {
        let own = own_location(&ctx_loc(ctx, call), fused);
        let span = value.map_or(Location::Unknown, |value| {
            without_origin(value_location(ctx, value))
        });
        let site = value
            .and_then(|value| source_site(ctx, &value_location(ctx, value)))
            .or_else(|| {
                let op = call.deref(ctx);
                let sites = op
                    .attributes
                    .get::<SourceSitesAttr>(&ATTR_KEY_MOJITO_CALL_SITE)?;
                sites.0.first().cloned()
            });
        Self {
            call,
            fused,
            own,
            span,
            site,
        }
    }

    /// The span `value`, the call's result, keeps.
    fn value_span(&self, ctx: &Context, value: Value) -> Location {
        if self.fused {
            value_location(ctx, value)
        } else {
            Location::Unknown
        }
    }

    /// Locate `op`, whose results span `spans`, at the call, and put it
    /// right before the call.
    fn place(&self, ctx: &Context, op: Ptr<Operation>, spans: Vec<Location>) {
        let location = self.located(self.own.clone(), spans);
        op.deref_mut(ctx).set_loc(location);
        op.insert_before(ctx, self.call);
    }

    /// A fresh allocation of type `ty`, an entry's address type, right before
    /// the call, named after the register `name`, and the start of its
    /// lifetime after it.
    fn allocate(&self, ctx: &mut Context, ty: &Ty, name: Option<u32>) -> Result<Value> {
        let ty = import_type(ctx, ty)?;
        let allocation = StackAllocationOp::new(ctx, ty).get_operation();
        self.place(ctx, allocation, vec![self.span.clone()]);
        let address = allocation.deref(ctx).get_result(0);
        name_value(ctx, address, name);
        let start = StackAllocLifetimeStartOp::new(ctx, vec![address]);
        self.place(ctx, start.get_operation(), Vec::new());
        Ok(address)
    }

    /// The constant `k` of type `ty` right before `before`, named after the
    /// next register, as MIR's `ReturnExit` makes one: located at the call's
    /// result's span, which it spans too.
    fn constant(
        &self,
        ctx: &mut Context,
        before: Ptr<Operation>,
        k: &Const,
        ty: TypeHandle,
        next: &mut Option<u32>,
    ) -> Result<Value> {
        let mut made = Vec::new();
        let value = materialize_constant(ctx, k, ty, &mut |_, op| made.push(op))?;
        let location = self.located(self.span.clone(), vec![self.span.clone()]);
        for op in made {
            op.deref_mut(ctx).set_loc(location.clone());
            op.insert_before(ctx, before);
        }
        name_value(ctx, value, take_name(next));
        Ok(value)
    }

    /// The location of an op whose own location is `own` and whose results
    /// span `spans`, as the module spells one.
    fn located(&self, own: Location, spans: Vec<Location>) -> Location {
        if !self.fused {
            return own;
        }
        if matches!(own, Location::Unknown) && spans.is_empty() {
            return Location::Unknown;
        }
        Location::Fused {
            metadata: None,
            locations: std::iter::once(own).chain(spans).collect(),
        }
    }

    /// Give `op`, placed in the inlined body, the location of its nearest
    /// enclosing op that has one when it has none, or the call's, as MIR's
    /// `MirOp::located` locates the body its splice wraps at a located call.
    fn locate_unlocated(&self, ctx: &Context, op: Ptr<Operation>) {
        let location = ctx_loc(ctx, op);
        if matches!(self.own, Location::Unknown)
            || !matches!(own_location(&location, self.fused), Location::Unknown)
        {
            return;
        }
        let mut enclosing = op.deref(ctx).get_parent_op(ctx);
        let own = loop {
            let Some(parent) = enclosing else {
                break self.own.clone();
            };
            let own = own_location(&ctx_loc(ctx, parent), self.fused);
            if !matches!(own, Location::Unknown) {
                break own;
            }
            enclosing = parent.deref(ctx).get_parent_op(ctx);
        };
        op.deref_mut(ctx).set_loc(self.with_own(location, own));
    }

    /// `location`, an op's as the module spells it, with its own location
    /// `own`.
    fn with_own(&self, location: Location, own: Location) -> Location {
        match location {
            Location::Named { name, child_loc } => Location::Named {
                name,
                child_loc: Box::new(self.with_own(*child_loc, own)),
            },
            Location::Fused {
                metadata: None,
                mut locations,
            } if self.fused && !locations.is_empty() => {
                locations[0] = own;
                Location::Fused {
                    metadata: None,
                    locations,
                }
            }
            _ => self.located(own, Vec::new()),
        }
    }

    /// `location`, that of an op of the callee `symbol` inlined at
    /// `inline` with `count` results, once spliced at the call: its own
    /// location inlined at the call's, or the call's for a `nodebug` or
    /// `builtin` callee and an op without one; each result spans the call's
    /// result. A named allocation keeps its name.
    fn relocate(
        &self,
        ctx: &Context,
        location: &Location,
        (symbol, inline): (&str, InlineLevel),
        count: usize,
    ) -> Location {
        if let Location::Named { name, child_loc } = location {
            return Location::Named {
                name: name.clone(),
                child_loc: Box::new(self.relocate(ctx, child_loc, (symbol, inline), count)),
            };
        }
        let own = own_location(location, self.fused);
        let own = match (inline, &own, &self.own) {
            (InlineLevel::NoDebug | InlineLevel::Builtin, _, _)
            | (_, Location::Unknown, _)
            | (_, _, Location::Unknown) => self.own.clone(),
            (InlineLevel::Always | InlineLevel::Automatic | InlineLevel::Never, own, call) => {
                inlined_location(ctx, own, symbol, call)
            }
        };
        self.located(own, vec![self.span.clone(); count])
    }
}

/// `address`, typed `address_ty`, as a pointer to `element`: itself
/// when it points to one, else a `pop.pointer_bitcast` of it before the
/// scope, named after the next register.
fn viewed_as(
    ctx: &mut Context,
    at: &CallSite,
    (address, address_ty): (Value, &Ty),
    element: &Ty,
    next: &mut Option<u32>,
) -> Result<Value> {
    let TyKind::KgenPointer {
        element: pointee,
        address_space,
    } = address_ty.kind()
    else {
        return Ok(address);
    };
    if pointee == element {
        return Ok(address);
    }
    let viewed = Ty::kgen_pointer(element.clone(), address_space.clone());
    let ty = import_type(ctx, &viewed)?;
    let op = PointerBitcastOp::new(ctx, address, ty).get_operation();
    at.place(ctx, op, vec![Location::Unknown]);
    let made = op.deref(ctx).get_result(0);
    name_value(ctx, made, take_name(next));
    Ok(made)
}

/// Every MIR type the values of `callee` hold, its `entries`, each op's
/// results, and each argument of a block of its regions, at any depth, as
/// MIR's `caller_instances` reads every register type of the callee.
fn body_types(
    ctx: &Context,
    types: &TrivialTypes,
    callee: Ptr<Operation>,
    entries: &[Value],
) -> Result<Vec<Ty>> {
    let mut values = entries.to_vec();
    for op in nested_ops(ctx, callee) {
        values.extend(results(ctx, op));
        for block in region_blocks(ctx, op) {
            values.extend(arguments(ctx, block));
        }
    }
    values
        .into_iter()
        .map(|value| types.export(ctx, value.get_type(ctx)))
        .collect()
}

/// `ty` with the erased instances the call binds the caller's.
fn retyped(instances: &mut CallerInstances, ty: &Ty) -> Ty {
    if instances.is_empty() {
        ty.clone()
    } else {
        instances.retyped(ty)
    }
}

/// The register `value` is named after, if any.
fn given_register(ctx: &Context, value: Value) -> Option<u32> {
    crate::export::value_register(ctx, value).ok()
}

/// Name `value` after the register `name`, if any.
fn name_value(ctx: &Context, value: Value, name: Option<u32>) {
    if let Some(reg) = name {
        value.set_name(ctx, Some(register_name(reg)));
    }
}

/// The own location of an op at `location`, as a module whose ops fuse
/// their own with one per result when `fused` spells it.
fn own_location(location: &Location, fused: bool) -> Location {
    match location {
        Location::Named { child_loc, .. } => own_location(child_loc, fused),
        Location::Fused {
            metadata: None,
            locations,
        } if fused => locations.first().cloned().unwrap_or(Location::Unknown),
        _ if fused => Location::Unknown,
        other => other.clone(),
    }
}

fn ctx_loc(ctx: &Context, op: Ptr<Operation>) -> Location {
    op.deref(ctx).loc().clone()
}

/// The site of a `kgen.source_loc`'s chain the span `location` stands for.
fn source_site(ctx: &Context, location: &Location) -> Option<PayloadSite> {
    let (span, _) = location_span(ctx, location).ok()??;
    let point = match location {
        Location::Fused { locations, .. } => match locations.as_slice() {
            [Location::SrcPos { src, pos }] if pos.line != 0 || pos.column != 0 => {
                let file = match src {
                    Source::InMemory => String::new(),
                    Source::File(key) => uniqued_any::get(ctx, *key).to_string_lossy().into(),
                };
                Some(SourcePoint {
                    line: i64::from(pos.line),
                    column: i64::from(pos.column),
                    file,
                })
            }
            _ => None,
        },
        _ => None,
    };
    Some(PayloadSite {
        point: PayloadPoint::import(point),
        path: span
            .source
            .as_deref()
            .map_or(crate::mojito::OptionalName::Absent, |path| {
                crate::mojito::OptionalName::Some(path.to_string())
            }),
        start: span.span.0 as u64,
        end: span.span.1 as u64,
    })
}

/// Add to the `mojito.body` of `call`'s function the forwards `callee`'s
/// records to its own callees' removed parameters, as MIR's
/// `merge_callee_removals` does: the inlined body forwards as the callee
/// did.
fn merge_callee_removals(ctx: &Context, call: Ptr<Operation>, callee: Ptr<Operation>) {
    let from = callee
        .deref(ctx)
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .map_or_else(Vec::new, |body| body.callee_removed_params.clone());
    if from.is_empty() {
        return;
    }
    let Some(function) = enclosing_function(ctx, call) else {
        return;
    };
    record_callee_params(ctx, function, &from);
}

/// The compile-time parameters `remove-unused-params` recorded the
/// function op `callee` removed, as its `mojito.body` names them.
pub fn recorded_removed_params(ctx: &Context, callee: Ptr<Operation>) -> Vec<PayloadParamId> {
    callee
        .deref(ctx)
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .map_or_else(Vec::new, |body| body.removed_params.clone())
}

/// Record in the `mojito.body` of `function` the removed parameters of
/// each function it calls that it records none for and whose removals
/// `removals` gives.
///
/// MIR's `record_lowered_callees` does so after a splice: the inlined
/// bodies call their callees as the callees did.
pub fn record_lowered_callees(
    ctx: &Context,
    function: Ptr<Operation>,
    removals: &dyn Fn(&str) -> Option<Vec<PayloadParamId>>,
) {
    let recorded: Vec<String> = function
        .deref(ctx)
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .map_or_else(Vec::new, |body| {
            body.callee_removed_params
                .iter()
                .map(|entry| entry.callee.clone())
                .collect()
        });
    let mut added: Vec<CalleeParams> = Vec::new();
    for op in nested_ops(ctx, function) {
        let Some(symbol) = Operation::get_op::<CallOp>(op, ctx).and_then(|call| call.callee(ctx))
        else {
            continue;
        };
        let symbol = symbol.symbol;
        if recorded.contains(&symbol) || added.iter().any(|entry| entry.callee == symbol) {
            continue;
        }
        let Some(params) = removals(&symbol) else {
            continue;
        };
        added.push(CalleeParams {
            callee: symbol,
            params,
        });
    }
    record_callee_params(ctx, function, &added);
}

/// Add each of `from` to the `callee_removed_params` of `function`'s
/// `mojito.body`, keeping it sorted by callee and each callee's parameters
/// by slot, as MIR's `merge_callee_removals` does.
pub fn record_callee_params(ctx: &Context, function: Ptr<Operation>, from: &[CalleeParams]) {
    let mut op = function.deref_mut(ctx);
    let Some(mut body) = op
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .cloned()
    else {
        return;
    };
    let into = &mut body.callee_removed_params;
    for entry in from {
        match into.binary_search_by(|held| held.callee.as_str().cmp(&entry.callee)) {
            Ok(at) => {
                let held = &mut into[at].params;
                held.extend(entry.params.iter().cloned());
                held.sort_by_key(|id| id.slot);
                held.dedup();
            }
            Err(at) => into.insert(at, entry.clone()),
        }
    }
    op.attributes.set(ATTR_KEY_MOJITO_BODY.clone(), body);
}

/// The function op holding `op`.
fn enclosing_function(ctx: &Context, op: Ptr<Operation>) -> Option<Ptr<Operation>> {
    let mut current = op;
    loop {
        let parent = current.deref(ctx).get_parent_op(ctx)?;
        if parent
            .deref(ctx)
            .get_parent_op(ctx)
            .is_some_and(|grand| Operation::is_op::<pliron::builtin::ops::ModuleOp>(grand, ctx))
        {
            return Some(parent);
        }
        current = parent;
    }
}
