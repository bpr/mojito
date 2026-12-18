//! Upstream's `inlineRegion` (`lib/TransformUtils/InliningUtils.cpp`) with
//! `takeBody` false, which `AutomaticInline` splices a callee with, over a
//! `kgen.call` of a `kgen.func` whose body is one straight-line block.
//!
//! [`inline_region`] does what `CallOp::prepInline` and `inlineRegion` do:
//!
//! - it builds an `hlcf.loop` labeled `inlined_cf_scope` before the call,
//!   with the call's result type and no operands;
//! - it maps each argument of the callee's block to the call operand at
//!   its position, through an [`IrMapping`] seeded before any op is cloned,
//!   and clones each op of the block into the scope with
//!   [`clone_operation`];
//! - it rewrites the block's `hlcf.return` as an `hlcf.break` of the scope,
//!   and replaces the call by the scope's result.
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
//! - the value the clone returns takes the call's type;
//! - each clone's value is named after its callee register past the
//!   caller's last, and spans the call's result; each clone's own location
//!   is the callee's inlined at the call, or the call's for a `nodebug` or
//!   `builtin` callee; a `kgen.source_loc` gains the call's site, and a
//!   `kgen.param_assert` is marked spliced;
//! - a call passing its result slot gets a `None` constant for its value.
//!
//! A callee whose block holds a region op or ends otherwise, which raises
//! or forwards to removed arguments, a call that raises or passes
//! compile-time registers, and a callee with compile-time parameters, keep
//! the call: R3236 ports those splices.

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::UnitAttr;
use pliron::common_traits::Named;
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::irbuild::cloning::{IrMapping, clone_operation};
use pliron::irbuild::listener::DummyListener;
use pliron::irbuild::rewriter::IRRewriter;
use pliron::linked_list::ContainsLinkedList;
use pliron::location::{Location, Source};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;
use pliron::uniqued_any;
use pliron::value::Value;

use mojito_checked::declaration::InlineLevel;
use mojito_mir::mir::splice::{
    CallerInstances, EntryBinding, caller_instances, entry_bindings, stored_ty,
};
use mojito_mir::mir::{
    Const, ParameterBinding, Signature as MirSignature, SourcePoint, entry_parameter_ty,
    parameter_bindings_of,
};
use mojito_types::types::{Ty, TyKind, erase_origins};

use super::callees::Callees;
use super::trivial_types::TrivialTypes;
use crate::fold::{defined_by, materialize_constant};
use crate::hlcf::ops::{BreakOp, INLINED_CF_SCOPE, LoopOp, ReturnOp, new_op, set_label};
use crate::import::{pointer_conversion, register_name};
use crate::kgen::call::{CallOp, CallOpInterface, RaiseEdgeInterface};
use crate::kgen::comptime::{ATTR_KEY_MOJITO_SPLICED, ParamAssertOp};
use crate::kgen::constant::SourceLocOp;
use crate::location::{inlined_location, location_span, value_location, without_origin};
use crate::mojito::constant::{PayloadPoint, PayloadSite};
use crate::mojito::{ATTR_KEY_MOJITO_BODY, BodyAttr, CalleeParams};
use crate::pop::memory::{
    PointerBitcastOp, StackAllocLifetimeEndOp, StackAllocLifetimeStartOp, StackAllocationOp,
    StoreOp,
};
use crate::pop::scalar::SelectOp;
use crate::rewriter::{arguments, named_register_bound, region_block, results, terminator};
use crate::types::import_type;

/// The scope [`inline_region`] built in place of a call.
pub struct InlinedScope {
    /// The `hlcf.loop` labeled `inlined_cf_scope`.
    pub scope: Ptr<Operation>,
    /// Whether the callee's block had one return and it ended the block,
    /// so the scope is left by one break, at its end.
    pub single_exit: bool,
}

