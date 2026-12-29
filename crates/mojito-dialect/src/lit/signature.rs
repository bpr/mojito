//! Upstream LIT's function metadata, `#lit.fn_origin_metadata`
//! (`LITAttrs.td`): how many implicit origins a function type declares, and
//! the origins its closure captured.
//!
//! Upstream's metadata holds `numImplicitOriginDecls`, `captureOrigins`, and
//! the access promises (`definesInteriorOrigins`, `nestedOriginAccess`,
//! `accessSets`), which Mojito keeps with its checked declarations as an
//! [`AccessContract`]. A `ref`
//! argument's or result's origin is its type's, `!lit.ref<T, o>`, where an
//! implicit origin is `*[0,k]` ([`OriginPayload::Implicit`]).
//!
//! [`OriginPayload::Implicit`]: super::origin::OriginPayload::Implicit

use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::result::Result;

use mojito_types::origin::{CallableEnvironment, CaptureAccess, CaptureOriginSet};

use super::origin::{OriginKey, OriginPayload, TypedOrigin, compare_members, import_origin};
use crate::kgen::param::order;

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

/// How a callee reaches the origins its argument types carry, apart from
/// those an [`OriginAccessSet`] refines: upstream's `NestedOriginAccess`,
/// without the modes only a `NestedOriginAccess` value names (R3690).
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, Default, CloneIntoContext, StableHash)]
pub enum NestedOriginAccess {
    /// As each origin allows: a mutable origin is reached mutably.
    #[default]
    Unrestricted,
    /// `@__unsafe_nested_origins_read_only`: immutably, as is a `ref`
    /// argument's own place whatever its clause. The body is trusted.
    UncheckedReadOnly,
    /// `@__unsafe_nested_origins_read_none`: not at all; a `ref` argument's
    /// own place is still reached immutably. The body is trusted.
    UncheckedReadNone,
}

/// `#lit.origin.access_set`: the accesses a signature's `__accesses(...)`
/// clause allows below one origin, in place of every default access there.
#[format("`<` $root `, [` vec($accesses, CharSpace(`,`)) `]>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct OriginAccessSet {
    /// An argument's own storage, its implicit origin, or an origin the
    /// argument types name: never a cast or a projection.
    pub root: OriginKey,
    /// The root or a projection of it, each as mutable as its type says: an
    /// `imm` access is a cast. None is no access at all.
    pub accesses: Vec<TypedOrigin>,
}

/// What a signature says of the storage and origins its callee reaches:
/// `nestedOriginAccess` and `accessSets` of upstream's
/// `#lit.fn_origin_metadata`.
///
/// The default says nothing: the conventions and types of the arguments
/// decide.
#[format("`<` $nested `, [` vec($sets, CharSpace(`,`)) `]>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Default, CloneIntoContext, StableHash)]
pub struct AccessContract {
    pub nested: NestedOriginAccess,
    pub sets: Vec<OriginAccessSet>,
}

impl AccessContract {
    /// Whether the two allow the same accesses, whatever spells the
    /// parameters their origins read.
    pub fn is_same(&self, ctx: &Context, other: &Self) -> bool {
        let same_access = |(left, right): (&TypedOrigin, &TypedOrigin)| left.is_same(ctx, right);
        self.nested == other.nested
            && self.sets.len() == other.sets.len()
            && self.sets.iter().zip(&other.sets).all(|(left, right)| {
                order::same_origin(ctx, left.root, right.root)
                    && left.accesses.len() == right.accesses.len()
                    && left.accesses.iter().zip(&right.accesses).all(same_access)
            })
    }
}
