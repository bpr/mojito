//! The erasure of the module's type symbols, the last step of upstream's
//! `lower-kgen-to-llvm` (`Mojo/lib/KGENToLLVM/LowerKGENToLLVM.cpp`), which
//! erases its `kgen.struct_instance` symbols.
//!
//! It runs as a pass of its own, after every pass that converts a type: the
//! [`TypeConverter`](super::type_converter::TypeConverter) they share reads
//! the fields and the conformances of a struct type from these ops, where
//! upstream's `!kgen.struct` holds them itself.

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::linked_list::ContainsLinkedList;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;

use mojito_dialect::kgen::module::ATTR_KEY_DEPENDENCIES;
use mojito_dialect::lit::structs::StructDeclOp;
use mojito_dialect::lit::traits::TraitDeclOp;

/// The pass's name.
pub const PASS_NAME: &str = "erase-type-symbols";

/// Erase the module's `lit.struct_decl` and `lit.trait_decl` ops with the ops
/// they hold, and the package it links, which the elaborator declared each
/// struct instance of.
#[derive(Debug, Default, Clone, Copy)]
pub struct EraseTypeSymbolsPass;

impl Pass for EraseTypeSymbolsPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let Some(module) = Operation::get_op::<ModuleOp>(op, ctx) else {
            return input_err!(
                op.deref(ctx).loc(),
                "`{PASS_NAME}` runs on a `builtin.module`"
            );
        };
        let linked = op
            .deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_DEPENDENCIES)
            .is_some();
        let symbols: Vec<Ptr<Operation>> = module
            .get_body(ctx, 0)
            .deref(ctx)
            .iter(ctx)
            .filter(|op| {
                Operation::is_op::<StructDeclOp>(*op, ctx)
                    || Operation::is_op::<TraitDeclOp>(*op, ctx)
            })
            .collect();
        for symbol in &symbols {
            Operation::erase(*symbol, ctx);
        }
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::from(linked || !symbols.is_empty());
        Ok(result)
    }
}
