//! The call ops: hand-built MIR bodies MIR's verifier accepts round-trip,
//! each malformed op is refused with its diagnostic, and each shape export
//! would not give back is refused on import.

use std::collections::HashMap;

use pliron::attribute::AttrObj;
use pliron::builtin::attributes::StringAttr;
use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::{Operation, verify_operation};
use pliron::printable::Printable;
use pliron::r#type::Typed;
use pliron::uniqued_any::Uniqued;

use mojito_ast::lang_items::LangItem;
use mojito_checked::checked::{CheckedResultAdapter, ResultConvention, StructConformance};
use mojito_checked::declaration::{
    FunctionDeclaration, FunctionProvenance, InlineLevel, StructDeclaration,
};
use mojito_ir::{
    ErrorSlot, FuncRef, MirCaptureAccess, MirParamArg, MirRefinedBound, MirResultAdapter,
    MirWitness, Raises, Reg,
};
use mojito_mir::mir::core::effects;
use mojito_mir::mir::{MirBlock, MirFunction, MirInstr, MirProgram, MirTerm};
use mojito_types::ct::CtValue;
use mojito_types::origin::{CallableEnvironment, CaptureAccess, Mutability, Origin, RefTy};
use mojito_types::param_expr::{ParamContext, ParamId};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    AddressSpaceSlot, FuncTy, GenericConstraint, GenericFuncTy, ParamDecl, TransferSet, Ty, TyArg,
    TyKind,
};

use super::{
    ATTR_KEY_CALLEE, CallIndirectOp, CallOp, CallOpInterface, CallParamOp, FuncSymbolAttr,
    GetWitnessAttr, RaiseEdgeInterface, verify_symbol_uses,
};
use crate::effects::{op_effects, would_be_trivially_dead};
use crate::import::import_program;
use crate::kgen::ops::{ExternGeneratorOp, GeneratorOp};
use crate::kgen::pog::OptionalNumber;
use crate::lit::origin::OriginPayload;
use crate::mojito::OptionalName;
use crate::mojito::call::{
    ATTR_KEY_MOJITO_CALL, ATTR_KEY_MOJITO_CALL_PARAM, ATTR_KEY_MOJITO_METHOD_CALL, CallAttr,
    CallMethodOp, CallParamAttr, MethodCallAttr, OptionalParam, PayloadParamArg,
    PayloadResultAdapter,
};
use crate::round_trip::{RoundTripError, round_trip};
use crate::types::{PayloadOriginKind, PayloadTyArg, import_type};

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

pub fn three() -> TyArg {
    TyArg::Val(
        ParamContext::detached()
            .constant(CtValue::Int(3))
            .expect("a constant"),
    )
}

pub fn func_ty(params: Vec<Ty>, ret: Ty) -> FuncTy {
    let count = params.len();
    FuncTy {
        environment: CallableEnvironment::default(),
        params,
        names: vec![String::new(); count],
        ret,
        required: vec![true; count],
        variadic: None,
        variadic_convention: None,
        kw_variadic: None,
        positional_only: None,
        keyword_only: None,
        raises: false,
        error: None,
        conventions: vec![None; count],
        ref_params: vec![None; count],
        ref_return: None,
        transfers: TransferSet::default(),
        defaults: None,
    }
}

fn call(dest: u32, callee: &str, args: &[u32]) -> MirInstr {
    MirInstr::Call {
        dest: Reg(dest),
        func: FuncRef::named(callee),
        raises: None,
        args: args.iter().copied().map(Reg).collect(),
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        receiver: None,
        instantiated_args: Vec::new(),
        spread: None,
        result: None,
    }
}

/// `f(x) = g(x)`, with `g(x: Int) -> Int` declared.
fn plain() -> MirProgram {
    let function = body(
        &[(0, Ty::int())],
        &[(1, Ty::int())],
        vec![call(1, "g", &[0])],
        MirTerm::Return(Some(Reg(1))),
    );
    program(
        function,
        vec![
            declaration("f", &[Ty::int()], Ty::int()),
            declaration("g", &[Ty::int()], Ty::int()),
        ],
    )
}

