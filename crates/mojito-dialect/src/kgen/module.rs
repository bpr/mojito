//! A program's module: the `builtin.module` its generators live in, and
//! upstream's `#kgen<link.dependencies[...]>`, which names the packages
//! whose declarations the program imports by reference.
//!
//! A linked name resolves through the packages a context has loaded, and a
//! symbol of the module or of its package through [`KgenModule`].

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use elsa::sync::{FrozenMap, FrozenVec};
use pliron::builtin::op_interfaces::SingleBlockRegionInterface;
use pliron::builtin::ops::ModuleOp;
use pliron::context::{Context, Ptr};
use pliron::derive::{CloneAttributeIntoContext, CloneIntoContext, StableHash, pliron_attr};
use pliron::identifier::{Identifier, Legaliser};
use pliron::linked_list::ContainsLinkedList;
use pliron::op::Op;
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::TypeHandle;
use pliron::{input_err, input_err_noloc};

use crate::conformance::LIFECYCLE_TRAITS;
use crate::declaration::{self, InlineLevel, TraitDeclaration};
use crate::declarations::ImportedDeclarations;
use crate::op_attributes::set_op_attr;
use crate::package_declarations::PackageDeclarations;
use mojito_ast::ast::ArgConvention;
use mojito_ast::lang_items::LangItem;
use mojito_symbol::symbol::{
    MODULE_INITIALIZER, is_closure_storage_name, is_trait_dispatch_symbol, split_method_symbol,
    struct_template,
};

use super::decl::import_declaration;
use super::ops::{ExternGeneratorOp, FuncOp, GeneratorOp, Signature};
use super::param::domain::declared_struct;
use super::pog::{PassingKind, PogMetadata, VariadicKind};
use super::types::GeneratorType;
use super::utils::function;
use crate::call_bindings::signature_passes_receiver;
use crate::call_contract::{CalleeResults, CalleeSignature};
use crate::lit::structs::StructDeclOp;
use crate::lit::traits::{TraitDeclOp, requirement_declaration};
use crate::lit::type_decl_info::parameter_bounds;
use crate::lit::types::StructType;
use crate::mojito::call::name_of;
use crate::mojito::slot::{peeled, referent};
use crate::mojito::{ATTR_KEY_MOJITO_FN_DECL, FnDeclAttr};
use crate::slots::signature_returns_out_self;
use crate::transforms::lower_lit_types::module_functions;
use crate::types::dyn_cast;

pliron::dict_key!(
    /// The key of a module's [`LinkDependenciesAttr`]. Upstream hangs it on
    /// `lit.package` as `dependencies`.
    ATTR_KEY_DEPENDENCIES,
    "dependencies"
);

/// `kgen.link_dependencies<[...]>`: the packages a program imports.
///
/// It is upstream's `KGEN_LinkDependencyArrayAttr`
/// (`#kgen<link.dependencies[@std]>`). An imported package's declarations
/// stay in its own module; the program's names it.
#[pliron_attr(
    name = "kgen.link_dependencies",
    format = "`<[` vec($0, CharSpace(`,`)) `]>`",
    verifier = "succ"
)]
#[derive(
    Hash, PartialEq, Eq, Debug, Clone, CloneIntoContext, CloneAttributeIntoContext, StableHash,
)]
pub struct LinkDependenciesAttr(pub Vec<String>);

pliron::dict_key!(
    /// The key of the context's [`LoadedPackages`] in `aux_data_map`.
    AUX_KEY_LOADED_PACKAGES,
    "mojito_loaded_packages"
);

/// Record `declarations` as the package `name` the context has loaded, as
/// upstream's context holds each package a module links once it is loaded.
///
/// Each struct, trait, and function the package declares becomes an op in a
/// module of the package's own, once: loading the same package again keeps
/// those ops and answers through the new view. A function is a
/// `kgen.extern_generator`, as upstream's loader makes a function's op with
/// its attributes and leaves its body unread. The ops' types and attributes
/// are read from the package's section into the context, which holds a table
/// of its own of it ([`crate::bytecode::Section::attach`]). A record that does
/// not decode is left out, for the lookup that reaches it to note
/// ([`KgenModule::lookup_struct`]). A `_REMOVED_ARG` clone the package gains
/// after joins them through [`declare_package_function`].
///
/// A module linking `name` resolves through it ([`KgenModule::of`]), so a
/// pass reads an imported declaration as it reads the module's own.
///
/// # Errors
///
/// A record whose ops do not read, though its declaration decodes.
pub fn load_package(
    ctx: &mut Context,
    name: &str,
    declarations: ImportedDeclarations,
) -> Result<()> {
    if let Some(section) = declarations.package().section() {
        section.attach(ctx);
    }
    let held = packages(ctx)
        .and_then(|loaded| loaded.get(name))
        .filter(|held| Arc::ptr_eq(held.view.package(), declarations.package()))
        .map(|held| Arc::clone(&held.ops));
    let ops = match held {
        Some(ops) => ops,
        None => Arc::new(import_package(ctx, name, declarations.package())?),
    };
    let index = if let Some(&index) = ctx.aux_data_map.get(&AUX_KEY_LOADED_PACKAGES) {
        index
    } else {
        let index = ctx.aux_data.insert(Box::new(LoadedPackages::default()));
        ctx.aux_data_map
            .insert(AUX_KEY_LOADED_PACKAGES.clone(), index);
        index
    };
    if let Some(LoadedPackages(loaded)) = ctx.aux_data[index].downcast_mut() {
        loaded.insert(
            name.to_string(),
            LoadedPackage {
                view: declarations,
                ops,
            },
        );
    }
    Ok(())
}

