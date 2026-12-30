//! What a type mentions, upstream's `KGENUtils`.
//!
//! [`is_parametric`] asks whether an instantiation still has something to
//! resolve in a type, and [`mentions`] whether any type within one is of a
//! kind.

use std::cell::Cell;

use pliron::builtin::type_interfaces::FunctionTypeInterface;
use pliron::builtin::types::FunctionType;
use pliron::context::Context;
use pliron::r#type::TypeHandle;

use super::declared_params::is_open;
use super::param::boolean::as_bool;
use super::param::domain::declared_struct;
use super::param::generator::is_closed_application;
use super::param::type_value::open_type;
use super::param::value::{PayloadValue, is_symbolic};
use super::param::{ParamKey, PayloadBinder};
use super::parameter_replacer::{ParameterReplacer, Replaced, Replacing, ScopedBinder};
use super::types::{
    FuncType, GeneratorType, ParamListType, ParamType, ParamTypeBody, PointerType, SimdDtypeSlot,
    SimdType, SimdWidthSlot, StructType, VariantType,
};
use crate::kgen::param::attrs::ParamIndexRefAttr;
use crate::kgen::param::binder::{signature_depth, signature_owner};
use crate::lit::origin::{OriginKey, OriginPayload, PayloadIndex, PayloadTag, union_operands};
use crate::lit::types::{self as lit, MetaType, OriginMutSlot, OriginType, RefPackType, RefType};
use crate::mojito::{ComptimeListType, InferType, RuntimePackType, VariadicPackType};
use crate::pop::memory::pointer_struct;
use crate::pop::types::{ArraySizeSlot, ArrayType};
use crate::types::{PayloadAddressSpace, PayloadTyArg, dyn_cast, isa};

/// Whether `ty` is parametric, so its fields or alternatives are not all
/// known until it elaborates (a `!kgen.struct` over a pack, upstream's
/// struct without `getNumElements`).
///
/// A type parameter, an associated or dependent projection, `Self`, or an
/// unsolved inference variable, at any depth, makes it parametric. A pointer's
/// or a reference's provenance and an unsolved `mut=` slot never do, since
/// both erase, and a generator binds the parameters it declares wherever its
/// own type names them.
pub fn is_parametric(ctx: &Context, ty: TypeHandle) -> bool {
    parametric_in(ctx, ty, false)
}

/// [`is_parametric`] of an elaborated type.
///
/// A value argument that is a closed application keys its struct's instance
/// unevaluated, as the pin's parameter attribute holds `#kgen.apply`, and
/// so resolves nothing more.
pub fn is_elaborated_parametric(ctx: &Context, ty: TypeHandle) -> bool {
    parametric_in(ctx, ty, true)
}

/// Whether the argument `argument` is parametric: a type that is, any value
/// but a constant naming no parameter, or an origin holding an open
/// mutability cast, interior tag, or element index.
///
/// `keyed` asks it of an elaborated argument ([`is_elaborated_parametric`]).
pub(crate) fn is_parametric_argument(ctx: &Context, argument: &PayloadTyArg, keyed: bool) -> bool {
    match argument {
        PayloadTyArg::Ty(ty) => parametric_in(ctx, *ty, keyed),
        PayloadTyArg::Val(key) => match (key.value(ctx), open_type(ctx, *key)) {
            (Some(value), _) => is_symbolic(ctx, value, keyed),
            (None, Some(ty)) => parametric_in(ctx, ty, keyed),
            (None, None) => !(keyed && is_closed_application(ctx, *key)),
        },
        PayloadTyArg::Origin(origin) => origin_params(ctx, *origin)
            .iter()
            .any(|read| as_bool(ctx, *read).value(ctx).is_none()),
    }
}

/// [`is_parametric`], or of an elaborated type when `keyed`
/// ([`is_elaborated_parametric`]).
pub(crate) fn parametric_in(ctx: &Context, ty: TypeHandle, keyed: bool) -> bool {
    let any = |held: &[TypeHandle]| held.iter().any(|ty| parametric_in(ctx, *ty, keyed));
    if isa::<ParamType>(ctx, ty) || isa::<InferType>(ctx, ty) {
        return true;
    }
    if let Some(pointer) = pointer_struct(ctx, ty)
        && let Some(reference) = pointer.reference(ctx)
    {
        return space_expr(&reference.address_space).is_some()
            || parametric_in(ctx, pointer.element, keyed);
    }
    if let Some(applied) = dyn_cast::<lit::StructType>(ctx, ty) {
        return applied.args.iter().any(|argument| {
            !is_open(ctx, argument) && is_parametric_argument(ctx, argument, keyed)
        });
    }
    if let Some(func) = dyn_cast::<FuncType>(ctx, ty) {
        return any(&signature_types(ctx, &func));
    }
    if isa::<GeneratorType>(ctx, ty) {
        return has_free_binders(ctx, ty);
    }
    if let Some(origin) = dyn_cast::<OriginType>(ctx, ty) {
        return matches!(origin.0, OriginMutSlot::Expr(_));
    }
    if let Some(storage) = dyn_cast::<SimdType>(ctx, ty) {
        return matches!(storage.width, SimdWidthSlot::Expr(_))
            || matches!(storage.dtype, SimdDtypeSlot::Expr(_));
    }
    let Parts { types, params } = Parts::of(ctx, ty);
    !params.is_empty() || any(&types)
}

