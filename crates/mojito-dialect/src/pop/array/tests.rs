//! The array ops: a hand-built MIR body MIR's verifier accepts
//! round-trips with every array form, each op declares its effects, and
//! each malformed op is refused with its diagnostic.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::r#type::Typed;

use mojito_ir::effects::Effects;
use mojito_ir::{Const, Reg};
use mojito_mir::mir::{MirInstr, MirProgram, MirTerm};
use mojito_types::ct::CtValue;
use mojito_types::param_expr::{MetaTy, ParamContext, ParamId};
use mojito_types::types::{ArraySize, Ty, TyKind};

use super::{ArrayCreateOp, ArrayGetOp, ArrayRepeatOp, ArrayReplaceOp};
use crate::effects::MemoryEffectsInterface;
use crate::export::export_program;
use crate::kgen::call::tests::{body, crosses, effects_cross, first, invalid, module, program};
use crate::kgen::constant::{ConstantAttr, bool_scalar, import_constant};
use crate::kgen::memory::ATTR_KEY_INDEX;
use crate::types::{ExportContext, import_type};

fn array(size: u64) -> Ty {
    Ty::new(TyKind::PopArray {
        size: ArraySize::Known(size),
        element: Ty::int(),
    })
}

fn create(dest: u32, elems: &[u32]) -> MirInstr {
    MirInstr::MakeArray {
        dest: Reg(dest),
        elems: elems.iter().map(|elem| Reg(*elem)).collect(),
    }
}

fn repeat(dest: u32, value: u32) -> MirInstr {
    MirInstr::ArrayRepeat {
        dest: Reg(dest),
        value: Reg(value),
    }
}

fn get(dest: u32, array: u32, index: Const) -> MirInstr {
    MirInstr::ArrayGet {
        dest: Reg(dest),
        array: Reg(array),
        index,
    }
}

fn replace(dest: u32, array: u32, value: u32, index: Const) -> MirInstr {
    MirInstr::ArrayReplace {
        dest: Reg(dest),
        array: Reg(array),
        value: Reg(value),
        index,
    }
}

/// `f(%r0: Int, %r1: Bool, %r2: !pop.array<2, Int>) -> Int` over
/// `defined`, holding `instrs`, returning `%r0`.
fn arrays(defined: &[(u32, Ty)], instrs: Vec<MirInstr>) -> MirProgram {
    program(
        body(
            &[(0, Ty::int()), (1, Ty::bool()), (2, array(2))],
            defined,
            instrs,
            MirTerm::Return(Some(Reg(0))),
        ),
        Vec::new(),
    )
}

/// Every array form: an array created and repeated, read at each index
/// form, and an element replaced.
fn every_form() -> MirProgram {
    arrays(
        &[
            (3, array(2)),
            (4, array(3)),
            (5, Ty::int()),
            (6, Ty::int()),
            (7, array(2)),
        ],
        vec![
            create(3, &[0, 0]),
            repeat(4, 0),
            get(5, 3, Const::Int(1)),
            get(6, 2, Const::Value(CtValue::Index(0))),
            replace(7, 3, 0, Const::Int(0)),
        ],
    )
}

/// The first op of `T` in `program` imported, with `edit` applied to it.
fn edited<T: Op>(
    program: &MirProgram,
    edit: impl FnOnce(&mut Context, Ptr<Operation>),
) -> (Context, pliron::builtin::ops::ModuleOp) {
    let (mut ctx, module) = module(program);
    let op = first::<T>(&ctx, module.get_operation()).unwrap();
    edit(&mut ctx, op);
    (ctx, module)
}

/// An `!pop.array<n, Int>` whose size is a parameter still open.
fn open_array(ctx: &Context) -> pliron::r#type::TypeHandle {
    let size =
        ParamContext::detached().decl_ref(ParamId::new("f", 0), "n", MetaTy::value(Ty::index()));
    import_type(
        ctx,
        &Ty::new(TyKind::PopArray {
            size: ArraySize::Expr(size),
            element: Ty::int(),
        }),
    )
    .unwrap()
}

#[test]
fn every_array_form_round_trips() {
    crosses(&every_form());
    effects_cross(&every_form());
}

/// Each op declares its core row's effects, and none is kept when nothing
/// reads it.
#[test]
fn each_op_declares_its_effects() {
    let (ctx, module) = module(&every_form());
    let root = module.get_operation();
    for (op, effects) in [
        (first::<ArrayCreateOp>(&ctx, root), Effects::PURE),
        (first::<ArrayRepeatOp>(&ctx, root), Effects::PURE),
        (first::<ArrayGetOp>(&ctx, root), Effects::MAY_TRAP),
        (first::<ArrayReplaceOp>(&ctx, root), Effects::MAY_TRAP),
    ] {
        let op = Operation::get_op_dyn(op.unwrap(), &ctx);
        let declared = pliron::op::op_cast::<dyn MemoryEffectsInterface>(op.as_ref())
            .expect("an op with a core row")
            .effects();
        assert_eq!(declared, effects);
        let side = pliron::op::op_cast::<dyn SideEffects>(op.as_ref())
            .expect("a dead-code answer")
            .has_side_effects(&ctx);
        assert!(!side);
    }
}

/// AC1.
#[test]
fn a_create_of_no_array_is_refused() {
    let program = arrays(&[(3, Ty::int())], vec![create(3, &[0])]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`pop.array_create`'s result is a `!pop.array`",
    );
}