/// `f(x) = g[n = 3](x)`, `n`'s argument carried by the callee attribute
/// alone, with `g[n: Int](x: Int) -> Int` declared.
fn generic() -> MirProgram {
    let mut instruction = call(1, "g", &[0]);
    if let MirInstr::Call {
        param_arg_regs,
        instantiated_args,
        ..
    } = &mut instruction
    {
        *instantiated_args = vec![three()];
        *param_arg_regs = vec![MirParamArg {
            name: Some("n".into()),
            value: None,
            expr: None,
        }];
    }
    let function = body(
        &[(0, Ty::int())],
        &[(1, Ty::int())],
        vec![instruction],
        MirTerm::Return(Some(Reg(1))),
    );
    let mut g = declaration("g", &[Ty::int()], Ty::int());
    g.param_decls = vec![value_param("g")];
    program(function, vec![declaration("f", &[Ty::int()], Ty::int()), g])
}

/// The error slot's type.
fn slot_ty() -> Ty {
    Ty::kgen_pointer(Ty::error(), AddressSpaceSlot::Known(0))
}

/// `f(x, slot) raises = h(x)`, raising into `slot` with flag `%r3`, then
/// `after`, a call defining `%r4` if any, and the error region on `%r3`,
/// with `h(x: Int) raises -> Int` declared.
fn raising(after: Vec<MirInstr>, slot: ErrorSlot) -> MirProgram {
    let mut instruction = call(1, "h", &[0]);
    if let MirInstr::Call { raises, .. } = &mut instruction {
        *raises = Some(Raises {
            ty: Ty::error(),
            flag: Reg(3),
            error: slot,
        });
    }
    let region = MirInstr::If {
        results: Vec::new(),
        cond: Reg(3),
        then: Box::new(MirBlock {
            instrs: Vec::new(),
            term: MirTerm::ErrorReturn,
        }),
        elifs: Vec::new(),
        else_args: Vec::new(),
        orelse: Box::new(MirBlock {
            instrs: Vec::new(),
            term: MirTerm::Yield(Vec::new()),
        }),
    };
    // `after` defines `%r4` when it holds a call.
    let mut defined = vec![(1, Ty::int()), (3, Ty::bool())];
    if !after.is_empty() {
        defined.push((4, Ty::int()));
    }
    let mut instrs = vec![instruction];
    instrs.extend(after);
    instrs.push(region);
    let mut function = body(
        &[(0, Ty::int()), (2, slot_ty())],
        &defined,
        instrs,
        MirTerm::Return(Some(Reg(1))),
    );
    function.error_slot = Some(ErrorSlot::Address(Reg(2)));
    let mut f = declaration("f", &[Ty::int(), slot_ty()], Ty::int());
    f.raises = true;
    f.error_ty = Some(Ty::error());
    let mut h = declaration("h", &[Ty::int()], Ty::int());
    h.raises = true;
    h.error_ty = Some(Ty::error());
    program(
        function,
        vec![f, h, declaration("g", &[Ty::int()], Ty::int())],
    )
}

fn indirect(
    callee_ty: Ty,
    contract: Option<Ty>,
    args: Vec<TyArg>,
    decls: Vec<ParamDecl>,
) -> MirProgram {
    let instruction = MirInstr::CallIndirect {
        dest: Reg(2),
        callee: Reg(1),
        resolved: None,
        raises: None,
        args: vec![Reg(0)],
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        param_decls: decls,
        instantiated_contract: contract,
        instantiated_args: args,
        spread: None,
    };
    let function = body(
        &[(0, Ty::int()), (1, callee_ty.clone())],
        &[(2, Ty::int())],
        vec![instruction],
        MirTerm::Return(Some(Reg(2))),
    );
    program(
        function,
        vec![declaration("f", &[Ty::int(), callee_ty], Ty::int())],
    )
}

