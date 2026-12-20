//! Folds no case of `tests/mir_passes/canonicalize` spells, as no pass of
//! MIR's folds a `kgen.source_loc` before its resolution: each one reports
//! the constants MIR's `resolve_source_locations` folds it to, and folds in
//! `canonicalize` once inlining added more frames than its count names.

use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::{Operation, verify_operation};
use pliron::pass::AnalysisManager;

use mojito_common::token::SourceSpan;
use mojito_mir::mir::{
    Const, LoweredMir, MirInstr, MirProgram, MirTerm, Reg, SourcePoint, resolve_source_locations,
};
use mojito_types::ct::CtValue;
use mojito_types::types::{Ty, TyKind, nominal_type};

use crate::export::export_program;
use crate::import::import_concrete_program;
use crate::kgen::call::tests::{body, declared_body, first, program, unplaced};
use crate::kgen::constant::{ParamConstantOp, SourceLocOp, export_constant, resolve_source_loc};
use crate::lowering_detail::place_for_lowering;
use crate::transforms::pass_named;
use crate::types::ExportContext;

fn site(file: &str, start: usize) -> SourceSpan {
    SourceSpan::new(Some(file.into()), (start, start + 3))
}

/// `f`, whose `kgen.source_loc` of `count` frames out stands at the end of
/// `chain`, its register's span at offset 70.
fn located(count: i64, chain: &[SourceSpan]) -> MirProgram {
    let index = || Ty::new(TyKind::Index);
    let tuple = vec![index(), index(), Ty::new(TyKind::KgenString)];
    let tuple = nominal_type("Tuple", tuple.into_iter().map(Into::into).collect());
    let mut function = body(
        &[],
        &[(0, tuple)],
        vec![MirInstr::SourceLoc {
            dest: Reg(0),
            inline_count: Const::Value(CtValue::Index(count)),
            location: chain.to_vec(),
        }],
        MirTerm::Return(None),
    );
    function.spans.0.insert(0, (site("probe.mojo", 70), None));
    let mut declaration = declared_body("f", &function);
    declaration.ret_ty = Ty::none();
    program(function, vec![declaration])
}

/// Where the test's one source text places `span`: ten bytes a line.
fn locate(span: &SourceSpan) -> Option<SourcePoint> {
    let file = span.source.as_deref().filter(|file| *file != "lost.mojo")?;
    let start = i64::try_from(span.span.0).ok()?;
    Some(SourcePoint {
        line: start / 10 + 1,
        column: start % 10 + 1,
        file: format!("/src/{file}"),
    })
}

/// The values of the constants MIR folds `program`'s location to.
fn folded_by_mir(mut program: MirProgram) -> Vec<CtValue> {
    let function = &mut program.functions[0].1;
    assert!(resolve_source_locations(function, &locate));
    let values = function
        .body
        .instrs
        .iter()
        .filter_map(|op| match &op.instr {
            MirInstr::Const {
                k: Const::Value(value),
                ..
            } => Some(value.clone()),
            _ => None,
        });
    values.collect()
}

/// The values of the constants `program`'s location is, once nothing inlines
/// its function further.
fn folded(program: MirProgram) -> Vec<CtValue> {
    let (ctx, module) = &mut located_module(program);
    let location = first::<SourceLocOp>(ctx, *module).unwrap();
    let op = Operation::get_op::<SourceLocOp>(location, ctx).unwrap();
    let value = resolve_source_loc(ctx, op, &mut |ctx, made| {
        made.insert_before(ctx, location);
    })
    .unwrap();
    let result = location.deref(ctx).get_result(0);
    result.replace_all_uses_with(ctx, &value);
    Operation::erase(location, ctx);
    verify_operation(*module, ctx).unwrap();
    constant_values(ctx, *module)
}

/// `program`, imported and placed for the lowering.
fn located_module(program: MirProgram) -> (Context, Ptr<Operation>) {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let lowered = LoweredMir::verified(program).unwrap();
    let module = import_concrete_program(&mut ctx, &lowered, &locate).unwrap();
    place_for_lowering(&mut ctx, module, &unplaced, &locate).unwrap();
    (ctx, module.get_operation())
}

/// The values of the constants beside `module`'s first.
fn constant_values(ctx: &Context, module: Ptr<Operation>) -> Vec<CtValue> {
    let constant = first::<ParamConstantOp>(ctx, module).unwrap();
    let block = constant.deref(ctx).get_parent_block().unwrap();
    let values = block.deref(ctx).iter(ctx).filter_map(|op| value(ctx, op));
    values.collect()
}

