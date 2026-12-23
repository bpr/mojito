//! What a generator says outside its region: the part of a callee an
//! elaboration reads before it clones the callee's body.
//!
//! Upstream's symbol table finds a callee's `kgen.generator` and reads its
//! attributes and its signature. A package's is found so before its region
//! is there, since MLIR's bytecode reader loads an isolated op's region
//! only when it is materialized. A [`GeneratorHeader`] is that part: read
//! off the op, or, for a package body no generator stands for yet, off the
//! body its generator will be imported from.

use std::rc::Rc;

use pliron::builtin::op_interfaces::IsTerminatorInterface;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::op_cast;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::Typed;

use mojito_checked::declarations::entry_parameter_ty;
use mojito_mir::mir::body_slot_ty;
use mojito_mir::mir::text::package::PackageBodies;
use mojito_types::param_expr::ParamId;
use mojito_types::types::Ty;

use crate::export::{body_removals, mir_regions};
use crate::kgen::ops::GeneratorOp;
use crate::lit::ops::{ELSE_REGION, TryOp};
use crate::types::{ExportContext, export_type};

/// A generator's removals and entry, without its region.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratorHeader {
    /// How many run-time parameters its entry block takes.
    pub n_params: usize,
    /// The type its entry block gives parameter 0, a method's receiver:
    /// the value a by-address parameter points to
    /// ([`entry_parameter_ty`]).
    pub receiver: Option<Ty>,
    /// The compile-time parameters `remove-unused-params` removed.
    pub removed_params: Rc<[ParamId]>,
    /// The arguments `remove-unused-params` removed, by slot.
    pub removed_args: Rc<[u32]>,
}

impl GeneratorHeader {
    /// The header of the function op `op`; `None` when it is no
    /// `kgen.generator`, a declaration without a body.
    ///
    /// # Errors
    ///
    /// A receiver whose type does not export.
    pub fn of(ctx: &Context, params: &ExportContext, op: Ptr<Operation>) -> Result<Option<Self>> {
        let Some(generator) = Operation::get_op::<GeneratorOp>(op, ctx) else {
            return Ok(None);
        };
        let entry = generator.body(ctx);
        let arguments: Vec<_> = entry.deref(ctx).arguments().collect();
        let receiver = arguments
            .first()
            .map(|argument| export_type(ctx, params, argument.get_type(ctx)))
            .transpose()?
            .map(|ty| entry_parameter_ty(&ty).clone());
        let (removed_args, removed_params) = body_removals(ctx, op);
        Ok(Some(Self {
            n_params: arguments.len(),
            receiver,
            removed_params: removed_params.into(),
            removed_args: removed_args.into(),
        }))
    }

    /// The header of the generator the package body `name` of `bodies` will
    /// be imported as ([`crate::import::GeneratorModule::materialize`]);
    /// `None` when `bodies` hold none.
    pub fn of_package_body(bodies: &PackageBodies, name: &str) -> Option<Self> {
        bodies.get(name).map(|function| Self {
            n_params: function.n_params,
            receiver: body_slot_ty(function, 0),
            removed_params: function.removed_params.as_slice().into(),
            removed_args: function.removed_args.as_slice().into(),
        })
    }
}

/// The ops and the blocks of the function op `function`'s body, at any
/// depth.
///
/// They are as MIR counts the instructions and blocks they stand for
/// (`MirFunction::instruction_count`, `block_count`): terminators are not
/// counted, nor the `else` a `lit.try` does not have.
pub fn body_size(ctx: &Context, function: Ptr<Operation>) -> (usize, usize) {
    let stub = Operation::get_op::<TryOp>(function, ctx)
        .filter(|op| op.has_stub_else(ctx))
        .map(|_| function.deref(ctx).get_region(ELSE_REGION));
    let (mut ops, mut blocks) = (0, 0);
    for region in mir_regions(ctx, function) {
        if Some(region) == stub {
            continue;
        }
        for block in region.deref(ctx).iter(ctx) {
            blocks += 1;
            for op in block.deref(ctx).iter(ctx) {
                let dynamic = Operation::get_op_dyn(op, ctx);
                if op_cast::<dyn IsTerminatorInterface>(dynamic.as_ref()).is_some() {
                    continue;
                }
                let (held_ops, held_blocks) = body_size(ctx, op);
                ops += 1 + held_ops;
                blocks += held_blocks;
            }
        }
    }
    (ops, blocks)
}