fn function_value() -> Ty {
    Ty::new(TyKind::Func(Box::new(func_ty(vec![Ty::int()], Ty::int()))))
}

fn generic_value() -> Ty {
    Ty::new(TyKind::GenericFunc(Box::new(GenericFuncTy {
        decls: vec![value_param("$contract")],
        func: func_ty(vec![Ty::int()], Ty::int()),
    })))
}

fn method_call(dest: u32, method: &str, resolved: &str) -> MirInstr {
    MirInstr::MethodCall {
        dest: Reg(dest),
        recv: Reg(0),
        method: method.into(),
        resolved: Some(SymbolRef::new(resolved)),
        raises: None,
        reference_result: None,
        result_adapter: None,
        args: Vec::new(),
        recv_writes: true,
        receiver_convention: None,
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        param_decls: Vec::new(),
        instantiated_args: Vec::new(),
        spread: None,
        refined_bound: None,
    }
}

fn reference() -> RefTy {
    RefTy {
        referent: Ty::int(),
        origin: Origin::Untracked { mutable: false },
        mutability: Mutability::Immutable,
        address_space: AddressSpaceSlot::Known(0),
    }
}

/// `f(x)` calling a method of `x` for each of `instrs`' results, then
/// returning `x`.
fn methods(instrs: Vec<MirInstr>, defined: &[(u32, Ty)]) -> MirProgram {
    let function = body(
        &[(0, Ty::int())],
        defined,
        instrs,
        MirTerm::Return(Some(Reg(0))),
    );
    program(function, vec![declaration("f", &[Ty::int()], Ty::int())])
}

/// A `refresult` call, a `__next__` through a trait-dispatch symbol with
/// its adapter, and one with every other field set.
fn every_method_field() -> MirProgram {
    let mut by_reference = method_call(1, "get", "Int.get");
    if let MirInstr::MethodCall {
        reference_result, ..
    } = &mut by_reference
    {
        *reference_result = Some(Box::new(reference()));
    }
    let mut next = method_call(2, "__next__", "__trait_dispatch.__next__$ov$");
    if let MirInstr::MethodCall { result_adapter, .. } = &mut next {
        *result_adapter = Some(Box::new(MirResultAdapter {
            kind: CheckedResultAdapter::CopyIteratorReference,
            constructor: Some(SymbolRef::new("Int.__copyinit__")),
        }));
    }
    let mut rest = method_call(3, "put", "Int.put");
    if let MirInstr::MethodCall {
        recv_writes,
        receiver_convention,
        refined_bound,
        param_decls,
        instantiated_args,
        ..
    } = &mut rest
    {
        *recv_writes = false;
        *receiver_convention = Some(mojito_ast::ast::ArgConvention::Mut);
        *refined_bound = Some(MirRefinedBound::boxed(vec!["Copyable".into()]));
        *param_decls = vec![value_param("Int.put")];
        *instantiated_args = vec![three()];
    }
    let mut program = methods(
        vec![by_reference, next, rest],
        &[
            (1, Ty::new(TyKind::Ref(reference()))),
            (2, Ty::int()),
            (3, Ty::int()),
        ],
    );
    program
        .declarations
        .functions
        .push(declaration("Int.__copyinit__", &[Ty::int()], Ty::int()));
    program
}

#[test]
fn a_call_round_trips() {
    assert_eq!(
        crosses(&plain()),
        5,
        "the module, two generators, a call, and a return"
    );
}

#[test]
fn a_call_with_a_value_and_compile_time_arguments_round_trips() {
    crosses(&generic());
}

#[test]
fn a_raising_call_and_its_error_region_round_trip() {
    let program = raising(Vec::new(), ErrorSlot::Address(Reg(2)));
    crosses(&program);
    crate::hlcf::tests::assert_defined_in_mir_order(&program);
}

