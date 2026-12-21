//! The SIMD ops: a hand-built MIR body MIR's verifier accepts round-trips
//! with every SIMD form, each op declares its effects, each malformed op is
//! refused with its diagnostic, and the forms no op takes are refused on
//! import.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::Dtype;
use mojito_ir::effects::Effects;
use mojito_ir::{Const, Reg};
use mojito_mir::mir::{MirInstr, MirProgram, MirTerm};
use mojito_types::ct::CtValue;
use mojito_types::mlir::SimdReduction;
use mojito_types::param_expr::{MetaTy, ParamContext, ParamId};
use mojito_types::types::{
    ArraySize, LaneMask, SimdDtype, SimdWidth, Ty, TyKind, kgen_simd_ty, storage_ty,
};

use super::{
    ATTR_KEY_MASK, BitcastOp, CastOp, ExtractElementOp, InsertElementOp, ReduceAndOp, ReduceOrOp,
    ShuffleOp, SimdSelectOp, SplatOp, export_mask, import_mask,
};
use crate::effects::MemoryEffectsInterface;
use crate::kgen::call::tests::{
    body, crosses, effects_cross, first, invalid, module, program, refused,
};
use crate::kgen::types::{SimdDtypeSlot, SimdType, SimdWidthSlot};
use crate::types::{ExportContext, PayloadDtype, import_type};

fn lanes(dtype: Dtype, width: i64) -> Ty {
    kgen_simd_ty(dtype, width)
}

fn floats() -> Ty {
    lanes(Dtype::Float32, 4)
}

fn position() -> Ty {
    storage_ty(&Ty::int())
}

fn slots(dtype: Dtype, width: i64) -> (SimdDtype, SimdWidth) {
    (SimdDtype::Known(dtype), SimdWidth::Known(width))
}

fn make(dest: u32, dtype: Dtype, width: i64, elems: &[u32]) -> MirInstr {
    let (dtype, width) = slots(dtype, width);
    MirInstr::MakeSimd {
        dest: Reg(dest),
        dtype,
        width,
        elems: elems.iter().map(|elem| Reg(*elem)).collect(),
    }
}

fn cast(dest: u32, value: u32, dtype: Dtype, width: i64, fastmath: Option<Const>) -> MirInstr {
    let (dtype, width) = slots(dtype, width);
    MirInstr::SimdCast {
        dest: Reg(dest),
        value: Reg(value),
        dtype,
        width,
        fastmath,
    }
}

fn bitcast(dest: u32, value: u32, dtype: Dtype, width: i64) -> MirInstr {
    let (dtype, width) = slots(dtype, width);
    MirInstr::SimdBitcast {
        dest: Reg(dest),
        value: Reg(value),
        dtype,
        width,
    }
}

fn shuffle(dest: u32, value: u32, other: Option<u32>, mask: &[usize]) -> MirInstr {
    MirInstr::SimdShuffle {
        dest: Reg(dest),
        value: Reg(value),
        other: other.map(Reg),
        mask: LaneMask::Known(mask.to_vec()),
    }
}

fn select(dest: u32, mask: u32, on_true: u32, on_false: u32) -> MirInstr {
    MirInstr::SimdSelect {
        dest: Reg(dest),
        mask: Reg(mask),
        on_true: Reg(on_true),
        on_false: Reg(on_false),
    }
}

fn extract(dest: u32, value: u32, index: u32) -> MirInstr {
    MirInstr::SimdExtract {
        dest: Reg(dest),
        value: Reg(value),
        index: Reg(index),
    }
}

fn insert(dest: u32, value: u32, element: u32, index: u32) -> MirInstr {
    MirInstr::SimdInsert {
        dest: Reg(dest),
        value: Reg(value),
        element: Reg(element),
        index: Reg(index),
    }
}

fn reduce(dest: u32, value: u32, op: SimdReduction) -> MirInstr {
    MirInstr::SimdReduce {
        dest: Reg(dest),
        value: Reg(value),
        op,
    }
}

/// `f(%r0: Int, %r1: simd<4, f32>, %r2: simd<4, bool>, %r3: scalar<index>,
/// %r4: scalar<f32>) -> Int` over `defined`, holding `instrs`, returning
/// `%r0`.
fn vectors(defined: &[(u32, Ty)], instrs: Vec<MirInstr>) -> MirProgram {
    program(
        body(
            &[
                (0, Ty::int()),
                (1, floats()),
                (2, lanes(Dtype::Bool, 4)),
                (3, position()),
                (4, lanes(Dtype::Float32, 1)),
            ],
            defined,
            instrs,
            MirTerm::Return(Some(Reg(0))),
        ),
        Vec::new(),
    )
}

