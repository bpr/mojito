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

/// The check of loans of places over hand-built bodies, each giving the
/// verdict MIR's check of the same shape gives (`mojito_analysis`'s
/// `interior_origin_tests`), and the reference liveness the backward walk
/// carries through a loop's back edge, an elif, a `match` case's next
/// state, and a raise into a handler.
mod loans {
    use mojito_common::token::SourceSpan;
    use mojito_mir::mir::loan_lattice::CalleeRefParams;
    use mojito_mir::mir::{MirElif, MirInteriorOrigin, MirLoan};
    use mojito_types::origin::{OriginSeg, ProjectionOperand};
    use pliron::operation::Operation;

    use super::*;
    use crate::kgen::ops::GeneratorOp;
    use crate::transforms::check_lifetimes::LifetimeCheck;
    use crate::transforms::lower_lit_types::module_functions;

    /// Slot 0, the local `values`; slots 1 and 2, the references `first`
    /// and `second`.
    const VALUES: u32 = 0;
    const FIRST: u32 = 1;
    const SECOND: u32 = 2;

    /// `f` over the locals `values`, `first`, and `second`, all `S`,
    /// holding `instrs`.
    fn function(instrs: Vec<MirInstr>) -> MirProgram {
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
        let slots = [
            ("values", nominal()),
            ("first", nominal()),
            ("second", nominal()),
        ];
        slotted(0, &slots, &defined, body)
    }

    /// The verdict of the check of loans alone over `program`.
    fn verdict(program: &MirProgram) -> Result<(), OwnershipError> {
        let (ctx, module) = module(program);
        let check = LifetimeCheck::new(&program.declarations);
        let callees = CalleeRefParams::new();
        for function in module_functions(&ctx, module) {
            if Operation::is_op::<GeneratorOp>(function, &ctx) {
                check
                    .check_loans(&ctx, function, &callees)
                    .unwrap_or_else(|error| panic!("{error:?}"))?;
            }
        }
        Ok(())
    }

    fn whole(root: u32) -> MirPlace {
        place(root, &nominal(), Vec::new())
    }

    fn element() -> MirInteriorOrigin {
        MirInteriorOrigin {
            root: VALUES,
            path: vec![OriginSeg::Interior(ProjectionOperand::Known(
                "element".to_string(),
            ))],
        }
    }

    /// `reference` holds one loan of `values`, a generation marked by
    /// `marker`.
    fn establish(
        reference: u32,
        marker: u32,
        mutable: bool,
        interior: Option<MirInteriorOrigin>,
    ) -> MirInstr {
        MirInstr::EstablishLoans {
            reference,
            loans: vec![MirLoan {
                place: whole(VALUES),
                mutable,
                interior,
                shared: false,
                setup: false,
            }],
            marker: Reg(marker),
            dest_interior: None,
        }
    }

    fn moved(dest: u32) -> MirInstr {
        move_place(dest, whole(VALUES))
    }

    fn conflict(place: &str, loan: &str) -> Result<(), OwnershipError> {
        Err(OwnershipError::LoanConflict {
            place: place.to_string(),
            loan: loan.to_string(),
            span: SourceSpan::new(None, (0, 0)),
        })
    }

    #[test]
    fn overlapping_interior_loans_are_not_exclusive() {
        let program = function(vec![
            establish(FIRST, 10, true, Some(element())),
            establish(SECOND, 11, true, Some(element())),
            read(FIRST, 12),
            read(SECOND, 13),
        ]);
        assert_eq!(verdict(&program), Ok(()));
    }

    #[test]
    fn interior_and_whole_place_loans_coexist() {
        for (first, second) in [(false, (true, Some(element()))), (true, (false, None))] {
            let interior = first.then(element);
            let program = function(vec![
                establish(FIRST, 10, first, interior),
                establish(SECOND, 11, second.0, second.1),
                read(FIRST, 12),
                read(SECOND, 13),
            ]);
            assert_eq!(verdict(&program), Ok(()));
        }
        let shared = function(vec![
            establish(FIRST, 10, false, None),
            establish(SECOND, 11, false, Some(element())),
            read(FIRST, 12),
            read(SECOND, 13),
        ]);
        assert_eq!(verdict(&shared), Ok(()));
    }

    #[test]
    fn overlapping_mutable_loans_coexist() {
        let program = function(vec![
            establish(FIRST, 10, true, None),
            establish(SECOND, 11, true, None),
            read(FIRST, 12),
            read(SECOND, 13),
        ]);
        assert_eq!(verdict(&program), Ok(()));
    }

    #[test]
    fn a_store_through_a_shared_reference_conflicts() {
        let mut through = whole(FIRST);
        through.through = Some(FIRST);
        let program = function(vec![
            establish(FIRST, 10, false, None),
            read(SECOND, 11),
            MirInstr::Store {
                place: through,
                src: Reg(11),
            },
            read(FIRST, 12),
        ]);
        assert_eq!(verdict(&program), conflict("first", "first"));
    }

