//! A package's declaration interfaces: the checker's resolved table rows
//! for each declaration a library module makes, by linked name.
//!
//! The package build's check opens one record per library declaration
//! after it has checked the whole library (`mojito_checked::package`): its
//! residue holds the declaration's rows, and the package's one directory
//! names every table key each holds. An importer's check attaches the
//! records of the modules its link reached instead of registering their
//! declarations from source, and resolves a residue from its bytecode the
//! first time a lookup its own tables miss asks for one of its keys, as
//! upstream's importer resolves a package declaration on first lookup. A
//! residue holds no binding owner, span-keyed fact, syntax identity, or
//! parameter hole: each is one check's or one process's, and encoding a
//! table that holds one fails.

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_checked::ast_type::{SignatureTypes, SpelledArgument, SpelledContract};
use mojito_common::literal::IntLiteral;
use mojito_dialect::declaration::{
    DeclaredFunction, DeclaredStruct, DeclaredTrait, FunctionDeclaration, FunctionTypes,
    ReceiverPassing, StructDeclaration, StructTypes,
};
use mojito_dialect::lit::signature::{FnOriginMetadata, PayloadEnvironment};
pub(super) use mojito_dialect::package_declarations::InterfaceTable as Table;
use mojito_dialect::package_declarations::{
    DeclarationForms, DeclarationRecord, DeclarationRecords, DeclaringModules, LoweredDeclaration,
    PackageDeclarations, PackagedModule,
};
use std::cell::Ref;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

/// A package's declaration records as the check finds them, read through
/// the package's directory, which indexes them by the checker keys they
/// answer; no residue decodes here.
pub struct DeclarationInterfaces {
    package: Arc<PackageDeclarations>,
}

impl std::fmt::Debug for DeclarationInterfaces {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let directory = self.package.directory();
        write!(
            formatter,
            "DeclarationInterfaces({} modules, {} declarations)",
            directory.module_count(),
            directory.declaration_count()
        )
    }
}

impl DeclarationInterfaces {
    /// The declarations of `package`, as the check looks them up.
    pub const fn new(package: Arc<PackageDeclarations>) -> Self {
        Self { package }
    }
}

/// What a package build's check exports of its library.
///
/// Each declaration's rows, which
/// [`Self::records`] encodes as the residue of the declaration's record
/// once its lowering is known, the overload sets its lowered declarations
/// must imply, and the effect summaries its residue holds. The
/// constants its lowered part holds are the check's integer rows, the one
/// fold of each.
pub struct InterfaceExport {
    declarations: BTreeMap<String, (DeclarationInterface, Vec<(Table, String)>)>,
    /// The library's overload sets, as its check scanned them.
    overloads: mojito_symbol::symbol::OverloadSets,
    declaring: DeclaringModules,
    /// The transfer effects of each module-level callable and method whose
    /// body the check summarized, by callable identity.
    transfer_effects: Vec<(String, Vec<TransferEffect>)>,
    /// Their call-through effects, likewise.
    call_through_effects: Vec<(String, Vec<CallThroughEffect>)>,
}

impl std::fmt::Debug for InterfaceExport {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "InterfaceExport({} declarations)",
            self.declarations.len()
        )
    }
}

impl InterfaceExport {
    /// The package's declaration records, under the module table `modules`
    /// the build's link recorded: `structs`, `functions`, and
    /// `traits`, the library's lowered declarations, and the check's
    /// constants and effect summaries, each in the record of the
    /// declaration it belongs to, beside that declaration's residue, which
    /// leaves out what its lowered declarations say.
    ///
    /// The rows hold nodes of `ctx`, the library's check's, and encode them
    /// inside the package's section
    /// ([`mojito_dialect::bytecode::encoding`]).
    ///
    /// # Errors
    ///
    /// A lowered declaration, constant, or summary no library declaration
    /// owns, lowered declarations whose overload sets differ from the
    /// check's, a struct, method, or function whose lowered declaration
    /// says other than the check's rows, or a residue that does not
    /// encode.
    pub fn records(
        self,
        ctx: &Context,
        modules: Vec<PackagedModule>,
        structs: Vec<DeclaredStruct>,
        functions: Vec<DeclaredFunction>,
        traits: Vec<DeclaredTrait>,
    ) -> Result<DeclarationRecords, String> {
        if let Some(name) =
            mojito_dialect::declaration::declared_overloads(&functions, &structs, &traits)
                .differing_name(&self.overloads)
        {
            return Err(format!(
                "the library's lowered declarations say other than its check of the overloads of `{name}`"
            ));
        }
        let constants = self.checked_constants();
        let mut records = DeclarationRecords {
            modules,
            declaring: self.declaring,
            ..DeclarationRecords::default()
        };
        let mut unplaced: Vec<String> = structs
            .into_iter()
            .filter_map(|declared| records.place_struct(ctx, declared).err())
            .collect();
        unplaced.extend(
            functions
                .into_iter()
                .filter_map(|declared| records.place_function(ctx, declared).err()),
        );
        unplaced.extend(
            traits
                .into_iter()
                .filter_map(|declared| records.place_trait(ctx, declared).err()),
        );
        unplaced.extend(
            constants
                .into_iter()
                .filter_map(|(name, value)| records.place_constant(&name, value).err()),
        );
        // An effect summary names its function by its index in the record,
        // so every function is placed first.
        let mut declarations = self.declarations;
        for (callable, effects) in self.transfer_effects {
            match records.function_index(&callable) {
                Ok((declaration, function)) => {
                    let (interface, _) = declarations.entry(declaration).or_default();
                    interface.transfer_effects.push((function, effects));
                }
                Err(error) => unplaced.push(error),
            }
        }
        for (callable, effects) in self.call_through_effects {
            match records.function_index(&callable) {
                Ok((declaration, function)) => {
                    let (interface, _) = declarations.entry(declaration).or_default();
                    interface.call_through_effects.push((function, effects));
                }
                Err(error) => unplaced.push(error),
            }
        }
        if !unplaced.is_empty() {
            return Err(unplaced.join("; "));
        }
        for (name, (mut interface, mut keys)) in declarations {
            interface.sort();
            keys.sort();
            keys.dedup();
            let mut methods: Vec<String> = interface
                .structs
                .iter()
                .flat_map(|(_, info)| info.methods.keys().cloned())
                .collect();
            methods.sort();
            methods.dedup();
            let module = records
                .declaring
                .module(&name)
                .ok_or_else(|| format!("`{name}` has no module record"))?
                .to_string();
            let record =
                records
                    .declarations
                    .entry(name.clone())
                    .or_insert_with(|| DeclarationRecord {
                        module,
                        ..DeclarationRecord::default()
                    });
            record.lowered.name.clone_from(&name);
            interface.project(ctx, Lowered::of(record))?;
            interface.refuse_unrestorable(&name, &keys, &record.lowered)?;
            record.residue = postcard::to_stdvec(&interface).map_err(|error| {
                format!("the interface of `{name}` cannot be exported: {error}")
            })?;
            record.keys = keys;
            record.methods = methods;
        }
        Ok(records)
    }

    /// Every library integer constant as the check folded it, sorted.
    fn checked_constants(&self) -> Vec<(String, IntLiteral)> {
        self.declarations
            .values()
            .flat_map(|(interface, _)| &interface.comptimes)
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect::<BTreeMap<_, _>>()
            .into_iter()
            .collect()
    }
}

/// The declaration interfaces of the package modules a compilation's link
/// reached, attached to every checker pass, whose struct names the
/// elaborator reads too.
///
/// A declaration's record decodes the first time a lookup asks for one of
/// its keys, once per compilation, since the expressions it holds are
/// stamped with the path its importer reached the module by.
#[derive(Clone)]
pub struct InstalledInterfaces<'c> {
    installed: Arc<Installed>,
    /// The context a record's types are read into, the compile's one: the
    /// rows a record decodes to hold handles of its nodes.
    ctx: &'c Context,
}

impl std::fmt::Debug for InstalledInterfaces<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "InstalledInterfaces({} modules)",
            self.installed.reached_order.len()
        )
    }
}

impl<'c> InstalledInterfaces<'c> {
    /// The interfaces of `modules`, positions in the package's module table
    /// in the order the link reached them, from `package`. Nothing decodes
    /// here: a declaration's record decodes the first time a lookup names
    /// one of its keys, its types into `ctx`, which holds a table of the
    /// package's section by then.
    pub fn reaching(
        ctx: &'c Context,
        package: &Arc<DeclarationInterfaces>,
        modules: impl IntoIterator<Item = u32>,
    ) -> Self {
        let directory = package.package.directory();
        let count = directory.module_count();
        let mut reached = vec![false; count];
        let mut reached_order = Vec::new();
        let mut binding_bases = vec![None; count];
        let mut binding_count = 0u32;
        for module in modules {
            if reached.get(module as usize).is_none_or(|reached| *reached) {
                continue;
            }
            reached[module as usize] = true;
            reached_order.push(module);
            binding_bases[module as usize] = Some(binding_count);
            binding_count += directory.binding_count(module as usize) as u32;
        }
        let decoded = (0..directory.declaration_count())
            .map(|_| OnceLock::new())
            .collect();
        Self {
            installed: Arc::new(Installed {
                package: Arc::clone(package),
                reached: reached.into(),
                reached_order,
                binding_bases,
                binding_count,
                decoded,
                failures: Mutex::new(Vec::new()),
                reached_failures: mojito_dialect::package_declarations::ReachedFailures::default(),
            }),
            ctx,
        }
    }

