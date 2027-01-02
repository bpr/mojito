//! A call's run-time arguments, the counterpart of upstream's
//! `UncheckedCallEmission.cpp`, in three phases.
//!
//! 1. Every written operand is emitted in source order
//!    ([`Emitter::write_argument`]), with no load, conversion, or copy of it
//!    built. A temporary its producer returns through memory is in its
//!    call-result slot by then, since a later argument may raise.
//! 2. Each argument is converted as its parameter takes it, in the callee's
//!    order ([`Emitter::convert_arguments`], upstream's `emitArgValues`): an
//!    `@implicit` conversion, a copy, a literal's materialization, a display's
//!    construction; each default the call leaves out is built at its own
//!    parameter, and so is the collector of the callee's `**kwargs`. What a `*args` collects is converted ahead of every other
//!    argument, as upstream's parameter inference emits an operand whose
//!    parameter names an origin of its own
//!    (`emitOperandsNeedingReEmission`).
//! 3. Each argument is loaded, addressed, or moved out of its slot, in the
//!    callee's order ([`Emitter::load_arguments`], upstream's
//!    `emitPreemittedArgumentAsDynamicValue`); an accessor pair's
//!    getter runs here, its setter once the call has returned
//!    ([`crate::dlvalues`]), and the collector of the callee's `*args` is built.
//!    What a `^` gives the call ends at the call, so it is moved after every
//!    other argument is loaded.
//!
//! A `mut` or `ref` argument is its place's mutable `!lit.ref`; a `read` of a
//! place is read where the place lies, or passed as the place's immutable
//! `!lit.ref` when the check judged it by address. A temporary its producer
//! returns through memory, or a constant owning droppable storage, is held in
//! a call-result slot (`$call_result_tmp_r<N>`, upstream's
//! `__call_result_tmp__`) that a `read` parameter reads, or lends when it
//! takes the temporary by address, and an owning one takes; a by-address
//! `read` of a temporary no storage holds passes a hidden `$mat_r<N>` slot's
//! reference, and of a loan-carrying result its call-result slot's, which
//! holds the loans; a temporary the check materialized passes its owner's
//! slot. A temporary borrowing caller storage is anchored for the call
//! ([`Emitter::flush_anchors`]): in its call-result slot when it returns
//! through memory, else in a hidden `$arg_loan_r<N>` slot holding its loans,
//! kept alive until the construct consuming it ends, as upstream keeps a
//! temporary argument live until its call returns.

mod held;

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_ast::lang_items::LangItem;
use mojito_checked::checked::{
    CheckedCallArgumentSource, CheckedExpr, CheckedKwArg, CheckedNodeId, CheckedOp,
    ImplicitConstruct, ImplicitOp, TransferVerdict, VariantOp,
};
use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;
use mojito_dialect::call_contract::CallShape;
use mojito_dialect::lit::types::OriginMutSlot;
use mojito_dialect::lit::var::RefLoadOp;
use mojito_dialect::place::{Place, StoredHandle, stored_handle};
use mojito_dialect::slots::ARG_LOAN_SLOT;

use crate::call_defaults::DefaultBindings;
use crate::calls::{CollectorOperand, WrittenCall, binding, child, defined_by, reads_by_value};
use crate::collectors::{Element, Gathered, owns_elements};
use crate::conversions::{Source, owned_temporary};
use crate::defaults::FilledCall;
use crate::dlvalues::{DLValue, WriteBacks};
use crate::emitter::{EmitError, Emitter};
use crate::expr_tree::ExprTree;
use crate::operand_bindings::OperandBinding;
use crate::pair_reads::PairRead;
use crate::places::read_origin;
use crate::receivers::Receiver;
use crate::subscripts::{AccessorShape, Written};
use crate::values::{AnyValue, Load, MLValue, MRValue, Operand, SRValue, Uses};

use held::RereadIndex;
pub use held::{HeldOperand, SharedIndex};

/// A written argument of a call, and what its conversion and its load still
/// owe it.
pub struct Argument<'e> {
    /// The argument's own node.
    node: CheckedNodeId,
    /// The expression it passes.
    operand: &'e ExprTree,
    binding: Option<OperandBinding>,
    /// Whether the call anchors a temporary borrowing caller storage
    /// ([`Emitter::anchors_allowed`]).
    anchors: bool,
    state: State<'e>,
}

impl<'e> Argument<'e> {
    /// The call's operand 0, the receiver `receiver` emitted as `written`.
    pub const fn received(receiver: &'e ExprTree, written: Receiver<'e>) -> Self {
        Self {
            node: receiver.node,
            operand: receiver,
            binding: None,
            anchors: false,
            state: State::Received(written),
        }
    }

    /// The operand `operand`, already built as its call takes it, `value`.
    pub const fn built(operand: &'e ExprTree, value: Value) -> Self {
        Self {
            node: operand.node,
            operand,
            binding: None,
            anchors: false,
            state: State::Passed(value),
        }
    }

    /// The receiver it is, when another load of that gives it again
    /// ([`Receiver::reloads`]), else itself.
    pub fn reloaded(self) -> Result<Receiver<'e>, Box<Self>> {
        match self.state {
            State::Received(receiver) if receiver.reloads() => Ok(receiver),
            state => Err(Box::new(Self { state, ..self })),
        }
    }

    /// Its own node.
    pub const fn node(&self) -> CheckedNodeId {
        self.node
    }

    /// Whether its load moves it out of a place a name reaches.
    const fn moves(&self) -> bool {
        match &self.state {
            State::Received(receiver) => receiver.moves(),
            State::Read(_, operand)
            | State::Temporary(Temporary {
                built: Built::Value(operand),
                ..
            }) => operand.moves(),
            _ => false,
        }
    }
}

/// What a call passes at a parameter, once converted.
pub enum Passed<'e> {
    /// An argument it writes, not loaded yet.
    Argument(Argument<'e>),
    /// A default, or the collector of a `**kwargs`.
    Built(Value),
    /// What a `*args` collects, whose collector is not built yet.
    Collected(Collected<'e>),
}

impl Passed<'_> {
    /// Whether the call takes it from a place it ends.
    fn moves(&self) -> bool {
        match self {
            Self::Argument(argument) => argument.moves(),
            Self::Built(_) => false,
            Self::Collected(collected) => collected.elements.iter().any(Argument::moves),
        }
    }
}

/// The converted `elements` of a callee's `*args`, and what its collector is
/// built by, at `location`, as operand `position` of the call.
pub struct Collected<'e> {
    elements: Vec<Argument<'e>>,
    collects: (&'e CallShape, &'e DefaultBindings),
    location: SourceSpan,
    position: usize,
}