/// Declare the function of `signature` and `extra` in the package `name` the
/// context has loaded, once.
///
/// It is a `_REMOVED_ARG` clone a body's finish made, which the package's
/// records hold none of. A context that has not loaded the package is left
/// as it is.
///
/// Every [`KgenModule`] of the context linking the package finds it, those
/// built before among them.
///
/// # Errors
///
/// A signature that is no function's.
pub fn declare_package_function(
    ctx: &mut Context,
    name: &str,
    signature: &Signature,
    extra: FnDeclAttr,
) -> Result<()> {
    let ops = packages(ctx)
        .and_then(|loaded| loaded.get(name))
        .map(|held| Arc::clone(&held.ops));
    ops.map_or(Ok(()), |ops| ops.declare(ctx, signature, extra))
}

/// The op that declares the function `symbol` in the package `name` the
/// context has loaded.
pub(crate) fn package_function(ctx: &Context, name: &str, symbol: &str) -> Option<Ptr<Operation>> {
    packages(ctx)?.get(name)?.ops.functions.op(symbol)
}

/// Answer for the package `name`, which the context has loaded
/// ([`load_package`]), through `view`, another view of the same package.
///
/// Returns the view it replaces; `None`, changing nothing, when the context
/// has not loaded the package.
pub fn view_package(
    ctx: &mut Context,
    name: &str,
    view: ImportedDeclarations,
) -> Option<ImportedDeclarations> {
    let index = *ctx.aux_data_map.get(&AUX_KEY_LOADED_PACKAGES)?;
    let LoadedPackages(loaded) = ctx.aux_data[index].downcast_mut()?;
    Some(std::mem::replace(&mut loaded.get_mut(name)?.view, view))
}

/// The declarations of the package `name` the context has loaded
/// ([`load_package`]).
pub fn loaded_package(ctx: &Context, name: &str) -> Option<ImportedDeclarations> {
    Some(packages(ctx)?.get(name)?.view.clone())
}

/// A function a call may name, as its op declares it.
pub struct Callee {
    pub symbol: String,
    /// The `!kgen.generator` a call of it types its callee by.
    pub signature: TypeHandle,
    /// How its operands bind.
    pub operands: CalleeSignature,
    /// What a call of it gives back.
    pub results: CalleeResults,
    /// The `!kgen.generator` whose input list is the indices of the
    /// `comptime for` regions it is declared in (`FnDeclAttr`).
    pub region_binders: TypeHandle,
    /// The declaration it is nested in.
    pub enclosing: Option<String>,
    /// Whether the compiler synthesized it for a struct that declares none.
    pub synthesized: bool,
    pub inline: InlineLevel,
}

impl Callee {
    /// What a function so declared is; `None` for a signature that is no
    /// function's.
    pub fn declared(ctx: &Context, signature: Signature, extra: &FnDeclAttr) -> Option<Self> {
        let generator = signature.func_type_generator;
        Some(Self {
            symbol: signature.symbol,
            signature: generator,
            operands: CalleeSignature::of_declaration(ctx, generator, extra.method)?,
            results: CalleeResults::of(ctx, generator)?,
            region_binders: extra.region_binders,
            enclosing: name_of(&extra.enclosing),
            synthesized: extra.synthesized,
            inline: signature.inline,
        })
    }

    /// What the function op `op` declares, a `kgen.func` by its source
    /// declaration; `None` for one that carries none, such as the module
    /// initializer.
    ///
    /// # Errors
    ///
    /// An op whose signature does not read.
    pub fn of(ctx: &Context, op: Ptr<Operation>) -> Result<Option<Self>> {
        let mut signature = Signature::of(ctx, op)?;
        if let Some(func) = Operation::get_op::<FuncOp>(op, ctx) {
            let Some(declared) = func.declared(ctx) else {
                return Ok(None);
            };
            signature.func_type_generator = declared;
        }
        Ok(FnDeclAttr::of(ctx, op).and_then(|extra| Self::declared(ctx, signature, &extra)))
    }

    /// Whether a `kgen.call` of it passes its receiver as operand 0
    /// ([`signature_passes_receiver`]).
    pub fn passes_receiver(&self) -> bool {
        signature_passes_receiver(&self.symbol, &self.operands)
    }

    /// Whether it is an initializer's, whose `out self` is its result
    /// ([`signature_returns_out_self`]).
    pub fn returns_out_self(&self) -> bool {
        signature_returns_out_self(&self.symbol, &self.operands)
    }

