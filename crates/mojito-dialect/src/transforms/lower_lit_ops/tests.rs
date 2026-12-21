//! The op phase over hand-built bodies keeping their slots, which MIR's
//! verifier accepts: each prints as its golden under `expected/`
//! (`UPDATE_EXPECT=1` rewrites it), and no lifetime-only marker, consuming
//! load at index 0, truth test with a known operand, or reference pack is
//! left.

use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::printable::Printable;

use mojito_common::literal::IntLiteral;

use mojito_ir::{Const, Reg};
use mojito_mir::mir::{MirInstr, MirProgram};
use mojito_types::ct::ScalarConversion;
use mojito_types::param_expr::ParamContext;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::Ty;

use super::{is_marker, lower_lit_ops};
use crate::export::export_program;
use crate::kgen::call::FuncSymbolAttr;
use crate::kgen::call::tests::declaration;
use crate::lit::ownership::tests::every_ownership_form;
use crate::lit::pack::RefPackCreateOp;
use crate::lit::pack::tests::every_reference_form;
use crate::lit::var::tests::{int, module, nominal, slotted};
use crate::mojito::lifecycle::{DestroyOp, PointerDestroyOp, PointerTakeOp, set_destructor};
use crate::mojito::scalar::ScalarTruthOp;
use crate::print::tests::prints_as;
use crate::rewriter::nested_ops;
use crate::transforms::callees::declared_signature;
use crate::types::ExportContext;

/// Run the op phase over `program` imported keeping its slots, check
/// that it verifies, prints as the golden `name` under `expected/`, and
/// exports, and return the context and module for further checks.
fn lowers_to_expected(
    name: &str,
    program: &MirProgram,
) -> (Context, pliron::builtin::ops::ModuleOp) {
    assert_eq!(
        mojito_mir::mir::verify::verify(program),
        Vec::<String>::new()
    );
    let (mut ctx, module) = module(program);
    lower_lit_ops(&mut ctx, module, &program.declarations)
        .unwrap_or_else(|error| panic!("{}", error.disp(&ctx)));
    module
        .verify(&ctx)
        .unwrap_or_else(|error| panic!("{}", error.disp(&ctx)));
    prints_as(&ctx, module, "transforms/lower_lit_ops/expected", name);
    export_program(
        &ctx,
        &ExportContext::from(ParamContext::new()),
        module,
        &|_| None,
    )
    .unwrap_or_else(|error| panic!("{}", error.disp(&ctx)));
    (ctx, module)
}

/// Whether any op of `module` is one `keep` admits.
fn holds(
    ctx: &Context,
    module: pliron::builtin::ops::ModuleOp,
    keep: impl Fn(&Context, pliron::context::Ptr<Operation>) -> bool,
) -> bool {
    nested_ops(ctx, module.get_operation())
        .into_iter()
        .any(|op| keep(ctx, op))
}

/// `every_ownership_form` with its pointer destroy naming `S.__del__`,
/// which the program declares.
fn named_destroy() -> MirProgram {
    let mut program = every_ownership_form();
    for instruction in &mut program.functions[0].1.body.instrs {
        if let MirInstr::PointerStorageDestroy { destructor, .. } = &mut **instruction {
            *destructor = Some(SymbolRef::new("S.__del__"));
        }
    }
    program
        .declarations
        .functions
        .push(declaration("S.__del__", &[nominal()], Ty::none()));
    program
}

#[test]
fn ownership_markers_and_pointer_loads_lower() {
    let (ctx, module) = lowers_to_expected(
        "ownership_markers_and_pointer_loads_lower",
        &every_ownership_form(),
    );
    assert!(!holds(&ctx, module, is_marker));
    assert!(!holds(&ctx, module, |ctx, op| {
        Operation::is_op::<PointerTakeOp>(op, ctx) || Operation::is_op::<PointerDestroyOp>(op, ctx)
    }));
    assert!(holds(
        &ctx,
        module,
        |ctx, op| Operation::is_op::<DestroyOp>(op, ctx)
    ));
}

#[test]
fn a_pointer_destroy_naming_its_destructor_calls_it() {
    let (ctx, module) = lowers_to_expected(
        "a_pointer_destroy_naming_its_destructor_calls_it",
        &named_destroy(),
    );
    assert!(!holds(&ctx, module, |ctx, op| {
        Operation::is_op::<PointerDestroyOp>(op, ctx)
    }));
}

#[test]
fn loans_keep_alives_and_reference_packs_lower() {
    let (ctx, module) = lowers_to_expected(
        "loans_keep_alives_and_reference_packs_lower",
        &every_reference_form(),
    );
    assert!(!holds(&ctx, module, is_marker));
    assert!(!holds(&ctx, module, |ctx, op| {
        Operation::is_op::<RefPackCreateOp>(op, ctx)
    }));
}

#[test]
fn truth_tests_lower() {
    let literal = IntLiteral::from(3);
    let cast = |dest, value| MirInstr::ScalarCast {
        dest: Reg(dest),
        value: Reg(value),
        target: ScalarConversion::Bool,
    };
    let program = slotted(
        0,
        &[],
        &[
            (0, Ty::int()),
            (1, Ty::bool()),
            (2, Ty::bool()),
            (3, Ty::bool()),
            (4, Ty::int_literal_of(&literal)),
            (5, Ty::bool()),
        ],
        vec![
            int(0, 5),
            cast(1, 0),
            MirInstr::Const {
                dest: Reg(2),
                k: Const::Bool(true),
            },
            cast(3, 2),
            MirInstr::Const {
                dest: Reg(4),
                k: Const::IntLiteral(literal.clone()),
            },
            cast(5, 4),
        ],
    );
    let (ctx, module) = lowers_to_expected("truth_tests_lower", &program);
    assert!(!holds(&ctx, module, |ctx, op| {
        Operation::is_op::<ScalarTruthOp>(op, ctx)
    }));
}

/// A death of a slot naming its destructor is refused: drop elaboration
/// calls each death it names.
#[test]
fn a_named_death_of_a_slot_is_refused() {
    let program = named_destroy();
    let (mut ctx, module) = module(&program);
    let destroy = nested_ops(&ctx, module.get_operation())
        .into_iter()
        .find(|op| Operation::is_op::<DestroyOp>(*op, &ctx))
        .expect("a slot's death");
    let signature = declared_signature(&ctx, &program.declarations, "S.__del__")
        .unwrap()
        .unwrap();
    let member = FuncSymbolAttr {
        symbol: "S.__del__".into(),
        arguments: Vec::new(),
        signature,
    };
    set_destructor(&ctx, destroy, Some(member));
    let error = lower_lit_ops(&mut ctx, module, &program.declarations).unwrap_err();
    assert!(
        error
            .disp(&ctx)
            .to_string()
            .contains("which drop elaboration calls"),
        "{}",
        error.disp(&ctx)
    );
}
