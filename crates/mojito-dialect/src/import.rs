//! A program's `builtin.module` of the dialects' ops, and the builders of
//! the ops more than one phase writes.
//!
//! The emitter defines each body in the module as a `kgen.generator`, whose
//! one block's arguments are the body's entry registers, given the names
//! `r<N>` (MLIR's result names, which `IGNORE_LOC_NAMES` ignores, as it
//! ignores locations). A declaration rides on its body's generator; one
//! without a body is a `kgen.extern_generator` ([`crate::kgen::decl`]).
//! Each trait declaration is a `lit.trait_decl`, in `traits` order
//! ([`crate::lit::traits`]), and then each struct declaration a
//! `lit.struct_decl`, in `structs` order ([`crate::lit::structs`]), before
//! the generators. An imported
//! package crosses by reference: the module names it
//! ([`LinkDependenciesAttr`]), and a reader of its declarations reattaches
//! it. Its bodies join the module one at a time, each when the elaboration
//! first reaches it ([`GeneratorModule::materialize`]), a generator
//! carrying the package's declaration, and a module that is to link none
//! takes the package's own declaration ops
//! ([`GeneratorModule::declare_package`]).
//!
//! The lowering to LLVM reads its ops in another form, one location each
//! and no names but the error slots, which
//! [`crate::lowering_detail::place_for_lowering`] gives a module of this
//! form. The elaborator places its generators as it takes their module
//! ([`GeneratorModule::of_module`]), one location each, their values named.
//!
//! A pointer conversion is `lit.ref_to_pointer` from a reference to its own
//! pointer ([`crate::lit::pointer`]) and the `mojito.pointer_convert` gap
//! otherwise ([`crate::mojito::memory`], [`pointer_conversion`]).
//!
//! A scalar operation is its `pop` op ([`crate::pop::scalar`]), or, over the
//! builtin `index`, MLIR's `index` op ([`crate::index`]): a binary or unary
//! one the op of its operator ([`binary_op`], [`unary_op`]), a named one the
//! op of its name ([`pop_op`]), and a cast toward or from a builtin type the
//! builtin cast ([`builtin_cast`]).
//!
//! An atomic operation is its `pop` atomic op ([`crate::pop::atomic`],
//! [`atomic_op`]): a load or store the `pop.load` or `pop.store` carrying its
//! ordering, a closed ordering upstream's `#pop.atomic_ordering` and a
//! template's its expression.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::rc::Rc;
use std::sync::{PoisonError, RwLock};

use pliron::basic_block::BasicBlock;
use pliron::builtin::attributes::StringAttr;
use pliron::builtin::op_interfaces::{SingleBlockRegionInterface, SymbolOpInterface};
use pliron::builtin::ops::ModuleOp;

use pliron::common_traits::Named;
use pliron::context::{Context, Ptr};
use pliron::identifier::{Identifier, Legaliser};
use pliron::input_err_noloc;
use pliron::irbuild::cloning::{IrMapping, clone_operation};
use pliron::irbuild::listener::DummyListener;
use pliron::irbuild::rewriter::IRRewriter;
use pliron::linked_list::ContainsLinkedList;
use pliron::op::{Op, op_cast};
use pliron::operation::Operation;
use pliron::result::Result;
use pliron::r#type::{TypeHandle, Typed};
use pliron::value::Value;

use crate::declaration::{DeclaredFunction, DeclaredStruct};
use crate::declarations::Declarations;
use crate::mlir::{AtomicOp, CmpPredicate, PopOp};
use crate::op_attributes::set_op_attr;
use mojito_ast::ast::{InfixOp, PrefixOp};
use mojito_symbol::symbol::{removed_argument_generator, removed_argument_symbol};
use mojito_symbol::symbol_ref::SymbolRef;

use crate::header::GeneratorHeader;
use crate::index::{
    AddOp as IndexAddOp, AndOp as IndexAndOp, CmpOp as IndexCmpOp, DivSOp as IndexDivSOp,
    FloorDivSOp as IndexFloorDivSOp, MulOp as IndexMulOp, PayloadIndexPred, ShrSOp as IndexShrSOp,
    SubOp as IndexSubOp,
};
use crate::kgen::constant::Constant;
use crate::kgen::decl::import_declaration;
use crate::kgen::memory::GepIndex;
use crate::kgen::module::{
    ATTR_KEY_DEPENDENCIES, KgenModule, LinkDependenciesAttr, declare_function, load_package,
    trait_decls,
};
use crate::kgen::ops::{ExternGeneratorOp, GeneratorOp, signature_func};
use crate::kgen::pog::{OptionalNumber, OptionalType};
use crate::lit::pointer::{RefToPointerOp, is_reference_pointer};
use crate::lit::structs::{StructDeclOp, import_struct};
use crate::lit::traits::{TraitDeclOp, import_trait};
use crate::lit::types::{OriginMutSlot, RefType};
use crate::lit::var::{GerElement, RefStructGerOp};
use crate::lowering_detail::Placement;
use crate::mojito::call::OptionalBound;
use crate::mojito::memory::PointerConvertOp;
use crate::mojito::scalar::{NotOp, OperatorCallAttr, OperatorCallOp};
use crate::mojito::slot::{PayloadProject, PlaceAttr, RefProjectOp};
use crate::mojito::{ATTR_KEY_MOJITO_FN_DECL, ATTR_KEY_MOJITO_SYMBOL, PayloadParamId};
use crate::package::PackageBodies;
use crate::place::{Place, Proj};
use crate::pop::atomic::{
    AtomicCmpxchgOp, AtomicRmwOp, FenceOp, Ordering, set_access_ordering, set_syncscope,
};
use crate::pop::memory::{LoadOp, StoreOp};
use crate::pop::scalar::{
    AbsOp, AddOp, CastFromBuiltinOp, CastToBuiltinOp, CeilOp, CmpOp, DTypeFromUi8Op, DTypeToUi8Op,
    DivOp, FloorDivOp, FloorOp, FmaOp, MaxOp, MinOp, MulOp, NegOp, OffsetOp, PayloadCmpPred,
    PointerToIndexOp, RemOp, RoundOp, ShlOp, ShrOp, SimdAndOp, SimdOrOp, SimdXorOp,
    StringAddressOp, StringSizeOp, SubOp, TruncOp, set_fastmath,
};
use crate::rewriter::nested_ops;
use crate::transforms::remove_unused_params::clone_without_removed_arguments;
use crate::value::{RefinedBound, Reg};

