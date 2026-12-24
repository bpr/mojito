//! The variant value ops: a hand-built MIR body MIR's verifier accepts
//! round-trips with a construction, a test, a checked read, a copy, and a
//! take, a construction and a copy naming their constructor too; each op
//! declares its core row's effects; and each malformed op is refused with
//! its diagnostic.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;

use mojito_ir::Reg;
use mojito_ir::effects::Effects;
use mojito_mir::mir::{MirInstr, MirProgram, MirTerm};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{Ty, TyKind, VariantIndex};

use super::{VariantCreateOp, VariantGetOp, VariantIsOp};
use crate::effects::MemoryEffectsInterface;
use crate::kgen::call::tests::{body, crosses, effects_cross, first, invalid, module, program};
use crate::kgen::memory::ATTR_KEY_INDEX;
use crate::lit::var::tests::{declaring_members, nominal};
use crate::mojito::variant::{VariantCopyOp, VariantTakeOp};
use crate::types::import_type;

#[test]
fn every_variant_value_form_round_trips() {
    crosses(&every_form());
    effects_cross(&every_form());
}

/// A construction and a copy naming the constructor their payload's struct
/// records keep it.
#[test]
fn a_named_constructor_round_trips() {
    crosses(&named_form());
    effects_cross(&named_form());
}

/// Each op declares its core row's effects: the test and the take
/// theirs, the checked read a trap, and a construction and a copy a call
/// when they name a constructor.
#[test]
fn each_op_declares_its_core_rows_effects() {
    let (ctx, plain) = module(&every_form());
    let root = plain.get_operation();
    let declared = |op: Option<Ptr<Operation>>| {
        let op = Operation::get_op_dyn(op.unwrap(), &ctx);
        let effects = pliron::op::op_cast::<dyn MemoryEffectsInterface>(op.as_ref())
            .expect("a variant op")
            .effects();
        let side = pliron::op::op_cast::<dyn SideEffects>(op.as_ref())
            .expect("a dead-code answer")
            .has_side_effects(&ctx);
        (effects, side)
    };
    assert_eq!(
        declared(first::<VariantIsOp>(&ctx, root)),
        (Effects::PURE, false)
    );
    assert_eq!(
        declared(first::<VariantGetOp>(&ctx, root)),
        (Effects::MAY_TRAP, false)
    );
    assert_eq!(
        declared(first::<VariantTakeOp>(&ctx, root)),
        (Effects::READS.with(Effects::WRITES), true)
    );
    let create = |ctx: &Context, root| {
        let op = first::<VariantCreateOp>(ctx, root).unwrap();
        Operation::get_op::<VariantCreateOp>(op, ctx).unwrap()
    };
    let copy = |ctx: &Context, root| {
        let op = first::<VariantCopyOp>(ctx, root).unwrap();
        Operation::get_op::<VariantCopyOp>(op, ctx).unwrap()
    };
    assert_eq!(create(&ctx, root).effects(&ctx), Effects::PURE);
    assert!(!create(&ctx, root).has_side_effects(&ctx));
    assert_eq!(copy(&ctx, root).effects(&ctx), Effects::READS);
    let (ctx, named) = module(&named_form());
    let root = named.get_operation();
    assert_eq!(
        create(&ctx, root).effects(&ctx),
        Effects::PURE.with(Effects::CALLS)
    );
    assert!(create(&ctx, root).has_side_effects(&ctx));
    assert_eq!(
        copy(&ctx, root).effects(&ctx),
        Effects::READS.with(Effects::CALLS)
    );
}

/// VC1.
#[test]
fn a_create_of_no_variant_is_refused() {
    let (ctx, module) = edited::<VariantCreateOp>(&every_form(), |ctx, op| {
        retype_result(ctx, op, &Ty::int());
    });
    invalid(
        &ctx,
        module,
        "`kgen.variant_create` takes a `!kgen.variant`",
    );
}

/// VC2.
#[test]
fn a_create_without_its_index_is_refused() {
    let (ctx, module) = edited::<VariantCreateOp>(&every_form(), drop_index);
    invalid(&ctx, module, "`kgen.variant_create` carries its `index`");
}

/// VC3.
#[test]
fn a_create_past_the_alternatives_is_refused() {
    let program = variants(&[(5, variant())], vec![make(5, 0, 2)]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "index 2 is out of bounds of 2 alternatives");
}

/// VC4: upstream's rule that the operand is the selected alternative.
#[test]
fn a_create_of_another_payload_is_refused() {
    let program = variants(&[(5, variant())], vec![make(5, 1, 0)]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`kgen.variant_create`'s operand type lit.struct <\"Bool\" []> does not match alternative 0",
    );
}

