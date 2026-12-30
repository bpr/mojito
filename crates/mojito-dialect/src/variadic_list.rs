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
//! still spreads ([`pack_spread`]). A call gives its callee's parameter for its
//! collector's origin the one it passes ([`bind_collector_origin`]).

use pliron::context::Context;
use pliron::r#type::TypeHandle;

use mojito_ast::ast::ArgConvention;
use mojito_ast::lang_items::LangItem;
use mojito_symbol::symbol::struct_template;

use crate::kgen::declared_params::DeclaredParams;
use crate::kgen::param::ParamKey;
use crate::kgen::param::boolean::bool_constant;
use crate::kgen::param::domain::BoolDomain;
use crate::kgen::param::list::{known_types, type_list};
use crate::kgen::param::value::{PayloadValue, constant};
use crate::kgen::parameter_replacer::spreads_pack;
use crate::kgen::types::{self as kgen, GeneratorType, ParamType, ParamTypeBody};
use crate::lit::origin::{OriginKey, OriginPayload};
use crate::lit::types::{MetaType, OriginMutSlot, OriginType, RefType, StructType, TraitType};
use crate::mojito::{IndexType, RuntimePackType};
use crate::pop::types::{ArraySizeSlot, ArrayType};
use crate::types::{PayloadTyArg, dyn_cast};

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
        (
            "container_origin",
            PayloadTyArg::undeclared_origin(ctx, element_origin(ctx, false)),
        ),
    ];
    let list = list_arguments(ctx, element, (owned, owned), element_origin(ctx, owned));
    constructor.apply_named(ctx, &[&list[..], &named].concat())
}

