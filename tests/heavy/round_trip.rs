//! The corpus round trip through the dialects (`docs/notes/hlcf-dialect.md`,
//! decision 6): every `assets/ok` fixture's `elaborated_mir` imports into
//! the `hlcf`, `kgen`, `lit`, and `pop` dialects, verifies, exports, and
//! disassembles to the same text, its hash kept across a clone into a fresh
//! context. Only the fixtures [`NOT_ROUND_TRIPPED`] names may fail, each
//! owned by an open roadmap entry; the target is none.

use std::path::Path;

use mojito::Compiler;
use mojito::dialect::import::STD_PACKAGE;
use mojito::dialect::round_trip::round_trip;

use crate::support::{fixture_sources, parallel_map};

/// The `assets/ok` fixtures that do not round-trip, by file stem, each with
/// the open roadmap entry that owns its cause. A fixture that starts to
/// round-trip fails the sweep until its row is deleted and the ratchet
/// bumped.
const NOT_ROUND_TRIPPED: &[(&str, &str)] = &[
    // `inline-parametric` splices a dead `pop.bitcast` behind a builtin
    // condition no pre-elaboration pass folds, and its operand type fails
    // `pop.bitcast`'s rule.
    ("atomic_scalar_ops", "R2009"),
    // Does not compile: an explicitly applied struct's initializer raises its
    // own unsolved error binder.
    ("collection_fill_with_raising", "R3063"),
];

#[test]
fn the_corpus_round_trips_through_the_dialects() {
    let outcomes = parallel_map(fixture_sources("assets/ok"), |(rel, src)| {
        let failure = Compiler::default()
            .compile_source(&src, Path::new(&rel))
            .map_err(|error| format!("does not compile: {error}"))
            .and_then(|compiled| {
                let program = compiled.elaborated_mir();
                let imported = program.declarations.imported.clone();
                round_trip(program, &|span| compiled.source_point(span), &|name| {
                    imported.clone().filter(|_| name == STD_PACKAGE)
                })
                .map_err(|error| error.to_string())
            })
            .err();
        (rel, failure)
    });

    let stem = |rel: &str| {
        Path::new(rel)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_string()
    };
    let unexpected: Vec<_> = outcomes
        .iter()
        .filter_map(|(rel, failure)| {
            let failure = failure.as_ref()?;
            let name = stem(rel);
            let first = failure.lines().next().unwrap_or_default();
            (!NOT_ROUND_TRIPPED.iter().any(|(listed, _)| *listed == name))
                .then(|| format!("  {rel}: {first}"))
        })
        .collect();
    assert!(
        unexpected.is_empty(),
        "{} fixtures no longer round-trip through the dialects:\n{}",
        unexpected.len(),
        unexpected.join("\n")
    );

    let filtered = std::env::var_os("MOJITO_PARITY_ONLY").is_some();
    if filtered {
        return;
    }
    let recovered: Vec<_> = NOT_ROUND_TRIPPED
        .iter()
        .filter(|(listed, _)| {
            outcomes
                .iter()
                .any(|(rel, failure)| stem(rel) == *listed && failure.is_none())
        })
        .map(|(listed, owner)| format!("  {listed} ({owner})"))
        .collect();
    assert!(
        recovered.is_empty(),
        "these fixtures now round-trip; delete their `NOT_ROUND_TRIPPED` rows and bump the ratchet:\n{}",
        recovered.join("\n")
    );
    let round_trips = outcomes
        .iter()
        .filter(|(_, failure)| failure.is_none())
        .count();
    assert!(
        round_trips == 2073,
        "round-trip coverage changed: {round_trips} of {} `assets/ok` fixtures",
        outcomes.len()
    );
}
