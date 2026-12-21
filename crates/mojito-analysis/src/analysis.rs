//! Stage 6: ownership and persistent-loan analysis over MIR.
//!
//! Mojo's move semantics: transferring a value with `^` (`y = x^`, `take(x^)`)
//! leaves the source **uninitialized**, so using it again is an error. This pass
//! walks each `MirFunction`'s structured regions, as upstream's
//! `CheckLifetimes` walks `hlcf`, tracking per variable whether it is
//! `Owned`, `Moved`, or — where control-flow paths disagree — `MaybeMoved`,
//! and per reference which interior-origin generations it carries; the loan
//! check reads the same regions. A use of a `Moved` variable is a
//! **use-after-move**; a use of a `MaybeMoved` one is a **conditional move**
//! (transferred on some paths but not others). Diagnostics carry the source
//! [`Span`](mojito_mir::mir::Span) of the offending use, recovered from the
//! MIR `SpanTable`.
//!
//! This is a distinct compiler stage after MIR lowering. The production
//! [`Compiler`](crate::compiler::Compiler) always runs it before drop elaboration
//! and VM execution. Backward liveness then builds on this move/init foundation
//! to insert ASAP drops in the same structured regions, which every later
//! phase reads until Pliron lowers them to LLVM blocks.

use copy_elision::elide_dying_copies;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use drop_values::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use drops::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use interior::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use loans::*;
pub use lower_lit::{LOWER_LIT, LOWER_MEMORY, lower_lit, lower_lit_types};
use mojito_common::error::OwnershipError;
use mojito_common::timing;
use mojito_hir::hir::VarId;
use mojito_mir::mir::loan_lattice::{
    CalleeRefParams, Lends, Loan, LoanAccess, LoanGenerationState, LoanPlace, access_conflict,
    convention_access, is_closure_storage, join_loan_generation_states, loan_conflict,
    mutable_reference_ty, reborrow_conflict, receiver_access,
};
use mojito_mir::mir::move_lattice::place_path;
pub use mojito_mir::mir::name_destructors;
use mojito_mir::mir::{
    MirBlock, MirDeclarations, MirFunction, MirInstr, MirInteriorOrigin, MirIntrinsicSubscript,
    MirPlace, MirProgram, MirSubscriptArg, MirTerm, Proj, Reg, Signature, lower_copies_and_moves,
};
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use moves::*;
pub use opt::{OptError, opt};
pub use passes::{BodiesPass, BodyPass, ELABORATE_DROPS, Pass, pass_named, pass_names};
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use receiver_drops::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use region_walk::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use register_loans::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use scan::*;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use store_drops::*;

pub fn check_ownership_checked(
    program: &mojito_checked::checked::CheckedProgram,
) -> Result<(), OwnershipError> {
    check_ownership_program(&mojito_mir::mir::lower_checked_program(program))
}

/// Run the ownership analysis over a lowered program.
///
/// This is the standalone-MIR core the pipeline composes with `mir::verify`
/// so production MIR is fully verified before execution; it runs on `hlcf`
/// regions as upstream's `CheckLifetimes` does, before `LowerControlFlow`.
///
/// Per function, the lifetime scan (moves and interior origins in one
/// walk) and the loan check read the structured body, which stays
/// structured for drop elaboration. A body already lowered (MIR text) is
/// scanned as blocks.
///
/// An imported package's bodies were analyzed when it was built; a call
/// into one reads its reference-parameter mask from the package's function
/// table.
pub fn check_ownership_program(prog: &MirProgram) -> Result<(), OwnershipError> {
    check_ownership_program_with(prog, None)
}

/// The check of one function's initialization, moves, and interior
/// origins, by its name.
///
/// It is upstream's `CheckLifetimes` as the dialects' port runs it
/// (`mojito_dialect::transforms::check_lifetimes`), the module-scope refill
/// check of `__toplevel__` included.
pub type LifetimesCheck<'a> = &'a mut dyn FnMut(&str) -> Result<(), OwnershipError>;

/// The check of one function's loans of places, by its name, its calls'
/// places classified by the program's callee table.
pub type LoansCheck<'a> =
    &'a mut dyn FnMut(&str, &CalleeRefParams<'_>) -> Result<(), OwnershipError>;

/// The checks the dialects' port runs in place of MIR's, function by
/// function: its lifetimes, then its loans.
pub struct DialectChecks<'a> {
    pub lifetimes: LifetimesCheck<'a>,
    pub loans: LoansCheck<'a>,
}

