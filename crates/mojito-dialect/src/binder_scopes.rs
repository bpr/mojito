//! The compile-time parameters in scope of a body, as upstream nests a
//! generator in the declarations enclosing it, and the ones an application
//! of a nested body binds.

use std::collections::HashSet;

use pliron::context::Context;
use pliron::result::Result;
use pliron::r#type::TypeHandle;

use mojito_symbol::symbol::{is_closure_storage_name, owns_binder, split_method_symbol};

use crate::kgen::declared_params::{DeclaredParam, DeclaredParams};
use crate::kgen::module::KgenModule;
use crate::kgen::pog::{DeclExtra, PogList, PogMetadata};
use crate::kgen::types::{GeneratorType, NoneType};
use crate::types::dyn_cast;

/// The compile-time parameters in scope of the body `name`, as a generator of
/// nothing: its trait's ([`trait_params`]), those of each declaration
/// enclosing it, outermost first, then its own.
///
/// A nested body is a generator over its enclosing declarations' parameters
/// and over the binders of the regions it is declared in, which come
/// between them and its own. A closure's body is a method of its storage
/// struct, whose own parameters stand for the enclosing ones the closure
/// names: they lead the scope of the method and of the bodies nested in it,
/// which read them by name as a nested body reads its enclosing declarations'
/// (an ordinary method reads its struct's through its receiver alone).
///
/// # Errors
///
/// As [`KgenModule::callee`].
pub fn binder_scope(ctx: &Context, name: &str, module: &KgenModule) -> Result<GeneratorType> {
    let Enclosing {
        mut scopes,
        root,
        closure,
    } = enclosing(ctx, name, module, |_, param| param.is_argument())?;
    if closure
        && let Some((owner, _)) = split_method_symbol(root)
        && let Some(params) = module
            .lookup_struct(owner)
            .and_then(|storage| storage.generator(ctx))
    {
        scopes.push(declared_by(ctx, &params, DeclaredParam::is_argument));
    }
    let owner = trait_params(ctx, name, module)?;
    scopes.extend(owner.map(|params| declared_by(ctx, &params, |_| true)));
    Ok(generator_over(ctx, scopes.into_iter().rev().flatten()))
}

/// The compile-time parameters of the trait whose member `name` is, or is
/// nested in: upstream's `_Self`, which encloses the member as a struct's
/// parameters enclose its methods. `None` for any other body.
///
/// # Errors
///
/// As [`KgenModule::callee`] and [`KgenModule::lookup_trait`].
pub fn trait_params(
    ctx: &Context,
    name: &str,
    module: &KgenModule,
) -> Result<Option<GeneratorType>> {
    let Some((owner, _)) = split_method_symbol(module.outermost(ctx, name)?) else {
        return Ok(None);
    };
    if module.lookup_struct(owner).is_some() {
        return Ok(None);
    }
    Ok(module
        .lookup_trait(owner)?
        .and_then(|declaration| declaration.generator(ctx)))
}

/// The parameters a compile-time application of the nested body `name` binds
/// before its own, as a generator of nothing.
///
/// Upstream applies a nested generator to the parameters in scope where it is
/// declared: those of the struct or trait the outermost declaration is a
/// member of, then each enclosing declaration's, its regions' binders and its
/// own origin `mut=` parameters among them, origins erased, each once. A
/// restated struct's `mut=` parameter is its instance's, which the body reads
/// through `Self`. An inflated function type's nested callee leads its
/// arguments with these.
///
/// # Errors
///
/// As [`KgenModule::callee`].
pub fn nested_application_params(
    ctx: &Context,
    name: &str,
    module: &KgenModule,
) -> Result<GeneratorType> {
    let Enclosing {
        mut scopes, root, ..
    } = enclosing(ctx, name, module, |declaration, param| {
        !param.is_mutability || owns_binder(declaration, param.id().0)
    })?;
    if !scopes.is_empty() {
        scopes.remove(0);
    }
    if let Some((owner, _)) = split_method_symbol(root) {
        if let Some(structure) = module.lookup_struct(owner) {
            let generator = structure.generator(ctx);
            scopes.extend(
                generator
                    .map(|generator| declared_by(ctx, &generator, |param| !param.is_mutability)),
            );
        } else if let Some(declaration) = module.lookup_trait(owner)? {
            let generator = declaration.generator(ctx);
            scopes.extend(generator.map(|generator| declared_by(ctx, &generator, |_| true)));
        }
    }
    let mut params = scopes.into_iter().rev().flatten().collect::<Vec<_>>();
    let mut seen = HashSet::new();
    params.retain(|(_, _, decl)| {
        let (owner, slot) = decl.id();
        !matches!(decl, DeclExtra::Origin { .. }) && seen.insert((owner.to_string(), slot))
    });
    Ok(generator_over(ctx, params))
}