    /// The context a record's types are read into.
    pub const fn ctx(&self) -> &'c Context {
        self.ctx
    }

    /// Whether a reached module declares struct `name`, decoding nothing.
    pub fn declares_struct(&self, name: &str) -> bool {
        self.has_key(Table::Structs, name)
    }

    /// The type the reached module's zero-parameter type alias `name`
    /// names, read off the check's `Aliases` row, decoding its
    /// declaration's record on first use.
    pub fn type_alias(&self, name: &str) -> Option<TypeHandle> {
        let aliases = &self.declaration(Table::Aliases, name)?.aliases;
        let position = aliases
            .binary_search_by(|(alias, _)| alias.as_str().cmp(name))
            .ok()?;
        let alias = &aliases[position].1;
        match &alias.body {
            AliasBody::Type(ty) if alias.params.is_empty(self.ctx) => Some(ty.0),
            _ => None,
        }
    }

    /// The struct whose generator the reached module's alias `name` names
    /// unapplied (`comptime StringSlice = StringSpan`), decoding its
    /// declaration's record on first use.
    pub fn generator_alias(&self, name: &str) -> Option<&str> {
        let aliases = &self.declaration(Table::Aliases, name)?.aliases;
        let position = aliases
            .binary_search_by(|(alias, _)| alias.as_str().cmp(name))
            .ok()?;
        aliases[position].1.generator.as_deref()
    }

    /// The struct and bracket arguments the reached module's alias `name`
    /// applies, its own parameters spelled as the `_` holes they leave
    /// unbound: `comptime Scalar = SIMD[_, length=1]`, which its check
    /// holds as a generator over `dtype`, is `SIMD[_, length=1]`. A
    /// keyword argument naming a binder whose default is the struct's own
    /// for that keyword is omitted, since a use the binder is not supplied
    /// to binds the default (`ImmPointer[Int, _]` is `Pointer[Int, _]`).
    /// Decodes its declaration's record on first use.
    pub fn alias_application(
        &self,
        name: &str,
    ) -> Option<(String, Vec<mojito_ast::ast::ParamArg>)> {
        let aliases = &self.declaration(Table::Aliases, name)?.aliases;
        let position = aliases
            .binary_search_by(|(alias, _)| alias.as_str().cmp(name))
            .ok()?;
        let alias = &aliases[position].1;
        let (name, args) = alias.value.bracket_application()?;
        let struct_params = self
            .declaration(Table::Structs, name)
            .and_then(|declaration| {
                declaration
                    .structs
                    .iter()
                    .find(|(struct_name, _)| struct_name == name)
            })
            .map(|(_, info)| info.params.generator(self.ctx));
        let struct_params = (struct_params.as_deref())
            .map_or_default(|params| DeclaredParams::new(self.ctx, params));
        let params = alias.params.generator(self.ctx);
        let params = DeclaredParams::new(self.ctx, &params);
        let defaulted_as_struct = |argument: &mojito_ast::ast::ParamArg| {
            let mojito_ast::ast::ParamArg::Named {
                name: keyword,
                value,
            } = argument
            else {
                return false;
            };
            let mojito_ast::ast::ParamArg::Value(Expr {
                kind: ExprKind::Identifier(binder),
                ..
            }) = value.as_ref()
            else {
                return false;
            };
            let alias_default = value_default(&params, binder);
            alias_default.is_some() && alias_default == value_default(&struct_params, keyword)
        };
        let binders: Vec<&str> = (params.params().iter())
            .map(|param| param.pog.name.as_str())
            .collect();
        let args = args
            .iter()
            .filter(|argument| !defaulted_as_struct(argument))
            .map(|argument| alias_binder_hole(argument, &binders))
            .collect();
        Some((name.to_string(), args))
    }

    /// The parents the reached trait `name` declares, decoding its
    /// declaration's record on first use.
    pub fn trait_parents(&self, name: &str) -> Option<&[String]> {
        self.declaration(Table::Traits, name)?
            .traits
            .iter()
            .find(|(trait_name, _)| trait_name == name)
            .map(|(_, info)| info.refines.as_slice())
    }

    /// The compile-time parameters the reached struct `name` declares, as
    /// its check resolved them, decoding its declaration's record on first
    /// use.
    pub fn struct_parameters(&self, name: &str) -> Option<Ref<'c, GeneratorType>> {
        let (_, info) = self
            .declaration(Table::Structs, name)?
            .structs
            .iter()
            .find(|(struct_name, _)| struct_name == name)?;
        Some(info.params.generator(self.ctx))
    }

    /// Whether the reached module alias `name` declares compile-time
    /// parameters ([`Self::parametric_alias_parameters`]).
    pub fn is_parametric_alias(&self, name: &str) -> bool {
        (self.alias_params(name)).is_some_and(|params| !params.is_empty(self.ctx))
    }

    /// The compile-time parameters the reached module alias `name`
    /// declares, as its check resolved them (`comptime ImmPointer[T:
    /// AnyType, …] = …`); `None` for an alias without parameters. Decodes
    /// its declaration's record on first use.
    pub fn parametric_alias_parameters(&self, name: &str) -> Option<Ref<'c, GeneratorType>> {
        let params = (self.alias_params(name)).filter(|params| !params.is_empty(self.ctx))?;
        Some(params.generator(self.ctx))
    }

    /// The parameter list of the reached module alias `name`.
    fn alias_params(&self, name: &str) -> Option<&TableParams> {
        let aliases = &self.declaration(Table::Aliases, name)?.aliases;
        let position = aliases
            .binary_search_by(|(alias, _)| alias.as_str().cmp(name))
            .ok()?;
        Some(&aliases[position].1.params)
    }

    /// The reached part of the package, whose declarations answer a name
    /// the program's own overload sets miss.
    pub fn package_scope(&self) -> mojito_checked::package::PackageScope {
        mojito_checked::package::PackageScope::new(
            Arc::clone(&self.installed.package.package),
            Arc::clone(&self.installed.reached),
            self.installed.reached_failures.clone(),
        )
    }

    /// How many declaration records have decoded.
    pub fn decoded(&self) -> usize {
        self.installed
            .decoded
            .iter()
            .filter(|record| record.get().is_some())
            .count()
    }

    /// Why each declaration record a lookup asked for, here or through
    /// [`Self::package_scope`], and that did not decode failed.
    pub fn failures(&self) -> Vec<String> {
        let mut failures = self
            .installed
            .failures
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        failures.extend(
            self.installed
                .reached_failures
                .messages(&self.installed.package.package),
        );
        failures
    }

    /// The record of the declaration `table`'s `key` belongs to, decoded on
    /// first use; `None` when no reached module declares the key, or its
    /// record does not decode (a failure [`Self::failures`] reports).
    pub(super) fn declaration(&self, table: Table, key: &str) -> Option<&DeclarationInterface> {
        self.decoded_at(self.position(table, key)?)
    }

    /// The record of the declaration at `position` of the package's
    /// directory, decoded on first use; `None` for one that does not decode
    /// (a failure [`Self::failures`] reports).
    fn decoded_at(&self, position: usize) -> Option<&DeclarationInterface> {
        self.installed.decoded[position]
            .get_or_init(|| {
                let package = &self.installed.package.package;
                let directory = package.directory();
                let entry = directory.declaration(position)?;
                let path = directory.module(entry.module as usize)?.path;
                let decode = || {
                    package.decoding(|| {
                        mojito_ast::ast::decoding_from(path, || {
                            postcard::from_bytes::<DeclarationInterface>(package.residue(position))
                        })
                    })
                };
                package
                    .dialect_types()
                    .ok_or_else(|| "its package holds no section of dialect types".to_string())
                    .and_then(|section| {
                        mojito_dialect::bytecode::decoding(self.ctx, section, decode)
                            .map_err(|error| error.to_string())
                    })
                    .and_then(|mut record| {
                        let lowered = package
                            .lowered(position)
                            .ok_or_else(|| "its lowered declarations do not decode".to_string())?;
                        let keys: Vec<_> = directory.declaration_keys(position).collect();
                        let forms = package.forms_at(self.ctx, position)?;
                        let lowered = Lowered {
                            declarations: lowered,
                            forms: &forms,
                        };
                        record.join(self.ctx, &keys, lowered)?;
                        Ok(Box::new(record))
                    })
                    .map_err(|error| {
                        self.installed
                            .failures
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .push(format!(
                                "the interface of `{}` does not decode: {error}",
                                entry.name
                            ));
                    })
                    .ok()
            })
            .as_deref()
    }

    /// The transfer effects the package recorded for its callable `name`,
    /// decoding the record of the declaration owning it.
    pub(super) fn transfer_effects(&self, name: &str) -> Option<&[TransferEffect]> {
        self.summary(name, |record| &record.transfer_effects)
    }

    /// The call-through effects the package recorded for its callable
    /// `name`.
    pub(super) fn call_through_effects(&self, name: &str) -> Option<&[CallThroughEffect]> {
        self.summary(name, |record| &record.call_through_effects)
    }

    /// The lowered declaration of the package callable `symbol`, decoding
    /// the lowered part of the declaration owning it.
    pub(super) fn function_declaration(&self, symbol: &str) -> Option<&FunctionDeclaration> {
        lowered_function(self.lowered_owning(symbol)?, symbol)
    }

    /// The types [`Self::function_declaration`]'s signature holds.
    pub(super) fn function_types(&self, symbol: &str) -> Option<FunctionTypes> {
        let package = &self.installed.package.package;
        package
            .function_types(self.ctx, symbol)
            .unwrap_or_else(|error| {
                self.installed
                    .failures
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(error);
                None
            })
    }

    /// The symbols of the package callables a compile-time call spelling
    /// `family` may apply: the overloads of the function or method
    /// `family` (`f`, `S.f`), or of the struct `family`'s initializer.
    pub(super) fn family_symbols(&self, family: &str) -> Vec<String> {
        let initializer = format!("{family}.__init__");
        self.lowered_owning(family)
            .into_iter()
            .flat_map(|lowered| &lowered.functions)
            .map(|function| function.lowered_name.as_str())
            .filter(|symbol| {
                let base = comptime_validation::overload_base(symbol);
                base == family || base == initializer
            })
            .map(str::to_string)
            .collect()
    }

    /// The lowered part of the declaration owning `name`, noting a record
    /// that does not decode.
    fn lowered_owning(&self, name: &str) -> Option<&LoweredDeclaration> {
        let package = &self.installed.package.package;
        let lowered = package.lowered_owning(name);
        if lowered.is_none() {
            self.installed
                .reached_failures
                .note(package, package.owning(name));
        }
        lowered
    }

    /// The effects the package recorded for its callable `name` in the
    /// column `summaries` of the declaration owning it.
    fn summary<E>(
        &self,
        name: &str,
        summaries: impl Fn(&DeclarationInterface) -> &Vec<(u32, Vec<E>)>,
    ) -> Option<&[E]> {
        let function = self.lowered_owning(name)?.function_index(name)?;
        let position = self.installed.package.package.owning(name)?;
        summary_at(summaries(self.decoded_at(position)?), function)
    }

    /// The dotted name of the reached module declaring `table`'s `key`
    /// (`std.builtin.comparable`), decoding nothing.
    pub(super) fn declaring_module(&self, table: Table, key: &str) -> Option<&str> {
        let directory = self.installed.package.package.directory();
        let entry = directory.declaration(self.position(table, key)?)?;
        Some(directory.module(entry.module as usize)?.name)
    }

    /// Whether a reached module's declaration holds `table`'s `key`,
    /// decoding nothing.
    pub(super) fn has_key(&self, table: Table, key: &str) -> bool {
        self.position(table, key).is_some()
    }

    /// Every key of `table` a reached module's declaration holds, decoding
    /// nothing.
    pub(super) fn keys(&self, table: Table) -> impl Iterator<Item = &str> {
        self.installed
            .package
            .package
            .directory()
            .table_keys(table)
            .filter(|(_, position)| self.reached_declaration(*position))
            .map(|(key, _)| key)
    }

    /// The struct keys of every reached declaration whose struct declares
    /// `method`, decoding nothing.
    pub(super) fn structs_declaring<'a>(
        &'a self,
        method: &'a str,
    ) -> impl Iterator<Item = &'a str> + 'a {
        let directory = self.installed.package.package.directory();
        directory
            .methods_declaring(method)
            .filter(|position| self.reached_declaration(*position))
            .flat_map(|position| directory.declaration_keys(position as usize))
            .filter(|(table, _)| *table == Table::Structs)
            .map(|(_, key)| key)
    }

    /// The module binding `name` and its ordinal among the reached
    /// modules' bindings: by module in the order the link reached them,
    /// then by name.
    pub(super) fn binding(&self, name: &str) -> Option<(u32, &ModuleBinding)> {
        let directory = self.installed.package.package.directory();
        let declaration = directory.key_declaration(Table::Bindings, name)?;
        let module = directory.declaration(declaration as usize)?.module as usize;
        let position = directory.binding_position(module, name)? as u32;
        let base = self
            .installed
            .binding_bases
            .get(module)
            .copied()
            .flatten()?;
        let bindings = &self.declaration(Table::Bindings, name)?.bindings;
        let found = bindings
            .binary_search_by(|binding| binding.name.as_str().cmp(name))
            .ok()?;
        Some((base + position, &bindings[found]))
    }

    /// The name of the module binding numbered `ordinal`.
    pub(super) fn binding_name(&self, ordinal: u32) -> Option<&str> {
        self.installed.reached_order.iter().find_map(|module| {
            let base = self.installed.binding_bases[*module as usize]?;
            self.installed
                .package
                .package
                .directory()
                .binding(*module as usize, ordinal.checked_sub(base)? as usize)
        })
    }

    /// How many module bindings the reached modules make.
    pub(super) fn binding_count(&self) -> u32 {
        self.installed.binding_count
    }

    fn position(&self, table: Table, key: &str) -> Option<usize> {
        let position = self
            .installed
            .package
            .package
            .directory()
            .key_declaration(table, key)?;
        self.reached_declaration(position)
            .then_some(position as usize)
    }

    fn reached_declaration(&self, position: u32) -> bool {
        self.installed
            .package
            .package
            .directory()
            .declaration(position as usize)
            .and_then(|entry| self.installed.reached.get(entry.module as usize).copied())
            .unwrap_or(false)
    }
}

