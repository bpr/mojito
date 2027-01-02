//! Operands evaluated once for more than one call: the indexes of an accessor
//! pair, held as upstream's `SubscriptDLValue` holds its `CallOperands`, with no
//! load, copy, or conversion of them built.
//!
//! Each accessor takes them as arguments of its own
//! ([`Emitter::accessor_indexes`]): a place is read, lent, or copied out of
//! again, as the code run since left it; a compile-time value is built again; and
//! a temporary lies in a slot of its own, which an accessor that reads it
//! borrows and one that owns it takes, after which the other finds nothing
//! there. A conversion is one accessor's, so each calls its own constructor.
//!
//! Two exceptions are made where the pair is formed. An index the check
//! converts once ([`CheckedFormedIndex`]) is a temporary of the type it is held
//! at from there on. And of a display only the elements are held, since each
//! accessor constructs it at its own parameter: an element is found by its
//! occurrence where a construction writes it ([`Emitter::held_element`]).

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_checked::checked::{
    CheckedCallArgumentSource, CheckedCallContract, CheckedCallValueAdjustment, CheckedExpr,
    CheckedFormedIndex, CheckedNodeId, CheckedOp, CheckedPairIndexes, ConversionSource,
    ImplicitConstruct, ImplicitOp,
};
use mojito_common::slot::VarId;
use mojito_common::token::{SourceSpan, SyntaxId};
use mojito_dialect::lit::type_decl_info::is_trivially_register_passable_leaf;
use mojito_dialect::lit::types::OriginMutSlot;
use mojito_dialect::place::Place;
use mojito_dialect::type_facts::literal_materializes_to;

use super::{Argument, Built, State, Temporary};
use crate::calls::{WrittenCall, child};
use crate::conversions::Source;
use crate::emitter::{EmitError, Emitter};
use crate::expr_tree::ExprTree;
use crate::operand_bindings::OperandBinding;
use crate::pair_reads::{HeldRead, PairRead};
use crate::subscripts::{AccessorShape, Written};
use crate::values::{
    AnyValue, MBPValue, MBValue, MLValue, MRValue, Operand, PValue, SRValue, Uses,
};

/// An index of a subscript, held for each of its accessors.
pub struct SharedIndex<'e> {
    /// The index's own node.
    index: &'e ExprTree,
    source: CheckedCallArgumentSource,
    held: HeldIndex<'e>,
}

impl SharedIndex<'_> {
    /// The argument it is.
    pub const fn source(&self) -> CheckedCallArgumentSource {
        self.source
    }
}

/// An operand evaluated where it is written.
#[derive(Clone)]
pub enum HeldOperand {
    /// A compile-time value, with no op built for it.
    Constant(PValue),
    /// A place, whose value is `read`, and whether ops of its own `reached` it.
    Place {
        place: Place,
        reached: bool,
        read: PlaceRead,
    },
    /// A trivial value in a register, an element of a display, which each
    /// construction takes.
    Register(Value),
    /// A temporary, in storage of its own, or what a `^` gives, where it lies.
    Temporary(Place),
}

/// The value at a held place, as its expression reads it.
#[derive(Clone)]
pub enum PlaceRead {
    Named(MLValue),
    Borrowed(MBValue),
    Referent(MBPValue),
}

impl From<PlaceRead> for AnyValue<'_> {
    fn from(read: PlaceRead) -> Self {
        match read {
            PlaceRead::Named(value) => Self::Place(value),
            PlaceRead::Borrowed(value) => Self::BorrowedMemory(value),
            PlaceRead::Referent(value) => Self::Reference(value),
        }
    }
}

