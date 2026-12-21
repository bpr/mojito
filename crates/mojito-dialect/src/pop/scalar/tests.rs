//! The scalar ops: a hand-built MIR body MIR's verifier accepts
//! round-trips with every scalar form, each op declares its effects, each
//! malformed op is refused with its diagnostic, and the forms no op takes
//! are refused on import.

use pliron::context::{Context, Ptr};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use mojito_ast::ast::{Dtype, InfixOp, PrefixOp};
use mojito_ir::effects::Effects;
use mojito_ir::{Const, ErrorSlot, Raises, Reg};
use mojito_mir::mir::{MirInstr, MirProgram, MirTerm};
use mojito_types::ct::{CtValue, ScalarConversion};
use mojito_types::mlir::PopOp;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    AddressSpaceSlot, Ty, TyKind, kgen_simd_ty, static_string_address_ty, storage_ty,
};

use super::{
    ATTR_KEY_PRED, AbsOp, AddOp, CeilOp, CmpOp, DivOp, FloorDivOp, FloorOp, FmaOp, MaxOp, MinOp,
    MulOp, NegOp, RemOp, RoundOp, ScalarEffects, SelectOp, ShlOp, ShrOp, SimdAndOp, SimdOrOp,
    SimdXorOp, SubOp, TruncOp, fastmath, set_fastmath,
};
use crate::effects::{op_effects, would_be_trivially_dead};
use crate::hlcf::interfaces::op_name;
use crate::index::{
    AddOp as IndexAddOp, AndOp as IndexAndOp, CmpOp as IndexCmpOp, DivSOp as IndexDivSOp,
    MulOp as IndexMulOp, ShrSOp as IndexShrSOp, SubOp as IndexSubOp,
};
use crate::kgen::call::tests::{
    body, crosses, effects_cross, first, invalid, module, program, refused,
};
use crate::mojito::call::OptionalBound;
use crate::mojito::scalar::{
    ATTR_KEY_MOJITO_OPERATOR_CALL, NotOp, OperatorCallAttr, OperatorCallOp, ScalarTruthOp,
};

fn float() -> Ty {
    kgen_simd_ty(Dtype::Float64, 1)
}

fn int_storage() -> Ty {
    storage_ty(&Ty::int())
}

fn bool_lanes() -> Ty {
    kgen_simd_ty(Dtype::Bool, 1)
}

fn address(element: Ty) -> Ty {
    Ty::kgen_pointer(element, AddressSpaceSlot::Known(0))
}

fn flags() -> Const {
    Const::Value(CtValue::MlirAttr("#pop.fmf<contract>".into()))
}

fn binary(op: InfixOp, dest: u32, a: u32, b: u32) -> MirInstr {
    MirInstr::BinOp {
        op,
        dest: Reg(dest),
        a: Reg(a),
        b: Reg(b),
        resolved: None,
        raises: None,
        refined_bound: None,
        fastmath: None,
    }
}

fn with_flags(instruction: MirInstr) -> MirInstr {
    match instruction {
        MirInstr::BinOp {
            op,
            dest,
            a,
            b,
            resolved,
            raises,
            refined_bound,
            ..
        } => MirInstr::BinOp {
            op,
            dest,
            a,
            b,
            resolved,
            raises,
            refined_bound,
            fastmath: Some(flags()),
        },
        MirInstr::Pop {
            dest, op, operands, ..
        } => MirInstr::Pop {
            dest,
            op,
            operands,
            fastmath: Some(flags()),
        },
        other => other,
    }
}

fn unary(op: PrefixOp, dest: u32, a: u32) -> MirInstr {
    MirInstr::UnOp {
        op,
        dest: Reg(dest),
        a: Reg(a),
        raises: None,
    }
}

fn pop(op: PopOp, dest: u32, operands: &[u32]) -> MirInstr {
    MirInstr::Pop {
        dest: Reg(dest),
        op,
        operands: operands.iter().map(|reg| Reg(*reg)).collect(),
        fastmath: None,
    }
}

