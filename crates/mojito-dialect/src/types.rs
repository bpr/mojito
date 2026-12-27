//! Types as Pliron types, each named after its upstream type.
//!
//! [`import_type`] maps a [`TyKind`] to its `kgen`, `lit`, `pop`, or
//! builtin type, or to a `mojito` gap type where upstream has none, and
//! folds nothing. Each type holds every field its kind holds, so Pliron's
//! uniquing is exact identity: a type's parameter slots are
//! `kgen.param_expr` keys ([`ParamKey`]), whose identity keeps spellings and
//! decorations.
//!
//! No function maps a handle back to a [`Ty`]. A reader asks a handle what it
//! is with [`dyn_cast`] and [`isa`], as upstream reads an `mlir::Type`, and
//! matches on a parameter or an origin by its key's `get`.
//!
//! | `TyKind` | Pliron type |
//! |---|---|
//! | `Struct` | `lit.struct` |
//! | `KgenSimd`, `KgenAddressSimd` | `kgen.simd` |
//! | `KgenPointer` | `kgen.pointer` |
//! | `Ref` | `lit.ref` |
//! | `LitRefPack` | `lit.ref_pack` |
//! | `Param`, `SelfType`, `Assoc`, `Dependent` | `kgen.param` |
//! | `PopArray` | `pop.array` |
//! | `Tuple` | `kgen.struct` |
//! | `Variant` | `kgen.variant` |
//! | `ParamList` | `kgen.param_list` |
//! | `Trait` | `lit.trait` |
//! | `AnyTrait`, `AnyStruct` | `lit.meta` |
//! | `LitOrigin`, `LitOriginSet` | `lit.origin`, `lit.origin_set` |
//! | `I1`, `Ui8` | `builtin.integer` (`i1`, `ui8`) |
//! | `Index` | `mojito.index` (MLIR's builtin `index`) |
//! | `None`, `Never`, `KgenString`, `KgenDtype`, `KgenDeferred`, `KgenTarget`, `TypeType` | `kgen.none`, `kgen.never`, `kgen.string`, `kgen.dtype`, `kgen.deferred`, `kgen.target`, `kgen.type` |
//! | `PopIntLiteral`, `PopFloatLiteral` | `pop.int_literal`, `pop.float_literal` |
//! | `RuntimePack`, `VariadicPack`, `ComptimeList`, `Infer` | `mojito.runtime_pack`, `mojito.variadic_pack`, `mojito.comptime_list`, `mojito.infer` |
//! | `Func` | `kgen.func` ([`crate::kgen::func`]) |
//! | `GenericFunc`, `Generator` | `kgen.generator`, over a `kgen.func` for a `GenericFunc` |
//!
//! An `Overload` has no type: upstream resolves an overload set at its
//! reference, so import refuses one by name.

use std::cell::Ref;

use pliron::builtin::types::{IntegerType, Signedness};

use crate::mojito::IndexType;
use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::input_err_noloc;
use pliron::result::Result;
use pliron::r#type::{Type, TypeHandle};

use mojito_ast::ast::Dtype;
use mojito_types::origin::RefTy;
use mojito_types::types::{
    AddressSpaceSlot, ApplicationArgument, ArraySize, DependentType, OriginKind, SimdDtype,
    SimdWidth, Ty, TyArg, TyKind,
};

use crate::kgen::func::{import_func, import_generator};
use crate::kgen::param::{ParamKey, PayloadBinder, import_key};
use crate::kgen::types as kgen;
use crate::lit::origin::{OriginKey, TypedOrigin, import_origin, origin_type};
use crate::spelled::spelled_leaf;
use crate::{lit::types as lit, mojito, pop::types as pop};

