//! Gaps of the lifecycle ops: MIR's copies, moves, and deaths, and its
//! consuming loads through a pointer.
//!
//! Upstream's destructor insertion leaves none of them as an op: a copy is
//! the value itself or a `kgen.call` of its type's `__copyinit__`, a move a
//! call of its `__moveinit__` (or the value, moved by bits), and a death a
//! call of its `__deinit__`, through the bound's witness for a type
//! parameter's value. Drop elaboration leaves MIR the same once `lower-lit`
//! has run: each site naming its member is the member's call, and each that
//! runs no code in any instance the value. Before then, and in a site of a
//! type only an instance decides (a type parameter's value), which the
//! elaborator names and calls per instance where upstream calls the
//! witness, MIR keeps the site. The dialect carries those:
//!
//! - `mojito.value_copy` ([`ValueCopyOp`]) is MIR's `value.copy`;
//! - `mojito.value_move` ([`ValueMoveOp`]) is MIR's `value.move`;
//! - `mojito.drop_reg` ([`DropRegOp`]) is MIR's `drop.reg`;
//! - `mojito.destroy` ([`DestroyOp`]) is MIR's `drop.var` of a slot, or,
//!   carrying the place's `mojito.place`, its `drop.place`, where upstream's
//!   destructor insertion calls the destructor on the slot's or the
//!   place's `lit.load.consume`;
//! - `mojito.pointer_take` ([`PointerTakeOp`]) is MIR's `pointer.take`,
//!   upstream's `lit.load.consume` of `__get_address_as_owned_value`, and
//!   `mojito.pointer_destroy` ([`PointerDestroyOp`]) its `pointer.destroy`,
//!   that load whose value destructor insertion destroys. `lower-lit`
//!   lowers both, so a lowered body holds neither.
//!
//! A site names its member as MIR's does: a copy or a move its
//! constructor as `mojito_constructor`, and a death its destructor as
//! `mojito_destructor`, each typed by its declaration as a call's callee
//! is. Drop elaboration and `lower-lit` call each named copy, move, and
//! `drop.reg`, so one in a lowered body ([`in_lowered_body`]) is refused, as
//! MIR's verifier refuses a named site there.

use pliron::builtin::attributes::TypeAttr;
use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_ir::call_contract::owned_register;
use mojito_ir::effects::{EffectRule, Effects, core_op};
use mojito_ir::fold as rules;
use mojito_types::types::ref_pack_pointers;

use crate::effects::side_effects;
use crate::fold::{Canonicalize, FoldAdaptor, FoldInterface, FoldResult, defined_by};
use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::new_op;
use crate::kgen::call::FuncSymbolAttr;
use crate::kgen::ops::{FuncOp, GeneratorOp};
use crate::lit::ownership::verify_marked_place;
use crate::mojito::aggregate::ClosureMakeOp;
use crate::mojito::slot::{ATTR_KEY_MOJITO_SLOTS, PlaceAttr, carried_place, is_slot, set_place};
use crate::mojito::variant::{constructor, constructor_effects, set_constructor};
use crate::mojito::{ATTR_KEY_MOJITO_BODY, BodyAttr};
use crate::pop::memory::{StackAllocationOp, accessible_as};
use crate::rewriter::nested_ops;
use crate::types::{ExportContext, export_type};

pliron::dict_key!(
    /// The key of the destructor a `mojito.drop_reg`, `mojito.destroy`, or
    /// `mojito.pointer_destroy` names ([`FuncSymbolAttr`]).
    ATTR_KEY_MOJITO_DESTRUCTOR,
    "mojito_destructor"
);
pliron::dict_key!(
    /// The key of the element type a `mojito.pointer_take` or
    /// `mojito.pointer_destroy` loads ([`TypeAttr`]).
    ATTR_KEY_MOJITO_ELEMENT,
    "mojito_element"
);

/// `mojito.value_copy`: an owned copy of its operand, running the
/// `__copyinit__` its instance's type decides.
#[pliron_op(
    name = "mojito.value_copy",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct ValueCopyOp;