    #[test]
    fn a_store_to_the_owner_coexists_with_a_live_loan() {
        let program = function(vec![
            establish(FIRST, 10, true, None),
            read(SECOND, 11),
            MirInstr::Store {
                place: whole(VALUES),
                src: Reg(11),
            },
            read(FIRST, 12),
        ]);
        assert_eq!(verdict(&program), Ok(()));
    }

    #[test]
    fn a_move_in_an_if_arm_conflicts_with_a_reference_used_after_it() {
        let program = function(vec![
            establish(FIRST, 10, true, None),
            if_else(yields(vec![moved(11)]), yields(Vec::new())),
            read(FIRST, 12),
        ]);
        assert_eq!(verdict(&program), conflict("values", "first"));
        let dead = function(vec![
            establish(FIRST, 10, true, None),
            read(FIRST, 12),
            if_else(yields(vec![moved(11)]), yields(Vec::new())),
        ]);
        assert_eq!(verdict(&dead), Ok(()));
    }

    #[test]
    fn a_move_inside_a_try_is_not_loan_checked() {
        let guarded = try_op(
            block(vec![moved(11)], MirTerm::TryYield(Vec::new())),
            block(Vec::new(), MirTerm::Unreachable),
        );
        let program = function(vec![
            establish(FIRST, 10, true, None),
            guarded,
            read(FIRST, 12),
        ]);
        assert_eq!(verdict(&program), Ok(()));
    }

    #[test]
    fn a_reference_read_on_the_next_iteration_is_live_at_the_back_edge() {
        let exit = || if_else(block(Vec::new(), BREAK), yields(Vec::new()));
        let move_arm = || if_else(yields(vec![moved(11)]), yields(Vec::new()));
        let program = function(vec![
            establish(FIRST, 10, true, None),
            labeled(block(vec![exit(), read(FIRST, 12), move_arm()], CONTINUE)),
        ]);
        assert_eq!(verdict(&program), conflict("values", "first"));
        let before = function(vec![
            establish(FIRST, 10, true, None),
            read(FIRST, 12),
            labeled(block(vec![exit(), move_arm()], CONTINUE)),
        ]);
        assert_eq!(verdict(&before), Ok(()));
    }

    #[test]
    fn a_reference_an_elif_arm_reads_is_live_before_the_if() {
        let elif = MirInstr::If {
            results: Vec::new(),
            cond: Reg(COND),
            then: Box::new(yields(Vec::new())),
            else_args: Vec::new(),
            elifs: vec![MirElif {
                cond_args: Vec::new(),
                cond: block(
                    Vec::new(),
                    MirTerm::ElifCond {
                        cond: Reg(COND),
                        values: Vec::new(),
                    },
                ),
                then_args: Vec::new(),
                then: yields(vec![read(FIRST, 12)]),
            }],
            orelse: Box::new(yields(Vec::new())),
        };
        let program = function(vec![establish(FIRST, 10, true, None), moved(11), elif]);
        assert_eq!(verdict(&program), conflict("values", "first"));
    }

    #[test]
    fn a_match_next_keeps_live_what_the_next_case_reads() {
        let cases = |first: MirTerm| MirInstr::Match {
            results: Vec::new(),
            else_args: Vec::new(),
            cases: vec![
                MirCase {
                    args: Vec::new(),
                    body: block(Vec::new(), first),
                },
                MirCase {
                    args: Vec::new(),
                    body: block(vec![read(FIRST, 12)], MirTerm::MatchComplete(Vec::new())),
                },
            ],
            orelse: Box::new(yields(Vec::new())),
        };
        let next = function(vec![
            establish(FIRST, 10, true, None),
            moved(11),
            cases(MirTerm::MatchNext(Vec::new())),
        ]);
        assert_eq!(verdict(&next), conflict("values", "first"));
        let complete = function(vec![
            establish(FIRST, 10, true, None),
            moved(11),
            cases(MirTerm::MatchComplete(Vec::new())),
        ]);
        assert_eq!(verdict(&complete), Ok(()));
    }

    #[test]
    fn a_raise_keeps_live_what_its_handler_reads() {
        let guarded = |term: MirTerm| {
            try_op(
                block(Vec::new(), term),
                block(vec![read(FIRST, 12)], MirTerm::TryYield(Vec::new())),
            )
        };
        let raise = MirTerm::TryRaise {
            label: TryLabel(0),
            handler: 0,
            values: Vec::new(),
        };
        let raised = function(vec![
            establish(FIRST, 10, true, None),
            moved(11),
            guarded(raise),
        ]);
        assert_eq!(verdict(&raised), conflict("values", "first"));
        let unraised = function(vec![
            establish(FIRST, 10, true, None),
            moved(11),
            guarded(MirTerm::TryYield(Vec::new())),
        ]);
        assert_eq!(verdict(&unraised), Ok(()));
    }
}