/// [`check_ownership_program`], with each function's lifetimes and loans
/// checked by `dialects` when given; MIR's own checks otherwise.
///
/// # Errors
///
/// The first violation, function by function in program order.
pub fn check_ownership_program_with(
    prog: &MirProgram,
    mut dialects: Option<DialectChecks<'_>>,
) -> Result<(), OwnershipError> {
    let MirProgram {
        functions,
        declarations,
        ..
    } = prog;
    let masks: Vec<(String, Vec<bool>)> = functions
        .iter()
        .map(|(name, _)| (name.clone(), declarations.signature(name).ref_mask()))
        .collect();
    let callees = CalleeRefParams::of(declarations, &masks);
    timing::count("functions", functions.len() as u64);
    for (name, f) in functions {
        {
            let _lifetimes = timing::span("lifetimes");
            if let Some(dialects) = dialects.as_mut() {
                (dialects.lifetimes)(name)?;
            } else {
                analyze_lifetimes(f, declarations.signature(name), declarations)?;
                if name == "__toplevel__" {
                    module_scope_maybe_moved_refill(f, declarations)?;
                }
            }
        }
        {
            let _loans = timing::span("loans");
            match dialects.as_mut() {
                Some(dialects) => (dialects.loans)(name, &callees)?,
                None => analyze_loans(f, declarations, &callees)?,
            }
        }
    }
    Ok(())
}

// --- Liveness + ASAP drop elaboration ---------------------------------------

/// Elaborate ASAP destruction across a whole program.
///
/// After each value's last use, splice a `DropVar`, or a `DropPlace` of a
/// field a store redefines; before each store that overwrites a field the
/// walk does not follow, splice a `DropPlace`.
///
/// Each body stays structured, as upstream's `DestructorInsertion` leaves
/// `hlcf`: the VM runs it as it stands, and Pliron lowers its region ops to
/// LLVM blocks as `LowerControlFlow` does.
///
/// Applied by the VM before execution so a struct's `__deinit__` fires at the
/// value's last use (not at scope end), a replaced field's included.
pub fn elaborate_drops_program(prog: MirProgram) -> MirProgram {
    let functions = prog
        .functions
        .into_iter()
        .map(|(name, f)| {
            // Module-scope (`__toplevel__`) variables live until program end, so
            // they are not ASAP-dropped — that also keeps their final values
            // intact for the CLI/`bindings()` global dump (a `DropVar` would
            // clear the slot).
            let elaborated = if name == "__toplevel__" {
                let mut f = f;
                elaborate_store_drops(&mut f, &name, &prog.declarations, &|_, _| false);
                finish_module_initializer_drops(f, &prog.declarations)
            } else {
                elaborate_drops_function(&name, f, &prog.declarations)
            };
            (name, elaborated)
        })
        .collect();
    MirProgram {
        functions,
        declarations: prog.declarations,
        invariant_errors: prog.invariant_errors,
    }
}

/// [`elaborate_drops_program`] for the one function `name` of a program
/// whose declarations are `declarations`: an imported package's body is
/// drop-elaborated as it is materialized.
pub fn elaborate_drops_function(
    name: &str,
    mut function: MirFunction,
    declarations: &MirDeclarations,
) -> MirFunction {
    let receiver = initializer_receiver_entry(&function, name, declarations).map(|(slot, _)| slot);
    let signature = declarations.signature(name);
    let values = drop_values(name, &function, declarations);
    store_drops(&mut function, name, declarations, &values);
    let mut elaborated = elaborate_drops(function, signature, receiver, &values, declarations);
    refine_receiver_drops(&mut elaborated, name, declarations);
    finish_drop_elaboration(name, elaborated, declarations)
}

/// The steps of [`elaborate_drops_function`] after the destructor
/// insertion and the drops of a partly built receiver, over their output
/// `elaborated`.
///
/// They are, over the body of the function `name`, copy elision, upstream's
/// `optimizeCopyDestroys`, then the steps after it
/// ([`finish_after_copy_elision`]). The store drops, the insertion, the
/// receiver's drops, and copy elision run on MIR or on the dialects
/// (`mojito_dialect::transforms::check_lifetimes`).
pub fn finish_drop_elaboration(
    name: &str,
    mut elaborated: MirFunction,
    declarations: &MirDeclarations,
) -> MirFunction {
    elide_dying_copies(&mut elaborated, declarations);
    finish_after_copy_elision(name, elaborated, declarations)
}

/// The steps of drop elaboration after copy elision, over its output
/// `elaborated`, the body of the function `name`.
///
/// Copy elision erases the loads and references it folds, and their
/// registers' types and spans go with them first, as MLIR erases a value's
/// with the op defining it; the register count stays, so a register made
/// later is numbered past every one copy elision erased. Then come the
/// destructor calls ([`emit_destructor_calls`]) and the steps after them
/// ([`finish_after_destructor_calls`]).
pub fn finish_after_copy_elision(
    name: &str,
    mut elaborated: MirFunction,
    declarations: &MirDeclarations,
) -> MirFunction {
    mojito_mir::mir::retire_unnamed_registers(&mut elaborated);
    emit_destructor_calls(name, &mut elaborated, declarations);
    finish_after_destructor_calls(elaborated, declarations)
}