fn cast(dest: u32, value: u32) -> MirInstr {
    MirInstr::BuiltinCast {
        dest: Reg(dest),
        value: Reg(value),
    }
}

fn truth(dest: u32, value: u32, target: ScalarConversion) -> MirInstr {
    MirInstr::ScalarCast {
        dest: Reg(dest),
        value: Reg(value),
        target,
    }
}

fn select(dest: u32, condition: u32, on_true: u32, on_false: u32) -> MirInstr {
    MirInstr::Select {
        dest: Reg(dest),
        condition: Reg(condition),
        on_true: Reg(on_true),
        on_false: Reg(on_false),
    }
}

/// `f(%r0: Int, %r1, %r2: scalar<float64>, %r3, %r4: index, %r5: Bool,
/// %r6: !kgen.string, %r7: !kgen.pointer scalar<int>, %r8: !kgen.dtype,
/// %r9: scalar<int>, %r10: scalar<bool>, %r11: i1, %r12: ui8) -> Int`
/// over `defined`, holding `instrs`, returning `%r0`.
fn scalars(defined: &[(u32, Ty)], instrs: Vec<MirInstr>) -> MirProgram {
    program(
        body(
            &[
                (0, Ty::int()),
                (1, float()),
                (2, float()),
                (3, Ty::index()),
                (4, Ty::index()),
                (5, Ty::bool()),
                (6, Ty::new(TyKind::KgenString)),
                (7, address(int_storage())),
                (8, Ty::kgen_dtype()),
                (9, int_storage()),
                (10, bool_lanes()),
                (11, Ty::i1()),
                (12, Ty::ui8()),
            ],
            defined,
            instrs,
            MirTerm::Return(Some(Reg(0))),
        ),
        Vec::new(),
    )
}

/// Build an op over operands and a result type, as each lane or `index`
/// op's constructor does.
type Build = fn(&mut Context, Vec<Value>, TypeHandle) -> Ptr<Operation>;

/// The [`Build`] of the lane op `$op`.
macro_rules! lane_build {
    ($op:ident) => {
        |ctx: &mut Context, operands: Vec<Value>, ty: TypeHandle| {
            $op::new(ctx, operands, ty).get_operation()
        }
    };
}

/// The [`Build`] of the binary `index` op `$op`.
macro_rules! index_build {
    ($op:ident) => {
        |ctx: &mut Context, operands: Vec<Value>, ty: TypeHandle| {
            $op::new(ctx, operands[0], operands[1], ty).get_operation()
        }
    };
}

/// One malformed `instruction` defining `%r20` of `ty`.
fn one(ty: Ty, instruction: MirInstr) -> MirProgram {
    scalars(&[(20, ty)], vec![instruction])
}

