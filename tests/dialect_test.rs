//! The dialect round trip (`docs/notes/hlcf-dialect.md`, decision 6) on
//! whole programs compiled through `Compiler`: each program's
//! `elaborated_mir` imports into the dialects, verifies, exports, and
//! disassembles to the same text, its hash kept across a clone. The
//! lowered concrete program crosses the same way, each body a `kgen.func`.

use std::path::Path;

use mojito::Compiler;
use mojito::dialect::import::{STD_PACKAGE, import_concrete_program};
use mojito::dialect::pliron::context::Context;
use mojito::dialect::pliron::printable::Printable;
use mojito::dialect::round_trip::{RoundTrip, RoundTripError, round_trip, round_trip_concrete};
use mojito::vm_dialect::{LoadComparison, compare_loads};

fn round_trip_path(path: &str) -> Result<RoundTrip, RoundTripError> {
    let compiled = Compiler::default()
        .compile_path(Path::new(path))
        .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
    let program = compiled.elaborated_mir();
    let imported = program.declarations.imported.clone();
    round_trip(program, &|span| compiled.source_point(span), &|name| {
        imported.clone().filter(|_| name == STD_PACKAGE)
    })
}

/// The program the lowering through the dialects imports: the concrete
/// program before its final passes, after `lower_memory`.
fn concrete_round_trip_path(path: &str) -> Result<RoundTrip, RoundTripError> {
    let compiled = Compiler::default()
        .compile_path(Path::new(path))
        .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
    let concrete = compiled
        .concrete_before_final_passes()
        .unwrap_or_else(|error| panic!("{path} elaborates: {error}"));
    let lowered = mojito::mir::lower_memory(concrete.program.clone())
        .unwrap_or_else(|findings| panic!("{path} lowers: {findings:?}"));
    round_trip_concrete(&lowered, &|span| compiled.source_point(span))
}

/// The two loadings of the program the VM runs, `lower_memory` over the
/// concrete program: MIR's, and the dialects' of its import, each body a
/// `kgen.func`.
fn compare_loads_path(path: &str) -> LoadComparison {
    compare_loads_at(path, false)
}

/// [`compare_loads_path`] over the concrete program, or over it before its
/// final passes (`lower-arg-conventions` among them) when
/// `before_final_passes`.
fn compare_loads_at(path: &str, before_final_passes: bool) -> LoadComparison {
    let compiled = Compiler::default()
        .compile_path(Path::new(path))
        .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
    let concrete = if before_final_passes {
        compiled.concrete_before_final_passes()
    } else {
        compiled.concrete_mir()
    }
    .unwrap_or_else(|error| panic!("{path} elaborates: {error}"));
    let lowered = mojito::mir::lower_memory(concrete.program.clone())
        .unwrap_or_else(|findings| panic!("{path} lowers: {findings:?}"));
    let mut ctx = Context::new();
    mojito::dialect::register(&mut ctx).expect("the dialects register");
    let module = import_concrete_program(&mut ctx, &lowered, &|span| compiled.source_point(span))
        .unwrap_or_else(|error| panic!("{path} imports: {}", error.disp(&ctx)));
    compare_loads(&ctx, module, &lowered, None)
        .unwrap_or_else(|error| panic!("{path} loads: {error}"))
}

/// The VM loads each `kgen.func` to the ops MIR's loader gives, as
/// upstream's interpreter compiles a concrete function's region: calls,
/// constants, memory, atomics, aggregates, variants, closures, global
/// constants, scalars, raising calls, SIMD ops, LLVM intrinsics, and the
/// regions of `if`s with elifs, loops, matches, and `try`s, each block
/// starting where MIR's does.
#[test]
fn functions_load_from_the_dialects_as_from_mir() {
    for path in [
        "assets/ok/hello_world.mojo",
        "assets/ok/atomic_scalar_ops.mojo",
        "assets/ok/error_library_struct.mojo",
        "assets/ok/closure_storage_call_method.mojo",
        "assets/ok/variant_owning_api.mojo",
        "assets/ok/global_constant_variadic_to_array.mojo",
        "assets/ok/llvm_intrinsic.mojo",
        "assets/ok/if_case_elif_chains_and_while_case.mojo",
        "assets/ok/match_raises_and_finally.mojo",
        "assets/ok/loop_result_two_breaks.mojo",
    ] {
        let comparison = compare_loads_path(path);
        assert_eq!(comparison.differing, Vec::new(), "{path}");
        assert!(!comparison.alike.is_empty(), "{path}: {comparison:?}");
    }
}

/// Both loaders bind a call as its callee's entry block takes each
/// parameter, so they load alike an instance before `lower-arg-conventions`
/// rebinds its entry: an owned, `deinit`, or unspelled `read` parameter the
/// generator takes by address, and a `Pointer` value or reference operand.
#[test]
fn functions_load_alike_before_lower_arg_conventions() {
    for path in [
        "assets/ok/span_iteration.mojo",
        "assets/ok/variant_owning_api.mojo",
        "assets/ok/assert_statement.mojo",
        "assets/ok/template_served_def_loan_carrying_argument.mojo",
        "assets/ok/pointer_address_decodes_inside_storage.mojo",
        "assets/ok/comptime_for_nested_sibling_call_instances.mojo",
    ] {
        let comparison = compare_loads_at(path, true);
        assert_eq!(comparison.differing, Vec::new(), "{path}");
        assert!(!comparison.alike.is_empty(), "{path}: {comparison:?}");
    }
}

/// What a run prints, writes to standard error, and binds, or the error it
/// stops with, under `input`.
fn run_on(
    input: mojito::VmInput,
    compiler: &Compiler,
    compiled: &mojito::CompiledProgram,
) -> String {
    match compiler
        .clone()
        .with_vm_input(input)
        .execute_keeping_output(compiled)
    {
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

/// A program runs through the elaborator's finished `kgen.func` ops
/// (`VmInput::Dialects`) as through concrete MIR: the same output, compile-
/// time output, standard error, trap, and top-level bindings, across
/// regions, raises, compile-time applications, source locations, and SIMD.
#[test]
fn programs_run_through_the_dialects_as_through_mir() {
    use mojito::VmInput;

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
        assert_eq!(
            run_on(VmInput::Dialects, &compiler, &compiled),
            run_on(VmInput::Mir, &compiler, &compiled),
            "{path}"
        );
    }
    let snippet = Compiler::default().with_snippet_module_scope();
    let compiled = snippet
        .compile_source(
            "var x = 1\nx += 2\nvar name = String(\"mojito\")\n",
            Path::new("bindings.mojo"),
        )
        .expect("the snippet compiles");
    let through_mir = run_on(VmInput::Mir, &snippet, &compiled);
    assert!(through_mir.contains("\"x\""), "{through_mir}");
    assert_eq!(run_on(VmInput::Dialects, &snippet, &compiled), through_mir);
}

/// A raise the dialects' splice placed inside an inlined scope leaves that
/// scope by a flag when a splice that breaks its own scope with one
/// inlines the body around it, as MIR's does: at `-O0` the raising paths
/// print what `--vm-input mir` prints instead of reading the uninitialized
/// value a break of the nearer scope carried.
#[test]
fn a_placed_raise_leaves_nested_inlined_scopes_through_the_dialects() {
    use mojito::VmInput;

    let source = "@inline(.always)\ndef find(s: StringSpan, k: Int) raises -> String:\n    if k < 0:\n        raise Error(\"neg\")\n    var index = 0\n    var seen = 0\n    while index < 10:\n        var end = index + 2\n        if seen == k:\n            return String(s)\n        seen += 1\n        index = end\n    raise Error(\"out of range\")\n\n@inline(.always)\ndef outer(s: String, k: Int) raises -> String:\n    return find(StringSpan(s), k)\n\ndef run(k: Int) raises:\n    print(outer(\"ab\", k))\n\ndef main():\n    try:\n        run(1)\n        run(7)\n    except e:\n        print(\"caught\", e)\n    try:\n        run(-1)\n    except e:\n        print(\"caught\", e)\n";
    let compiler = Compiler::default().with_pre_elaboration(false);
    let compiled = compiler
        .compile_source(source, Path::new("dialect_test.mojo"))
        .expect("compile");
    let mir = run_on(VmInput::Mir, &compiler, &compiled);
    assert!(
        mir.starts_with("ok\nab\ncaught out of range\ncaught neg\n"),
        "{mir}"
    );
    assert_eq!(run_on(VmInput::Dialects, &compiler, &compiled), mir);
}

/// A compile-time application runs the elaborator's own instances, cloned
/// and loaded by the VM, as MIR's run runs `mono`'s fragment: the same
/// output at the default level and at `-O0`, where the clones run the
/// interpreter's passes first. A fragment reaching `input` is refused, and
/// one that never returns runs out of fuel, through the dialects too.
#[test]
fn compile_time_fragments_run_through_the_dialects_as_through_mir() {
    use mojito::VmInput;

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
            assert_eq!(
                run_on(VmInput::Dialects, &compiler, &compiled),
                run_on(VmInput::Mir, &compiler, &compiled),
                "{path}"
            );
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
            let ran = run_on(VmInput::Dialects, &snippet, &compiled);
            assert!(ran.starts_with("error") && ran.contains(expected), "{ran}");
        }
    }
}

