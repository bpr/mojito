//! The types of a collector's parts, the rules the emitter's collectors and
//! the elaborator's list displays share.
//!
//! They are the type of each element reference ([`element_lit_ref_type`])
//! and its origin ([`element_origin`]), which a heterogeneous collector's
//! `!lit.ref.pack` holds too, the array a list gathers them in
//! ([`list_array_type`]), what the list's `@implicit` constructor takes
//! ([`array_lit_ref_type`], [`list_constructor_args`]), and the list
//! ([`variadic_list_type`], [`is_variadic_list`]). A `VariadicPack`'s are the pack
//! ([`variadic_pack_type`]), whether it owns its elements ([`pack_owned`]),
//! and what it holds: their types ([`pack_element_types`]), or the pack it
//! still spreads ([`pack_spread`]).

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::ArgConvention;
use mojito_ast::lang_items::LangItem;
use mojito_types::origin::OriginParamId;
use mojito_types::param_expr::domain::BoolDomain;
use mojito_types::types::struct_template;

use crate::kgen::declared_params::DeclaredParams;
use crate::kgen::param::ParamKey;
use crate::kgen::param::boolean::bool_constant;
use crate::kgen::param::list::{known_types, type_list};
use crate::kgen::param::value::{PayloadValue, constant};
use crate::kgen::parameter_replacer::spreads_pack;
use crate::kgen::types::{self as kgen, GeneratorType, ParamType, ParamTypeBody};
use crate::lit::origin::{OriginKey, OriginPayload};
use crate::lit::types::{MetaType, OriginMutSlot, OriginType, RefType, StructType, TraitType};
use crate::mojito::{IndexType, RuntimePackType};
use crate::pop::types::{ArraySizeSlot, ArrayType};
use crate::types::{PayloadOriginKind, PayloadTyArg, dyn_cast};

/// The type of one element reference of a list or pack of `element`s.
///
/// A list gathers it in its `!pop.array`, a pack in its
/// `lit.ref.pack.create`: upstream's
/// `Pointer[T, origin]._mlir_lit_ref`, its origin untracked,
/// mutable for an owned list. That origin is the list's or pack's own
/// `origin`, so the list's `_EltPointerType._mlir_lit_ref` is the array's
/// element type, as upstream's constructor argument check fixes it.
pub fn element_lit_ref_type(ctx: &Context, element: TypeHandle, owned: bool) -> TypeHandle {
    RefType::untracked(ctx, element, OriginMutSlot::Known(owned))
}

/// The origin of a list's or pack's element references, and so of the
/// collector over them: untracked, mutable for an owned list or a `mut`
/// pack.
pub fn element_origin(ctx: &Context, mutable: bool) -> OriginKey {
    let ty = OriginType::get(ctx, OriginMutSlot::Known(mutable));
    OriginKey::new(ctx, OriginPayload::Untracked(ty.into()))
}

/// The type of the `!pop.array` holding the `length` element references of
/// a list of `element`s.
///
/// # Panics
///
/// When `length` does not fit a `u64`.
pub fn list_array_type(
    ctx: &Context,
    element: TypeHandle,
    owned: bool,
    length: usize,
) -> TypeHandle {
    let length = u64::try_from(length).expect("a call's argument count fits a u64");
    let reference = element_lit_ref_type(ctx, element, owned);
    ArrayType::get(ctx, ArraySizeSlot::Known(length), reference).into()
}

/// The type of the reference to `array` a list's `@implicit` constructor
/// takes: immutable, its origin untracked.
pub fn array_lit_ref_type(ctx: &Context, array: TypeHandle) -> TypeHandle {
    RefType::untracked(ctx, array, OriginMutSlot::Known(false))
}