/// One library declaration's rows of the checker's tables, as the build's
/// check resolved them.
///
/// Every table is sorted by key; a name-set table (`declared_structs` and
/// the like) is only keys in the directory. Encoded, it is its record's
/// residue: a fact the record's lowered part says is left out
/// ([`Self::project`]) — a projected struct's or function's declared facts,
/// and a module integer constant's value, which only its lowered part
/// holds — and so is every key and projected name, which the
/// directory's key span for the declaration holds once; both are restored
/// when the residue decodes ([`Self::join`]).
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct DeclarationInterface {
    #[serde(with = "keyless")]
    structs: Vec<(String, StructInfo)>,
    #[serde(with = "keyless")]
    traits: Vec<(String, TraitInfo)>,
    #[serde(with = "keyless")]
    aliases: Vec<(String, ComptimeAlias)>,
    #[serde(with = "keyless")]
    comptimes: Vec<(String, mojito_common::literal::IntLiteral)>,
    #[serde(with = "keyless")]
    comptime_literals: Vec<(String, Expr)>,
    #[serde(with = "keyless")]
    module_values: Vec<(String, TableParam)>,
    #[serde(with = "keyless")]
    comptime_applied: Vec<(String, TableParam)>,
    #[serde(with = "keyless")]
    folded_builtins: Vec<(String, comptime_validation::FoldedBuiltin)>,
    #[serde(with = "keyless")]
    def_results: Vec<(String, Expr)>,
    #[serde(with = "keyless")]
    collector_names: Vec<(String, String)>,
    /// The explicit-destruction obligation of a struct whose self-type is
    /// not `Deinitable`; a projected struct's is its lowered declaration's.
    #[serde(with = "keyless")]
    explicit_destroy: Vec<(String, mojito_dialect::declaration::ExplicitDestroyInfo)>,
    /// The declaration's module-scope bindings: a `def`, its overloads
    /// merged, or a module constant.
    bindings: Vec<ModuleBinding>,
    /// Its module-scope compile-time facts, as the scope-0 entries of the
    /// checker's per-scope tables.
    #[serde(with = "keyless")]
    comptime_dtypes: Vec<(String, TableParam)>,
    #[serde(with = "keyless")]
    comptime_parameters: Vec<(String, (usize, TableParam))>,
    #[serde(with = "keyless")]
    comptime_values: Vec<(String, Expr)>,
    #[serde(with = "keyless")]
    origin_values: Vec<(String, OriginValueDecl)>,
    /// The structs whose declared parameters, fields, and
    /// explicit-destruction facts the record leaves to their lowered
    /// declarations, sorted by name.
    projected_structs: Vec<ProjectedStruct>,
    /// The module-scope `def`s whose type the record leaves to their
    /// lowered declarations, sorted by name.
    projected_bindings: Vec<ProjectedBinding>,
    /// The transfer effects the library's bodies record for each callable it
    /// declares, by its function's index in the lowered part, sorted.
    transfer_effects: Vec<(u32, Vec<TransferEffect>)>,
    /// The call-through effects of each callable it declares, likewise.
    call_through_effects: Vec<(u32, Vec<CallThroughEffect>)>,
}

/// What a module `def`'s type says that its lowered declaration does not.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct ProjectedBinding {
    /// Restored from the declaration's bindings that have a lowered
    /// function of their name.
    #[serde(skip)]
    name: String,
    /// Whether the type is a generic function's.
    generic: bool,
}

/// A struct whose row leaves its declared facts to its lowered declaration.
#[derive(serde::Serialize, serde::Deserialize)]
struct ProjectedStruct {
    /// Restored from the declaration's structs that have a lowered
    /// declaration.
    #[serde(skip)]
    name: String,
    /// When a function lowers each of its methods, every method's residue,
    /// by method name, each method's overloads in the row's order; its row
    /// then holds no method, each signature being its function's
    /// declaration and the residue.
    methods: Option<Vec<MethodResidue>>,
}

/// What a method's signature says that its lowered declaration does not.
///
/// It names its method by its function's index in the record, whose
/// lowered name spells the method's name and overload qualifier.
#[derive(serde::Serialize, serde::Deserialize)]
struct MethodResidue {
    function: u32,
    variadic_name: Option<String>,
    refined_self: Option<AstType>,
    custom_self: Option<AstType>,
    view_return_interior: Vec<String>,
    view_return: Vec<ViewReturnOrigin>,
    default_solves: Vec<Option<AstType>>,
    implicit: bool,
    synthesized_default: bool,
    #[serde(with = "mojito_dialect::bytecode::recorded")]
    accesses: AccessContract,
    generated: bool,
}

/// One name bound at module scope.
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct ModuleBinding {
    /// Restored from the directory's key span for its declaration.
    #[serde(skip)]
    pub(super) name: String,
    pub(super) value: scopes::ScopeValue,
    pub(super) mutable: bool,
    /// One entry per overload declaration, as `callable_origin_scopes` keeps.
    pub(super) callable_origins: Option<Vec<CallableOriginSignature>>,
    /// Whether it is a module `comptime` binding a compile-time expression
    /// may read (`comptime_binding_owners`).
    pub(super) comptime: bool,
    /// Whether it is a compile-time binding (`compile_time_bindings`).
    pub(super) compile_time: bool,
}

impl<'c> Checker<'c> {
    /// The interface of every library declaration `program` makes, from
    /// this checker's tables after it checked `program` whole.
    ///
    /// # Errors
    ///
    /// A module-scope fact the interface cannot carry, a name two modules
    /// declare, or a table that holds a binding owner or a hole, naming it.
    pub(super) fn export_interfaces(&self, program: &[Stmt]) -> Result<InterfaceExport, String> {
        let modules = DeclaringModules::of(program)?;
        let builtin = Checker::new(self.ctx);
        let mut declarations: BTreeMap<String, (DeclarationInterface, Vec<(Table, String)>)> =
            BTreeMap::new();
        let mut unplaced = Vec::new();
        // The declaration `name` belongs to; a name no library module
        // declares is a fresh checker's own, or reported.
        // A closure's storage struct is nested in the body declaring the
        // closure, which no interface carries.
        let mut place = |name: &str, builtin_has: bool| -> Option<String> {
            if mojito_symbol::symbol::is_closure_storage_name(name) {
                return None;
            }
            let declaration = modules.declaration_of(name);
            if declaration.is_none() && !builtin_has {
                unplaced.push(name.to_string());
            }
            declaration.map(str::to_string)
        };
        macro_rules! export_map {
            ($source:expr, $builtin:expr, $table:expr, $field:ident) => {
                export_map!($source, $builtin, $table, $field, Clone::clone)
            };
            ($source:expr, $builtin:expr, $table:expr, $field:ident, $row:expr) => {
                for (name, value) in $source.iter() {
                    if let Some(declaration) = place(name, $builtin.contains_key(name)) {
                        let (record, keys) = declarations.entry(declaration).or_default();
                        record.$field.push((name.clone(), $row(value)));
                        keys.push(($table, name.clone()));
                    }
                }
            };
        }
        macro_rules! export_set {
            ($source:expr, $builtin:expr, $table:expr) => {
                for name in $source.iter() {
                    if let Some(declaration) = place(name, $builtin.contains(name)) {
                        declarations
                            .entry(declaration)
                            .or_default()
                            .1
                            .push(($table, name.to_string()));
                    }
                }
            };
        }
        macro_rules! export_module_scope {
            ($source:expr, $builtin:expr, $table:expr, $field:ident, $row:expr) => {
                let source = module_scope(&$source);
                let builtin_scope = module_scope(&$builtin);
                export_map!(source, builtin_scope, $table, $field, $row);
            };
        }
        export_map!(self.structs, builtin.structs, Table::Structs, structs);
        export_map!(self.traits, builtin.traits, Table::Traits, traits);
        export_map!(
            self.comptime_aliases,
            builtin.comptime_aliases,
            Table::Aliases,
            aliases
        );
        export_map!(
            self.comptimes,
            builtin.comptimes,
            Table::Comptimes,
            comptimes
        );
        export_map!(
            self.comptime_literals,
            builtin.comptime_literals,
            Table::ComptimeLiterals,
            comptime_literals
        );
        export_map!(
            self.module_values,
            builtin.module_values,
            Table::ModuleValues,
            module_values
        );
        export_map!(
            self.origin_values,
            builtin.origin_values,
            Table::OriginValues,
            origin_values
        );
        export_map!(
            self.comptime_applied,
            builtin.comptime_applied,
            Table::ComptimeApplied,
            comptime_applied
        );
        let folded_builtins: BTreeMap<String, comptime_validation::FoldedBuiltin> = self
            .applicable_functions
            .own()
            .values()
            .flatten()
            .filter_map(comptime_validation::ApplicableFunction::packaged)
            .collect();
        export_map!(
            folded_builtins,
            BTreeMap::<String, comptime_validation::FoldedBuiltin>::new(),
            Table::FoldedBuiltins,
            folded_builtins
        );
        export_map!(
            self.module_def_results,
            builtin.module_def_results,
            Table::DefResults,
            def_results
        );
        export_map!(
            self.collector_names,
            builtin.collector_names,
            Table::CollectorNames,
            collector_names
        );
        export_map!(
            super::explicit_destroy_types(self),
            builtin.structs,
            Table::ExplicitDestroy,
            explicit_destroy
        );
        export_set!(
            self.declared_structs,
            builtin.declared_structs,
            Table::DeclaredStructs
        );
        export_module_scope!(
            self.comptime_dtypes,
            builtin.comptime_dtypes,
            Table::ComptimeDtypes,
            comptime_dtypes,
            |dtype: &ParamKey| TableParam::from(*dtype)
        );
        export_module_scope!(
            self.local_comptime_parameters,
            builtin.local_comptime_parameters,
            Table::ComptimeParameters,
            comptime_parameters,
            |(level, applied): &(usize, ParamKey)| (*level, TableParam::from(*applied))
        );
        export_module_scope!(
            self.local_comptime_values,
            builtin.local_comptime_values,
            Table::ComptimeValues,
            comptime_values,
            Clone::clone
        );
        let scope = module_scope(&self.scopes);
        let mutable = module_scope(&self.mutable_scopes);
        let owners = module_scope(&self.owner_scopes);
        let origins = module_scope(&self.callable_origin_scopes);
        let compile_time = self
            .compile_time_bindings
            .first()
            .cloned()
            .unwrap_or_default();
        let builtin_scope = module_scope(&builtin.scopes);
        for (name, value) in &scope {
            if let Some(declaration) = place(name, builtin_scope.contains_key(name)) {
                let (record, keys) = declarations.entry(declaration).or_default();
                record.bindings.push(ModuleBinding {
                    name: name.clone(),
                    value: value.clone(),
                    mutable: mutable.get(name).copied().unwrap_or(false),
                    callable_origins: origins.get(name).cloned(),
                    comptime: owners
                        .get(name)
                        .is_some_and(|owner| self.comptime_binding_owners.contains(owner)),
                    compile_time: compile_time.contains(name),
                });
                keys.push((Table::Bindings, name.clone()));
            }
        }
        let overloads = self.overload_sets.own().clone();
        self.refuse_uncarried(&modules)?;
        refuse_unplaced(unplaced)?;
        let callables = self.top_level_callables.borrow();
        let transfer_effects = summarized(&self.transfer_effects.borrow(), &callables);
        let call_through_effects = summarized(&self.call_through_effects.borrow(), &callables);
        Ok(InterfaceExport {
            declarations,
            overloads,
            declaring: modules,
            transfer_effects,
            call_through_effects,
        })
    }

