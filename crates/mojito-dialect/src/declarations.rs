//! A program's declarations, as every phase after the check reads them.
//!
//! [`Declarations`] holds the program's own struct, function, and trait
//! declarations beside the package it imports, which a lookup resolves on
//! first use ([`ImportedDeclarations`]). What the declarations decide of a
//! type (its fields, its register-passability, whether its copy or drop runs
//! code) is asked of their ops ([`crate::lit::type_decl_info::TypeDeclInfo`]),
//! as upstream's passes ask the `lit.struct` declarations of the module they
//! run on.
//!
//! An importer lowers only its own declarations; the declarations a package
//! compiled come from the package, so a call into it, a type it declares,
//! and a conformance it states read exactly what the package's own bodies
//! were lowered against. The importer copies none of them and adds nothing
//! to them: its program holds the package, and a lookup that misses the
//! program's own declarations resolves the name there, decoding the
//! declaration the first time, as upstream's importer resolves a
//! declaration from the package's bytecode on first lookup. A record a
//! lookup reaches that does not decode is a miss the view notes, and the
//! program verifier reports it against the program that reached it.

use crate::declaration::{
    DeclaredFunction, DeclaredStruct, DeclaredTrait, FunctionDeclaration, FunctionTypes,
    StructDeclaration, TraitDeclaration,
};
use crate::package_declarations::{PackageDeclarations, ReachedFailures};
use mojito_ast::lang_items::LangItem;
use mojito_types::types::{CollectorDecls, GenericConstraint, ParamDecl};
use pliron::context::Context;
use pliron::printable::Printable;
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::Arc;

/// A program's declarations: its own, and those of the package it imports, if
/// any, which a lookup resolves on first use.
///
/// Look a declaration up by name through [`Self::function`] and
/// [`Self::structure`]: `structs` and `functions` hold the program's own
/// declarations alone, and an own declaration hides a package one of the
/// same name.
#[derive(Debug, Clone, Default)]
pub struct Declarations {
    pub structs: Vec<DeclaredStruct>,
    pub functions: Vec<DeclaredFunction>,
    /// Every trait the program itself declares, sorted by name; an
    /// imported package's resolve through [`Self::trait_declaration`]. A
    /// compiler-known type conforms to a trait [`Self::declares_trait`]
    /// names to none, and to any other by its shape
    /// ([`crate::conformance::leaf_conforms`]).
    pub traits: Vec<DeclaredTrait>,
    /// The imported package's declarations, attached by
    /// [`link_declarations`].
    pub imported: Option<ImportedDeclarations>,
    /// The declared lists of the collectors a body binds, which lowering
    /// spells a `*xs` parameter's body type over before the package links;
    /// a phase after the link reads them through
    /// [`Self::collector_decls`].
    pub collectors: CollectorParams,
}

impl Declarations {
    /// A package's own declarations, which its bodies were lowered against.
    pub fn of_package(package: Arc<PackageDeclarations>) -> Self {
        Self::of_package_noting(package, ReachedFailures::default())
    }

    /// A package's own declarations, each record a lookup reaches that does
    /// not decode noted in `reached`.
    pub fn of_package_noting(package: Arc<PackageDeclarations>, reached: ReachedFailures) -> Self {
        Self {
            imported: Some(ImportedDeclarations { package, reached }),
            ..Self::default()
        }
    }

    /// The function declaration lowered as `name`.
    pub fn function(&self, name: &str) -> Option<&FunctionDeclaration> {
        self.own_function(name)
            .map(|declared| &declared.declaration)
            .or_else(|| self.imported.as_ref()?.function(name))
    }

    /// The types of the function declaration lowered as `name`, as nodes of
    /// `ctx`, the context of the program's own, which has loaded the package
    /// ([`crate::kgen::module::load_package`]).
    ///
    /// # Errors
    ///
    /// As [`PackageDeclarations::function_types`].
    pub fn function_types(
        &self,
        ctx: &Context,
        name: &str,
    ) -> Result<Option<FunctionTypes>, String> {
        match (self.own_function(name), &self.imported) {
            (Some(own), _) => Ok(Some(own.types.clone())),
            (None, Some(imported)) => imported.package.function_types(ctx, name),
            (None, None) => Ok(None),
        }
    }