/// Splice `callee`, the `kgen.func` `call` names, in place of `call`, as
/// upstream's `inlineRegion` does; `None`, the call kept, for a shape the
/// splice does not take (see [the module docs](self)).
///
/// `next` is the register the next value the splice makes is named after,
/// `None` in a module whose values have no names: the clones of the
/// callee's values are numbered from it, and it moves past them.
///
/// # Errors
///
/// A type or declaration the module cannot export.
pub fn inline_region(
    ctx: &mut Context,
    call: CallOp,
    callee: Ptr<Operation>,
    next: &mut Option<u32>,
    (types, callees): (&TrivialTypes, &Callees),
) -> Result<Option<InlinedScope>> {
    let Some(plan) = Splice::plan(ctx, call, callee, *next, (types, callees))? else {
        return Ok(None);
    };
    Ok(Some(plan.apply(ctx, next, types)?))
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
}

/// One splice, decided before the IR changes.
struct Splice {
    call: Ptr<Operation>,
    callee: Ptr<Operation>,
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
}

impl Splice {
    /// The splice of `callee` at `call`, or `None` when it keeps the call.
    fn plan(
        ctx: &Context,
        call: CallOp,
        callee: Ptr<Operation>,
        next: Option<u32>,
        (types, callees): (&TrivialTypes, &Callees),
    ) -> Result<Option<Self>> {
        let Some(symbol) = call.callee(ctx).map(|callee| callee.symbol) else {
            return Ok(None);
        };
        let Some(declared) = callees.callee(ctx, &symbol)? else {
            return Ok(None);
        };
        let declaration = &declared.declaration;
        let Some(operands) = call.call_operands(ctx) else {
            return Ok(None);
        };
        let body = callee.deref(ctx);
        let removals = body.attributes.get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY);
        let raising_callee = removals.is_some_and(|removals| {
            matches!(
                removals.error_slot,
                crate::kgen::pog::OptionalNumber::Some(_)
            ) || !removals.removed_args.is_empty()
        });
        drop(body);
        if !declaration.param_decls.is_empty()
            || call.raises(ctx)
            || !operands.registers.is_empty()
            || raising_callee
        {
            return Ok(None);
        }
        let block = region_block(ctx, callee, 0);
        let term = terminator(ctx, block);
        let straight = block.deref(ctx).iter(ctx).all(|op| {
            op.deref(ctx).num_regions() == 0
                && (op == term) == Operation::is_op::<ReturnOp>(op, ctx)
        });
        if !straight || !Operation::is_op::<ReturnOp>(term, ctx) {
            return Ok(None);
        }
        let export = |value: Value| types.export(ctx, value.get_type(ctx));
        let entries = arguments(ctx, block);
        let entry_tys = entries
            .iter()
            .map(|entry| export(*entry))
            .collect::<Result<Vec<Ty>>>()?;
        let signature = MirSignature::of(Some(declaration));
        let slot_tys: Vec<Option<Ty>> = (0..entries.len())
            .map(|slot| {
                signature.param_ty_with(slot, |slot| {
                    entry_tys.get(slot).map(entry_parameter_ty).cloned()
                })
            })
            .collect();
        let mut bindings = parameter_bindings_of(signature, &slot_tys, types.declarations());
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
        let returned = if operands.result_slot.is_some()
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
        let held = body_types(ctx, types, block, &entries)?;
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
        // reaches a concrete call.
        let returns_value = Operation::get_op::<ReturnOp>(term, ctx)
            .and_then(|term| term.value(ctx))
            .is_some();
        if bindings.contains(&EntryBinding::Out)
            || (returned == Returned::Value && (value.is_none() || !returns_value))
            || (next.is_some() && entries.iter().any(|entry| entry.given_name(ctx).is_none()))
        {
            return Ok(None);
        }
        Ok(Some(Self {
            call: call.get_operation(),
            callee,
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
        }))
    }

    /// Make the splice: the scope and the clones in it, the call's operands
    /// bound before it, and the call replaced by it.
    fn apply(
        mut self,
        ctx: &mut Context,
        next: &mut Option<u32>,
        types: &TrivialTypes,
    ) -> Result<InlinedScope> {
        let base = *next;
        if let Some(next) = next {
            *next += named_register_bound(ctx, self.callee).unwrap_or(0);
        }
        let at = CallSite::of(
            ctx,
            self.call,
            self.value.as_ref().map(|(value, _)| *value),
            base.is_some(),
        );
        let mut map = IrMapping::new();
        let mut stored = Vec::new();
        for (entry, binding, entry_ty) in std::mem::take(&mut self.bound) {
            let name = base
                .zip(given_register(ctx, entry))
                .map(|(base, reg)| base + reg);
            let made = match binding {
                EntryBinding::Operand(operand) => {
                    map.map_value(entry, operand);
                    continue;
                }
                EntryBinding::Converted(operand) => {
                    let ty = import_type(ctx, &entry_ty)?;
                    let op = pointer_conversion(ctx, operand, ty);
                    at.place(ctx, op, vec![at.span.clone()]);
                    op.deref(ctx).get_result(0)
                }
                EntryBinding::Stored(operand) => {
                    let ty = import_type(ctx, &entry_ty)?;
                    let allocation = StackAllocationOp::new(ctx, ty).get_operation();
                    at.place(ctx, allocation, vec![at.span.clone()]);
                    let address = allocation.deref(ctx).get_result(0);
                    name_value(ctx, address, name);
                    let start = StackAllocLifetimeStartOp::new(ctx, vec![address]);
                    at.place(ctx, start.get_operation(), Vec::new());
                    let operand_ty = types.export(ctx, operand.get_type(ctx))?;
                    let pointer = viewed_as(ctx, &at, (address, &entry_ty), &operand_ty, next)?;
                    let store = StoreOp::new(ctx, operand, pointer);
                    at.place(ctx, store.get_operation(), Vec::new());
                    stored.push(address);
                    map.map_value(entry, address);
                    continue;
                }
                EntryBinding::Out => {
                    return input_err_noloc!("the splice binds no initializer's `out self`");
                }
            };
            name_value(ctx, made, name);
            map.map_value(entry, made);
        }
        let result_types = match (&self.value, self.returned) {
            (Some((value, _)), Returned::Value) => vec![value.get_type(ctx)],
            _ => Vec::new(),
        };
        let scope = LoopOp::new(
            ctx,
            Vec::new(),
            result_types,
            Some(INLINED_CF_SCOPE.to_string()),
        )
        .get_operation();
        let scope_spans = match (&self.value, self.returned) {
            (Some((value, _)), Returned::Value) => vec![at.value_span(ctx, *value)],
            _ => Vec::new(),
        };
        at.place(ctx, scope, scope_spans);
        let scope_block = BasicBlock::new(ctx, None, Vec::new());
        scope_block.insert_at_front(scope.deref(ctx).get_region(0), ctx);
        let term = terminator(ctx, self.block);
        let ops: Vec<_> = self.block.deref(ctx).iter(ctx).collect();
        for op in ops.into_iter().filter(|op| *op != term) {
            let clone = clone_operation(
                op,
                ctx,
                &mut IRRewriter::<DummyListener>::default(),
                &mut map,
            );
            clone.insert_at_back(scope_block, ctx);
            self.adapt(ctx, types, &at, (op, clone), base)?;
        }
        let returned = Operation::get_op::<ReturnOp>(term, ctx)
            .and_then(|term| term.value(ctx))
            .map(|value| map.lookup_value(value).unwrap_or(value));
        let carried: Vec<Value> = returned
            .into_iter()
            .filter(|_| self.returned == Returned::Value)
            .collect();
        let exit = new_op::<BreakOp>(ctx, Vec::new(), carried.clone(), 0).get_operation();
        set_label(ctx, exit, Some(INLINED_CF_SCOPE.to_string()));
        if next.is_none() {
            let loc = ctx_loc(ctx, self.call);
            exit.deref_mut(ctx).set_loc(loc);
        }
        exit.insert_at_back(scope_block, ctx);
        if let (Some(returned), Some((_, ty))) = (carried.first(), &self.value) {
            self.retype_returned(ctx, types, *returned, ty)?;
        }
        if !stored.is_empty() {
            let end = StackAllocLifetimeEndOp::new(ctx, stored).get_operation();
            at.place(ctx, end, Vec::new());
        }
        if let Some((value, _)) = self.value {
            match self.returned {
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
        merge_callee_removals(ctx, self.call, self.callee);
        Operation::erase(self.call, ctx);
        Ok(InlinedScope {
            scope,
            single_exit: true,
        })
    }

    /// Name, locate, and retype `clone`, the clone of the callee's `op`, as
    /// MIR's splice renumbers, relocates, and retypes the callee's body.
    fn adapt(
        &mut self,
        ctx: &Context,
        types: &TrivialTypes,
        at: &CallSite,
        (op, clone): (Ptr<Operation>, Ptr<Operation>),
        base: Option<u32>,
    ) -> Result<()> {
        let pairs: Vec<(Value, Value)> = results(ctx, op)
            .into_iter()
            .zip(results(ctx, clone))
            .collect();
        for (original, made) in &pairs {
            let name = base
                .zip(given_register(ctx, *original))
                .map(|(base, reg)| base + reg);
            name_value(ctx, *made, name);
            if !self.instances.is_empty() {
                let exported = types.export(ctx, made.get_type(ctx))?;
                let retyped = self.instances.retyped(&exported);
                if retyped != exported {
                    let ty = import_type(ctx, &retyped)?;
                    made.set_type(ctx, ty);
                }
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
        }
        Ok(())
    }

    /// Give `returned`, the value the clone returns, and each case of a
    /// `pop.select` defining it, the call's type `ty`: every one when the
    /// callee returns a reference, and otherwise each whose type is `ty`
    /// with its origins erased, as MIR's `retype_returned` does.
    fn retype_returned(
        &self,
        ctx: &Context,
        types: &TrivialTypes,
        returned: Value,
        ty: &Ty,
    ) -> Result<()> {
        let mut values = vec![returned];
        if let Some(select) = defined_by::<SelectOp>(ctx, returned) {
            let operation = select.get_operation();
            values.extend((1..3).map(|index| operation.deref(ctx).get_operand(index)));
        }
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
    /// The site a `kgen.source_loc` of the callee gains.
    site: Option<PayloadSite>,
}

impl CallSite {
    fn of(ctx: &Context, call: Ptr<Operation>, value: Option<Value>, fused: bool) -> Self {
        let location = ctx_loc(ctx, call);
        let own = match location {
            Location::Fused {
                metadata: None,
                locations,
            } if fused => locations.first().cloned().unwrap_or(Location::Unknown),
            _ if fused => Location::Unknown,
            other => other,
        };
        let span = value.map_or(Location::Unknown, |value| {
            without_origin(value_location(ctx, value))
        });
        let site = value.and_then(|value| source_site(ctx, &value_location(ctx, value)));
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
        let own = match location {
            Location::Fused {
                metadata: None,
                locations,
            } if self.fused => locations.first().cloned().unwrap_or(Location::Unknown),
            _ if self.fused => Location::Unknown,
            other => other.clone(),
        };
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
    let name = *next;
    if let Some(next) = next {
        *next += 1;
    }
    name_value(ctx, made, name);
    Ok(made)
}

/// Every MIR type the values of `block`, the callee's, and its `entries`
/// hold.
fn body_types(
    ctx: &Context,
    types: &TrivialTypes,
    block: Ptr<BasicBlock>,
    entries: &[Value],
) -> Result<Vec<Ty>> {
    let mut values = entries.to_vec();
    for op in block.deref(ctx).iter(ctx) {
        values.extend(results(ctx, op));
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