    /// The convention it takes its receiver by.
    pub fn receiver_convention(&self) -> Option<ArgConvention> {
        self.operands.receiver.and_then(|input| input.convention)
    }

    /// Whether it is a closure's body, the method of its storage struct
    /// ([`mojito_symbol::symbol::closure_method_name`]).
    pub fn is_closure_method(&self) -> bool {
        self.operands.receiver.is_some()
            && split_method_symbol(&self.symbol)
                .is_some_and(|(owner, _)| is_closure_storage_name(owner))
    }

    /// Whether it declares compile-time parameters, the binders its origins
    /// are spelled over among them.
    pub fn declares_parameters(&self, ctx: &Context) -> bool {
        dyn_cast::<GeneratorType>(ctx, self.signature)
            .is_some_and(|generator| !generator.decls.is_empty())
    }

    /// The names of its arguments, a collector's and an implicit one's left
    /// out.
    pub fn argument_names(&self, ctx: &Context) -> Vec<String> {
        let named = |pog: &PogMetadata| {
            pog.variadic == VariadicKind::NotVararg && pog.passing != PassingKind::Implicit
        };
        let func = function(ctx, self.signature);
        func.map_or_else(Vec::new, |func| {
            let pogs = func.args.pogs.into_iter().filter(named);
            pogs.map(|pog| pog.name).collect()
        })
    }
}

/// The function ops of one module, by the symbol each carries.
///
/// A function's declaration is read from its op when something first asks
/// for it, and kept: no pass rewrites the signature or the `mojito.fn_decl`
/// of an op it leaves in place. The emitter does, of what a closure declares
/// ([`Self::redeclared`]).
#[derive(Default)]
pub struct FunctionTable(FrozenMap<String, Box<DeclaredFunction>>);

impl FunctionTable {
    /// The op of the function `symbol`.
    pub fn op(&self, symbol: &str) -> Option<Ptr<Operation>> {
        self.0.get(symbol).map(DeclaredFunction::op)
    }

    /// The function `symbol` names; `None` for one that carries no
    /// declaration, such as the module initializer.
    ///
    /// # Errors
    ///
    /// An op whose signature does not read.
    pub fn callee(&self, ctx: &Context, symbol: &str) -> Result<Option<&Callee>> {
        self.0
            .get(symbol)
            .map_or(Ok(None), |function| function.callee(ctx))
    }

    /// Answer the function op `op` too, by the symbol it carries, unless a
    /// function op already answers it.
    ///
    /// # Errors
    ///
    /// An op whose symbol does not read.
    pub fn insert(&self, ctx: &Context, op: Ptr<Operation>) -> Result<()> {
        let symbol = Signature::of(ctx, op)?.symbol;
        self.0.insert(symbol, Box::new(DeclaredFunction::new(op)));
        Ok(())
    }

    /// Answer the function op `op` by the symbol it carries, in place of the
    /// op that declares the same function, of the same signature.
    ///
    /// # Errors
    ///
    /// An op whose symbol does not read.
    pub fn define(&self, ctx: &Context, op: Ptr<Operation>) -> Result<()> {
        let symbol = Signature::of(ctx, op)?.symbol;
        self.0
            .insert(symbol, Box::new(DeclaredFunction::new(op)))
            .replace(op);
        Ok(())
    }

    /// The op of the function `symbol` has another declaration, which is read
    /// when something next asks for it.
    pub fn redeclared(&self, symbol: &str) {
        if let Some(function) = self.0.get(symbol) {
            function.unread.store(true, Ordering::Relaxed);
        }
    }

    /// Each function's symbol, in no order.
    pub fn symbols(&self) -> Vec<String> {
        self.0.keys_cloned()
    }
}

/// A program's module and the declarations its symbols name: upstream's
/// `KGENModule`, whose lookups go through a `SymbolTableCollection`.
///
/// A struct, a trait, or a function the module does not declare is one of
/// the package it links, as the context has loaded it ([`load_package`]).
/// The default declares nothing.
#[derive(Default)]
pub struct KgenModule {
    structs: FrozenMap<String, StructDeclOp>,
    traits: HashMap<String, TraitDeclOp>,
    functions: Arc<FunctionTable>,
    package: Option<LoadedPackage>,
}

