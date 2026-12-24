//! Omitted arguments, the counterpart of upstream's call binding filling
//! each argument a call leaves out with the callee's default attribute,
//! evaluated in the caller while it emits the call.
//!
//! A call that leaves a slot to its default places the default's operand
//! where the slot goes, positionally or by name as the lowering's argument
//! fill places it ([`Emitter::place_filled`], over
//! [`mojito_ir::call_defaults`]'s rules). The default's ops are built at
//! the call, right before its call op ([`Emitter::filled_defaults`]): a
//! literal's constant, materialized at the parameter type as a written
//! literal is; a recorded conversion of one, its constructor's call; or
//! the `kgen.param_constant` of the compile-time application of the lifted
//! default function. A memory-only default, or one its parameter takes by
//! address, is bound to a call-result slot of its own, which a borrowed
//! parameter reads, or lends by address, and an owned one takes. Every
//! value is numbered after the body's and the exits', and every slot
//! declared after the others, as the lowering's fill numbers and declares
//! them once the body is lowered ([`Emitter::reserve_filled`],
//! [`Emitter::filled_slot`]).

use pliron::context::Context;
use pliron::op::Op;
use pliron::value::Value;

use mojito_ast::ast::FORWARDED_KWARGS_NAME;
use mojito_ast::call::ArgSlot;
use mojito_checked::checked::{CheckedConst, CheckedKwArg};
use mojito_checked::declarations::receiver_value_ty;
use mojito_common::token::SourceSpan;
use mojito_dialect::kgen::aggregate::StructCreateOp;
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::lit::var::{Access, LoadConsumeOp, RefLoadOp, RefStoreOp};
use mojito_dialect::mojito::call::optional_name;
use mojito_dialect::mojito::constant::LiteralMaterializeOp;
use mojito_dialect::mojito::slot::{PayloadUseMode, RefMakeOp, VarStoreAttr, VarUseAttr};
use mojito_dialect::types::import_type;
use mojito_hir::hir::VarId;
use mojito_ir::call_defaults::{
    DefaultBindings, Omitted, OmittedDefault, bindings_of, constructed_arguments, literal_constant,
    literal_type, omitted_arguments, passed_bindings, passes_positionally,
    requirement_self_bindings,
};
use mojito_ir::call_shape::{CallShape, ShapedCallee, Unplaced, place_operands};
use mojito_ir::collectors::{Bound, CollectedOperands, collected_keywords};
use mojito_ir::{Const, MirPlace, UseMode, mir_place_handle_ty};
use mojito_types::origin::Mutability;
use mojito_types::types::{Ty, TyArg, literal_materializes_to, simd_storage};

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
    /// The order a call of `callee` passes its written operands in, its
    /// `positions` and its keyword operands `named` by their indexes among
    /// them, and the defaults it fills for the slots it leaves out, under
    /// the call's `bindings`, as upstream's call passes one per declared
    /// parameter and the lowering's fill places them: a default goes
    /// positionally when every earlier slot is filled by position, else by
    /// name ([`mojito_ir::call_defaults::passes_positionally`]). A call
    /// without keywords whose operands do not bind passes them as written;
    /// a call leaving out a slot it cannot fill (`call.omitted`) and
    /// keyword operands that do not bind (`call.keywords`) are refused.
    pub fn place_filled(
        &self,
        callee: ShapedCallee<'_>,
        bindings: impl FnOnce() -> DefaultBindings,
        (mut positions, mut named): (Vec<usize>, Vec<(&str, usize)>),
    ) -> Result<FilledCall, EmitError> {
        let shape = callee.shape();
        if shape.variadic.is_some() || shape.kw_variadic.is_some() {
            return self.place_collected(callee, bindings, (positions, named));
        }
        let defaults = match place_operands(&shape, 0, &positions, &named) {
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
                let Ok(defaults) = omitted_arguments(
                    callee,
                    &bindings(),
                    (0, positions.len(), &keywords),
                    self.declarations,
                ) else {
                    return self.refuse("call.omitted");
                };
                defaults
            }
        };
        let written = positions.len() + named.len();
        for (index, default) in defaults.iter().enumerate() {
            if passes_positionally(callee, 0, positions.len(), default.slot) {
                positions.push(written + index);
            } else {
                named.push((default.name.as_str(), written + index));
            }
        }
        match place_operands(&shape, 0, &positions, &named) {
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
        callee: ShapedCallee<'_>,
        bindings: impl FnOnce() -> DefaultBindings,
        (positional, keywords): (usize, &[CheckedKwArg]),
    ) -> Result<FilledCall, EmitError> {
        let named = keywords
            .iter()
            .enumerate()
            .map(|(index, keyword)| (keyword.name.as_str(), positional + index))
            .collect();
        self.place_filled(callee, bindings, ((0..positional).collect(), named))
    }

    /// [`Self::place_filled`] for a callee collecting `*args` or
    /// `**kwargs`: the defaults the call leaves out filled first, then its
    /// collectors ([`Self::place_collectors`]).
    fn place_collected(
        &self,
        callee: ShapedCallee<'_>,
        bindings: impl FnOnce() -> DefaultBindings,
        (mut positions, mut named): (Vec<usize>, Vec<(&str, usize)>),
    ) -> Result<FilledCall, EmitError> {
        let shape = callee.shape();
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
            let Ok(defaults) = omitted_arguments(
                callee,
                &bindings(),
                (0, positions.len(), &keywords),
                self.declarations,
            ) else {
                return self.refuse("call.omitted");
            };
            defaults
        } else {
            Vec::new()
        };
        for (index, default) in defaults.iter().enumerate() {
            if passes_positionally(callee, 0, positions.len(), default.slot) {
                positions.push(written + index);
            } else {
                named.push((default.name.as_str(), written + index));
            }
        }
        let placed = self.place_collectors(&shape, (positions, named), written + defaults.len())?;
        Ok(FilledCall { defaults, ..placed })
    }

    /// The order a call of `shape` passes `positions` and its keyword
    /// operands `named` in, every parameter among them, with the
    /// collectors it builds, the first passed as index `built`, as the
    /// lowering's fill places them (`build_keyword_collector`,
    /// `build_collector`): the keyword operands no parameter takes gathered
    /// in the one collector of `**kwargs`, the last operand, which a
    /// forwarded one (`**kwargs^`) is itself; and, for a callee collecting
    /// `*args`, each regular parameter's operand, a keyword one moved to
    /// its position, the collector of the rest after them, and the other
    /// keyword operands left by name. A regular parameter left to its
    /// default, which the fill passes no collector for, is refused
    /// (`call.variadic.unfilled`).
    pub fn place_collectors(
        &self,
        shape: &CallShape<'_>,
        (positions, mut named): (Vec<usize>, Vec<(&str, usize)>),
        built: usize,
    ) -> Result<FilledCall, EmitError> {
        let mut keywords = None;
        if shape.kw_variadic.is_some() {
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
        if shape.variadic.is_some() {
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

    /// The bindings a call of `callee`, resolved as `name`, at compile-time
    /// arguments `instantiated`, on a receiver of type `receiver` when it
    /// has one, closes its defaults over, as the lowering's fill binds them
    /// ([`mojito_ir::call_defaults::bindings_of`]): a declared callee's own
    /// binders and those in scope around it; a requirement's, with its
    /// trait's `_Self` and its abstract `Self` the receiver's value type. A
    /// call passes no compile-time argument the instantiated ones do not
    /// carry.
    pub fn callee_bindings(
        &self,
        (name, callee): (&str, ShapedCallee<'_>),
        receiver: Option<&Ty>,
        instantiated: &[TyArg],
    ) -> DefaultBindings {
        let receiver = receiver.map(receiver_value_ty);
        match callee {
            ShapedCallee::Declared(declaration) => DefaultBindings {
                bound: bindings_of(
                    name,
                    declaration,
                    (instantiated, &|_, _| None),
                    receiver,
                    self.name,
                    self.declarations,
                ),
                self_type: None,
            },
            ShapedCallee::Required(requirement) => {
                let mut bound =
                    passed_bindings(&requirement.param_decls, instantiated, &|_, _| None);
                if let Some(receiver) = receiver {
                    bound.extend(requirement_self_bindings(
                        requirement,
                        receiver,
                        self.declarations,
                    ));
                }
                DefaultBindings {
                    bound,
                    self_type: receiver.cloned(),
                }
            }
        }
    }

    /// The operands of `defaults`, built at the call at `location`, right
    /// before its call op, as the lowering's fill builds each
    /// (`evaluate_default`, `bind_temporary`): the default's value, passed
    /// as it is when register-passable and not taken by address, else bound
    /// to its call-result slot, which the parameter reads, lends, or takes.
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
            let operand = if self.declarations.register_passable(&default.ty) && !default.by_address
            {
                value.0
            } else {
                self.bind_default(ctx, value, default, span)?
            };
            operands.push(operand);
        }
        Ok(operands)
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
        match &default.default {
            OmittedDefault::Applied(application) => self.filled_constant(
                ctx,
                (&default.ty, &Const::Param(application.clone())),
                location,
            ),
            OmittedDefault::Constant(constant) => {
                self.evaluate_constant(ctx, constant, &default.ty, location)
            }
        }
    }

    /// `default`, a literal or a recorded conversion of one, evaluated at
    /// the parameter type `ty` at `location`, as the lowering's
    /// `evaluate_constant` builds it: a conversion's argument, then its
    /// constructor's `kgen.call` under the call's bindings, or, for a
    /// default no checked conversion recorded, at the arguments of the type
    /// it builds; a literal's constant, then its materialization.
    fn evaluate_constant(
        &mut self,
        ctx: &mut Context,
        default: &CheckedConst,
        ty: &Ty,
        location: &SourceSpan,
    ) -> Result<(Value, usize), EmitError> {
        let CheckedConst::Construct {
            target,
            arg,
            parameter,
            instantiated_args,
        } = default
        else {
            let literal_ty = literal_type(default);
            let literal =
                self.filled_constant(ctx, (&literal_ty, &literal_constant(default)), location)?;
            return self.materialize_filled(ctx, literal, (&literal_ty, ty), location);
        };
        let at = parameter.clone().unwrap_or_else(|| literal_type(arg));
        let (argument, _) = self.evaluate_constant(ctx, arg, &at, location)?;
        let arguments = if instantiated_args.is_empty() {
            constructed_arguments(target, ty, self.declarations)
        } else {
            instantiated_args.clone()
        };
        self.library_call(ctx, (target, &arguments), vec![argument], (ty, location))
    }

    /// The `kgen.param_constant` of `constant` typed `ty` at `location`,
    /// and its reservation.
    pub fn filled_constant(
        &mut self,
        ctx: &mut Context,
        (ty, constant): (&Ty, &Const),
        location: &SourceSpan,
    ) -> Result<(Value, usize), EmitError> {
        let result = self.reserve_filled(location);
        let op = self.param_constant_op(ctx, ty, constant)?;
        let reservation = result.0;
        self.define_filled(ctx, op, &[result]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty.clone());
        Ok((value, reservation))
    }

    /// `literal`, of type `found`, materialized at the parameter type
    /// `target` at `location`, as the lowering's fill materializes it: a
    /// `SIMD`'s `!kgen.simd` storage's `mojito.literal_materialize` and the
    /// struct created over it, the struct's value reserved before the
    /// storage's; any other literal as it is.
    fn materialize_filled(
        &mut self,
        ctx: &mut Context,
        (literal, reservation): (Value, usize),
        (found, target): (&Ty, &Ty),
        location: &SourceSpan,
    ) -> Result<(Value, usize), EmitError> {
        let Some(storage_ty) =
            simd_storage(target).filter(|_| literal_materializes_to(found, target))
        else {
            return Ok((literal, reservation));
        };
        let created = self.reserve_filled(location);
        let storage = self.reserve_filled(location);
        let storage_handle = import_type(ctx, &storage_ty).map_err(|error| self.failed(&error))?;
        let op = LiteralMaterializeOp::new(ctx, literal, storage_handle).get_operation();
        self.define_filled(ctx, op, &[storage]);
        let field = op.deref(ctx).get_result(0);
        self.value_tys.insert(field, storage_ty);
        let handle = import_type(ctx, target).map_err(|error| self.failed(&error))?;
        let op = StructCreateOp::new(ctx, vec![field], handle).get_operation();
        let reservation = created.0;
        self.define_filled(ctx, op, &[created]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, target.clone());
        Ok((value, reservation))
    }

    /// Bind `value`, `default`'s value and its reservation, to its
    /// call-result slot at `location`, as the lowering's `bind_temporary`
    /// binds it, and return the operand: an owned parameter takes the
    /// slot's value, one taking its argument by address the slot's
    /// immutable reference, and any other reads it.
    fn bind_default(
        &mut self,
        ctx: &mut Context,
        value: (Value, usize),
        default: &Omitted,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let ty = &default.ty;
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
        let place = MirPlace::root(slot, Some(ty.clone()));
        let (root, attr, _) = self.place_operand(ctx, &place)?;
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let op = RefLoadOp::new(ctx, root, Some(Access::Place(attr)), handle).get_operation();
        self.define_filled(ctx, op, &[result]);
        let read = op.deref(ctx).get_result(0);
        self.value_tys.insert(read, ty.clone());
        Ok(read)
    }

    /// The call-result slot of `value`, a value of type `ty` the fill
    /// reserved as `reservation`, which its `lit.var.store` binds, built
    /// `in_place` when the call making it writes the slot.
    pub fn filled_result_slot(
        &mut self,
        ctx: &mut Context,
        (value, reservation): (Value, usize),
        (ty, in_place): (&Ty, bool),
    ) -> Result<VarId, EmitError> {
        let slot = self.filled_slot(ctx, ty, SlotName::CallResult(reservation))?;
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let access = Access::Store(VarStoreAttr {
            binding_ty: OptionalType::Some(handle),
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
        ty: &Ty,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let result = self.reserve_filled(location);
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::Forward),
            constructor: optional_name(None),
        });
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let op = LoadConsumeOp::new(ctx, self.slot(slot)?, access, handle).get_operation();
        self.define_filled(ctx, op, &[result]);
        let taken = op.deref(ctx).get_result(0);
        self.value_tys.insert(taken, ty.clone());
        Ok(taken)
    }

    /// The reference, as mutable as `mutability`, to `slot`, a slot of the
    /// fill's holding a `ty`, at `location`.
    pub fn filled_slot_reference(
        &mut self,
        ctx: &mut Context,
        slot: VarId,
        (ty, mutability): (&Ty, Mutability),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let result = self.reserve_filled(location);
        let place = MirPlace::root(slot, Some(ty.clone()));
        let (root, attr, _) = self.place_operand(ctx, &place)?;
        let handle_ty =
            mir_place_handle_ty(&place, false, Some(mutability)).unwrap_or_else(Ty::error);
        let reference = import_type(ctx, &handle_ty).map_err(|error| self.failed(&error))?;
        let op = RefMakeOp::new(ctx, root, attr, reference).get_operation();
        self.define_filled(ctx, op, &[result]);
        let address = op.deref(ctx).get_result(0);
        self.value_tys.insert(address, handle_ty);
        Ok(address)
    }
}