/// The symbol of a program's module.
pub const MODULE_NAME: &str = "main";

/// The package a program imports: the bundled library's root module,
/// the only package a compiled program links.
pub const STD_PACKAGE: &str = "std";

/// A program's module of `kgen.generator` ops that takes one more
/// generator after it is built.
///
/// Each body of the package it links is cloned to the module's end
/// when the elaboration first reaches it ([`Self::materialize`]), as
/// upstream materializes a package's generator on its first use.
///
/// A package body's generator carries the package's declaration, as an
/// own body's carries the program's, so a pass reads either alike.
pub struct GeneratorModule<'a> {
    module: ModuleOp,
    legalizer: Legaliser,
    /// What each symbol names: a function's is its body's generator, or a
    /// bodiless declaration's `kgen.extern_generator`.
    symbols: Rc<KgenModule>,
    /// Where each generator is placed as the module takes it
    /// ([`Self::of_module`]); `None` keeps the emitter's form.
    placement: Option<Placement<'a>>,
}

impl<'a> GeneratorModule<'a> {
    /// The module of a program declaring `declarations`, holding their
    /// traits, their structs, and each function as a `kgen.extern_generator`,
    /// as upstream resolves every signature before a body: the emitter
    /// defines each body in its declaration's place ([`Self::define`]), then
    /// places the declarations left ([`Self::place_bodiless`]). A package the
    /// program links is loaded in `ctx`, which the module names.
    /// [`Self::declare_functions`] and [`Self::declare_more_structs`] add what
    /// a body declares.
    ///
    /// # Errors
    ///
    /// A declaration that does not import.
    pub fn declaring(ctx: &mut Context, declarations: &Declarations) -> Result<Self> {
        let declaring = Self::declaring_types(ctx, declarations)?;
        declaring.declare_functions(ctx, &declarations.functions)?;
        Ok(declaring)
    }

    /// [`Self::declaring`] of the traits and structs alone, which what a type
    /// does is asked of ([`crate::lit::type_decl_info::TypeDeclInfo`]) before a
    /// signature that the answer decides.
    ///
    /// # Errors
    ///
    /// As [`Self::declaring`].
    pub fn declaring_types(ctx: &mut Context, declarations: &Declarations) -> Result<Self> {
        let module = ModuleOp::new(ctx, Identifier::try_from(MODULE_NAME)?);
        if let Some(imported) = &declarations.imported {
            set_op_attr(
                ctx,
                module.get_operation(),
                &ATTR_KEY_DEPENDENCIES,
                LinkDependenciesAttr(vec![STD_PACKAGE.to_string()]),
            );
            load_package(ctx, STD_PACKAGE, imported.clone())?;
        }
        let mut legalizer = Legaliser::default();
        let block = module.get_body(ctx, 0);
        declare_types(ctx, block, &mut legalizer, declarations)?;
        Ok(Self {
            module,
            legalizer,
            symbols: Rc::new(KgenModule::of(ctx, module)?),
            placement: None,
        })
    }

    /// Declare each of `structs`, which the module does not hold, until
    /// [`Self::place_types`] places them all: those a body declares, as
    /// upstream's emitter adds a closure's storage to the module of the body
    /// it emits.
    ///
    /// # Errors
    ///
    /// A declaration that does not import.
    pub fn declare_more_structs(
        &self,
        ctx: &mut Context,
        structs: &[DeclaredStruct],
    ) -> Result<()> {
        let block = self.module.get_body(ctx, 0);
        for declared in structs {
            let op = import_struct(ctx, &mut Legaliser::default(), declared)?;
            op.get_operation().insert_at_back(block, ctx);
            self.symbols.insert_struct(ctx, op)?;
        }
        Ok(())
    }

    /// Declare each of `functions` the module declares none for as a
    /// `kgen.extern_generator`, until its body is defined ([`Self::define`])
    /// or it is placed ([`Self::place_bodiless`]).
    ///
    /// # Errors
    ///
    /// A declaration that does not import.
    pub fn declare_functions(
        &self,
        ctx: &mut Context,
        functions: &[DeclaredFunction],
    ) -> Result<()> {
        let block = self.module.get_body(ctx, 0);
        for function in functions {
            let name = &function.declaration.lowered_name;
            if self.function(name).is_some() {
                continue;
            }
            let (signature, extra) = import_declaration(ctx, function)?;
            // Named apart from the others where the module places it.
            let name = Legaliser::default().legalise(name);
            let op = declare_function(ctx, name, &signature, extra)?;
            op.insert_at_back(block, ctx);
            self.symbols.insert(ctx, op)?;
        }
        Ok(())
    }

    /// Give the op of each of `structs` and `functions` the declaration it has
    /// now, or declare one the module declares none for. What a body declared
    /// while a closure around it was open names the binders around the closure,
    /// which the closure's storage declares as its own once it closes.
    ///
    /// # Errors
    ///
    /// A declaration that does not import.
    pub fn redeclare(
        &self,
        ctx: &mut Context,
        structs: &[DeclaredStruct],
        functions: &[DeclaredFunction],
    ) -> Result<()> {
        for declared in structs {
            if let Some(held) = self.symbols.lookup_struct(&declared.declaration.name) {
                let op = import_struct(ctx, &mut Legaliser::default(), declared)?;
                replace_struct(ctx, held, op);
            } else {
                self.declare_more_structs(ctx, std::slice::from_ref(declared))?;
            }
        }
        for function in functions {
            let name = &function.declaration.lowered_name;
            if let Some(held) = self.function(name) {
                let (signature, extra) = import_declaration(ctx, function)?;
                let values = signature_func(ctx, signature.func_type_generator)?.values;
                signature.set(ctx, held, values);
                (held.deref_mut(ctx).attributes).set(ATTR_KEY_MOJITO_FN_DECL.clone(), extra);
                self.symbols.functions().redeclared(name);
            } else {
                self.declare_functions(ctx, std::slice::from_ref(function))?;
            }
        }
        Ok(())
    }

