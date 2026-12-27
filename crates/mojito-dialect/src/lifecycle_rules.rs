//! The rules of upstream's copy and move insertion.
//!
//! The dialects' drop elaboration reads which constructor call a copy or
//! move is, with the struct arguments it passes, and which copy or move
//! is the value itself.
//!
//! A copy or move naming a constructor that takes the value as its one
//! parameter after `out self` is that constructor's call
//! ([`constructs_from_one_value`]), passing the value's struct arguments
//! as the constructor's compile-time arguments, which its declaration
//! restates ([`constructor_call_arguments`]). One naming none that runs no
//! code in any instance of its type is the value itself
//! ([`forwards_trivially`]). A load of a slot that copies or moves runs its
//! type's `__copyinit__` or `__moveinit__` ([`use_constructor_member`]),
//! and a type recording no such member copies or moves the struct types
//! its fields reach ([`relocated_types`]).

use pliron::context::Context;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::utils::table::HSet;

use mojito_checked::declaration::FunctionDeclaration;
use mojito_symbol::symbol::specialization_template;
use mojito_types::types::binds_pack_elementwise;

use crate::kgen::declared_params::{
    DeclaredParam, DeclaredParams, computed_spread, declared_pack_arguments, is_spread,
    type_arguments,
};
use crate::kgen::module::KgenModule;
use crate::kgen::param::domain::declared_struct;
use crate::kgen::param::list::type_list;
use crate::kgen::param::order::same_type;
use crate::kgen::parameter_replacer::is_pack_value;
use crate::kgen::pog::DeclExtra;
use crate::kgen::types::{GeneratorType, ParamType};
use crate::kgen::utils::{elements, is_parametric, positional_elements};
use crate::lit::origin::{OriginKey, OriginPayload};
use crate::lit::structs::StructDeclOp;
use crate::lit::type_decl_info::TypeDeclInfo;
use crate::lit::types::OriginSetType;
use crate::mojito::{InferType, RuntimePackType};
use crate::place::UseMode;
use crate::pop::types::ArrayType;
use crate::slots::returns_out_self;
use crate::types::{PayloadOriginKind, PayloadTyArg, dyn_cast, isa};

/// Whether a copy or move naming no constructor is the value itself, as
/// upstream's copy and move insertion leaves a trivially copyable or
/// movable value.
///
/// Its result's type `dest` and its operand's type `value` agree, and it
/// runs no code in any instance: a copy's type copies by its bits
/// (`copy_runs_no_code`), a move's moves by them in every instance.
///
/// # Errors
///
/// As [`TypeDeclInfo::copy_runs_no_code`].
pub fn forwards_trivially(
    ctx: &Context,
    site: LifecycleSite,
    (dest, value): (TypeHandle, TypeHandle),
    types: &TypeDeclInfo,
) -> Result<bool> {
    if !same_type(ctx, dest, value) {
        return Ok(false);
    }
    match site {
        LifecycleSite::Copy => types.copy_runs_no_code(ctx, dest),
        LifecycleSite::Move => Ok(moves_by_bits_in_every_instance(ctx, dest, types.module())),
    }
}

/// The struct arguments a call of the copy or move constructor `symbol`
/// passes for the value of type `ty` it copies or moves.
///
/// They are the parameters its declaration restates, as a construction
/// passes them.
///
/// `None` for a constructor `module` does not declare, which raises or takes
/// anything but the one value after `out self`, or for a `ty` applying fewer
/// arguments than it restates: a site naming such a constructor stays a use.
///
/// # Errors
///
/// As [`KgenModule::callee`].
pub fn constructor_call_arguments(
    ctx: &Context,
    symbol: &str,
    module: &KgenModule,
    ty: TypeHandle,
) -> Result<Option<Vec<PayloadTyArg>>> {
    let Some(callee) = module.callee(ctx, symbol)? else {
        return Ok(None);
    };
    Ok(constructs_from_one_value(symbol, &callee.declaration)
        .then(|| restated_arguments(ctx, callee.signature, ty))
        .flatten())
}

/// The compile-time arguments a call of the struct `ty`'s initializer, of the
/// type `callee`, binds its whole declared list by.
///
/// They are the type's arguments, one per parameter, a lone pack the type
/// spells element by element (`Tuple[Int, Bool]`) passed whole as a direct
/// call passes it, then a value for each parameter the initializer declares
/// itself: an origin's unbound, and any other's own read, arriving with the
/// elaborated call.
pub fn initializer_arguments(
    ctx: &Context,
    ty: TypeHandle,
    callee: TypeHandle,
) -> Vec<PayloadTyArg> {
    let Some(applied) = declared_struct(ctx, ty) else {
        return Vec::new();
    };
    let Some(callee) = dyn_cast::<GeneratorType>(ctx, callee) else {
        return applied.args.clone();
    };
    let declared = DeclaredParams::new(ctx, &callee);
    let owner = specialization_template(&applied.symbol).unwrap_or(&applied.symbol);
    let own: Vec<&DeclaredParam<'_>> = declared
        .arguments_params()
        .take_while(|param| param.id().0 == owner)
        .collect();
    let mut arguments =
        lone_pack_arguments(ctx, &own, &applied.args).unwrap_or_else(|| applied.args.clone());
    let left_out = declared.params().iter().skip(arguments.len());
    arguments.extend(left_out.map(|param| match param.decl {
        DeclExtra::Origin { .. } => PayloadTyArg::Origin {
            origin: OriginKey::new(ctx, OriginPayload::Unbound),
            kind: if isa::<OriginSetType>(ctx, param.input) {
                PayloadOriginKind::Set
            } else {
                PayloadOriginKind::Origin
            },
        },
        _ => PayloadTyArg::Val(param.own_read(ctx)),
    }));
    arguments
}