    /// The struct declaration `name`.
    pub fn structure(&self, name: &str) -> Option<&StructDeclaration> {
        self.structs
            .iter()
            .map(|declared| &declared.declaration)
            .find(|declaration| declaration.name == name)
            .or_else(|| self.imported.as_ref()?.structure(name))
    }

    /// The declared lists of `VariadicList` and `VariadicPack`, which a
    /// collector's type is spelled over.
    pub fn collector_decls(&self) -> mojito_types::types::CollectorDecls<'_> {
        mojito_types::types::CollectorDecls {
            list: self.struct_params(LangItem::VariadicList.linked()),
            pack: self.struct_params(LangItem::VariadicPack.linked()),
        }
    }

    /// The declared lists a `VariadicList`'s construction is spelled over:
    /// the struct's and its `@implicit` constructor's.
    pub fn list_decls(&self) -> ListDecls<'_> {
        ListDecls {
            list: self.struct_params(LangItem::VariadicList.linked()),
            constructor: self
                .function(mojito_ast::lang_items::LangMethod::VariadicListInit.symbol())
                .map_or(&[][..], |declaration| declaration.param_decls.as_slice()),
        }
    }

    /// The compile-time parameters the struct `name` declares, none for an
    /// undeclared one.
    pub fn struct_params(&self, name: &str) -> &[ParamDecl] {
        self.structure(name)
            .map_or(&[][..], |declaration| declaration.param_decls.as_slice())
    }

    /// The symbol of the lifecycle member `member` (`__deinit__`,
    /// `__copyinit__`, `__moveinit__`) the struct `name` owns, from its
    /// declaration's member table.
    pub fn lifecycle_member(&self, name: &str, member: &str) -> Option<&str> {
        self.structure(name)?.member(member)
    }

    /// Whether the program or its package declares the trait `name`,
    /// decoding nothing.
    pub fn declares_trait(&self, name: &str) -> bool {
        self.own_trait(name).is_some()
            || self
                .imported
                .as_ref()
                .is_some_and(|imported| imported.package().declares_trait(name))
    }

    /// The trait declaration `name`: the program's own, else its package's,
    /// decoded on first use.
    pub fn trait_declaration(&self, name: &str) -> Option<&TraitDeclaration> {
        self.own_trait(name)
            .or_else(|| self.imported.as_ref()?.trait_declaration(name))
    }

    /// Every trait declaration: the program's own, then each of its
    /// package's the program does not declare, decoded on first use.
    pub fn trait_declarations(&self) -> impl Iterator<Item = &TraitDeclaration> {
        let imported = self.imported.iter().flat_map(move |imported| {
            imported
                .package()
                .traits()
                .filter(|name| self.own_trait(name).is_none())
                .filter_map(|name| imported.trait_declaration(name))
        });
        let own = self.traits.iter().map(|declared| &declared.declaration);
        own.chain(imported)
    }

    /// Whether the declared trait `candidate` refines `required`, directly
    /// or through its parents (`Comparable` refines `Equatable`).
    pub fn trait_refines(&self, candidate: &str, required: &str) -> bool {
        mojito_types::conformance::refines(
            &|name| {
                self.trait_declaration(name)
                    .map(|declaration| Cow::Borrowed(declaration.refines.as_slice()))
            },
            candidate,
            required,
        )
    }

    /// Whether the declared trait `candidate` is the lang trait `item` or
    /// refines it.
    pub fn is_or_refines(&self, candidate: &str, item: LangItem) -> bool {
        candidate == item.linked() || self.trait_refines(candidate, item.linked())
    }

    /// Whether the struct `name` declares itself register-passable for
    /// every instance: a `RegisterPassable` or `TrivialRegisterPassable`
    /// conformance, direct or through a refining trait, under no
    /// condition, as its declaration records
    /// ([`StructDeclaration::register_passable`]). It is upstream's
    /// `getRegisterPassability` of the struct's own `Self`, which judges a
    /// conditional conformance by its generic default, `MemoryOnly`.
    pub fn declares_register_passable(&self, name: &str) -> bool {
        self.structure(name)
            .is_some_and(|declaration| declaration.register_passable)
    }

    /// Whether an initializer of the struct `owner`, raising or not,
    /// passes its `out self` result in memory, as upstream's signature
    /// makes an `out` result a `byref_result` input
    /// ([`crate::declaration::FunctionDeclaration::byref_result`]): when
    /// the struct does not declare itself register-passable for every
    /// instance ([`Self::declares_register_passable`]), or when it raises.
    pub fn initializer_byref_result(&self, owner: &str, raises: bool) -> bool {
        raises || !self.declares_register_passable(owner)
    }

    /// Record each struct's declaration-level register-passability
    /// ([`StructDeclaration::register_passable`]) from its declared rows,
    /// before the elaborator decides any condition.
    pub fn decide_register_passability(&mut self) {
        let decided: Vec<bool> = self
            .structs
            .iter()
            .map(|declared| {
                declared.declaration.declared.iter().any(|row| {
                    self.refines_register_passable(&row.trait_name)
                        && matches!(row.conditions.as_slice(), [GenericConstraint::Bool(true)])
                })
            })
            .collect();
        for (declared, register_passable) in self.structs.iter_mut().zip(decided) {
            declared.declaration.register_passable = register_passable;
        }
    }

    /// Whether `trait_name` is or refines `RegisterPassable` or
    /// `TrivialRegisterPassable`.
    fn refines_register_passable(&self, trait_name: &str) -> bool {
        [
            LangItem::RegisterPassable,
            LangItem::TrivialRegisterPassable,
        ]
        .into_iter()
        .any(|item| self.is_or_refines(trait_name, item))
    }

    /// Every declaration, the imported package's decoded and joined to the
    /// program's own: own structs, then the package's in package order;
    /// own functions, then the package's the program does not lower. For a
    /// consumer of the whole program, such as its disassembly.
    ///
    /// The types are nodes of `ctx`, the context of the program's own.
    ///
    /// # Errors
    ///
    /// As [`PackageDeclarations::forms`].
    pub fn materialized(&self, ctx: &mut Context) -> Result<Self, String> {
        let mut declarations = Self {
            structs: self.structs.clone(),
            functions: self.functions.clone(),
            traits: self.traits.clone(),
            imported: None,
            collectors: self.collectors.clone(),
        };
        if let Some(imported) = &self.imported {
            imported.materialize_into(ctx, &mut declarations)?;
        }
        Ok(declarations)
    }

    fn own_function(&self, name: &str) -> Option<&DeclaredFunction> {
        self.functions
            .iter()
            .find(|declared| declared.declaration.lowered_name == name)
    }

    fn own_trait(&self, name: &str) -> Option<&TraitDeclaration> {
        self.traits
            .binary_search_by(|declared| declared.declaration.name.as_str().cmp(name))
            .ok()
            .map(|position| &self.traits[position].declaration)
    }
}

