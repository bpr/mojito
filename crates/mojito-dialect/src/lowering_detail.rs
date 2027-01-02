//! The detail the lowering to LLVM reads, placed on a module of `kgen.func`
//! ops whose locations and names are the emitter's ([`crate::import`]).
//!
//! An upstream op carries one location from the parser, and a value no
//! name. Mojito's generators leave the emitter in a form of its own, each
//! op's location fusing its own location with one span per result, and
//! each value named after its register. The elaborator places each
//! generator once, as it takes it ([`Placement`]), so the instances it
//! clones carry one location per op, as upstream's elaborator clones
//! generators already in the form its lowering reads; their values keep
//! the names the elaborator counts registers by. [`place_for_lowering`]
//! gives such a module the rest of the form the lowering reads, before
//! the final passes run over it: it places what the elaborator made in
//! the emitter's form, and unnames the values.

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::ATTR_KEY_GIVEN_NAMES;
use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::linked_list::ContainsLinkedList;
use pliron::location::Location;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::utils::table::HSet;
use pliron::value::Value;

use crate::export::value_register;
use crate::hlcf::ops::{ComptimeIfOp, ReturnOp};
use crate::kgen::call::{CallIndirectOp, CallOp, CallParamOp};
use crate::kgen::constant::SourceLocOp;
use crate::kgen::ops::FuncOp;
use crate::lit::ops::TryOp;
use crate::location::{
    Locate, LocationUniquer, RegSpan, fused_spans, is_placed, location_span, value_location,
};
use crate::mojito::call::CallMethodOp;
use crate::mojito::constant::{
    ATTR_KEY_MOJITO_CALL_SITE, ATTR_KEY_MOJITO_SOURCE_SITES, SourceSitesAttr,
};
use crate::mojito::lifecycle::{DropRegOp, ValueCopyOp, ValueMoveOp};
use crate::mojito::{ATTR_KEY_MOJITO_BODY, BodyAttr, PayloadErrorSlot};
use crate::op_attributes::set_op_attr;
use crate::rewriter::{arguments, results};

/// Give each `kgen.func` of `module` the detail the lowering to LLVM
/// reads, which an MLIR op has, from the emitter's.
///
/// Each function is placed ([`Placement::place`]), and no value keeps a
/// name but the error slots, the function's and each `lit.try` handler's,
/// which the passes that keep one in memory find by its name
/// ([`crate::rewriter::error_slots`]).
///
/// `locate` places the ops' locations, and `locate_site` the call sites a
/// `kgen.source_loc` reports, which a program reads: an op's debug
/// location names its source as the compile was given it, at the span's
/// start, and a site the file's absolute path, at the call's `(`.
///
/// # Errors
///
/// An op whose location is neither `?`, one held once, nor the
/// emitter's fusion of its own location and its results' spans.
pub fn place_for_lowering(
    ctx: &mut Context,
    module: ModuleOp,
    locate: Locate<'_>,
    locate_site: Locate<'_>,
) -> Result<()> {
    let placement = Placement::new(locate, locate_site);
    let functions: Vec<_> = module
        .get_body(ctx, 0)
        .deref(ctx)
        .iter(ctx)
        .filter(|op| Operation::is_op::<FuncOp>(*op, ctx))
        .collect();
    for function in functions {
        let slots = slots_of(ctx, function);
        placement.run(ctx, function, Some(&slots))?;
    }
    Ok(())
}

/// Give each `kgen.func` of `module` the detail the VM reads.
///
/// As [`place_for_lowering`] gives the lowering its own, each function is
/// placed by [`Placement::for_interpreter`], so what elaboration made has
/// its call sites and its `kgen.source_loc` sites before the passes read
/// them, and every value and named allocation keeps its name.
///
/// # Errors
///
/// As [`place_for_lowering`].
pub fn place_for_interpreter(
    ctx: &Context,
    module: ModuleOp,
    locate: Locate<'_>,
    locate_site: Locate<'_>,
) -> Result<()> {
    let placement = Placement::for_interpreter(locate, locate_site);
    let functions: Vec<_> = module
        .get_body(ctx, 0)
        .deref(ctx)
        .iter(ctx)
        .filter(|op| Operation::is_op::<FuncOp>(*op, ctx))
        .collect();
    for function in functions {
        placement.place(ctx, function)?;
    }
    Ok(())
}

