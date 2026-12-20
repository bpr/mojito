//! The slot gaps: each malformed `mojito.var_declare`, `mojito.ref_project`,
//! and `mojito.storage_get` is refused with its diagnostic, in the body
//! every slot and place form round-trips in.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;

use super::{ATTR_KEY_MOJITO_INTRINSIC, ATTR_KEY_MOJITO_PROJECT, VarDeclareOp};
use super::{ATTR_KEY_MOJITO_PLACE, RefMakeOp};
use super::{PayloadProject, ProjectAttr, RefProjectOp, StorageGetOp};
use crate::kgen::call::tests::{first, invalid};
use crate::kgen::constant::ParamConstantOp;
use crate::lit::var::tests::{every_form, module};

/// `every_form` imported, with `edit` applied to the first op of `T`,
/// given the first constant's value.
fn edited<T: Op>(
    edit: impl FnOnce(&Context, Ptr<Operation>, pliron::value::Value),
) -> (Context, pliron::builtin::ops::ModuleOp) {
    let (ctx, module) = module(&every_form());
    let root = module.get_operation();
    let op = first::<T>(&ctx, root).expect("the op");
    let constant = first::<ParamConstantOp>(&ctx, root)
        .expect("a constant")
        .deref(&ctx)
        .get_result(0);
    edit(&ctx, op, constant);
    (ctx, module)
}

/// VD1.
#[test]
fn a_declaration_of_no_slot_is_refused() {
    let (ctx, module) = edited::<VarDeclareOp>(|ctx, op, constant| {
        Operation::replace_operand(op, ctx, 0, constant);
    });
    invalid(&ctx, module, "`mojito.var_declare` declares no slot");
}

/// RP1 to RP3.
#[test]
fn a_malformed_project_is_refused() {
    let (ctx, module) = edited::<RefProjectOp>(|ctx, op, _| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_PROJECT);
    });
    invalid(&ctx, module, "`mojito.ref_project` carries its step");
    let (ctx, module) = edited::<RefProjectOp>(|ctx, op, constant| {
        Operation::replace_operand(op, ctx, 0, constant);
    });
    invalid(
        &ctx,
        module,
        "`mojito.ref_project` projects a reference to a reference",
    );
    let (ctx, module) = edited::<RefProjectOp>(|ctx, op, _| {
        op.deref_mut(ctx).attributes.set(
            ATTR_KEY_MOJITO_PROJECT.clone(),
            ProjectAttr(PayloadProject::Index),
        );
    });
    invalid(
        &ctx,
        module,
        "a `mojito.ref_project` Index step takes 1 operands and an alternative",
    );
}

/// SG1.
#[test]
fn a_storage_read_naming_no_storage_is_refused() {
    let (ctx, module) = edited::<StorageGetOp>(|ctx, op, _| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_INTRINSIC);
    });
    invalid(
        &ctx,
        module,
        "`mojito.storage_get` names the storage it reads",
    );
}

/// RM1 to RM3: a reference made of no place, one without its place, and
/// one that is no reference.
#[test]
fn a_malformed_ref_make_is_refused() {
    use crate::lit::pack::tests::edited as reference_edited;
    let (ctx, module) = reference_edited::<RefMakeOp>(|ctx, op, _| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_PLACE);
    });
    invalid(&ctx, module, "`mojito.ref_make` carries its `mojito.place`");
    let (ctx, module) = reference_edited::<RefMakeOp>(|ctx, op, constant| {
        Operation::replace_operand(op, ctx, 0, constant);
    });
    invalid(
        &ctx,
        module,
        "`mojito.ref_make` makes a reference of a place, a slot or its step",
    );
    let (ctx, module) = reference_edited::<RefMakeOp>(|ctx, op, constant| {
        use pliron::r#type::Typed;
        let result = op.deref(ctx).get_result(0);
        result.set_type(ctx, constant.get_type(ctx));
    });
    invalid(&ctx, module, "`mojito.ref_make` makes a reference, not a");
}
