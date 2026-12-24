//! The foreign calls: a hand-built MIR body MIR's verifier accepts
//! round-trips with every external and intrinsic call form, each op
//! declares its effects, and each malformed op is refused with its
//! diagnostic.

use pliron::builtin::attributes::IntegerAttr;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::opts::dce::SideEffects;

use mojito_ir::effects::Effects;
use mojito_ir::{Const, Reg};
use mojito_mir::mir::{MirInstr, MirProgram, MirTerm};
use mojito_types::ct::CtValue;
use mojito_types::origin::{Mutability, Origin};
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind};

use super::{
    ATTR_KEY_EXPAND_PACK_OPERAND_IDX, ATTR_KEY_FUNC, ATTR_KEY_HAS_SIDE_EFFECTS, ATTR_KEY_INTRIN,
    CallLlvmIntrinsicOp, ExternalCallOp,
};
use crate::effects::MemoryEffectsInterface;
use crate::kgen::call::tests::{body, crosses, effects_cross, first, invalid, module, program};
use crate::pop::memory::index_attr;

fn pair() -> Ty {
    Ty::new(TyKind::Tuple(vec![Ty::int(), Ty::int()]))
}

fn intrinsic(
    dest: Option<u32>,
    name: Const,
    has_side_effect: Const,
    args: &[u32],
    spread: Option<usize>,
) -> MirInstr {
    MirInstr::CallLlvmIntrinsic {
        dest: dest.map(Reg),
        intrinsic: name,
        has_side_effect,
        args: args.iter().map(|reg| Reg(*reg)).collect(),
        spread,
    }
}

fn pointer() -> Ty {
    Ty::pointer(
        Ty::int(),
        Origin::Untracked { mutable: true },
        &Mutability::Mutable,
        AddressSpaceSlot::GENERIC,
    )
}

fn named(name: &str) -> Const {
    Const::Value(CtValue::KgenString(name.into()))
}

/// `f(%r0: Int, %r1: (Int, Int), %r3: Pointer[Int]) -> Int` holding every external and
/// intrinsic call form, returning `%r0`: a call with a result and a
/// `void` one, an intrinsic call with a result under a closed flag, one
/// spreading a pack, and one yielding nothing under a flag MIR spells as
/// `Const::Bool`.
fn every_form() -> MirProgram {
    program(
        body(
            &[(0, Ty::int()), (1, pair()), (3, pointer())],
            &[(2, Ty::int()), (4, Ty::int()), (5, Ty::int())],
            vec![
                MirInstr::ExternalCall {
                    dest: Some(Reg(2)),
                    symbol: "close".into(),
                    args: vec![Reg(0)],
                },
                MirInstr::ExternalCall {
                    dest: None,
                    symbol: "mjrt_free".into(),
                    args: vec![Reg(3)],
                },
                intrinsic(
                    Some(4),
                    named("llvm.ctpop"),
                    Const::Value(CtValue::Bool(false)),
                    &[0],
                    None,
                ),
                intrinsic(
                    Some(5),
                    named("llvm.umax"),
                    Const::Value(CtValue::Bool(false)),
                    &[1],
                    Some(0),
                ),
                intrinsic(None, named("llvm.donothing"), Const::Bool(true), &[], None),
            ],
            MirTerm::Return(Some(Reg(0))),
        ),
        Vec::new(),
    )
}

/// The first op of `T` in the imported [`every_form`], with `edit`
/// applied to it.
fn edited<T: Op>(
    edit: impl FnOnce(&mut Context, Ptr<Operation>),
) -> (Context, pliron::builtin::ops::ModuleOp) {
    let (mut ctx, module) = module(&every_form());
    let op = first::<T>(&ctx, module.get_operation()).unwrap();
    edit(&mut ctx, op);
    (ctx, module)
}

#[test]
fn every_foreign_call_form_round_trips() {
    crosses(&every_form());
    effects_cross(&every_form());
}