impl<'a> Emitter<'a> {
    /// The indexes `indexes` of subscript `target`, each serving its source, held
    /// for its two accessors, as `taken` says: each evaluated where it is
    /// written, then those the pair converts once converted, both in source
    /// order.
    pub fn shared_indexes<'e>(
        &mut self,
        ctx: &mut Context,
        target: &'e ExprTree,
        indexes: Vec<(&'e ExprTree, CheckedCallArgumentSource)>,
        taken: &CheckedPairIndexes,
    ) -> Result<Vec<SharedIndex<'e>>, EmitError>
    where
        'a: 'e,
    {
        let mut written = Vec::new();
        for (index, source) in indexes {
            let formed = taken.formed.iter().find(|formed| formed.source == source);
            let bare = self.bare(index);
            let state = if formed.is_some()
                && let Some(call) = self.write_display(ctx, bare)?
            {
                HeldIndex::Written(Box::new(call))
            } else if formed.is_none() && self.is_display(bare) {
                let setter = (taken.setter_displays.iter())
                    .find(|display| display.source == source)
                    .map(|display| child(target, display.construction));
                let Some(setter) = setter.unwrap_or(Some(index)) else {
                    return self.refuse("call.operand");
                };
                let mut elements = Vec::new();
                self.hold_elements(ctx, bare, &mut elements)?;
                HeldIndex::Display {
                    getter: index,
                    setter,
                    elements,
                }
            } else if formed.is_none()
                && let Some(read) = self.hold_pair_read(ctx, index)?
            {
                HeldIndex::Pair(read)
            } else {
                let converted = formed.is_some_and(|formed| !formed.adjustments.is_empty());
                let held = self.held_operand(ctx, index, (converted, false))?;
                HeldIndex::Operand(held)
            };
            written.push((index, source, formed, state));
        }
        let mut shared = Vec::with_capacity(written.len());
        for (index, source, formed, state) in written {
            let held = match (state, formed) {
                (HeldIndex::Operand(held), Some(formed)) => {
                    let held = self.formed_index(ctx, (index, held), formed)?;
                    HeldIndex::Operand(held)
                }
                (HeldIndex::Written(call), Some(formed)) => {
                    let held = self.formed_display(ctx, (index, *call), formed)?;
                    HeldIndex::Operand(held)
                }
                (held, _) => held,
            };
            shared.push(SharedIndex {
                index,
                source,
                held,
            });
        }
        Ok(shared)
    }

    /// The arguments the accessor `contract` binds, of shape `shape`, takes the
    /// held `indexes` as, each converted, in source order; a display as the
    /// `setter` constructs it, or the getter.
    pub fn accessor_indexes<'e>(
        &mut self,
        ctx: &mut Context,
        indexes: &[SharedIndex<'e>],
        (contract, setter): (&'e CheckedCallContract, bool),
        shape: &AccessorShape,
    ) -> Result<Vec<Argument<'e>>, EmitError>
    where
        'a: 'e,
    {
        let mut arguments = Vec::with_capacity(indexes.len());
        for (written, index) in indexes.iter().enumerate() {
            let argument =
                (contract.arguments.iter()).find(|argument| argument.source == index.source);
            let adjustments = (contract.boundary.arguments.iter())
                .find(|argument| argument.source == index.source)
                .map_or(&[][..], |argument| argument.adjustments.as_slice());
            let adaptation = self.adaptation(adjustments)?;
            let taking = Taking {
                binding: OperandBinding::of_argument(contract, index.source),
                requires_place: argument.is_some_and(|argument| argument.requires_place),
                gathered: (shape.filled.gathers(written)).then(|| shape.owns_elements()),
                parameter_ty: argument.map(|argument| argument.parameter_ty.0),
                adaptation,
            };
            arguments.push(match &index.held {
                HeldIndex::Operand(held) => {
                    self.held_argument(ctx, (index.index, held), &taking)?
                }
                HeldIndex::Display {
                    getter,
                    setter: stored,
                    elements,
                } => {
                    let display = if setter { *stored } else { *getter };
                    self.held_elements.extend(elements.iter().cloned());
                    let argument = self.display_argument(ctx, display, &taking);
                    for (element, _) in elements {
                        self.held_elements.remove(element);
                    }
                    argument?
                }
                HeldIndex::Pair(read) => {
                    let converts = taking.gathered.is_some()
                        || matches!(taking.adaptation, Some(Adaptation::Conversion(_)));
                    let owned = taking.owns();
                    let held = RereadIndex {
                        read: read.clone(),
                        taking,
                    };
                    if converts {
                        self.reread_argument(ctx, (index.index, index.index.node), held)?
                    } else {
                        let binding = held.taking.binding;
                        let state = State::Held(Box::new(held));
                        self.argument_in(index.index, binding, owned, state)
                    }
                }
                HeldIndex::Written(_) => return self.refuse("access.formed_display"),
            });
        }
        Ok(arguments)
    }

    /// The `arguments` of an accessor of shape `shape`, which
    /// [`Self::accessor_indexes`] converted, each loaded as it takes it.
    pub fn load_indexes(
        &mut self,
        ctx: &mut Context,
        arguments: Vec<Argument<'_>>,
        shape: &AccessorShape,
    ) -> Result<Vec<Written>, EmitError> {
        let gathers = |at: usize| shape.filled.gathers(at);
        let taken = (gathers, shape.owns_elements());
        let (written, write_backs) = self.accessor_loads(ctx, arguments, taken)?;
        self.refuse_write_backs(&write_backs)?;
        Ok(written)
    }

    /// The argument of the construction being written that `operand` is, bound by
    /// `binding`, when it is an element of a display its elements are held of:
    /// what the construction makes of it is on its node.
    pub(super) fn held_element<'e>(
        &mut self,
        ctx: &mut Context,
        operand: &'e ExprTree,
        binding: Option<OperandBinding>,
    ) -> Result<Option<Argument<'e>>, EmitError>
    where
        'a: 'e,
    {
        if self.held_elements.is_empty() {
            return Ok(None);
        }
        let occurrence = self.tables.expression(self.bare(operand).node);
        let Some(held) = occurrence
            .and_then(|node| self.held_elements.get(&node.syntax_id))
            .cloned()
        else {
            return Ok(None);
        };
        let adaptation = match self.tables.expression(self.handled(operand).node) {
            Some(CheckedExpr {
                op:
                    CheckedOp::Implicit {
                        op: ImplicitOp::Construct(conversion),
                        ..
                    },
                ..
            }) => Some(Adaptation::Conversion(conversion)),
            Some(CheckedExpr {
                op:
                    CheckedOp::Implicit {
                        op: ImplicitOp::Materialize { target },
                        ..
                    },
                ..
            }) => Some(Adaptation::Literal(target.0)),
            _ => None,
        };
        let taking = Taking {
            binding,
            requires_place: self.retains(operand),
            gathered: None,
            parameter_ty: None,
            adaptation,
        };
        self.held_argument(ctx, (operand, &held), &taking).map(Some)
    }