    /// Place the trait and struct ops of `declarations`, the program's whole
    /// ones, at the module's end in their order, before any body is defined,
    /// their symbols legalized apart from each other.
    pub fn place_types(&mut self, ctx: &mut Context, declarations: &Declarations) {
        let traits = declarations.traits.iter().filter_map(|declared| {
            let name = &declared.declaration.name;
            Some(self.symbols.lookup_trait(name).ok()??.get_operation())
        });
        let structs = declarations.structs.iter().filter_map(|declared| {
            let structure = self.symbols.lookup_struct(&declared.declaration.name)?;
            Some(structure.get_operation())
        });
        let ops: Vec<Ptr<Operation>> = traits.chain(structs).collect();
        self.legalizer = Legaliser::default();
        let block = self.module.get_body(ctx, 0);
        for op in ops {
            op.unlink(ctx);
            place_declaration(ctx, block, &mut self.legalizer, op);
        }
    }

    /// Define the function `name` as the detached generator `op`, at the
    /// module's end, its symbol legalized apart from the module's others, in
    /// place of the op that declares it.
    ///
    /// # Errors
    ///
    /// An op that names no symbol.
    pub fn define(&mut self, ctx: &mut Context, name: &str, op: Ptr<Operation>) -> Result<()> {
        let symbol = self.legalizer.legalise(name);
        if let Some(generator) = Operation::get_op::<GeneratorOp>(op, ctx) {
            generator.set_symbol_name(ctx, symbol);
        }
        op.insert_at_back(self.module.get_body(ctx, 0), ctx);
        let declared = self
            .function(name)
            .filter(|declared| Operation::is_op::<ExternGeneratorOp>(*declared, ctx));
        self.symbols.functions().define(ctx, op)?;
        if let Some(declared) = declared {
            Operation::erase(declared, ctx);
        }
        Ok(())
    }

    /// Place the op of each function of `declarations`, the program's, the
    /// module defines no body for at its end, its symbol legalized apart from
    /// the module's others.
    pub fn place_bodiless(&mut self, ctx: &mut Context, declarations: &Declarations) {
        let block = self.module.get_body(ctx, 0);
        for function in &declarations.functions {
            let name = &function.declaration.lowered_name;
            let declared = self
                .function(name)
                .and_then(|op| Operation::get_op::<ExternGeneratorOp>(op, ctx));
            let Some(declared) = declared else { continue };
            let symbol = self.legalizer.legalise(name);
            declared.set_symbol_name(ctx, symbol);
            let op = declared.get_operation();
            op.unlink(ctx);
            op.insert_at_back(block, ctx);
        }
    }

    /// Declare each trait, struct, and function of the package the module
    /// links that the module does not hold, a copy of the package's own op at
    /// the module's end.
    ///
    /// The `_REMOVED_ARG` clones `clones` names follow, each the package
    /// declares: another of the package's clones is no function of the
    /// program's.
    ///
    /// # Errors
    ///
    /// A declaration that names no symbol.
    pub(crate) fn declare_package(
        &mut self,
        ctx: &mut Context,
        clones: &BTreeSet<String>,
    ) -> Result<()> {
        let Some((_, package)) = self.symbols.package() else {
            return Ok(());
        };
        let block = self.module.get_body(ctx, 0);
        let declared = |module: ModuleOp| -> Vec<(String, Ptr<Operation>)> {
            let ops = module.get_body(ctx, 0).deref(ctx).iter(ctx);
            ops.filter_map(|op| Some((declared_symbol(ctx, op)?, op)))
                .collect()
        };
        let types = |op| {
            Operation::is_op::<TraitDeclOp>(op, ctx) || Operation::is_op::<StructDeclOp>(op, ctx)
        };
        let own: HashSet<(bool, String)> = declared(self.module)
            .into_iter()
            .map(|(name, op)| (types(op), name))
            .collect();
        let (mut traits, mut structs, mut functions) = (Vec::new(), Vec::new(), Vec::new());
        let mut called = BTreeMap::new();
        for (name, op) in declared(package) {
            if own.contains(&(types(op), name.clone())) {
                continue;
            }
            if Operation::is_op::<TraitDeclOp>(op, ctx) {
                traits.push(op);
            } else if Operation::is_op::<StructDeclOp>(op, ctx) {
                structs.push(op);
            } else if removed_argument_generator(&name) == name {
                functions.push(op);
            } else if clones.contains(&name) {
                called.insert(name, op);
            }
        }
        for op in traits
            .into_iter()
            .chain(structs)
            .chain(functions)
            .chain(called.into_values())
        {
            let copied = copy(ctx, op);
            place_declaration(ctx, block, &mut self.legalizer, copied);
        }
        self.symbols = Rc::new(KgenModule::of(ctx, self.module)?);
        Ok(())
    }

    /// The generators the module `module` already holds: a program's, as the
    /// emitter built it and the passes before elaboration left it, or an
    /// artifact's, as it was read. With `placement`, each
    /// is placed for its reader, and so is each package body materialized
    /// after ([`Placement::place`]). Its values keep their names, and for the
    /// VM its named allocations theirs
    /// ([`PlacementFor::Interpreter`](crate::lowering_detail::PlacementFor)).
    ///
    /// Upstream's elaborator clones generators in the form its lowering
    /// reads, so each instance cloned from one of these carries that form,
    /// and the lowering places only the ops elaboration made in the
    /// emitter's ([`crate::lowering_detail::place_for_lowering`]).
    ///
    /// # Errors
    ///
    /// An op that names no symbol, a package the context has not loaded, and
    /// a refusal of the placement.
    pub fn of_module(
        ctx: &Context,
        module: ModuleOp,
        placement: Option<Placement<'a>>,
    ) -> Result<Self> {
        let mut built = Self {
            module,
            legalizer: Legaliser::default(),
            symbols: Rc::new(KgenModule::of(ctx, module)?),
            placement,
        };
        for op in module.get_body(ctx, 0).deref(ctx).iter(ctx) {
            // The names the import legalized, in its order, so a symbol
            // made later is distinct from each.
            for declaring in declaring_ops(ctx, op) {
                if let Some(symbol) = declared_symbol(ctx, declaring) {
                    built.legalizer.legalise(&symbol);
                }
            }
            if Operation::is_op::<GeneratorOp>(op, ctx) {
                built.place(ctx, op)?;
            }
        }
        Ok(built)
    }

