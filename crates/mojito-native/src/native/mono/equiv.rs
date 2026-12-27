//! What two types an instance holds are to each other: one layout
//! ([`fields_equivalent`]), or one type but for what erases from the runtime
//! ABI ([`ty_equal_modulo_origins`]).

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::kgen::param::domain::declared_struct;
use mojito_dialect::kgen::param::order::{self, same_type};
use mojito_dialect::kgen::parameter_replacer::{ParameterReplacer, Replaced, Replacing};
use mojito_dialect::kgen::pog::PogDefault;
use mojito_dialect::kgen::types::{
    FuncType, ParamListType, PointerType, StructType as TupleType, VariantType,
};
use mojito_dialect::kgen::utils::signature_types;
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::types::{RefPackType, RefType, StructType};
use mojito_dialect::mojito::{ComptimeListType, RuntimePackType, VariadicPackType};
use mojito_dialect::pliron::r#type::Type;
use mojito_dialect::pop::memory::pointer_layout;
use mojito_dialect::pop::types::ArrayType;
use mojito_dialect::type_facts::same_space;

/// Field-list equivalence for name-colliding struct instances: strict
/// structural equality except that pointer types collapse (one opaque
/// target word, drop-inert) and origins erase, recursing through nested
/// aggregate shapes and reference referents.
pub(super) fn fields_equivalent(
    ctx: &Context,
    a: &[(String, TypeHandle)],
    b: &[(String, TypeHandle)],
) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|((a_name, a), (b_name, b))| a_name == b_name && types_equivalent(ctx, *a, *b))
}

/// How many leading method `param_decls` restate the owner struct's own
/// parameters: `__init__` declarations prepend them, and the owner-bound
/// instance identity already carries their solutions.
pub(super) fn owner_covered_prefix(
    struct_params: &[ParamDecl],
    method_params: &[ParamDecl],
) -> usize {
    if struct_params.is_empty() || method_params.len() < struct_params.len() {
        return 0;
    }
    if struct_params
        .iter()
        .zip(method_params)
        .all(|(s, m)| s.id() == m.id())
    {
        struct_params.len()
    } else {
        0
    }
}

/// Structural type equality that ignores `ref` and struct origin components
/// (which erase from the runtime ABI and vary per call site), while still
/// requiring mutability agreement. A `Pointer` is the struct upstream
/// declares, so its `mut` and address-space value arguments compare as any
/// struct's value arguments do.
pub(super) fn ty_equal_modulo_origins(ctx: &Context, a: TypeHandle, b: TypeHandle) -> bool {
    let same = |a: TypeHandle, b: TypeHandle| ty_equal_modulo_origins(ctx, a, b);
    if a == b {
        return true;
    }
    if let Some((a, b)) = both::<RefType>(ctx, a, b) {
        return same_type(ctx, a.origin.ty, b.origin.ty)
            && same_space(ctx, &a.address_space, &b.address_space)
            && same(a.referent, b.referent);
    }
    if let Some((a, b)) = both::<PointerType>(ctx, a, b) {
        return same_space(ctx, &a.address_space, &b.address_space) && same(a.element, b.element);
    }
    if let Some((a, b)) = both::<FuncType>(ctx, a, b) {
        return same_signature(ctx, &a, &b);
    }
    if let Some((a, b)) = both::<ComptimeListType>(ctx, a, b) {
        return same(a.0, b.0);
    }
    if let Some((a, b)) = both::<ParamListType>(ctx, a, b) {
        return same(a.0, b.0);
    }
    if let Some((a, b)) = both::<VariadicPackType>(ctx, a, b) {
        return same(a.0, b.0);
    }
    let held = both::<RefPackType>(ctx, a, b)
        .map(|(a, b)| (a.elements, b.elements))
        .or_else(|| both::<TupleType>(ctx, a, b).map(|(a, b)| (a.0, b.0)))
        .or_else(|| both::<RuntimePackType>(ctx, a, b).map(|(a, b)| (a.0, b.0)))
        .or_else(|| both::<VariantType>(ctx, a, b).map(|(a, b)| (a.0, b.0)));
    if let Some((a, b)) = held {
        return paired(&a, &b, same);
    }
    applications_agree(ctx, a, b, same).unwrap_or_else(|| same_type(ctx, a, b))
}

/// Whether two types are one but for their origins, a struct's instance being
/// the struct it instantiates applied to the instance's arguments.
pub(super) fn same_template_modulo_origins(ctx: &Context, a: TypeHandle, b: TypeHandle) -> bool {
    let spelled = |ty| Replacing::new(ctx, &TemplateSpelling).ty(ty).ok();
    spelled(a)
        .zip(spelled(b))
        .is_some_and(|(a, b)| ty_equal_modulo_origins(ctx, a, b))
}

/// The replacer that spells a struct's instance by its template.
struct TemplateSpelling;