    /// The argument an index another pair holds, `operand`, is once its own
    /// getter has run: the value `held` reads, held for this load alone.
    pub(super) fn reread_argument<'e>(
        &mut self,
        ctx: &mut Context,
        (operand, node): (&'e ExprTree, CheckedNodeId),
        held: RereadIndex<'e>,
    ) -> Result<Argument<'e>, EmitError>
    where
        'a: 'e,
    {
        let RereadIndex { read, taking } = held;
        let value = self.load_pair_read(ctx, PairRead::Held(read), |this, ctx| {
            this.held_operand(ctx, operand, (true, false))
        })?;
        let argument = self.held_argument(ctx, (operand, &value), &taking)?;
        Ok(Argument { node, ..argument })
    }

    /// `operand` evaluated where it is written, under what its consumers make of
    /// it: a place, reached; a compile-time value; or any other value in storage
    /// of its own, the slot of its owner when the check materialized it, unless
    /// its consumer converts it first (`converted`). A trivial one that is an
    /// `element` of a display stays in its register.
    fn held_operand(
        &mut self,
        ctx: &mut Context,
        operand: &ExprTree,
        (converted, element): (bool, bool),
    ) -> Result<HeldOperand, EmitError> {
        let bare = self.bare(operand);
        let location = self.node_location(bare)?;
        let reaches = self.reaches_reference_result(bare);
        if reaches || (self.takes_ops(bare) && self.lends_place(bare)) {
            let place = self.lvalue(ctx, bare)?;
            let Some(ty) = self.place_value_ty(ctx, &place) else {
                return self.refuse("expr.untyped");
            };
            let read = PlaceRead::Referent(MBPValue {
                place: place.clone(),
                ty,
            });
            return Ok(HeldOperand::Place {
                place,
                reached: true,
                read,
            });
        }
        if let Some(slot) = self.own_result_slot(ctx, bare)? {
            return Ok(HeldOperand::Temporary(self.slot_root(slot)));
        }
        let Operand {
            value, expression, ..
        } = self.write_value(ctx, bare)?;
        let (place, reached, read) = match value {
            AnyValue::Param(constant) => return Ok(HeldOperand::Constant(constant)),
            AnyValue::Memory(MRValue::Slot { slot, .. } | MRValue::View { slot, .. }) => {
                return Ok(HeldOperand::Temporary(self.slot_root(slot)));
            }
            AnyValue::Memory(MRValue::Place(place)) => {
                return Ok(HeldOperand::Temporary(place));
            }
            AnyValue::Dynamic(_) => return self.refuse("access.held_pair"),
            AnyValue::Register(SRValue(value))
                if element
                    && (self.value_or_node_ty(value, bare.node))
                        .is_some_and(|ty| is_trivially_register_passable_leaf(ctx, ty)) =>
            {
                return Ok(HeldOperand::Register(value));
            }
            AnyValue::Register(SRValue(value)) => {
                let owner =
                    (self.tables.materialized_temporary(operand.node)).filter(|_| !converted);
                let place = match owner {
                    Some(temporary) => {
                        let inner = (bare, value);
                        let slot = self.materialized_slot(ctx, inner, temporary, &location)?;
                        self.hidden_place(ctx, slot)?
                    }
                    None => self.spilled(ctx, bare, value)?,
                };
                return Ok(HeldOperand::Temporary(place));
            }
            AnyValue::BorrowedRegister(value) => {
                let value = AnyValue::BorrowedRegister(value);
                let operand = Operand::new(expression, location, value);
                let copied = self.load_written(ctx, bare, operand.copied(), Uses::default())?;
                return self.spilled(ctx, bare, copied).map(HeldOperand::Temporary);
            }
            AnyValue::Place(value) => {
                let place = self.place(ctx, bare)?;
                (place, false, PlaceRead::Named(value))
            }
            AnyValue::BorrowedMemory(value) => {
                (value.place.clone(), true, PlaceRead::Borrowed(value))
            }
            AnyValue::Reference(value) => (value.place.clone(), true, PlaceRead::Referent(value)),
        };
        Ok(HeldOperand::Place {
            place,
            reached,
            read,
        })
    }