    /// The module itself.
    pub const fn module(&self) -> ModuleOp {
        self.module
    }

    /// What the module's symbols name, its package's behind them.
    pub const fn symbols(&self) -> &Rc<KgenModule> {
        &self.symbols
    }

    /// The header of each generator the module holds, by name.
    pub fn headers(&self, ctx: &Context) -> BTreeMap<String, GeneratorHeader> {
        self.symbols
            .functions()
            .symbols()
            .into_iter()
            .filter_map(|name| {
                let header = GeneratorHeader::of(ctx, self.function(&name)?)?;
                Some((name, header))
            })
            .collect()
    }

    /// The symbol of the function op standing for `name`, an instance the
    /// elaboration builds: its name legalized as the module's other
    /// symbols are, distinct from each of theirs, as upstream names each
    /// instance by its own mangled symbol.
    pub fn instance_symbol(&mut self, name: &str) -> Identifier {
        self.legalizer.legalise(name)
    }

    /// Place the struct instances `structs`, each unlinked
    /// ([`StructDeclOp::instantiate`]), in place of the module's
    /// `lit.struct_decl` ops, at the end of its body in order, as upstream's
    /// elaborator leaves the struct instances a program reaches beside its
    /// function instances and drops the generators they were made of.
    ///
    /// # Errors
    ///
    /// An op that names no symbol.
    pub fn declare_structs(&mut self, ctx: &mut Context, structs: &[StructDeclOp]) -> Result<()> {
        let block = self.module.get_body(ctx, 0);
        let templates: Vec<Ptr<Operation>> = block
            .deref(ctx)
            .iter(ctx)
            .filter(|op| Operation::is_op::<StructDeclOp>(*op, ctx))
            .collect();
        for op in templates {
            Operation::erase(op, ctx);
        }
        for structure in structs {
            place_struct(ctx, block, &mut self.legalizer, *structure)?;
        }
        self.symbols = Rc::new(KgenModule::of(ctx, self.module)?);
        Ok(())
    }

    /// The function op the module holds for `name`, if any: its
    /// `kgen.generator`, or its `kgen.extern_generator`.
    pub fn function(&self, name: &str) -> Option<Ptr<Operation>> {
        self.symbols.functions().op(name)
    }

    /// The function op standing for `name`: the module's own, or, the
    /// first time the elaboration reaches it, the generator `bodies` hold
    /// for it, cloned into the module's context at its end, carrying the
    /// package's declaration, as upstream materializes a package's generator
    /// into the program's module on its first use. `None` when neither the
    /// module nor the package holds a body for it.
    ///
    /// # Errors
    ///
    /// When the package body failed its verification, which
    /// [`PackageBodies::findings`] reports, or does not clone, and when the
    /// module links no package or the package declares no `name`.
    pub fn materialize(
        &mut self,
        ctx: &mut Context,
        bodies: &PackageBodies,
        name: &str,
    ) -> Result<Option<Ptr<Operation>>> {
        if let Some(op) = self.function(name) {
            return Ok(Some(op));
        }
        let Some(op) = bodies.clone_into(ctx, name)? else {
            return Ok(None);
        };
        if let Some(finding) = bodies.findings(name).first() {
            return input_err_noloc!("the package body `{name}` does not verify: {finding}");
        }
        if self.symbols.package().is_none() {
            return input_err_noloc!("a module linking no package takes no package body `{name}`");
        }
        if self.symbols.lookup_function(name)?.is_none() {
            return input_err_noloc!("the linked package declares no `{name}`");
        }
        self.define(ctx, name, op)?;
        self.place(ctx, op)?;
        Ok(Some(op))
    }

    /// The generator `name` without the arguments its run of
    /// `remove-unused-params` removed: the clone the module already holds, else
    /// one made of the generator at the module's end, as upstream's
    /// `RemoveUnusedParams` adds the `_REMOVED_ARG` clone of a generator
    /// beside it.
    ///
    /// # Errors
    ///
    /// When the module holds no declared `name`, or its body reads an argument
    /// it removed.
    pub fn without_removed_arguments(
        &mut self,
        ctx: &mut Context,
        name: &str,
    ) -> Result<Ptr<Operation>> {
        let clone = removed_argument_symbol(name);
        if let Some(made) = self.function(&clone) {
            return Ok(made);
        }
        let Some(op) = self.function(name) else {
            return input_err_noloc!("the module holds no generator `{name}`");
        };
        let made = clone_without_removed_arguments(ctx, self.module, op, &clone)?;
        let symbol = self.legalizer.legalise(&clone);
        if let Some(generator) = Operation::get_op::<GeneratorOp>(made, ctx) {
            generator.set_symbol_name(ctx, symbol);
        }
        self.symbols.insert(ctx, made)?;
        Ok(made)
    }

    /// Place the function op `op` for the lowering when the module places
    /// its generators ([`Self::of_module`]).
    fn place(&self, ctx: &Context, op: Ptr<Operation>) -> Result<()> {
        self.placement
            .as_ref()
            .map_or(Ok(()), |placement| placement.place(ctx, op))
    }
}

/// A module holding a clone of each trait `program` declares and of each struct
/// instance of `structs`, whose member table names the functions `is_member`
/// answers for alone.
///
/// A compile-time application's fragment clones its members into it, as
/// upstream's interpreter compiles a concrete function beside the
/// declarations it reads. Its symbols are legalized apart from every other
/// module's, so the fragments a compilation builds leave its own module's
/// names as they are.
///
/// # Errors
///
/// A trait or a struct that names no symbol.
pub fn fragment_module(
    ctx: &mut Context,
    program: ModuleOp,
    structs: &[StructDeclOp],
    is_member: impl Fn(&str) -> bool,
) -> Result<ModuleOp> {
    let module = ModuleOp::new(ctx, Identifier::try_from(MODULE_NAME)?);
    let block = module.get_body(ctx, 0);
    let mut legalizer = Legaliser::default();
    for (_, declaration) in trait_decls(ctx, program)? {
        let clone = copy(ctx, declaration.get_operation());
        place_declaration(ctx, block, &mut legalizer, clone);
    }
    for structure in structs {
        let clone = StructDeclOp::from_operation(copy(ctx, structure.get_operation()));
        clone.retain_members(ctx, &is_member);
        place_struct(ctx, block, &mut legalizer, clone)?;
    }
    Ok(module)
}

