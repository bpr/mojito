//! The emitter's corpus sweep (stage W4 of
//! `docs/pliron-backend-pivot-plan.md`): every function each lowering unit
//! of every `assets/ok` and `assets/ownership_ok` program lowers to, and
//! the module initializer's, is emitted straight from the checked program,
//! the members the compiler synthesizes and the functions lifted for
//! defaults, compile-time expressions, and closures included, and each the
//! emitter builds exports to the MIR lowering's text. A body holding a
//! construct the emitter does not build yet is refused by its label and
//! counted. No lowered function goes unemitted but a closure storage's
//! ([`is_storage_member`]).
//!
//! [`EMITTED`] is the stage's ratchet: each W4 slice that builds more
//! raises it.

use std::collections::HashSet;
use std::path::Path;

use mojito::Compiler;
use mojito::dialect::export::export_body;
use mojito::dialect::pliron::context::Context;
use mojito::dialect::pliron::context::Ptr;
use mojito::dialect::pliron::operation::Operation;
use mojito::dialect::pliron::printable::Printable;
use mojito::dialect::types::ExportContext;
use mojito::emit::{EmitError, EmitInput, emit_module_initializer, emit_unit};
use mojito::mir::text::disassemble_functions;
use mojito::mir::{MirFunction, MirProgram};
use mojito::token::SourceSpan;

use crate::support::{fixture_sources, parallel_map};

/// The bodies the sweep emits identically, at least.
const EMITTED: usize = 16174;

/// What emitting one body gave.
enum Outcome {
    Same,
    Refused,
    /// The emitted body differs from the lowering's, or a step failed.
    Wrong(String),
}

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
    let wrong: Vec<&str> = outcomes
        .iter()
        .filter_map(|outcome| match outcome {
            Outcome::Wrong(message) => Some(message.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} bodies emit otherwise than they lower:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    let same = outcomes
        .iter()
        .filter(|outcome| matches!(outcome, Outcome::Same))
        .count();
    let refused = outcomes
        .iter()
        .filter(|outcome| matches!(outcome, Outcome::Refused))
        .count();
    assert!(
        same >= EMITTED,
        "{same} bodies emit as they lower ({refused} refused), fewer than {EMITTED}"
    );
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
            outcomes.push(outcome(rel, compiled, &ctx, (&name, body)));
            names.insert(name);
        }
    }
    let unemitted = compiled
        .mir()
        .functions
        .iter()
        .filter(|(name, _)| !names.contains(name) && !is_storage_member(name))
        .map(|(name, _)| Outcome::Wrong(format!("{rel} `{name}`: no unit emits it")));
    outcomes.extend(unemitted);
    outcomes
}

/// Whether the function `name` is a member of a closure's storage, or a
/// closure declared in one, which no walk emits yet.
fn is_storage_member(name: &str) -> bool {
    name.contains("$__storage")
}

/// Whether the body `name` emitted as `emitted` exports to the text MIR
/// lowers it to.
fn outcome(
    rel: &str,
    compiled: &mojito::CompiledProgram,
    ctx: &Context,
    (name, emitted): (&str, Result<Ptr<Operation>, EmitError>),
) -> Outcome {
    let text = |function: MirFunction| {
        disassemble_functions(&MirProgram {
            functions: vec![(name.to_string(), function)],
            declarations: compiled.declarations().clone(),
            invariant_errors: Vec::new(),
        })
        .map_err(|error| error.to_string())
    };
    let wrong = |what: String| Outcome::Wrong(format!("{rel} `{name}`: {what}"));
    let op = match emitted {
        Ok(op) => op,
        Err(EmitError::Refused { .. }) => return Outcome::Refused,
        Err(error) => return wrong(error.to_string()),
    };
    let Some((_, lowered)) = compiled
        .mir()
        .functions
        .iter()
        .find(|(lowered, _)| lowered == name)
    else {
        return wrong("is emitted, but MIR lowers no such body".to_string());
    };
    let function = match export_body(ctx, &ExportContext::default(), op) {
        Ok((_, function, _)) => function,
        Err(error) => return wrong(format!("does not export: {}", error.disp(ctx))),
    };
    match (text(function), text(lowered.clone())) {
        (Ok(emitted), Ok(lowered)) if emitted == lowered => Outcome::Same,
        (Ok(emitted), Ok(lowered)) => {
            let line = emitted
                .lines()
                .zip(lowered.lines())
                .find(|(emitted, lowered)| emitted != lowered)
                .map(|(emitted, lowered)| format!("`{emitted}` where `{lowered}`"))
                .unwrap_or_default();
            wrong(format!("differs: {line}"))
        }
        (emitted, lowered) => wrong(format!(
            "does not disassemble: {:?} {:?}",
            emitted.err(),
            lowered.err()
        )),
    }
}