    /// Resolve every table lookup the program's own declarations miss from
    /// `installed`, and bind the reached modules' bindings below the module
    /// scope, with a block of owners reserved for them in their install
    /// order. Nothing is copied in: a module-scope compile-time fact, and a
    /// name the program's own overload sets miss, are answered from the
    /// package declaration owning the name.
    ///
    /// # Errors
    ///
    /// The checker's binding identities run out.
    pub(super) fn attach_interfaces(
        &mut self,
        installed: &InstalledInterfaces<'c>,
    ) -> Result<(), TypeError> {
        self.structs
            .attach(installed, Table::Structs, |record| &record.structs);
        self.traits
            .attach(installed, Table::Traits, |record| &record.traits);
        self.comptime_aliases
            .attach(installed, Table::Aliases, |record| &record.aliases);
        self.comptimes
            .attach(installed, Table::Comptimes, |record| &record.comptimes);
        self.comptime_literals
            .attach(installed, Table::ComptimeLiterals, |record| {
                &record.comptime_literals
            });
        self.module_values
            .attach(installed, Table::ModuleValues, |record| {
                &record.module_values
            });
        self.origin_values
            .attach(installed, Table::OriginValues, |record| {
                &record.origin_values
            });
        self.comptime_applied
            .attach(installed, Table::ComptimeApplied, |record| {
                &record.comptime_applied
            });
        self.folded_builtins
            .attach(installed, Table::FoldedBuiltins, |record| {
                &record.folded_builtins
            });
        self.module_def_results
            .attach(installed, Table::DefResults, |record| &record.def_results);
        self.collector_names
            .attach(installed, Table::CollectorNames, |record| {
                &record.collector_names
            });
        self.declared_structs
            .attach(installed, Table::DeclaredStructs);
        self.overload_sets = Arc::new(mojito_checked::package::ProgramOverloads::importing(Some(
            installed.package_scope(),
        )));
        self.program_constants = Arc::new(mojito_checked::package::ProgramConstants::importing(
            Some(installed.package_scope()),
        ));
        let base = self.reserve_owners(installed.binding_count())?;
        self.installed = Some((installed.clone(), base));
        Ok(())
    }

    /// Every struct declaring `method`: the own ones, and each installed one
    /// whose record the directory says declares it.
    pub(super) fn structs_declaring<'a>(
        &'a self,
        method: &'a str,
    ) -> impl Iterator<Item = (&'a String, &'a StructInfo)> {
        self.structs
            .iter_selected(|installed| installed.structs_declaring(method))
            .filter(move |(_, info)| info.methods.contains_key(method))
    }

    /// The dtype the installed module `comptime` binding `name` holds.
    pub(super) fn installed_comptime_dtype(&self, name: &str) -> Option<ParamKey> {
        self.installed_fact(Table::ComptimeDtypes, name, |record| {
            &record.comptime_dtypes
        })
        .map(|dtype| dtype.key())
    }

    /// The application an installed module constant the check lifted
    /// denotes, beside its scope level.
    pub(super) fn installed_comptime_parameter(&self, name: &str) -> Option<(usize, ParamKey)> {
        self.installed_fact(Table::ComptimeParameters, name, |record| {
            &record.comptime_parameters
        })
        .map(|(level, applied)| (*level, applied.key()))
    }

    /// The defining expression of an installed module compile-time value.
    pub(super) fn installed_comptime_value(&self, name: &str) -> Option<&Expr> {
        self.installed_fact(Table::ComptimeValues, name, |record| {
            &record.comptime_values
        })
    }

    /// Whether an installed module holds `table`'s `name`, decoding
    /// nothing.
    pub(super) fn installs(&self, table: Table, name: &str) -> bool {
        self.installed
            .as_ref()
            .is_some_and(|(installed, _)| installed.has_key(table, name))
    }

    /// Whether any installed module holds a key of `table`, decoding
    /// nothing.
    pub(super) fn installs_any(&self, table: Table) -> bool {
        self.installed
            .as_ref()
            .is_some_and(|(installed, _)| installed.keys(table).next().is_some())
    }

    /// The explicit-destruction obligations `own` gives the program's own
    /// structs, over the installed structs' as the package build's check
    /// resolved them.
    pub(super) fn explicit_destroy_table(
        &self,
        own: HashMap<String, mojito_dialect::declaration::ExplicitDestroyInfo>,
    ) -> DeclarationTable<'c, mojito_dialect::declaration::ExplicitDestroyInfo> {
        let mut table = DeclarationTable::default();
        table.extend(own);
        if let Some((installed, _)) = &self.installed {
            table.attach(installed, Table::ExplicitDestroy, |record| {
                &record.explicit_destroy
            });
        }
        table
    }
    /// The module-scope fact `table` holds for `name` in the installed
    /// declaration owning it, decoded on first lookup.
    fn installed_fact<V>(
        &self,
        table: Table,
        name: &str,
        select: impl FnOnce(&DeclarationInterface) -> &Vec<(String, V)>,
    ) -> Option<&V> {
        let (installed, _) = self.installed.as_ref()?;
        let entries = select(installed.declaration(table, name)?);
        entries
            .binary_search_by(|(entry, _)| entry.as_str().cmp(name))
            .ok()
            .map(|position| &entries[position].1)
    }

    /// Refuse a module-scope fact of a library declaration no interface
    /// carries.
    fn refuse_uncarried(&self, modules: &DeclaringModules) -> Result<(), String> {
        let uncarried = [
            (
                "aggregate origins",
                scope_names(&self.aggregate_origin_scopes),
            ),
            (
                "field origins",
                scope_names(&self.aggregate_field_origin_scopes),
            ),
            (
                "storage origin demands",
                scope_names(&self.storage_origin_demand_scopes),
            ),
            (
                "reference parameters",
                scope_names(&self.reference_parameter_scopes),
            ),
            (
                "compile-time displays",
                scope_names(&self.local_comptime_displays),
            ),
            (
                "reference bindings",
                self.owner_scopes.first().map_or_default(|scope| {
                    scope
                        .iter()
                        .filter(|(_, owner)| self.ref_bindings.contains(owner))
                        .map(|(name, _)| name.clone())
                        .collect()
                }),
            ),
        ];
        for (table, names) in uncarried {
            if let Some(name) = names.iter().find(|name| modules.module_of(name).is_some()) {
                return Err(format!(
                    "the module-scope {table} of `{name}` cannot be exported"
                ));
            }
        }
        Ok(())
    }
}

/// Write `map` sorted by key, so an interface encodes the same bytes in
/// every build.
pub(super) fn sorted<K, V, S>(map: &HashMap<K, V>, serializer: S) -> Result<S::Ok, S::Error>
where
    K: Ord + serde::Serialize,
    V: serde::Serialize,
    S: serde::Serializer,
{
    serde::Serialize::serialize(&map.iter().collect::<BTreeMap<_, _>>(), serializer)
}

/// A keyed table written as its values alone, its keys being the
/// directory's, which [`DeclarationInterface::join`] restores.
mod keyless {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(super) fn serialize<V: Serialize, S: Serializer>(
        entries: &[(String, V)],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(entries.iter().map(|(_, value)| value))
    }

    pub(super) fn deserialize<'de, V: Deserialize<'de>, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<(String, V)>, D::Error> {
        Ok(Vec::<V>::deserialize(deserializer)?
            .into_iter()
            .map(|value| (String::new(), value))
            .collect())
    }
}

/// What a compilation reached of a package's declaration interfaces.
struct Installed {
    package: Arc<DeclarationInterfaces>,
    /// Per module, whether the link reached it.
    reached: Arc<[bool]>,
    /// The reached modules, in the order the link reached them.
    reached_order: Vec<u32>,
    /// Per reached module, the ordinal of its first binding.
    binding_bases: Vec<Option<u32>>,
    binding_count: u32,
    /// Per declaration, its record once a lookup asked for it.
    decoded: Vec<OnceLock<Option<Box<DeclarationInterface>>>>,
    failures: Mutex<Vec<String>>,
    /// The package's lowered declarations its lookups and its package
    /// scope's reached that do not decode.
    reached_failures: mojito_dialect::package_declarations::ReachedFailures,
}

/// The lowered part of a declaration's record beside what the op of each of
/// its declarations holds, which are aligned.
#[derive(Clone, Copy)]
struct Lowered<'a> {
    declarations: &'a LoweredDeclaration,
    forms: &'a DeclarationForms,
}

impl<'a> Lowered<'a> {
    const fn of(record: &'a DeclarationRecord) -> Self {
        Self {
            declarations: &record.lowered,
            forms: &record.forms,
        }
    }

