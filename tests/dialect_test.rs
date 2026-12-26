//! Whole programs compiled through `Compiler` and read as the ops they
//! are: what a run through the elaborator's `kgen.func` ops prints, what
//! the elaborator makes of a program's generators, and how a program's
//! module reads the package it links. A claim about one op is a case of
//! `tests/dialect_verifier/`, and one about a pass a case of
//! `tests/dialect_passes/`.

use std::path::Path;

use mojito::dialect::export::export_declarations;
use mojito::dialect::import::STD_PACKAGE;
use mojito::dialect::kgen::module::entry_roots;
use mojito::dialect::types::ExportContext;
use mojito::native::elaborate::{Elaborated, ElaboratorOptions, elaborate_module};
use mojito::native::mono::MonoError;
use mojito::native::target::NativeTarget;
use mojito::{Compiler, ModuleStage};

mod module_ops;

/// What a run prints, writes to standard error, and binds, or the error it
/// stops with.
fn run_on(compiler: &Compiler, compiled: &mojito::CompiledProgram) -> String {
    match compiler.execute_keeping_output(compiled) {
        Ok(execution) => format!(
            "ok\n{}{}\n--stderr--\n{}{}\n--bindings--\n{:?}",
            execution.compile_time_output,
            execution.output,
            execution.compile_time_stderr,
            execution.stderr,
            execution.bindings
        ),
        Err(failure) => format!(
            "error {}\n{}{}\n--stderr--\n{}{}",
            failure.error,
            failure.compile_time_output,
            failure.output,
            failure.compile_time_stderr,
            failure.stderr
        ),
    }
}

/// A program runs through the elaborator's finished `kgen.func` ops across
/// regions, raises, compile-time applications, source locations, and SIMD:
/// each `assets/ok` fixture finishes, each `assets/runtime_error` fixture
/// stops with an error, and a snippet's top-level bindings are kept.
#[test]
fn programs_run_through_the_dialects() {
    let compiler = Compiler::default();
    for path in [
        "assets/ok/hello_world.mojo",
        "assets/ok/error_library_struct.mojo",
        "assets/ok/if_case_elif_chains_and_while_case.mojo",
        "assets/ok/match_raises_and_finally.mojo",
        "assets/ok/loop_result_two_breaks.mojo",
        "assets/ok/comptime_collections.mojo",
        "assets/ok/ctfe_module_comptime_prints.mojo",
        "assets/ok/reflection_source_location.mojo",
        "assets/ok/template_method_simd_leaf.mojo",
        "assets/runtime_error/list_out_of_range.mojo",
        "assets/runtime_error/file_open_invalid_mode.mojo",
    ] {
        let compiled = compiler
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let ran = run_on(&compiler, &compiled);
        let expected = if path.starts_with("assets/runtime_error/") {
            "error"
        } else {
            "ok\n"
        };
        assert!(ran.starts_with(expected), "{path}: {ran}");
    }
    let snippet = Compiler::default().with_snippet_module_scope();
    let compiled = snippet
        .compile_source(
            "var x = 1\nx += 2\nvar name = String(\"mojito\")\n",
            Path::new("bindings.mojo"),
        )
        .expect("the snippet compiles");
    let ran = run_on(&snippet, &compiled);
    assert!(ran.contains("\"x\""), "{ran}");
}

/// A raise the dialects' splice placed inside an inlined scope leaves that
/// scope by a flag when a splice that breaks its own scope with one
/// inlines the body around it: at `-O0` the raising paths print each
/// error instead of reading the uninitialized value a break of the nearer
/// scope carried.
#[test]
fn a_placed_raise_leaves_nested_inlined_scopes_through_the_dialects() {
    let source = "@inline(.always)\ndef find(s: StringSpan, k: Int) raises -> String:\n    if k < 0:\n        raise Error(\"neg\")\n    var index = 0\n    var seen = 0\n    while index < 10:\n        var end = index + 2\n        if seen == k:\n            return String(s)\n        seen += 1\n        index = end\n    raise Error(\"out of range\")\n\n@inline(.always)\ndef outer(s: String, k: Int) raises -> String:\n    return find(StringSpan(s), k)\n\ndef run(k: Int) raises:\n    print(outer(\"ab\", k))\n\ndef main():\n    try:\n        run(1)\n        run(7)\n    except e:\n        print(\"caught\", e)\n    try:\n        run(-1)\n    except e:\n        print(\"caught\", e)\n";
    let compiler = Compiler::default().with_pre_elaboration(false);
    let compiled = compiler
        .compile_source(source, Path::new("dialect_test.mojo"))
        .expect("compile");
    let ran = run_on(&compiler, &compiled);
    assert!(
        ran.starts_with("ok\nab\ncaught out of range\ncaught neg\n"),
        "{ran}"
    );
}

/// A compile-time application runs the elaborator's own instances, cloned
/// and loaded by the VM, at the default level and at `-O0`, where the
/// clones run the interpreter's passes first: each fixture finishes. A
/// fragment reaching `input` is refused, and one that never returns runs
/// out of fuel.
#[test]
fn compile_time_fragments_run_through_the_dialects() {
    for compiler in [
        Compiler::default(),
        Compiler::default().with_pre_elaboration(false),
    ] {
        for path in [
            "assets/ok/comptime_collections.mojo",
            "assets/ok/vm_backed_ctfe_recursive_call.mojo",
            "assets/ok/ctfe_module_comptime_prints.mojo",
            "assets/ok/ctfe_pointer_struct_result.mojo",
            "assets/ok/ctfe_reference_result_load.mojo",
            "assets/ok/ctfe_serves_keyed_instances.mojo",
        ] {
            let compiled = compiler
                .compile_path(Path::new(path))
                .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
            let ran = run_on(&compiler, &compiled);
            assert!(ran.starts_with("ok\n"), "{path}: {ran}");
        }
        let snippet = compiler.with_snippet_module_scope();
        for (source, expected) in [
            (
                "def ask() raises -> String:\n    return input(\"q\")\n\n\
                 def f() -> Int:\n    try:\n        _ = ask()\n    except:\n        pass\n    \
                 return 1\n\ncomptime X = f()\nprint(X)\n",
                "not safe for VM-backed",
            ),
            (
                "def spin(n: Int) -> Int:\n    var i = n\n    while True:\n        i = i + 1\n    \
                 return i\n\ncomptime X = spin(0)\nprint(X)\n",
                "quota",
            ),
        ] {
            let compiled = snippet
                .compile_source(source, Path::new("fragment.mojo"))
                .expect("the snippet compiles");
            let ran = run_on(&snippet, &compiled);
            assert!(ran.starts_with("error") && ran.contains(expected), "{ran}");
        }
    }
}

/// At `-O0` a bracketed generic `lambda`'s callee is stored in a stack
/// allocation and loaded back before its call; the elaborator over the
/// dialects calls the body every store names and erases the allocation
/// with the value.
#[test]
fn a_call_through_a_generic_allocation_runs_through_the_dialects() {
    let path = "assets/ok/lambda_generic_comptime.mojo";
    for compiler in [
        Compiler::default(),
        Compiler::default().with_pre_elaboration(false),
    ] {
        let compiled = compiler
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let ran = run_on(&compiler, &compiled);
        assert!(ran.starts_with("ok\n8\n15\n33\n"), "{ran}");
    }
}

/// Each generator placed before it is elaborated
/// (`GeneratorModule::of_module`) clones into instances that lower as those
/// placed after elaboration do: the same ops, each at the same one
/// location, with the same call sites and no name but an error slot's,
/// across a compile-time `if`'s splice and a call-site chain. The second
/// elaboration runs on the program emitted again.
#[test]
fn generators_placed_before_elaboration_lower_as_placed_after_it() {
    use mojito::dialect::lowering_detail::place_for_lowering;
    use mojito::dialect::pliron::op::Op;
    use mojito::dialect::pliron::printable::Printable;
    use mojito::native::elaborate::Placing;
    use mojito::token::SourceSpan;

    for path in [
        "assets/ok/reflection_source_location.mojo",
        "assets/ok/variadic_pack_upstream_spellings.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let locate = |span: &SourceSpan| compiled.source_point(span);
        let lowered = |place: Option<&Placing<'_>>| {
            let elaborated = place.map_or_else(
                || compiled.elaborate_generators(),
                |place| compiled.elaborate_generators_placed(place),
            );
            let (mut ctx, elaborated) =
                elaborated.unwrap_or_else(|error| panic!("{path} elaborates: {error}"));
            let module = elaborated.module;
            place_for_lowering(&mut ctx, module, &locate, &locate)
                .unwrap_or_else(|error| panic!("{path} places: {}", error.disp(&ctx)));
            module.get_operation().disp(&ctx).to_string()
        };
        let placed = lowered(Some(&locate));
        assert!(
            placed.contains("line: "),
            "{path}: the module prints its locations"
        );
        assert_eq!(placed, lowered(None), "{path}");
    }
}

