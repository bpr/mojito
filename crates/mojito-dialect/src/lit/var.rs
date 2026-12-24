//! Upstream LIT's variable and reference access ops (`LITOps.td`).
//!
//! They are `lit.var.decl`, `lit.ref.load`, `lit.load.consume`,
//! `lit.ref.store`, and `lit.ref.struct.ger`, spelled `lit.var_decl`,
//! `lit.ref_load`, `lit.load_consume`, `lit.ref_store`, and
//! `lit.ref_struct_ger`, as Pliron's op names are identifiers.
//!
//! They hold a body's variable slots and places until `lower-memory`
//! lowers them, as `LowerLIT` lowers these ops to `pop.stack_allocation`,
//! `pop.load`, `pop.store`, and `kgen.struct.gep`. Each slot is a
//! `lit.var.decl`, or a parameter's entry-block argument, a mutable
//! `!lit.ref` to the slot's type ([`crate::mojito::slot::slot_type`]). A
//! place is its root slot and the steps to its storage, each a
//! `lit.ref.struct.ger` (a field, a tuple element, or a field at a
//! parameter index) or a `mojito.ref_project`
//! ([`crate::mojito::slot::RefProjectOp`]). An access op stands for:
//!
//! - MIR's `var.use`, with a [`VarUseAttr`]: a copy or a borrow is a
//!   `lit.ref.load` of the slot, a move or a forward its
//!   `lit.load.consume`;
//! - MIR's `place.load` and `place.move`, with a [`PlaceAttr`]: a
//!   `lit.ref.load` and a `lit.load.consume` of the place;
//! - MIR's `var.store`, with a [`VarStoreAttr`], and `place.store`, with
//!   a [`PlaceAttr`]: a `lit.ref.store` into the slot or the place;
//! - MIR's `ref.read` and `ref.write`, carrying neither: a `lit.ref.load`
//!   and a `lit.ref.store` through a reference that is no place's, as
//!   upstream's are.
//!
//! The language's rules about these accesses stay in the ownership
//! analyses; the verifiers check each op's shape and that its value has
//! the type of the storage it accesses ([`crate::mojito::slot::verify`]).

use pliron::builtin::attributes::StringAttr;
use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::pliron_op;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_ir::effects::{Effects, var_use_effects};

use crate::effects::core_effects;
use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::new_op;
use crate::kgen::memory::{GepIndex, gep_index, set_gep_index};
use crate::kgen::ops::GeneratorOp;
use crate::mojito::aggregate::ATTR_KEY_FIELD;
use crate::mojito::slot::verify::{
    Loaded, Stored, verify_declared_binding, verify_element_step, verify_loaded, verify_stored,
};
use crate::mojito::slot::{
    ATTR_KEY_MOJITO_PLACE, ATTR_KEY_MOJITO_VAR, ATTR_KEY_MOJITO_VAR_STORE, ATTR_KEY_MOJITO_VAR_USE,
    PayloadUseMode, PlaceAttr, VarAttr, VarStoreAttr, VarUseAttr, is_place_reference, is_slot,
    referent, verify_reference_step,
};

/// What a `lit` access op stands for: a slot's `var.use` or `var.store`,
/// or a place's access.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Access {
    Use(VarUseAttr),
    Store(VarStoreAttr),
    Place(PlaceAttr),
}

impl Access {
    /// Set `op`'s attribute standing for this access.
    pub fn set(self, ctx: &Context, op: Ptr<Operation>) {
        let attributes = &mut op.deref_mut(ctx).attributes;
        match self {
            Self::Use(attr) => attributes.set(ATTR_KEY_MOJITO_VAR_USE.clone(), attr),
            Self::Store(attr) => attributes.set(ATTR_KEY_MOJITO_VAR_STORE.clone(), attr),
            Self::Place(attr) => attributes.set(ATTR_KEY_MOJITO_PLACE.clone(), attr),
        }
    }

