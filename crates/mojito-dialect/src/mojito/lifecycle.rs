//! Gaps of the lifecycle ops: MIR's copies, moves, and drops of a
//! register whose member only an instance decides.
//!
//! Upstream's destructor insertion leaves none of them as an op: a copy is
//! the value itself or a `kgen.call` of its type's `__copyinit__`, a move a
//! call of its `__moveinit__` (or the value, moved by bits), and a death a
//! call of its `__deinit__`, through the bound's witness for a type
//! parameter's value. Drop elaboration leaves MIR the same: each site
//! naming its member is the member's call, and each that runs no code in
//! any instance the value. What MIR keeps is a site of a type only an
//! instance decides (a type parameter's value), naming no member, which
//! the elaborator names and calls per instance, where upstream calls the
//! witness. The dialect carries those:
//!
//! - `mojito.value_copy` ([`ValueCopyOp`]) is MIR's `value.copy`;
//! - `mojito.value_move` ([`ValueMoveOp`]) is MIR's `value.move`;
//! - `mojito.drop_reg` ([`DropRegOp`]) is MIR's `drop.reg`.
//!
//! None of them names a member: one carrying a `callee` is refused, as
//! MIR's verifier refuses a named site in a lowered body.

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
use mojito_mir::mir::{fold as rules, owned_register};
use mojito_types::types::ref_pack_pointers;

use crate::effects::side_effects;
use crate::fold::{Canonicalize, FoldAdaptor, FoldInterface, FoldResult, defined_by};
use crate::hlcf::interfaces::op_name;
use crate::hlcf::ops::new_op;
use crate::kgen::call::ATTR_KEY_CALLEE;
use crate::mojito::aggregate::ClosureMakeOp;
use crate::pop::memory::accessible_as;
use crate::types::{ExportContext, export_type};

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
    /// A copy of `value`, typed `result`.
    pub fn new(ctx: &mut Context, value: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![value], 0)
    }

    /// What the copy may do, by MIR's `value.copy` core row: it reads.
    pub fn effects(&self, _ctx: &Context) -> Effects {
        row_effects("value.copy")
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

/// VC1 and VC2: the copy names no member, and it is of its result's type as
/// `LowerLIT` lowers both ([`accessible_as`]), or, as `mem-2-reg` reads a
/// reference pack's slot, a `!lit.ref_pack` copied at the `!kgen.struct`
/// of pointers it lowers to.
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
    /// `value` moved into a result typed `result`.
    pub fn new(ctx: &mut Context, value: Value, result: TypeHandle) -> Self {
        new_op(ctx, vec![result], vec![value], 0)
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

/// VM1 and VM2: the move names no member, and it is of its result's type as
/// `LowerLIT` lowers both ([`accessible_as`]): upstream's lowered types
/// hold no origins, and MIR's keep them (R3094).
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
    /// The death of `value`.
    pub fn new(ctx: &mut Context, value: Value) -> Self {
        new_op(ctx, Vec::new(), vec![value], 0)
    }

    /// What the drop may do: MIR's `drop.reg` has no core row, as
    /// `lower_drops` leaves a backend only an unnamed one, so it may do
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
        let dead = adaptor
            .ty(ctx, self.get_operand(ctx))
            .is_some_and(|ty| !owned_register(&ty, adaptor.declarations()));
        if dead {
            Operation::erase(self.get_operation(), ctx);
        }
        Ok(dead)
    }
}

/// DR1: the drop names no member.
impl Verify for DropRegOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        verify_unnamed(ctx, self.get_operation())
    }
}

/// A lifecycle op names no member: drop elaboration called each site
/// naming one, so a `callee` is refused.
fn verify_unnamed(ctx: &Context, op: Ptr<Operation>) -> Result<()> {
    if op.deref(ctx).attributes.0.contains_key(&ATTR_KEY_CALLEE) {
        return verify_err!(
            op.deref(ctx).loc(),
            "`{}` names a member, which drop elaboration calls",
            op_name(ctx, op)
        );
    }
    Ok(())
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

#[cfg(test)]
mod tests;