/// A detached copy of `module` in its own context, for a caller that runs
/// passes over the copy and reads the original after.
pub fn copy_module(ctx: &mut Context, module: ModuleOp) -> ModuleOp {
    ModuleOp::from_operation(copy(ctx, module.get_operation()))
}

/// The given name of register `reg`'s value, `r<N>`, which is already an
/// identifier.
///
/// Each spelling is held once for the process, as MLIR's context interns
/// an identifier, so a cloned or dropped name copies or frees no string.
pub fn register_name(reg: u32) -> Identifier {
    static SPELLINGS: RwLock<Vec<&'static str>> = RwLock::new(Vec::new());
    let index = reg as usize;
    let held = SPELLINGS
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(index)
        .copied();
    let spelling = held.unwrap_or_else(|| {
        let mut spellings = SPELLINGS.write().unwrap_or_else(PoisonError::into_inner);
        while spellings.len() <= index {
            let next = spellings.len();
            spellings.push(Box::leak(format!("r{next}").into_boxed_str()));
        }
        spellings[index]
    });
    Identifier::new(spelling)
}

/// The op a `mojito.pointer_convert` of `value` to `ty` is:
/// `lit.ref_to_pointer` from a reference to its own pointer,
/// `mojito.pointer_convert` otherwise.
pub fn pointer_conversion(ctx: &mut Context, value: Value, ty: TypeHandle) -> Ptr<Operation> {
    if is_reference_pointer(ctx, value.get_type(ctx), ty) {
        RefToPointerOp::new(ctx, value, ty).get_operation()
    } else {
        PointerConvertOp::new(ctx, value, ty).get_operation()
    }
}

/// Replace the `mojito.pointer_convert` `op` with the op [`pointer_conversion`]
/// picks for its closed types, keeping its result's name and location.
///
/// [`pointer_convert`] picks the op of a conversion by its types, so one a
/// binding or an elaboration closed to a reference and its own pointer becomes
/// `lit.ref_to_pointer`.
pub fn repick_pointer_conversion(ctx: &mut Context, op: Ptr<Operation>) {
    let (operand, result) = {
        let operation = op.deref(ctx);
        match (operation.operands().next(), operation.results().next()) {
            (Some(operand), Some(result)) => (operand, result),
            _ => return,
        }
    };
    if !is_reference_pointer(ctx, operand.get_type(ctx), result.get_type(ctx)) {
        return;
    }
    let picked = pointer_conversion(ctx, operand, result.get_type(ctx));
    let location = op.deref(ctx).loc().clone();
    picked.deref_mut(ctx).set_loc(location);
    picked.insert_before(ctx, op);
    let replacement = picked.deref(ctx).get_result(0);
    replacement.set_name(ctx, result.given_name(ctx));
    result.replace_all_uses_with(ctx, &replacement);
    Operation::erase(op, ctx);
}

/// The reference to `place`'s storage from `root`, the slot its root is,
/// in the body `name`, and what the place keeps beyond its steps.
///
/// Each step is one `lit.ref.struct_ger` or `mojito.ref_project`, pushed
/// onto `steps` for the caller to insert before the op accessing it, an
/// index step's operand the value `operand` gives its register. The
/// emitter builds its places through it, as the import does.
///
/// # Errors
///
/// A place whose steps are not each typed, or an index `operand` gives no
/// value.
pub fn place_reference(
    ctx: &mut Context,
    name: &str,
    (root, place): (Value, &Place),
    operand: &dyn Fn(Reg) -> Result<Value>,
    steps: &mut Vec<Ptr<Operation>>,
) -> Result<(Value, PlaceAttr)> {
    if place.proj.len() != place.projection_tys.len() {
        return input_err_noloc!(
            "`{}` types {} of a place's {} steps",
            name,
            place.projection_tys.len(),
            place.proj.len()
        );
    }
    let mut reference = root;
    for (step, ty) in place.proj.iter().zip(&place.projection_tys) {
        let result = RefType::untracked(ctx, *ty, OriginMutSlot::Known(true));
        let ger = |ctx: &mut Context, element| {
            RefStructGerOp::new(ctx, reference, element, result).get_operation()
        };
        let project = |ctx: &mut Context, step, index, alternative| {
            RefProjectOp::new(ctx, reference, step, index, alternative, result).get_operation()
        };
        let op = match step {
            Proj::Field(field) => ger(ctx, GerElement::Field(field.clone())),
            Proj::ConstIndex(index) => ger(ctx, GerElement::Index(GepIndex::Known(*index as u64))),
            Proj::FieldAt(expr) => {
                let index = GepIndex::Expr(*expr);
                ger(ctx, GerElement::Index(index))
            }
            Proj::Index(index) => {
                let index = operand(*index)?;
                project(ctx, PayloadProject::Index, Some(index), None)
            }
            Proj::Variant(alternative) => {
                project(ctx, PayloadProject::Variant, None, Some(*alternative))
            }
            Proj::Rebind => project(ctx, PayloadProject::Rebind, None, None),
        };
        reference = op.deref(ctx).get_result(0);
        steps.push(op);
    }
    let optional = |ty: Option<TypeHandle>| ty.map_or(OptionalType::Absent, OptionalType::Some);
    let attr = PlaceAttr {
        root_ty: optional(place.root_ty),
        ty: optional(place.ty),
        through: place
            .through
            .map_or(OptionalNumber::Absent, OptionalNumber::Some),
    };
    Ok((reference, attr))
}

