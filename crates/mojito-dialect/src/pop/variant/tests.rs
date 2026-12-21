//! The variant ops: a hand-built MIR body MIR's verifier accepts
//! round-trips with a payload address of each alternative, the
//! discriminant's address, and a tag read; each op declares its core
//! row's effects; and each malformed op is refused with its diagnostic.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;

use mojito_ast::ast::Dtype;
use mojito_ir::Reg;
use mojito_ir::effects::Effects;
use mojito_mir::mir::{MirInstr, MirProgram, MirTerm};
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind, VariantIndex, kgen_simd_ty};

use super::{VariantBitcastOp, VariantDiscrGepOp};
use crate::effects::MemoryEffectsInterface;
use crate::kgen::call::tests::{body, crosses, effects_cross, first, invalid, module, program};
use crate::kgen::memory::ATTR_KEY_INDEX;
use crate::mojito::variant::VariantTagOp;

#[test]
fn every_variant_form_round_trips() {
    crosses(&every_form());
    effects_cross(&every_form());
}

/// Each op declares its core row's effects, and none is kept when nothing
/// reads it.
#[test]
fn each_op_declares_its_core_rows_effects() {
    let (ctx, module) = module(&every_form());
    let root = module.get_operation();
    for op in [
        first::<VariantBitcastOp>(&ctx, root),
        first::<VariantDiscrGepOp>(&ctx, root),
        first::<VariantTagOp>(&ctx, root),
    ] {
        let op = Operation::get_op_dyn(op.unwrap(), &ctx);
        let declared = pliron::op::op_cast::<dyn MemoryEffectsInterface>(op.as_ref())
            .expect("a variant op")
            .effects();
        let side = pliron::op::op_cast::<dyn SideEffects>(op.as_ref())
            .expect("a dead-code answer")
            .has_side_effects(&ctx);
        assert_eq!((declared, side), (Effects::PURE, false));
    }
}

/// V1.
#[test]
fn a_bitcast_of_no_variant_address_is_refused() {
    let program = variants(&[(5, address(Ty::int()))], vec![bitcast(5, 3, 0)]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`pop.variant_bitcast` expects a `!kgen.pointer` to a `!kgen.variant`",
    );
}

/// V2.
#[test]
fn a_bitcast_yielding_no_pointer_is_refused() {
    let program = variants(&[(5, Ty::int())], vec![bitcast(5, 1, 0)]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`pop.variant_bitcast` yields a `!kgen.pointer`",
    );
}

/// V3.
#[test]
fn a_bitcast_without_its_index_is_refused() {
    let (ctx, module) = edited::<VariantBitcastOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_INDEX);
    });
    invalid(&ctx, module, "`pop.variant_bitcast` carries its `index`");
}

/// V4.
#[test]
fn a_bitcast_past_the_alternatives_is_refused() {
    let program = variants(&[(5, address(Ty::int()))], vec![bitcast(5, 1, 2)]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "index 2 is out of bounds of 2 alternatives");
}

/// V5: upstream's rule that a concrete index's result is that
/// alternative's pointer.
#[test]
fn a_bitcast_to_another_payload_is_refused() {
    let program = variants(&[(5, address(Ty::bool()))], vec![bitcast(5, 1, 0)]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "does not match alternative 0");
}

/// D1.
#[test]
fn a_discriminant_of_no_variant_address_is_refused() {
    let program = variants(&[(5, address(tag()))], vec![discriminant(5, 3)]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`pop.variant_discr_gep` expects a `!kgen.pointer` to a `!kgen.variant`",
    );
}

/// D2: upstream's `ScalarOfDType<UnboundOr<UIntDType>>` element.
#[test]
fn a_discriminant_of_no_unsigned_scalar_is_refused() {
    for element in [
        kgen_simd_ty(Dtype::Int32, 1),
        kgen_simd_ty(Dtype::UInt32, 2),
    ] {
        let program = variants(&[(5, address(element))], vec![discriminant(5, 1)]);
        let (ctx, module) = module(&program);
        invalid(
            &ctx,
            module,
            "`pop.variant_discr_gep` yields a `!kgen.pointer` to an unsigned integer scalar",
        );
    }
}

/// VT1.
#[test]
fn a_tag_of_no_variant_is_refused() {
    let program = variants(&[(5, Ty::int())], vec![variant_tag(5, 0)]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`mojito.variant_tag` reads a `!kgen.variant`");
}

/// VT2.
#[test]
fn a_tag_yielding_no_int_is_refused() {
    let program = variants(&[(5, Ty::bool())], vec![variant_tag(5, 2)]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`mojito.variant_tag` yields an `Int`");
}

/// Every variant form: each alternative's payload address, the
/// discriminant's address, and the tag of a variant value.
fn every_form() -> MirProgram {
    variants(
        &[
            (5, address(Ty::int())),
            (6, address(Ty::bool())),
            (7, address(tag())),
            (8, Ty::int()),
        ],
        vec![
            bitcast(5, 1, 0),
            bitcast(6, 1, 1),
            discriminant(7, 1),
            variant_tag(8, 2),
        ],
    )
}

/// `f(%r0: Int, %r1: !kgen.pointer<Variant[Int, Bool]>, %r2:
/// Variant[Int, Bool], %r3: !kgen.pointer<Int>) -> Int` over `defined`,
/// holding `instrs`, returning `%r0`.
fn variants(defined: &[(u32, Ty)], instrs: Vec<MirInstr>) -> MirProgram {
    program(
        body(
            &[
                (0, Ty::int()),
                (1, address(variant())),
                (2, variant()),
                (3, address(Ty::int())),
            ],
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

fn variant() -> Ty {
    TyKind::Variant(vec![Ty::int(), Ty::bool()]).into()
}

fn address(element: Ty) -> Ty {
    Ty::kgen_pointer(element, AddressSpaceSlot::Known(0))
}

/// The variant layout's `u32` discriminant.
fn tag() -> Ty {
    kgen_simd_ty(Dtype::UInt32, 1)
}

fn bitcast(dest: u32, variant: u32, index: usize) -> MirInstr {
    MirInstr::VariantBitcast {
        dest: Reg(dest),
        variant: Reg(variant),
        index: VariantIndex::Known(index),
    }
}

fn discriminant(dest: u32, variant: u32) -> MirInstr {
    MirInstr::VariantDiscrGep {
        dest: Reg(dest),
        variant: Reg(variant),
    }
}

fn variant_tag(dest: u32, variant: u32) -> MirInstr {
    MirInstr::VariantTag {
        dest: Reg(dest),
        variant: Reg(variant),
    }
}
