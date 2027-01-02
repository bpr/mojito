//! What emitting an expression gives, the counterpart of upstream's
//! `IRValues.h`: a value in the class its producer leaves it in, with no load,
//! copy, or move of it built, and the one way each class is loaded into a
//! register ([`Emitter::emit_load`]), as `IREmitter`'s `emitRValue` and
//! `emitBValue` convert an `AnyValue` to the category their caller asks for.
//!
//! [`Emitter::emit_expr`] gives an [`Operand`], upstream's
//! `ASTExprAnd<AnyValue>`. A call loads each argument once it has emitted them
//! all ([`crate::arguments`]); every other consumer still asks for a loaded
//! value ([`Emitter::operand`]), whose load lies where it is written. The
//! classes upstream has beside these (`DLValue`, `UValue`) come with the
//! consumers that read them.

use pliron::context::Context;
use pliron::op::Op;
use pliron::r#type::TypeHandle;
use pliron::value::Value;

use mojito_common::slot::VarId;
use mojito_common::token::SourceSpan;
use mojito_dialect::lifecycle_rules::use_constructor_member;
use mojito_dialect::lit::var::{Access, LoadConsumeOp, RefLoadOp};
use mojito_dialect::mojito::call::optional_name;
use mojito_dialect::mojito::slot::{PayloadUseMode, VarUseAttr};
use mojito_dialect::place::{Place, UseMode};
use mojito_dialect::value::Const;

use crate::emitter::{EmitError, Emitter};
use crate::expr_tree::ExprTree;

/// How a consumer takes an operand's value: whether the check copies it
/// (an implicit copy over it), whether the consumer owns it, as a
/// discard does, so a transfer forwards the slot's storage, and whether it
/// takes its address, as a by-address `read` parameter does, so a place is
/// lent and not loaded.
#[derive(Clone, Copy, Default)]
pub struct Uses {
    pub copy: bool,
    pub owned: bool,
    pub addressed: bool,
}

/// An expression's value and the expression it was emitted from.
pub struct Operand<'e> {
    pub value: AnyValue,
    /// Where a load of it lies.
    pub location: SourceSpan,
    /// The expression computing it, under the copies over it.
    pub expression: &'e ExprTree,
    /// Whether the check copies it.
    copied: bool,
    /// Whether no copy over it copies it again: it is a temporary of its own,
    /// or is loaded with no copy.
    settled: bool,
}

impl<'e> Operand<'e> {
    pub const fn new(expression: &'e ExprTree, location: SourceSpan, value: AnyValue) -> Self {
        Self {
            value,
            location,
            expression,
            copied: false,
            settled: false,
        }
    }

    /// The value under a copy the check makes.
    pub const fn copied(mut self) -> Self {
        self.copied |= !self.settled;
        self
    }

    /// The value under a load with no copy.
    pub const fn uncopied(mut self) -> Self {
        self.copied = false;
        self.settled = true;
        self
    }

    /// Whether it is built where a consumer converts it, ahead of its load: a
    /// place the check copies, or a compile-time value.
    pub const fn converts(&self) -> bool {
        self.copied || matches!(self.value, AnyValue::Param(_))
    }

    /// Whether a load of it moves it out of a place a name reaches.
    pub const fn moves(&self) -> bool {
        matches!(
            self.value,
            AnyValue::Memory(MRValue::Slot { .. } | MRValue::Place(_))
        )
    }

    /// Whether a load of it gives an owned value: a compile-time or an owned
    /// one, or a copy, which a local's whole slot is always loaded as.
    pub const fn loads_owned(&self) -> bool {
        self.copied
            || matches!(
                self.value,
                AnyValue::Param(_)
                    | AnyValue::Register(_)
                    | AnyValue::Memory(_)
                    | AnyValue::Place(MLValue {
                        load: Load::Slot,
                        ..
                    })
            )
    }

    /// The value held as a temporary, which a copy over it takes as it is.
    pub const fn held(mut self) -> Self {
        self.settled = true;
        self
    }
}