/// `path`'s module as the elaborator reads it, with the package it links.
fn elaborable_module(
    path: &str,
) -> (
    mojito::dialect::pliron::context::Context,
    mojito::dialect::pliron::builtin::ops::ModuleOp,
    Option<mojito::declarations::ImportedDeclarations>,
) {
    let compiled = Compiler::default()
        .compile_path(Path::new(path))
        .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
    let (ctx, module) = compiled
        .module_at(ModuleStage::Elaborable)
        .unwrap_or_else(|error| panic!("{path} reaches the elaborator: {error}"));
    (ctx, module, compiled.declarations().imported.clone())
}

/// Every op beneath `op`, itself included, in order.
fn every_op(
    ctx: &mojito::dialect::pliron::context::Context,
    op: mojito::dialect::pliron::context::Ptr<mojito::dialect::pliron::operation::Operation>,
) -> Vec<mojito::dialect::pliron::context::Ptr<mojito::dialect::pliron::operation::Operation>> {
    use mojito::dialect::pliron::linked_list::ContainsLinkedList;

    let mut ops = vec![op];
    for region in op.deref(ctx).regions() {
        for block in region.deref(ctx).iter(ctx) {
            for inner in block.deref(ctx).iter(ctx) {
                ops.extend(every_op(ctx, inner));
            }
        }
    }
    ops
}

/// The symbol-use verifier's verdict on `module`, its package `package`.
fn symbol_uses(
    ctx: &mojito::dialect::pliron::context::Context,
    module: mojito::dialect::pliron::builtin::ops::ModuleOp,
    package: Option<&mojito::declarations::ImportedDeclarations>,
) -> Result<(), String> {
    use mojito::dialect::pliron::printable::Printable;

    mojito::dialect::kgen::call::verify_symbol_uses(ctx, module, &|name| {
        package.filter(|_| name == STD_PACKAGE).cloned()
    })
    .map_err(|error| error.disp(ctx).to_string())
}

/// A callee the program's linked package defines is typed by the
/// generator that package's declaration signs: a `kgen.call` of a `std` function
/// whose signature names another type is refused.
#[test]
fn a_linked_callee_unlike_its_package_declaration_is_refused() {
    use mojito::dialect::kgen::call::{ATTR_KEY_CALLEE, CallOp, FuncSymbolAttr};
    use mojito::dialect::kgen::ops::{ExternGeneratorOp, GeneratorOp, Signature};
    use mojito::dialect::pliron::builtin::op_interfaces::SingleBlockRegionInterface;
    use mojito::dialect::pliron::linked_list::ContainsLinkedList;
    use mojito::dialect::pliron::op::Op;
    use mojito::dialect::pliron::operation::{Operation, verify_operation};

    let (ctx, module, package) = elaborable_module("assets/ok/hello_world.mojo");
    assert!(package.is_some());
    verify_operation(module.get_operation(), &ctx).unwrap();
    symbol_uses(&ctx, module, package.as_ref()).unwrap();
    let defined: Vec<String> = module
        .get_body(&ctx, 0)
        .deref(&ctx)
        .iter(&ctx)
        .filter(|op| {
            Operation::is_op::<GeneratorOp>(*op, &ctx)
                || Operation::is_op::<ExternGeneratorOp>(*op, &ctx)
        })
        .map(|op| Signature::of(&ctx, op).unwrap().symbol)
        .collect();
    let calls: Vec<_> = every_op(&ctx, module.get_operation())
        .into_iter()
        .filter(|op| Operation::is_op::<CallOp>(*op, &ctx))
        .map(|op| {
            let callee = op
                .deref(&ctx)
                .attributes
                .get::<FuncSymbolAttr>(&ATTR_KEY_CALLEE)
                .cloned()
                .unwrap();
            (op, callee)
        })
        .collect();
    let (call, linked) = calls
        .iter()
        .find(|(_, callee)| !defined.contains(&callee.symbol))
        .expect("a call of a `std` function");
    let other = calls
        .iter()
        .map(|(_, callee)| callee.signature)
        .find(|signature| *signature != linked.signature)
        .expect("a callee of another signature");
    call.deref_mut(&ctx).attributes.set(
        ATTR_KEY_CALLEE.clone(),
        FuncSymbolAttr {
            signature: other,
            ..linked.clone()
        },
    );
    let error = symbol_uses(&ctx, module, package.as_ref()).unwrap_err();
    assert!(
        error.contains("but its generator's `funcTypeGenerator` is"),
        "{error}"
    );
}

/// A struct the program's linked package declares is judged by that
/// declaration: a
/// `kgen.struct_create` of `std`'s `Error` passing two operands, or an
/// operand of another type, is refused.
#[test]
fn a_linked_struct_creation_unlike_its_package_declaration_is_refused() {
    use mojito::dialect::kgen::aggregate::StructCreateOp;
    use mojito::dialect::pliron::op::Op;
    use mojito::dialect::pliron::operation::{Operation, verify_operation};
    use mojito::dialect::pliron::printable::Printable;
    use mojito::dialect::pliron::r#type::Typed;

    for (operands, expected) in [
        (2, "passes 2 operands for the 1 fields of `Error`"),
        (1, "`kgen.struct_create`'s operand 0 is a"),
    ] {
        let (mut ctx, module, package) =
            elaborable_module("assets/ok/explicit_destroy_raise_edges.mojo");
        verify_operation(module.get_operation(), &ctx).unwrap();
        symbol_uses(&ctx, module, package.as_ref()).unwrap();
        let create = every_op(&ctx, module.get_operation())
            .into_iter()
            .find(|op| {
                Operation::is_op::<StructCreateOp>(*op, &ctx)
                    && op.deref(&ctx).get_num_operands() == 1
                    && op
                        .deref(&ctx)
                        .get_result(0)
                        .get_type(&ctx)
                        .disp(&ctx)
                        .to_string()
                        .ends_with("<\"Error\" []>")
            })
            .expect("a creation of `std`'s `Error`");
        let error = create.deref(&ctx).get_result(0);
        let ty = error.get_type(&ctx);
        let elements = match operands {
            2 => vec![create.deref(&ctx).get_operand(0); 2],
            _ => vec![error],
        };
        let edited = StructCreateOp::new(&mut ctx, elements, ty);
        edited.get_operation().insert_after(&ctx, create);
        let message = symbol_uses(&ctx, module, package.as_ref()).unwrap_err();
        assert!(message.contains(expected), "`{expected}` not in {message}");
    }
}