/// Which reader a placement gives its detail to: the lowering to LLVM, or
/// the VM, which also reads each named allocation's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlacementFor {
    Lowering,
    Interpreter,
}

/// Where a function's ops are placed: the locations of their own spans,
/// held once by the context, and the call sites a program reads.
pub struct Placement<'a> {
    uniquer: LocationUniquer<'a>,
    locate_site: Locate<'a>,
    /// Whether a named allocation keeps its `NameLoc`, which the VM reads
    /// a top-level binding's name from; the lowering reads none.
    keep_names: bool,
}

impl<'a> Placement<'a> {
    /// The placement of ops by `locate` and of call sites by
    /// `locate_site` ([`place_for_lowering`]).
    pub fn new(locate: Locate<'a>, locate_site: Locate<'a>) -> Self {
        Self {
            uniquer: LocationUniquer::new(locate),
            locate_site,
            keep_names: false,
        }
    }

    /// [`Self::new`], each named allocation keeping its `NameLoc` around
    /// the location it is given: the placement the VM reads
    /// ([`place_for_interpreter`]).
    pub fn for_interpreter(locate: Locate<'a>, locate_site: Locate<'a>) -> Self {
        Self {
            keep_names: true,
            ..Self::new(locate, locate_site)
        }
    }

    /// The placement `reader` reads: [`Self::new`] or
    /// [`Self::for_interpreter`].
    pub fn of(reader: PlacementFor, locate: Locate<'a>, locate_site: Locate<'a>) -> Self {
        match reader {
            PlacementFor::Lowering => Self::new(locate, locate_site),
            PlacementFor::Interpreter => Self::for_interpreter(locate, locate_site),
        }
    }

    /// Give each op of `function`, a `kgen.func` or a `kgen.generator`, its
    /// one location, keeping its values' names.
    ///
    /// - Each op has one location, held once by the context
    ///   ([`LocationUniquer`]): its own, or its nearest located enclosing
    ///   region op's, as a region's terminator has none of its own; with
    ///   neither, the span of the first located value it defines, or, for a
    ///   return, of the value it returns; `?` otherwise. A location already
    ///   held once stays, and locates the ops its regions hold.
    /// - A compile-time `if` locates none of the ops its regions hold: the
    ///   elaborator splices the arm it takes where it stood, so each of
    ///   those ops is placed as it will stand.
    /// - A block has no location, and a named allocation's `NameLoc` goes.
    /// - A `kgen.source_loc` whose chain no inliner built reports its
    ///   result's span, and a call keeps the span of its last result as its
    ///   own site (`mojito_call_site`), which a splice gives a
    ///   `kgen.source_loc` of its callee: a `kgen.call`, and each call the
    ///   elaborator makes one of, which passes the site on. A
    ///   `mojito.drop_reg` keeps the span of the value it drops, which the
    ///   call of its destructor takes.
    ///
    /// # Errors
    ///
    /// An op whose location is neither `?`, one held once, nor the
    /// emitter's fusion of its own location and its results' spans.
    pub fn place(&self, ctx: &Context, function: Ptr<Operation>) -> Result<()> {
        self.run(ctx, function, None)
    }

    /// [`Self::place`], unnaming each value of `function` on the way but
    /// those named after one of `slots`, when given.
    fn run(
        &self,
        ctx: &Context,
        function: Ptr<Operation>,
        slots: Option<&HSet<u32>>,
    ) -> Result<()> {
        let mut placed = Placed {
            slots,
            ..Placed::default()
        };
        placed.walk_regions(ctx, self, &function.deref(ctx), None)?;
        placed.apply(ctx);
        Ok(())
    }
}