/// Every scalar form: each operator over lanes, over `index`, and over the
/// `Bool` struct, a resolved operator, each `pop` op, both builtin casts,
/// a select, and the truth tests of an `Int`, a `!kgen.simd` lane, and a
/// `Bool`.
fn every_form() -> MirProgram {
    let resolved = MirInstr::BinOp {
        op: InfixOp::Lt,
        dest: Reg(40),
        a: Reg(0),
        b: Reg(0),
        resolved: Some(SymbolRef::new("__lt__")),
        raises: None,
        refined_bound: None,
        fastmath: None,
    };
    scalars(
        &[
            (20, float()),
            (21, float()),
            (22, float()),
            (23, float()),
            (24, float()),
            (25, bool_lanes()),
            (26, Ty::bool()),
            (27, int_storage()),
            (28, int_storage()),
            (29, int_storage()),
            (30, int_storage()),
            (31, int_storage()),
            (32, Ty::index()),
            (33, Ty::index()),
            (34, Ty::index()),
            (35, Ty::index()),
            (36, Ty::index()),
            (37, Ty::index()),
            (38, Ty::i1()),
            (39, Ty::i1()),
            (40, Ty::bool()),
            (41, float()),
            (42, Ty::bool()),
            (43, float()),
            (44, float()),
            (45, float()),
            (46, float()),
            (47, float()),
            (48, float()),
            (49, float()),
            (50, float()),
            (51, float()),
            (52, int_storage()),
            (53, static_string_address_ty()),
            (54, Ty::ui8()),
            (55, Ty::kgen_dtype()),
            (56, int_storage()),
            (57, address(int_storage())),
            (58, Ty::index()),
            (59, bool_lanes()),
            (60, kgen_simd_ty(Dtype::UInt8, 1)),
            (61, float()),
            (62, Ty::i1()),
            (63, Ty::bool()),
            (64, Ty::bool()),
            (65, Ty::bool()),
        ],
        vec![
            with_flags(binary(InfixOp::Add, 20, 1, 2)),
            binary(InfixOp::Sub, 21, 1, 2),
            binary(InfixOp::Mul, 22, 1, 2),
            binary(InfixOp::Div, 23, 1, 2),
            binary(InfixOp::FloorDiv, 24, 1, 2),
            binary(InfixOp::Lt, 25, 1, 2),
            binary(InfixOp::Eq, 26, 5, 5),
            binary(InfixOp::Shl, 27, 9, 9),
            binary(InfixOp::Shr, 28, 9, 9),
            binary(InfixOp::BitAnd, 29, 9, 9),
            binary(InfixOp::BitOr, 30, 9, 9),
            binary(InfixOp::BitXor, 31, 9, 9),
            binary(InfixOp::Add, 32, 3, 4),
            binary(InfixOp::Sub, 33, 3, 4),
            binary(InfixOp::Mul, 34, 3, 4),
            binary(InfixOp::Div, 35, 3, 4),
            binary(InfixOp::BitAnd, 36, 3, 4),
            binary(InfixOp::Shr, 37, 3, 4),
            binary(InfixOp::Lt, 38, 3, 4),
            pop(PopOp::Ult, 39, &[3, 4]),
            resolved,
            unary(PrefixOp::Neg, 41, 1),
            unary(PrefixOp::Not, 42, 5),
            pop(PopOp::Rem, 43, &[1, 2]),
            pop(PopOp::Abs, 44, &[1]),
            pop(PopOp::Round, 45, &[1]),
            pop(PopOp::Floor, 46, &[1]),
            pop(PopOp::Ceil, 47, &[1]),
            pop(PopOp::Trunc, 48, &[1]),
            with_flags(pop(PopOp::Fma, 49, &[1, 2, 2])),
            pop(PopOp::Max, 50, &[1, 2]),
            pop(PopOp::Min, 51, &[1, 2]),
            pop(PopOp::StringSize, 52, &[6]),
            pop(PopOp::StringAddress, 53, &[6]),
            pop(PopOp::DtypeToUi8, 54, &[8]),
            pop(PopOp::DtypeFromUi8, 55, &[12]),
            pop(PopOp::PointerToIndex, 56, &[7]),
            pop(PopOp::Offset, 57, &[7, 9]),
            cast(58, 9),
            cast(59, 11),
            cast(60, 12),
            select(61, 10, 1, 2),
            cast(62, 10),
            truth(63, 0, ScalarConversion::Bool),
            truth(64, 1, ScalarConversion::Bool),
            truth(65, 5, ScalarConversion::Bool),
        ],
    )
}

/// The first op of `T` in `program` imported, with `edit` applied to it.
fn edited<T: Op>(
    program: &MirProgram,
    edit: impl FnOnce(&mut Context, Ptr<Operation>),
) -> (Context, pliron::builtin::ops::ModuleOp) {
    let (mut ctx, imported) = module(program);
    let op = first::<T>(&ctx, imported.get_operation()).unwrap();
    edit(&mut ctx, op);
    (ctx, imported)
}

