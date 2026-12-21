//! The region ops of `hlcf` and `lit`: hand-built MIR bodies over entry
//! registers round-trip, and each malformed shape is refused with its
//! op's diagnostic, as `mojito_mir`'s `verify/structure.rs` refuses the
//! same rule.

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::context::Context;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::{Operation, verify_operation};

use mojito_checked::checked::ComptimeSequence;
use mojito_ir::{Const, ErrorSlot, LoopLabel, Reg, TryLabel};
use mojito_mir::mir::{
    MirBlock, MirCase, MirElif, MirFunction, MirHandler, MirInstr, MirProgram, MirTerm,
};
use mojito_types::ct::CtValue;
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::param_expr::{MetaTy, ParamContext, ParamId, ParamRef};
use mojito_types::types::{AddressSpaceSlot, Ty, storage_ty};

use super::control_flow_tree::ControlFlowTree;
use super::ops::{IfOp, UnreachableOp, YieldOp, loop_label, loop_label_name, new_op};
use crate::export::{defined_values, value_register};
use crate::import::import_program;
use crate::kgen::ops::{GeneratorOp, Signature};
use crate::lit::ops::{ELSE_REGION, ErrorReturnOp, FINALLY_REGION, FIRST_HANDLER_REGION, TryOp};
use crate::round_trip::{RoundTripError, round_trip};

/// A binder owner MIR's verifier takes as a contract's, bound outside the
/// body, so a hand-built body may name it.
const CONTRACT: &str = "$contract";

fn block(instrs: Vec<MirInstr>, term: MirTerm) -> MirBlock {
    MirBlock {
        instrs: mojito_mir::mir::unlocated(instrs),
        term,
    }
}

fn ret(reg: Option<u32>) -> MirTerm {
    MirTerm::Return(reg.map(Reg))
}

fn regs(regs: &[u32]) -> Vec<Reg> {
    regs.iter().copied().map(Reg).collect()
}

/// A body named `f` whose entry registers are `entry` and whose other
/// registers are `defined`, each with its type, holding `body`.
fn function(entry: &[(u32, Ty)], defined: &[(u32, Ty)], body: MirBlock) -> MirFunction {
    let count = entry.len();
    let mut function = MirFunction {
        body,
        n_regs: entry
            .iter()
            .chain(defined)
            .map(|(reg, _)| reg + 1)
            .max()
            .unwrap_or_default(),
        n_params: count,
        entry_regs: entry.iter().map(|(reg, _)| Reg(*reg)).collect(),
        ..MirFunction::default()
    };
    for (reg, ty) in entry.iter().chain(defined) {
        function.reg_types.insert(*reg, ty.clone());
    }
    function
}

fn program(function: MirFunction) -> MirProgram {
    crate::kgen::call::tests::program(function, Vec::new())
}

fn unplaced(_: &mojito_common::token::SourceSpan) -> Option<mojito_ir::SourcePoint> {
    None
}

/// Round-trip a program MIR's verifier accepts, and count its ops. Its
/// generator's body lists the values it defines in MIR's order
/// ([`assert_defined_in_mir_order`]).
fn crosses(function: MirFunction) -> usize {
    let program = program(function);
    assert_eq!(
        mojito_mir::mir::verify::verify(&program),
        Vec::<String>::new()
    );
    assert_defined_in_mir_order(&program);
    round_trip(&program, &unplaced, &|_| None)
        .unwrap_or_else(|error| panic!("{error}"))
        .ops
}

/// The values the imported body of `program`'s first function defines,
/// listed by [`defined_values`], name the registers MIR's
/// `defined_registers` lists, in its order: an `if`'s elifs before its
/// `else`, a `match`'s cases before its `else`, a `try`'s handlers before
/// its `else`, a raising call's flag after its value.
pub fn assert_defined_in_mir_order(program: &MirProgram) {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let module = import_program(&mut ctx, program, &unplaced).unwrap();
    let (name, function) = &program.functions[0];
    let generator = module
        .get_body(&ctx, 0)
        .deref(&ctx)
        .iter(&ctx)
        .find(|op| {
            Operation::is_op::<GeneratorOp>(*op, &ctx)
                && Signature::of(&ctx, *op).is_ok_and(|signature| signature.symbol == *name)
        })
        .expect("the program holds the function's generator");
    let body = generator
        .deref(&ctx)
        .get_region(0)
        .deref(&ctx)
        .get_head()
        .expect("the generator has its body");
    let found: Vec<u32> = defined_values(&ctx, body)
        .into_iter()
        .map(|value| value_register(&ctx, value).unwrap())
        .collect();
    let mut expected = Vec::new();
    mojito_mir::mir::defined_registers(&function.body, &mut expected);
    let expected: Vec<u32> = expected.into_iter().map(|Reg(reg)| reg).collect();
    assert_eq!(found, expected);
}

/// The dialect verifier's finding on `function`, which must hold
/// `expected`.
fn refused(function: MirFunction, expected: &str) {
    let error = round_trip(&program(function), &unplaced, &|_| None).unwrap_err();
    let RoundTripError::Invalid(message) = &error else {
        panic!("expected a verifier finding `{expected}`, got {error}");
    };
    assert!(message.contains(expected), "`{expected}` not in {message}");
}

