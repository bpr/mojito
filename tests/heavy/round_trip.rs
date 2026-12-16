//! The corpus round trips through the dialects (`docs/notes/hlcf-dialect.md`,
//! decision 6), two sweeps over one compile of each `assets/ok` fixture.
//! Each round trip imports into the `hlcf`, `kgen`, `lit`, and `pop`
//! dialects, verifies, exports, and disassembles to the same text, its hash
//! kept across a clone into a fresh context.
//!
//! - The elaborated sweep round-trips the fixture's `elaborated_mir`. Only
//!   the fixtures [`NOT_ROUND_TRIPPED`] names may fail.
//! - The concrete sweep round-trips the program `mojito_pliron::compile`
//!   lowers, `concrete_mir` after `lower_memory`, each body a `kgen.func`
//!   (`round_trip_concrete`). Only the fixtures [`NOT_CONCRETE_ROUND_TRIPPED`]
//!   names may fail.
//!
//! Each listed fixture is owned by an open roadmap entry; the target is
//! none. `scripts/check-parity-manifest` checks that each list and its
//! ratchet sum to the folder's fixtures.

use std::path::Path;

use mojito::dialect::import::STD_PACKAGE;
use mojito::dialect::round_trip::{round_trip, round_trip_concrete};
use mojito::{CompiledProgram, Compiler};

use crate::support::{fixture_sources, parallel_map};

/// The `assets/ok` fixtures whose `elaborated_mir` does not round-trip, by
/// file stem, each with the open roadmap entry that owns its cause. A
/// fixture that starts to round-trip fails the sweep until its row is
/// deleted and the ratchet bumped.
const NOT_ROUND_TRIPPED: &[(&str, &str)] = &[];

/// The `assets/ok` fixtures whose `elaborated_mir` round-trips: the folder
/// less [`NOT_ROUND_TRIPPED`]. A new fixture bumps it.
const ROUND_TRIPS: usize = 2089;

/// The `assets/ok` fixtures whose lowered concrete program round-trips:
/// the folder less [`NOT_CONCRETE_ROUND_TRIPPED`]. A new fixture bumps it,
/// or lists itself there with its owner.
const CONCRETE_ROUND_TRIPS: usize = 2042;

/// The `assets/ok` fixtures whose lowered concrete program does not
/// round-trip, or that do not elaborate, by file stem, each with the open
/// roadmap entry that owns its cause, as [`NOT_ROUND_TRIPPED`] lists them.
const NOT_CONCRETE_ROUND_TRIPPED: &[(&str, &str)] = &[
    ("always_inline_nodebug_binders", "R3200"),
    ("always_inline_nodebug_generic_calls", "R3200"),
    ("callable_pack_cases", "R3200"),
    ("callable_param_specialized_function", "R3200"),
    ("container_hashable", "R3202"),
    ("global_constant_variadic_to_array", "R3200"),
    ("implicit_conversion_own_parameters", "R3201"),
    ("initializer_list_symbolic_type", "R3200"),
    ("initializer_value", "R3180"),
    ("io_error_kind", "R3202"),
    ("iterator_bounds", "R3204"),
    ("kgen_string_runtime", "R3200"),
    ("list_from_iterable", "R3204"),
    ("match_sequence_star_sequence_pattern", "R3094"),
    ("method_overload_parameter_pack", "R3200"),
    ("nested_callable_symbol_enclosing_binders", "R3200"),
    ("os_path_functions", "R3094"),
    ("parameter_list_of_alias", "R3200"),
    ("parameter_list_raw_parameter", "R3200"),
    ("parameter_list_raw_values", "R3200"),
    ("pin_window_library_members", "R3201"),
    ("span_mutable_converts_to_immutable_view", "R3205"),
    ("static_tuple", "R3200"),
    ("string_format_declared", "R2895"),
    ("string_literal_construction_copy", "R2895"),
    ("struct_value_pack_method_read", "R3200"),
    ("typed_raise_converts_to_context_error", "R3200"),
    ("value_pack_bracket_spread", "R3200"),
    ("value_pack_callable_before_parameter", "R3200"),
    ("value_pack_parameter_list_members", "R3200"),
    ("value_pack_parameter_list_writable", "R3200"),
    ("value_pack_runtime_read", "R3200"),
    ("value_pack_template_served", "R3200"),
    ("value_pack_typed_by_type_param", "R3200"),
    ("variadic_pack_forwarding_generic_def", "R3201"),
    ("variadic_struct_over_variant_method", "R3201"),
    ("variant_deinit_with_linear_payload", "R3202"),
    ("variant_duplicate_alternatives", "R3202"),
    ("variant_generic_def_operations", "R3202"),
    ("variant_hash_dict_key", "R3201"),
    ("variant_init_with_constructor", "R3201"),
    ("variant_nominal_string_payload", "R3202"),
    ("variant_owning_api", "R3202"),
    ("variant_payload_moved_in", "R3201"),
    ("variant_string_literal_payload", "R3202"),
    ("variant_unsafe_get_static_supported", "R3201"),
    ("writable_trait_library", "R2895"),
];