    /// Every access `op` carries: none for a read or write through a
    /// reference.
    pub fn carried(ctx: &Context, op: Ptr<Operation>) -> Vec<Self> {
        let operation = op.deref(ctx);
        let attributes = &operation.attributes;
        [
            attributes
                .get::<VarUseAttr>(&ATTR_KEY_MOJITO_VAR_USE)
                .cloned()
                .map(Self::Use),
            attributes
                .get::<VarStoreAttr>(&ATTR_KEY_MOJITO_VAR_STORE)
                .cloned()
                .map(Self::Store),
            attributes
                .get::<PlaceAttr>(&ATTR_KEY_MOJITO_PLACE)
                .cloned()
                .map(Self::Place),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Set `op`'s attribute standing for `access`, if any.
    fn set_on(access: Option<Self>, ctx: &Context, op: Ptr<Operation>) {
        if let Some(access) = access {
            access.set(ctx, op);
        }
    }
}

/// `lit.var.decl`: a slot, the mutable reference to its storage.
#[pliron_op(
    name = "lit.var_decl",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<0>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct VarDeclOp;

impl VarDeclOp {
    /// The slot `var`, typed `result`, a reference to its storage.
    pub fn new(ctx: &mut Context, var: VarAttr, result: TypeHandle) -> Self {
        let op: Self = new_op(ctx, vec![result], Vec::new(), 0);
        op.get_operation()
            .deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_VAR.clone(), var);
        op
    }

    /// The slot's name and binding.
    pub fn var(&self, ctx: &Context) -> Option<VarAttr> {
        self.get_operation()
            .deref(ctx)
            .attributes
            .get::<VarAttr>(&ATTR_KEY_MOJITO_VAR)
            .cloned()
    }
}

/// VA1 to VA4: the slot carries its name, is a reference, sits in the
/// entry block of a body keeping its slots, as MIR's slot table is the
/// function's, and holds a reference when it binds one.
impl Verify for VarDeclOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if self.var(ctx).is_none() {
            return verify_err!(self.loc(ctx), "`lit.var_decl` carries its `mojito.var`");
        }
        let result = self.result_type(ctx);
        if referent(ctx, result).is_none() {
            return verify_err!(
                self.loc(ctx),
                "`lit.var_decl` is a reference to its slot, not a {}",
                result.disp(ctx)
            );
        }
        let in_entry = self
            .get_operation()
            .deref(ctx)
            .get_parent_block()
            .and_then(|block| block.deref(ctx).get_parent_op(ctx))
            .is_some_and(|parent| Operation::is_op::<GeneratorOp>(parent, ctx));
        if !in_entry {
            return verify_err!(
                self.loc(ctx),
                "`lit.var_decl` sits in a `kgen.generator`'s entry block"
            );
        }
        verify_declared_binding(ctx, *self)
    }
}

/// `lit.ref.load`: the value its operand, a reference, refers to, read
/// without ending it: a slot's copy or borrow, a place's read, or a read
/// through a reference register.
#[pliron_op(
    name = "lit.ref_load",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct RefLoadOp;

impl RefLoadOp {
    /// The value `reference` refers to, typed `result`, read as `access`,
    /// or, with none, read through the reference.
    pub fn new(
        ctx: &mut Context,
        reference: Value,
        access: Option<Access>,
        result: TypeHandle,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![reference], 0);
        Access::set_on(access, ctx, op.get_operation());
        op
    }

    /// What the load may do, by the core row of the MIR form it stands
    /// for: a slot's `var.use`, a place's `place.load`, or a `ref.read`.
    pub fn effects(&self, ctx: &Context) -> Effects {
        carried_effects(ctx, self.get_operation(), "place.load", Some("ref.read"))
    }
}

/// RL1 to RL4: the op loads through a reference, as a slot's use that
/// ends nothing, as a place's read, or, carrying no access, through a
/// reference that is no place's, and its result has the type of what it
/// reads.
impl Verify for RefLoadOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_load(ctx, self.get_operation(), false)
    }
}