/// Which lifecycle site [`forwards_trivially`] judges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleSite {
    /// A `mojito.value_copy`.
    Copy,
    /// A `mojito.value_move`.
    Move,
}

/// Whether the constructor `symbol`, declared by `declaration`, takes the
/// value it copies or moves as its one parameter after `out self`,
/// raising nothing, so a copy or move naming it is its call.
pub fn constructs_from_one_value(symbol: &str, declaration: &FunctionDeclaration) -> bool {
    returns_out_self(symbol, declaration)
        && !declaration.raises
        && declaration.variadic.is_none()
        && declaration.kw_variadic.is_none()
        && declaration.param_names.len() == 1
}

/// The lifecycle member a load of a slot in `mode` runs: `__copyinit__` for a
/// copy, `__moveinit__` for a move, none for a borrow or a forward.
pub const fn use_constructor_member(mode: UseMode) -> Option<&'static str> {
    match mode {
        UseMode::Copy => Some("__copyinit__"),
        UseMode::Move => Some("__moveinit__"),
        UseMode::BorrowShared | UseMode::BorrowMut | UseMode::Forward => None,
    }
}

/// A program's structs, as a walk of the types a value reaches asks of them.
pub trait StructTable {
    /// The types the struct `name` declares its fields of; `None` for a struct
    /// the table does not hold.
    fn declared_fields(&self, ctx: &Context, name: &str) -> Option<Vec<TypeHandle>>;

    /// Whether the member table of the struct `name` records the lifecycle
    /// member `member`.
    fn records_member(&self, ctx: &Context, name: &str, member: &str) -> bool;
}

impl<F: Fn(&str) -> Option<StructDeclOp>> StructTable for F {
    fn declared_fields(&self, ctx: &Context, name: &str) -> Option<Vec<TypeHandle>> {
        let fields = self(name)?.fields(ctx);
        Some(fields.into_iter().map(|(_, field)| field).collect())
    }

    fn records_member(&self, ctx: &Context, name: &str, member: &str) -> bool {
        self(name).is_some_and(|structure| structure.member(ctx, member).is_some())
    }
}

/// The struct types copying or moving a value of each `pending` type
/// reaches, by its `member`, and whether one is symbolic.
///
/// A struct's fields are reached through `structs` only where the struct
/// records no `member`. Each element of a tuple, pack, or variant is
/// reached.
pub fn relocated_types(
    ctx: &Context,
    mut pending: Vec<TypeHandle>,
    member: &str,
    structs: &dyn StructTable,
) -> (Vec<TypeHandle>, bool) {
    let mut seen = HSet::default();
    let mut reached = Vec::new();
    let mut symbolic = false;
    while let Some(ty) = pending.pop() {
        if !seen.insert(ty) {
            continue;
        }
        if let Some(applied) = declared_struct(ctx, ty) {
            if !structs.records_member(ctx, &applied.symbol, member) {
                pending.extend(
                    structs
                        .declared_fields(ctx, &applied.symbol)
                        .into_iter()
                        .flatten(),
                );
            }
            reached.push(ty);
        } else if let Some(elements) = elements(ctx, ty) {
            pending.extend(elements);
        } else {
            symbolic |= is_resolved_by_an_instance(ctx, ty);
        }
    }
    (reached, symbolic)
}

/// What a body tears down without naming a destructor.
pub struct Destroyed {
    /// The struct types whose `__deinit__` it may run.
    pub structs: Vec<TypeHandle>,
    /// Whether it tears down a value of a type only an instantiation
    /// resolves, whose destructor no walk of a generic body can name.
    pub symbolic: bool,
}

/// The struct types the values of the types `pending` reach.
///
/// A reached struct's fields are reached through `structs`, as is each
/// element of a tuple, pack, or variant. A symbolic type marks the result
/// symbolic.
pub fn close_over_fields(
    ctx: &Context,
    mut pending: Vec<TypeHandle>,
    structs: &dyn StructTable,
) -> Destroyed {
    let mut seen = HSet::default();
    let mut destroyed = Destroyed {
        structs: Vec::new(),
        symbolic: false,
    };
    while let Some(ty) = pending.pop() {
        if !seen.insert(ty) {
            continue;
        }
        let reached = if let Some(applied) = declared_struct(ctx, ty) {
            destroyed.structs.push(ty);
            structs.declared_fields(ctx, &applied.symbol)
        } else {
            elements(ctx, ty)
        };
        destroyed.symbolic |= is_resolved_by_an_instance(ctx, ty);
        pending.extend(reached.into_iter().flatten());
    }
    destroyed
}