/// What [`Placement::place`] gives one function, read from the
/// emitter's form before any of it is changed: a returned value's span is its
/// defining op's.
#[derive(Default)]
struct Placed<'s> {
    /// The error slots whose values keep their names, when the walk
    /// unnames the others.
    slots: Option<&'s HSet<u32>>,
    locations: Vec<(Ptr<Operation>, Location)>,
    sites: Vec<(
        Ptr<Operation>,
        &'static pliron::identifier::Identifier,
        SourceSitesAttr,
    )>,
    blocks: Vec<Ptr<BasicBlock>>,
}

impl Placed<'_> {
    /// Read the ops of `block`, enclosed by region ops located at `at`.
    fn walk(
        &mut self,
        ctx: &Context,
        placement: &Placement<'_>,
        block: Ptr<BasicBlock>,
        at: Option<&Location>,
    ) -> Result<()> {
        if let Some(slots) = self.slots
            && block.deref(ctx).get_num_arguments() != 0
        {
            unname_block(ctx, slots, block);
        }
        let held = block.deref(ctx);
        if !matches!(held.loc(), Location::Unknown) {
            self.blocks.push(block);
        }
        let terminator = held.get_tail();
        for op in held.iter(ctx) {
            if Some(op) != terminator && self.unname_placed(ctx, op) {
                continue;
            }
            let operation = op.deref(ctx);
            if Some(op) == terminator {
                if !is_placed(operation.loc()) {
                    let location = match at {
                        Some(at) => at.clone(),
                        None => returned_span(ctx, op)?
                            .map_or(Location::Unknown, |span| placement.uniquer.span(ctx, &span)),
                    };
                    self.locations.push((op, location));
                }
                continue;
            }
            let (location, name) = match operation.loc() {
                Location::Named { child_loc, name } => (child_loc.as_ref(), Some(name)),
                location => (location, None),
            };
            let transparent =
                operation.num_regions() != 0 && Operation::is_op::<ComptimeIfOp>(op, ctx);
            if is_placed(location) {
                if name.is_some() && !placement.keep_names {
                    self.locations.push((op, location.clone()));
                }
                let inner_at = if transparent { at } else { Some(location) };
                self.walk_regions(ctx, placement, &operation, inner_at)?;
                continue;
            }
            let (own, spans) = fused_spans(ctx, location)?;
            let location = match &own {
                Some(own) => placement.uniquer.own(ctx, own),
                None => match at {
                    Some(at) => at.clone(),
                    None => spans
                        .iter()
                        .flatten()
                        .next()
                        .map_or(Location::Unknown, |span| placement.uniquer.span(ctx, span)),
                },
            };
            self.site(ctx, placement.locate_site, op, &spans);
            let inner_at = match own {
                Some(_) if !transparent => Some(&location),
                _ => at,
            };
            self.walk_regions(ctx, placement, &operation, inner_at)?;
            let location = match name {
                Some(name) if placement.keep_names => Location::Named {
                    name: name.clone(),
                    child_loc: Box::new(location),
                },
                _ => location,
            };
            self.locations.push((op, location));
        }
        Ok(())
    }

    /// Unname the results of `op`, which is no terminator, when the walk
    /// unnames them; and whether nothing is left to do of it, as it is
    /// placed and holds no region.
    fn unname_placed(&self, ctx: &Context, op: Ptr<Operation>) -> bool {
        match self.slots {
            Some(slots) if slots.is_empty() => {
                let mut operation = op.deref_mut(ctx);
                if operation.get_num_results() != 0 {
                    operation.attributes.0.remove(&ATTR_KEY_GIVEN_NAMES);
                }
                operation.num_regions() == 0 && is_placed(operation.loc())
            }
            Some(slots) => {
                if op.deref(ctx).get_num_results() != 0 {
                    unname_values(ctx, slots, results(ctx, op));
                }
                false
            }
            None => false,
        }
    }

    /// Read the blocks of `operation`'s regions, located at `at`.
    fn walk_regions(
        &mut self,
        ctx: &Context,
        placement: &Placement<'_>,
        operation: &Operation,
        at: Option<&Location>,
    ) -> Result<()> {
        for region in operation.regions() {
            for block in region.deref(ctx).iter(ctx) {
                self.walk(ctx, placement, block, at)?;
            }
        }
        Ok(())
    }

    /// The site `op` keeps when its result's span is the only record of
    /// it: a `kgen.source_loc` with no chain, and a call, or an op the
    /// elaborator makes a `kgen.call` of; and a `mojito.drop_reg`, whose
    /// destructor's call takes the span of the value it drops.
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
        } else if is_call(ctx, op)
            && let Some(Some((span, _))) = spans.last()
        {
            let site = SourceSitesAttr::import(std::slice::from_ref(span), locate_site);
            self.sites.push((op, &ATTR_KEY_MOJITO_CALL_SITE, site));
        } else if Operation::is_op::<DropRegOp>(op, ctx)
            && let Some(value) = op.deref(ctx).operands().next()
            && let Ok(Some((span, _))) = location_span(ctx, &value_location(ctx, value))
        {
            let site = SourceSitesAttr::import(std::slice::from_ref(&span), locate_site);
            self.sites.push((op, &ATTR_KEY_MOJITO_CALL_SITE, site));
        }
    }

    /// Write what was read into the function's ops and blocks.
    fn apply(self, ctx: &Context) {
        for (op, location) in self.locations {
            op.deref_mut(ctx).set_loc(location);
        }
        for (op, key, sites) in self.sites {
            set_op_attr(ctx, op, key, sites);
        }
        for block in self.blocks {
            block.deref_mut(ctx).set_loc(Location::Unknown);
        }
    }
}

