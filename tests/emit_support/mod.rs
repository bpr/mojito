//! The emitter's oracle, shared by its two sweeps: the library's in
//! `tests/emit_test.rs` and the corpus's in `tests/heavy/emit.rs`. Each
//! function a lowering unit lowers to is emitted straight from its checked
//! program, and each the emitter builds exports to the MIR lowering's text.
//! A body holding a construct the emitter does not build yet is refused by
//! its label and counted. No lowered function goes unemitted but those of a
//! closure's storage ([`Lowered::is_of_storage`]).

use std::collections::{BTreeMap, HashSet};

use mojito::dialect::export::export_body;
use mojito::dialect::pliron::context::{Context, Ptr};
use mojito::dialect::pliron::operation::Operation;
use mojito::dialect::pliron::printable::Printable;
use mojito::dialect::types::ExportContext;
use mojito::emit::EmitError;
use mojito::mir::text::disassemble_functions;
use mojito::mir::{MirDeclarations, MirFunction, MirProgram};
use mojito::symbol::{LiftedOwner, lifted_owner};

/// What emitting one body gave.
pub enum Outcome {
    Same,
    /// Refused, by the label of the construct.
    Refused(String),
    /// The emitted body differs from the lowering's, or a step failed.
    Wrong(String),
}

/// What the MIR lowering makes of the units a sweep emits.
pub struct Lowered<'a> {
    /// Where the units are from, for a message.
    pub origin: &'a str,
    pub functions: &'a [(String, MirFunction)],
    pub declarations: &'a MirDeclarations,
}

impl Lowered<'_> {
    /// Whether the body `name` emitted as `emitted` exports to the text MIR
    /// lowers it to.
    pub fn outcome(
        &self,
        ctx: &Context,
        name: &str,
        emitted: Result<Ptr<Operation>, EmitError>,
    ) -> Outcome {
        let text = |function: MirFunction| {
            disassemble_functions(&MirProgram {
                functions: vec![(name.to_string(), function)],
                declarations: self.declarations.clone(),
                invariant_errors: Vec::new(),
            })
            .map_err(|error| error.to_string())
        };
        let op = match emitted {
            Ok(op) => op,
            Err(EmitError::Refused { construct, .. }) => return Outcome::Refused(construct),
            Err(error) => return self.wrong(name, &error.to_string()),
        };
        let Some((_, lowered)) = self.functions.iter().find(|(lowered, _)| lowered == name) else {
            return self.wrong(name, "is emitted, but MIR lowers no such body");
        };
        let function = match export_body(ctx, &ExportContext::default(), op) {
            Ok((_, function, _)) => function,
            Err(error) => {
                return self.wrong(name, &format!("does not export: {}", error.disp(ctx)));
            }
        };
        match (text(function), text(lowered.clone())) {
            (Ok(emitted), Ok(lowered)) if emitted == lowered => Outcome::Same,
            (Ok(emitted), Ok(lowered)) => {
                let line = emitted
                    .lines()
                    .zip(lowered.lines())
                    .find(|(emitted, lowered)| emitted != lowered)
                    .map_or_else(String::new, |(emitted, lowered)| {
                        format!("`{emitted}` where `{lowered}`")
                    });
                self.wrong(name, &format!("differs: {line}"))
            }
            (emitted, lowered) => self.wrong(
                name,
                &format!(
                    "does not disassemble: {:?} {:?}",
                    emitted.err(),
                    lowered.err()
                ),
            ),
        }
    }

    /// Each lowered function missing from `emitted`, but those no walk
    /// emits yet.
    pub fn unemitted(&self, emitted: &HashSet<String>) -> impl Iterator<Item = Outcome> {
        self.functions
            .iter()
            .filter(|(name, _)| !emitted.contains(name) && !self.is_of_storage(name))
            .map(|(name, _)| self.wrong(name, "no unit emits it"))
    }

    /// Whether the function `name` is a member of a closure's storage, a
    /// closure declared in one, or a function lifted from the body of
    /// either, which is numbered within the function declaring the closure.
    /// No walk emits these until R3449.
    fn is_of_storage(&self, name: &str) -> bool {
        let is_member = |name: &str| name.contains("$__storage");
        is_member(name)
            || matches!(lifted_owner(name), Some(LiftedOwner::Numbered(owner))
            if self.functions.iter().any(|(member, _)| {
                is_member(member)
                    && member
                        .strip_prefix(owner)
                        .is_some_and(|rest| rest.starts_with('$'))
            }))
    }

    fn wrong(&self, name: &str, what: &str) -> Outcome {
        Outcome::Wrong(format!("{} `{name}`: {what}", self.origin))
    }
}

/// No body of `outcomes` is wrong, and at least `ratchet` emit as they
/// lower. The refusals print by label, most first (`--no-capture`).
pub fn assert_emitted(outcomes: &[Outcome], ratchet: usize) {
    let mut same = 0;
    let mut refused: BTreeMap<&str, usize> = BTreeMap::new();
    let mut wrong = Vec::new();
    for outcome in outcomes {
        match outcome {
            Outcome::Same => same += 1,
            Outcome::Refused(label) => *refused.entry(label).or_default() += 1,
            Outcome::Wrong(message) => wrong.push(message.as_str()),
        }
    }
    let total: usize = refused.values().sum();
    let mut labels: Vec<_> = refused.into_iter().collect();
    labels.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
    eprintln!("{same} bodies emit as they lower, {total} are refused:");
    for (label, count) in labels {
        eprintln!("{count:6} {label}");
    }
    assert!(
        wrong.is_empty(),
        "{} bodies emit otherwise than they lower:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert!(
        same >= ratchet,
        "{same} bodies emit as they lower ({total} refused), fewer than {ratchet}"
    );
}
