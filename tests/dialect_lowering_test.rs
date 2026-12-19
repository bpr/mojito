//! The lowering through the dialects (`mojito_pliron::kgen_to_llvm`,
//! `docs/notes/dialect-lowering.md`) on whole programs: the elaborator's
//! `kgen.func` ops (`CompiledProgram::elaborate_generators`), the rest of
//! the pipeline run over them, lowered to the `llvm` dialect, or refused by
//! name; and
//! `lower-kgen-to-llvm` run alone on such a program, or followed by
//! `lower-control-flow`, the ops later passes convert left in place.

use std::path::Path;
use std::rc::Rc;

use mojito::backend::pliron::kgen_to_llvm::lower_control_flow::LowerControlFlowPass;
use mojito::backend::pliron::kgen_to_llvm::lower_global_pop_to_llvm::LowerGlobalPopToLlvmPass;
use mojito::backend::pliron::kgen_to_llvm::lower_kgen_to_llvm::LowerKgenToLlvmPass;
use mojito::backend::pliron::kgen_to_llvm::lower_pop_to_llvm::LowerPopToLlvmPass;
use mojito::backend::pliron::kgen_to_llvm::type_converter::TypeConverter;
use mojito::backend::pliron::kgen_to_llvm::{finish_staged, lower_to_llvm, on_each_function};
use mojito::backend::pliron::{
    CompileOptions, NativeLowering, NativeModule, NativeTarget, OptLevel, PlironError,
    StagedProgram, compile_mir,
};
use mojito::dialect::pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use mojito::dialect::pliron::builtin::ops::ModuleOp;
use mojito::dialect::pliron::context::Context;
use mojito::dialect::pliron::linked_list::ContainsLinkedList;
use mojito::dialect::pliron::op::Op;
use mojito::dialect::pliron::operation::Operation;
use mojito::dialect::pliron::pass::{AnalysisManager, Pass, Passes};
use mojito::dialect::pliron::printable::Printable;
use mojito::token::SourceSpan;
use mojito::{CompiledProgram, Compiler};

/// Lower the program at `path` through the dialects, and print the module
/// it lowers to.
fn lower(path: &str) -> Result<String, PlironError> {
    let compiled = Compiler::default()
        .compile_path(Path::new(path))
        .expect("the program compiles");
    lower_compiled(&compiled)
}

/// Lower the program `source` through the dialects, and print the module
/// it lowers to.
fn lower_source(source: &str) -> Result<String, PlironError> {
    let compiled = Compiler::default()
        .compile_source(source, Path::new("probe.mojo"))
        .expect("the program compiles");
    lower_compiled(&compiled)
}

/// Elaborate `compiled` into `kgen.func` ops and run the rest of its
/// pipeline over them.
fn import(compiled: &CompiledProgram) -> Result<(Context, ModuleOp), PlironError> {
    let mut context = Context::new();
    mojito::dialect::register(&mut context).expect("the dialects register");
    let elaborated = compiled
        .elaborate_generators(&mut context)
        .expect("the program elaborates");
    let locate = |span: &SourceSpan| compiled.source_point(span);
    let mut staged = StagedProgram {
        context,
        module: elaborated.module,
        entries: elaborated.entries,
        pipeline: compiled.concrete_pipeline(),
        exports: compiled.exports(),
        locate: &locate,
    };
    finish_staged(&mut staged, &locate)?;
    Ok((staged.context, staged.module))
}

/// Lower `compiled` through the dialects, and print the module it lowers
/// to.
fn lower_compiled(compiled: &CompiledProgram) -> Result<String, PlironError> {
    let target = NativeTarget::host().expect("the host is a native target");
    let (mut ctx, module) = import(compiled)?;
    lower_to_llvm(&mut ctx, module, &target, &[])?;
    let names: Vec<String> = module
        .get_body(&ctx, 0)
        .deref(&ctx)
        .iter(&ctx)
        .map(|op| Operation::get_opid(op, &ctx).to_string())
        .collect();
    assert!(
        names
            .iter()
            .all(|name| name == "llvm.func" || name == "llvm.global"),
        "a lowered module holds `llvm.func` and `llvm.global` ops alone: {names:?}"
    );
    Ok(module.get_operation().disp(&ctx).to_string())
}