/// A package's declarations as one importer sees them: the package's own,
/// shared by every importer in the process, and the records this importer's
/// lookups reached that do not decode, its own.
#[derive(Debug, Clone)]
pub struct ImportedDeclarations {
    package: Arc<PackageDeclarations>,
    reached: ReachedFailures,
}

impl ImportedDeclarations {
    /// The function declaration `name`, decoded on first use.
    pub fn function(&self, name: &str) -> Option<&FunctionDeclaration> {
        let declaration = self.package.function(name);
        if declaration.is_none() {
            self.reached
                .note(&self.package, self.package.function_entry(name));
        }
        declaration
    }

    /// The struct declaration `name`, decoded on first use.
    pub fn structure(&self, name: &str) -> Option<&StructDeclaration> {
        let declaration = self.package.structure(name);
        if declaration.is_none() {
            self.reached
                .note(&self.package, self.package.struct_entry(name));
        }
        declaration
    }

    /// The trait declaration `name`, decoded on first use.
    pub fn trait_declaration(&self, name: &str) -> Option<&TraitDeclaration> {
        let declaration = self.package.trait_declaration(name);
        if declaration.is_none() {
            self.reached
                .note(&self.package, self.package.trait_entry(name));
        }
        declaration
    }

    /// The package's declarations.
    pub const fn package(&self) -> &Arc<PackageDeclarations> {
        &self.package
    }

