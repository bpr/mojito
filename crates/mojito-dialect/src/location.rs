//! Source spans as Pliron locations.
//!
//! A register's span is the location of what defines its value. One span is
//! `fused<#mojito.span<start, end, origin>>["path": line L, column C]`: the
//! source position is upstream's `FileLineColLoc`, the file by its path
//! (`<in-memory>` for none) at the line and byte column the caller's `locate`
//! places the span's start at (`0:0`, the pin's unplaced site, when nothing
//! places it), and the metadata ([`SpanAttr`]) keeps what upstream's location
//! does not: the byte offsets and the variable the span originates in.
//!
//! Pliron gives a block one location where MLIR gives each argument its
//! own, so a block's location fuses one location per argument, without
//! metadata, `?` for an argument without a span.
//!
//! An op's location is the op's own location, as every MLIR op carries one,
//! fused, without metadata, ahead of one location per result: the results'
//! spans, which upstream's locations do not keep. An op with neither is `?`.
//! The op's own location is its span, or, for code inlined at a call,
//! upstream's `callsite(callee at caller)`: the inner span named by the
//! inlined function (`"callee"(span)`, a `NameLoc`) at the call's own
//! location, itself such a chain when the call was inlined too.
//!
//! MLIR uniques each location, so a conversion copies a pointer. The ops
//! the lowering to LLVM reads stand in for that: each holds a
//! `#mojito.uniqued_loc` ([`uniqued`]), and a call's location is one to
//! every op inlined at it ([`LocationUniquer`]).

use std::cell::RefCell;

use pliron::attribute::AttrObj;
use pliron::combine::stream::position::SourcePosition;
use pliron::context::{Context, Ptr};
use pliron::input_err_noloc;
use pliron::linked_list::ContainsLinkedList;
use pliron::location::{Location, Source};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::uniqued_any::{self, Uniqued};
use pliron::utils::table::HMap;
use pliron::value::{DefiningEntity, Value};

use mojito_common::token::{SourceSpan, Span};

use crate::kgen::param::ParamKey;
use crate::kgen::param::value::{PayloadValue, constant};
use crate::kgen::pog::OptionalNumber;
use crate::kgen::types::{StringType, StructType as LiteralStructType};
use crate::mojito::{IndexType, SpanAttr, UniquedLocAttr};

/// The file a site in a compile-time application reports, upstream's
/// answer in a parameter context, beside its zero line and column.
pub const PARAMETER_CONTEXT_FILE: &str = "<unknown location in parameter context>";

/// The file a site no source text places reports, beside its zero line
/// and column.
pub const UNKNOWN_LOCATION_FILE: &str = "<unknown location>";

/// Where a site reports: its 1-based line and byte column, and its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcePoint {
    pub line: i64,
    pub column: i64,
    pub file: String,
}

impl SourcePoint {
    /// The point of a site no source text places, at
    /// [`UNKNOWN_LOCATION_FILE`].
    pub fn unknown() -> Self {
        Self {
            line: 0,
            column: 0,
            file: UNKNOWN_LOCATION_FILE.to_string(),
        }
    }

    /// The point a `kgen.source_loc` evaluated in a compile-time application
    /// reports, the pin's `<unknown location in parameter context>:0:0`.
    pub fn parameter_context() -> Self {
        Self {
            line: 0,
            column: 0,
            file: PARAMETER_CONTEXT_FILE.to_string(),
        }
    }

    /// The `(line, column, file)` constant a `kgen.source_loc` folds to.
    pub fn payload(self, ctx: &Context) -> ParamKey {
        let (index, string) = (IndexType::get(ctx).into(), StringType::get(ctx).into());
        let values = vec![
            ParamKey::index(ctx, self.line),
            ParamKey::index(ctx, self.column),
            ParamKey::kgen_string(ctx, self.file),
        ];
        let ty = LiteralStructType::get(ctx, vec![index, index, string]).into();
        constant(ctx, ty, PayloadValue::Tuple(values))
    }
}

