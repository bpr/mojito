//! The elaborator's calls through function values: a `kgen.call_indirect`
//! through a value a `kgen.param_constant` or a `mojito.closure_make` of
//! the instance names is the `kgen.call` of the instance that value's body
//! binds to, demanded where the walk reaches it, as upstream emits a call
//! through a compile-time callee as the callee's `kgen.call`
//! (`UncheckedCallEmission.cpp:2038`) and `processCallOp`
//! (`Elaborator.cpp:913`) concretizes its callee; any other stays indirect,
//! as upstream's `CallIndirectOp` through a dynamic value (`:2077`).
//!
//! Both are decided by the code `mono`'s `CallIndirect` rewrite decides them
//! with ([`Specializer::bind_known_callee`], [`kept_indirect_call`]), in
//! `mono`'s order: the value is named before its call, which binds the
//! body `mono`'s `callable_targets` reads, the symbol before its instance
//! is named. A memory-only `deinit` receiver of the direct call is spilled
//! to storage the call consumes, its registers minted with the result
//! adapters' postludes, as `mono` mints both in its walk
//! ([`Instantiation::mint_postludes`]). Once those are minted, each generic
//! function's value no op reads is erased, as `mono` erases a folded
//! callee's definition (`erase_folded_generic_callees`): upstream's
//! `kgen.call` names such a callee as an attribute, never a value.
//!
//! A generic function's value stored in a `pop.stack_allocation` and loaded
//! back, as `-O0` leaves a bracketed `lambda`'s callee, names the callable
//! every store into it names while nothing but whole stores, loads, and
//! lifetime markers use it, as `mono`'s `callable_targets` reads such an
//! allocation; once the call is direct, the load, the allocation, and its
//! stores and markers are erased with the value, as `mono` erases them
//! (`erase_unread_generic_allocations`).
//!
//! A call through a value `mono` reaches through a copy or a variable, and
//! one that stays indirect binding a parameter that is no origin, are
//! refused by name: no program reaches either. Mojito spells the
//! devirtualized call as `kgen.call_indirect` where upstream never makes
//! it indirect, nor spills its callee (R3327).

use mojito_dialect::fold::defined_by;
use mojito_dialect::kgen::call::{
    CallIndirectOp, CallOperands, FuncSymbolAttr, RaiseEdgeInterface,
};
use mojito_dialect::kgen::constant::ParamConstantOp;
use mojito_dialect::kgen::func::{export_generator, import_generator};
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::kgen::types::{GeneratorType, NoneType, PointerType};
use mojito_dialect::mojito::aggregate::ClosureMakeOp;
use mojito_dialect::mojito::call::{
    CallAttr, CallIndirectAttr, export_param_args, name_of, optional_name,
};
use mojito_dialect::mojito::lifecycle::ValueCopyOp;
use mojito_dialect::pliron::context::{Context, Ptr};
use mojito_dialect::pliron::op::Op;
use mojito_dialect::pliron::operation::Operation;
use mojito_dialect::pliron::printable::Printable;
use mojito_dialect::pliron::r#type::{TypeHandle, Typed};
use mojito_dialect::pliron::value::Value;
use mojito_dialect::pop::memory::{
    LoadOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp, StackAllocationOp, StoreOp,
};
use mojito_dialect::types::{export_ty_args, export_type};
use mojito_types::types::{ParamDecl, Ty};

use super::method_calls::Postlude;
use super::{Construct, Instantiation, member_symbol, nested_ops};
use crate::native::mono::{
    Bindings, CallFacts, CallReceiver, DirectReceiver, KnownCallee, MonoError, kept_indirect_call,
};

impl Instantiation<'_, '_, '_, '_> {
    /// Bind the `kgen.call_indirect` `call` under `bindings`: through a
    /// value naming a known body, the `kgen.call` of the instance it binds
    /// to, demanded; through any other, the call kept, its contract of
    /// origins cleared and its dispatch target named for the callee's
    /// concrete type, as `mono`'s `CallIndirect` rewrite does.
    pub(super) fn process_call_indirect(
        &mut self,
        call: CallIndirectOp,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let ctx = &*self.ctx;
        let (Some(gap), Some(operands)) = (call.gap(ctx), call.call_operands(ctx)) else {
            self.refuse(
                Construct::NotAGeneratorOp,
                "a `kgen.call_indirect` without its operands or gap".to_string(),
            );
            return Ok(());
        };
        let Some(callee) = operands.leading else {
            self.refuse(
                Construct::NotAGeneratorOp,
                "a `kgen.call_indirect` without its callee".to_string(),
            );
            return Ok(());
        };
        if gap.param_args.iter().any(|argument| argument.value) {
            self.refuse(
                Construct::CallParamRegister,
                "`kgen.call_indirect`".to_string(),
            );
            return Ok(());
        }
        let contract = match self.contract(gap.param_decls) {
            Ok(contract) => contract,
            Err(detail) => {
                self.refuse(Construct::NotAGeneratorOp, detail);
                return Ok(());
            }
        };
        match self.callable_of(callee, &mut Vec::new()) {
            Some(callable) => {
                self.devirtualize(call, (&callable, &contract), gap, &operands, bindings)
            }
            None => self.keep_indirect(call, callee, &contract, gap, bindings),
        }
    }