/// A call that yields nothing has no destination in MIR and no result
/// in the dialect, as upstream's op with `_type=None` has none.
#[test]
fn a_call_yielding_nothing_has_no_result() {
    let (ctx, module) = module(&every_form());
    let mut ops = Vec::new();
    collect(&ctx, module.get_operation(), &mut ops);
    let results: Vec<_> = ops
        .iter()
        .filter(|op| {
            Operation::is_op::<ExternalCallOp>(**op, &ctx)
                || Operation::is_op::<CallLlvmIntrinsicOp>(**op, &ctx)
        })
        .map(|op| op.deref(&ctx).get_num_results())
        .collect();
    assert_eq!(results, [1, 0, 1, 1, 0]);
}

/// An external call declares MIR's `external_call` row's effects; an
/// intrinsic call may only trap under a closed false flag, and is kept
/// only under another.
#[test]
fn each_op_declares_its_effects() {
    let (ctx, module) = module(&every_form());
    let root = module.get_operation();
    let call = Operation::get_op_dyn(first::<ExternalCallOp>(&ctx, root).unwrap(), &ctx);
    let declared = pliron::op::op_cast::<dyn MemoryEffectsInterface>(call.as_ref())
        .expect("an op with a core row")
        .effects();
    assert_eq!(declared, Effects::ANY);
    let mut ops = Vec::new();
    collect(&ctx, root, &mut ops);
    let intrinsics: Vec<_> = ops
        .into_iter()
        .filter_map(|op| Operation::get_op::<CallLlvmIntrinsicOp>(op, &ctx))
        .map(|op| {
            let side = pliron::op::op_cast::<dyn SideEffects>(&op as &dyn Op)
                .expect("a dead-code answer")
                .has_side_effects(&ctx);
            (op.effects(&ctx), side)
        })
        .collect();
    assert_eq!(
        intrinsics,
        [
            (Effects::MAY_TRAP, false),
            (Effects::MAY_TRAP, false),
            (Effects::ANY, true)
        ]
    );
}

/// EC1: upstream's `AttrOfType<KGEN_StringType>` callee.
#[test]
fn an_external_call_without_its_callee_is_refused() {
    let (ctx, module) = edited::<ExternalCallOp>(|ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_FUNC);
    });
    invalid(&ctx, module, "`pop.external_call` names its callee");
}

/// EC2: upstream's `Optional<AnyType>` result.
#[test]
fn an_external_call_of_two_results_is_refused() {
    let (mut ctx, module) = module(&every_form());
    let int = crate::types::import_type(&ctx, &Ty::int()).unwrap();
    let symbol = "close";
    let op = ExternalCallOp::new(&mut ctx, symbol, Vec::new(), vec![int, int]).unwrap();
    let anchor = first::<ExternalCallOp>(&ctx, module.get_operation()).unwrap();
    op.get_operation().insert_before(&ctx, anchor);
    invalid(
        &ctx,
        module,
        "`pop.external_call` yields at most one result",
    );
}

/// A name and a flag set back on a call, as the elaborator closes a
/// parametric one, read back as set, and the call still verifies: a
/// closed `Bool` flag is the `i1` attribute.
#[test]
fn an_intrinsic_calls_name_and_flag_are_set_back() {
    let (mut ctx, module) = module(&every_form());
    let call = first::<CallLlvmIntrinsicOp>(&ctx, module.get_operation())
        .and_then(|op| Operation::get_op::<CallLlvmIntrinsicOp>(op, &ctx))
        .unwrap();
    call.set_intrinsic(&ctx, &named("llvm.cttz")).unwrap();
    call.set_side_effect(&ctx, &Const::Value(CtValue::Bool(true)))
        .unwrap();
    let params = crate::types::ExportContext::default();
    let name = call.intrinsic(&ctx).unwrap();
    let exported = crate::kgen::constant::export_constant(&ctx, &params, &name).unwrap();
    assert_eq!(
        exported.llvm_intrinsic(),
        named("llvm.cttz").llvm_intrinsic()
    );
    assert!(exported.llvm_intrinsic().is_some());
    assert_eq!(call.known_side_effect(&ctx), Some(true));
    pliron::operation::verify_operation(module.get_operation(), &mut ctx).unwrap();
}

