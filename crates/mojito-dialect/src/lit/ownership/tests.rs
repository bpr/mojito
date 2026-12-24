//! The ownership ops: a hand-built MIR body keeping its slots, which MIR's
//! verifier accepts, round-trips with every destruction and ownership
//! marker form, and each malformed marker is refused with its diagnostic.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::value::Value;

use mojito_ir::{Proj, Reg, UseMode};
use mojito_mir::mir::{MirInstr, MirProgram};
use mojito_types::origin::{Mutability, Origin};
use mojito_types::types::{AddressSpaceSlot, Ty};

use super::{MarkDestroyedOp, MarkInitializedOp, OwnershipUseOp};
use crate::kgen::call::tests::{first, invalid};
use crate::kgen::constant::ParamConstantOp;
use crate::lit::pack::tests::edited;
use crate::lit::var::tests::{
    crosses, declaring_nominal, int, module, nominal, place, slotted, use_var,
};
use crate::mojito::slot::ATTR_KEY_MOJITO_PLACE;

/// A mutable `Pointer[S]` of the untracked origin.
pub fn pointer() -> Ty {
    Ty::pointer(
        nominal(),
        Origin::Untracked { mutable: true },
        &Mutability::Mutable,
        AddressSpaceSlot::GENERIC,
    )
}

/// Every destruction and ownership-marker form: a slot's death, a field's,
/// a slot's exit, a field marked initialized and a whole slot marked
/// destroyed, and a take and a destroy through a pointer, none naming a
/// member.
pub fn every_ownership_form() -> MirProgram {
    let field = || place(0, &nominal(), vec![(Proj::Field("a".into()), Ty::int())]);
    slotted(
        2,
        &[
            ("p", nominal()),
            ("q", pointer()),
            ("x", nominal()),
            ("y", Ty::int()),
        ],
        &[
            (0, Ty::int()),
            (1, pointer()),
            (2, Ty::int()),
            (3, nominal()),
            (4, Ty::none()),
        ],
        vec![
            MirInstr::MarkInitialized { place: field() },
            MirInstr::DropPlace {
                place: field(),
                destructor: None,
            },
            use_var(1, 1, UseMode::Copy),
            int(2, 0),
            MirInstr::PointerStorageTake {
                dest: Reg(3),
                pointer: Reg(1),
                index: Reg(2),
                element: nominal(),
            },
            MirInstr::DefVar {
                var: 2,
                src: Reg(3),
                binding_ty: Some(nominal()),
                in_place: false,
            },
            MirInstr::MarkDestroyed {
                place: place(2, &nominal(), Vec::new()),
            },
            MirInstr::PointerStorageDestroy {
                dest: Reg(4),
                pointer: Reg(1),
                index: Reg(2),
                element: nominal(),
                destructor: None,
            },
            int(0, 1),
            MirInstr::DefVar {
                var: 3,
                src: Reg(0),
                binding_ty: Some(Ty::int()),
                in_place: false,
            },
            MirInstr::DropVar {
                var: 3,
                destructor: None,
            },
            MirInstr::ConsumeVar { var: 0 },
        ],
    )
}

/// `every_ownership_form` imported, with `edit` applied to the first op
/// of `T`, given the first constant's value.
pub fn edited_ownership<T: Op>(
    edit: impl FnOnce(&Context, Ptr<Operation>, Value),
) -> (Context, pliron::builtin::ops::ModuleOp) {
    let (ctx, module) = module(&every_ownership_form());
    let root = module.get_operation();
    let op = first::<T>(&ctx, root).expect("the op");
    let constant = first::<ParamConstantOp>(&ctx, root)
        .expect("a constant")
        .deref(&ctx)
        .get_result(0);
    edit(&ctx, op, constant);
    (ctx, module)
}

#[test]
fn every_ownership_form_round_trips() {
    assert!(crosses(&declaring_nominal(every_ownership_form())) > 0);
}

/// OU1.
#[test]
fn a_use_of_no_slot_is_refused() {
    let (ctx, module) = edited::<OwnershipUseOp>(|ctx, op, constant| {
        Operation::replace_operand(op, ctx, 0, constant);
    });
    invalid(&ctx, module, "`lit.ownership_use` uses no slot");
}

/// MI1 and MI2: a mark carrying no place, and one of a value that is no
/// place's reference.
#[test]
fn a_malformed_mark_initialized_is_refused() {
    let (ctx, module) = edited_ownership::<MarkInitializedOp>(|ctx, op, _| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_PLACE);
    });
    invalid(
        &ctx,
        module,
        "`lit.ownership_mark_initialized` carries its `mojito.place`",
    );
    let (ctx, module) = edited_ownership::<MarkInitializedOp>(|ctx, op, constant| {
        Operation::replace_operand(op, ctx, 0, constant);
    });
    invalid(
        &ctx,
        module,
        "`lit.ownership_mark_initialized` marks a place's reference, a slot or its step",
    );
}

/// MD1 and MD2: a mark of a value that is no place's reference, and one
/// carrying no place of a step, which ends no slot.
#[test]
fn a_malformed_mark_destroyed_is_refused() {
    let (ctx, module) = edited_ownership::<MarkDestroyedOp>(|ctx, op, constant| {
        Operation::replace_operand(op, ctx, 0, constant);
    });
    invalid(
        &ctx,
        module,
        "`lit.ownership_mark_destroyed` marks a place's reference, a slot or its step",
    );
    let (ctx, module) = edited_ownership::<MarkDestroyedOp>(|ctx, op, _| {
        let root = op.deref(ctx).get_parent_op(ctx).unwrap();
        let step = first::<MarkInitializedOp>(ctx, root)
            .unwrap()
            .deref(ctx)
            .get_operand(0);
        Operation::replace_operand(op, ctx, 0, step);
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_PLACE);
    });
    invalid(
        &ctx,
        module,
        "`lit.ownership_mark_destroyed` carrying no `mojito.place` ends a slot",
    );
}
