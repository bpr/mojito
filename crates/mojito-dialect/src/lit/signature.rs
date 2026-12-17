//! Upstream LIT's function metadata, `#lit.fn_origin_metadata`
//! (`LITAttrs.td`): a function type's captured origins, with the
//! reference contracts and loan transfers MIR keeps beside them.
//!
//! Upstream's metadata holds `numImplicitOriginDecls`, `captureOrigins`,
//! and the access promises (`definesInteriorOrigins`,
//! `nestedOriginAccess`, `accessSets`). MIR keeps the captures as
//! upstream does; the rest of [`FnOriginMetadata`] is MIR's own:
//!
//! - A `ref` argument's or result's contract ([`PayloadRefSig`]) names
//!   argument slots, where upstream types the argument `!lit.ref<T, o>`
//!   over its own implicit origin declarations.
//! - Loan transfers ([`PayloadTransfer`]) have no upstream attribute.
//!
//! A contract origin ([`SigPayload`]) is uniqued as an origin is
//! ([`crate::lit::origin`]), so equal sub-origins share one payload.

use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

use mojito_types::origin::{
    CallableEnvironment, CaptureAccess, CaptureOrigin, CaptureOriginSet, RefSig, SigMutability,
    SigOrigin,
};
use mojito_types::types::{TransferEffect, TransferSet};

use super::origin::{OriginKey, PayloadSeg, binder_slot as slot, export_origin, import_origin};
use crate::types::{ExportContext, PayloadAddressSpace, export_type, import_type};

/// One contract origin's node in a Pliron context.
pub type SigKey = Uniqued<SigPayload>;

/// `#lit.fn_origin_metadata`: the captures, with MIR's reference contracts
/// and loan transfers.
#[format(
    "`<` $environment `, [` vec($ref_args, CharSpace(`,`)) `], ` $ref_result `, [` vec($transfers, CharSpace(`,`)) `]>`"
)]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct FnOriginMetadata {
    pub environment: PayloadEnvironment,
    /// Each regular argument's `ref` contract, by argument.
    pub ref_args: Vec<PayloadRefArg>,
    /// The `ref` result's contract, which upstream's `refresult` effect
    /// marks.
    pub ref_result: PayloadRefArg,
    pub transfers: Vec<PayloadTransfer>,
}

impl FnOriginMetadata {
    /// The metadata of a signature with these parts.
    pub fn import(
        ctx: &Context,
        environment: &CallableEnvironment,
        ref_params: &[Option<RefSig>],
        ref_return: Option<&RefSig>,
        transfers: &TransferSet,
    ) -> Result<Self> {
        Ok(Self {
            environment: PayloadEnvironment::import(ctx, environment)?,
            ref_args: ref_params
                .iter()
                .map(|sig| PayloadRefArg::import(ctx, sig.as_ref()))
                .collect::<Result<_>>()?,
            ref_result: PayloadRefArg::import(ctx, ref_return)?,
            transfers: transfers
                .iter()
                .map(|transfer| PayloadTransfer::import(ctx, transfer))
                .collect::<Result<_>>()?,
        })
    }

    pub fn environment(
        &self,
        ctx: &Context,
        params: &ExportContext,
    ) -> Result<CallableEnvironment> {
        self.environment.export(ctx, params)
    }

    pub fn ref_params(&self, ctx: &Context, params: &ExportContext) -> Result<Vec<Option<RefSig>>> {
        self.ref_args
            .iter()
            .map(|sig| sig.export(ctx, params))
            .collect()
    }

    pub fn ref_return(&self, ctx: &Context, params: &ExportContext) -> Result<Option<RefSig>> {
        self.ref_result.export(ctx, params)
    }

