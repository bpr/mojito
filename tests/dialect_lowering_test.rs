//! The lowering through the dialects (`mojito_pliron::kgen_to_llvm`,
//! `docs/notes/dialect-lowering.md`) on whole programs: the concrete
//! program `mojito_pliron::compile` lowers, `concrete_mir` after
//! `lower_memory`, imported as `kgen.func` ops and lowered to the `llvm`
//! dialect, or refused naming an op no pass converts yet.

use std::path::Path;

use mojito::backend::pliron::kgen_to_llvm::lower_program_to_llvm;
use mojito::backend::pliron::{NativeTarget, PlironError, PlironErrorKind};
use mojito::dialect::pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use mojito::dialect::pliron::linked_list::ContainsLinkedList;
use mojito::dialect::pliron::op::Op;
use mojito::dialect::pliron::operation::Operation;
use mojito::dialect::pliron::printable::Printable;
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

/// Lower `compiled` through the dialects, and print the module it lowers
/// to.
fn lower_compiled(compiled: &CompiledProgram) -> Result<String, PlironError> {
    let concrete = compiled.concrete_mir().expect("the program elaborates");
    let lowered =
        mojito::mir::lower_memory(concrete.program.clone()).expect("the program lowers its memory");
    let target = NativeTarget::host().expect("the host is a native target");
    let (ctx, module) =
        lower_program_to_llvm(&lowered, &|span| compiled.source_point(span), &target, &[])?;
    let names: Vec<String> = module
        .get_body(&ctx, 0)
        .deref(&ctx)
        .iter(&ctx)
        .map(|op| Operation::get_opid(op, &ctx).to_string())
        .collect();
    assert!(
        names.iter().all(|name| name == "llvm.func"),
        "a lowered module holds `llvm.func` ops alone: {names:?}"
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

/// A program printing a line holds ops no pass converts yet, so it is
/// refused, naming one.
#[test]
fn a_program_that_prints_is_refused_by_name() {
    let error = lower("assets/ok/hello_world.mojo").unwrap_err();
    let PlironErrorKind::Unsupported { construct } = &error.kind else {
        panic!("refused other than by name: {error}");
    };
    assert!(
        construct.starts_with('`')
            && construct.ends_with("`, which no pass of the lowering to LLVM converts"),
        "{error}"
    );
}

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