/// An op's location, as MLIR's: the source span it lowered from, inside
/// the frames of the calls its code was inlined at, as MLIR's
/// `callsite(callee at caller)` location nests.
///
/// A lowered op's location is a span alone. Inlining a plain
/// `@always_inline` or automatically inlined callee stacks the call onto
/// the location of every op it brings ([`Self::inlined`]), so the op keeps
/// its own line inside the callee's frame, as upstream's inliner keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OpLoc {
    /// The op's own span, in the innermost frame's callee.
    pub span: SourceSpan,
    /// The call the innermost frame's code was inlined at, absent for code
    /// that was never inlined.
    pub inlined_at: Option<std::sync::Arc<InlinedAt>>,
}

impl OpLoc {
    /// This location's code inlined into a caller at `call`, from the
    /// function named `callee`: the call stacks onto the outermost frame,
    /// as MLIR's inliner stacks a call site onto the locations it inlines.
    #[must_use]
    pub fn inlined(&self, callee: &str, call: &Self) -> Self {
        let inlined_at = match &self.inlined_at {
            None => InlinedAt {
                callee: callee.to_string(),
                call: call.clone(),
            },
            Some(frame) => InlinedAt {
                callee: frame.callee.clone(),
                call: frame.call.inlined(callee, call),
            },
        };
        Self {
            span: self.span.clone(),
            inlined_at: Some(std::sync::Arc::new(inlined_at)),
        }
    }

    /// The span of the outermost frame: where the code sits in the
    /// function that holds the op, the call it was inlined at when it was.
    pub fn outermost(&self) -> &SourceSpan {
        self.inlined_at
            .as_ref()
            .map_or(&self.span, |frame| frame.call.outermost())
    }

    /// Every frame's span, innermost first: the op's own, then each call
    /// it was inlined at.
    pub fn spans(&self) -> impl Iterator<Item = &SourceSpan> {
        std::iter::successors(Some(self), |loc| {
            loc.inlined_at.as_ref().map(|frame| &frame.call)
        })
        .map(|loc| &loc.span)
    }
}

impl From<SourceSpan> for OpLoc {
    fn from(span: SourceSpan) -> Self {
        Self {
            span,
            inlined_at: None,
        }
    }
}

/// The call a frame's code was inlined at: the function whose code holds
/// the inner span, which names the frame's scope, and the call's own
/// location.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InlinedAt {
    /// The inlined function's symbol.
    pub callee: String,
    /// The call's location, itself chained when the call was inlined too.
    pub call: OpLoc,
}

/// Where a caller places a span's start: its line and column, `None` when
/// no text holds it.
pub type Locate<'a> = &'a dyn Fn(&SourceSpan) -> Option<SourcePoint>;

/// A span and the variable it originates in.
pub type RegSpan = (SourceSpan, Option<u32>);

/// The location of one register's span.
pub fn span_location(ctx: &Context, locate: Locate<'_>, (span, origin): &RegSpan) -> Location {
    let src = span.source.as_ref().map_or(Source::InMemory, |path| {
        Source::new_from_file(ctx, path.as_str())
    });
    let pos = locate(span).map_or(SourcePosition { line: 0, column: 0 }, |point| {
        SourcePosition {
            line: i32::try_from(point.line).unwrap_or(i32::MAX),
            column: i32::try_from(point.column).unwrap_or(i32::MAX),
        }
    });
    let metadata: AttrObj = SpanAttr {
        start: span.span.0 as u64,
        end: span.span.1 as u64,
        origin: origin.map_or(OptionalNumber::Absent, OptionalNumber::Some),
    }
    .into();
    Location::Fused {
        metadata: Some(metadata),
        locations: vec![Location::SrcPos { src, pos }],
    }
}

/// The own locations of a program's ops ([`own_location`]), each held once
/// by the context ([`uniqued`]).
pub struct LocationUniquer<'a> {
    locate: Locate<'a>,
    built: RefCell<BuiltLocations>,
}

impl<'a> LocationUniquer<'a> {
    pub fn new(locate: Locate<'a>) -> Self {
        Self {
            locate,
            built: RefCell::default(),
        }
    }

