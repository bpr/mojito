//! The lowering through the dialects on concrete programs built in code:
//! each function, its returns, its calls, and its structured control flow
//! convert, the casts at a function's boundary and along each edge
//! reconcile, each op keeps its source location, memory, struct, and variant ops lower by the native ABI, an
//! access through a `pop.offset` checks its pointer, a function's checks
//! share its trap blocks, and an op no pass
//! converts, an error return from the slot of a typed error with fields, a
//! call that leaves a default, or a compile-time region op, is refused by
//! name.

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::Context;
use pliron::linked_list::ContainsLinkedList;
use pliron::location::{Location, Source};
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass};
use pliron::printable::Printable;

use mojito_ast::lang_items::LangItem;
use mojito_checked::checked::ResultConvention;
use mojito_common::token::SourceSpan;
use mojito_dialect::import::import_concrete_program;
use mojito_dialect::location::Locate;
use mojito_dialect::lowering_detail::place_for_lowering;
use std::collections::HashMap;
use std::rc::Rc;

use mojito_checked::declaration::{
    FunctionDeclaration, FunctionProvenance, InlineLevel, StructDeclaration,
};
use mojito_mir::mir::{
    Const, ErrorSlot, LoweredMir, MirBlock, MirCase, MirDeclarations, MirElif, MirFunction,
    MirHandler, MirInstr, MirLoc, MirOp, MirProgram, MirTerm, Reg, SourcePoint, TryLabel,
};
use mojito_native::native::target::{NativeTarget, Triple};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{AddressSpaceSlot, Ty, TyKind, nominal_type};

use super::llvm_lowering_utils::declares;
use super::lower_control_flow::LowerControlFlowPass;
use super::lower_global_pop_to_llvm::LowerGlobalPopToLlvmPass;
use super::lower_kgen_to_llvm::LowerKgenToLlvmPass;
use super::lower_pop_to_llvm::LowerPopToLlvmPass;
use super::type_converter::TypeConverter;
use super::{lower_to_llvm, on_each_function};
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

/// The lowered concrete `program` imported into `ctx` and placed for the
/// lowering, its locations and sites placed by `locate`.
fn import_for_lowering(
    ctx: &mut Context,
    program: &LoweredMir,
    locate: Locate<'_>,
) -> Result<ModuleOp, PlironError> {
    let module = import_concrete_program(ctx, program, locate)
        .map_err(|error| super::refusal(ctx, error))?;
    place_for_lowering(ctx, module, locate, locate).map_err(|error| super::refusal(ctx, error))?;
    Ok(module)
}

/// The lowered concrete `program`, its locations placed by `locate`,
/// imported into a fresh context and lowered ([`lower_to_llvm`]).
fn lower_program_to_llvm(
    program: &LoweredMir,
    locate: Locate<'_>,
    target: &NativeTarget,
    exported: &[&str],
) -> Result<(Context, ModuleOp), PlironError> {
    let mut ctx = Context::new();
    mojito_dialect::register(&mut ctx).unwrap();
    let module = import_for_lowering(&mut ctx, program, locate)?;
    lower_to_llvm(&mut ctx, module, target, exported)?;
    Ok((ctx, module))
}

/// `program` lowered to the `llvm` dialect, printed.
fn lower(program: MirProgram) -> Result<String, PlironError> {
    let lowered = LoweredMir::verified(program).unwrap();
    let target = NativeTarget::new(Triple::X86_64UnknownLinuxGnu);
    let (ctx, module) = lower_program_to_llvm(&lowered, &|_| None, &target, &[])?;
    assert_llvm_alone(&ctx, module);
    Ok(module.get_operation().disp(&ctx).to_string())
}

/// Assert `module` holds `llvm.func` and `llvm.global` ops alone.
fn assert_llvm_alone(ctx: &Context, module: ModuleOp) {
    for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        let name = Operation::get_opid(op, ctx).to_string();
        assert!(name == "llvm.func" || name == "llvm.global", "{name}");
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
    let program = structured(
        vec![index()],
        Ty::none(),
        &[(1, reference(index()))],
        vec![MirInstr::StoreToMem {
            dest: Reg(1),
            src: Reg(0),
        }],
        MirTerm::Return(None),
    );
    assert_eq!(
        refusal(program),
        "`mojito.store_to_mem`, which no pass of the lowering to LLVM converts"
    );
}

/// An op no pass converts is refused at its own place in the source,
/// whether a cast of its operand survives (`mojito.store_to_mem`) or it
/// leaves nothing to reconcile (`kgen.param_assert`).
#[test]
fn a_leftover_op_is_refused_at_its_source_location() {
    let store = MirInstr::StoreToMem {
        dest: Reg(1),
        src: Reg(0),
    };
    let assertion = MirInstr::ComptimeAssert {
        value: Const::Bool(true),
        message: None,
        spliced: false,
    };
    for (leftover, defined, name) in [
        (store, vec![(1, reference(index()))], "mojito.store_to_mem"),
        (assertion, Vec::new(), "kgen.param_assert"),
    ] {
        let mut program = structured(
            vec![index()],
            Ty::none(),
            &defined,
            Vec::new(),
            MirTerm::Return(None),
        );
        let span = SourceSpan::new(Some("/build/probe.mojo".to_string()), (3, 9));
        program.functions[0].1.body.instrs =
            vec![MirOp::new(leftover, Some(MirLoc::from(span.clone())))];
        let error = lower(program).unwrap_err();
        let PlironErrorKind::Unsupported { construct } = error.kind else {
            panic!("refused other than by name: {}", error.kind);
        };
        assert_eq!(
            construct,
            format!("`{name}`, which no pass of the lowering to LLVM converts")
        );
        assert_eq!(error.location, Some(span), "{name}");
    }
}

/// R3193's probe: a stack slot is an entry-block `llvm.alloca` that a
/// store writes and a load reads, the casts reconciled.
#[test]
fn a_stack_slot_stores_and_loads_its_value() {
    let slot = Ty::kgen_pointer(index(), AddressSpaceSlot::Known(0));
    let module = lower_scalar(structured(
        vec![index()],
        index(),
        &[(1, slot), (2, index())],
        vec![
            MirInstr::StackAllocation {
                dest: Reg(1),
                name: None,
            },
            MirInstr::PopStore {
                value: Reg(0),
                pointer: Reg(1),
            },
            MirInstr::PopLoad {
                dest: Reg(2),
                pointer: Reg(1),
            },
        ],
        MirTerm::Return(Some(Reg(2))),
    ));
    assert!(module.contains("llvm.alloca"), "{module}");
    assert!(module.contains("llvm.store"), "{module}");
    assert!(module.contains("llvm.load"), "{module}");
    assert!(!module.contains("mjrt_pointer_status"), "{module}");
}

/// A load through a `pop.offset` checks the offset's pointer through the
/// runtime's registry first, trapping on a dangling or freed one, as the
/// MIR lowering's `guard_offset_operands` does.
#[test]
fn an_access_through_an_offset_checks_its_pointer() {
    use mojito_types::mlir::PopOp;
    let pointer = Ty::kgen_pointer(index(), AddressSpaceSlot::Known(0));
    let module = lower_scalar(structured(
        vec![pointer.clone(), index()],
        index(),
        &[(2, pointer), (3, index())],
        vec![
            MirInstr::Pop {
                dest: Reg(2),
                op: PopOp::Offset,
                operands: vec![Reg(0), Reg(1)],
                fastmath: None,
            },
            MirInstr::PopLoad {
                dest: Reg(3),
                pointer: Reg(2),
            },
        ],
        MirTerm::Return(Some(Reg(3))),
    ));
    assert!(module.contains("llvm.gep"), "{module}");
    assert!(
        module.contains("llvm.call @mjrt_pointer_status"),
        "{module}"
    );
    assert!(
        module.contains("llvm.func @mjrt_pointer_status"),
        "{module}"
    );
    assert_eq!(
        module.matches("llvm.call @mjrt_trap").count(),
        2,
        "{module}"
    );
    assert_eq!(module.matches("llvm.cond_br").count(), 2, "{module}");
    assert!(!module.contains("llvm.br"), "{module}");
    assert!(module.contains("llvm.load"), "{module}");
}