impl ValueCopyOp {
    /// A copy of `value`, typed `result`, naming no member.
    pub fn new(ctx: &mut Context, value: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![value], 0)
    }

    /// A copy of `value`, typed `result`, running `member`, its
    /// `__copyinit__`, when it names one.
    pub fn named(
        ctx: &mut Context,
        value: Value,
        result: TypeHandle,
        member: Option<FuncSymbolAttr>,
    ) -> Self {
        let op = Self::new(ctx, value, result);
        set_constructor(ctx, op.get_operation(), member);
        op
    }

    /// What the copy may do, by MIR's `value.copy` core row: it reads, and
    /// calls the constructor it names.
    pub fn effects(&self, ctx: &Context) -> Effects {
        constructor_effects(ctx, self.get_operation(), "value.copy")
    }
}

#[op_interface_impl]
impl SideEffects for ValueCopyOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// A copy of a value an SSA value holds upstream is that value, and so is
/// one of a closure, a struct of pointers.
#[op_interface_impl]
impl FoldInterface for ValueCopyOp {
    fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
        if constructor(ctx, self.get_operation()).is_some() {
            return None;
        }
        let operand = self.get_operand(ctx);
        let (value, dest) = (
            adaptor.held(ctx, operand)?,
            adaptor.ty(ctx, self.get_result(ctx))?,
        );
        if let Some(k) = rules::copy(&value.operand(), &dest, adaptor.declarations()) {
            return Some(FoldResult::Constant(k));
        }
        let closure = || defined_by::<ClosureMakeOp>(ctx, operand).is_some() && value.ty == dest;
        (rules::copy_forwards(&value.ty, &dest, adaptor.declarations()) || closure())
            .then(|| adaptor.forward(ctx, operand))
            .flatten()
    }
}

/// VC1 and VC2: the copy names no member in a lowered body, and it is of
/// its result's type as `LowerLIT` lowers both ([`accessible_as`]), or, as
/// `mem-2-reg` reads a reference pack's slot, a `!lit.ref_pack` copied at
/// the `!kgen.struct` of pointers it lowers to.
impl Verify for ValueCopyOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_unnamed(ctx, self.get_operation())?;
        let found = self.get_operand(ctx).get_type(ctx);
        let result = self.result_type(ctx);
        if !accessible_as(ctx, found, result) && !pack_pointers(ctx, found, result) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.value_copy` copies a {} into a {}",
                found.disp(ctx),
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `mojito.value_move`: its operand, moved into its result, running the
/// `__moveinit__` its instance's type decides, or by bits.
#[pliron_op(
    name = "mojito.value_move",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct ValueMoveOp;

impl ValueMoveOp {
    /// `value` moved into a result typed `result`, naming no member.
    pub fn new(ctx: &mut Context, value: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![value], 0)
    }

    /// `value` moved into a result typed `result`, running `member`, its
    /// `__moveinit__`, when it names one.
    pub fn named(
        ctx: &mut Context,
        value: Value,
        result: TypeHandle,
        member: Option<FuncSymbolAttr>,
    ) -> Self {
        let op = Self::new(ctx, value, result);
        set_constructor(ctx, op.get_operation(), member);
        op
    }

    /// What the move may do: MIR's `value.move` has no core row, as
    /// concrete MIR holds none, so it may do anything.
    pub fn effects(&self, _ctx: &Context) -> Effects {
        row_effects("value.move")
    }
}

#[op_interface_impl]
impl SideEffects for ValueMoveOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// A move of a value an SSA value holds upstream is that value.
#[op_interface_impl]
impl FoldInterface for ValueMoveOp {
    fn fold(&self, ctx: &Context, adaptor: &FoldAdaptor<'_>) -> Option<FoldResult> {
        if constructor(ctx, self.get_operation()).is_some() {
            return None;
        }
        let operand = self.get_operand(ctx);
        let (value, dest) = (
            adaptor.ty(ctx, operand)?,
            adaptor.ty(ctx, self.get_result(ctx))?,
        );
        rules::copy_forwards(&value, &dest, adaptor.declarations())
            .then(|| adaptor.forward(ctx, operand))
            .flatten()
    }
}

/// VM1 and VM2: the move names no member in a lowered body, and it is of
/// its result's type as `LowerLIT` lowers both ([`accessible_as`]):
/// upstream's lowered types hold no origins, and MIR's keep them (R3094).
impl Verify for ValueMoveOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_unnamed(ctx, self.get_operation())?;
        let found = self.get_operand(ctx).get_type(ctx);
        let result = self.result_type(ctx);
        if !accessible_as(ctx, found, result) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.value_move` moves a {} into a {}",
                found.disp(ctx),
                result.disp(ctx)
            );
        }
        Ok(())
    }
}