/// The op computing built-in binary operator `op` of body `body`, as
/// upstream's `emitBinOp` builds it.
///
/// Over `(lhs, rhs)`, typed `result`, it is the `mojito.operator_call`
/// gap for an operator a bound's requirement answers (`resolved`, its
/// `refined_bound`), else MLIR's `index` op over `index` operands
/// (`over_index`), else the `pop` op under fast-math `flags`.
///
/// # Errors
///
/// An unresolved operator carrying a refined bound, a resolved one
/// carrying flags, and an operator no op computes.
pub fn binary_op(
    ctx: &mut Context,
    (op, body): (InfixOp, &str),
    (lhs, rhs): (Value, Value),
    result: TypeHandle,
    (resolved, refined_bound): (Option<&SymbolRef>, Option<&RefinedBound>),
    (over_index, flags): (bool, Option<crate::kgen::constant::Constant>),
) -> Result<Ptr<Operation>> {
    match (resolved, flags) {
        (Some(resolved), None) => {
            let gap = OperatorCallAttr {
                operator: op.symbol().to_string(),
                resolved: resolved.as_str().to_string(),
                refined_bound: OptionalBound::import(refined_bound),
            };
            Ok(OperatorCallOp::new(ctx, gap, lhs, rhs, result).get_operation())
        }
        (None, _) if refined_bound.is_some() => input_err_noloc!(
            "`{body}`'s unresolved `binary {}` carries a refined bound",
            op.symbol()
        ),
        (None, None) if over_index => {
            import_index_binary(ctx, op, lhs, rhs, result).ok_or_else(|| {
                pliron::input_error_noloc!(
                    "`{body}`'s `binary {}` over `index` has no `index` op",
                    op.symbol()
                )
            })
        }
        (None, flags) => import_pop_binary(ctx, op, lhs, rhs, result, flags).ok_or_else(|| {
            pliron::input_error_noloc!(
                "`{body}`'s `binary {}` has no `pop` op taking its operands and flags",
                op.symbol()
            )
        }),
        (Some(_), Some(_)) => input_err_noloc!(
            "`{body}`'s resolved `binary {}` carries fast-math flags",
            op.symbol()
        ),
    }
}

/// The op computing built-in prefix operator `op` of body `body` over
/// `operand`, typed `result`, as upstream's `emitUnOp` builds it:
/// `pop.neg` over a value no `index` holds (`over_index`), or `pop.not`.
///
/// # Errors
///
/// An operator no `pop` op computes.
pub fn unary_op(
    ctx: &mut Context,
    (op, body): (PrefixOp, &str),
    operand: Value,
    result: TypeHandle,
    over_index: bool,
) -> Result<Ptr<Operation>> {
    match op {
        PrefixOp::Neg if !over_index => Ok(NegOp::new(ctx, vec![operand], result).get_operation()),
        PrefixOp::Not => Ok(NotOp::new(ctx, operand, result).get_operation()),
        other => input_err_noloc!("`{body}`'s `unary {}` has no `pop` op", other.symbol()),
    }
}

/// The op computing the `pop` operation `op` of body `body` over `values`,
/// typed `result`, under the fast-math `flags` a `pop.fma` carries: an
/// unsigned compare is MLIR's `index.cmp`.
///
/// # Errors
///
/// `pop.div`, which is [`binary_op`]'s, flags on an op that takes none, and
/// a compare of other than two operands.
pub fn pop_op(
    ctx: &mut Context,
    (op, body): (PopOp, &str),
    values: Vec<Value>,
    result: TypeHandle,
    flags: Option<crate::kgen::constant::Constant>,
) -> Result<Ptr<Operation>> {
    if flags.is_some() && op != PopOp::Fma {
        return input_err_noloc!("`{body}`'s `pop {}` carries fast-math flags", op.mnemonic());
    }
    macro_rules! pop {
        ($op:ident) => {
            $op::new(ctx, values, result).get_operation()
        };
    }
    let built = match op {
        PopOp::Div => {
            return input_err_noloc!(
                "`{body}`'s `pop div` is `binary /`, which no lowering spells as a `pop`"
            );
        }
        PopOp::Ult | PopOp::Ule | PopOp::Ugt | PopOp::Uge => {
            let [lhs, rhs] = values.as_slice() else {
                return input_err_noloc!(
                    "`{body}`'s `pop {}` compares two operands",
                    op.mnemonic()
                );
            };
            let predicate = match op {
                PopOp::Ult => PayloadIndexPred::Ult,
                PopOp::Ule => PayloadIndexPred::Ule,
                PopOp::Ugt => PayloadIndexPred::Ugt,
                _ => PayloadIndexPred::Uge,
            };
            IndexCmpOp::new(ctx, predicate, *lhs, *rhs, result).get_operation()
        }
        PopOp::Rem => pop!(RemOp),
        PopOp::Abs => pop!(AbsOp),
        PopOp::Round => pop!(RoundOp),
        PopOp::Floor => pop!(FloorOp),
        PopOp::Ceil => pop!(CeilOp),
        PopOp::Trunc => pop!(TruncOp),
        PopOp::Fma => pop!(FmaOp),
        PopOp::Max => pop!(MaxOp),
        PopOp::Min => pop!(MinOp),
        PopOp::StringSize => pop!(StringSizeOp),
        PopOp::StringAddress => pop!(StringAddressOp),
        PopOp::DtypeToUi8 => pop!(DTypeToUi8Op),
        PopOp::DtypeFromUi8 => pop!(DTypeFromUi8Op),
        PopOp::PointerToIndex => pop!(PointerToIndexOp),
        PopOp::Offset => pop!(OffsetOp),
    };
    if let Some(flags) = flags {
        set_fastmath(ctx, built, flags);
    }
    Ok(built)
}

/// The attributes of an atomic op, each closed or a parameter constant.
pub struct AtomicAttributes {
    pub ordering: Ordering,
    pub failure_ordering: Option<Ordering>,
    pub syncscope: Option<Constant>,
}