/// The error slots of `function` whose values keep their names: its own,
/// in `mojito.body`, and each of its `lit.try`s' handlers'
/// ([`crate::rewriter::error_slots`]).
fn slots_of(ctx: &Context, function: Ptr<Operation>) -> HSet<u32> {
    let mut slots: HSet<u32> = HSet::default();
    if let Some(PayloadErrorSlot::Some(slot)) = function
        .deref(ctx)
        .attributes
        .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
        .map(|body| body.error_slot)
    {
        slots.insert(slot);
    }
    handler_slots(ctx, &function.deref(ctx), &mut slots);
    slots
}

/// Add the error slot of each `lit.try` handler in `operation`'s regions,
/// at any depth, to `slots`.
fn handler_slots(ctx: &Context, operation: &Operation, slots: &mut HSet<u32>) {
    for region in operation.regions() {
        for block in region.deref(ctx).iter(ctx) {
            for op in block.deref(ctx).iter(ctx) {
                let inner = op.deref(ctx);
                if inner.num_regions() == 0 {
                    continue;
                }
                if let Some(handlers) =
                    Operation::get_op::<TryOp>(op, ctx).and_then(|op| op.error_slots(ctx))
                {
                    slots.extend(
                        handlers
                            .0
                            .into_iter()
                            .filter_map(PayloadErrorSlot::register),
                    );
                }
                handler_slots(ctx, &inner, slots);
            }
        }
    }
}

/// Unname each argument of `block` but those named after one of `slots`:
/// its whole list of names goes when there is no slot.
fn unname_block(ctx: &Context, slots: &HSet<u32>, block: Ptr<BasicBlock>) {
    if slots.is_empty() {
        block
            .deref_mut(ctx)
            .attributes
            .0
            .remove(&ATTR_KEY_GIVEN_NAMES);
    } else {
        unname_values(ctx, slots, arguments(ctx, block));
    }
}

/// Whether `op` is a call: a `kgen.call`, or an op the elaborator makes
/// one of, which passes its site on.
fn is_call(ctx: &Context, op: Ptr<Operation>) -> bool {
    Operation::is_op::<CallOp>(op, ctx)
        || Operation::is_op::<CallParamOp>(op, ctx)
        || Operation::is_op::<CallMethodOp>(op, ctx)
        || Operation::is_op::<CallIndirectOp>(op, ctx)
        || Operation::is_op::<ValueCopyOp>(op, ctx)
        || Operation::is_op::<ValueMoveOp>(op, ctx)
}

