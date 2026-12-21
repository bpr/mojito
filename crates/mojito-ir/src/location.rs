//! An op's source location, the call sites its code was inlined at, and
//! the point a `kgen.source_loc` reports.

use crate::value::Const;
use mojito_common::token::SourceSpan;
use mojito_hir::hir::VarId;
use mojito_types::ct::CtValue;
use std::collections::HashMap;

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

    /// The `(line, column, file)` tuple a `kgen.source_loc` holds.
    pub fn value(&self) -> CtValue {
        CtValue::Tuple(vec![
            CtValue::Index(self.line),
            CtValue::Index(self.column),
            CtValue::KgenString(self.file.clone()),
        ])
    }
}

/// What a `kgen.source_loc` evaluated in a compile-time application holds:
/// the pin's `<unknown location in parameter context>:0:0`.
pub fn unknown_source_location() -> CtValue {
    SourcePoint {
        line: 0,
        column: 0,
        file: PARAMETER_CONTEXT_FILE.to_string(),
    }
    .value()
}

/// How many frames out along its call-site chain a `kgen.source_loc` of
/// `inline_count` reports: none when the count is negative or not closed.
pub fn inline_frames(inline_count: &Const) -> usize {
    match inline_count {
        Const::Value(CtValue::Index(count) | CtValue::Int(count)) | Const::Int(count) => {
            usize::try_from(*count).unwrap_or(0)
        }
        Const::Value(CtValue::UInt(count)) => usize::try_from(*count).unwrap_or(usize::MAX),
        _ => 0,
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
pub struct MirLoc {
    /// The op's own span, in the innermost frame's callee.
    pub span: SourceSpan,
    /// The call the innermost frame's code was inlined at, absent for code
    /// that was never inlined.
    pub inlined_at: Option<std::sync::Arc<InlinedAt>>,
}

impl MirLoc {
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

impl From<SourceSpan> for MirLoc {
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
    /// The inlined function's MIR symbol.
    pub callee: String,
    /// The call's location, itself chained when the call was inlined too.
    pub call: MirLoc,
}

/// Maps each register the body defines to its source span and (if it names
/// one) the origin variable.
///
/// Borrow-checker diagnostics point at real code through it. An erasure
/// retires a register's span with its definition (`retire_unnamed_storage`),
/// as MLIR erases an op's location with the op.
#[derive(Debug, Clone, Default)]
pub struct SpanTable(pub HashMap<u32 /*reg*/, (SourceSpan, Option<VarId>)>);