    /// The location of code at `loc`, its caller's one the context holds
    /// too.
    pub fn own(&self, ctx: &Context, loc: &OpLoc) -> Location {
        let offsets: Vec<Span> = loc.spans().map(|span| span.span).collect();
        if let Some((_, built)) = self
            .built
            .borrow()
            .get(&offsets)
            .and_then(|at| at.iter().find(|(built, _)| built == loc))
        {
            return built.clone();
        }
        let span = span_location(ctx, self.locate, &(loc.span.clone(), None));
        let location = uniqued(
            ctx,
            match &loc.inlined_at {
                None => span,
                Some(frame) => inlined_at(frame, span, self.own(ctx, &frame.call)),
            },
        );
        self.built
            .borrow_mut()
            .entry(offsets)
            .or_default()
            .push((loc.clone(), location.clone()));
        location
    }

    /// The location of one register's span ([`span_location`]).
    pub fn span(&self, ctx: &Context, span: &RegSpan) -> Location {
        uniqued(ctx, span_location(ctx, self.locate, span))
    }
}

/// `location` as the one copy of it `ctx` holds, which clones as a key:
/// `fused<#mojito.uniqued_loc<location>>[]`.
pub fn uniqued(ctx: &Context, location: Location) -> Location {
    Location::Fused {
        metadata: Some(UniquedLocAttr(Uniqued::new(ctx, location)).into()),
        locations: Vec::new(),
    }
}

/// The copy `ctx` holds of `location`, if it is a [`uniqued`] one.
pub fn uniqued_copy(location: &Location) -> Option<Uniqued<Location>> {
    match location {
        Location::Fused {
            metadata: Some(metadata),
            ..
        } => metadata
            .downcast_ref::<UniquedLocAttr>()
            .map(|location| location.0),
        _ => None,
    }
}

/// Whether `location` is one an op placed for the lowering has: one held
/// once by the context ([`uniqued`]), its own alone, fusing no span of a
/// result.
pub fn is_placed(location: &Location) -> bool {
    uniqued_copy(location).is_some()
}

/// The span `location` carries, itself or the copy of it `ctx` holds,
/// `None` for `?`.
pub fn location_span(ctx: &Context, location: &Location) -> Result<Option<RegSpan>> {
    if let Some(copy) = uniqued_copy(location) {
        return location_span(ctx, copy.get(ctx));
    }
    let Location::Fused {
        metadata: Some(metadata),
        locations,
    } = location
    else {
        return match location {
            Location::Unknown => Ok(None),
            _ => input_err_noloc!("a register's location is `?` or a fused `#mojito.span`"),
        };
    };
    let (Some(span), [Location::SrcPos { src, .. }]) =
        (metadata.downcast_ref::<SpanAttr>(), locations.as_slice())
    else {
        return input_err_noloc!("a `#mojito.span` fuses one source position");
    };
    let source = match src {
        Source::InMemory => None,
        Source::File(key) => {
            let path = uniqued_any::get(ctx, *key);
            let Some(path) = path.to_str() else {
                return input_err_noloc!("a span's file is UTF-8");
            };
            Some(path.to_string())
        }
    };
    let (Ok(start), Ok(end)) = (usize::try_from(span.start), usize::try_from(span.end)) else {
        return input_err_noloc!("a span's offsets fit the host");
    };
    let origin = match span.origin {
        OptionalNumber::Some(origin) => Some(origin),
        OptionalNumber::Absent => None,
    };
    Ok(Some((SourceSpan::new(source, (start, end)), origin)))
}

/// The location of a block whose arguments have `spans`: `?` for a block
/// without arguments, else one location per argument, fused.
pub fn arguments_location(
    ctx: &Context,
    locate: Locate<'_>,
    spans: &[Option<&RegSpan>],
) -> Location {
    if spans.is_empty() {
        return Location::Unknown;
    }
    Location::Fused {
        metadata: None,
        locations: spans
            .iter()
            .map(|span| span.map_or(Location::Unknown, |span| span_location(ctx, locate, span)))
            .collect(),
    }
}

/// The location of an op at `loc` whose results have `spans`: `?` for an
/// op with neither, else its own location (`?` without one) and then one
/// per result, fused.
pub fn op_location(
    ctx: &Context,
    locate: Locate<'_>,
    loc: Option<&OpLoc>,
    spans: &[Option<&RegSpan>],
) -> Location {
    if loc.is_none() && spans.is_empty() {
        return Location::Unknown;
    }
    let own = loc.map_or(Location::Unknown, |loc| own_location(ctx, locate, loc));
    Location::Fused {
        metadata: None,
        locations: std::iter::once(own)
            .chain(spans.iter().map(|span| {
                span.map_or(Location::Unknown, |span| span_location(ctx, locate, span))
            }))
            .collect(),
    }
}