/// At `-O0` a bracketed generic `lambda`'s callee is stored in a stack
/// allocation and loaded back before its call; the elaborator over the
/// dialects calls the body every store names, as `mono` does, and erases
/// the allocation with the value.
#[test]
fn a_call_through_a_generic_allocation_runs_through_the_dialects() {
    use mojito::VmInput;

    let path = "assets/ok/lambda_generic_comptime.mojo";
    for compiler in [
        Compiler::default(),
        Compiler::default().with_pre_elaboration(false),
    ] {
        let compiled = compiler
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let ran = run_on(VmInput::Dialects, &compiler, &compiled);
        assert_eq!(ran, run_on(VmInput::Mir, &compiler, &compiled));
        assert!(ran.starts_with("ok\n8\n15\n33\n"), "{ran}");
    }
}

#[test]
fn the_empty_program_round_trips_concrete() {
    let trip = concrete_round_trip_path("benchmarks/compile/empty.mojo").unwrap();
    assert_eq!(trip.ops, 5, "the module, two `kgen.func`s, and two returns");
}

#[test]
fn a_program_that_prints_round_trips_concrete() {
    concrete_round_trip_path("assets/ok/hello_world.mojo").unwrap();
}

/// The program the import reads still holds its `kgen.source_loc` ops, their
/// call-site chains built: `debug_assert`'s, and `call_location`'s at
/// several counts.
#[test]
fn a_program_holding_source_locations_round_trips_concrete() {
    for path in [
        "assets/ok/debug_assert_default_mode.mojo",
        "assets/ok/reflection_source_location.mojo",
    ] {
        concrete_round_trip_path(path).unwrap_or_else(|error| panic!("{path}: {error}"));
    }
}

