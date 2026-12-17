//! The passes over the concrete program's `kgen.func` ops, upstream's
//! `Mojo/lib/Transforms` and the MLIR passes its pipelines name, as Pliron
//! passes on its `builtin.module`.
//!
//! Each takes the place of the MIR pass of its name, and gives the module
//! importing that pass's output gives: `tests/mir_pass_test.rs` runs the
//! MIR pass's golden cases through it ([`pass_named`]). The lowering
//! through the dialects runs them between the import and
//! `LowerToLLVMPipeline` (`docs/notes/dialect-lowering.md`).
//!
//! A pass upstream nests on a function runs on each `kgen.generator` and
//! `kgen.func` alike ([`on_each_function`]).

pub mod callees;
pub mod canonicalize;
pub mod cse;
pub mod dead_argument_elimination;
pub mod eliminate_dead_symbols;
pub mod trivial_types;

mod symbol_uses;

use pliron::context::{Context, Ptr};
use pliron::op::op_impls;
use pliron::operation::Operation;
use pliron::pass::{Guard, GuardedPass, NestedOpsPass, Pass};

use mojito_mir::mir::MODULE_INITIALIZER;

use crate::kgen::ops::{FunctionLikeInterface, Signature};

use canonicalize::CanonicalizePass;
use cse::CsePass;
use dead_argument_elimination::DeadArgumentEliminationPass;
use eliminate_dead_symbols::EliminateDeadSymbolsPass;

/// A pass over a program's module, under the name `mojito opt --pass` gives
/// the MIR pass it stands for.
pub struct RegisteredPass {
    pub name: &'static str,
    /// The pass over a module exporting the given symbols beside its entry
    /// roots.
    pub build: fn(&[String]) -> Box<dyn Pass>,
    /// Whether the pass runs over a module's `kgen.generator`s as it does
    /// over its `kgen.func`s, as one upstream nests on both does.
    pub generators: bool,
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

/// `pass` run on each `kgen.generator` and `kgen.func` of a module, as
/// upstream's pipelines nest one on either (`addNestedPass`).
///
/// The module initializer is left as it is, as no MIR pass rewrites one: the
/// VM reads its variables once the program ends.
pub fn on_each_function(pass: impl Pass + 'static) -> NestedOpsPass {
    NestedOpsPass::new(GuardedPass::new(OptimizedFunction, pass))
}

/// Allows the functions [`on_each_function`] runs a pass on.
struct OptimizedFunction;

impl Guard for OptimizedFunction {
    fn is_allowed(&self, op: Ptr<Operation>, ctx: &Context) -> bool {
        op_impls::<dyn FunctionLikeInterface>(&*Operation::get_op_dyn(op, ctx))
            && Signature::of(ctx, op).is_ok_and(|signature| signature.symbol != MODULE_INITIALIZER)
    }
}

/// Upstream spells both of `eliminate-dead-symbols`' runs alike; the name
/// here says which of the two MIR registers it is.
const REGISTERED: &[RegisteredPass] = &[
    RegisteredPass {
        name: canonicalize::PASS_NAME,
        build: |_| Box::new(on_each_function(CanonicalizePass)),
        generators: true,
    },
    RegisteredPass {
        name: cse::PASS_NAME,
        build: |_| Box::new(on_each_function(CsePass)),
        generators: true,
    },
    RegisteredPass {
        name: dead_argument_elimination::PASS_NAME,
        build: |exports| Box::new(DeadArgumentEliminationPass::new(exports)),
        generators: false,
    },
    RegisteredPass {
        name: "eliminate-dead-concrete-symbols",
        build: |exports| Box::new(EliminateDeadSymbolsPass::new(exports)),
        generators: false,
    },
];
