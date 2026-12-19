//! The detail the lowering to LLVM reads, placed on a module of `kgen.func`
//! ops whose locations and names are the round trip's ([`crate::import`]).
//!
//! An upstream op carries one location from the parser, and a value no
//! name. Mojito's generators cross from MIR in the round trip's form, each
//! op's location fusing its own location with one span per result, and
//! each value named after its register; the elaborator's instances keep
//! that form. [`place_for_lowering`] gives such a module the form the
//! lowering reads, once, before the final passes run over it. W4.11 of
//! `docs/pliron-backend-pivot-plan.md`, which retires the import of
//! generators, deletes it.

use pliron::basic_block::BasicBlock;
use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::location::Location;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::utils::table::HSet;
use pliron::value::Value;

use mojito_mir::mir::MirLoc;

use crate::export::value_register;
use crate::hlcf::ops::ReturnOp;
use crate::kgen::call::CallOp;
use crate::kgen::constant::SourceLocOp;
use crate::kgen::ops::FuncOp;
use crate::location::{Locate, LocationUniquer, RegSpan, fused_spans, uniqued_copy};
use crate::mojito::constant::{
    ATTR_KEY_MOJITO_CALL_SITE, ATTR_KEY_MOJITO_SOURCE_SITES, SourceSitesAttr,
};
use crate::rewriter::{arguments, error_slots, nested_ops, region_blocks, results};

/// Give each `kgen.func` of `module` the detail the lowering to LLVM
/// reads, which an MLIR op has, from the round trip's.
///
/// - Each op has one location, held once by the context
///   ([`LocationUniquer`]): its own, or its nearest located enclosing region
///   op's, as a region's terminator has none in MIR; with neither, the span
///   of the first located value it defines, or, for a return, of the value
///   it returns; `?` otherwise. A location already held once stays.
/// - A block has no location, and a named allocation's `NameLoc` goes.
/// - No value keeps a name but the error slots, the function's and each
///   `lit.try` handler's, which the passes that keep one in memory find by
///   its name.
/// - A `kgen.source_loc` whose chain no inliner built reports its result's
///   span, and a `kgen.call` with a located result keeps that span as its
///   own site (`mojito_call_site`), which a splice gives a
///   `kgen.source_loc` of its callee.
///
/// `locate` places the ops' locations, and `locate_site` the call sites a
/// `kgen.source_loc` reports, which a program reads: an op's debug
/// location names its source as the compile was given it, at the span's
/// start, and a site the file's absolute path, at the call's `(`.
///
/// # Errors
///
/// An op whose location is neither `?`, one held once, nor the round
/// trip's fusion of its own location and its results' spans.
pub fn place_for_lowering(
    ctx: &mut Context,
    module: ModuleOp,
    locate: Locate<'_>,
    locate_site: Locate<'_>,
) -> Result<()> {
    let uniquer = LocationUniquer::new(locate);
    let functions: Vec<_> = module
        .get_body(ctx, 0)
        .deref(ctx)
        .iter(ctx)
        .filter(|op| Operation::is_op::<FuncOp>(*op, ctx))
        .collect();
    for function in functions {
        let mut placed = Placed::default();
        for block in region_blocks(ctx, function) {
            placed.walk(ctx, &uniquer, locate_site, block, None)?;
        }
        placed.apply(ctx, function);
    }
    Ok(())
}

/// What [`place_for_lowering`] gives one function, read from the round
/// trip's form before any of it is changed: a returned value's span is its
/// defining op's.
#[derive(Default)]
struct Placed {
    locations: Vec<(Ptr<Operation>, Location)>,
    sites: Vec<(
        Ptr<Operation>,
        &'static pliron::identifier::Identifier,
        SourceSitesAttr,
    )>,
    blocks: Vec<Ptr<BasicBlock>>,
}