/// A struct value is storage holding each field at its offset, and a
/// field read loads at the field's offset.
#[test]
fn a_struct_field_reads_at_its_offset() {
    let pair = nominal_type("S", Vec::new());
    let mut program = structured(
        vec![index(), index()],
        index(),
        &[(2, pair), (3, index())],
        vec![
            MirInstr::MakeStruct {
                dest: Reg(2),
                fields: vec![Reg(0), Reg(1)],
            },
            MirInstr::GetField {
                dest: Reg(3),
                base: Reg(2),
                field: "x1".to_string(),
            },
        ],
        MirTerm::Return(Some(Reg(3))),
    );
    program
        .declarations
        .structs
        .push(struct_declaration("S", 2));
    let module = lower_scalar(program);
    assert!(
        module.contains("llvm.constant <builtin.integer <16: i64>>"),
        "{module}"
    );
    assert!(module.contains("llvm.gep"), "{module}");
    assert_eq!(module.matches("llvm.store").count(), 2, "{module}");
    assert!(module.contains("llvm.load"), "{module}");
}

/// `program` with `lower-kgen-to-llvm` alone run on it, printed: the ops
/// later passes convert stay.
fn convert(program: MirProgram) -> Result<String, PlironError> {
    let lowered = LoweredMir::verified(program).unwrap();
    let target = NativeTarget::new(Triple::X86_64UnknownLinuxGnu);
    let mut ctx = Context::new();
    mojito_dialect::register(&mut ctx).unwrap();
    let module = import_for_lowering(&mut ctx, &lowered, &|_| None).unwrap();
    let converter = TypeConverter::from_module(&ctx, module, &target).unwrap();
    LowerKgenToLlvmPass::new(Rc::new(converter), Vec::new(), Rc::default())
        .run(
            module.get_operation(),
            &mut ctx,
            &mut AnalysisManager::default(),
        )
        .map_err(|error| super::refusal(&ctx, error))?;
    Ok(module.get_operation().disp(&ctx).to_string())
}

