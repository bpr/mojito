//! Omitted arguments, the counterpart of upstream's call binding filling
//! each argument a call leaves out with the callee's default attribute,
//! evaluated in the caller while it emits the call.
//!
//! A call that leaves a slot to its default places the default's operand where
//! the slot goes, positionally or by name ([`Emitter::place_filled`], over
//! [`crate::call_defaults`]'s rules). The default's ops are built at the
//! call, right before its call op ([`Emitter::filled_defaults`]): a literal's
//! constant, materialized at the parameter type as a written literal is; a
//! recorded conversion of one, its constructor's call; or the
//! `kgen.param_constant` of the compile-time application of the lifted default
//! function. A memory-only default, or one its parameter takes by address, is
//! bound to a call-result slot of its own, which a borrowed parameter reads,
//! or lends by address, and an owned one takes. Every value is numbered after
//! the body's and the exits', and every slot declared after the others, once
//! the body is built ([`Emitter::reserve_filled`], [`Emitter::filled_slot`]).

use pliron::context::Context;
use pliron::op::Op;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_ast::ast::FORWARDED_KWARGS_NAME;
use mojito_ast::call::ArgSlot;
use mojito_checked::checked::CheckedKwArg;
use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;
use mojito_dialect::kgen::aggregate::StructCreateOp;
use mojito_dialect::kgen::constant::{Constant, ParamConstantOp, import_constant};
use mojito_dialect::kgen::param::ParamAttr;
use mojito_dialect::kgen::param::domain::closed_type;
use mojito_dialect::kgen::pog::{ArgDefaultKey, ArgDefaultPayload, OptionalType};
use mojito_dialect::lit::var::{Access, LoadConsumeOp, RefLoadOp, RefStoreOp};
use mojito_dialect::mojito::call::optional_name;
use mojito_dialect::mojito::constant::LiteralMaterializeOp;
use mojito_dialect::mojito::slot::{PayloadUseMode, RefMakeOp, VarStoreAttr, VarUseAttr};
use mojito_dialect::place::{Place, UseMode};
use mojito_dialect::type_facts::{literal_materializes_to, simd_storage};
use mojito_dialect::types::import_ty_args;
use mojito_dialect::value::Const;
use mojito_types::origin::Mutability;
use mojito_types::types::{Ty, TyArg};

use crate::call_defaults::{
    Declared, DefaultBindings, Omitted, OmittedDefault, bindings_of, constructed_arguments,
    literal_constant, literal_type, omitted_arguments, passes_positionally,
};
use crate::call_shape::{CallShape, ShapedCallee, Unplaced, place_operands};
use crate::collector_rules::{Bound, CollectedOperands, collected_keywords};
use crate::emitter::{EmitError, Emitter, SlotName};

/// Where a call passes each operand, by index: a written operand's among
/// the call's positional operands then its keyword ones, and, after them,
/// each default it fills, in slot order ([`FilledCall::defaults`]), then
/// the collector it builds for its callee's `**kwargs`, then the one of
/// its `*args` ([`Collected`]).
#[derive(Default)]
pub struct FilledCall {
    pub placed: Vec<usize>,
    pub defaults: Vec<Omitted>,
    pub keywords: Option<Collected>,
    pub collected: Option<Collected>,
}

/// The collector a call passes its callee's `*args` or `**kwargs`: the
/// written operands it gathers, in order, and the index it is passed as,
/// after the defaults.
pub struct Collected {
    pub operands: Vec<usize>,
    pub index: usize,
}

impl FilledCall {
    /// A call passing its operands `placed` as they are written.
    pub fn as_written(placed: Vec<usize>) -> Self {
        Self {
            placed,
            ..Self::default()
        }
    }

    /// Whether the call's `*args` collector gathers its written operand
    /// `written`.
    pub fn gathers(&self, written: usize) -> bool {
        self.collected
            .as_ref()
            .is_some_and(|collected| collected.operands.contains(&written))
    }

