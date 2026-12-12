//! MIR types as Pliron types, each named after its upstream type.
//!
//! [`import_type`] maps a [`TyKind`] to its `kgen`, `lit`, `pop`, or
//! builtin type, or to a `mojito` gap type where upstream has none;
//! [`export_type`] maps it back. Each type holds every field its kind
//! holds, so Pliron's uniquing is exact identity: a type's parameter slots
//! are `kgen.param_expr` keys ([`ParamKey`]), whose identity keeps
//! spellings and decorations. Export rebuilds each node raw through
//! [`Ty::new`] and folds nothing.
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
//! | `None`, `Never`, `KgenString`, `KgenDtype`, `KgenDeferred`, `KgenTarget`, `TypeType` | `kgen.none`, `kgen.never`, `kgen.string`, `kgen.dtype`, `kgen.deferred`, `kgen.target`, `kgen.type` |
//! | `PopIntLiteral`, `PopFloatLiteral` | `pop.int_literal`, `pop.float_literal` |
//! | `RuntimePack`, `VariadicPack`, `ComptimeList`, `Infer` | `mojito.runtime_pack`, `mojito.variadic_pack`, `mojito.comptime_list`, `mojito.infer` |
//! | `Index`, `Func`, `GenericFunc`, `Generator`, `Overload` | the interim `mojito.mir_ty` ([`MirTyType`]) |

use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::Context;
use pliron::derive::{CloneIntoContext, StableHash, format};
use pliron::printable::Printable;
use pliron::result::Result;
use pliron::r#type::{Type, TypeHandle};
use pliron::{input_err_noloc, input_error_noloc};

use mojito_ast::ast::Dtype;
use mojito_types::origin::{Mutability, Origin, RefTy};
use mojito_types::param_expr::ParamContext;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    AddressSpaceSlot, ArraySize, DependentType, LitOriginMut, OriginKind, SimdDtype, SimdWidth, Ty,
    TyArg, TyKind,
};

use crate::carrier::{Encoded, MirTyType};
use crate::kgen::param::{ParamKey, PayloadBinder, export_key, import_key};
use crate::kgen::types as kgen;
use crate::spelled::spelled_leaf;
use crate::{lit::types as lit, mojito, pop::types as pop};

/// The Pliron type standing for `ty` in `ctx`, children first.
///
/// Must not run inside a package's type-section encoding scope
/// (`mojito_types::type_section`), where a type encodes as a section index.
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
            Encoded::new(origin)?,
            PayloadMutability::import(mutability),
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
            Encoded::new(origin)?,
            PayloadMutability::import(mutability),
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
        TyKind::LitOrigin(mutability) => lit::OriginType::get(
            ctx,
            match mutability {
                LitOriginMut::Known(mutable) => lit::OriginMutSlot::Known(*mutable),
                LitOriginMut::Expr(expr) => lit::OriginMutSlot::Expr(import_key(ctx, expr)?),
            },
        )
        .into(),
        TyKind::RuntimePack(elements) => mojito::RuntimePackType::get(ctx, types(elements)?).into(),
        TyKind::VariadicPack(element) => {
            mojito::VariadicPackType::get(ctx, import_type(ctx, element)?).into()
        }
        TyKind::ComptimeList(element) => {
            mojito::ComptimeListType::get(ctx, import_type(ctx, element)?).into()
        }
        TyKind::Infer => mojito::InferType::get(ctx).into(),
        TyKind::Index
        | TyKind::Func(_)
        | TyKind::GenericFunc(_)
        | TyKind::Generator(_)
        | TyKind::Overload(_) => MirTyType::handle(ctx, ty)?,
    })
}

/// The MIR type `handle` stands for, interned in `params`. Every node below
/// the root is rebuilt raw ([`Ty::new`]); a Pliron type outside the
/// vocabulary [`import_type`] produces is refused by name.
pub fn export_type(ctx: &Context, params: &ParamContext, handle: TypeHandle) -> Result<Ty> {
    export_raw(ctx, params, handle).map(|ty| params.intern_ty(&ty))
}

