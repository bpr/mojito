//! The edge between the check's rules that read a dialect's type and those
//! still over a `Ty`.
//!
//! A rule over handles is asked with a `Ty` by a caller that no slice of stage
//! W7 (`docs/pliron-backend-pivot-plan.md`) has moved yet, and answers with
//! one. A [`Seam`] turns a `Ty`, a parameter, or an origin into its node and
//! back. The way back is what `import_*` of the dialects undoes, exactly: a
//! node holds every field its `Ty` holds, so `ty(handle(t))` is `t`.
//!
//! The dialects have no way back, since nothing below the check reads a `Ty`.
//! This one goes with its last caller, as every caller becomes one over
//! handles.

mod origins;
mod params;
mod signatures;

use std::cell::RefCell;

use mojito_dialect::kgen::param::value::PayloadValue;
use mojito_dialect::kgen::param::{ParamKey, import_meta, import_param};
use mojito_dialect::kgen::pog::{CallableDefaultKey, ConstraintKey, import_constraint};
use mojito_dialect::kgen::types as kgen;
use mojito_dialect::lit::origin::{OriginKey, PayloadSeg, TypedOrigin, import_origin, import_path};
use mojito_dialect::lit::types as lit;
use mojito_dialect::mojito::{self, IndexType};
use mojito_dialect::pop::types as pop;
use mojito_dialect::types::{
    PayloadAddressSpace, PayloadOriginKind, PayloadTyArg, dyn_cast, import_ty_args, import_type,
    isa,
};
use mojito_types::ct::CtValue;
use mojito_types::origin::{Mutability, Origin, OriginSeg, RefTy};
use mojito_types::param_expr::{MetaTy, ParamExpr};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    AddressSpaceSlot, ArraySize, CallableDefault, DependentType, GenericConstraint, OriginKind,
    ParamDecl, SimdDtype, SimdWidth, Ty, TyArg, TyKind,
};
use pliron::builtin::types::{IntegerType, Signedness};
use pliron::context::Context;
use pliron::printable::Printable;
use pliron::r#type::TypeHandle;
use pliron::utils::table::HMap;
use pliron::{input_err_noloc, input_error_noloc};

use super::{AstType, SignatureTypes, TableType};

/// The two forms of the types a check's rules have been asked of, each made
/// from the other once.
pub struct Seam<'c> {
    ctx: &'c Context,
    /// Each `Ty`'s node by the address of the `Ty`'s own, which the entry
    /// keeps alive.
    handles: RefCell<HMap<usize, (Ty, TypeHandle)>>,
    types: RefCell<HMap<TypeHandle, Ty>>,
    params: RefCell<HMap<ParamKey, ParamExpr>>,
}

impl<'c> Seam<'c> {
    #[must_use]
    pub fn new(ctx: &'c Context) -> Self {
        Self {
            ctx,
            handles: RefCell::default(),
            types: RefCell::default(),
            params: RefCell::default(),
        }
    }