impl KgenModule {
    /// What `module` declares, with what the package it links does.
    ///
    /// # Errors
    ///
    /// A declaration without its symbol, more than one linked package, or a
    /// linked package the context has not loaded.
    pub fn of(ctx: &Context, module: ModuleOp) -> Result<Self> {
        let structs = FrozenMap::new();
        for (name, structure) in struct_decls(ctx, module)? {
            structs.get_copy_or_insert(name, structure);
        }
        let traits = trait_decls(ctx, module)?.into_iter().collect();
        let functions = FunctionTable::default();
        for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
            if Operation::is_op::<FuncOp>(op, ctx)
                || Operation::is_op::<GeneratorOp>(op, ctx)
                || Operation::is_op::<ExternGeneratorOp>(op, ctx)
            {
                functions.insert(ctx, op)?;
            }
        }
        let package = match link_dependencies(ctx, module).as_slice() {
            [] => None,
            [name] => Some(resolved(ctx, name)?),
            _ => return input_err_noloc!("a program imports one package"),
        };
        Ok(Self {
            structs,
            traits,
            functions: Arc::new(functions),
            package,
        })
    }

    /// The package the module links: the view it is read through, and the
    /// module holding its declarations as ops.
    pub fn package(&self) -> Option<(&ImportedDeclarations, ModuleOp)> {
        let package = self.package.as_ref()?;
        Some((&package.view, package.ops.module))
    }

    /// What the package `name` the context has loaded declares, for a reader
    /// with no module of its own.
    ///
    /// # Errors
    ///
    /// A package the context has not loaded.
    pub fn of_package(ctx: &Context, name: &str) -> Result<Self> {
        Ok(Self {
            package: Some(resolved(ctx, name)?),
            ..Self::default()
        })
    }

    /// The module's own functions, which hold each one [`Self::insert`]
    /// adds later.
    pub const fn functions(&self) -> &Arc<FunctionTable> {
        &self.functions
    }

    /// Answer the function op `op` too, by the symbol it carries, unless a
    /// function op of the module already answers it: one a pass added to the
    /// module.
    ///
    /// # Errors
    ///
    /// An op whose symbol does not read.
    pub fn insert(&self, ctx: &Context, op: Ptr<Operation>) -> Result<()> {
        self.functions.insert(ctx, op)
    }

    /// Answer the struct `structure` too, by the symbol it carries, unless a
    /// struct of the module already answers it: one a body declares, as the
    /// module takes it.
    ///
    /// # Errors
    ///
    /// A `lit.struct_decl` without its symbol.
    pub fn insert_struct(&self, ctx: &Context, structure: StructDeclOp) -> Result<()> {
        let name = struct_symbol(ctx, structure)?;
        self.structs.get_copy_or_insert(name, structure);
        Ok(())
    }

    /// The declaration of the struct `name`: the module's own, else its
    /// package's.
    ///
    /// A package struct whose record does not decode is a miss, noted in the
    /// view the package was read through.
    pub fn lookup_struct(&self, name: &str) -> Option<StructDeclOp> {
        if let Some(own) = self.structs.get_copy(name) {
            return Some(own);
        }
        let package = self.package.as_ref()?;
        let found = package.ops.structs.get(name).copied();
        if found.is_none() {
            package.view.structure(name);
        }
        found
    }

    /// The declaration of the trait `name`, found as
    /// [`Self::lookup_function`] finds a function.
    ///
    /// # Errors
    ///
    /// As [`Self::lookup_function`].
    pub fn lookup_trait(&self, name: &str) -> Result<Option<TraitDeclOp>> {
        if let Some(own) = self.traits.get(name) {
            return Ok(Some(*own));
        }
        let Some(package) = &self.package else {
            return Ok(None);
        };
        match package.ops.traits.get(name) {
            None if package.view.trait_declaration(name).is_some() => {
                input_err_noloc!("the linked package's trait `{name}` has no op")
            }
            found => Ok(found.copied()),
        }
    }

    /// Whether the declared trait `candidate` is the lang trait `item` or
    /// refines it, directly or through its parents.
    ///
    /// # Errors
    ///
    /// As [`Self::lookup_trait`].
    pub fn is_or_refines(&self, ctx: &Context, candidate: &str, item: LangItem) -> Result<bool> {
        self.is_or_refines_trait(ctx, candidate, item.linked())
    }

    /// Whether the trait `candidate` is the trait `name` or refines it,
    /// directly or through its parents.
    ///
    /// # Errors
    ///
    /// As [`Self::lookup_trait`].
    pub fn is_or_refines_trait(&self, ctx: &Context, candidate: &str, name: &str) -> Result<bool> {
        let unread = Cell::new(None);
        let parents = |name: &str| match self.lookup_trait(name) {
            Ok(found) => found?.parents(ctx).map(Cow::Owned),
            Err(error) => {
                unread.set(Some(error));
                None
            }
        };
        let refines = candidate == name || crate::conformance::refines(&parents, candidate, name);
        unread.into_inner().map_or(Ok(refines), Err)
    }

    /// The op of the function `name`: the module's own, else its package's.
    ///
    /// A package function whose record does not decode is a miss, noted in
    /// the view the package was read through.
    ///
    /// # Errors
    ///
    /// A function the package's view declares and no op stands for: a clone
    /// the context was not told of ([`declare_package_function`]). A miss
    /// would read as a function that takes nothing by address and consumes
    /// nothing.
    pub fn lookup_function(&self, name: &str) -> Result<Option<Ptr<Operation>>> {
        Ok(self
            .table_of(name)?
            .and_then(|functions| functions.op(name)))
    }

    /// The function `name`, found as [`Self::lookup_function`] finds its op;
    /// `None` too for one that carries no declaration.
    ///
    /// # Errors
    ///
    /// As [`Self::lookup_function`], or an op whose signature does not
    /// read.
    pub fn callee(&self, ctx: &Context, name: &str) -> Result<Option<&Callee>> {
        self.table_of(name)?
            .map_or(Ok(None), |functions| functions.callee(ctx, name))
    }

    /// The `!kgen.generator` a call of `name` types its callee by
    /// ([`Self::callee`]).
    ///
    /// # Errors
    ///
    /// As [`Self::callee`].
    pub fn function_type(&self, ctx: &Context, name: &str) -> Result<Option<TypeHandle>> {
        Ok(self.callee(ctx, name)?.map(|callee| callee.signature))
    }

    /// The declaration the function `name` is nested in.
    ///
    /// # Errors
    ///
    /// As [`Self::callee`].
    pub fn enclosing(&self, ctx: &Context, name: &str) -> Result<Option<&str>> {
        Ok(self
            .callee(ctx, name)?
            .and_then(|callee| callee.enclosing.as_deref()))
    }

    /// The outermost declaration the function `name` is nested in, or `name`
    /// itself.
    ///
    /// # Errors
    ///
    /// As [`Self::callee`].
    pub fn outermost<'n>(&'n self, ctx: &Context, name: &'n str) -> Result<&'n str> {
        let mut root = name;
        while let Some(enclosing) = self.enclosing(ctx, root)? {
            root = enclosing;
        }
        Ok(root)
    }

    /// Whether the struct `owner`'s method `method` (its symbol's part after
    /// the receiver separator) is reached from `owner`'s type, so its member
    /// table names its instances.
    ///
    /// It is a special method (lifecycle, operator, or protocol), or a
    /// requirement of a trait `owner` declares, directly or through a parent,
    /// as upstream nests these members under the struct's symbol and its
    /// conformances' witness tables. A conformance to a trait no declaration
    /// answers for reaches every method. A method of no struct is reached from
    /// no type.
    ///
    /// # Errors
    ///
    /// As [`Self::lookup_trait`].
    pub fn reached_from_type(&self, ctx: &Context, owner: &str, method: &str) -> Result<bool> {
        let Some(declaration) = self.lookup_struct(owner) else {
            return Ok(false);
        };
        let source = method.split('$').next().unwrap_or(method);
        if source.len() > 4 && source.starts_with("__") && source.ends_with("__") {
            return Ok(true);
        }
        let mut visited = HashSet::new();
        let mut pending: VecDeque<String> = declaration
            .declared_conformances(ctx)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        while let Some(name) = pending.pop_front() {
            if visited.contains(&name) {
                continue;
            }
            match self.lookup_trait(&name)? {
                None if LIFECYCLE_TRAITS.contains(&name.as_str()) => {}
                None => return Ok(true),
                Some(declaration) => {
                    if declaration
                        .requirements(ctx)
                        .iter()
                        .any(|requirement| requirement.source_name(ctx).as_deref() == Some(source))
                    {
                        return Ok(true);
                    }
                    pending.extend(declaration.parents(ctx).unwrap_or_default());
                }
            }
            visited.insert(name);
        }
        Ok(false)
    }

    /// How the slots of the body `name` bind its arguments: the default
    /// signature's, which takes none, for a body nothing declares.
    ///
    /// # Errors
    ///
    /// As [`Self::callee`].
    pub fn signature(&self, ctx: &Context, name: &str) -> Result<Cow<'_, CalleeSignature>> {
        Ok(self
            .callee(ctx, name)?
            .map_or_else(Cow::default, |callee| Cow::Borrowed(&callee.operands)))
    }

    /// The member a call through a bound runs on a `receiver`.
    ///
    /// It is the one the receiver's struct (a reference's referent's, an
    /// instance's template's, a `SIMD` application's among them) records in
    /// its conformances for the requirement whose dispatch symbol is
    /// `requirement`; `None` for any other type, or a struct that records
    /// none.
    pub fn witness(
        &self,
        ctx: &Context,
        receiver: TypeHandle,
        requirement: &str,
    ) -> Option<String> {
        let applied = dyn_cast::<StructType>(ctx, peeled(ctx, receiver))?;
        self.lookup_struct(struct_template(&applied.symbol))?
            .witness(ctx, requirement)
    }

    /// The `__call__` a call through a `def(...)` bound runs on a
    /// `receiver`: the member the receiver's struct (a reference's
    /// referent's, an instance's template's) records for its `def(...)`
    /// conformance ([`StructDeclOp::callable_witness`]). `None` for any
    /// other type, or a struct declaring none.
    pub fn callable_witness(&self, ctx: &Context, receiver: TypeHandle) -> Option<String> {
        let applied = declared_struct(ctx, peeled(ctx, receiver))?;
        self.lookup_struct(struct_template(&applied.symbol))?
            .callable_witness(ctx)
    }

    /// The signature of `requirement`, as upstream's `#kgen.get_witness`
    /// names an entry of the table of `trait_name`; `None` when the trait
    /// declares no such requirement.
    ///
    /// # Errors
    ///
    /// As [`Self::lookup_trait`], or a requirement whose signature does not
    /// read.
    pub fn witness_signature(
        &self,
        ctx: &Context,
        trait_name: &str,
        requirement: &str,
    ) -> Result<Option<TypeHandle>> {
        Ok(self
            .declaring_trait(ctx, &[trait_name.to_string()], requirement)?
            .map(|(_, signature)| signature))
    }

    /// The signature of the requirement a method or subscript call of the
    /// trait-dispatch symbol `target` binds over a receiver of type
    /// `receiver`: the one the bound it was selected through declares
    /// (`refined_bound`), else the one the receiver type parameter's own
    /// bounds declare, through any reference to it.
    ///
    /// # Errors
    ///
    /// As [`Self::witness_signature`].
    pub fn call_requirement(
        &self,
        ctx: &Context,
        target: &str,
        receiver: Option<TypeHandle>,
        refined_bound: Option<&[String]>,
    ) -> Result<Option<TypeHandle>> {
        Ok(self
            .called_requirement(ctx, target, receiver, refined_bound)?
            .map(|(_, signature)| signature))
    }

    /// [`Self::call_requirement`], beside the trait declaring it.
    ///
    /// # Errors
    ///
    /// As [`Self::witness_signature`].
    pub fn called_requirement(
        &self,
        ctx: &Context,
        target: &str,
        receiver: Option<TypeHandle>,
        refined_bound: Option<&[String]>,
    ) -> Result<Option<(String, TypeHandle)>> {
        if !is_trait_dispatch_symbol(target) {
            return Ok(None);
        }
        let own = receiver
            .filter(|_| refined_bound.is_none())
            .and_then(|receiver| {
                parameter_bounds(ctx, referent(ctx, receiver).unwrap_or(receiver))
            });
        refined_bound
            .or(own.as_deref())
            .map_or(Ok(None), |bounds| self.declaring_trait(ctx, bounds, target))
    }

    /// The trait declaring the requirement a call through `bounds` selects by
    /// its `dispatch` symbol, beside the requirement's signature.
    ///
    /// It is a bound trait, or a parent it refines, nearest first. A
    /// compiler-known lifecycle trait no declaration answers is read by its
    /// upstream declaration (`TraitDeclaration::lifecycle`).
    ///
    /// # Errors
    ///
    /// As [`Self::witness_signature`].
    pub fn declaring_trait(
        &self,
        ctx: &Context,
        bounds: &[String],
        dispatch: &str,
    ) -> Result<Option<(String, TypeHandle)>> {
        let mut visited = HashSet::new();
        let mut pending: VecDeque<String> = bounds.iter().cloned().collect();
        while let Some(name) = pending.pop_front() {
            if visited.contains(&name) {
                continue;
            }
            if let Some(declaration) = self.lookup_trait(&name)? {
                if let Some(requirement) = declaration.requirement(ctx, dispatch) {
                    let signature = Signature::of(ctx, requirement.get_operation())?;
                    return Ok(Some((name, signature.func_type_generator)));
                }
                pending.extend(declaration.parents(ctx).unwrap_or_default());
            } else if let Some(declaration) = TraitDeclaration::lifecycle(&name) {
                let types = TraitDeclaration::lifecycle_types(ctx, &name).unwrap_or_default();
                if let Some((requirement, types)) = (declaration.requirements.iter().zip(types))
                    .find(|(requirement, _)| requirement.dispatch == dispatch)
                {
                    let declared = declaration::DeclaredFunction {
                        declaration: requirement_declaration(requirement),
                        types,
                    };
                    let (signature, _) = import_declaration(ctx, &declared)?;
                    return Ok(Some((name, signature.func_type_generator)));
                }
                pending.extend(declaration.refines.iter().cloned());
            }
            visited.insert(name);
        }
        Ok(None)
    }

    /// The table that answers the function `name`: the module's own, else
    /// its package's ([`Self::lookup_function`]).
    fn table_of(&self, name: &str) -> Result<Option<&FunctionTable>> {
        if self.functions.op(name).is_some() {
            return Ok(Some(&self.functions));
        }
        let Some(package) = &self.package else {
            return Ok(None);
        };
        if package.ops.functions.op(name).is_some() {
            return Ok(Some(&package.ops.functions));
        }
        if package.view.function(name).is_some() || package.view.package().holds_clone(name) {
            return input_err_noloc!("the linked package's function `{name}` has no op");
        }
        Ok(None)
    }
}

