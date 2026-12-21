//! The rules of upstream's copy and move insertion that the dialects'
//! drop elaboration reads: which constructor call a copy or move is, with
//! the struct arguments it passes, and which copy or move is the value
//! itself.
//!
//! A copy or move naming a constructor that takes the value as its one
//! parameter after `out self` is that constructor's call
//! ([`constructs_from_one_value`]), passing the value's struct arguments
//! as the constructor's compile-time arguments, which its declaration
//! restates ([`constructor_call_arguments`]). One naming none that runs no
//! code in any instance of its type is the value itself
//! ([`forwards_trivially`]).

use super::{MirDeclarations, MirFunctionDeclaration};
use mojito_types::types::{ParamDecl, Ty, TyArg, TyKind};

/// A function's declaration, by the function's name.
pub type FunctionDeclarations<'d> = dyn Fn(&str) -> Option<&'d MirFunctionDeclaration> + 'd;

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
    declarations: &MirDeclarations,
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

/// Which lifecycle site [`forwards_trivially`] judges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleSite {
    /// A `value.copy`.
    Copy,
    /// A `value.move`.
    Move,
}

/// Whether the constructor `symbol`, declared by `declaration`, takes the
/// value it copies or moves as its one parameter after `out self`,
/// raising nothing, so a copy or move naming it is its call.
pub fn constructs_from_one_value(symbol: &str, declaration: &MirFunctionDeclaration) -> bool {
    super::returns_out_self(symbol, declaration)
        && !declaration.raises
        && declaration.variadic.is_none()
        && declaration.kw_variadic.is_none()
        && declaration.param_names.len() == 1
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
fn moves_by_bits_in_every_instance(ty: &Ty, declarations: &MirDeclarations) -> bool {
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