    pub fn transfers(&self, ctx: &Context, params: &ExportContext) -> Result<TransferSet> {
        self.transfers
            .iter()
            .map(|transfer| transfer.export(ctx, params))
            .collect::<Result<_>>()
            .map(TransferSet)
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

    fn export(&self, ctx: &Context, params: &ExportContext) -> Result<CallableEnvironment> {
        Ok(match self {
            Self::Default => CallableEnvironment::Default,
            Self::Thin => CallableEnvironment::Thin,
            Self::Capturing(captures) => CallableEnvironment::Capturing(CaptureOriginSet(
                captures
                    .iter()
                    .map(|capture| {
                        Ok(CaptureOrigin {
                            origin: export_origin(ctx, params, capture.origin)?,
                            access: if capture.write {
                                CaptureAccess::Write
                            } else {
                                CaptureAccess::Read
                            },
                        })
                    })
                    .collect::<Result<_>>()?,
            )),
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

/// One argument's or the result's `ref` contract, when it has one.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadRefArg {
    Plain,
    Ref(PayloadRefSig),
}

impl PayloadRefArg {
    fn import(ctx: &Context, sig: Option<&RefSig>) -> Result<Self> {
        sig.map_or(Ok(Self::Plain), |sig| {
            Ok(Self::Ref(PayloadRefSig {
                origin: import_sig(ctx, &sig.origin)?,
                mutability: PayloadSigMutability::import(&sig.mutability),
                address_space: PayloadAddressSpace::import(ctx, &sig.address_space)?,
            }))
        })
    }

    fn export(&self, ctx: &Context, params: &ExportContext) -> Result<Option<RefSig>> {
        let Self::Ref(sig) = self else {
            return Ok(None);
        };
        Ok(Some(RefSig {
            origin: export_sig(ctx, params, sig.origin)?,
            mutability: sig.mutability.export()?,
            address_space: sig.address_space.export(ctx, params)?,
        }))
    }
}

/// A `ref[...]` clause's contract ([`RefSig`]): its origin, its `mut`,
/// and its address space.
#[format("`<` $origin `, ` $mutability `, ` $address_space `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadRefSig {
    pub origin: SigKey,
    pub mutability: PayloadSigMutability,
    pub address_space: PayloadAddressSpace,
}

/// A contract's mutability ([`SigMutability`]). A `Bool` binder is named
/// by its declared index, as MIR names it.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadSigMutability {
    Immutable,
    Mutable,
    BoolParam(u64),
    Infer,
}

impl PayloadSigMutability {
    const fn import(mutability: &SigMutability) -> Self {
        match mutability {
            SigMutability::Immutable => Self::Immutable,
            SigMutability::Mutable => Self::Mutable,
            SigMutability::BoolParam(index) => Self::BoolParam(*index as u64),
            SigMutability::Infer => Self::Infer,
        }
    }

    fn export(&self) -> Result<SigMutability> {
        Ok(match self {
            Self::Immutable => SigMutability::Immutable,
            Self::Mutable => SigMutability::Mutable,
            Self::BoolParam(index) => SigMutability::BoolParam(slot(*index)?),
            Self::Infer => SigMutability::Infer,
        })
    }
}

/// One inferred loan transfer ([`TransferEffect`]). No upstream attribute:
/// upstream's nearest are `#lit.fn_origin_metadata`'s access sets.
#[format("`<` $dest ` <- ` $src `, ` $src_is_place `, ` $mutable `>`")]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub struct PayloadTransfer {
    pub dest: SigKey,
    pub src: SigKey,
    pub src_is_place: bool,
    pub mutable: bool,
}

impl PayloadTransfer {
    fn import(ctx: &Context, transfer: &TransferEffect) -> Result<Self> {
        Ok(Self {
            dest: import_sig(ctx, &transfer.dest)?,
            src: import_sig(ctx, &transfer.src)?,
            src_is_place: transfer.src_is_place,
            mutable: transfer.mutable,
        })
    }