/// The structs `module` declares, in its order, each with its symbol.
///
/// # Errors
///
/// A `lit.struct_decl` without its symbol.
pub fn struct_decls(ctx: &Context, module: ModuleOp) -> Result<Vec<(String, StructDeclOp)>> {
    module
        .get_body(ctx, 0)
        .deref(ctx)
        .iter(ctx)
        .filter_map(|op| Operation::get_op::<StructDeclOp>(op, ctx))
        .map(|structure| Ok((struct_symbol(ctx, structure)?, structure)))
        .collect()
}

/// The traits `module` declares, in its order, each with its symbol.
///
/// # Errors
///
/// A `lit.trait_decl` without its symbol.
pub fn trait_decls(ctx: &Context, module: ModuleOp) -> Result<Vec<(String, TraitDeclOp)>> {
    module
        .get_body(ctx, 0)
        .deref(ctx)
        .iter(ctx)
        .filter_map(|op| Operation::get_op::<TraitDeclOp>(op, ctx))
        .map(|declaration| match declaration.symbol(ctx) {
            Some(name) => Ok((name, declaration)),
            None => input_err!(
                declaration.loc(ctx),
                "a `lit.trait_decl` carries its symbol"
            ),
        })
        .collect()
}

/// The detached `kgen.extern_generator` named `symbol` that declares a
/// function of `signature`, carrying `extra`.
///
/// # Errors
///
/// A signature that is no function's.
pub(crate) fn declare_function(
    ctx: &mut Context,
    symbol: Identifier,
    signature: &Signature,
    extra: FnDeclAttr,
) -> Result<Ptr<Operation>> {
    let op = ExternGeneratorOp::new(ctx, symbol, signature)?.get_operation();
    set_op_attr(ctx, op, &ATTR_KEY_MOJITO_FN_DECL, extra);
    Ok(op)
}