fn if_op(results: &[u32], cond: u32, then: MirBlock, orelse: MirBlock) -> MirInstr {
    MirInstr::If {
        results: regs(results),
        cond: Reg(cond),
        then: Box::new(then),
        elifs: Vec::new(),
        else_args: Vec::new(),
        orelse: Box::new(orelse),
    }
}

fn loop_op(
    label: Option<LoopLabel>,
    operands: &[u32],
    args: &[u32],
    results: &[u32],
    body: MirBlock,
) -> MirInstr {
    MirInstr::Loop {
        label,
        operands: regs(operands),
        args: regs(args),
        results: regs(results),
        body: Box::new(body),
    }
}

fn try_op(label: u32, results: &[u32], body: MirBlock, handlers: Vec<MirHandler>) -> MirInstr {
    MirInstr::Try {
        label: TryLabel(label),
        results: regs(results),
        body: Box::new(body),
        handlers,
        else_args: Vec::new(),
        orelse: None,
        finally: None,
    }
}

fn handler(args: &[u32], block: MirBlock) -> MirHandler {
    MirHandler {
        error: Some(ErrorSlot::Address(Reg(9))),
        args: regs(args),
        block,
    }
}

fn raise(label: u32, handler: u32, values: &[u32]) -> MirTerm {
    MirTerm::TryRaise {
        label: TryLabel(label),
        handler,
        values: regs(values),
    }
}

/// A raising body.
fn raising(mut function: MirFunction) -> MirFunction {
    function.error_slot = Some(ErrorSlot::Address(Reg(9)));
    function.n_regs = function.n_regs.max(10);
    function
}

/// A `comptime for` carrying `%r0` into `%r1`, its suite continuing with
/// `suite` and its stop arm breaking with `stop`.
fn comptime_for(suite: MirTerm, stop: MirTerm, results: &[u32]) -> MirInstr {
    let params = ParamContext::detached();
    let constant = |value| params.constant(value).expect("a constant");
    let source = ComptimeSequence {
        initial: constant(CtValue::Int(0)),
        has_next: constant(CtValue::Bool(false)),
        next_iter: constant(CtValue::Int(1)),
        next_value: constant(CtValue::Int(0)),
    };
    let test = MirInstr::ComptimeIf {
        results: Vec::new(),
        values: vec![Const::Param(source.has_next.clone())],
        arms: vec![block(Vec::new(), suite)],
        orelse: Box::new(block(Vec::new(), stop)),
    };
    MirInstr::ComptimeFor {
        binder: ParamRef {
            id: ParamId::new("$comptime_for@f:0..1", 0),
            name: "i".into(),
        },
        source,
        operands: regs(&[0]),
        args: regs(&[1]),
        results: regs(results),
        body: Box::new(block(vec![test], MirTerm::Unreachable)),
        orelse: Box::new(block(Vec::new(), MirTerm::Unreachable)),
    }
}

#[test]
fn an_if_with_an_elif_and_values_round_trips() {
    let instruction = MirInstr::If {
        results: regs(&[3]),
        cond: Reg(0),
        then: Box::new(block(Vec::new(), MirTerm::Yield(regs(&[1])))),
        elifs: vec![MirElif {
            cond_args: Vec::new(),
            cond: block(
                Vec::new(),
                MirTerm::ElifCond {
                    cond: Reg(0),
                    values: regs(&[2]),
                },
            ),
            then_args: regs(&[4]),
            then: block(Vec::new(), MirTerm::Yield(regs(&[4]))),
        }],
        else_args: regs(&[5]),
        orelse: Box::new(block(Vec::new(), MirTerm::Yield(regs(&[5])))),
    };
    let entry = [(0, Ty::bool()), (1, Ty::int()), (2, Ty::int())];
    let defined = [(3, Ty::int()), (4, Ty::int()), (5, Ty::int())];
    let ops = crosses(function(
        &entry,
        &defined,
        block(vec![instruction], ret(Some(3))),
    ));
    assert_eq!(
        ops, 8,
        "module, generator, if, three yields, elifcond, return"
    );
}

#[test]
fn a_labeled_loop_breaking_from_a_nested_if_round_trips() {
    let arm = block(
        Vec::new(),
        MirTerm::Break {
            label: Some(LoopLabel(0)),
            values: regs(&[2]),
        },
    );
    let test = if_op(&[], 0, arm, block(Vec::new(), MirTerm::Yield(Vec::new())));
    let body = block(
        vec![test],
        MirTerm::Continue {
            label: None,
            values: regs(&[2]),
        },
    );
    let instruction = loop_op(Some(LoopLabel(0)), &[1], &[2], &[3], body);
    let entry = [(0, Ty::bool()), (1, Ty::int())];
    let defined = [(2, Ty::int()), (3, Ty::int())];
    let ops = crosses(function(
        &entry,
        &defined,
        block(vec![instruction], ret(Some(3))),
    ));
    assert_eq!(
        ops, 8,
        "module, generator, loop, if, break, yield, continue, return"
    );
}