/// The arguments a list of `length` `element`s calls its `@implicit`
/// constructor at, over `constructor`, the parameters that constructor
/// declares.
///
/// They are the list's own, its `origin` the element references', then the
/// constructor's `size` and the array's `container_origin`.
///
/// # Panics
///
/// When `length` does not fit an `Int`.
pub fn list_constructor_args(
    ctx: &Context,
    constructor: &DeclaredParams<'_>,
    element: TypeHandle,
    owned: bool,
    length: usize,
) -> Vec<PayloadTyArg> {
    let length = i64::try_from(length).expect("a call's argument count fits an Int");
    let size = constant(ctx, IndexType::get(ctx).into(), PayloadValue::Index(length));
    let named = [
        ("size", PayloadTyArg::Val(size)),
        ("container_origin", origin(element_origin(ctx, false))),
    ];
    let list = list_arguments(ctx, element, (owned, owned), element_origin(ctx, owned));
    constructor.apply_named(ctx, &[&list[..], &named].concat())
}

/// `VariadicList[elt_is_mutable, origin, T, is_owned]` over `list`, the
/// parameters the struct declares: a `*xs: element` collector's type in its
/// callee's body.
///
/// It is owned for a `var` collector, and its infer-only `origin` parameter
/// holds `origin`: the callable's implicit pack origin in the body, mutable
/// (`elt_is_mutable`) for a `var` or `mut` collector, as upstream's.
pub fn variadic_list_type(
    ctx: &Context,
    list: &DeclaredParams<'_>,
    element: TypeHandle,
    (mutable, is_owned): (bool, bool),
    origin: OriginKey,
) -> TypeHandle {
    let arguments = list_arguments(ctx, element, (mutable, is_owned), origin);
    let arguments = list.apply_named(ctx, &arguments);
    StructType::get(ctx, LangItem::VariadicList.linked().to_string(), arguments).into()
}

/// The type a positional collector of `element`s (`*xs: element`), passed by
/// `convention`, has in its callee's body, over the parameters `declared` gives
/// its struct.
///
/// A heterogeneous one (`*args: *Ts`) is upstream's `VariadicPack` over the
/// pack, and a homogeneous one its `VariadicList` of the element. The origin of
/// either is the callable's implicit pack origin
/// ([`OriginParamId::pack_binder`]), and a `var` collector owns its elements.
/// `mojito_types::types::variadic_collector_type` is the check's copy.
pub fn variadic_collector_type(
    ctx: &Context,
    declared: impl FnOnce(LangItem) -> Option<GeneratorType>,
    element: TypeHandle,
    convention: Option<ArgConvention>,
) -> TypeHandle {
    let owned = matches!(convention, Some(ArgConvention::Var));
    let mutable = matches!(convention, Some(ArgConvention::Var | ArgConvention::Mut));
    let origin = OriginPayload::Binder(OriginParamId::pack_binder().0);
    let origin = OriginKey::new(ctx, origin);
    let types = dyn_cast::<RuntimePackType>(ctx, element)
        .map(|pack| PayloadTyArg::Val(type_list(ctx, &pack.0)))
        .or_else(|| spreads_pack(ctx, element).then_some(PayloadTyArg::Ty(element)));
    let collector = if types.is_some() {
        LangItem::VariadicPack
    } else {
        LangItem::VariadicList
    };
    let generator = declared(collector);
    let params =
        (generator.as_ref()).map_or_default(|generator| DeclaredParams::new(ctx, generator));
    match types {
        Some(types) => pack_over(ctx, &params, (element, types), (mutable, owned), origin),
        None => variadic_list_type(ctx, &params, element, (mutable, owned), origin),
    }
}

/// Whether `ty` is a `VariadicList[T, is_owned]`, an elaborated instance
/// included.
pub fn is_variadic_list(ctx: &Context, ty: TypeHandle) -> bool {
    dyn_cast::<StructType>(ctx, ty).is_some_and(|list| {
        struct_template(&list.symbol) == LangItem::VariadicList.linked()
            && list
                .args
                .iter()
                .any(|argument| matches!(argument, PayloadTyArg::Ty(_)))
    })
}