/// Whether `module`'s link dependencies name a package.
pub fn links_package(ctx: &Context, module: ModuleOp) -> bool {
    !link_dependencies(ctx, module).is_empty()
}

/// The entry roots of the program `module` holds: `main` and the module
/// initializer `__toplevel__`, each when the module defines it.
///
/// They are what a run, an artifact, and a native executable elaborate
/// from, beside what the compilation exports ([`elaboration_roots`]).
pub fn entry_roots(ctx: &Context, module: ModuleOp) -> Vec<String> {
    let defined = defined_symbols(ctx, module);
    ["main", MODULE_INITIALIZER]
        .into_iter()
        .filter(|entry| defined.iter().any(|name| name == entry))
        .map(str::to_string)
        .collect()
}

/// The generators the elaboration of `module` starts from.
///
/// As upstream's `ElaborateGenerators` picks them, they are the entry roots
/// and each of `exports` the module defines, else, when there are none,
/// every generator it defines. A generator declaring a parameter is no root.
///
/// `symbols` is the module's own.
///
/// # Errors
///
/// As [`KgenModule::callee`].
pub fn elaboration_roots(
    ctx: &Context,
    module: ModuleOp,
    symbols: &KgenModule,
    exports: &[String],
) -> Result<Vec<String>> {
    let mut defined = Vec::new();
    for name in defined_symbols(ctx, module) {
        if symbols
            .callee(ctx, &name)?
            .is_some_and(|callee| !callee.declares_parameters(ctx))
        {
            defined.push(name);
        }
    }
    let mut roots = entry_roots(ctx, module);
    for export in exports {
        if defined.contains(export) && !roots.contains(export) {
            roots.push(export.clone());
        }
    }
    Ok(if roots.is_empty() { defined } else { roots })
}