/// Every SIMD form: a splat, a cast with and without fast-math flags, a
/// bitcast, a shuffle, a lane select, a lane read and write, and both
/// reductions.
fn every_form() -> MirProgram {
    vectors(
        &[
            (5, floats()),
            (6, lanes(Dtype::Int32, 4)),
            (7, lanes(Dtype::Float64, 4)),
            (8, lanes(Dtype::Int16, 8)),
            (9, floats()),
            (10, floats()),
            (11, lanes(Dtype::Float32, 1)),
            (12, floats()),
            (13, lanes(Dtype::Bool, 1)),
            (14, lanes(Dtype::Bool, 1)),
        ],
        vec![
            make(5, Dtype::Float32, 4, &[4]),
            cast(6, 1, Dtype::Int32, 4, None),
            cast(
                7,
                1,
                Dtype::Float64,
                4,
                Some(Const::Value(CtValue::MlirAttr("#pop.fmf<contract>".into()))),
            ),
            bitcast(8, 1, Dtype::Int16, 8),
            shuffle(9, 1, Some(5), &[0, 5, 2, 7]),
            select(10, 2, 1, 5),
            extract(11, 1, 3),
            insert(12, 1, 4, 3),
            reduce(13, 2, SimdReduction::And),
            reduce(14, 2, SimdReduction::Or),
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

/// Retype `op`'s one result as `ty`.
fn retype_result(ctx: &Context, op: Ptr<Operation>, ty: TypeHandle) {
    let result = op.deref(ctx).get_result(0);
    result.set_type(ctx, ty);
}

fn handle(ctx: &Context, ty: &Ty) -> TypeHandle {
    import_type(ctx, ty).unwrap()
}

#[test]
fn every_simd_form_round_trips() {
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
        (first::<SplatOp>(&ctx, root), Effects::PURE),
        (first::<CastOp>(&ctx, root), Effects::PURE),
        (first::<BitcastOp>(&ctx, root), Effects::PURE),
        (first::<ShuffleOp>(&ctx, root), Effects::MAY_TRAP),
        (first::<SimdSelectOp>(&ctx, root), Effects::PURE),
        (first::<ExtractElementOp>(&ctx, root), Effects::MAY_TRAP),
        (first::<InsertElementOp>(&ctx, root), Effects::MAY_TRAP),
        (first::<ReduceAndOp>(&ctx, root), Effects::PURE),
        (first::<ReduceOrOp>(&ctx, root), Effects::PURE),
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

/// A template's mask is its own expression, which crosses back.
#[test]
fn a_templates_mask_crosses() {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let params = ParamContext::detached();
    let ty = Ty::new(TyKind::PopArray {
        size: ArraySize::Known(4),
        element: Ty::index(),
    });
    let expr = params.decl_ref(ParamId::new("f", 0), "mask", MetaTy::value(ty));
    let mask = LaneMask::Attribute(expr);
    let attr = import_mask(&ctx, &mask).unwrap();
    assert_eq!(
        export_mask(&ctx, &ExportContext::from(params.clone()), &attr).unwrap(),
        mask
    );
    let known = LaneMask::Known(vec![3, 1]);
    let attr = import_mask(&ctx, &known).unwrap();
    assert_eq!(
        export_mask(&ctx, &ExportContext::from(params.clone()), &attr).unwrap(),
        known
    );
}

/// A template's mask that is a constant would cross back as a known one.
#[test]
fn a_constant_template_mask_is_refused() {
    let ctx = Context::new();
    let lanes = CtValue::PopArray {
        element: Ty::index(),
        elements: vec![CtValue::Index(0)],
    };
    let expr = ParamContext::detached().constant(lanes).unwrap();
    let error = import_mask(&ctx, &LaneMask::Attribute(expr)).unwrap_err();
    assert!(error.to_string().contains("is a constant"), "{error}");
}

/// A `simd.make` of one element per lane, which no lowering spells.
#[test]
fn a_make_of_every_lane_is_refused() {
    let program = vectors(
        &[(5, floats())],
        vec![make(5, Dtype::Float32, 4, &[4, 4, 4, 4])],
    );
    refused(&program, "builds its lanes one by one");
}

/// A one-operand `simd.shuffle`, which no lowering spells.
#[test]
fn a_one_operand_shuffle_is_refused() {
    let program = vectors(&[(5, floats())], vec![shuffle(5, 1, None, &[3, 2, 1, 0])]);
    refused(&program, "shuffles one operand");
}

/// A construction whose slots its result type does not hold, which export
/// would not give back.
#[test]
fn a_make_at_other_slots_is_refused() {
    let program = vectors(&[(5, floats())], vec![make(5, Dtype::Float64, 4, &[4])]);
    refused(&program, "names slots its result type does not hold");
}

/// SP1.
#[test]
fn a_splat_into_a_negative_size_is_refused() {
    let (ctx, module) = edited::<SplatOp>(&every_form(), |ctx, op| {
        let ty = SimdType::get(
            ctx,
            SimdWidthSlot::Known(-1),
            SimdDtypeSlot::Known(PayloadDtype(Dtype::Float32)),
        );
        retype_result(ctx, op, ty.into());
    });
    invalid(
        &ctx,
        module,
        "`pop.simd_splat` requires a non-negative size",
    );
}

/// SP2: upstream's `SIMDSizeOneOfSameDType`.
#[test]
fn a_splat_of_another_dtype_is_refused() {
    let program = vectors(
        &[(5, lanes(Dtype::Float64, 4))],
        vec![make(5, Dtype::Float64, 4, &[4])],
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`pop.simd_splat`'s scalar type");
}

/// CA1: upstream's `UnboundOrBoolOrIndexOrArithmeticSIMD`.
#[test]
fn a_cast_of_no_vector_is_refused() {
    let (ctx, module) = edited::<CastOp>(&every_form(), |ctx, op| {
        let ty = handle(ctx, &Ty::int());
        retype_result(ctx, op, ty);
    });
    invalid(&ctx, module, "`pop.cast`'s result is a `!kgen.simd`");
}

/// CA2: upstream's `CastOpInterface`.
#[test]
fn a_cast_to_another_width_is_refused() {
    let (ctx, module) = edited::<CastOp>(&every_form(), |ctx, op| {
        let ty = handle(ctx, &lanes(Dtype::Int32, 8));
        retype_result(ctx, op, ty);
    });
    invalid(&ctx, module, "are cast incompatible");
}

/// BC1: upstream's `UnboundOrBoolOrArithmeticSIMD`, whose
/// `KGENDType::isArithmetic` admits `index` lanes.
#[test]
fn a_bitcast_of_index_lanes_verifies() {
    let (ctx, module) = edited::<BitcastOp>(&every_form(), |ctx, op| {
        let ty = handle(ctx, &lanes(Dtype::Int, 2));
        retype_result(ctx, op, ty);
    });
    pliron::operation::verify_operation(module.get_operation(), &ctx).unwrap();
}

/// BC1: no address lane is arithmetic.
#[test]
fn a_bitcast_of_address_lanes_is_refused() {
    let (ctx, module) = edited::<BitcastOp>(&every_form(), |ctx, op| {
        let addresses: Ty = TyKind::KgenAddressSimd {
            width: SimdWidth::Known(2),
        }
        .into();
        let ty = handle(ctx, &addresses);
        retype_result(ctx, op, ty);
    });
    invalid(
        &ctx,
        module,
        "`pop.bitcast` reads bool, index, integral, or float lanes",
    );
}

/// BC2: upstream's verifier.
#[test]
fn a_bitcast_to_another_size_is_refused() {
    let (ctx, module) = edited::<BitcastOp>(&every_form(), |ctx, op| {
        let ty = handle(ctx, &lanes(Dtype::Float64, 4));
        retype_result(ctx, op, ty);
    });
    invalid(&ctx, module, "are cast incompatible");
}

/// SH1: upstream's `AllTypesMatch`.
#[test]
fn a_shuffle_of_two_types_is_refused() {
    let program = vectors(
        &[(5, floats())],
        vec![shuffle(5, 1, Some(4), &[0, 1, 2, 3])],
    );
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "shuffles two operands of one type");
}

/// SH2: upstream's `AttrOfType<POP_ArrayType>`.
#[test]
fn a_shuffle_without_its_mask_is_refused() {
    let (ctx, module) = edited::<ShuffleOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_MASK);
    });
    invalid(&ctx, module, "`pop.simd_shuffle` carries its `mask`");
}

/// SH3: upstream's verifier.
#[test]
fn a_shuffle_into_another_dtype_is_refused() {
    let (ctx, module) = edited::<ShuffleOp>(&every_form(), |ctx, op| {
        let ty = handle(ctx, &lanes(Dtype::Float64, 4));
        retype_result(ctx, op, ty);
    });
    invalid(
        &ctx,
        module,
        "expected result dtype to match operand dtypes",
    );
}

/// SH4.
#[test]
fn a_shuffle_into_another_width_is_refused() {
    let (ctx, module) = edited::<ShuffleOp>(&every_form(), |ctx, op| {
        let ty = handle(ctx, &lanes(Dtype::Float32, 8));
        retype_result(ctx, op, ty);
    });
    invalid(
        &ctx,
        module,
        "`pop.simd_shuffle` yields 8 lanes from a mask of 4",
    );
}

/// SH5: upstream's verifier.
#[test]
fn a_shuffle_out_of_bounds_is_refused() {
    let (ctx, module) = edited::<ShuffleOp>(&every_form(), |ctx, op| {
        let mask = import_mask(ctx, &LaneMask::Known(vec![0, 1, 2, 8])).unwrap();
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MASK.clone(), mask);
    });
    invalid(
        &ctx,
        module,
        "`pop.simd_shuffle` mask element 8 is out of bounds",
    );
}