/// Put `op`'s own location `loc` ahead of its results' spans, as
/// [`op_location`] spells it, inside a named allocation's `NameLoc`.
pub fn locate_op(ctx: &Context, locate: Locate<'_>, op: Ptr<Operation>, loc: Option<&OpLoc>) {
    let own = |results: Location| match results {
        Location::Fused {
            metadata: None,
            locations,
        } => Location::Fused {
            metadata: None,
            locations: std::iter::once(
                loc.map_or(Location::Unknown, |loc| own_location(ctx, locate, loc)),
            )
            .chain(locations)
            .collect(),
        },
        _ => op_location(ctx, locate, loc, &[]),
    };
    let location = match op.deref(ctx).loc().clone() {
        Location::Named { name, child_loc } => Location::Named {
            name,
            child_loc: Box::new(own(*child_loc)),
        },
        location => own(location),
    };
    op.deref_mut(ctx).set_loc(location);
}

/// An op's own location: its span, or `callsite("callee"(span) at
/// caller)` for code inlined at a call.
pub fn own_location(ctx: &Context, locate: Locate<'_>, loc: &OpLoc) -> Location {
    let span = span_location(ctx, locate, &(loc.span.clone(), None));
    let Some(frame) = &loc.inlined_at else {
        return span;
    };
    inlined_at(frame, span, own_location(ctx, locate, &frame.call))
}

/// An op's own location and the spans of its `count` results, from its
/// location ([`op_location`]).
///
/// An op placed for the lowering ([`is_placed`]) has one location, which
/// is its own, and its results no spans of their own, as an MLIR value's
/// location is its defining op's; so has an op at `?`.
pub fn op_spans(
    ctx: &Context,
    location: &Location,
    count: usize,
) -> Result<(Option<OpLoc>, Vec<Option<RegSpan>>)> {
    if is_placed(location) {
        return Ok((own_loc(ctx, location)?, vec![None; count]));
    }
    match location {
        Location::Unknown => Ok((None, vec![None; count])),
        Location::Fused {
            metadata: None,
            locations,
        } if locations.len() == count + 1 => {
            let own = own_loc(ctx, &locations[0])?;
            let spans = locations[1..]
                .iter()
                .map(|location| location_span(ctx, location))
                .collect::<Result<_>>()?;
            Ok((own, spans))
        }
        _ => input_err_noloc!(
            "an op's location fuses its own location and one per result, of {count}"
        ),
    }
}

/// An op's own location and the spans its location fuses after it, as
/// [`op_spans`] reads them, however many there are: none for `?`. The ops
/// a rewrite makes may fuse fewer spans than they have results.
pub fn fused_spans(
    ctx: &Context,
    location: &Location,
) -> Result<(Option<OpLoc>, Vec<Option<RegSpan>>)> {
    match location {
        Location::Unknown => Ok((None, Vec::new())),
        Location::Fused {
            metadata: None,
            locations,
        } => {
            let Some((own, spans)) = locations.split_first() else {
                return Ok((None, Vec::new()));
            };
            let spans = spans
                .iter()
                .map(|location| location_span(ctx, location))
                .collect::<Result<_>>()?;
            Ok((own_loc(ctx, own)?, spans))
        }
        _ => input_err_noloc!("an op's location fuses its own location and its results' spans"),
    }
}

/// The span of the op `op` itself, whatever its location fuses beside it;
/// `None` for an op at `?`.
///
/// # Errors
///
/// A location no op has.
pub fn own_span(ctx: &Context, op: Ptr<Operation>) -> Result<Option<SourceSpan>> {
    let location = match op.deref(ctx).loc().clone() {
        Location::Named { child_loc, .. } => *child_loc,
        location => location,
    };
    let own = match location {
        Location::Fused {
            metadata: None,
            mut locations,
        } if !locations.is_empty() => locations.swap_remove(0),
        location => location,
    };
    Ok(own_loc(ctx, &own)?.map(|loc| loc.span))
}