/// The symbols of the functions `module` defines, in its order.
fn defined_symbols(ctx: &Context, module: ModuleOp) -> Vec<String> {
    module_functions(ctx, module)
        .into_iter()
        .filter_map(|op| Signature::of(ctx, op).ok())
        .map(|signature| signature.symbol)
        .collect()
}

/// The names of the packages `module` links.
fn link_dependencies(ctx: &Context, module: ModuleOp) -> Vec<String> {
    module
        .get_operation()
        .deref(ctx)
        .attributes
        .get::<LinkDependenciesAttr>(&ATTR_KEY_DEPENDENCIES)
        .map_or_default(|LinkDependenciesAttr(dependencies)| dependencies.clone())
}

/// The symbol `structure` carries.
///
/// # Errors
///
/// A `lit.struct_decl` without its symbol.
fn struct_symbol(ctx: &Context, structure: StructDeclOp) -> Result<String> {
    structure.symbol(ctx).map_or_else(
        || input_err!(structure.loc(ctx), "a `lit.struct_decl` carries its symbol"),
        Ok,
    )
}

/// The packages the context has loaded, by name.
fn packages(ctx: &Context) -> Option<&HashMap<String, LoadedPackage>> {
    let index = ctx.aux_data_map.get(&AUX_KEY_LOADED_PACKAGES)?;
    let LoadedPackages(loaded) = ctx.aux_data[*index].downcast_ref()?;
    Some(loaded)
}

/// The package `name`, as the context has loaded it.
fn resolved(ctx: &Context, name: &str) -> Result<LoadedPackage> {
    packages(ctx)
        .and_then(|loaded| loaded.get(name))
        .map_or_else(
            || input_err_noloc!("package `{name}` does not resolve"),
            |package| Ok(package.clone()),
        )
}