    /// The elements of the construction `display` the check made of a display,
    /// those of a display among them too, each held that evaluating again would
    /// evaluate twice.
    fn hold_elements(
        &mut self,
        ctx: &mut Context,
        display: &ExprTree,
        held: &mut Vec<(SyntaxId, HeldOperand)>,
    ) -> Result<(), EmitError> {
        for element in &display.children {
            let element = self.bare(element);
            if self.is_display(element) {
                self.hold_elements(ctx, element, held)?;
                continue;
            }
            let Some(node) = self.tables.expression(element.node) else {
                return self.refuse("expr.unchecked");
            };
            let operand = self.held_operand(ctx, element, (false, true))?;
            if !matches!(
                operand,
                HeldOperand::Constant(_) | HeldOperand::Place { reached: false, .. }
            ) {
                held.push((node.syntax_id, operand));
            }
        }
        Ok(())
    }

    /// Index `index`, held as `held`, converted where its pair is formed: a
    /// temporary of the type it is held at, the conversion's result or a copy.
    fn formed_index(
        &mut self,
        ctx: &mut Context,
        (index, held): (&ExprTree, HeldOperand),
        formed: &CheckedFormedIndex,
    ) -> Result<HeldOperand, EmitError> {
        let adaptation = self.adaptation(&formed.adjustments)?;
        let converted = match (adaptation, held) {
            (None, held @ HeldOperand::Temporary(_)) => return Ok(held),
            (Some(Adaptation::Conversion(conversion)), held) => {
                self.held_conversion(ctx, (index, &held), conversion)?
            }
            (adaptation, HeldOperand::Constant(constant)) => {
                let target = match adaptation {
                    Some(Adaptation::Literal(target)) => target,
                    _ => formed.ty.0,
                };
                Converted::Value(self.held_constant(ctx, index, &constant, Some(target))?)
            }
            (_, HeldOperand::Register(value)) => Converted::Value(value),
            (_, HeldOperand::Place { read, .. }) => {
                let bare = self.bare(index);
                let operand = Operand::new(bare, self.node_location(bare)?, read.into()).copied();
                let copied = self.load_written(ctx, bare, operand, Uses::default())?;
                Converted::Value(copied)
            }
            (Some(Adaptation::Literal(_)), HeldOperand::Temporary(_)) => {
                return self.refuse("call.adjustment");
            }
        };
        let place = match converted {
            Converted::Slot(slot) | Converted::View(MRValue::View { slot, .. }) => {
                self.hidden_place(ctx, slot)?
            }
            Converted::View(_) => return self.refuse("call.adjustment"),
            Converted::Value(value) => self.materialized_place(ctx, value, formed.ty.0)?,
        };
        if adaptation.is_some()
            && let Some(temporary) = self.tables.materialized_temporary(index.node)
        {
            self.owner_slots.insert(temporary.owner, place.root);
        }
        Ok(HeldOperand::Temporary(place))
    }