/// The casts `program` holds after each of `lower-kgen-to-llvm`,
/// `lower-pop-to-llvm`, and `lower-control-flow`.
fn casts_left(program: MirProgram) -> [usize; 3] {
    let lowered = LoweredMir::verified(program).unwrap();
    let target = NativeTarget::new(Triple::X86_64UnknownLinuxGnu);
    let mut ctx = Context::new();
    mojito_dialect::register(&mut ctx).unwrap();
    let module = import_for_lowering(&mut ctx, &lowered, &|_| None).unwrap();
    let converter = Rc::new(TypeConverter::from_module(&ctx, module, &target).unwrap());
    let passes: [Box<dyn Pass>; 3] = [
        Box::new(LowerKgenToLlvmPass::new(
            Rc::clone(&converter),
            Vec::new(),
            Rc::default(),
        )),
        Box::new(on_each_function(LowerPopToLlvmPass::new(Rc::clone(
            &converter,
        )))),
        Box::new(on_each_function(LowerControlFlowPass::new(converter))),
    ];
    passes.map(|mut pass| {
        let mut analyses = AnalysisManager::default();
        pass.run(module.get_operation(), &mut ctx, &mut analyses)
            .unwrap_or_else(|error| panic!("{}", super::refusal(&ctx, error)));
        let module = module.get_operation().disp(&ctx).to_string();
        module.matches("unrealized_conversion_cast").count()
    })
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

/// The program of `f`, whose parameters take `params` and whose result
/// `ret`, and whose body runs `instrs` and ends in `term`, its other
/// registers typed by `defined`.
fn structured(
    params: Vec<Ty>,
    ret: Ty,
    defined: &[(u32, Ty)],
    instrs: Vec<MirInstr>,
    term: MirTerm,
) -> MirProgram {
    let mut declaration = declaration(params.len(), ret);
    declaration.param_types.clone_from(&params);
    let mut program = program(declaration, term);
    let function = &mut program.functions[0].1;
    for (reg, ty) in params.into_iter().enumerate() {
        function.reg_types.insert(u32::try_from(reg).unwrap(), ty);
    }
    for (reg, ty) in defined {
        function.reg_types.insert(*reg, ty.clone());
        function.n_regs = function.n_regs.max(reg + 1);
    }
    function.body.instrs = mojito_mir::mir::unlocated(instrs);
    program
}

fn block(instrs: Vec<MirInstr>, term: MirTerm) -> MirBlock {
    MirBlock {
        instrs: mojito_mir::mir::unlocated(instrs),
        term,
    }
}

fn i1() -> Ty {
    TyKind::I1.into()
}

/// An `if` with no elifs on `cond`, yielding `then` or `orelse` into
/// `result`.
fn choice(result: u32, cond: u32, then: MirBlock, orelse: MirBlock) -> MirInstr {
    MirInstr::If {
        results: vec![Reg(result)],
        cond: Reg(cond),
        then: Box::new(then),
        elifs: Vec::new(),
        else_args: Vec::new(),
        orelse: Box::new(orelse),
    }
}

/// `program` lowered, asserting no structured op or terminator is left.
fn lower_structured(program: MirProgram) -> String {
    let module = lower(program).unwrap_or_else(|error| panic!("{error}"));
    for leftover in ["hlcf.", "lit.", "unrealized_conversion_cast"] {
        assert!(!module.contains(leftover), "`{leftover}` is left: {module}");
    }
    module
}

/// The sum of registers 0 and 0 into register `dest`.
fn doubled(dest: u32) -> MirInstr {
    MirInstr::BinOp {
        op: mojito_ast::ast::InfixOp::Add,
        dest: Reg(dest),
        a: Reg(0),
        b: Reg(0),
        resolved: None,
        raises: None,
        refined_bound: None,
        fastmath: None,
    }
}

/// R3215's probe: a conversion casts a value back only for a reader it
/// leaves. The first leaves the sum, which reads the argument and which the
/// call reads; nothing casts the call's result, which the return reads, or
/// the sum nothing reads.
#[test]
fn a_conversion_casts_only_for_the_readers_it_leaves() {
    let mut program = calling(declaration(1, index()));
    let caller = &mut program.functions[0].1;
    let MirInstr::Call { args, .. } = &mut caller.body.instrs[0].instr else {
        panic!("the caller's body is its call");
    };
    *args = vec![Reg(2)];
    caller.body.instrs.splice(
        0..0,
        mojito_mir::mir::unlocated(vec![doubled(2), doubled(3)]),
    );
    caller.reg_types.insert(2, index());
    caller.reg_types.insert(3, index());
    caller.n_regs = 4;
    assert_eq!(casts_left(program), [2, 0, 0]);
}

/// R3220's probe: two calls of one sum read it by its one cast. The other
/// cast left is the argument's, which the sum reads for its lane type.
#[test]
fn readers_of_one_type_share_a_cast() {
    let mut program = calling(declaration(1, index()));
    let caller = &mut program.functions[0].1;
    let first = caller.body.instrs[0].clone();
    let mut second = first.clone();
    for (call, dest) in [(&mut caller.body.instrs[0], 1), (&mut second, 3)] {
        let MirInstr::Call { dest: to, args, .. } = &mut call.instr else {
            panic!("the caller's body is its call");
        };
        *to = Reg(dest);
        *args = vec![Reg(2)];
    }
    caller.body.instrs.push(second);
    caller
        .body
        .instrs
        .splice(0..0, mojito_mir::mir::unlocated(vec![doubled(2)]));
    caller.reg_types.insert(2, index());
    caller.reg_types.insert(3, index());
    caller.n_regs = 4;
    assert_eq!(casts_left(program), [2, 0, 0]);
}

/// R3220's probe: a load reads its converted address itself, as it reads no
/// more of the address's type than its LLVM type, so the one cast is the
/// loaded value's, which the return reads.
#[test]
fn a_load_reads_its_converted_address_uncast() {
    let program = structured(
        vec![Ty::kgen_pointer(index(), AddressSpaceSlot::Known(0))],
        index(),
        &[(1, index())],
        vec![MirInstr::PopLoad {
            dest: Reg(1),
            pointer: Reg(0),
        }],
        MirTerm::Return(Some(Reg(1))),
    );
    assert_eq!(casts_left(program), [1, 0, 0]);
}

/// An edge reads a converted scalar itself, and an aggregate by a cast to
/// the type its copy is laid out by, which folds where the edge lowers: none
/// is left for `reconcile-unrealized-casts`.
#[test]
fn lowering_an_edge_leaves_no_cast() {
    let program = structured(
        vec![index(), i1()],
        index(),
        &[(2, index()), (3, index())],
        vec![choice(
            2,
            1,
            block(vec![doubled(3)], MirTerm::Yield(vec![Reg(3)])),
            block(Vec::new(), MirTerm::Yield(vec![Reg(0)])),
        )],
        MirTerm::Return(Some(Reg(2))),
    );
    let [_, after_pop, after_control_flow] = casts_left(program);
    assert_eq!((after_pop, after_control_flow), (1, 0));

    let [_, after_pop, after_control_flow] = casts_left(chosen_aggregate());
    assert_eq!((after_pop, after_control_flow), (3, 0));
}

/// `R3190`'s probe: an `if` branches on its condition into its two arms,
/// which branch into the block after it, carrying the result.
#[test]
fn an_if_lowers_to_a_conditional_branch() {
    let program = structured(
        vec![i1(), index(), index()],
        index(),
        &[(3, index())],
        vec![choice(
            3,
            0,
            block(Vec::new(), MirTerm::Yield(vec![Reg(1)])),
            block(Vec::new(), MirTerm::Yield(vec![Reg(2)])),
        )],
        MirTerm::Return(Some(Reg(3))),
    );
    let module = lower_structured(program);
    assert_eq!(module.matches("llvm.cond_br").count(), 1, "{module}");
    assert_eq!(module.matches("llvm.br ").count(), 2, "{module}");
    assert!(module.contains(": builtin.integer i64)"), "{module}");
}

/// An elif's condition region branches on its condition, carrying its
/// value into both the arm it selects and the else region.
#[test]
fn an_elif_chain_lowers_to_conditional_branches() {
    let elif = |cond, carried, arg| MirElif {
        cond_args: if carried == 2 {
            Vec::new()
        } else {
            vec![Reg(carried)]
        },
        cond: block(
            Vec::new(),
            MirTerm::ElifCond {
                cond: Reg(cond),
                values: vec![Reg(carried)],
            },
        ),
        then_args: vec![Reg(arg)],
        then: block(Vec::new(), MirTerm::Yield(vec![Reg(arg)])),
    };
    let instruction = MirInstr::If {
        results: vec![Reg(3)],
        cond: Reg(0),
        then: Box::new(block(Vec::new(), MirTerm::Yield(vec![Reg(2)]))),
        elifs: vec![elif(1, 2, 4), elif(0, 7, 6)],
        else_args: vec![Reg(5)],
        orelse: Box::new(block(Vec::new(), MirTerm::Yield(vec![Reg(5)]))),
    };
    let program = structured(
        vec![i1(), i1(), index()],
        index(),
        &[
            (3, index()),
            (4, index()),
            (5, index()),
            (6, index()),
            (7, index()),
        ],
        vec![instruction],
        MirTerm::Return(Some(Reg(3))),
    );
    let module = lower_structured(program);
    assert_eq!(module.matches("llvm.cond_br").count(), 3, "{module}");
}

/// A loop enters its body with its operands, a `break` in a nested `if`
/// leaves it for the block after it, and a `continue` branches back.
#[test]
fn a_loop_lowers_to_a_back_edge() {
    let leave = block(
        Vec::new(),
        MirTerm::Break {
            label: None,
            values: vec![Reg(2)],
        },
    );
    let test = MirInstr::If {
        results: Vec::new(),
        cond: Reg(0),
        then: Box::new(leave),
        elifs: Vec::new(),
        else_args: Vec::new(),
        orelse: Box::new(block(Vec::new(), MirTerm::Yield(Vec::new()))),
    };
    let body = block(
        vec![test],
        MirTerm::Continue {
            label: None,
            values: vec![Reg(2)],
        },
    );
    let looped = MirInstr::Loop {
        label: None,
        operands: vec![Reg(1)],
        args: vec![Reg(2)],
        results: vec![Reg(3)],
        body: Box::new(body),
    };
    let program = structured(
        vec![i1(), index()],
        index(),
        &[(2, index()), (3, index())],
        vec![looped],
        MirTerm::Return(Some(Reg(3))),
    );
    let module = lower_structured(program);
    assert_eq!(module.matches("llvm.cond_br").count(), 1, "{module}");
    assert_eq!(
        module.matches("llvm.br ").count(),
        4,
        "into the loop, the break, the if's yield, the continue: {module}"
    );
}

/// A match enters its first case, whose `match_next` carries a value into
/// the second's argument, whose `match_complete` leaves it.
#[test]
fn a_match_lowers_case_by_case() {
    let instruction = MirInstr::Match {
        results: vec![Reg(3)],
        cases: vec![
            MirCase {
                args: Vec::new(),
                body: block(Vec::new(), MirTerm::MatchNext(vec![Reg(0)])),
            },
            MirCase {
                args: vec![Reg(1)],
                body: block(Vec::new(), MirTerm::MatchComplete(vec![Reg(1)])),
            },
        ],
        else_args: vec![Reg(2)],
        orelse: Box::new(block(Vec::new(), MirTerm::Yield(vec![Reg(2)]))),
    };
    let program = structured(
        vec![index()],
        index(),
        &[(1, index()), (2, index()), (3, index())],
        vec![instruction],
        MirTerm::Return(Some(Reg(3))),
    );
    let module = lower_structured(program);
    assert_eq!(
        module.matches("llvm.br ").count(),
        3,
        "into the first case, its next, the second's complete: {module}"
    );
}

/// A `try` enters its body, whose raise under an `if` enters the handler
/// and whose yield enters the else stub, and its `finally` region, which
/// nothing enters, is erased.
#[test]
fn a_try_lowers_its_raise_to_the_handler() {
    let raise = block(
        Vec::new(),
        MirTerm::TryRaise {
            label: TryLabel(0),
            handler: 0,
            values: vec![Reg(1)],
        },
    );
    let test = MirInstr::If {
        results: Vec::new(),
        cond: Reg(0),
        then: Box::new(raise),
        elifs: Vec::new(),
        else_args: Vec::new(),
        orelse: Box::new(block(Vec::new(), MirTerm::Yield(Vec::new()))),
    };
    let tried = MirInstr::Try {
        label: TryLabel(0),
        results: vec![Reg(2)],
        body: Box::new(block(vec![test], MirTerm::TryYield(vec![Reg(1)]))),
        handlers: vec![MirHandler {
            error: None,
            args: vec![Reg(3)],
            block: block(Vec::new(), MirTerm::TryYield(vec![Reg(3)])),
        }],
        else_args: Vec::new(),
        orelse: None,
    };
    let program = structured(
        vec![i1(), index()],
        index(),
        &[(2, index()), (3, index())],
        vec![tried],
        MirTerm::Return(Some(Reg(2))),
    );
    let module = lower_structured(program);
    assert!(!module.contains("llvm.unreachable"), "{module}");
    assert!(!module.contains("llvm.trap"), "{module}");
    assert_eq!(module.matches("llvm.cond_br").count(), 1, "{module}");
}

/// The program returning the one of two structs an `if` yields.
fn chosen_aggregate() -> MirProgram {
    let pair = nominal_type("S", Vec::new());
    let mut program = structured(
        vec![i1(), pair.clone(), pair.clone()],
        pair.clone(),
        &[(3, pair)],
        vec![choice(
            3,
            0,
            block(Vec::new(), MirTerm::Yield(vec![Reg(1)])),
            block(Vec::new(), MirTerm::Yield(vec![Reg(2)])),
        )],
        MirTerm::Return(Some(Reg(3))),
    );
    program
        .declarations
        .structs
        .push(struct_declaration("S", 2));
    program
}

/// An aggregate an `if` yields crosses each edge by a copy into the
/// staging storage of the block argument it enters, and the block after
/// the `if` copies it out into storage of its own.
#[test]
fn an_aggregate_crosses_an_edge_by_copy() {
    let module = lower_structured(chosen_aggregate());
    assert_eq!(
        module.matches("llvm.memcpy").count(),
        4,
        "two staging copies, one copy-out, and the sret copy: {module}"
    );
    assert_eq!(
        module.matches("llvm.alloca").count(),
        2,
        "one staging and one fresh storage: {module}"
    );
}

/// A compile-time region op, which elaboration leaves in no concrete
/// body, is refused by name.
#[test]
fn a_compile_time_region_op_is_refused_by_name() {
    use mojito_dialect::hlcf::ops::ComptimeIfOp;
    use mojito_dialect::kgen::ops::FuncOp as KgenFuncOp;
    use pliron::basic_block::BasicBlock;
    use pliron::builtin::op_interfaces::OneRegionInterface;

    let lowered =
        LoweredMir::verified(program(declaration(0, Ty::none()), MirTerm::Return(None))).unwrap();
    let target = NativeTarget::new(Triple::X86_64UnknownLinuxGnu);
    let mut ctx = Context::new();
    mojito_dialect::register(&mut ctx).unwrap();
    let module = import_for_lowering(&mut ctx, &lowered, &|_| None).unwrap();
    let func = module
        .get_body(&ctx, 0)
        .deref(&ctx)
        .iter(&ctx)
        .find_map(|op| Operation::get_op::<KgenFuncOp>(op, &ctx))
        .unwrap();
    let body = func.get_region(&ctx).deref(&ctx).get_head().unwrap();
    let comptime = ComptimeIfOp::new(&mut ctx, Vec::new(), Vec::new()).get_operation();
    let arm = BasicBlock::new(&mut ctx, None, Vec::new());
    arm.insert_at_back(comptime.deref(&ctx).get_region(0), &ctx);
    let first = body.deref(&ctx).get_head().unwrap();
    comptime.insert_before(&ctx, first);
    let error = lower_to_llvm(&mut ctx, module, &target, &[]).unwrap_err();
    let PlironErrorKind::Unsupported { construct } = error.kind else {
        panic!("refused other than by name: {}", error.kind);
    };
    assert_eq!(
        construct,
        "`hlcf.comptime_if`, which no pass of the lowering to LLVM converts"
    );
    assert_eq!(error.function.as_deref(), Some("mj_f"));
}

/// A width-one `!kgen.simd` of `dtype`, a scalar lane.
fn lane(dtype: mojito_ast::ast::Dtype) -> Ty {
    lanes(dtype, 1)
}

/// A `!kgen.simd` of `width` lanes of `dtype`.
fn lanes(dtype: mojito_ast::ast::Dtype, width: i64) -> Ty {
    use mojito_types::types::{SimdDtype, SimdWidth};
    TyKind::KgenSimd {
        dtype: SimdDtype::Known(dtype),
        width: SimdWidth::Known(width),
    }
    .into()
}

/// `binary` of `op` over registers 0 and 1, both `operand`, into
/// register 2 of `result`, returned, its flags `fastmath`.
fn binary(
    op: mojito_ast::ast::InfixOp,
    operand: Ty,
    result: Ty,
    fastmath: Option<mojito_mir::mir::Const>,
) -> MirProgram {
    structured(
        vec![operand.clone(), operand],
        result.clone(),
        &[(2, result)],
        vec![MirInstr::BinOp {
            op,
            dest: Reg(2),
            a: Reg(0),
            b: Reg(1),
            resolved: None,
            raises: None,
            refined_bound: None,
            fastmath,
        }],
        MirTerm::Return(Some(Reg(2))),
    )
}

/// `program` lowered, asserting no scalar op or cast is left.
fn lower_scalar(program: MirProgram) -> String {
    let module = lower(program).unwrap_or_else(|error| panic!("{error}"));
    for leftover in ["pop.", "index.", "mojito.", "hlcf.", "kgen."] {
        assert!(!module.contains(leftover), "`{leftover}` is left: {module}");
    }
    module
}

/// R3191's probe: `index` arithmetic lowers to wrapping integer ops and
/// its casts reconcile.
#[test]
fn an_index_sum_lowers_to_an_add() {
    let module = lower_scalar(binary(
        mojito_ast::ast::InfixOp::Add,
        index(),
        index(),
        None,
    ));
    assert!(module.contains("llvm.add"), "{module}");
}

/// An `Int` lane's `/` traps on a zero divisor through `mjrt_trap`, which
/// the module declares, and divides the overflowing `MIN / -1` by one.
#[test]
fn an_int_division_traps_on_a_zero_divisor() {
    use mojito_ast::ast::{Dtype, InfixOp};
    let int = lane(Dtype::Int);
    let module = lower_scalar(binary(InfixOp::Div, int.clone(), int, None));
    assert!(module.contains("llvm.sdiv"), "{module}");
    assert!(module.contains("llvm.call @mjrt_trap"), "{module}");
    assert!(module.contains("llvm.func @mjrt_trap"), "{module}");
    assert_eq!(module.matches("llvm.cond_br").count(), 1, "{module}");
    assert!(module.contains("llvm.select"), "{module}");
}

/// A sized integer lane's `//` floors, and a zero divisor yields zero
/// rather than trapping.
#[test]
fn a_sized_floor_division_selects_zero_for_a_zero_divisor() {
    use mojito_ast::ast::{Dtype, InfixOp};
    let int8 = lane(Dtype::Int8);
    let module = lower_scalar(binary(InfixOp::FloorDiv, int8.clone(), int8, None));
    assert!(module.contains("llvm.sdiv"), "{module}");
    assert!(!module.contains("mjrt_trap"), "{module}");
    assert!(module.contains("builtin.integer i8"), "{module}");
}

/// A `Float32` sum computes at `f64` under its fast-math flags and rounds
/// once to the lane.
#[test]
fn a_narrow_float_sum_computes_at_f64_under_its_flags() {
    use mojito_ast::ast::{Dtype, InfixOp};
    use mojito_types::ct::CtValue;
    let float32 = lane(Dtype::Float32);
    let flags = mojito_mir::mir::Const::Value(CtValue::MlirAttr("#pop.fmf<nnan>".to_string()));
    let module = lower_scalar(binary(InfixOp::Add, float32.clone(), float32, Some(flags)));
    assert!(module.contains("llvm.fpext"), "{module}");
    assert!(module.contains("llvm.fadd"), "{module}");
    assert!(module.contains("<NNAN>"), "{module}");
    assert!(module.contains("llvm.fptrunc"), "{module}");
}

/// A float compare is an ordered `fcmp`, into a `bool` lane.
#[test]
fn a_float_compare_lowers_to_an_fcmp() {
    use mojito_ast::ast::{Dtype, InfixOp};
    let module = lower_scalar(binary(
        InfixOp::Lt,
        lane(Dtype::Float64),
        lane(Dtype::Bool),
        None,
    ));
    assert!(module.contains("llvm.fcmp"), "{module}");
    assert!(module.contains("<OLT>"), "{module}");
}

/// An unsigned `index` compare (`pop ult`) is an unsigned `icmp`.
#[test]
fn an_unsigned_index_compare_lowers_to_an_unsigned_icmp() {
    use mojito_types::mlir::PopOp;
    let program = structured(
        vec![index(), index()],
        i1(),
        &[(2, i1())],
        vec![MirInstr::Pop {
            dest: Reg(2),
            op: PopOp::Ult,
            operands: vec![Reg(0), Reg(1)],
            fastmath: None,
        }],
        MirTerm::Return(Some(Reg(2))),
    );
    let module = lower_scalar(program);
    assert!(module.contains("llvm.icmp"), "{module}");
    assert!(module.contains("<ULT>"), "{module}");
}

/// `not` is the condition `xor` true, and a `select` of two scalars an
/// `llvm.select`.
#[test]
fn not_and_select_lower_to_their_llvm_ops() {
    use mojito_ast::ast::PrefixOp;
    let program = structured(
        vec![i1(), index(), index()],
        index(),
        &[(3, i1()), (4, index())],
        vec![
            MirInstr::UnOp {
                op: PrefixOp::Not,
                dest: Reg(3),
                a: Reg(0),
                raises: None,
            },
            MirInstr::Select {
                dest: Reg(4),
                condition: Reg(3),
                on_true: Reg(1),
                on_false: Reg(2),
            },
        ],
        MirTerm::Return(Some(Reg(4))),
    );
    let module = lower_scalar(program);
    assert!(module.contains("llvm.xor"), "{module}");
    assert!(module.contains("llvm.select"), "{module}");
}

/// A `pop.cast` of a `Float32` lane to `Int` truncates toward zero at
/// `i128`, saturating, before it wraps, and one to `Bool` takes the low
/// bit of its `Int64` cast.
#[test]
fn a_float_cast_to_an_integer_saturates_at_i128() {
    use mojito_ast::ast::Dtype;
    use mojito_types::types::{SimdDtype, SimdWidth};
    let cast = |dest, value, dtype| MirInstr::SimdCast {
        dest: Reg(dest),
        value: Reg(value),
        dtype: SimdDtype::Known(dtype),
        width: SimdWidth::Known(1),
        fastmath: None,
    };
    let program = structured(
        vec![lane(Dtype::Float32)],
        lane(Dtype::Int),
        &[(1, lane(Dtype::Int)), (2, lane(Dtype::Bool))],
        vec![cast(1, 0, Dtype::Int), cast(2, 0, Dtype::Bool)],
        MirTerm::Return(Some(Reg(1))),
    );
    let module = lower_scalar(program);
    assert!(module.contains("llvm.fpext"), "{module}");
    assert!(module.contains("llvm.fptosi.sat.i128.f64"), "{module}");
    assert!(module.contains("llvm.trunc"), "{module}");
}

/// R3194's probe: a lane op over a multi-lane `!kgen.simd`, held as its
/// storage's address, loads each operand as an LLVM vector, computes once,
/// and stores the vector into fresh storage.
#[test]
fn a_multi_lane_sum_adds_vectors_through_storage() {
    use mojito_ast::ast::{Dtype, InfixOp};
    let vector = lanes(Dtype::Int32, 4);
    let module = lower_scalar(binary(InfixOp::Add, vector.clone(), vector, None));
    assert_eq!(module.matches("llvm.add").count(), 1, "{module}");
    assert_eq!(module.matches("llvm.load").count(), 2, "{module}");
    assert!(module.contains("llvm.store"), "{module}");
    assert!(module.contains("4 x builtin.integer i32"), "{module}");
}

/// A `pop.cast` of `Float32` vector lanes to `Int8` takes one `fptosi`
/// when every lane is below `2^31` in magnitude, and otherwise each lane's
/// saturating `i128` conversion, as `simd_cast_float_to_int_vector` does.
#[test]
fn a_vector_float_cast_to_an_integer_guards_its_fast_path() {
    use mojito_ast::ast::Dtype;
    use mojito_types::types::{SimdDtype, SimdWidth};
    let program = structured(
        vec![lanes(Dtype::Float32, 4)],
        lanes(Dtype::Int8, 4),
        &[(1, lanes(Dtype::Int8, 4))],
        vec![MirInstr::SimdCast {
            dest: Reg(1),
            value: Reg(0),
            dtype: SimdDtype::Known(Dtype::Int8),
            width: SimdWidth::Known(4),
            fastmath: None,
        }],
        MirTerm::Return(Some(Reg(1))),
    );
    let module = lower_scalar(program);
    assert!(module.contains("llvm.fabs.v4f32"), "{module}");
    assert!(module.contains("llvm.vector.reduce.or.v4i1"), "{module}");
    assert!(module.contains("llvm.fptosi "), "{module}");
    assert_eq!(
        module.matches("llvm.fptosi.sat.i128.f64").count(),
        4,
        "{module}"
    );
    assert!(module.contains("llvm.cond_br"), "{module}");
}

/// A lane read of a multi-lane vector traps on a position past its lanes,
/// then extracts the lane from the loaded vector.
#[test]
fn a_lane_read_traps_past_the_lanes() {
    use mojito_ast::ast::Dtype;
    let program = structured(
        vec![lanes(Dtype::Float64, 2), index()],
        lane(Dtype::Float64),
        &[(2, lane(Dtype::Float64))],
        vec![MirInstr::SimdExtract {
            dest: Reg(2),
            value: Reg(0),
            index: Reg(1),
        }],
        MirTerm::Return(Some(Reg(2))),
    );
    let module = lower_scalar(program);
    assert!(module.contains("<UGE>"), "{module}");
    assert!(module.contains("llvm.call @mjrt_trap"), "{module}");
    assert!(module.contains("llvm.extractelement"), "{module}");
}

/// A shuffle of known lanes is one `shufflevector`, and a reduction of a
/// `bool` vector `llvm.vector.reduce.and`; a width-one vector's reduction
/// is its lane, which calls nothing.
#[test]
fn a_shuffle_and_reductions_lower_to_vector_ops() {
    use mojito_ast::ast::Dtype;
    use mojito_types::mlir::SimdReduction;
    use mojito_types::types::LaneMask;
    let shuffle = structured(
        vec![lanes(Dtype::Int16, 4)],
        lanes(Dtype::Int16, 4),
        &[(1, lanes(Dtype::Int16, 4))],
        vec![MirInstr::SimdShuffle {
            dest: Reg(1),
            value: Reg(0),
            other: Some(Reg(0)),
            mask: LaneMask::Known(vec![3, 6, 1, 0]),
        }],
        MirTerm::Return(Some(Reg(1))),
    );
    let module = lower_scalar(shuffle);
    assert!(module.contains("llvm.shuffle_vector"), "{module}");
    let reduce = |width| {
        structured(
            vec![lanes(Dtype::Bool, width)],
            i1(),
            &[(1, i1())],
            vec![MirInstr::SimdReduce {
                dest: Reg(1),
                value: Reg(0),
                op: SimdReduction::And,
            }],
            MirTerm::Return(Some(Reg(1))),
        )
    };
    let module = lower_scalar(reduce(8));
    assert!(module.contains("llvm.vector.reduce.and.v8i1"), "{module}");
    let module = lower_scalar(reduce(1));
    assert!(!module.contains("llvm.vector.reduce"), "{module}");
}

/// A mutable `!lit.ref` to `referent` in the generic address space.
fn reference(referent: Ty) -> Ty {
    use mojito_types::origin::{Mutability, Origin, RefTy};
    Ty::lit_ref(RefTy {
        referent,
        origin: Origin::Untracked { mutable: true },
        mutability: Mutability::Mutable,
        address_space: AddressSpaceSlot::Known(0),
    })
}

/// The `atomic` instruction of `op` at `ordering` through `reference`.
fn atomic(
    dest: Option<u32>,
    op: mojito_types::mlir::AtomicOp,
    reference: Option<u32>,
    operands: &[u32],
    (ordering, failure): (
        mojito_types::mlir::AtomicOrdering,
        Option<mojito_types::mlir::AtomicOrdering>,
    ),
) -> MirInstr {
    use mojito_mir::mir::Const;
    use mojito_types::ct::CtValue;
    let order = |ordering: mojito_types::mlir::AtomicOrdering| {
        Const::Value(CtValue::MlirAttr(format!(
            "#pop.atomic_ordering<{}>",
            ordering.mnemonic()
        )))
    };
    MirInstr::Atomic {
        dest: dest.map(Reg),
        op,
        reference: reference.map(Reg),
        operands: operands.iter().copied().map(Reg).collect(),
        ordering: order(ordering),
        failure_ordering: failure.map(order),
        syncscope: None,
    }
}

/// R3195's probe: each atomic op is LLVM's atomic through the element's
/// address, an atomic load and store aligned to the element's width, and a
/// cmpxchg's pair stored into its result's storage.
#[test]
fn the_atomic_ops_lower_to_llvm_atomics() {
    use mojito_ast::ast::Dtype;
    use mojito_types::mlir::{AtomicBinOp, AtomicOp, AtomicOrdering};
    let element = lane(Dtype::Int64);
    let pair: Ty = TyKind::Tuple(vec![element.clone(), lane(Dtype::Bool)]).into();
    let program = structured(
        vec![reference(element.clone()), element.clone()],
        element.clone(),
        &[(2, element.clone()), (3, element), (4, pair)],
        vec![
            atomic(
                Some(2),
                AtomicOp::Rmw(AtomicBinOp::Add),
                Some(0),
                &[1],
                (AtomicOrdering::SeqCst, None),
            ),
            atomic(
                Some(3),
                AtomicOp::Load,
                Some(0),
                &[],
                (AtomicOrdering::Acquire, None),
            ),
            atomic(
                None,
                AtomicOp::Store,
                Some(0),
                &[1],
                (AtomicOrdering::Release, None),
            ),
            atomic(
                None,
                AtomicOp::Fence,
                None,
                &[],
                (AtomicOrdering::AcqRel, None),
            ),
            atomic(
                Some(4),
                AtomicOp::Cmpxchg { weak: true },
                Some(0),
                &[1, 2],
                (AtomicOrdering::SeqCst, Some(AtomicOrdering::Monotonic)),
            ),
        ],
        MirTerm::Return(Some(Reg(3))),
    );
    let module = lower_scalar(program);
    for op in [
        "llvm.atomicrmw",
        "llvm.atomic_load",
        "llvm.atomic_store",
        "llvm.fence",
        "llvm.cmpxchg",
        "llvm.extract_value",
    ] {
        assert!(module.contains(op), "`{op}` is missing: {module}");
    }
}

/// An atomic load at `not_atomic` is the plain load it is.
#[test]
fn a_load_at_not_atomic_is_a_plain_load() {
    use mojito_ast::ast::Dtype;
    use mojito_types::mlir::{AtomicOp, AtomicOrdering};
    let element = lane(Dtype::Int64);
    let program = structured(
        vec![reference(element.clone())],
        element.clone(),
        &[(1, element)],
        vec![atomic(
            Some(1),
            AtomicOp::Load,
            Some(0),
            &[],
            (AtomicOrdering::NotAtomic, None),
        )],
        MirTerm::Return(Some(Reg(1))),
    );
    let module = lower_scalar(program);
    assert!(module.contains("llvm.load"), "{module}");
    assert!(!module.contains("llvm.atomic_load"), "{module}");
}

/// R3195's probe: a `pop.external_call` calls its libc callee, which the
/// module declares once by its C prototype, an integer argument resized to
/// its C kind's width and a pointer passed as its address.
#[test]
fn an_external_call_calls_its_declared_callee() {
    use mojito_ast::ast::Dtype;
    let close = MirInstr::ExternalCall {
        dest: None,
        symbol: "close".to_string(),
        args: vec![Reg(0)],
    };
    let name = Ty::pointer(
        lane(Dtype::UInt8),
        mojito_types::origin::Origin::Untracked { mutable: false },
        &mojito_types::origin::Mutability::Immutable,
        AddressSpaceSlot::Known(0),
    );
    let program = structured(
        vec![index(), name.clone()],
        name.clone(),
        &[(2, name)],
        vec![
            close.clone(),
            close,
            MirInstr::ExternalCall {
                dest: Some(Reg(2)),
                symbol: "getenv".to_string(),
                args: vec![Reg(1)],
            },
        ],
        MirTerm::Return(Some(Reg(2))),
    );
    let module = lower_scalar(program);
    assert_eq!(module.matches("llvm.func @close").count(), 1, "{module}");
    assert_eq!(module.matches("llvm.call @close").count(), 2, "{module}");
    assert!(module.contains("llvm.call @getenv"), "{module}");
    assert!(module.contains("llvm.trunc"), "{module}");
}

/// `lower-global-pop-to-llvm` declares what the passes nested on each
/// function call, the trap of a check it has yet to see written included, as
/// those passes change nothing around their function.
#[test]
fn the_module_passes_declare_what_the_function_passes_call() {
    use mojito_ast::ast::{Dtype, InfixOp};
    let int = lane(Dtype::Int);
    let mut program = binary(InfixOp::Div, int.clone(), int, None);
    let close = MirInstr::ExternalCall {
        dest: None,
        symbol: "close".to_string(),
        args: vec![Reg(0)],
    };
    program.functions[0].1.body.instrs.push(close.into());
    let lowered = LoweredMir::verified(program).unwrap();
    let target = NativeTarget::new(Triple::X86_64UnknownLinuxGnu);
    let mut ctx = Context::new();
    mojito_dialect::register(&mut ctx).unwrap();
    let module = import_for_lowering(&mut ctx, &lowered, &|_| None).unwrap();
    let converter = Rc::new(TypeConverter::from_module(&ctx, module, &target).unwrap());
    let thunks = Rc::default();
    let mut run = |mut pass: Box<dyn Pass>| {
        pass.run(
            module.get_operation(),
            &mut ctx,
            &mut AnalysisManager::default(),
        )
        .unwrap_or_else(|error| panic!("{}", super::refusal(&ctx, error)));
        ["mjrt_trap", "close"].map(|symbol| declares(&ctx, module, symbol))
    };
    let declared = run(Box::new(LowerKgenToLlvmPass::new(
        Rc::clone(&converter),
        Vec::new(),
        Rc::clone(&thunks),
    )));
    assert_eq!(declared, [false, false]);
    let declared = run(Box::new(LowerGlobalPopToLlvmPass::new(
        Rc::clone(&converter),
        thunks,
    )));
    assert_eq!(declared, [true, true]);
}

/// R3195's probe: a `pop.call_llvm_intrinsic` over a multi-lane value
/// calls the intrinsic mangled for its vector, loading the operand and
/// storing the result through storage; `llvm.trap` returns nothing.
#[test]
fn an_llvm_intrinsic_calls_its_mangled_name() {
    use mojito_ast::ast::Dtype;
    use mojito_mir::mir::Const;
    use mojito_types::ct::CtValue;
    let intrinsic = |dest: Option<u32>, name: &str, args: Vec<Reg>| MirInstr::CallLlvmIntrinsic {
        dest: dest.map(Reg),
        intrinsic: Const::Value(CtValue::KgenString(name.to_string())),
        has_side_effect: Const::Value(CtValue::Bool(name == "llvm.trap")),
        args,
        spread: None,
    };
    let vector = lanes(Dtype::Int32, 4);
    let program = structured(
        vec![vector.clone()],
        vector.clone(),
        &[(1, vector)],
        vec![
            intrinsic(Some(1), "llvm.ctpop", vec![Reg(0)]),
            intrinsic(None, "llvm.trap", Vec::new()),
        ],
        MirTerm::Return(Some(Reg(1))),
    );
    let module = lower(program).unwrap_or_else(|error| panic!("{error}"));
    for leftover in ["pop.call_llvm_intrinsic", "unrealized_conversion_cast"] {
        assert!(!module.contains(leftover), "`{leftover}` is left: {module}");
    }
    assert!(module.contains("llvm.ctpop.v4i32"), "{module}");
    assert!(module.contains("llvm.trap"), "{module}");
    assert!(module.contains("llvm.load"), "{module}");
    assert!(module.contains("llvm.store"), "{module}");
}

/// `program` lowered, asserting no constant op or cast is left.
fn lower_constants(program: MirProgram) -> String {
    let module = lower(program).unwrap_or_else(|error| panic!("{error}"));
    for leftover in ["kgen.", "pop.", "unrealized_conversion_cast"] {
        assert!(!module.contains(leftover), "`{leftover}` is left: {module}");
    }
    module
}

/// R3192's probe: an `Int` constant, a `Float64` constant, and
/// `kgen.is_run_in_comptime_interpreter` are the `llvm.constant` of their
/// lanes, and `#interp.uninitmem` of a scalar an `llvm.undef`.
#[test]
fn scalar_constants_lower_to_llvm_constants() {
    use mojito_ast::ast::Dtype;
    use mojito_mir::mir::Const;
    let program = structured(
        Vec::new(),
        lane(Dtype::Int),
        &[
            (0, lane(Dtype::Int)),
            (1, lane(Dtype::Float64)),
            (2, lane(Dtype::Bool)),
            (3, lane(Dtype::Int)),
        ],
        vec![
            MirInstr::Const {
                dest: Reg(0),
                k: Const::Int(-42),
            },
            MirInstr::Const {
                dest: Reg(1),
                k: Const::Float(1.5),
            },
            MirInstr::IsRunInComptimeInterpreter { dest: Reg(2) },
            MirInstr::Const {
                dest: Reg(3),
                k: Const::UninitMem,
            },
        ],
        MirTerm::Return(Some(Reg(0))),
    );
    let module = lower_constants(program);
    assert!(
        module.contains("llvm.constant <builtin.integer <-42: i64>>"),
        "{module}"
    );
    assert!(module.contains("llvm.constant <builtin.double"), "{module}");
    assert!(
        module.contains("llvm.constant <builtin.integer <0: i1>>"),
        "{module}"
    );
    assert!(module.contains("llvm.undef"), "{module}");
}

/// A `!kgen.string` constant is its `MjStrDesc` descriptor, copied into
/// entry storage from a constant global addressing the interned text.
#[test]
fn a_string_constant_is_copied_from_a_constant_global() {
    use mojito_mir::mir::Const;
    let string: Ty = TyKind::KgenString.into();
    let program = structured(
        Vec::new(),
        Ty::none(),
        &[(0, string)],
        vec![MirInstr::Const {
            dest: Reg(0),
            k: Const::Str("hi".to_string()),
        }],
        MirTerm::Return(None),
    );
    let module = lower_constants(program);
    assert!(module.contains("llvm.global @mjstr_0"), "{module}");
    assert!(module.contains("llvm.symbol_addr <@mjstr_0"), "{module}");
    assert!(module.contains("llvm.addressof @mjconst_0"), "{module}");
    assert!(module.contains("llvm.alloca"), "{module}");
    assert!(module.contains("llvm.memcpy"), "{module}");
}

/// `pop.global_constant` is the address of a read-only global holding its
/// value's image.
#[test]
fn a_global_constant_is_the_address_of_a_constant_global() {
    use mojito_ast::ast::Dtype;
    use mojito_mir::mir::Const;
    use mojito_types::ct::CtValue;
    let address = Ty::kgen_pointer(lane(Dtype::Int), AddressSpaceSlot::Known(0));
    let program = structured(
        Vec::new(),
        address.clone(),
        &[(0, address)],
        vec![MirInstr::GlobalConstant {
            dest: Reg(0),
            value: Const::Value(CtValue::Int(7)),
        }],
        MirTerm::Return(Some(Reg(0))),
    );
    let module = lower_constants(program);
    assert!(module.contains("llvm.addressof @mjconst_0"), "{module}");
    assert!(
        module.contains("llvm_global_constant: builtin.bool true"),
        "{module}"
    );
    assert!(
        module.contains("llvm.bytes [7, 0, 0, 0, 0, 0, 0, 0]"),
        "{module}"
    );
}

/// `!kgen.variant` of an `index` and a `second`.
fn variant(second: Ty) -> Ty {
    TyKind::Variant(vec![index(), second]).into()
}

/// The `variant.make` of `value` as alternative `index` of `variant`,
/// moved in by `constructor`.
fn make_variant(
    dest: u32,
    variant: &Ty,
    index: usize,
    value: u32,
    constructor: Option<&str>,
) -> MirInstr {
    let TyKind::Variant(alternatives) = variant.kind() else {
        panic!("`{variant}` is no variant");
    };
    MirInstr::MakeVariant {
        dest: Reg(dest),
        alternatives: alternatives.clone(),
        index: mojito_types::types::VariantIndex::Known(index),
        value: Reg(value),
        constructor: constructor.map(SymbolRef::new),
    }
}

/// R3208's probe: a variant is storage of its `i32` tag and its payload; a
/// test compares the tag, and a checked read traps on another one.
#[test]
fn a_variant_get_checks_the_tag_its_create_stores() {
    use mojito_types::types::VariantIndex;
    let holder = variant(index());
    let program = structured(
        vec![index()],
        index(),
        &[(1, holder.clone()), (2, i1()), (3, index())],
        vec![
            make_variant(1, &holder, 1, 0, None),
            MirInstr::VariantIs {
                dest: Reg(2),
                variant: Reg(1),
                index: VariantIndex::Known(0),
            },
            MirInstr::VariantGet {
                dest: Reg(3),
                variant: Reg(1),
                index: VariantIndex::Known(1),
            },
        ],
        MirTerm::Return(Some(Reg(3))),
    );
    let module = lower_scalar(program);
    assert!(
        module.contains("llvm.constant <builtin.integer <1: i32>>"),
        "{module}"
    );
    assert_eq!(module.matches("llvm.store").count(), 2, "{module}");
    assert_eq!(module.matches("llvm.icmp").count(), 2, "{module}");
    assert_eq!(
        module.matches("llvm.call @mjrt_trap").count(),
        1,
        "{module}"
    );
    assert_eq!(
        module.matches("llvm.func @mjrt_trap").count(),
        1,
        "{module}"
    );
}

/// `variant.take` reads the payload whatever the tag, and
/// `pop.variant.bitcast` is its address: neither compares or traps.
#[test]
fn a_variant_take_and_bitcast_read_no_tag() {
    use mojito_types::types::VariantIndex;
    let holder = variant(index());
    let program = structured(
        vec![index()],
        index(),
        &[
            (1, holder.clone()),
            (2, index()),
            (
                3,
                Ty::kgen_pointer(holder.clone(), AddressSpaceSlot::Known(0)),
            ),
            (4, Ty::kgen_pointer(index(), AddressSpaceSlot::Known(0))),
        ],
        vec![
            make_variant(1, &holder, 0, 0, None),
            MirInstr::VariantTake {
                dest: Reg(2),
                variant: Reg(1),
                index: VariantIndex::Known(0),
            },
            MirInstr::StackAllocation {
                dest: Reg(3),
                name: None,
            },
            MirInstr::VariantBitcast {
                dest: Reg(4),
                variant: Reg(3),
                index: VariantIndex::Known(1),
            },
            MirInstr::PopStore {
                value: Reg(2),
                pointer: Reg(4),
            },
        ],
        MirTerm::Return(Some(Reg(2))),
    );
    let module = lower_scalar(program);
    assert_eq!(module.matches("llvm.gep").count(), 3, "{module}");
    assert!(!module.contains("llvm.icmp"), "{module}");
    assert!(!module.contains("mjrt_trap"), "{module}");
}

/// A payload whose type records a `__moveinit__` or a `__copyinit__` is
/// constructed in the variant's storage by it, and one without is copied
/// by its bytes.
#[test]
fn a_variant_runs_the_constructors_it_names() {
    use mojito_types::types::VariantIndex;
    let payload = nominal_type("S", Vec::new());
    let holder = variant(payload.clone());
    let copied = |members: &[&str]| {
        let named = |member: &str| members.contains(&member).then(|| format!("S.{member}"));
        let copied_by = named("__copyinit__");
        let mut program = structured(
            vec![payload.clone()],
            Ty::none(),
            &[(1, holder.clone()), (2, holder.clone())],
            vec![
                make_variant(1, &holder, 1, 0, named("__moveinit__").as_deref()),
                MirInstr::VariantCopy {
                    dest: Reg(2),
                    variant: Reg(1),
                    index: VariantIndex::Known(1),
                    constructor: copied_by.as_deref().map(SymbolRef::new),
                },
            ],
            MirTerm::Return(None),
        );
        let mut declared = struct_declaration("S", 2);
        declared.register_passable = false;
        for member in members {
            let symbol = format!("S.{member}");
            declared.record_member(member, &symbol);
            let mut constructor = declaration(1, payload.clone());
            constructor.lowered_name.clone_from(&symbol);
            constructor.param_types = vec![payload.clone()];
            let mut body = self::program(constructor.clone(), MirTerm::Return(Some(Reg(0))))
                .functions
                .remove(0)
                .1;
            body.reg_types.insert(0, payload.clone());
            program.functions.push((symbol.as_str().into(), body));
            program.declarations.functions.push(constructor);
        }
        program.declarations.structs.push(declared);
        lower_scalar(program)
    };
    let module = copied(&["__moveinit__", "__copyinit__"]);
    assert_eq!(module.matches("llvm.call @mj_S_2e").count(), 2, "{module}");
    let module = copied(&[]);
    assert!(!module.contains("llvm.call @"), "{module}");
    assert_eq!(module.matches("llvm.memcpy").count(), 2, "{module}");
}

/// `location` as its debug information spells it: `line file`, then each
/// inlined frame's function and call, or `?`.
fn spelled(ctx: &Context, location: &Location) -> String {
    match location {
        Location::SrcPos {
            src: Source::File(key),
            pos,
        } => format!(
            "{} {}",
            pos.line,
            pliron::uniqued_any::get(ctx, *key).display()
        ),
        Location::CallSite { callee, caller } => match callee.as_ref() {
            Location::Named { name, child_loc } => format!(
                "{} in {name} at {}",
                spelled(ctx, child_loc),
                spelled(ctx, caller)
            ),
            other => panic!("an inlined frame is named: {other:?}"),
        },
        Location::Unknown => "?".to_string(),
        other => panic!("a location names one source position: {other:?}"),
    }
}

/// Each op in a function of `module` with its location ([`spelled`]), in
/// the order they print.
fn located_ops(ctx: &Context, module: ModuleOp) -> Vec<String> {
    let mut located = Vec::new();
    for func in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
        for region in func.deref(ctx).regions() {
            for block in region.deref(ctx).iter(ctx) {
                for op in block.deref(ctx).iter(ctx) {
                    let name = Operation::get_opid(op, ctx).to_string();
                    let location = spelled(ctx, op.deref(ctx).loc());
                    located.push(format!("{name}: {location}"));
                }
            }
        }
    }
    located
}

