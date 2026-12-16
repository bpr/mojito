//! The lowering through the dialects on concrete programs built in code:
//! each function, its returns, and its calls convert, the casts at a
//! function's boundary reconcile, and an op no pass converts, an error
//! return from the slot of a typed error with fields, or a call that
//! leaves a default, is refused by name.

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass};
use pliron::printable::Printable;

use mojito_ast::lang_items::LangItem;
use mojito_checked::checked::ResultConvention;
use mojito_dialect::import::import_concrete_program;
use std::collections::HashMap;

use mojito_checked::declaration::{
    FunctionDeclaration, FunctionProvenance, InlineLevel, StructDeclaration,
};
use mojito_mir::mir::{
    ErrorSlot, LoweredMir, MirBlock, MirDeclarations, MirFunction, MirInstr, MirProgram, MirTerm,
    Reg,
};
use mojito_native::native::target::{NativeTarget, Triple};
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind, nominal_type};

use super::lower_kgen_to_llvm::LowerKgenToLlvmPass;
use super::lower_program_to_llvm;
use crate::{PlironError, PlironErrorKind};

/// MLIR's builtin `index`, which lowers to an `i64` with no declaration,
/// where `Int` needs the library's.
fn index() -> Ty {
    TyKind::Index.into()
}

/// `f(xs) -> ret`, its parameters `index`es.
fn declaration(params: usize, ret: Ty) -> FunctionDeclaration {
    FunctionDeclaration {
        lowered_name: "f".to_string(),
        param_names: (0..params).map(|index| format!("x{index}")).collect(),
        param_types: vec![index(); params],
        required: vec![true; params],
        defaults: vec![None; params],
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
        param_conventions: vec![None; params],
        ret_ty: ret,
        returns_reference: false,
        result_convention: ResultConvention::Direct,
        raises: false,
        error_ty: None,
        ref_params: vec![false; params],
        receiver_ref: None,
        availability: Vec::new(),
        enclosing: None,
        region_binders: Vec::new(),
        inline: InlineLevel::Automatic,
        provenance: FunctionProvenance::default(),
    }
}

/// The program of `f`, declared by `declaration`, whose `index` parameters
/// are its first registers and whose body ends in `term`.
fn program(declaration: FunctionDeclaration, term: MirTerm) -> MirProgram {
    let params = u32::try_from(declaration.param_types.len()).unwrap();
    let mut function = MirFunction {
        body: MirBlock {
            instrs: Vec::new(),
            term,
        },
        n_regs: params,
        n_params: params as usize,
        entry_regs: (0..params).map(Reg).collect(),
        ..MirFunction::default()
    };
    for reg in 0..params {
        function.reg_types.insert(reg, index());
    }
    MirProgram {
        functions: vec![("f".into(), function)],
        declarations: MirDeclarations {
            functions: vec![declaration],
            ..MirDeclarations::default()
        },
        invariant_errors: Vec::new(),
    }
}

/// `program` lowered to the `llvm` dialect, printed.
fn lower(program: MirProgram) -> Result<String, PlironError> {
    let lowered = LoweredMir::verified(program).unwrap();
    let target = NativeTarget::new(Triple::X86_64UnknownLinuxGnu);
    let (ctx, module) = lower_program_to_llvm(&lowered, &|_| None, &target, &[])?;
    assert_llvm_alone(&ctx, module);
    Ok(module.get_operation().disp(&ctx).to_string())
}

fn assert_llvm_alone(ctx: &Context, module: ModuleOp) {
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        assert_eq!(Operation::get_opid(op, ctx).to_string(), "llvm.func");
    }
}

/// The construct `program`'s refusal names.
fn refusal(program: MirProgram) -> String {
    match lower(program).unwrap_err().kind {
        PlironErrorKind::Unsupported { construct } => construct,
        other => panic!("refused other than by name: {other}"),
    }
}

#[test]
fn an_empty_function_lowers_to_an_llvm_func() {
    let module = lower(program(declaration(0, Ty::none()), MirTerm::Return(None))).unwrap();
    assert!(
        module.contains(
            "llvm.func @mj_f: llvm.func <llvm.void () variadic = false>\n      [llvm_function_linkage: llvm.linkage InternalLinkage]"
        ),
        "{module}"
    );
    assert!(module.contains("llvm.return \n"), "{module}");
}

#[test]
fn a_scalar_identity_reconciles_its_casts() {
    let module = lower(program(
        declaration(1, index()),
        MirTerm::Return(Some(Reg(0))),
    ))
    .unwrap();
    assert!(
        module.contains("llvm.func <builtin.integer i64(builtin.integer i64) variadic = false>"),
        "{module}"
    );
    assert!(
        module.contains("(v1: builtin.integer i64)") && module.contains("llvm.return v1\n"),
        "{module}"
    );
    assert!(!module.contains("unrealized_conversion_cast"), "{module}");
}