    fn export(&self, ctx: &Context, params: &ExportContext) -> Result<TransferEffect> {
        Ok(TransferEffect {
            dest: export_sig(ctx, params, self.dest)?,
            src: export_sig(ctx, params, self.src)?,
            src_is_place: self.src_is_place,
            mutable: self.mutable,
        })
    }
}

/// A contract origin ([`SigOrigin`]), one variant per form MIR keeps
/// apart. Its roots name argument slots, where upstream's name the
/// function's origin declarations.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum SigPayload {
    /// The receiver's origin (`SigOrigin::Self_`).
    SelfArg,
    /// The origin of the regular argument at this index.
    ArgSlot(u64),
    /// A caller-side origin a specialized function value captured: a `lit`
    /// origin attribute.
    Bound(OriginKey),
    /// `StaticConstantOrigin`.
    Static,
    /// `#lit.origin.union<> : !lit.origin<m>`, the untracked origin.
    Untracked(bool),
    /// `#lit.any.origin : !lit.origin<m>`.
    Any(bool),
    /// A projection of a contract origin, its steps in order.
    #[format("`<` $base ` [` vec($path, CharSpace(`,`)) `]>`")]
    Projected { base: SigKey, path: Vec<PayloadSeg> },
    /// `#lit.origin.union<…>`.
    #[format("`[` vec($0, CharSpace(`,`)) `]`")]
    Union(Vec<SigKey>),
    /// `#kgen.unknown`: an origin each call infers.
    Infer,
    /// Every origin a value of this type names: a transfer's source.
    Carried(TypeHandle),
}

/// Save `origin` in `ctx`, children first, as it is.
pub fn import_sig(ctx: &Context, origin: &SigOrigin) -> Result<SigKey> {
    let node = match origin {
        SigOrigin::Self_ => SigPayload::SelfArg,
        SigOrigin::Param(index) => SigPayload::ArgSlot(*index as u64),
        SigOrigin::Bound(origin) => SigPayload::Bound(import_origin(ctx, origin)?),
        SigOrigin::Static => SigPayload::Static,
        SigOrigin::Untracked { mutable } => SigPayload::Untracked(*mutable),
        SigOrigin::UnsafeAny { mutable } => SigPayload::Any(*mutable),
        SigOrigin::Projected(base, path) => SigPayload::Projected {
            base: import_sig(ctx, base)?,
            path: path
                .iter()
                .map(|segment| PayloadSeg::import(ctx, segment))
                .collect::<Result<_>>()?,
        },
        SigOrigin::Union(members) => SigPayload::Union(
            members
                .iter()
                .map(|member| import_sig(ctx, member))
                .collect::<Result<_>>()?,
        ),
        SigOrigin::Infer => SigPayload::Infer,
        SigOrigin::Carried(ty) => SigPayload::Carried(import_type(ctx, ty)?),
    };
    Ok(Uniqued::new(ctx, node))
}

/// Rebuild the contract origin `key` names, its expressions into `params`.
pub fn export_sig(ctx: &Context, params: &ExportContext, key: SigKey) -> Result<SigOrigin> {
    Ok(match key.get(ctx).clone() {
        SigPayload::SelfArg => SigOrigin::Self_,
        SigPayload::ArgSlot(index) => SigOrigin::Param(slot(index)?),
        SigPayload::Bound(origin) => SigOrigin::Bound(export_origin(ctx, params, origin)?),
        SigPayload::Static => SigOrigin::Static,
        SigPayload::Untracked(mutable) => SigOrigin::Untracked { mutable },
        SigPayload::Any(mutable) => SigOrigin::UnsafeAny { mutable },
        SigPayload::Projected { base, path } => SigOrigin::Projected(
            Box::new(export_sig(ctx, params, base)?),
            path.iter()
                .map(|segment| segment.export(ctx, params))
                .collect::<Result<_>>()?,
        ),
        SigPayload::Union(members) => SigOrigin::Union(
            members
                .iter()
                .map(|member| export_sig(ctx, params, *member))
                .collect::<Result<_>>()?,
        ),
        SigPayload::Infer => SigOrigin::Infer,
        SigPayload::Carried(ty) => SigOrigin::Carried(export_type(ctx, params, ty)?),
    })
}