/// R3196's probe: each op lowers at its own location, call-site chain
/// included, its nearest located region op's, or the register's it defines
/// or returns; a frame no text places is left out, and an absolute path is
/// its file name.
#[test]
fn each_op_lowers_at_its_source_location() {
    let span = |source: &str, line| SourceSpan::new(Some(source.to_string()), (line, line));
    let at = |source: &str, line| MirLoc::from(span(source, line));
    let here = |line| at("/build/probe.mojo", line);
    let add = |dest, loc| {
        MirOp::new(
            MirInstr::BinOp {
                op: mojito_ast::ast::InfixOp::Add,
                dest: Reg(dest),
                a: Reg(1),
                b: Reg(2),
                resolved: None,
                raises: None,
                refined_bound: None,
                fastmath: None,
            },
            loc,
        )
    };
    let yielding = |instrs, result| MirBlock {
        instrs,
        term: MirTerm::Yield(vec![Reg(result)]),
    };
    let branch = choice(
        3,
        0,
        yielding(vec![add(4, Some(here(2).inlined("inner", &here(4))))], 4),
        yielding(vec![add(5, None)], 5),
    );
    let mut program = structured(
        vec![i1(), index(), index()],
        index(),
        &[
            (3, index()),
            (4, index()),
            (5, index()),
            (6, index()),
            (7, index()),
            (8, index()),
        ],
        Vec::new(),
        MirTerm::Return(Some(Reg(6))),
    );
    let function = &mut program.functions[0].1;
    function.body.instrs = vec![
        MirOp::new(branch, Some(here(3))),
        add(6, None),
        add(7, Some(at("elsewhere.mojo", 7).inlined("far", &here(8)))),
        add(8, Some(at("elsewhere.mojo", 9))),
    ];
    function
        .spans
        .0
        .insert(6, (span("/build/probe.mojo", 5), None));
    let lowered = LoweredMir::verified(program).unwrap();
    let target = NativeTarget::new(Triple::X86_64UnknownLinuxGnu);
    let locate = |span: &SourceSpan| {
        (span.source.as_deref() == Some("/build/probe.mojo")).then(|| SourcePoint {
            line: i64::try_from(span.span.0).unwrap(),
            column: 1,
            file: "/build/probe.mojo".to_string(),
        })
    };
    let (ctx, module) = lower_program_to_llvm(&lowered, &locate, &target, &[]).unwrap();
    let mut located = located_ops(&ctx, module);
    located.sort();
    assert_eq!(
        located,
        [
            "llvm.add: 2 probe.mojo in inner at 4 probe.mojo",
            "llvm.add: 3 probe.mojo",
            "llvm.add: 5 probe.mojo",
            "llvm.add: 8 probe.mojo",
            "llvm.add: ?",
            "llvm.br: 3 probe.mojo",
            "llvm.br: 3 probe.mojo",
            "llvm.cond_br: 3 probe.mojo",
            "llvm.return: 5 probe.mojo",
        ]
    );
}