/// Whether `holds` answers yes for `ty` or for a type nested in it.
///
/// Those are a struct's or associated type's arguments, an element, a type a
/// parameter expression holds, and a function's arguments and result. The
/// parameters a generator declares and its body, unless that is a function,
/// are not walked.
pub fn mentions(ctx: &Context, ty: TypeHandle, holds: &dyn Fn(TypeHandle) -> bool) -> bool {
    if holds(ty) {
        return true;
    }
    if let Some(generator) = dyn_cast::<GeneratorType>(ctx, ty)
        && isa::<FuncType>(ctx, generator.body)
    {
        return mentions(ctx, generator.body, &|held| {
            outside_signature(ctx, held).is_some_and(holds)
        });
    }
    let Parts { types, params } = Parts::of(ctx, ty);
    types.iter().any(|ty| mentions(ctx, *ty, holds))
        || params.iter().any(|key| param_mentions(ctx, *key, holds))
}

/// `ty` as it is named outside the signature around it: a slot one signature
/// nearer, and `None` for a slot that signature declares.
fn outside_signature(ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
    let mut body = dyn_cast::<ParamType>(ctx, ty).map(|held| held.0.clone());
    if let Some(ParamTypeBody::Binder { binder, .. }) = &mut body
        && let Some(depth) = signature_depth(&binder.owner)
    {
        binder.owner = signature_owner(depth.checked_sub(1)?).into_owned();
    }
    Some(body.map_or(ty, |body| ParamType::get(ctx, body).into()))
}

/// The function type `ty` is, or the one the generator `ty` yields.
pub fn function(ctx: &Context, ty: TypeHandle) -> Option<FuncType> {
    let body = dyn_cast::<GeneratorType>(ctx, ty).map_or(ty, |generator| generator.body);
    dyn_cast::<FuncType>(ctx, body).map(|func| func.clone())
}

/// The types of a function type's arguments, collectors and error included,
/// and of its result.
pub fn signature_types(ctx: &Context, func: &FuncType) -> Vec<TypeHandle> {
    dyn_cast::<FunctionType>(ctx, func.values).map_or_else(Vec::new, |values| {
        values
            .arg_types()
            .into_iter()
            .chain(values.res_types())
            .collect()
    })
}

/// The element types of a `!kgen.struct` or a runtime pack, or the
/// alternatives of a `!kgen.variant`; `None` for any other type.
pub fn positional_elements(ctx: &Context, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
    dyn_cast::<StructType>(ctx, ty)
        .map(|held| held.0.clone())
        .or_else(|| Some(dyn_cast::<RuntimePackType>(ctx, ty)?.0.clone()))
        .or_else(|| Some(dyn_cast::<VariantType>(ctx, ty)?.0.clone()))
}

/// The types of the values a value of the unnamed aggregate `ty` holds: its
/// [`positional_elements`], or an array's or a list's one element type.
/// `None` for any other type.
pub fn elements(ctx: &Context, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
    positional_elements(ctx, ty).or_else(|| {
        let element = dyn_cast::<ArrayType>(ctx, ty)
            .map(|held| held.element)
            .or_else(|| Some(dyn_cast::<VariadicPackType>(ctx, ty)?.0))
            .or_else(|| Some(dyn_cast::<ComptimeListType>(ctx, ty)?.0))?;
        Some(vec![element])
    })
}

/// Each type directly within `ty`: a struct's type arguments, an aggregate's
/// elements, or a pointee. A `SIMD` holds none.
pub fn nested_types(ctx: &Context, ty: TypeHandle) -> Vec<TypeHandle> {
    if let Some(applied) = declared_struct(ctx, ty) {
        let types = applied.args.iter().filter_map(|argument| match argument {
            PayloadTyArg::Ty(held) => Some(*held),
            PayloadTyArg::Val(_) | PayloadTyArg::Origin(_) => None,
        });
        return types.collect();
    }
    elements(ctx, ty)
        .or_else(|| Some(dyn_cast::<RefPackType>(ctx, ty)?.elements.clone()))
        .or_else(|| Some(vec![dyn_cast::<ParamListType>(ctx, ty)?.0]))
        .or_else(|| Some(vec![dyn_cast::<PointerType>(ctx, ty)?.element]))
        .or_else(|| Some(vec![dyn_cast::<RefType>(ctx, ty)?.referent]))
        .unwrap_or_default()
}