impl Placed {
    /// Read the ops of `block`, enclosed by region ops located at `at`.
    fn walk(
        &mut self,
        ctx: &Context,
        uniquer: &LocationUniquer<'_>,
        locate_site: Locate<'_>,
        block: Ptr<BasicBlock>,
        at: Option<&MirLoc>,
    ) -> Result<()> {
        self.blocks.push(block);
        let terminator = block.deref(ctx).get_tail();
        for op in block.deref(ctx).iter(ctx) {
            if Some(op) == terminator {
                let location = match at {
                    Some(at) => uniquer.own(ctx, at),
                    None => returned_span(ctx, op)?
                        .map_or(Location::Unknown, |span| uniquer.span(ctx, &span)),
                };
                self.locations.push((op, location));
                continue;
            }
            let location = match op.deref(ctx).loc().clone() {
                Location::Named { child_loc, .. } => *child_loc,
                location => location,
            };
            if uniqued_copy(&location).is_some() {
                self.locations.push((op, location));
                for inner in region_blocks(ctx, op) {
                    self.walk(ctx, uniquer, locate_site, inner, at)?;
                }
                continue;
            }
            let (own, spans) = fused_spans(ctx, &location)?;
            let op_at = own.as_ref().or(at);
            let location = match op_at {
                Some(op_at) => uniquer.own(ctx, op_at),
                None => spans
                    .iter()
                    .flatten()
                    .next()
                    .map_or(Location::Unknown, |span| uniquer.span(ctx, span)),
            };
            self.locations.push((op, location));
            self.site(ctx, locate_site, op, &spans);
            for inner in region_blocks(ctx, op) {
                self.walk(ctx, uniquer, locate_site, inner, op_at)?;
            }
        }
        Ok(())
    }

    /// The site `op` keeps when its result's span is the only record of
    /// it: a `kgen.source_loc` with no chain, and a `kgen.call`.
    fn site(
        &mut self,
        ctx: &Context,
        locate_site: Locate<'_>,
        op: Ptr<Operation>,
        spans: &[Option<RegSpan>],
    ) {
        if let Some(source_loc) = Operation::get_op::<SourceLocOp>(op, ctx) {
            if let (Some(Some((span, _))), Some(SourceSitesAttr(sites))) =
                (spans.first(), source_loc.sites(ctx))
                && sites.is_empty()
            {
                let sites = SourceSitesAttr::import(std::slice::from_ref(span), locate_site);
                self.sites.push((op, &ATTR_KEY_MOJITO_SOURCE_SITES, sites));
            }
        } else if Operation::is_op::<CallOp>(op, ctx)
            && let Some(Some((span, _))) = spans.last()
        {
            let site = SourceSitesAttr::import(std::slice::from_ref(span), locate_site);
            self.sites.push((op, &ATTR_KEY_MOJITO_CALL_SITE, site));
        }
    }

    /// Write what was read into `function`, and unname each of its values
    /// but the error slots.
    fn apply(self, ctx: &Context, function: Ptr<Operation>) {
        let slots = error_slots(ctx, function);
        for (op, location) in self.locations {
            op.deref_mut(ctx).set_loc(location);
        }
        for (op, key, sites) in self.sites {
            op.deref_mut(ctx).attributes.set(key.clone(), sites);
        }
        for block in self.blocks {
            block.deref_mut(ctx).set_loc(Location::Unknown);
            unname(ctx, &slots, arguments(ctx, block));
        }
        for op in nested_ops(ctx, function) {
            unname(ctx, &slots, results(ctx, op));
        }
    }
}

/// The span of the value `terminator` returns, if it is a return of one.
fn returned_span(ctx: &Context, terminator: Ptr<Operation>) -> Result<Option<RegSpan>> {
    if !Operation::is_op::<ReturnOp>(terminator, ctx) {
        return Ok(None);
    }
    let Some(value) = terminator.deref(ctx).operands().next() else {
        return Ok(None);
    };
    crate::location::location_span(ctx, &crate::location::value_location(ctx, value))
}

/// Unname each of `values` but those named after one of `slots`.
fn unname(ctx: &Context, slots: &HSet<u32>, values: Vec<Value>) {
    for value in values {
        if !value_register(ctx, value).is_ok_and(|reg| slots.contains(&reg)) {
            value.set_name(ctx, None);
        }
    }
}