/// R3219's probe: a function's checks share one block per trap category,
/// which has no location, and each branches there at its access's own, an
/// access in an `if`'s arm included.
#[test]
fn a_functions_checks_share_one_trap_block_per_category() {
    use mojito_types::mlir::PopOp;
    let pointer = Ty::kgen_pointer(index(), AddressSpaceSlot::Known(0));
    let at = |instr, line| {
        let span = SourceSpan::new(Some("probe.mojo".to_string()), (line, line));
        MirOp::new(instr, Some(MirLoc::from(span)))
    };
    let access = |address, value, line| {
        let offset = MirInstr::Pop {
            dest: Reg(address),
            op: PopOp::Offset,
            operands: vec![Reg(0), Reg(1)],
            fastmath: None,
        };
        let load = MirInstr::PopLoad {
            dest: Reg(value),
            pointer: Reg(address),
        };
        [at(offset, line), at(load, line)]
    };
    let arm = MirBlock {
        instrs: access(5, 6, 3).to_vec(),
        term: MirTerm::Yield(vec![Reg(6)]),
    };
    let orelse = block(Vec::new(), MirTerm::Yield(vec![Reg(4)]));
    let mut program = structured(
        vec![pointer.clone(), index(), i1()],
        index(),
        &[
            (3, pointer.clone()),
            (4, index()),
            (5, pointer),
            (6, index()),
            (7, index()),
        ],
        Vec::new(),
        MirTerm::Return(Some(Reg(7))),
    );
    let body = &mut program.functions[0].1.body;
    body.instrs = access(3, 4, 2).to_vec();
    body.instrs.push(at(choice(7, 2, arm, orelse), 3));
    let lowered = LoweredMir::verified(program).unwrap();
    let target = NativeTarget::new(Triple::X86_64UnknownLinuxGnu);
    let locate = |span: &SourceSpan| {
        Some(SourcePoint {
            line: i64::try_from(span.span.0).unwrap(),
            column: 1,
            file: span.source.as_deref()?.to_string(),
        })
    };
    let (ctx, module) = lower_program_to_llvm(&lowered, &locate, &target, &[]).unwrap();
    let located = located_ops(&ctx, module);
    let branches: Vec<_> = located
        .iter()
        .filter(|op| op.starts_with("llvm.cond_br"))
        .collect();
    assert_eq!(
        branches,
        [
            "llvm.cond_br: 2 probe.mojo",
            "llvm.cond_br: 2 probe.mojo",
            "llvm.cond_br: 3 probe.mojo",
            "llvm.cond_br: 3 probe.mojo",
            "llvm.cond_br: 3 probe.mojo",
        ]
    );
    let trap = ["llvm.constant: ?", "llvm.call: ?", "llvm.unreachable: ?"];
    assert_eq!(located[located.len() - 6..], [trap, trap].concat());
    let text = module.get_operation().disp(&ctx).to_string();
    assert_eq!(text.matches("llvm.call @mjrt_pointer_status").count(), 2);
    assert_eq!(text.matches("llvm.call @mjrt_trap").count(), 2, "{text}");
}