/// The Pliron type standing for `ty` in `ctx`, children first.
pub fn import_type(ctx: &Context, ty: &Ty) -> Result<TypeHandle> {
    let types = |tys: &[Ty]| import_types(ctx, tys);
    Ok(match ty.kind() {
        TyKind::None => kgen::NoneType::get(ctx).into(),
        TyKind::Never => kgen::NeverType::get(ctx).into(),
        TyKind::KgenString => kgen::StringType::get(ctx).into(),
        TyKind::KgenDtype => kgen::DTypeType::get(ctx).into(),
        TyKind::KgenDeferred => kgen::DeferredType::get(ctx).into(),
        TyKind::KgenTarget => kgen::TargetType::get(ctx).into(),
        TyKind::TypeType => kgen::TypeType::get(ctx).into(),
        TyKind::PopIntLiteral => pop::IntLiteralType::get(ctx).into(),
        TyKind::PopFloatLiteral => pop::FloatLiteralType::get(ctx).into(),
        TyKind::LitOriginSet => lit::OriginSetType::get(ctx).into(),
        TyKind::Index => IndexType::get(ctx).into(),
        TyKind::I1 => IntegerType::get(ctx, 1, Signedness::Signless).into(),
        TyKind::Ui8 => IntegerType::get(ctx, 8, Signedness::Unsigned).into(),
        TyKind::Struct(symbol, args) => {
            lit::StructType::get(ctx, symbol.as_str().to_string(), import_ty_args(ctx, args)?)
                .into()
        }
        TyKind::KgenSimd { dtype, width } => kgen::SimdType::get(
            ctx,
            import_width(ctx, width)?,
            match dtype {
                SimdDtype::Known(dtype) => kgen::SimdDtypeSlot::Known(PayloadDtype(*dtype)),
                SimdDtype::Expr(expr) => kgen::SimdDtypeSlot::Expr(import_key(ctx, expr)?),
            },
        )
        .into(),
        TyKind::KgenAddressSimd { width } => {
            kgen::SimdType::get(ctx, import_width(ctx, width)?, kgen::SimdDtypeSlot::Address).into()
        }
        TyKind::KgenPointer {
            element,
            address_space,
        } => kgen::PointerType::get(
            ctx,
            import_type(ctx, element)?,
            PayloadAddressSpace::import(ctx, address_space)?,
        )
        .into(),
        TyKind::Ref(RefTy {
            referent,
            origin,
            mutability,
            address_space,
        }) => lit::RefType::get(
            ctx,
            import_type(ctx, referent)?,
            TypedOrigin::import(ctx, origin, mutability)?,
            PayloadAddressSpace::import(ctx, address_space)?,
        )
        .into(),
        TyKind::LitRefPack {
            elements,
            origin,
            mutability,
        } => lit::RefPackType::get(
            ctx,
            types(elements)?,
            TypedOrigin::import(ctx, origin, mutability)?,
        )
        .into(),
        TyKind::Param {
            binder,
            bounds,
            callable_bound,
            trait_param,
        } => kgen::ParamType::get(
            ctx,
            kgen::ParamTypeBody::Binder {
                binder: PayloadBinder::from_ref(binder),
                bounds: bounds.clone(),
                callable_bound: callable_bound
                    .as_ref()
                    .map(|bound| import_type(ctx, bound))
                    .transpose()?,
                trait_param: trait_param.as_deref().map(PayloadBinder::from_ref),
            },
        )
        .into(),
        TyKind::SelfType => kgen::ParamType::get(ctx, kgen::ParamTypeBody::SelfType).into(),
        TyKind::Assoc { base, name, args } => kgen::ParamType::get(
            ctx,
            kgen::ParamTypeBody::Assoc {
                base: import_type(ctx, base)?,
                name: name.clone(),
                args: import_ty_args(ctx, args)?,
            },
        )
        .into(),
        TyKind::Dependent(DependentType::Parameter(expr)) => {
            kgen::ParamType::get(ctx, kgen::ParamTypeBody::Expr(import_key(ctx, expr)?)).into()
        }
        TyKind::PopArray { size, element } => pop::ArrayType::get(
            ctx,
            match size {
                ArraySize::Known(size) => pop::ArraySizeSlot::Known(*size),
                ArraySize::Expr(expr) => pop::ArraySizeSlot::Expr(import_key(ctx, expr)?),
            },
            import_type(ctx, element)?,
        )
        .into(),
        TyKind::Tuple(elements) => kgen::StructType::get(ctx, types(elements)?).into(),
        TyKind::Variant(alternatives) => kgen::VariantType::get(ctx, types(alternatives)?).into(),
        TyKind::ParamList(element) => {
            kgen::ParamListType::get(ctx, import_type(ctx, element)?).into()
        }
        TyKind::Trait(traits) => lit::TraitType::get(ctx, traits.clone()).into(),
        TyKind::AnyTrait(traits) => {
            let traits = lit::TraitType::get(ctx, traits.clone()).into();
            lit::MetaType::get(ctx, traits).into()
        }
        TyKind::AnyStruct(inner) => {
            if matches!(inner.kind(), TyKind::Trait(_)) {
                return input_err_noloc!(
                    "`{ty}` is the struct metatype of a trait: `lit.meta<lit.trait<…>>` is the trait metatype `AnyTrait`"
                );
            }
            lit::MetaType::get(ctx, import_type(ctx, inner)?).into()
        }
        TyKind::LitOrigin(mutability) => origin_type(ctx, mutability)?,
        TyKind::RuntimePack(elements) => mojito::RuntimePackType::get(ctx, types(elements)?).into(),
        TyKind::VariadicPack(element) => {
            mojito::VariadicPackType::get(ctx, import_type(ctx, element)?).into()
        }
        TyKind::ComptimeList(element) => {
            mojito::ComptimeListType::get(ctx, import_type(ctx, element)?).into()
        }
        TyKind::Infer => mojito::InferType::get(ctx).into(),
        TyKind::Func(func) => import_func(ctx, func)?,
        TyKind::GenericFunc(generic) => {
            import_generator(ctx, &generic.decls, import_func(ctx, &generic.func)?)?
        }
        TyKind::Generator(generator) => {
            if matches!(generator.result.kind(), TyKind::Func(_)) {
                return input_err_noloc!(
                    "`{ty}` yields a function type: `!kgen.generator<…, !kgen.func>` is a `GenericFunc`"
                );
            }
            import_generator(ctx, &generator.params, import_type(ctx, &generator.result)?)?
        }
        TyKind::Overload(_) => {
            return input_err_noloc!(
                "`{ty}` is an overload set, which has no type: upstream resolves one at its reference"
            );
        }
    })
}