/// The span of the value `terminator` returns, if it is a return of one.
fn returned_span(ctx: &Context, terminator: Ptr<Operation>) -> Result<Option<RegSpan>> {
    if !Operation::is_op::<ReturnOp>(terminator, ctx) {
        return Ok(None);
    }
    let Some(value) = terminator.deref(ctx).operands().next() else {
        return Ok(None);
    };
    location_span(ctx, &value_location(ctx, value))
}

/// Unname each of `values` but those named after one of `slots`.
fn unname_values(ctx: &Context, slots: &HSet<u32>, values: Vec<Value>) {
    for value in values {
        if !value_register(ctx, value).is_ok_and(|reg| slots.contains(&reg)) {
            value.set_name(ctx, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use pliron::common_traits::Named;
    use pliron::op::Op;
    use pliron::operation::verify_operation;
    use pliron::printable::Printable;

    use super::*;
    use crate::print::parse_module;

    /// `f(x)`, which raises, with its error slot `r1` allocated at the
    /// span 1 and a slot `r2` whose span alone is known.
    const RAISING: &str = r#"
builtin.module @main
{
  ^block1v1():
    kgen.func () [] [builtin_sym_name: builtin.identifier f, mojito_symbol: builtin.string "f", funcTypeGenerator: builtin.type kgen.generator <[], kgen.func <builtin.function <(mojito.index ) -> (mojito.index )>, <[Unspelled], <false, false>, <0, Default>>, <[] {}>>, <[] {}>, []>, inlineLevel: builtin.integer <0: i32>, mojito_body: mojito.body <Some(1), [], [], [], []>]: <() -> ()>
    {
      ^block2v1(r0_v0: mojito.index ) !0:
        r1_v1 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <mojito.index , Known(0)>)> !1;
        r2_v2 = pop.stack_allocation () [] [count: builtin.integer <1: i64>, markedLifetimes: builtin.unit ]: <() -> (kgen.pointer <mojito.index , Known(0)>)> !2;
        hlcf.return r0_v0
    }
}

outlined_attributes:
!0 = @[fused[fused<mojito.span <0, 1, Absent>>["a.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r0]]
!1 = @[fused[fused<mojito.span <1, 2, Absent>>["a.mojo": line: 0, column: 0], fused<mojito.span <3, 4, Absent>>["a.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r1]]
!2 = @[fused[?, fused<mojito.span <5, 6, Absent>>["a.mojo": line: 0, column: 0]]], [builtin_given_names = builtin.given_names [r2]]
"#;

    /// Placing a module for the lowering gives each op one location, its
    /// own or its result's, and names no value but the error slot.
    #[test]
    fn placing_for_the_lowering_gives_one_location_per_op_and_names_the_error_slot() {
        let ctx = &mut Context::new();
        crate::register(ctx).unwrap();
        let module = parse_module(ctx, RAISING)
            .and_then(|module| {
                verify_operation(module.get_operation(), ctx)?;
                Ok(module)
            })
            .unwrap_or_else(|error| panic!("{}", error.disp(ctx)));
        place_for_lowering(ctx, module, &|_| None, &|_| None).unwrap();
        let func = module
            .get_body(ctx, 0)
            .deref(ctx)
            .iter(ctx)
            .find_map(|op| Operation::get_op::<FuncOp>(op, ctx))
            .unwrap();
        let body = func.body(ctx);
        assert!(body.deref(ctx).loc().is_unknown());
        assert_eq!(body.deref(ctx).get_argument(0).given_name(ctx), None);
        let held: Vec<_> = body
            .deref(ctx)
            .iter(ctx)
            .map(|op| {
                let op = op.deref(ctx);
                let start = location_span(ctx, op.loc()).unwrap().unwrap().0.span.0;
                let names: Vec<_> = op
                    .results()
                    .map(|result| result.given_name(ctx).map(|name| name.to_string()))
                    .collect();
                (start, names)
            })
            .collect();
        assert_eq!(
            held,
            [
                (1, vec![Some("r1".to_string())]),
                (5, vec![None]),
                (0, vec![])
            ],
            "the op's own span, its result's, and the returned value's"
        );
    }
}