/// What `check-llvm-translation` refuses `program` for, as the CLI prints
/// it; `None` when it passes.
fn translation_error(program: &MirProgram) -> Option<String> {
    let lowered = LoweredMir::verified(program.clone()).unwrap();
    let mut ctx = Context::new();
    mojito_dialect::register(&mut ctx).unwrap();
    let module = import_for_lowering(&mut ctx, &lowered, &|_| None).unwrap();
    mojito_dialect::transforms::translation_check::TranslationCheckPass
        .run(
            module.get_operation(),
            &mut ctx,
            &mut AnalysisManager::default(),
        )
        .err()
        .map(|error| super::refusal(&ctx, error).display_with_sources(&[]))
}

/// `llvm.vector.extract` of four lanes at the constant `index`, or at a
/// parameter.
fn vector_extract(index: Option<i64>) -> MirProgram {
    use mojito_ast::ast::Dtype;
    use mojito_types::ct::CtValue;
    let extract = MirInstr::CallLlvmIntrinsic {
        dest: Some(Reg(2)),
        intrinsic: Const::Value(CtValue::KgenString("llvm.vector.extract".to_string())),
        has_side_effect: Const::Value(CtValue::Bool(false)),
        args: vec![Reg(0), Reg(1)],
        spread: None,
    };
    let mut params = vec![lanes(Dtype::Int32, 8)];
    let mut defined = vec![(2, lanes(Dtype::Int32, 4))];
    let position = lanes(Dtype::Int64, 1);
    let constant = index.map(|index| MirInstr::Const {
        dest: Reg(1),
        k: Const::Int(index),
    });
    match constant {
        Some(_) => defined.push((1, position)),
        None => params.push(position),
    }
    structured(
        params,
        lanes(Dtype::Int32, 4),
        &defined,
        constant.into_iter().chain([extract]).collect(),
        MirTerm::Return(Some(Reg(2))),
    )
}