impl<'a> Emitter<'a> {
    /// The arguments call `node`, which `expression` evaluates, writes, each
    /// emitted in source order: its positional `args`, anchored when `anchors`
    /// allows it, each pack one unpacks a segment as mutable as `segments`
    /// when the call concatenates it ([`Self::concatenates`]), then its
    /// `keywords`. When `copies`, a lone `copy=` keyword over a simple place
    /// the check does not convert is read as the source of a copy construction
    /// ([`Self::copy_source`]).
    pub fn write_arguments<'e>(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&'e ExprTree, &CheckedExpr),
        (args, segments, anchors): (&[CheckedNodeId], Option<bool>, bool),
        (keywords, copies): (&[CheckedKwArg], bool),
    ) -> Result<Vec<Argument<'e>>, EmitError>
    where
        'a: 'e,
    {
        let enclosing = std::mem::replace(&mut self.anchors_allowed, anchors);
        let positional = self.write_positional(ctx, (expression, node), (args, segments));
        self.anchors_allowed = enclosing;
        let mut arguments = positional?;
        if copies
            && let [keyword] = keywords
            && keyword.name == "copy"
            && let Some(source) = child(expression, keyword.value)
            && self.simple_place(source)
            && !self.converts(source)
        {
            let (read, ..) = self.copy_source(ctx, node, source)?;
            arguments.push(Argument {
                node: source.node,
                operand: source,
                binding: None,
                anchors: enclosing,
                state: State::Passed(read),
            });
            return Ok(arguments);
        }
        for (index, keyword) in keywords.iter().enumerate() {
            let Some(operand) = child(expression, keyword.value) else {
                return self.refuse("call.operand");
            };
            let source = CheckedCallArgumentSource::Keyword(index);
            arguments.push(self.write_argument(ctx, operand, binding(node, source))?);
        }
        Ok(arguments)
    }

    /// The argument `operand`, bound by `binding`, emitted where it is
    /// written, with nothing of its conversion or its load built. A walrus it
    /// designates is stored; an accessor pair it designates is formed; a call's
    /// reference result is held by loans that exclude no later argument; and a
    /// temporary's `^` transfers nothing, so it is the temporary itself.
    pub fn write_argument<'e>(
        &mut self,
        ctx: &mut Context,
        operand: &'e ExprTree,
        binding: Option<OperandBinding>,
    ) -> Result<Argument<'e>, EmitError>
    where
        'a: 'e,
    {
        if let Some(element) = self.held_element(ctx, operand, binding)? {
            return Ok(element);
        }
        if let Some(read) = self.write_pair_read(ctx, operand)? {
            return Ok(self.read_argument(operand, binding, read));
        }
        let node = operand.node;
        let operand = self.untransferred(operand);
        let state = self.written(ctx, operand, binding)?;
        Ok(Argument {
            node,
            operand,
            binding,
            anchors: self.anchors_allowed,
            state,
        })
    }

    /// The argument `operand`, bound by `binding`, which the accessor pair's
    /// `read` is: its getter runs where the argument is loaded, or converted.
    pub fn read_argument<'e>(
        &self,
        operand: &'e ExprTree,
        binding: Option<OperandBinding>,
        read: PairRead<'e>,
    ) -> Argument<'e> {
        self.argument(operand, binding, State::Pair(read))
    }

    /// The `receiver` of a call that takes one, then its written `arguments`,
    /// the last of them the call's `keywords`', each
    /// converted in the order `filled` passes them to a callee of the shape and
    /// bindings `collects`, when it collects any, each default and the
    /// collector of its `**kwargs` built at its own parameter, at `location`:
    /// the elements of the callee's `*args` first of all, their collector left
    /// to the loads. It is passed at its position past the `leading` operands
    /// the call passes first, the receiver among them.
    pub fn convert_arguments<'e>(
        &mut self,
        ctx: &mut Context,
        (receiver, arguments): (Option<Argument<'e>>, Vec<Argument<'e>>),
        keywords: &[CheckedKwArg],
        (filled, collects): (&FilledCall, Option<(&'e CallShape, &'e DefaultBindings)>),
        (location, leading): (&SourceSpan, usize),
    ) -> Result<Vec<Passed<'e>>, EmitError>
    where
        'a: 'e,
    {
        let written = arguments.len();
        let mut arguments: Vec<Option<Argument<'e>>> = arguments.into_iter().map(Some).collect();
        if let Some(collected) = &filled.collected {
            let owned = collects.is_some_and(|(shape, _)| owns_elements(shape));
            for &index in &collected.operands {
                if let Some(element) = arguments.get_mut(index).and_then(Option::take) {
                    arguments[index] = Some(self.convert_element(ctx, element, owned)?);
                }
            }
        }
        let mut passed = Vec::with_capacity(filled.placed.len() + 1);
        if let Some(receiver) = receiver {
            passed.push(Passed::Argument(self.convert_argument(ctx, receiver)?));
        }
        for (position, &index) in filled.placed.iter().enumerate() {
            if index < written {
                let Some(argument) = arguments[index].take() else {
                    return self.refuse("call.operand");
                };
                let argument = self.convert_argument(ctx, argument)?;
                passed.push(Passed::Argument(argument));
                continue;
            }
            if let Some(default) = filled.defaults.get(index - written) {
                let built = self.filled_defaults(ctx, std::slice::from_ref(default), location)?;
                passed.extend(built.into_iter().map(Passed::Built));
                continue;
            }
            let Some(collects) = collects else {
                return self.refuse("call.variadic");
            };
            let mut elements = |operands: &[usize]| -> Vec<Argument<'e>> {
                operands
                    .iter()
                    .filter_map(|&index| arguments.get_mut(index)?.take())
                    .collect()
            };
            if let Some(collected) = filled.keywords.as_ref().filter(|it| it.index == index) {
                let positional = written - keywords.len();
                let named = (collected.operands.iter().zip(elements(&collected.operands)))
                    .map(|(&at, element)| (keywords[at - positional].name.as_str(), element))
                    .collect();
                let built = self.keyword_collector(ctx, collects, named, location)?;
                passed.push(Passed::Built(built));
            } else if let Some(collected) = &filled.collected {
                passed.push(Passed::Collected(Collected {
                    elements: elements(&collected.operands),
                    collects,
                    location: location.clone(),
                    position: position + leading,
                }));
            } else {
                return self.refuse("call.variadic");
            }
        }
        Ok(passed)
    }

    /// The operands `passed`, each loaded as its callee takes it, in its
    /// callee's order, the collector among them, and what the call stores back
    /// once it has returned. What a `^` gives the call is moved after every
    /// other load: it ends at the call, so the others may read it.
    pub fn load_arguments<'e>(
        &mut self,
        ctx: &mut Context,
        passed: Vec<Passed<'e>>,
    ) -> Result<(Vec<Value>, Option<CollectorOperand>, WriteBacks<'e>), EmitError>
    where
        'a: 'e,
    {
        let (moved, read): (Vec<_>, Vec<_>) =
            (passed.into_iter().enumerate()).partition(|(_, passed)| passed.moves());
        let mut operands = Vec::with_capacity(moved.len() + read.len());
        let mut collector = None;
        let mut write_backs = Vec::new();
        for (position, passed) in read.into_iter().chain(moved) {
            let operand = match passed {
                Passed::Argument(argument) => {
                    self.load_argument(ctx, argument, &mut write_backs)?
                }
                Passed::Built(value) => value,
                Passed::Collected(collected) => {
                    let (built, operand) = self.collected(ctx, collected, &mut write_backs)?;
                    collector = Some(operand);
                    built
                }
            };
            operands.push((position, operand));
        }
        operands.sort_by_key(|(position, _)| *position);
        let operands = operands.into_iter().map(|(_, operand)| operand).collect();
        Ok((operands, collector, write_backs))
    }

    /// The operands `arguments` pass, converted, then loaded, both in source
    /// order, and what their call stores back ([`Self::load_arguments`]).
    pub fn arguments_as_written<'e>(
        &mut self,
        ctx: &mut Context,
        arguments: Vec<Argument<'e>>,
    ) -> Result<(Vec<Value>, WriteBacks<'e>), EmitError>
    where
        'a: 'e,
    {
        let converted = (arguments.into_iter())
            .map(|argument| (self.convert_argument(ctx, argument)).map(Passed::Argument))
            .collect::<Result<_, _>>()?;
        (self.load_arguments(ctx, converted))
            .map(|(operands, _, write_backs)| (operands, write_backs))
    }

    /// The receiver of an accessor of shape `shape` and its indexes, as
    /// `arguments` write them, converted, then loaded, both in source order, an
    /// index its collector gathers as an element of it, with no load built; and
    /// what the accessor stores back.
    pub fn accessor_operands<'e>(
        &mut self,
        ctx: &mut Context,
        arguments: Vec<Argument<'e>>,
        shape: &AccessorShape,
    ) -> Result<(Value, Vec<Written>, WriteBacks<'e>), EmitError>
    where
        'a: 'e,
    {
        let owned = shape.owns_elements();
        let gathers = |at: usize| at > 0 && shape.filled.gathers(at - 1);
        let mut converted = Vec::with_capacity(arguments.len());
        for (at, argument) in arguments.into_iter().enumerate() {
            converted.push(if gathers(at) {
                self.convert_element(ctx, argument, owned)?
            } else {
                self.convert_argument(ctx, argument)?
            });
        }
        let (operands, write_backs) = self.accessor_loads(ctx, converted, (gathers, owned))?;
        let mut operands = operands.into_iter();
        let Some(receiver) = operands.next().and_then(|receiver| receiver.value()) else {
            return self.refuse("call.operand");
        };
        Ok((receiver, operands.collect(), write_backs))
    }

    /// The converted operands `arguments` of an accessor, loaded in source
    /// order, one it `gathers` at its position as an element of its collector,
    /// `owned` by it or not; and what the accessor stores back.
    fn accessor_loads<'e>(
        &mut self,
        ctx: &mut Context,
        arguments: Vec<Argument<'e>>,
        (gathers, owned): (impl Fn(usize) -> bool, bool),
    ) -> Result<(Vec<Written>, WriteBacks<'e>), EmitError>
    where
        'a: 'e,
    {
        let (moved, read): (Vec<_>, Vec<_>) =
            (arguments.into_iter().enumerate()).partition(|(_, argument)| argument.moves());
        let mut operands = Vec::with_capacity(moved.len() + read.len());
        let mut write_backs = Vec::new();
        for (at, argument) in read.into_iter().chain(moved) {
            let operand = if gathers(at) {
                Written::Element(self.element(ctx, argument, owned, &mut write_backs)?)
            } else {
                Written::Value(self.load_argument(ctx, argument, &mut write_backs)?)
            };
            operands.push((at, operand));
        }
        operands.sort_by_key(|(at, _)| *at);
        let operands = operands.into_iter().map(|(_, operand)| operand).collect();
        Ok((operands, write_backs))
    }

    /// The operand `operand` binding `binding`, whose consumer takes it where
    /// it is written.
    pub fn passed_operand(
        &mut self,
        ctx: &mut Context,
        operand: &ExprTree,
        binding: Option<OperandBinding>,
    ) -> Result<Value, EmitError> {
        let argument = self.write_argument(ctx, operand, binding)?;
        self.taken(ctx, argument)
    }

    /// The operand `operand`, a temporary bound by `binding`, passed by
    /// address, whose consumer takes it where it is written.
    pub fn addressed_temporary(
        &mut self,
        ctx: &mut Context,
        operand: &ExprTree,
        binding: Option<OperandBinding>,
    ) -> Result<Value, EmitError> {
        let state = self.write_temporary(ctx, operand, true)?;
        let argument = self.argument(operand, binding, state);
        self.taken(ctx, argument)
    }

    /// `argument` converted, then loaded, whose consumer takes it where it is
    /// written, and stores nothing back.
    pub fn taken(&mut self, ctx: &mut Context, argument: Argument<'_>) -> Result<Value, EmitError> {
        let argument = self.convert_argument(ctx, argument)?;
        let mut write_backs = Vec::new();
        let value = self.load_argument(ctx, argument, &mut write_backs)?;
        self.refuse_write_backs(&write_backs)?;
        Ok(value)
    }

    /// The expression `operand` passes: what a `^` is over when that is a
    /// temporary, which the `^` transfers nothing of, else itself.
    pub fn untransferred<'e>(&self, operand: &'e ExprTree) -> &'e ExprTree {
        let transfer = self.handled(operand);
        let transfers = self
            .tables
            .expression(transfer.node)
            .is_some_and(|node| matches!(node.op, CheckedOp::Transfer { .. }));
        transfer
            .children
            .first()
            .filter(|inner| transfers && self.temporary_root(inner))
            .unwrap_or(operand)
    }

    /// `operand`, `read` emitted, bound by `binding`, as a collector that owns
    /// its elements takes it: an owned value from the storage that owns it, any
    /// other loaded.
    pub fn owned_element(
        &mut self,
        ctx: &mut Context,
        (read, operand): (&ExprTree, Operand<'_>),
        binding: Option<OperandBinding>,
    ) -> Result<Element, EmitError> {
        let place = match &operand.value {
            AnyValue::Memory(
                MRValue::Slot { slot, .. }
                | MRValue::View {
                    slot,
                    indirect: true,
                    ..
                },
            ) => self.slot_root(*slot),
            AnyValue::Memory(MRValue::Place(place)) => place.clone(),
            _ => {
                let uses = temporary_uses(binding, false);
                return self
                    .load_written(ctx, read, operand, uses)
                    .map(Element::value);
            }
        };
        Ok(Element::Place {
            place,
            at: operand.location,
            taken: true,
        })
    }

    /// `operand`, `read` emitted, bound by `binding`, as a collector that
    /// borrows its elements takes it, as upstream's `emitMBValue` gives a
    /// value's address: where it lies, else its value. All of a parameter held
    /// as a value is one, whose parameter is kept live.
    pub fn borrowed_element(
        &mut self,
        ctx: &mut Context,
        (read, operand): (&ExprTree, Operand<'_>),
        binding: Option<OperandBinding>,
    ) -> Result<Element, EmitError> {
        let mut owner = None;
        let place = match &operand.value {
            AnyValue::Memory(MRValue::Slot { slot, .. } | MRValue::View { slot, .. }) => {
                Some(self.slot_root(*slot))
            }
            AnyValue::Memory(MRValue::Place(place)) => Some(place.clone()),
            AnyValue::Place(MLValue { place, .. }) if self.is_value_parameter(ctx, place)? => {
                owner = Some(self.slot_root(place.root));
                None
            }
            AnyValue::Place(MLValue {
                place,
                ty,
                load: Load::Referent(_),
                ..
            }) => Some(Place {
                ty: Some(*ty),
                through: Some(place.root),
                ..place.clone()
            }),
            value => {
                if let AnyValue::Place(MLValue {
                    load: Load::Element,
                    ..
                }) = value
                {
                    self.interior_invalidations(ctx, operand.expression)?;
                }
                value.borrowed_place().cloned()
            }
        };
        if let Some(place) = place {
            return Ok(self.element_at(ctx, place, (operand.location, false)));
        }
        let uses = temporary_uses(binding, false);
        let value = self.load_written(ctx, read, operand.uncopied(), uses)?;
        Ok(Element::Value { value, owner })
    }

    /// The argument `operand`, bound by `binding`, in state `state`.
    fn argument<'e>(
        &self,
        operand: &'e ExprTree,
        binding: Option<OperandBinding>,
        state: State<'e>,
    ) -> Argument<'e> {
        Argument {
            node: operand.node,
            operand,
            binding,
            anchors: self.anchors_allowed,
            state,
        }
    }

    /// The positional arguments `args` of call `node`, which `expression`
    /// evaluates, as [`Self::write_arguments`] writes them.
    fn write_positional<'e>(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&'e ExprTree, &CheckedExpr),
        (args, segments): (&[CheckedNodeId], Option<bool>),
    ) -> Result<Vec<Argument<'e>>, EmitError>
    where
        'a: 'e,
    {
        // A template string holds each interpolation's value where it is written.
        let interpolates = matches!(
            &node.op,
            CheckedOp::Call { name, .. } if name == LangItem::MakeTString.linked()
        );
        let mut arguments = Vec::with_capacity(args.len());
        for (position, argument) in args.iter().enumerate() {
            let Some(operand) = child(expression, *argument) else {
                return self.refuse("call.operand");
            };
            if self.unpacks(*argument) {
                let state = self.write_unpacked(ctx, operand, segments)?;
                arguments.push(self.argument(operand, None, state));
                continue;
            }
            let source = CheckedCallArgumentSource::Positional(position);
            let mut written = self.write_argument(ctx, operand, binding(node, source))?;
            if interpolates {
                written = self.read_pair(ctx, written)?;
            }
            arguments.push(written);
        }
        Ok(arguments)
    }

    /// `argument` converted as its parameter takes it, ahead of its load: an
    /// `@implicit` conversion's constructor called, a literal materialized, a
    /// display built, and a place the check copies copied.
    fn convert_argument<'e>(
        &mut self,
        ctx: &mut Context,
        argument: Argument<'e>,
    ) -> Result<Argument<'e>, EmitError>
    where
        'a: 'e,
    {
        let argument = if self.converts(argument.operand) {
            self.read_pair(ctx, argument)?
        } else {
            argument
        };
        let enclosing = std::mem::replace(&mut self.anchors_allowed, argument.anchors);
        let state = match argument.state {
            State::Read(read, operand) if operand.converts() => self
                .load_written(ctx, read, operand, Uses::default())
                .map(State::Passed),
            State::Received(receiver) => self.convert_receiver(ctx, receiver).map(State::Received),
            State::Temporary(temporary) => self
                .convert_temporary(ctx, temporary, argument.binding)
                .map(State::Temporary),
            state => Ok(state),
        };
        self.anchors_allowed = enclosing;
        Ok(Argument {
            state: state?,
            ..argument
        })
    }

    /// `argument`, its getter called when it is the read of an accessor pair
    /// whose getter has not run.
    fn read_pair<'e>(
        &mut self,
        ctx: &mut Context,
        argument: Argument<'e>,
    ) -> Result<Argument<'e>, EmitError>
    where
        'a: 'e,
    {
        let Argument {
            node,
            operand,
            binding,
            anchors,
            state,
        } = argument;
        let state = match state {
            State::Pair(read) => {
                let enclosing = std::mem::replace(&mut self.anchors_allowed, anchors);
                let state =
                    self.load_pair_read(ctx, read, |this, ctx| this.written(ctx, operand, binding));
                self.anchors_allowed = enclosing;
                state?
            }
            state => state,
        };
        Ok(Argument {
            node,
            operand,
            binding,
            anchors,
            state,
        })
    }

    /// `argument`, converted, as its callee takes it: a place's reference, or
    /// its load; a temporary read out of its slot, lent, or moved out of it. What
    /// it loads through a getter for its callee to write joins `write_backs`.
    fn load_argument<'e>(
        &mut self,
        ctx: &mut Context,
        argument: Argument<'e>,
        write_backs: &mut WriteBacks<'e>,
    ) -> Result<Value, EmitError>
    where
        'a: 'e,
    {
        if matches!(argument.state, State::Pair(_)) {
            let read = self.read_pair(ctx, argument)?;
            let converted = self.convert_argument(ctx, read)?;
            return self.load_argument(ctx, converted, write_backs);
        }
        let Argument {
            node,
            operand,
            binding,
            anchors,
            state,
        } = argument;
        let Some(location) = self
            .tables
            .expression(operand.node)
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        match state {
            State::Received(receiver) => self.load_receiver(ctx, receiver, write_backs),
            State::Retained { place, reached } => {
                self.retained_reference(ctx, (&place, reached), &location)
            }
            State::Lent { place, at } => self.addressed_read(ctx, &place, &at),
            State::Dynamic(lvalue) => {
                let place = self.load_dlvalue(ctx, &lvalue)?;
                let reference = self.retained_reference(ctx, (&place, true), &location)?;
                write_backs.push((lvalue, place));
                Ok(reference)
            }
            State::Materialized { slot, wanted } => self.slot_operand(ctx, slot, wanted, &location),
            State::Unpacked { place, ty, at } => {
                let value = self.load_place(ctx, &place, ty, (&at, place.root))?;
                self.value_tys.insert(value, ty);
                Ok(value)
            }
            State::Read(read, operand) => self.load_written(ctx, read, operand, Uses::default()),
            State::Temporary(temporary) => {
                let enclosing = std::mem::replace(&mut self.anchors_allowed, anchors);
                let loaded = self.load_temporary(ctx, temporary, (binding, &location));
                self.anchors_allowed = enclosing;
                loaded
            }
            State::Held(held) => {
                let argument = self.reread_argument(ctx, (operand, node), *held)?;
                self.load_argument(ctx, argument, write_backs)
            }
            State::Passed(value) => Ok(value),
            State::Pair(_) => self.refuse("arg.unread_pair"),
        }
    }

    /// The collector of `collected`, and the operand it is.
    fn collected<'e>(
        &mut self,
        ctx: &mut Context,
        collected: Collected<'e>,
        write_backs: &mut WriteBacks<'e>,
    ) -> Result<(Value, CollectorOperand), EmitError>
    where
        'a: 'e,
    {
        let Collected {
            elements,
            collects,
            location,
            position,
        } = collected;
        let owned = owns_elements(collects.0);
        let elements = self.gathered(ctx, elements, owned, write_backs)?;
        let (built, postlude) = self.collector(ctx, collects, &elements, &location)?;
        let operand = CollectorOperand {
            position,
            postlude,
            span: location.clone(),
            location: Some(location),
        };
        Ok((built, operand))
    }

    /// The converted elements `arguments` a collector gathers, `owned` by it or
    /// not ([`Self::element`]), a pack the call unpacks loaded.
    fn gathered<'e>(
        &mut self,
        ctx: &mut Context,
        arguments: Vec<Argument<'e>>,
        owned: bool,
        write_backs: &mut WriteBacks<'e>,
    ) -> Result<Vec<Gathered>, EmitError>
    where
        'a: 'e,
    {
        (arguments.into_iter())
            .map(|argument| {
                let node = argument.node;
                let unpacked = self.unpacks(node);
                let element = if unpacked {
                    Element::value(self.load_argument(ctx, argument, write_backs)?)
                } else {
                    self.element(ctx, argument, owned, write_backs)?
                };
                Ok(Gathered {
                    element,
                    ty: self.node_ty(node),
                    unpacked,
                })
            })
            .collect()
    }

    /// `argument` converted as a collector takes it, `owned` by it or not. One
    /// that borrows its elements copies none, whatever the check copies: it
    /// takes each one's address where it lies.
    fn convert_element<'e>(
        &mut self,
        ctx: &mut Context,
        argument: Argument<'e>,
        owned: bool,
    ) -> Result<Argument<'e>, EmitError>
    where
        'a: 'e,
    {
        let argument = self.read_pair(ctx, argument)?;
        let lent = match &argument.state {
            State::Read(_, operand)
            | State::Temporary(Temporary {
                built: Built::Value(operand),
                ..
            }) => !owned && !matches!(operand.value, AnyValue::Param(_)),
            _ => false,
        };
        if lent {
            return Ok(argument);
        }
        self.convert_argument(ctx, argument)
    }

    /// `argument`, converted, as a collector takes it, `owned` by it or not: the
    /// place it lies at, with no reference to it built, else its value. An
    /// owning collector takes no place its caller keeps.
    fn element<'e>(
        &mut self,
        ctx: &mut Context,
        argument: Argument<'e>,
        owned: bool,
        write_backs: &mut WriteBacks<'e>,
    ) -> Result<Element, EmitError>
    where
        'a: 'e,
    {
        let Some(location) = self
            .tables
            .expression(argument.operand.node)
            .map(CheckedExpr::location)
        else {
            return self.refuse("expr.unchecked");
        };
        let (place, at) = match argument.state {
            State::Retained { .. } | State::Lent { .. } | State::Dynamic(_) if owned => {
                return self.refuse("collector.borrowed");
            }
            State::Retained { place, .. } => (place, location),
            State::Lent { place, at } => (place, at),
            State::Dynamic(lvalue) => {
                let place = self.load_dlvalue(ctx, &lvalue)?;
                write_backs.push((lvalue, place.clone()));
                (place, location)
            }
            State::Materialized { slot, .. }
            | State::Temporary(Temporary {
                built: Built::Slot(slot),
                ..
            }) => (self.hidden_place(ctx, slot)?, location),
            State::Temporary(Temporary {
                built: Built::Anchor(slot, at),
                ..
            }) if !owned => (self.hidden_place(ctx, slot)?, at),
            State::Read(read, operand)
            | State::Temporary(Temporary {
                value: read,
                built: Built::Value(operand),
                ..
            }) => {
                let binding = argument.binding;
                return if owned {
                    self.owned_element(ctx, (read, operand), binding)
                } else {
                    self.borrowed_element(ctx, (read, operand), binding)
                };
            }
            _ => {
                return (self.load_argument(ctx, argument, write_backs)).map(Element::value);
            }
        };
        Ok(self.element_at(ctx, place, (at, owned)))
    }

    /// Whether `place` is all of a parameter upstream holds as a value rather
    /// than in storage: a `read` parameter of a register-passable type.
    fn is_value_parameter(&self, ctx: &Context, place: &Place) -> Result<bool, EmitError> {
        if !place.is_whole_root()
            || place.through.is_some()
            || !self.read_params.contains(&place.root)
            || self.ref_bindings.contains(&place.root)
        {
            return Ok(false);
        }
        self.slot_tys
            .get(&place.root)
            .map_or(Ok(false), |ty| self.register_passable(ctx, *ty))
    }

    /// `operand`, bound by `binding`, emitted where it is written: a temporary
    /// the check materialized stored in its owner's slot; the place the check
    /// retains for a `mut` or `ref` parameter; the place a `read` reads
    /// ([`Self::write_place_read`]); any other value a temporary's
    /// ([`Self::write_temporary`]), passed by address when the parameter's
    /// binding takes it so.
    fn written<'e>(
        &mut self,
        ctx: &mut Context,
        operand: &'e ExprTree,
        binding: Option<OperandBinding>,
    ) -> Result<State<'e>, EmitError>
    where
        'a: 'e,
    {
        let Some(node) = self.tables.expression(operand.node) else {
            return self.refuse("expr.unchecked");
        };
        let bound = match binding {
            Some(OperandBinding::Read { by_address }) => Some(by_address),
            _ => None,
        };
        if let Some(temporary) = self.tables.materialized_temporary(operand.node)
            && !self.converts(operand)
        {
            if reads_by_value(node) && bound == Some(false) {
                return self.write_read(ctx, self.handled(operand));
            }
            let wanted = if self.retains(operand) {
                Some(OriginMutSlot::Known(true))
            } else {
                (bound == Some(true)).then_some(OriginMutSlot::Known(false))
            };
            let (slot, reference) = self.stored_temporary(ctx, operand, temporary)?;
            return Ok(match reference {
                Some(reference) => State::Passed(reference),
                None => State::Materialized { slot, wanted },
            });
        }
        let CheckedOp::Implicit { op, .. } = &node.op else {
            if self.call_setup_read(ctx, operand) {
                if bound == Some(true) {
                    return self.refuse("arg.setup_by_address");
                }
                return self.write_read(ctx, operand);
            }
            return self.write_temporary(ctx, operand, bound == Some(true));
        };
        match op {
            ImplicitOp::Retain => self.write_retained(ctx, operand),
            ImplicitOp::Read {
                in_place,
                by_address,
            } => {
                let Some(read) = operand.children.first() else {
                    return self.refuse("expr.implicit.Read");
                };
                if !in_place {
                    let by_address = bound.unwrap_or_else(|| !reads_by_value(node));
                    return self.write_temporary(ctx, read, by_address);
                }
                if self.converts(read)
                    || self.unplaced_constant(read)
                    || self.type_constant(read)
                    || self.inflates(read)
                    || self.temporary_root(read)
                {
                    let by_address = bound.unwrap_or(*by_address);
                    return self.write_temporary(ctx, read, by_address);
                }
                let by_address = match bound {
                    Some(false)
                        if self.place(ctx, read).is_ok_and(|place| {
                            self.whole_reference_parameter(&place)
                                || (place.is_whole_root()
                                    && self.ref_bindings.contains(&place.root))
                        }) =>
                    {
                        false
                    }
                    bound => *by_address || bound == Some(true),
                };
                self.write_place_read(ctx, (operand, read), (by_address, bound))
            }
            ImplicitOp::Borrow { .. } | ImplicitOp::Consume { .. } => self.refuse("arg.borrow"),
            ImplicitOp::MaterializeTemporary(_) => self.refuse("arg.materialized"),
            ImplicitOp::Construct(_) => self.write_temporary(ctx, operand, bound == Some(true)),
            _ if self.call_setup_read(ctx, operand) => {
                if bound == Some(true) {
                    return self.refuse("arg.setup_by_address");
                }
                self.write_read(ctx, operand)
            }
            _ => self.write_temporary(ctx, operand, bound == Some(true)),
        }
    }

    /// The value of `read`, emitted and read by value.
    fn write_read<'e>(
        &mut self,
        ctx: &mut Context,
        read: &'e ExprTree,
    ) -> Result<State<'e>, EmitError>
    where
        'a: 'e,
    {
        let operand = self.write_value(ctx, read)?;
        Ok(State::Read(read, operand))
    }

    /// The place a `mut` or `ref` argument `operand` is, which the check
    /// retains: an accessor pair formed, its getter left to its load; one below a
    /// call's reference result reached through the result's hidden slot
    /// ([`Emitter::lvalue`]); else the place itself.
    fn write_retained<'e>(
        &mut self,
        ctx: &mut Context,
        operand: &'e ExprTree,
    ) -> Result<State<'e>, EmitError>
    where
        'a: 'e,
    {
        if self.is_dynamic(operand) {
            return self.dlvalue(ctx, operand).map(State::Dynamic);
        }
        let reached = self.reaches_reference_result(operand)
            || self.takes_ops(operand)
            || self.rooted_at_temporary(operand);
        let place = if reached {
            self.lvalue(ctx, operand)?
        } else {
            self.place(ctx, operand)?
        };
        Ok(State::Retained { place, reached })
    }

    /// The reference a `mut` or `ref` parameter takes of `place` at
    /// `location`: the reference a `ref` binding's slot holds
    /// ([`mojito_dialect::place::stored_handle`]), unless ops of its own
    /// `reached` the place; else the place's mutable reference, where its read
    /// would lie ([`read_origin`]).
    fn retained_reference(
        &mut self,
        ctx: &mut Context,
        (place, reached): (&Place, bool),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let mutable = OriginMutSlot::Known(true);
        let binds_root = self.ref_bindings.contains(&place.root);
        if let Some(StoredHandle {
            place: handle_place,
            handle,
        }) = stored_handle(ctx, place, binds_root, mutable.clone()).filter(|_| !reached)
        {
            return self.place_reference(ctx, &handle_place, handle, (location, place.root));
        }
        let handle_ty = self.place_handle_ty(ctx, place, mutable)?;
        self.place_reference(ctx, place, handle_ty, (location, read_origin(place)))
    }

    /// The `read` of the place `read` designates, operand `operand` read in
    /// place: the place, when it is passed `by_address`, reached where it is
    /// written; else its value, a reference's referent the check does not copy
    /// uncopied. A place the check retains passes its mutable reference
    /// ([`Self::write_retained`]), which takes precedence over the `read`. A
    /// `^` transfer the check bound to the `read` lends its operand's place, as
    /// a plain read does. A copy read by address is refused. `bound` is the
    /// callee's binding of the operand, by address or not, when it binds it as
    /// a read.
    fn write_place_read<'e>(
        &mut self,
        ctx: &mut Context,
        (operand, read): (&'e ExprTree, &'e ExprTree),
        (by_address, bound): (bool, Option<bool>),
    ) -> Result<State<'e>, EmitError>
    where
        'a: 'e,
    {
        let Some(mut node) = self.tables.expression(operand.node) else {
            return self.refuse("expr.unchecked");
        };
        let mut read = read;
        if let Some(CheckedOp::Transfer { verdict, .. }) =
            self.tables.expression(read.node).map(|node| &node.op)
            && *verdict != Some(TransferVerdict::TrivialCopy)
            && let Some(inner) = read.children.first()
            && let Some(inner_node) = self.tables.expression(inner.node)
        {
            read = inner;
            node = inner_node;
        }
        if matches!(
            self.tables.expression(read.node).map(|node| &node.op),
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Retain,
                ..
            })
        ) {
            return self.write_retained(ctx, read);
        }
        let copies = self.copies(read);
        if by_address {
            if copies {
                return self.refuse("arg.read_copy");
            }
            let place = if self.takes_ops(read) || self.rooted_at_temporary(read) {
                self.lvalue(ctx, read)?
            } else if self.reaches_reference_result(read) {
                let at = self
                    .projects_reference(ctx, read, bound != Some(true))
                    .then(|| node.location());
                self.at(at, |this| this.lvalue(ctx, read))?
            } else {
                self.place(ctx, read)?
            };
            return Ok(State::Lent {
                place,
                at: node.location(),
            });
        }
        if !copies && self.borrows_reference_result(ctx, read) {
            let operand = self.uncopied_reference(ctx, read)?;
            return Ok(State::Read(read, operand));
        }
        if !copies && self.aggregate_name(ctx, read) {
            let place = self.place(ctx, read)?;
            let Some(ty) = place.ty.or_else(|| node.ty.map(TypeHandle::from)) else {
                return self.refuse("expr.untyped");
            };
            let value = AnyValue::Place(MLValue {
                origin: place.root,
                place,
                ty,
                value_ty: ty,
                load: Load::Place,
            });
            let operand = Operand::new(read, node.location(), value);
            return Ok(State::Read(read, operand));
        }
        self.write_read(ctx, read)
    }

    /// The pack the argument `spread` unpacks: an owned one moved out of its
    /// binding (`*args^`), any other loaded, through the reference a capture
    /// holds it by. A concatenation of references `segment` calls mutable or
    /// not takes the pack's `_value`, its `!lit.ref.pack`, in the pack's stead,
    /// as upstream's `emitUnpackedPackSegment` reads it.
    fn write_unpacked<'e>(
        &mut self,
        ctx: &mut Context,
        spread: &'e ExprTree,
        segment: Option<bool>,
    ) -> Result<State<'e>, EmitError>
    where
        'a: 'e,
    {
        let Some(pack) = self.handled(spread).children.first() else {
            return self.refuse("call.operand");
        };
        let used = self.handled(pack);
        let Some(node) = self.tables.expression(used.node) else {
            return self.refuse("expr.unchecked");
        };
        if matches!(node.op, CheckedOp::Transfer { .. }) {
            return self.write_read(ctx, pack);
        }
        let place = self.unpacked_place(ctx, used, segment)?;
        let Some(ty) = place.ty else {
            return self.refuse("expr.untyped");
        };
        Ok(State::Unpacked {
            place,
            ty,
            at: node.location(),
        })
    }

    /// The temporary `value` evaluates, bound by its address when
    /// `by_address`, emitted where it is written: a conversion's source, a
    /// literal, and a display's elements alone ([`Built`]); an owned value in
    /// the storage it needs ([`Self::settled`]); any other unloaded.
    fn write_temporary<'e>(
        &mut self,
        ctx: &mut Context,
        value: &'e ExprTree,
        by_address: bool,
    ) -> Result<State<'e>, EmitError>
    where
        'a: 'e,
    {
        let handled = self.handled(value);
        let Some(node) = self.tables.expression(handled.node) else {
            return self.refuse("expr.unchecked");
        };
        // A payload read where it lies is passed by address as its reference.
        if by_address
            && matches!(
                node.op,
                CheckedOp::Variant {
                    op: VariantOp::Get { .. },
                    ..
                }
            )
            && self.lends_place(value)
        {
            let place = self.lvalue(ctx, value)?;
            return Ok(State::Lent {
                place,
                at: node.location(),
            });
        }
        let source = handled.children.first();
        let built = if let Some(slot) = self.own_result_slot(ctx, value)? {
            Built::Slot(slot)
        } else if let Some(call) = self.write_display(ctx, value)? {
            Built::Display(Box::new(call))
        } else if let CheckedOp::Implicit { op, .. } = &node.op
            && let (ImplicitOp::Construct(_) | ImplicitOp::Materialize { .. }, Some(source)) =
                (op, source)
        {
            self.build_assertions(ctx, value)?;
            if let ImplicitOp::Construct(conversion) = op {
                let written = self.write_source(ctx, conversion, source, true)?;
                Built::Conversion {
                    node: node.id,
                    conversion,
                    source,
                    written,
                }
            } else {
                Built::Literal(handled, self.write_value(ctx, source)?)
            }
        } else {
            let operand = self.write_value(ctx, value)?;
            if matches!(operand.value, AnyValue::Register(_)) {
                let loaded = self.load_written(ctx, value, operand, Uses::default())?;
                self.settled(ctx, value, loaded, by_address)?
            } else {
                Built::Value(operand)
            }
        };
        Ok(State::Temporary(Temporary {
            value,
            by_address,
            built,
        }))
    }

    /// `temporary`, bound by `binding`, converted: a conversion's constructor
    /// called on its source, a literal materialized at its parameter's type, a
    /// display built out of its elements, a place the check copies copied, and
    /// a compile-time value built; each then in the storage it needs
    /// ([`Self::settled`]).
    fn convert_temporary<'e>(
        &mut self,
        ctx: &mut Context,
        temporary: Temporary<'e>,
        binding: Option<OperandBinding>,
    ) -> Result<Temporary<'e>, EmitError> {
        let Temporary {
            value,
            by_address,
            built,
        } = temporary;
        let converted = match built {
            Built::Conversion {
                node,
                conversion,
                source,
                written,
            } => {
                let converted = self.convert_source(ctx, (node, conversion), (source, written))?;
                let Some(at) = self.tables.expression(source.node) else {
                    return self.refuse("expr.unchecked");
                };
                let operand = Operand::new(self.handled(value), at.location(), converted);
                match operand.value {
                    AnyValue::Register(SRValue(converted)) => converted,
                    _ => {
                        return Ok(Temporary {
                            value,
                            by_address,
                            built: Built::Value(operand),
                        });
                    }
                }
            }
            Built::Literal(literal, operand) => self.built_literal(ctx, literal, operand)?,
            Built::Display(call) => self.finish_call(ctx, *call)?,
            Built::Value(operand) if operand.converts() => {
                let uses = temporary_uses(binding, by_address);
                self.load_written(ctx, value, operand, uses)?
            }
            built => {
                return Ok(Temporary {
                    value,
                    by_address,
                    built,
                });
            }
        };
        Ok(Temporary {
            value,
            by_address,
            built: self.settled(ctx, value, converted, by_address)?,
        })
    }

    /// The storage of `built`, the value of temporary `value`, taken by its
    /// address when `by_address`: its call-result slot when its producer
    /// returns it through memory ([`Self::result_storage`],
    /// [`Self::loaned_call_result`]), or the slot holding the loans it carries
    /// ([`Self::anchor`]); a hidden slot when it is taken by address
    /// ([`Self::materialize_operand`]); else its register.
    fn settled<'e>(
        &mut self,
        ctx: &mut Context,
        value: &ExprTree,
        built: Value,
        by_address: bool,
    ) -> Result<Built<'e>, EmitError> {
        if let Some(slot) = self.result_storage(ctx, value, built)? {
            return Ok(Built::Slot(slot));
        }
        if let Some(anchored) = self.anchor(ctx, value, built)? {
            return Ok(anchored);
        }
        if let Some(slot) = self.loaned_call_result(ctx, value, built)? {
            return Ok(Built::Slot(slot));
        }
        if by_address {
            return self
                .materialize_operand(ctx, value, built)
                .map(Built::Passed);
        }
        Ok(Built::Passed(built))
    }

    /// `temporary`, bound by `binding`, as its callee takes it at `location`:
    /// a value no slot holds loaded; a slot read by a `read` parameter, or by
    /// its reference when it is taken by address, and moved out of by an owning
    /// one.
    fn load_temporary(
        &mut self,
        ctx: &mut Context,
        temporary: Temporary<'_>,
        (binding, location): (Option<OperandBinding>, &SourceSpan),
    ) -> Result<Value, EmitError> {
        let Temporary {
            value,
            by_address,
            built,
        } = temporary;
        let built = match built {
            Built::Value(operand) => {
                let uses = temporary_uses(binding, by_address);
                let loaded = self.load_written(ctx, value, operand, uses)?;
                self.settled(ctx, value, loaded, by_address)?
            }
            built => built,
        };
        let reads =
            matches!(binding, Some(OperandBinding::Read { .. })) && self.binds_temporary(value);
        let immutable = (by_address && reads).then_some(OriginMutSlot::Known(false));
        match built {
            Built::Slot(slot) if !reads => {
                if by_address {
                    return self.refuse("arg.materialized");
                }
                self.slot_forward(ctx, slot, location)
            }
            Built::Slot(slot) => self.slot_operand(ctx, slot, immutable, location),
            Built::Anchor(slot, at) => self.slot_operand(ctx, slot, immutable, &at),
            Built::Passed(value) => Ok(value),
            Built::Conversion { .. } | Built::Literal(..) | Built::Display(_) | Built::Value(_) => {
                self.refuse("arg.unconverted")
            }
        }
    }

    /// The anchor of `value`, the temporary call operand `expression`
    /// evaluated, when it borrows caller storage: a call's, an operator's
    /// calling its dunder, an address builtin's, or a variant storage op's
    /// struct result (when the call being built anchors its arguments), or a
    /// subscript's view, carrying loans no conversion's slot holds. One
    /// returned through memory is bound to its call-result slot, which holds
    /// the loans; any other is stored in a hidden `$arg_loan_r<N>` slot
    /// holding them, which the call reads, or lends when its parameter reads
    /// it by address, and kept alive until the construct consuming it ends
    /// ([`Self::flush_anchors`]).
    fn anchor<'e>(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        value: Value,
    ) -> Result<Option<Built<'e>>, EmitError> {
        let Some(node) = self.tables.expression(self.handled(expression).node) else {
            return self.refuse("expr.unchecked");
        };
        let source = self
            .converted(expression)
            .map_or(expression, |(_, source)| source);
        let source = self.handled(source);
        let Some(core) = self.tables.expression(source.node) else {
            return self.refuse("expr.unchecked");
        };
        let subscript_view = matches!(
            core.op,
            CheckedOp::Index { .. }
                | CheckedOp::MultiIndex { .. }
                | CheckedOp::Variant {
                    op: VariantOp::Project { .. },
                    ..
                }
        );
        let call_temporary = self.anchors_allowed
            && (core.op.is_method_call()
                || core.op.operator_call().is_some()
                || matches!(
                    core.op,
                    CheckedOp::Call { .. }
                        | CheckedOp::Address { .. }
                        | CheckedOp::Variant {
                            op: VariantOp::Make { .. } | VariantOp::MakeInitWith { .. },
                            ..
                        }
                ));
        let anchored_by_conversion = self.converts(expression)
            && (self
                .tables
                .materialized_temporary(expression.node)
                .is_some()
                || self
                    .conversion_view_loans
                    .contains_key(&self.handled(expression).node));
        if !(call_temporary || subscript_view)
            || anchored_by_conversion
            || node
                .ty
                .as_ref()
                .is_none_or(|ty| ty.non_pointer_struct(ctx).is_none())
        {
            return Ok(None);
        }
        let loans = self.aggregate_borrows(ctx, expression)?;
        if loans.is_empty() {
            return Ok(None);
        }
        let location = node.location();
        let Some(reg) = self.value_regs.get(&value).copied() else {
            return self.refuse("expr.unnumbered");
        };
        let value_ty = self.value_tys.get(&value).copied();
        let Some(ty) = value_ty.or_else(|| node.ty.map(TypeHandle::from)) else {
            return self.refuse("expr.untyped");
        };
        let indirect = self.indirect_result(expression);
        let slot = if indirect {
            self.call_result_slot(ctx, value, (reg, ty))?
        } else {
            self.hidden_slot(ctx, value, (&format!("{ARG_LOAN_SLOT}{reg}"), ty))?
        };
        self.establish_loans(ctx, slot, &loans, &location)?;
        self.aggregate_loans.insert(slot, loans);
        if indirect {
            return Ok(Some(Built::Slot(slot)));
        }
        self.pending_anchors.push(slot);
        Ok(Some(Built::Anchor(slot, location)))
    }

    /// The storage of `value`, by-address `read` operand `expression` that no
    /// storage holds: for a temporary the operand owns, a hidden slot it is
    /// materialized in, holding the operand's loans, passed as its reference
    /// ([`Self::materialize_in_slot`]), as upstream passes the `!lit.ref` of
    /// an anonymous temporary; a reference, a function's name, and a
    /// value read out of storage it does not own stay values. A read that
    /// lends its place has built that place's reference already
    /// ([`Self::emit_load`]); one that loaded it is refused
    /// (`arg.materialized_load`).
    fn materialize_operand(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        value: Value,
    ) -> Result<Value, EmitError> {
        if defined_by::<RefLoadOp>(ctx, value) {
            return self.refuse("arg.materialized_load");
        }
        let Some(ty) = self.value_or_node_ty(value, expression.node) else {
            return Ok(value);
        };
        if !owned_temporary(ctx, value, Some(ty)) {
            return Ok(value);
        }
        self.materialize_in_slot(ctx, expression, value, ty)
    }
}