/// A module placed for the lowering keeps one location per op, and names
/// nothing but error slots, through the inliner and every pass after it.
/// `simplify-cf`, in the inliner's function pipeline, removes a `with`'s
/// `lit.try` once its body can no longer raise into it; the slot that `try`
/// named then loses its name too, so no later pass reads the function as one
/// not yet placed, which would fuse the locations of what it makes and
/// leave spliced ops unlocated.
#[test]
fn a_lowering_module_keeps_its_locations_through_its_final_passes() {
    use mojito::dialect::lowering_detail::place_for_lowering;
    use mojito::dialect::pliron::common_traits::Named;
    use mojito::dialect::pliron::context::{Context, Ptr};
    use mojito::dialect::pliron::linked_list::ContainsLinkedList;
    use mojito::dialect::pliron::location::Location;
    use mojito::dialect::pliron::op::Op;
    use mojito::dialect::pliron::operation::Operation;
    use mojito::dialect::pliron::pass::AnalysisManager;
    use mojito::dialect::pliron::printable::Printable;
    use mojito::dialect::transforms::pass_named;

    fn walk(ctx: &Context, op: Ptr<Operation>, out: &mut Vec<String>) {
        let held = op.deref(ctx);
        let name = Operation::get_opid(op, ctx).to_string();
        if matches!(held.loc(), Location::Fused { metadata: None, .. }) {
            out.push(format!(
                "`{name}` fuses its location: {}",
                held.loc().disp(ctx)
            ));
        }
        for result in held.results() {
            if result.given_name(ctx).is_some() && name != "pop.stack_allocation" {
                out.push(format!("`{name}` names its result"));
            }
        }
        for region in held.regions() {
            for block in region.deref(ctx).iter(ctx) {
                for inner in block.deref(ctx).iter(ctx) {
                    walk(ctx, inner, out);
                }
            }
        }
    }

    let path = "assets/ok/with_statement.mojo";
    let compiled = Compiler::default()
        .compile_path(Path::new(path))
        .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
    let (mut ctx, elaborated) = compiled
        .elaborate_generators()
        .unwrap_or_else(|error| panic!("{path} elaborates: {error}"));
    let module = elaborated.module;
    let locate = |span: &_| compiled.source_point(span);
    place_for_lowering(&mut ctx, module, &locate, &locate)
        .unwrap_or_else(|error| panic!("{path} places: {}", error.err));
    let roots: Vec<String> = elaborated.entries.values().cloned().collect();
    let mut analyses = AnalysisManager::default();
    for pass in compiled.concrete_pipeline().final_body_passes() {
        let registered = pass_named(pass).unwrap_or_else(|| panic!("the dialects hold `{pass}`"));
        (registered.build)(&roots)
            .run(module.get_operation(), &mut ctx, &mut analyses)
            .unwrap_or_else(|error| panic!("{path} runs `{pass}`: {}", error.err));
    }
    let mut found = Vec::new();
    walk(&ctx, module.get_operation(), &mut found);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The package bodies `path`'s elaboration could reach from `roots`, given
/// the names of the program's own functions, each cloned into the program's
/// module of generators when first reached, as upstream materializes a
/// package's generator on its first use: the module verifies with those
/// bodies joined to it, and holds each. Returns how many it reached.
fn materializes_on_demand(path: &str, roots: impl FnOnce(Vec<String>) -> Vec<String>) -> usize {
    use mojito::dialect::import::GeneratorModule;
    use mojito::dialect::kgen::call::FuncSymbolAttr;
    use mojito::dialect::pliron::op::Op;
    use mojito::dialect::pliron::operation::verify_operation;
    use mojito::dialect::pliron::printable::Printable;

    let compiled = Compiler::default()
        .compile_path(Path::new(path))
        .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
    let bodies = &compiled.imported_package().expect("links std").bodies;
    let declarations = compiled.declarations();
    let (mut ctx, module) = compiled.module_at(ModuleStage::Elaborable).unwrap();
    let own = module_ops::names(&ctx, module);
    let mut generators = GeneratorModule::of_module(&ctx, module, declarations, None).unwrap();
    let mut reached = Vec::new();
    let mut work = roots(own.clone());
    let mut seen = std::collections::HashSet::new();
    while let Some(name) = work.pop() {
        if !seen.insert(name.clone()) {
            continue;
        }
        let known = generators.function(&name).is_some();
        let Some(op) = generators
            .materialize(&mut ctx, bodies, &name)
            .unwrap_or_else(|error| panic!("`{name}` materializes: {}", error.err))
        else {
            continue;
        };
        if !known {
            reached.push(name);
        }
        for inner in every_op(&ctx, op) {
            for attribute in inner.deref(&ctx).attributes.0.values() {
                if let Some(callee) = attribute.downcast_ref::<FuncSymbolAttr>() {
                    work.push(callee.symbol.clone());
                }
            }
        }
    }
    verify_operation(module.get_operation(), &ctx)
        .unwrap_or_else(|error| panic!("{path}'s module verifies: {}", error.disp(&ctx)));
    symbol_uses(&ctx, module, declarations.imported.as_ref()).unwrap();
    let joined: Vec<String> = own.into_iter().chain(reached.iter().cloned()).collect();
    assert_eq!(module_ops::names(&ctx, module), joined);
    reached.len()
}

/// Each package body a program's own bodies reach joins its module on
/// first use.
#[test]
fn a_programs_package_bodies_materialize_on_demand() {
    let reached = materializes_on_demand("assets/ok/hello_world.mojo", |own| own);
    assert!(reached > 0);
}

/// A `_REMOVED_ARG` clone a package body's finish made, which reads its
/// struct's parameters by the declaration the package registered for it,
/// materializes beside the bodies it reaches.
#[test]
fn a_package_clone_materializes_beside_its_callees() {
    let reached = materializes_on_demand("assets/ok/hello_world.mojo", |_| {
        vec!["TypeList.copy$REMOVED$ARG".to_string()]
    });
    assert!(reached > 0);
}

/// A name the module holds is its own op, a name the package has no body
/// for materializes nothing, and a package body is cloned once.
#[test]
fn a_package_body_materializes_once() {
    use mojito::dialect::import::GeneratorModule;

    let compiled = Compiler::default()
        .compile_path(Path::new("assets/ok/hello_world.mojo"))
        .unwrap();
    let bodies = &compiled.imported_package().unwrap().bodies;
    let (mut ctx, module) = compiled.module_at(ModuleStage::Elaborable).unwrap();
    let mut module =
        GeneratorModule::of_module(&ctx, module, compiled.declarations(), None).unwrap();
    let main = module.function("main").expect("the program's own body");
    assert_eq!(
        module.materialize(&mut ctx, bodies, "main").unwrap(),
        Some(main)
    );
    assert_eq!(
        module
            .materialize(&mut ctx, bodies, "no$such$body")
            .unwrap(),
        None
    );
    let name = "TypeList.copy$REMOVED$ARG";
    let op = module.materialize(&mut ctx, bodies, name).unwrap().unwrap();
    assert_eq!(
        module.materialize(&mut ctx, bodies, name).unwrap(),
        Some(op)
    );
}

/// What the elaborator over `kgen.generator` ops made of a program.
struct ElaboratedInstances {
    /// Each accepted instance's name.
    accepted: Vec<String>,
    /// Each refusal, by its construct's name, with its instance.
    refused: Vec<(&'static str, String)>,
    /// What the instance `main` calls, as the elaborator wrote it.
    main_callees: Vec<String>,
}

/// `compiled` elaborated from its entry roots, its module as the passes
/// before the elaborator leave it, each refusal recorded, with the context
/// holding the instances.
fn elaborate(
    compiled: &mojito::compiler::CompiledProgram,
) -> Result<(mojito::dialect::pliron::context::Context, Elaborated), MonoError> {
    let (mut ctx, module) = compiled
        .module_at(ModuleStage::Elaborable)
        .unwrap_or_else(|error| panic!("the program reaches the elaborator: {error}"));
    let declarations =
        export_declarations(&ctx, &ExportContext::default(), module, &|_| None).unwrap();
    let entries = entry_roots(&ctx, module);
    let target = NativeTarget::host();
    let elaborated = elaborate_module(
        &mut ctx,
        &|span| compiled.source_point(span),
        None,
        (module, &declarations),
        compiled.imported_package().map(|package| &package.bodies),
        &entries,
        ElaboratorOptions {
            target: target.as_ref(),
            optimize_interpreter: false,
        },
    )?;
    Ok((ctx, elaborated))
}

fn elaborate_instances(compiled: &mojito::compiler::CompiledProgram) -> ElaboratedInstances {
    let (ctx, elaborated) = elaborate(compiled).expect("the elaborator elaborates");
    let functions = module_ops::functions(&ctx, elaborated.module);
    let main_callees = functions
        .iter()
        .find(|(name, _)| name == "main")
        .map_or_default(|(_, main)| module_ops::callees(&ctx, *main))
        .into_iter()
        .map(|(callee, _)| callee)
        .collect();
    ElaboratedInstances {
        accepted: functions.into_iter().map(|(name, _)| name).collect(),
        refused: elaborated
            .refusals
            .iter()
            .map(|refusal| (refusal.construct.name(), refusal.instance.clone()))
            .collect(),
        main_callees,
    }
}

fn elaborate_path_instances(path: &str) -> ElaboratedInstances {
    let compiled = Compiler::default()
        .compile_path(Path::new(path))
        .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
    elaborate_instances(&compiled)
}

fn elaborate_source_instances(source: &str) -> ElaboratedInstances {
    let compiled = Compiler::default()
        .compile_source(source, Path::new("elaborate.mojo"))
        .unwrap_or_else(|error| panic!("the program compiles: {error}"));
    elaborate_instances(&compiled)
}

/// A program whose whole reach is plain elaborates over the generators
/// with no refusal, `main` among its instances.
#[test]
fn elaborates_a_plain_program() {
    let elaborated =
        elaborate_path_instances("assets/ok/origin_delegated_call_with_arguments.mojo");
    assert_eq!(elaborated.refused, Vec::new());
    assert!(elaborated.accepted.iter().any(|name| name == "main"));
}

/// A printing program elaborates whole, `main` among its instances.
#[test]
fn elaborates_a_printing_program() {
    let elaborated = elaborate_path_instances("assets/ok/hello_world.mojo");
    assert_eq!(elaborated.refused, Vec::new());
    assert!(elaborated.accepted.iter().any(|name| name == "main"));
}

/// A `comptime for` unrolls where the walk reaches it, its header's stubs
/// (`paramfor_has_next`, `paramfor_next_iter`, `paramfor_next_value`) built
/// as fragment members, each destroy through `Deinitable`'s witness among
/// them folded and lowered. Loops nested, broken out of, continued, and
/// returned from elaborate whole, each generic's instance and the header's
/// stub accepted.
#[test]
fn elaborates_comptime_for_loops() {
    for (source, instances) in [
        (
            "def sum_to[n: Int]() -> Int:\n    var total = 0\n    comptime for i in range(n):\n        total += i\n    return total\n\n\n\
             def main():\n    var t = sum_to[3]() + sum_to[0]()\n    _ = t\n",
            &["sum_to$mono", "main"][..],
        ),
        (
            "def find[n: Int]() -> Int:\n    var found = -1\n    comptime for i in range(n):\n        comptime if i == 2:\n            found = i\n            break\n        comptime for j in range(2):\n            found += j\n            continue\n    return found\n\n\n\
             def first[n: Int](x: Int) -> Int:\n    comptime for i in range(n):\n        if x == i:\n            return i\n    return -1\n\n\n\
             def main():\n    var t = find[4]() + find[1]() + first[3](2)\n    _ = t\n",
            &["find$mono", "first$mono", "main"][..],
        ),
    ] {
        let elaborated = elaborate_source_instances(source);
        assert_eq!(elaborated.refused, Vec::new());
        for instance in instances
            .iter()
            .chain(&["__module$std$builtin$$stubs$paramfor_has_next$mono"])
        {
            assert!(
                elaborated
                    .accepted
                    .iter()
                    .any(|name| name.starts_with(instance)),
                "`{instance}` among {:?}",
                elaborated.accepted
            );
        }
    }
}

/// A destroy through `Deinitable`'s witness is folded before the walk and
/// lowered by its element's kind: a register-passable element naming its
/// destructor is read and passed to it (`R`, `D`), a memory-only one is
/// destroyed through its reference (`_ZeroStartingRange`), and one whose
/// destroy runs no code is `none` (`Int`). Each destroy's instance is
/// accepted, and none is refused for a destroy or a foreign op.
#[test]
fn elaborates_destroy_witnesses() {
    for (path, instances) in [
        (
            "assets/ok/register_passable_one_field_lifecycle.mojo",
            &[
                "$comptime$Tuple.__deinit__$c0$mono$T$pack$R$Int",
                "__module$std$builtin$$stubs$paramfor_has_next$mono",
            ][..],
        ),
        (
            "assets/ok/zero_sized_register_passable_argument.mojo",
            &["$comptime$Tuple.__deinit__$c0$mono$T$pack$D$D"][..],
        ),
        (
            "benchmarks/compile/trait_defaults.mojo",
            &["List$mono$TInt.__deinit__"][..],
        ),
    ] {
        let elaborated = elaborate_path_instances(path);
        assert!(
            elaborated.refused.iter().all(|(construct, _)| !matches!(
                *construct,
                "drop-by-parts" | "not-a-generator-op"
            )),
            "{path}: {:?}",
            elaborated.refused
        );
        for instance in instances {
            assert!(
                elaborated
                    .accepted
                    .iter()
                    .any(|name| name.starts_with(instance)),
                "{path}: `{instance}` among {:?}",
                elaborated.accepted
            );
        }
    }
}

/// A destroy of `Variant` storage naming no destructor is destroyed by its
/// parts (`Instantiation::destroy_by_parts`): its storage read and each
/// payload whose destroy runs code destroyed under its tag, through the
/// payload's destructor. The program elaborates whole, each `set` instance
/// accepted, and no corpus instance holding one is refused for it.
#[test]
fn elaborates_a_variant_destroy_by_parts() {
    let quiet = |name: &str| {
        format!(
            "struct {name}(Movable):\n    var v: Int\n\n    def __init__(out self, v: Int):\n        \
             self.v = v\n\n    def __deinit__(deinit self):\n        _ = self.v\n\n\n"
        )
    };
    let elaborated = elaborate_source_instances(&format!(
        "from std.utils import Variant\n\n\n{}{}def main():\n    var x = Variant[D, Int](D(1))\n    \
         x.set[D](D(2))\n    _ = x^\n    var y = Variant[D, E](E(3))\n    y.set[D](D(4))\n    \
         _ = y^\n",
        quiet("D"),
        quiet("E")
    ));
    assert_eq!(elaborated.refused, Vec::new());
    for instance in [
        "__module$std$utils$variant$Variant$mono$TD$TInt.set$ov$T$Movable$mono$TD",
        "__module$std$utils$variant$Variant$mono$TD$TE.set$ov$T$Movable$mono$TD",
    ] {
        assert!(
            elaborated.accepted.iter().any(|name| name == instance),
            "`{instance}` among {:?}",
            elaborated.accepted
        );
    }
    for path in [
        "assets/ok/variant_owning_api.mojo",
        "assets/ok/variant_payload_moved_in.mojo",
        "assets/ok/implicit_conversion_own_parameters.mojo",
        "assets/ok/io_error_kind.mojo",
    ] {
        let elaborated = elaborate_path_instances(path);
        let refused: Vec<_> = elaborated
            .refused
            .iter()
            .filter(|(construct, _)| matches!(*construct, "drop-by-parts" | "not-a-generator-op"))
            .collect();
        assert_eq!(refused, Vec::<&(&str, String)>::new(), "{path}");
    }
}

/// A nested body's direct call, one nested in a `comptime for`'s region
/// under each clone's iteration, a function value, and a `def(...)`
/// bound's `__call__` of a nested callee each name an instance the
/// elaborator builds and accepts, one per `comptime for` clone.
#[test]
fn elaborates_nested_bodies_and_function_values() {
    let elaborated = elaborate_source_instances(
        "def outer[n: Int]() -> Int:\n    def inner() -> Int:\n        return n * 2\n\n    \
         return inner()\n\n\n\
         def looped[n: Int]() -> Int:\n    var total = 0\n    comptime for i in range(n):\n\n        \
         def step() -> Int:\n            return i + 1\n\n        total += step()\n    \
         return total\n\n\n\
         def main():\n    var t = outer[3]() + looped[2]()\n    _ = t\n",
    );
    assert_eq!(elaborated.refused, Vec::new());
    let nested = |prefix: &str| {
        elaborated
            .accepted
            .iter()
            .filter(|name| name.starts_with(prefix))
            .count()
    };
    assert_eq!(nested("outer$inner"), 1, "{:?}", elaborated.accepted);
    assert_eq!(nested("looped$step"), 2, "{:?}", elaborated.accepted);
    let elaborated = elaborate_source_instances(
        "def main():\n    var v = SIMD[DType.int32, 4](1, 2, 3, 4)\n    var t = v.reduce_add()\n    \
         _ = t\n",
    );
    assert!(
        elaborated
            .accepted
            .iter()
            .any(|name| name.contains("reduce_add") && name.contains("add_fn")),
        "{:?}",
        elaborated.accepted
    );
    // A `pop.global_constant` holding a specialized function's symbol
    // names its instance.
    let elaborated = elaborate_path_instances("assets/ok/callable_param_specialized_function.mojo");
    assert!(
        elaborated
            .accepted
            .iter()
            .any(|name| name.starts_with("__module$std$builtin$globals$global_constant$mono")),
        "{:?}",
        elaborated.accepted
    );
}

/// A call through a function value naming a known body is that body's
/// direct call, its instance bound at the call: a function's and a
/// method's value, a `deinit` receiver spilled to
/// storage the call consumes, a generic function's value bound at the call
/// and its unread constant erased, and a nested body's generator. A call
/// through a run-time value stays indirect, its origin contract cleared.
/// The program elaborates whole, `main` calling the `deinit` method
/// directly, and no fixture's instance is refused for a call through a
/// value.
#[test]
fn elaborates_indirect_calls() {
    let elaborated = elaborate_source_instances(
        "struct S(Copyable):\n    var x: Int\n\n    def __init__(out self, x: Int):\n        \
         self.x = x\n\n    def get(self) -> Int:\n        return self.x\n\n    \
         def take(deinit self) -> Int:\n        return self.x\n\n\n\
         def seven() -> Int:\n    return 7\n\n\n\
         def twice[T: Intable](x: T) -> Int:\n    return Int(x) * 2\n\n\n\
         def apply(f: def(Int) thin -> Int, x: Int) -> Int:\n    return f(x)\n\n\n\
         def main():\n    var h = seven\n    var g = S.get\n    var t = S.take\n    \
         var w = twice[Int]\n    var s = S(3)\n    \
         var n = h() + g(s) + t(S(7)) + w(4) + apply(twice[Int], 5)\n    _ = n\n",
    );
    assert_eq!(elaborated.refused, Vec::new());
    assert!(
        elaborated
            .main_callees
            .iter()
            .any(|callee| callee.contains("take")),
        "{:?}",
        elaborated.main_callees
    );
    for path in [
        "assets/ok/instance_method_value.mojo",
        "assets/ok/writable_trait_library.mojo",
        "assets/ok/lambda_generic_comptime.mojo",
        "assets/ok/lambda_hof.mojo",
        "assets/ok/origin_only_function_type_runtime_parameter.mojo",
        "assets/ok/callable_pack_cases.mojo",
        "assets/ok/generic_function_value_binder.mojo",
    ] {
        let elaborated = elaborate_path_instances(path);
        assert!(
            elaborated
                .refused
                .iter()
                .all(|(construct, _)| *construct != "call-indirect"),
            "{path}: {:?}",
            elaborated.refused
        );
    }
}

/// Each instance's `kgen.rebind`s are judged and erased: an alias of its operand, a chain root only rebinds read retyped
/// to the type it is read at (an entry argument and a `!kgen.simd`
/// constant among them), and a reference whose referent `LowerLIT` types
/// apart bitcast through its address. No instance is refused for a
/// rebind, and the instance holding each is accepted.
#[test]
fn elaborates_rebinds() {
    let elaborated = elaborate_source_instances(
        "def width[dt: DType, w: Int](x: SIMD[dt, w]) -> SIMD[dt, 1]:\n    return rebind[SIMD[dt, 1]](x)\n\n\n\
         def main():\n    var a = width[DType.int32, 1](SIMD[DType.int32, 1](7))\n    _ = a\n",
    );
    assert_eq!(elaborated.refused, Vec::new());
    assert!(
        elaborated
            .accepted
            .iter()
            .any(|name| name.starts_with("width$mono")),
        "{:?}",
        elaborated.accepted
    );
    for (path, instance) in [
        (
            "assets/ok/rebind_reference_across_mut_argument.mojo",
            "View.get$mono",
        ),
        (
            "assets/ok/std_numerics_nan_classes.mojo",
            "__module$std$utils$numerics$nan$mono",
        ),
        (
            "assets/ok/tuple_reverse_concat.mojo",
            "$comptime$Tuple.reverse$c0$mono",
        ),
    ] {
        let elaborated = elaborate_path_instances(path);
        assert!(
            elaborated
                .accepted
                .iter()
                .any(|name| name.starts_with(instance)),
            "{path}: {:?}",
            elaborated.accepted
        );
        assert!(
            elaborated
                .refused
                .iter()
                .all(|(construct, _)| *construct != "rebind"),
            "{path}: {:?}",
            elaborated.refused
        );
    }
}

/// A rebind whose two types an instance closes apart fails the
/// elaboration in the pin's words.
#[test]
fn elaborating_fails_a_rebind_whose_types_disagree() {
    for path in [
        "assets/type_error/rebind_generic_body_mismatch.mojo",
        "assets/type_error/rebind_method_instance_mismatch.mojo",
        "assets/type_error/rebind_place_projection_mismatch.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} checks: {error}"));
        let Err(error) = elaborate(&compiled) else {
            panic!("{path} elaborates");
        };
        assert!(
            error
                .to_string()
                .contains("rebind input type 'String' does not match result type"),
            "{path}: {error}"
        );
    }
}