    /// Display `index`, its construction `call` written, constructed where its
    /// pair is formed, then converted as `formed` says.
    fn formed_display(
        &mut self,
        ctx: &mut Context,
        (index, call): (&ExprTree, WrittenCall<'_>),
        formed: &CheckedFormedIndex,
    ) -> Result<HeldOperand, EmitError> {
        let bare = self.bare(index);
        let value = self.finish_call(ctx, call)?;
        let owner = (self.tables.materialized_temporary(index.node))
            .filter(|_| formed.adjustments.is_empty());
        let place = match owner {
            Some(temporary) => {
                let location = self.node_location(index)?;
                let slot = self.materialized_slot(ctx, (bare, value), temporary, &location)?;
                self.hidden_place(ctx, slot)?
            }
            None => self.spilled(ctx, bare, value)?,
        };
        self.formed_index(ctx, (index, HeldOperand::Temporary(place)), formed)
    }

    /// The argument the operand `held`, of expression `operand`, is to a call
    /// that takes it as `taking` says, converted ahead of its load.
    fn held_argument<'e>(
        &mut self,
        ctx: &mut Context,
        (operand, held): (&'e ExprTree, &HeldOperand),
        taking: &Taking<'e>,
    ) -> Result<Argument<'e>, EmitError>
    where
        'a: 'e,
    {
        let owned = taking.owns();
        let by_address = taking.binding == Some(OperandBinding::Read { by_address: true });
        let location = self.node_location(operand)?;
        let (converted, unconverted) = match (taking.adaptation, held) {
            (Some(Adaptation::Conversion(conversion)), _) => (
                self.held_conversion(ctx, (operand, held), conversion)?,
                false,
            ),
            (adaptation, HeldOperand::Constant(constant)) => {
                let target = match adaptation {
                    Some(Adaptation::Literal(target)) => Some(target),
                    _ => taking.parameter_ty,
                };
                let value = self.held_constant(ctx, operand, constant, target)?;
                let bare = self.bare(operand);
                (
                    match self.result_storage(ctx, bare, value)? {
                        Some(slot) => Converted::Slot(slot),
                        None => Converted::Value(value),
                    },
                    true,
                )
            }
            (Some(Adaptation::Literal(target)), HeldOperand::Register(value)) => (
                Converted::Value(self.materialize(ctx, *value, target, &location)?),
                true,
            ),
            (None, HeldOperand::Register(value)) => (Converted::Value(*value), true),
            (_, HeldOperand::Temporary(place)) => {
                let state = self.taken_temporary(operand, place, (taking, owned))?;
                return Ok(self.argument_in(operand, taking.binding, owned, state));
            }
            (
                _,
                HeldOperand::Place {
                    place,
                    reached,
                    read,
                },
            ) => {
                let bare = self.bare(operand);
                let read = Operand::new(bare, self.node_location(bare)?, read.clone().into());
                let state = if taking.gathered.is_none() && taking.requires_place {
                    State::Retained {
                        place: place.clone(),
                        reached: *reached,
                    }
                } else if taking.gathered.is_none() && by_address {
                    State::Lent {
                        place: place.clone(),
                        at: location,
                    }
                } else if owned {
                    let uses = Uses::default();
                    State::Passed(self.load_written(ctx, bare, read.copied(), uses)?)
                } else {
                    State::Read(bare, read.uncopied())
                };
                return Ok(self.argument_in(operand, taking.binding, owned, state));
            }
        };
        let addressed = taking.requires_place || by_address || taking.gathered == Some(false);
        let state = match converted {
            Converted::Slot(slot) => {
                let place = self.hidden_place(ctx, slot)?;
                self.taken_temporary(operand, &place, (taking, owned))?
            }
            Converted::View(view) => match view {
                MRValue::View { slot, .. } if addressed => {
                    let place = self.hidden_place(ctx, slot)?;
                    self.taken_temporary(operand, &place, (taking, false))?
                }
                view => State::Passed(self.load_written(
                    ctx,
                    operand,
                    Operand::new(operand, location, AnyValue::Memory(view)),
                    Uses {
                        owned,
                        ..Uses::default()
                    },
                )?),
            },
            Converted::Value(value) if addressed && !self.is_reference(ctx, value) => {
                let Some(ty) = self.value_or_node_ty(value, operand.node) else {
                    return self.refuse("expr.untyped");
                };
                let place = self.materialized_place(ctx, value, ty)?;
                if unconverted {
                    self.hold_loans(ctx, place.root, operand, &location)?;
                }
                self.taken_temporary(operand, &place, (taking, false))?
            }
            Converted::Value(value) => State::Passed(value),
        };
        Ok(self.argument_in(operand, taking.binding, owned, state))
    }

    /// `operand`, bound by `binding`, by a callee that owns it or not
    /// (`owned`), in state `state`. Nothing of it is anchored: its storage
    /// outlives the call.
    fn argument_in<'e>(
        &self,
        operand: &'e ExprTree,
        binding: Option<OperandBinding>,
        owned: bool,
        state: State<'e>,
    ) -> Argument<'e> {
        Argument {
            anchors: false,
            ..self.argument(
                operand,
                if owned {
                    Some(OperandBinding::Owned)
                } else {
                    binding
                },
                state,
            )
        }
    }

    /// The display `display`, constructed at the parameter that takes it as
    /// `taking` says, out of its held elements, then converted there.
    fn display_argument<'e>(
        &mut self,
        ctx: &mut Context,
        display: &'e ExprTree,
        taking: &Taking<'e>,
    ) -> Result<Argument<'e>, EmitError>
    where
        'a: 'e,
    {
        let bare = self.bare(display);
        if taking.adaptation.is_some() {
            let Some(call) = self.write_display(ctx, bare)? else {
                return self.refuse("access.held_display");
            };
            let value = self.finish_call(ctx, call)?;
            let owner = self.tables.materialized_temporary(display.node);
            let place = match owner {
                Some(temporary) => {
                    // Each construction is a temporary of its own.
                    self.owner_slots.remove(&temporary.owner);
                    let location = self.node_location(display)?;
                    let slot = self.materialized_slot(ctx, (bare, value), temporary, &location)?;
                    self.hidden_place(ctx, slot)?
                }
                None => self.spilled(ctx, bare, value)?,
            };
            return self.held_argument(ctx, (display, &HeldOperand::Temporary(place)), taking);
        }
        let argument = self.write_argument(ctx, bare, taking.binding)?;
        match taking.gathered {
            Some(owned) => self.convert_element(ctx, argument, owned),
            None => self.convert_argument(ctx, argument),
        }
    }

    /// How a callee that takes `operand` as `taking` says, and owns it or not
    /// (`owned`), takes the temporary at `place`.
    fn taken_temporary<'e>(
        &self,
        operand: &'e ExprTree,
        place: &Place,
        (taking, owned): (&Taking<'e>, bool),
    ) -> Result<State<'e>, EmitError> {
        let whole = place.is_whole_root() && place.through.is_none();
        if owned {
            let built = if whole {
                Built::Slot(place.root)
            } else {
                let value = AnyValue::Memory(MRValue::Place(place.clone()));
                let location = self.node_location(operand)?;
                Built::Value(Operand::new(operand, location, value))
            };
            return Ok(State::Temporary(Temporary {
                value: operand,
                by_address: false,
                built,
            }));
        }
        let wanted = if taking.gathered.is_some() {
            None
        } else if taking.requires_place {
            Some(OriginMutSlot::Known(true))
        } else {
            (taking.binding == Some(OperandBinding::Read { by_address: true }))
                .then_some(OriginMutSlot::Known(false))
        };
        if whole {
            return Ok(State::Materialized {
                slot: place.root,
                wanted,
            });
        }
        Ok(State::Retained {
            place: place.clone(),
            reached: true,
        })
    }

    /// Compile-time value `constant` of `operand` built, materialized at `target`
    /// when it is a literal that materializes there.
    fn held_constant(
        &mut self,
        ctx: &mut Context,
        operand: &ExprTree,
        constant: &PValue,
        target: Option<TypeHandle>,
    ) -> Result<Value, EmitError> {
        let location = self.node_location(self.bare(operand))?;
        let target = target.filter(|target| {
            (constant.typed.or(constant.ty))
                .is_some_and(|found| literal_materializes_to(ctx, found, *target))
        });
        let constant = PValue {
            ty: target.or(constant.ty),
            ..constant.clone()
        };
        self.at(Some(location.clone()), |this| {
            this.emit_pvalue(ctx, &location, &constant)
        })
    }

    /// The conversion `conversion` of the operand `held`, of expression
    /// `operand`, in the storage its constructor returns it in.
    fn held_conversion(
        &mut self,
        ctx: &mut Context,
        (operand, held): (&ExprTree, &HeldOperand),
        conversion: &ImplicitConstruct,
    ) -> Result<Converted, EmitError> {
        let bare = self.bare(operand);
        let location = self.node_location(bare)?;
        let borrows = matches!(conversion.source, ConversionSource::Borrow { .. });
        // A view borrows a temporary in the slot of the owner its type names.
        let (source, written) = if borrows
            && (self.tables.materialized_temporary(operand.node)).is_some()
        {
            let source = self.materialized_node(operand);
            let written = self.write_source(ctx, conversion, source, true)?;
            (source, written)
        } else {
            let owned = conversion.source == ConversionSource::Owned;
            let consumes = owned && self.takes_source(ctx, conversion)?;
            let value = |value| Source::Value(bare, Operand::new(bare, location.clone(), value));
            let written = match held {
                HeldOperand::Constant(constant) => value(AnyValue::Param(constant.clone())),
                HeldOperand::Register(register) => value(AnyValue::Register(SRValue(*register))),
                HeldOperand::Place { place, reached, .. } if !owned => Source::Place {
                    place: place.clone(),
                    placed: !reached,
                },
                HeldOperand::Place { read, .. } => {
                    let read = Operand::new(bare, location.clone(), read.clone().into());
                    Source::Value(bare, if consumes { read.copied() } else { read })
                }
                HeldOperand::Temporary(place) if !owned => Source::Place {
                    place: place.clone(),
                    placed: false,
                },
                HeldOperand::Temporary(place)
                    if consumes && place.is_whole_root() && place.through.is_none() =>
                {
                    Source::Slot(place.root)
                }
                HeldOperand::Temporary(place) if consumes => {
                    value(AnyValue::Memory(MRValue::Place(place.clone())))
                }
                HeldOperand::Temporary(place) => {
                    let Some(ty) = self.place_value_ty(ctx, place) else {
                        return self.refuse("expr.untyped");
                    };
                    value(AnyValue::BorrowedMemory(MBValue {
                        place: place.clone(),
                        ty,
                        copy_ty: ty,
                    }))
                }
            };
            (bare, written)
        };
        let built = self.at(Some(location), |this| {
            this.convert_source(ctx, (operand.node, conversion), (source, written))
        })?;
        match built {
            AnyValue::Memory(view @ MRValue::View { .. }) => Ok(Converted::View(view)),
            AnyValue::Register(SRValue(value)) if conversion.indirect_result => {
                let Some(reg) = self.value_regs.get(&value).copied() else {
                    return self.refuse("expr.unnumbered");
                };
                self.call_result_slot(ctx, value, (reg, conversion.ty.0))
                    .map(Converted::Slot)
            }
            AnyValue::Register(SRValue(value)) => Ok(Converted::Value(value)),
            _ => self.refuse("call.adjustment"),
        }
    }

    /// The storage of temporary `value`, which `expression` evaluated: the
    /// call-result slot of one its producer returns through memory, else a hidden
    /// `$mat_r<N>` slot, holding the loans it carries.
    fn spilled(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        value: Value,
    ) -> Result<Place, EmitError> {
        if let Some(slot) = self.result_storage(ctx, expression, value)? {
            return self.hidden_place(ctx, slot);
        }
        let Some(ty) = self.value_or_node_ty(value, expression.node) else {
            return self.refuse("expr.untyped");
        };
        let location = self.node_location(expression)?;
        let place = self.materialized_place(ctx, value, ty)?;
        self.hold_loans(ctx, place.root, expression, &location)?;
        Ok(place)
    }

    /// What `adjustments`, which a contract froze for one operand, make of it.
    fn adaptation<'e>(
        &self,
        adjustments: &'e [CheckedCallValueAdjustment],
    ) -> Result<Option<Adaptation<'e>>, EmitError> {
        match adjustments {
            [] => Ok(None),
            [CheckedCallValueAdjustment::ImplicitConversion(conversion)] => {
                Ok(Some(Adaptation::Conversion(conversion)))
            }
            [CheckedCallValueAdjustment::MaterializeLiteral { target }] => {
                Ok(Some(Adaptation::Literal(target.0)))
            }
            _ => self.refuse("call.adjustment"),
        }
    }

    /// Whether `expression` is the construction the check made of a display.
    fn is_display(&self, expression: &ExprTree) -> bool {
        (self.tables.expression(expression.node))
            .and_then(|node| node.op.callee())
            .is_some_and(|callee| callee.display)
    }

    /// The node `expression` evaluates under what its consumers make of it: a
    /// conversion, a copy, a borrow, or a literal's materialization. The read of
    /// the reference a call returned is part of its value.
    fn bare<'e>(&self, expression: &'e ExprTree) -> &'e ExprTree {
        match self.tables.expression(expression.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit {
                op:
                    ImplicitOp::Borrow { .. }
                    | ImplicitOp::Copy
                    | ImplicitOp::LoadNoCopy
                    | ImplicitOp::Retain
                    | ImplicitOp::Read { .. }
                    | ImplicitOp::Consume { .. }
                    | ImplicitOp::MaterializeTemporary(_)
                    | ImplicitOp::Construct(_)
                    | ImplicitOp::Materialize { .. },
                ..
            }) => (expression.children.first()).map_or(expression, |operand| self.bare(operand)),
            _ => expression,
        }
    }

    /// The node under `expression` that holds its value in the slot the check
    /// materialized it in.
    fn materialized_node<'e>(&self, expression: &'e ExprTree) -> &'e ExprTree {
        match self.tables.expression(expression.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit { op, .. })
                if !matches!(op, ImplicitOp::MaterializeTemporary(_)) =>
            {
                (expression.children.first())
                    .map_or(expression, |operand| self.materialized_node(operand))
            }
            _ => expression,
        }
    }

    fn node_location(&self, expression: &ExprTree) -> Result<SourceSpan, EmitError> {
        match self.tables.expression(expression.node) {
            Some(node) => Ok(node.location()),
            None => self.refuse("expr.unchecked"),
        }
    }
}