/// `mojito.drop_reg`: the death of the owned value its operand holds,
/// running the `__deinit__` its instance's type decides, or dropping its
/// fields by their types.
#[pliron_op(
    name = "mojito.drop_reg",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<0>
    ]
)]
pub struct DropRegOp;

impl DropRegOp {
    /// The death of `value`, naming no member.
    pub fn new(ctx: &mut Context, value: Value) -> Self {
        new_op(ctx, Vec::new(), vec![value], 0)
    }

    /// The death of `value`, running `member`, its `__deinit__`, when it
    /// names one.
    pub fn named(ctx: &mut Context, value: Value, member: Option<FuncSymbolAttr>) -> Self {
        let op = Self::new(ctx, value);
        set_destructor(ctx, op.get_operation(), member);
        op
    }

    /// What the drop may do: MIR's `drop.reg` has no core row, as drop
    /// elaboration leaves a backend only an unnamed one, so it may do
    /// anything.
    pub fn effects(&self, _ctx: &Context) -> Effects {
        row_effects("drop.reg")
    }
}

#[op_interface_impl]
impl SideEffects for DropRegOp {
    fn has_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// The death of a value whose end runs no code goes, as upstream tracks no
/// register-passable trivial value.
impl Canonicalize for DropRegOp {
    fn canonicalize(&self, ctx: &mut Context, adaptor: &FoldAdaptor<'_>) -> Result<bool> {
        let dead = destructor(ctx, self.get_operation()).is_none()
            && adaptor
                .ty(ctx, self.get_operand(ctx))
                .is_some_and(|ty| !owned_register(&ty, adaptor.declarations()));
        if dead {
            Operation::erase(self.get_operation(), ctx);
        }
        Ok(dead)
    }
}

/// DR1: the drop names no member in a lowered body.
impl Verify for DropRegOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_unnamed(ctx, self.get_operation())
    }
}

/// `mojito.destroy`: the death of the value its operand, a slot or a
/// place's reference, holds, which leaves the storage empty: MIR's
/// `drop.var` of a slot, or, carrying the place's `mojito.place`, its
/// `drop.place`. It runs the `__deinit__` it names, or the one its
/// instance's type decides, or drops the value's fields by their types.
#[pliron_op(
    name = "mojito.destroy",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<1>,
        OneOpdInterface,
        NResultsInterface<0>
    ]
)]
pub struct DestroyOp;

impl DestroyOp {
    /// The death of the value `reference` refers to: a place's, keeping
    /// `place`, or with none, the slot's `reference` is; running `member`
    /// when it names one.
    pub fn new(
        ctx: &mut Context,
        reference: Value,
        place: Option<PlaceAttr>,
        member: Option<FuncSymbolAttr>,
    ) -> Self {
        let op: Self = new_op(ctx, Vec::new(), vec![reference], 0);
        if let Some(place) = place {
            set_place(ctx, op.get_operation(), place);
        }
        set_destructor(ctx, op.get_operation(), member);
        op
    }

    /// What the place it destroys keeps beyond its steps; `None` for a
    /// slot's death.
    pub fn place(&self, ctx: &Context) -> Option<PlaceAttr> {
        carried_place(ctx, self.get_operation())
    }
}

/// DS1 and DS2: the death is of a place's reference, and, carrying no
/// `mojito.place`, of a slot.
impl Verify for DestroyOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let operand = self.get_operand(ctx);
        verify_marked_place(ctx, self.get_operation(), operand)?;
        if self.place(ctx).is_none() && !is_slot(ctx, operand) {
            return verify_err!(
                self.loc(ctx),
                "`mojito.destroy` carrying no `mojito.place` ends a slot"
            );
        }
        Ok(())
    }
}

