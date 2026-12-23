//! The emitter's corpus sweep (stage W4 of
//! `docs/pliron-backend-pivot-plan.md`): every function each lowering unit
//! of every `assets/ok` and `assets/ownership_ok` program lowers to, and
//! the module initializer's, is emitted straight from the checked program,
//! the members the compiler synthesizes and the functions lifted for
//! defaults, compile-time expressions, and closures included, and compared
//! with the MIR lowering (`tests/emit_support`). The library's sweep is
//! `library_bodies_emit_as_they_lower` in `tests/emit_test.rs`.
//!
//! [`EMITTED`] is the stage's ratchet: each W4 slice that builds more
//! raises it.

use std::collections::HashSet;
use std::path::Path;

use mojito::Compiler;
use mojito::dialect::pliron::context::Context;
use mojito::emit::{EmitInput, emit_module_initializer, emit_unit};
use mojito::token::SourceSpan;

use crate::emit_support::{Lowered, Outcome, assert_emitted};
use crate::support::{fixture_sources, parallel_map};

/// The bodies the sweep emits identically, at least.
const EMITTED: usize = 18010;

#[test]
fn emitted_bodies_export_to_the_lowering_text() {
    let mut sources = fixture_sources("assets/ok");
    sources.extend(fixture_sources("assets/ownership_ok"));
    let outcomes: Vec<Vec<Outcome>> = parallel_map(sources, |(rel, src)| {
        Compiler::default()
            .compile_source(&src, Path::new(&rel))
            .map_or_else(|_| Vec::new(), |compiled| emit_program(&rel, &compiled))
    });
    let outcomes: Vec<Outcome> = outcomes.into_iter().flatten().collect();
    assert_emitted(&outcomes, EMITTED);
}

/// Emit every function of `compiled`'s lowering units and its module
/// initializer, and check that they are all it lowers to.
fn emit_program(rel: &str, compiled: &mojito::CompiledProgram) -> Vec<Outcome> {
    let locate = |span: &SourceSpan| compiled.source_point(span);
    let input = EmitInput {
        checked: compiled.checked(),
        declarations: compiled.declarations(),
        locate: &locate,
    };
    let lowered = Lowered {
        origin: rel,
        functions: &compiled.mir().functions,
        declarations: compiled.declarations(),
    };
    let mut outcomes = Vec::new();
    let mut names = HashSet::new();
    let units = compiled.checked().lowering_units();
    for unit in units.into_iter().map(Some).chain([None]) {
        let mut ctx = Context::new();
        mojito::dialect::register(&mut ctx).expect("the dialects register");
        let functions = match unit {
            Some(unit) => emit_unit(&mut ctx, &input, unit),
            None => emit_module_initializer(&mut ctx, &input),
        };
        for (name, body) in functions {
            outcomes.push(lowered.outcome(&mut ctx, &name, body));
            names.insert(name);
        }
    }
    outcomes.extend(lowered.unemitted(&names));
    outcomes
}