#[test]
fn the_corpus_round_trips_through_the_dialects() {
    let outcomes = parallel_map(
        fixture_sources("assets/ok"),
        |(rel, src)| match Compiler::default().compile_source(&src, Path::new(&rel)) {
            Ok(compiled) => {
                let elaborated = round_trip_elaborated(&compiled).err();
                let concrete = round_trip_lowered(&compiled).err();
                (rel, elaborated, concrete)
            }
            Err(error) => {
                let failure = Some(format!("does not compile: {error}"));
                (rel, failure.clone(), failure)
            }
        },
    );
    let elaborated: Vec<_> = outcomes
        .iter()
        .map(|(rel, failure, _)| (rel.as_str(), failure.as_deref()))
        .collect();
    let concrete: Vec<_> = outcomes
        .iter()
        .map(|(rel, _, failure)| (rel.as_str(), failure.as_deref()))
        .collect();

    let mut problems = Vec::new();
    let round_trips = sweep(
        "elaborated",
        "NOT_ROUND_TRIPPED",
        &elaborated,
        NOT_ROUND_TRIPPED,
        &mut problems,
    );
    let concrete_round_trips = sweep(
        "concrete",
        "NOT_CONCRETE_ROUND_TRIPPED",
        &concrete,
        NOT_CONCRETE_ROUND_TRIPPED,
        &mut problems,
    );
    if std::env::var_os("MOJITO_PARITY_ONLY").is_none() {
        if round_trips != ROUND_TRIPS {
            problems.push(format!(
                "elaborated round-trip coverage changed: {round_trips} of {} `assets/ok` fixtures, where `ROUND_TRIPS` is {ROUND_TRIPS}",
                outcomes.len()
            ));
        }
        if concrete_round_trips != CONCRETE_ROUND_TRIPS {
            problems.push(format!(
                "concrete round-trip coverage changed: {concrete_round_trips} of {} `assets/ok` fixtures, where `CONCRETE_ROUND_TRIPS` is {CONCRETE_ROUND_TRIPS}",
                outcomes.len()
            ));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Check one sweep's `outcomes` against the fixtures `listed` names, pushing
/// each fixture that fails unlisted and, unless the run is filtered, each
/// listed one that now round-trips. Returns the count that round-trip.
fn sweep(
    what: &str,
    list: &str,
    outcomes: &[(&str, Option<&str>)],
    listed: &[(&str, &str)],
    problems: &mut Vec<String>,
) -> usize {
    let is_listed = |rel: &str| listed.iter().any(|(name, _)| *name == stem(rel));
    let unexpected: Vec<_> = outcomes
        .iter()
        .filter_map(|&(rel, failure)| {
            let first = failure?.lines().next().unwrap_or_default();
            (!is_listed(rel)).then(|| format!("  {rel}: {first}"))
        })
        .collect();
    if !unexpected.is_empty() {
        problems.push(format!(
            "{} fixtures no longer round-trip through the dialects ({what}):\n{}",
            unexpected.len(),
            unexpected.join("\n")
        ));
    }
    if std::env::var_os("MOJITO_PARITY_ONLY").is_none() {
        let recovered: Vec<_> = listed
            .iter()
            .filter(|(name, _)| {
                outcomes
                    .iter()
                    .any(|(rel, failure)| stem(rel) == *name && failure.is_none())
            })
            .map(|(name, owner)| format!("  {name} ({owner})"))
            .collect();
        if !recovered.is_empty() {
            problems.push(format!(
                "these fixtures now round-trip ({what}); delete their `{list}` rows and bump the ratchet:\n{}",
                recovered.join("\n")
            ));
        }
    }
    outcomes
        .iter()
        .filter(|(_, failure)| failure.is_none())
        .count()
}

/// The round trip of `compiled`'s `elaborated_mir`, its imported package
/// resolved as the program links it.
fn round_trip_elaborated(compiled: &CompiledProgram) -> Result<(), String> {
    let program = compiled.elaborated_mir();
    let imported = program.declarations.imported.clone();
    round_trip(program, &|span| compiled.source_point(span), &|name| {
        imported.clone().filter(|_| name == STD_PACKAGE)
    })
    .map(drop)
    .map_err(|error| error.to_string())
}

/// The round trip of the program `mojito_pliron::compile` lowers from
/// `compiled`: its `concrete_mir` after `lower_memory`.
fn round_trip_lowered(compiled: &CompiledProgram) -> Result<(), String> {
    let concrete = compiled
        .concrete_mir()
        .map_err(|error| format!("does not elaborate: {error}"))?;
    let lowered = mojito::mir::lower_memory(concrete.program.clone())
        .map_err(|findings| format!("lower-memory: {}", findings.join("; ")))?;
    round_trip_concrete(&lowered, &|span| compiled.source_point(span))
        .map(drop)
        .map_err(|error| error.to_string())
}

fn stem(rel: &str) -> &str {
    Path::new(rel)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
}