/// AC2: upstream's `ArrayKnownSize`.
#[test]
fn a_create_of_an_open_size_is_refused() {
    let (ctx, module) = edited::<ArrayCreateOp>(&every_form(), |ctx, op| {
        let ty = open_array(ctx);
        let result = op.deref(ctx).get_result(0);
        result.set_type(ctx, ty);
    });
    invalid(
        &ctx,
        module,
        "`pop.array_create` yields an array with known size",
    );
}

/// AC3.
#[test]
fn a_create_of_too_few_operands_is_refused() {
    let program = arrays(&[(3, array(2))], vec![create(3, &[0])]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "expected 2 operands to create array but got 1",
    );
}

/// AC4: upstream's `ArrayElementType`.
#[test]
fn a_create_of_another_type_is_refused() {
    let program = arrays(&[(3, array(2))], vec![create(3, &[0, 1])]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`pop.array_create`'s value type");
}

/// AR1.
#[test]
fn a_repeat_into_no_array_is_refused() {
    let program = arrays(&[(3, Ty::int())], vec![repeat(3, 0)]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`pop.array_repeat`'s result is a `!pop.array`",
    );
}

/// AR2.
#[test]
fn a_repeat_of_nothing_is_refused() {
    let (mut ctx, module) = module(&every_form());
    let op = first::<ArrayRepeatOp>(&ctx, module.get_operation()).unwrap();
    let result = op.deref(&ctx).get_result(0).get_type(&ctx);
    ArrayRepeatOp::new(&mut ctx, Vec::new(), result)
        .get_operation()
        .insert_after(&ctx, op);
    invalid(
        &ctx,
        module,
        "requires at least one operand to create an array whose size is non-zero",
    );
}

/// AR3: upstream's `ArrayElementType`.
#[test]
fn a_repeat_of_another_type_is_refused() {
    let program = arrays(&[(3, array(2))], vec![repeat(3, 1)]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`pop.array_repeat`'s value type");
}

/// AG1.
#[test]
fn a_get_of_no_array_is_refused() {
    let program = arrays(&[(3, Ty::int())], vec![get(3, 0, Const::Int(0))]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`pop.array_get`'s array is a `!pop.array`");
}

/// AG2.
#[test]
fn a_get_without_its_index_is_refused() {
    let (ctx, module) = edited::<ArrayGetOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_INDEX);
    });
    invalid(
        &ctx,
        module,
        "`pop.array_get` carries a `kgen.param_expr` `index`",
    );
}

/// AG3: upstream's `AttrOfType<Index>`.
#[test]
fn a_get_at_a_bool_is_refused() {
    let (ctx, module) = edited::<ArrayGetOp>(&every_form(), |ctx, op| {
        let ty = bool_scalar(ctx);
        let index = import_constant(ctx, &Const::Bool(true), ty).unwrap();
        let ConstantAttr::Param(index) = index.value else {
            unreachable!("a closed constant is a parameter attribute");
        };
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_INDEX.clone(), index);
    });
    invalid(&ctx, module, "`pop.array_get`'s `index` is an `index`");
}

/// AG4: upstream's bound.
#[test]
fn a_get_out_of_bounds_is_refused() {
    let program = arrays(&[(3, Ty::int())], vec![get(3, 2, Const::Int(2))]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`pop.array_get` array index out of bounds: 2");
}

/// AG4, below zero.
#[test]
fn a_get_at_a_negative_index_is_refused() {
    let program = arrays(&[(3, Ty::int())], vec![get(3, 2, Const::Int(-1))]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`pop.array_get` array index out of bounds: -1",
    );
}

/// AG5: upstream's `ArrayElementType`.
#[test]
fn a_get_of_another_type_is_refused() {
    let program = arrays(&[(3, Ty::bool())], vec![get(3, 2, Const::Int(0))]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`pop.array_get`'s value type");
}

/// AP1.
#[test]
fn a_replace_of_no_array_is_refused() {
    let program = arrays(&[(3, array(2))], vec![replace(3, 0, 0, Const::Int(0))]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`pop.array_replace`'s array is a `!pop.array`",
    );
}

/// AP2: upstream's `AllTypesMatch`.
#[test]
fn a_replace_into_another_type_is_refused() {
    let program = arrays(&[(3, array(3))], vec![replace(3, 2, 0, Const::Int(0))]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`pop.array_replace`'s result");
}

/// AP3.
#[test]
fn a_replace_without_its_index_is_refused() {
    let (ctx, module) = edited::<ArrayReplaceOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_INDEX);
    });
    invalid(
        &ctx,
        module,
        "`pop.array_replace` carries a `kgen.param_expr` `index`",
    );
}

/// AP4: upstream's bound.
#[test]
fn a_replace_out_of_bounds_is_refused() {
    let program = arrays(&[(3, array(2))], vec![replace(3, 2, 0, Const::Int(2))]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`pop.array_replace` array index out of bounds: 2",
    );
}

/// AP5: upstream's `ArrayElementType`.
#[test]
fn a_replace_with_another_type_is_refused() {
    let program = arrays(&[(3, array(2))], vec![replace(3, 2, 1, Const::Int(0))]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`pop.array_replace`'s value type");
}

/// A `pop.array_repeat` of more than one value, which upstream allows,
/// has no MIR `array.repeat` to export to.
#[test]
fn a_repeat_of_two_values_is_refused_on_export() {
    let (ctx, module) = edited::<ArrayRepeatOp>(&every_form(), |ctx, op| {
        let value = op.deref(ctx).get_operand(0);
        Operation::push_operand(op, ctx, value);
    });
    let error = export_program(&ctx, &ExportContext::default(), module, &|_| None).unwrap_err();
    assert!(
        error
            .err
            .to_string()
            .contains("holds the operands and results its op names"),
        "{}",
        error.err
    );
}