/// `R3187`'s probe: `main` and the module initializer lower to two
/// `void ()` functions of internal linkage, which nothing exports.
#[test]
fn the_empty_program_lowers_to_llvm() {
    let module = lower("benchmarks/compile/empty.mojo").unwrap();
    for function in ["main", "__toplevel__"] {
        let symbol = mojito::native::mangle::mangle(function);
        assert!(
            module.contains(&format!("llvm.func @{symbol}: llvm.func <llvm.void () variadic = false>\n      [llvm_function_linkage: llvm.linkage InternalLinkage]")),
            "{module}"
        );
    }
    assert!(!module.contains("unrealized_conversion_cast"), "{module}");
}

/// `R3195`'s probe: a program printing a line lowers whole, its atomic
/// reference counts to `llvm.atomicrmw`.
#[test]
fn a_program_that_prints_lowers_to_llvm() {
    let module = lower("assets/ok/hello_world.mojo").unwrap();
    assert!(module.contains("llvm.atomicrmw"), "{module}");
    assert!(!module.contains("unrealized_conversion_cast"), "{module}");
}

/// `R3208`'s probe: a program holding a `Variant` lowers whole, its
/// payload read through its storage's address.
#[test]
fn a_program_holding_a_variant_lowers_to_llvm() {
    let module = lower_source(
        "from std.utils import Variant\n\ndef main():\n    \
        var value = Variant[Int, String](7)\n    print(value[Int])\n",
    )
    .unwrap();
    assert!(!module.contains("variant_"), "{module}");
    assert!(!module.contains("unrealized_conversion_cast"), "{module}");
}

/// A program no native lowering takes: it raises a typed error with
/// fields across a call (R2093).
const TYPED_ERROR_PROGRAM: &str = "@fieldwise_init\nstruct Bad(Copyable, Movable):\n    \
    var code: Int\n\n@no_inline\ndef f(x: Int) raises Bad -> Int:\n    \
    if x > 0:\n        raise Bad(x)\n    return x\n\ndef main():\n    \
    try:\n        print(f(1))\n    except e:\n        print(e.code)\n";

/// `R3188`'s probe: a call of a function the program defines lowers to an
/// `llvm.call` of its `llvm.func`, and the casts at both ends reconcile.
#[test]
fn a_program_that_calls_a_function_lowers_to_llvm() {
    let module = lower_source("@no_inline\ndef f():\n    pass\n\ndef main():\n    f()\n").unwrap();
    let callee = mojito::native::mangle::mangle("f");
    assert!(
        module.contains(&format!(
            "llvm.call @{callee} () : llvm.func <llvm.void () variadic = false>"
        )),
        "{module}"
    );
    assert!(!module.contains("kgen.call"), "{module}");
    assert!(!module.contains("unrealized_conversion_cast"), "{module}");
}

/// Compile the program `source` under [`NativeLowering::Dialects`] from
/// `entries`, as `mojito compile --native-lowering dialects` does.
fn compile_through_dialects(source: &str, entries: &[&str]) -> Result<NativeModule, PlironError> {
    let compiled = Compiler::default()
        .with_exports(entries.iter().copied())
        .compile_source(source, Path::new("probe.mojo"))
        .expect("the program compiles");
    let options = CompileOptions {
        entries: entries.iter().map(ToString::to_string).collect(),
        sources: vec![("probe.mojo".to_string(), source.to_string())],
        target: NativeTarget::host().expect("the host is a native target"),
        trace_lifecycle: false,
        lowering: NativeLowering::Dialects,
    };
    compile_mir(compiled.drop_elaborated_mir(), &options)
}

/// `R3189`'s probe: a native compile takes the dialect path, and its
/// executable wrapper calls `main` and `__toplevel__`, which keep internal
/// linkage, from the same module.
#[test]
fn a_native_compile_lowers_through_the_dialects() {
    let mut module = compile_through_dialects("def main():\n    pass\n", &["main"]).unwrap();
    module.ensure_exe_wrapper().unwrap();
    let ir = module.llvm_ir(OptLevel::O0).unwrap();
    let symbol = mojito::native::mangle::mangle("main");
    assert!(
        ir.contains(&format!("define internal void @{symbol}()")),
        "{ir}"
    );
    assert!(ir.contains(&format!("call void @{symbol}()")), "{ir}");
    assert!(ir.contains("define i32 @main()"), "{ir}");
}

/// `R3189`'s probe: an entry the JIT looks up by name is exported, as
/// upstream's `KGENCompiler` exports the function it compiles, and a
/// function it calls is not.
#[test]
fn a_jit_entry_is_exported_through_the_dialects() {
    let module = compile_through_dialects(
        "@no_inline\ndef g():\n    pass\n\ndef compute():\n    g()\n",
        &["compute"],
    )
    .unwrap();
    let ir = module.llvm_ir(OptLevel::O0).unwrap();
    let compute = module.mangled_name("compute").expect("the entry compiles");
    let callee = mojito::native::mangle::mangle("g");
    assert!(ir.contains(&format!("define void @{compute}()")), "{ir}");
    assert!(
        ir.contains(&format!("define internal void @{callee}()")),
        "{ir}"
    );
}