#[test]
fn a_call_with_a_receiver_round_trips() {
    let mut program = plain();
    if let MirInstr::Call { receiver, .. } = &mut *program.functions[0].1.body.instrs[0] {
        *receiver = Some(Ty::int());
    }
    crosses(&program);
}

#[test]
fn an_indirect_call_of_a_function_value_round_trips() {
    crosses(&indirect(function_value(), None, Vec::new(), Vec::new()));
}

#[test]
fn an_indirect_call_of_a_generic_value_round_trips() {
    let contract = Ty::new(TyKind::Func(Box::new(func_ty(vec![Ty::int()], Ty::int()))));
    crosses(&indirect(
        generic_value(),
        Some(contract),
        vec![three()],
        vec![value_param("$contract")],
    ));
}

#[test]
fn a_method_call_round_trips_every_field() {
    crosses(&every_method_field());
}

#[test]
fn a_module_of_call_ops_prints_and_parses() {
    use pliron::irbuild::equivalence::{IGNORE_LOC_NAMES, operation_hash};
    use pliron::irfmt::parsers::spaced;
    use pliron::parsable::parse_from_str;

    for program in [
        generic(),
        raising(Vec::new(), ErrorSlot::Address(Reg(2))),
        every_method_field(),
    ] {
        let (ctx, module) = module(&program);
        verify_operation(module.get_operation(), &ctx).unwrap();
        let printed = module.get_operation().disp(&ctx).to_string();
        let mut other = Context::new();
        crate::register(&mut other).unwrap();
        let parsed =
            parse_from_str(spaced(Operation::top_level_parser()), &mut other, &printed).unwrap();
        verify_operation(parsed, &other).unwrap();
        assert_eq!(
            operation_hash(&other, parsed, &IGNORE_LOC_NAMES),
            operation_hash(&ctx, module.get_operation(), &IGNORE_LOC_NAMES)
        );
    }
}

#[test]
fn a_raise_edge_splits_its_operands() {
    let (ctx, module) = module(&raising(Vec::new(), ErrorSlot::Address(Reg(2))));
    let op = first::<CallOp>(&ctx, module.get_operation()).unwrap();
    let call = Operation::get_op::<CallOp>(op, &ctx).unwrap();
    let operands = call.call_operands(&ctx).unwrap();
    assert_eq!(operands.arguments.len(), 1);
    assert!(operands.error_slot.is_some());
    assert_eq!(call.raise_flag(&ctx), Some(op.deref(&ctx).get_result(0)));
    assert_eq!(call.value_result(&ctx), Some(op.deref(&ctx).get_result(1)));
}

/// The first `kgen.call` of `program` imported, with `edit` applied to it.
fn edited_call(
    program: &MirProgram,
    edit: impl FnOnce(&mut Context, Ptr<Operation>),
) -> (Context, ModuleOp) {
    let (mut ctx, module) = module(program);
    let op = first::<CallOp>(&ctx, module.get_operation()).unwrap();
    edit(&mut ctx, op);
    (ctx, module)
}

fn callee(ctx: &Context, op: Ptr<Operation>) -> FuncSymbolAttr {
    op.deref(ctx)
        .attributes
        .get::<FuncSymbolAttr>(&ATTR_KEY_CALLEE)
        .cloned()
        .unwrap()
}

fn set_callee(ctx: &Context, op: Ptr<Operation>, callee: FuncSymbolAttr) {
    op.deref_mut(ctx)
        .attributes
        .set(ATTR_KEY_CALLEE.clone(), callee);
}

#[test]
fn a_call_without_a_function_symbol_callee_is_refused() {
    let (ctx, module) = edited_call(&plain(), |ctx, op| {
        let callee: AttrObj = StringAttr::new("g".into()).into();
        op.deref_mut(ctx)
            .attributes
            .0
            .insert(ATTR_KEY_CALLEE.clone(), callee);
    });
    invalid(&ctx, module, "requires a `kgen.func_symbol` callee");
}

