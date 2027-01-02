//! The gap of a conversion between passes: `mojito.unrealized_conversion_cast`,
//! MLIR's `builtin.unrealized_conversion_cast`, which Pliron 0.20.0 does not
//! register.
//!
//! Upstream's `LowerToLLVMPipeline` splits `lower-kgen-to-llvm` from
//! `lower-pop-to-llvm`, so between them a body's converted values (its block
//! arguments, now LLVM types) meet users a later pass converts (its `pop` ops,
//! still over `pop` types). A cast bridges each such pair, and
//! `reconcile-unrealized-casts` ([`crate::reconcile_unrealized_casts`])
//! removes every cast chain whose ends agree. It is made below the elaborator
//! alone.

use pliron::builtin::op_interfaces::NRegionsInterface;
use pliron::common_traits::Verify;
use pliron::context::Context;
use pliron::derive::pliron_op;
use pliron::op::Op;
use pliron::opts::dce::SideEffects;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::value::Value;
use pliron::verify_err;

use crate::hlcf::ops::new_op;
use crate::registration::register_op_interfaces;

/// `mojito.unrealized_conversion_cast`: its inputs, any number of any
/// types, read as its outputs, one or more of any types. It is pure and
/// folds nothing: only `reconcile-unrealized-casts` removes it.
#[pliron_op(
    name = "mojito.unrealized_conversion_cast",
    format,
    interfaces = [NRegionsInterface<0>]
)]
pub struct UnrealizedConversionCastOp;

impl UnrealizedConversionCastOp {
    /// `inputs` read as values of the `outputs` types.
    pub fn new(ctx: &mut Context, inputs: Vec<Value>, outputs: Vec<TypeHandle>) -> Self {
        new_op(ctx, outputs, inputs, 0)
    }

    /// The values it casts.
    pub fn inputs(&self, ctx: &Context) -> Vec<Value> {
        self.get_operation().deref(ctx).operands().collect()
    }

    /// The values it defines.
    pub fn outputs(&self, ctx: &Context) -> Vec<Value> {
        self.get_operation().deref(ctx).results().collect()
    }

    /// The types of its inputs.
    pub fn input_types(&self, ctx: &Context) -> Vec<TypeHandle> {
        self.get_operation().deref(ctx).operand_types(ctx).collect()
    }

    /// The types of its outputs.
    pub fn output_types(&self, ctx: &Context) -> Vec<TypeHandle> {
        self.get_operation().deref(ctx).result_types().collect()
    }
}

impl SideEffects for UnrealizedConversionCastOp {
    fn has_side_effects(&self, _ctx: &Context) -> bool {
        false
    }
}

/// UC1: a cast defines at least one value, as MLIR's `CastOpInterface`
/// requires.
impl Verify for UnrealizedConversionCastOp {
    fn verify(&self, ctx: &Context) -> Result<()> {
        if self.get_operation().deref(ctx).get_num_results() == 0 {
            return verify_err!(
                self.loc(ctx),
                "`mojito.unrealized_conversion_cast` expected at least one result for cast operation"
            );
        }
        Ok(())
    }
}

register_op_interfaces! {
    SideEffects => [UnrealizedConversionCastOp],
}