/// An `inlined_cf_scope` break skips the unlabeled loop nearer it, as
/// upstream's `isMatchingLoop` lets it.
#[test]
fn a_labeled_break_skipping_a_nearer_loop_round_trips() {
    let label = Some(LoopLabel::INLINED_CF_SCOPE);
    let inner_body = block(
        Vec::new(),
        MirTerm::Break {
            label,
            values: Vec::new(),
        },
    );
    let inner = loop_op(None, &[], &[], &[], inner_body);
    let outer = loop_op(
        label,
        &[],
        &[],
        &[],
        block(vec![inner], MirTerm::Unreachable),
    );
    let ops = crosses(function(
        &[(0, Ty::int())],
        &[],
        block(vec![outer], ret(Some(0))),
    ));
    assert_eq!(ops, 7);
}

#[test]
fn a_match_whose_first_case_carries_a_value_round_trips() {
    let instruction = MirInstr::Match {
        results: regs(&[3]),
        cases: vec![
            MirCase {
                args: Vec::new(),
                body: block(Vec::new(), MirTerm::MatchNext(regs(&[0]))),
            },
            MirCase {
                args: regs(&[1]),
                body: block(Vec::new(), MirTerm::MatchComplete(regs(&[1]))),
            },
        ],
        else_args: regs(&[2]),
        orelse: Box::new(block(Vec::new(), MirTerm::Yield(regs(&[2])))),
    };
    let defined = [(1, Ty::int()), (2, Ty::int()), (3, Ty::int())];
    let ops = crosses(function(
        &[(0, Ty::int())],
        &defined,
        block(vec![instruction], ret(Some(3))),
    ));
    assert_eq!(ops, 7);
}

#[test]
fn a_return_nested_in_an_arm_and_an_unreachable_body_round_trip() {
    let test = if_op(
        &[],
        0,
        block(Vec::new(), ret(Some(1))),
        block(Vec::new(), MirTerm::Yield(Vec::new())),
    );
    let entry = [(0, Ty::bool()), (1, Ty::int())];
    assert_eq!(
        crosses(function(&entry, &[], block(vec![test], ret(Some(1))))),
        6
    );
    let ops = crosses(function(
        &entry,
        &[],
        block(Vec::new(), MirTerm::Unreachable),
    ));
    assert_eq!(ops, 3, "module, generator, unreachable");
}

#[test]
fn a_comptime_if_over_a_binder_and_a_closed_bool_round_trips() {
    let params = ParamContext::detached();
    let flag = params.decl_ref(ParamId::new(CONTRACT, 0), "flag", MetaTy::bool());
    let arm = || block(Vec::new(), MirTerm::ComptimeYield(regs(&[0])));
    let instruction = MirInstr::ComptimeIf {
        results: regs(&[1]),
        values: vec![Const::Param(flag), Const::Bool(true)],
        arms: vec![arm(), arm()],
        orelse: Box::new(arm()),
    };
    let ops = crosses(function(
        &[(0, Ty::int())],
        &[(1, Ty::int())],
        block(vec![instruction], ret(Some(1))),
    ));
    assert_eq!(ops, 7);
}

#[test]
fn a_comptime_for_carrying_a_value_round_trips() {
    let instruction = comptime_for(
        MirTerm::ComptimeContinue(regs(&[1])),
        MirTerm::ComptimeBreak(regs(&[1])),
        &[2],
    );
    let defined = [(1, Ty::int()), (2, Ty::int())];
    let ops = crosses(function(
        &[(0, Ty::int())],
        &defined,
        block(vec![instruction], ret(Some(2))),
    ));
    assert_eq!(
        ops, 9,
        "module, generator, for, if, continue, break, two unreachables, return"
    );
}

#[test]
fn trys_with_and_without_an_else_and_an_outer_raise_round_trip() {
    let caught = handler(&[1], block(Vec::new(), MirTerm::TryYield(regs(&[1]))));
    let plain = try_op(0, &[2], block(Vec::new(), raise(0, 0, &[0])), vec![caught]);
    let inner = try_op(
        2,
        &[],
        block(Vec::new(), raise(1, 0, &[0])),
        vec![handler(&[], block(Vec::new(), MirTerm::ErrorReturn))],
    );
    let mut outer = try_op(
        1,
        &[3],
        block(vec![inner], MirTerm::TryYield(regs(&[0]))),
        vec![
            handler(&[4], block(Vec::new(), MirTerm::TryYield(regs(&[4])))),
            MirHandler::unreachable(None),
        ],
    );
    if let MirInstr::Try {
        else_args, orelse, ..
    } = &mut outer
    {
        *else_args = regs(&[5]);
        *orelse = Some(Box::new(block(Vec::new(), MirTerm::TryYield(regs(&[0])))));
    }
    let defined = [
        (1, Ty::int()),
        (2, Ty::int()),
        (3, Ty::int()),
        (4, Ty::int()),
        (5, Ty::int()),
        (
            9,
            Ty::kgen_pointer(Ty::int(), mojito_types::types::AddressSpaceSlot::Known(0)),
        ),
    ];
    // The handlers' raises fill the function's error slot, which its
    // allocation defines.
    let slot = MirInstr::StackAllocation {
        dest: Reg(9),
        name: None,
    };
    let body = block(vec![slot, plain, outer], ret(Some(3)));
    let ops = crosses(raising(function(&[(0, Ty::int())], &defined, body)));
    assert_eq!(ops, 20);
}

#[test]
fn loop_labels_cross_both_ways() {
    for label in [
        LoopLabel(7),
        LoopLabel::INLINED_CF_SCOPE,
        LoopLabel::PARAM_FOR_OUTER,
    ] {
        assert_eq!(loop_label(&loop_label_name(label)).unwrap(), label);
    }
    assert!(loop_label(&format!("loop<{}>", u32::MAX)).is_err());
    assert!(loop_label("outer").is_err());
}