    /// The call passing its first written operand, a receiver its callee
    /// declares no parameter for, ahead of the others, which it was placed
    /// without.
    pub fn after_receiver(self) -> Self {
        let collected = |collected: Collected| Collected {
            operands: collected.operands.iter().map(|index| index + 1).collect(),
            index: collected.index + 1,
        };
        Self {
            placed: std::iter::once(0)
                .chain(self.placed.iter().map(|index| index + 1))
                .collect(),
            defaults: self.defaults,
            keywords: self.keywords.map(collected),
            collected: self.collected.map(collected),
        }
    }

    /// Whether the call builds a collector.
    pub const fn collects(&self) -> bool {
        self.collected.is_some() || self.keywords.is_some()
    }

    /// How many operands the call builds beside the written ones.
    pub fn built(&self) -> usize {
        self.defaults.len()
            + usize::from(self.keywords.is_some())
            + usize::from(self.collected.is_some())
    }

    /// The position of the collector among the placed operands, when the
    /// call passes one.
    pub fn collector_position(&self) -> Option<usize> {
        let collected = self.collected.as_ref()?;
        self.placed
            .iter()
            .position(|&index| index == collected.index)
    }

    /// The call's operands in its callee's layout: each written operand
    /// among `written`, and each default among `defaults`, built in
    /// [`Self::defaults`]' order ([`Emitter::filled_defaults`]), each
    /// collector the call builds after them.
    pub fn operands<T: Copy>(&self, written: &[T], defaults: &[T]) -> Vec<T> {
        self.placed
            .iter()
            .map(|&index| {
                written
                    .get(index)
                    .copied()
                    .unwrap_or_else(|| defaults[index - written.len()])
            })
            .collect()
    }
}