/// `mojito.pointer_take`: the element its first operand, a pointer,
/// addresses at its second, an `Int` index, moved out, which leaves the
/// storage uninitialized.
#[pliron_op(
    name = "mojito.pointer_take",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<2>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct PointerTakeOp;

impl PointerTakeOp {
    /// The `element` `pointer` addresses at `index`, moved out into a
    /// result typed `result`.
    pub fn new(
        ctx: &mut Context,
        pointer: Value,
        index: Value,
        element: TypeHandle,
        result: TypeHandle,
    ) -> Self {
        pointer_load(ctx, pointer, index, element, result)
    }

    /// The element type the take moves out.
    pub fn element(&self, ctx: &Context) -> Option<TypeHandle> {
        element(ctx, self.get_operation())
    }
}

/// PT1 and PT2: the take carries its element, and sits in no lowered body.
/// It is typed like the load of it ([`verify::verify_consumed`]).
impl Verify for PointerTakeOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_pointer_load(ctx, self.get_operation())
    }
}

/// `mojito.pointer_destroy`: the death of the element its first operand,
/// a pointer, addresses at its second, an `Int` index, which leaves the
/// storage uninitialized; its result is `None`.
#[pliron_op(
    name = "mojito.pointer_destroy",
    format,
    interfaces = [
        NRegionsInterface<0>,
        NOpdsInterface<2>,
        NResultsInterface<1>,
        OneResultInterface
    ]
)]
pub struct PointerDestroyOp;

impl PointerDestroyOp {
    /// The death of the `element` `pointer` addresses at `index`, running
    /// `member` when it names one, its result typed `result`.
    pub fn new(
        ctx: &mut Context,
        pointer: Value,
        index: Value,
        element: TypeHandle,
        result: TypeHandle,
        member: Option<FuncSymbolAttr>,
    ) -> Self {
        let op: Self = pointer_load(ctx, pointer, index, element, result);
        set_destructor(ctx, op.get_operation(), member);
        op
    }

    /// The element type the destroy ends.
    pub fn element(&self, ctx: &Context) -> Option<TypeHandle> {
        element(ctx, self.get_operation())
    }
}

/// PD1 and PD2: the destroy carries its element, and sits in no lowered
/// body. It is typed like the death of it ([`verify::verify_consumed`]).
impl Verify for PointerDestroyOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_pointer_load(ctx, self.get_operation())
    }
}

/// Give `op` the `mojito_destructor` `member`, or none.
pub fn set_destructor(ctx: &Context, op: Ptr<Operation>, member: Option<FuncSymbolAttr>) {
    if let Some(member) = member {
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_DESTRUCTOR.clone(), member);
    }
}

/// Take `op`'s `mojito_destructor` away, if it has one.
pub fn clear_destructor(ctx: &Context, op: Ptr<Operation>) {
    op.deref_mut(ctx)
        .attributes
        .0
        .remove(&ATTR_KEY_MOJITO_DESTRUCTOR);
}

/// `op`'s `mojito_destructor`; `None` without one.
pub fn destructor(ctx: &Context, op: Ptr<Operation>) -> Option<FuncSymbolAttr> {
    op.deref(ctx)
        .attributes
        .get::<FuncSymbolAttr>(&ATTR_KEY_MOJITO_DESTRUCTOR)
        .cloned()
}

/// Whether `op` sits in a lowered body and no slot-form one.
///
/// It reads the body as MIR's `MirFunction::is_lowered_only` does: a
/// `kgen.func`, or a
/// `kgen.generator` keeping no slots that binds an entry argument, raises
/// through an address, or holds a `pop.stack_allocation`. A generator with
/// none of these is both forms at once, and so is an op in no function.
pub fn in_lowered_body(ctx: &Context, op: Ptr<Operation>) -> bool {
    let mut at = op.deref(ctx).get_parent_op(ctx);
    while let Some(parent) = at {
        if Operation::is_op::<FuncOp>(parent, ctx) {
            return true;
        }
        if Operation::is_op::<GeneratorOp>(parent, ctx) {
            return lowered_generator(ctx, parent);
        }
        at = parent.deref(ctx).get_parent_op(ctx);
    }
    false
}