#[test]
fn an_if_on_an_int_is_refused() {
    let test = if_op(
        &[],
        0,
        block(Vec::new(), MirTerm::Yield(Vec::new())),
        block(Vec::new(), MirTerm::Yield(Vec::new())),
    );
    refused(
        function(&[(0, Ty::int())], &[], block(vec![test], ret(Some(0)))),
        "`hlcf.if` condition has type",
    );
}

#[test]
fn a_yield_of_the_wrong_count_or_type_is_refused() {
    let entry = [(0, Ty::bool()), (1, Ty::int())];
    let test = if_op(
        &[2],
        0,
        block(Vec::new(), MirTerm::Yield(Vec::new())),
        block(Vec::new(), MirTerm::Yield(regs(&[1]))),
    );
    refused(
        function(&entry, &[(2, Ty::int())], block(vec![test], ret(Some(2)))),
        "`hlcf.yield` specifies 0 branch inputs but target expected 1",
    );
    let test = if_op(
        &[2],
        0,
        block(Vec::new(), MirTerm::Yield(regs(&[0]))),
        block(Vec::new(), MirTerm::Yield(regs(&[1]))),
    );
    refused(
        function(&entry, &[(2, Ty::int())], block(vec![test], ret(Some(2)))),
        "`hlcf.yield` branch input #0 has type",
    );
}

/// An edge compares its types once their origins are erased, as upstream's
/// compares the types `LowerLIT` leaves, which hold none: a `Pointer` of
/// one origin flows into the same `Pointer` under another.
#[test]
fn a_yield_of_another_origin_crosses() {
    let element = storage_ty(&Ty::int());
    let pointer = |origin| {
        Ty::pointer(
            element.clone(),
            origin,
            &Mutability::Immutable,
            AddressSpaceSlot::Known(0),
        )
    };
    let untracked = pointer(Origin::Untracked { mutable: false });
    let entry = [
        (0, Ty::bool()),
        (1, pointer(Origin::Static)),
        (2, untracked.clone()),
    ];
    let test = if_op(
        &[3],
        0,
        block(Vec::new(), MirTerm::Yield(regs(&[1]))),
        block(Vec::new(), MirTerm::Yield(regs(&[2]))),
    );
    crosses(function(
        &entry,
        &[(3, untracked)],
        block(vec![test], ret(None)),
    ));
}

/// The edge still tells a reference's mutability apart, as MIR's verifier
/// does: an immutable reference does not flow into a mutable one.
#[test]
fn a_yield_of_an_immutable_reference_into_a_mutable_one_is_refused() {
    let reference = |origin, mutability| {
        Ty::lit_ref(RefTy {
            referent: storage_ty(&Ty::int()),
            origin,
            mutability,
            address_space: AddressSpaceSlot::Known(0),
        })
    };
    let mutable = reference(Origin::Untracked { mutable: true }, Mutability::Mutable);
    let entry = [
        (0, Ty::bool()),
        (
            1,
            reference(Origin::Untracked { mutable: false }, Mutability::Immutable),
        ),
        (2, mutable.clone()),
    ];
    let test = if_op(
        &[3],
        0,
        block(Vec::new(), MirTerm::Yield(regs(&[1]))),
        block(Vec::new(), MirTerm::Yield(regs(&[2]))),
    );
    refused(
        function(&entry, &[(3, mutable)], block(vec![test], ret(None))),
        "`hlcf.yield` branch input #0 has type",
    );
}

#[test]
fn a_break_or_continue_without_its_loop_is_refused() {
    let entry = [(0, Ty::bool())];
    let lone = |term| {
        let test = if_op(
            &[],
            0,
            block(Vec::new(), term),
            block(Vec::new(), MirTerm::Yield(Vec::new())),
        );
        function(&entry, &[], block(vec![test], ret(None)))
    };
    let unlabeled = MirTerm::Break {
        label: None,
        values: Vec::new(),
    };
    refused(
        lone(unlabeled),
        "`hlcf.break` is not nested within a suitable parent operation",
    );
    let continued = MirTerm::Continue {
        label: None,
        values: Vec::new(),
    };
    refused(lone(continued), "`hlcf.continue` is not nested");
    let named = MirTerm::Break {
        label: Some(LoopLabel(3)),
        values: Vec::new(),
    };
    let body = block(
        vec![if_op(
            &[],
            0,
            block(Vec::new(), named),
            block(Vec::new(), MirTerm::Yield(Vec::new())),
        )],
        MirTerm::Unreachable,
    );
    let looped = loop_op(Some(LoopLabel(1)), &[], &[], &[], body);
    refused(
        function(&entry, &[], block(vec![looped], ret(None))),
        "`hlcf.break` is not nested",
    );
}

#[test]
fn a_loop_entered_with_the_wrong_values_is_refused() {
    let body = block(
        Vec::new(),
        MirTerm::Break {
            label: None,
            values: Vec::new(),
        },
    );
    let looped = loop_op(None, &[0], &[1], &[], body);
    refused(
        function(
            &[(0, Ty::int())],
            &[(1, Ty::bool())],
            block(vec![looped], ret(Some(0))),
        ),
        "`hlcf.loop` branch input #0 has type",
    );
}