/// A native compile through the dialects refuses a program it cannot lower
/// whole, naming what it refuses, and never falls back to the MIR-to-LLVM
/// lowering (decision 8), whose refusal of the program reads otherwise.
#[test]
fn a_native_compile_through_the_dialects_refuses_by_name() {
    let Err(error) = compile_through_dialects(TYPED_ERROR_PROGRAM, &["main"]) else {
        panic!("a typed error with fields crosses a call through the dialects");
    };
    assert!(
        error
            .to_string()
            .contains("which the outcome carries no value of (R2093)"),
        "{error}"
    );
}

/// Run `lower-kgen-to-llvm` alone on the program at `path`, and print the
/// module it converts to, or the error it stops with.
fn convert(path: &str) -> Result<String, String> {
    convert_through(path, Through::KgenToLlvm)
}

/// Run `lower-kgen-to-llvm`, `lower-global-pop-to-llvm`,
/// `lower-pop-to-llvm`, and then `lower-control-flow` on the program at
/// `path`, stopping before the legality check, and print the module they
/// convert to, or the error they stop with.
fn convert_control_flow(path: &str) -> Result<String, String> {
    convert_through(path, Through::ControlFlow)
}

/// The last pass of the pipeline [`convert_through`] runs.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Through {
    KgenToLlvm,
    PopToLlvm,
    ControlFlow,
}

/// Run the pipeline's passes on the program at `path` through `last`, in
/// the pipeline's order, and print the module.
fn convert_through(path: &str, last: Through) -> Result<String, String> {
    let compiled = Compiler::default()
        .compile_path(Path::new(path))
        .expect("the program compiles");
    let target = NativeTarget::host().expect("the host is a native target");
    let (mut ctx, module) = import(&compiled).expect("the program imports");
    let converter = Rc::new(
        TypeConverter::from_module(&ctx, module, &target).expect("the declarations convert"),
    );
    let thunks = Rc::default();
    let mut passes = Passes::default();
    passes.add_pass(LowerKgenToLlvmPass::new(
        Rc::clone(&converter),
        Vec::new(),
        Rc::clone(&thunks),
    ));
    if last >= Through::PopToLlvm {
        passes.add_pass(LowerGlobalPopToLlvmPass::new(Rc::clone(&converter), thunks));
        passes.add_pass(on_each_function(LowerPopToLlvmPass::new(Rc::clone(
            &converter,
        ))));
    }
    if last >= Through::ControlFlow {
        passes.add_pass(on_each_function(LowerControlFlowPass::new(converter)));
    }
    passes
        .run(
            module.get_operation(),
            &mut ctx,
            &mut AnalysisManager::default(),
        )
        .map_err(|error| error.to_string())?;
    Ok(module.get_operation().disp(&ctx).to_string())
}

/// Assert `module` holds no structured control-flow op or terminator.
fn assert_unstructured(module: &str) {
    for op in [
        "hlcf.if",
        "hlcf.loop",
        "hlcf.match",
        "hlcf.yield",
        "hlcf.if_elifcond_yield",
        "hlcf.break",
        "hlcf.continue",
        "hlcf.match_next",
        "hlcf.match_complete",
        "lit.try",
    ] {
        assert!(!module.contains(op), "`{op}` is left: {module}");
    }
}

/// `R3190`'s probe: a `match` whose cases fall through to the next lowers
/// to blocks and branches.
#[test]
fn a_match_lowers_to_branches() {
    let module = convert_control_flow("assets/ok/match_literal_forms.mojo").unwrap();
    assert_unstructured(&module);
    assert!(module.contains("llvm.cond_br"), "{module}");
}

/// `R3190`'s probe: a `try` in a loop, its raises entering its handlers
/// and its `break` and `continue` leaving them, lowers to blocks and
/// branches.
#[test]
fn a_try_in_a_loop_lowers_to_branches() {
    let module = convert_control_flow("assets/ok/try_in_loop_temporary_drop_order.mojo").unwrap();
    assert_unstructured(&module);
}

