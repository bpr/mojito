//! A method's receiver, operand 0 of its call, as upstream's call emission
//! takes it: written, converted, and loaded with the call's arguments
//! ([`crate::arguments`]).
//!
//! A receiver is written where it is spelled ([`Emitter::write_receiver`]), and
//! the class of its value says what its method takes it from: a place, which it
//! lends or reads; the slot holding a temporary returned through memory, or a
//! hidden `$view_recv_r<N>` one holding the loans a temporary carries; the
//! owner's slot of a temporary the check materialized; or its register. A
//! compile-time value, and a place the check copies, is built with the
//! conversions.
//!
//! It is loaded with the arguments, ahead of them: a place's `lit.ref.load`
//! when the method reads it by value, or its `mojito.ref_make` when the method
//! takes it by address ([`Emitter::place_receiver`]), an immutable one for a
//! `read` receiver of a type the check did not prove register-passable, and one
//! as mutable as the place allows for a `mut` or `ref` one, immutable for a
//! `ref self` the call does not write through. A register temporary taken by
//! address is materialized in a hidden `$mat_r<N>` slot. A `var` receiver is
//! the owned argument it is. A `deinit` one is the storage the call consumes,
//! its `DeinitMem` operand, or, by value, what is moved out of that storage
//! once the arguments are read.

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_ast::ast::ArgConvention;
use mojito_checked::checked::{
    CheckedCallContract, CheckedExpr, CheckedOp, ImplicitOp, TransferVerdict,
};
use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;
use mojito_dialect::kgen::param::domain::declared_struct;
use mojito_dialect::lit::types::{OriginMutSlot, RefType};
use mojito_dialect::place::{Place, PlaceLoan, StoredHandle, stored_handle};
use mojito_dialect::pop::memory::pointer_struct;
use mojito_dialect::slots::VIEW_RECEIVER_SLOT;
use mojito_dialect::type_facts::owns_droppable_storage;
use mojito_dialect::types::{dyn_cast, isa};

use crate::arguments::Argument;
use crate::conversions::owned_temporary;
use crate::dlvalues::{DLValue, StoredElement, WriteBacks};
use crate::emitter::{EmitError, Emitter};
use crate::expr_tree::ExprTree;
use crate::operand_bindings::{OperandBinding, receiver_by_address};
use crate::pair_reads::PairRead;
use crate::values::{AnyValue, MBPValue, MBValue, MLValue, MRValue, Operand, SRValue, Uses};

/// A written receiver, and how its method takes it.
pub struct Receiver<'e> {
    /// The receiver as it is spelled, with the uses over it.
    spelled: &'e ExprTree,
    /// The expression whose node types and locates it.
    expression: &'e ExprTree,
    passing: Passing,
    held: Held<'e>,
}

impl<'e> Receiver<'e> {
    /// The operand `spelled`, its value of the expression `expression`, lying
    /// in `place`, which its call takes by the `address` given, when it takes
    /// one, and `consumed` or not.
    pub const fn at(
        (spelled, expression): (&'e ExprTree, &'e ExprTree),
        place: Place,
        (address, consumed): (Option<Address>, bool),
    ) -> Self {
        Self {
            spelled,
            expression,
            passing: Passing { address, consumed },
            held: Held::At(place),
        }
    }

    /// Whether its load moves it out of the place it lies in.
    pub const fn moves(&self) -> bool {
        self.passing.consumed && self.passing.address.is_none() && matches!(self.held, Held::At(_))
    }

    /// Whether another load of it gives it again: its place, or an accessor
    /// pair's value, which no load consumes.
    pub const fn reloads(&self) -> bool {
        !self.passing.consumed
            && matches!(
                self.held,
                Held::At(_) | Held::Dynamic(_) | Held::Read(PairRead::Held(_))
            )
    }
}

/// A subscript's receiver, written once for its getter and its setter, which
/// each load it ([`Emitter::shared_receiver`]).
pub enum SharedReceiver<'e> {
    /// Loaded for each accessor.
    Unloaded(Receiver<'e>),
    /// A temporary, the receiver `receiver`, loaded as the getter takes it, and
    /// the place it was read from.
    Loaded {
        receiver: &'e ExprTree,
        value: Value,
        place: Option<Place>,
    },
}