/// A lifecycle op names no member in a lowered body: drop elaboration
/// and `lower-lit` called each site naming one.
fn verify_unnamed(ctx: &Context, op: Ptr<Operation>) -> Result<()> {
    let named = constructor(ctx, op).or_else(|| destructor(ctx, op));
    if let Some(member) = named
        && in_lowered_body(ctx, op)
    {
        return verify_err!(
            op.deref(ctx).loc(),
            "`{}` in a lowered body names `{}`, which drop elaboration calls",
            op_name(ctx, op),
            member.symbol
        );
    }
    Ok(())
}

/// The pointer load `op` carries its element, which its types agree with,
/// and sits in no lowered body, which `lower-lit` leaves none of.
fn verify_pointer_load(ctx: &Context, op: Ptr<Operation>) -> Result<()> {
    let name = op_name(ctx, op);
    let Some(element) = element(ctx, op) else {
        return verify_err!(op.deref(ctx).loc(), "`{name}` carries its `mojito_element`");
    };
    if in_lowered_body(ctx, op) {
        return verify_err!(
            op.deref(ctx).loc(),
            "`{name}` in a lowered body, which `lower-lit` lowers"
        );
    }
    verify::verify_consumed(ctx, op, element)
}

/// The `mojito_element` `op` carries; `None` without one.
fn element(ctx: &Context, op: Ptr<Operation>) -> Option<TypeHandle> {
    op.deref(ctx)
        .attributes
        .get::<TypeAttr>(&ATTR_KEY_MOJITO_ELEMENT)
        .map(|element| Typed::get_type(element, ctx))
}

/// A pointer load of `pointer` at `index`, of `element`, typed `result`.
fn pointer_load<T: Op>(
    ctx: &mut Context,
    pointer: Value,
    index: Value,
    element: TypeHandle,
    result: TypeHandle,
) -> T {
    let op: T = new_op(ctx, vec![result], vec![pointer, index], 0);
    op.get_operation()
        .deref_mut(ctx)
        .attributes
        .set(ATTR_KEY_MOJITO_ELEMENT.clone(), TypeAttr::new(element));
    op
}

/// Whether the generator `function` is lowered: it keeps no slots, and
/// binds an entry argument, raises through an address, or holds a
/// `pop.stack_allocation`.
pub(crate) fn lowered_generator(ctx: &Context, function: Ptr<Operation>) -> bool {
    let operation = function.deref(ctx);
    if operation.attributes.0.contains_key(&ATTR_KEY_MOJITO_SLOTS) {
        return false;
    }
    let addressed = operation
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .is_some_and(|body| body.error_slot.register().is_some());
    let arguments = operation
        .regions()
        .next()
        .and_then(|region| region.deref(ctx).iter(ctx).next())
        .is_some_and(|entry| entry.deref(ctx).get_num_arguments() > 0);
    drop(operation);
    arguments
        || addressed
        || nested_ops(ctx, function)
            .into_iter()
            .any(|op| Operation::is_op::<StackAllocationOp>(op, ctx))
}

/// What an op standing for the MIR form `mnemonic` may do: its core row's
/// effects, or anything for a form with no row.
fn row_effects(mnemonic: &str) -> Effects {
    match core_op(mnemonic).map(|row| row.effects) {
        Some(EffectRule::Constructor(effects)) => effects,
        _ => Effects::ANY,
    }
}

/// Whether `found` is a `!lit.ref_pack` and `result` the `!kgen.struct` of
/// pointers it lowers to (`get_as_kgen_pack`).
fn pack_pointers(ctx: &Context, found: TypeHandle, result: TypeHandle) -> bool {
    let params = ExportContext::default();
    match (
        export_type(ctx, &params, found),
        export_type(ctx, &params, result),
    ) {
        (Ok(found), Ok(result)) => ref_pack_pointers(&found).as_ref() == Some(&result),
        _ => false,
    }
}

pub(crate) mod verify;

#[cfg(test)]
mod tests;