enum HeldIndex<'e> {
    Operand(HeldOperand),
    /// The read of an accessor pair, whose getter each accessor calls.
    Pair(HeldRead<'e>),
    /// A display, by the construction each accessor makes of it, and its
    /// elements.
    Display {
        getter: &'e ExprTree,
        setter: &'e ExprTree,
        elements: Vec<(SyntaxId, HeldOperand)>,
    },
    /// A display its pair constructs as it is formed, its elements written.
    Written(Box<WrittenCall<'e>>),
}

/// An index, itself the read of a pair, that one accessor takes as `taking`
/// says.
pub(super) struct RereadIndex<'e> {
    read: HeldRead<'e>,
    taking: Taking<'e>,
}

/// How a call takes an operand it holds.
struct Taking<'e> {
    binding: Option<OperandBinding>,
    /// Whether the parameter takes the operand's place.
    requires_place: bool,
    /// Whether the callee's collector gathers the operand, and owns it.
    gathered: Option<bool>,
    parameter_ty: Option<TypeHandle>,
    adaptation: Option<Adaptation<'e>>,
}

impl Taking<'_> {
    /// Whether the callee owns the operand.
    fn owns(&self) -> bool {
        self.gathered
            .unwrap_or_else(|| self.binding == Some(OperandBinding::Owned))
    }
}

/// What a call makes of an operand ahead of its load.
#[derive(Clone, Copy)]
enum Adaptation<'e> {
    Conversion(&'e ImplicitConstruct),
    Literal(TypeHandle),
}

/// A converted operand.
enum Converted {
    /// In a slot of its own, which an owning callee takes it out of.
    Slot(VarId),
    /// A view its slot holds with its loans, which is read out of it.
    View(MRValue),
    Value(Value),
}