/// VI1.
#[test]
fn a_test_of_no_variant_is_refused() {
    let program = variants(&[(5, Ty::bool())], vec![is(5, 0, 0)]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`kgen.variant_is` takes a `!kgen.variant`");
}

/// VI3.
#[test]
fn a_test_yielding_no_condition_is_refused() {
    let (ctx, module) = edited::<VariantIsOp>(&every_form(), |ctx, op| {
        retype_result(ctx, op, &Ty::int());
    });
    invalid(&ctx, module, "`kgen.variant_is` yields a condition");
}

/// VG1.
#[test]
fn a_get_of_no_variant_is_refused() {
    let program = variants(&[(5, Ty::int())], vec![get(5, 0, 0)]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`kgen.variant_get` takes a `!kgen.variant`");
}

/// VG4: upstream's rule that the result is the selected alternative.
#[test]
fn a_get_of_another_payload_is_refused() {
    let (ctx, module) = edited::<VariantGetOp>(&every_form(), |ctx, op| {
        retype_result(ctx, op, &Ty::bool());
    });
    invalid(
        &ctx,
        module,
        "`kgen.variant_get`'s result type lit.struct <\"Bool\" []> does not match alternative 0",
    );
}

/// VK1.
#[test]
fn a_take_of_no_variant_is_refused() {
    let program = variants(&[(5, Ty::int())], vec![take(5, 0, 0)]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`mojito.variant_take` takes a `!kgen.variant`",
    );
}

/// VK3.
#[test]
fn a_take_past_the_alternatives_is_refused() {
    let (ctx, module) = edited::<VariantTakeOp>(&every_form(), |ctx, op| {
        let index = crate::pop::memory::index_attr(ctx, 2);
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_INDEX.clone(), index);
    });
    invalid(&ctx, module, "index 2 is out of bounds of 2 alternatives");
}

/// VY1.
#[test]
fn a_copy_of_no_variant_is_refused() {
    let program = variants(&[(5, Ty::int())], vec![copy(5, 0, 0)]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`mojito.variant_copy` takes a `!kgen.variant`",
    );
}

/// VY3.
#[test]
fn a_copy_into_another_type_is_refused() {
    let (ctx, module) = edited::<VariantCopyOp>(&every_form(), |ctx, op| {
        let other: Ty = TyKind::Variant(vec![Ty::bool(), Ty::int()]).into();
        retype_result(ctx, op, &other);
    });
    invalid(&ctx, module, "`mojito.variant_copy` copies a");
}

/// Every variant value form: a construction of `%r0`, a test and a
/// checked read of `%r2`, a copy of it, and a take of the copy, none
/// naming a member, since an `Int`'s copy and move run none.
fn every_form() -> MirProgram {
    variants(
        &[
            (5, variant()),
            (6, Ty::bool()),
            (7, Ty::int()),
            (8, variant()),
            (9, Ty::int()),
        ],
        vec![
            make(5, 0, 0),
            is(6, 2, 1),
            get(7, 2, 0),
            copy(8, 2, 0),
            take(9, 8, 0),
        ],
    )
}

/// `f(%r0: Int, %r1: S, %r2: Variant[S, Bool]) -> Int`, holding a
/// construction of `%r1` and a copy of `%r2`, each naming the member that
/// `S` records.
fn named_form() -> MirProgram {
    let alternatives = vec![nominal(), Ty::bool()];
    let variant = Ty::new(TyKind::Variant(alternatives.clone()));
    let body = body(
        &[(0, Ty::int()), (1, nominal()), (2, variant.clone())],
        &[(3, variant.clone()), (4, variant)],
        vec![
            MirInstr::MakeVariant {
                dest: Reg(3),
                alternatives,
                index: VariantIndex::Known(0),
                value: Reg(1),
                constructor: Some(SymbolRef::new("S.__moveinit__")),
            },
            MirInstr::VariantCopy {
                dest: Reg(4),
                variant: Reg(2),
                index: VariantIndex::Known(0),
                constructor: Some(SymbolRef::new("S.__copyinit__")),
            },
        ],
        MirTerm::Return(Some(Reg(0))),
    );
    declaring_members(program(body, Vec::new()), &["__copyinit__", "__moveinit__"])
}

/// `f(%r0: Int, %r1: Bool, %r2: Variant[Int, Bool]) -> Int` over
/// `defined`, holding `instrs`, returning `%r0`.
fn variants(defined: &[(u32, Ty)], instrs: Vec<MirInstr>) -> MirProgram {
    program(
        body(
            &[(0, Ty::int()), (1, Ty::bool()), (2, variant())],
            defined,
            instrs,
            MirTerm::Return(Some(Reg(0))),
        ),
        Vec::new(),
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

fn drop_index(ctx: &mut Context, op: Ptr<Operation>) {
    op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_INDEX);
}

fn retype_result(ctx: &mut Context, op: Ptr<Operation>, ty: &Ty) {
    let ty = import_type(ctx, ty).unwrap();
    let result = op.deref(ctx).get_result(0);
    result.set_type(ctx, ty);
}

fn variant() -> Ty {
    TyKind::Variant(vec![Ty::int(), Ty::bool()]).into()
}

fn make(dest: u32, value: u32, index: usize) -> MirInstr {
    MirInstr::MakeVariant {
        dest: Reg(dest),
        alternatives: vec![Ty::int(), Ty::bool()],
        index: VariantIndex::Known(index),
        value: Reg(value),
        constructor: None,
    }
}

fn is(dest: u32, variant: u32, index: usize) -> MirInstr {
    MirInstr::VariantIs {
        dest: Reg(dest),
        variant: Reg(variant),
        index: VariantIndex::Known(index),
    }
}

fn get(dest: u32, variant: u32, index: usize) -> MirInstr {
    MirInstr::VariantGet {
        dest: Reg(dest),
        variant: Reg(variant),
        index: VariantIndex::Known(index),
    }
}

fn take(dest: u32, variant: u32, index: usize) -> MirInstr {
    MirInstr::VariantTake {
        dest: Reg(dest),
        variant: Reg(variant),
        index: VariantIndex::Known(index),
    }
}

fn copy(dest: u32, variant: u32, index: usize) -> MirInstr {
    MirInstr::VariantCopy {
        dest: Reg(dest),
        variant: Reg(variant),
        index: VariantIndex::Known(index),
        constructor: None,
    }
}