/// [`close_over_fields`] over the structs `module` declares.
pub fn destroyed_by(ctx: &Context, pending: Vec<TypeHandle>, module: &KgenModule) -> Destroyed {
    close_over_fields(ctx, pending, &|name: &str| module.lookup_struct(name))
}

/// The arguments of the value type `ty` for the struct parameters a
/// constructor of the type `callee` restates, a value for every one, origins
/// and their `mut=` values in place, as the instance holds them.
///
/// A pack struct applied element by element (`Tuple[Int, Bool]`) binds its
/// pack to the list of those types and the pack's visible parameter to its
/// `TypeList` ([`declared_pack_arguments`]), as its construction does; one
/// restating a value parameter besides its pack takes none here. A pack struct
/// spelled with its pack as one argument
/// (`VariadicPack[mut, origin, Trait, owned, *Ts]`) binds each parameter to its
/// argument in declared order. `None` when `ty` applies too few.
fn restated_arguments(
    ctx: &Context,
    callee: TypeHandle,
    ty: TypeHandle,
) -> Option<Vec<PayloadTyArg>> {
    let applied = declared_struct(ctx, ty)?;
    let callee = dyn_cast::<GeneratorType>(ctx, callee)?;
    let declared = DeclaredParams::new(ctx, &callee);
    let params: Vec<&DeclaredParam<'_>> = declared.params().iter().collect();
    if binds_pack_elementwise(&applied.symbol)
        && params.iter().any(|param| param.is_variadic())
        && !declared
            .arguments_params()
            .all(|param| param.is_variadic() || matches!(param.decl, DeclExtra::Type { .. }))
    {
        return None;
    }
    let arguments = declared_pack_arguments(ctx, &applied.symbol, &params, applied.args.clone());
    (arguments.len() == params.len()).then(|| {
        arguments
            .into_iter()
            .map(|argument| match argument {
                // A pack bound to a list computed from packs still open
                // (`Tuple[*Ts.reverse()]`) is that list's value.
                PayloadTyArg::Ty(ty) => {
                    computed_spread(ctx, ty).map_or(argument, PayloadTyArg::Val)
                }
                argument => argument,
            })
            .collect()
    })
}

/// The arguments of an application of a struct keyed on its lone type pack,
/// one for each of `params`, all it declares but its origins.
///
/// The origins are dropped, and the pack's list is a whole argument (a bound
/// list, a runtime pack, a spread) or the types spelled element by element
/// (`Tuple[Int, Bool]`) gathered into one, beside its visible parameter's
/// `TypeList`. `None` for another struct, or arguments already aligned.
fn lone_pack_arguments(
    ctx: &Context,
    params: &[&DeclaredParam<'_>],
    arguments: &[PayloadTyArg],
) -> Option<Vec<PayloadTyArg>> {
    let visible = match params {
        [list, visible] if list.is_type_pack() && visible.is_visible_type_pack(ctx) => {
            Some(visible)
        }
        [list] if list.is_type_pack() => None,
        _ => return None,
    };
    let arguments: Vec<PayloadTyArg> = arguments
        .iter()
        .filter(|argument| !matches!(argument, PayloadTyArg::Origin { .. }))
        .cloned()
        .collect();
    if arguments
        .iter()
        .any(|argument| is_pack_value(ctx, argument))
    {
        return None;
    }
    let whole = |ty| isa::<RuntimePackType>(ctx, ty) || is_spread(ctx, ty);
    let list = match arguments.as_slice() {
        [list @ PayloadTyArg::Val(_)] => list.clone(),
        [list @ PayloadTyArg::Ty(ty)] if whole(*ty) => list.clone(),
        elements => PayloadTyArg::Val(type_list(ctx, &type_arguments(elements)?)),
    };
    Some(
        std::iter::once(list)
            .chain(visible.map(|visible| visible.visible_pack(ctx)))
            .collect(),
    )
}

/// Whether a move of a value of `ty` runs no `__moveinit__` in any
/// instance: a type with no symbolic part, a struct whose member table
/// records none, and compiler-private tuple, pack, `Variant`, or
/// `!pop.array` storage, which moves by its bits in every instance.
fn moves_by_bits_in_every_instance(ctx: &Context, ty: TypeHandle, module: &KgenModule) -> bool {
    if let Some(applied) = declared_struct(ctx, ty) {
        return module
            .lookup_struct(&applied.symbol)
            .and_then(|structure| structure.member(ctx, "__moveinit__"))
            .is_none();
    }
    positional_elements(ctx, ty).is_some() || isa::<ArrayType>(ctx, ty) || !is_parametric(ctx, ty)
}

/// Whether `ty` is a type only an instantiation resolves.
fn is_resolved_by_an_instance(ctx: &Context, ty: TypeHandle) -> bool {
    isa::<ParamType>(ctx, ty) || isa::<InferType>(ctx, ty)
}