/// `VariadicPack[origin, element_trait, is_owned, *Ts]` over `pack`, the
/// parameters the struct declares.
///
/// It is the collector a call passes a callee collecting `element`s
/// (`*args: *Ts`), its references as mutable as `mutable`.
///
/// Its `Ts` is `list`: the [`type_list`](crate::kgen::param::list::type_list) of
/// the types the call binds the pack to, or the type spreading a list computed
/// from packs still open. Its trait is the one `element`'s pack is bounded by,
/// and its origin the element references' ([`element_origin`]).
pub fn variadic_pack_type(
    ctx: &Context,
    pack: &DeclaredParams<'_>,
    (element, list): (TypeHandle, PayloadTyArg),
    (mutable, is_owned): (bool, bool),
) -> TypeHandle {
    let origin = element_origin(ctx, mutable);
    pack_over(ctx, pack, (element, list), (mutable, is_owned), origin)
}

/// The `element_trait` a `VariadicPack` of the type pack `element` holds: the
/// pack's bounds, `AnyType` for a pack with none.
pub fn pack_trait(ctx: &Context, element: TypeHandle) -> PayloadTyArg {
    let any = || vec!["AnyType".to_string()];
    let traits = match dyn_cast::<ParamType>(ctx, element).as_deref() {
        Some(ParamType(ParamTypeBody::Binder { bounds, .. })) if !bounds.is_empty() => {
            bounds.clone()
        }
        _ => any(),
    };
    let bound = MetaType::get(ctx, TraitType::get(ctx, any()).into()).into();
    PayloadTyArg::Val(constant(ctx, bound, PayloadValue::Trait(traits)))
}

/// Whether the `VariadicPack` `ty`, or an elaborated instance of one, owns its
/// elements: its `is_owned` argument, the last `Bool` it holds. `None` for any
/// other type.
pub fn pack_owned(ctx: &Context, ty: TypeHandle) -> Option<bool> {
    let pack = dyn_cast::<StructType>(ctx, ty)?;
    (struct_template(&pack.symbol) == LangItem::VariadicPack.linked()).then(|| {
        pack.args
            .iter()
            .rev()
            .find_map(|argument| match argument {
                PayloadTyArg::Val(key) => match key.get(ctx).node.as_constant() {
                    Some(PayloadValue::Bool(owned)) => Some(*owned),
                    _ => None,
                },
                _ => None,
            })
            .unwrap_or(false)
    })
}

/// The element types of the `VariadicPack` `ty` once its pack is bound: the
/// list its arguments hold, or the runtime pack an elaborated declaration
/// binds.
pub fn pack_element_types(ctx: &Context, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
    pack_owned(ctx, ty)?;
    dyn_cast::<StructType>(ctx, ty)?
        .args
        .iter()
        .find_map(|argument| match argument {
            PayloadTyArg::Val(key) => known_types(ctx, *key, None),
            PayloadTyArg::Ty(pack) => dyn_cast::<RuntimePackType>(ctx, *pack)
                .map(|held| held.0.clone())
                .or_else(|| Some(dyn_cast::<kgen::StructType>(ctx, *pack)?.0.clone())),
            PayloadTyArg::Origin { .. } => None,
        })
}

/// The type pack (`*Ts`) the `VariadicPack` `ty` spreads while the pack is
/// still a parameter.
pub fn pack_spread(ctx: &Context, ty: TypeHandle) -> Option<TypeHandle> {
    pack_owned(ctx, ty)?;
    dyn_cast::<StructType>(ctx, ty)?
        .args
        .iter()
        .find_map(|argument| match argument {
            PayloadTyArg::Ty(pack) if spreads_pack(ctx, *pack) => Some(*pack),
            _ => None,
        })
}

/// The [`variadic_pack_type`] whose origin is `pack_origin`.
fn pack_over(
    ctx: &Context,
    pack: &DeclaredParams<'_>,
    (element, list): (TypeHandle, PayloadTyArg),
    (mutable, is_owned): (bool, bool),
    pack_origin: OriginKey,
) -> TypeHandle {
    let flag = |value| PayloadTyArg::Val(flag(ctx, value));
    let visible = PayloadValue::Struct {
        name: LangItem::TypeList.linked().to_string(),
        fields: Vec::new(),
    };
    let visible_ty = StructType::get(ctx, LangItem::TypeList.linked().to_string(), Vec::new());
    let arguments = pack.apply_named(
        ctx,
        &[
            ("elt_is_mutable", flag(mutable)),
            ("origin", origin(pack_origin)),
            ("element_trait", pack_trait(ctx, element)),
            ("Ts.values", list),
            ("is_owned", flag(is_owned)),
            (
                "Ts",
                PayloadTyArg::Val(constant(ctx, visible_ty.into(), visible)),
            ),
        ],
    );
    StructType::get(ctx, LangItem::VariadicPack.linked().to_string(), arguments).into()
}