/// A call passes a pack whole, a witness or method call keeping its spread
/// past the receiver it now passes, and an instance's packs are expanded:
/// an LLVM intrinsic call takes the elements its
/// `kgen.struct_load_indirect` loads, and a `kgen.struct_concat` of closed
/// structs is their elements' struct. Each generic's instance is
/// accepted.
#[test]
fn elaborates_pack_spreads() {
    let spreads = elaborate_source_instances(
        "struct Sink:\n    var base: Int\n\n    def __init__(out self):\n        self.base = 3\n\n\
             \x20   def take[*Ts: Intable](self, *args: *Ts) -> Int:\n        var s = self.base\n\
             \x20       comptime for i in range(args.__len__()):\n            s += Int(args[i])\n        return s\n\n\n\
         trait Taker:\n    def take[*Ts: Intable](self, *args: *Ts) -> Int:\n        ...\n\n\n\
         struct T2(Taker):\n    var base: Int\n\n    def __init__(out self):\n        self.base = 7\n\n\
             \x20   def take[*Ts: Intable](self, *args: *Ts) -> Int:\n        var s = self.base\n\
             \x20       comptime for i in range(args.__len__()):\n            s += Int(args[i])\n        return s\n\n\n\
         def fwd[*Ts: Intable](*args: *Ts) -> Int:\n    return Sink().take(*args)\n\n\n\
         def gen[T: Taker, *Ts: Intable](t: T, *args: *Ts) -> Int:\n    return t.take(*args)\n\n\n\
         def count[*Ts: Intable](*args: *Ts) -> Int:\n    var s = 0\n\
             \x20   comptime for i in range(args.__len__()):\n        s += Int(args[i])\n    return s\n\n\n\
         def direct[*Ts: Intable](*args: *Ts) -> Int:\n    return count(*args)\n\n\n\
         def main():\n    var n = fwd(1, 2) + gen(T2(), 1, 2, 3) + direct(4, 5)\n    _ = n\n",
    );
    assert_eq!(spreads.refused, Vec::new());
    for generic in ["fwd$mono", "gen$mono", "direct$mono"] {
        assert!(
            spreads
                .accepted
                .iter()
                .any(|name| name.starts_with(generic)),
            "{generic} is accepted: {:?}",
            spreads.accepted
        );
    }
    for (path, generic) in [
        (
            "assets/ok/bit_count_ops.mojo",
            "__module$std$bit$pop_count$mono",
        ),
        ("assets/ok/std_numerics_nan_classes.mojo", "isnan$mono"),
        ("assets/ok/llvm_intrinsic_shuffles.mojo", "rotate_left$mono"),
        (
            "assets/ok/sys_intrinsics_expect.mojo",
            "__module$std$sys$intrinsics$expect$mono",
        ),
        ("assets/ok/pack_concat_call.mojo", "total_with_ends$mono"),
    ] {
        let elaborated = elaborate_path_instances(path);
        assert!(
            elaborated
                .accepted
                .iter()
                .any(|name| name.contains(generic)),
            "{path}: {generic} is accepted"
        );
    }
}

