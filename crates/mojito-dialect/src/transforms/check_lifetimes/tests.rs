//! The check of moves over hand-built bodies the parametric import makes,
//! each giving the verdict MIR's check of the same shape gives
//! (`mojito_analysis`'s `structured_move_tests`): the region walk through
//! an `if`, a loop iterated to its fixpoint, a `match` case's next state,
//! a `try`'s handler and a `break` out of it, and each check a use, a
//! redefinition, or an exit makes.

use mojito_ast::ast::ArgConvention;
use mojito_common::error::OwnershipError;
use mojito_mir::mir::{
    Const, LoopLabel, MirBlock, MirCase, MirHandler, MirInstr, MirPlace, MirProgram, MirTerm, Proj,
    Reg, TryLabel, UseMode, defined_registers,
};
use mojito_types::types::Ty;

use super::check_module;
use crate::lit::var::tests::{int, module, nominal, place, slotted, use_var};

/// Slot 0, the parameter `x`.
const X: u32 = 0;
/// Slot 1, the local `y`.
const Y: u32 = 1;
const COND: u32 = 9;

/// `f` over the parameter `x` and the local `y`, both `S`, holding
/// `instrs` and ending in `term`, its `x` bound by `convention`.
fn function(instrs: Vec<MirInstr>, term: MirTerm, convention: Option<ArgConvention>) -> MirProgram {
    let mut body = vec![
        int(0, 0),
        MirInstr::Const {
            dest: Reg(COND),
            k: Const::Bool(true),
        },
    ];
    body.extend(instrs);
    let mut registers = Vec::new();
    defined_registers(&block(body.clone(), MirTerm::Unreachable), &mut registers);
    let defined: Vec<(u32, Ty)> = registers
        .into_iter()
        .map(|Reg(reg)| {
            let ty = match reg {
                0 => Ty::int(),
                COND => Ty::bool(),
                _ => nominal(),
            };
            (reg, ty)
        })
        .collect();
    let mut program = slotted(1, &[("x", nominal()), ("y", nominal())], &defined, body);
    program.functions[0].1.body.term = term;
    let declaration = &mut program.declarations.functions[0];
    declaration.param_conventions[0] = convention;
    declaration.ref_params = declaration.conventions_mask();
    program
}

/// The verdict of the check of moves over `program`.
fn verdict(program: &MirProgram) -> Result<(), OwnershipError> {
    let (ctx, module) = module(program);
    check_module(&ctx, module, &program.declarations).unwrap_or_else(|error| panic!("{error:?}"))
}

fn returns() -> MirTerm {
    MirTerm::Return(Some(Reg(0)))
}

fn block(instrs: Vec<MirInstr>, term: MirTerm) -> MirBlock {
    MirBlock {
        instrs: mojito_mir::mir::unlocated(instrs),
        term,
    }
}

fn yields(instrs: Vec<MirInstr>) -> MirBlock {
    block(instrs, MirTerm::Yield(Vec::new()))
}

fn take(var: u32, dest: u32) -> MirInstr {
    use_var(dest, var, UseMode::Move)
}

fn read(var: u32, dest: u32) -> MirInstr {
    use_var(dest, var, UseMode::BorrowShared)
}

fn define(var: u32, src: u32) -> MirInstr {
    MirInstr::DefVar {
        var,
        src: Reg(src),
        binding_ty: Some(nominal()),
        in_place: false,
    }
}

/// `x.a`, or `x.a.c` when `nested`.
fn field(nested: bool) -> MirPlace {
    let mut steps = vec![(Proj::Field("a".into()), nominal())];
    if nested {
        steps.push((Proj::Field("c".into()), nominal()));
    }
    place(X, &nominal(), steps)
}

fn sibling() -> MirPlace {
    place(X, &nominal(), vec![(Proj::Field("b".into()), nominal())])
}