/// `handle` as a `T`, when it is one: upstream's `dyn_cast<T>`.
///
/// The type is borrowed from the context, not copied.
pub fn dyn_cast<T: Type>(ctx: &Context, handle: TypeHandle) -> Option<Ref<'_, T>> {
    Ref::filter_map(handle.deref(ctx), <dyn Type>::downcast_ref::<T>).ok()
}

/// Whether `handle` is a `T`: upstream's `isa<T>`.
pub fn isa<T: Type>(ctx: &Context, handle: TypeHandle) -> bool {
    handle.deref(ctx).is::<T>()
}

/// One argument of a struct type or an associated-type application
/// ([`TyArg`]).
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadTyArg {
    Ty(TypeHandle),
    Val(ParamKey),
    /// A `lit` origin attribute, with the kind of its type.
    #[format("`<` $origin `, ` $kind `>`")]
    Origin {
        origin: OriginKey,
        kind: PayloadOriginKind,
    },
}

impl ApplicationArgument for PayloadTyArg {
    fn is_origin_argument(&self) -> bool {
        matches!(self, Self::Origin { .. })
    }
}

/// An [`OriginKind`]: `!lit.origin` or `!lit.origin.set`. A [`Ty`] keeps no
/// `!lit.origin`'s mutability here (R3068).
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy, CloneIntoContext, StableHash)]
pub enum PayloadOriginKind {
    Origin,
    Set,
}

/// A [`Dtype`], spelled by its `DType.<name>`.
#[derive(Hash, PartialEq, Eq, Debug, Clone, Copy)]
pub struct PayloadDtype(pub Dtype);

spelled_leaf!(PayloadDtype, Dtype, "dtype", Dtype::name, Dtype::from_name);

/// An address-space slot ([`AddressSpaceSlot`]): upstream's `index`
/// parameter, a closed space or an `AddressSpace`-valued expression.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadAddressSpace {
    Known(u32),
    Expr(ParamKey),
}

impl PayloadAddressSpace {
    pub(crate) fn import(ctx: &Context, slot: &AddressSpaceSlot) -> Result<Self> {
        Ok(match slot {
            AddressSpaceSlot::Known(space) => Self::Known(*space),
            AddressSpaceSlot::Expr(expr) => Self::Expr(import_key(ctx, expr)?),
        })
    }
}

/// Save each argument in `ctx`, children first.
pub fn import_ty_args(ctx: &Context, args: &[TyArg]) -> Result<Vec<PayloadTyArg>> {
    args.iter()
        .map(|arg| {
            Ok(match arg {
                TyArg::Ty(ty) => PayloadTyArg::Ty(import_type(ctx, ty)?),
                TyArg::Val(expr) => PayloadTyArg::Val(import_key(ctx, expr)?),
                TyArg::Origin(origin, kind) => PayloadTyArg::Origin {
                    origin: import_origin(ctx, origin)?,
                    kind: match kind {
                        OriginKind::Origin => PayloadOriginKind::Origin,
                        OriginKind::Set => PayloadOriginKind::Set,
                    },
                },
            })
        })
        .collect()
}

/// Whether `handle` is a type of the vocabulary that carries no data.
pub(crate) fn is_dataless(ctx: &Context, handle: TypeHandle) -> bool {
    let ty = handle.deref(ctx);
    ty.is::<kgen::NoneType>()
        || ty.is::<kgen::NeverType>()
        || ty.is::<kgen::StringType>()
        || ty.is::<kgen::DTypeType>()
        || ty.is::<kgen::DeferredType>()
        || ty.is::<kgen::TargetType>()
        || ty.is::<kgen::TypeType>()
        || ty.is::<pop::IntLiteralType>()
        || ty.is::<pop::FloatLiteralType>()
        || ty.is::<lit::OriginSetType>()
        || ty.is::<IndexType>()
        || ty.is::<mojito::InferType>()
}

pub(crate) fn import_types(ctx: &Context, tys: &[Ty]) -> Result<Vec<TypeHandle>> {
    tys.iter().map(|ty| import_type(ctx, ty)).collect()
}

fn import_width(ctx: &Context, width: &SimdWidth) -> Result<kgen::SimdWidthSlot> {
    Ok(match width {
        SimdWidth::Known(width) => kgen::SimdWidthSlot::Known(*width),
        SimdWidth::Expr(expr) => kgen::SimdWidthSlot::Expr(import_key(ctx, expr)?),
    })
}

#[cfg(test)]
pub(crate) mod tests;