    /// The struct declaration `name`, with its types.
    fn structure(self, ctx: &Context, name: &str) -> Option<(&'a StructDeclaration, StructTypes)> {
        let position = struct_index(self.declarations, name)?;
        let types = self.forms.structs.get(position)?.types(ctx);
        Some((&self.declarations.structs[position], types))
    }

    /// The function declaration `name`, with its types.
    fn function(
        self,
        ctx: &Context,
        name: &str,
    ) -> Result<Option<(&'a FunctionDeclaration, FunctionTypes)>, String> {
        (self.declarations.function_index(name))
            .map_or(Ok(None), |position| self.function_at(ctx, position))
    }

    /// The function declaration at `position`, with its types.
    ///
    /// # Errors
    ///
    /// A form that is not its declaration's.
    fn function_at(
        self,
        ctx: &Context,
        position: usize,
    ) -> Result<Option<(&'a FunctionDeclaration, FunctionTypes)>, String> {
        let held = self.declarations.functions.get(position);
        held.zip(self.forms.functions.get(position))
            .map(|(declaration, form)| {
                form.types(ctx, declaration)
                    .map(|types| (declaration, types))
                    .map_err(|error| error.err.to_string())
            })
            .transpose()
    }
}

impl DeclarationInterface {
    /// Leave out of each struct's row, and each of its methods' signature,
    /// what its declaration in `lowered` says, once the guard finds it says
    /// exactly that: a method's declaration is the function named by its
    /// struct, its name, and its overload qualifier.
    fn project(&mut self, ctx: &Context, lowered: Lowered<'_>) -> Result<(), String> {
        self.project_constants(lowered.declarations)?;
        for (name, info) in &mut self.structs {
            let Some((declaration, types)) = lowered.structure(ctx, name) else {
                continue;
            };
            let row = self
                .explicit_destroy
                .iter()
                .find(|(owner, _)| owner == name)
                .map(|(_, row)| row);
            if let Some(fact) = struct_projection_differs(info, row, (declaration, &types)) {
                return Err(format!(
                    "the lowered declaration of struct `{name}` says other than its check of \
                     its {fact}"
                ));
            }
            let methods = project_methods(ctx, name, info, lowered)?;
            if methods.is_some() {
                info.methods = MethodTable::default();
            }
            info.params = TableParams::empty(ctx);
            info.fields.replace(Vec::new());
            info.explicit_destroy_message = None;
            info.explicit_destructors = HashMap::new();
            info.provided_defaults = Vec::new();
            self.projected_structs.push(ProjectedStruct {
                name: name.clone(),
                methods,
            });
        }
        self.explicit_destroy.retain(|(owner, _)| {
            !self
                .projected_structs
                .iter()
                .any(|projected| projected.name == *owner)
        });
        for binding in &mut self.bindings {
            let (Some(projected), Some((declaration, types))) = (
                binding
                    .value
                    .ty()
                    .and_then(|row| ProjectedBinding::of(ctx, &binding.name, row)),
                lowered.function(ctx, &binding.name)?,
            ) else {
                continue;
            };
            let restored = projected.clone().ty(ctx, declaration, &types);
            if (binding.value.ty()).is_none_or(|checked| checked.0 != restored.0) {
                return Err(format!(
                    "the lowered declaration of `{}` says other than its check of its type",
                    binding.name
                ));
            }
            binding.value = scopes::ScopeValue::Value(AstType::none(ctx));
            self.projected_bindings.push(projected);
        }
        Ok(())
    }

    /// Leave out each integer row of a module constant whose one value
    /// `lowered` holds, once the guard finds each says exactly that value.
    fn project_constants(&mut self, lowered: &LoweredDeclaration) -> Result<(), String> {
        for (name, value) in &self.comptimes {
            if !lowered
                .constant(name)
                .is_some_and(|constant| same_bytes(value, constant))
            {
                return Err(format!(
                    "the lowered constant `{name}` says other than its check"
                ));
            }
        }
        self.comptimes.clear();
        Ok(())
    }

    /// Restore what [`Self::project`] left out from `lowered`, and every
    /// key and projected name from the directory's `keys` for the
    /// declaration. The types of `lowered` are nodes of `ctx`.
    fn join(
        &mut self,
        ctx: &Context,
        keys: &[(Table, &str)],
        lowered: Lowered<'_>,
    ) -> Result<(), String> {
        for (column, names) in self.key_columns() {
            let implied = implied_keys(column, keys, lowered.declarations);
            if names.len() != implied.len() {
                return Err(format!("its {column:?} rows are not its directory's keys"));
            }
            for (name, key) in names.into_iter().zip(implied) {
                *name = key.to_string();
            }
        }
        for projected in std::mem::take(&mut self.projected_structs) {
            let name = projected.name;
            let (declaration, types) = lowered
                .structure(ctx, &name)
                .ok_or_else(|| format!("struct `{name}` has no lowered declaration"))?;
            let (_, info) = self
                .structs
                .iter_mut()
                .find(|(owner, _)| *owner == name)
                .ok_or_else(|| format!("struct `{name}` has no row"))?;
            info.params = TableParams::of_declared(types.param_list);
            info.fields.replace(table_fields(&types.fields));
            info.explicit_destructors
                .clone_from(&declaration.explicit_destructors);
            info.provided_defaults
                .clone_from(&declaration.provided_defaults);
            if let Some(obligation) = declaration.explicit_destroy_info() {
                info.explicit_destroy_message =
                    obligation.declared.then(|| obligation.message.clone());
                self.explicit_destroy.push((name.clone(), obligation));
            }
            for residue in projected.methods.into_iter().flatten() {
                let (function, types) = lowered
                    .function_at(ctx, residue.function as usize)?
                    .ok_or_else(|| format!("a method residue of `{name}` names no function"))?;
                let (method, qualifier) =
                    mojito_symbol::symbol::method_of_symbol(&name, &function.lowered_name)
                        .ok_or_else(|| {
                            format!(
                                "function `{}` is no method of `{name}`",
                                function.lowered_name
                            )
                        })?;
                let sig = residue.sig(
                    ctx,
                    (method, qualifier),
                    info.params.len(ctx),
                    (function, &types),
                );
                info.methods
                    .entry(method.to_string())
                    .or_default()
                    .push(sig);
            }
        }
        by_name(&mut self.explicit_destroy);
        self.comptimes
            .extend(keys.iter().filter_map(|(table, key)| {
                (*table == Table::Comptimes)
                    .then(|| lowered.declarations.constant(key))
                    .flatten()
                    .map(|value| (key.to_string(), value.clone()))
            }));
        by_name(&mut self.comptimes);
        for projected in std::mem::take(&mut self.projected_bindings) {
            let (declaration, types) =
                lowered.function(ctx, &projected.name)?.ok_or_else(|| {
                    format!("function `{}` has no lowered declaration", projected.name)
                })?;
            let binding = self
                .bindings
                .binary_search_by(|binding| binding.name.cmp(&projected.name))
                .map(|position| &mut self.bindings[position])
                .map_err(|_| format!("function `{}` has no binding", projected.name))?;
            binding.value = scopes::ScopeValue::Value(projected.ty(ctx, declaration, &types));
        }
        Ok(())
    }

    /// Refuse the residue of the declaration `name` whose keys and
    /// projected names are not those its directory `keys` and `lowered`
    /// part imply, so that [`Self::join`] restores them.
    fn refuse_unrestorable(
        &mut self,
        name: &str,
        keys: &[(Table, String)],
        lowered: &LoweredDeclaration,
    ) -> Result<(), String> {
        let keys: Vec<(Table, &str)> = keys
            .iter()
            .map(|(table, key)| (*table, key.as_str()))
            .collect();
        for (column, names) in self.key_columns() {
            let implied = implied_keys(column, &keys, lowered);
            if !names.iter().map(|name| name.as_str()).eq(implied) {
                return Err(format!(
                    "the residue of `{name}` holds other {column:?} keys than its directory"
                ));
            }
        }
        Ok(())
    }

    /// Each column of names the encoded residue leaves to the directory.
    fn key_columns(&mut self) -> [(KeyColumn, Vec<&mut String>); 18] {
        fn keys<V>(entries: &mut [(String, V)]) -> Vec<&mut String> {
            entries.iter_mut().map(|(key, _)| key).collect()
        }
        [
            (KeyColumn::Table(Table::Structs), keys(&mut self.structs)),
            (KeyColumn::Table(Table::Traits), keys(&mut self.traits)),
            (KeyColumn::Table(Table::Aliases), keys(&mut self.aliases)),
            (
                KeyColumn::Table(Table::Comptimes),
                keys(&mut self.comptimes),
            ),
            (
                KeyColumn::Table(Table::ComptimeLiterals),
                keys(&mut self.comptime_literals),
            ),
            (
                KeyColumn::Table(Table::ModuleValues),
                keys(&mut self.module_values),
            ),
            (
                KeyColumn::Table(Table::ComptimeApplied),
                keys(&mut self.comptime_applied),
            ),
            (
                KeyColumn::Table(Table::FoldedBuiltins),
                keys(&mut self.folded_builtins),
            ),
            (
                KeyColumn::Table(Table::DefResults),
                keys(&mut self.def_results),
            ),
            (
                KeyColumn::Table(Table::CollectorNames),
                keys(&mut self.collector_names),
            ),
            (
                KeyColumn::Table(Table::ExplicitDestroy),
                keys(&mut self.explicit_destroy),
            ),
            (
                KeyColumn::Table(Table::Bindings),
                self.bindings
                    .iter_mut()
                    .map(|binding| &mut binding.name)
                    .collect(),
            ),
            (
                KeyColumn::Table(Table::ComptimeDtypes),
                keys(&mut self.comptime_dtypes),
            ),
            (
                KeyColumn::Table(Table::ComptimeParameters),
                keys(&mut self.comptime_parameters),
            ),
            (
                KeyColumn::Table(Table::ComptimeValues),
                keys(&mut self.comptime_values),
            ),
            (
                KeyColumn::Table(Table::OriginValues),
                keys(&mut self.origin_values),
            ),
            (
                KeyColumn::ProjectedStructs,
                self.projected_structs
                    .iter_mut()
                    .map(|projected| &mut projected.name)
                    .collect(),
            ),
            (
                KeyColumn::ProjectedBindings,
                self.projected_bindings
                    .iter_mut()
                    .map(|projected| &mut projected.name)
                    .collect(),
            ),
        ]
    }

    fn sort(&mut self) {
        by_name(&mut self.structs);
        by_name(&mut self.traits);
        by_name(&mut self.aliases);
        by_name(&mut self.comptimes);
        by_name(&mut self.comptime_literals);
        by_name(&mut self.module_values);
        by_name(&mut self.comptime_applied);
        by_name(&mut self.folded_builtins);
        by_name(&mut self.def_results);
        by_name(&mut self.collector_names);
        by_name(&mut self.explicit_destroy);
        by_name(&mut self.comptime_dtypes);
        by_name(&mut self.comptime_parameters);
        by_name(&mut self.comptime_values);
        by_name(&mut self.origin_values);
        self.bindings
            .sort_by(|left, right| left.name.cmp(&right.name));
        self.projected_structs
            .sort_by(|left, right| left.name.cmp(&right.name));
        self.projected_bindings
            .sort_by(|left, right| left.name.cmp(&right.name));
        self.transfer_effects.sort_by_key(|(function, _)| *function);
        (self.call_through_effects).sort_by_key(|(function, _)| *function);
    }
}

