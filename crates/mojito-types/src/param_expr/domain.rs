//! The integer and `Bool` domains of the parameter operators.
//!
//! A sum or a product of parameters is one canonical polynomial over the
//! domain its operands share, and a `Bool`'s operators have one canonical
//! form over it and its storage. The domains and their arithmetic name no form
//! of a parameter, so a [`ParamExpr`](super::ParamExpr) and the parameter
//! attribute of `mojito-dialect` share them.

use mojito_ast::ast::Dtype;
use mojito_ast::lang_items::LangItem;
use mojito_common::literal::IntLiteral;

use super::MetaTy;
use crate::ct::{CtLane, CtValue};
use crate::types::{Ty, TyKind, kgen_simd_ty, storage_ty, storage_value_ty};

/// The integer domains the canonical polynomial ranges over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntDomain {
    Int,
    UInt,
    /// `Int`'s `!kgen.scalar<index>` storage, its `_mlir_value`.
    IntStorage,
    /// `UInt`'s `!kgen.scalar<ui64>` storage.
    UIntStorage,
    /// The MLIR builtin `index` of the 64-bit host target.
    Index,
    Literal,
}

impl IntDomain {
    /// The domain of a value of type `meta`. A scalar's `!kgen.scalar`
    /// storage is a domain of its own, which `struct.extract` and
    /// `struct.create` map to and from the scalar's.
    pub fn of(meta: &MetaTy) -> Option<Self> {
        let ty = meta.as_value()?;
        let storage = matches!(ty.kind(), TyKind::KgenSimd { .. });
        let value = storage_value_ty(ty);
        match value.kind() {
            kind if kind.is_int() => Some(if storage { Self::IntStorage } else { Self::Int }),
            kind if kind.is_uint() => Some(if storage {
                Self::UIntStorage
            } else {
                Self::UInt
            }),
            TyKind::Index if !storage => Some(Self::Index),
            kind if kind.is_int_literal() && !storage => Some(Self::Literal),
            _ => None,
        }
    }

    /// The type of a value of a machine domain. The literal domain has no
    /// one type: each of its values is `IntLiteral[v]` over its own value
    /// (`IntLiteral[#pop.int_literal_bin<…>]` over an expression).
    pub fn ty(self) -> Option<Ty> {
        match self {
            Self::Int => Some(Ty::int()),
            Self::UInt => Some(Ty::uint()),
            Self::IntStorage => Some(storage_ty(&Ty::int())),
            Self::UIntStorage => Some(storage_ty(&Ty::uint())),
            Self::Index => Some(Ty::index()),
            Self::Literal => None,
        }
    }

    /// The domain's name in a diagnostic.
    pub fn name(self) -> String {
        self.ty().map_or_else(
            || LangItem::IntLiteral.linked().to_string(),
            |ty| ty.to_string(),
        )
    }

    /// The meta-type of a value of a machine domain.
    pub fn meta(self) -> MetaTy {
        self.ty().map_or_else(MetaTy::int, MetaTy::value)
    }

    /// The storage domain of a scalar domain, its `_mlir_value`'s.
    pub const fn storage(self) -> Option<Self> {
        match self {
            Self::Int => Some(Self::IntStorage),
            Self::UInt => Some(Self::UIntStorage),
            _ => None,
        }
    }

    /// Reduce a coefficient into the domain: machine domains wrap at 64 bits,
    /// the literal domain is exact.
    pub fn reduce(self, value: &IntLiteral) -> IntLiteral {
        match self {
            Self::Int | Self::IntStorage | Self::Index => value
                .wrapping_signed(64)
                .map_or_else(|| value.clone(), IntLiteral::from),
            Self::UInt | Self::UIntStorage => value
                .wrapping_unsigned(64)
                .map_or_else(|| value.clone(), IntLiteral::from),
            Self::Literal => value.clone(),
        }
    }

    /// The constant of `value` in the domain, reduced into it.
    pub fn constant(self, value: &IntLiteral) -> CtValue {
        match self {
            Self::Int | Self::IntStorage => {
                CtValue::Int(value.wrapping_signed(64).unwrap_or_default())
            }
            Self::UInt | Self::UIntStorage => {
                CtValue::UInt(value.wrapping_unsigned(64).unwrap_or_default())
            }
            Self::Index => CtValue::Index(value.wrapping_signed(64).unwrap_or_default()),
            Self::Literal => CtValue::IntLiteral(value.clone()),
        }
    }
}

/// A `Bool` or its `!kgen.scalar<bool>` storage: the two domains of
/// `Bool`'s operators.
///
/// The operators' builtin bodies apply `pop.simd.and`, `or`, and `xor` to
/// the storages and create the `Bool` back. One canonical form serves both,
/// and `struct.extract` and `struct.create` map it node by node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoolDomain {
    Bool,
    Storage,
}

impl BoolDomain {
    /// The domain of a value of type `meta`.
    pub fn of(meta: &MetaTy) -> Option<Self> {
        let ty = meta.as_value()?;
        if ty.kind().is_bool() {
            return Some(Self::Bool);
        }
        (*ty == Self::Storage.ty()).then_some(Self::Storage)
    }

    /// The type of a value of the domain.
    pub fn ty(self) -> Ty {
        match self {
            Self::Bool => Ty::bool(),
            Self::Storage => kgen_simd_ty(Dtype::Bool, 1),
        }
    }

    /// The meta-type of a value of the domain.
    pub fn meta(self) -> MetaTy {
        MetaTy::value(self.ty())
    }

    /// The other domain: a `Bool`'s storage, or the `Bool` a storage creates.
    #[must_use]
    pub const fn image(self) -> Self {
        match self {
            Self::Bool => Self::Storage,
            Self::Storage => Self::Bool,
        }
    }

    /// The constant of `value` in the domain.
    pub fn constant(self, value: bool) -> CtValue {
        match self {
            Self::Bool => CtValue::Bool(value),
            Self::Storage => CtValue::Simd {
                dtype: Dtype::Bool,
                lanes: vec![CtLane::Bool(value)],
            },
        }
    }
}
