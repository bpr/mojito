//! Upstream LIT's function metadata, `#lit.fn_origin_metadata`
//! (`LITAttrs.td`): how many implicit origins a function type declares, and
//! the origins its closure captured.
//!
//! Upstream's metadata holds `numImplicitOriginDecls`, `captureOrigins`, and
//! the access promises (`definesInteriorOrigins`, `nestedOriginAccess`,
//! `accessSets`), which Mojito keeps with its checked declarations. A `ref`
//! argument's or result's origin is its type's, `!lit.ref<T, o>`, where an
//! implicit origin is `*[0,k]` ([`OriginPayload::Implicit`]).
//!
//! [`OriginPayload::Implicit`]: super::origin::OriginPayload::Implicit

use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::result::Result;

use mojito_types::origin::{CallableEnvironment, CaptureAccess, CaptureOriginSet};

use super::origin::{OriginKey, OriginPayload, compare_members, import_origin};

/// `#lit.fn_origin_metadata`: the implicit origins' count and the captures.
#[format("`<` $implicit_origins `, ` $environment `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct FnOriginMetadata {
    /// Upstream's `numImplicitOriginDecls`: the signature's `!lit.ref` types
    /// name the origins below it, `*[0,k]`.
    pub implicit_origins: u32,
    pub environment: PayloadEnvironment,
}

impl FnOriginMetadata {
    /// The metadata of a signature with these parts.
    pub fn import(
        ctx: &Context,
        environment: &CallableEnvironment,
        implicit_origins: u32,
    ) -> Result<Self> {
        Ok(Self {
            implicit_origins,
            environment: PayloadEnvironment::import(ctx, environment)?,
        })
    }
}

/// A callable's environment ([`CallableEnvironment`]).
///
/// A capturing callable's is upstream's `captureOrigins`, a
/// `!lit.origin.set` value. The unqualified `def(...)` constraint and an
/// explicitly thin function have no upstream counterpart apart.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadEnvironment {
    Default,
    Thin,
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    Capturing(Vec<PayloadCapture>),
}

impl PayloadEnvironment {
    fn import(ctx: &Context, environment: &CallableEnvironment) -> Result<Self> {
        Ok(match environment {
            CallableEnvironment::Default => Self::Default,
            CallableEnvironment::Thin => Self::Thin,
            CallableEnvironment::Capturing(CaptureOriginSet(captures)) => Self::Capturing(
                captures
                    .iter()
                    .map(|capture| {
                        Ok(PayloadCapture {
                            origin: import_origin(ctx, &capture.origin)?,
                            write: capture.access == CaptureAccess::Write,
                        })
                    })
                    .collect::<Result<_>>()?,
            ),
        })
    }
}

/// One captured origin, and whether the callable may write through it,
/// which upstream's capture set does not record.
#[format("`<` $origin `, ` $write `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadCapture {
    pub origin: OriginKey,
    pub write: bool,
}

impl PayloadCapture {
    pub const fn read(origin: OriginKey) -> Self {
        Self {
            origin,
            write: false,
        }
    }

    pub const fn write(origin: OriginKey) -> Self {
        Self {
            origin,
            write: true,
        }
    }

    /// The canonical set of `captures`: unions flattened, members in
    /// [`compare_members`]'s order, each origin once. A write of an origin
    /// subsumes a read of it.
    pub fn canonical(ctx: &Context, captures: impl IntoIterator<Item = Self>) -> Vec<Self> {
        let mut members: Vec<Self> = captures
            .into_iter()
            .flat_map(|capture| {
                let origins = match capture.origin.get(ctx) {
                    OriginPayload::Union(members) => members.clone(),
                    _ => vec![capture.origin],
                };
                origins.into_iter().map(move |origin| Self {
                    origin,
                    write: capture.write,
                })
            })
            .collect();
        members.sort_by(|left, right| {
            compare_members(ctx, left.origin, right.origin).then(left.write.cmp(&right.write))
        });
        members.dedup_by(|later, kept| {
            let same = compare_members(ctx, later.origin, kept.origin).is_eq();
            kept.write |= same && later.write;
            same
        });
        members
    }
}