#[test]
fn unreachable_lowers_to_a_trap() {
    let module = lower(program(declaration(0, Ty::none()), MirTerm::Unreachable)).unwrap();
    assert!(
        module.contains("llvm.call_intrinsic @\"llvm.trap\""),
        "{module}"
    );
    assert!(module.contains("llvm.unreachable"), "{module}");
}

#[test]
fn an_always_inline_function_carries_alwaysinline() {
    let mut always = declaration(0, Ty::none());
    always.inline = InlineLevel::Always;
    let module = lower(program(always, MirTerm::Return(None))).unwrap();
    assert!(module.contains("alwaysinline"), "{module}");
    let mut never = declaration(0, Ty::none());
    never.inline = InlineLevel::Never;
    let module = lower(program(never, MirTerm::Return(None))).unwrap();
    assert!(module.contains("noinline"), "{module}");
}

#[test]
fn an_exported_function_keeps_external_linkage() {
    let lowered =
        LoweredMir::verified(program(declaration(0, Ty::none()), MirTerm::Return(None))).unwrap();
    let target = NativeTarget::new(Triple::X86_64UnknownLinuxGnu);
    let (ctx, module) = lower_program_to_llvm(&lowered, &|_| None, &target, &["f"]).unwrap();
    let module = module.get_operation().disp(&ctx).to_string();
    assert!(module.contains("llvm.linkage ExternalLinkage"), "{module}");
}

#[test]
fn a_leftover_op_is_refused_by_name() {
    let mut program = program(declaration(0, Ty::none()), MirTerm::Return(None));
    let function = &mut program.functions[0].1;
    function.body.instrs.push(
        MirInstr::StackAllocation {
            dest: Reg(0),
            name: None,
        }
        .into(),
    );
    function
        .reg_types
        .insert(0, Ty::kgen_pointer(Ty::int(), AddressSpaceSlot::Known(0)));
    function.n_regs = 1;
    assert_eq!(
        refusal(program),
        "`pop.stack_allocation`, which no pass of the lowering to LLVM converts"
    );
}

/// `program` with `lower-kgen-to-llvm` alone run on it, printed: the ops
/// later passes convert stay.
fn convert(program: MirProgram) -> Result<String, PlironError> {
    let lowered = LoweredMir::verified(program).unwrap();
    let target = NativeTarget::new(Triple::X86_64UnknownLinuxGnu);
    let mut ctx = Context::new();
    mojito_dialect::register(&mut ctx).unwrap();
    let module = import_concrete_program(&mut ctx, &lowered, &|_| None).unwrap();
    LowerKgenToLlvmPass::new(target, Vec::new())
        .run(
            module.get_operation(),
            &mut ctx,
            &mut AnalysisManager::default(),
        )
        .map_err(|error| super::refusal(&ctx, error))?;
    Ok(module.get_operation().disp(&ctx).to_string())
}

/// The construct the pass alone refuses in `program`.
fn conversion_refusal(program: MirProgram) -> String {
    match convert(program).unwrap_err().kind {
        PlironErrorKind::Unsupported { construct } => construct,
        other => panic!("refused other than by name: {other}"),
    }
}

/// A struct declaration `name` of `fields` `index` fields.
fn struct_declaration(name: &str, fields: usize) -> StructDeclaration {
    StructDeclaration {
        name: name.to_string(),
        module: "probe".to_string(),
        fields: (0..fields)
            .map(|field| (format!("x{field}"), index()))
            .collect(),
        param_decls: Vec::new(),
        explicit_destructors: HashMap::new(),
        provided_defaults: Vec::new(),
        explicit_destroy: None,
        conformances: Vec::new(),
        declared: Vec::new(),
        register_passable: true,
        transparent_wrapper: false,
        associated_types: Vec::new(),
        parameterized_associated_types: Vec::new(),
        associated_values: Vec::new(),
        parameterized_associated_values: Vec::new(),
        members: Vec::new(),
        witness_tables: Vec::new(),
    }
}

/// The program of `f(x0: index) raises error -> index`, whose body ends in
/// `term`, its error slot `r1` a stack allocation of `error`. An `Error`
/// is declared as the library's is laid out, three words.
fn raising(error: Ty, term: MirTerm) -> MirProgram {
    let mut declaration = declaration(1, index());
    declaration.raises = true;
    declaration.error_ty = Some(error.clone());
    let mut program = program(declaration, term);
    let function = &mut program.functions[0].1;
    function.body.instrs.push(
        MirInstr::StackAllocation {
            dest: Reg(1),
            name: None,
        }
        .into(),
    );
    function
        .reg_types
        .insert(1, Ty::kgen_pointer(error, AddressSpaceSlot::Known(0)));
    function.error_slot = Some(ErrorSlot::Address(Reg(1)));
    function.n_regs = 2;
    program
        .declarations
        .structs
        .push(struct_declaration(LangItem::Error.linked(), 3));
    program
}