/// `lit.load.consume`: the value its operand, a reference, refers to,
/// moved out, which ends it: a slot's move or forward, or a place's move.
#[pliron_op(
    name = "lit.load_consume",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct LoadConsumeOp;

impl LoadConsumeOp {
    /// The value `reference` refers to, typed `result`, moved out as
    /// `access`.
    pub fn new(ctx: &mut Context, reference: Value, access: Access, result: TypeHandle) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![reference], 0);
        access.set(ctx, op.get_operation());
        op
    }

    /// What the move may do, by the core row of the MIR form it stands
    /// for: a slot's `var.use` or a place's `place.move`.
    pub fn effects(&self, ctx: &Context) -> Effects {
        carried_effects(ctx, self.get_operation(), "place.move", None)
    }
}

/// LC1 to LC4: the op moves out through a reference, as a slot's use that
/// ends it or as a place's move, a value of the type of what it moves.
impl Verify for LoadConsumeOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_load(ctx, self.get_operation(), true)
    }
}

/// `lit.ref.store`: its first operand written through its second, a
/// reference: a slot's definition, a place's write, or a write through a
/// reference register.
#[pliron_op(
    name = "lit.ref_store",
    format,
    interfaces = [NRegionsInterface<0>, NOpdsInterface<2>, NResultsInterface<0>]
)]
pub struct RefStoreOp;

impl RefStoreOp {
    /// `value` written through `reference`, as `access`, or, with none,
    /// through the reference.
    pub fn new(ctx: &mut Context, value: Value, reference: Value, access: Option<Access>) -> Self {
        let op: Self = new_op(ctx, Vec::new(), vec![value, reference], 0);
        Access::set_on(access, ctx, op.get_operation());
        op
    }

    /// What the write may do, by the core row of the MIR form it stands
    /// for: a slot's `var.store`, a place's `place.store`, or a
    /// `ref.write`.
    pub fn effects(&self, ctx: &Context) -> Effects {
        carried_effects(ctx, self.get_operation(), "place.store", Some("ref.write"))
    }
}

/// RS1 to RS4: the op writes through a reference, as a slot's definition,
/// as a place's write, or, carrying no access, through a reference that
/// is no place's and may be written, a value of the type of the storage.
impl Verify for RefStoreOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation();
        let (value, reference) = {
            let operation = op.deref(ctx);
            (operation.get_operand(0), operation.get_operand(1))
        };
        verify_reference(ctx, op, reference)?;
        let carried = Access::carried(ctx, op);
        let stored = match &carried[..] {
            [Access::Store(store)] => {
                verify_slot(ctx, op, reference)?;
                Stored::Slot(store)
            }
            [Access::Place(_)] => Stored::Place,
            [] if !is_place_reference(ctx, reference) => Stored::Referent,
            _ => {
                return verify_err!(
                    self.loc(ctx),
                    "`lit.ref_store` carries one `mojito.var_store` or `mojito.place`"
                );
            }
        };
        verify_stored(ctx, op, value, reference, stored)
    }
}

/// `lit.ref.struct.ger`: the reference to an element of the struct its
/// operand refers to: a field by its name, a tuple element by its index,
/// or a field at a parameter index, which the elaborator closes.
#[pliron_op(
    name = "lit.ref_struct_ger",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct RefStructGerOp;

impl RefStructGerOp {
    /// The reference to `element` of what `base` refers to, typed
    /// `result`.
    pub fn new(ctx: &mut Context, base: Value, element: GerElement, result: TypeHandle) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![base], 0);
        let operation = op.get_operation();
        match element {
            GerElement::Field(name) => operation
                .deref_mut(ctx)
                .attributes
                .set(ATTR_KEY_FIELD.clone(), StringAttr::new(name)),
            GerElement::Index(index) => set_gep_index(ctx, operation, index),
        }
        op
    }

    /// The element the op selects; `None` when it names no one element.
    pub fn element(&self, ctx: &Context) -> Option<GerElement> {
        let op = self.get_operation();
        let field = op
            .deref(ctx)
            .attributes
            .get::<StringAttr>(&ATTR_KEY_FIELD)
            .map(|field| String::from(field.clone()));
        match (field, gep_index(ctx, op)) {
            (Some(field), None) => Some(GerElement::Field(field)),
            (None, Some(index)) => Some(GerElement::Index(index)),
            _ => None,
        }
    }
}