/// An instance's lane gather breaking its bound, a shuffle's mask element
/// past its operands' lanes or an array index past its size, fails the
/// elaboration with the message its fixture pins.
#[test]
fn elaborating_fails_a_lane_gather() {
    for path in [
        "assets/type_error/mlir_simd_shuffle_instance_mask_out_of_bounds.mojo",
        "assets/type_error/mlir_pop_array_instance_get_out_of_bounds.mojo",
    ] {
        assert_elaboration_fails_as_pinned(path);
    }
}

/// The elaborator gives no whole program for the one at `path`, its error
/// holding the fixture's `# expect:` substring.
fn assert_elaboration_fails_as_pinned(path: &str) {
    let source = std::fs::read_to_string(path).expect("the fixture reads");
    let expected = source
        .lines()
        .find_map(|line| line.strip_prefix("# expect:"))
        .map_or_else(|| panic!("{path} pins its message"), str::trim);
    let compiled = Compiler::default()
        .compile_path(Path::new(path))
        .unwrap_or_else(|error| panic!("{path} checks: {error}"));
    let Err(error) = elaborate(&compiled).and_then(|(_, elaborated)| elaborated.whole()) else {
        panic!("{path} elaborates");
    };
    assert!(error.to_string().contains(expected), "{path}: {error}");
}

/// A `comptime if` is decided under each instance, closed and symbolic
/// conditions alike, its taken arm spliced where it stood: an `elif` chain
/// whose arms return, an arm yielding the op's result, and an arm that
/// returns before a `comptime assert` the dead tail still judges.
#[test]
fn elaborates_comptime_ifs() {
    for (source, generics) in [
        (
            "def pick[n: Int]() -> Int:\n    comptime if n > 2:\n        return n * 2\n    elif n > 0:\n        return n\n    else:\n        return 0\n\n\n\
             def twice[flag: Bool](x: Int) -> Int:\n    var y = x\n    comptime if flag:\n        y = y * 2\n    return y\n\n\n\
             def main():\n    var total = pick[3]() + pick[1]() + pick[0]()\n    total = total + twice[True](total) + twice[False](total)\n",
            ["pick$mono", "twice$mono"],
        ),
        (
            "def first[n: Int]() -> Int:\n    comptime if n > 0:\n        return n\n    comptime assert n > 0, \"n must be positive\"\n    return 0\n\n\n\
             def main():\n    var total = first[2]() + first[5]()\n    _ = total\n",
            ["first$mono", "first$mono"],
        ),
    ] {
        let elaborated = elaborate_source_instances(source);
        assert_eq!(elaborated.refused, Vec::new(), "{source}");
        for generic in generics {
            assert!(
                elaborated
                    .accepted
                    .iter()
                    .any(|name| name.starts_with(generic)),
                "{generic} is accepted: {:?}",
                elaborated.accepted
            );
        }
    }
}

/// A fixture's `comptime if`s are decided, none refused as such: what
/// keeps its `main` from elaborating, a `comptime for`'s header among it
/// (R3321), is owned by later slices.
#[test]
fn elaborating_takes_a_comptime_ifs_arm() {
    for path in [
        "assets/ok/comptime_if.mojo",
        "assets/ok/comptime_if_case_chains.mojo",
        "assets/ok/comptime_if_else_assumes_failed_conditions.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let refusals = elaborate_refusals(&compiled);
        let comptime: Vec<_> = refusals
            .iter()
            .filter(|(_, detail)| detail.contains("hlcf.comptime_if"))
            .collect();
        assert_eq!(comptime, Vec::<&(&str, String)>::new(), "{path}");
    }
}

