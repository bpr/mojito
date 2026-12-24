//! How a call splits its operands, and the helpers the dialects' tests
//! share. What each call op accepts and refuses is a case under
//! `tests/dialect_verifier/`.
//!
//! [`first`] and [`invalid`] read a module, as
//! [`verifier_case`](crate::print::tests::verifier_case) gives one. The other
//! helpers build a program as MIR, for the tests R3519 and R3520 name.

use std::collections::HashMap;

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::{Operation, verify_operation};
use pliron::printable::Printable;

use mojito_ast::lang_items::LangItem;
use mojito_checked::checked::{ResultConvention, StructConformance};
use mojito_checked::declaration::{
    FunctionDeclaration, FunctionProvenance, InlineLevel, StructDeclaration,
};
use mojito_ir::Reg;
use mojito_mir::mir::core::effects;
use mojito_mir::mir::{MirBlock, MirFunction, MirInstr, MirProgram, MirTerm};
use mojito_types::param_expr::ParamId;
use mojito_types::types::{GenericConstraint, ParamDecl, Ty};

use super::{CallIndirectOp, CallOp, RaiseEdgeInterface, verify_symbol_uses};
use crate::effects::{op_effects, would_be_trivially_dead};
use crate::import::import_program;
use crate::kgen::ops::GeneratorOp;
use crate::print::tests::verifier_case;
use crate::round_trip::{RoundTripError, round_trip};

/// The first op of `T` beneath `op`.
pub fn first<T: Op>(ctx: &Context, op: Ptr<Operation>) -> Option<Ptr<Operation>> {
    if Operation::is_op::<T>(op, ctx) {
        return Some(op);
    }
    op.deref(ctx).regions().find_map(|region| {
        region.deref(ctx).iter(ctx).find_map(|block| {
            block
                .deref(ctx)
                .iter(ctx)
                .find_map(|inner| first::<T>(ctx, inner))
        })
    })
}

/// The verifier's finding on `module`, which must hold `expected`.
pub fn invalid(ctx: &Context, module: ModuleOp, expected: &str) {
    let error = verify_operation(module.get_operation(), ctx)
        .and_then(|()| verify_symbol_uses(ctx, module, &|_| None))
        .unwrap_err();
    let message = error.disp(ctx).to_string();
    assert!(message.contains(expected), "`{expected}` not in {message}");
}

/// A declaration of `name(params) -> ret`, its parameters named `x0`, ….
pub fn declaration(name: &str, params: &[Ty], ret: Ty) -> FunctionDeclaration {
    let count = params.len();
    FunctionDeclaration {
        lowered_name: name.to_string(),
        param_names: (0..count).map(|index| format!("x{index}")).collect(),
        param_types: params.to_vec(),
        required: vec![true; count],
        defaults: vec![None; count],
        variadic: None,
        variadic_convention: None,
        variadic_index: None,
        kw_variadic: None,
        kw_variadic_convention: None,
        positional_only: None,
        keyword_only: None,
        param_decls: Vec::new(),
        has_receiver: false,
        receiver_convention: None,
        param_conventions: vec![None; count],
        ret_ty: ret,
        returns_reference: false,
        result_convention: ResultConvention::Direct,
        raises: false,
        error_ty: None,
        ref_params: vec![false; count],
        receiver_ref: None,
        availability: Vec::new(),
        enclosing: None,
        region_binders: Vec::new(),
        inline: InlineLevel::Automatic,
        provenance: FunctionProvenance::default(),
    }
}

/// The value parameter `n: Int` of `owner`.
pub fn value_param(owner: &str) -> ParamDecl {
    ParamDecl::Value {
        id: ParamId::new(owner, 0),
        name: "n".into(),
        ty: Ty::int(),
        default: None,
        callable_default: None,
        infer_only: false,
        keyword_only: false,
        variadic: false,
        constraints: Vec::new(),
    }
}