#[test]
fn an_elifcond_outside_a_condition_region_is_refused() {
    let entry = [(0, Ty::bool())];
    let stray = MirTerm::ElifCond {
        cond: Reg(0),
        values: Vec::new(),
    };
    let test = if_op(
        &[],
        0,
        block(Vec::new(), stray),
        block(Vec::new(), MirTerm::Yield(Vec::new())),
    );
    refused(
        function(&entry, &[], block(vec![test], ret(None))),
        "`hlcf.if_elifcond_yield` ends an elif condition region",
    );
}

#[test]
fn a_match_without_a_case_or_with_a_stray_next_is_refused() {
    let empty = MirInstr::Match {
        results: Vec::new(),
        cases: Vec::new(),
        else_args: Vec::new(),
        orelse: Box::new(block(Vec::new(), MirTerm::Yield(Vec::new()))),
    };
    refused(
        function(&[(0, Ty::int())], &[], block(vec![empty], ret(Some(0)))),
        "`hlcf.match` requires at least one case region",
    );
    let stray = MirInstr::Match {
        results: Vec::new(),
        cases: vec![MirCase {
            args: Vec::new(),
            body: block(Vec::new(), MirTerm::MatchComplete(Vec::new())),
        }],
        else_args: Vec::new(),
        orelse: Box::new(block(Vec::new(), MirTerm::MatchNext(Vec::new()))),
    };
    refused(
        function(&[(0, Ty::int())], &[], block(vec![stray], ret(Some(0)))),
        "`hlcf.match_next` is not nested",
    );
    let wrong = MirInstr::Match {
        results: Vec::new(),
        cases: vec![MirCase {
            args: Vec::new(),
            body: block(Vec::new(), MirTerm::MatchComplete(regs(&[0]))),
        }],
        else_args: Vec::new(),
        orelse: Box::new(block(Vec::new(), MirTerm::Yield(Vec::new()))),
    };
    refused(
        function(&[(0, Ty::int())], &[], block(vec![wrong], ret(Some(0)))),
        "`hlcf.match_complete` specifies 1 branch inputs but target expected 0",
    );
}

#[test]
fn a_comptime_if_on_an_int_or_with_a_stray_yield_is_refused() {
    let params = ParamContext::detached();
    let count = params.decl_ref(ParamId::new(CONTRACT, 0), "n", MetaTy::int());
    let instruction = MirInstr::ComptimeIf {
        results: Vec::new(),
        values: vec![Const::Param(count)],
        arms: vec![block(Vec::new(), MirTerm::ComptimeYield(Vec::new()))],
        orelse: Box::new(block(Vec::new(), MirTerm::ComptimeYield(Vec::new()))),
    };
    refused(
        function(
            &[(0, Ty::int())],
            &[],
            block(vec![instruction], ret(Some(0))),
        ),
        "`hlcf.comptime_if` conditions must be !kgen.scalar<bool> typed attributes",
    );
    let instruction = MirInstr::ComptimeIf {
        results: Vec::new(),
        values: vec![Const::Bool(true)],
        arms: vec![block(Vec::new(), MirTerm::ComptimeYield(regs(&[0])))],
        orelse: Box::new(block(Vec::new(), MirTerm::ComptimeYield(Vec::new()))),
    };
    refused(
        function(
            &[(0, Ty::int())],
            &[],
            block(vec![instruction], ret(Some(0))),
        ),
        "`hlcf.comptime_yield` specifies 1 branch inputs but target expected 0",
    );
}

#[test]
fn a_malformed_comptime_for_is_refused() {
    let entry = [(0, Ty::int())];
    let continued = MirTerm::ComptimeContinue(regs(&[1]));
    let broken = MirTerm::ComptimeBreak(regs(&[1]));
    let mismatched = comptime_for(continued.clone(), broken.clone(), &[2]);
    refused(
        function(
            &entry,
            &[(1, Ty::int()), (2, Ty::bool())],
            block(vec![mismatched], ret(Some(0))),
        ),
        "`hlcf.comptime_for` operand #0 has type",
    );
    let mut opened = comptime_for(continued.clone(), broken.clone(), &[2]);
    if let MirInstr::ComptimeFor { body, .. } = &mut opened {
        body.instrs.clear();
    }
    refused(
        function(
            &entry,
            &[(1, Ty::int()), (2, Ty::int())],
            block(vec![opened], ret(Some(0))),
        ),
        "does not open with its `hasNext` test",
    );
    let mut otherwise = comptime_for(continued, broken, &[2]);
    if let MirInstr::ComptimeFor { orelse, .. } = &mut otherwise {
        orelse.term = MirTerm::ComptimeBreak(regs(&[0]));
    }
    refused(
        function(
            &entry,
            &[(1, Ty::int()), (2, Ty::int())],
            block(vec![otherwise], ret(Some(0))),
        ),
        "else region is not one `hlcf.unreachable` block",
    );
    let stray = if_op(
        &[],
        1,
        block(Vec::new(), MirTerm::ComptimeBreak(Vec::new())),
        block(Vec::new(), MirTerm::Yield(Vec::new())),
    );
    refused(
        function(
            &[(0, Ty::int()), (1, Ty::bool())],
            &[],
            block(vec![stray], ret(Some(0))),
        ),
        "`hlcf.comptime_for_break` is not nested",
    );
    let stray = if_op(
        &[],
        1,
        block(Vec::new(), MirTerm::ComptimeContinue(Vec::new())),
        block(Vec::new(), MirTerm::Yield(Vec::new())),
    );
    refused(
        function(
            &[(0, Ty::int()), (1, Ty::bool())],
            &[],
            block(vec![stray], ret(Some(0))),
        ),
        "`hlcf.comptime_for_continue` is not nested",
    );
}