    /// Erase each generic function's value of `instance` no op reads once
    /// its calls are direct: the `kgen.param_constant` or
    /// `mojito.closure_make` of a `!kgen.generator`, and each load, store,
    /// lifetime marker, and `pop.stack_allocation` of a generic allocation
    /// ([`generic_allocation`]) nothing reads but its stores and markers,
    /// until none is left, as `mono` erases a folded callee's definitions,
    /// slots, and allocations (`erase_folded_generic_callees`). The
    /// instance's register count is kept first, as `mono`'s never drops.
    pub(super) fn erase_unread_generic_callees(&mut self, instance: Ptr<Operation>) {
        loop {
            let unread = unread_generic_values(self.ctx, instance);
            let allocations = unread_generic_allocations(self.ctx, instance);
            if unread.is_empty() && allocations.is_empty() {
                return;
            }
            self.prime_registers(instance);
            for op in unread {
                Operation::erase(op, self.ctx);
            }
            for allocation in allocations {
                erase_allocation(self.ctx, allocation);
            }
        }
    }

    /// The compile-time parameters the callee's function type declares,
    /// the `!kgen.generator` `param_decls`.
    fn contract(&self, param_decls: TypeHandle) -> Result<Vec<ParamDecl>, String> {
        let ctx = &*self.ctx;
        let generator = param_decls
            .deref(ctx)
            .downcast_ref::<GeneratorType>()
            .cloned()
            .ok_or_else(|| {
                "a `kgen.call_indirect`'s `param_decls` is a `!kgen.generator`".to_string()
            })?;
        export_generator(ctx, self.params, &generator).map_err(|error| error.disp(ctx).to_string())
    }

    /// Make `call`, through a value naming the body `callable` whose
    /// function type declares `contract`, the `kgen.call` of the instance
    /// it binds to from the facts `gap` holds closed under `bindings`
    /// ([`Specializer::bind_indirect_call`]); a `deinit` receiver it takes
    /// in a register is spilled once the postludes are minted.
    fn devirtualize(
        &mut self,
        call: CallIndirectOp,
        (callable, contract): (&str, &[ParamDecl]),
        gap: CallIndirectAttr,
        operands: &CallOperands,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let detail = format!("`kgen.call_indirect` of `{callable}`");
        let (facts, first, out) = match self.indirect_facts(call, &gap, operands) {
            Ok(read) => read,
            Err(error) => {
                self.refuse(Construct::NotAGeneratorOp, error);
                return Ok(());
            }
        };
        let template = self.template.clone();
        let facts = match self
            .answered(|specializer| specializer.close_indirect_facts(&template, &facts, bindings))?
        {
            Ok(facts) => facts,
            Err((construct, refused)) => {
                self.refuse(construct, format!("{detail}: {refused}"));
                return Ok(());
            }
        };
        let receiver = |receiver: DirectReceiver| {
            Ok::<_, MonoError>(match receiver {
                DirectReceiver::FirstArgument => first.clone().map(|ty| CallReceiver {
                    ty,
                    result_slot: false,
                }),
                DirectReceiver::Out => out.clone().map(|ty| CallReceiver {
                    ty,
                    result_slot: true,
                }),
            })
        };
        let bound = self.answered(|specializer| {
            specializer.bind_indirect_call(&template, callable, contract, &facts, &receiver)
        })?;
        let (instance, reduced) = match bound {
            Err((construct, refused)) => {
                self.refuse(construct, format!("{detail}: {refused}"));
                return Ok(());
            }
            Ok(KnownCallee::Bound {
                template,
                instance,
                reduced,
            }) => (instance, reduced.then_some(template)),
            Ok(KnownCallee::Named(symbol)) if self.specializer.names_instance(&symbol) => {
                (symbol, None)
            }
            Ok(KnownCallee::Named(symbol)) => {
                self.refuse(
                    Construct::CallIndirect,
                    format!("{detail}: `{symbol}` is neither a body nor an instance"),
                );
                return Ok(());
            }
        };
        let callee: FuncSymbolAttr = member_symbol(self.ctx, &instance);
        let made = call.replace_with_call(
            self.ctx,
            callee,
            CallAttr {
                receiver: OptionalType::Absent,
                spread: gap.spread,
                param_args: Vec::new(),
            },
        );
        if let Some(template) = reduced {
            self.drop_removed_call_operands(made, &template);
        }
        if let Some(ty) = first.filter(|ty| self.specializer.spills_deinit_receiver(&instance, ty))
        {
            self.postludes.push(Postlude::DeinitReceiver(made, ty));
        }
        self.calls.push((made, instance));
        Ok(())
    }

