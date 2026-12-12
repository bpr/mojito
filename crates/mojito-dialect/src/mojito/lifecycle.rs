//! Gaps of the lifecycle ops: MIR's copies, moves, and drops of a
//! register.
//!
//! Upstream's destructor insertion leaves none of them as an op: a copy is
//! the value itself or a `kgen.call` of its type's `__copyinit__`, a move a
//! call of its `__moveinit__` (or the value, moved by bits), and a death a
//! call of its `__deinit__`. MIR keeps each as an instruction naming the
//! member it runs, which the elaborator calls per instance, so the dialect
//! does too:
//!
//! - `mojito.value_copy` ([`ValueCopyOp`]) is MIR's `value.copy`;
//! - `mojito.value_move` ([`ValueMoveOp`]) is MIR's `value.move`;
//! - `mojito.drop_reg` ([`DropRegOp`]) is MIR's `drop.reg`.
//!
//! The member an op runs is its `callee`, a `kgen.func_symbol` as a
//! `kgen.call`'s is, absent when the value's type has none. The module
//! verifier ([`crate::kgen::call::verify_symbol_uses`]) checks that the
//! module defines or links it; whether it is the member the type records
//! is MIR's verifier's (`verify_lifecycle_symbol`), as MIR's declarations
//! decide it.

use pliron::builtin::op_interfaces::{
    NOpdsInterface, NRegionsInterface, NResultsInterface, OneOpdInterface, OneResultInterface,
};
use pliron::common_traits::Verify;
use pliron::context::{Context, Ptr};
use pliron::derive::{op_interface_impl, pliron_op};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;
use pliron::verify_err;

use mojito_mir::mir::core::{EffectRule, Effects, core_op};
use mojito_types::param_expr::ParamContext;
use mojito_types::types::ref_pack_pointers;

use crate::effects::side_effects;
use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::new_op;
use crate::kgen::call::{ATTR_KEY_CALLEE, FuncSymbolAttr};
use crate::mojito::subscript::PointerDestroyOp;
use crate::pop::memory::accessible_as;
use crate::types::export_type;

/// `mojito.value_copy`: an owned copy of its operand, running the
/// `__copyinit__` its `callee` names, if any.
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
    /// A copy of `value`, typed `result`, running `constructor`.
    pub fn new(
        ctx: &mut Context,
        value: Value,
        constructor: Option<FuncSymbolAttr>,
        result: TypeHandle,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![value], 0);
        set_member(ctx, op.get_operation(), constructor);
        op
    }

    /// The `__copyinit__` the copy runs.
    pub fn constructor(&self, ctx: &Context) -> Option<FuncSymbolAttr> {
        member(ctx, self.get_operation())
    }

    /// What the copy may do, by MIR's `value.copy` core row: it reads, and
    /// calls besides when it names its constructor.
    pub fn effects(&self, ctx: &Context) -> Effects {
        member_effects("value.copy", self.constructor(ctx).is_some())
    }
}

#[op_interface_impl]
impl SideEffects for ValueCopyOp {
    fn has_self_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// VC1 and VC2: the named member is a `kgen.func_symbol` binding no
/// compile-time arguments, and the copy is of its result's type as
/// `LowerLIT` lowers both ([`accessible_as`]), or, as `mem-2-reg` reads a
/// reference pack's slot, a `!lit.ref_pack` copied at the `!kgen.struct`
/// of pointers it lowers to.
impl Verify for ValueCopyOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_member(ctx, self.get_operation())?;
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
/// `__moveinit__` its `callee` names, if any; a move by bits otherwise.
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
    /// `value` moved into a result typed `result`, running `constructor`.
    pub fn new(
        ctx: &mut Context,
        value: Value,
        constructor: Option<FuncSymbolAttr>,
        result: TypeHandle,
    ) -> Self {
        let op: Self = new_op(ctx, vec![result], vec![value], 0);
        set_member(ctx, op.get_operation(), constructor);
        op
    }

    /// The `__moveinit__` the move runs.
    pub fn constructor(&self, ctx: &Context) -> Option<FuncSymbolAttr> {
        member(ctx, self.get_operation())
    }

    /// What the move may do: MIR's `value.move` has no core row, as
    /// concrete MIR holds none, so it may do anything.
    pub fn effects(&self, ctx: &Context) -> Effects {
        member_effects("value.move", self.constructor(ctx).is_some())
    }
}