/// One argument of a struct type or an associated-type application
/// ([`TyArg`]).
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadTyArg {
    Ty(TypeHandle),
    Val(ParamKey),
    /// An origin, an encoded leaf until the `lit` origin attributes land.
    #[format("`<` $origin `, ` $kind `>`")]
    Origin {
        origin: Encoded<Origin>,
        kind: PayloadOriginKind,
    },
}

/// An [`OriginKind`]: `!lit.origin` or `!lit.origin.set`.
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

/// A reference's permission ([`Mutability`]): upstream's `!lit.origin<m>`
/// holds it as the origin's type, a closed `i1` or the `Bool` binder that
/// decides it.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadMutability {
    Immutable,
    Mutable,
    Param(PayloadBinder),
}

impl PayloadMutability {
    fn import(mutability: &Mutability) -> Self {
        match mutability {
            Mutability::Immutable => Self::Immutable,
            Mutability::Mutable => Self::Mutable,
            Mutability::Param(binder) => Self::Param(PayloadBinder::from_ref(binder)),
        }
    }

    fn export(&self) -> Result<Mutability> {
        Ok(match self {
            Self::Immutable => Mutability::Immutable,
            Self::Mutable => Mutability::Mutable,
            Self::Param(binder) => Mutability::param(binder.reference()?),
        })
    }
}

/// An address-space slot ([`AddressSpaceSlot`]): upstream's `index`
/// parameter, a closed space or an `AddressSpace`-valued expression.
#[format]
#[derive(Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, StableHash)]
pub enum PayloadAddressSpace {
    Known(u32),
    Expr(ParamKey),
}

impl PayloadAddressSpace {
    fn import(ctx: &Context, slot: &AddressSpaceSlot) -> Result<Self> {
        Ok(match slot {
            AddressSpaceSlot::Known(space) => Self::Known(*space),
            AddressSpaceSlot::Expr(expr) => Self::Expr(import_key(ctx, expr)?),
        })
    }

    fn export(&self, ctx: &Context, params: &ParamContext) -> Result<AddressSpaceSlot> {
        Ok(match self {
            Self::Known(space) => AddressSpaceSlot::Known(*space),
            Self::Expr(key) => AddressSpaceSlot::Expr(export_key(ctx, params, *key)?),
        })
    }
}

/// Save each argument in `ctx`, children first.
pub(crate) fn import_ty_args(ctx: &Context, args: &[TyArg]) -> Result<Vec<PayloadTyArg>> {
    args.iter()
        .map(|arg| {
            Ok(match arg {
                TyArg::Ty(ty) => PayloadTyArg::Ty(import_type(ctx, ty)?),
                TyArg::Val(expr) => PayloadTyArg::Val(import_key(ctx, expr)?),
                TyArg::Origin(origin, kind) => PayloadTyArg::Origin {
                    origin: Encoded::new(origin)?,
                    kind: match kind {
                        OriginKind::Origin => PayloadOriginKind::Origin,
                        OriginKind::Set => PayloadOriginKind::Set,
                    },
                },
            })
        })
        .collect()
}

/// The arguments `args` hold, their expressions rebuilt into `params`.
pub(crate) fn export_ty_args(
    ctx: &Context,
    params: &ParamContext,
    args: &[PayloadTyArg],
) -> Result<Vec<TyArg>> {
    args.iter()
        .map(|arg| {
            Ok(match arg {
                PayloadTyArg::Ty(handle) => TyArg::Ty(export_type(ctx, params, *handle)?),
                PayloadTyArg::Val(key) => TyArg::Val(export_key(ctx, params, *key)?),
                PayloadTyArg::Origin { origin, kind } => TyArg::Origin(
                    origin.decode()?,
                    match kind {
                        PayloadOriginKind::Origin => OriginKind::Origin,
                        PayloadOriginKind::Set => OriginKind::Set,
                    },
                ),
            })
        })
        .collect()
}