/// The op computing atomic operation `op` of body `body` at `address` over
/// `values` ([`crate::pop::atomic`]).
///
/// It is a `pop.load` or `pop.store` carrying its ordering, a
/// `pop.atomic_rmw`, a `pop.atomic_cmpxchg`, or a `pop.fence`; a store and
/// a fence yield nothing.
///
/// # Errors
///
/// A `result` type for an op that yields nothing, a missing one for an op
/// that yields, a failure ordering on any op but a cmpxchg, a cmpxchg
/// without one, and an operand count the op does not take.
pub fn atomic_op(
    ctx: &mut Context,
    (op, body): (AtomicOp, &str),
    (address, values): (Option<Value>, &[Value]),
    AtomicAttributes {
        ordering,
        failure_ordering,
        syncscope,
    }: AtomicAttributes,
    result: Option<TypeHandle>,
) -> Result<Ptr<Operation>> {
    let mnemonic = op.mnemonic();
    let refuse = |what: &str| input_err_noloc!("`{body}`'s `atomic {mnemonic}` {what}");
    let failure = match (op, failure_ordering) {
        (AtomicOp::Cmpxchg { .. }, Some(failure)) => Some(failure),
        (AtomicOp::Cmpxchg { .. }, None) => {
            return refuse("has no failure ordering, which no lowering spells");
        }
        (_, Some(_)) => return refuse("carries a failure ordering, which only a cmpxchg takes"),
        (_, None) => None,
    };
    let operation = match (op, address, values, failure, result) {
        (AtomicOp::Load, Some(address), [], None, Some(ty)) => {
            let operation = LoadOp::new(ctx, address, ty).get_operation();
            set_access_ordering(ctx, operation, ordering);
            operation
        }
        (AtomicOp::Store, Some(address), [value], None, None) => {
            let operation = StoreOp::new(ctx, *value, address).get_operation();
            set_access_ordering(ctx, operation, ordering);
            operation
        }
        (AtomicOp::Rmw(bin_op), Some(address), [value], None, Some(ty)) => {
            AtomicRmwOp::new(ctx, bin_op, address, *value, ty, ordering).get_operation()
        }
        (
            AtomicOp::Cmpxchg { weak },
            Some(address),
            [expected, desired],
            Some(failure),
            Some(ty),
        ) => AtomicCmpxchgOp::new(
            ctx,
            address,
            *expected,
            *desired,
            ty,
            (ordering, failure),
            weak,
        )
        .get_operation(),
        (AtomicOp::Fence, None, [], None, None) => FenceOp::new(ctx, ordering).get_operation(),
        _ => return refuse("does not hold the address, values, and result its op names"),
    };
    if let Some(scope) = syncscope {
        set_syncscope(ctx, operation, scope);
    }
    Ok(operation)
}

/// The op retyping `value` to `ty` across `!kgen.scalar<index>`'s storage: `pop.cast_to_builtin`
/// when `to_builtin`, from a `!kgen.simd`, else `pop.cast_from_builtin`.
pub fn builtin_cast(
    ctx: &mut Context,
    value: Value,
    ty: TypeHandle,
    to_builtin: bool,
) -> Ptr<Operation> {
    if to_builtin {
        CastToBuiltinOp::new(ctx, vec![value], ty).get_operation()
    } else {
        CastFromBuiltinOp::new(ctx, vec![value], ty).get_operation()
    }
}

/// The `mojito.body` record of the compile-time parameter `id`.
pub(crate) fn param_id(id: &crate::kgen::param::binder::ParamId) -> PayloadParamId {
    PayloadParamId {
        owner: id.owner.to_string(),
        slot: id.slot as u64,
    }
}

/// Give `held` the attributes and the members of `structure`, which is erased.
fn replace_struct(ctx: &mut Context, held: StructDeclOp, structure: StructDeclOp) {
    let (into, from) = (held.get_operation(), structure.get_operation());
    let attributes = from.deref(ctx).attributes.clone();
    into.deref_mut(ctx).attributes = attributes;
    let (body, members) = (held.get_body(ctx, 0), structure.get_body(ctx, 0));
    let replaced: Vec<_> = body.deref(ctx).iter(ctx).collect();
    for member in replaced {
        Operation::erase(member, ctx);
    }
    let members: Vec<_> = members.deref(ctx).iter(ctx).collect();
    for member in members {
        member.unlink(ctx);
        member.insert_at_back(body, ctx);
    }
    Operation::erase(from, ctx);
}

/// The ops the import legalizes a name of for the module-level op `op`, in
/// its order: `op`, and, for a trait, each of its requirements.
fn declaring_ops(ctx: &Context, op: Ptr<Operation>) -> Vec<Ptr<Operation>> {
    let requirements = if Operation::is_op::<TraitDeclOp>(op, ctx) {
        nested_ops(ctx, op)
    } else {
        Vec::new()
    };
    std::iter::once(op).chain(requirements).collect()
}

/// The name the declaration `op` carries.
fn declared_symbol(ctx: &Context, op: Ptr<Operation>) -> Option<String> {
    op.deref(ctx)
        .attributes
        .get::<StringAttr>(&ATTR_KEY_MOJITO_SYMBOL)
        .map(|symbol| symbol.as_str().to_string())
}

/// A detached copy of `op`.
fn copy(ctx: &mut Context, op: Ptr<Operation>) -> Ptr<Operation> {
    clone_operation(
        op,
        ctx,
        &mut IRRewriter::<DummyListener>::default(),
        &mut IrMapping::new(),
    )
}

/// Place the unlinked declaration `op` at the back of `block`, its symbols
/// legalized by `legalizer`.
fn place_declaration(
    ctx: &mut Context,
    block: Ptr<BasicBlock>,
    legalizer: &mut Legaliser,
    op: Ptr<Operation>,
) {
    for declaring in declaring_ops(ctx, op) {
        let Some(name) = declared_symbol(ctx, declaring) else {
            continue;
        };
        let dynamic = Operation::get_op_dyn(declaring, ctx);
        if let Some(named) = op_cast::<dyn SymbolOpInterface>(dynamic.as_ref()) {
            named.set_symbol_name(ctx, legalizer.legalise(&name));
        }
    }
    op.insert_at_back(block, ctx);
}

/// Declare each of `declarations`' traits, then each of its structs, at
/// the back of `block`.
fn declare_types(
    ctx: &mut Context,
    block: Ptr<BasicBlock>,
    legalizer: &mut Legaliser,
    declarations: &Declarations,
) -> Result<()> {
    for declaration in &declarations.traits {
        let op = import_trait(ctx, legalizer, declaration)?;
        op.get_operation().insert_at_back(block, ctx);
    }
    for declaration in &declarations.structs {
        let op = import_struct(ctx, legalizer, declaration)?;
        op.get_operation().insert_at_back(block, ctx);
    }
    Ok(())
}

