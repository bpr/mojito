//! A program's module linked with the package it names: what an artifact
//! holds, which links none.
//!
//! The package's declarations stand beside the program's own, and the
//! package bodies a caller names join the program's generators, each a clone
//! of the one the package's context holds ([`PackageBodies::clone_into`]).

use std::collections::BTreeSet;

use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;

use mojito_symbol::symbol::removed_argument_generator;

use crate::import::GeneratorModule;
use crate::kgen::call::callee_symbol;
use crate::kgen::module::{ATTR_KEY_DEPENDENCIES, links_package};
use crate::kgen::ops::GeneratorOp;
use crate::lit::structs::StructDeclOp;
use crate::lit::traits::TraitDeclOp;
use crate::package::PackageBodies;
use crate::rewriter::nested_ops;
use crate::transforms::callee_reads::direct_callee;

/// Join the package `module` links, as the context has it loaded, to
/// `module`, which links none after.
///
/// Every trait, struct, and function the package declares and the module does
/// not is declared in it, and each function `reached` names that has a body
/// in `bodies` is defined, carrying the package's declaration. The module
/// then holds its traits by name, its structs, its generators, and its
/// bodiless declarations, the program's own of the last three first. A
/// module linking no package is left as it is.
///
/// # Errors
///
/// A package that is not loaded, a body that does not verify or clone
/// ([`GeneratorModule::materialize`]), and a declaration of the package
/// that does not decode.
pub fn link_package(
    ctx: &mut Context,
    module: ModuleOp,
    bodies: Option<&PackageBodies>,
    reached: &[String],
) -> Result<()> {
    if !links_package(ctx, module) {
        return Ok(());
    }
    let mut generators = GeneratorModule::of_module(ctx, module, None)?;
    if let Some(bodies) = bodies {
        for name in reached {
            generators.materialize(ctx, bodies, name)?;
        }
    }
    let undecodable = generators
        .symbols()
        .package()
        .and_then(|(package, _)| package.first_undecodable());
    if let Some(failure) = undecodable {
        return input_err_noloc!("{failure}");
    }
    let clones = called_clones(ctx, module.get_operation());
    generators.declare_package(ctx, &clones)?;
    order_items(ctx, module);
    module
        .get_operation()
        .deref_mut(ctx)
        .attributes
        .0
        .remove(&ATTR_KEY_DEPENDENCIES);
    Ok(())
}

/// The `_REMOVED_ARG` clones the ops nested in `root` name.
///
/// A package body's finish made each one of a package's function, so the
/// package's records hold none of them.
pub(crate) fn called_clones(ctx: &Context, root: Ptr<Operation>) -> BTreeSet<String> {
    nested_ops(ctx, root)
        .into_iter()
        .flat_map(|op| {
            let held = callee_symbol(ctx, op).map(|callee| callee.symbol);
            direct_callee(ctx, op).into_iter().chain(held)
        })
        .filter(|name| removed_argument_generator(name) != name)
        .collect()
}

/// Put the items of `module` in their order: its traits, by name, then its
/// structs, its generators, and its bodiless declarations, each as it
/// stands.
fn order_items(ctx: &Context, module: ModuleOp) {
    let block = module.get_body(ctx, 0);
    let mut items: Vec<Ptr<Operation>> = block.deref(ctx).iter(ctx).collect();
    items.sort_by_cached_key(|op| {
        if let Some(declaration) = Operation::get_op::<TraitDeclOp>(*op, ctx) {
            (0, declaration.symbol(ctx))
        } else if Operation::is_op::<StructDeclOp>(*op, ctx) {
            (1, None)
        } else if Operation::is_op::<GeneratorOp>(*op, ctx) {
            (2, None)
        } else {
            (3, None)
        }
    });
    for op in items {
        op.unlink(ctx);
        op.insert_at_back(block, ctx);
    }
}