#[test]
fn a_call_short_of_its_compile_time_arguments_is_refused() {
    let (ctx, module) = edited_call(&generic(), |ctx, op| {
        let mut attr = callee(ctx, op);
        attr.arguments.clear();
        set_callee(ctx, op, attr);
    });
    invalid(&ctx, module, "carries 0 of its 1 compile-time arguments");
}

#[test]
fn a_call_with_an_unbound_origin_argument_is_refused() {
    let (ctx, module) = edited_call(&generic(), |ctx, op| {
        let mut attr = callee(ctx, op);
        attr.arguments = vec![PayloadTyArg::Origin {
            origin: Uniqued::new(ctx, OriginPayload::Unbound),
            kind: PayloadOriginKind::Origin,
        }];
        set_callee(ctx, op, attr);
    });
    invalid(&ctx, module, "a placeholder (origin_unbound)");
}

#[test]
fn a_call_with_two_results_and_no_slot_is_refused() {
    let mut program = plain();
    let function = &mut program.functions[0].1;
    function.body.instrs = vec![call(1, "k", &[]).into()];
    program
        .declarations
        .functions
        .push(declaration("k", &[], Ty::int()));
    let (mut ctx, module) = module(&program);
    let op = first::<CallOp>(&ctx, module.get_operation()).unwrap();
    let call = Operation::get_op::<CallOp>(op, &ctx).unwrap();
    let int = import_type(&ctx, &Ty::int()).unwrap();
    let bool = import_type(&ctx, &Ty::bool()).unwrap();
    let (callee, gap) = (call.callee(&ctx).unwrap(), call.gap(&ctx).unwrap());
    let two = CallOp::new(&mut ctx, callee, gap, Vec::new(), vec![bool, int]);
    two.get_operation().insert_before(&ctx, op);
    invalid(&ctx, module, "too few");
}

#[test]
fn a_spread_past_the_arguments_is_refused() {
    let (ctx, module) = edited_call(&plain(), |ctx, op| {
        op.deref_mut(ctx).attributes.set(
            ATTR_KEY_MOJITO_CALL.clone(),
            CallAttr {
                receiver: crate::kgen::pog::OptionalType::Absent,
                spread: OptionalNumber::Some(5),
                param_args: Vec::new(),
            },
        );
    });
    invalid(&ctx, module, "spreads argument 5 but passes 1 arguments");
}

#[test]
fn a_compile_time_register_on_a_call_is_refused() {
    let (mut ctx, module) = module(&generic());
    let op = first::<CallOp>(&ctx, module.get_operation()).unwrap();
    let call = Operation::get_op::<CallOp>(op, &ctx).unwrap();
    let argument = op.deref(&ctx).get_operand(0);
    let int = import_type(&ctx, &Ty::int()).unwrap();
    let gap = CallAttr {
        receiver: crate::kgen::pog::OptionalType::Absent,
        spread: OptionalNumber::Absent,
        param_args: vec![PayloadParamArg {
            name: OptionalName::Some("n".into()),
            value: true,
            expr: OptionalParam::Absent,
        }],
    };
    let callee = call.callee(&ctx).unwrap();
    let with_register = CallOp::new(&mut ctx, callee, gap, vec![argument, argument], vec![int]);
    with_register.get_operation().insert_before(&ctx, op);
    invalid(
        &ctx,
        module,
        "compile-time arguments are attributes; `g` carries 1 run-time registers",
    );
}

#[test]
fn a_raise_flag_of_int_type_is_refused() {
    let (ctx, module) = edited_call(
        &raising(Vec::new(), ErrorSlot::Address(Reg(2))),
        |ctx, op| {
            let int = import_type(ctx, &Ty::int()).unwrap();
            let flag = op.deref(ctx).get_result(0);
            flag.set_type(ctx, int);
        },
    );
    invalid(&ctx, module, "raise flag is typed as a condition");
}

