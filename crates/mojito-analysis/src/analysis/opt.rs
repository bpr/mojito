//! The pass-test driver, after MLIR's `mlir-opt`: load a MIR artifact, run
//! named passes over its bodies in order, and verify the program after
//! each one, in every build.

use super::dead_symbols::erase_dead_functions;
use super::pre_elaboration::{Pass, pass_finding, run_program_call_graph_pass};
use mojito_mir::mir::MirProgram;
use mojito_mir::mir::symbol_liveness::called_functions;
use mojito_mir::mir::text::{ArtifactReport, load_artifact};
use std::fmt;

/// Why [`opt`] produced no program.
#[derive(Debug)]
pub enum OptError {
    /// The input did not parse or verify.
    Load(ArtifactReport),
    /// The program did not verify after the pass `pass`.
    Verify {
        pass: &'static str,
        findings: Vec<String>,
    },
}

impl fmt::Display for OptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Load(report) => {
                write!(formatter, "{report}")?;
                report
                    .diagnostics
                    .iter()
                    .try_for_each(|diagnostic| write!(formatter, "\n  {}", diagnostic.message))
            }
            Self::Verify { pass, findings } => write!(
                formatter,
                "MIR does not verify after pass `{pass}`: {}",
                findings.join("; ")
            ),
        }
    }
}

impl std::error::Error for OptError {}

/// Load the artifact `input` and run `passes` in order, verifying the
/// whole program after each pass, as lowered MIR once every body is
/// ([`mojito_mir::mir::MirFunction::is_lowered`]).
///
/// As in the pre-elaboration pipeline, a program pass runs over the
/// program, exporting nothing beyond its entry roots; a body pass over
/// every body but `__toplevel__`; and a call-graph pass over the same
/// bodies callees first, with no package to read callees from.
pub fn opt(
    input: &[u8],
    source_name: &str,
    passes: &[&'static Pass],
) -> Result<MirProgram, OptError> {
    let mut program = load_artifact(input, source_name)
        .map_err(OptError::Load)?
        .program;
    for pass in passes {
        match pass {
            Pass::Program(pass) => (pass.run)(&mut program, &[]),
            Pass::Bodies(pass) => {
                pass.apply(&mut program.functions, &program.declarations);
            }
            Pass::CallGraph(pass) => {
                let called = pass
                    .erases_dead
                    .then(|| called_functions(&program.functions));
                run_program_call_graph_pass(
                    pass,
                    &mut program.functions,
                    &mut program.declarations,
                    None,
                );
                if let Some(called) = called {
                    erase_dead_functions(&mut program, &called, &[]);
                }
            }
            Pass::Body(pass) => {
                let MirProgram {
                    functions,
                    declarations,
                    ..
                } = &mut program;
                for (name, function) in functions.iter_mut() {
                    if name != "__toplevel__" {
                        pass.apply(name, function, declarations);
                    }
                }
            }
        }
        let mut findings = std::mem::take(&mut program.invariant_errors);
        findings.extend(verify_form(&program));
        let findings: Vec<_> = findings
            .iter()
            .map(|finding| pass_finding(pass.name(), finding))
            .collect();
        if !findings.is_empty() {
            return Err(OptError::Verify {
                pass: pass.name(),
                findings,
            });
        }
    }
    Ok(program)
}

/// The findings of `program`: the lowered verifier's too when every body
/// is lowered.
fn verify_form(program: &MirProgram) -> Vec<String> {
    let mut findings = mojito_mir::mir::verify::verify(program);
    if program
        .functions
        .iter()
        .all(|(_, function)| function.is_lowered())
    {
        findings.extend(mojito_mir::mir::verify::verify_lowered(program));
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::{OptError, Pass, opt};
    use crate::analysis::BodyPass;
    use mojito_mir::mir::{MirDeclarations, MirFunction, MirInstr};

    /// A pass that drops every dropped slot twice.
    const DOUBLE_DROP: Pass = Pass::Body(BodyPass {
        name: "double-drop",
        run: double_drops,
    });

    fn double_drops(_: &str, function: &mut MirFunction, _: &MirDeclarations) -> bool {
        let block = &mut function.body;
        block.instrs = std::mem::take(&mut block.instrs)
            .into_iter()
            .flat_map(|instruction| match &instruction.instr {
                MirInstr::DropVar { .. } => vec![instruction.clone(), instruction],
                _ => vec![instruction],
            })
            .collect();
        true
    }

    #[test]
    fn a_pass_that_drops_an_ended_slot_fails_verification() {
        let input =
            include_bytes!("../../../../tests/mir_passes/elaborate-drops/already_elaborated.mir");
        let error = opt(input, "already_elaborated.mir", &[&DOUBLE_DROP])
            .expect_err("a doubled drop does not verify");
        let OptError::Verify { pass, findings } = error else {
            panic!("expected a verification failure after the pass, got {error}");
        };
        assert_eq!(pass, "double-drop");
        assert!(
            findings.iter().any(|finding| finding
                .contains("drop.var of slot $v1 ('b') that some path reaching it does not hold")),
            "{findings:?}"
        );
    }
}