/// The destructor calls of drop elaboration, upstream's
/// `emitDestructorCall`, over `function`, the body of the function `name`
/// after copy elision.
///
/// Each pack drop is refined per element, each dying memory-only register
/// stored to a slot of its own, and every death names its destructor and
/// is lowered to that destructor's call.
pub fn emit_destructor_calls(
    name: &str,
    function: &mut MirFunction,
    declarations: &MirDeclarations,
) {
    let pack = declarations
        .signature(name)
        .declaration()
        .and_then(mojito_mir::mir::owned_pack_slot);
    mojito_mir::mir::refine_pack_drops(function, pack, &|ty| declarations.drop_runs_no_code(ty));
    drop_registers_through_storage(function, declarations);
    name_destructors(function, declarations);
}

/// The steps of drop elaboration after its destructor calls, over their
/// output `elaborated`: constructor naming and the lowering of copies and
/// moves, then the retirement of the registers no op names.
///
/// The dialects' copy of the naming and the lowering is
/// `LifetimeCheck::lower_copies_and_moves`, which this is the oracle of.
pub fn finish_after_destructor_calls(
    mut elaborated: MirFunction,
    declarations: &MirDeclarations,
) -> MirFunction {
    mojito_mir::mir::name_constructors(&mut elaborated, declarations);
    lower_copies_and_moves(&mut elaborated, &|name| declarations.function(name), true);
    mojito_mir::mir::retire_unnamed_registers(&mut elaborated);
    elaborated
}

/// The steps of drop elaboration over the module initializer `function`
/// after its store drops.
///
/// They are destructor naming and the steps after it
/// ([`finish_module_initializer_after_destructor_calls`]). Its values live
/// to the program's end, so it has no other death.
pub fn finish_module_initializer_drops(
    mut function: MirFunction,
    declarations: &MirDeclarations,
) -> MirFunction {
    name_destructors(&mut function, declarations);
    finish_module_initializer_after_destructor_calls(function, declarations)
}

/// The lowering of the copies and moves of the module initializer
/// `function`, after its destructor naming, which the dialects'
/// `LifetimeCheck::lower_copies_and_moves` copies.
fn finish_module_initializer_after_destructor_calls(
    mut function: MirFunction,
    declarations: &MirDeclarations,
) -> MirFunction {
    lower_copies_and_moves(&mut function, &|name| declarations.function(name), true);
    function
}

/// The layout of the values of `function`, the body of the function
/// `name`, before its store drops.
fn drop_values(name: &str, function: &MirFunction, declarations: &MirDeclarations) -> DropValues {
    let owned = mojito_mir::mir::RegisterEnds::new(function, declarations).owned_registers();
    let rules = mojito_mir::mir::value_set::RootRules::new(
        name,
        function.n_params,
        &function.var_names,
        declarations,
    );
    DropValues::new(
        function,
        declarations.signature(name),
        declarations,
        &owned,
        &rules,
    )
}

/// The drops before the stores of `function`, the body of the function
/// `name` whose values `values` lays out, overwriting a part the walk
/// does not follow.
fn store_drops(
    function: &mut MirFunction,
    name: &str,
    declarations: &MirDeclarations,
    values: &DropValues,
) {
    elaborate_store_drops(function, name, declarations, &|instr, place| {
        values.defines_part(place) || values.rewrite(instr).is_some()
    });
}

mod copy_elision;
mod drop_values;
mod drops;
mod interior;
mod loans;
mod lower_lit;
mod moves;
mod opt;
mod passes;
mod receiver_drops;
mod region_walk;
mod register_loans;
mod scan;
mod store_drops;

#[cfg(test)]
mod constant_tuple_place_tests {
    use super::*;
    use mojito_ast::ast::ArgConvention;
    use mojito_mir::mir::loan_lattice::places_overlap;
    use mojito_mir::mir::{MirFunctionDeclaration, SpanTable};
    use mojito_types::types::Ty;

    fn place(projection: Proj) -> LoanPlace {
        let mut place = MirPlace::root(0, None);
        place.proj.push(projection);
        LoanPlace::of(&place)
    }

    #[test]
    fn constant_tuple_indices_are_disjoint_but_dynamic_indices_overlap_them() {
        let first = place(Proj::ConstIndex(0));
        let second = place(Proj::ConstIndex(1));
        let dynamic = place(Proj::Index(Reg(0)));
        assert!(!places_overlap(&first, &second));
        assert!(places_overlap(&first, &dynamic));
        assert!(places_overlap(&dynamic, &second));
    }

    #[test]
    fn ownership_tracks_constant_tuple_elements_independently() {
        let mut state = Node::owned();
        state.do_move(&[Key::ConstIndex(0)]);
        assert_eq!(state.read(&[Key::ConstIndex(0)]).0, Own::Moved);
        assert_eq!(state.read(&[Key::ConstIndex(1)]).0, Own::Owned);
        assert_eq!(state.read(&[Key::Index]).0, Own::Moved);
    }