fn import_types(ctx: &Context, tys: &[Ty]) -> Result<Vec<TypeHandle>> {
    tys.iter().map(|ty| import_type(ctx, ty)).collect()
}

fn import_width(ctx: &Context, width: &SimdWidth) -> Result<kgen::SimdWidthSlot> {
    Ok(match width {
        SimdWidth::Known(width) => kgen::SimdWidthSlot::Known(*width),
        SimdWidth::Expr(expr) => kgen::SimdWidthSlot::Expr(import_key(ctx, expr)?),
    })
}

/// The node `handle` stands for, built raw.
fn export_raw(ctx: &Context, params: &ParamContext, handle: TypeHandle) -> Result<Ty> {
    let ty = |handle: TypeHandle| export_type(ctx, params, handle);
    let types = |handles: &[TypeHandle]| {
        handles
            .iter()
            .map(|handle| ty(*handle))
            .collect::<Result<Vec<_>>>()
    };
    let key = |key: ParamKey| export_key(ctx, params, key);
    let kind = if let Some(dataless) = dataless_kind(ctx, handle) {
        dataless
    } else if let Some(integer) = read::<IntegerType>(ctx, handle) {
        match (integer.width(), integer.signedness()) {
            (1, Signedness::Signless) => TyKind::I1,
            (8, Signedness::Unsigned) => TyKind::Ui8,
            _ => {
                return input_err_noloc!(
                    "`{}` is no MIR type: only `i1` and `ui8` are",
                    handle.disp(ctx)
                );
            }
        }
    } else if let Some(lit::StructType { symbol, args }) = read(ctx, handle) {
        TyKind::Struct(SymbolRef::new(symbol), export_ty_args(ctx, params, &args)?)
    } else if let Some(kgen::SimdType { width, dtype }) = read(ctx, handle) {
        let width = match width {
            kgen::SimdWidthSlot::Known(width) => SimdWidth::Known(width),
            kgen::SimdWidthSlot::Expr(expr) => SimdWidth::Expr(key(expr)?),
        };
        match dtype {
            kgen::SimdDtypeSlot::Known(dtype) => TyKind::KgenSimd {
                dtype: SimdDtype::Known(dtype.0),
                width,
            },
            kgen::SimdDtypeSlot::Expr(expr) => TyKind::KgenSimd {
                dtype: SimdDtype::Expr(key(expr)?),
                width,
            },
            kgen::SimdDtypeSlot::Address => TyKind::KgenAddressSimd { width },
        }
    } else if let Some(kgen::PointerType {
        element,
        address_space,
    }) = read(ctx, handle)
    {
        TyKind::KgenPointer {
            element: ty(element)?,
            address_space: address_space.export(ctx, params)?,
        }
    } else if let Some(lit::RefType {
        referent,
        origin,
        mutability,
        address_space,
    }) = read(ctx, handle)
    {
        TyKind::Ref(RefTy {
            referent: ty(referent)?,
            origin: origin.decode()?,
            mutability: mutability.export()?,
            address_space: address_space.export(ctx, params)?,
        })
    } else if let Some(lit::RefPackType {
        elements,
        origin,
        mutability,
    }) = read(ctx, handle)
    {
        TyKind::LitRefPack {
            elements: types(&elements)?,
            origin: origin.decode()?,
            mutability: mutability.export()?,
        }
    } else if let Some(kgen::ParamType(body)) = read(ctx, handle) {
        match body {
            kgen::ParamTypeBody::Binder {
                binder,
                bounds,
                callable_bound,
                trait_param,
            } => TyKind::Param {
                binder: binder.reference()?,
                bounds,
                callable_bound: callable_bound.map(ty).transpose()?,
                trait_param: trait_param
                    .map(|binder| binder.reference().map(Box::new))
                    .transpose()?,
            },
            kgen::ParamTypeBody::SelfType => TyKind::SelfType,
            kgen::ParamTypeBody::Assoc { base, name, args } => TyKind::Assoc {
                base: ty(base)?,
                name,
                args: export_ty_args(ctx, params, &args)?,
            },
            kgen::ParamTypeBody::Expr(expr) => {
                TyKind::Dependent(DependentType::Parameter(key(expr)?))
            }
        }
    } else if let Some(pop::ArrayType { size, element }) = read(ctx, handle) {
        TyKind::PopArray {
            size: match size {
                pop::ArraySizeSlot::Known(size) => ArraySize::Known(size),
                pop::ArraySizeSlot::Expr(expr) => ArraySize::Expr(key(expr)?),
            },
            element: ty(element)?,
        }
    } else if let Some(kgen::StructType(elements)) = read(ctx, handle) {
        TyKind::Tuple(types(&elements)?)
    } else if let Some(kgen::VariantType(alternatives)) = read(ctx, handle) {
        TyKind::Variant(types(&alternatives)?)
    } else if let Some(kgen::ParamListType(element)) = read(ctx, handle) {
        TyKind::ParamList(ty(element)?)
    } else if let Some(lit::TraitType(traits)) = read(ctx, handle) {
        TyKind::Trait(traits)
    } else if let Some(lit::MetaType(inner)) = read(ctx, handle) {
        match read::<lit::TraitType>(ctx, inner) {
            Some(lit::TraitType(traits)) => TyKind::AnyTrait(traits),
            None => TyKind::AnyStruct(ty(inner)?),
        }
    } else if let Some(lit::OriginType(mutability)) = read(ctx, handle) {
        TyKind::LitOrigin(match mutability {
            lit::OriginMutSlot::Known(mutable) => LitOriginMut::Known(mutable),
            lit::OriginMutSlot::Expr(expr) => LitOriginMut::Expr(key(expr)?),
        })
    } else if let Some(mojito::RuntimePackType(elements)) = read(ctx, handle) {
        TyKind::RuntimePack(types(&elements)?)
    } else if let Some(mojito::VariadicPackType(element)) = read(ctx, handle) {
        TyKind::VariadicPack(ty(element)?)
    } else if let Some(mojito::ComptimeListType(element)) = read(ctx, handle) {
        TyKind::ComptimeList(ty(element)?)
    } else if read::<MirTyType>(ctx, handle).is_some() {
        return MirTyType::ty(ctx, handle);
    } else {
        return Err(input_error_noloc!("`{}` is no MIR type", handle.disp(ctx)));
    };
    Ok(Ty::new(kind))
}