fn value(ctx: &Context, op: Ptr<Operation>) -> Option<CtValue> {
    let constant = Operation::get_op::<ParamConstantOp>(op, ctx)?.constant(ctx)?;
    match export_constant(ctx, &ExportContext::default(), &constant).unwrap() {
        Const::Value(value) => Some(value),
        other => panic!("a location folds to values, not {other:?}"),
    }
}

#[test]
fn a_location_folds_to_the_site_its_count_names() {
    let chain = [
        site("std/debug.mojo", 12),
        site("probe.mojo", 34),
        site("probe.mojo", 56),
    ];
    for count in [-1, 0, 1, 2, 9] {
        let program = located(count, &chain);
        assert_eq!(folded(program.clone()), folded_by_mir(program), "{count}");
    }
    assert_eq!(
        folded(located(1, &chain)),
        [
            CtValue::Index(4),
            CtValue::Index(5),
            CtValue::KgenString("/src/probe.mojo".to_string()),
        ]
    );
}

/// With no chain, the site is the register's span, whatever the count.
#[test]
fn a_location_no_inliner_moved_folds_to_its_own_span() {
    for count in [0, 2] {
        let program = located(count, &[]);
        assert_eq!(folded(program.clone()), folded_by_mir(program));
    }
}

#[test]
fn a_site_no_text_holds_folds_to_the_unknown_location() {
    let program = located(0, &[site("lost.mojo", 1)]);
    let unknown = folded(program.clone());
    assert_eq!(unknown, folded_by_mir(program));
    assert_eq!(CtValue::Tuple(unknown), SourcePoint::unknown().value());
}

/// Upstream's op folds once inlining has counted its `inlineCount` down past
/// zero: before that, a later round of inlining may still move the site it
/// names. A chain of two sites counts one frame inlining added.
#[test]
fn canonicalize_folds_a_location_inlining_counted_past_its_count() {
    let chain = [site("std/debug.mojo", 12), site("probe.mojo", 34)];
    for (count, reached) in [(0, true), (1, false), (2, false)] {
        let (ctx, module) = &mut located_module(read_location(count, &chain));
        let mut pass = (pass_named("canonicalize").unwrap().build)(&[]);
        pass.run(*module, ctx, &mut AnalysisManager::default())
            .unwrap();
        verify_operation(*module, ctx).unwrap();
        assert_eq!(
            first::<SourceLocOp>(ctx, *module).is_none(),
            reached,
            "{count}"
        );
        if reached {
            let program = located(count, &chain);
            assert_eq!(constant_values(ctx, *module), folded_by_mir(program));
        }
    }
}

/// A location folds to several constants and the tuple they make, each named
/// after a register of its own, so the program exports.
#[test]
fn a_folded_location_exports() {
    let chain = [site("std/debug.mojo", 12), site("probe.mojo", 34)];
    let ctx = &mut Context::new();
    crate::register(ctx).unwrap();
    let lowered = LoweredMir::verified(read_location(0, &chain)).unwrap();
    let module = import_concrete_program(ctx, &lowered, &locate).unwrap();
    let mut pass = (pass_named("canonicalize").unwrap().build)(&[]);
    pass.run(module.get_operation(), ctx, &mut AnalysisManager::default())
        .unwrap();
    let exported = export_program(ctx, &ExportContext::default(), module, &|_| None).unwrap();
    let (_, function) = &exported.functions[0];
    assert_eq!(function.n_regs, 5);
    let constants = function
        .body
        .instrs
        .iter()
        .filter_map(|op| match &op.instr {
            MirInstr::Const {
                k: Const::Value(value),
                ..
            } => Some(value.clone()),
            _ => None,
        });
    assert_eq!(
        constants.collect::<Vec<_>>(),
        folded_by_mir(located(0, &chain))
    );
}

/// A location no inlining reached, such as `source_location()`'s own, is no
/// constant yet: a `nodebug` splice puts its call's site in its place.
#[test]
fn canonicalize_keeps_a_location_no_inlining_reached() {
    let chain = [site("std/reflection/location.mojo", 12)];
    let (ctx, module) = &mut located_module(read_location(0, &chain));
    let mut pass = (pass_named("canonicalize").unwrap().build)(&[]);
    pass.run(*module, ctx, &mut AnalysisManager::default())
        .unwrap();
    assert!(first::<SourceLocOp>(ctx, *module).is_some());
}

/// [`located`], returning the location, so it is not dead.
fn read_location(count: i64, chain: &[SourceSpan]) -> MirProgram {
    let mut program = located(count, chain);
    let function = &mut program.functions[0].1;
    function.body.term = MirTerm::Return(Some(Reg(0)));
    program.declarations.functions[0].ret_ty = function.reg_types[&0].clone();
    program
}