#[op_interface_impl]
impl SideEffects for ValueMoveOp {
    fn has_self_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// VM1 and VM2: the named member is a `kgen.func_symbol` binding no
/// compile-time arguments, and the move is of its result's type as
/// `LowerLIT` lowers both ([`accessible_as`]): upstream's lowered types
/// hold no origins, and MIR's keep them (R3094).
impl Verify for ValueMoveOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_member(ctx, self.get_operation())?;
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
/// running the `__deinit__` its `callee` names, if any; its fields are
/// dropped by their types otherwise.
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
    /// The death of `value`, running `destructor`.
    pub fn new(ctx: &mut Context, value: Value, destructor: Option<FuncSymbolAttr>) -> Self {
        let op: Self = new_op(ctx, Vec::new(), vec![value], 0);
        set_member(ctx, op.get_operation(), destructor);
        op
    }

    /// The `__deinit__` the drop runs.
    pub fn destructor(&self, ctx: &Context) -> Option<FuncSymbolAttr> {
        member(ctx, self.get_operation())
    }

    /// What the drop may do: MIR's `drop.reg` has no core row, as
    /// `lower_drops` leaves a backend only an unnamed one, so it may do
    /// anything.
    pub fn effects(&self, ctx: &Context) -> Effects {
        member_effects("drop.reg", self.destructor(ctx).is_some())
    }
}

#[op_interface_impl]
impl SideEffects for DropRegOp {
    fn has_self_side_effects(&self, ctx: &Context) -> bool {
        side_effects(self.effects(ctx))
    }
}

/// DR1: the named member is a `kgen.func_symbol` binding no compile-time
/// arguments.
impl Verify for DropRegOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_member(ctx, self.get_operation())
    }
}

/// The member `op` runs when it is a lifecycle op, or a
/// `mojito.pointer_destroy`, naming one.
pub fn lifecycle_member(ctx: &Context, op: Ptr<Operation>) -> Option<FuncSymbolAttr> {
    let lifecycle = Operation::is_op::<ValueCopyOp>(op, ctx)
        || Operation::is_op::<ValueMoveOp>(op, ctx)
        || Operation::is_op::<DropRegOp>(op, ctx)
        || Operation::is_op::<PointerDestroyOp>(op, ctx);
    lifecycle.then(|| member(ctx, op)).flatten()
}

/// The member a lifecycle op, or a `mojito.pointer_destroy`, runs.
pub(crate) fn member(ctx: &Context, op: Ptr<Operation>) -> Option<FuncSymbolAttr> {
    op.deref(ctx)
        .attributes
        .get::<FuncSymbolAttr>(&ATTR_KEY_CALLEE)
        .cloned()
}

/// Name `member` as the member `op` runs, if any.
pub(crate) fn set_member(ctx: &Context, op: Ptr<Operation>, member: Option<FuncSymbolAttr>) {
    if let Some(member) = member {
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_CALLEE.clone(), member);
    }
}

/// A lifecycle op's or a `mojito.pointer_destroy`'s `callee`, when
/// present, is a `kgen.func_symbol` binding no compile-time arguments: MIR
/// names the member alone.
pub(crate) fn verify_member(ctx: &Context, op: Ptr<Operation>) -> Result<()> {
    let present = op.deref(ctx).attributes.0.contains_key(&ATTR_KEY_CALLEE);
    let Some(member) = member(ctx, op) else {
        if present {
            return verify_err!(
                op.deref(ctx).loc(),
                "`{}`'s `callee` is no `kgen.func_symbol`",
                op_name(ctx, op)
            );
        }
        return Ok(());
    };
    if !member.arguments.is_empty() {
        return verify_err!(
            op.deref(ctx).loc(),
            "`{}`'s member `{}` binds compile-time arguments",
            op_name(ctx, op),
            member.symbol
        );
    }
    Ok(())
}

/// What an op standing for the MIR form `mnemonic` may do, naming a member
/// when `named`: its core row's effects, a call besides when it names a
/// member, or anything for a form with no row.
fn member_effects(mnemonic: &str, named: bool) -> Effects {
    match core_op(mnemonic).map(|row| row.effects) {
        Some(EffectRule::Constructor(effects)) if named => effects.with(Effects::CALLS),
        Some(EffectRule::Constructor(effects)) => effects,
        _ => Effects::ANY,
    }
}

/// Whether `found` is a `!lit.ref_pack` and `result` the `!kgen.struct` of
/// pointers it lowers to (`get_as_kgen_pack`).
fn pack_pointers(ctx: &Context, found: TypeHandle, result: TypeHandle) -> bool {
    let params = ParamContext::detached();
    match (
        export_type(ctx, &params, found),
        export_type(ctx, &params, result),
    ) {
        (Ok(found), Ok(result)) => ref_pack_pointers(&found).as_ref() == Some(&result),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