    /// Why each record this view's lookups reached does not decode, in
    /// package order.
    pub fn failures(&self) -> Vec<String> {
        self.reached.messages(&self.package)
    }

    /// Why the first record of the package that does not decode does not,
    /// decoding each.
    pub fn first_undecodable(&self) -> Option<&str> {
        let package = &self.package;
        (0..package.directory().declaration_count()).find_map(|entry| package.decode(entry)?.err())
    }

    /// Append every package declaration `declarations` does not declare
    /// itself, in package order, its traits sorted by name. One that does not
    /// decode is left out and noted.
    fn materialize_into(
        &self,
        ctx: &mut Context,
        declarations: &mut Declarations,
    ) -> Result<(), String> {
        for name in self.package.struct_names() {
            self.structure(name);
        }
        for name in self.package.function_names() {
            self.function(name);
        }
        if let Some(section) = self.package.dialect_types() {
            section.attach(ctx);
        }
        let ctx: &Context = ctx;
        let refused = |error: pliron::result::Error| error.disp(ctx).to_string();
        let forms = self.package.forms(ctx)?;
        let own: BTreeSet<String> = (declarations.structs.iter())
            .map(|declared| declared.declaration.name.clone())
            .collect();
        for form in forms.structs {
            if !own.contains(&form.name)
                && let Some(declaration) = self.structure(&form.name)
            {
                declarations.structs.push(DeclaredStruct {
                    declaration: declaration.clone(),
                    types: form.types(),
                });
            }
        }
        let lowered: BTreeSet<String> = (declarations.functions.iter())
            .map(|declared| declared.declaration.lowered_name.clone())
            .collect();
        for form in forms.functions {
            let name = &form.signature.symbol;
            if !lowered.contains(name)
                && let Some(declaration) = self.function(name)
            {
                declarations.functions.push(DeclaredFunction {
                    declaration: declaration.clone(),
                    types: form.types(ctx, declaration).map_err(refused)?,
                });
            }
        }
        for form in forms.traits {
            if let Err(position) = declarations
                .traits
                .binary_search_by(|declared| declared.declaration.name.cmp(&form.name))
                && let Some(declaration) = self.trait_declaration(&form.name)
            {
                let declared = DeclaredTrait {
                    declaration: declaration.clone(),
                    requirements: form.types(ctx, declaration).map_err(refused)?,
                };
                declarations.traits.insert(position, declared);
            }
        }
        Ok(())
    }
}

/// The declared lists a list's construction is spelled over:
/// `VariadicList`'s, its instance's, and its `@implicit` constructor's
/// whole list, the constructor's application's.
#[derive(Debug, Clone, Copy, Default)]
pub struct ListDecls<'a> {
    pub list: &'a [ParamDecl],
    pub constructor: &'a [ParamDecl],
}

/// The declared lists of the collectors a body binds, `VariadicList`'s and
/// `VariadicPack`'s, which a body's lowering holds while the package
/// declaring them is not yet linked.
#[derive(Debug, Clone, Default)]
pub struct CollectorParams {
    list: Vec<ParamDecl>,
    pack: Vec<ParamDecl>,
}

impl CollectorParams {
    /// The lists `structure` gives the two structs, none for one it does
    /// not declare.
    pub fn of<'a>(structure: impl Fn(&str) -> Option<&'a [ParamDecl]>) -> Self {
        let params = |item: mojito_ast::lang_items::LangItem| {
            structure(item.linked()).map_or_default(<[ParamDecl]>::to_vec)
        };
        Self {
            list: params(mojito_ast::lang_items::LangItem::VariadicList),
            pack: params(mojito_ast::lang_items::LangItem::VariadicPack),
        }
    }

    /// The lists, borrowed.
    pub fn decls(&self) -> CollectorDecls<'_> {
        CollectorDecls {
            list: &self.list,
            pack: &self.pack,
        }
    }
}

/// Attach `package`'s declarations to `declarations`, an importer's own.
pub fn link_declarations(declarations: &mut Declarations, package: &Arc<PackageDeclarations>) {
    declarations.imported = Some(ImportedDeclarations {
        package: Arc::clone(package),
        reached: ReachedFailures::default(),
    });
}