    /// The context every node here is of.
    #[must_use]
    pub const fn ctx(&self) -> &'c Context {
        self.ctx
    }

    /// `ty` as the dialects hold it.
    ///
    /// # Errors
    ///
    /// A type no dialect has, the struct metatype of a trait among them, naming
    /// it.
    pub fn handle(&self, ty: &Ty) -> Result<AstType, String> {
        if let Some((_, handle)) = self.handles.borrow().get(&ty.address()) {
            return Ok(AstType(*handle));
        }
        let handle = import_type(self.ctx, ty)
            .map_err(|error| format!("no dialect type for `{ty}`: {}", error.disp(self.ctx)))?;
        self.handles
            .borrow_mut()
            .insert(ty.address(), (ty.clone(), handle));
        self.types
            .borrow_mut()
            .entry(handle)
            .or_insert_with(|| ty.clone());
        Ok(AstType(handle))
    }

    /// `ty` as a rule of what a type conforms to is asked of it.
    ///
    /// The struct metatype of a trait (`AnyStruct`), which alone has no handle,
    /// is asked as a function that is not thin.
    #[must_use]
    pub fn asked(&self, ty: &Ty) -> AstType {
        self.handle(ty)
            .unwrap_or_else(|_| AstType(SignatureTypes::default().function(self.ctx)))
    }

    /// The `Ty` that `handle` is the node of.
    ///
    /// # Errors
    ///
    /// A type that no value and no parameter of a program has.
    pub fn ty(&self, handle: AstType) -> Result<Ty, String> {
        self.exported(handle.0)
            .map_err(|error| error.disp(self.ctx).to_string())
    }

    /// `handle` as a declaration table holds it, with the `Ty` it is the node
    /// of.
    ///
    /// # Errors
    ///
    /// Those of [`Self::ty`].
    pub fn table(&self, handle: AstType) -> Result<TableType, String> {
        self.ty(handle).map(|ty| TableType::paired(handle, ty))
    }

    /// The `ParamDecl`s of the parameters `list` declares, a parameter list's
    /// handle ([`TableParams::handle`]).
    ///
    /// # Errors
    ///
    /// Those of [`Self::ty`].
    pub fn declared(&self, list: AstType) -> Result<Vec<ParamDecl>, String> {
        let list = self.ty(list)?;
        Ok(list.generator_params().map_or_default(<[_]>::to_vec))
    }

    /// The collector over the element types `elements`.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn runtime_pack(&self, elements: &[Ty]) -> Result<Ty, String> {
        self.handles_of(elements).and_then(|elements| {
            self.ty(AstType(
                mojito::RuntimePackType::get(self.ctx, elements).into(),
            ))
        })
    }

    /// The storage of a tuple of the element types `elements`.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn tuple_storage(&self, elements: &[Ty]) -> Result<Ty, String> {
        self.handles_of(elements)
            .and_then(|elements| self.ty(AstType(kgen::StructType::get(self.ctx, elements).into())))
    }

    /// The reference `reference` is the record of.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn held_ref(&self, reference: &RefTy) -> Result<lit::RefType, String> {
        Ok(lit::RefType {
            referent: self.handle(&reference.referent)?.0,
            origin: self.typed(&reference.origin, &reference.mutability)?,
            address_space: self.address_space(&reference.address_space)?,
        })
    }

    /// The type of the reference `reference` describes.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn reference_ty(&self, reference: &RefTy) -> Result<Ty, String> {
        self.reference_to(
            self.handle(&reference.referent)?,
            (&reference.origin, &reference.mutability),
            &reference.address_space,
        )
        .and_then(|reference| self.ty(reference))
    }

    /// The type of a reference to `referent` at `origin`, of the permission
    /// `mutability`, in `address_space`.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn reference_to(
        &self,
        referent: AstType,
        (origin, mutability): (&Origin, &Mutability),
        address_space: &AddressSpaceSlot,
    ) -> Result<AstType, String> {
        let space = self.address_space(address_space)?;
        let origin = self.typed(origin, mutability)?;
        Ok(AstType(
            lit::RefType::get(self.ctx, referent.0, origin, space).into(),
        ))
    }

    /// The `Pointer` to `element` at `origin`, of the permission `mutability`,
    /// in `address_space`.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn pointer_to(
        &self,
        element: AstType,
        (origin, mutability): (&Origin, &Mutability),
        address_space: &AddressSpaceSlot,
    ) -> Result<AstType, String> {
        let reference = lit::RefType {
            referent: element.0,
            origin: self.typed(origin, mutability)?,
            address_space: self.address_space(address_space)?,
        };
        AstType::pointer_over(self.ctx, &reference)
            .ok_or_else(|| format!("no `Pointer` holds a reference at `{origin}`"))
    }

    /// `space` as the dialects hold it.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn address_space(&self, space: &AddressSpaceSlot) -> Result<PayloadAddressSpace, String> {
        Ok(match space {
            AddressSpaceSlot::Known(space) => PayloadAddressSpace::Known(*space),
            AddressSpaceSlot::Expr(space) => PayloadAddressSpace::Expr(self.key(space)?),
        })
    }

    /// `width` as the dialects hold it.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn width(&self, width: &SimdWidth) -> Result<kgen::SimdWidthSlot, String> {
        Ok(match width {
            SimdWidth::Known(lanes) => kgen::SimdWidthSlot::Known(*lanes),
            SimdWidth::Expr(length) => kgen::SimdWidthSlot::Expr(self.key(length)?),
        })
    }

    /// `meta`, the type of a parameter, as the dialects hold it.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn meta_type(&self, meta: &MetaTy) -> Result<TypeHandle, String> {
        import_meta(self.ctx, meta).map_err(|error| error.disp(self.ctx).to_string())
    }

    /// The reference `ty` is the type of. `None` for a type that is no
    /// `!lit.ref`.
    #[must_use]
    pub fn held_reference(&self, ty: AstType) -> Option<RefTy> {
        let held = ty.dyn_cast::<lit::RefType>(self.ctx)?;
        self.exported_reference(&held).ok()
    }

    /// The record of the reference `held` is.
    ///
    /// # Errors
    ///
    /// Those of [`Self::ty`].
    pub fn reference_record(&self, held: &lit::RefType) -> Result<RefTy, String> {
        self.exported_reference(held)
            .map_err(|error| error.disp(self.ctx).to_string())
    }

    /// `argument` as the dialects hold it.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn argument(&self, argument: &TyArg) -> Result<PayloadTyArg, String> {
        if let TyArg::Ty(ty) = argument {
            return self.handle(ty).map(|ty| PayloadTyArg::Ty(ty.0));
        }
        import_ty_args(self.ctx, std::slice::from_ref(argument))
            .map(|mut arguments| arguments.remove(0))
            .map_err(|error| error.disp(self.ctx).to_string())
    }

    /// `arguments` as the dialects hold them.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn argument_nodes(&self, arguments: &[TyArg]) -> Result<Vec<PayloadTyArg>, String> {
        (arguments.iter())
            .map(|argument| self.argument(argument))
            .collect()
    }

    /// The arguments that `arguments` are the nodes of.
    ///
    /// # Errors
    ///
    /// Those of [`Self::ty`].
    pub fn arguments(&self, arguments: &[PayloadTyArg]) -> Result<Vec<TyArg>, String> {
        self.exported_arguments(arguments)
            .map_err(|error| error.disp(self.ctx).to_string())
    }

    /// The value argument `expr` is ([`PayloadTyArg::value`]).
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn value_argument(&self, expr: &ParamExpr) -> Result<PayloadTyArg, String> {
        self.key(expr).map(|key| PayloadTyArg::value(self.ctx, key))
    }

    /// The value a parameter bound to `argument` takes
    /// ([`PayloadTyArg::bound_value`]), as the check's rules over a
    /// `ParamExpr` read it.
    #[must_use]
    pub fn bound_value(&self, argument: &PayloadTyArg) -> Option<ParamExpr> {
        self.param(argument.bound_value(self.ctx)?).ok()
    }

    /// The constant `argument` is ([`PayloadTyArg::as_constant`]), as the
    /// check's rules over a `CtValue` read it.
    #[must_use]
    pub fn argument_constant(&self, argument: &PayloadTyArg) -> Option<CtValue> {
        self.constant(argument.as_constant(self.ctx)?).ok()
    }

    /// `expr` as the dialects hold it.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn key(&self, expr: &ParamExpr) -> Result<ParamKey, String> {
        import_param(self.ctx, expr)
            .map(|attr| attr.0)
            .map_err(|error| error.disp(self.ctx).to_string())
    }

    /// The `ParamExpr` that `key` is the node of.
    ///
    /// # Errors
    ///
    /// Those of [`Self::ty`].
    pub fn param(&self, key: ParamKey) -> Result<ParamExpr, String> {
        self.exported_param(key)
            .map_err(|error| error.disp(self.ctx).to_string())
    }

    /// The constant that `value` is the attribute of.
    ///
    /// # Errors
    ///
    /// Those of [`Self::ty`].
    pub fn constant(&self, value: &PayloadValue) -> Result<CtValue, String> {
        self.value(value)
            .map_err(|error| error.disp(self.ctx).to_string())
    }

    /// `constraint`, a `where` clause, as the dialects hold it.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn clause(&self, constraint: &GenericConstraint) -> Result<ConstraintKey, String> {
        import_constraint(self.ctx, constraint).map_err(|error| error.disp(self.ctx).to_string())
    }

    /// The `where` clause that `clause` is the node of.
    ///
    /// # Errors
    ///
    /// Those of [`Self::ty`].
    pub fn constraint(&self, clause: ConstraintKey) -> Result<GenericConstraint, String> {
        self.exported_constraint(clause)
            .map_err(|error| error.disp(self.ctx).to_string())
    }

    /// The default of a callable parameter that `default` is the node of.
    ///
    /// # Errors
    ///
    /// Those of [`Self::ty`].
    pub fn callable_default(&self, default: CallableDefaultKey) -> Result<CallableDefault, String> {
        self.exported_callable(default)
            .map_err(|error| error.disp(self.ctx).to_string())
    }

    /// `origin` as the dialects hold it.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn origin_key(&self, origin: &Origin) -> Result<OriginKey, String> {
        import_origin(self.ctx, origin).map_err(|error| error.disp(self.ctx).to_string())
    }

    /// The `Origin` that `key` is the node of.
    ///
    /// # Errors
    ///
    /// Those of [`Self::ty`].
    pub fn origin(&self, key: OriginKey) -> Result<Origin, String> {
        self.exported_origin(key)
            .map_err(|error| error.disp(self.ctx).to_string())
    }

    /// The origin of a reference and the permission its type holds.
    ///
    /// # Errors
    ///
    /// Those of [`Self::ty`].
    pub fn reference(&self, typed: &TypedOrigin) -> Result<(Origin, Mutability), String> {
        self.typed_origin(typed)
            .map_err(|error| error.disp(self.ctx).to_string())
    }

    /// The permission a reference as mutable as `slot` has.
    ///
    /// # Errors
    ///
    /// Those of [`Self::ty`].
    pub fn mutability(&self, slot: &lit::OriginMutSlot) -> Result<Mutability, String> {
        self.slot_mutability(slot)
            .map_err(|error| error.disp(self.ctx).to_string())
    }

    /// `mutability` as the type of a reference's origin holds it.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn mutability_slot(&self, mutability: &Mutability) -> Result<lit::OriginMutSlot, String> {
        lit::OriginMutSlot::import(self.ctx, mutability)
            .map_err(|error| error.disp(self.ctx).to_string())
    }

    /// The path that `path` is the steps of.
    ///
    /// # Errors
    ///
    /// Those of [`Self::ty`].
    pub fn path(&self, path: &[PayloadSeg]) -> Result<Vec<OriginSeg>, String> {
        self.exported_path(path)
            .map_err(|error| error.disp(self.ctx).to_string())
    }

    /// `path` as the dialects hold it.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn path_steps(&self, path: &[OriginSeg]) -> Result<Vec<PayloadSeg>, String> {
        import_path(self.ctx, path).map_err(|error| error.disp(self.ctx).to_string())
    }

    /// `origin` as a reference of the permission `mutability` holds it.
    ///
    /// # Errors
    ///
    /// Those of [`Self::handle`].
    pub fn typed(&self, origin: &Origin, mutability: &Mutability) -> Result<TypedOrigin, String> {
        TypedOrigin::import(self.ctx, origin, mutability)
            .map_err(|error| error.disp(self.ctx).to_string())
    }

    fn handles_of(&self, types: &[Ty]) -> Result<Vec<TypeHandle>, String> {
        types
            .iter()
            .map(|ty| self.handle(ty).map(|ty| ty.0))
            .collect()
    }

    fn exported(&self, handle: TypeHandle) -> pliron::result::Result<Ty> {
        if let Some(ty) = self.types.borrow().get(&handle) {
            return Ok(ty.clone());
        }
        let ty = Ty::new(self.kind(handle)?);
        self.types.borrow_mut().insert(handle, ty.clone());
        Ok(ty)
    }

    fn exported_each(&self, handles: &[TypeHandle]) -> pliron::result::Result<Vec<Ty>> {
        handles
            .iter()
            .map(|handle| self.exported(*handle))
            .collect()
    }

    fn exported_arguments(&self, args: &[PayloadTyArg]) -> pliron::result::Result<Vec<TyArg>> {
        args.iter()
            .map(|arg| {
                Ok(match arg {
                    PayloadTyArg::Ty(handle) => TyArg::Ty(self.exported(*handle)?),
                    PayloadTyArg::Val(key) => TyArg::Val(self.exported_param(*key)?),
                    PayloadTyArg::Origin { origin, kind } => TyArg::Origin(
                        self.exported_origin(*origin)?,
                        match kind {
                            PayloadOriginKind::Origin => OriginKind::Origin,
                            PayloadOriginKind::Set => OriginKind::Set,
                        },
                    ),
                })
            })
            .collect()
    }

    fn exported_space(
        &self,
        space: &PayloadAddressSpace,
    ) -> pliron::result::Result<AddressSpaceSlot> {
        Ok(match space {
            PayloadAddressSpace::Known(space) => AddressSpaceSlot::Known(*space),
            PayloadAddressSpace::Expr(key) => AddressSpaceSlot::Expr(self.exported_param(*key)?),
        })
    }

    fn exported_reference(&self, held: &lit::RefType) -> pliron::result::Result<RefTy> {
        let (origin, mutability) = self.typed_origin(&held.origin)?;
        Ok(RefTy {
            referent: self.exported(held.referent)?,
            origin,
            mutability,
            address_space: self.exported_space(&held.address_space)?,
        })
    }

    /// The variant `handle` stands for, as it was built.
    fn kind(&self, handle: TypeHandle) -> pliron::result::Result<TyKind> {
        let ctx = self.ctx;
        let ty = |handle: TypeHandle| self.exported(handle);
        let types = |handles: &[TypeHandle]| self.exported_each(handles);
        let key = |key: ParamKey| self.exported_param(key);
        Ok(if let Some(dataless) = dataless_kind(ctx, handle) {
            dataless
        } else if let Some(integer) = dyn_cast::<IntegerType>(ctx, handle) {
            match (integer.width(), integer.signedness()) {
                (1, Signedness::Signless) => TyKind::I1,
                (8, Signedness::Unsigned) => TyKind::Ui8,
                _ => {
                    return input_err_noloc!(
                        "`{}` is no type a value has: only `i1` and `ui8` are",
                        handle.disp(ctx)
                    );
                }
            }
        } else if let Some(held) = dyn_cast::<lit::StructType>(ctx, handle) {
            TyKind::Struct(
                SymbolRef::new(held.symbol.clone()),
                self.exported_arguments(&held.args)?,
            )
        } else if let Some(held) = dyn_cast::<kgen::SimdType>(ctx, handle) {
            let width = match &held.width {
                kgen::SimdWidthSlot::Known(width) => SimdWidth::Known(*width),
                kgen::SimdWidthSlot::Expr(expr) => SimdWidth::Expr(key(*expr)?),
            };
            match &held.dtype {
                kgen::SimdDtypeSlot::Known(dtype) => TyKind::KgenSimd {
                    dtype: SimdDtype::Known(dtype.0),
                    width,
                },
                kgen::SimdDtypeSlot::Expr(expr) => TyKind::KgenSimd {
                    dtype: SimdDtype::Expr(key(*expr)?),
                    width,
                },
                kgen::SimdDtypeSlot::Address => TyKind::KgenAddressSimd { width },
            }
        } else if let Some(held) = dyn_cast::<kgen::PointerType>(ctx, handle) {
            TyKind::KgenPointer {
                element: ty(held.element)?,
                address_space: self.exported_space(&held.address_space)?,
            }
        } else if let Some(held) = dyn_cast::<lit::RefType>(ctx, handle) {
            TyKind::Ref(self.exported_reference(&held)?)
        } else if let Some(held) = dyn_cast::<lit::RefPackType>(ctx, handle) {
            let (origin, mutability) = self.typed_origin(&held.origin)?;
            TyKind::LitRefPack {
                elements: types(&held.elements)?,
                origin,
                mutability,
            }
        } else if let Some(held) = dyn_cast::<kgen::ParamType>(ctx, handle) {
            match &held.0 {
                kgen::ParamTypeBody::Binder {
                    binder,
                    bounds,
                    callable_bound,
                    trait_param,
                } => TyKind::Param {
                    binder: binder.reference()?,
                    bounds: bounds.clone(),
                    callable_bound: callable_bound.map(ty).transpose()?,
                    trait_param: trait_param
                        .as_ref()
                        .map(|binder| binder.reference().map(Box::new))
                        .transpose()?,
                },
                kgen::ParamTypeBody::SelfType => TyKind::SelfType,
                kgen::ParamTypeBody::Assoc { base, name, args } => TyKind::Assoc {
                    base: ty(*base)?,
                    name: name.clone(),
                    args: self.exported_arguments(args)?,
                },
                kgen::ParamTypeBody::Expr(expr) => {
                    TyKind::Dependent(DependentType::Parameter(key(*expr)?))
                }
            }
        } else if let Some(held) = dyn_cast::<pop::ArrayType>(ctx, handle) {
            TyKind::PopArray {
                size: match &held.size {
                    pop::ArraySizeSlot::Known(size) => ArraySize::Known(*size),
                    pop::ArraySizeSlot::Expr(expr) => ArraySize::Expr(key(*expr)?),
                },
                element: ty(held.element)?,
            }
        } else if let Some(held) = dyn_cast::<kgen::StructType>(ctx, handle) {
            TyKind::Tuple(types(&held.0)?)
        } else if let Some(held) = dyn_cast::<kgen::VariantType>(ctx, handle) {
            TyKind::Variant(types(&held.0)?)
        } else if let Some(held) = dyn_cast::<kgen::ParamListType>(ctx, handle) {
            TyKind::ParamList(ty(held.0)?)
        } else if let Some(held) = dyn_cast::<lit::TraitType>(ctx, handle) {
            TyKind::Trait(held.0.clone())
        } else if let Some(held) = dyn_cast::<lit::MetaType>(ctx, handle) {
            match dyn_cast::<lit::TraitType>(ctx, held.0) {
                Some(traits) => TyKind::AnyTrait(traits.0.clone()),
                None => TyKind::AnyStruct(ty(held.0)?),
            }
        } else if isa::<lit::OriginType>(ctx, handle) {
            TyKind::LitOrigin(self.origin_type(handle)?)
        } else if let Some(held) = dyn_cast::<mojito::RuntimePackType>(ctx, handle) {
            TyKind::RuntimePack(types(&held.0)?)
        } else if let Some(held) = dyn_cast::<mojito::VariadicPackType>(ctx, handle) {
            TyKind::VariadicPack(ty(held.0)?)
        } else if let Some(held) = dyn_cast::<mojito::ComptimeListType>(ctx, handle) {
            TyKind::ComptimeList(ty(held.0)?)
        } else if let Some(func) = dyn_cast::<kgen::FuncType>(ctx, handle) {
            TyKind::Func(Box::new(self.func(&func)?))
        } else if let Some(generator) = dyn_cast::<kgen::GeneratorType>(ctx, handle) {
            TyKind::Generator(Box::new(self.generator(&generator)?))
        } else {
            return Err(input_error_noloc!(
                "`{}` is no type a value has",
                handle.disp(ctx)
            ));
        })
    }
}

/// The variant of a type that carries no data, when `handle` is one.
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
    } else if ty.is::<IndexType>() {
        TyKind::Index
    } else if ty.is::<mojito::InferType>() {
        TyKind::Infer
    } else {
        return None;
    })
}