/// What a `VariadicList` of `element`s binds, by its parameters' names.
fn list_arguments(
    ctx: &Context,
    element: TypeHandle,
    (mutable, is_owned): (bool, bool),
    list_origin: OriginKey,
) -> [(&'static str, PayloadTyArg); 4] {
    let flag = |value| PayloadTyArg::Val(flag(ctx, value));
    [
        ("elt_is_mutable", flag(mutable)),
        ("origin", origin(list_origin)),
        ("T", PayloadTyArg::Ty(element)),
        ("is_owned", flag(is_owned)),
    ]
}

fn flag(ctx: &Context, value: bool) -> ParamKey {
    bool_constant(ctx, BoolDomain::Bool, value)
}

const fn origin(origin: OriginKey) -> PayloadTyArg {
    PayloadTyArg::Origin {
        origin,
        kind: PayloadOriginKind::Origin,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use mojito_types::origin::Origin;
    use mojito_types::param_expr::{MetaTy, ParamContext, ParamId, ParamRef};
    use mojito_types::types::{
        CollectorDecls, ParamDecl, Ty, TyArg, TyKind, bound_variadic_pack_type,
        spread_variadic_pack_type, variadic_pack_elements, variadic_pack_owned,
    };

    use crate::kgen::func::import_generator;
    use crate::kgen::param::list::type_list;
    use crate::kgen::types::{GeneratorType, NoneType};
    use crate::types::import_type;

    fn context() -> Context {
        let mut ctx = Context::new();
        crate::register(&mut ctx).expect("registers");
        ctx
    }

    /// The parameters the test declares `VariadicPack` with, by the names the
    /// library's struct has.
    fn declared() -> Vec<ParamDecl> {
        let value = |slot, name: &str, ty: Ty| ParamDecl::Value {
            id: ParamId::new("VariadicPack", slot),
            name: name.to_string(),
            ty,
            default: None,
            callable_default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        };
        vec![
            value(0, "elt_is_mutable", Ty::bool()),
            value(1, "is_owned", Ty::bool()),
            value(
                2,
                "element_trait",
                TyKind::AnyTrait(vec!["AnyType".to_string()]).into(),
            ),
        ]
    }

    fn pack(bounds: &[&str]) -> Ty {
        TyKind::Param {
            binder: ParamRef {
                id: ParamId::new("callee", 0),
                name: "*Ts".into(),
            },
            bounds: bounds.iter().map(|bound| (*bound).to_string()).collect(),
            callable_bound: None,
            trait_param: None,
        }
        .into()
    }

    fn params(ctx: &Context) -> GeneratorType {
        let generator =
            import_generator(ctx, &declared(), NoneType::get(ctx).into()).expect("declares");
        dyn_cast::<GeneratorType>(ctx, generator)
            .expect("is a generator")
            .clone()
    }

    #[test]
    fn a_pack_is_the_type_the_check_gives_it() {
        let ctx = context();
        let generator = params(&ctx);
        let params = DeclaredParams::new(&ctx, &generator);
        for bounds in [&[][..], &["Writable"][..]] {
            let element = pack(bounds);
            let handle = import_type(&ctx, &element).expect("imports");
            let types = [Ty::int(), Ty::bool()];
            let handles = types
                .each_ref()
                .map(|ty| import_type(&ctx, ty).expect("imports"));
            let origin = Origin::Untracked { mutable: true };
            let checked =
                bound_variadic_pack_type(&declared(), &element, &types, true, true, origin);
            let list = PayloadTyArg::Val(type_list(&ctx, &handles));
            let built = variadic_pack_type(&ctx, &params, (handle, list), (true, true));
            assert_eq!(built, import_type(&ctx, &checked).expect("imports"));
            assert_eq!(pack_owned(&ctx, built), variadic_pack_owned(checked.kind()));
        }
    }

    #[test]
    fn a_spread_pack_is_the_type_the_check_gives_it() {
        let ctx = context();
        let generator = params(&ctx);
        let params = DeclaredParams::new(&ctx, &generator);
        let element = pack(&["Copyable"]);
        let handle = import_type(&ctx, &element).expect("imports");
        let list =
            ParamContext::shared().decl_ref(ParamId::new("caller", 0), "Us", MetaTy::type_list());
        let list = Ty::from(TyKind::Dependent(
            mojito_types::types::DependentType::Parameter(list),
        ));
        let origin = Origin::Untracked { mutable: false };
        let checked = spread_variadic_pack_type(&declared(), &element, &list, false, origin);
        let list = PayloadTyArg::Ty(import_type(&ctx, &list).expect("imports"));
        let built = variadic_pack_type(&ctx, &params, (handle, list), (false, false));
        assert_eq!(built, import_type(&ctx, &checked).expect("imports"));
    }

    /// A `VariadicList` declared as the library's is, of the parameters
    /// [`list_arguments`] names.
    fn declared_list() -> Vec<ParamDecl> {
        let mut list = declared();
        list.truncate(2);
        list.push(ParamDecl::Type {
            id: ParamId::new("VariadicList", 2),
            name: "T".to_string(),
            bounds: vec!["AnyType".to_string()],
            trait_param: None,
            callable_bound: None,
            default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        });
        list
    }

    #[test]
    fn a_collector_is_the_type_the_check_gives_it() {
        let ctx = context();
        let (list, pack_params) = (declared_list(), declared());
        let decls = CollectorDecls {
            list: &list,
            pack: &pack_params,
        };
        let generator = |collector| {
            let declared = match collector {
                LangItem::VariadicPack => &pack_params,
                _ => &list,
            };
            let generator = import_generator(&ctx, declared, NoneType::get(&ctx).into());
            let generator = generator.expect("declares");
            Some(dyn_cast::<GeneratorType>(&ctx, generator)?.clone())
        };
        let bound = TyKind::RuntimePack(vec![Ty::int(), Ty::bool()]).into();
        for element in [Ty::int(), pack(&["Writable"]), bound] {
            let handle = import_type(&ctx, &element).expect("imports");
            for convention in [
                None,
                Some(ArgConvention::Imm),
                Some(ArgConvention::Mut),
                Some(ArgConvention::Var),
            ] {
                let checked = mojito_types::types::variadic_collector_type(
                    decls,
                    element.clone(),
                    convention,
                );
                let built = variadic_collector_type(&ctx, generator, handle, convention);
                assert_eq!(built, import_type(&ctx, &checked).expect("imports"));
            }
        }
    }

    #[test]
    fn a_bound_pack_holds_its_elements() {
        let ctx = context();
        let types = [Ty::int(), Ty::bool()];
        let ty = |list| -> Ty {
            TyKind::Struct(
                LangItem::VariadicPack.into(),
                vec![list, TyArg::value(mojito_types::ct::CtValue::Bool(true))],
            )
            .into()
        };
        let bound = ty(TyArg::type_list(types.to_vec()));
        let handle = import_type(&ctx, &bound).expect("imports");
        let elements = variadic_pack_elements(bound.kind()).expect("is a pack");
        let elements: Vec<_> = elements
            .iter()
            .map(|ty| import_type(&ctx, ty).expect("imports"))
            .collect();
        assert_eq!(pack_element_types(&ctx, handle), Some(elements));
        assert_eq!(pack_spread(&ctx, handle), None);
        let element = pack(&[]);
        let open = import_type(&ctx, &ty(TyArg::Ty(element.clone()))).expect("imports");
        assert_eq!(pack_element_types(&ctx, open), None);
        assert_eq!(
            pack_spread(&ctx, open),
            Some(import_type(&ctx, &element).expect("imports"))
        );
    }
}
