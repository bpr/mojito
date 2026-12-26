//! The compile-time parameters in scope of a body, as upstream nests a
//! generator in the declarations enclosing it, and the ones an application
//! of a nested body binds.

use std::collections::HashSet;

use mojito_checked::declaration::{FunctionDeclaration, StructDeclaration, TraitDeclaration};
use mojito_types::types::ParamDecl;

/// The compile-time parameters in scope of the body `name`: those of each
/// declaration enclosing it, outermost first, then its own.
///
/// A nested body is a generator over its enclosing declarations' binders
/// and over the binders of the regions it is declared in, which come
/// between them and its own. A closure's body is a method of its storage
/// struct, which `structs` declares, whose own parameters stand for the
/// enclosing binders the closure names: they lead the scope of the method and of
/// the bodies nested in it, which read them by name as a nested body
/// reads its enclosing declarations' (an ordinary method reads its
/// struct's through its receiver alone).
pub fn binder_scope<'a>(
    name: &str,
    lookup: impl Fn(&str) -> Option<&'a FunctionDeclaration>,
    structs: impl Fn(&str) -> Option<&'a StructDeclaration>,
) -> Vec<&'a ParamDecl> {
    scope_by(name, lookup, structs, |declaration| {
        declaration.argument_binders().collect()
    })
}

/// [`binder_scope`] as a compile-time application of the body `name`
/// binds it.
///
/// Each declaration contributes its [`application_binders`], as upstream
/// applies a nested generator to its enclosing declarations' whole lists,
/// origins erased.
pub fn application_scope<'a>(
    name: &str,
    lookup: impl Fn(&str) -> Option<&'a FunctionDeclaration>,
    structs: impl Fn(&str) -> Option<&'a StructDeclaration>,
) -> Vec<&'a ParamDecl> {
    scope_by(name, lookup, structs, application_binders)
}

/// The binders of `declaration` an application of a body nested in it
/// binds.
///
/// They are its argument binders and the origin `mut=` binders it owns
/// ([`mojito_symbol::symbol::owns_binder`]), in declared order. A restated
/// struct's `mut=` binder is its instance's, which the body reads through
/// `Self`.
pub fn application_binders(declaration: &FunctionDeclaration) -> Vec<&ParamDecl> {
    let decls = &declaration.param_decls;
    decls
        .iter()
        .filter(|decl| {
            decl.is_argument_binder(decls)
                || (decl.is_origin_mutability_binder(decls)
                    && mojito_symbol::symbol::owns_binder(
                        &declaration.lowered_name,
                        &decl.id().owner,
                    ))
        })
        .collect()
}

/// The compile-time parameters of the trait whose member `name` is, or is
/// nested in: upstream's `_Self`, which encloses the member as a struct's
/// binders enclose its methods. `None` for any other body.
pub fn trait_owner_binders<'a>(
    name: &str,
    lookup: impl Fn(&str) -> Option<&'a FunctionDeclaration>,
    structs: impl Fn(&str) -> Option<&'a StructDeclaration>,
    traits: impl Fn(&str) -> Option<&'a TraitDeclaration>,
) -> Option<&'a [ParamDecl]> {
    let root = enclosing_root(name, &lookup);
    let (owner, _) = mojito_symbol::symbol::split_method_symbol(root)?;
    if structs(owner).is_some() {
        return None;
    }
    traits(owner).map(|declaration| declaration.param_decls.as_slice())
}

/// The binders a compile-time application of the nested body `name` binds
/// before its own parameters, as upstream applies a nested generator to
/// the binders in scope where it is declared.
///
/// They are the struct parameters of the method it is nested in, then its
/// trait owner's ([`trait_owner_binders`]), then its enclosing scope's
/// ([`application_scope`]), each enclosing declaration's own origin `mut=`
/// binders among them, origins erased, each once. An inflated function
/// type's nested callee leads its arguments with these.
pub fn nested_application_scope<'a>(
    name: &str,
    lookup: impl Fn(&str) -> Option<&'a FunctionDeclaration> + Copy,
    structs: impl Fn(&str) -> Option<&'a StructDeclaration> + Copy,
    traits: impl Fn(&str) -> Option<&'a TraitDeclaration>,
) -> Vec<ParamDecl> {
    let root = enclosing_root(name, &lookup);
    let owner = mojito_symbol::symbol::split_method_symbol(root)
        .and_then(|(owner, _)| structs(owner))
        .map_or_default(|owner| owner.argument_view().into_owned());
    let mut scope: Vec<ParamDecl> = trait_owner_binders(name, lookup, structs, traits)
        .unwrap_or_default()
        .iter()
        .chain(application_scope(name, lookup, structs))
        .cloned()
        .collect();
    let own = lookup(name).map_or(0, |declaration| application_binders(declaration).len());
    scope.truncate(scope.len().saturating_sub(own));
    let mut seen = HashSet::new();
    owner
        .into_iter()
        .chain(scope)
        .filter(|decl| !matches!(decl, ParamDecl::Origin { .. }))
        .filter(|decl| seen.insert(decl.id().clone()))
        .collect()
}

/// The outermost declaration `name` is nested in, or `name` itself.
fn enclosing_root<'n, 'a: 'n>(
    name: &'n str,
    lookup: &impl Fn(&str) -> Option<&'a FunctionDeclaration>,
) -> &'n str {
    let mut root = name;
    while let Some(enclosing) =
        lookup(root).and_then(|declaration| declaration.enclosing.as_deref())
    {
        root = enclosing;
    }
    root
}

/// The binders in scope of the body `name` ([`binder_scope`]), each
/// declaration contributing the binders `view` gives of it.
fn scope_by<'a>(
    name: &str,
    lookup: impl Fn(&str) -> Option<&'a FunctionDeclaration>,
    structs: impl Fn(&str) -> Option<&'a StructDeclaration>,
    view: impl Fn(&'a FunctionDeclaration) -> Vec<&'a ParamDecl>,
) -> Vec<&'a ParamDecl> {
    let mut chain: Vec<Vec<&ParamDecl>> = Vec::new();
    let mut link = lookup(name);
    while let Some(declaration) = link {
        chain.push(view(declaration));
        chain.push(declaration.region_binders.iter().collect());
        link = declaration.enclosing.as_deref().and_then(&lookup);
        if link.is_none()
            && declaration.is_closure_method()
            && let Some((owner, _)) =
                mojito_symbol::symbol::split_method_symbol(&declaration.lowered_name)
            && let Some(storage) = structs(owner)
        {
            chain.push(storage.argument_binders().collect());
        }
    }
    chain.into_iter().rev().flatten().collect()
}
