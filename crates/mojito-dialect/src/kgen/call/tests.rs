//! How a call splits its operands, and the helpers the dialects' tests
//! share. What each call op accepts and refuses is a case under
//! `tests/dialect_verifier/`.
//!
//! [`first`] reads a module, as [`verifier_case`] gives one. The other
//! helpers build a program as MIR, for the tests R3520 names.

use std::collections::HashMap;

use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;

use mojito_ast::lang_items::LangItem;
use mojito_checked::checked::{ResultConvention, StructConformance};
use mojito_checked::declaration::{
    FunctionDeclaration, FunctionProvenance, InlineLevel, StructDeclaration,
};
use mojito_ir::Reg;
use mojito_mir::mir::{MirBlock, MirFunction, MirInstr, MirProgram, MirTerm};
use mojito_types::param_expr::ParamId;
use mojito_types::types::{GenericConstraint, ParamDecl, Ty};

use super::{CallIndirectOp, CallOp, RaiseEdgeInterface};
use crate::import::import_program;
use crate::print::tests::verifier_case;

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

/// `program` imported into a fresh context, unverified.
pub fn module(program: &MirProgram) -> (Context, ModuleOp) {
    let mut ctx = Context::new();
    crate::register(&mut ctx).unwrap();
    let module = import_program(&mut ctx, program, &unplaced).unwrap();
    (ctx, module)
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