/// `R3207`'s probe: a raising function's return stores its ok payload
/// and the ok tag into its outcome, and returns nothing.
#[test]
fn a_raising_return_writes_its_outcome() {
    let module = convert(raising(Ty::error(), MirTerm::Return(Some(Reg(0))))).unwrap();
    assert!(
        module
            .contains("llvm.func <llvm.void (llvm.ptr (0), builtin.integer i64) variadic = false>"),
        "{module}"
    );
    assert!(
        module.contains("llvm.store") && module.contains("llvm.return \n"),
        "{module}"
    );
    assert!(
        module.contains("llvm.constant <builtin.integer <0: i32>>"),
        "{module}"
    );
    assert!(!module.contains("hlcf.return"), "{module}");
}

/// `lit.error_return` copies the error slot into the outcome's error area
/// under the error tag.
#[test]
fn an_error_return_copies_the_error_slot_into_the_outcome() {
    let module = convert(raising(Ty::error(), MirTerm::ErrorReturn)).unwrap();
    assert!(
        module.contains("llvm.call_intrinsic @\"llvm.memcpy.p0.p0.i64\""),
        "{module}"
    );
    assert!(
        module.contains("llvm.constant <builtin.integer <24: i64>>"),
        "{module}"
    );
    assert!(
        module.contains("llvm.constant <builtin.integer <1: i32>>"),
        "{module}"
    );
    assert!(!module.contains("lit.error_return"), "{module}");
}

/// `R3209`'s probe: a fieldless typed error's slot holds no `MjError`,
/// so its error return writes the static message `Name()` into the
/// outcome's error area, over a private global holding its bytes.
#[test]
fn an_error_return_from_a_fieldless_typed_error_slot_writes_its_message() {
    let mut program = raising(
        nominal_type("StopIteration", Vec::new()),
        MirTerm::ErrorReturn,
    );
    program
        .declarations
        .structs
        .push(struct_declaration("StopIteration", 0));
    let module = convert(program).unwrap();
    assert!(
        module.contains("llvm.global @mjstr_0") && module.contains("llvm.addressof @mjstr_0"),
        "{module}"
    );
    assert!(
        module.contains("llvm.constant <builtin.integer <15: i64>>"),
        "{module}"
    );
    assert!(
        module.contains("llvm.constant <builtin.integer <1: i32>>"),
        "{module}"
    );
    assert!(!module.contains("llvm.memcpy"), "{module}");
    assert!(!module.contains("lit.error_return"), "{module}");
}

/// A typed error with fields has no `MjError` the outcome carries, so its
/// error return is refused naming its owner.
#[test]
fn an_error_return_from_a_typed_error_slot_with_fields_is_refused_by_its_owner() {
    assert_eq!(
        conversion_refusal(raising(Ty::int(), MirTerm::ErrorReturn)),
        "an error slot in `f` of a typed error `Int` with fields, which the outcome carries no value of (R2093)"
    );
}

/// An aggregate result is copied into the prepended sret pointer, and the
/// function returns nothing.
#[test]
fn an_aggregate_return_copies_into_the_sret_pointer() {
    let pair = nominal_type("S", Vec::new());
    let mut declaration = declaration(1, pair.clone());
    declaration.param_types = vec![pair.clone()];
    let mut program = program(declaration, MirTerm::Return(Some(Reg(0))));
    program.functions[0].1.reg_types.insert(0, pair);
    program
        .declarations
        .structs
        .push(struct_declaration("S", 2));
    let module = lower(program).unwrap();
    assert!(
        module.contains("llvm.func <llvm.void (llvm.ptr (0), llvm.ptr (0)) variadic = false>"),
        "{module}"
    );
    assert!(
        module.contains("llvm.call_intrinsic @\"llvm.memcpy.p0.p0.i64\""),
        "{module}"
    );
    assert!(
        module.contains("llvm.constant <builtin.integer <16: i64>>"),
        "{module}"
    );
    assert!(module.contains("llvm.return \n"), "{module}");
}

#[test]
fn type_symbols_are_erased() {
    let mut program = program(declaration(0, Ty::none()), MirTerm::Return(None));
    program
        .declarations
        .structs
        .push(struct_declaration("S", 1));
    let module = lower(program).unwrap();
    assert!(!module.contains("lit.struct_decl"), "{module}");
}