/// The body `f` with entry registers `entry` and other registers
/// `defined`, each with its type, holding `instrs` and `term`.
pub fn body(
    entry: &[(u32, Ty)],
    defined: &[(u32, Ty)],
    instrs: Vec<MirInstr>,
    term: MirTerm,
) -> MirFunction {
    let count = entry.len();
    let mut function = MirFunction {
        body: MirBlock {
            instrs: mojito_mir::mir::unlocated(instrs),
            term,
        },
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

/// `function` as the program's body `f`, beside `callees`, which declare
/// `f` as the body signs it ([`declared_body`]) unless they declare it.
pub fn program(function: MirFunction, mut callees: Vec<FunctionDeclaration>) -> MirProgram {
    if !callees.iter().any(|callee| callee.lowered_name == "f") {
        callees.push(declared_body("f", &function));
    }
    let mut program = MirProgram {
        functions: vec![("f".into(), function)],
        declarations: mojito_checked::declarations::Declarations::default(),
        invariant_errors: Vec::new(),
    };
    program.declarations.functions = callees;
    program
}

/// The declaration of the struct `name` holding `fields`,
/// `TrivialRegisterPassable` when `trivial`.
pub fn structure(name: &str, fields: &[(&str, Ty)], trivial: bool) -> StructDeclaration {
    StructDeclaration {
        name: name.to_string(),
        module: "probe".to_string(),
        fields: fields
            .iter()
            .map(|(field, ty)| ((*field).to_string(), ty.clone()))
            .collect(),
        param_decls: Vec::new(),
        explicit_destructors: HashMap::new(),
        provided_defaults: Vec::new(),
        explicit_destroy: None,
        conformances: Vec::new(),
        declared: trivial
            .then(|| StructConformance {
                trait_name: LangItem::TrivialRegisterPassable.name().to_string(),
                conditions: vec![GenericConstraint::Bool(true)],
            })
            .into_iter()
            .collect(),
        register_passable: trivial,
        transparent_wrapper: false,
        associated_types: Vec::new(),
        parameterized_associated_types: Vec::new(),
        associated_values: Vec::new(),
        parameterized_associated_values: Vec::new(),
        members: Vec::new(),
        witness_tables: Vec::new(),
    }
}

/// The declaration `name` of a hand-built body `function`: each parameter
/// at the type its entry binds, the result its last block returns, an `Int`
/// when it returns from no such block, and an `Error` raise when the body
/// keeps an error slot.
pub fn declared_body(name: &str, function: &MirFunction) -> FunctionDeclaration {
    let params: Vec<Ty> = (0..function.n_params)
        .map(|slot| mojito_mir::mir::body_slot_ty(function, slot).unwrap_or_else(Ty::none))
        .collect();
    let result = match &function.body.term {
        MirTerm::Return(None) => Some(Ty::none()),
        MirTerm::Return(Some(Reg(reg))) => function.reg_types.get(reg).cloned(),
        _ => None,
    };
    let mut declaration = declaration(name, &params, result.unwrap_or_else(Ty::int));
    declaration.raises = function.error_slot.is_some();
    declaration.error_ty = declaration.raises.then(Ty::error);
    declaration
}

pub fn unplaced(_: &mojito_common::token::SourceSpan) -> Option<mojito_ir::SourcePoint> {
    None
}

/// Round-trip a program MIR's verifier accepts, and count its ops.
pub fn crosses(program: &MirProgram) -> usize {
    assert_eq!(
        mojito_mir::mir::verify::verify(program),
        Vec::<String>::new()
    );
    round_trip(program, &unplaced, &|_| None)
        .unwrap_or_else(|error| panic!("{error}"))
        .ops
}

/// The import refusal of `program`, which must hold `expected`.
pub fn refused(program: &MirProgram, expected: &str) {
    let error = round_trip(program, &unplaced, &|_| None).unwrap_err();
    let RoundTripError::Refused(message) = &error else {
        panic!("expected a refusal `{expected}`, got {error}");
    };
    assert!(message.contains(expected), "`{expected}` not in {message}");
}

/// `program` imported into a fresh context, unverified.
pub fn module(program: &MirProgram) -> (Context, ModuleOp) {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let module = import_program(&mut ctx, program, &unplaced).unwrap();
    (ctx, module)
}

/// Each op of `program`'s body declares the effects of the MIR instruction
/// it stands for, by its core row, and one that has some is dead when its
/// results are exactly when the instruction is. A copy's answer differs: MIR
/// keeps one an instance may run a constructor for.
pub fn effects_cross(program: &MirProgram) {
    let (ctx, imported) = module(program);
    let (name, function) = &program.functions[0];
    let body = imported
        .get_body(&ctx, 0)
        .deref(&ctx)
        .iter(&ctx)
        .find_map(|op| Operation::get_op::<GeneratorOp>(op, &ctx))
        .map(|generator| generator.body(&ctx))
        .expect("the program's body");
    let ops: Vec<_> = body.deref(&ctx).iter(&ctx).collect();
    assert_eq!(ops.len(), function.body.instrs.len() + 1, "`{name}`");
    for (op, instruction) in ops.into_iter().zip(&function.body.instrs) {
        let declared = op_effects(&ctx, op);
        let what = format!("`{}` for {instruction:?}", Operation::get_opid(op, &ctx));
        assert_eq!(
            declared,
            effects(instruction, &function.reg_types),
            "{what}"
        );
        let copy = matches!(
            instruction.instr,
            MirInstr::CopyValue { .. } | MirInstr::VariantCopy { .. }
        );
        if !copy && !declared.free_of_effects() {
            assert_eq!(
                would_be_trivially_dead(&ctx, op),
                instruction.would_be_trivially_dead(&function.reg_types),
                "{what}"
            );
        }
    }
}

#[test]
fn a_raise_edge_splits_its_operands() {
    let (ctx, module) = verifier_case("kgen/call_raising");
    let op = first::<CallOp>(&ctx, module.get_operation()).unwrap();
    let call = Operation::get_op::<CallOp>(op, &ctx).unwrap();
    let operands = call.call_operands(&ctx).unwrap();
    assert_eq!(operands.arguments.len(), 1);
    assert!(operands.error_slot.is_some());
    assert_eq!(call.raise_flag(&ctx), Some(op.deref(&ctx).get_result(0)));
    assert_eq!(call.value_result(&ctx), Some(op.deref(&ctx).get_result(1)));
}

#[test]
fn an_indirect_call_keeps_its_callee_first() {
    let (ctx, module) = verifier_case("kgen/call_indirect_value");
    let op = first::<CallIndirectOp>(&ctx, module.get_operation()).unwrap();
    let call = Operation::get_op::<CallIndirectOp>(op, &ctx).unwrap();
    let operands = call.call_operands(&ctx).unwrap();
    assert_eq!(operands.leading, Some(op.deref(&ctx).get_operand(0)));
    assert_eq!(operands.arguments, vec![op.deref(&ctx).get_operand(1)]);
}