/// The first fact of a struct's row (`info`, and its explicit-destruction
/// `row`) its lowered `declaration` does not say, or `None`.
fn struct_projection_differs(
    info: &StructInfo,
    row: Option<&mojito_dialect::declaration::ExplicitDestroyInfo>,
    (declaration, types): (&StructDeclaration, &StructTypes),
) -> Option<&'static str> {
    fn sorted(map: &HashMap<String, bool>) -> BTreeMap<&String, &bool> {
        map.iter().collect()
    }
    let obligation = declaration.explicit_destroy.as_ref();
    [
        (
            "parameters",
            info.params == TableParams::of_declared(types.param_list),
        ),
        (
            "fields",
            info.fields.len() == types.fields.len()
                && info.fields.iter().zip(&types.fields).all(
                    |((name, ty), (declared, declared_ty))| {
                        name == declared && ty.0 == *declared_ty
                    },
                ),
        ),
        (
            "explicit-destroy message",
            info.explicit_destroy_message.as_ref()
                == obligation
                    .filter(|obligation| obligation.declared)
                    .map(|obligation| &obligation.message),
        ),
        (
            "destructors",
            sorted(&info.explicit_destructors) == sorted(&declaration.explicit_destructors),
        ),
        (
            "provided defaults",
            info.provided_defaults == declaration.provided_defaults,
        ),
        (
            "explicit-destruction obligation",
            row == declaration.explicit_destroy_info().as_ref(),
        ),
    ]
    .into_iter()
    .find_map(|(fact, same)| (!same).then_some(fact))
}

/// The first fact of a method's signature its lowered `declaration` does
/// not say, or `None`.
fn method_projection_differs(
    ctx: &Context,
    method: &str,
    owner: &TableParams,
    sig: &MethodSig,
    (declaration, types): (&FunctionDeclaration, &FunctionTypes),
) -> Option<&'static str> {
    let owner_count = owner.len(ctx);
    let alike = |row: &Option<AstType>, declared: Option<TypeHandle>| {
        row.as_ref().map(|ty| ty.0) == declared
    };
    [
        (
            "parameters",
            sig.declared == own_params(ctx, method, owner_count, types)
                && (!mojito_symbol::symbol::is_initializer_member(method)
                    || *owner == params_at(ctx, types, |at| at < owner_count)),
        ),
        ("availability", *sig.availability == *types.availability),
        (
            "receiver",
            sig.has_self == (declaration.has_receiver || out_self_result(method, declaration)),
        ),
        (
            "parameter types",
            (sig.arguments.iter().map(|ty| ty.0)).eq(types.parameters.iter().copied()),
        ),
        ("parameter names", sig.names == declaration.param_names),
        ("required", sig.required == declaration.required),
        (
            "defaults",
            sig.defaults.len() == types.defaults.len()
                && sig
                    .defaults
                    .iter()
                    .zip(&types.defaults)
                    .all(|(default, declared)| {
                        *default == declared.map(|held| SignatureDefault::of_declared(ctx, held))
                    }),
        ),
        ("variadic", alike(&sig.variadic, types.variadic)),
        (
            "variadic index",
            sig.variadic_index == declaration.variadic_index,
        ),
        (
            "variadic convention",
            sig.variadic_convention
                == (declaration.variadic).and_then(|collector| collector.convention),
        ),
        (
            "keyword variadic",
            alike(&sig.kw_variadic, types.kw_variadic),
        ),
        (
            "positional-only",
            sig.positional_only == declaration.positional_only,
        ),
        ("keyword-only", sig.keyword_only == declaration.keyword_only),
        (
            "conventions",
            sig.conventions == declaration.param_conventions,
        ),
        (
            "return",
            sig.result.0 == checked_result(ctx, method, declaration, types).0
                && sig.returns_reference == declaration.returns_reference,
        ),
        (
            "implicit origins",
            sig.implicit_origins == declaration.implicit_origins,
        ),
        (
            "receiver type",
            same_reference(
                ctx,
                sig.receiver_ref.as_ref(),
                checked_receiver_ref(ctx, declaration, types).as_ref(),
            ),
        ),
        ("raises", sig.raises == declaration.raises),
        ("error", alike(&sig.error, types.error)),
        (
            "receiver convention",
            sig.self_convention == checked_receiver_convention(method, declaration),
        ),
    ]
    .into_iter()
    .find_map(|(fact, same)| (!same).then_some(fact))
}

/// Whether the lowered `declaration` of `method` is an initializer whose
/// `out self` is its result, as upstream's signature makes an `out`
/// argument its result: it declares no receiver, and returns its struct.
fn out_self_result(method: &str, declaration: &FunctionDeclaration) -> bool {
    mojito_symbol::symbol::is_initializer_member(method) && !declaration.has_receiver
}

/// The result the check gives `method`, whose lowered declaration is
/// `declaration`: an initializer's is `None`, its `out self` the receiver.
fn checked_result(
    ctx: &Context,
    method: &str,
    declaration: &FunctionDeclaration,
    types: &FunctionTypes,
) -> AstType {
    if out_self_result(method, declaration) {
        AstType::none(ctx)
    } else {
        AstType(types.result)
    }
}

/// The `!lit.ref` type over `Self` the check gives the receiver of the method
/// whose lowered declaration is `declaration` over `types`, when it takes one
/// by address.
fn checked_receiver_ref(
    ctx: &Context,
    declaration: &FunctionDeclaration,
    types: &FunctionTypes,
) -> Option<RefType> {
    let receiver =
        (types.receiver).filter(|_| declaration.receiver_passing == ReceiverPassing::Address)?;
    let reference = AstType(receiver).dyn_cast::<RefType>(ctx)?.clone();
    Some(over(reference, AstType::self_type(ctx)))
}

/// The receiver convention the check gives `method`, whose lowered
/// declaration is `declaration`: an initializer's is its `out self`'s.
fn checked_receiver_convention(
    method: &str,
    declaration: &FunctionDeclaration,
) -> Option<ArgConvention> {
    if out_self_result(method, declaration) {
        Some(ArgConvention::Out)
    } else {
        declaration.receiver_convention
    }
}

/// The residue of every method of the struct `owner` (`info`), when a
/// function in `lowered` lowers each, or `None`.
///
/// # Errors
///
/// A method whose lowered declaration says other than its signature, or
/// whose function's name would not split back into its name and overload
/// qualifier.
fn project_methods(
    ctx: &Context,
    owner: &str,
    info: &StructInfo,
    lowered: Lowered<'_>,
) -> Result<Option<Vec<MethodResidue>>, String> {
    let mut methods: Vec<(&String, &Vec<MethodSig>)> = info.methods.iter().collect();
    methods.sort_by_key(|(method, _)| *method);
    let mut residues = Vec::new();
    for (method, overloads) in methods {
        for sig in overloads {
            let lowered_name = mojito_symbol::symbol::qualified_method_symbol(
                owner,
                method,
                sig.overload.as_deref(),
            );
            let Some(function) = lowered.declarations.function_index(&lowered_name) else {
                return Ok(None);
            };
            let (declaration, types) = lowered
                .function_at(ctx, function)?
                .ok_or_else(|| format!("method `{lowered_name}` has no form"))?;
            if let Some(fact) =
                method_projection_differs(ctx, method, &info.params, sig, (declaration, &types))
            {
                return Err(format!(
                    "the lowered declaration of method `{lowered_name}` says other than its \
                     check of its {fact}"
                ));
            }
            if mojito_symbol::symbol::method_of_symbol(owner, &lowered_name)
                != Some((method.as_str(), sig.overload.as_deref()))
            {
                return Err(format!(
                    "method `{lowered_name}` would not join back from its function"
                ));
            }
            let function = u32::try_from(function)
                .map_err(|_| format!("method `{lowered_name}` has no function index"))?;
            residues.push(MethodResidue::of(sig, function));
        }
    }
    Ok(Some(residues))
}

impl MethodResidue {
    fn of(sig: &MethodSig, function: u32) -> Self {
        Self {
            function,
            variadic_name: sig.variadic_name.clone(),
            refined_self: sig.refined_self,
            custom_self: sig.custom_self,
            view_return_interior: sig.view_return_interior.clone(),
            view_return: sig.view_return.clone(),
            default_solves: sig.default_solves.clone(),
            implicit: sig.implicit,
            synthesized_default: sig.synthesized_default,
            accesses: sig.accesses.clone(),
            generated: sig.generated,
        }
    }

    /// The signature of `method`, whose overload qualifier is `qualifier`,
    /// on a struct of `owner_count` parameters, whose lowered declaration is
    /// `declaration` over `types`.
    fn sig(
        self,
        ctx: &Context,
        (method, qualifier): (&str, Option<&str>),
        owner_count: usize,
        (declaration, types): (&FunctionDeclaration, &FunctionTypes),
    ) -> MethodSig {
        MethodSig {
            declared: own_params(ctx, method, owner_count, types),
            availability: types.availability.clone().into(),
            has_self: declaration.has_receiver || out_self_result(method, declaration),
            arguments: types.parameters.iter().copied().map(AstType).collect(),
            names: declaration.param_names.clone(),
            required: declaration.required.clone(),
            defaults: types
                .defaults
                .iter()
                .map(|default| default.map(|held| SignatureDefault::of_declared(ctx, held)))
                .collect(),
            variadic: types.variadic.map(AstType),
            variadic_index: declaration.variadic_index,
            variadic_convention: (declaration.variadic).and_then(|collector| collector.convention),
            variadic_name: self.variadic_name,
            kw_variadic: types.kw_variadic.map(AstType),
            positional_only: declaration.positional_only,
            keyword_only: declaration.keyword_only,
            conventions: declaration.param_conventions.clone(),
            result: checked_result(ctx, method, declaration, types),
            returns_reference: declaration.returns_reference,
            implicit_origins: declaration.implicit_origins,
            raises: declaration.raises,
            error: types.error.map(AstType),
            self_convention: checked_receiver_convention(method, declaration),
            refined_self: self.refined_self,
            custom_self: self.custom_self,
            receiver_ref: checked_receiver_ref(ctx, declaration, types),
            view_return_interior: self.view_return_interior,
            view_return: self.view_return,
            default_solves: self.default_solves,
            implicit: self.implicit,
            synthesized_default: self.synthesized_default,
            accesses: self.accesses,
            overload: qualifier.map(str::to_string),
            generated: self.generated,
        }
    }
}

impl ProjectedBinding {
    /// What the `def` type `ty` of the binding `name` says beyond its
    /// lowered declaration; `None` for any other type.
    ///
    /// A module's `def` captures nothing, so its environment is thin.
    fn of(ctx: &Context, name: &str, ty: AstType) -> Option<Self> {
        let func = ty.callable(ctx)?;
        (func.metadata.origins.environment == PayloadEnvironment::Thin).then(|| Self {
            name: name.to_string(),
            generic: ty.generic_func(ctx).is_some(),
        })
    }

