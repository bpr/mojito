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

use mojito_checked::declaration::{FunctionDeclaration, StructDeclaration};
use mojito_checked::declarations::Declarations;
use mojito_types::types::{ParamDecl, Ty, TyArg, TyKind};
use std::collections::HashSet;

use crate::place::UseMode;
use crate::slots::returns_out_self;

/// A function's declaration, by the function's name.
pub type FunctionDeclarations<'d> = dyn Fn(&str) -> Option<&'d FunctionDeclaration> + 'd;

/// Whether a copy or move naming no constructor is the value itself, as
/// upstream's copy and move insertion leaves a trivially copyable or
/// movable value.
///
/// Its result's type `dest` and its operand's type `value` agree, and it
/// runs no code in any instance: a copy's type copies by its bits
/// (`copy_runs_no_code`), a move's moves by them in every instance.
pub fn forwards_trivially(
    site: LifecycleSite,
    (dest, value): (&Ty, &Ty),
    declarations: &Declarations,
) -> bool {
    dest == value
        && match site {
            LifecycleSite::Copy => declarations.copy_runs_no_code(dest),
            LifecycleSite::Move => moves_by_bits_in_every_instance(dest, declarations),
        }
}

/// The struct arguments a call of the copy or move constructor `symbol`
/// passes for the value of type `ty` it copies or moves.
///
/// They are the parameters its declaration restates, as a construction
/// passes them; none for an instance constructor (`applied` false), which
/// restates none.
///
/// `None` for a constructor whose declaration `declarations` does not
/// answer, which raises or takes anything but the one value after `out
/// self`, or for a `ty` applying fewer arguments than it restates: a site
/// naming such a constructor stays a use.
pub fn constructor_call_arguments(
    symbol: &str,
    declarations: &FunctionDeclarations<'_>,
    ty: &Ty,
    applied: bool,
) -> Option<Vec<TyArg>> {
    let declaration = declarations(symbol)?;
    let struct_arguments = if applied {
        restated_arguments(&declaration.param_decls, ty)?
    } else {
        Vec::new()
    };
    constructs_from_one_value(symbol, declaration).then_some(struct_arguments)
}