    #[test]
    fn self_is_never_droppable_even_when_its_stable_slot_is_not_leading() {
        let function = MirFunction {
            body: MirBlock::default(),
            n_regs: 0,
            n_vars: 3,
            var_names: vec!["argument".into(), "self".into(), "local".into()],
            n_params: 1,
            ref_bindings: std::collections::BTreeSet::new(),
            var_tys: HashMap::new(),
            error_slot: None,
            entry_regs: Vec::new(),
            spans: SpanTable::default(),
            reg_types: HashMap::new(),
            removed_params: Vec::new(),
            callee_removed_params: Vec::new(),
            callee_removed_args: Vec::new(),
            removed_args: Vec::new(),
            lowered_calls: Vec::new(),
            fresh_splices: Vec::new(),
        };

        assert!(!droppable_root(
            function.n_params,
            &function.var_names,
            Signature::undeclared(),
            1
        ));
        assert!(droppable_root(
            function.n_params,
            &function.var_names,
            Signature::undeclared(),
            2
        ));
    }

    #[test]
    fn consuming_receivers_are_droppable_roots_of_the_callee() {
        let function = MirFunction {
            body: MirBlock::default(),
            n_regs: 0,
            n_vars: 3,
            var_names: vec!["self".into(), "other".into(), "local".into()],
            n_params: 2,
            ref_bindings: std::collections::BTreeSet::new(),
            var_tys: HashMap::new(),
            error_slot: None,
            entry_regs: Vec::new(),
            spans: SpanTable::default(),
            reg_types: HashMap::new(),
            removed_params: Vec::new(),
            callee_removed_params: Vec::new(),
            callee_removed_args: Vec::new(),
            removed_args: Vec::new(),
            lowered_calls: Vec::new(),
            fresh_splices: Vec::new(),
        };
        let mut declaration =
            MirFunctionDeclaration::positional("f", [("other".to_string(), Ty::int())], Ty::none());
        declaration.has_receiver = true;
        declaration.receiver_convention = Some(ArgConvention::Deinit);
        let droppable = |declaration: &MirFunctionDeclaration, slot| {
            droppable_root(
                function.n_params,
                &function.var_names,
                Signature::of(Some(declaration)),
                slot,
            )
        };
        assert!(droppable(&declaration, 0));
        assert!(!droppable(&declaration, 1));

        declaration.receiver_convention = None;
        assert!(!droppable(&declaration, 0));
        declaration.receiver_convention = Some(ArgConvention::Var);
        assert!(droppable(&declaration, 0));
    }
}

#[cfg(test)]
mod interior_origin_tests {
    use super::*;
    use mojito_common::token::SourceSpan;
    use mojito_mir::mir::{LoopLabel, MirHandler, MirLoan, SpanTable, TryLabel, UseMode};
    use mojito_types::origin::OriginSeg;
    use mojito_types::types::Ty;
    use std::collections::HashMap;

    fn origin(path: Vec<OriginSeg>) -> MirInteriorOrigin {
        MirInteriorOrigin { root: 0, path }
    }

    fn element_origin() -> MirInteriorOrigin {
        origin(vec![OriginSeg::Interior("element".into())])
    }

    fn loan_with(mutable: bool, interior: Option<MirInteriorOrigin>) -> MirLoan {
        MirLoan {
            place: MirPlace::root(0, None),
            mutable,
            interior,
            shared: false,
            setup: false,
        }
    }

    fn establish(reference: VarId, marker: u32, interior: Option<MirInteriorOrigin>) -> MirInstr {
        establish_with(reference, marker, true, interior)
    }

    fn establish_with(
        reference: VarId,
        marker: u32,
        mutable: bool,
        interior: Option<MirInteriorOrigin>,
    ) -> MirInstr {
        MirInstr::EstablishLoans {
            reference,
            loans: vec![loan_with(mutable, interior)],
            marker: Reg(marker),
            dest_interior: None,
        }
    }

    fn invalidate(marker: u32) -> MirInstr {
        MirInstr::InvalidateInteriors {
            base: origin(Vec::new()),
            except: None,
            include_base_generation: false,
            marker: Reg(marker),
        }
    }

    fn use_reference(reference: VarId, dest: u32) -> MirInstr {
        MirInstr::UseVar {
            dest: Reg(dest),
            var: reference,
            mode: UseMode::BorrowShared,
            constructor: None,
        }
    }

    fn block(instrs: Vec<MirInstr>, term: MirTerm) -> MirBlock {
        MirBlock {
            instrs: mojito_mir::mir::unlocated(instrs),
            term,
        }
    }

    fn region(instrs: Vec<MirInstr>, term: MirTerm) -> MirBlock {
        block(instrs, term)
    }

    fn yields(instrs: Vec<MirInstr>) -> MirBlock {
        region(instrs, MirTerm::Yield(Vec::new()))
    }

