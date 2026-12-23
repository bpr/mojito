//! The emitter's corpus sweep (stage W4 of
//! `docs/pliron-backend-pivot-plan.md`): each lowering unit's body the
//! emitter frames ([`unit_bodies`]: top-level `def`s, methods, trait
//! defaults and their wrappers) and the module initializer of every
//! `assets/ok` and `assets/ownership_ok` program is
//! emitted straight from the checked program, with the lifted body of
//! each closure its walk emits, and each body the emitter builds exports
//! to the MIR lowering's text. A body holding a construct
//! the emitter does not build yet is refused by its label and counted.
//!
//! [`EMITTED`] is the stage's ratchet: each W4 slice that builds more
//! raises it.

use std::path::Path;

use mojito::Compiler;
use mojito::dialect::export::export_body;
use mojito::dialect::pliron::context::Context;
use mojito::dialect::pliron::context::Ptr;
use mojito::dialect::pliron::operation::Operation;
use mojito::dialect::pliron::printable::Printable;
use mojito::dialect::types::ExportContext;
use mojito::emit::{
    EmitError, EmitInput, emit_module_initializer_with_closures, emit_unit_with_closures,
    unit_bodies,
};
use mojito::mir::text::disassemble_functions;
use mojito::mir::{MODULE_INITIALIZER, MirFunction, MirProgram};
use mojito::token::SourceSpan;

use crate::support::{fixture_sources, parallel_map};

/// The bodies the sweep emits identically, at least.
const EMITTED: usize = 13082;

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

/// Emit each unit body and the module initializer of `compiled`, and
/// each closure their walks emit.
fn emit_program(rel: &str, compiled: &mojito::CompiledProgram) -> Vec<Outcome> {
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
    let mut outcomes = Vec::new();
    for (name, root) in bodies {
        if !compiled
            .mir()
            .functions
            .iter()
            .any(|(lowered, _)| *lowered == name)
        {
            continue;
        }
        let mut ctx = Context::new();
        mojito::dialect::register(&mut ctx).expect("the dialects register");
        let emitted = match root {
            Some(unit) => emit_unit_with_closures(&mut ctx, &input, unit),
            None => emit_module_initializer_with_closures(&mut ctx, &input),
        };
        outcomes.push(outcome(rel, compiled, &ctx, (&name, emitted.body)));
        for (closure, body) in emitted.closures {
            outcomes.push(outcome(rel, compiled, &ctx, (&closure, body)));
        }
    }
    outcomes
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