#[test]
fn a_malformed_try_is_refused() {
    let entry = [(0, Ty::int())];
    let bare = try_op(
        0,
        &[],
        block(Vec::new(), MirTerm::TryYield(Vec::new())),
        Vec::new(),
    );
    refused(
        raising(function(&entry, &[], block(vec![bare], ret(Some(0))))),
        "`lit.try` requires at least one except region",
    );
    let stub = || {
        vec![handler(
            &[],
            block(Vec::new(), MirTerm::TryYield(Vec::new())),
        )]
    };
    let missing = try_op(0, &[], block(Vec::new(), raise(5, 0, &[])), stub());
    refused(
        raising(function(&entry, &[], block(vec![missing], ret(Some(0))))),
        "`lit.try_raise` does not reference an enclosing try",
    );
    let beyond = try_op(0, &[], block(Vec::new(), raise(0, 3, &[])), stub());
    refused(
        raising(function(&entry, &[], block(vec![beyond], ret(Some(0))))),
        "`lit.try_raise`'s handler index is out of range",
    );
    let short = try_op(0, &[], block(Vec::new(), raise(0, 0, &[0])), stub());
    refused(
        raising(function(&entry, &[], block(vec![short], ret(Some(0))))),
        "`lit.try_raise` specifies 1 branch inputs but target expected 0",
    );
    let stray = function(
        &entry,
        &[],
        block(Vec::new(), MirTerm::TryYield(Vec::new())),
    );
    refused(
        raising(stray),
        "`lit.try_yield` expected parent operation to be a control-flow operation but got `kgen.generator`",
    );
    let quiet = function(&entry, &[], block(Vec::new(), MirTerm::ErrorReturn));
    refused(
        quiet,
        "`lit.error_return` sits in a `kgen.generator` or `kgen.func` whose signature throws",
    );
}

