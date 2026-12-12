//! Upstream HLCF's ops (`HLCFOps.td`). `hlcf.return` ends a generator's
//! body; the structured region ops and their terminators are R3049's.

use pliron::builtin::op_interfaces::{IsTerminatorInterface, NResultsInterface};
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::pliron_op;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::value::Value;
use pliron::verify_err;

use crate::kgen::ops::GeneratorOp;

/// `hlcf.return`: the values a `kgen.generator` returns.
///
/// It takes MIR's `return`'s one optional value. Upstream's takes one
/// operand per result of the enclosing generator or region. Its operand's
/// type is not compared with the generator's result, as MIR's verifier
/// compares the two by `types_compatible`, not by identity.
#[pliron_op(
    name = "hlcf.return",
    format = "operands(CharSpace(`,`))",
    interfaces = [IsTerminatorInterface, NResultsInterface<0>],
)]
pub struct ReturnOp;

impl ReturnOp {
    /// A return of `value`, or of nothing.
    pub fn new(ctx: &mut Context, value: Option<Value>) -> Self {
        Operation::new_op::<Self>(ctx, vec![], value.into_iter().collect(), vec![], 0)
    }

    /// The value returned, if any.
    pub fn value(&self, ctx: &Context) -> Option<Value> {
        self.get_operation().deref(ctx).operands().next()
    }
}

impl Verify for ReturnOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        let op = self.get_operation();
        if op.deref(ctx).get_num_operands() > 1 {
            return verify_err!(self.loc(ctx), "`hlcf.return` returns at most one value");
        }
        let mut parent = op.deref(ctx).get_parent_op(ctx);
        while let Some(ancestor) = parent {
            if Operation::get_op::<GeneratorOp>(ancestor, ctx).is_some() {
                return Ok(());
            }
            parent = ancestor.deref(ctx).get_parent_op(ctx);
        }
        verify_err!(
            self.loc(ctx),
            "`hlcf.return` sits beneath a `kgen.generator`"
        )
    }
}