impl ParameterReplacer for TemplateSpelling {
    fn try_replace_type(
        &self,
        walk: &mut Replacing<'_, Self>,
        ty: TypeHandle,
    ) -> Replaced<TypeHandle> {
        let ctx = walk.context();
        let Some(applied) = dyn_cast::<StructType>(ctx, ty) else {
            return Ok(None);
        };
        let template = nominal_template(&applied.symbol);
        if template == applied.symbol {
            return Ok(None);
        }
        let args = applied
            .args
            .iter()
            .map(|argument| walk.ty_arg(argument))
            .collect::<Result<_, _>>()?;
        Ok(Some(application(ctx, template, args)))
    }
}

/// Both types as a `T`, when each is one.
fn both<T: Type + Clone>(ctx: &Context, a: TypeHandle, b: TypeHandle) -> Option<(T, T)> {
    let held = |ty| dyn_cast::<T>(ctx, ty).map(|held| (*held).clone());
    held(a).zip(held(b))
}

/// Whether `a` and `b` have one length and `agree` position by position.
fn paired(
    a: &[TypeHandle],
    b: &[TypeHandle],
    agree: impl Fn(TypeHandle, TypeHandle) -> bool,
) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| agree(*a, *b))
}

/// Whether two struct applications name one struct and their arguments agree:
/// types by `agree`, values as one parameter, and any two origins, which
/// erase. `None` when either type is no struct application, or a `SIMD`'s.
fn applications_agree(
    ctx: &Context,
    a: TypeHandle,
    b: TypeHandle,
    agree: impl Fn(TypeHandle, TypeHandle) -> bool,
) -> Option<bool> {
    let (a, b) = (declared_struct(ctx, a)?, declared_struct(ctx, b)?);
    Some(
        a.symbol == b.symbol
            && a.args.len() == b.args.len()
            && a.args.iter().zip(&b.args).all(|(a, b)| match (a, b) {
                (PayloadTyArg::Ty(a), PayloadTyArg::Ty(b)) => agree(*a, *b),
                (PayloadTyArg::Val(a), PayloadTyArg::Val(b)) => order::same(ctx, *a, *b),
                (PayloadTyArg::Origin { .. }, PayloadTyArg::Origin { .. }) => true,
                _ => false,
            }),
    )
}

/// Whether two function types take and return the same types alike. Their
/// capture sets (`thin` or `capturing[origin@N]`), argument names, and
/// conventions erase from the runtime ABI: one two-word value shape serves
/// every `def(...)` contract with the same parameter, return, and raising
/// structure.
fn same_signature(ctx: &Context, a: &FuncType, b: &FuncType) -> bool {
    a.metadata.effects.throws == b.metadata.effects.throws
        && a.args.pogs.len() == b.args.pogs.len()
        && a.args.pogs.iter().zip(&b.args.pogs).all(|(a, b)| {
            a.passing == b.passing
                && a.variadic == b.variadic
                && matches!(a.default, PogDefault::Absent)
                    == matches!(b.default, PogDefault::Absent)
        })
        && paired(
            &signature_types(ctx, a),
            &signature_types(ctx, b),
            |a, b| ty_equal_modulo_origins(ctx, a, b),
        )
}

/// Whether values of the two types lay out and drop alike
/// ([`fields_equivalent`]).
fn types_equivalent(ctx: &Context, a: TypeHandle, b: TypeHandle) -> bool {
    let equivalent = |a: TypeHandle, b: TypeHandle| types_equivalent(ctx, a, b);
    if a == b {
        return true;
    }
    if pointer_layout(ctx, a).is_some() && pointer_layout(ctx, b).is_some()
        || both::<PointerType>(ctx, a, b).is_some()
    {
        return true;
    }
    if let Some((a, b)) = both::<RefPackType>(ctx, a, b) {
        return a.elements.len() == b.elements.len();
    }
    // A reference is one target word whatever its origin.
    if let Some((a, b)) = both::<RefType>(ctx, a, b) {
        return same_type(ctx, a.origin.ty, b.origin.ty) && equivalent(a.referent, b.referent);
    }
    if let Some((a, b)) = both::<VariadicPackType>(ctx, a, b) {
        return equivalent(a.0, b.0);
    }
    if let Some((a, b)) = both::<ArrayType>(ctx, a, b) {
        return a.size == b.size && equivalent(a.element, b.element);
    }
    let held = both::<TupleType>(ctx, a, b)
        .map(|(a, b)| (a.0, b.0))
        .or_else(|| both::<RuntimePackType>(ctx, a, b).map(|(a, b)| (a.0, b.0)));
    if let Some((a, b)) = held {
        return paired(&a, &b, equivalent);
    }
    applications_agree(ctx, a, b, equivalent).unwrap_or_else(|| same_type(ctx, a, b))
}