/// The program of `f(x0) -> index`, returning `g(x0)`, a call of `g`,
/// whose declaration is `callee`.
fn calling(callee: FunctionDeclaration) -> MirProgram {
    let callee_body = program(callee.clone(), MirTerm::Return(Some(Reg(0))))
        .functions
        .remove(0)
        .1;
    let mut program = program(declaration(1, index()), MirTerm::Return(Some(Reg(1))));
    let caller = &mut program.functions[0].1;
    caller.body.instrs.push(
        MirInstr::Call {
            dest: Reg(1),
            func: mojito_mir::mir::FuncRef::named("g"),
            raises: None,
            args: vec![Reg(0)],
            capture_accesses: Vec::new(),
            param_arg_regs: Vec::new(),
            receiver: None,
            instantiated_args: Vec::new(),
            spread: None,
            result: None,
        }
        .into(),
    );
    caller.reg_types.insert(1, index());
    caller.n_regs = 2;
    program.functions.push(("g".into(), callee_body));
    program.declarations.functions.push(FunctionDeclaration {
        lowered_name: "g".to_string(),
        ..callee
    });
    program
}

#[test]
fn a_direct_call_lowers_to_an_llvm_call() {
    let module = lower(calling(declaration(1, index()))).unwrap();
    assert!(
        module.contains(
            "llvm.call @mj_g (v3) : llvm.func <builtin.integer i64(builtin.integer i64) variadic = false>"
        ) && module.contains("^block2v1(v3: builtin.integer i64)"),
        "{module}"
    );
    assert!(!module.contains("kgen.call"), "{module}");
    assert!(!module.contains("unrealized_conversion_cast"), "{module}");
}

#[test]
fn a_call_leaving_a_default_is_refused_by_name() {
    let mut callee = declaration(2, index());
    callee.required = vec![true, false];
    callee.defaults = vec![
        None,
        Some(mojito_checked::checked::CheckedConst::Int(1.into())),
    ];
    assert_eq!(
        refusal(calling(callee)),
        "the call of `g`, which passes 1 of its 2 arguments, where MIR writes every omitted one into the call"
    );
}

/// `R3209`'s probe: a raise edge into a fieldless typed error's slot
/// releases the `MjError` the callee's outcome carries on the raise path,
/// by the compiled `__deinit__` of `Error`, rather than copying it into
/// the slot, which holds no `MjError`.
#[test]
fn a_raise_edge_into_a_fieldless_typed_error_slot_drops_the_message() {
    let stop = nominal_type("StopIteration", Vec::new());
    let mut callee = declaration(1, index());
    callee.raises = true;
    callee.error_ty = Some(stop.clone());
    let mut program = calling(callee);
    let raiser = &mut program.functions[1].1;
    raiser.body.instrs.push(
        MirInstr::StackAllocation {
            dest: Reg(1),
            name: None,
        }
        .into(),
    );
    raiser.reg_types.insert(
        1,
        Ty::kgen_pointer(stop.clone(), AddressSpaceSlot::Known(0)),
    );
    raiser.error_slot = Some(ErrorSlot::Address(Reg(1)));
    raiser.n_regs = 2;
    let caller = &mut program.functions[0].1;
    caller.body.instrs.insert(
        0,
        MirInstr::StackAllocation {
            dest: Reg(2),
            name: None,
        }
        .into(),
    );
    if let MirInstr::Call { raises, .. } = &mut caller.body.instrs[1].instr {
        *raises = Some(mojito_mir::mir::Raises {
            ty: stop.clone(),
            flag: Reg(3),
            error: ErrorSlot::Address(Reg(2)),
        });
    }
    caller
        .reg_types
        .insert(2, Ty::kgen_pointer(stop, AddressSpaceSlot::Known(0)));
    caller.reg_types.insert(3, Ty::bool());
    caller.n_regs = 4;
    let mut error = struct_declaration(LangItem::Error.linked(), 3);
    error.register_passable = false;
    error.record_member("__deinit__", "Error.__deinit__");
    program.declarations.structs.push(error);
    program
        .declarations
        .structs
        .push(struct_declaration("StopIteration", 0));
    let mut deinit = declaration(1, Ty::none());
    deinit.lowered_name = "Error.__deinit__".to_string();
    deinit.param_types = vec![Ty::error()];
    let mut body = self::program(deinit.clone(), MirTerm::Return(None))
        .functions
        .remove(0)
        .1;
    body.reg_types.insert(0, Ty::error());
    program.functions.push(("Error.__deinit__".into(), body));
    program.declarations.functions.push(deinit);
    let module = convert(program).unwrap();
    assert!(module.contains("hlcf.if"), "{module}");
    assert!(
        module.contains("llvm.call @mj_Error_2e_u_udeinit_u_u"),
        "{module}"
    );
    assert!(!module.contains("llvm.memcpy"), "{module}");
    assert!(!module.contains("kgen.call"), "{module}");
}