/// SS1: upstream's `AllTypesMatch`.
#[test]
fn a_select_of_another_case_type_is_refused() {
    let program = vectors(&[(5, floats())], vec![select(5, 2, 1, 2)]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "chooses between values of its result type");
}

/// SS2: upstream's `TypesMatchWith`.
#[test]
fn a_select_of_another_width_mask_is_refused() {
    let (ctx, module) = edited::<SimdSelectOp>(&every_form(), |ctx, op| {
        let mask = op.deref(ctx).get_operand(0);
        let ty = handle(ctx, &lanes(Dtype::Bool, 8));
        mask.set_type(ctx, ty);
    });
    invalid(&ctx, module, "`pop.simd_select`'s condition is");
}

/// EE1.
#[test]
fn an_extract_of_no_vector_is_refused() {
    let program = vectors(&[(5, lanes(Dtype::Float32, 1))], vec![extract(5, 0, 3)]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`pop.simd_extractelement`'s vector is a `!kgen.simd`",
    );
}

/// EE2: upstream's `IndexScalar`.
#[test]
fn an_extract_at_another_position_is_refused() {
    let program = vectors(&[(5, lanes(Dtype::Float32, 1))], vec![extract(5, 1, 4)]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`pop.simd_extractelement`'s position is a `!kgen.scalar<index>`",
    );
}