    fn if_else(then: MirBlock, orelse: MirBlock) -> MirInstr {
        MirInstr::If {
            results: Vec::new(),
            cond: Reg(99),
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

    const BREAK: MirTerm = MirTerm::Break {
        label: Some(LoopLabel(0)),
        values: Vec::new(),
    };
    const CONTINUE: MirTerm = MirTerm::Continue {
        label: Some(LoopLabel(0)),
        values: Vec::new(),
    };

    fn function(blocks: MirBlock, spans: &[(u32, (usize, usize))]) -> MirFunction {
        let mut span_table = SpanTable::default();
        for (reg, span) in spans {
            span_table.0.insert(
                *reg,
                (SourceSpan::new(Some("interior.mojo".into()), *span), None),
            );
        }
        MirFunction {
            body: blocks,
            n_regs: 128,
            n_vars: 3,
            var_names: vec!["values".into(), "first".into(), "second".into()],
            n_params: 0,
            ref_bindings: std::collections::BTreeSet::new(),
            var_tys: HashMap::new(),
            error_slot: None,
            entry_regs: Vec::new(),
            spans: span_table,
            reg_types: HashMap::new(),
            removed_params: Vec::new(),
            callee_removed_params: Vec::new(),
            callee_removed_args: Vec::new(),
            removed_args: Vec::new(),
            lowered_calls: Vec::new(),
            fresh_splices: Vec::new(),
        }
    }

    #[test]
    fn invalidation_reports_use_and_mutation_spans() {
        let f = function(
            block(
                vec![
                    establish(1, 0, Some(element_origin())),
                    invalidate(1),
                    use_reference(1, 2),
                ],
                MirTerm::Return(None),
            ),
            &[(1, (10, 20)), (2, (30, 35))],
        );
        match analyze_lifetimes(&f, Signature::undeclared(), &MirDeclarations::default()) {
            Err(OwnershipError::InvalidatedInteriorReference {
                reference,
                origin,
                span,
                invalidated_at,
            }) => {
                assert_eq!(reference, "first");
                assert_eq!(origin, "values[\"element\"]");
                assert_eq!(span.span, (30, 35));
                assert_eq!(invalidated_at.span, (10, 20));
            }
            other => panic!("expected invalidated interior reference, got {other:?}"),
        }
    }

    #[test]
    fn invalidation_on_one_branch_rejects_use_after_join() {
        let f = function(
            block(
                vec![
                    establish(1, 0, Some(element_origin())),
                    if_else(yields(vec![invalidate(1)]), yields(Vec::new())),
                    use_reference(1, 2),
                ],
                MirTerm::Return(None),
            ),
            &[(1, (10, 20)), (2, (30, 35))],
        );
        assert!(matches!(
            analyze_lifetimes(&f, Signature::undeclared(), &MirDeclarations::default()),
            Err(OwnershipError::InvalidatedInteriorReference { .. })
        ));
    }

    #[test]
    fn invalidation_on_loop_backedge_rejects_maybe_stale_exit() {
        let exit = if_else(region(Vec::new(), BREAK), yields(Vec::new()));
        let f = function(
            block(
                vec![
                    establish(1, 0, Some(element_origin())),
                    labeled(region(vec![exit, invalidate(1)], CONTINUE)),
                    use_reference(1, 2),
                ],
                MirTerm::Return(None),
            ),
            &[(1, (10, 20)), (2, (30, 35))],
        );
        assert!(matches!(
            analyze_lifetimes(&f, Signature::undeclared(), &MirDeclarations::default()),
            Err(OwnershipError::InvalidatedInteriorReference { .. })
        ));
    }

    #[test]
    fn invalidation_before_a_break_from_a_try_reaches_the_loop_exit() {
        let body = MirInstr::Try {
            label: TryLabel(0),
            results: Vec::new(),
            body: Box::new(region(vec![invalidate(1)], BREAK)),
            handlers: vec![MirHandler::unreachable(None)],
            else_args: Vec::new(),
            orelse: None,
        };
        let f = function(
            block(
                vec![
                    establish(1, 0, Some(element_origin())),
                    labeled(region(vec![body], CONTINUE)),
                    use_reference(1, 2),
                ],
                MirTerm::Return(None),
            ),
            &[(1, (10, 20)), (2, (30, 35))],
        );
        assert!(matches!(
            analyze_lifetimes(&f, Signature::undeclared(), &MirDeclarations::default()),
            Err(OwnershipError::InvalidatedInteriorReference { .. })
        ));
    }

    #[test]
    fn use_after_the_root_moves_is_a_use_of_the_uninitialized_root() {
        let moved = MirInstr::UseVar {
            dest: Reg(1),
            var: 0,
            mode: UseMode::Move,
            constructor: None,
        };
        let f = function(
            block(
                vec![
                    establish(1, 0, Some(element_origin())),
                    moved,
                    use_reference(1, 2),
                ],
                MirTerm::Return(None),
            ),
            &[(1, (10, 20)), (2, (30, 35))],
        );
        match analyze_lifetimes(&f, Signature::undeclared(), &MirDeclarations::default()) {
            Err(OwnershipError::UseAfterMove { var, span }) => {
                assert_eq!(var, "values");
                assert_eq!(span.span, (30, 35));
            }
            other => panic!("expected a use of the uninitialized root, got {other:?}"),
        }
    }

    #[test]
    fn rebinding_installs_a_fresh_generation() {
        let f = function(
            block(
                vec![
                    establish(1, 0, Some(element_origin())),
                    invalidate(1),
                    establish(1, 2, Some(element_origin())),
                    use_reference(1, 3),
                ],
                MirTerm::Return(None),
            ),
            &[],
        );
        assert!(
            analyze_lifetimes(&f, Signature::undeclared(), &MirDeclarations::default()).is_ok()
        );
    }

    #[test]
    fn refresh_on_invalidating_branch_preserves_path_correlation() {
        let refresh = vec![invalidate(1), establish(1, 2, Some(element_origin()))];
        let f = function(
            block(
                vec![
                    establish(1, 0, Some(element_origin())),
                    if_else(yields(refresh), yields(Vec::new())),
                    use_reference(1, 3),
                ],
                MirTerm::Return(None),
            ),
            &[],
        );
        assert!(
            analyze_lifetimes(&f, Signature::undeclared(), &MirDeclarations::default()).is_ok()
        );
    }

    #[test]
    fn overlapping_interior_loans_are_not_exclusive() {
        // Two element generations over one list, even both mutable (nested
        // `for ref` loops), are generation-tracked rather than exclusive.
        let f = function(
            block(
                vec![
                    establish(1, 0, Some(element_origin())),
                    establish(2, 1, Some(element_origin())),
                    use_reference(1, 2),
                    use_reference(2, 3),
                ],
                MirTerm::Return(None),
            ),
            &[],
        );
        assert!(analyze_loans(&f, &MirDeclarations::default(), &CalleeRefParams::new()).is_ok());
    }

    #[test]
    fn mutable_interior_loan_coexists_with_a_live_whole_place_loan() {
        // A `for ref` loop's mutable element loan established while a shared
        // whole-place view of the list lives, and the symmetric view taken
        // inside such a loop: a loan borrows nothing exclusively.
        for (first, second) in [
            (
                establish_with(1, 0, false, None),
                establish_with(2, 1, true, Some(element_origin())),
            ),
            (
                establish_with(1, 0, true, Some(element_origin())),
                establish_with(2, 1, false, None),
            ),
        ] {
            let f = function(
                block(
                    vec![first, second, use_reference(1, 2), use_reference(2, 3)],
                    MirTerm::Return(None),
                ),
                &[],
            );
            assert!(
                analyze_loans(&f, &MirDeclarations::default(), &CalleeRefParams::new()).is_ok()
            );
        }
    }

    #[test]
    fn shared_interior_loan_coexists_with_a_shared_whole_place_loan() {
        // A value loop beside a live view reads only.
        let f = function(
            block(
                vec![
                    establish_with(1, 0, false, None),
                    establish_with(2, 1, false, Some(element_origin())),
                    use_reference(1, 2),
                    use_reference(2, 3),
                ],
                MirTerm::Return(None),
            ),
            &[],
        );
        assert!(analyze_loans(&f, &MirDeclarations::default(), &CalleeRefParams::new()).is_ok());
    }

    fn through_reference(reference: VarId) -> MirPlace {
        MirPlace {
            through: Some(reference),
            ..MirPlace::root(reference, None)
        }
    }

    #[test]
    fn an_unclassified_call_place_through_a_shared_reference_is_not_a_write() {
        // `show(pick(a))`: the reference result's handle, a `ref.make`
        // through the shared reference, passes to a slot whose convention
        // the MIR does not record, which the checker bound to the shared
        // reference.
        let call = MirInstr::Call {
            dest: Reg(3),
            func: mojito_mir::mir::FuncRef::named("unknown"),
            raises: None,
            args: vec![Reg(2)],
            capture_accesses: Vec::new(),
            param_arg_regs: Vec::new(),
            receiver: None,
            instantiated_args: Vec::new(),
            spread: None,
            result: None,
        };
        let address = MirInstr::MakeRef {
            dest: Reg(2),
            place: through_reference(1),
        };
        let mut f = function(
            block(
                vec![
                    establish_with(1, 0, false, None),
                    address,
                    call,
                    use_reference(1, 4),
                ],
                MirTerm::Return(None),
            ),
            &[],
        );
        f.reg_types.insert(
            2,
            mojito_types::types::TyKind::Ref(mojito_types::origin::RefTy {
                referent: Ty::int(),
                origin: mojito_types::origin::Origin::Untracked { mutable: false },
                mutability: mojito_types::origin::Mutability::Immutable,
                address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
            })
            .into(),
        );
        assert!(analyze_loans(&f, &MirDeclarations::default(), &CalleeRefParams::new()).is_ok());
    }

    #[test]
    fn a_store_through_a_shared_reference_conflicts() {
        let store = MirInstr::Store {
            place: through_reference(1),
            src: Reg(2),
        };
        let f = function(
            block(
                vec![
                    establish_with(1, 0, false, None),
                    store,
                    use_reference(1, 4),
                ],
                MirTerm::Return(None),
            ),
            &[],
        );
        assert!(matches!(
            analyze_loans(&f, &MirDeclarations::default(), &CalleeRefParams::new()),
            Err(OwnershipError::LoanConflict { .. })
        ));
    }

    #[test]
    fn overlapping_mutable_loans_coexist() {
        let f = function(
            block(
                vec![
                    establish(1, 0, None),
                    establish(2, 1, None),
                    use_reference(1, 2),
                    use_reference(2, 3),
                ],
                MirTerm::Return(None),
            ),
            &[],
        );
        assert!(analyze_loans(&f, &MirDeclarations::default(), &CalleeRefParams::new()).is_ok());
    }

    #[test]
    fn a_store_to_the_owner_coexists_with_a_live_loan() {
        let store = MirInstr::Store {
            place: MirPlace::root(0, None),
            src: Reg(4),
        };
        let f = function(
            block(
                vec![establish(1, 0, None), store, use_reference(1, 2)],
                MirTerm::Return(None),
            ),
            &[],
        );
        assert!(analyze_loans(&f, &MirDeclarations::default(), &CalleeRefParams::new()).is_ok());
    }

    #[test]
    fn a_move_in_an_if_arm_conflicts_with_a_reference_used_after_it() {
        let moved = MirInstr::MovePlace {
            dest: Reg(4),
            place: MirPlace::root(0, None),
        };
        let f = function(
            block(
                vec![
                    establish(1, 0, None),
                    if_else(yields(vec![moved]), yields(Vec::new())),
                    use_reference(1, 2),
                ],
                MirTerm::Return(None),
            ),
            &[],
        );
        assert!(matches!(
            analyze_loans(&f, &MirDeclarations::default(), &CalleeRefParams::new()),
            Err(OwnershipError::LoanConflict { .. })
        ));
    }

    #[test]
    fn a_move_inside_a_try_is_not_loan_checked() {
        let moved = MirInstr::MovePlace {
            dest: Reg(4),
            place: MirPlace::root(0, None),
        };
        let guarded = MirInstr::Try {
            label: TryLabel(0),
            results: Vec::new(),
            body: Box::new(region(vec![moved], MirTerm::TryYield(Vec::new()))),
            handlers: vec![MirHandler::unreachable(None)],
            else_args: Vec::new(),
            orelse: None,
        };
        let f = function(
            block(
                vec![establish(1, 0, None), guarded, use_reference(1, 2)],
                MirTerm::Return(None),
            ),
            &[],
        );
        assert!(analyze_loans(&f, &MirDeclarations::default(), &CalleeRefParams::new()).is_ok());
    }

    #[test]
    fn stale_uses_inside_try_handlers_are_checked() {
        let try_instr = MirInstr::Try {
            label: TryLabel(0),
            results: Vec::new(),
            body: Box::new(block(
                vec![invalidate(1)],
                MirTerm::TryRaise {
                    label: TryLabel(0),
                    handler: 0,
                    values: Vec::new(),
                },
            )),
            handlers: vec![MirHandler {
                error: None,
                args: Vec::new(),
                block: block(vec![use_reference(1, 3)], MirTerm::TryYield(Vec::new())),
            }],
            else_args: Vec::new(),
            orelse: None,
        };
        let f = function(
            block(
                vec![establish(1, 0, Some(element_origin())), try_instr],
                MirTerm::Return(None),
            ),
            &[(1, (10, 20)), (3, (30, 35))],
        );
        assert!(matches!(
            analyze_lifetimes(&f, Signature::undeclared(), &MirDeclarations::default()),
            Err(OwnershipError::InvalidatedInteriorReference { .. })
        ));
    }
}

#[cfg(test)]
mod structured_move_tests {
    use super::*;
    use mojito_mir::mir::{LoopLabel, MirFunctionDeclaration, MirHandler, TryLabel, UseMode};
    use mojito_types::types::Ty;

    const X: VarId = 0;
    const S: VarId = 1;

    fn block(instrs: Vec<MirInstr>, term: MirTerm) -> MirBlock {
        MirBlock {
            instrs: mojito_mir::mir::unlocated(instrs),
            term,
        }
    }

    fn function(instrs: Vec<MirInstr>, term: MirTerm) -> MirFunction {
        MirFunction {
            body: block(instrs, term),
            n_regs: 64,
            n_vars: 2,
            var_names: vec!["x".into(), "s".into()],
            n_params: 1,
            ..MirFunction::default()
        }
    }

    fn use_var(var: VarId, dest: u32, mode: UseMode) -> MirInstr {
        MirInstr::UseVar {
            dest: Reg(dest),
            var,
            mode,
            constructor: None,
        }
    }

    fn take(var: VarId, dest: u32) -> MirInstr {
        use_var(var, dest, UseMode::Move)
    }

    fn read(var: VarId, dest: u32) -> MirInstr {
        use_var(var, dest, UseMode::BorrowShared)
    }

    fn refill(var: VarId, src: u32) -> MirInstr {
        MirInstr::DefVar {
            var,
            src: Reg(src),
            binding_ty: None,
            in_place: false,
        }
    }

    fn field_a() -> MirPlace {
        let mut place = MirPlace::root(X, None);
        place.proj.push(Proj::Field("a".into()));
        place
    }

    fn if_else(then: MirBlock, orelse: MirBlock) -> MirInstr {
        MirInstr::If {
            results: Vec::new(),
            cond: Reg(60),
            then: Box::new(then),
            else_args: Vec::new(),
            elifs: Vec::new(),
            orelse: Box::new(orelse),
        }
    }

    fn yields(instrs: Vec<MirInstr>) -> MirBlock {
        block(instrs, MirTerm::Yield(Vec::new()))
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

    fn try_part(body: MirBlock) -> MirInstr {
        MirInstr::Try {
            label: TryLabel(0),
            results: Vec::new(),
            body: Box::new(body),
            handlers: vec![MirHandler::unreachable(None)],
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

    #[test]
    fn structured_if_joins_its_arms() {
        let f = function(
            vec![
                if_else(yields(vec![take(X, 1)]), yields(Vec::new())),
                read(X, 2),
            ],
            MirTerm::Return(None),
        );
        assert!(matches!(
            analyze_lifetimes(&f, Signature::undeclared(), &MirDeclarations::default()),
            Err(OwnershipError::ConditionallyMoved { .. })
        ));
    }

    #[test]
    fn structured_loop_carries_its_continue_state_back() {
        let exit = if_else(yields(Vec::new()), block(Vec::new(), BREAK));
        let f = function(
            vec![labeled(block(vec![exit, read(X, 1), take(X, 2)], CONTINUE))],
            MirTerm::Return(None),
        );
        assert!(matches!(
            analyze_lifetimes(&f, Signature::undeclared(), &MirDeclarations::default()),
            Err(OwnershipError::ConditionallyMoved { .. })
        ));
    }

    #[test]
    fn structured_break_from_a_try_reaches_its_loop() {
        let body = try_part(block(vec![take(X, 1)], BREAK));
        let f = function(
            vec![labeled(block(vec![body], CONTINUE)), read(X, 2)],
            MirTerm::Return(None),
        );
        assert!(matches!(
            analyze_lifetimes(&f, Signature::undeclared(), &MirDeclarations::default()),
            Err(OwnershipError::UseAfterMove { .. })
        ));
    }

    #[test]
    fn structured_break_from_a_try_refilled_after_the_loop_is_accepted() {
        let moved = MirInstr::MovePlace {
            dest: Reg(1),
            place: field_a(),
        };
        let body = try_part(block(vec![moved], BREAK));
        let store = MirInstr::Store {
            place: field_a(),
            src: Reg(2),
        };
        let f = function(
            vec![labeled(block(vec![body], CONTINUE)), store, read(X, 3)],
            MirTerm::Return(None),
        );
        assert!(
            analyze_lifetimes(&f, Signature::undeclared(), &MirDeclarations::default()).is_ok()
        );
    }

    #[test]
    fn structured_break_after_its_copied_finally_is_accepted() {
        let body = try_part(block(vec![take(X, 1), refill(X, 2)], BREAK));
        let f = function(
            vec![labeled(block(vec![body], CONTINUE)), read(X, 3)],
            MirTerm::Return(None),
        );
        assert!(
            analyze_lifetimes(&f, Signature::undeclared(), &MirDeclarations::default()).is_ok()
        );
    }

    #[test]
    fn structured_match_next_carries_its_state_to_the_next_case() {
        let test = if_else(
            yields(Vec::new()),
            block(vec![take(X, 1)], MirTerm::MatchNext(Vec::new())),
        );
        let f = function(
            vec![MirInstr::Match {
                results: Vec::new(),
                else_args: Vec::new(),
                cases: vec![
                    mojito_mir::mir::MirCase {
                        args: Vec::new(),
                        body: block(vec![test], MirTerm::MatchComplete(Vec::new())),
                    },
                    mojito_mir::mir::MirCase {
                        args: Vec::new(),
                        body: block(vec![read(X, 2)], MirTerm::MatchComplete(Vec::new())),
                    },
                ],
                orelse: Box::new(yields(Vec::new())),
            }],
            MirTerm::Return(None),
        );
        assert!(matches!(
            analyze_lifetimes(&f, Signature::undeclared(), &MirDeclarations::default()),
            Err(OwnershipError::UseAfterMove { .. })
        ));
    }

    #[test]
    fn structured_unreachable_checks_no_exit() {
        let mut f = function(vec![take(S, 1)], MirTerm::Unreachable);
        f.n_params = 2;
        let mut declaration = MirFunctionDeclaration::positional(
            "f",
            [("x".to_string(), Ty::int()), ("s".to_string(), Ty::int())],
            Ty::none(),
        );
        declaration.param_conventions[1] = Some(mojito_ast::ast::ArgConvention::Mut);
        let signature = Signature::of(Some(&declaration));
        assert!(analyze_lifetimes(&f, signature, &MirDeclarations::default()).is_ok());
        f.body.term = MirTerm::Return(None);
        assert!(matches!(
            analyze_lifetimes(&f, signature, &MirDeclarations::default()),
            Err(OwnershipError::ReferenceParameterLeftUninitialized { .. })
        ));
    }
}