/// Each refusal the elaborator makes of `compiled`, by its construct's
/// name, with its detail.
fn elaborate_refusals(compiled: &mojito::compiler::CompiledProgram) -> Vec<(&'static str, String)> {
    let (_, elaborated) = elaborate(compiled).expect("the elaborator elaborates");
    elaborated
        .refusals
        .into_iter()
        .map(|refusal| (refusal.construct.name(), refusal.detail))
        .collect()
}

/// The constructs W1.19 closed, none of which the elaborator refuses any
/// longer. `drop-by-parts` now names only a `mojito.drop_reg` no corpus
/// program reaches; a destroy of `Variant` storage is destroyed by its
/// parts ([`elaborates_a_variant_destroy_by_parts`]).
const STRUCT_INSTANCE_CONSTRUCTS: [&str; 4] = [
    "variant-copy",
    "value-parameter-read",
    "parameter-attribute",
    "verifier",
];

fn assert_no_struct_instance_refusal(path: &str, elaborated: &ElaboratedInstances) {
    let refused: Vec<_> = elaborated
        .refused
        .iter()
        .filter(|(construct, _)| STRUCT_INSTANCE_CONSTRUCTS.contains(construct))
        .collect();
    assert_eq!(refused, Vec::<&(&str, String)>::new(), "{path}");
}

/// Struct instances declare, and a body's copies, moves, and drops of them
/// call their lifecycle members, each call's result slot passed as the
/// member's declaration asks: no instance is refused for a construct W1.19
/// closed, and some parametric instance is accepted.
#[test]
fn elaborates_struct_instances_and_their_lifecycle() {
    for path in [
        "assets/ok/comptime_template_body_bindings.mojo",
        "assets/ok/comptime_specialization_call.mojo",
        "assets/ok/mlir_op_pointer_ops_register_passable.mojo",
        "assets/ok/mlir_pop_array_operand_bits.mojo",
    ] {
        let elaborated = elaborate_path_instances(path);
        assert_no_struct_instance_refusal(path, &elaborated);
        assert!(
            elaborated
                .accepted
                .iter()
                .any(|name| name.contains("$mono$")),
            "{path}: {:?}",
            elaborated.accepted
        );
    }
}

/// An array index, a variant index, and a source location's inline count
/// that a parameter names close at the instance, none refused for a
/// construct W1.19 closed.
#[test]
fn elaborates_the_missed_parameter_sites() {
    for path in [
        "assets/ok/reflection_source_location.mojo",
        "assets/ok/mlir_pop_array_ops.mojo",
        "assets/ok/variant_owning_api.mojo",
        "assets/ok/static_tuple.mojo",
    ] {
        let elaborated = elaborate_path_instances(path);
        assert_no_struct_instance_refusal(path, &elaborated);
    }
}

/// The compile benchmark's collections elaborate with no refusal W1.19
/// closed.
#[test]
fn elaborates_collections_many_without_w1_19_refusals() {
    let path = "benchmarks/compile/collections_many.mojo";
    assert_no_struct_instance_refusal(path, &elaborate_path_instances(path));
}

/// A reflected field-name list read whole at an `Array` is built by the
/// list-literal initializer over its names: the instances the construction
/// calls are demanded and accepted, and the program elaborates whole.
#[test]
fn elaborates_a_reflected_name_list_read_whole() {
    let elaborated = elaborate_source_instances(
        "@fieldwise_init\nstruct Point:\n    var x: Int\n    var y: Int\n\n\n\
         def count[T: AnyType]() -> Int:\n    comptime names = reflect[T].field_names()\n\
         \x20   var all = materialize[names]()\n    return len(all)\n\n\n\
         def main():\n    _ = count[Point]()\n",
    );
    for instance in [
        "VariadicList.__init__$mono$Vtrue$TString$V2",
        "NoneType.__init__$ov$None",
        "count$mono$TPoint",
    ] {
        assert!(
            elaborated.accepted.iter().any(|name| name == instance),
            "{instance} is accepted: {:?}",
            elaborated.accepted
        );
    }
    assert_eq!(elaborated.refused, Vec::new());
}

/// A reflected name list read whole in a lifted body with no slot, which
/// is both forms, is built by lowered ops, so the program elaborates whole.
#[test]
fn elaborates_a_name_list_construction_in_a_body_of_both_forms() {
    let path = "assets/ok/list_reflected_fields.mojo";
    let compiled = Compiler::default()
        .compile_path(Path::new(path))
        .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
    assert_eq!(elaborate_refusals(&compiled), Vec::new());
}

/// A generic instance calling through a trait bound binds its witness
/// call to the member the receiver's conformance records, as upstream's
/// `processCallOp` concretizes a `kgen.call_param`, and elaborates whole
/// with its caller.
#[test]
fn elaborates_witness_calls() {
    let elaborated = elaborate_source_instances(
        "trait Shifted:\n    def shift(self, x: Int) -> Int:\n        ...\n\n\n\
         struct S(Shifted):\n    var n: Int\n\n    def __init__(out self, n: Int):\n        self.n = n\n\n\
         \x20   def shift(self, by: Int) -> Int:\n        return self.n + by\n\n\n\
         def through[U: Shifted](u: U) -> Int:\n    return u.shift(4)\n\n\n\
         def main():\n    _ = through(S(3))\n",
    );
    assert_eq!(elaborated.refused, Vec::new());
    for instance in ["through$mono", "main"] {
        assert!(
            elaborated
                .accepted
                .iter()
                .any(|name| name.starts_with(instance)),
            "{instance} is accepted: {:?}",
            elaborated.accepted
        );
    }
}

/// Each construction through an initializer's witness (`T()`, `Ts[i]()`,
/// `T(copy=x)`) folds: at template time a scalar's zero,
/// a member's call, or a value copy reading an addressed source first, and
/// per `comptime for` clone a pack element's zero. Each instance holding
/// one is accepted.
#[test]
fn elaborates_initializer_witnesses() {
    let elaborated = elaborate_source_instances(
        "def build[*Ts: Movable & Defaultable & Deinitable]() -> Int:\n    \
         var n = 0\n    comptime for i in range(len(Ts)):\n        \
         var value = Ts[i]()\n        _ = value^\n        n += i\n    \
         return n\n\n\n\
         def make[T: Defaultable]() -> T:\n    return T()\n\n\n\
         def main():\n    var n = build[Int, Bool, Float64]()\n    \
         var m = make[Int]()\n    _ = n\n    _ = m\n",
    );
    assert_eq!(elaborated.refused, Vec::new());
    for instance in ["build$mono", "make$mono", "main"] {
        assert!(
            elaborated
                .accepted
                .iter()
                .any(|name| name.starts_with(instance)),
            "`{instance}` among {:?}",
            elaborated.accepted
        );
    }
    // Reads of addressed sources (plain, inlined, in a loop body) and
    // copy initializers' calls.
    let elaborated =
        elaborate_path_instances("assets/ok/type_param_copy_construction_addressed_source.mojo");
    for instance in [
        "make$mono$TBox",
        "make$mono$TCounted",
        "make$mono$TPlain",
        "twice$mono$TCounted",
        "builtin$mono$TString",
        "unrolled$mono$TInt",
    ] {
        assert!(
            elaborated.accepted.iter().any(|name| name == instance),
            "`{instance}` among {:?}",
            elaborated.accepted
        );
    }
}

/// Method calls through a bound, a `def(...)` bound's `__call__` through
/// its struct's callable witness, a raising call keeping its flag and
/// error slot, and operators on structs, a comparison's `pop.cmp` and a
/// resolved operator's `mojito.operator_call`, each bind the member the
/// receiver's type records, none refused as a method call's shape, and
/// some parametric instance is accepted.
#[test]
fn elaborates_method_and_operator_calls() {
    for path in [
        "assets/ok/bool_declared_operators.mojo",
        "assets/ok/bound_operator_requirement_call.mojo",
        "assets/ok/auto_parameterized_arguments.mojo",
        "assets/ok/sized_library_traits.mojo",
        "assets/ok/traits.mojo",
    ] {
        let elaborated = elaborate_path_instances(path);
        let shapes: Vec<_> = elaborated
            .refused
            .iter()
            .filter(|(construct, _)| *construct == "method-call-shape")
            .collect();
        assert_eq!(shapes, Vec::<&(&str, String)>::new(), "{path}");
        assert!(
            elaborated
                .accepted
                .iter()
                .any(|name| name.contains("$mono$")),
            "{path}: {:?}",
            elaborated.accepted
        );
    }
}

/// A result adapter whose member returns a reference is the call of that
/// reference, then its read and copy after the call, minted past the
/// instance's registers, none refused as a method call's shape.
#[test]
fn elaborates_a_result_adapter() {
    let elaborated =
        elaborate_path_instances("assets/ok/copyable_iterator_reference_aggregate.mojo");
    let shapes: Vec<_> = elaborated
        .refused
        .iter()
        .filter(|(construct, _)| *construct == "method-call-shape")
        .collect();
    assert_eq!(shapes, Vec::<&(&str, String)>::new());
}