fn move_place(dest: u32, place: MirPlace) -> MirInstr {
    MirInstr::MovePlace {
        dest: Reg(dest),
        place,
    }
}

fn if_else(then: MirBlock, orelse: MirBlock) -> MirInstr {
    MirInstr::If {
        results: Vec::new(),
        cond: Reg(COND),
        then: Box::new(then),
        else_args: Vec::new(),
        elifs: Vec::new(),
        orelse: Box::new(orelse),
    }
}

fn labeled(body: MirBlock) -> MirInstr {
    MirInstr::Loop {
        label: Some(LoopLabel(0)),
        operands: Vec::new(),
        args: Vec::new(),
        results: Vec::new(),
        body: Box::new(body),
    }
}

fn try_op(body: MirBlock, handler: MirBlock) -> MirInstr {
    MirInstr::Try {
        label: TryLabel(0),
        results: Vec::new(),
        body: Box::new(body),
        handlers: vec![MirHandler {
            error: None,
            args: Vec::new(),
            block: handler,
        }],
        else_args: Vec::new(),
        orelse: None,
    }
}

const BREAK: MirTerm = MirTerm::Break {
    label: Some(LoopLabel(0)),
    values: Vec::new(),
};
const CONTINUE: MirTerm = MirTerm::Continue {
    label: Some(LoopLabel(0)),
    values: Vec::new(),
};

fn moved(result: Result<(), OwnershipError>) -> String {
    match result {
        Err(OwnershipError::UseAfterMove { var, .. }) => var,
        other => panic!("expected a use after a move, got {other:?}"),
    }
}

fn maybe_moved(result: Result<(), OwnershipError>) -> String {
    match result {
        Err(OwnershipError::ConditionallyMoved { var, .. }) => var,
        other => panic!("expected a use after a conditional move, got {other:?}"),
    }
}

#[test]
fn a_use_after_a_move_is_rejected() {
    let program = function(vec![take(X, 1), read(X, 2)], returns(), None);
    assert_eq!(moved(verdict(&program)), "x");
    let refilled = function(vec![take(X, 1), define(X, 1), read(X, 2)], returns(), None);
    assert_eq!(verdict(&refilled), Ok(()));
}

#[test]
fn an_if_joins_its_arms() {
    let branch = if_else(yields(vec![take(X, 1)]), yields(Vec::new()));
    let program = function(vec![branch, read(X, 2)], returns(), None);
    assert_eq!(maybe_moved(verdict(&program)), "x");
}

#[test]
fn a_loop_carries_its_continue_state_back() {
    let exit = if_else(yields(Vec::new()), block(Vec::new(), BREAK));
    let program = function(
        vec![labeled(block(vec![exit, read(X, 1), take(X, 2)], CONTINUE))],
        returns(),
        None,
    );
    assert_eq!(maybe_moved(verdict(&program)), "x");
}

#[test]
fn a_break_from_a_try_reaches_its_loop() {
    let unreachable = block(Vec::new(), MirTerm::Unreachable);
    let body = try_op(block(vec![take(X, 1)], BREAK), unreachable);
    let program = function(
        vec![labeled(block(vec![body], CONTINUE)), read(X, 2)],
        returns(),
        None,
    );
    assert_eq!(moved(verdict(&program)), "x");
}

#[test]
fn a_raise_carries_its_state_to_its_handler() {
    let raise = MirTerm::TryRaise {
        label: TryLabel(0),
        handler: 0,
        values: Vec::new(),
    };
    let handler = block(vec![read(X, 2)], MirTerm::TryYield(Vec::new()));
    let body = try_op(block(vec![take(X, 1)], raise), handler);
    let program = function(vec![body], returns(), None);
    assert_eq!(moved(verdict(&program)), "x");
}