/// The check refuses what `llvm_translation_findings` finds in the same
/// program, worded as the driver words a failed instantiation.
#[test]
fn an_intrinsic_index_llvm_rejects_fails_its_function_s_instantiation() {
    use mojito_mir::mir::verify::llvm_translation_findings;
    for (index, refused) in [
        (Some(4), None),
        (Some(3), Some("'llvm.vector.extract': ")),
        (
            None,
            Some("'llvm.vector.extract': immarg operand has non-immediate parameter"),
        ),
    ] {
        let program = vector_extract(index);
        let found =
            llvm_translation_findings(&program.functions[0].1, program.declarations.signature("f"));
        let expected = found.first().map(|finding| {
            format!("Elaboration error: function instantiation of `f` failed: {finding}")
        });
        assert_eq!(translation_error(&program), expected);
        assert_eq!(
            refused.is_some(),
            expected.is_some_and(|error| error.contains(refused.unwrap_or_default()))
        );
    }
}

/// A value whose type LLVM has none for is refused where the signature
/// holds it, where a call yields it, and by the op that defines it.
#[test]
fn a_value_of_no_llvm_type_fails_its_function_s_instantiation() {
    use mojito_types::ct::CtValue;
    let deferred = || Ty::from(TyKind::KgenDeferred);
    let attribute = |dest| MirInstr::Const {
        dest: Reg(dest),
        k: Const::Value(CtValue::MlirAttr("#pop.fmf<fast>".to_string())),
    };
    let failed = |text: &str| {
        Some(format!(
            "Elaboration error: function instantiation of `f` failed: {text}"
        ))
    };
    let returned = structured(
        Vec::new(),
        deferred(),
        &[(0, deferred())],
        vec![attribute(0)],
        MirTerm::Return(Some(Reg(0))),
    );
    assert_eq!(
        translation_error(&returned),
        failed("failed to convert func signature")
    );
    let held = structured(
        Vec::new(),
        Ty::none(),
        &[(0, deferred())],
        vec![attribute(0)],
        MirTerm::Return(None),
    );
    assert_eq!(
        translation_error(&held),
        failed("failed to legalize operation 'kgen.param_constant'")
    );
    let call = MirInstr::Call {
        dest: Reg(0),
        func: mojito_mir::mir::FuncRef::named("g"),
        args: Vec::new(),
        param_arg_regs: Vec::new(),
        capture_accesses: Vec::new(),
        instantiated_args: Vec::new(),
        raises: None,
        receiver: None,
        spread: None,
        result: None,
    };
    let mut calls = structured(
        Vec::new(),
        Ty::none(),
        &[(0, deferred())],
        vec![call],
        MirTerm::Return(None),
    );
    let mut callee = returned;
    callee.declarations.functions[0].lowered_name = "g".to_string();
    callee.functions[0].0 = "g".to_string();
    calls.functions.append(&mut callee.functions);
    calls
        .declarations
        .functions
        .append(&mut callee.declarations.functions);
    assert_eq!(
        translation_error(&calls),
        failed("'g': failed to convert call result type")
    );
}