/// A call of a nested `def` calls its environment's storage method, an
/// instance of a struct's method, which elaborates with its caller.
#[test]
fn elaborates_a_nested_call() {
    let elaborated = elaborate_source_instances(
        "def counter() -> Int:\n    var total: Int = 0\n    def add(x: Int) {mut total}:\n        total = total + x\n    add(5)\n    return total\n\n\n\
         def main():\n    _ = counter()\n",
    );
    assert_eq!(elaborated.refused, Vec::new());
    for instance in ["counter$add$__storage.add$mono", "counter"] {
        assert!(
            elaborated.accepted.iter().any(|name| name == instance),
            "{instance} is accepted: {:?}",
            elaborated.accepted
        );
    }
}

/// Generic functions over scalars elaborate whole, each parametric
/// instance closed and accepted: a dtype binding a `Scalar`, a value
/// binding an `Int`, and both binding a `SIMD`.
#[test]
fn elaborates_generic_functions_over_scalars() {
    for (source, generic) in [
        (
            "def add[dt: DType](a: Scalar[dt], b: Scalar[dt]) -> Scalar[dt]:\n    return a + b\n\n\n\
             def main():\n    var x = add[DType.int32](Int32(1), Int32(2))\n    _ = x\n",
            "add$mono",
        ),
        (
            "def twice[n: Int](x: Int) -> Int:\n    return x * n\n\n\n\
             def main():\n    _ = twice[3](4)\n",
            "twice$mono",
        ),
        (
            "def mul[dt: DType, w: Int](a: SIMD[dt, w], b: SIMD[dt, w]) -> SIMD[dt, w]:\n    return a * b\n\n\n\
             def main():\n    _ = mul[DType.float32, 4](SIMD[DType.float32, 4](1.0), SIMD[DType.float32, 4](2.0))\n",
            "mul$mono",
        ),
    ] {
        let elaborated = elaborate_source_instances(source);
        assert_eq!(elaborated.refused, Vec::new(), "{source}");
        assert!(
            elaborated
                .accepted
                .iter()
                .any(|name| name.starts_with(generic)),
            "{generic} is accepted: {:?}",
            elaborated.accepted
        );
    }
}

/// The parametric instances of programs generic over scalars elaborate, a
/// value bound by a constructor's call run at compile time among them:
/// none of the program's own is refused save for calling a refused
/// instance.
#[test]
fn elaborates_scalar_generic_fixtures() {
    for path in [
        "assets/ok/scalar_parameter_dependent_dtype.mojo",
        "assets/ok/int_literal_parameter_value.mojo",
    ] {
        let elaborated = elaborate_path_instances(path);
        let refused: Vec<_> = elaborated
            .refused
            .iter()
            .filter(|(construct, instance)| {
                instance.contains("$mono$")
                    && !instance.contains("__module$std")
                    && !["callee-refused", "application-refused"].contains(construct)
            })
            .collect();
        assert_eq!(refused, Vec::<&(&str, String)>::new(), "{path}");
        assert!(
            elaborated
                .accepted
                .iter()
                .any(|name| name.contains("$mono$")),
            "{path}: {:?}",
            elaborated.accepted
        );
    }
}

/// A type whose substitution applies a function only running answers
/// (`SIMD[DType.int32, h(n)]`) runs it, over the instance of `h` the
/// elaborator built and exported for the VM, and the instances holding
/// the type are accepted.
#[test]
fn elaborates_an_application_in_a_type() {
    let path = "assets/ok/comptime_call_signature.mojo";
    let source = std::fs::read_to_string(path).expect("the fixture reads");
    let elaborated = elaborate_path_instances(path);
    // An instance of a function the fixture defines, not a library one.
    let defined = |instance: &str| {
        let base = instance.split('$').next().unwrap_or(instance);
        let base = base.rsplit('.').next().unwrap_or(base);
        source.contains(&format!("def {base}"))
    };
    let refused: Vec<_> = elaborated
        .refused
        .iter()
        .filter(|(construct, instance)| *construct == "application-refused" && defined(instance))
        .collect();
    assert_eq!(refused, Vec::<&(&str, String)>::new());
    for instance in ["h", "make$mono$V2", "closed"] {
        assert!(
            elaborated.accepted.iter().any(|name| name == instance),
            "{instance} is accepted: {:?}",
            elaborated.accepted
        );
    }
}

/// The fixtures whose instances only running compile-time applications
/// kept from elaborating elaborate: the instance each
/// application runs is built and accepted, and what still refuses an
/// instance is owned by a later slice.
#[test]
fn elaborates_compile_time_applications() {
    use mojito::native::elaborate::Construct;

    for (path, run) in [
        (
            "assets/ok/builtin_init_auto_parameterized_argument.mojo",
            "Field.__init__$mono$V5",
        ),
        (
            "assets/ok/codepoint_from_string.mojo",
            "$comptime$__module$std$string$Codepoint.__init__$ov$StringLiteral$V$value$lit$c0$mono$V$22A$22",
        ),
        ("assets/ok/comptime_int_simd_length.mojo", "lanes$mono$V4"),
        (
            "assets/ok/int_literal_index_constructor.mojo",
            "Len.__init__$ov$IntLiteral$mono$V3",
        ),
        ("assets/ok/comptime_if_struct_equality.mojo", "R.__eq__"),
    ] {
        let elaborated = elaborate_path_instances(path);
        assert!(
            elaborated.accepted.iter().any(|name| name == run),
            "{path}: {run} is accepted: {:?}",
            elaborated.accepted
        );
        let unowned: Vec<_> = elaborated
            .refused
            .iter()
            .filter(|(refused, _)| {
                Construct::ALL
                    .iter()
                    .find(|construct| construct.name() == *refused)
                    .is_none_or(|construct| construct.owner() == "none")
            })
            .collect();
        assert_eq!(unowned, Vec::<&(&str, String)>::new(), "{path}");
    }
}

/// A compile-time application whose own body reads a local's reflected
/// field names elaborates: `main`'s `comptime for` over them runs it, so no
/// use is refused for an instance its fragment reaches.
#[test]
fn elaborates_an_application_over_a_reflected_name_list() {
    let compiled = Compiler::default()
        .compile_path(Path::new(
            "assets/ok/comptime_local_display_applications.mojo",
        ))
        .expect("the fixture compiles");
    assert_eq!(elaborate_refusals(&compiled), Vec::new());
}

/// A call of a generator without its unused arguments, upstream's
/// `_REMOVED_ARG` clone, drops the operands its callee removed, whether a
/// direct, method, witness, or indirect call, and an instance of such a
/// generator is built from it; each program elaborates whole.
#[test]
fn elaborates_removed_arguments() {
    for path in [
        "assets/ok/zero_sized_register_passable_argument.mojo",
        "assets/ok/dict_keep_if_get_or_insert.mojo",
        "assets/ok/variant_hash_dict_key.mojo",
    ] {
        let elaborated = elaborate_path_instances(path);
        assert_eq!(elaborated.refused, Vec::new(), "{path}");
    }
}

/// An instance the elaborator cannot close fails it with the message its
/// fixture pins: a reached atomic ordering its op refuses, a laneless SIMD
/// lane, a constraint or a field its bindings disprove, and a vector length
/// the `kgen-verifier` pass refuses.
#[test]
fn elaborating_fails_an_instance_as_its_fixture_expects() {
    for path in [
        "assets/type_error/atomic_fence_relaxed_ordering.mojo",
        "assets/type_error/atomic_store_acquire_ordering.mojo",
        "assets/type_error/reflection_template_unknown_field.mojo",
        "assets/type_error/simd_generic_width_rejected.mojo",
        "assets/type_error/simd_lane_dtype_unsupported.mojo",
        "assets/type_error/variant_init_with_no_match.mojo",
    ] {
        assert_elaboration_fails_as_pinned(path);
    }
}

/// A struct instance records only members the elaborated module defines. A
/// module cut down to one function still records those of the structs it
/// kept, which only this check of the elaborator's own output refuses.
#[test]
fn a_recorded_member_the_module_does_not_define_is_refused() {
    use mojito::dialect::kgen::call::verify_recorded_members;
    use mojito::dialect::pliron::printable::Printable;
    use mojito::dialect::print::parse_module;

    let mut ctx = mojito::dialect::pliron::context::Context::new();
    mojito::dialect::register(&mut ctx).unwrap();
    let text = include_str!("dialect_passes/automatic-inline/lowered_erased_instance.mlir");
    let module = parse_module(&mut ctx, text)
        .unwrap_or_else(|error| panic!("the case parses: {}", error.disp(&ctx)));
    symbol_uses(&ctx, module, None).unwrap();
    let refusal = verify_recorded_members(&ctx, module)
        .expect_err("a member was cut")
        .disp(&ctx)
        .to_string();
    assert!(
        refusal.contains("which the module does not define"),
        "{refusal}"
    );
}