#[test]
fn a_match_next_carries_its_state_to_the_next_case() {
    let test = if_else(
        yields(Vec::new()),
        block(vec![take(X, 1)], MirTerm::MatchNext(Vec::new())),
    );
    let program = function(
        vec![MirInstr::Match {
            results: Vec::new(),
            else_args: Vec::new(),
            cases: vec![
                MirCase {
                    args: Vec::new(),
                    body: block(vec![test], MirTerm::MatchComplete(Vec::new())),
                },
                MirCase {
                    args: Vec::new(),
                    body: block(vec![read(X, 2)], MirTerm::MatchComplete(Vec::new())),
                },
            ],
            orelse: Box::new(yields(Vec::new())),
        }],
        returns(),
        None,
    );
    assert_eq!(moved(verdict(&program)), "x");
}

#[test]
fn a_partial_move_then_a_sibling_use_is_rejected() {
    let load = MirInstr::LoadPlace {
        dest: Reg(2),
        place: sibling(),
    };
    let program = function(vec![move_place(1, field(false)), load], returns(), None);
    assert!(matches!(
        verdict(&program),
        Err(OwnershipError::ConsumedFieldUsedLater { field, var, .. })
            if field == "x.a" && var == "x"
    ));
}

#[test]
fn a_hole_at_the_exit_is_destroyed_out_of_the_middle() {
    let program = function(vec![move_place(1, field(false))], returns(), None);
    assert!(matches!(
        verdict(&program),
        Err(OwnershipError::FieldDestroyedOutOfTheMiddle { field, .. }) if field == "x.a"
    ));
    let store = MirInstr::Store {
        place: field(false),
        src: Reg(1),
    };
    let refilled = function(vec![move_place(1, field(false)), store], returns(), None);
    assert_eq!(verdict(&refilled), Ok(()));
}

#[test]
fn a_deinit_parameter_holes_only_below_its_direct_fields() {
    let deinit = Some(ArgConvention::Deinit);
    let direct = function(vec![move_place(1, field(false))], returns(), deinit);
    assert_eq!(verdict(&direct), Ok(()));
    let nested = function(vec![move_place(1, field(true))], returns(), deinit);
    assert!(matches!(
        verdict(&nested),
        Err(OwnershipError::FieldDestroyedOutOfTheMiddle { field, .. }) if field == "x.a.c"
    ));
}

#[test]
fn a_redefinition_over_a_hole_is_rejected() {
    let program = function(
        vec![
            take(X, 1),
            define(Y, 1),
            move_place(
                2,
                place(Y, &nominal(), vec![(Proj::Field("a".into()), nominal())]),
            ),
            define(Y, 1),
        ],
        returns(),
        None,
    );
    assert!(matches!(
        verdict(&program),
        Err(OwnershipError::FieldDestroyedOutOfTheMiddle { field, .. }) if field == "y.a"
    ));
}

#[test]
fn a_mut_parameter_is_refilled_on_every_way_out() {
    let mutable = Some(ArgConvention::Mut);
    let program = function(vec![take(X, 1)], returns(), mutable);
    assert!(matches!(
        verdict(&program),
        Err(OwnershipError::ReferenceParameterLeftUninitialized { var, .. }) if var == "x"
    ));
    let unreachable = function(vec![take(X, 1)], MirTerm::Unreachable, mutable);
    assert_eq!(verdict(&unreachable), Ok(()));
}

#[test]
fn a_module_scope_store_refilling_a_maybe_moved_field_is_rejected() {
    let field_of_y = || place(Y, &nominal(), vec![(Proj::Field("a".into()), nominal())]);
    let branch = if_else(yields(vec![define(Y, 1)]), yields(Vec::new()));
    let store = MirInstr::Store {
        place: field_of_y(),
        src: Reg(1),
    };
    let mut program = function(vec![take(X, 1), branch, store], returns(), None);
    program.functions[0].0 = super::MODULE_INITIALIZER.to_string();
    program.declarations.functions[0].lowered_name = super::MODULE_INITIALIZER.to_string();
    assert_eq!(maybe_moved(verdict(&program)), "y.a");
}