#[test]
fn a_raising_call_without_its_error_region_is_refused() {
    let mut program = raising(Vec::new(), ErrorSlot::Address(Reg(2)));
    program.functions[0].1.body.instrs.pop();
    let (ctx, module) = module(&program);
    invalid(&ctx, module, "has no error region on its flag");
}

#[test]
fn a_result_read_before_the_error_region_is_refused() {
    let (ctx, module) = module(&raising(
        vec![call(4, "g", &[1])],
        ErrorSlot::Address(Reg(2)),
    ));
    invalid(
        &ctx,
        module,
        "is read before the error region decides it is defined",
    );
}

#[test]
fn an_indirect_call_of_an_int_is_refused() {
    let (ctx, module) = module(&indirect(Ty::int(), None, Vec::new(), Vec::new()));
    invalid(
        &ctx,
        module,
        "`kgen.call_indirect`'s callee is a `!kgen.func`",
    );
}

#[test]
fn a_generic_indirect_call_without_its_contract_is_refused() {
    let (ctx, module) = module(&indirect(
        generic_value(),
        None,
        vec![three()],
        vec![value_param("$contract")],
    ));
    invalid(&ctx, module, "carries its instantiated `!kgen.func`");
}

#[test]
fn indirect_parameter_metadata_unlike_the_callee_is_refused() {
    let contract = Ty::new(TyKind::Func(Box::new(func_ty(vec![Ty::int()], Ty::int()))));
    let (ctx, module) = module(&indirect(
        generic_value(),
        Some(contract),
        vec![three()],
        Vec::new(),
    ));
    invalid(
        &ctx,
        module,
        "parameter metadata does not match its callable contract",
    );
}

#[test]
fn an_indirect_call_keeps_its_callee_first() {
    let (ctx, module) = module(&indirect(function_value(), None, Vec::new(), Vec::new()));
    let op = first::<CallIndirectOp>(&ctx, module.get_operation()).unwrap();
    let call = Operation::get_op::<CallIndirectOp>(op, &ctx).unwrap();
    let operands = call.call_operands(&ctx).unwrap();
    assert_eq!(operands.leading, Some(op.deref(&ctx).get_operand(0)));
    assert_eq!(operands.arguments, vec![op.deref(&ctx).get_operand(1)]);
}

/// The first `mojito.call_method` of `program` imported, its gap edited.
fn edited_method(
    program: &MirProgram,
    edit: impl FnOnce(&mut MethodCallAttr),
) -> (Context, ModuleOp) {
    let (ctx, module) = module(program);
    let op = first::<CallMethodOp>(&ctx, module.get_operation()).unwrap();
    let call = Operation::get_op::<CallMethodOp>(op, &ctx).unwrap();
    let mut gap = call.gap(&ctx).unwrap();
    edit(&mut gap);
    op.deref_mut(&ctx)
        .attributes
        .set(ATTR_KEY_MOJITO_METHOD_CALL.clone(), gap);
    (ctx, module)
}

fn one_method() -> MirProgram {
    methods(vec![method_call(1, "put", "Int.put")], &[(1, Ty::int())])
}

#[test]
fn a_reference_result_of_a_value_type_is_refused() {
    let (ctx, module) = edited_method(&one_method(), |gap| gap.refresult = true);
    invalid(
        &ctx,
        module,
        "method-call reference ABI does not match its destination type",
    );
}

#[test]
fn a_copy_adapter_off_next_is_refused() {
    let (ctx, module) = edited_method(&one_method(), |gap| {
        gap.result_adapter = PayloadResultAdapter::CopyIteratorReference(OptionalName::Absent);
    });
    invalid(
        &ctx,
        module,
        "is not attached to a value-yielding __next__ call",
    );
}

#[test]
fn an_unresolved_spread_is_refused() {
    let (ctx, module) = edited_method(&one_method(), |gap| {
        gap.resolved = OptionalName::Absent;
        gap.spread = OptionalNumber::Some(0);
    });
    invalid(&ctx, module, "unresolved method call spreads argument 0");
}

