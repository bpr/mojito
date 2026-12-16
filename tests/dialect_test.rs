//! The dialect round trip (`docs/notes/hlcf-dialect.md`, decision 6) on
//! whole programs compiled through `Compiler`: each program's
//! `elaborated_mir` imports into the dialects, verifies, exports, and
//! disassembles to the same text, its hash kept across a clone.

use std::path::Path;

use mojito::Compiler;
use mojito::dialect::import::STD_PACKAGE;
use mojito::dialect::round_trip::{RoundTrip, RoundTripError, round_trip};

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
