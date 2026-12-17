//! The passes over the concrete program's `kgen.func` ops, upstream's
//! `Mojo/lib/Transforms`, as Pliron passes on its `builtin.module`.
//!
//! Each takes the place of the MIR pass of its name, and gives the module
//! importing that pass's output gives: `tests/mir_pass_test.rs` runs the
//! MIR pass's golden cases through it ([`pass_named`]). The lowering
//! through the dialects runs them between the import and
//! `LowerToLLVMPipeline` (`docs/notes/dialect-lowering.md`).

pub mod dead_argument_elimination;
pub mod eliminate_dead_symbols;
pub mod resolve_source_locations;

mod symbol_uses;

use pliron::pass::Pass;

use dead_argument_elimination::DeadArgumentEliminationPass;
use eliminate_dead_symbols::EliminateDeadSymbolsPass;

/// A pass over a program's module, under the name `mojito opt --pass` gives
/// the MIR pass it stands for.
pub struct RegisteredPass {
    pub name: &'static str,
    /// The pass over a module exporting the given symbols beside its entry
    /// roots.
    pub build: fn(&[String]) -> Box<dyn Pass>,
}

/// The pass registered under `name`, as `mojito_analysis`'s `pass_named`
/// answers a MIR pass.
pub fn pass_named(name: &str) -> Option<&'static RegisteredPass> {
    REGISTERED.iter().find(|pass| pass.name == name)
}

/// Every registered pass's name.
pub fn pass_names() -> impl Iterator<Item = &'static str> {
    REGISTERED.iter().map(|pass| pass.name)
}

/// Upstream spells both of `eliminate-dead-symbols`' runs alike; the name
/// here says which of the two MIR registers it is.
const REGISTERED: &[RegisteredPass] = &[
    RegisteredPass {
        name: dead_argument_elimination::PASS_NAME,
        build: |exports| Box::new(DeadArgumentEliminationPass::new(exports)),
    },
    RegisteredPass {
        name: "eliminate-dead-concrete-symbols",
        build: |exports| Box::new(EliminateDeadSymbolsPass::new(exports)),
    },
];
