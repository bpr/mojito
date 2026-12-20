//! `CheckLifetimes` over a module keeping its bodies' slots.
//!
//! It is upstream's `LowerLIT/CheckLifetimes.cpp`, its
//! `UninitializedValueScan` over `hlcf` and `lit`, which MIR's
//! `mojito_analysis` ownership check is the oracle of.
//!
//! The check reads a `kgen.generator` module the parametric import made
//! ([`crate::import::import_parametric_program`]) before drop elaboration.
//! It walks each body forward through its regions ([`region_walk`]),
//! carrying each slot's move/init place tree
//! ([`mojito_mir::mir::move_lattice`]), and reports the first use of a
//! moved place, the first hole a whole destruction or an exit would
//! destroy, and the first reference parameter left moved on a way out,
//! with MIR's words at MIR's span ([`moves`]). The language's rules stay
//! in the scan, never in an op's verifier.
//!
//! The interior-origin half of the scan and the loan check still run on
//! MIR, after this one, function by function.

use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::value::Value;

use mojito_common::error::OwnershipError;
use mojito_mir::mir::{Const, MirDeclarations, Signature};

use crate::fold::FoldAdaptor;
use crate::kgen::ops::{GeneratorOp, Signature as GeneratorSignature};
use crate::transforms::callees::Callees;
use crate::transforms::lower_lit_types::module_functions;
use crate::transforms::trivial_types::TrivialTypes;

mod facts;
mod moves;
pub(crate) mod region_walk;

/// The function whose body is a module's statements, which the
/// module-scope refill check reads.
pub const MODULE_INITIALIZER: &str = "__toplevel__";

/// The check of initialization and moves over the bodies of one program,
/// whose declarations it reads.
pub struct LifetimeCheck {
    types: TrivialTypes,
    callees: Callees,
}

impl LifetimeCheck {
    /// The check of the bodies `declarations` declares.
    pub fn new(declarations: &MirDeclarations) -> Self {
        Self {
            types: TrivialTypes::new(declarations.clone()),
            callees: Callees::default(),
        }
    }

    /// Check the generator `function`: its moves, and for the module
    /// initializer its module-scope refills.
    ///
    /// The outer error is a shape the check cannot read; the inner one is
    /// the language's verdict.
    ///
    /// # Errors
    ///
    /// A body whose places, slots, or terminators the check does not read.
    pub fn check_function(
        &self,
        ctx: &Context,
        function: Ptr<Operation>,
    ) -> Result<std::result::Result<(), OwnershipError>> {
        let constants = |_: &Context, _: Value| -> Option<Const> { None };
        let adaptor = FoldAdaptor::new(&self.types, &self.callees, &constants);
        let reader = facts::Reader {
            types: &self.types,
            adaptor: &adaptor,
        };
        let symbol = GeneratorSignature::of(ctx, function)?.symbol;
        let declarations = self.types.declarations();
        let signature = declarations.signature(&symbol);
        let body = facts::MoveFacts::of(ctx, function, signature, &reader, false)?;
        if let Err(error) = moves::check_moves(ctx, &body) {
            return Ok(Err(error));
        }
        if symbol != MODULE_INITIALIZER {
            return Ok(Ok(()));
        }
        let undeclared = Signature::undeclared();
        let body = facts::MoveFacts::of(ctx, function, undeclared, &reader, true)?;
        Ok(moves::check_module_scope_refills(ctx, &body))
    }
}

/// Check every generator of `module`, in its order, against
/// `declarations`: the first violation.
///
/// # Errors
///
/// As [`LifetimeCheck::check_function`].
pub fn check_module(
    ctx: &Context,
    module: ModuleOp,
    declarations: &MirDeclarations,
) -> Result<std::result::Result<(), OwnershipError>> {
    let check = LifetimeCheck::new(declarations);
    for function in module_functions(ctx, module) {
        if !Operation::is_op::<GeneratorOp>(function, ctx) {
            continue;
        }
        if let Err(error) = check.check_function(ctx, function)? {
            return Ok(Err(error));
        }
    }
    Ok(Ok(()))
}

#[cfg(test)]
mod tests;