/// An emitted expression, in the class its producer leaves it in.
pub enum AnyValue {
    Param(PValue),
    Register(SRValue),
    Memory(MRValue),
    BorrowedRegister(SBValue),
    BorrowedMemory(MBValue),
    Reference(MBPValue),
    Place(MLValue),
}

impl AnyValue {
    /// The place it is borrowed at: one a name reaches, a field of a temporary,
    /// or what a reference a call returned refers to.
    pub const fn borrowed_place(&self) -> Option<&Place> {
        match self {
            Self::Place(MLValue { place, .. })
            | Self::BorrowedMemory(MBValue { place, .. })
            | Self::Reference(MBPValue {
                referent: Referent::Held(place),
                ..
            }) => Some(place),
            _ => None,
        }
    }
}

impl From<Value> for AnyValue {
    fn from(value: Value) -> Self {
        Self::Register(SRValue(value))
    }
}

/// A compile-time value, with no op built for it.
pub struct PValue {
    pub constant: Const,
    /// The type the constant's own value has, when it has one.
    pub typed: Option<TypeHandle>,
    /// The type it is read at: a literal is materialized there.
    pub ty: Option<TypeHandle>,
}

/// An owned value in a register.
pub struct SRValue(pub Value);

/// An owned value in memory.
pub enum MRValue {
    /// All of a slot, forwarded to a consumer that owns it and moved out for
    /// any other, which runs the `__moveinit__` of the slot's type.
    Slot { slot: VarId, ty: TypeHandle },
    /// The value at a place, moved out of it.
    Place(Place),
    /// A view conversion's result, which its slot holds with its loans: read
    /// out of it as a copy, and forwarded to a consumer that owns it only when
    /// the constructor returned it through memory (`indirect`).
    View {
        slot: VarId,
        ty: TypeHandle,
        indirect: bool,
    },
}

/// A borrowed value in a register: a field of a value no slot holds.
pub struct SBValue {
    pub value: Value,
    pub ty: TypeHandle,
}

/// A borrowed value in memory: a field of a temporary, or of what a reference
/// a call returned refers to, which no name reaches.
pub struct MBValue {
    pub place: Place,
    /// The type a load of it reads.
    pub ty: TypeHandle,
    /// The type a copy of it has.
    pub copy_ty: TypeHandle,
}

/// What a reference a call returned refers to, typed `ty`.
pub struct MBPValue {
    pub referent: Referent,
    pub ty: TypeHandle,
}

/// How a call's reference is held.
pub enum Referent {
    /// In a hidden slot carrying its loans, which the place goes through.
    Held(Place),
    /// In its register alone.
    Bare(Value),
}

/// A place a name reaches.
pub struct MLValue {
    pub place: Place,
    /// The type a load of it reads.
    pub ty: TypeHandle,
    /// The type its value has to a consumer.
    pub value_ty: TypeHandle,
    /// The slot its value originates in.
    pub origin: VarId,
    pub load: Load,
}

/// How a load of an [`MLValue`] is built.
pub enum Load {
    /// A local's whole slot, which the load itself copies.
    Slot,
    /// Through the reference, typed so, that the place's slot holds.
    Referent(TypeHandle),
    /// The place a `ref` binding aliases.
    Alias,
    /// A field, or a walrus's destination, lent to a consumer that takes its
    /// address.
    Place,
    /// A variant's payload, whose storage a copy keeps alive past the
    /// constructor's call.
    Payload,
    /// A pack's element, whose subscript's interiors end once its load is
    /// numbered.
    Element,
}

