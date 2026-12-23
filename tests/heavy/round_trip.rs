//! The corpus round trips through the dialects (`docs/notes/hlcf-dialect.md`,
//! decision 6), two sweeps over one compile of each `assets/ok` fixture.
//! Each round trip imports into the `hlcf`, `kgen`, `lit`, and `pop`
//! dialects, verifies, exports, and disassembles to the same text, its hash
//! kept across a clone into a fresh context.
//!
//! - The generator sweep round-trips the fixture's `lit_lowered_mir`, the
//!   shadow point where the pre-elaboration pipeline imports it. Only
//!   the fixtures [`NOT_ROUND_TRIPPED`] names may fail.
//! - The concrete sweep takes the module of `kgen.func` ops the lowering
//!   through the dialects reads, the elaborator's
//!   (`CompiledProgram::elaborate_generators`): it verifies, and the
//!   program it exports, admitted as concrete and through
//!   `lower_memory`, round-trips (`round_trip_concrete`). Only the fixtures
//!   [`NOT_CONCRETE_ROUND_TRIPPED`] names may fail.
//!
//! Each listed fixture is owned by an open roadmap entry; the target is
//! none. `scripts/check-parity-manifest` checks that each list and its
//! ratchet sum to the folder's fixtures.

use std::path::Path;

use mojito::dialect::import::STD_PACKAGE;
use mojito::dialect::pliron::context::Context;
use mojito::dialect::pliron::op::Op;
use mojito::dialect::pliron::operation::verify_operation;
use mojito::dialect::pliron::printable::Printable;
use mojito::dialect::round_trip::{round_trip, round_trip_concrete};
use mojito::dialect::types::ExportContext;
use mojito::mir::ConcreteMir;
use mojito::native::elaborate::concrete_program;
use mojito::param_expr::ParamContext;
use mojito::{CompiledProgram, Compiler};

use crate::support::{fixture_sources, parallel_map};

/// The `assets/ok` fixtures whose `lit_lowered_mir` does not round-trip, by
/// file stem, each with the open roadmap entry that owns its cause. A
/// fixture that starts to round-trip fails the sweep until its row is
/// deleted and the ratchet bumped.
const NOT_ROUND_TRIPPED: &[(&str, &str)] = &[];

/// The `assets/ok` fixtures whose `lit_lowered_mir` round-trips: the folder
/// less [`NOT_ROUND_TRIPPED`]. A new fixture bumps it.
const ROUND_TRIPS: usize = 2104;

/// The `assets/ok` fixtures whose lowered concrete program round-trips:
/// the folder less [`NOT_CONCRETE_ROUND_TRIPPED`]. A new fixture bumps it,
/// or lists itself there with its owner.
const CONCRETE_ROUND_TRIPS: usize = 2101;

/// The `assets/ok` fixtures whose lowered concrete program does not
/// round-trip, or that do not elaborate, by file stem, each with the open
/// roadmap entry that owns its cause, as [`NOT_ROUND_TRIPPED`] lists them.
const NOT_CONCRETE_ROUND_TRIPPED: &[(&str, &str)] = &[
    ("iterator_bounds", "R3204"),
    ("list_from_iterable", "R3204"),
    ("span_mutable_converts_to_immutable_view", "R3205"),
];

#[test]
fn the_corpus_round_trips_through_the_dialects() {
    let outcomes = parallel_map(
        fixture_sources("assets/ok"),
        |(rel, src)| match Compiler::default().compile_source(&src, Path::new(&rel)) {
            Ok(compiled) => {
                let generators = round_trip_shadow_point(&compiled).err();
                let concrete = round_trip_lowered(&compiled).err();
                (rel, generators, concrete)
            }
            Err(error) => {
                let failure = Some(format!("does not compile: {error}"));
                (rel, failure.clone(), failure)
            }
        },
    );
    let generators: Vec<_> = outcomes
        .iter()
        .map(|(rel, failure, _)| (rel.as_str(), failure.as_deref()))
        .collect();
    let concrete: Vec<_> = outcomes
        .iter()
        .map(|(rel, _, failure)| (rel.as_str(), failure.as_deref()))
        .collect();

    let mut problems = Vec::new();
    let round_trips = sweep(
        "generators",
        "NOT_ROUND_TRIPPED",
        &generators,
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

/// The round trip of `compiled`'s `lit_lowered_mir`, its imported package
/// resolved as the program links it.
fn round_trip_shadow_point(compiled: &CompiledProgram) -> Result<(), String> {
    let program = compiled.lit_lowered_mir();
    let imported = program.declarations.imported.clone();
    round_trip(program, &|span| compiled.source_point(span), &|name| {
        imported.clone().filter(|_| name == STD_PACKAGE)
    })
    .map(drop)
    .map_err(|error| error.to_string())
}

/// The elaborator's module of `compiled`, which the lowering through the
/// dialects reads, verified, and the round trip of the program it exports.
fn round_trip_lowered(compiled: &CompiledProgram) -> Result<(), String> {
    let mut ctx = Context::new();
    mojito::dialect::register(&mut ctx).map_err(|error| error.to_string())?;
    let elaborated = compiled
        .elaborate_generators(&mut ctx)
        .map_err(|error| format!("does not elaborate: {error}"))?;
    let module = elaborated.module;
    verify_operation(module.get_operation(), &ctx).map_err(|error| {
        let reason = error.disp(&ctx).to_string().replace('\n', " ");
        format!("does not verify: {reason}")
    })?;
    let program = concrete_program(&ctx, &ExportContext::from(ParamContext::new()), module)
        .map_err(|error| error.to_string())?;
    let concrete = ConcreteMir::verified(program)
        .map_err(|findings| format!("is not concrete: {}", findings.join("; ")))?;
    let lowered = mojito::mir::lower_memory(concrete)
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