/// The shapes no MIR program builds, refused on the ops themselves.
#[test]
fn malformed_region_shapes_are_refused() {
    let built = |ctx: &mut Context, term: MirTerm, raises: bool| {
        crate::register(ctx).unwrap();
        let test = if_op(
            &[],
            0,
            block(Vec::new(), MirTerm::Yield(Vec::new())),
            block(Vec::new(), MirTerm::Yield(Vec::new())),
        );
        let mut body = function(&[(0, Ty::bool())], &[], block(vec![test], term));
        if raises {
            body = raising(body);
        }
        import_program(ctx, &program(body), &unplaced).unwrap()
    };
    let message = |ctx: &Context, module: pliron::builtin::ops::ModuleOp| {
        verify_operation(module.get_operation(), ctx)
            .unwrap_err()
            .err
            .to_string()
    };
    let first_op = |ctx: &Context, module: pliron::builtin::ops::ModuleOp| {
        let generator = module.get_body(ctx, 0).deref(ctx).get_head().unwrap();
        let generator = Operation::get_op::<GeneratorOp>(generator, ctx).unwrap();
        generator.body(ctx).deref(ctx).get_head().unwrap()
    };

    // A two-block region.
    let mut ctx = Context::new();
    let module = built(&mut ctx, ret(None), false);
    let test = first_op(&ctx, module);
    let extra = BasicBlock::new(&mut ctx, None, Vec::new());
    new_op::<YieldOp>(&mut ctx, Vec::new(), Vec::new(), 0)
        .get_operation()
        .insert_at_back(extra, &ctx);
    extra.insert_at_back(test.deref(&ctx).get_region(0), &ctx);
    assert!(verify_operation(module.get_operation(), &ctx).is_err());

    // An empty block.
    let mut ctx = Context::new();
    let module = built(&mut ctx, ret(None), false);
    let test = first_op(&ctx, module);
    let then = test
        .deref(&ctx)
        .get_region(0)
        .deref(&ctx)
        .get_head()
        .unwrap();
    let only = then.deref(&ctx).get_head().unwrap();
    only.unlink(&ctx);
    assert!(verify_operation(module.get_operation(), &ctx).is_err());

    // An odd number of elif regions.
    let mut ctx = Context::new();
    let module = built(&mut ctx, ret(None), false);
    let test = first_op(&ctx, module);
    let cond = test.deref(&ctx).operands().next().unwrap();
    let lone = Operation::new(
        &mut ctx,
        IfOp::get_concrete_op_info(),
        Vec::new(),
        vec![cond],
        Vec::new(),
        3,
    );
    for index in 0..3 {
        let arm = BasicBlock::new(&mut ctx, None, Vec::new());
        new_op::<YieldOp>(&mut ctx, Vec::new(), Vec::new(), 0)
            .get_operation()
            .insert_at_back(arm, &ctx);
        arm.insert_at_back(lone.deref(&ctx).get_region(index), &ctx);
    }
    lone.insert_after(&ctx, test);
    assert!(
        message(&ctx, module).contains("elif conditions do not match"),
        "{}",
        message(&ctx, module)
    );

    // An `hlcf.unreachable` ends a generator, an `error_return` takes no
    // operand, and a `lit.try`'s finally region is one block.
    let mut ctx = Context::new();
    let module = built(&mut ctx, MirTerm::Unreachable, false);
    verify_operation(module.get_operation(), &ctx).unwrap();
    let mut ctx = Context::new();
    let module = built(&mut ctx, MirTerm::ErrorReturn, true);
    verify_operation(module.get_operation(), &ctx).unwrap();
    let test = first_op(&ctx, module);
    let cond = test.deref(&ctx).operands().next().unwrap();
    let flagged = new_op::<ErrorReturnOp>(&mut ctx, Vec::new(), vec![cond], 0).get_operation();
    let generator_block = test.deref(&ctx).get_parent_block().unwrap();
    let old = generator_block.deref(&ctx).get_tail().unwrap();
    old.unlink(&ctx);
    flagged.insert_at_back(generator_block, &ctx);
    assert!(message(&ctx, module).contains("`lit.error_return` takes no operand"));

    let mut ctx = Context::new();
    let caught = vec![handler(
        &[],
        block(Vec::new(), MirTerm::TryYield(Vec::new())),
    )];
    let tried = try_op(
        0,
        &[],
        block(Vec::new(), MirTerm::TryYield(Vec::new())),
        caught,
    );
    crate::register(&mut ctx).unwrap();
    let body = raising(function(
        &[(0, Ty::int())],
        &[],
        block(vec![tried], ret(Some(0))),
    ));
    let module = import_program(&mut ctx, &program(body), &unplaced).unwrap();
    verify_operation(module.get_operation(), &ctx).unwrap();
    let tried = first_op(&ctx, module);
    assert!(Operation::is_op::<TryOp>(tried, &ctx));
    let finally = tried
        .deref(&ctx)
        .get_region(FINALLY_REGION)
        .deref(&ctx)
        .get_head()
        .unwrap();
    let unreachable = finally.deref(&ctx).get_head().unwrap();
    assert!(Operation::is_op::<UnreachableOp>(unreachable, &ctx));
    unreachable.unlink(&ctx);
    new_op::<crate::lit::ops::TryYieldOp>(&mut ctx, Vec::new(), Vec::new(), 0)
        .get_operation()
        .insert_at_back(finally, &ctx);
    // A generator's `lit.try` holds its `finally` until
    // `lower-semantic-cf`, in one block, as every region of the op is.
    verify_operation(module.get_operation(), &ctx).unwrap();
    let extra = BasicBlock::new(&mut ctx, None, Vec::new());
    new_op::<crate::lit::ops::TryYieldOp>(&mut ctx, Vec::new(), Vec::new(), 0)
        .get_operation()
        .insert_at_back(extra, &ctx);
    extra.insert_at_back(tried.deref(&ctx).get_region(FINALLY_REGION), &ctx);
    let found = message(&ctx, module);
    assert!(
        found.contains("must only have regions with single block"),
        "{found}"
    );
}

/// An `hlcf.unreachable` ends a region of a control-flow op or a
/// generator's body, never a module's.
#[test]
fn an_unreachable_outside_a_region_is_refused() {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let body = function(&[(0, Ty::int())], &[], block(Vec::new(), ret(Some(0))));
    let module = import_program(&mut ctx, &program(body), &unplaced).unwrap();
    verify_operation(module.get_operation(), &ctx).unwrap();
    new_op::<UnreachableOp>(&mut ctx, Vec::new(), Vec::new(), 0)
        .get_operation()
        .insert_at_back(module.get_body(&ctx, 0), &ctx);
    let message = verify_operation(module.get_operation(), &ctx)
        .unwrap_err()
        .err
        .to_string();
    assert!(
        message.contains(
            "`hlcf.unreachable` expected parent operation to be a control-flow operation but got `builtin.module`"
        ),
        "{message}"
    );
}

#[test]
fn a_module_of_region_ops_prints_and_parses() {
    use pliron::irbuild::equivalence::{IGNORE_LOC_NAMES, operation_hash};
    use pliron::irfmt::parsers::spaced;
    use pliron::parsable::parse_from_str;
    use pliron::printable::Printable;

    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let params = ParamContext::detached();
    let flag = params.decl_ref(ParamId::new(CONTRACT, 0), "flag", MetaTy::bool());
    let comptime = MirInstr::ComptimeIf {
        results: Vec::new(),
        values: vec![Const::Param(flag), Const::Bool(false)],
        arms: vec![
            block(Vec::new(), MirTerm::ComptimeYield(Vec::new())),
            block(Vec::new(), MirTerm::ComptimeYield(Vec::new())),
        ],
        orelse: Box::new(block(Vec::new(), MirTerm::ComptimeYield(Vec::new()))),
    };
    let looped = loop_op(
        Some(LoopLabel(2)),
        &[],
        &[],
        &[],
        block(
            Vec::new(),
            MirTerm::Break {
                label: Some(LoopLabel(2)),
                values: Vec::new(),
            },
        ),
    );
    let caught = vec![handler(
        &[3],
        block(Vec::new(), MirTerm::TryYield(Vec::new())),
    )];
    let tried = try_op(0, &[], block(Vec::new(), raise(0, 0, &[0])), caught);
    let iterated = comptime_for(
        MirTerm::ComptimeContinue(regs(&[1])),
        MirTerm::ComptimeBreak(regs(&[1])),
        &[2],
    );
    let body = block(vec![comptime, looped, tried, iterated], ret(Some(0)));
    let defined = [(1, Ty::int()), (2, Ty::int()), (3, Ty::int())];
    let function = raising(function(&[(0, Ty::int())], &defined, body));
    let module = import_program(&mut ctx, &program(function), &unplaced).unwrap();
    verify_operation(module.get_operation(), &ctx).unwrap();
    let printed = module.get_operation().disp(&ctx).to_string();
    let mut other = Context::new();
    crate::register(&mut other).unwrap();
    let parsed = parse_from_str(spaced(Operation::top_level_parser()), &mut other, &printed)
        .unwrap_or_else(|error| panic!("{error}\n{printed}"));
    verify_operation(parsed, &other).unwrap();
    assert_eq!(
        operation_hash(&other, parsed, &IGNORE_LOC_NAMES),
        operation_hash(&ctx, module.get_operation(), &IGNORE_LOC_NAMES)
    );
}

