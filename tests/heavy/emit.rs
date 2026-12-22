//! The emitter's corpus sweep (stage W4 of
//! `docs/pliron-backend-pivot-plan.md`): each lowering unit's body the
//! emitter frames ([`unit_bodies`]: top-level `def`s, methods, trait
//! defaults and their wrappers) and the module initializer of every
//! `assets/ok` and `assets/ownership_ok` program is
//! emitted straight from the checked program, and each body the emitter
//! builds exports to the MIR lowering's text. A body holding a construct
//! the emitter does not build yet is refused by its label and counted.
//!
//! [`EMITTED`] is the stage's ratchet: each W4 slice that builds more
//! raises it.

use std::path::Path;

use mojito::Compiler;
use mojito::dialect::export::export_body;
use mojito::dialect::pliron::context::Context;
use mojito::dialect::pliron::printable::Printable;
use mojito::dialect::types::ExportContext;
use mojito::emit::{EmitError, EmitInput, emit_module_initializer, emit_unit, unit_bodies};
use mojito::mir::text::disassemble_functions;
use mojito::mir::{MODULE_INITIALIZER, MirFunction, MirProgram};
use mojito::token::SourceSpan;

use crate::support::{fixture_sources, parallel_map};

/// The bodies the sweep emits identically, at least.
const EMITTED: usize = 11920;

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

/// Emit each unit body and the module initializer of `compiled`.
fn emit_program(rel: &str, compiled: &mojito::CompiledProgram) -> Vec<Outcome> {
    let mir = compiled.mir();
    let text = |name: &str, function: MirFunction| {
        disassemble_functions(&MirProgram {
            functions: vec![(name.to_string(), function)],
            declarations: compiled.declarations().clone(),
            invariant_errors: Vec::new(),
        })
        .map_err(|error| error.to_string())
    };
    let mut bodies: Vec<(String, Option<_>)> = unit_bodies(compiled.checked())
        .into_iter()
        .map(|(name, unit)| (name, Some(unit)))
        .collect();
    bodies.push((MODULE_INITIALIZER.to_string(), None));
    let locate = |span: &SourceSpan| compiled.source_point(span);
    let input = EmitInput {
        checked: compiled.checked(),
        declarations: compiled.declarations(),
        locate: &locate,
    };
    bodies
        .into_iter()
        .filter_map(|(name, root)| {
            let (_, lowered) = mir.functions.iter().find(|(lowered, _)| *lowered == name)?;
            let mut ctx = Context::new();
            mojito::dialect::register(&mut ctx).expect("the dialects register");
            let emitted = match root {
                Some(unit) => emit_unit(&mut ctx, &input, unit),
                None => emit_module_initializer(&mut ctx, &input),
            };
            let wrong = |what: String| Some(Outcome::Wrong(format!("{rel} `{name}`: {what}")));
            let op = match emitted {
                Ok(op) => op,
                Err(EmitError::Refused { .. }) => return Some(Outcome::Refused),
                Err(error) => return wrong(error.to_string()),
            };
            let function = match export_body(&ctx, &ExportContext::default(), op) {
                Ok((_, function, _)) => function,
                Err(error) => return wrong(format!("does not export: {}", error.disp(&ctx))),
            };
            match (text(&name, function), text(&name, lowered.clone())) {
                (Ok(emitted), Ok(lowered)) if emitted == lowered => Some(Outcome::Same),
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
        })
        .collect()
}