/// `R3190`'s probe: the aggregates SIMD reductions carry along region
/// edges are copied across each edge.
#[test]
fn aggregates_along_region_edges_copy() {
    let module = convert_control_flow("assets/ok/simd_reductions_float.mojo").unwrap();
    assert_unstructured(&module);
    assert!(module.contains("llvm.memcpy"), "{module}");
}

/// `R3209`'s probe: a `for` over an iterator whose `__next__` raises lands
/// the `MjError` of each raise edge into a `StopIteration` slot and
/// releases it, so the pass converts every call.
#[test]
fn a_raise_edge_into_a_fieldless_typed_error_slot_converts() {
    let module = convert("assets/ok/free_iter_function.mojo").unwrap();
    assert!(!module.contains("kgen.call"), "{module}");
}

/// `R3209`'s probe: a user iterator's `__next__` raising `StopIteration`
/// hands out the `MjError` of its static message `StopIteration()`.
#[test]
fn an_error_return_from_a_fieldless_typed_error_slot_converts() {
    let module = convert("assets/ok/raising_iter_call_edge.mojo").unwrap();
    assert!(!module.contains("lit.error_return"), "{module}");
    assert!(module.contains("llvm.global @mjstr_0"), "{module}");
}

/// `R3210`'s probe: `Tuple$mono.__moveinit__` binds its zero-sized `take`
/// at an address its signature passes nothing for, so its entry gives the
/// parameter one-byte storage, as the MIR lowering's
/// `bind_entry_registers` does.
#[test]
fn an_address_bound_parameter_of_no_slot_converts() {
    let module = convert("assets/ok/io_error_kind.mojo").unwrap();
    let symbol = mojito::native::mangle::mangle("Tuple$mono.__moveinit__");
    let header = format!("llvm.func @{symbol}: llvm.func <llvm.void () variadic = false>");
    let body = module
        .split_once(&header)
        .and_then(|(_, rest)| rest.split_once("llvm.return"))
        .map_or_else(|| panic!("`{symbol}` converts: {module}"), |(body, _)| body);
    assert!(
        body.contains("llvm.alloca [builtin.integer i8 x") && body.contains("[align : 1]"),
        "{body}"
    );
}

/// `R3191`'s probe: on a program that prints, the library's scalar ops
/// (its `Int` arithmetic and compares, `Bool` negation, selects, builtin
/// and numeric casts, and `!kgen.string` reads) all lower.
#[test]
fn a_printing_program_lowers_its_scalar_ops() {
    let module = convert_through("assets/ok/hello_world.mojo", Through::PopToLlvm).unwrap();
    for op in [
        "pop.add",
        "pop.sub",
        "pop.mul",
        "pop.div",
        "pop.floordiv",
        "pop.cmp",
        "pop.select",
        "pop.shl",
        "pop.shr",
        "pop.simd_and",
        "pop.simd_xor",
        "pop.abs",
        "pop.neg",
        "pop.cast_to_builtin",
        "pop.cast_from_builtin",
        "pop.string_size",
        "pop.string_address",
        "pop.cast ",
        " index.",
        "mojito.not",
    ] {
        assert!(!module.contains(op), "`{op}` is left: {module}");
    }
    assert!(module.contains("llvm.icmp"), "{module}");
}

/// `R3193`'s probe: on a program that prints, the memory, address,
/// struct, and array ops all lower.
#[test]
fn a_printing_program_lowers_its_memory_ops() {
    let module = convert_through("assets/ok/hello_world.mojo", Through::PopToLlvm).unwrap();
    for op in [
        "pop.stack_allocation",
        "pop.stack_alloc_lifetime",
        "pop.load",
        "pop.store",
        "pop.pointer_bitcast",
        "pop.offset",
        "kgen.struct_create",
        "kgen.struct_gep",
        "mojito.field_get",
        "mojito.pointer_convert",
    ] {
        assert!(!module.contains(op), "`{op}` is left: {module}");
    }
    assert!(module.contains("llvm.alloca"), "{module}");
}

/// `R3193`'s probe: a function value constant is a global `{ invoke, env }`
/// callable whose `invoke` is its function's thunk, which the module
/// defines.
#[test]
fn a_function_value_constant_names_its_thunk() {
    let module =
        convert_through("assets/ok/instance_method_value.mojo", Through::PopToLlvm).unwrap();
    assert!(!module.contains("#kgen.func.symbol"), "{module}");
    assert!(!module.contains("mojito.closure_make"), "{module}");
    assert!(module.contains("llvm.func @mjthunk_0"), "{module}");
    assert!(module.contains("llvm.symbol_addr <@mjthunk_0"), "{module}");
}