#[test]
fn every_scalar_form_round_trips() {
    crosses(&every_form());
    effects_cross(&every_form());
}

/// A division or remainder may trap, a resolved operator may do anything,
/// and every other op is pure; only the resolved operator is kept when
/// nothing reads it. A truth test declares no effects, as MIR's
/// `scalar.cast` has no core row, and is dead when nothing reads it.
#[test]
fn each_op_declares_its_effects() {
    let (ctx, imported) = module(&every_form());
    let root = imported.get_operation();
    let declared = |op: Option<Ptr<Operation>>| {
        let op = Operation::get_op_dyn(op.unwrap(), &ctx);
        let effects = pliron::op::op_cast::<dyn ScalarEffects>(op.as_ref())
            .expect("a scalar op")
            .effects();
        let side = pliron::op::op_cast::<dyn SideEffects>(op.as_ref())
            .expect("a dead-code answer")
            .has_side_effects(&ctx);
        (effects, side)
    };
    assert_eq!(declared(first::<AddOp>(&ctx, root)), (Effects::PURE, false));
    assert_eq!(
        declared(first::<DivOp>(&ctx, root)),
        (Effects::MAY_TRAP, false)
    );
    assert_eq!(
        declared(first::<RemOp>(&ctx, root)),
        (Effects::MAY_TRAP, false)
    );
    assert_eq!(
        declared(first::<IndexDivSOp>(&ctx, root)),
        (Effects::MAY_TRAP, false)
    );
    for pure in [
        first::<CmpOp>(&ctx, root),
        first::<IndexAddOp>(&ctx, root),
        first::<IndexCmpOp>(&ctx, root),
        first::<SelectOp>(&ctx, root),
        first::<NotOp>(&ctx, root),
    ] {
        assert_eq!(declared(pure), (Effects::PURE, false));
    }
    assert_eq!(
        declared(first::<OperatorCallOp>(&ctx, root)),
        (Effects::ANY, true)
    );
    let truth = first::<ScalarTruthOp>(&ctx, root).unwrap();
    assert_eq!(op_effects(&ctx, truth), Effects::ANY);
    assert!(would_be_trivially_dead(&ctx, truth));
}

/// N1: upstream's `SameOperandsAndResultType`.
#[test]
fn a_lane_op_over_mixed_types_is_refused() {
    let (ctx, imported) = module(&one(float(), binary(InfixOp::Add, 20, 1, 9)));
    invalid(&ctx, imported, "different");
}

/// N2, for each lane op: one over `Bool` operands, placed before the
/// `pop.add` the import builds, is refused naming itself.
#[test]
fn a_lane_op_over_no_lanes_is_refused() {
    let lane_ops: [(usize, Build); 20] = [
        (2, lane_build!(AddOp)),
        (2, lane_build!(SubOp)),
        (2, lane_build!(MulOp)),
        (2, lane_build!(DivOp)),
        (2, lane_build!(FloorDivOp)),
        (2, lane_build!(RemOp)),
        (2, lane_build!(MaxOp)),
        (2, lane_build!(MinOp)),
        (2, lane_build!(ShlOp)),
        (2, lane_build!(ShrOp)),
        (2, lane_build!(SimdAndOp)),
        (2, lane_build!(SimdOrOp)),
        (2, lane_build!(SimdXorOp)),
        (3, lane_build!(FmaOp)),
        (1, lane_build!(NegOp)),
        (1, lane_build!(AbsOp)),
        (1, lane_build!(RoundOp)),
        (1, lane_build!(FloorOp)),
        (1, lane_build!(CeilOp)),
        (1, lane_build!(TruncOp)),
    ];
    for (arity, build) in lane_ops {
        let (mut ctx, imported) = module(&one(Ty::bool(), binary(InfixOp::Add, 20, 5, 5)));
        let add = first::<AddOp>(&ctx, imported.get_operation()).unwrap();
        let (operand, ty) = {
            let add = add.deref(&ctx);
            (add.get_operand(0), add.get_result(0).get_type(&ctx))
        };
        let op = build(&mut ctx, vec![operand; arity], ty);
        op.insert_before(&ctx, add);
        let name = op_name(&ctx, op);
        invalid(
            &ctx,
            imported,
            &format!("`{name}` computes `!kgen.simd` lanes, not"),
        );
    }
}