/// The kind of a type that carries no data, when `handle` is one.
fn dataless_kind(ctx: &Context, handle: TypeHandle) -> Option<TyKind> {
    let ty = handle.deref(ctx);
    Some(if ty.is::<kgen::NoneType>() {
        TyKind::None
    } else if ty.is::<kgen::NeverType>() {
        TyKind::Never
    } else if ty.is::<kgen::StringType>() {
        TyKind::KgenString
    } else if ty.is::<kgen::DTypeType>() {
        TyKind::KgenDtype
    } else if ty.is::<kgen::DeferredType>() {
        TyKind::KgenDeferred
    } else if ty.is::<kgen::TargetType>() {
        TyKind::KgenTarget
    } else if ty.is::<kgen::TypeType>() {
        TyKind::TypeType
    } else if ty.is::<pop::IntLiteralType>() {
        TyKind::PopIntLiteral
    } else if ty.is::<pop::FloatLiteralType>() {
        TyKind::PopFloatLiteral
    } else if ty.is::<lit::OriginSetType>() {
        TyKind::LitOriginSet
    } else if ty.is::<mojito::InferType>() {
        TyKind::Infer
    } else {
        return None;
    })
}

/// A copy of the type `handle` names, when it is a `T`. The copy lets
/// export recurse without holding the context's borrow.
fn read<T: Type + Clone>(ctx: &Context, handle: TypeHandle) -> Option<T> {
    handle.deref(ctx).downcast_ref::<T>().cloned()
}

#[cfg(test)]
mod tests;
