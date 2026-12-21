//! The compile-time KGEN ops: a hand-built MIR body MIR's verifier accepts
//! round-trips with every rebind and assertion form, each op declares its
//! effects, and each malformed op is refused with its diagnostic.

use pliron::builtin::attributes::StringAttr;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::r#type::Typed;

use mojito_ir::{Const, Reg};
use mojito_mir::mir::{MirInstr, MirProgram, MirTerm};
use mojito_types::ct::CtValue;
use mojito_types::param_expr::ParamContext;
use mojito_types::types::Ty;

use super::{ATTR_KEY_COND, ATTR_KEY_MESSAGE, ParamAssertOp, RebindOp};
use crate::kgen::call::tests::{body, crosses, first, invalid, module, program};
use crate::kgen::constant::{ConstantAttr, import_constant};
use crate::types::import_type;

fn rebind(dest: u32, value: u32) -> MirInstr {
    MirInstr::Rebind {
        dest: Reg(dest),
        value: Reg(value),
    }
}

fn assert(value: Const, message: Option<Const>, spliced: bool) -> MirInstr {
    MirInstr::ComptimeAssert {
        value,
        message,
        spliced,
    }
}

/// `f(%r0: Int) -> Int` over `defined`, holding `instrs`, returning
/// `%r0`.
fn comptime(defined: &[(u32, Ty)], instrs: Vec<MirInstr>) -> MirProgram {
    program(
        body(
            &[(0, Ty::int())],
            defined,
            instrs,
            MirTerm::Return(Some(Reg(0))),
        ),
        Vec::new(),
    )
}

/// Every rebind and assertion form: a rebind, and assertions with a
/// string message, a `!kgen.string` constant parameter, no message, and
/// spliced in.
fn every_form() -> MirProgram {
    let spelled = ParamContext::detached()
        .constant(CtValue::KgenString("spelled".into()))
        .unwrap();
    comptime(
        &[(1, Ty::int())],
        vec![
            rebind(1, 0),
            assert(Const::Bool(true), Some(Const::Str("holds".into())), false),
            assert(Const::Bool(true), Some(Const::Param(spelled)), false),
            assert(Const::Bool(true), None, false),
            assert(Const::Bool(true), Some(Const::Str("spliced".into())), true),
        ],
    )
}

#[test]
fn every_comptime_form_round_trips() {
    crosses(&every_form());
}

/// Upstream's rebind is `Pure`, so it is dead when unread; its assertion
/// fails an instance, so it is kept.
#[test]
fn each_op_declares_its_effects() {
    let (ctx, imported) = module(&every_form());
    let root = imported.get_operation();
    let rebind = Operation::get_op::<RebindOp>(first::<RebindOp>(&ctx, root).unwrap(), &ctx);
    assert!(!rebind.unwrap().has_side_effects(&ctx));
    let assert =
        Operation::get_op::<ParamAssertOp>(first::<ParamAssertOp>(&ctx, root).unwrap(), &ctx);
    assert!(assert.unwrap().has_side_effects(&ctx));
}

/// A rebind takes exactly one operand.
#[test]
fn a_rebind_of_two_operands_is_refused() {
    let (mut ctx, module) = module(&every_form());
    let op = first::<RebindOp>(&ctx, module.get_operation()).unwrap();
    let value = op.deref(&ctx).get_operand(0);
    let result = op.deref(&ctx).get_result(0).get_type(&ctx);
    crate::hlcf::ops::new_op::<RebindOp>(&mut ctx, vec![result], vec![value, value], 0)
        .get_operation()
        .insert_after(&ctx, op);
    invalid(&ctx, module, "Expected 1 operand(s), but found 2");
}

/// PA1.
#[test]
fn an_assertion_of_no_expression_is_refused() {
    let (ctx, module) = module(&every_form());
    let op = first::<ParamAssertOp>(&ctx, module.get_operation()).unwrap();
    op.deref_mut(&ctx)
        .attributes
        .set(ATTR_KEY_COND.clone(), StringAttr::new("true".to_string()));
    invalid(
        &ctx,
        module,
        "`kgen.param_assert` carries a `kgen.param_expr` `cond`",
    );
}

/// PA2: upstream's `AttrOfType<BoolScalar>`.
#[test]
fn an_assertion_of_an_int_is_refused() {
    let (ctx, module) = module(&every_form());
    let op = first::<ParamAssertOp>(&ctx, module.get_operation()).unwrap();
    let int = import_type(&ctx, &Ty::int()).unwrap();
    let ConstantAttr::Param(cond) = import_constant(&ctx, &Const::Int(1), int).unwrap().value
    else {
        panic!("an `Int` constant is a `kgen.param_expr`");
    };
    op.deref_mut(&ctx)
        .attributes
        .set(ATTR_KEY_COND.clone(), cond);
    invalid(
        &ctx,
        module,
        "`kgen.param_assert`'s `cond` is a `!kgen.scalar<bool>` typed attribute",
    );
}

/// PA3: a message that is no `kgen.param_expr`.
#[test]
fn a_message_of_another_attribute_is_refused() {
    let (ctx, module) = module(&every_form());
    let op = first::<ParamAssertOp>(&ctx, module.get_operation()).unwrap();
    op.deref_mut(&ctx).attributes.set(
        ATTR_KEY_MESSAGE.clone(),
        StringAttr::new("holds".to_string()),
    );
    invalid(
        &ctx,
        module,
        "`kgen.param_assert`'s `message` is a `kgen.param_expr`",
    );
}

/// PA3: upstream's `AttrOfType<KGEN_StringType>`.
#[test]
fn a_message_of_an_int_is_refused() {
    let (ctx, module) = module(&every_form());
    let op = first::<ParamAssertOp>(&ctx, module.get_operation()).unwrap();
    let int = import_type(&ctx, &Ty::int()).unwrap();
    let ConstantAttr::Param(message) = import_constant(&ctx, &Const::Int(1), int).unwrap().value
    else {
        panic!("an `Int` constant is a `kgen.param_expr`");
    };
    op.deref_mut(&ctx)
        .attributes
        .set(ATTR_KEY_MESSAGE.clone(), message);
    invalid(
        &ctx,
        module,
        "`kgen.param_assert`'s `message` is a `!kgen.string` typed attribute",
    );
}