/// Each branching terminator's node index and the regions it targets
/// (`None` for after the node).
type TargetRegions = Vec<(usize, Vec<Option<usize>>)>;

/// The control-flow tree of the first region op in `function`'s body, as
/// the op names of its nodes and its [`TargetRegions`].
fn tree_of(function: MirFunction) -> (Vec<String>, TargetRegions) {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let module = import_program(&mut ctx, &program(function), &unplaced).unwrap();
    verify_operation(module.get_operation(), &ctx).unwrap();
    let generator = module
        .get_body(&ctx, 0)
        .deref(&ctx)
        .iter(&ctx)
        .find(|op| Operation::is_op::<GeneratorOp>(*op, &ctx))
        .expect("the program holds a generator");
    let body = generator.deref(&ctx).get_region(0).deref(&ctx).get_head();
    let root = body
        .expect("the generator has its body")
        .deref(&ctx)
        .iter(&ctx)
        .find(|op| op.deref(&ctx).num_regions() > 0)
        .expect("the body holds a region op");
    let tree = ControlFlowTree::new(&ctx, root).unwrap();
    let nodes = tree
        .nodes
        .iter()
        .map(|node| Operation::get_opid(*node, &ctx).to_string())
        .collect();
    let targets = tree
        .targets
        .iter()
        .map(|(node, targets)| (*node, targets.iter().map(|target| target.region).collect()))
        .collect();
    (nodes, targets)
}

/// A node's own terminators come before its nested nodes', and a `break`
/// in a nested `if` resolves to the loop, after it.
#[test]
fn a_control_flow_tree_orders_terminators_before_nested_nodes() {
    let arm = block(
        Vec::new(),
        MirTerm::Break {
            label: None,
            values: regs(&[2]),
        },
    );
    let test = if_op(&[], 0, arm, block(Vec::new(), MirTerm::Yield(Vec::new())));
    let body = block(
        vec![test],
        MirTerm::Continue {
            label: None,
            values: regs(&[2]),
        },
    );
    let instruction = loop_op(None, &[1], &[2], &[3], body);
    let entry = [(0, Ty::bool()), (1, Ty::int())];
    let defined = [(2, Ty::int()), (3, Ty::int())];
    let (nodes, targets) = tree_of(function(
        &entry,
        &defined,
        block(vec![instruction], ret(Some(3))),
    ));
    assert_eq!(nodes, ["hlcf.loop", "hlcf.if"]);
    assert_eq!(
        targets,
        [(0, vec![Some(0)]), (0, vec![None]), (1, vec![None])],
        "the continue, then the break and the yield"
    );
}

/// A `lit.try_raise` under an `hlcf.if` resolves to its `lit.try`'s
/// handler region, and the handler's `lit.try_yield` to after the try.
#[test]
fn a_control_flow_tree_resolves_a_raise_to_its_try() {
    let arm = block(Vec::new(), raise(0, 0, &[]));
    let test = if_op(&[], 0, arm, block(Vec::new(), MirTerm::Yield(Vec::new())));
    let caught = handler(&[], block(Vec::new(), MirTerm::TryYield(Vec::new())));
    let tried = try_op(
        0,
        &[],
        block(vec![test], MirTerm::TryYield(Vec::new())),
        vec![caught],
    );
    let slot = MirInstr::StackAllocation {
        dest: Reg(9),
        name: None,
    };
    let defined = [(
        9,
        Ty::kgen_pointer(Ty::int(), mojito_types::types::AddressSpaceSlot::Known(0)),
    )];
    let body = block(vec![slot, tried], ret(None));
    let (nodes, targets) = tree_of(raising(function(&[(0, Ty::bool())], &defined, body)));
    assert_eq!(nodes, ["lit.try", "hlcf.if"]);
    assert_eq!(
        targets,
        [
            (0, vec![Some(ELSE_REGION)]),
            (0, vec![None]),
            (0, vec![None]),
            (0, vec![Some(FIRST_HANDLER_REGION)]),
            (1, vec![None]),
        ],
        "the try's yield to its else, the else stub's and the handler's yields, then the if's raise and yield"
    );
}
