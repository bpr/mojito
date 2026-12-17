//! `locate-ops`: one location per op, before the lowering's other passes.
//!
//! In MLIR every op, a terminator too, has one location of its own, which a
//! conversion gives the ops it writes in the op's place. MIR keeps a
//! location per instruction and a span per register, and an imported op
//! fuses both ([`mojito_dialect::location`]). This pass gives each op of a
//! `kgen.func` the location the MIR lowering gives what it lowers there
//! (`FnLowering::append`), while the body is still structured:
//!
//! - its own location, or its nearest located enclosing region op's, as a
//!   region's terminator has none in MIR;
//! - with neither, that of the first located register it defines, or, for
//!   `hlcf.return`, of the register it returns;
//! - `?` otherwise.

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::input_err;
use pliron::irbuild::IRStatus;
use pliron::linked_list::ContainsLinkedList;
use pliron::location::Location;
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;

use mojito_dialect::hlcf::ops::ReturnOp as HlcfReturnOp;
use mojito_dialect::kgen::ops::FuncOp as KgenFuncOp;
use mojito_dialect::location::{own, value_location};

/// The pass's name.
pub const PASS_NAME: &str = "locate-ops";

/// `locate-ops`, on a `builtin.module` of `kgen.func` ops.
#[derive(Debug, Default, Clone, Copy)]
pub struct LocateOpsPass;

impl Pass for LocateOpsPass {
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
        let mut located = Vec::new();
        for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
            if let Some(func) = Operation::get_op::<KgenFuncOp>(op, ctx) {
                locate_block(ctx, func.body(ctx), None, &mut located);
            }
        }
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::from(!located.is_empty());
        for (op, location) in located {
            op.deref_mut(ctx).set_loc(location);
        }
        Ok(result)
    }
}

/// Push the location of each op of `block`, at any depth, whose nearest
/// located enclosing region op is at `enclosing`. The ops keep theirs
/// meanwhile, from which a return reads its operand's.
fn locate_block(
    ctx: &Context,
    block: Ptr<BasicBlock>,
    enclosing: Option<&Location>,
    located: &mut Vec<(Ptr<Operation>, Location)>,
) {
    for op in block.deref(ctx).iter(ctx) {
        let node = op.deref(ctx);
        let location = own(node.loc()).or(enclosing).cloned();
        for region in node.regions() {
            for nested in region.deref(ctx).iter(ctx) {
                locate_block(ctx, nested, location.as_ref(), located);
            }
        }
        let location = location
            .or_else(|| {
                node.results()
                    .find_map(|result| value_location(ctx, result))
            })
            .or_else(|| {
                node.operands()
                    .next()
                    .filter(|_| Operation::is_op::<HlcfReturnOp>(op, ctx))
                    .and_then(|returned| value_location(ctx, returned))
            });
        located.push((op, location.unwrap_or(Location::Unknown)));
    }
}