/// `VariadicList[elt_is_mutable, origin, T, is_owned]` over `list`, the
/// parameters the struct declares: a `*xs: element` collector's type in its
/// callee's body.
///
/// It is owned for a `var` collector, and its infer-only `origin` parameter
/// holds `origin`: the callable's own parameter for it in the body, mutable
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
/// pack, and a homogeneous one its `VariadicList` of the element. The `origin` of
/// either is the parameter its callee declares for it
/// ([`DeclaredParams::collector_origin`]), and a `var` collector owns its elements.
pub fn variadic_collector_type(
    ctx: &Context,
    declared: impl FnOnce(LangItem) -> Option<GeneratorType>,
    element: TypeHandle,
    convention: Option<ArgConvention>,
    origin: OriginKey,
) -> TypeHandle {
    let owned = matches!(convention, Some(ArgConvention::Var));
    let mutable = matches!(convention, Some(ArgConvention::Var | ArgConvention::Mut));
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

/// Give a callee's parameters for its positional collector's origin the origin
/// of the collector of the type `passed` that a call passes there.
///
/// `arguments` holds one for each parameter of the declared list `params`.
/// Upstream's call emission fills the origin in the same way. A forwarded
/// pack's is the caller's own parameter.
pub fn bind_collector_origin(
    ctx: &Context,
    params: TypeHandle,
    arguments: &mut [PayloadTyArg],
    passed: TypeHandle,
) {
    let Some(collector) = dyn_cast::<StructType>(ctx, passed) else {
        return;
    };
    let declares = [LangItem::VariadicList, LangItem::VariadicPack]
        .iter()
        .any(|item| struct_template(&collector.symbol) == item.linked());
    let origin = collector.args.iter().find_map(PayloadTyArg::as_origin);
    let Some((origin, generator)) = origin
        .filter(|_| declares)
        .zip(dyn_cast::<GeneratorType>(ctx, params))
    else {
        return;
    };
    let params = DeclaredParams::new(ctx, &generator);
    if arguments.len() != params.params().len() {
        return;
    }
    for (param, argument) in params.params().iter().zip(arguments) {
        if params.is_collectors_origin(param) {
            *argument = param.origin_argument(origin);
        }
    }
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
                PayloadTyArg::Val(key) => match key.value(ctx) {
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
            ("origin", PayloadTyArg::undeclared_origin(ctx, pack_origin)),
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
        ("origin", PayloadTyArg::undeclared_origin(ctx, list_origin)),
        ("T", PayloadTyArg::Ty(element)),
        ("is_owned", flag(is_owned)),
    ]
}

fn flag(ctx: &Context, value: bool) -> ParamKey {
    bool_constant(ctx, BoolDomain::Bool, value)
}

#[cfg(test)]
mod tests {
    use super::*;

    use expect_test::expect_file;

    use crate::display::{ParameterType, source};
    use crate::kgen::param::PayloadBinder;
    use crate::kgen::param_list::Parameter;
    use crate::named_types;
    use crate::registered_context;
    use crate::samples::{
        applied, binder, held, list, list_type, origin_param, plain, read, type_param, type_read,
    };

    /// The parameters the library declares `collector` with.
    fn declared(ctx: &Context, collector: LangItem) -> GeneratorType {
        let owner = collector.linked();
        let value = |slot, name: &str, ty| Parameter::of_value(&binder(owner, slot, name), ty);
        let mutability = binder(owner, 0, "elt_is_mutable");
        let slot = OriginMutSlot::of_binder(ctx, &PayloadBinder::from_ref(&mutability));
        let bool = named_types::bool(ctx);
        let shared = [
            Parameter::of_value(&mutability, bool),
            origin_param(ctx, &binder(owner, 1, "origin"), 0, slot),
        ];
        let own = match collector {
            LangItem::VariadicPack => {
                let any = TraitType::get(ctx, vec!["AnyType".to_string()]).into();
                vec![
                    value(2, "element_trait", MetaType::get(ctx, any).into()),
                    value(3, "Ts.values", list_type(ctx, any)),
                    value(4, "is_owned", bool),
                    value(5, "Ts", plain(ctx, LangItem::TypeList.linked())),
                ]
            }
            _ => vec![
                type_param(ctx, &binder(owner, 2, "T"), &["AnyType"]),
                value(3, "is_owned", bool),
            ],
        };
        list(ctx, shared.into_iter().chain(own)).generator().clone()
    }

    fn spread(ctx: &Context, bounds: &[&str]) -> TypeHandle {
        type_read(ctx, &binder("callee", 0, "*Ts"), bounds)
    }

    fn spelled(ctx: &Context, ty: TypeHandle) -> String {
        source(ctx, ParameterType(ty)).to_string()
    }

    /// The pack over bound types, owned and not, and over a list still open.
    #[test]
    fn a_pack_holds_its_trait_its_list_and_its_ownership() {
        let ctx = registered_context();
        let generator = declared(&ctx, LangItem::VariadicPack);
        let params = DeclaredParams::new(&ctx, &generator);
        let types = [named_types::int(&ctx), named_types::bool(&ctx)];
        let bound = || PayloadTyArg::Val(type_list(&ctx, &types));
        let open = binder("caller", 0, "Us");
        let any = TraitType::get(&ctx, vec!["AnyType".to_string()]).into();
        let open = PayloadTyArg::Val(read(&ctx, &open, list_type(&ctx, any)));
        let mut rows = String::new();
        for (bounds, list, owned) in [
            (&[][..], bound(), true),
            (&["Writable"][..], bound(), true),
            (&["Copyable"][..], open, false),
        ] {
            let element = spread(&ctx, bounds);
            let pack = variadic_pack_type(&ctx, &params, (element, list), (owned, owned));
            assert_eq!(pack_owned(&ctx, pack), Some(owned));
            rows.push_str(&spelled(&ctx, pack));
            rows.push('\n');
        }
        expect_file!["variadic_list/packs.txt"].assert_eq(&rows);
    }

    /// The collector of a plain element, of a pack, and of a bound pack, by
    /// each convention.
    #[test]
    fn a_collector_is_mutable_and_owned_by_its_convention() {
        let ctx = registered_context();
        let int = named_types::int(&ctx);
        let bound = RuntimePackType::get(&ctx, vec![int, named_types::bool(&ctx)]).into();
        let origin = OriginKey::new(&ctx, OriginPayload::Binder(4));
        let mut rows = String::new();
        for element in [int, spread(&ctx, &["Writable"]), bound] {
            for convention in [
                None,
                Some(ArgConvention::Imm),
                Some(ArgConvention::Mut),
                Some(ArgConvention::Var),
            ] {
                let generator = |collector| Some(declared(&ctx, collector));
                let ty = variadic_collector_type(&ctx, generator, element, convention, origin);
                rows.push_str(&format!("{convention:?}: {}\n", spelled(&ctx, ty)));
            }
        }
        expect_file!["variadic_list/collectors.txt"].assert_eq(&rows);
    }

    #[test]
    fn a_bound_pack_holds_its_elements() {
        let ctx = registered_context();
        let types = vec![named_types::int(&ctx), named_types::bool(&ctx)];
        let ty = |list| {
            let owned = PayloadTyArg::Val(held(&ctx, PayloadValue::Bool(true)));
            applied(&ctx, LangItem::VariadicPack.linked(), vec![list, owned])
        };
        let bound = ty(PayloadTyArg::Val(type_list(&ctx, &types)));
        assert_eq!(pack_element_types(&ctx, bound), Some(types));
        assert_eq!(pack_spread(&ctx, bound), None);
        let element = spread(&ctx, &[]);
        let open = ty(PayloadTyArg::Ty(element));
        assert_eq!(pack_element_types(&ctx, open), None);
        assert_eq!(pack_spread(&ctx, open), Some(element));
    }
}