    /// The binding's type, whose lowered declaration is `declaration` over
    /// `types`.
    fn ty(
        self,
        ctx: &Context,
        declaration: &FunctionDeclaration,
        types: &FunctionTypes,
    ) -> AstType {
        let param_list = types.param_list;
        let types = SignatureTypes {
            arguments: types.parameters.iter().copied().map(AstType).collect(),
            collector: types.variadic.map(AstType),
            keywords: types.kw_variadic.map(AstType),
            error: types.error.map(AstType),
            result: Some(AstType(types.result)),
        };
        let spelled = SpelledContract {
            arguments: SpelledArgument::list(
                &declaration.param_names,
                &declaration.param_conventions,
                &declaration.required,
                (declaration.positional_only, declaration.keyword_only),
            ),
            collector: (declaration.variadic).and_then(|collector| collector.convention),
            raises: declaration.raises,
            returns_reference: declaration.returns_reference,
            origins: FnOriginMetadata {
                implicit_origins: declaration.implicit_origins,
                environment: PayloadEnvironment::Thin,
            },
        };
        let func = AstType::function(ctx, &types, spelled);
        if !self.generic {
            return func;
        }
        AstType(ParamList::held(ctx, param_list).over(ctx, func.0))
    }
}

/// The lowered declaration's `fields` as a struct's row holds them.
fn table_fields(fields: &[(String, TypeHandle)]) -> Vec<(String, AstType)> {
    (fields.iter())
        .map(|(name, ty)| (name.clone(), AstType(*ty)))
        .collect()
}

/// The position of the struct declaration `name` among `lowered`'s, which are
/// sorted.
fn struct_index(lowered: &LoweredDeclaration, name: &str) -> Option<usize> {
    lowered
        .structs
        .binary_search_by(|declaration| declaration.name.as_bytes().cmp(name.as_bytes()))
        .ok()
}

/// The parameters `method`, whose lowered declaration is over `types`, declares
/// itself: an initializer's declaration declares its struct's `owner_count`
/// first.
fn own_params(
    ctx: &Context,
    method: &str,
    owner_count: usize,
    types: &FunctionTypes,
) -> TableParams {
    if mojito_symbol::symbol::is_initializer_member(method) {
        params_at(ctx, types, |at| at >= owner_count)
    } else {
        TableParams::of_declared(types.param_list)
    }
}

/// The parameters a lowered declaration over `types` declares at the positions
/// `keep` holds for.
fn params_at(ctx: &Context, types: &FunctionTypes, keep: impl Fn(usize) -> bool) -> TableParams {
    let mut positions = 0..;
    let list = ParamList::held(ctx, types.param_list);
    let kept = list.filtered(ctx, |_| positions.next().is_some_and(&keep));
    TableParams::of(ctx, kept)
}

/// The function declaration `name` among `lowered`'s.
fn lowered_function<'a>(
    lowered: &'a LoweredDeclaration,
    name: &str,
) -> Option<&'a FunctionDeclaration> {
    lowered
        .function_index(name)
        .map(|position| &lowered.functions[position])
}

/// The effects of the function at the index `function` in `summaries`, which
/// are sorted by index.
fn summary_at<E>(summaries: &[(u32, Vec<E>)], function: usize) -> Option<&[E]> {
    let function = u32::try_from(function).ok()?;
    let position = (summaries.binary_search_by_key(&function, |(index, _)| *index)).ok()?;
    Some(&summaries[position].1)
}

/// The entries of `effects` whose callable is one of `callables`, whose
/// bodies the check summarized.
fn summarized<V: Clone>(
    effects: &HashMap<String, V>,
    callables: &HashSet<String>,
) -> Vec<(String, V)> {
    effects
        .iter()
        .filter(|(callable, _)| callables.contains(*callable))
        .map(|(callable, effects)| (callable.clone(), effects.clone()))
        .collect()
}

/// Whether `left` and `right` encode the same bytes.
fn same_bytes<L: serde::Serialize, R: serde::Serialize>(left: &L, right: &R) -> bool {
    matches!(
        (postcard::to_stdvec(left), postcard::to_stdvec(right)),
        (Ok(left), Ok(right)) if left == right
    )
}

/// Sort `entries` by name.
fn by_name<V>(entries: &mut [(String, V)]) {
    entries.sort_by(|(left, _), (right, _)| left.cmp(right));
}

/// A column of names an encoded residue leaves to the directory.
#[derive(Debug, Clone, Copy)]
enum KeyColumn {
    /// A table's keys.
    Table(Table),
    /// The names of the projected structs: the structs with a lowered
    /// declaration.
    ProjectedStructs,
    /// The names of the projected bindings: the bindings with a lowered
    /// function of their name.
    ProjectedBindings,
}

/// The names `column` holds in the residue of a declaration whose
/// directory keys are `keys` and whose lowered part is `lowered`: a table's
/// keys, but for a projected struct's explicit-destruction row, which its
/// lowered declaration holds, and a module integer constant's integer row,
/// which its lowered constant holds.
fn implied_keys<'k>(
    column: KeyColumn,
    keys: &[(Table, &'k str)],
    lowered: &LoweredDeclaration,
) -> Vec<&'k str> {
    let of = |table| {
        keys.iter()
            .filter(move |(key_table, _)| *key_table == table)
            .map(|(_, key)| *key)
    };
    match column {
        KeyColumn::Table(Table::ExplicitDestroy) => of(Table::ExplicitDestroy)
            .filter(|key| struct_index(lowered, key).is_none())
            .collect(),
        KeyColumn::Table(Table::Comptimes) => of(Table::Comptimes)
            .filter(|key| lowered.constant(key).is_none())
            .collect(),
        KeyColumn::Table(table) => of(table).collect(),
        KeyColumn::ProjectedStructs => of(Table::Structs)
            .filter(|key| struct_index(lowered, key).is_some())
            .collect(),
        KeyColumn::ProjectedBindings => of(Table::Bindings)
            .filter(|key| lowered_function(lowered, key).is_some())
            .collect(),
    }
}

/// The module scope of a per-scope table.
fn module_scope<V: Clone>(stack: &[HashMap<String, V>]) -> HashMap<String, V> {
    stack.first().cloned().unwrap_or_default()
}

/// The names bound in the module scope of a per-scope table.
fn scope_names<V>(stack: &[HashMap<String, V>]) -> Vec<String> {
    stack
        .first()
        .map_or_default(|scope| scope.keys().cloned().collect())
}

/// Refuse a library fact no library declaration owns, naming each.
fn refuse_unplaced(mut unplaced: Vec<String>) -> Result<(), String> {
    if unplaced.is_empty() {
        return Ok(());
    }
    unplaced.sort();
    unplaced.dedup();
    Err(format!(
        "no library module declares {}",
        unplaced.join(", ")
    ))
}

/// The default of the value parameter `name` of `params`.
fn value_default(params: &DeclaredParams<'_>, name: &str) -> Option<ParamKey> {
    match params.named(name)?.pog.default {
        PogDefault::Value(default) => Some(default),
        _ => None,
    }
}

/// `argument` with a bare reference to one of `binders` respelled as the
/// `_` hole it leaves unbound.
fn alias_binder_hole(
    argument: &mojito_ast::ast::ParamArg,
    binders: &[&str],
) -> mojito_ast::ast::ParamArg {
    use mojito_ast::ast::ParamArg;
    match argument {
        ParamArg::Value(Expr {
            kind: ExprKind::Identifier(binder),
            span,
            ..
        }) if binders.contains(&binder.as_str()) => {
            ParamArg::Value(Expr::new(ExprKind::Identifier("_".to_string()), *span))
        }
        ParamArg::Named { name, value } => ParamArg::Named {
            name: name.clone(),
            value: Box::new(alias_binder_hole(value, binders)),
        },
        ParamArg::Value(_) => argument.clone(),
    }
}

#[cfg(test)]
mod tests {
    use mojito_dialect::bytecode::{Section, SectionWriter, decoding, encoding};
    use mojito_dialect::kgen::decl::FunctionForm;
    use mojito_dialect::lit::origin::{PayloadSeg, stepped};
    use mojito_dialect::lit::structs::StructForm;

    use super::super::effects::same_effects;
    use super::*;

    fn constant_n(value: i64) -> DeclarationRecord {
        DeclarationRecord {
            lowered: LoweredDeclaration {
                constant: Some(IntLiteral::from(value)),
                name: "N".to_string(),
                ..LoweredDeclaration::default()
            },
            ..DeclarationRecord::default()
        }
    }

    fn residue_of_n(value: i64) -> DeclarationInterface {
        DeclarationInterface {
            comptimes: vec![("N".to_string(), IntLiteral::from(value))],
            ..DeclarationInterface::default()
        }
    }

    const KEYS: [(Table, &str); 1] = [(Table::Comptimes, "N")];

    /// The method `lowered_name` declares, a receiver its one argument.
    fn method_function(ctx: &Context, lowered_name: &str) -> DeclaredFunction {
        let positional = DeclaredFunction::positional(ctx, lowered_name, [], AstType::none(ctx).0);
        DeclaredFunction {
            declaration: FunctionDeclaration {
                has_receiver: true,
                ..positional.declaration
            },
            types: FunctionTypes {
                receiver: Some(AstType::self_type(ctx).0),
                ..positional.types
            },
        }
    }

    /// The signature of `S.{method}{qualifier}` whose lowered declaration
    /// is `function`.
    fn method_sig(
        ctx: &Context,
        method: &str,
        qualifier: Option<&str>,
        function: &DeclaredFunction,
    ) -> MethodSig {
        MethodResidue {
            function: 0,
            variadic_name: None,
            refined_self: None,
            custom_self: None,
            view_return_interior: Vec::new(),
            view_return: Vec::new(),
            default_solves: Vec::new(),
            implicit: false,
            synthesized_default: false,
            accesses: AccessContract::default(),
            generated: false,
        }
        .sig(
            ctx,
            (method, qualifier),
            0,
            (&function.declaration, &function.types),
        )
    }

