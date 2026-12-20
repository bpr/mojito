//! The passes that run on MIR, after MLIR's registered passes: drop
//! elaboration and `lower-lit` with its memory half, `lower-memory`.
//!
//! Every pass after `lower-lit` runs on the dialects
//! (`mojito_dialect::transforms`), which hold the pre-elaboration pipeline
//! over a program's `kgen.generator` ops and the concrete pipeline over the
//! elaborator's `kgen.func` ops. A package body's drops are inserted and its
//! memory lowered here ([`finish_package_drops`]) before the dialects'
//! pipeline finishes it.

use super::elaborate_drops_function;
use super::lower_lit::{LOWER_LIT, LOWER_MEMORY, lower_lit_function};
use mojito_mir::mir::{MirDeclarations, MirFunction, retire_unnamed_registers};

/// One pass over a body.
pub struct BodyPass {
    /// The pass's name, as the verifier's findings after it spell it.
    pub name: &'static str,
    /// Rewrite the body, and say whether it changed: `false` is MLIR's
    /// `markAllAnalysesPreserved`, so a caller need not verify the body
    /// again.
    pub run: fn(&str, &mut MirFunction, &MirDeclarations) -> bool,
}

impl BodyPass {
    /// Run the pass over the body `name`, and say whether it changed. A
    /// changed body loses the types and spans of the registers the pass
    /// erased ([`retire_unnamed_registers`]), as MLIR erases them with
    /// the op.
    pub fn apply(
        &self,
        name: &str,
        function: &mut MirFunction,
        declarations: &MirDeclarations,
    ) -> bool {
        let changed = (self.run)(name, function, declarations);
        if changed {
            retire_unnamed_registers(function);
        }
        changed
    }
}

/// One pass over every body of a program at once, which removes none.
///
/// It reads every body before it rewrites any, as upstream's `LowerLIT`
/// rewrites its module: `lower-memory` reads each callee's parameter
/// bindings before it lowers a call.
pub struct BodiesPass {
    /// The pass's name, as the verifier's findings after it spell it.
    pub name: &'static str,
    /// Rewrite the bodies, and return the index of each body changed,
    /// ascending.
    pub run: BodiesRewrite,
}

impl BodiesPass {
    /// Run the pass over `functions`, and return the index of each body
    /// changed, ascending, each having lost the types and spans of the
    /// registers the pass erased, as [`BodyPass::apply`] retires them.
    pub fn apply(
        &self,
        functions: &mut [(String, MirFunction)],
        declarations: &MirDeclarations,
    ) -> Vec<usize> {
        let changed = (self.run)(functions, declarations);
        for &row in &changed {
            retire_unnamed_registers(&mut functions[row].1);
        }
        changed
    }
}

/// A [`BodiesPass`]'s rewrite of a program's named bodies, given its
/// declarations.
pub type BodiesRewrite = fn(&mut [(String, MirFunction)], &MirDeclarations) -> Vec<usize>;

/// A registered pass, by the unit it rewrites.
pub enum Pass {
    Bodies(BodiesPass),
    Body(BodyPass),
}

impl Pass {
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Bodies(pass) => pass.name,
            Self::Body(pass) => pass.name,
        }
    }
}

/// Drop elaboration as a named pass, so a pass test can run it over MIR
/// text whose drops are not yet inserted. Its output is structured, as
/// `lower-lit` reads it.
pub const ELABORATE_DROPS: BodyPass = BodyPass {
    name: "elaborate-drops",
    run: |name, function, declarations| {
        *function = elaborate_drops_function(name, std::mem::take(function), declarations);
        true
    },
};

/// The pass registered under `name`.
pub fn pass_named(name: &str) -> Option<&'static Pass> {
    REGISTERED.iter().find(|pass| pass.name() == name)
}

/// Every registered pass's name.
pub fn pass_names() -> impl Iterator<Item = &'static str> {
    REGISTERED.iter().map(Pass::name)
}

/// The package seam's drops hook: a lowered body's drops inserted, then
/// `lower-lit`, which erases its lifetime-only markers and lowers its
/// memory.
///
/// It runs [`elaborate_drops_function`], then [`lower_lit_function`], as
/// the program seam lowers its bodies before the pipeline, so the
/// dialects' pipeline runs on stack allocations, loads, and stores, as
/// upstream's runs after `LowerLIT`; the pipeline and
/// `PackageBodies::on_cycle`'s walk both read the body it makes.
pub fn finish_package_drops(
    name: &str,
    function: MirFunction,
    declarations: &MirDeclarations,
) -> MirFunction {
    let mut function = elaborate_drops_function(name, function, declarations);
    lower_lit_function(name, &mut function, declarations);
    function
}

/// A verifier finding after the pass `pass` ran, naming the pass.
pub(super) fn pass_finding(pass: &str, finding: &str) -> String {
    format!("after pass `{pass}`: {finding}")
}

/// Every registered pass.
const REGISTERED: &[Pass] = &[
    Pass::Body(ELABORATE_DROPS),
    Pass::Bodies(LOWER_LIT),
    Pass::Bodies(LOWER_MEMORY),
];

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_mir::mir::call_graph::followed_callees;

    #[test]
    fn every_registered_pass_resolves_by_a_unique_name() {
        let names: Vec<_> = pass_names().collect();
        let unique: std::collections::BTreeSet<_> = names.iter().collect();
        assert_eq!(unique.len(), names.len(), "{names:?}");
        for name in names {
            assert_eq!(pass_named(name).map(Pass::name), Some(name));
        }
        assert!(pass_named("elaborate-drops").is_some());
        assert!(pass_named("lower-lit").is_some());
        assert!(pass_named("lower-memory").is_some());
        assert!(pass_named("canonicalize").is_none());
    }

    #[test]
    fn a_package_cycle_walk_follows_the_destructor_a_drop_runs() {
        let input = include_bytes!(
            "../../../../tests/mir_passes/elaborate-drops/destructor_closes_cycle.mir"
        );
        let program = mojito_mir::mir::text::load_artifact(input, "destructor_closes_cycle.mir")
            .expect("the case loads")
            .program;
        let declarations = &program.declarations;
        let lowered = |name: &str| {
            program
                .functions
                .iter()
                .find(|(function, _)| function == name)
                .map(|(_, function)| function.clone())
                .expect("the case holds the function")
        };
        let callees = |name: &str, function: &MirFunction| {
            followed_callees(name, function, declarations, |_| true)
        };
        // `touch`'s lowered body names no destructor: its drop of `s` does.
        assert!(!callees("touch", &lowered("touch")).contains(&"S.__deinit__".to_string()));
        let dropped = finish_package_drops("touch", lowered("touch"), declarations);
        assert!(callees("touch", &dropped).contains(&"S.__deinit__".to_string()));
        let destructor =
            finish_package_drops("S.__deinit__", lowered("S.__deinit__"), declarations);
        assert!(callees("S.__deinit__", &destructor).contains(&"touch".to_string()));
    }
}