/// EE3: upstream's `SIMDSizeOneOfSameDType`.
#[test]
fn an_extract_of_another_lane_is_refused() {
    let (ctx, module) = edited::<ExtractElementOp>(&every_form(), |ctx, op| {
        let ty = handle(ctx, &lanes(Dtype::Float64, 1));
        retype_result(ctx, op, ty);
    });
    invalid(&ctx, module, "`pop.simd_extractelement`'s result type");
}

/// IE1: upstream's `AllTypesMatch`.
#[test]
fn an_insert_into_another_type_is_refused() {
    let (ctx, module) = edited::<InsertElementOp>(&every_form(), |ctx, op| {
        let ty = handle(ctx, &lanes(Dtype::Float32, 8));
        retype_result(ctx, op, ty);
    });
    invalid(&ctx, module, "yields its vector's type");
}

/// IE2: upstream's `SIMDSizeOneOfSameDType`.
#[test]
fn an_insert_of_another_lane_is_refused() {
    let program = vectors(&[(5, floats())], vec![insert(5, 1, 3, 3)]);
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "`pop.simd_insertelement`'s value type");
}

/// IE3: upstream's `IndexScalar`.
#[test]
fn an_insert_at_another_position_is_refused() {
    let program = vectors(&[(5, floats())], vec![insert(5, 1, 4, 4)]);
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`pop.simd_insertelement`'s position is a `!kgen.scalar<index>`",
    );
}

/// RD1: upstream's description.
#[test]
fn a_reduction_of_float_lanes_is_refused() {
    let program = vectors(
        &[(5, lanes(Dtype::Float32, 1))],
        vec![reduce(5, 1, SimdReduction::And)],
    );
    let (ctx, module) = module(&program);
    invalid(
        &ctx,
        module,
        "`pop.simd_reduce_and` reduces bool or integral lanes",
    );
}

/// RD2: upstream's `SIMDSizeOneOfSameDType`.
#[test]
fn a_reduction_into_another_lane_is_refused() {
    let (ctx, module) = edited::<ReduceOrOp>(&every_form(), |ctx, op| {
        let ty = handle(ctx, &lanes(Dtype::Bool, 4));
        retype_result(ctx, op, ty);
    });
    invalid(&ctx, module, "`pop.simd_reduce_or`'s result type");
}