    /// What `mono`'s binding reads of the indirect `call` carrying `gap`
    /// over `operands`: its compile-time arguments and its contract's
    /// solved values, and the types of its first argument and its value,
    /// one of which a callee's receiver is.
    fn indirect_facts(
        &self,
        call: CallIndirectOp,
        gap: &CallIndirectAttr,
        operands: &CallOperands,
    ) -> Result<(CallFacts, Option<Ty>, Option<Ty>), String> {
        let ctx = &*self.ctx;
        let shown = |error: mojito_dialect::pliron::result::Error| error.disp(ctx).to_string();
        let ty = |value: Value| export_type(ctx, self.params, value.get_type(ctx));
        let facts = CallFacts {
            receiver: None,
            param_args: export_param_args(ctx, self.params, &gap.param_args, &[]).map_err(shown)?,
            instantiated: export_ty_args(ctx, self.params, &gap.instantiated_args)
                .map_err(shown)?,
            spelled: None,
        };
        let first = operands
            .arguments
            .first()
            .map(|&value| ty(value))
            .transpose()
            .map_err(shown)?;
        let out = call.value_result(ctx).map(ty).transpose().map_err(shown)?;
        Ok((facts, first, out))
    }

    /// Keep `call`, through the run-time value `callee`, as `mono` keeps it
    /// ([`kept_indirect_call`]): its contract of origins alone cleared, as
    /// the import spells a call declaring none, and a `__trait_dispatch.`
    /// target named for the callee's concrete type. One through a generic
    /// function's value that no constant, closure, or generic allocation
    /// names, or a copy of a function value, which `mono` reaches through a
    /// copy or a variable, and one binding a parameter that is no origin,
    /// are refused.
    fn keep_indirect(
        &mut self,
        call: CallIndirectOp,
        callee: Value,
        contract: &[ParamDecl],
        gap: CallIndirectAttr,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let ctx = &*self.ctx;
        let callee_type = callee.get_type(ctx);
        if is_generator(ctx, callee_type) || self.copies_callable(callee) {
            self.refuse(
                Construct::CallIndirect,
                "a `kgen.call_indirect` through a function value no constant or closure of \
                 the instance defines"
                    .to_string(),
            );
            return Ok(());
        }
        let callee_ty = export_type(ctx, self.params, callee_type).ok();
        let kept = kept_indirect_call(
            contract,
            name_of(&gap.resolved).as_deref(),
            callee_ty.as_ref(),
        );
        if !kept.clears_contract {
            self.refuse(
                Construct::CallIndirect,
                "a `kgen.call_indirect` through a run-time value binding a parameter that is no \
                 origin"
                    .to_string(),
            );
            return Ok(());
        }
        let none = NoneType::get(self.ctx).into();
        let param_decls = match import_generator(self.ctx, &[], none) {
            Ok(param_decls) => param_decls,
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(Construct::NotAGeneratorOp, detail);
                return Ok(());
            }
        };
        call.set_gap(
            self.ctx,
            CallIndirectAttr {
                resolved: kept
                    .resolved
                    .map_or(gap.resolved, |target| optional_name(Some(&target))),
                param_decls,
                instantiated_args: Vec::new(),
                instantiated_contract: OptionalType::Absent,
                spread: gap.spread,
                param_args: Vec::new(),
            },
        );
        self.process_attributes(call.get_operation(), bindings)
    }

    /// The body a call through `value` calls: the one its constant or
    /// closure names, or, for a load of a generic allocation
    /// ([`generic_allocation`]), the one every store into it names alike,
    /// as `mono`'s `callable_targets` resolves a `pop.load` of one.
    /// `visiting` holds the allocations whose loads are being resolved.
    fn callable_of(&self, value: Value, visiting: &mut Vec<Value>) -> Option<String> {
        if let Some(callable) = self.callables.get(&value) {
            return Some(callable.clone());
        }
        let ctx = &*self.ctx;
        let load = defined_by::<LoadOp>(ctx, value)?;
        let allocation = load.get_operation().deref(ctx).get_operand(0);
        let uses = generic_allocation(ctx, allocation)?;
        if visiting.contains(&allocation) {
            return None;
        }
        visiting.push(allocation);
        let mut stored = uses.stores.iter().map(|&store| {
            let value = store.deref(ctx).get_operand(0);
            self.callable_of(value, visiting)
        });
        let first = stored.next().flatten();
        let resolved = first.filter(|first| stored.all(|other| other.as_ref() == Some(first)));
        visiting.pop();
        resolved
    }

    /// Whether `value` is a copy, through any chain of
    /// `mojito.value_copy`s, of a value naming a known body.
    fn copies_callable(&self, value: Value) -> bool {
        let ctx = &*self.ctx;
        std::iter::successors(Some(value), |&value| {
            defined_by::<ValueCopyOp>(ctx, value)
                .map(|copy| copy.get_operation().deref(ctx).get_operand(0))
        })
        .skip(1)
        .any(|value| self.callables.contains_key(&value))
    }
}