/// The spans of a block's `count` arguments, from its location: none for
/// `?`, the location of a block placed for the lowering.
pub fn argument_spans(
    ctx: &Context,
    location: &Location,
    count: usize,
) -> Result<Vec<Option<RegSpan>>> {
    match location {
        Location::Unknown => Ok(vec![None; count]),
        Location::Fused {
            metadata: None,
            locations,
        } if locations.len() == count && count > 0 => locations
            .iter()
            .map(|location| location_span(ctx, location))
            .collect(),
        _ => input_err_noloc!("a block's location fuses one location per argument, of {count}"),
    }
}

/// `location`, a block's that fuses one location per argument
/// ([`arguments_location`]), without those of the arguments at the ascending
/// `positions`.
///
/// A location that fuses none, one placed for the lowering, stays.
pub fn without_arguments(location: Location, positions: &[usize]) -> Location {
    let Location::Fused {
        metadata: None,
        mut locations,
    } = location
    else {
        return location;
    };
    for &position in positions.iter().rev() {
        locations.remove(position);
    }
    if locations.is_empty() {
        return Location::Unknown;
    }
    Location::Fused {
        metadata: None,
        locations,
    }
}

/// `location`, an op's that fuses its own location and one per result
/// ([`op_location`]), without those of the results at the ascending
/// `positions`; one that fuses none, one placed for the lowering, stays.
pub fn without_results(location: Location, positions: &[usize]) -> Location {
    let shifted: Vec<usize> = positions.iter().map(|position| position + 1).collect();
    without_arguments(location, &shifted)
}

/// `location`, an op's ([`op_location`]) or a block's
/// ([`arguments_location`]) that fuses `fused` locations, `?` for none,
/// with one more, `?`, for a result or argument it gains.
pub fn with_unknown_span(location: Location, fused: usize) -> Location {
    with_unknown_span_at(location, fused, fused)
}

/// [`with_unknown_span`] for an argument or result gained at `position`
/// of the fused locations, before those after it. A location placed for
/// the lowering ([`is_placed`]) stays.
pub fn with_unknown_span_at(location: Location, fused: usize, position: usize) -> Location {
    if is_placed(&location) {
        return location;
    }
    match location {
        Location::Fused {
            metadata: None,
            mut locations,
        } => {
            locations.insert(position.min(locations.len()), Location::Unknown);
            Location::Fused {
                metadata: None,
                locations,
            }
        }
        _ => Location::Fused {
            metadata: None,
            locations: vec![Location::Unknown; fused + 1],
        },
    }
}

/// The location of an op made at `op`, another op's ([`op_location`]), whose
/// results have the locations `spans`.
///
/// It is `op` itself when that is placed for the lowering
/// ([`is_placed`]), as an MLIR op made at another takes its one location.
pub fn fused_location(op: &Location, spans: Vec<Location>) -> Location {
    if is_placed(op) {
        return op.clone();
    }
    let own = match op {
        Location::Fused {
            metadata: None,
            locations,
        } => locations.first().cloned(),
        _ => None,
    };
    Location::Fused {
        metadata: None,
        locations: std::iter::once(own.unwrap_or(Location::Unknown))
            .chain(spans)
            .collect(),
    }
}

/// The location of `value`'s span, which its op's or its block's fuses: `?`
/// for a value without one.
pub fn value_location(ctx: &Context, value: Value) -> Location {
    let index = value.find_index(ctx);
    let (location, position) = match value.defining_entity() {
        DefiningEntity::Op(op) => (op.deref(ctx).loc().clone(), index + 1),
        DefiningEntity::Block(block) => (block.deref(ctx).loc().clone(), index),
    };
    let location = match location {
        Location::Named { child_loc, .. } => *child_loc,
        location => location,
    };
    match location {
        Location::Fused {
            metadata: None,
            mut locations,
        } if position < locations.len() => locations.swap_remove(position),
        _ => Location::Unknown,
    }
}