/// N3: upstream's type constraint on the lanes.
#[test]
fn a_shift_of_float_lanes_is_refused() {
    let (ctx, imported) = module(&one(float(), binary(InfixOp::Shl, 20, 1, 2)));
    invalid(&ctx, imported, "`pop.shl`'s lanes are");
}

/// N4.
#[test]
fn fast_math_flags_on_a_floor_division_are_refused() {
    let (ctx, imported) = module(&every_form());
    let root = imported.get_operation();
    let flags = fastmath(&ctx, first::<AddOp>(&ctx, root).unwrap()).unwrap();
    set_fastmath(&ctx, first::<FloorDivOp>(&ctx, root).unwrap(), flags);
    invalid(&ctx, imported, "`pop.floordiv` takes no `fastmathFlags`");
}

/// K1.
#[test]
fn a_compare_without_its_predicate_is_refused() {
    let (ctx, imported) = edited::<CmpOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_PRED);
    });
    invalid(&ctx, imported, "`pop.cmp` carries its `pred`");
}

/// K2.
#[test]
fn a_compare_of_no_lanes_is_refused() {
    let (ctx, imported) = module(&one(bool_lanes(), binary(InfixOp::Lt, 20, 7, 7)));
    invalid(&ctx, imported, "`pop.cmp` compares `!kgen.simd` lanes, not");
}

/// K3.
#[test]
fn a_compare_into_no_bool_lanes_is_refused() {
    let (ctx, imported) = module(&one(float(), binary(InfixOp::Lt, 20, 1, 2)));
    invalid(&ctx, imported, "yields its width's `bool` lanes");
}

/// SL1.
#[test]
fn a_select_on_no_bool_is_refused() {
    let (ctx, imported) = module(&one(float(), select(20, 1, 1, 2)));
    invalid(
        &ctx,
        imported,
        "`pop.select`'s condition is a `!kgen.scalar<bool>`",
    );
}

/// SL2: upstream's `AllTypesMatch`.
#[test]
fn a_select_between_types_is_refused() {
    let (ctx, imported) = module(&one(float(), select(20, 10, 1, 9)));
    invalid(&ctx, imported, "chooses between values of its result type");
}

/// CB1.
#[test]
fn a_cast_to_another_builtin_is_refused() {
    let (ctx, imported) = module(&one(Ty::i1(), cast(20, 9)));
    invalid(
        &ctx,
        imported,
        "`pop.cast_to_builtin` pairs a `!kgen.scalar`",
    );
}

/// CB2.
#[test]
fn a_cast_from_another_builtin_is_refused() {
    let (ctx, imported) = module(&one(int_storage(), cast(20, 11)));
    invalid(
        &ctx,
        imported,
        "`pop.cast_from_builtin` pairs a `!kgen.scalar`",
    );
}

/// ST1.
#[test]
fn a_string_size_of_another_type_is_refused() {
    let (ctx, imported) = module(&one(Ty::index(), pop(PopOp::StringSize, 20, &[6])));
    invalid(
        &ctx,
        imported,
        "`pop.string_size` yields a `!kgen.scalar<index>`",
    );
    let (ctx, imported) = module(&one(int_storage(), pop(PopOp::StringSize, 20, &[9])));
    invalid(&ctx, imported, "`pop.string_size` reads a `!kgen.string`");
}

/// ST2.
#[test]
fn a_string_address_of_no_byte_is_refused() {
    let (ctx, imported) = module(&one(
        address(int_storage()),
        pop(PopOp::StringAddress, 20, &[6]),
    ));
    invalid(&ctx, imported, "yields the address of a byte");
    let (ctx, imported) = module(&one(
        static_string_address_ty(),
        pop(PopOp::StringAddress, 20, &[9]),
    ));
    invalid(
        &ctx,
        imported,
        "`pop.string_address` reads a `!kgen.string`",
    );
}