/// What a written argument is until its callee takes it.
enum State<'e> {
    /// The receiver of a method's call.
    Received(Receiver<'e>),
    /// The place a `mut` or `ref` parameter takes, and whether ops of its own
    /// reached it.
    Retained {
        place: Place,
        reached: bool,
    },
    /// The place a `read` parameter takes by address, its reference located at
    /// `at`.
    Lent {
        place: Place,
        at: SourceSpan,
    },
    /// The accessor pair a `mut` parameter takes the value of.
    Dynamic(DLValue<'e>),
    /// The owner's slot of a temporary the check materialized, passed by a
    /// reference as mutable as `wanted`, or read whole.
    Materialized {
        slot: VarId,
        wanted: Option<OriginMutSlot>,
    },
    /// A pack the call unpacks, read where it lies.
    Unpacked {
        place: Place,
        ty: TypeHandle,
        at: SourceSpan,
    },
    /// A value read where it lies, and its expression.
    Read(&'e ExprTree, Operand<'e>),
    Temporary(Temporary<'e>),
    /// The read of an accessor pair, whose getter has not run.
    Pair(PairRead<'e>),
    /// An index another pair holds, itself the read of a pair.
    Held(Box<RereadIndex<'e>>),
    /// The value it passes.
    Passed(Value),
}

/// The temporary `value` evaluates, and whether its parameter takes its
/// address.
struct Temporary<'e> {
    value: &'e ExprTree,
    by_address: bool,
    built: Built<'e>,
}

/// What is built of a temporary.
enum Built<'e> {
    /// The source of an `@implicit` conversion, node `node`.
    Conversion {
        node: CheckedNodeId,
        conversion: &'e ImplicitConstruct,
        source: &'e ExprTree,
        written: Source<'e>,
    },
    /// A literal its parameter's type materializes, and the materialization.
    Literal(&'e ExprTree, Operand<'e>),
    /// A display's elements.
    Display(Box<WrittenCall<'e>>),
    /// Its value, not loaded.
    Value(Operand<'e>),
    /// All of it, in a slot that owns it.
    Slot(VarId),
    /// All of it, in a hidden slot holding its loans, which is read at the
    /// location beside it.
    Anchor(VarId, SourceSpan),
    /// The value its callee takes.
    Passed(Value),
}

/// How a temporary bound by `binding` is loaded.
fn temporary_uses(binding: Option<OperandBinding>, by_address: bool) -> Uses {
    Uses {
        owned: binding == Some(OperandBinding::Owned),
        addressed: by_address,
        ..Uses::default()
    }
}