/// Give each op the regions of `op` hold that has no location of its own
/// its nearest located enclosing op's.
///
/// Those `op`'s regions hold take `own`, as an op built at a location locates
/// the ops it nests and as every MLIR op has one. A named allocation's
/// `NameLoc` keeps wrapping its location.
pub fn locate_unlocated(ctx: &Context, op: Ptr<Operation>, own: Option<&Location>) {
    let regions: Vec<_> = op.deref(ctx).regions().collect();
    for region in regions {
        let blocks: Vec<_> = region.deref(ctx).iter(ctx).collect();
        for block in blocks {
            let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
            for inner in ops {
                let (location, name) = match inner.deref(ctx).loc().clone() {
                    Location::Named { name, child_loc } => (*child_loc, Some(name)),
                    location => (location, None),
                };
                let (inner_own, spans) = match location {
                    Location::Fused {
                        metadata: None,
                        mut locations,
                    } if !locations.is_empty() => {
                        let first = locations.remove(0);
                        (Some(first), locations)
                    }
                    _ => (None, Vec::new()),
                };
                let inner_own = match (inner_own, own) {
                    (Some(Location::Unknown) | None, Some(own)) => {
                        let located = Location::Fused {
                            metadata: None,
                            locations: std::iter::once(own.clone()).chain(spans).collect(),
                        };
                        let located = match name {
                            Some(name) => Location::Named {
                                name,
                                child_loc: Box::new(located),
                            },
                            None => located,
                        };
                        inner.deref_mut(ctx).set_loc(located);
                        Some(own.clone())
                    }
                    (Some(Location::Unknown) | None, None) => None,
                    (Some(inner_own), _) => Some(inner_own),
                };
                locate_unlocated(ctx, inner, inner_own.as_ref());
            }
        }
    }
}

/// The own location of an op of the function `callee` once inlined at a
/// call.
///
/// `own` is the op's own location and `call` the call's, and
/// [`OpLoc::inlined`] stacks the call onto the outermost frame alike: `callsite("callee"(own) at call)`, or
/// for code already inlined into `callee`, its chain with the call stacked
/// onto its outermost caller. A [`uniqued`] location stays one.
pub fn inlined_location(ctx: &Context, own: &Location, callee: &str, call: &Location) -> Location {
    if let Some(inner) = uniqued_copy(own) {
        let inner = inner.get(ctx).clone();
        return uniqued(ctx, inlined_location(ctx, &inner, callee, call));
    }
    match own {
        Location::CallSite {
            callee: frame,
            caller,
        } => Location::CallSite {
            callee: frame.clone(),
            caller: Box::new(inlined_location(ctx, caller, callee, call)),
        },
        own => Location::CallSite {
            callee: Box::new(Location::Named {
                name: callee.to_string(),
                child_loc: Box::new(own.clone()),
            }),
            caller: Box::new(call.clone()),
        },
    }
}

/// A span's `location` ([`span_location`]) without the variable the span
/// originates in.
pub fn without_origin(location: Location) -> Location {
    with_origin(location, OptionalNumber::Absent)
}

/// A span's `location` ([`span_location`]) originating in the variable
/// `origin`, or in none.
pub fn with_origin(location: Location, origin: OptionalNumber) -> Location {
    let Location::Fused {
        metadata: Some(metadata),
        locations,
    } = location
    else {
        return location;
    };
    let metadata = match metadata.downcast_ref::<SpanAttr>() {
        Some(span) => SpanAttr {
            origin,
            ..span.clone()
        }
        .into(),
        None => metadata,
    };
    Location::Fused {
        metadata: Some(metadata),
        locations,
    }
}

/// Make the span of `op`'s result `index` originate in the variable `origin`;
/// a result without a span keeps none.
pub fn set_result_origin(ctx: &Context, op: Ptr<Operation>, index: usize, origin: OptionalNumber) {
    let Location::Fused {
        metadata: None,
        mut locations,
    } = op.deref(ctx).loc().clone()
    else {
        return;
    };
    let Some(span) = locations.get_mut(index + 1) else {
        return;
    };
    *span = match uniqued_copy(span) {
        Some(copy) => uniqued(ctx, with_origin(copy.get(ctx).clone(), origin)),
        None => with_origin(std::mem::replace(span, Location::Unknown), origin),
    };
    op.deref_mut(ctx).set_loc(Location::Fused {
        metadata: None,
        locations,
    });
}

/// Each location a [`LocationUniquer`] built, by the offsets of its frames'
/// spans: most ops share theirs with another.
type BuiltLocations = HMap<Vec<Span>, Vec<(OpLoc, Location)>>;