/// The parameter expression of a symbolic address space.
pub const fn space_expr(space: &PayloadAddressSpace) -> Option<ParamKey> {
    match space {
        PayloadAddressSpace::Known(_) => None,
        PayloadAddressSpace::Expr(key) => Some(*key),
    }
}

/// The types and the parameters directly within a type.
#[derive(Default)]
struct Parts {
    types: Vec<TypeHandle>,
    params: Vec<ParamKey>,
}

impl Parts {
    fn of(ctx: &Context, ty: TypeHandle) -> Self {
        let types = |types: &[TypeHandle]| Self {
            types: types.to_vec(),
            params: Vec::new(),
        };
        let both = |ty: TypeHandle, param: Option<ParamKey>| Self {
            types: vec![ty],
            params: param.into_iter().collect(),
        };
        if let Some(applied) = dyn_cast::<lit::StructType>(ctx, ty) {
            Self::default().with_arguments(ctx, &applied.args)
        } else if let Some(pointer) = dyn_cast::<PointerType>(ctx, ty) {
            both(pointer.element, space_expr(&pointer.address_space))
        } else if let Some(reference) = dyn_cast::<RefType>(ctx, ty) {
            both(reference.referent, space_expr(&reference.address_space))
        } else if let Some(pack) = dyn_cast::<RefPackType>(ctx, ty) {
            types(&pack.elements)
        } else if let Some(array) = dyn_cast::<ArrayType>(ctx, ty) {
            let size = match &array.size {
                ArraySizeSlot::Known(_) => None,
                ArraySizeSlot::Expr(size) => Some(*size),
            };
            both(array.element, size)
        } else if let Some(origin) = dyn_cast::<OriginType>(ctx, ty) {
            Self {
                types: Vec::new(),
                params: match &origin.0 {
                    OriginMutSlot::Known(_) => Vec::new(),
                    OriginMutSlot::Expr(read) => vec![*read],
                },
            }
        } else if let Some(parameter) = dyn_cast::<ParamType>(ctx, ty) {
            match &parameter.0 {
                ParamTypeBody::Binder { .. } | ParamTypeBody::SelfType => Self::default(),
                ParamTypeBody::Assoc { base, args, .. } => {
                    both(*base, None).with_arguments(ctx, args)
                }
                ParamTypeBody::Expr(key) => Self {
                    types: Vec::new(),
                    params: vec![*key],
                },
            }
        } else if let Some(held) = dyn_cast::<StructType>(ctx, ty) {
            types(&held.0)
        } else if let Some(held) = dyn_cast::<RuntimePackType>(ctx, ty) {
            types(&held.0)
        } else if let Some(held) = dyn_cast::<VariantType>(ctx, ty) {
            types(&held.0)
        } else if let Some(held) = dyn_cast::<ComptimeListType>(ctx, ty) {
            types(&[held.0])
        } else if let Some(held) = dyn_cast::<VariadicPackType>(ctx, ty) {
            types(&[held.0])
        } else if let Some(held) = dyn_cast::<ParamListType>(ctx, ty) {
            types(&[held.0])
        } else if let Some(held) = dyn_cast::<MetaType>(ctx, ty) {
            types(&[held.0])
        } else if let Some(func) = function(ctx, ty) {
            types(&signature_types(ctx, &func))
        } else {
            Self::default()
        }
    }

    fn with_arguments(mut self, ctx: &Context, arguments: &[PayloadTyArg]) -> Self {
        for argument in arguments {
            match argument {
                PayloadTyArg::Ty(ty) => self.types.push(*ty),
                PayloadTyArg::Val(key) => self.params.push(*key),
                PayloadTyArg::Origin(origin) => {
                    self.params.extend(origin_params(ctx, *origin));
                }
            }
        }
        self
    }
}