/// One declared parameter: its type, its pog, and what its declaration keeps
/// beside them.
type Declared = (TypeHandle, PogMetadata, DeclExtra);

/// The declarations a body is nested in ([`enclosing`]).
struct Enclosing<'n> {
    /// The body's own parameters, then the binders of the regions it is
    /// declared in, then each enclosing declaration's likewise, innermost
    /// first.
    scopes: Vec<Vec<Declared>>,
    /// The outermost declaration.
    root: &'n str,
    /// Whether `root` is a closure's body, a method of its storage struct.
    closure: bool,
}

/// The declarations the body `name` is nested in, itself first, each with
/// those of its parameters `keep` answers yes for.
fn enclosing<'n>(
    ctx: &Context,
    name: &'n str,
    module: &'n KgenModule,
    keep: impl Fn(&str, &DeclaredParam<'_>) -> bool,
) -> Result<Enclosing<'n>> {
    let mut walked = Enclosing {
        scopes: Vec::new(),
        root: name,
        closure: false,
    };
    while let Some(callee) = module.callee(ctx, walked.root)? {
        let declaration = walked.root;
        walked.scopes.push(declared(ctx, callee.signature, |param| {
            keep(declaration, param)
        }));
        walked
            .scopes
            .push(declared(ctx, callee.region_binders, |_| true));
        walked.closure = callee.operands.receiver.is_some()
            && split_method_symbol(declaration)
                .is_some_and(|(owner, _)| is_closure_storage_name(owner));
        let Some(enclosing) = callee.enclosing.as_deref() else {
            break;
        };
        walked.root = enclosing;
        walked.closure = false;
    }
    Ok(walked)
}

/// The generator of nothing over `params`.
fn generator_over(ctx: &Context, params: impl IntoIterator<Item = Declared>) -> GeneratorType {
    let mut scope = GeneratorType {
        inputs: Vec::new(),
        body: NoneType::get(ctx).into(),
        params: PogList {
            pogs: Vec::new(),
            body_constraints: Vec::new(),
        },
        decls: Vec::new(),
    };
    for (input, pog, decl) in params {
        scope.inputs.push(input);
        scope.params.pogs.push(pog);
        scope.decls.push(decl);
    }
    scope
}

/// The parameters of the `!kgen.generator` `generator` that `keep` answers
/// yes for.
fn declared(
    ctx: &Context,
    generator: TypeHandle,
    keep: impl Fn(&DeclaredParam<'_>) -> bool,
) -> Vec<Declared> {
    dyn_cast::<GeneratorType>(ctx, generator)
        .map_or_default(|generator| declared_by(ctx, &generator, keep))
}

/// The parameters `generator` declares that `keep` answers yes for.
fn declared_by<'g>(
    ctx: &Context,
    generator: &'g GeneratorType,
    keep: impl Fn(&DeclaredParam<'g>) -> bool,
) -> Vec<Declared> {
    DeclaredParams::new(ctx, generator)
        .params()
        .iter()
        .filter(|param| keep(param))
        .map(|param| (param.input, param.pog.clone(), param.decl.clone()))
        .collect()
}
