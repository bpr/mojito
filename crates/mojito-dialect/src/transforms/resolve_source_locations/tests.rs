//! Each `kgen.source_loc` folds to the constants MIR's
//! `resolve_source_locations` folds it to.

use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::{Operation, verify_operation};
use pliron::pass::{AnalysisManager, Pass};

use mojito_common::token::SourceSpan;
use mojito_mir::mir::{
    Const, LoweredMir, MirInstr, MirProgram, MirTerm, Reg, SourcePoint, resolve_source_locations,
};
use mojito_types::ct::CtValue;
use mojito_types::types::{Ty, TyKind, nominal_type};

use super::ResolveSourceLocationsPass;
use crate::import::import_concrete_for_lowering;
use crate::kgen::call::tests::{body, declared_body, first, program, unplaced};
use crate::kgen::constant::{ParamConstantOp, SourceLocOp, export_constant};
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

/// The values of the constants the pass folds `program`'s location to.
fn folded(program: MirProgram) -> Vec<CtValue> {
    let ctx = &mut Context::new();
    crate::register(ctx).unwrap();
    let lowered = LoweredMir::verified(program).unwrap();
    let module = import_concrete_for_lowering(ctx, &lowered, &unplaced, &locate).unwrap();
    let module = module.get_operation();
    ResolveSourceLocationsPass
        .run(module, ctx, &mut AnalysisManager::default())
        .unwrap();
    assert!(first::<SourceLocOp>(ctx, module).is_none());
    verify_operation(module, ctx).unwrap();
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