/// `callsite("callee"(span) at call)`: code at `span` in the function
/// `frame` names, inlined at a call located at `call`.
fn inlined_at(frame: &InlinedAt, span: Location, call: Location) -> Location {
    Location::CallSite {
        callee: Box::new(Location::Named {
            name: frame.callee.clone(),
            child_loc: Box::new(span),
        }),
        caller: Box::new(call),
    }
}

/// The op's own location [`own_location`] spells, itself or the copy of it
/// `ctx` holds, `None` for `?`.
fn own_loc(ctx: &Context, location: &Location) -> Result<Option<OpLoc>> {
    if let Some(copy) = uniqued_copy(location) {
        return own_loc(ctx, copy.get(ctx));
    }
    let Location::CallSite { callee, caller } = location else {
        return Ok(location_span(ctx, location)?.map(|(span, _)| OpLoc::from(span)));
    };
    let Location::Named { name, child_loc } = callee.as_ref() else {
        return input_err_noloc!("an inlined op's location names the function it was inlined from");
    };
    let (Some((span, _)), Some(call)) = (location_span(ctx, child_loc)?, own_loc(ctx, caller)?)
    else {
        return input_err_noloc!("an inlined op's location and its call's are spans");
    };
    Ok(Some(OpLoc {
        span,
        inlined_at: Some(std::sync::Arc::new(InlinedAt {
            callee: name.clone(),
            call,
        })),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pliron::irbuild::decontext::CloneIntoContext;

    const PLACED: fn(&SourceSpan) -> Option<SourcePoint> = |_| {
        Some(SourcePoint {
            line: 3,
            column: 7,
            file: "/abs/probe.mojo".into(),
        })
    };

    fn unplaced(_: &SourceSpan) -> Option<SourcePoint> {
        None
    }

    fn crossed(ctx: &mut Context, span: &RegSpan, locate: Locate<'_>) -> Option<RegSpan> {
        crate::register(ctx).unwrap();
        let location = span_location(ctx, locate, span);
        let mut other = Context::new();
        crate::register(&mut other).unwrap();
        let cloned = location.clone_into_context(ctx, &mut other).unwrap();
        assert_eq!(
            location_span(&other, &cloned).unwrap(),
            location_span(ctx, &location).unwrap()
        );
        location_span(ctx, &location).unwrap()
    }

    #[test]
    fn spans_with_and_without_a_path_and_an_origin_cross() {
        let spans = [
            (SourceSpan::new(Some("probe.mojo".into()), (4, 9)), Some(2)),
            (SourceSpan::new(None, (0, 0)), None),
        ];
        for span in &spans {
            let mut ctx = Context::new();
            assert_eq!(crossed(&mut ctx, span, &PLACED).as_ref(), Some(span));
            let mut ctx = Context::new();
            assert_eq!(crossed(&mut ctx, span, &unplaced).as_ref(), Some(span));
        }
    }

    #[test]
    fn an_unplaced_span_sits_at_zero() {
        let mut ctx = Context::new();
        let span = (SourceSpan::new(Some("a.mojo".into()), (1, 2)), None);
        let Location::Fused { locations, .. } = span_location(&ctx, &unplaced, &span) else {
            panic!("a span is a fused location");
        };
        assert!(matches!(
            locations.as_slice(),
            [Location::SrcPos {
                pos: SourcePosition { line: 0, column: 0 },
                ..
            }]
        ));
        crate::register(&mut ctx).unwrap();
    }

    #[test]
    fn block_arguments_fuse_one_location_each() {
        let ctx = Context::new();
        let span = (SourceSpan::new(Some("a.mojo".into()), (1, 2)), Some(0));
        let location = arguments_location(&ctx, &PLACED, &[None, Some(&span)]);
        assert_eq!(
            argument_spans(&ctx, &location, 2).unwrap(),
            vec![None, Some(span)]
        );
        assert!(argument_spans(&ctx, &location, 3).is_err());
        let last = without_arguments(location.clone(), &[0]);
        assert_eq!(
            argument_spans(&ctx, &last, 1).unwrap(),
            argument_spans(&ctx, &location, 2).unwrap()[1..]
        );
        let emptied = without_arguments(location, &[0, 1]);
        assert_eq!(argument_spans(&ctx, &emptied, 0).unwrap(), Vec::new());
        let none = arguments_location(&ctx, &PLACED, &[]);
        assert_eq!(argument_spans(&ctx, &none, 0).unwrap(), Vec::new());
    }

    #[test]
    fn a_context_holds_each_location_once() {
        let mut ctx = Context::new();
        crate::register(&mut ctx).unwrap();
        let span = |start, end| SourceSpan::new(Some("a.mojo".into()), (start, end));
        let call = OpLoc::from(span(10, 12));
        let uniquer = LocationUniquer::new(&PLACED);
        let copy = |location: &Location| uniqued_copy(location).expect("one copy");

        let plain = uniquer.own(&ctx, &OpLoc::from(span(1, 2)));
        assert_eq!(
            location_span(&ctx, &plain).unwrap(),
            Some((span(1, 2), None))
        );
        assert_eq!(copy(&plain), copy(&uniquer.span(&ctx, &(span(1, 2), None))));

        let first = uniquer.own(&ctx, &OpLoc::from(span(1, 2)).inlined("inner", &call));
        let again = uniquer.own(&ctx, &OpLoc::from(span(1, 2)).inlined("inner", &call));
        let other = uniquer.own(&ctx, &OpLoc::from(span(1, 2)).inlined("outer", &call));
        assert_eq!(copy(&first), copy(&again));
        assert_ne!(
            copy(&first),
            copy(&other),
            "the inlined function names the frame"
        );
        for location in [&first, &other] {
            let Location::CallSite { caller, .. } = copy(location).get(&ctx) else {
                panic!("inlined code is at a call site");
            };
            assert_eq!(copy(caller), copy(&uniquer.own(&ctx, &call)));
        }
    }

    #[test]
    fn a_placed_location_is_its_op_own_alone() {
        let mut ctx = Context::new();
        crate::register(&mut ctx).unwrap();
        let span = |start, end| SourceSpan::new(Some("a.mojo".into()), (start, end));
        let loc = OpLoc::from(span(1, 2)).inlined("inner", &OpLoc::from(span(10, 12)));
        let placed = LocationUniquer::new(&PLACED).own(&ctx, &loc);
        assert!(is_placed(&placed));
        let (own, spans) = op_spans(&ctx, &placed, 2).unwrap();
        assert_eq!(own, Some(loc), "a placed op's location is its own");
        assert_eq!(
            spans,
            vec![None, None],
            "its results have no span of their own"
        );
        assert_eq!(
            op_spans(&ctx, &Location::Unknown, 1).unwrap(),
            (None, vec![None])
        );
        assert_eq!(
            argument_spans(&ctx, &Location::Unknown, 2).unwrap(),
            vec![None, None],
            "a placed block has no location"
        );
        let made = fused_location(&placed, vec![Location::Unknown]);
        assert_eq!(
            uniqued_copy(&made),
            uniqued_copy(&placed),
            "an op made at it is at it"
        );
        let gained = with_unknown_span(placed.clone(), 2);
        assert_eq!(
            uniqued_copy(&gained),
            uniqued_copy(&placed),
            "a gained result keeps it"
        );
    }

    #[test]
    fn an_inlined_op_location_is_a_callsite_chain() {
        let mut ctx = Context::new();
        crate::register(&mut ctx).unwrap();
        let span = |start, end| SourceSpan::new(Some("a.mojo".into()), (start, end));
        let loc = OpLoc::from(span(1, 2))
            .inlined("inner", &OpLoc::from(span(10, 12)))
            .inlined("outer", &OpLoc::from(span(20, 22)));
        let location = op_location(&ctx, &PLACED, Some(&loc), &[]);
        let Location::Fused { locations, .. } = &location else {
            panic!("an op's location is fused");
        };
        assert!(matches!(
            &locations[0],
            Location::CallSite { callee, .. }
                if matches!(callee.as_ref(), Location::Named { name, .. } if name == "inner")
        ));
        let (own, spans) = op_spans(&ctx, &location, 0).unwrap();
        assert_eq!(own, Some(loc));
        assert_eq!(
            spans,
            [] as [std::option::Option<(
                mojito_common::token::SourceSpan,
                std::option::Option<u32>
            )>; 0]
        );
    }
}
