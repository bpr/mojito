//! `convert-debuginfo-to-llvm`, the last pass of upstream's lowering to
//! LLVM (`Support/lib/DebugInfoDialect/DebugInfoToLLVM`).
//!
//! Upstream's pass rewrites the `debuginfo` dialect's attributes inside op
//! locations to the `llvm` dialect's. Mojito's locations carry a
//! `#mojito.span` in place of them, and the pass rewrites each op's to the
//! location the MIR lowering gives the same code
//! ([`crate::lower::Locator`]), which pliron-llvm's conversion makes the
//! subprograms, line tables, and inlined frames from ([`crate::debug`]):
//!
//! - a span is its source position alone, in the file its DWARF names
//!   ([`dwarf_file_label`]);
//! - a span no text places (`0:0`) is no location, and an inlined frame at
//!   one is left out ([`inlined_location`]).
//!
//! Upstream skips the pass when debug information is off. The module's
//! debug level is not known until it is emitted, so it always runs here.

use pliron::context::{Context, Ptr};
use pliron::graph::walkers::{
    IRNode, WALKCONFIG_PREORDER_FORWARD, uninterruptible::immutable::walk_op,
};
use pliron::irbuild::IRStatus;
use pliron::location::{Location, Source};
use pliron::operation::Operation;
use pliron::pass::{AnalysisManager, Pass, PassResult};
use pliron::result::Result;
use pliron::uniqued_any::{self, UniquedKey};
use pliron::utils::table::HMap;

use mojito_dialect::location::uniqued_copy;

use crate::debug::{dwarf_file_label, inlined_location};

/// The pass's name, upstream's.
pub const PASS_NAME: &str = "convert-debuginfo-to-llvm";

/// `convert-debuginfo-to-llvm`, on every op and block nested in the op it
/// runs on.
#[derive(Debug, Default, Clone, Copy)]
pub struct DebugInfoToLlvmPass;

impl Pass for DebugInfoToLlvmPass {
    fn name(&self) -> &str {
        PASS_NAME
    }

    fn run(
        &mut self,
        op: Ptr<Operation>,
        ctx: &mut Context,
        _analyses: &mut AnalysisManager,
    ) -> Result<PassResult> {
        let mut state = (false, Converted::default());
        walk_op(
            ctx,
            &mut state,
            &WALKCONFIG_PREORDER_FORWARD,
            op,
            |ctx, (changed, converted), node| match node {
                IRNode::Operation(op) => {
                    if !op.deref(ctx).loc().is_unknown() {
                        let location = convert(ctx, converted, op.deref(ctx).loc());
                        op.deref_mut(ctx)
                            .set_loc(location.unwrap_or(Location::Unknown));
                        *changed = true;
                    }
                }
                // An LLVM block has no location, nor do its arguments.
                IRNode::BasicBlock(block) => {
                    block.deref_mut(ctx).set_loc(Location::Unknown);
                }
                IRNode::Region(_) => {}
            },
        );
        let mut result = PassResult::default();
        result.ir_changed = IRStatus::from(state.0);
        Ok(result)
    }
}

/// The conversion of each location the context holds once, which every op
/// at it shares.
type Converted = HMap<UniquedKey<Location>, Option<Location>>;

/// `location` as the LLVM conversion reads it, `None` where nothing places
/// it.
fn convert(ctx: &Context, converted: &mut Converted, location: &Location) -> Option<Location> {
    if let Some(copy) = uniqued_copy(location) {
        if let Some(converted) = converted.get(&copy.key()) {
            return converted.clone();
        }
        let location = convert(ctx, converted, copy.get(ctx));
        converted.insert(copy.key(), location.clone());
        return location;
    }
    match location {
        Location::Unknown => None,
        Location::SrcPos { src, pos } => (pos.line > 0).then(|| Location::SrcPos {
            src: labeled(ctx, *src),
            pos: *pos,
        }),
        Location::Fused { locations, .. } => locations
            .iter()
            .find_map(|location| convert(ctx, converted, location)),
        Location::Named { child_loc, .. } => convert(ctx, converted, child_loc),
        Location::CallSite { callee, caller } => {
            let own = convert(ctx, converted, callee);
            let caller = convert(ctx, converted, caller);
            match callee.as_ref() {
                Location::Named { name, .. } => inlined_location(name, own, caller),
                _ => caller.or(own),
            }
        }
    }
}

/// `source` under the name its DWARF embeds.
fn labeled(ctx: &Context, source: Source) -> Source {
    let Source::File(key) = source else {
        return source;
    };
    let path = uniqued_any::get(ctx, key).to_string_lossy().into_owned();
    Source::new_from_file(ctx, dwarf_file_label(&path))
}