/// How a method takes its receiver by address: as mutable as
/// `mutability` and the place allow, and, for a `ref self` the call does
/// not write through (`lend_immutably`), a mutable reference typed
/// immutable, as `call_resolved_methods`' `lend_immutably` retypes it.
#[derive(Clone)]
pub struct Address {
    pub mutability: OriginMutSlot,
    pub lend_immutably: bool,
}

impl Address {
    /// A `read self`'s address.
    pub const IMMUTABLE: Self = Self {
        mutability: OriginMutSlot::Known(false),
        lend_immutably: false,
    };

    /// A consumed receiver's address: as mutable as its place allows.
    const MUTABLE: Self = Self {
        mutability: OriginMutSlot::Known(true),
        lend_immutably: false,
    };
}

impl<'a> Emitter<'a> {
    /// The receiver `receiver` of a call bound by `contract`, written where it
    /// is spelled, with nothing of its conversion or its load built, as the
    /// call's operand 0. A reference result it reads is held by loans that
    /// exclude no argument, and a `^` over a temporary is the temporary.
    pub fn write_receiver<'e>(
        &mut self,
        ctx: &mut Context,
        contract: &CheckedCallContract,
        receiver: &'e ExprTree,
        lend_immutably: bool,
    ) -> Result<Argument<'e>, EmitError>
    where
        'a: 'e,
    {
        let by_value = self.passes_by_value(receiver);
        self.write_receiver_as(ctx, contract, receiver, (by_value, lend_immutably))
    }

    /// The receiver `receiver` of a call bound by `contract`, written as
    /// [`Self::write_receiver`] writes it, read `by_value` or not.
    pub fn write_receiver_as<'e>(
        &mut self,
        ctx: &mut Context,
        contract: &CheckedCallContract,
        receiver: &'e ExprTree,
        passed: (bool, bool),
    ) -> Result<Argument<'e>, EmitError>
    where
        'a: 'e,
    {
        let read = self.write_pair_read(ctx, receiver)?;
        self.write_receiver_read(ctx, contract, (receiver, read), passed)
    }

    /// The receiver `receiver` of a call bound by `contract`, written as
    /// [`Self::write_receiver_as`] writes it, which the accessor pair's `read`
    /// is, when it reads one.
    pub fn write_receiver_read<'e>(
        &mut self,
        ctx: &mut Context,
        contract: &CheckedCallContract,
        (receiver, read): (&'e ExprTree, Option<PairRead<'e>>),
        (by_value, lend_immutably): (bool, bool),
    ) -> Result<Argument<'e>, EmitError>
    where
        'a: 'e,
    {
        let passing = match contract.receiver_convention {
            Some(ArgConvention::Var) => {
                let owned = Some(OperandBinding::Owned);
                return match read {
                    Some(read) => Ok(self.read_argument(receiver, owned, read)),
                    None => self.write_argument(ctx, receiver, owned),
                };
            }
            Some(ArgConvention::Deinit) => Passing {
                address: (!by_value).then_some(Address::MUTABLE),
                consumed: true,
            },
            _ => Passing {
                address: receiver_by_address(contract, by_value).map(|mutability| Address {
                    mutability,
                    lend_immutably,
                }),
                consumed: false,
            },
        };
        let receiver = self.taken_in_place(self.untransferred(receiver), passing.consumed);
        let written = match read {
            Some(read) => Receiver {
                spelled: receiver,
                expression: self.handled(receiver),
                passing,
                held: Held::Read(read),
            },
            None => self.written_receiver(ctx, receiver, passing)?,
        };
        Ok(Argument::received(receiver, written))
    }

    /// The receiver `receiver` of a call bound by `contract`, whose consumer
    /// takes it where it is written.
    pub fn receiver(
        &mut self,
        ctx: &mut Context,
        contract: &CheckedCallContract,
        receiver: &ExprTree,
        lend_immutably: bool,
    ) -> Result<Value, EmitError> {
        let written = self.write_receiver(ctx, contract, receiver, lend_immutably)?;
        self.taken(ctx, written)
    }

    /// The receiver the place `place`, at `location` for node `node`,
    /// passes: its reference, as mutable as `wanted`, when the call takes it
    /// by address, else its read.
    pub fn receiver_of_place(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        (location, node): (&SourceSpan, &CheckedExpr),
        wanted: Option<OriginMutSlot>,
    ) -> Result<Value, EmitError> {
        let wanted = wanted.map(|mutability| Address {
            mutability,
            lend_immutably: false,
        });
        self.place_receiver(ctx, place, (location, node), wanted)
    }

    /// The receiver `receiver` of a subscript, written where it is spelled as its
    /// getter, bound by `getter`, takes it, for both its accessors
    /// ([`Self::accessor_receiver`]).
    pub fn shared_receiver<'e>(
        &mut self,
        ctx: &mut Context,
        getter: &CheckedCallContract,
        receiver: &'e ExprTree,
        lend_immutably: bool,
    ) -> Result<SharedReceiver<'e>, EmitError>
    where
        'a: 'e,
    {
        let passed = (self.passes_by_value(receiver), lend_immutably);
        let read = (self.hold_pair_read(ctx, receiver)?).map(PairRead::Held);
        let written = self.write_receiver_read(ctx, getter, (receiver, read), passed)?;
        let written = match written.reloaded() {
            Ok(receiver) => return Ok(SharedReceiver::Unloaded(receiver)),
            Err(written) => *written,
        };
        let value = self.taken(ctx, written)?;
        Ok(SharedReceiver::Loaded {
            receiver,
            value,
            place: self.value_places.get(&value).cloned(),
        })
    }

    /// The subscript's `receiver` as the accessor bound by `contract` takes it,
    /// lent immutably or not, called after `earlier`; and, for an accessor pair's
    /// value the accessor may write, the place it is loaded into, which the caller
    /// stores back once the accessor has returned ([`Self::store_receiver`]).
    pub fn accessor_receiver(
        &mut self,
        ctx: &mut Context,
        receiver: &SharedReceiver<'_>,
        (contract, lend_immutably): (&CheckedCallContract, bool),
        earlier: Option<&CheckedCallContract>,
    ) -> Result<(Value, Option<Place>), EmitError> {
        let receiver = match receiver {
            SharedReceiver::Unloaded(receiver) => receiver,
            SharedReceiver::Loaded {
                receiver,
                value,
                place,
            } => {
                let value = match earlier {
                    Some(getter) => {
                        let loaded = (*value, place.as_ref());
                        self.setter_receiver(ctx, (getter, contract), receiver, loaded)?
                    }
                    None => *value,
                };
                return Ok((value, None));
            }
        };
        let by_value = self.passes_by_value(receiver.spelled);
        let passing = Passing {
            address: receiver_by_address(contract, by_value).map(|mutability| Address {
                mutability,
                lend_immutably,
            }),
            consumed: false,
        };
        let Some(node) = self.tables.expression(receiver.expression.node) else {
            return self.refuse("expr.unchecked");
        };
        let (place, loaded) = match &receiver.held {
            Held::At(place) => (place.clone(), false),
            Held::Dynamic(lvalue) => (self.load_dlvalue(ctx, lvalue)?, true),
            Held::Read(PairRead::Held(read)) => {
                let read = PairRead::Held(read.clone());
                let loaded = self.load_read_receiver(ctx, (receiver.spelled, passing), read)?;
                let mut write_backs = Vec::new();
                let value = self.load_receiver(ctx, loaded, &mut write_backs)?;
                self.refuse_write_backs(&write_backs)?;
                return Ok((value, None));
            }
            Held::Read(PairRead::Once { .. }) | Held::Unbuilt(_) | Held::Value(_) => {
                return self.refuse("receiver.unconverted");
            }
        };
        let written = loaded && passing.writes();
        let value = self.place_receiver(ctx, &place, (&node.location(), node), passing.address)?;
        Ok((value, written.then_some(place)))
    }

    /// Store back what an accessor left in `place`, the value of the subscript's
    /// `receiver` it was loaded into ([`Self::accessor_receiver`]).
    pub fn store_receiver(
        &mut self,
        ctx: &mut Context,
        receiver: &SharedReceiver<'_>,
        place: &Place,
    ) -> Result<(), EmitError> {
        match receiver {
            SharedReceiver::Unloaded(Receiver {
                held: Held::Dynamic(lvalue),
                ..
            }) => self.store_dlvalue(ctx, lvalue, StoredElement::Loaded(place)),
            _ => self.refuse("receiver.write_back"),
        }
    }

    /// The receiver `place` passes, the place of node `node` at `location`:
    /// the `lit.ref.load` of the place, typed as the place's value; or, when
    /// the method takes it by address as mutable as `wanted`, the
    /// `mojito.ref_make` of the place in the load's stead, or, for a place
    /// holding a reference, of the place that reference is
    /// ([`mojito_dialect::place::stored_handle`]).
    pub fn place_receiver(
        &mut self,
        ctx: &mut Context,
        place: &Place,
        (location, node): (&SourceSpan, &CheckedExpr),
        wanted: Option<Address>,
    ) -> Result<Value, EmitError> {
        let binds_root = self.ref_bindings.contains(&place.root);
        let Some(Address {
            mutability: wanted,
            lend_immutably,
        }) = wanted
        else {
            let held = self.place_value_ty(ctx, place);
            let typed = held.filter(|ty| pointer_struct(ctx, *ty).is_none());
            let Some(ty) = typed.or_else(|| node.ty.map(TypeHandle::from)).or(held) else {
                return self.refuse("expr.untyped");
            };
            let value = self.load_place(ctx, place, ty, (location, place.root))?;
            self.value_tys.insert(value, ty);
            return Ok(value);
        };
        if self.holds_reference(ctx, place) {
            let Some(StoredHandle {
                place: handle_place,
                handle,
            }) = stored_handle(ctx, place, binds_root, wanted)
            else {
                return self.refuse("arg.untyped_place");
            };
            let handle = lent(ctx, handle, lend_immutably);
            return self.place_reference(ctx, &handle_place, handle, (location, place.root));
        }
        let handle_ty = lent(
            ctx,
            self.place_handle_ty(ctx, place, wanted)?,
            lend_immutably,
        );
        self.place_reference(ctx, place, handle_ty, (location, place.root))
    }

    /// `receiver` converted ahead of its load: a compile-time value's constant,
    /// or the copy of a place the check copies, each then in the storage it
    /// needs.
    pub fn convert_receiver<'e>(
        &mut self,
        ctx: &mut Context,
        receiver: Receiver<'e>,
    ) -> Result<Receiver<'e>, EmitError> {
        let Receiver {
            spelled,
            expression,
            passing,
            held: Held::Unbuilt(operand),
        } = receiver
        else {
            return Ok(receiver);
        };
        let constant = matches!(operand.value, AnyValue::Param(_));
        let value = self.load_written(ctx, spelled, operand, Uses::default())?;
        let ty = self.value_or_node_ty(value, expression.node);
        let slot = match ty {
            _ if constant => self.result_storage(ctx, expression, value)?,
            Some(ty) if passing.writes() => {
                if declared_struct(ctx, ty).is_none() || !owns_droppable_storage(ctx, ty) {
                    return Ok(Receiver {
                        spelled,
                        expression,
                        passing,
                        held: Held::Value(value),
                    });
                }
                let Some(reg) = self.value_regs.get(&value).copied() else {
                    return self.refuse("expr.unnumbered");
                };
                Some(self.call_result_slot(ctx, value, (reg, ty))?)
            }
            _ => None,
        };
        let held = self.stored_receiver(ctx, expression, (value, slot), &passing)?;
        Ok(Receiver {
            spelled,
            expression,
            passing,
            held,
        })
    }

    /// `receiver`, converted, as its method takes it. An accessor pair's value
    /// the method may write joins `write_backs`.
    pub fn load_receiver<'e>(
        &mut self,
        ctx: &mut Context,
        receiver: Receiver<'e>,
        write_backs: &mut WriteBacks<'e>,
    ) -> Result<Value, EmitError>
    where
        'a: 'e,
    {
        let moves = receiver.moves();
        let Receiver {
            spelled,
            expression,
            passing,
            held,
        } = receiver;
        let Some(node) = self.tables.expression(expression.node) else {
            return self.refuse("expr.unchecked");
        };
        let place = match held {
            Held::At(place) => place,
            Held::Dynamic(lvalue) => {
                let place = self.load_dlvalue(ctx, &lvalue)?;
                if passing.writes() {
                    write_backs.push((lvalue, place.clone()));
                }
                place
            }
            Held::Read(read) => {
                let loaded = self.load_read_receiver(ctx, (spelled, passing), read)?;
                return self.load_receiver(ctx, loaded, write_backs);
            }
            Held::Value(value) => return Ok(value),
            Held::Unbuilt(_) => return self.refuse("receiver.unconverted"),
        };
        if !moves {
            return self.place_receiver(ctx, &place, (&node.location(), node), passing.address);
        }
        if place.proj.is_empty() && place.through.is_none() {
            return self.slot_forward(ctx, place.root, &node.location());
        }
        self.move_place(ctx, &place, node)
    }

    /// The receiver `receiver`, taken as `passing` says, which the accessor pair's
    /// `read` is, its getter called and its value converted.
    fn load_read_receiver<'e>(
        &mut self,
        ctx: &mut Context,
        (receiver, passing): (&'e ExprTree, Passing),
        read: PairRead<'_>,
    ) -> Result<Receiver<'e>, EmitError>
    where
        'a: 'e,
    {
        let written = self.load_pair_read(ctx, read, |this, ctx| {
            this.written_receiver(ctx, receiver, passing)
        })?;
        self.convert_receiver(ctx, written)
    }

    /// `receiver`, taken as `passing` says, emitted where it is written: a
    /// temporary the check materialized stored in its owner's slot; a place ops
    /// of its own reach ([`Self::lvalue`]); a result built in a slot of its own
    /// ([`Self::own_result_slot`]); and any other by the class of its value.
    fn written_receiver<'e>(
        &mut self,
        ctx: &mut Context,
        receiver: &'e ExprTree,
        passing: Passing,
    ) -> Result<Receiver<'e>, EmitError>
    where
        'a: 'e,
    {
        let handled = self.handled(receiver);
        let refers = self.read_reference(receiver).is_some();
        let held = if let Some(temporary) = self.tables.materialized_temporary(receiver.node) {
            match self.stored_temporary(ctx, receiver, temporary)? {
                (_, Some(reference)) => Held::Value(reference),
                (slot, None) => Held::At(self.hidden_place(ctx, slot)?),
            }
        } else if self.takes_ops(receiver) || (self.reaches_reference_result(receiver) && !refers) {
            Held::At(self.lvalue(ctx, receiver)?)
        } else if !refers && let Some(slot) = self.own_result_slot(ctx, handled)? {
            Held::At(self.slot_root(slot))
        } else {
            return self.valued_receiver(ctx, (receiver, refers), passing);
        };
        Ok(Receiver {
            spelled: receiver,
            expression: handled,
            passing,
            held,
        })
    }

    /// `receiver`, taken as `passing` says, by the class of its value, what a
    /// reference it reads refers to when it `refers`: a place where it lies, a
    /// temporary in the storage it needs, a field of a value no slot holds its
    /// value, and an accessor pair formed, its getter left to the load. One a
    /// method consumes must be its own storage, or a copy.
    fn valued_receiver<'e>(
        &mut self,
        ctx: &mut Context,
        (receiver, refers): (&'e ExprTree, bool),
        passing: Passing,
    ) -> Result<Receiver<'e>, EmitError>
    where
        'a: 'e,
    {
        let copies = self.copies_value(receiver);
        let operand = if refers && !copies {
            self.uncopied_reference(ctx, receiver)?
        } else {
            self.write_value(ctx, receiver)?
        };
        let expression = operand.expression;
        let held = match operand.value {
            AnyValue::Register(SRValue(value)) => {
                let loans = self.aggregate_borrows(ctx, receiver)?;
                let slot = if loans.is_empty() {
                    self.result_storage(ctx, expression, value)?
                } else {
                    Some(self.anchored_receiver(ctx, expression, value, loans)?)
                };
                self.stored_receiver(ctx, expression, (value, slot), &passing)?
            }
            AnyValue::Param(_) => Held::Unbuilt(operand),
            _ if copies => Held::Unbuilt(operand),
            AnyValue::Reference(_) if passing.consumed => return self.refuse("receiver.reference"),
            AnyValue::BorrowedMemory(_) | AnyValue::BorrowedRegister(_) if passing.consumed => {
                return self.refuse("receiver.consumed_temporary_field");
            }
            AnyValue::Place(MLValue { place, .. })
            | AnyValue::BorrowedMemory(MBValue { place, .. })
            | AnyValue::Reference(MBPValue { place, .. })
            | AnyValue::Memory(MRValue::Place(place)) => Held::At(place),
            AnyValue::Memory(MRValue::Slot { slot, .. } | MRValue::View { slot, .. }) => {
                Held::At(self.slot_root(slot))
            }
            AnyValue::BorrowedRegister(_) => {
                let value = self.load_written(ctx, receiver, operand, Uses::default())?;
                self.stored_receiver(ctx, expression, (value, None), &passing)?
            }
            AnyValue::Dynamic(_) if passing.consumed => {
                return self.refuse("receiver.accessor_pair");
            }
            AnyValue::Dynamic(lvalue) => Held::Dynamic(lvalue),
        };
        Ok(Receiver {
            spelled: receiver,
            expression,
            passing,
            held,
        })
    }

    /// The receiver `receiver`, which a `getter` took as `raw`, read from `place`,
    /// as the `setter` takes it after the getter: the place's reference afresh
    /// when the setter takes it by address, else `raw` read again from its place
    /// when the getter may have rebound it or `raw` is a reference, else `raw`
    /// itself.
    fn setter_receiver(
        &mut self,
        ctx: &mut Context,
        (getter, setter): (&CheckedCallContract, &CheckedCallContract),
        receiver: &ExprTree,
        (raw, place): (Value, Option<&Place>),
    ) -> Result<Value, EmitError> {
        let Some(node) = self.tables.expression(receiver.node) else {
            return self.refuse("expr.unchecked");
        };
        let location = node.location();
        if let Some(place) = place.filter(|place| place.ty.is_some())
            && let Some(wanted) = receiver_by_address(setter, self.passes_by_value(receiver))
        {
            return self.receiver_of_place(ctx, place, (&location, node), Some(wanted));
        }
        let rebound = matches!(
            getter.receiver_convention,
            Some(ArgConvention::Mut | ArgConvention::Ref)
        );
        match place.filter(|_| rebound || self.is_reference(ctx, raw)) {
            Some(place) => self.reload(ctx, place, &location),
            None => Ok(raw),
        }
    }

    /// Where `value`, the value of receiver `expression`, is taken from as
    /// `passing` says: the `slot` holding it, else its register, or the
    /// reference of a hidden `$mat_r<N>` slot it is materialized in when its
    /// method reads it by address.
    fn stored_receiver<'e>(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        (value, slot): (Value, Option<VarId>),
        passing: &Passing,
    ) -> Result<Held<'e>, EmitError> {
        if let Some(slot) = slot {
            return Ok(Held::At(self.slot_root(slot)));
        }
        if passing.writes() {
            return self.refuse("receiver.materialized_mut");
        }
        let ty = (self.value_or_node_ty(value, expression.node)).filter(|ty| {
            passing.address.is_some()
                && !isa::<RefType>(ctx, *ty)
                && owned_temporary(ctx, value, Some(*ty))
        });
        Ok(Held::Value(match ty {
            Some(ty) => self.materialize_in_slot(ctx, expression, value, ty)?,
            None => value,
        }))
    }

    /// The slot holding `value`, the value of receiver `expression`, with the
    /// `loans` it carries: its call-result slot when its call returns it
    /// through memory, else a hidden `$view_recv_r<N>` one.
    fn anchored_receiver(
        &mut self,
        ctx: &mut Context,
        expression: &ExprTree,
        value: Value,
        loans: Vec<PlaceLoan>,
    ) -> Result<VarId, EmitError> {
        let (Some(reg), Some(location)) = (
            self.value_regs.get(&value).copied(),
            (self.tables.expression(expression.node)).map(CheckedExpr::location),
        ) else {
            return self.refuse("expr.unnumbered");
        };
        let Some(ty) = self.value_or_node_ty(value, expression.node) else {
            return self.refuse("expr.untyped");
        };
        let slot = if self.indirect_result(expression) {
            self.call_result_slot(ctx, value, (reg, ty))?
        } else {
            self.hidden_slot(ctx, value, (&format!("{VIEW_RECEIVER_SLOT}{reg}"), ty))?
        };
        self.establish_loans(ctx, slot, &loans, &location)?;
        self.aggregate_loans.insert(slot, loans);
        Ok(slot)
    }

    /// `receiver` under the `^` over it when its method takes the operand's
    /// own storage: one it consumes (`consumed`), unless the `^` copies a
    /// trivial value; and one the check lends in place to a method that reads
    /// it.
    fn taken_in_place<'e>(&self, receiver: &'e ExprTree, consumed: bool) -> &'e ExprTree {
        let transfer = self.handled(receiver);
        let Some(CheckedOp::Transfer { verdict, .. }) =
            self.tables.expression(transfer.node).map(|node| &node.op)
        else {
            return receiver;
        };
        let copied = *verdict == Some(TransferVerdict::TrivialCopy);
        if (consumed && !copied) || self.lent_in_place(receiver) {
            transfer
                .children
                .first()
                .map_or(receiver, |operand| self.taken_in_place(operand, consumed))
        } else {
            receiver
        }
    }

    /// Whether a `read` the check put over receiver `receiver` lends the
    /// operand of the `^` under it in place.
    fn lent_in_place(&self, receiver: &ExprTree) -> bool {
        match self.tables.expression(receiver.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit { op, .. }) => {
                matches!(op, ImplicitOp::Read { in_place: true, .. })
                    || (receiver.children.first())
                        .is_some_and(|operand| self.lent_in_place(operand))
            }
            _ => false,
        }
    }

    /// Whether the check passes receiver `receiver` by value: as the read or
    /// the consume over it says, its type proven register-passable.
    pub fn passes_by_value(&self, receiver: &ExprTree) -> bool {
        match self.tables.expression(receiver.node).map(|node| &node.op) {
            Some(CheckedOp::Implicit {
                op: ImplicitOp::Read { by_address, .. } | ImplicitOp::Consume { by_address },
                ..
            }) => !by_address,
            Some(CheckedOp::Implicit { .. }) => {
                (receiver.children.first()).is_some_and(|operand| self.passes_by_value(operand))
            }
            _ => false,
        }
    }
}

/// How a method takes its receiver.
struct Passing {
    /// The address it takes, when it takes one.
    address: Option<Address>,
    /// Whether it consumes it.
    consumed: bool,
}

impl Passing {
    /// Whether the method writes through the address it takes.
    fn writes(&self) -> bool {
        (self.address.as_ref())
            .is_some_and(|address| address.mutability != OriginMutSlot::Known(false))
    }
}

/// Where a written receiver is until its method takes it.
enum Held<'e> {
    /// The place it lies in.
    At(Place),
    /// The accessor pair it is the value of.
    Dynamic(DLValue<'e>),
    /// The read of an accessor pair, whose getter has not run.
    Read(PairRead<'e>),
    /// A compile-time value, or a place the check copies.
    Unbuilt(Operand<'e>),
    /// The value its method takes.
    Value(Value),
}

/// `handle`, a reference to a receiver, typed immutable when the call
/// lends it immutably and it is mutable.
pub fn lent(ctx: &Context, handle: TypeHandle, lend_immutably: bool) -> TypeHandle {
    match dyn_cast::<RefType>(ctx, handle) {
        Some(reference) if lend_immutably && reference.is_mutable(ctx) => reference.immutable(ctx),
        _ => handle,
    }
}