/// The compile-time arguments a call of the struct `ty`'s `initializer`
/// binds its whole declared list by.
///
/// They are the type's arguments, one per parameter
/// ([`ParamDecl::constructor_call_arguments`]), a lone pack the type spells
/// element by element (`Tuple[Int, Bool]`) passed whole as a direct call
/// passes it.
pub fn initializer_arguments(
    ty: &Ty,
    initializer: &str,
    declarations: &Declarations,
) -> Vec<TyArg> {
    let TyKind::Struct(name, arguments) = ty.kind() else {
        return Vec::new();
    };
    let arguments = declarations
        .structure(mojito_types::types::struct_template(name))
        .and_then(|declaration| {
            mojito_types::types::lone_pack_arguments(&declaration.argument_view(), arguments)
        })
        .unwrap_or_else(|| arguments.clone());
    declarations.function(initializer).map_or_else(
        || arguments.clone(),
        |declaration| ParamDecl::constructor_call_arguments(&declaration.param_decls, &arguments),
    )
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

/// A struct's declaration, by the struct's name.
pub type StructDeclarations<'d> = dyn Fn(&str) -> Option<&'d StructDeclaration> + 'd;

/// The struct types copying or moving a value of each `pending` type
/// reaches, by its `member`, and whether one is symbolic.
///
/// A struct's fields are reached through `structs` only where the struct
/// records no `member`. Each element of a tuple, pack, or variant is
/// reached.
pub fn relocated_types(
    mut pending: Vec<Ty>,
    member: &str,
    structs: &StructDeclarations<'_>,
) -> (Vec<Ty>, bool) {
    let mut seen = HashSet::new();
    let mut reached = Vec::new();
    let mut symbolic = false;
    while let Some(ty) = pending.pop() {
        if !seen.insert(ty.clone()) {
            continue;
        }
        match ty.kind() {
            struct_ty if let Some((name, _)) = struct_ty.as_non_simd_struct() => {
                let declaration = structs(name);
                if declaration.is_none_or(|declaration| declaration.member(member).is_none()) {
                    pending.extend(
                        declaration
                            .into_iter()
                            .flat_map(|declaration| &declaration.fields)
                            .map(|(_, field)| field.clone()),
                    );
                }
                reached.push(ty);
            }
            TyKind::Tuple(items) | TyKind::RuntimePack(items) | TyKind::Variant(items) => {
                pending.extend(items.iter().cloned());
            }
            TyKind::ComptimeList(item)
            | TyKind::VariadicPack(item)
            | TyKind::PopArray { element: item, .. } => pending.push(item.clone()),
            TyKind::Infer
            | TyKind::Param { .. }
            | TyKind::Assoc { .. }
            | TyKind::Dependent(_)
            | TyKind::SelfType => symbolic = true,
            _ => {}
        }
    }
    (reached, symbolic)
}

/// A struct's declared field types, by the struct's name.
pub type StructFields<'d> = dyn Fn(&str) -> Option<&'d [(String, Ty)]> + 'd;

/// What a body tears down without naming a destructor.
pub struct Destroyed {
    /// The struct types whose `__deinit__` it may run.
    pub structs: Vec<Ty>,
    /// Whether it tears down a value of a type only an instantiation
    /// resolves, whose destructor no walk of a generic body can name.
    pub symbolic: bool,
    /// Each type a drop tears down whole beside the destructor it names.
    pub named: Vec<(Ty, String)>,
}

/// What a body copies and moves without naming a constructor.
pub struct Relocated {
    /// The struct types whose `__copyinit__` it may run.
    pub copied: Vec<Ty>,
    /// The struct types whose `__moveinit__` it may run.
    pub moved: Vec<Ty>,
    /// Whether it copies or moves a value of a type only an instantiation
    /// resolves, whose members no walk of a generic body can name.
    pub symbolic: bool,
}

/// The struct types the values `pending` reach, each beside whether the
/// whole value is reached or only its fields.
///
/// A reached struct's fields are reached whole through `fields`, as is each
/// element of a tuple, pack, or variant. A symbolic type marks the result
/// symbolic.
pub fn close_over_fields(mut pending: Vec<(Ty, bool)>, fields: &StructFields<'_>) -> Destroyed {
    let mut seen = HashSet::new();
    let mut destroyed = Destroyed {
        structs: Vec::new(),
        symbolic: false,
        named: Vec::new(),
    };
    while let Some((ty, whole)) = pending.pop() {
        if !seen.insert((ty.clone(), whole)) {
            continue;
        }
        match ty.kind() {
            struct_ty if let Some((name, _)) = struct_ty.as_non_simd_struct() => {
                if whole {
                    destroyed.structs.push(ty.clone());
                }
                pending.extend(
                    fields(name)
                        .into_iter()
                        .flatten()
                        .map(|(_, field)| (field.clone(), true)),
                );
            }
            TyKind::Tuple(items) | TyKind::RuntimePack(items) | TyKind::Variant(items) => {
                pending.extend(items.iter().map(|item| (item.clone(), true)));
            }
            TyKind::ComptimeList(item)
            | TyKind::VariadicPack(item)
            | TyKind::PopArray { element: item, .. } => {
                pending.push((item.clone(), true));
            }
            TyKind::Infer
            | TyKind::Param { .. }
            | TyKind::Assoc { .. }
            | TyKind::Dependent(_)
            | TyKind::SelfType => destroyed.symbolic = true,
            _ => {}
        }
    }
    destroyed
}

/// [`close_over_fields`] over the fields `declarations` give each struct.
pub fn destroyed_by(pending: Vec<(Ty, bool)>, declarations: &Declarations) -> Destroyed {
    close_over_fields(pending, &|name| {
        declarations
            .structure(name)
            .map(|structure| structure.fields.as_slice())
    })
}

/// The arguments of the value type `ty` for the struct parameters `decls`
/// a constructor restates, a value for every one, origins and their
/// `mut=` values in place, as the instance holds them. A pack struct
/// applied element by element (`Tuple[Int, Bool]`) binds its pack to the
/// list of those types and the pack's visible binder to its `TypeList`
/// ([`mojito_types::types::declared_pack_arguments`]), as its
/// construction does; one restating a value parameter besides its pack
/// takes none here. A pack struct spelled with its pack as one argument
/// (`VariadicPack[mut, origin, Trait, owned, *Ts]`) binds each parameter
/// to its argument in declared order. `None` when `ty` applies too few.
fn restated_arguments(decls: &[ParamDecl], ty: &Ty) -> Option<Vec<TyArg>> {
    let variadic = |decl: &ParamDecl| {
        matches!(
            decl,
            ParamDecl::Type { variadic: true, .. } | ParamDecl::Value { variadic: true, .. }
        )
    };
    let (name, arguments) = ty.kind().as_non_simd_struct()?;
    if mojito_types::types::binds_pack_elementwise(name)
        && decls.iter().any(variadic)
        && !ParamDecl::argument_binders(decls)
            .all(|decl| variadic(decl) || matches!(decl, ParamDecl::Type { .. }))
    {
        return None;
    }
    let arguments = mojito_types::types::declared_pack_arguments(name, decls, arguments);
    (arguments.len() == decls.len()).then(|| {
        arguments
            .iter()
            .map(|argument| match argument {
                // A pack bound to a list computed from packs still open
                // (`Tuple[*Ts.reverse()]`) is that list's value.
                TyArg::Ty(ty) if let Some(list) = mojito_types::types::list_spread(ty) => {
                    TyArg::expr(list.clone())
                }
                argument => argument.clone(),
            })
            .collect()
    })
}

/// Whether a move of a value of `ty` runs no `__moveinit__` in any
/// instance: a type with no symbolic part, a struct whose member table
/// records none, and compiler-private tuple, pack, `Variant`, or
/// `!pop.array` storage, which moves by its bits in every instance.
fn moves_by_bits_in_every_instance(ty: &Ty, declarations: &Declarations) -> bool {
    match ty.kind() {
        TyKind::Tuple(_)
        | TyKind::RuntimePack(_)
        | TyKind::Variant(_)
        | TyKind::PopArray { .. } => true,
        struct_ty if struct_ty.as_non_simd_struct().is_some() => {
            declarations.struct_member(ty, "__moveinit__").is_none()
        }
        _ => !mojito_types::types::is_symbolic(ty),
    }
}

/// The type of the payload a variant construction selects by `index` among
/// `alternatives`; none for an index only an instantiation resolves.
pub fn variant_payload_ty<'a>(
    alternatives: &'a [mojito_types::types::Ty],
    index: &mojito_types::types::VariantIndex,
) -> Option<&'a mojito_types::types::Ty> {
    alternatives.get(index.known()?)
}