/// Whether the generator type `ty` names anything no signature inside it
/// binds, upstream's `isParameterizedType`: a parameter or an index of a
/// signature around it, a projection of a type that names no parameter, an
/// inference hole, or `Self`.
fn has_free_binders(ctx: &Context, ty: TypeHandle) -> bool {
    struct Finder(Cell<bool>);
    impl Finder {
        fn found(&self, walk: &Replacing<'_, Self>, binder: &PayloadBinder) {
            if walk.outside(binder).is_some() {
                self.0.set(true);
            }
        }
    }
    impl ParameterReplacer for Finder {
        fn try_replace_param(
            &self,
            walk: &mut Replacing<'_, Self>,
            key: ParamKey,
        ) -> Replaced<ParamKey> {
            let ctx = walk.context();
            if let Some(binder) = key.decl_ref(ctx) {
                self.found(walk, binder);
            } else if let Some(read) = key.dyn_cast::<ParamIndexRefAttr>(ctx)
                && read.depth >= walk.depth()
            {
                self.0.set(true);
            }
            Ok(self.0.get().then_some(key))
        }

        fn try_replace_type(
            &self,
            walk: &mut Replacing<'_, Self>,
            ty: TypeHandle,
        ) -> Replaced<TypeHandle> {
            let ctx = walk.context();
            if isa::<InferType>(ctx, ty) {
                self.0.set(true);
            } else if let Some(parameter) = dyn_cast::<ParamType>(ctx, ty) {
                match &parameter.0 {
                    ParamTypeBody::Binder { binder, .. } => self.found(walk, binder),
                    ParamTypeBody::SelfType => self.0.set(true),
                    ParamTypeBody::Assoc { base, .. } if !is_parametric(ctx, *base) => {
                        self.0.set(true);
                    }
                    ParamTypeBody::Assoc { .. } | ParamTypeBody::Expr(_) => {}
                }
            }
            Ok(self.0.get().then_some(ty))
        }

        fn try_replace_binder(
            &self,
            walk: &mut Replacing<'_, Self>,
            binder: &PayloadBinder,
        ) -> Replaced<ParamKey> {
            self.found(walk, binder);
            Ok(None)
        }

        fn binds(&self, _: &ScopedBinder) -> bool {
            true
        }
    }
    let finder = Finder(Cell::new(false));
    // The walk replaces nothing, so only what it found matters.
    let _ = Replacing::new(ctx, &finder).ty(ty);
    finder.0.get()
}

/// The parameters `origin` holds: each open mutability cast, interior tag,
/// and element index. A root's own type is its declaration's, whose parameters
/// open no instance.
fn origin_params(ctx: &Context, origin: OriginKey) -> Vec<ParamKey> {
    let mut params = Vec::new();
    let mut pending = vec![origin];
    while let Some(origin) = pending.pop() {
        match origin.get(ctx) {
            OriginPayload::MutCast(operand) => {
                pending.push(*operand);
                params.extend(Parts::of(ctx, origin.ty(ctx)).params);
            }
            OriginPayload::Union(members) => {
                pending.extend(union_operands(ctx, origin, members).into_iter().rev());
            }
            OriginPayload::Set(members) => pending.extend(members.iter().rev()),
            OriginPayload::Element { base, index } => {
                pending.push(*base);
                if let PayloadIndex::Expr(index) = index {
                    params.push(*index);
                }
            }
            OriginPayload::Interior { base, tag } => {
                pending.push(*base);
                if let PayloadTag::Expr(tag) = tag {
                    params.push(*tag);
                }
            }
            OriginPayload::Field { base, .. }
            | OriginPayload::Subtree(base)
            | OriginPayload::AnyIndex(base) => pending.push(*base),
            OriginPayload::Binder(_)
            | OriginPayload::SelfRef
            | OriginPayload::Local(_)
            | OriginPayload::OriginOf(_)
            | OriginPayload::StaticRoot
            | OriginPayload::Untracked
            | OriginPayload::Any
            | OriginPayload::Unbound
            | OriginPayload::Implicit { .. } => {}
        }
    }
    params
}

/// [`mentions`] of the types within the parameter `key`.
fn param_mentions(ctx: &Context, key: ParamKey, holds: &dyn Fn(TypeHandle) -> bool) -> bool {
    let held = match key.value(ctx) {
        Some(value) => value_mentions(ctx, value, holds),
        None => (open_type(ctx, key).or_else(|| key.given_type(ctx)))
            .is_some_and(|ty| mentions(ctx, ty, holds)),
    };
    held || key
        .operands(ctx)
        .iter()
        .any(|operand| param_mentions(ctx, *operand, holds))
}

/// [`mentions`] of a constant that is a type or a list of types.
fn value_mentions(ctx: &Context, value: &PayloadValue, holds: &dyn Fn(TypeHandle) -> bool) -> bool {
    match value {
        PayloadValue::Type(ty) => mentions(ctx, *ty, holds),
        PayloadValue::Tuple(values) => values.iter().any(|value| value_mentions(ctx, value, holds)),
        _ => false,
    }
}