impl Emitter<'_> {
    /// What a call of `callee` binds its arguments by.
    pub fn shape(&self, ctx: &Context, callee: ShapedCallee<'_>) -> Result<CallShape, EmitError> {
        callee.shape(ctx).map_err(|error| self.failed(&error))
    }

    /// The order a call of a callee of `shape` passes its written operands in,
    /// its `positions` and its keyword operands `named` by their indexes among
    /// them, and the defaults it fills for the slots it leaves out, under
    /// the call's `bindings`, as upstream's call passes one per declared
    /// parameter: a default goes positionally when every earlier slot is
    /// filled by position, else by name
    /// ([`crate::call_defaults::passes_positionally`]). A call without
    /// keywords whose operands do not bind passes them as written; a call
    /// leaving out a slot it cannot fill (`call.omitted`) and keyword operands
    /// that do not bind (`call.keywords`) are refused.
    pub fn place_filled(
        &self,
        ctx: &Context,
        shape: &CallShape,
        bindings: impl FnOnce() -> Result<DefaultBindings, EmitError>,
        (mut positions, mut named): (Vec<usize>, Vec<(&str, usize)>),
    ) -> Result<FilledCall, EmitError> {
        if shape.variadic().is_some() || shape.kw_variadic().is_some() {
            return self.place_collected(ctx, shape, bindings, (positions, named));
        }
        let defaults = match place_operands(shape, 0, &positions, &named) {
            Ok(placed) => {
                return Ok(FilledCall::as_written(placed));
            }
            // A call without keywords its callee's layout does not bind
            // passes its operands as written, as the fill leaves it.
            Err(Unplaced::Unbound(_)) if named.is_empty() => {
                return Ok(FilledCall::as_written(positions));
            }
            Err(Unplaced::Unbound(_)) => return self.refuse("call.keywords"),
            Err(Unplaced::LeftOut) => {
                let keywords: Vec<&str> = named.iter().map(|(name, _)| *name).collect();
                self.omitted(ctx, shape, &bindings()?, (positions.len(), &keywords))?
            }
        };
        let written = positions.len() + named.len();
        for (index, default) in defaults.iter().enumerate() {
            if passes_positionally(shape, positions.len(), default.slot) {
                positions.push(written + index);
            } else {
                named.push((default.name.as_str(), written + index));
            }
        }
        match place_operands(shape, 0, &positions, &named) {
            Ok(placed) => Ok(FilledCall {
                placed,
                defaults,
                ..FilledCall::default()
            }),
            Err(Unplaced::LeftOut) => self.refuse("call.omitted"),
            Err(Unplaced::Unbound(_)) => self.refuse("call.keywords"),
        }
    }

    /// [`Self::place_filled`] over `positional` operands, then one per
    /// keyword argument among `keywords`, in source order.
    pub fn place_filled_call(
        &self,
        ctx: &Context,
        shape: &CallShape,
        bindings: impl FnOnce() -> Result<DefaultBindings, EmitError>,
        (positional, keywords): (usize, &[CheckedKwArg]),
    ) -> Result<FilledCall, EmitError> {
        let named = keywords
            .iter()
            .enumerate()
            .map(|(index, keyword)| (keyword.name.as_str(), positional + index))
            .collect();
        self.place_filled(ctx, shape, bindings, ((0..positional).collect(), named))
    }

    /// [`Self::place_filled`] for a callee collecting `*args` or
    /// `**kwargs`: the defaults the call leaves out filled first, then its
    /// collectors ([`Self::place_collectors`]).
    fn place_collected(
        &self,
        ctx: &Context,
        shape: &CallShape,
        bindings: impl FnOnce() -> Result<DefaultBindings, EmitError>,
        (mut positions, mut named): (Vec<usize>, Vec<(&str, usize)>),
    ) -> Result<FilledCall, EmitError> {
        let written = positions.len() + named.len();
        let keywords: Vec<&str> = named.iter().map(|(name, _)| *name).collect();
        let Ok(matched) = shape.match_slots(0, positions.len(), &keywords) else {
            return self.refuse("call.keywords");
        };
        let defaults = if matched
            .slots
            .iter()
            .any(|slot| matches!(slot, ArgSlot::Default))
        {
            self.omitted(ctx, shape, &bindings()?, (positions.len(), &keywords))?
        } else {
            Vec::new()
        };
        for (index, default) in defaults.iter().enumerate() {
            if passes_positionally(shape, positions.len(), default.slot) {
                positions.push(written + index);
            } else {
                named.push((default.name.as_str(), written + index));
            }
        }
        let placed = self.place_collectors(shape, (positions, named), written + defaults.len())?;
        Ok(FilledCall { defaults, ..placed })
    }

    /// The order a call of `shape` passes `positions` and its keyword
    /// operands `named` in, every parameter among them, with the collectors it
    /// builds, the first passed as index `built`: the keyword operands no
    /// parameter takes gathered in the one collector of `**kwargs`, the last
    /// operand, which a forwarded one (`**kwargs^`) is itself; and, for a
    /// callee collecting `*args`, each regular parameter's operand, a keyword
    /// one moved to its position, the collector of the rest after them, and
    /// the other keyword operands left by name. A regular parameter left to
    /// its default, which the fill passes no collector for, is refused
    /// (`call.variadic.unfilled`).
    pub fn place_collectors(
        &self,
        shape: &CallShape,
        (positions, mut named): (Vec<usize>, Vec<(&str, usize)>),
        built: usize,
    ) -> Result<FilledCall, EmitError> {
        let mut keywords = None;
        if shape.kw_variadic().is_some() {
            let names: Vec<&str> = named.iter().map(|(name, _)| *name).collect();
            let Ok(matched) = shape.match_slots(0, positions.len(), &names) else {
                return self.refuse("call.keywords");
            };
            if let Some(gathered) = collected_keywords(&matched, &names) {
                let operands = gathered.iter().map(|&keyword| named[keyword].1).collect();
                let mut keyword = 0..;
                named.retain(|_| !keyword.next().is_some_and(|at| gathered.contains(&at)));
                named.push((FORWARDED_KWARGS_NAME, built));
                keywords = Some(Collected {
                    operands,
                    index: built,
                });
            }
        }
        let mut regular = positions;
        let mut collected = None;
        if shape.variadic().is_some() {
            let names: Vec<&str> = named.iter().map(|(name, _)| *name).collect();
            let Some(gathered) = shape
                .match_slots(0, regular.len(), &names)
                .ok()
                .and_then(|matched| CollectedOperands::of(&matched, shape, 0))
            else {
                return self.refuse("call.variadic.unfilled");
            };
            let index = built + usize::from(keywords.is_some());
            collected = Some(Collected {
                operands: gathered
                    .overflow
                    .iter()
                    .map(|&operand| regular[operand])
                    .collect(),
                index,
            });
            regular = gathered
                .regular
                .iter()
                .map(|bound| match *bound {
                    Bound::Positional(operand) => regular[operand],
                    Bound::Keyword(operand) => named[operand].1,
                })
                .chain([index])
                .collect();
            let moved = gathered.moved();
            let mut keyword = 0..;
            named.retain(|_| !keyword.next().is_some_and(|at| moved.contains(&at)));
        }
        match place_operands(shape, 0, &regular, &named) {
            Ok(placed) => Ok(FilledCall {
                placed,
                defaults: Vec::new(),
                keywords,
                collected,
            }),
            Err(Unplaced::LeftOut) => self.refuse("call.omitted"),
            Err(Unplaced::Unbound(_)) => self.refuse("call.keywords"),
        }
    }

    /// The bindings a call of `callee`, resolved as `name`, of `shape`, at
    /// compile-time arguments `instantiated`, on a receiver of type `receiver`
    /// when it has one, closes its defaults over ([`bindings_of`]).
    pub fn callee_bindings(
        &self,
        ctx: &Context,
        (name, callee, shape): (&str, ShapedCallee<'_>, &CallShape),
        receiver: Option<TypeHandle>,
        instantiated: &[TyArg],
    ) -> Result<DefaultBindings, EmitError> {
        import_ty_args(ctx, instantiated)
            .and_then(|instantiated| {
                bindings_of(
                    ctx,
                    (name, callee, shape),
                    receiver,
                    &instantiated,
                    self.name,
                    self.declarations,
                )
            })
            .map_err(|error| self.failed(&error))
    }

    /// The operands of `defaults`, built at the call at `location`, right
    /// before its call op: the default's value, passed as it is when
    /// register-passable and not taken by address, else bound to its
    /// call-result slot, which the parameter reads, lends, or takes.
    pub fn filled_defaults(
        &mut self,
        ctx: &mut Context,
        defaults: &[Omitted],
        location: &SourceSpan,
    ) -> Result<Vec<Value>, EmitError> {
        self.at(Some(location.clone()), |this| {
            this.filled_defaults_spanned(ctx, defaults, location)
        })
    }

    /// [`Self::filled_defaults`] with each op at the current location and
    /// each register spanned at `span`, as the fill builds a store's
    /// defaults at its setter's location, their registers at its value's
    /// span.
    pub fn filled_defaults_spanned(
        &mut self,
        ctx: &mut Context,
        defaults: &[Omitted],
        span: &SourceSpan,
    ) -> Result<Vec<Value>, EmitError> {
        self.begin_fill();
        let mut operands = Vec::with_capacity(defaults.len());
        for default in defaults {
            let value = self.evaluate_default(ctx, default, span)?;
            let operand = if self.register_passable(ctx, default.ty)? && !default.by_address {
                value.0
            } else {
                self.bind_default(ctx, value, default, span)?
            };
            operands.push(operand);
        }
        Ok(operands)
    }

    /// The arguments a call of a callee of `shape` passing `positional`
    /// operands and the keyword operands `keywords` names leaves out, under
    /// `bindings`; one it cannot fill is refused (`call.omitted`).
    fn omitted(
        &self,
        ctx: &Context,
        shape: &CallShape,
        bindings: &DefaultBindings,
        passed: (usize, &[&str]),
    ) -> Result<Vec<Omitted>, EmitError> {
        let declared = Declared {
            declarations: self.declarations,
            types: self.types,
        };
        omitted_arguments(ctx, shape, bindings, passed, declared)
            .or_else(|_| self.refuse("call.omitted"))
    }

    /// The value `default` takes at `location`, and its reservation: a
    /// literal's constant materialized at the parameter type, a recorded
    /// conversion's constructor run on its literal, or the compile-time
    /// value of the lifted default function under the call's bindings.
    fn evaluate_default(
        &mut self,
        ctx: &mut Context,
        default: &Omitted,
        location: &SourceSpan,
    ) -> Result<(Value, usize), EmitError> {
        match default.default {
            OmittedDefault::Applied(application) => {
                let constant = Constant::expression(ctx, ParamAttr(application), default.ty);
                Ok(self.filled_attribute(ctx, (default.ty, constant), location))
            }
            OmittedDefault::Constant(constant) => {
                self.evaluate_constant(ctx, constant, default.ty, location)
            }
        }
    }

    /// `default`, a literal or a recorded conversion of one, evaluated at the
    /// parameter type `ty` at `location`: a conversion's argument, then its
    /// constructor's `kgen.call` under the call's bindings, or, for a default
    /// no checked conversion recorded, at the arguments of the type it builds;
    /// a literal's constant, then its materialization.
    fn evaluate_constant(
        &mut self,
        ctx: &mut Context,
        default: ArgDefaultKey,
        ty: TypeHandle,
        location: &SourceSpan,
    ) -> Result<(Value, usize), EmitError> {
        let ArgDefaultPayload::Construct {
            target,
            arg,
            parameter,
            arguments,
        } = default.get(ctx).clone()
        else {
            let literal_ty = literal_type(ctx, default).map_err(|error| self.failed(&error))?;
            let constant = literal_constant(ctx, default).map_err(|error| self.failed(&error))?;
            let literal = self.filled_constant(ctx, (literal_ty, &constant), location)?;
            return Ok(self.materialize_filled(ctx, literal, (literal_ty, ty), location));
        };
        let at = match parameter {
            OptionalType::Some(parameter) => parameter,
            OptionalType::Absent => literal_type(ctx, arg).map_err(|error| self.failed(&error))?,
        };
        let (argument, _) = self.evaluate_constant(ctx, arg, at, location)?;
        let arguments = if arguments.is_empty() {
            constructed_arguments(ctx, &target, ty, self.declarations)
                .map_err(|error| self.failed(&error))?
        } else {
            arguments
        };
        self.library_call(ctx, (&target, arguments), vec![argument], (ty, location))
    }

    /// The `kgen.param_constant` of `constant` typed `ty` at `location`,
    /// and its reservation.
    pub fn filled_constant(
        &mut self,
        ctx: &mut Context,
        (ty, constant): (TypeHandle, &Const),
        location: &SourceSpan,
    ) -> Result<(Value, usize), EmitError> {
        let attribute = import_constant(ctx, constant, ty).map_err(|error| self.failed(&error))?;
        Ok(self.filled_attribute(ctx, (ty, attribute), location))
    }

    /// [`Self::filled_constant`] of the constant `attribute`.
    fn filled_attribute(
        &mut self,
        ctx: &mut Context,
        (ty, attribute): (TypeHandle, Constant),
        location: &SourceSpan,
    ) -> (Value, usize) {
        let result = self.reserve_filled(location);
        let op = ParamConstantOp::new(ctx, attribute, ty).get_operation();
        let reservation = result.0;
        self.define_filled(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        (value, reservation)
    }

    /// `literal`, of type `found`, materialized at the parameter type `target`
    /// at `location`: a `SIMD`'s `!kgen.simd` storage's
    /// `mojito.literal_materialize` and the struct created over it, the
    /// struct's value reserved before the storage's; any other literal as it
    /// is.
    fn materialize_filled(
        &mut self,
        ctx: &mut Context,
        (literal, reservation): (Value, usize),
        (found, target): (TypeHandle, TypeHandle),
        location: &SourceSpan,
    ) -> (Value, usize) {
        let Some(storage_ty) =
            simd_storage(ctx, target).filter(|_| literal_materializes_to(ctx, found, target))
        else {
            return (literal, reservation);
        };
        let created = self.reserve_filled(location);
        let storage = self.reserve_filled(location);
        let op = LiteralMaterializeOp::new(ctx, literal, storage_ty).get_operation();
        self.define_filled(ctx, op, &[storage]);
        let field = op.deref(ctx).get_result(0);
        self.value_tys.insert(field, storage_ty);
        let op = StructCreateOp::new(ctx, vec![field], target).get_operation();
        let reservation = created.0;
        self.define_filled(ctx, op, &[created]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, target);
        (value, reservation)
    }

    /// Bind `value`, `default`'s value and its reservation, to its call-result
    /// slot at `location`, and return the operand: an owned parameter takes
    /// the slot's value, one taking its argument by address the slot's
    /// immutable reference, and any other reads it.
    fn bind_default(
        &mut self,
        ctx: &mut Context,
        value: (Value, usize),
        default: &Omitted,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let ty = default.ty;
        // A conversion's constructor call writes the slot in place; a
        // materialized compile-time value is bound as a written one is.
        let in_place = !matches!(default.default, OmittedDefault::Applied(_));
        let slot = self.filled_result_slot(ctx, value, (ty, in_place))?;
        if default.owned {
            return self.filled_slot_forward(ctx, slot, ty, location);
        }
        if default.by_address {
            return self.filled_slot_reference(ctx, slot, (ty, Mutability::Immutable), location);
        }
        let result = self.reserve_filled(location);
        let place = Place::root(slot, Some(ty));
        let (root, attr, _) = self.place_operand(ctx, &place)?;
        let op = RefLoadOp::new(ctx, root, Some(Access::Place(attr)), ty).get_operation();
        self.define_filled(ctx, op, &[result]);
        let read = op.deref(ctx).get_result(0);
        self.value_tys.insert(read, ty);
        Ok(read)
    }

    /// The call-result slot of `value`, a value of type `ty` the fill
    /// reserved as `reservation`, which its `lit.var.store` binds, built
    /// `in_place` when the call making it writes the slot.
    pub fn filled_result_slot(
        &mut self,
        ctx: &mut Context,
        (value, reservation): (Value, usize),
        (ty, in_place): (TypeHandle, bool),
    ) -> Result<VarId, EmitError> {
        let slot = self.filled_slot(ctx, ty, SlotName::CallResult(reservation));
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Some(ty),
            in_place,
        });
        let op = RefStoreOp::new(ctx, value, self.slot(slot)?, Some(access)).get_operation();
        self.define(ctx, op, &[]);
        Ok(slot)
    }

    /// The value of type `ty` forwarded out of `slot`, a slot of the fill's,
    /// at `location`, to the parameter taking it.
    pub fn filled_slot_forward(
        &mut self,
        ctx: &mut Context,
        slot: VarId,
        ty: TypeHandle,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let result = self.reserve_filled(location);
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::Forward),
            constructor: optional_name(None),
        });
        let op = LoadConsumeOp::new(ctx, self.slot(slot)?, access, ty).get_operation();
        self.define_filled(ctx, op, &[result]);
        let taken = op.deref(ctx).get_result(0);
        self.value_tys.insert(taken, ty);
        Ok(taken)
    }

    /// The reference, as mutable as `mutability`, to `slot`, a slot of the
    /// fill's holding a `ty`, at `location`.
    pub fn filled_slot_reference(
        &mut self,
        ctx: &mut Context,
        slot: VarId,
        (ty, mutability): (TypeHandle, Mutability),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let result = self.reserve_filled(location);
        let place = Place::root(slot, Some(ty));
        let (root, attr, _) = self.place_operand(ctx, &place)?;
        let handle_ty = self
            .handle_ty(ctx, &place, false, Some(&mutability))?
            .unwrap_or_else(|| closed_type(ctx, &Ty::error()));
        let op = RefMakeOp::new(ctx, root, attr, handle_ty).get_operation();
        self.define_filled(ctx, op, &[result]);
        let address = op.deref(ctx).get_result(0);
        self.value_tys.insert(address, handle_ty);
        Ok(address)
    }
}