/// Place the unlinked struct instance `structure` at the back of `block`, its
/// symbol legalized by `legalizer`.
fn place_struct(
    ctx: &mut Context,
    block: Ptr<BasicBlock>,
    legalizer: &mut Legaliser,
    structure: StructDeclOp,
) -> Result<()> {
    if structure.symbol(ctx).is_none() {
        return input_err_noloc!("a struct instance carries its symbol");
    }
    place_declaration(ctx, block, legalizer, structure.get_operation());
    Ok(())
}

/// The `pop` op computing `op` over `lhs` and `rhs` under `flags`; `None`
/// for an operator no `pop` op computes, or flags on one that takes none.
pub(crate) fn import_pop_binary(
    ctx: &mut Context,
    op: InfixOp,
    lhs: Value,
    rhs: Value,
    result: TypeHandle,
    flags: Option<crate::kgen::constant::Constant>,
) -> Option<Ptr<Operation>> {
    let operands = vec![lhs, rhs];
    macro_rules! pop {
        ($op:ident) => {
            $op::new(ctx, operands, result).get_operation()
        };
    }
    let op = match op {
        InfixOp::Add => pop!(AddOp),
        InfixOp::Sub => pop!(SubOp),
        InfixOp::Mul => pop!(MulOp),
        _ if flags.is_some() => return None,
        InfixOp::Div => pop!(DivOp),
        InfixOp::FloorDiv => pop!(FloorDivOp),
        InfixOp::Shl => pop!(ShlOp),
        InfixOp::Shr => pop!(ShrOp),
        InfixOp::BitAnd => pop!(SimdAndOp),
        InfixOp::BitOr => pop!(SimdOrOp),
        InfixOp::BitXor => pop!(SimdXorOp),
        other => {
            let predicate = PayloadCmpPred::import(infix_predicate(other)?)?;
            CmpOp::compare(ctx, predicate, lhs, rhs, result).get_operation()
        }
    };
    if let Some(flags) = flags {
        set_fastmath(ctx, op, flags);
    }
    Some(op)
}

/// The `index` op computing `op` over `lhs` and `rhs`; `None` for an operator
/// no `index` op here computes.
fn import_index_binary(
    ctx: &mut Context,
    op: InfixOp,
    lhs: Value,
    rhs: Value,
    result: TypeHandle,
) -> Option<Ptr<Operation>> {
    let compare = |predicate| PayloadIndexPred::import(predicate);
    Some(match op {
        InfixOp::Add => IndexAddOp::new(ctx, lhs, rhs, result).get_operation(),
        InfixOp::Sub => IndexSubOp::new(ctx, lhs, rhs, result).get_operation(),
        InfixOp::Mul => IndexMulOp::new(ctx, lhs, rhs, result).get_operation(),
        InfixOp::Div => IndexDivSOp::new(ctx, lhs, rhs, result).get_operation(),
        InfixOp::FloorDiv => IndexFloorDivSOp::new(ctx, lhs, rhs, result).get_operation(),
        InfixOp::BitAnd => IndexAndOp::new(ctx, lhs, rhs, result).get_operation(),
        InfixOp::Shr => IndexShrSOp::new(ctx, lhs, rhs, result).get_operation(),
        other => {
            let predicate = compare(infix_predicate(other)?);
            IndexCmpOp::new(ctx, predicate, lhs, rhs, result).get_operation()
        }
    })
}

/// The compare predicate of the compare operator `op`.
const fn infix_predicate(op: InfixOp) -> Option<CmpPredicate> {
    Some(match op {
        InfixOp::Eq => CmpPredicate::Eq,
        InfixOp::Ne => CmpPredicate::Ne,
        InfixOp::Lt => CmpPredicate::Lt,
        InfixOp::Le => CmpPredicate::Le,
        InfixOp::Gt => CmpPredicate::Gt,
        InfixOp::Ge => CmpPredicate::Ge,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::declaration::{Witness, WitnessTable};
    use crate::named_types;
    use crate::print::canonical_text;
    use crate::registered_context;
    use crate::samples::structure;

    /// A struct told again holds its last fields and conformances alone, and a
    /// function told again is read as its last declaration by a call that comes
    /// after. One the module holds none of is declared.
    #[test]
    fn a_module_told_again_holds_the_last_declarations() {
        let ctx = &mut registered_context();
        let (int, bool) = (named_types::int(ctx), named_types::bool(ctx));
        let storage = |ctx: &Context, name: &str, ty, conforms: &[&str]| {
            let mut declared = structure(ctx, name, [], &[("field", ty)]);
            declared.declaration.witness_tables = (conforms.iter())
                .map(|name| WitnessTable {
                    trait_name: name.to_string(),
                    witnesses: vec![Witness {
                        requirement: "__call__".to_string(),
                        member: "S.__call__".to_string(),
                    }],
                })
                .collect();
            declared
        };
        let function = |ctx: &Context, name: &str, ty| {
            DeclaredFunction::positional(ctx, name, [("x".to_string(), ty)], ty)
        };
        let first = Declarations {
            structs: vec![storage(ctx, "S", int, &["A", "B"])],
            functions: vec![function(ctx, "f", int)],
            ..Declarations::default()
        };
        let last = Declarations {
            structs: vec![storage(ctx, "S", bool, &["C"]), storage(ctx, "T", int, &[])],
            functions: vec![function(ctx, "f", bool), function(ctx, "g", int)],
            ..Declarations::default()
        };

        let told = GeneratorModule::declaring(ctx, &first).expect("it declares");
        let asked = |ctx: &Context, module: &GeneratorModule<'_>| {
            (module.symbols().callee(ctx, "f").expect("it reads"))
                .expect("it is declared")
                .signature
        };
        let before = asked(ctx, &told);
        (told.redeclare(ctx, &last.structs, &last.functions)).expect("it declares");

        let fresh = GeneratorModule::declaring(ctx, &last).expect("it declares");
        assert_ne!(asked(ctx, &told), before);
        assert_eq!(asked(ctx, &told), asked(ctx, &fresh));
        let text = |ctx: &Context, module: &GeneratorModule<'_>| {
            let text = canonical_text(ctx, module.module()).expect("it prints");
            let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
            lines.sort();
            lines
        };
        assert_eq!(text(ctx, &told), text(ctx, &fresh));
    }
}