impl Emitter<'_> {
    /// `operand` loaded into a register as `uses` takes it: a compile-time
    /// value's constant; a register; an owned value forwarded or moved out of
    /// its memory; and any other place's load, then its copy when the check or
    /// `uses` copies it. A consumer that takes its address is lent the place's
    /// immutable reference, and no load, as upstream lends an lvalue where a
    /// `!lit.ref` is wanted.
    pub fn emit_load(
        &mut self,
        ctx: &mut Context,
        operand: Operand<'_>,
        uses: Uses,
    ) -> Result<Value, EmitError> {
        let Operand {
            value,
            location,
            expression,
            copied,
            ..
        } = operand;
        let uses = Uses {
            copy: copied || uses.copy,
            ..uses
        };
        let loaded = match value {
            AnyValue::Param(value) => self.emit_pvalue(ctx, &location, &value),
            AnyValue::Register(SRValue(value)) => Ok(value),
            AnyValue::Memory(value) => self.take_mrvalue(ctx, value, &location, uses),
            AnyValue::BorrowedRegister(SBValue { value, ty }) => {
                self.borrowed(ctx, (value, ty), &location, uses)
            }
            AnyValue::BorrowedMemory(MBValue { place, .. }) if uses.addressed && !uses.copy => {
                self.lent_place(ctx, &place, &location)
            }
            AnyValue::BorrowedMemory(MBValue { place, ty, copy_ty }) => {
                let ty = if uses.copy { copy_ty } else { ty };
                let value = self.load_place(ctx, &place, ty, (&location, place.root))?;
                self.borrowed(ctx, (value, ty), &location, uses)
            }
            AnyValue::Reference(MBPValue { referent, ty }) => {
                let value = self.load_referent(ctx, referent, ty, &location)?;
                self.borrowed(ctx, (value, ty), &location, uses)
            }
            AnyValue::Place(value) => self.load_mlvalue(ctx, value, (expression, &location), uses),
        }?;
        if let Some(ty) = self.value_or_node_ty(loaded, expression.node) {
            self.value_tys.insert(loaded, ty);
        }
        Ok(loaded)
    }

    /// The `kgen.param_constant` of `value` at `location`, then its
    /// materialization when it is a literal read at a run-time type.
    pub fn emit_pvalue(
        &mut self,
        ctx: &mut Context,
        location: &SourceSpan,
        value: &PValue,
    ) -> Result<Value, EmitError> {
        let PValue {
            constant,
            typed,
            ty,
        } = value;
        let built = self.constant_at(ctx, location, (*typed, *ty), constant)?;
        match ty {
            Some(ty) => self.materialize_at(ctx, built, *ty, location),
            None => Ok(built),
        }
    }

    /// The load of `referent`, typed `ty`, at `location`.
    fn load_referent(
        &mut self,
        ctx: &mut Context,
        referent: Referent,
        ty: TypeHandle,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        match referent {
            Referent::Held(place) => self.load_place(ctx, &place, ty, (location, place.root)),
            Referent::Bare(handle) => {
                let read = self.fresh(location, None);
                let op = RefLoadOp::new(ctx, handle, None, ty).get_operation();
                self.define(ctx, op, &[read]);
                Ok(op.deref(ctx).get_result(0))
            }
        }
    }

    /// Borrowed value `value`, typed `ty`, copied at `location` when `uses`
    /// copies it. No name reaches it, so its copy originates in no slot.
    fn borrowed(
        &mut self,
        ctx: &mut Context,
        (value, ty): (Value, TypeHandle),
        location: &SourceSpan,
        uses: Uses,
    ) -> Result<Value, EmitError> {
        self.value_tys.insert(value, ty);
        if uses.copy {
            return self.copy_read(ctx, value, ty, (location, None));
        }
        Ok(value)
    }

    /// Owned value `value` taken out of its memory at `location`.
    fn take_mrvalue(
        &mut self,
        ctx: &mut Context,
        value: MRValue,
        location: &SourceSpan,
        uses: Uses,
    ) -> Result<Value, EmitError> {
        match value {
            MRValue::Slot { slot, ty } => {
                let mode = if uses.owned {
                    UseMode::Forward
                } else {
                    UseMode::Move
                };
                let access = self.whole_slot_access(ctx, (slot, ty), mode);
                let op = LoadConsumeOp::new(ctx, self.slot(slot)?, access, ty).get_operation();
                let taken = self.fresh(location, Some(slot));
                self.define(ctx, op, &[taken]);
                Ok(op.deref(ctx).get_result(0))
            }
            MRValue::Place(place) => {
                let moved = self.fresh(location, Some(place.root));
                self.move_place_into(ctx, &place, moved)
            }
            MRValue::View { slot, ty, .. } if uses.addressed => {
                self.lent_place(ctx, &Place::root(slot, Some(ty)), location)
            }
            MRValue::View {
                slot,
                ty,
                indirect: true,
            } if uses.owned => {
                let value = self.slot_forward(ctx, slot, location)?;
                self.value_tys.insert(value, ty);
                Ok(value)
            }
            MRValue::View { slot, ty, .. } => self.copy_slot(ctx, (slot, ty), location),
        }
    }

    /// Place `value`, which `expression` designates, loaded at `location`.
    fn load_mlvalue(
        &mut self,
        ctx: &mut Context,
        value: MLValue,
        (expression, location): (&ExprTree, &SourceSpan),
        uses: Uses,
    ) -> Result<Value, EmitError> {
        let MLValue {
            place,
            ty,
            value_ty,
            origin,
            load,
        } = value;
        let loaded = match load {
            Load::Slot => return self.copy_slot(ctx, (place.root, ty), location),
            Load::Place if uses.addressed && !uses.copy => {
                return self.lent_place(ctx, &place, location);
            }
            Load::Referent(slot_ty) => self.referent(ctx, place.root, (slot_ty, ty), location)?,
            Load::Element => {
                let loaded = self.fresh(location, Some(origin));
                self.interior_invalidations(ctx, expression)?;
                self.load_place_as(ctx, &place, ty, loaded)?
            }
            Load::Alias | Load::Place | Load::Payload => {
                self.load_place(ctx, &place, ty, (location, origin))?
            }
        };
        self.value_tys.insert(loaded, value_ty);
        if !uses.copy {
            return Ok(loaded);
        }
        let copied = self.copy_read(ctx, loaded, value_ty, (location, Some(origin)))?;
        if matches!(load, Load::Payload) {
            self.keep_alive(ctx, place.root)?;
        }
        Ok(copied)
    }

    /// All of slot `slot` read at `location` as a `ty`, the load itself
    /// running the `__copyinit__` of the slot's type.
    fn copy_slot(
        &mut self,
        ctx: &mut Context,
        (slot, ty): (VarId, TypeHandle),
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let access = self.whole_slot_access(ctx, (slot, ty), UseMode::Copy);
        let op = RefLoadOp::new(ctx, self.slot(slot)?, Some(access), ty).get_operation();
        let read = self.fresh(location, Some(slot));
        self.define(ctx, op, &[read]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty);
        Ok(value)
    }

    /// The access of a load of all of `slot` by `mode`, naming the member of
    /// the slot's type, else of `ty`, that it runs.
    fn whole_slot_access(
        &self,
        ctx: &Context,
        (slot, ty): (VarId, TypeHandle),
        mode: UseMode,
    ) -> Access {
        let stored = self.slot_tys.get(&slot).copied().unwrap_or(ty);
        let constructor =
            use_constructor_member(mode).and_then(|member| self.struct_member(ctx, stored, member));
        Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(mode),
            constructor: optional_name(constructor),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_checked::checked::CheckedNodeId;
    use mojito_common::token::DUMMY_SPAN;

    fn copies(uses: for<'e> fn(Operand<'e>) -> Operand<'e>) -> bool {
        let expression = ExprTree {
            node: CheckedNodeId(0),
            children: Vec::new(),
            place: None,
        };
        let value = AnyValue::Param(PValue {
            constant: Const::None,
            typed: None,
            ty: None,
        });
        let location = SourceSpan::new(None, DUMMY_SPAN);
        uses(Operand::new(&expression, location, value)).copied
    }

    #[test]
    fn a_copy_over_a_settled_value_makes_none() {
        assert!(!copies(|operand| operand));
        assert!(copies(|operand| operand.copied()));
        assert!(copies(|operand| operand.copied().held()));
        assert!(!copies(|operand| operand.held().copied()));
        assert!(!copies(|operand| operand.copied().uncopied().copied()));
    }
}