/// Each generator the elaborator places as it imports it
/// (`GeneratorModule::placed`) clones into instances that lower as those
/// placed after elaboration do: the same ops, each at the same one
/// location, with the same call sites and no name but an error slot's,
/// across a compile-time `if`'s splice and a call-site chain.
#[test]
fn generators_placed_at_import_lower_as_placed_after_elaboration() {
    use mojito::dialect::lowering_detail::place_for_lowering;
    use mojito::dialect::pliron::context::Context;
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
            let mut ctx = Context::new();
            mojito::dialect::register(&mut ctx).expect("the dialects register");
            let module = compiled
                .elaborate_generators_placed(&mut ctx, place)
                .unwrap_or_else(|error| panic!("{path} elaborates: {error}"))
                .module;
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

/// A concrete body bitcasts `index` lanes (`SIMD.to_bits` over
/// `DType.int`), which upstream's `pop.bitcast` admits.
#[test]
fn a_concrete_index_bitcast_round_trips() {
    concrete_round_trip_path("assets/ok/comptime_hash.mojo").unwrap();
}

/// A concrete body addresses a `ParameterList`'s elements and a static
/// tuple through upstream's `pop.global_constant`.
#[test]
fn a_concrete_global_constant_round_trips() {
    for path in [
        "assets/ok/static_tuple.mojo",
        "assets/ok/global_constant_variadic_to_array.mojo",
    ] {
        concrete_round_trip_path(path).unwrap_or_else(|error| panic!("{path}: {error}"));
    }
}

#[test]
fn the_empty_program_round_trips() {
    let trip = round_trip_path("benchmarks/compile/empty.mojo").unwrap();
    assert_eq!(trip.ops, 5, "the module, two generators, and two returns");
}

#[test]
fn a_program_whose_own_declarations_are_main_alone_round_trips() {
    round_trip_path("assets/ok/origin_delegated_call_with_arguments.mojo").unwrap();
}

/// With every form `elaborated_mir` holds registered, a program that
/// prints, whose library bodies hold atomics, round-trips whole.
#[test]
fn a_program_that_prints_round_trips_whole() {
    round_trip_path("assets/ok/hello_world.mojo").unwrap();
}

/// A program's own struct declarations cross whole: with its bodies,
/// function declarations, and traits set aside, each fixture
/// round-trips byte-exact, its explicit-destroy obligation, conformances,
/// and witness tables included.
#[test]
fn a_programs_struct_declarations_round_trip() {
    for path in [
        "assets/ok/explicit_destroy_raise_edges.mojo",
        "assets/ok/application_struct_parameter.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let mut program = compiled.elaborated_mir().clone();
        assert!(!program.declarations.structs.is_empty(), "{path}");
        program.functions.clear();
        program.declarations.functions.clear();
        program.declarations.traits.clear();
        let imported = program.declarations.imported.clone();
        round_trip(&program, &|span| compiled.source_point(span), &|name| {
            imported.clone().filter(|_| name == STD_PACKAGE)
        })
        .unwrap_or_else(|error| panic!("{path}: {error}"));
    }
}

/// A program's own trait declarations cross whole: with its bodies,
/// function declarations, and structs set aside, each fixture round-trips
/// byte-exact, its parents, its requirements' defaults, those a defaulted
/// requirement's body declares, and a requirement's own parameters
/// included.
#[test]
fn a_programs_trait_declarations_round_trip() {
    for path in [
        "assets/ok/trait_default_parameter_defaults.mojo",
        "assets/ok/trait_requirement_default_reads_self.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let mut program = compiled.elaborated_mir().clone();
        assert!(!program.declarations.traits.is_empty(), "{path}");
        program.functions.clear();
        program.declarations.functions.clear();
        program.declarations.structs.clear();
        let imported = program.declarations.imported.clone();
        round_trip(&program, &|span| compiled.source_point(span), &|name| {
            imported.clone().filter(|_| name == STD_PACKAGE)
        })
        .unwrap_or_else(|error| panic!("{path}: {error}"));
    }
}

/// A program's calls cross whole: each body cut to its calls and region
/// ops (`registered_part`), beside the program's declarations, round-trips
/// byte-exact, its raising calls' error regions, indirect calls, and
/// method calls included.
#[test]
fn a_programs_calls_round_trip() {
    use mojito::dialect::inventory::registered_part;
    use mojito::mir::MirInstr;

    for path in [
        "assets/ok/explicit_destroy_raise_edges.mojo",
        "assets/ok/callable_error_type_inference.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let mut program = compiled.elaborated_mir().clone();
        for (name, function) in &mut program.functions {
            *function = registered_part(name, function, &mut program.declarations)
                .unwrap_or_else(|| panic!("{path}: `{name}`'s registered part is typed"));
        }
        let calls = program
            .functions
            .iter()
            .flat_map(|(_, function)| mojito::mir::nested_instructions(&function.body))
            .filter(|instruction| {
                matches!(
                    instruction,
                    MirInstr::Call { .. }
                        | MirInstr::CallIndirect { .. }
                        | MirInstr::MethodCall { .. }
                        | MirInstr::CallParam { .. }
                )
            })
            .count();
        assert!(calls > 0, "{path} holds calls");
        let imported = program.declarations.imported.clone();
        round_trip(&program, &|span| compiled.source_point(span), &|name| {
            imported.clone().filter(|_| name == STD_PACKAGE)
        })
        .unwrap_or_else(|error| panic!("{path}: {error}"));
    }
}

/// A call through a trait bound crosses as upstream's `kgen.call_param`
/// of a `#kgen.get_witness`, the witness naming the receiver's type, the
/// trait declaring the requirement, and the requirement, and the program
/// round-trips whole.
#[test]
fn a_programs_witness_calls_round_trip() {
    use mojito::mir::MirInstr;

    let path = "assets/ok/bound_operator_requirement_call.mojo";
    let compiled = Compiler::default()
        .compile_path(Path::new(path))
        .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
    let program = compiled.elaborated_mir();
    let witnesses = program
        .functions
        .iter()
        .flat_map(|(_, function)| mojito::mir::nested_instructions(&function.body))
        .filter(|instruction| matches!(instruction, MirInstr::CallParam { .. }))
        .count();
    assert!(witnesses > 0, "{path} calls through a bound");
    round_trip_path(path).unwrap_or_else(|error| panic!("{path}: {error}"));
}

/// A program's constants cross whole: each body cut to its registered
/// part (its calls, region ops, and constant ops), beside the program's
/// declarations, round-trips byte-exact, its source locations, interpreter
/// tests, literal materializations, and stores to compile-time memory
/// included.
#[test]
fn a_programs_constants_round_trip() {
    use mojito::dialect::inventory::registered_part;
    use mojito::mir::text::instruction_mnemonic;

    let mut mnemonics = std::collections::BTreeSet::new();
    for path in [
        "assets/ok/reflection_source_location.mojo",
        "assets/ok/comptime_application_argument.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let mut program = compiled.elaborated_mir().clone();
        for (name, function) in &mut program.functions {
            *function = registered_part(name, function, &mut program.declarations)
                .unwrap_or_else(|| panic!("{path}: `{name}`'s registered part is typed"));
            mnemonics.extend(
                mojito::mir::nested_instructions(&function.body)
                    .into_iter()
                    .map(instruction_mnemonic),
            );
        }
        let imported = program.declarations.imported.clone();
        round_trip(&program, &|span| compiled.source_point(span), &|name| {
            imported.clone().filter(|_| name == STD_PACKAGE)
        })
        .unwrap_or_else(|error| panic!("{path}: {error}"));
    }
    for mnemonic in [
        "const",
        "literal.materialize",
        "store_to_mem",
        "is_run_in_comptime_interpreter",
        "kgen.source_loc",
    ] {
        assert!(mnemonics.contains(mnemonic), "{mnemonic}");
    }
}

/// A program's memory ops cross whole: each body cut to its registered
/// part (its calls, region ops, constants, and memory ops), beside the
/// program's declarations, round-trips byte-exact, its loads through a
/// reference and a `Pointer`, element addresses, bitcasts, and each kind
/// of pointer conversion included.
#[test]
fn a_programs_memory_ops_round_trip() {
    use mojito::dialect::inventory::registered_part;
    use mojito::mir::text::instruction_mnemonic;

    let mut mnemonics = std::collections::BTreeSet::new();
    for path in [
        "assets/ok/span_pointer_construction.mojo",
        "assets/ok/allocation_tracked_unsafe_ptr.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let mut program = compiled.elaborated_mir().clone();
        for (name, function) in &mut program.functions {
            *function = registered_part(name, function, &mut program.declarations)
                .unwrap_or_else(|| panic!("{path}: `{name}`'s registered part is typed"));
            mnemonics.extend(
                mojito::mir::nested_instructions(&function.body)
                    .into_iter()
                    .map(instruction_mnemonic),
            );
        }
        let imported = program.declarations.imported.clone();
        round_trip(&program, &|span| compiled.source_point(span), &|name| {
            imported.clone().filter(|_| name == STD_PACKAGE)
        })
        .unwrap_or_else(|error| panic!("{path}: {error}"));
    }
    for mnemonic in [
        "pop.stack_allocation",
        "pop.load",
        "pop.store",
        "kgen.struct.gep",
        "array.gep",
        "pointer.bitcast",
        "pointer.convert",
    ] {
        assert!(mnemonics.contains(mnemonic), "{mnemonic}");
    }
}

/// A program's aggregate ops cross whole: each body cut to its registered
/// part (its calls, region ops, constants, memory ops, and aggregate ops),
/// beside the program's declarations, round-trips byte-exact, its
/// reference-pack concatenations, indirect loads, element reads, field
/// reads, and closures included.
#[test]
fn a_programs_aggregate_ops_round_trip() {
    use mojito::dialect::inventory::registered_part;
    use mojito::mir::text::instruction_mnemonic;

    let mut mnemonics = std::collections::BTreeSet::new();
    for path in [
        "assets/ok/pack_concat_call.mojo",
        "assets/ok/bit_count_ops.mojo",
        "assets/ok/generic_def_bracket_function_value.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let mut program = compiled.elaborated_mir().clone();
        for (name, function) in &mut program.functions {
            *function = registered_part(name, function, &mut program.declarations)
                .unwrap_or_else(|| panic!("{path}: `{name}`'s registered part is typed"));
            mnemonics.extend(
                mojito::mir::nested_instructions(&function.body)
                    .into_iter()
                    .map(instruction_mnemonic),
            );
        }
        let imported = program.declarations.imported.clone();
        round_trip(&program, &|span| compiled.source_point(span), &|name| {
            imported.clone().filter(|_| name == STD_PACKAGE)
        })
        .unwrap_or_else(|error| panic!("{path}: {error}"));
    }
    for mnemonic in [
        "struct.create",
        "struct.extract",
        "field.get",
        "kgen.struct.concat",
        "kgen.struct.load_indirect",
        "closure.make",
    ] {
        assert!(mnemonics.contains(mnemonic), "{mnemonic}");
    }
}

/// A program's scalar ops round-trip through `pop`, `index`, and the
/// `mojito` gaps: operators over lanes and over `index`, a resolved
/// operator, `pop` ops, builtin casts, and selects included.
#[test]
fn a_programs_scalar_ops_round_trip() {
    use mojito::dialect::inventory::registered_part;
    use mojito::mir::text::instruction_mnemonic;

    let mut mnemonics = std::collections::BTreeSet::new();
    for path in [
        "assets/ok/reflected_comparisons.mojo",
        "assets/ok/if_to_select.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let mut program = compiled.elaborated_mir().clone();
        for (name, function) in &mut program.functions {
            *function = registered_part(name, function, &mut program.declarations)
                .unwrap_or_else(|| panic!("{path}: `{name}`'s registered part is typed"));
            mnemonics.extend(
                mojito::mir::nested_instructions(&function.body)
                    .into_iter()
                    .map(instruction_mnemonic),
            );
        }
        let imported = program.declarations.imported.clone();
        round_trip(&program, &|span| compiled.source_point(span), &|name| {
            imported.clone().filter(|_| name == STD_PACKAGE)
        })
        .unwrap_or_else(|error| panic!("{path}: {error}"));
    }
    for mnemonic in ["binary", "unary", "pop", "builtin.cast", "select"] {
        assert!(mnemonics.contains(mnemonic), "{mnemonic}");
    }
}

/// A program's copies, moves, and drops round-trip through the `mojito`
/// lifecycle gaps, each a site whose member only an instance decides, as
/// drop elaboration leaves no named one, and the program holds no named
/// one. The unnamed drop is the `T` an array initializer copies into
/// `pop.array.repeat` (`mlir_pop_array_generic_element`).
#[test]
fn a_programs_lifecycle_ops_round_trip() {
    use mojito::dialect::inventory::registered_part;
    use mojito::mir::MirInstr;

    let mut forms = std::collections::BTreeSet::new();
    for path in [
        "assets/ok/explicit_transfer_convention.mojo",
        "assets/ok/mlir_pop_array_generic_element.mojo",
        "assets/ok/pointer_to_tuple_element.mojo",
        "assets/ok/tstring_template_served.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let mut program = compiled.elaborated_mir().clone();
        for (name, function) in &mut program.functions {
            *function = registered_part(name, function, &mut program.declarations)
                .unwrap_or_else(|| panic!("{path}: `{name}`'s registered part is typed"));
            forms.extend(
                mojito::mir::nested_instructions(&function.body)
                    .into_iter()
                    .filter_map(|instruction| match instruction {
                        MirInstr::CopyValue { constructor, .. } => {
                            Some(("value.copy", constructor.is_some()))
                        }
                        MirInstr::MoveValue { constructor, .. } => {
                            Some(("value.move", constructor.is_some()))
                        }
                        MirInstr::Drop { destructor, .. } => {
                            Some(("drop.reg", destructor.is_some()))
                        }
                        _ => None,
                    }),
            );
        }
        let imported = program.declarations.imported.clone();
        round_trip(&program, &|span| compiled.source_point(span), &|name| {
            imported.clone().filter(|_| name == STD_PACKAGE)
        })
        .unwrap_or_else(|error| panic!("{path}: {error}"));
    }
    for form in [
        ("value.copy", false),
        ("value.move", false),
        ("drop.reg", false),
    ] {
        assert!(forms.contains(&form), "{form:?}");
    }
    assert!(forms.iter().all(|(_, named)| !named), "{forms:?}");
}

/// With the lifecycle ops, a program whose bodies copy and drop values
/// round-trips whole.
#[test]
fn a_program_that_copies_and_drops_round_trips_whole() {
    round_trip_path("assets/ok/invert_operator.mojo").unwrap();
}

/// A program's subscripts are calls of their accessors, as upstream's
/// `a[i]` and `a[i] = v` are `kgen.call`s of `__getitem__` and
/// `__setitem__`: no body holds a subscript instruction, and every
/// registered part round-trips.
#[test]
fn a_programs_subscripts_import_as_calls() {
    use mojito::dialect::inventory::registered_part;
    use mojito::mir::MirInstr;

    let mut forms = std::collections::BTreeSet::new();
    for path in [
        "assets/ok/bool_declared_members.mojo",
        "assets/ok/nominal_string_indexing.mojo",
        "assets/ok/forwarded_parameter_instances.mojo",
        "assets/ok/subscript_store_value_before_keyword_index.mojo",
        "assets/ok/list_methods_growth.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let mut program = compiled.elaborated_mir().clone();
        for (name, function) in &mut program.functions {
            for instruction in mojito::mir::nested_instructions(&function.body) {
                match instruction {
                    MirInstr::Index { .. }
                    | MirInstr::MultiIndex { .. }
                    | MirInstr::MultiSet { .. } => {
                        panic!("{path}: `{name}` holds a subscript instruction")
                    }
                    MirInstr::Call { func, .. } => {
                        let symbol = func.0.as_str();
                        if symbol.contains(".__getitem__") {
                            forms.insert("__getitem__");
                        } else if symbol.contains(".__setitem__") {
                            forms.insert("__setitem__");
                        }
                    }
                    _ => {}
                }
            }
            *function = registered_part(name, function, &mut program.declarations)
                .unwrap_or_else(|| panic!("{path}: `{name}`'s registered part is typed"));
        }
        let imported = program.declarations.imported.clone();
        round_trip(&program, &|span| compiled.source_point(span), &|name| {
            imported.clone().filter(|_| name == STD_PACKAGE)
        })
        .unwrap_or_else(|error| panic!("{path}: {error}"));
    }
    for accessor in ["__getitem__", "__setitem__"] {
        assert!(forms.contains(accessor), "no call of a `{accessor}`");
    }
}

/// A program whose bodies read and store a dictionary by subscript, each
/// a call of its accessor, round-trips whole.
#[test]
fn a_program_that_subscripts_a_dictionary_round_trips_whole() {
    round_trip_path("assets/ok/optional_dict_keys.mojo").unwrap();
}

/// A program's array ops round-trip through the `pop` array ops: arrays
/// created for a collector's `*xs`, repeated, read, and rebuilt at an
/// element, at a known size and at a parameter size an instance closes.
#[test]
fn a_programs_array_ops_round_trip() {
    use mojito::dialect::inventory::registered_part;
    use mojito::mir::MirInstr;

    let mut forms = std::collections::BTreeSet::new();
    for path in [
        "assets/ok/mlir_pop_array_ops.mojo",
        "assets/ok/mlir_pop_array_generic_element.mojo",
        "assets/ok/mlir_pop_array_lifecycle_element.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let mut program = compiled.elaborated_mir().clone();
        for (name, function) in &mut program.functions {
            *function = registered_part(name, function, &mut program.declarations)
                .unwrap_or_else(|| panic!("{path}: `{name}`'s registered part is typed"));
            forms.extend(
                mojito::mir::nested_instructions(&function.body)
                    .into_iter()
                    .filter_map(|instruction| match instruction {
                        MirInstr::MakeArray { .. } => Some("array.create"),
                        MirInstr::ArrayRepeat { .. } => Some("array.repeat"),
                        MirInstr::ArrayGet { .. } => Some("array.get"),
                        MirInstr::ArrayReplace { .. } => Some("array.replace"),
                        _ => None,
                    }),
            );
        }
        let imported = program.declarations.imported.clone();
        round_trip(&program, &|span| compiled.source_point(span), &|name| {
            imported.clone().filter(|_| name == STD_PACKAGE)
        })
        .unwrap_or_else(|error| panic!("{path}: {error}"));
    }
    for form in ["array.create", "array.repeat", "array.get", "array.replace"] {
        assert!(forms.contains(&form), "{form}");
    }
}

/// With the array ops, a program that repeats, reads, and rebuilds an
/// array of a generic element round-trips whole.
#[test]
fn a_program_that_rebuilds_an_array_round_trips_whole() {
    round_trip_path("assets/ok/mlir_pop_array_generic_element.mojo").unwrap();
}

/// A program's compile-time ops round-trip through `kgen.rebind`,
/// `kgen.param_assert`, and `kgen.call_param` of an initializer's
/// witness: rebinds, assertions with a string, a `StaticString`, and a
/// `String` message, and constructions of a type parameter, through its
/// copy initializer, of a pack element, and of a reflected field's type.
#[test]
fn a_programs_comptime_ops_round_trip() {
    use mojito::dialect::inventory::registered_part;
    use mojito::mir::MirInstr;

    let mut forms = std::collections::BTreeSet::new();
    for path in [
        "assets/ok/scalar_default_construction.mojo",
        "assets/ok/type_param_copy_construction.mojo",
        "assets/ok/pack_element_default_construction.mojo",
        "assets/ok/reflection_field_type_construction.mojo",
        "assets/ok/comptime_assert_static_string_message.mojo",
        "assets/ok/comptime_assert_judged_per_instance.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let mut program = compiled.elaborated_mir().clone();
        for (name, function) in &mut program.functions {
            *function = registered_part(name, function, &mut program.declarations)
                .unwrap_or_else(|| panic!("{path}: `{name}`'s registered part is typed"));
            forms.extend(
                mojito::mir::nested_instructions(&function.body)
                    .into_iter()
                    .filter_map(|instruction| match instruction {
                        MirInstr::Rebind { .. } => Some("value.rebind"),
                        MirInstr::ComptimeAssert { message: None, .. } => {
                            Some("comptime.assert without a message")
                        }
                        MirInstr::ComptimeAssert {
                            message: Some(mojito::mir::Const::Param(_)),
                            ..
                        } => Some("comptime.assert of a message parameter"),
                        MirInstr::ComptimeAssert { .. } => Some("comptime.assert"),
                        MirInstr::CallParam {
                            recv: None, args, ..
                        } if !args.is_empty() => Some("call.param of the copy initializer"),
                        MirInstr::CallParam {
                            recv: None, callee, ..
                        } => Some(match callee.ty.kind() {
                            mojito::types::TyKind::Param { .. } => {
                                "call.param of a type parameter's initializer"
                            }
                            _ => "call.param of a type expression's initializer",
                        }),
                        _ => None,
                    }),
            );
        }
        let imported = program.declarations.imported.clone();
        round_trip(&program, &|span| compiled.source_point(span), &|name| {
            imported.clone().filter(|_| name == STD_PACKAGE)
        })
        .unwrap_or_else(|error| panic!("{path}: {error}"));
    }
    for form in [
        "value.rebind",
        "comptime.assert",
        "comptime.assert of a message parameter",
        "call.param of a type parameter's initializer",
        "call.param of the copy initializer",
        "call.param of a type expression's initializer",
    ] {
        assert!(forms.contains(&form), "{form}: {forms:?}");
    }
}

/// With the compile-time ops, a program that default-constructs a type
/// parameter, and one asserting with a `StaticString` message, round-trip
/// whole.
#[test]
fn programs_that_construct_and_assert_round_trip_whole() {
    round_trip_path("assets/ok/scalar_default_construction.mojo").unwrap();
    round_trip_path("assets/ok/comptime_assert_static_string_message.mojo").unwrap();
}

/// A program's SIMD ops round-trip through their `pop` vector ops: a
/// splat, casts with and without fast-math flags, a bitcast, shuffles of
/// a known mask and of a template's, lane selects, lane reads and writes,
/// and both reductions.
#[test]
fn a_programs_simd_ops_round_trip() {
    use mojito::dialect::inventory::registered_part;
    use mojito::mir::MirInstr;
    use mojito::types::LaneMask;

    let mut forms = std::collections::BTreeSet::new();
    for path in [
        "assets/ok/simd_shuffle.mojo",
        "assets/ok/simd_shuffle_two_operand.mojo",
        "assets/ok/simd_bool_masks.mojo",
        "assets/ok/simd_lane_write.mojo",
        "assets/ok/simd_lane_dynamic.mojo",
        "assets/ok/memory_bitcast.mojo",
        "assets/ok/simd_methods.mojo",
        "assets/ok/mlir_simd_lane_ops.mojo",
        "assets/ok/mlir_pop_simd_shuffle.mojo",
        "assets/ok/mlir_pop_max_min_bool_casts.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let mut program = compiled.elaborated_mir().clone();
        for (name, function) in &mut program.functions {
            *function = registered_part(name, function, &mut program.declarations)
                .unwrap_or_else(|| panic!("{path}: `{name}`'s registered part is typed"));
            forms.extend(
                mojito::mir::nested_instructions(&function.body)
                    .into_iter()
                    .filter_map(|instruction| match instruction {
                        MirInstr::MakeSimd { .. } => Some("simd.make"),
                        MirInstr::SimdCast {
                            fastmath: Some(_), ..
                        } => Some("simd.cast with fast-math flags"),
                        MirInstr::SimdCast { .. } => Some("simd.cast"),
                        MirInstr::SimdBitcast { .. } => Some("simd.bitcast"),
                        MirInstr::SimdShuffle {
                            mask: LaneMask::Known(_),
                            ..
                        } => Some("simd.shuffle of a known mask"),
                        MirInstr::SimdShuffle { .. } => Some("simd.shuffle of a template's mask"),
                        MirInstr::SimdSelect { .. } => Some("simd.select"),
                        MirInstr::SimdExtract { .. } => Some("simd.extract"),
                        MirInstr::SimdInsert { .. } => Some("simd.insert"),
                        MirInstr::SimdReduce { op, .. } if op.mnemonic() == "and" => {
                            Some("simd.reduce and")
                        }
                        MirInstr::SimdReduce { .. } => Some("simd.reduce or"),
                        _ => None,
                    }),
            );
        }
        let imported = program.declarations.imported.clone();
        round_trip(&program, &|span| compiled.source_point(span), &|name| {
            imported.clone().filter(|_| name == STD_PACKAGE)
        })
        .unwrap_or_else(|error| panic!("{path}: {error}"));
    }
    for form in [
        "simd.make",
        "simd.cast",
        "simd.cast with fast-math flags",
        "simd.bitcast",
        "simd.shuffle of a known mask",
        "simd.shuffle of a template's mask",
        "simd.select",
        "simd.extract",
        "simd.insert",
        "simd.reduce and",
        "simd.reduce or",
    ] {
        assert!(forms.contains(&form), "{form}: {forms:?}");
    }
}

/// With the SIMD ops, a program that shuffles two vectors, and one that
/// selects and reduces `bool` masks, round-trip whole.
#[test]
fn programs_that_shuffle_and_select_round_trip_whole() {
    round_trip_path("assets/ok/simd_shuffle_two_operand.mojo").unwrap();
    round_trip_path("assets/ok/simd_bool_masks.mojo").unwrap();
}

/// A program's atomics, external calls, and LLVM intrinsic calls
/// round-trip through their `pop` ops: fences and read-modify-writes at a
/// template's ordering, external calls with a result and `void` ones,
/// and intrinsic calls named by a template's expression or a closed
/// string, spreading a pack or not, with a result or none.
#[test]
fn a_programs_foreign_ops_round_trip() {
    use mojito::mir::{Const, MirInstr};

    let mut forms = std::collections::BTreeSet::new();
    for path in [
        "assets/ok/atomic_byte_view.mojo",
        "assets/ok/external_call_write_stdout.mojo",
        "assets/ok/llvm_intrinsic.mojo",
        "assets/ok/llvm_intrinsic_shuffles.mojo",
        "assets/ok/kgen_string_intrinsic_name.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let program = compiled.elaborated_mir();
        for function in program.functions.iter().map(|(_, function)| function) {
            forms.extend(
                mojito::mir::nested_instructions(&function.body)
                    .into_iter()
                    .filter_map(|instruction| match instruction {
                        MirInstr::Atomic { op, .. } => Some(format!("atomic {}", op.name())),
                        MirInstr::ExternalCall { dest: None, .. } => {
                            Some("void external_call".to_string())
                        }
                        MirInstr::ExternalCall { .. } => Some("external_call".to_string()),
                        MirInstr::CallLlvmIntrinsic {
                            dest,
                            intrinsic,
                            spread,
                            ..
                        } => Some(format!(
                            "llvm.intrinsic named by {}{}{}",
                            if matches!(intrinsic, Const::Param(_)) {
                                "an expression"
                            } else {
                                "a string"
                            },
                            if spread.is_some() { ", spread" } else { "" },
                            if dest.is_none() { ", no result" } else { "" }
                        )),
                        _ => None,
                    }),
            );
        }
        round_trip_path(path).unwrap_or_else(|error| panic!("{path}: {error}"));
    }
    for form in [
        "atomic pop.fence",
        "atomic pop.atomic.rmw",
        "external_call",
        "void external_call",
        "llvm.intrinsic named by an expression, spread",
        "llvm.intrinsic named by an expression, spread, no result",
        "llvm.intrinsic named by a string",
    ] {
        assert!(forms.contains(form), "{form}: {forms:?}");
    }
}

/// A reflected field-name list read at the `Array` it materializes as
/// round-trips with its value typed at the `Array`: a closed list of
/// names in `main`, and a symbolic `field_names()` in a generic body.
#[test]
fn programs_that_materialize_a_field_name_list_round_trip_whole() {
    round_trip_path("assets/ok/bracket_capitalized_display_element.mojo").unwrap();
    round_trip_path("assets/ok/reflection_field_name_materialize.mojo").unwrap();
}

/// `path`'s elaborated MIR imported into a fresh context, unverified, with
/// the package it links.
fn imported_module(
    path: &str,
) -> (
    mojito::dialect::pliron::context::Context,
    mojito::dialect::pliron::builtin::ops::ModuleOp,
    Option<mojito::mir::link::ImportedDeclarations>,
) {
    let compiled = Compiler::default()
        .compile_path(Path::new(path))
        .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
    let program = compiled.elaborated_mir();
    let mut ctx = mojito::dialect::pliron::context::Context::new();
    mojito::dialect::register(&mut ctx).unwrap();
    let module = mojito::dialect::import::import_program(&mut ctx, program, &|span| {
        compiled.source_point(span)
    })
    .unwrap_or_else(|error| panic!("{path} imports: {}", error.err));
    (ctx, module, program.declarations.imported.clone())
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
    package: Option<&mojito::mir::link::ImportedDeclarations>,
) -> Result<(), String> {
    use mojito::dialect::pliron::printable::Printable;

    mojito::dialect::kgen::call::verify_symbol_uses(ctx, module, &|name| {
        package.filter(|_| name == STD_PACKAGE).cloned()
    })
    .map_err(|error| error.disp(ctx).to_string())
}

/// A callee the program's linked package defines is typed by the
/// generator that package's declaration signs, as MIR's verifier reads it
/// through `MirDeclarations::imported`: a `kgen.call` of a `std` function
/// whose signature names another type is refused.
#[test]
fn a_linked_callee_unlike_its_package_declaration_is_refused() {
    use mojito::dialect::kgen::call::{ATTR_KEY_CALLEE, CallOp, FuncSymbolAttr};
    use mojito::dialect::kgen::ops::{ExternGeneratorOp, GeneratorOp, Signature};
    use mojito::dialect::pliron::builtin::op_interfaces::SingleBlockRegionInterface;
    use mojito::dialect::pliron::linked_list::ContainsLinkedList;
    use mojito::dialect::pliron::op::Op;
    use mojito::dialect::pliron::operation::{Operation, verify_operation};

    let (ctx, module, package) = imported_module("assets/ok/hello_world.mojo");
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
/// declaration, as MIR's `verify_struct_creation` judges it: a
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
            imported_module("assets/ok/explicit_destroy_raise_edges.mojo");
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

/// Every function of a concrete program costs on its `kgen.func` what MIR's
/// price gives its body: the walk processes each function before its
/// callers and nothing rewrites it after, so each body of the concrete
/// program before its final passes is the one `automatic-inline` priced
/// as a callee. The fixtures cover raise edges, `try`, result slots, owned
/// operands, variadic lists and packs, source locations, `match`, atomics,
/// and closures.
#[test]
fn every_function_prices_as_on_mir() {
    use mojito::dialect::kgen::ops::{FuncOp, Signature};
    use mojito::dialect::pliron::builtin::op_interfaces::SingleBlockRegionInterface;
    use mojito::dialect::pliron::linked_list::ContainsLinkedList;
    use mojito::dialect::pliron::op::Op;
    use mojito::dialect::pliron::operation::Operation;
    use mojito::dialect::pliron::pass::{Analysis, AnalysisManager};
    use mojito::dialect::transforms::callees::Callees;
    use mojito::dialect::transforms::inline_cost::inline_cost;
    use mojito::dialect::transforms::trivial_types::TrivialTypes;
    use mojito::mir::{MODULE_INITIALIZER, Signature as MirSignature};

    let mut mismatches = Vec::new();
    for fixture in PRICED_FIXTURES {
        let path = format!("assets/ok/{fixture}.mojo");
        let compiled = Compiler::default()
            .compile_path(Path::new(&path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let concrete = compiled
            .concrete_before_final_passes()
            .unwrap_or_else(|error| panic!("{path} elaborates: {error}"));
        let lowered = mojito::mir::lower_memory(concrete.program.clone())
            .unwrap_or_else(|findings| panic!("{path} lowers: {findings:?}"));
        let mut ctx = mojito::dialect::pliron::context::Context::new();
        mojito::dialect::register(&mut ctx).unwrap();
        let module = import_for_lowering(&mut ctx, &lowered, &|_| None)
            .unwrap_or_else(|error| panic!("{path} imports: {}", error.err));
        let mut analyses = AnalysisManager::default();
        let types = TrivialTypes::compute(module.get_operation(), &ctx, &mut analyses).unwrap();
        let callees = Callees::compute(module.get_operation(), &ctx, &mut analyses).unwrap();
        let functions: Vec<_> = module.get_body(&ctx, 0).deref(&ctx).iter(&ctx).collect();
        for function in functions {
            if Operation::get_op::<FuncOp>(function, &ctx).is_none() {
                continue;
            }
            let symbol = Signature::of(&ctx, function).unwrap().symbol;
            if symbol == MODULE_INITIALIZER {
                continue;
            }
            let body = lowered
                .functions
                .iter()
                .find(|(name, _)| *name == symbol)
                .map_or_else(
                    || panic!("{path}: `{symbol}` has a MIR body"),
                    |(_, body)| body,
                );
            let declaration = lowered.declarations.function(&symbol);
            let on_mir = mojito::analysis::inline_cost(
                body,
                MirSignature::of(declaration),
                &lowered.declarations,
                true,
            );
            let on_dialects =
                inline_cost(&ctx, function, &types, &callees).map_err(|error| error.to_string());
            if on_dialects.as_ref() != Ok(&on_mir) {
                mismatches.push(format!(
                    "{fixture}: `{symbol}` costs {on_mir} on MIR and {on_dialects:?} on the dialects"
                ));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// The fixtures [`every_function_prices_as_on_mir`] prices.
const PRICED_FIXTURES: &[&str] = &[
    "hello_world",
    "dict_methods_growth",
    "list_methods_growth",
    "inplace_raises_try",
    "explicit_destroy_raise_edges",
    "init_raise_destroys_initialized_fields",
    "owned_operand_destroyed_on_later_raise",
    "atomic_scalar_ops",
    "reflection_source_location",
    "match_exits_in_loops",
    "application_variadic_collector",
    "string_format_declared",
    "error_read_in_place",
    "closure_witness_forwards_owned_argument",
];

/// A module imported for the lowering keeps one location per op, and names
/// nothing but error slots, through the inliner and every pass after it.
/// `simplify-cf`, in the inliner's function pipeline, removes a `with`'s
/// `lit.try` once its body can no longer raise into it; the slot that `try`
/// named then loses its name too, so no later pass reads the function as one
/// the round trip reads, which would fuse the locations of what it makes and
/// leave spliced ops unlocated.
#[test]
fn a_lowering_module_keeps_its_locations_through_its_final_passes() {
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
    let concrete = compiled
        .concrete_before_final_passes()
        .unwrap_or_else(|error| panic!("{path} elaborates: {error}"));
    let lowered = mojito::mir::lower_memory(concrete.program.clone())
        .unwrap_or_else(|findings| panic!("{path} lowers: {findings:?}"));
    let mut ctx = Context::new();
    mojito::dialect::register(&mut ctx).unwrap();
    let locate = |span: &_| compiled.source_point(span);
    let module = import_for_lowering(&mut ctx, &lowered, &locate)
        .unwrap_or_else(|error| panic!("{path} imports: {}", error.err));
    let roots: Vec<String> = concrete.entries.values().cloned().collect();
    let mut analyses = AnalysisManager::default();
    for pass in compiled.concrete_pipeline().final_body_passes() {
        let registered = pass_named(pass.name())
            .unwrap_or_else(|| panic!("the dialects hold `{}`", pass.name()));
        (registered.build)(&roots)
            .run(module.get_operation(), &mut ctx, &mut analyses)
            .unwrap_or_else(|error| panic!("{path} runs `{}`: {}", pass.name(), error.err));
    }
    let mut found = Vec::new();
    walk(&ctx, module.get_operation(), &mut found);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The package bodies `path`'s elaboration could reach from `roots`,
/// each imported into the program's module of generators when first
/// reached, as upstream materializes a package's generator on its first
/// use: the module verifies, and it exports to the program with those
/// bodies joined to it.
fn materializes_on_demand(
    path: &str,
    roots: impl FnOnce(&mojito::mir::MirProgram) -> Vec<String>,
) -> usize {
    use mojito::dialect::export::export_program;
    use mojito::dialect::import::GeneratorModule;
    use mojito::dialect::kgen::call::FuncSymbolAttr;
    use mojito::dialect::pliron::context::Context;
    use mojito::dialect::pliron::op::Op;
    use mojito::dialect::pliron::operation::verify_operation;
    use mojito::dialect::pliron::printable::Printable;
    use mojito::dialect::types::ExportContext;
    use mojito::mir::text::disassemble;
    use mojito::param_expr::ParamContext;

    let compiled = Compiler::default()
        .compile_path(Path::new(path))
        .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
    let program = compiled.elaborated_mir();
    let bodies = &compiled.imported_package().expect("links std").bodies;
    let imported = program.declarations.imported.clone();
    let packages = |name: &str| imported.clone().filter(|_| name == STD_PACKAGE);
    let mut ctx = Context::new();
    mojito::dialect::register(&mut ctx).unwrap();
    let locate = |span: &_| compiled.source_point(span);
    let mut module = GeneratorModule::new(&mut ctx, program, &locate).unwrap();
    let mut reached = Vec::new();
    let mut work = roots(program);
    let mut seen = std::collections::HashSet::new();
    while let Some(name) = work.pop() {
        if !seen.insert(name.clone()) {
            continue;
        }
        let known = module.function(&name).is_some();
        let Some(op) = module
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
    let module = module.module();
    verify_operation(module.get_operation(), &ctx)
        .unwrap_or_else(|error| panic!("{path}'s module verifies: {}", error.disp(&ctx)));
    symbol_uses(&ctx, module, imported.as_ref()).unwrap();
    let exported = export_program(
        &ctx,
        &ExportContext::from(ParamContext::new()),
        module,
        &packages,
    )
    .unwrap_or_else(|error| panic!("{path}'s module exports: {}", error.err));
    // Export declares a package body's generator as the program's own.
    let mut joined = program.clone();
    joined.declarations = exported.declarations.clone();
    for name in &reached {
        joined
            .functions
            .push((name.clone(), bodies.get(name).unwrap().clone()));
    }
    assert_eq!(
        disassemble(&exported).unwrap(),
        disassemble(&joined).unwrap()
    );
    reached.len()
}

/// Each package body a program's own bodies reach imports into its
/// module on first use.
#[test]
fn a_programs_package_bodies_materialize_on_demand() {
    let reached = materializes_on_demand("assets/ok/hello_world.mojo", |program| {
        program
            .functions
            .iter()
            .map(|(name, _)| name.clone())
            .collect()
    });
    assert!(reached > 0);
}

/// A `_REMOVED_ARG` clone a package body's finish made, which reads its
/// struct's parameters by the declaration the package registered for it,
/// imports beside the bodies it reaches.
#[test]
fn a_package_clone_materializes_beside_its_callees() {
    let reached = materializes_on_demand("assets/ok/hello_world.mojo", |_| {
        vec!["TypeList.copy$REMOVED$ARG".to_string()]
    });
    assert!(reached > 0);
}

/// A name the module holds is its own op, a name the package has no body
/// for materializes nothing, and a package body imports once.
#[test]
fn a_package_body_materializes_once() {
    use mojito::dialect::import::GeneratorModule;
    use mojito::dialect::pliron::context::Context;

    let compiled = Compiler::default()
        .compile_path(Path::new("assets/ok/hello_world.mojo"))
        .unwrap();
    let program = compiled.elaborated_mir();
    let bodies = &compiled.imported_package().unwrap().bodies;
    let mut ctx = Context::new();
    mojito::dialect::register(&mut ctx).unwrap();
    let locate = |span: &_| compiled.source_point(span);
    let mut module = GeneratorModule::new(&mut ctx, program, &locate).unwrap();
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
    let error = module
        .import_package_body(&mut ctx, name, bodies.get(name).unwrap())
        .unwrap_err();
    assert!(
        error.err.to_string().contains("already holds"),
        "{}",
        error.err
    );
}

/// What the elaborator over `kgen.generator` ops made of a program,
/// checked against `mono`'s elaboration of the same `elaborated_mir`: each
/// accepted instance exports to the body and declaration `mono` prints for
/// it, and each struct instance it declares with `mono`'s member rows is
/// `mono`'s declaration.
struct ElaboratedLikeMono {
    /// Each accepted instance's name.
    accepted: Vec<String>,
    /// Each refusal, by its construct's name, with its instance.
    refused: Vec<(&'static str, String)>,
    /// What the instance `main` calls, as the elaborator wrote it.
    main_callees: Vec<String>,
    /// What `main` calls in `mono`'s output.
    mono_main_callees: Vec<String>,
}

/// The lowered concrete `program` imported into `ctx` and placed for the
/// lowering, as a pass port's MIR oracle compares it, its locations and
/// sites placed by `locate`.
fn import_for_lowering(
    ctx: &mut mojito::dialect::pliron::context::Context,
    program: &mojito::mir::LoweredMir,
    locate: mojito::dialect::location::Locate<'_>,
) -> mojito::dialect::pliron::result::Result<mojito::dialect::pliron::builtin::ops::ModuleOp> {
    let module = mojito::dialect::import::import_concrete_program(ctx, program, locate)?;
    mojito::dialect::lowering_detail::place_for_lowering(ctx, module, locate, locate)?;
    Ok(module)
}

fn elaborate_like_mono(compiled: &mojito::compiler::CompiledProgram) -> ElaboratedLikeMono {
    use mojito::dialect::export::{ExportedItem, export_items};
    use mojito::dialect::pliron::context::Context;
    use mojito::dialect::types::ExportContext;
    use mojito::mir::text::package::same_body;
    use mojito::native::elaborate::{ElaboratorOptions, elaborate};
    use mojito::native::target::NativeTarget;
    use mojito::param_expr::ParamContext;

    let program = compiled.elaborated_mir();
    let bodies = compiled.imported_package().map(|package| &package.bodies);
    let entries = mojito::mir::entry_roots(program);
    let target = NativeTarget::host();
    let mono =
        mojito::native::mono::specialize_importing(program, bodies, &entries, target.as_ref())
            .expect("mono elaborates");
    let mut ctx = Context::new();
    mojito::dialect::register(&mut ctx).unwrap();
    let locate = |span: &_| compiled.source_point(span);
    let elaborated = elaborate(
        &mut ctx,
        &locate,
        None,
        program,
        bodies,
        &entries,
        ElaboratorOptions {
            target: target.as_ref(),
            optimize_interpreter: false,
        },
    )
    .expect("the elaborator elaborates");
    assert_eq!(elaborated.entries, mono.entries);
    let mut main_callees = Vec::new();
    let mut accepted = Vec::new();
    export_items(
        &ctx,
        &ExportContext::from(ParamContext::new()),
        elaborated.module,
        |item| {
            let (name, function, declaration) = match item {
                ExportedItem::Body {
                    name,
                    function,
                    declaration,
                } => (name, function, declaration),
                ExportedItem::Struct(declaration) => {
                    assert_struct_like_mono(&declaration, &mono.program.declarations);
                    return;
                }
                _ => return,
            };
            let expected = mono
                .program
                .functions
                .iter()
                .find(|(known, _)| *known == name)
                .map_or_else(
                    || panic!("`{name}` is one of `mono`'s instances"),
                    |(_, function)| function,
                );
            assert!(
                same_body(&function, expected),
                "`{name}` exports to `mono`'s body"
            );
            let expected_declaration = mono.program.declarations.function(&name);
            assert_eq!(
                format!("{declaration:?}"),
                format!("{:?}", expected_declaration.cloned()),
                "`{name}` exports to `mono`'s declaration"
            );
            if name == "main" {
                main_callees = direct_callees(&function);
            }
            accepted.push(name);
        },
    )
    .unwrap();
    let mono_main_callees = mono
        .program
        .functions
        .iter()
        .find(|(name, _)| name == "main")
        .map_or_default(|(_, function)| direct_callees(function));
    ElaboratedLikeMono {
        accepted,
        refused: elaborated
            .refusals
            .iter()
            .map(|refusal| (refusal.construct.name(), refusal.instance.clone()))
            .collect(),
        main_callees,
        mono_main_callees,
    }
}

/// A struct instance the elaborator declares is one `mono` declares, and,
/// where their member rows agree, `mono`'s declaration. Its rows may lack
/// those an instance the elaborator refused demands. `Pointer`'s
/// applications share one declaration, whichever was met first, and so do
/// a struct's applications differing only in an origin, whose fields keep
/// the origin met first (R3316).
fn assert_struct_like_mono(
    declaration: &mojito::mir::MirStructDeclaration,
    declarations: &mojito::mir::MirDeclarations,
) {
    let expected = declarations
        .structs
        .iter()
        .find(|known| known.name == declaration.name)
        .unwrap_or_else(|| panic!("`{}` is one of `mono`'s structs", declaration.name));
    let rows = |declaration: &mojito::mir::MirStructDeclaration| {
        format!("{:?}{:?}", declaration.members, declaration.witness_tables)
    };
    if declaration.name != "Pointer" && rows(declaration) == rows(expected) {
        let unmapped = |declaration: &mojito::mir::MirStructDeclaration| {
            let mut declaration = declaration.clone();
            declaration.explicit_destructors.clear();
            for (_, ty) in &mut declaration.fields {
                *ty = mojito::types::erase_origins(ty);
            }
            format!("{declaration:?}")
        };
        assert_eq!(
            unmapped(declaration),
            unmapped(expected),
            "`{}` is `mono`'s declaration",
            declaration.name
        );
        assert_eq!(
            declaration.explicit_destructors, expected.explicit_destructors,
            "`{}` destroys as `mono`'s does",
            declaration.name
        );
    }
}

/// The callees of `function`'s direct calls, in order.
fn direct_callees(function: &mojito::mir::MirFunction) -> Vec<String> {
    mojito::mir::nested_instructions(&function.body)
        .into_iter()
        .filter_map(|instruction| match instruction {
            mojito::mir::MirInstr::Call { func, .. } => Some(func.0.as_str().to_string()),
            _ => None,
        })
        .collect()
}

fn elaborate_path_like_mono(path: &str) -> ElaboratedLikeMono {
    let compiled = Compiler::default()
        .compile_path(Path::new(path))
        .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
    elaborate_like_mono(&compiled)
}

fn elaborate_source_like_mono(source: &str) -> ElaboratedLikeMono {
    let compiled = Compiler::default()
        .compile_source(source, Path::new("elaborate.mojo"))
        .unwrap_or_else(|error| panic!("the program compiles: {error}"));
    elaborate_like_mono(&compiled)
}

/// A program whose whole reach is plain elaborates over the generators
/// with no refusal, each instance `mono`'s.
#[test]
fn elaborates_a_plain_program_like_mono() {
    let elaborated =
        elaborate_path_like_mono("assets/ok/origin_delegated_call_with_arguments.mojo");
    assert_eq!(elaborated.refused, Vec::new());
    assert!(elaborated.accepted.iter().any(|name| name == "main"));
}

/// A printing program elaborates whole, each instance `mono`'s.
#[test]
fn elaborates_a_printing_program_like_mono() {
    let elaborated = elaborate_path_like_mono("assets/ok/hello_world.mojo");
    assert_eq!(elaborated.refused, Vec::new());
    assert!(elaborated.accepted.iter().any(|name| name == "main"));
    assert_eq!(elaborated.main_callees, elaborated.mono_main_callees);
}

/// A `comptime for` unrolls where the walk reaches it, its header's stubs
/// (`paramfor_has_next`, `paramfor_next_iter`, `paramfor_next_value`) built
/// as fragment members, each destroy through `Deinitable`'s witness among
/// them folded and lowered as `mono` lowers it. Loops nested, broken out
/// of, continued, and returned from elaborate whole, every instance
/// `mono`'s.
#[test]
fn elaborates_comptime_for_loops_like_mono() {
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
        let elaborated = elaborate_source_like_mono(source);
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
/// lowered by `mono`'s decision: a register-passable element naming its
/// destructor is read and passed to it (`R`, `D`), a memory-only one is
/// destroyed through its reference (`_ZeroStartingRange`), and one whose
/// destroy runs no code is `none` (`Int`). Every accepted instance is
/// `mono`'s, its dead index constant included.
#[test]
fn elaborates_destroy_witnesses_like_mono() {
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
        let elaborated = elaborate_path_like_mono(path);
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
/// parts as `mono` destroys it (`mir::destroy_storage_by_parts`): its
/// storage read and each payload whose destroy runs code destroyed under
/// its tag, through the payload's destructor. Every accepted instance is
/// `mono`'s, and no corpus instance holding one is refused for it.
#[test]
fn elaborates_a_variant_destroy_by_parts_like_mono() {
    let quiet = |name: &str| {
        format!(
            "struct {name}(Movable):\n    var v: Int\n\n    def __init__(out self, v: Int):\n        \
             self.v = v\n\n    def __deinit__(deinit self):\n        _ = self.v\n\n\n"
        )
    };
    let elaborated = elaborate_source_like_mono(&format!(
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
        let elaborated = elaborate_path_like_mono(path);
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
/// bound's `__call__` of a nested callee each name the instance `mono`
/// names, which the elaborator builds as `mono` does.
#[test]
fn elaborates_nested_bodies_and_function_values_like_mono() {
    let elaborated = elaborate_source_like_mono(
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
    let elaborated = elaborate_source_like_mono(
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
    let elaborated = elaborate_path_like_mono("assets/ok/callable_param_specialized_function.mojo");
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
/// direct call, its instance bound as `mono`'s `CallIndirect` rewrite binds
/// it: a function's and a method's value, a `deinit` receiver spilled to
/// storage the call consumes, a generic function's value bound at the call
/// and its unread constant erased, and a nested body's generator. A call
/// through a run-time value stays indirect, its origin contract cleared.
/// Every accepted instance is `mono`'s, and none is refused for a call
/// through a value.
#[test]
fn elaborates_indirect_calls_like_mono() {
    let elaborated = elaborate_source_like_mono(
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
    assert_eq!(elaborated.main_callees, elaborated.mono_main_callees);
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
        let elaborated = elaborate_path_like_mono(path);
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

/// Each instance's `kgen.rebind`s are judged and erased as `mono` judges
/// them: an alias of its operand, a chain root only rebinds read retyped
/// to the type it is read at (an entry argument and a `!kgen.simd`
/// constant among them), and a reference whose referent `LowerLIT` types
/// apart bitcast through its address. No instance is refused for a
/// rebind, and every accepted one is `mono`'s.
#[test]
fn elaborates_rebinds_like_mono() {
    let elaborated = elaborate_source_like_mono(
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
        let elaborated = elaborate_path_like_mono(path);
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
/// elaboration in the pin's words, as it fails `mono`'s.
#[test]
fn elaborating_fails_a_rebind_whose_types_disagree() {
    use mojito::dialect::pliron::context::Context;
    use mojito::native::elaborate::{ElaboratorOptions, elaborate};
    use mojito::native::target::NativeTarget;

    for path in [
        "assets/type_error/rebind_generic_body_mismatch.mojo",
        "assets/type_error/rebind_method_instance_mismatch.mojo",
        "assets/type_error/rebind_place_projection_mismatch.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} checks: {error}"));
        let program = compiled.elaborated_mir();
        let bodies = compiled.imported_package().map(|package| &package.bodies);
        let entries = mojito::mir::entry_roots(program);
        let target = NativeTarget::host();
        let mut ctx = Context::new();
        mojito::dialect::register(&mut ctx).unwrap();
        let locate = |span: &_| compiled.source_point(span);
        let Err(error) = elaborate(
            &mut ctx,
            &locate,
            None,
            program,
            bodies,
            &entries,
            ElaboratorOptions {
                target: target.as_ref(),
                optimize_interpreter: false,
            },
        ) else {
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
/// past the receiver it now passes, and an instance's packs are expanded as
/// `mono` expands them: an LLVM intrinsic call takes the elements its
/// `kgen.struct_load_indirect` loads, and a `kgen.struct_concat` of closed
/// structs is their elements' struct.
#[test]
fn elaborates_pack_spreads_like_mono() {
    let spreads = elaborate_source_like_mono(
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
        let elaborated = elaborate_path_like_mono(path);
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
/// elaboration in `mono`'s words.
#[test]
fn elaborating_fails_a_lane_gather_like_mono() {
    use mojito::dialect::pliron::context::Context;
    use mojito::native::elaborate::{ElaboratorOptions, elaborate};
    use mojito::native::target::NativeTarget;

    for path in [
        "assets/type_error/mlir_simd_shuffle_instance_mask_out_of_bounds.mojo",
        "assets/type_error/mlir_pop_array_instance_get_out_of_bounds.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} checks: {error}"));
        let program = compiled.elaborated_mir();
        let bodies = compiled.imported_package().map(|package| &package.bodies);
        let entries = mojito::mir::entry_roots(program);
        let target = NativeTarget::host();
        let Err(expected) =
            mojito::native::mono::specialize_importing(program, bodies, &entries, target.as_ref())
        else {
            panic!("{path} specializes");
        };
        let mut ctx = Context::new();
        mojito::dialect::register(&mut ctx).unwrap();
        let locate = |span: &_| compiled.source_point(span);
        let Err(error) = elaborate(
            &mut ctx,
            &locate,
            None,
            program,
            bodies,
            &entries,
            ElaboratorOptions {
                target: target.as_ref(),
                optimize_interpreter: false,
            },
        ) else {
            panic!("{path} elaborates");
        };
        assert_eq!(error.to_string(), expected.to_string(), "{path}");
    }
}

/// A `comptime if` is decided under each instance, closed and symbolic
/// conditions alike, its taken arm spliced where it stood: an `elif` chain
/// whose arms return, an arm yielding the op's result, and an arm that
/// returns before a `comptime assert` the dead tail still judges.
#[test]
fn elaborates_comptime_ifs_like_mono() {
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
        let elaborated = elaborate_source_like_mono(source);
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
        assert_eq!(elaborated.main_callees, elaborated.mono_main_callees);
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
    use mojito::dialect::pliron::context::Context;
    use mojito::native::elaborate::{ElaboratorOptions, elaborate};
    use mojito::native::target::NativeTarget;

    let program = compiled.elaborated_mir();
    let bodies = compiled.imported_package().map(|package| &package.bodies);
    let entries = mojito::mir::entry_roots(program);
    let target = NativeTarget::host();
    let mut ctx = Context::new();
    mojito::dialect::register(&mut ctx).unwrap();
    let locate = |span: &_| compiled.source_point(span);
    elaborate(
        &mut ctx,
        &locate,
        None,
        program,
        bodies,
        &entries,
        ElaboratorOptions {
            target: target.as_ref(),
            optimize_interpreter: false,
        },
    )
    .expect("the elaborator elaborates")
    .refusals
    .into_iter()
    .map(|refusal| (refusal.construct.name(), refusal.detail))
    .collect()
}

/// The constructs W1.19 closed, none of which the elaborator refuses any
/// longer. `drop-by-parts` now names only a `mojito.drop_reg` no corpus
/// program reaches; a destroy of `Variant` storage is destroyed by its
/// parts ([`elaborates_a_variant_destroy_by_parts_like_mono`]).
const STRUCT_INSTANCE_CONSTRUCTS: [&str; 4] = [
    "variant-copy",
    "value-parameter-read",
    "parameter-attribute",
    "verifier",
];

fn assert_no_struct_instance_refusal(path: &str, elaborated: &ElaboratedLikeMono) {
    let refused: Vec<_> = elaborated
        .refused
        .iter()
        .filter(|(construct, _)| STRUCT_INSTANCE_CONSTRUCTS.contains(construct))
        .collect();
    assert_eq!(refused, Vec::<&(&str, String)>::new(), "{path}");
}

/// Struct instances declare as `mono` declares them, and a body's copies,
/// moves, and drops of them call the lifecycle members `mono` names, each
/// call's result slot passed as the member's declaration asks.
#[test]
fn elaborates_struct_instances_and_their_lifecycle_like_mono() {
    for path in [
        "assets/ok/comptime_template_body_bindings.mojo",
        "assets/ok/comptime_specialization_call.mojo",
        "assets/ok/mlir_op_pointer_ops_register_passable.mojo",
        "assets/ok/mlir_pop_array_operand_bits.mojo",
    ] {
        let elaborated = elaborate_path_like_mono(path);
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
/// that a parameter names close at the instance, as `mono` closes them.
#[test]
fn elaborates_the_missed_parameter_sites_like_mono() {
    for path in [
        "assets/ok/reflection_source_location.mojo",
        "assets/ok/mlir_pop_array_ops.mojo",
        "assets/ok/variant_owning_api.mojo",
        "assets/ok/static_tuple.mojo",
    ] {
        let elaborated = elaborate_path_like_mono(path);
        assert_no_struct_instance_refusal(path, &elaborated);
    }
}

/// The compile benchmark's collections elaborate with no refusal W1.19
/// closed.
#[test]
fn elaborates_collections_many_without_w1_19_refusals() {
    let path = "benchmarks/compile/collections_many.mojo";
    assert_no_struct_instance_refusal(path, &elaborate_path_like_mono(path));
}

/// A reflected field-name list read whole at an `Array` is built as `mono`
/// builds it, by the list-literal initializer over its names: the
/// instances the construction calls are demanded, and the program
/// elaborates whole like `mono`'s.
#[test]
fn elaborates_a_reflected_name_list_read_whole_like_mono() {
    let elaborated = elaborate_source_like_mono(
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
/// is both forms, is built by lowered ops, the only form the elaborator
/// imports, so the program elaborates whole.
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
/// `processCallOp` concretizes a `kgen.call_param`, and elaborates with its
/// caller like `mono`'s.
#[test]
fn elaborates_witness_calls_like_mono() {
    let elaborated = elaborate_source_like_mono(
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
    assert_eq!(elaborated.main_callees, elaborated.mono_main_callees);
}

/// Each construction through an initializer's witness (`T()`, `Ts[i]()`,
/// `T(copy=x)`) folds as `mono` folds it: at template time a scalar's zero,
/// a member's call, or a value copy reading an addressed source first, and
/// per `comptime for` clone a pack element's zero. Each instance holding
/// one is accepted and matches `mono`'s text.
#[test]
fn elaborates_initializer_witnesses_like_mono() {
    let elaborated = elaborate_source_like_mono(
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
        elaborate_path_like_mono("assets/ok/type_param_copy_construction_addressed_source.mojo");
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
/// receiver's type records and elaborate like `mono`'s, none refused as a
/// method call's shape.
#[test]
fn elaborates_method_and_operator_calls_like_mono() {
    for path in [
        "assets/ok/bool_declared_operators.mojo",
        "assets/ok/bound_operator_requirement_call.mojo",
        "assets/ok/auto_parameterized_arguments.mojo",
        "assets/ok/sized_library_traits.mojo",
        "assets/ok/traits.mojo",
    ] {
        let elaborated = elaborate_path_like_mono(path);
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
/// instance's registers as `mono` mints them.
#[test]
fn elaborates_a_result_adapter_like_mono() {
    let elaborated =
        elaborate_path_like_mono("assets/ok/copyable_iterator_reference_aggregate.mojo");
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
fn elaborates_a_nested_call_like_mono() {
    let elaborated = elaborate_source_like_mono(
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
/// instance closed to `mono`'s: a dtype binding a `Scalar`, a value binding
/// an `Int`, and both binding a `SIMD`.
#[test]
fn elaborates_generic_functions_over_scalars_like_mono() {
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
        let elaborated = elaborate_source_like_mono(source);
        assert_eq!(elaborated.refused, Vec::new(), "{source}");
        assert!(
            elaborated
                .accepted
                .iter()
                .any(|name| name.starts_with(generic)),
            "{generic} is accepted: {:?}",
            elaborated.accepted
        );
        assert_eq!(elaborated.main_callees, elaborated.mono_main_callees);
    }
}

/// The parametric instances of programs generic over scalars elaborate to
/// `mono`'s, a value bound by a constructor's call run at compile time
/// among them, save those calling a refused instance.
#[test]
fn elaborates_scalar_generic_fixtures_like_mono() {
    for path in [
        "assets/ok/scalar_parameter_dependent_dtype.mojo",
        "assets/ok/int_literal_parameter_value.mojo",
    ] {
        let elaborated = elaborate_path_like_mono(path);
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
/// the type elaborate to `mono`'s.
#[test]
fn elaborates_an_application_in_a_type_like_mono() {
    let path = "assets/ok/comptime_call_signature.mojo";
    let source = std::fs::read_to_string(path).expect("the fixture reads");
    let elaborated = elaborate_path_like_mono(path);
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
/// kept from elaborating elaborate to `mono`'s: the instance each
/// application runs is built and accepted, and what still refuses an
/// instance is owned by a later slice.
#[test]
fn elaborates_compile_time_applications_like_mono() {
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
        let elaborated = elaborate_path_like_mono(path);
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

/// A compile-time application whose fragment reaches an instance the
/// elaborator refused refuses the use, naming the application and the
/// instance: `main`'s `comptime for` over a local's reflected field names
/// runs an application whose own body keeps variable slots, which R900
/// leaves refused.
#[test]
fn elaborating_refuses_an_application_reaching_a_refused_instance() {
    let compiled = Compiler::default()
        .compile_path(Path::new(
            "assets/ok/comptime_local_display_applications.mojo",
        ))
        .expect("the fixture compiles");
    let refusals = elaborate_refusals(&compiled);
    assert!(
        refusals.iter().any(|(construct, detail)| {
            *construct == "application-refused"
                && detail.contains("the application of `$comptime$main$c")
                && detail.ends_with("which is refused")
        }),
        "{refusals:?}"
    );
}

/// A call of a generator without its unused arguments, upstream's
/// `_REMOVED_ARG` clone, drops the operands its callee removed, whether a
/// direct, method, witness, or indirect call, and an instance of such a
/// generator is built from it; each program elaborates whole like `mono`.
#[test]
fn elaborates_removed_arguments_like_mono() {
    for path in [
        "assets/ok/zero_sized_register_passable_argument.mojo",
        "assets/ok/dict_keep_if_get_or_insert.mojo",
        "assets/ok/variant_hash_dict_key.mojo",
    ] {
        let elaborated = elaborate_path_like_mono(path);
        assert_eq!(elaborated.refused, Vec::new(), "{path}");
        assert_eq!(
            elaborated.main_callees, elaborated.mono_main_callees,
            "{path}"
        );
    }
}

/// An instance `mono` fails fails the elaborator with `mono`'s words: a
/// reached atomic ordering its op refuses, a laneless SIMD lane, a
/// constraint or a field its bindings disprove, and an output the
/// verifier's concrete mode refuses.
#[test]
fn elaborating_fails_as_mono_fails() {
    use mojito::dialect::pliron::context::Context;
    use mojito::native::elaborate::{ElaboratorOptions, elaborate};
    use mojito::native::target::NativeTarget;

    for path in [
        "assets/type_error/atomic_fence_relaxed_ordering.mojo",
        "assets/type_error/atomic_store_acquire_ordering.mojo",
        "assets/type_error/reflection_template_unknown_field.mojo",
        "assets/type_error/simd_generic_width_rejected.mojo",
        "assets/type_error/simd_lane_dtype_unsupported.mojo",
        "assets/type_error/variant_init_with_no_match.mojo",
    ] {
        let compiled = Compiler::default()
            .compile_path(Path::new(path))
            .unwrap_or_else(|error| panic!("{path} compiles: {error}"));
        let program = compiled.elaborated_mir();
        let bodies = compiled.imported_package().map(|package| &package.bodies);
        let entries = mojito::mir::entry_roots(program);
        let target = NativeTarget::host();
        let expected =
            mojito::native::mono::specialize_importing(program, bodies, &entries, target.as_ref())
                .err()
                .unwrap_or_else(|| panic!("{path}: mono fails"));
        let mut ctx = Context::new();
        mojito::dialect::register(&mut ctx).unwrap();
        let locate = |span: &_| compiled.source_point(span);
        let found = elaborate(
            &mut ctx,
            &locate,
            None,
            program,
            bodies,
            &entries,
            ElaboratorOptions {
                target: target.as_ref(),
                optimize_interpreter: false,
            },
        )
        .err()
        .unwrap_or_else(|| panic!("{path}: the elaborator fails"));
        assert_eq!(found.to_string(), expected.to_string(), "{path}");
    }
}