/// DT1.
#[test]
fn a_dtype_code_of_no_dtype_is_refused() {
    let (ctx, imported) = module(&one(Ty::ui8(), pop(PopOp::DtypeToUi8, 20, &[12])));
    invalid(&ctx, imported, "`pop.dtype_to_ui8` reads a `!kgen.dtype`");
}

/// DT2.
#[test]
fn a_dtype_of_a_code_into_another_type_is_refused() {
    let (ctx, imported) = module(&one(Ty::ui8(), pop(PopOp::DtypeFromUi8, 20, &[12])));
    invalid(
        &ctx,
        imported,
        "`pop.dtype_from_ui8` yields a `!kgen.dtype`",
    );
}

/// PI1.
#[test]
fn a_pointer_index_of_no_pointer_is_refused() {
    let (ctx, imported) = module(&one(int_storage(), pop(PopOp::PointerToIndex, 20, &[9])));
    invalid(
        &ctx,
        imported,
        "`pop.pointer_to_index` reads a `!kgen.pointer`",
    );
    let (ctx, imported) = module(&one(Ty::index(), pop(PopOp::PointerToIndex, 20, &[7])));
    invalid(
        &ctx,
        imported,
        "`pop.pointer_to_index` yields a `!kgen.scalar<index>`",
    );
}

/// OF1.
#[test]
fn an_offset_of_no_pointer_is_refused() {
    let (ctx, imported) = module(&one(int_storage(), pop(PopOp::Offset, 20, &[9, 9])));
    invalid(&ctx, imported, "`pop.offset` moves a `!kgen.pointer`");
}

/// OF2.
#[test]
fn an_offset_by_no_index_scalar_is_refused() {
    let (ctx, imported) = module(&one(
        address(int_storage()),
        pop(PopOp::Offset, 20, &[7, 3]),
    ));
    invalid(
        &ctx,
        imported,
        "`pop.offset`'s index is a `!kgen.scalar<index>`",
    );
}

/// OF3: upstream's `AllTypesMatch`.
#[test]
fn an_offset_into_another_pointer_is_refused() {
    let (ctx, imported) = module(&one(address(float()), pop(PopOp::Offset, 20, &[7, 9])));
    invalid(&ctx, imported, "`pop.offset` yields its pointer's type");
}

/// IX1, for each `index` op: one over the lanes of the first `pop.add`,
/// placed after it, is refused naming itself.
#[test]
fn an_index_op_over_no_index_is_refused() {
    let index_ops: [Build; 6] = [
        index_build!(IndexAddOp),
        index_build!(IndexSubOp),
        index_build!(IndexMulOp),
        index_build!(IndexDivSOp),
        index_build!(IndexAndOp),
        index_build!(IndexShrSOp),
    ];
    for build in index_ops {
        let (mut ctx, imported) = module(&every_form());
        let add = first::<AddOp>(&ctx, imported.get_operation()).unwrap();
        let (lhs, rhs, ty) = {
            let add = add.deref(&ctx);
            (
                add.get_operand(0),
                add.get_operand(1),
                add.get_result(0).get_type(&ctx),
            )
        };
        let op = build(&mut ctx, vec![lhs, rhs], ty);
        op.insert_after(&ctx, add);
        let name = op_name(&ctx, op);
        invalid(
            &ctx,
            imported,
            &format!("`{name}` computes an `index`, not"),
        );
    }
}

/// IC1.
#[test]
fn an_index_compare_without_its_predicate_is_refused() {
    let (ctx, imported) = edited::<IndexCmpOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_PRED);
    });
    invalid(&ctx, imported, "`index.cmp` carries its `pred`");
}