/// Each struct, trait, and function `package` declares as an op in a new
/// module named `name`, each kind in package order. A record that does not
/// decode is left out.
///
/// Each op is made from what the package's record of it holds, which the
/// context reads as nodes of its own, and no declaration is decoded.
///
/// # Errors
///
/// Forms that do not read ([`PackageDeclarations::forms`]), or a signature
/// that is no function's.
fn import_package(
    ctx: &mut Context,
    name: &str,
    package: &PackageDeclarations,
) -> Result<PackageOps> {
    let forms = match package.forms(ctx) {
        Ok(forms) => forms,
        Err(error) => return input_err_noloc!("{error}"),
    };
    let module = ModuleOp::new(ctx, Identifier::try_from(name)?);
    let block = module.get_body(ctx, 0);
    let mut legalizer = Legaliser::default();
    let mut structs = HashMap::new();
    for form in forms.structs {
        let name = form.name.clone();
        let structure = form.build(ctx, &mut legalizer);
        structure.get_operation().insert_at_back(block, ctx);
        structs.insert(name, structure);
    }
    let mut traits = HashMap::new();
    for form in forms.traits {
        let name = form.name.clone();
        let op = form.build(ctx, &mut legalizer)?;
        op.get_operation().insert_at_back(block, ctx);
        traits.insert(name, op);
    }
    let ops = PackageOps {
        module,
        legalizer: Mutex::new(legalizer),
        structs,
        traits,
        functions: FunctionTable::default(),
    };
    for form in forms.functions {
        ops.declare(ctx, &form.signature, form.extra)?;
    }
    Ok(ops)
}

/// A function op, and what a call of it reads once something asks.
struct DeclaredFunction {
    /// The op that defines it, once one does, else the one that declares it.
    op: Mutex<Ptr<Operation>>,
    /// What was read of each declaration the op has had, the last one's last.
    /// Each is lent to who asked for it.
    callees: FrozenVec<Box<Option<Callee>>>,
    /// Whether the op has a declaration nothing has read.
    unread: AtomicBool,
}

impl DeclaredFunction {
    const fn new(op: Ptr<Operation>) -> Self {
        Self {
            op: Mutex::new(op),
            callees: FrozenVec::new(),
            unread: AtomicBool::new(true),
        }
    }

    fn op(&self) -> Ptr<Operation> {
        *self.op.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn replace(&self, op: Ptr<Operation>) {
        *self.op.lock().unwrap_or_else(PoisonError::into_inner) = op;
    }

    /// The function as a call of it reads it ([`Callee::of`]).
    fn callee(&self, ctx: &Context) -> Result<Option<&Callee>> {
        if self.unread.load(Ordering::Relaxed) {
            self.callees.push(Box::new(Callee::of(ctx, self.op())?));
            self.unread.store(false, Ordering::Relaxed);
        }
        let last = self.callees.len().checked_sub(1);
        Ok(last.and_then(|last| self.callees.get(last)?.as_ref()))
    }
}

/// The packages a context has loaded, by name.
#[derive(Default)]
struct LoadedPackages(HashMap<String, LoadedPackage>);

/// A package a context has loaded.
#[derive(Clone)]
struct LoadedPackage {
    /// The view its declarations are read through, which notes each record
    /// reached that does not decode.
    view: ImportedDeclarations,
    ops: Arc<PackageOps>,
}

/// What a package declares, each as an op of its one module, by symbol.
struct PackageOps {
    module: ModuleOp,
    /// What names the ops apart, for one declared after the load.
    legalizer: Mutex<Legaliser>,
    structs: HashMap<String, StructDeclOp>,
    traits: HashMap<String, TraitDeclOp>,
    functions: FunctionTable,
}

impl PackageOps {
    /// Declare the function of `signature` and `extra` at the module's end,
    /// unless it is declared.
    fn declare(&self, ctx: &mut Context, signature: &Signature, extra: FnDeclAttr) -> Result<()> {
        if self.functions.op(&signature.symbol).is_some() {
            return Ok(());
        }
        let symbol = self
            .legalizer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .legalise(&signature.symbol);
        let op = declare_function(ctx, symbol, signature, extra)?;
        op.insert_at_back(self.module.get_body(ctx, 0), ctx);
        self.functions.insert(ctx, op)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print::tests::verifier_case;

    /// Each function op answers for its own declaration, a generator, a
    /// bodiless one, and an instance alike.
    #[test]
    fn each_function_op_declares_itself() {
        for case in ["kgen/call", "mojito/value_copy_in_an_instance"] {
            let (ctx, module) = verifier_case(case);
            let mut symbols = Vec::new();
            let mut declared = Vec::new();
            for op in module.get_body(&ctx, 0).deref(&ctx).iter(&ctx) {
                let Ok(signature) = Signature::of(&ctx, op) else {
                    continue;
                };
                let callee = Callee::of(&ctx, op).unwrap();
                declared.extend(callee.map(|callee| callee.symbol));
                symbols.push(signature.symbol);
            }
            assert!(!symbols.is_empty(), "{case}");
            assert_eq!(declared, symbols, "{case}");
        }
    }
}