/// Whether `ty` is a `!kgen.generator`, a generic function's value, which
/// has no run-time value.
fn is_generator(ctx: &Context, ty: TypeHandle) -> bool {
    ty.deref(ctx).downcast_ref::<GeneratorType>().is_some()
}

/// The ops using a generic allocation: its stores, its loads, and its
/// lifetime markers.
struct AllocationUses {
    stores: Vec<Ptr<Operation>>,
    loads: Vec<Ptr<Operation>>,
    markers: Vec<Ptr<Operation>>,
}

/// The uses of `allocation` when it is a generic allocation: a
/// `pop.stack_allocation` of a `!kgen.generator` that no op uses but to
/// store a value whole into it, load it, or mark its lifetime, as `mono`'s
/// `generic_allocations` admits one; `None` for any other value.
fn generic_allocation(ctx: &Context, allocation: Value) -> Option<AllocationUses> {
    defined_by::<StackAllocationOp>(ctx, allocation)?;
    let element = allocation
        .get_type(ctx)
        .deref(ctx)
        .downcast_ref::<PointerType>()
        .map(|pointer| pointer.element)?;
    if !is_generator(ctx, element) {
        return None;
    }
    let mut uses = AllocationUses {
        stores: Vec::new(),
        loads: Vec::new(),
        markers: Vec::new(),
    };
    for using in allocation.uses(ctx) {
        let op = using.user_op();
        let operation = op.deref(ctx);
        let found = if Operation::is_op::<StoreOp>(op, ctx) {
            if operation.get_operand(0) == allocation {
                return None;
            }
            &mut uses.stores
        } else if Operation::is_op::<LoadOp>(op, ctx) {
            &mut uses.loads
        } else if Operation::is_op::<StackAllocLifetimeStartOp>(op, ctx)
            || Operation::is_op::<StackAllocLifetimeEndOp>(op, ctx)
        {
            &mut uses.markers
        } else {
            return None;
        };
        if !found.contains(&op) {
            found.push(op);
        }
    }
    Some(uses)
}

/// The `kgen.param_constant`s and `mojito.closure_make`s of a
/// `!kgen.generator` in `instance` that no op reads.
fn unread_generic_values(ctx: &Context, instance: Ptr<Operation>) -> Vec<Ptr<Operation>> {
    nested_ops(ctx, instance)
        .into_iter()
        .filter(|&op| {
            let operation = op.deref(ctx);
            (Operation::is_op::<ParamConstantOp>(op, ctx)
                || Operation::is_op::<ClosureMakeOp>(op, ctx))
                && !operation.has_use()
                && operation
                    .results()
                    .all(|result| is_generator(ctx, result.get_type(ctx)))
        })
        .collect()
}

/// The generic allocations of `instance` ([`generic_allocation`]) whose
/// loads no op reads, each beside its uses.
fn unread_generic_allocations(
    ctx: &Context,
    instance: Ptr<Operation>,
) -> Vec<(Ptr<Operation>, AllocationUses)> {
    nested_ops(ctx, instance)
        .into_iter()
        .filter(|&op| Operation::is_op::<StackAllocationOp>(op, ctx))
        .filter_map(|op| {
            let allocation = op.deref(ctx).get_result(0);
            generic_allocation(ctx, allocation).map(|uses| (op, uses))
        })
        .filter(|(_, uses)| uses.loads.iter().all(|load| !load.deref(ctx).has_use()))
        .collect()
}

/// Erase the generic `allocation` and every use of it: its loads and
/// stores, and its operand of each lifetime marker, a marker left naming
/// none with it, as `mono`'s `erase_allocation_mentions` does.
fn erase_allocation(ctx: &mut Context, (allocation, uses): (Ptr<Operation>, AllocationUses)) {
    let value = allocation.deref(ctx).get_result(0);
    for op in uses.loads.into_iter().chain(uses.stores) {
        Operation::erase(op, ctx);
    }
    for marker in uses.markers {
        let named = marker.deref(ctx).operands().collect::<Vec<_>>();
        for index in (0..named.len())
            .rev()
            .filter(|&index| named[index] == value)
        {
            Operation::remove_operand(marker, ctx, index);
        }
        if marker.deref(ctx).get_num_operands() == 0 {
            Operation::erase(marker, ctx);
        }
    }
    Operation::erase(allocation, ctx);
}