/// RG1 to RG3: the op selects one element, by a field's name or an index,
/// and projects a reference to a reference, an index's to that element of
/// its base.
impl Verify for RefStructGerOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let Some(element) = self.element(ctx) else {
            return verify_err!(
                self.loc(ctx),
                "`lit.ref_struct_ger` selects one element, by its `field` or its `index`"
            );
        };
        verify_reference_step(ctx, self.get_operation())?;
        verify_element_step(ctx, *self, &element)
    }
}

/// The element a `lit.ref.struct.ger` selects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GerElement {
    /// A field, by its name.
    Field(String),
    /// A field or tuple element by its index, a closed one or a parameter
    /// expression ([`GepIndex`]).
    Index(GepIndex),
}

/// What the access op `op` may do, by the core row of the MIR form its
/// access stands for: `var.use` in its mode, `var.store`, the place's row
/// `place`, or, carrying none, the reference's row `through`.
fn carried_effects(
    ctx: &Context,
    op: Ptr<Operation>,
    place: &str,
    through: Option<&str>,
) -> Effects {
    match (&Access::carried(ctx, op)[..], through) {
        ([Access::Use(attr)], _) => var_use_effects(attr.mode.export()),
        ([Access::Store(_)], _) => core_effects("var.store"),
        ([Access::Place(_)], _) => core_effects(place),
        ([], Some(through)) => core_effects(through),
        _ => Effects::ANY,
    }
}

/// A load's operand is a reference, and it carries a slot's use, whose
/// mode ends the slot exactly when `consumes`, of a slot, or a place, or,
/// when it does not consume, nothing, through a reference that is no
/// place's; its result has the type of what it reads.
fn verify_load(ctx: &Context, op: Ptr<Operation>, consumes: bool) -> Result<()> {
    let reference = op.deref(ctx).get_operand(0);
    verify_reference(ctx, op, reference)?;
    let loaded = match Access::carried(ctx, op)[..] {
        [Access::Use(VarUseAttr { mode, .. })] => {
            if PayloadUseMode::export(mode).moves() != consumes {
                return verify_err!(
                    op.deref(ctx).loc(),
                    "`{}` stands for no `{mode:?}` use",
                    op_name(ctx, op)
                );
            }
            verify_slot(ctx, op, reference)?;
            Loaded::Slot
        }
        [Access::Place(_)] => Loaded::Place,
        [] if !consumes && !is_place_reference(ctx, reference) => Loaded::Referent,
        _ => {
            return verify_err!(
                op.deref(ctx).loc(),
                "`{}` carries one `mojito.var_use` or `mojito.place`",
                op_name(ctx, op)
            );
        }
    };
    verify_loaded(ctx, op, reference, loaded)
}

/// `reference`, an operand of `op`, is a `!lit.ref`.
fn verify_reference(ctx: &Context, op: Ptr<Operation>, reference: Value) -> Result<()> {
    let ty = reference.get_type(ctx);
    if referent(ctx, ty).is_none() {
        return verify_err!(
            op.deref(ctx).loc(),
            "`{}` accesses a reference, not a {}",
            op_name(ctx, op),
            ty.disp(ctx)
        );
    }
    Ok(())
}

/// `slot`, the operand of `op`'s use or definition of a slot, is a slot.
fn verify_slot(ctx: &Context, op: Ptr<Operation>, slot: Value) -> Result<()> {
    if !is_slot(ctx, slot) {
        return verify_err!(
            op.deref(ctx).loc(),
            "`{}` uses or defines a slot, and its operand is none",
            op_name(ctx, op)
        );
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;