/// A flag closed as a constant expression, as a splice binding std's
/// `llvm_intrinsic` leaves it, declares no side effect when false, so the
/// call yielding nothing is dead, as MIR's `would_be_trivially_dead` finds
/// it; MIR's spelling of the flag still crosses back.
#[test]
fn an_intrinsic_call_under_a_closed_false_expression_is_dead() {
    let (ctx, module) = module(&every_form());
    let root = module.get_operation();
    let mut ops = Vec::new();
    collect(&ctx, root, &mut ops);
    let call = ops
        .into_iter()
        .filter_map(|op| Operation::get_op::<CallLlvmIntrinsicOp>(op, &ctx))
        .last()
        .unwrap();
    assert!(!crate::effects::would_be_trivially_dead(
        &ctx,
        call.get_operation()
    ));
    call.set_side_effect(&ctx, &Const::Bool(false)).unwrap();
    assert_eq!(call.known_side_effect(&ctx), Some(false));
    assert!(crate::effects::would_be_trivially_dead(
        &ctx,
        call.get_operation()
    ));
    let params = crate::types::ExportContext::default();
    assert_eq!(
        call.has_side_effect(&ctx, &params).unwrap(),
        Const::Bool(false)
    );
}

/// LI1: upstream's `AttrOfType<KGEN_StringType>` name.
#[test]
fn an_intrinsic_call_without_its_name_is_refused() {
    let (ctx, module) = edited::<CallLlvmIntrinsicOp>(|ctx, op| {
        op.deref_mut(ctx).attributes.0.remove(&ATTR_KEY_INTRIN);
    });
    invalid(&ctx, module, "names its intrinsic by a `!kgen.string`");
}

/// LI2: upstream's `AttrOfType<I1>` flag.
#[test]
fn an_intrinsic_call_without_its_flag_is_refused() {
    let (ctx, module) = edited::<CallLlvmIntrinsicOp>(|ctx, op| {
        op.deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_HAS_SIDE_EFFECTS);
    });
    invalid(&ctx, module, "carries its `hasSideEffects`");
}

/// LI3: upstream's `verifyPackOperand`.
#[test]
fn an_intrinsic_call_spreading_past_its_operands_is_refused() {
    let (ctx, module) = edited::<CallLlvmIntrinsicOp>(|ctx, op| {
        let position: IntegerAttr = index_attr(ctx, 3);
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_EXPAND_PACK_OPERAND_IDX.clone(), position);
    });
    invalid(
        &ctx,
        module,
        "'expandPackOperandIdx' 3 is out of range for 1 operands",
    );
}

/// LI4: upstream's `verifyPackOperand`.
#[test]
fn an_intrinsic_call_spreading_no_struct_is_refused() {
    let (ctx, module) = edited::<CallLlvmIntrinsicOp>(|ctx, op| {
        let position: IntegerAttr = index_attr(ctx, 0);
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_EXPAND_PACK_OPERAND_IDX.clone(), position);
    });
    invalid(
        &ctx,
        module,
        "'expandPackOperandIdx' must refer to an operand of '!kgen.struct' type",
    );
}

/// LI5: upstream's `Optional<AnyType>` result.
#[test]
fn an_intrinsic_call_of_two_results_is_refused() {
    let (mut ctx, module) = module(&every_form());
    let int = crate::types::import_type(&ctx, &Ty::int()).unwrap();
    let flag = Const::Value(CtValue::Bool(true));
    let op = CallLlvmIntrinsicOp::new(
        &mut ctx,
        (&named("llvm.donothing"), &flag),
        Vec::new(),
        vec![int, int],
        None,
    )
    .unwrap();
    let anchor = first::<CallLlvmIntrinsicOp>(&ctx, module.get_operation()).unwrap();
    op.get_operation().insert_before(&ctx, anchor);
    invalid(
        &ctx,
        module,
        "`pop.call_llvm_intrinsic` yields at most one result",
    );
}

/// Every op beneath `op`, in order, into `into`.
fn collect(ctx: &Context, op: Ptr<Operation>, into: &mut Vec<Ptr<Operation>>) {
    into.push(op);
    for region in op.deref(ctx).regions() {
        for block in region.deref(ctx).iter(ctx) {
            for inner in block.deref(ctx).iter(ctx) {
                collect(ctx, inner, into);
            }
        }
    }
}