    /// Struct `S`'s row, with `methods`, and its lowered part, with a
    /// function of each method's lowered name.
    fn struct_s(
        ctx: &Context,
        methods: &[(&str, Option<&str>)],
    ) -> (DeclarationInterface, DeclarationRecord) {
        let mut functions: Vec<DeclaredFunction> = methods
            .iter()
            .map(|(method, qualifier)| {
                let symbol =
                    mojito_symbol::symbol::qualified_method_symbol("S", method, *qualifier);
                method_function(ctx, &symbol)
            })
            .collect();
        let mut rows: HashMap<String, Vec<MethodSig>> = HashMap::new();
        for ((method, qualifier), function) in methods.iter().zip(&functions) {
            rows.entry((*method).to_string())
                .or_default()
                .push(method_sig(ctx, method, *qualifier, function));
        }
        functions.sort_by(|left, right| {
            (left.declaration.lowered_name).cmp(&right.declaration.lowered_name)
        });
        let info = StructInfo {
            params: TableParams::empty(ctx),
            source_params: Vec::new(),
            module: String::new(),
            conforms: Vec::new(),
            callable_conformance: None,
            callable_target: None,
            witness_tables: Vec::new(),
            conformance_conditions: HashMap::new(),
            fields: Vec::new().into(),
            declared_field_names: Vec::new(),
            declared_field_types: Vec::new(),
            declared_member_names: Vec::new(),
            field_origin_arguments: HashMap::new(),
            associated: HashMap::new().into(),
            associated_value_types: HashMap::new().into(),
            associated_spellings: HashMap::new().into(),
            associated_constraints: HashMap::new().into(),
            parameterized_associated: HashMap::new().into(),
            methods: rows.into(),
            fieldwise_init: false,
            explicit_destroy_message: None,
            explicit_destructors: HashMap::new(),
            provided_defaults: Vec::new(),
            materializes_to: None,
        };
        let declaration = StructDeclaration {
            name: "S".to_string(),
            module: String::new(),
            explicit_destructors: HashMap::new(),
            provided_defaults: Vec::new(),
            explicit_destroy: None,
            register_passable: false,
            transparent_wrapper: false,
            witness_tables: Vec::new(),
            members: Vec::new(),
        };
        let structure = DeclaredStruct {
            declaration,
            types: StructTypes::empty(ctx),
        };
        (
            DeclarationInterface {
                structs: vec![("S".to_string(), info)],
                ..DeclarationInterface::default()
            },
            DeclarationRecord {
                forms: DeclarationForms {
                    structs: vec![StructForm::of(ctx, &structure).expect("has a form")],
                    functions: (functions.iter())
                        .map(|function| FunctionForm::of(ctx, function).expect("has a form"))
                        .collect(),
                    ..DeclarationForms::default()
                },
                lowered: LoweredDeclaration {
                    structs: vec![structure.declaration],
                    functions: (functions.into_iter())
                        .map(|function| function.declaration)
                        .collect(),
                    name: "S".to_string(),
                    ..LoweredDeclaration::default()
                },
                ..DeclarationRecord::default()
            },
        )
    }

    /// `interface` written to a package and read back.
    fn reread(ctx: &mut Context, interface: &DeclarationInterface) -> DeclarationInterface {
        let mut types = SectionWriter::default();
        let bytes = encoding(ctx, &mut types, || postcard::to_stdvec(interface)).expect("encodes");
        let section = types.finish();
        let length = section.len();
        let section = Arc::new(
            Section::new(Arc::new(section), 0..length, None).expect("a well-formed section"),
        );
        section.attach(ctx);
        decoding(ctx, &section, || postcard::from_bytes(&bytes)).expect("decodes")
    }

    /// The overload qualifiers of each of `interface`'s struct's methods,
    /// by name, in row order.
    fn qualifiers(interface: &DeclarationInterface) -> BTreeMap<String, Vec<Option<String>>> {
        interface.structs[0]
            .1
            .methods
            .iter()
            .map(|(method, sigs)| {
                let qualifiers = sigs.iter().map(|sig| sig.overload.clone()).collect();
                (method.clone(), qualifiers)
            })
            .collect()
    }

    #[test]
    fn a_method_residue_names_its_function_and_joins_back_its_name_and_qualifier() {
        let mut ctx = Context::new();
        use mojito_symbol::symbol::OV_SEP;
        let (b, a) = (format!("{OV_SEP}b"), format!("{OV_SEP}a"));
        let methods = [
            ("f", Some(b.as_str())),
            ("f", Some(a.as_str())),
            ("pop", Some(OV_SEP)),
            ("g", None),
        ];
        let (mut residue, record) = struct_s(&ctx, &methods);
        let expected = qualifiers(&residue);
        residue
            .project(&ctx, Lowered::of(&record))
            .expect("the rows agree");
        assert!(residue.structs[0].1.methods.is_empty());
        let mut decoded = reread(&mut ctx, &residue);
        decoded
            .join(&ctx, &[(Table::Structs, "S")], Lowered::of(&record))
            .expect("joins");
        assert_eq!(qualifiers(&decoded), expected);
    }

    #[test]
    fn a_method_reads_its_references_from_its_declared_types() {
        use mojito_types::origin::{Mutability, Origin, RefTy};
        use mojito_types::types::{AddressSpaceSlot, Ty};
        let ctx = Context::new();
        let seam = Seam::new(&ctx);
        // `def f(mut self, x: String, ref[Self.o] y: Int) -> ref[self.n, x] Int`
        let over = |referent: Ty, origin: Origin, mutability: Mutability| RefTy {
            referent,
            origin,
            mutability,
            address_space: AddressSpaceSlot::GENERIC,
        };
        let implicit = |index| Origin::Implicit { depth: 0, index };
        let owner = Origin::Param(OriginParamId(0));
        let held_ty = |ty: Ty| seam.handle(&ty).expect("imports").0;
        let declared = Ty::lit_ref(RefTy::implicit(Ty::float64(), 1, Mutability::Immutable));
        let method = method_function(&ctx, "S.f");
        let declaration = FunctionDeclaration {
            param_names: vec!["x".to_string(), "y".to_string()],
            required: vec![true; 2],
            param_conventions: vec![None, Some(ArgConvention::Ref)],
            receiver_convention: Some(ArgConvention::Mut),
            receiver_passing: ReceiverPassing::Address,
            returns_reference: true,
            implicit_origins: 2,
            ..method.declaration
        };
        let result = over(
            Ty::int(),
            Origin::union([implicit(0), implicit(1)]),
            Mutability::Immutable,
        );
        let receiver = RefTy::implicit(Ty::self_type(), 0, Mutability::Mutable);
        let types = FunctionTypes {
            receiver: Some(held_ty(Ty::lit_ref(receiver.clone()))),
            ..FunctionTypes::positional(
                &ctx,
                vec![
                    held_ty(declared.clone()),
                    held_ty(Ty::lit_ref(over(
                        Ty::int(),
                        owner.clone(),
                        Mutability::Mutable,
                    ))),
                ],
                held_ty(Ty::lit_ref(result.clone())),
            )
        };
        let function = DeclaredFunction { declaration, types };
        let sig = method_sig(&ctx, "f", None, &function);
        let parameters: Vec<_> = sig.param_tys(&ctx).into_iter().map(|ty| ty.0).collect();
        assert_eq!(parameters, [held_ty(Ty::float64()), held_ty(Ty::int())]);
        assert_eq!(sig.result_ty(&ctx).0, held_ty(Ty::int()));
        assert_eq!(
            sig.owner_origin_binder(&ctx, 1),
            Some((OriginParamId(0), OriginMutSlot::Known(true)))
        );
        // Each `!lit.ref` type is read where it stands, and only the `ref`
        // argument has a clause.
        let held = |reference: &RefTy| Some(seam.held_ref(reference).expect("imports"));
        assert_eq!(sig.receiver_ref, held(&receiver));
        assert_eq!(sig.receiver_clause(), None);
        let declared = declared.argument_reference(None);
        assert_eq!(sig.ref_argument(&ctx, 0), declared.and_then(held));
        assert_eq!(sig.ref_clause(&ctx, 0), None);
        let clause = over(Ty::int(), owner, Mutability::Mutable);
        assert_eq!(sig.ref_clause(&ctx, 1), held(&clause));
        assert_eq!(sig.ref_result(&ctx), held(&result));
    }

    #[test]
    fn a_method_whose_function_would_not_split_back_is_refused() {
        let ctx = Context::new();
        let (mut residue, record) = struct_s(&ctx, &[("f", Some("x"))]);
        let error = residue
            .project(&ctx, Lowered::of(&record))
            .expect_err("`S.fx` splits as method `fx`");
        assert!(error.contains("would not join back"), "{error}");
    }

    #[test]
    fn a_constant_value_is_held_once_and_joined_back() {
        let mut ctx = Context::new();
        let lowered = constant_n(3);
        let mut residue = residue_of_n(3);
        residue
            .project(&ctx, Lowered::of(&lowered))
            .expect("the rows agree");
        assert_eq!(
            residue.comptimes,
            [] as [(std::string::String, mojito_common::literal::IntLiteral); 0]
        );
        let mut decoded = reread(&mut ctx, &residue);
        decoded
            .join(&ctx, &KEYS, Lowered::of(&lowered))
            .expect("joins");
        assert!(same_bytes(&decoded.comptimes, &residue_of_n(3).comptimes));
    }

    #[test]
    fn a_lowered_constant_other_than_the_check_is_refused() {
        let ctx = Context::new();
        let error = residue_of_n(3)
            .project(&ctx, Lowered::of(&constant_n(4)))
            .expect_err("the values differ");
        assert!(error.contains("the lowered constant `N`"), "{error}");
    }

    #[test]
    fn a_constant_key_with_neither_row_nor_lowered_value_is_refused() {
        let ctx = Context::new();
        let error = DeclarationInterface::default()
            .join(&ctx, &KEYS, Lowered::of(&DeclarationRecord::default()))
            .expect_err("the key has no row");
        assert!(error.contains("Comptimes"), "{error}");
    }

    #[test]
    fn an_effect_summary_is_read_back_by_its_functions_index() {
        let mut ctx = Context::new();
        let slot = |argument| argument_slot(&ctx, argument);
        let field = PayloadSeg::Field("items".to_string());
        let dest = stepped(&ctx, slot(CalleeArgument::Receiver), [field]);
        let effect = |src| TransferEffect {
            dest,
            src,
            src_is_place: true,
            mutable: false,
        };
        let transfers = vec![
            effect(TransferSource::Origin(slot(CalleeArgument::Regular(1)))),
            effect(TransferSource::Stored(AstType::int(&ctx))),
        ];
        let through = CallThroughEffect {
            callee: CallThroughCallee::RuntimeParam(0),
            args: vec![CallThroughArg {
                place: Some(slot(CalleeArgument::Regular(1))),
                carried: vec![dest],
                local: true,
            }],
        };
        let mut residue = DeclarationInterface {
            transfer_effects: vec![(4, transfers.clone()), (1, Vec::new())],
            call_through_effects: vec![(4, vec![through.clone()])],
            ..DeclarationInterface::default()
        };
        residue.sort();
        let decoded = reread(&mut ctx, &residue);
        let read = summary_at(&decoded.transfer_effects, 4).expect("a summary");
        assert!(same_effects(&ctx, read, &transfers));
        assert!(!same_effects(&ctx, read, &transfers[..1]));
        assert!(summary_at(&decoded.transfer_effects, 1).is_some_and(<[_]>::is_empty));
        assert!(summary_at(&decoded.transfer_effects, 2).is_none());
        let read = summary_at(&decoded.call_through_effects, 4).expect("a summary");
        assert!(same_effects(&ctx, read, &[through]));
        assert!(summary_at(&decoded.call_through_effects, 1).is_none());
    }
}