/// `f(x)` copying `x` through the witness of its `Copyable` conformance.
fn one_witness() -> MirProgram {
    let call = MirInstr::CallParam {
        dest: Reg(1),
        callee: Box::new(MirWitness {
            ty: Ty::int(),
            trait_name: "Copyable".into(),
            requirement: SymbolRef::new("__trait_dispatch.copy$ov$"),
        }),
        recv: Some(Reg(0)),
        raises: None,
        reference_result: None,
        result_adapter: None,
        args: Vec::new(),
        recv_writes: false,
        receiver_convention: None,
        capture_accesses: Vec::new(),
        param_arg_regs: Vec::new(),
        param_decls: Vec::new(),
        instantiated_args: Vec::new(),
        spread: None,
    };
    methods(vec![call], &[(1, Ty::int())])
}

/// The first `kgen.call_param` of `program` imported, edited.
fn edited_witness_call(
    program: &MirProgram,
    edit: impl FnOnce(&Context, Ptr<Operation>, &mut CallParamAttr),
) -> (Context, ModuleOp) {
    let (ctx, module) = module(program);
    let op = first::<CallParamOp>(&ctx, module.get_operation()).unwrap();
    let call = Operation::get_op::<CallParamOp>(op, &ctx).unwrap();
    let mut gap = call.gap(&ctx).unwrap();
    edit(&ctx, op, &mut gap);
    op.deref_mut(&ctx)
        .attributes
        .set(ATTR_KEY_MOJITO_CALL_PARAM.clone(), gap);
    (ctx, module)
}

#[test]
fn a_witness_call_round_trips() {
    assert!(crosses(&one_witness()) > 0);
}

#[test]
fn a_witness_call_of_a_function_symbol_is_refused() {
    let (ctx, module) = edited_witness_call(&one_witness(), |ctx, op, _| {
        let witness = op
            .deref(ctx)
            .attributes
            .get::<GetWitnessAttr>(&ATTR_KEY_CALLEE)
            .cloned()
            .unwrap();
        op.deref_mut(ctx).attributes.set(
            ATTR_KEY_CALLEE.clone(),
            FuncSymbolAttr {
                symbol: witness.witness_name,
                arguments: Vec::new(),
                signature: witness.signature,
            },
        );
    });
    invalid(&ctx, module, "requires a `kgen.get_witness` callee");
}

#[test]
fn a_witness_typed_by_no_generator_is_refused() {
    let (ctx, module) = edited_witness_call(&one_witness(), |ctx, op, _| {
        let mut witness = op
            .deref(ctx)
            .attributes
            .get::<GetWitnessAttr>(&ATTR_KEY_CALLEE)
            .cloned()
            .unwrap();
        witness.signature = witness.type_value;
        op.deref_mut(ctx)
            .attributes
            .set(ATTR_KEY_CALLEE.clone(), witness);
    });
    invalid(
        &ctx,
        module,
        "is typed by a `!kgen.generator` over a `!kgen.func`",
    );
}

#[test]
fn a_witness_call_reference_result_of_a_value_type_is_refused() {
    let (ctx, module) = edited_witness_call(&one_witness(), |_, _, gap| gap.refresult = true);
    invalid(
        &ctx,
        module,
        "witness-call reference ABI does not match its destination type",
    );
}

#[test]
fn a_witness_call_copy_adapter_off_next_is_refused() {
    let (ctx, module) = edited_witness_call(&one_witness(), |_, _, gap| {
        gap.result_adapter = PayloadResultAdapter::CopyIteratorReference(OptionalName::Absent);
    });
    invalid(
        &ctx,
        module,
        "is not attached to a value-yielding __next__ call",
    );
}

#[test]
fn a_receiverless_witness_call_of_a_method_is_refused() {
    let (ctx, module) = edited_witness_call(&one_witness(), |_, _, gap| gap.receiver = false);
    invalid(
        &ctx,
        module,
        "takes its receiver first: only an initializer's witness takes none",
    );
}