/// IC2.
#[test]
fn an_index_compare_of_no_index_is_refused() {
    let (ctx, imported) = module(&one(Ty::i1(), pop(PopOp::Ult, 20, &[9, 9])));
    invalid(&ctx, imported, "`index.cmp` compares `index` operands");
}

/// IC3.
#[test]
fn an_index_compare_into_no_i1_is_refused() {
    let (ctx, imported) = module(&one(Ty::index(), binary(InfixOp::Lt, 20, 3, 4)));
    invalid(&ctx, imported, "`index.cmp` yields an `i1`");
}

/// NT1.
#[test]
fn a_not_of_no_condition_is_refused() {
    let (ctx, imported) = module(&one(float(), unary(PrefixOp::Not, 20, 1)));
    invalid(&ctx, imported, "`mojito.not` negates a condition");
}

/// TR1.
#[test]
fn a_truth_test_yielding_no_bool_is_refused() {
    let (ctx, imported) = module(&one(Ty::int(), truth(20, 1, ScalarConversion::Bool)));
    invalid(&ctx, imported, "`mojito.scalar_truth` yields a `Bool`, not");
}

/// A `scalar.cast` to any type but `Bool`, which MIR lowering never emits,
/// is refused on import.
#[test]
fn a_scalar_cast_to_no_bool_is_refused_on_import() {
    refused(
        &one(Ty::int(), truth(20, 1, ScalarConversion::Int)),
        "`scalar.cast` converts to `Int`",
    );
}

/// OC1.
#[test]
fn an_operator_call_without_its_operator_is_refused() {
    let (ctx, imported) = edited::<OperatorCallOp>(&every_form(), |ctx, op| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_MOJITO_OPERATOR_CALL);
    });
    invalid(
        &ctx,
        imported,
        "`mojito.operator_call` carries its `mojito_operator_call`",
    );
    let (ctx, imported) = edited::<OperatorCallOp>(&every_form(), |ctx, op| {
        let gap = OperatorCallAttr {
            operator: "??".to_string(),
            resolved: "__lt__".to_string(),
            refined_bound: OptionalBound::import(None),
        };
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_MOJITO_OPERATOR_CALL.clone(), gap);
    });
    invalid(
        &ctx,
        imported,
        "names a binary operator and its resolved method",
    );
}

/// A raising operator, which the corpus never spells, is refused on
/// import.
#[test]
fn a_raising_operator_is_refused_on_import() {
    let raising = MirInstr::BinOp {
        op: InfixOp::Lt,
        dest: Reg(20),
        a: Reg(0),
        b: Reg(0),
        resolved: Some(SymbolRef::new("__lt__")),
        raises: Some(Raises {
            ty: Ty::int(),
            flag: Reg(5),
            error: ErrorSlot::Address(Reg(7)),
        }),
        refined_bound: None,
        fastmath: None,
    };
    refused(&one(Ty::bool(), raising), "`binary <` raises");
}

/// `pop div`, which no lowering spells, is refused on import.
#[test]
fn a_pop_division_is_refused_on_import() {
    refused(
        &one(float(), pop(PopOp::Div, 20, &[1, 2])),
        "`pop div` is `binary /`",
    );
}

/// Fast-math flags only `pop.add`, `pop.sub`, `pop.mul`, and `pop.fma`
/// take are refused on import elsewhere.
#[test]
fn misplaced_fast_math_flags_are_refused_on_import() {
    refused(
        &one(float(), with_flags(pop(PopOp::Rem, 20, &[1, 2]))),
        "`pop rem` carries fast-math flags",
    );
    refused(
        &one(float(), with_flags(binary(InfixOp::FloorDiv, 20, 1, 2))),
        "has no `pop` op taking its operands and flags",
    );
}

/// An operator no op computes is refused on import.
#[test]
fn an_inversion_is_refused_on_import() {
    refused(
        &one(int_storage(), unary(PrefixOp::Invert, 20, 9)),
        "has no `pop` op",
    );
}