/// A generator module linking `std` reads the package's struct
/// declarations through the context that loaded it, as upstream's passes
/// resolve an imported symbol: a module declares none of its package's
/// structs, and `sroa` and `canonicalize` shape a package value by them.
#[test]
fn a_generator_module_reads_its_linked_packages_structs() {
    use mojito::dialect::pliron::op::Op;
    use mojito::dialect::pliron::pass::{Analysis, AnalysisManager};
    use mojito::dialect::transforms::trivial_types::TrivialTypes;

    let compiled = Compiler::default()
        .compile_path(Path::new("assets/ok/hello_world.mojo"))
        .expect("hello_world compiles");
    let (ctx, module) = compiled.module_at(ModuleStage::Elaborable).unwrap();
    assert!(
        !compiled
            .declarations()
            .structs
            .iter()
            .any(|s| s.name == "__module$std$string$String")
    );
    let types = TrivialTypes::compute(
        module.get_operation(),
        &ctx,
        &mut AnalysisManager::default(),
    )
    .unwrap();
    assert!(
        types
            .declarations()
            .structure("__module$std$string$String")
            .is_some()
    );
    let structure = types
        .module()
        .lookup_struct("__module$std$string$String")
        .expect("the context holds the package's structs as ops");
    assert_eq!(
        structure.symbol(&ctx).as_deref(),
        Some("__module$std$string$String")
    );
}

/// A module linking no package reads only its own structs, though the
/// context has loaded one.
#[test]
fn a_module_linking_no_package_reads_none_of_a_loaded_one() {
    use mojito::dialect::pliron::builtin::ops::ModuleOp;
    use mojito::dialect::pliron::op::Op;
    use mojito::dialect::pliron::pass::{Analysis, AnalysisManager};
    use mojito::dialect::transforms::trivial_types::TrivialTypes;

    let compiled = Compiler::default()
        .compile_path(Path::new("assets/ok/hello_world.mojo"))
        .expect("hello_world compiles");
    let imported = compiled
        .declarations()
        .imported
        .clone()
        .expect("hello_world links std");
    let mut ctx = mojito::dialect::pliron::context::Context::new();
    mojito::dialect::register(&mut ctx).unwrap();
    mojito::dialect::kgen::module::load_package(&mut ctx, STD_PACKAGE, imported).unwrap();
    let module = ModuleOp::new(&mut ctx, "main".try_into().unwrap());
    let types = TrivialTypes::compute(
        module.get_operation(),
        &ctx,
        &mut AnalysisManager::default(),
    )
    .unwrap();
    assert!(
        types
            .declarations()
            .structure("__module$std$string$String")
            .is_none()
    );
    assert!(
        types
            .module()
            .lookup_struct("__module$std$string$String")
            .is_none()
    );
}

/// A context imports a package's structs once: loading it again, through
/// another view, keeps the ops. A module's own struct hides the package's of
/// the same name.
#[test]
fn a_package_loaded_twice_keeps_its_struct_ops() {
    use mojito::dialect::kgen::module::{KgenModule, load_package};
    use mojito::dialect::lit::structs::import_struct;
    use mojito::dialect::pliron::builtin::op_interfaces::SingleBlockRegionInterface;
    use mojito::dialect::pliron::identifier::Legaliser;
    use mojito::dialect::pliron::op::Op;

    const STRING: &str = "__module$std$string$String";
    let compiled = Compiler::default()
        .compile_path(Path::new("assets/ok/hello_world.mojo"))
        .expect("hello_world compiles");
    let (mut ctx, module) = compiled.module_at(ModuleStage::Elaborable).unwrap();
    let lookup = |ctx: &_| KgenModule::of(ctx, module).unwrap().lookup_struct(STRING);
    let first = lookup(&ctx).expect("the package declares `String`");
    let imported = compiled.declarations().imported.clone().unwrap();
    let again = mojito::declarations::Declarations::of_package(imported.package().clone());
    load_package(&mut ctx, STD_PACKAGE, again.imported.unwrap()).unwrap();
    let second = lookup(&ctx).unwrap();
    assert_eq!(first.get_operation(), second.get_operation());

    let declaration = imported.structure(STRING).unwrap();
    let own = import_struct(&mut ctx, &mut Legaliser::default(), declaration).unwrap();
    own.get_operation()
        .insert_at_back(module.get_body(&ctx, 0), &ctx);
    assert_eq!(lookup(&ctx).unwrap().get_operation(), own.get_operation());
}

/// A linked function and trait are found as ops: a module's own hides the
/// package's of the same name, and loading the package again keeps the ops.
#[test]
fn a_linked_function_and_trait_are_found_as_ops() {
    use mojito::dialect::kgen::decl::import_declaration;
    use mojito::dialect::kgen::module::{KgenModule, load_package};
    use mojito::dialect::kgen::ops::{ExternGeneratorOp, GeneratorOp};
    use mojito::dialect::lit::traits::import_trait;
    use mojito::dialect::pliron::builtin::op_interfaces::SingleBlockRegionInterface;
    use mojito::dialect::pliron::identifier::Legaliser;
    use mojito::dialect::pliron::op::Op;
    use mojito::dialect::pliron::operation::Operation;

    let compiled = Compiler::default()
        .compile_path(Path::new("assets/ok/hello_world.mojo"))
        .expect("hello_world compiles");
    let (mut ctx, module) = compiled.module_at(ModuleStage::Elaborable).unwrap();
    let symbols = |ctx: &_| KgenModule::of(ctx, module).unwrap();
    let main = symbols(&ctx).lookup_function("main").unwrap().unwrap();
    assert!(Operation::is_op::<GeneratorOp>(main, &ctx));

    let imported = compiled.declarations().imported.clone().unwrap();
    let package = imported.package();
    let function = package.function_at(0).unwrap();
    let declaration = package
        .trait_declaration(package.traits().next().unwrap())
        .unwrap();
    let found = |ctx: &_| {
        let symbols = symbols(ctx);
        let function = symbols.lookup_function(&function.lowered_name).unwrap();
        let declared = symbols.lookup_trait(&declaration.name).unwrap();
        (function.unwrap(), declared.unwrap().get_operation())
    };
    let first = found(&ctx);
    assert!(Operation::is_op::<ExternGeneratorOp>(first.0, &ctx));
    assert_eq!(
        symbols(&ctx)
            .declaration(&ctx, &function.lowered_name)
            .unwrap()
            .unwrap()
            .param_names,
        function.param_names
    );
    let again = mojito::declarations::Declarations::of_package(package.clone());
    load_package(&mut ctx, STD_PACKAGE, again.imported.unwrap()).unwrap();
    assert_eq!(found(&ctx), first);
    assert_eq!(symbols(&ctx).lookup_function("no_such").unwrap(), None);
    assert!(symbols(&ctx).lookup_trait("NoSuch").unwrap().is_none());

    let legalizer = &mut Legaliser::default();
    let own = import_trait(&mut ctx, legalizer, declaration).unwrap();
    let (signature, _) = import_declaration(&mut ctx, function).unwrap();
    let symbol = legalizer.legalise(&function.lowered_name);
    let hiding = ExternGeneratorOp::new(&mut ctx, symbol, &signature).unwrap();
    let own = (hiding.get_operation(), own.get_operation());
    for op in [own.0, own.1] {
        op.insert_at_back(module.get_body(&ctx, 0), &ctx);
    }
    assert_eq!(found(&ctx), own);
}

/// A clone a body's finish registers with its package is found once the
/// context declares it, by a table built before too; until then a lookup is
/// an error naming it, not a miss.
#[test]
fn a_package_clone_is_found_once_it_is_declared() {
    use mojito::dialect::kgen::module::{KgenModule, declare_package_function};
    use mojito::dialect::pliron::printable::Printable;

    const CLONE: &str = "registered_by_a_test_REMOVED_ARG";
    let compiled = Compiler::default()
        .compile_path(Path::new("assets/ok/hello_world.mojo"))
        .expect("hello_world compiles");
    let (mut ctx, module) = compiled.module_at(ModuleStage::Elaborable).unwrap();
    let symbols = KgenModule::of(&ctx, module).unwrap();
    assert_eq!(symbols.lookup_function(CLONE).unwrap(), None);

    let imported = compiled.declarations().imported.clone().unwrap();
    let mut clone = imported.package().function_at(0).unwrap().clone();
    clone.lowered_name = CLONE.to_string();
    imported.package().register_clone(clone.clone());
    let message = symbols
        .lookup_function(CLONE)
        .expect_err("no op stands for the clone")
        .disp(&ctx)
        .to_string();
    assert!(message.contains(CLONE), "{message}");

    declare_package_function(&mut ctx, STD_PACKAGE, &clone).unwrap();
    let found = symbols.lookup_function(CLONE).unwrap();
    assert!(found.is_some());
    declare_package_function(&mut ctx, STD_PACKAGE, &clone).unwrap();
    let again = KgenModule::of(&ctx, module).unwrap();
    assert_eq!(again.lookup_function(CLONE).unwrap(), found);
}