#[test]
fn a_witness_call_spread_past_the_arguments_is_refused() {
    let (ctx, module) = edited_witness_call(&one_witness(), |_, _, gap| {
        gap.spread = OptionalNumber::Some(2);
    });
    invalid(&ctx, module, "spreads argument 2 but passes 0 arguments");
}

#[test]
fn a_witness_of_no_requirement_is_refused() {
    let mut program = one_witness();
    if let MirInstr::CallParam { callee, .. } = &mut *program.functions[0].1.body.instrs[0] {
        callee.requirement = SymbolRef::new("__trait_dispatch.clone$ov$");
    }
    refused(&program, "which declares no such requirement");
}

#[test]
fn a_callee_unlike_its_generator_is_refused() {
    let (ctx, module) = edited_call(&plain(), |ctx, op| {
        let other = callee(ctx, op);
        let mut renamed = plain()
            .declarations
            .functions
            .into_iter()
            .find(|function| function.lowered_name == "g")
            .unwrap();
        renamed.param_names = vec!["other".into()];
        let signature = crate::kgen::decl::import_declaration(ctx, &renamed)
            .unwrap()
            .0
            .func_type_generator;
        set_callee(ctx, op, FuncSymbolAttr { signature, ..other });
    });
    verify_operation(module.get_operation(), &ctx).unwrap();
    invalid(&ctx, module, "but its generator's `funcTypeGenerator` is");
}

#[test]
fn a_callee_the_module_neither_defines_nor_links_is_refused() {
    let (ctx, module) = module(&plain());
    let g = module
        .get_body(&ctx, 0)
        .deref(&ctx)
        .iter(&ctx)
        .find(|op| {
            Operation::is_op::<ExternGeneratorOp>(*op, &ctx)
                && crate::kgen::ops::Signature::of(&ctx, *op).unwrap().symbol == "g"
        })
        .unwrap();
    g.unlink(&ctx);
    invalid(
        &ctx,
        module,
        "which neither the module nor a package it links defines",
    );
}

/// A captured-owner access names its root slot, which a body that keeps
/// no slots has none of.
#[test]
fn a_capture_access_of_a_body_keeping_no_slots_is_refused() {
    let mut program = plain();
    if let MirInstr::Call {
        capture_accesses, ..
    } = &mut *program.functions[0].1.body.instrs[0]
    {
        capture_accesses.push(MirCaptureAccess {
            root: 0,
            path: Vec::new(),
            access: CaptureAccess::Read,
        });
    }
    refused(&program, "names slot $0, which it does not keep");
}

/// A raise edge writing a variable names its slot, which a body that
/// keeps no slots has none of.
#[test]
fn a_variable_error_slot_of_a_body_keeping_no_slots_is_refused() {
    refused(
        &raising(Vec::new(), ErrorSlot::Var(0)),
        "names slot $0, which it does not keep",
    );
}

#[test]
fn an_error_slot_of_another_type_is_refused() {
    refused(
        &raising(Vec::new(), ErrorSlot::Address(Reg(0))),
        "writes %r0, which holds no value of its error type",
    );
}

#[test]
fn an_undeclared_callee_is_refused() {
    let mut program = plain();
    program.declarations.functions.pop();
    refused(&program, "calls `g`, which no declaration declares");
}

#[test]
fn a_reference_result_unlike_the_destination_is_refused() {
    let mut program = one_method();
    if let MirInstr::MethodCall {
        reference_result, ..
    } = &mut *program.functions[0].1.body.instrs[0]
    {
        *reference_result = Some(Box::new(reference()));
    }
    refused(&program, "returns a reference other than %r1's type");
}

#[test]
fn a_call_op_names_its_types() {
    let (ctx, module) = module(&plain());
    let op = first::<CallOp>(&ctx, module.get_operation()).unwrap();
    let result = op.deref(&ctx).get_result(0);
    assert_eq!(
        result.get_type(&ctx),
        import_type(&ctx, &Ty::int()).unwrap()
    );
}
