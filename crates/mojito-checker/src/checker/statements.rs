//! Program, block, and statement checking: the top-level `check_program`
//! entry, block scoping, the `check_stmt` statement dispatcher, and parameter
//! type lowering. Extracted from `checker.rs`; see `docs/symbol-map.md`.

use super::comptime_validation::ComptimeTest;
use super::constraints::MemberBodyError;
use super::decorators::DecoratorSite;
use super::demand::{Demand, DemandDriver};
use super::indexing::SubscriptLValue;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::ast::trait_entry_names;
use mojito_common::timing;
use mojito_symbol::symbol::OverloadLookup;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::TyKind;
use mojito_types::types::{FuncTy, GenericFuncTy, TransferSet};

impl Checker {
    pub fn check_program(&mut self, stmts: &[Stmt]) -> Result<(), TypeError> {
        let checked = self.check_module(stmts);
        self.settle_pending_declarations(stmts);
        checked.map_err(|error| self.unevaluated_alias_read(stmts, error))
    }

    /// Registers every overload of module `def` `name`, which a
    /// declaration item demanded, in source order, at module scope. A
    /// signature that does not resolve yet waits, with every later overload
    /// of its name, for the function pass, keeping the candidates in source
    /// order ([`DemandDriver`]).
    pub(super) fn serve_module_function(&mut self, driver: &mut DemandDriver<'_>, name: &str) {
        if !self.pending_functions.contains(name) {
            return;
        }
        let demand = Demand::Function(name.to_string());
        let overloads = driver.function_overloads(name);
        if overloads.is_empty() || !driver.begin(demand.clone()) {
            driver.give_up(demand);
            return;
        }
        let stmts = driver.stmts();
        let saved = self.leave_struct_scope();
        let generated = self.generated_declaration.replace(false);
        let complete = overloads.into_iter().all(|index| {
            let stmt = &stmts[index];
            self.predeclared_functions.contains(&stmt.source_span())
                || self
                    .with_demands(driver, None, |this| {
                        this.in_def_context(stmt, |this| this.def_signature(stmt, false))
                    })
                    .and_then(|signature| self.bind_declared_def(stmt, signature))
                    .is_ok()
        });
        self.generated_declaration.set(generated);
        self.exit_struct_scope(saved);
        driver.end();
        if complete {
            self.pending_functions.remove(name);
        } else {
            driver.give_up(demand);
        }
    }

    /// Registers the module `comptime` `name`, which a declaration item
    /// demanded, at module scope. One that does not settle yet waits for its
    /// own phase ([`DemandDriver`]).
    pub(super) fn serve_alias(&mut self, driver: &mut DemandDriver<'_>, name: &str) {
        if !self.comptime_aliases.is_pending(name) {
            return;
        }
        let Some(statement) = driver.alias_statement(name) else {
            driver.give_up(Demand::Alias(name.to_string()));
            return;
        };
        let saved = self.leave_struct_scope();
        let generated = self.generated_declaration.replace(false);
        let registered = self.register_alias_demanded(
            driver,
            statement,
            Self::register_module_alias_when_declared,
            |registration| matches!(registration, AliasRegistration::Registered),
        );
        self.generated_declaration.set(generated);
        self.exit_struct_scope(saved);
        if !matches!(registered, Ok(AliasRegistration::Registered)) {
            driver.give_up(Demand::Alias(name.to_string()));
        }
    }

    /// Registers module trait `name`, which a declaration item demanded, at
    /// module scope. One that does not register yet waits for its own
    /// phase, unless it reached a registration under way: a refinement
    /// cycle, which is the pin's recursive reference.
    pub(super) fn serve_trait(
        &mut self,
        driver: &mut DemandDriver<'_>,
        name: &str,
    ) -> Result<(), TypeError> {
        if !self.traits.is_pending(name) || self.traits.registered(name) {
            return Ok(());
        }
        let Some(statement) = driver.trait_statement(name) else {
            driver.give_up(Demand::Trait(name.to_string()));
            return Ok(());
        };
        let saved = self.leave_struct_scope();
        let generated = self.generated_declaration.replace(false);
        let checked = self.check_trait_demanded(driver, statement);
        self.generated_declaration.set(generated);
        self.exit_struct_scope(saved);
        match checked {
            Err(error @ TypeError::RecursiveReference(_)) => Err(error),
            Err(_) => {
                driver.give_up(Demand::Trait(name.to_string()));
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }

    /// Registers the shell of module struct `name`, which a declaration item
    /// demanded, at module scope, as upstream emits a struct's declaration
    /// when a use first needs it. One that does not register yet waits for
    /// its own phase, unless it reached a registration under way, which is
    /// the pin's recursive reference.
    pub(super) fn serve_shell(
        &mut self,
        driver: &mut DemandDriver<'_>,
        name: &str,
    ) -> Result<(), TypeError> {
        if !self.structs.is_pending(name) || self.structs.registered(name) {
            return Ok(());
        }
        let Some(declaration) = driver.struct_declaration(name) else {
            driver.give_up(Demand::Shell(name.to_string()));
            return Ok(());
        };
        let saved = self.leave_struct_scope();
        let generated = self.generated_declaration.replace(false);
        let checked = self.check_struct_shell_demanded(driver, &declaration);
        self.generated_declaration.set(generated);
        self.exit_struct_scope(saved);
        match checked {
            Err(error @ TypeError::RecursiveReference(_)) => Err(error),
            Err(_) => {
                driver.give_up(Demand::Shell(name.to_string()));
                Ok(())
            }
            Ok(()) => {
                driver.shell_served(name);
                Ok(())
            }
        }
    }

    /// Registers `comptime` member `member` of module struct `owner`, which
    /// a declaration item demanded, in the struct's scope after its header,
    /// as upstream emits a member alone when a use first needs it. A
    /// struct whose shell has not registered, or that conforms to a trait
    /// of the module still registering, waits for its own phase, and so
    /// does a member whose registration fails ([`DemandDriver`]).
    pub(super) fn serve_struct_member(
        &mut self,
        driver: &mut DemandDriver<'_>,
        owner: &str,
        member: &str,
    ) -> Result<(), TypeError> {
        let demand = Demand::Member {
            owner: owner.to_string(),
            name: member.to_string(),
        };
        self.serve_struct_part(
            driver,
            owner,
            demand.clone(),
            |this, driver, declaration| {
                let found = this
                    .struct_members_of(declaration)
                    .into_iter()
                    .find(|(declared, _)| declared.name == member);
                found.map_or(Ok(()), |(declared, default)| {
                    this.check_struct_member_demanded(driver, declaration, &declared, default)
                })
            },
        )?;
        if !self
            .structs
            .get(owner)
            .is_some_and(|info| info.member_registered(member))
        {
            driver.give_up(demand);
        }
        Ok(())
    }

    /// Registers the typed fields of module struct `owner`, which a
    /// declaration item demanded, as [`Self::serve_struct_member`]
    /// registers a member.
    pub(super) fn serve_struct_fields(
        &mut self,
        driver: &mut DemandDriver<'_>,
        owner: &str,
    ) -> Result<(), TypeError> {
        let demand = Demand::Fields(owner.to_string());
        self.serve_struct_part(
            driver,
            owner,
            demand.clone(),
            Self::check_struct_fields_demanded,
        )?;
        if !driver.fielded(owner) {
            driver.give_up(demand);
        }
        Ok(())
    }

    fn check_module(&mut self, stmts: &[Stmt]) -> Result<(), TypeError> {
        let mut driver = DemandDriver::new(stmts);
        let phase = timing::span("declarations.tuple_prepass");
        // Trait names predeclare before anything reads a spelling: a struct
        // parameter's bound may name a user trait declared anywhere in the
        // module (`struct Wrap[T: Show]`), and so may a trait constant
        // (`comptime S = Show & Copyable`); the trait's requirements
        // register in the trait pass below, before any body needs them.
        for statement in stmts {
            if let StmtKind::Trait { name, .. } = &statement.kind {
                self.predeclared_traits.insert(name.clone());
                self.traits.begin_pending([name.clone()]);
            }
        }
        // A trait constant binds before the constants fold, which leave it
        // alone, and binds again once the traits it names register.
        self.bind_module_trait_constants(stmts, &mut driver, false)?;
        self.mark_aliases_pending(stmts);
        // An importer's own statements add to its own sets, which a name
        // they miss falls through to the package's.
        std::sync::Arc::make_mut(&mut self.overload_sets).scan_more(stmts);
        // Every inherited default is a stub of its conformer from here on,
        // ahead of every declaration a name's overload set decides.
        self.default_wrappers = self.plan_default_wrappers(stmts)?;
        for statement in stmts {
            if let StmtKind::Def { name, .. } = &statement.kind {
                self.module_def_owner(name, statement.source_span());
                self.pending_functions.insert(name.clone());
            }
        }
        // A named origin is read from its declaration wherever an origin
        // slot names it, ahead of every signature that does.
        self.declare_origin_values(stmts);
        self.fold_module_constants(stmts, &mut driver)?;
        let applicable =
            super::comptime_validation::applicable_functions(stmts, &*self.overload_sets);
        self.applicable_functions.extend(applicable);
        for statement in stmts {
            if let StmtKind::Def {
                name,
                type_params,
                ret: Some(ret),
                ..
            } = &statement.kind
                && type_params.is_empty()
            {
                self.module_def_results
                    .entry(name.clone())
                    .or_insert_with(|| ret.clone());
            }
        }
        let own_structs: Vec<String> = stmts
            .iter()
            .filter_map(|statement| match &statement.kind {
                StmtKind::Struct { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect();
        self.structs.begin_pending(own_structs.iter().cloned());
        self.declared_structs.extend(own_structs);
        self.declared_aliases
            .extend(stmts.iter().filter_map(|statement| match &statement.kind {
                StmtKind::Comptime {
                    name, type_params, ..
                } if type_params.is_empty() && !self.module_trait_constants.contains(name) => {
                    Some(name.clone())
                }
                _ => None,
            }));
        self.nested_origins_read_only_functions
            .extend(stmts.iter().filter_map(|statement| match &statement.kind {
                StmtKind::Def {
                    name, decorators, ..
                } if mojito_ast::ast::is_nested_origins_read_only(decorators) => Some(name.clone()),
                _ => None,
            }));
        for statement in stmts {
            if let StmtKind::Comptime {
                name,
                type_params,
                value,
                ..
            } = &statement.kind
                && type_params.is_empty()
                && !self.module_trait_constants.contains(name)
                && (super::lifts_comptime_value(value, self)
                    || names_read(value)
                        .iter()
                        .any(|read| self.applied_module_constants.contains(read)))
            {
                self.applied_module_constants.insert(name.clone());
            }
        }
        drop(phase);
        let phase = timing::span("declarations.shells");
        driver.next_phase();
        // A struct's shell, members, and fields register on demand from
        // here on.
        driver.open_struct_types();
        // Same-module declarations resolve order-independently: every
        // top-level struct registers its shell (name and parameters), then
        // every trait, then every struct's field/associated types, then every
        // struct's method signatures, then every module function — all before
        // the source-order walk below checks conformance and bodies. A struct field or method
        // signature may therefore reference a struct declared later in its
        // module (an iterator holding `ref[o] List[T]` above `List` itself).
        // Each shell and alias here is a declaration item: a struct, alias,
        // trait, member, or function it reads before that registers is
        // registered first (`struct H[w: W]` above `W`).
        let mut deferred_shells = Vec::new();
        let mut waiting_aliases = Vec::new();
        let mut constructing_aliases = Vec::new();
        let module_constants: HashSet<&str> = stmts
            .iter()
            .filter_map(|statement| match &statement.kind {
                StmtKind::Comptime {
                    name, type_params, ..
                } if type_params.is_empty() => Some(name.as_str()),
                _ => None,
            })
            .collect();
        for (index, statement) in stmts.iter().enumerate() {
            // An alias over a module constant that is not itself an alias
            // (`comptime V4 = SIMD[D, 4]` over `comptime D = DType.int16`)
            // registers after the constants pass below folds it.
            if let StmtKind::Comptime { value, .. } = &statement.kind
                && names_read(value).iter().any(|read| {
                    module_constants.contains(read.as_str())
                        && !self.comptime_aliases.registered(read)
                })
            {
                continue;
            }
            // A type-parameter default may still spell the alias it names
            // (`H: Hasher = default_hasher`): registering module-level
            // aliases in source order beside the shells lets a shell resolve
            // an earlier alias and an alias body an earlier shell.
            match self.register_alias_demanded(
                &mut driver,
                statement,
                Self::register_module_alias_when_declared,
                |registration| matches!(registration, AliasRegistration::Registered),
            )? {
                AliasRegistration::Registered => {}
                AliasRegistration::AwaitsTypes => waiting_aliases.push(index),
                AliasRegistration::AwaitsSignatures => constructing_aliases.push(index),
            }
            let Some(declaration) = struct_declaration(statement) else {
                continue;
            };
            // A shell a demand registered is done.
            if driver.shelled(index) {
                continue;
            }
            // A shell that does not register yet waits, and the types
            // loop reports one that never does: a parameter typed by a
            // struct whose members have yet to register, or converted by a
            // builtin initializer (`key: SIMD[DType.uint64, 4]`), whose
            // compile-time call classifies only with the builtin folds.
            match self.check_struct_shell_demanded(&mut driver, &declaration) {
                Ok(()) => {}
                Err(error @ TypeError::RecursiveReference(_)) => return Err(error),
                Err(_) => deferred_shells.push(index),
            }
        }
        self.resolve_materialization_targets(stmts, false)?;
        drop(phase);
        // A builtin body folds before any signature or field type calls it,
        // and over the callable's classified parameters. A call applying
        // one whose body has not folded demands the fold, as upstream folds
        // a builtin when a call of it is built, so a declaration a demand
        // registers here folds the builtins it applies
        // (`comptime U8x16 = SIMD[.uint8, 16]` folding `SIMDLength(16)`).
        let phase = timing::span("declarations.builtin_folds");
        driver.next_phase();
        self.prepare_builtin_folds(stmts)?;
        self.classify_applicable_signatures(stmts, &mut driver)?;
        self.fold_builtin_bodies(stmts, &mut driver)?;
        self.reclassify_signatures_over_folded_builtins(stmts, &mut driver)?;
        self.compile_application_constraints(stmts, &mut driver)?;
        self.complete_shell_defaults(stmts, &mut driver, false)?;
        drop(phase);
        let phase = timing::span("declarations.traits");
        driver.next_phase();
        // A trait requirement's default folds against the module's constants,
        // which a trait may name wherever they are declared. A constant
        // whose initializer applies a callable is its application (decision
        // D3), whose identity a type keeps and a body's read evaluates.
        for statement in stmts {
            self.predeclare_module_constant(&mut driver, statement)?;
        }
        // A trait whose signature reads a struct member (`_MLIR.
        // KGENParamListType[AnyType]`) or constructs a struct (`TypeList[...]()`)
        // waits for that struct's members or method signatures, and so does
        // every struct conforming to it: a conformer takes the trait's
        // `comptime` defaults.
        let mut deferred_traits = Vec::new();
        for (index, statement) in stmts.iter().enumerate() {
            // A trait a demand registered is done; a parent that has not
            // registered is a demand.
            let StmtKind::Trait { name, .. } = &statement.kind else {
                continue;
            };
            if self.traits.registered(name) {
                continue;
            }
            match self.check_trait_demanded(&mut driver, statement) {
                Ok(()) => {}
                Err(error) if self.trait_awaits_declarations(stmts, &error) => {
                    deferred_traits.push(index);
                }
                Err(error) => return Err(error),
            }
        }
        // A trait constant's set canonicalizes over the registered
        // refinements.
        self.bind_module_trait_constants(stmts, &mut driver, true)?;
        // A struct header's condition naming a trait this module declares
        // compiles once the trait has registered.
        self.compile_pending_header_conditions(stmts);
        // Generic comptime aliases register before struct types and method
        // signatures: a field annotation or a synthesized conditional-method
        // availability (e.g. `copy()` gated on a `Copyable where MyPred[T]`
        // condition) may reference an alias regardless of declaration order.
        // The pass registers an alias after the aliases its body names, in
        // dependency order, as the pin resolves declarations on demand
        // (`comptime c_int = Int32` in `std.ffi` above `std.simd`'s
        // `Int32`).
        drop(phase);
        let phase = timing::span("declarations.aliases");
        driver.next_phase();
        for index in alias_dependency_order(stmts) {
            waiting_aliases.retain(|waiting| *waiting != index);
            constructing_aliases.retain(|waiting| *waiting != index);
            match self.register_alias_demanded(
                &mut driver,
                &stmts[index],
                Self::register_module_alias_when_declared,
                |registration| matches!(registration, AliasRegistration::Registered),
            )? {
                AliasRegistration::Registered => {}
                AliasRegistration::AwaitsTypes => waiting_aliases.push(index),
                AliasRegistration::AwaitsSignatures => constructing_aliases.push(index),
            }
        }
        // A callable bounded by a trait or typed by an alias this module
        // declares classifies once they have registered, and so does a
        // trait whose member's parameter is typed by one (`name:
        // StaticString`), and so do the `where` clauses of a callable
        // naming one (`where IsN[n]`).
        // A shell's default naming an alias that registered here (`H:
        // Hasher = default_hasher`) completes before the struct types read
        // it.
        self.complete_shell_defaults(stmts, &mut driver, false)?;
        self.classify_applicable_signatures(stmts, &mut driver)?;
        self.compile_application_constraints(stmts, &mut driver)?;
        self.compile_pending_header_conditions(stmts);
        self.resolve_materialization_targets(stmts, true)?;
        drop(phase);
        let phase = timing::span("declarations.types");
        driver.next_phase();
        let mut waiting_conformers = Vec::new();
        let mut constructing_structs = Vec::new();
        let mut typed_structs = HashSet::new();
        for (index, statement) in stmts.iter().enumerate() {
            let Some(declaration) = struct_declaration(statement) else {
                continue;
            };
            if deferred_shells.contains(&index) {
                deferred_shells.retain(|deferred| *deferred != index);
                if !driver.shelled(index) {
                    self.check_struct_shell_demanded(&mut driver, &declaration)?;
                }
            }
            self.drop_registered_traits(stmts, &mut deferred_traits);
            if conforms_to_deferred(stmts, &deferred_traits, &declaration) {
                waiting_conformers.push(index);
                continue;
            }
            match self.check_struct_types_demanded(&mut driver, &declaration) {
                Ok(()) => {
                    typed_structs.insert(declaration.name);
                }
                Err(error)
                    if self.types_await_declarations(&error, &declaration, &typed_structs) =>
                {
                    constructing_structs.push(index);
                }
                Err(error) => return Err(error),
            }
        }
        self.settle_struct_type_dependents(
            stmts,
            &mut driver,
            waiting_aliases,
            &mut constructing_aliases,
        )?;
        // A shell deferred until the member types registers its target now.
        self.resolve_materialization_targets(stmts, true)?;
        drop(phase);
        let phase = timing::span("declarations.signatures");
        driver.next_phase();
        let parked_conformers = waiting_conformers.clone();
        self.retry_deferred_traits(
            stmts,
            &mut driver,
            &mut deferred_traits,
            &mut waiting_conformers,
            &mut constructing_structs,
        )?;
        // A signature may read a method of any struct this loop registers,
        // declared before or after it. A struct whose method signatures
        // name an alias still waiting for initializers (`ImmPointer`, whose
        // `address_space` defaults to `AddressSpace`'s constructed
        // `.GENERIC`) registers them once the others' have let the alias
        // register.
        let (ready, awaiting_aliases) = signature_rounds(stmts, &constructing_aliases, |index| {
            parked_conformers.contains(&index) || constructing_structs.contains(&index)
        });
        for (peers, after_aliases) in [(&ready, false), (&awaiting_aliases, true)] {
            if peers.is_empty() {
                continue;
            }
            if after_aliases {
                self.settle_constructing_aliases(
                    stmts,
                    &mut driver,
                    &mut constructing_aliases,
                    false,
                )?;
            }
            // A demanded method of a struct of this round that fails to
            // register is the error.
            let outer =
                driver.replace_hard(peers.iter().map(|peer| peer.name.to_string()).collect());
            let registered = peers.iter().try_for_each(|declaration| {
                self.check_struct_method_signatures_among(declaration, &mut driver)?;
                self.retry_deferred_traits(
                    stmts,
                    &mut driver,
                    &mut deferred_traits,
                    &mut waiting_conformers,
                    &mut constructing_structs,
                )
            });
            driver.replace_hard(outer);
            registered?;
        }
        // An alias constructing a struct of this program
        // (`AHasher[SIMD[DType.uint64, 4](0)]`) registers once that struct's
        // initializers have, and so do the shell defaults naming it.
        self.settle_constructing_aliases(stmts, &mut driver, &mut constructing_aliases, false)?;
        // A struct whose member type constructs another of this program's
        // registers once the others' signatures have.
        while !constructing_structs.is_empty() {
            let index = constructing_structs.remove(0);
            let Some(declaration) = struct_declaration(&stmts[index]) else {
                continue;
            };
            self.check_struct_types_demanded(&mut driver, &declaration)?;
            self.check_struct_method_signatures_among(&declaration, &mut driver)?;
            self.retry_deferred_traits(
                stmts,
                &mut driver,
                &mut deferred_traits,
                &mut waiting_conformers,
                &mut constructing_structs,
            )?;
        }
        self.settle_constructing_aliases(stmts, &mut driver, &mut constructing_aliases, true)?;
        // A trait still waiting reports its own rejection.
        self.drop_registered_traits(stmts, &mut deferred_traits);
        for index in deferred_traits {
            if !self.trait_statement_registered(&stmts[index]) {
                self.check_trait_demanded(&mut driver, &stmts[index])?;
            }
        }
        drop(phase);
        let phase = timing::span("declarations.functions");
        driver.next_phase();
        self.settle_pending_declarations(stmts);
        self.declare_module_functions(stmts);
        drop(phase);
        let phase = timing::span("bodies");
        let result = self.check_module_block(stmts);
        drop(phase);
        result
    }

    /// Check the module's statements in source order, each the module's
    /// next root node. A constant whose
    /// initializer the check lifts (`comptime D = {"a": f(1)}`) is declared
    /// ahead of the first declaration after which its initializer types, so
    /// a body declared before the constant reads it, as at the pin. Every
    /// trait member is checked after the walk, and then every conformer's
    /// wrapper that calls one.
    fn check_module_block(&mut self, stmts: &[Stmt]) -> Result<(), TypeError> {
        let mut pending: Vec<usize> = (0..stmts.len())
            .filter(|&index| {
                matches!(&stmts[index].kind, StmtKind::Comptime { name, type_params, .. }
                    if type_params.is_empty()
                        && self.applied_module_constants.contains(name)
                        && self.lookup(name).is_none())
            })
            .collect();
        for (index, stmt) in stmts.iter().enumerate() {
            pending.retain(|&constant| constant > index);
            if matches!(stmt.kind, StmtKind::Def { .. } | StmtKind::Struct { .. }) {
                let mut waiting = Vec::with_capacity(pending.len());
                for constant in pending {
                    if !self.predeclare_lifted_constant(&stmts[constant])? {
                        waiting.push(constant);
                    }
                }
                pending = waiting;
            }
            // `ret = None` marks "not inside a function", so a top-level
            // `return` is rejected; `in_loop = false` likewise rejects a
            // top-level `break`.
            self.emitter.get_mut().enter_root(stmt);
            self.check_block(std::slice::from_ref(stmt), None, false)?;
        }
        self.check_trait_members(stmts)?;
        self.check_default_wrappers(stmts)
    }

    /// Bind the module constant `statement` declares ahead of it when the
    /// check lifts its initializer and the initializer types here: `true`
    /// once the constant is bound. An initializer naming a constant not
    /// declared yet waits for a later declaration, and its own statement
    /// reports one that never is; any other rejection of the initializer is
    /// the constant's, reported here.
    fn predeclare_lifted_constant(&mut self, statement: &Stmt) -> Result<bool, TypeError> {
        let StmtKind::Comptime {
            name, ty, value, ..
        } = &statement.kind
        else {
            return Ok(false);
        };
        if self.lookup(name).is_some() {
            return Ok(true);
        }
        let _position = self.comptime_position();
        let expression = match self.binderless_comptime_expression(
            name,
            value,
            super::comptime_validation::ConstantScope::Module(ty.as_ref()),
        ) {
            Ok(Some(expression)) => expression,
            Ok(None) | Err(TypeError::UndefinedVariable(_)) => return Ok(false),
            Err(error) => return Err(error),
        };
        let declared = match ty {
            Some(annotation) => {
                self.resolve_storage_annotation(annotation, super::StorageStrictness::AllowBare)
            }
            None => self
                .infer(value)
                .and_then(|found| self.comptime_binding_ty(&found, name)),
        };
        let Ok(declared) = declared else {
            return Ok(false);
        };
        let Some(scope) = self.local_comptime_parameters.last_mut() else {
            return Ok(false);
        };
        scope.insert(name.clone(), (0, expression));
        if self.declare_immutable(name, declared).is_err() {
            return Ok(false);
        }
        self.predeclared_constants.insert(name.clone());
        Ok(true)
    }

    /// Bind the module constant `statement` declares ahead of its
    /// statement, so a body declared before it reads it; the statement
    /// binds it again. Its type is a declaration item serving the demands
    /// it records ([`Self::with_demands`]).
    fn predeclare_module_constant(
        &mut self,
        driver: &mut DemandDriver<'_>,
        statement: &Stmt,
    ) -> Result<(), TypeError> {
        let StmtKind::Comptime {
            name, type_params, ..
        } = &statement.kind
        else {
            return Ok(());
        };
        if !type_params.is_empty() {
            return Ok(());
        }
        let predeclared = self.with_demands(driver, None, |this| {
            Ok(this.predeclared_constant_type(statement))
        })?;
        if let Some(ty) = predeclared
            && self.lookup(name).is_none()
        {
            self.declare_immutable(name, ty)?;
            self.predeclared_constants.insert(name.clone());
        }
        Ok(())
    }

    /// The type parameter-free module constant `statement` predeclares
    /// with, recording its folded value, literal, or application. Every
    /// table it writes is keyed by the constant, so an attempt typed again
    /// overwrites the last one's entries.
    fn predeclared_constant_type(&mut self, statement: &Stmt) -> Option<Ty> {
        let StmtKind::Comptime {
            name,
            ty,
            where_clauses,
            value,
            ..
        } = &statement.kind
        else {
            return None;
        };
        if !where_clauses.is_empty() {
            self.constrained_module_constants
                .insert(name.clone(), where_clauses.clone());
        }
        // A vector-annotated scalar is its splat, which
        // `fold_module_constant` folded at the annotation.
        let vector = ty
            .as_ref()
            .filter(|_| matches!(self.module_values.get(name), Some(CtValue::Simd { .. })))
            .and_then(|annotation| self.emit_expr_type(annotation).ok());
        // An annotation converting the value through its struct's
        // `@implicit` constructor binds the conversion's application
        // (`comptime W: L = 4` is `L(4)`), never the folded literal.
        let converted = ty
            .as_ref()
            .filter(|_| vector.is_none())
            .and_then(|annotation| self.annotated_comptime_conversion(annotation, value));
        if vector.is_some() {
            vector
        } else if let Some(applied) = converted {
            self.comptimes.remove(name);
            self.comptime_literals.remove(name);
            self.module_values.remove(name);
            std::sync::Arc::make_mut(&mut self.program_constants).withdraw(name);
            let ty = applied.meta().as_value().cloned();
            self.comptime_applied.insert(name.clone(), applied);
            ty
        } else if let Some(folded) = self.program_constants.own(name) {
            Some(if self.annotates_int(ty.as_ref()) {
                Ty::int()
            } else {
                Ty::int_literal_of(folded)
            })
        } else if let Some(applied) = self.applied_constant_expr(value) {
            let ty = applied.meta().as_value().cloned();
            self.comptime_applied.insert(name.clone(), applied);
            ty
        } else if super::traits::literal_default(value) && self.annotates_string(ty.as_ref()) {
            // A `String` annotation converts the literal at the
            // declaration: every read is the `String`.
            self.comptime_literals.remove(name);
            ty.as_ref()
                .and_then(|annotation| self.emit_expr_type(annotation).ok())
        } else if super::traits::literal_default(value) {
            self.comptime_literals.insert(name.clone(), value.clone());
            self.infer(value).ok()
        } else if let Some(folded) = self
            .fold_ct_expr(value)
            .ok()
            .and_then(|folded| folded.as_constant().cloned())
        {
            if super::constraints::is_module_constant_attribute(&folded) {
                self.module_values.insert(name.clone(), folded);
                self.infer(value).ok()
            } else if matches!(folded, CtValue::Generator(_)) {
                // A generator (`comptime g = Twice`) has no runtime form.
                self.module_values.insert(name.clone(), folded);
                None
            } else {
                None
            }
        } else {
            None
        }
    }

    /// Whether `value` reads (`T.plugin`, `T[4].plugin`) or applies
    /// (`TypeList.of[...]`) a member of a struct this program declares that
    /// the struct has yet to register. The read demands the member, as the
    /// pin resolves it on demand; one still missing after its demanded
    /// registration waits for the struct's member types, which decide
    /// whether it names a type.
    fn applies_unregistered_member(&self, value: &Expr) -> bool {
        let (member, applied) = match &value.kind {
            ExprKind::Index { object, .. } | ExprKind::MultiIndex { object, .. } => {
                (&**object, true)
            }
            _ => (value, false),
        };
        let ExprKind::Member { object, field } = &member.kind else {
            return false;
        };
        let base = match &object.kind {
            ExprKind::Identifier(base) => base.as_str(),
            _ if !applied && let Some((name, _)) = object.bracket_application() => name,
            _ => return false,
        };
        self.declared_structs.contains(base)
            && !self.structs.get(base).is_some_and(|info| {
                info.parameterized_associated.contains_key(field)
                    || (!applied && info.associated.contains_key(field))
            })
    }

    /// Whether `value` calls a struct this program declares, or one of its
    /// static methods, whose signature has yet to register
    /// (`SIMD[DType.uint64, 4](0)` in `AHasher[...]`, `Box[2].make()`).
    fn constructs_unsigned_struct(&self, value: &Expr) -> bool {
        struct Constructions<'a>(&'a Checker, bool);
        impl Constructions<'_> {
            fn unsigned(&self, owner: &str, method: &str) -> bool {
                self.0.declared_structs.contains(owner)
                    && !self
                        .0
                        .structs
                        .get(owner)
                        .is_some_and(|info| info.methods.contains_key(method))
            }
        }
        impl mojito_ast::visit::Visitor for Constructions<'_> {
            fn visit_expr(&mut self, expr: &Expr) {
                match &expr.kind {
                    ExprKind::Call { name, .. } => self.1 |= self.unsigned(name, "__init__"),
                    ExprKind::MethodCall { object, method, .. } => {
                        let owner = match &object.kind {
                            ExprKind::Identifier(owner) => Some(owner.as_str()),
                            _ => object.bracket_application().map(|(owner, _)| owner),
                        };
                        self.1 |= owner.is_some_and(|owner| self.unsigned(owner, method));
                    }
                    _ => {}
                }
            }
        }
        let mut constructions = Constructions(self, false);
        mojito_ast::visit::walk_expr(&mut constructions, value);
        constructions.1
    }

    /// Whether the trait check that failed with `error` waits for
    /// declarations of `stmts` yet to register: a struct's members or
    /// signatures, a trait declared after it, or a module alias a member's
    /// parameter is typed by (`name: StaticString`).
    fn trait_awaits_declarations(&self, stmts: &[Stmt], error: &TypeError) -> bool {
        awaits_struct_declarations(error)
            || matches!(error, TypeError::UnknownType(name)
                if self.declared_structs.contains(name))
            || matches!(error, TypeError::UnknownType(name) | TypeError::UnknownTrait(name)
                if (trait_declared(stmts, name) && !self.traits.registered(name))
                    || (alias_declared(stmts, name) && !self.comptime_aliases.registered(name)))
    }

    /// Whether the member types of `declaration`, which failed with
    /// `error`, wait for another struct's: a construction of one
    /// ([`Self::awaits_construction`]), a member reading a struct of this
    /// module whose member types are not among `typed` (`comptime plugin =
    /// P.HookFor[3]` above `P`), or a member reading a module alias that
    /// waits for the method signatures (`_DictKeyIter[String, Self.V,
    /// default_hasher, ...]`).
    fn types_await_declarations(
        &self,
        error: &TypeError,
        declaration: &StructDeclaration<'_>,
        typed: &HashSet<&str>,
    ) -> bool {
        self.awaits_construction(error)
            || declaration.associated.iter().any(|member| {
                names_read(&member.value).iter().any(|name| {
                    ((self.structs.own().contains_key(name) || self.structs.is_pending(name))
                        && !typed.contains(name.as_str()))
                        || (self.declared_aliases.contains(name)
                            && !self.comptime_aliases.registered(name))
                })
            })
    }

    /// Whether `value` names a module value constant (`comptime B = A` over
    /// `comptime A = 3`, or over `comptime A = f(1)`): a parameter alias of
    /// that constant, which takes its parameter expression, not a type
    /// alias.
    fn names_module_value_constant(&self, value: &Expr) -> bool {
        matches!(&value.kind, ExprKind::Identifier(source)
            if (self.applied_module_constants.contains(source)
                || self.module_constant_value(source).is_some())
                && !self.module_constant_shadowed(source))
    }

    /// Check every deferred trait whose struct declarations have resolved,
    /// then the conformers no deferred trait holds back any longer: their
    /// member types, then their method signatures, which may in turn
    /// resolve another deferred trait.
    fn retry_deferred_traits(
        &mut self,
        stmts: &[Stmt],
        driver: &mut DemandDriver<'_>,
        deferred: &mut Vec<usize>,
        waiting: &mut Vec<usize>,
        constructing: &mut Vec<usize>,
    ) -> Result<(), TypeError> {
        loop {
            let mut resolved = false;
            let mut index = 0;
            let before = deferred.len();
            self.drop_registered_traits(stmts, deferred);
            resolved |= deferred.len() < before;
            while index < deferred.len() {
                let statement = &stmts[deferred[index]];
                let StmtKind::Trait { refines, .. } = &statement.kind else {
                    deferred.remove(index);
                    continue;
                };
                let parent_waits = trait_entry_names(refines)
                    .any(|parent| trait_is_deferred(stmts, deferred, parent));
                if !parent_waits
                    && recoverable(self.check_trait_demanded(driver, statement))?.is_some()
                {
                    deferred.remove(index);
                    resolved = true;
                } else {
                    index += 1;
                }
            }
            if !resolved {
                return Ok(());
            }
            let ready: Vec<usize> = waiting
                .iter()
                .copied()
                .filter(|&conformer| {
                    struct_declaration(&stmts[conformer]).is_some_and(|declaration| {
                        !conforms_to_deferred(stmts, deferred, &declaration)
                    })
                })
                .collect();
            waiting.retain(|conformer| !ready.contains(conformer));
            for conformer in ready {
                let Some(declaration) = struct_declaration(&stmts[conformer]) else {
                    continue;
                };
                match self.check_struct_types_demanded(driver, &declaration) {
                    Ok(()) => self.check_struct_method_signatures_among(&declaration, driver)?,
                    Err(error) if self.awaits_construction(&error) => constructing.push(conformer),
                    Err(error) => return Err(error),
                }
            }
        }
    }

    /// Whether `error` is a member type's construction of a struct of this
    /// program (`TypeList[...]()[id]` over the bundled library linked from
    /// source) before that struct's signatures register: the declaration
    /// waits for them.
    fn awaits_construction(&self, error: &TypeError) -> bool {
        matches!(error, TypeError::BadCall { func, reason }
            if reason == "no '__init__' overload takes no arguments"
                && self.declared_structs.contains(func))
    }

    /// [`Self::register_module_alias`], or the pass the alias waits for.
    /// It waits for the struct types when it applies a member a struct of
    /// this program has yet to register (`TypeList.of[...]` over the
    /// bundled library linked from source) and whose demanded registration
    /// failed, or fails while some struct shell of this module has yet to
    /// register (one waiting on another struct's member types), whose
    /// declarations the body may need. It waits for the method signatures
    /// when it fails constructing a struct of this program whose
    /// initializers have yet to register
    /// (`AHasher[SIMD[DType.uint64, 4](0)]`), as the pin resolves the
    /// initializer on demand.
    fn register_module_alias_when_declared(
        &mut self,
        statement: &Stmt,
    ) -> Result<AliasRegistration, TypeError> {
        let StmtKind::Comptime {
            value, type_params, ..
        } = &statement.kind
        else {
            return Ok(AliasRegistration::Registered);
        };
        if self.applies_unregistered_member(value) {
            return Ok(AliasRegistration::AwaitsTypes);
        }
        // A member read through a call (`Picker.make().Chosen`) is a type
        // exactly when the call's result type has a type member of that
        // name, which the call's signature answers once it registers.
        if let ExprKind::Member { object, .. } = &value.kind
            && self.constructs_unsigned_struct(object)
        {
            return Ok(AliasRegistration::AwaitsSignatures);
        }
        let unregistered_structs = self.structs.any_pending();
        match self.register_module_alias(statement) {
            Ok(AliasEvaluation::Settled) => Ok(AliasRegistration::Registered),
            Ok(AliasEvaluation::Pending) if unregistered_structs => {
                Ok(AliasRegistration::AwaitsTypes)
            }
            Ok(AliasEvaluation::Pending) => Ok(AliasRegistration::AwaitsSignatures),
            // A parameter default reading a struct's constructed member
            // (`address_space: AddressSpace = .GENERIC`) waits for the
            // struct's initializers, which build the member.
            Err(_)
                if self.constructs_unsigned_struct(value)
                    || type_params.iter().any(|param| {
                        param.default.as_ref().is_some_and(|default| {
                            self.reads_unregistered_struct_member(param, default)
                        })
                    }) =>
            {
                Ok(AliasRegistration::AwaitsSignatures)
            }
            Err(_) if unregistered_structs => Ok(AliasRegistration::AwaitsTypes),
            Err(error) => Err(error),
        }
    }

    /// Register each alias of `waiting` that waited for the method
    /// signatures, in dependency order, then complete the shell defaults
    /// and classify the callables that name it (`HasherType: Hasher =
    /// default_hasher`). An alias still failing or pending stays in
    /// `waiting`; when `report` holds, a failing one reports its rejection
    /// and a pending one leaves as a value.
    fn settle_constructing_aliases(
        &mut self,
        stmts: &[Stmt],
        driver: &mut DemandDriver<'_>,
        waiting: &mut Vec<usize>,
        report: bool,
    ) -> Result<(), TypeError> {
        for index in alias_dependency_order(stmts) {
            if !waiting.contains(&index) {
                continue;
            }
            match self.register_alias_demanded(
                driver,
                &stmts[index],
                Self::register_module_alias,
                |evaluation| matches!(evaluation, AliasEvaluation::Settled),
            ) {
                // A body still not evaluating in the reporting round is a
                // value the constant path evaluates and reports.
                Ok(AliasEvaluation::Settled) => waiting.retain(|alias| *alias != index),
                Ok(AliasEvaluation::Pending) if report => {
                    waiting.retain(|alias| *alias != index);
                }
                Err(error) if report => return Err(error),
                Ok(AliasEvaluation::Pending) | Err(_) => {}
            }
        }
        self.complete_shell_defaults(stmts, driver, report)?;
        self.classify_applicable_signatures(stmts, driver)
    }

    /// Register each alias that waited for the struct types, and classify
    /// the callables a struct's `comptime` member defaults (`t: Tgt =
    /// Tgt.current()`), which classify once the struct's members register.
    /// An alias whose body still does not evaluate joins `constructing`,
    /// to wait for the method signatures.
    fn settle_struct_type_dependents(
        &mut self,
        stmts: &[Stmt],
        driver: &mut DemandDriver<'_>,
        waiting_aliases: Vec<usize>,
        constructing: &mut Vec<usize>,
    ) -> Result<(), TypeError> {
        for index in waiting_aliases {
            if matches!(
                self.register_alias_demanded(
                    driver,
                    &stmts[index],
                    Self::register_module_alias,
                    |evaluation| matches!(evaluation, AliasEvaluation::Settled),
                )?,
                AliasEvaluation::Pending
            ) && !constructing.contains(&index)
            {
                constructing.push(index);
            }
        }
        self.classify_applicable_signatures(stmts, driver)
    }

    /// Bind each parameter-free module `comptime` whose value is a trait
    /// value as a constant of the trait metatype, in dependency order, so
    /// `comptime B = A & Hashable` reads `A`'s binding. The first pass, ahead
    /// of the traits' registration, reports nothing: a binding it cannot
    /// make waits for the second, which reports it.
    fn bind_module_trait_constants(
        &mut self,
        stmts: &[Stmt],
        driver: &mut DemandDriver<'_>,
        report: bool,
    ) -> Result<(), TypeError> {
        for index in alias_dependency_order(stmts) {
            let StmtKind::Comptime {
                name,
                type_params,
                ty,
                value,
                ..
            } = &stmts[index].kind
            else {
                continue;
            };
            if !type_params.is_empty() || self.trait_value(value).is_none() {
                continue;
            }
            self.module_trait_constants.insert(name.clone());
            let bound = self.with_demands(driver, None, |this| {
                this.bind_trait_constant(name, ty.as_ref(), value, 0)
            });
            match bound {
                Err(error) if report => return Err(error),
                _ => {}
            }
        }
        Ok(())
    }

    /// Register a module-level `comptime` alias declaration ahead of the
    /// declarations that may name it, as upstream evaluates the body and
    /// keeps a type result. A generic alias registers as declared. A
    /// parameter-free body over a partially bound or unapplied parametric
    /// struct (`SIMD[_, length=1]`, `comptime Q = Pair`) is a generic alias
    /// over the struct's unbound parameters, which upstream hoists. Any
    /// other parameter-free body is evaluated: a type result registers, and
    /// a value result is left to the constant path. A body the compile-time
    /// builder cannot read (`Grid(3)`, `{"a": 1}`, `f(2)`) is typed as an
    /// ordinary expression, as upstream's `emitExprType` decides: a value
    /// type settles it as a value. A body that neither evaluates nor types
    /// as a value yet (a struct still to register, a construction awaiting
    /// its initializers) is [`AliasEvaluation::Pending`]. Any other
    /// statement, and an alias already registered, is settled, and its name
    /// pending no more ([`DemandDriver`]).
    fn register_module_alias(&mut self, statement: &Stmt) -> Result<AliasEvaluation, TypeError> {
        let evaluation = self.evaluate_module_alias(statement);
        if let (Ok(AliasEvaluation::Settled), StmtKind::Comptime { name, .. }) =
            (&evaluation, &statement.kind)
        {
            self.comptime_aliases.settle(name);
        }
        evaluation
    }

    /// [`Self::register_module_alias`]'s registration.
    fn evaluate_module_alias(&mut self, statement: &Stmt) -> Result<AliasEvaluation, TypeError> {
        let StmtKind::Comptime {
            name,
            type_params,
            ty,
            where_clauses,
            value,
        } = &statement.kind
        else {
            return Ok(AliasEvaluation::Settled);
        };
        if self.comptime_aliases.registered(name) || self.module_trait_constants.contains(name) {
            return Ok(AliasEvaluation::Settled);
        }
        if type_params.is_empty() {
            if self.names_module_value_constant(value)
                || self.names_function_value(value)
                || super::reflection::spells_reflection_handle(value)
            {
                return Ok(AliasEvaluation::Settled);
            }
            let hoists = self
                .unapplied_parametric_struct(type_params, value)
                .is_some()
                || !matches!(self.partially_bound_generator(type_params, value), Ok(None));
            if !hoists {
                match self.evaluating(|| self.compile_dependent_ct_expr(value)) {
                    Ok(built) if *built.meta() == MetaTy::Type => {}
                    Ok(_) => return Ok(AliasEvaluation::Settled),
                    Err(_) if self.types_as_value(value) => return Ok(AliasEvaluation::Settled),
                    Err(_) => return Ok(AliasEvaluation::Pending),
                }
            }
        }
        self.check_generic_comptime_alias(name, type_params, ty.as_ref(), where_clauses, value)
            .map(|()| AliasEvaluation::Settled)
    }

    /// Whether the module `comptime` body `value`, which the compile-time
    /// builder cannot read (an application: a call, a construction, a
    /// display), types as an ordinary expression to a value, as upstream's
    /// `emitExprType` decides a declaration is a value. Only the answer is
    /// kept: the typing's facts and lifts belong to the constant path. A
    /// declaration the typing reads that has yet to register is demanded
    /// through the ordinary lookup.
    fn types_as_value(&self, value: &Expr) -> bool {
        let snapshot = self.lift_snapshot();
        let typed = self.evaluating(|| self.infer_as_expression(value));
        self.restore_lifts(snapshot);
        typed.is_ok_and(|ty| !mojito_types::types::is_metatype(&ty))
    }

    /// The error a reader of a module alias reports: a read of a
    /// parameter-free module `comptime` that never registered (`unknown
    /// type 'DefaultHolder'`) reports why the alias's own body does not
    /// evaluate, as upstream resolves the alias on demand where it is read.
    /// Any other error is unchanged.
    fn unevaluated_alias_read(&self, stmts: &[Stmt], error: TypeError) -> TypeError {
        let TypeError::UnknownType(read) = &error else {
            return error;
        };
        if self.comptime_aliases.registered(read) {
            return error;
        }
        stmts
            .iter()
            .find_map(|statement| match &statement.kind {
                StmtKind::Comptime {
                    name,
                    type_params,
                    value,
                    ..
                } if name == read && type_params.is_empty() => self
                    .evaluating(|| self.compile_dependent_ct_expr(value))
                    .err(),
                _ => None,
            })
            .unwrap_or(error)
    }

    /// Check the statements of a block in the current scope. `ret` is the
    /// enclosing function's declared return type (or `None` at module level);
    /// `in_loop` is true inside a `while`/`for` body (gating `break`/`continue`).
    /// A `comptime assert` makes its condition known to the statements after
    /// it, to the end of this block alone.
    pub(super) fn check_block(
        &mut self,
        stmts: &[Stmt],
        ret: Option<&Ty>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        let mut asserted = 0;
        let result = stmts.iter().try_for_each(|stmt| {
            if let StmtKind::ComptimeAssert { cond, message } = &stmt.kind {
                self.emitter.get_mut().enter_statement(stmt);
                let constraint = self.check_comptime_assert(cond, message.as_ref())?;
                self.assume_condition(cond, Some(&constraint))?;
                asserted += 1;
                return Ok(());
            }
            self.check_stmt(stmt, ret, in_loop)?;
            if let StmtKind::Comptime { name, .. } = &stmt.kind
                && let Some(owner) = self.lookup_owner(name)
            {
                self.comptime_binding_owners.insert(owner);
            }
            Ok(())
        });
        let mut assumptions = self.assumptions.borrow_mut();
        let depth = assumptions.len() - asserted;
        assumptions.truncate(depth);
        result
    }

    /// Check a block in a fresh nested scope (the body of an `if`/`elif`/`else`
    /// or loop). The new scope is popped before returning.
    pub(super) fn check_scoped_block(
        &mut self,
        stmts: &[Stmt],
        ret: Option<&Ty>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        self.push_scope();
        let result = self.check_block(stmts, ret, in_loop);
        self.pop_scope();
        result
    }

    /// Check an `if`/`elif`/`else` chain, or under source validation a
    /// `comptime if` chain (`comptime`), every arm in its own scope.
    ///
    /// Definite initialization follows only reachable exits when a condition
    /// is a `Bool` literal: every source branch is still checked, but
    /// `if True: x = ...` establishes a function-scoped implicit binding just
    /// as an unconditional assignment does. Any other condition retains both
    /// the taken and the fallthrough possibilities — for a `comptime if` the
    /// selection is the elaborator's, so no arm is assumed here.
    pub(super) fn check_conditional(
        &mut self,
        branches: &[(mojito_ast::ast::Condition, Vec<Stmt>)],
        orelse: Option<&[Stmt]>,
        ret: Option<&Ty>,
        in_loop: bool,
        comptime: bool,
    ) -> Result<(), TypeError> {
        let before = self.uninitialized.borrow().clone();
        let mut exits = Vec::new();
        let mut fallthrough_reachable = true;
        let mut failed = Vec::new();
        for (cond, body) in branches {
            (*self.uninitialized.borrow_mut()).clone_from(&before);
            if let mojito_ast::ast::Condition::Case { pattern, value } = cond
                && !comptime
            {
                self.check_case_condition(pattern, value, body, ret, in_loop)?;
                if fallthrough_reachable {
                    exits.push(self.uninitialized.borrow().clone());
                }
                continue;
            }
            let cond = Self::boolean_condition(cond, "if")?;
            if comptime {
                let constraint = self.check_comptime_condition(cond, ComptimeTest::If)?;
                // What the condition proves holds in this arm alone, beside
                // the failure of every earlier condition.
                self.assume_arm(Some((cond, Some(&constraint))), &failed)?;
                let checked = self.check_scoped_block(body, ret, in_loop);
                self.pop_assumptions();
                checked?;
                failed.push((cond.clone(), Some(constraint)));
            } else {
                self.register_named_bindings(cond)?;
                self.expect_bool(cond, "if condition")?;
                self.check_scoped_block(body, ret, in_loop)?;
            }
            let condition = match &cond.kind {
                ExprKind::Bool(value) => Some(*value),
                _ => None,
            };
            if fallthrough_reachable && condition != Some(false) {
                exits.push(self.uninitialized.borrow().clone());
            }
            if condition == Some(true) {
                fallthrough_reachable = false;
            }
        }
        if let Some(body) = orelse {
            *self.uninitialized.borrow_mut() = before;
            if comptime {
                self.assume_arm(None, &failed)?;
                let checked = self.check_scoped_block(body, ret, in_loop);
                self.pop_assumptions();
                checked?;
            } else {
                self.check_scoped_block(body, ret, in_loop)?;
            }
            if fallthrough_reachable {
                exits.push(self.uninitialized.borrow().clone());
            }
        } else if fallthrough_reachable {
            exits.push(before);
        }
        *self.uninitialized.borrow_mut() = exits.into_iter().flatten().collect::<HashSet<_>>();
        Ok(())
    }

    /// The boolean expression of a condition. The parser builds a `comptime
    /// if case` branch as a `comptime match`, and the `if` and `while` paths
    /// check a `case` condition themselves, so one reaching here is rejected.
    pub(super) fn boolean_condition<'c>(
        condition: &'c mojito_ast::ast::Condition,
        statement: &str,
    ) -> Result<&'c Expr, TypeError> {
        match condition {
            mojito_ast::ast::Condition::Expr(value) => Ok(value),
            mojito_ast::ast::Condition::Case { .. } => Err(TypeError::Unsupported(format!(
                "'{statement} case' pattern conditions"
            ))),
        }
    }

    /// Whether `ty` is a type parameter (or a conditional type) one of whose bounds requires the
    /// in-place dunder of `op`, which `x OP= y` then dispatches through the
    /// bound as the call `x.__iadd__(y)` would. A parameter whose bounds do
    /// not keeps the builtin operator path.
    pub(super) fn bound_inplace_operator(&self, ty: &Ty, op: InfixOp) -> bool {
        let Some(bounds) = self
            .refined_bound(ty)
            .filter(|_| matches!(ty.kind(), TyKind::Param { .. }) || ty.kind().is_conditional())
        else {
            return false;
        };
        op.inplace_dunder()
            .is_some_and(|dunder| !self.lookup_trait_methods(&bounds, dunder, 1).is_empty())
    }

    /// Select the in-place dunder (`__iadd__`, …) for `receiver OP= value` on a
    /// user-defined `operand_ty`, or on a type parameter whose bound requires
    /// it, returning its complete checked method-call
    /// contract. The contract (and the call's effects/conversions) is keyed at
    /// `span`. A missing in-place dunder is a hard error: Mojo dispatches
    /// augmented assignment to the dedicated method and does not fall back to the
    /// ordinary binary operator. `__iadd__` returns `None`; a value-returning
    /// method is rejected.
    pub(super) fn select_inplace_operator(
        &self,
        span: &SourceSpan,
        receiver: &Expr,
        op: InfixOp,
        value: &Expr,
        operand_ty: &Ty,
    ) -> Result<mojito_checked::checked::CheckedCallContract, TypeError> {
        let missing = || TypeError::MissingInPlaceOperator {
            op: op.symbol().to_string(),
            ty: operand_ty.to_string(),
        };
        let dunder = op.inplace_dunder().ok_or_else(missing)?;
        let has_method = match operand_ty.kind() {
            struct_ty if let Some((name, _)) = struct_ty.as_non_pointer_struct() => self
                .structs
                .get(name)
                .is_some_and(|info| info.methods.contains_key(dunder)),
            _ => {
                self.declared_receiver_member(operand_ty, dunder).is_some()
                    || self.bound_inplace_operator(operand_ty, op)
            }
        };
        if !has_method {
            return Err(missing());
        }
        let args = std::slice::from_ref(value);
        let ret = self.infer_method_call(
            span,
            receiver,
            dunder,
            MethodCallArguments::ordinary(args, &[]),
        )?;
        if ret != TyKind::None {
            return Err(TypeError::TypeMismatch {
                expected: "None".to_string(),
                found: ret.to_string(),
                context: format!("in-place operator '{dunder}'"),
            });
        }
        let contract = self
            .fact(span, |facts| facts.selected_call.as_deref())
            .ok_or_else(|| {
                TypeError::InvariantViolation(
                    "in-place operator lost its selected call contract".to_string(),
                )
            })?;
        // The receiver is a place, not a computed call. Keep the selected
        // contract solely in the `AugmentedInPlace` record so lowering treats the
        // receiver as a place (a `ref.make` of the storage the call writes)
        // rather than as a reference-returning call result keyed at this span.
        self.clear_fact(span, |facts| facts.selected_call.take().map(|fact| *fact));
        self.clear_fact(span, |facts| facts.overload_target.take());
        self.clear_fact(span, |facts| facts.generic_instantiation.take());
        Ok(contract)
    }

    /// Select the in-place dunder for a nominal-subscript element
    /// (`c[i] += v` → `element.__iadd__(v)`) or a reference-returning call's
    /// referent (`p.name_ref() += s`). The receiver is a fresh mutable
    /// temporary typed as the element, declared in a throwaway scope, so
    /// selection reuses `select_inplace_operator` without re-inferring the
    /// subscript `place` — which would disturb the getter/setter adjustment state
    /// this branch carefully snapshots. The RHS conversion is recorded on the real
    /// `value` span and survives the scope pop; lowering applies the returned
    /// contract to the element through a reference getter's handle, or to a
    /// value getter's result before the setter receives it.
    ///
    /// The temporary is no binding of the body: what the selection recorded
    /// at it, which is no expression, is dropped with it, as are the
    /// generations it invalidates below it, and its identity is released when
    /// its scope pops, so the body's own bindings are numbered as if it had
    /// never been declared.
    pub(super) fn select_subscript_inplace_operator(
        &mut self,
        place: &Expr,
        op: InfixOp,
        value: &Expr,
        operand_ty: &Ty,
    ) -> Result<mojito_checked::checked::CheckedCallContract, TypeError> {
        let temporary = self.peek_owner();
        self.push_scope();
        let selection = self
            .declare("$inplace_elem", operand_ty.clone())
            .and_then(|()| {
                let mut receiver = Expr::new(
                    ExprKind::Identifier("$inplace_elem".to_string()),
                    place.span,
                );
                receiver.source.clone_from(&place.source);
                let mut contract = self.select_inplace_operator(
                    &receiver.source_span(),
                    &receiver,
                    op,
                    value,
                    operand_ty,
                )?;
                self.remove_occurrence_facts(&receiver.source_span());
                let rooted = |invalidation: &mojito_checked::checked::InteriorInvalidation| {
                    invalidation.base.root == temporary
                };
                contract.boundary.invalidations.retain(|fact| !rooted(fact));
                for argument in &mut contract.boundary.arguments {
                    argument.invalidations.retain(|fact| !rooted(fact));
                }
                Ok(contract)
            });
        self.pop_scope();
        self.transferred_origins.borrow_mut().remove(&temporary);
        if self.next_owner.get() == temporary.0 + 1 {
            self.next_owner.set(temporary.0);
        }
        let contract = selection?;
        // The temporary hides the element place from the selected call's
        // within-call exclusivity check, so the real place is the receiver
        // here: `xs[1] += xs[0]` lends `xs` mutably and immutably at once.
        let copied = contract.arguments.first().is_some_and(|argument| {
            self.argument_is_independent_copy(argument.convention, value, &argument.parameter_ty)
        });
        crate::checker::places::check_receiver_aliasing(
            place,
            contract.receiver_convention,
            &[ArgSlot::Positional(0)],
            &[copied],
            std::slice::from_ref(value),
            &[],
        )?;
        Ok(contract)
    }

    /// Record the in-place dunder `call` selected for the place at `span`,
    /// keeping the `ReferenceResult` a module `def` call place recorded at the
    /// same span, which no selected-call contract carries.
    pub(super) fn record_augmented_in_place(
        &self,
        span: SourceSpan,
        call: mojito_checked::checked::CheckedCallContract,
    ) {
        let mut record = self.record_at(span);
        let place_reference = match record.adjustment.as_deref() {
            Some(mojito_checked::checked::SemanticAdjustment::ReferenceResult { reference }) => {
                Some(reference.clone())
            }
            _ => None,
        };
        record.adjustment = Some(Box::new(
            mojito_checked::checked::SemanticAdjustment::AugmentedInPlace {
                call: Box::new(call),
                place_reference,
            },
        ));
    }

    /// The store-outward escape rule shared by ordinary place assignment and
    /// unpack-into-place: a store whose destination roots at outliving
    /// storage (a parameter or `self`) must not smuggle a frame-local loan
    /// outward — the symmetric twin of the Return escape check. Rebinding a
    /// `ref` destination counts even when the value type carries no loan:
    /// the destination handle itself becomes the loan. An accepted store
    /// records its transfer effect for call-site replay.
    pub(super) fn check_outward_store(
        &self,
        place: &Expr,
        value: &Expr,
        found: &Ty,
        reference: Option<&mojito_types::origin::RefTy>,
    ) -> Result<(), TypeError> {
        // Outward storage: the frame's outliving owners (`self`, `mut`/`ref`
        // parameters, capture-reachable extensions), or ANY enclosing-frame
        // binding a nested def reaches through captures — a store into either
        // outlives this frame, so a frame-locally rooted loan dangles.
        let outward = self
            .aggregate_escape_contexts
            .last()
            .is_some_and(|(_, allowed)| {
                place_root_name(place)
                    .and_then(|root| self.lookup_owner(root))
                    .is_some_and(|owner| {
                        allowed.contains(&owner) || self.owner_in_enclosing_scope(owner)
                    })
            });
        if outward && (self.type_carries_loans(found) || reference.is_some()) {
            let mut origins = self.aggregate_origins(value);
            // A rebinding store's loan roots at the right-hand place
            // itself, which a plain value expression does not surface
            // as an aggregate origin.
            if reference.is_some()
                && let Ok(rhs_place) = self.origin_place(value)
            {
                origins.push(mojito_types::origin::Origin::Place(rhs_place));
            }
            if origins
                .iter()
                .any(|origin| self.aggregate_origin_escapes(origin))
            {
                return Err(TypeError::StoredReferenceEscapesOrigin);
            }
            // Accepted: every origin is caller-visible. Record the
            // transfer so later call sites install the caller-side
            // loan this store implies.
            self.record_transfer_effect(place, &origins, reference, None);
        } else if outward
            && mojito_types::types::is_symbolic(found)
            && self.type_may_carry_loans(found)
        {
            // A symbolic value carries no loan here, but an instance at a
            // loan-carrying argument records this store's effect: keep it
            // latent for the instances derived from this body.
            let origins = self.aggregate_origins(value);
            if origins
                .iter()
                .any(|origin| self.aggregate_origin_escapes(origin))
            {
                if let Some(frame) = self.transfer_frames.borrow_mut().last_mut() {
                    frame.latent_escapes = true;
                }
                self.record_transfer_effect(place, &[], reference, Some(found));
            } else {
                self.record_transfer_effect(place, &origins, reference, Some(found));
            }
        }
        Ok(())
    }

    /// The synthetic element reads of unpacking a value of tuple type `vt`:
    /// each element's checked type and, for the nominal `Tuple`, its index
    /// accessor read through the reference the value yields (`source`).
    pub(super) fn tuple_unpack_plan(
        &self,
        vt: &Ty,
        source: Option<&mojito_types::origin::RefTy>,
    ) -> Result<Vec<mojito_checked::checked::CheckedTupleUnpackElement>, TypeError> {
        let elements = tuple_elements(vt).ok_or_else(|| {
            TypeError::InvariantViolation(format!("unpacking a value of non-tuple type {vt}"))
        })?;
        let mut plan = elements
            .into_iter()
            .cloned()
            .map(|ty| mojito_checked::checked::CheckedTupleUnpackElement {
                ty,
                accessor: None,
                param_decls: Vec::new(),
                instantiated_args: Vec::new(),
                temporary: None,
                reference: None,
                carries_loans: false,
                elements: Vec::new(),
            })
            .collect::<Vec<_>>();
        // The nominal `Tuple` reads each element through its
        // compile-time-index accessor, `__getitem_param__[index]`, on the
        // reference the unpacked place (or materialized temporary) yields.
        if let Some((name, accessor)) = self.tuple_index_accessor(vt)
            && let Some(source) = source
        {
            for (index, element) in plan.iter_mut().enumerate() {
                element.accessor = Some(format!("{name}.__getitem_param__"));
                element.param_decls.clone_from(&accessor.declared);
                // The element's index is the accessor's one argument
                // binder's value, as the call `t[index]` applies it.
                let index = i64::try_from(index).map_err(|_| {
                    TypeError::InvariantViolation("tuple element index overflows Int".into())
                })?;
                element.instantiated_args = self.declared_call_arguments(
                    &accessor.declared,
                    &[TyArg::value(CtValue::Int(index))],
                    &HashMap::new(),
                    None,
                );
                let reference = match element.ty.kind() {
                    // A reference-valued element forwards its own handle.
                    TyKind::Ref(reference) => reference.clone(),
                    _ => mojito_types::origin::RefTy {
                        referent: element.ty.clone(),
                        origin: source.origin.clone(),
                        mutability: source.mutability,
                        address_space: source.address_space.clone(),
                    },
                };
                element.ty = reference.referent.clone();
                element.reference = Some(reference);
            }
        }
        for element in &mut plan {
            element.carries_loans = self.type_carries_loans(&element.ty);
        }
        Ok(plan)
    }

    /// The nominal `Tuple` `vt` names, with its compile-time-index accessor
    /// (`__getitem_param__[index: Int](ref self)`).
    pub(super) fn tuple_index_accessor<'s>(
        &'s self,
        vt: &'s Ty,
    ) -> Option<(&'s str, &'s MethodSig)> {
        let (name, _) = vt.kind().as_non_pointer_struct()?;
        tuple_elements(vt)?;
        let [accessor] = self
            .structs
            .get(name)?
            .methods
            .get("__getitem_param__")?
            .as_slice()
        else {
            return None;
        };
        Some((name.as_str(), accessor))
    }

    #[allow(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "TODO: split this pass"
    )]
    pub(super) fn check_stmt(
        &mut self,
        stmt: &Stmt,
        ret: Option<&Ty>,
        in_loop: bool,
    ) -> Result<(), TypeError> {
        self.emitter.get_mut().enter_statement(stmt);
        match &stmt.kind {
            StmtKind::RefDecl { name, value } => {
                self.infer(value)?;
                // A sugar the check spelled binds the construction it spells
                // (`f(x)` over a callable struct, its `f.__call__(x)`).
                let spelled = self.spelled_construction(value);
                let value = spelled.as_ref().unwrap_or(value);
                // A call's `ref` result left its checked `ReferenceResult`,
                // which the binding retains instead of reinterpreting the
                // call as a syntactic place. The materializing reading
                // consumes that result, binds an ordinary place, and accepts
                // an owned temporary (`ref x = make_list()`) by minting it a
                // hidden owned slot, upstream's temporary-lifetime rule.
                let mut reference = self.materialized_reference_actual(value)?;
                // An erased `rebind` retypes the referent the binding views.
                reference.referent = self.apply_rebind_target(value, reference.referent.clone())?;
                let mutable = reference.mutability == mojito_types::origin::Mutability::Mutable;
                // A reference to an ordinary projection below a named owned
                // interior (for example `dict[key].field`) carries the full
                // projected generation, even though only the nested index
                // expression originally introduced the interior fact. Retain
                // that canonical origin on the binding expression so MIR can
                // establish the projected generation rather than degrading it
                // to an untracked ordinary place loan.
                if let mojito_types::origin::Origin::Place(origin) = &reference.origin
                    && origin.path.iter().any(|segment| {
                        matches!(segment, mojito_types::origin::OriginSeg::Interior(_))
                    })
                {
                    self.record_at(value.source_span()).interior_reference = Some(origin.clone());
                }
                self.record_at(value.source_span()).reference_value_use = Some(mutable);
                self.record_at(stmt.source_span()).binding_ty =
                    Some(Ty::new(TyKind::Ref(reference.clone())));
                self.declare_reference(name, reference, mutable)?;
                self.record_statement_binding(stmt, name);
                Ok(())
            }
            StmtKind::VarDecl { name, ty, value } => {
                // Current Mojo reads a bare `def(...)` local annotation as
                // trait-typed storage, like fields and collection elements;
                // a stored callable spells `def(...) thin`.
                if let Some(value) = ty
                    && matches!(&value.kind, ExprKind::FunctionType(callable) if !callable.thin)
                {
                    return Err(TypeError::Unsupported(format!(
                        "a 'def(...)' type names a trait in the annotation of variable \
                         '{name}' in current Mojo, not a storable callable value; spell \
                         a stored callable 'def(...) thin' or leave a closure's local \
                         unannotated"
                    )));
                }
                if matches!(value.kind, ExprKind::Uninitialized) {
                    let Some(annotation) = &ty else {
                        return Err(TypeError::Unsupported(
                            "an uninitialized variable requires a type annotation".to_string(),
                        ));
                    };
                    let declared = self
                        .resolve_storage_annotation(annotation, super::StorageStrictness::Full)?;
                    self.record_at(stmt.source_span()).binding_ty = Some(declared.clone());
                    self.declare(name, declared)?;
                    self.record_statement_binding(stmt, name);
                    if let Some(owner) = self.lookup_owner(name) {
                        self.uninitialized.borrow_mut().insert(owner);
                    }
                    return Ok(());
                }
                // A type has no runtime value: it binds through `comptime`.
                if let ExprKind::Identifier(source) = &value.kind
                    && self.lookup(source).is_none()
                    && (self.structs.contains_key(source)
                        || self.traits.contains_key(source)
                        || self.comptime_aliases.contains_key(source))
                {
                    return Err(TypeError::DynamicTypeValue(name.clone()));
                }
                // Nor has a type application, in whichever bracket node the
                // parser built it (`var x = pair[1, 2]`, `var x = G[3]`).
                if value
                    .bracket_application()
                    .is_some_and(|(source, _)| self.lookup(source).is_none())
                {
                    if self.denotes_type_value(value) {
                        return Err(TypeError::DynamicTypeValue(name.clone()));
                    }
                    // An application leaving a parameter open (`Pointer[Int]`)
                    // fails to infer it before it is a value at all.
                    if let Some(error) = self.uninferred_type_application(value) {
                        return Err(error);
                    }
                }
                self.register_named_bindings(value)?;
                let (contextual, origin_demands) = match ty.as_ref() {
                    Some(annotation) => {
                        let (contextual, demands) = self.resolve_storage_annotation_with_origins(
                            annotation,
                            super::StorageStrictness::AllowBare,
                        )?;
                        (Some(contextual), demands)
                    }
                    None => (None, Vec::new()),
                };
                let found = match contextual.as_ref() {
                    Some(expected) => self.infer_in_context(value, expected, true)?,
                    None => self.infer(value)?,
                };
                // Nor has a trait or a type binder (`var x = Tr` over
                // `Tr: type_of(AnyType)`, `var x = T`): its metatype converts
                // to no storage type.
                if mojito_types::types::is_metatype(&found) {
                    return Err(match contextual {
                        Some(expected) => TypeError::MetatypeConversion {
                            found: found.to_string(),
                            expected: expected.to_string(),
                        },
                        None => TypeError::DynamicTypeValue(name.clone()),
                    });
                }
                // A borrowing view conversion (`var s: Span[Int, _] = xs`)
                // consumes the conversion temporary, not the source place.
                let conversion_borrows_source =
                    self.storage_conversion_borrows_source(&found, contextual.as_ref());
                if !conversion_borrows_source {
                    self.check_consuming(value, &found, &format!("variable '{name}'"))?;
                }
                let declared = match &ty {
                    // Annotated: the value must coerce to the annotation.
                    Some(anno) => {
                        let expected = contextual.unwrap_or(self.resolve_storage_annotation(
                            anno,
                            super::StorageStrictness::AllowBare,
                        )?);
                        // A parametric function type (`var f: _B = add` over
                        // `comptime _B = def[dtype: DType, //](…) thin -> …`)
                        // has no runtime value, as the pin reports.
                        if matches!(expected.kind(), TyKind::GenericFunc(_)) {
                            let generic = if matches!(found.kind(), TyKind::GenericFunc(_)) {
                                &found
                            } else {
                                &expected
                            };
                            return Err(super::parametric_runtime_closure(generic));
                        }
                        // Current Mojo does not infer a generic function's
                        // specialization from local-storage context; only an
                        // explicit specialization (`f[...]`) materializes a
                        // generic function as a stored callable value.
                        if super::is_unbound_parametric_function(&found)
                            && matches!(expected.kind(), TyKind::Func(_))
                        {
                            return Err(TypeError::GeneratorConversion {
                                found: found.to_string(),
                                expected: expected.to_string(),
                            });
                        }
                        // A `SIMD[dt, _]` width and a `Pointer`'s
                        // `address_space=_` are solved from the initializer
                        // before the conversion, so the value converts to the
                        // type the binding declares.
                        let expected = match expected.kind() {
                            kind if kind
                                .as_simd()
                                .is_some_and(|(_, width)| width.is_inferred())
                                || kind
                                    .pointer_address_space()
                                    .is_some_and(|space| space.is_inferred()) =>
                            {
                                Self::bind_unbound_tails(&expected, &found)
                            }
                            _ => expected,
                        };
                        if contains_infer(&expected) {
                            if contains_infer(&found) {
                                return Err(TypeError::CannotInferTypeParam {
                                    name: expected.to_string(),
                                    param: "_".to_string(),
                                });
                            }
                            found.clone()
                        } else {
                            if !self.record_implicit_conversion(value, &found, &expected)? {
                                if let Some(mismatch) =
                                    self.struct_origin_mismatch(&found, &expected)
                                {
                                    return Err(mismatch);
                                }
                                return Err(TypeError::TypeMismatch {
                                    expected: expected.to_string(),
                                    found: found.to_string(),
                                    context: format!("variable '{name}'"),
                                });
                            }
                            // An origin slot the annotation left to inference
                            // takes the initializer's origin, as upstream: a
                            // converted one's, the instance its conversion
                            // builds.
                            let converted = mojito_types::types::nominal_parts(&found)
                                .zip(mojito_types::types::nominal_parts(&expected))
                                .is_none_or(|((source, _), (target, _))| source != target)
                                .then(|| self.converted_instance(&expected, &found, value))
                                .flatten();
                            Self::bind_unbound_tails(
                                &expected,
                                converted.as_ref().unwrap_or(&found),
                            )
                        }
                    }
                    // Inferred `var x = e`: declare the value's materialized type.
                    None if self.specializes_callable_value(value)
                        && !matches!(found.kind(), TyKind::GenericFunc(_)) =>
                    {
                        // Explicitly specializing an Origin parameter produces
                        // a first-class, non-capturing function value whose
                        // checked `TyKind::Func` contains the bound origin. Plain
                        // inferred function/closure values remain non-escaping,
                        // as does a bracket that binds no parameter.
                        found.clone()
                    }
                    // An un-annotated binding of a `@__nonmaterializable`
                    // struct's value (a string literal's) materializes its
                    // target, like the numeric literal defaults.
                    None if self.materializes_by_construction(&found) => {
                        self.materialize_at(&found, value.source_span())?
                    }
                    // A bare overload set selects no candidate without a
                    // contextual type.
                    None if matches!(found.kind(), TyKind::Overload(_))
                        && let ExprKind::Identifier(function) = &value.kind =>
                    {
                        return Err(TypeError::OverloadedReference(function.clone()));
                    }
                    None => self.inferred_binding_ty(&found, name)?,
                };
                if ty.is_none() {
                    self.record_literal_materializations(value, &found, &declared)?;
                }
                self.record_at(value.source_span()).binding_ty = Some(declared.clone());
                self.record_binding_verdict(value.source_span(), &declared);
                let (aggregate_origins, aggregate_field_origins) =
                    if self.type_may_carry_loans(&declared) {
                        (
                            self.aggregate_origins(value),
                            self.aggregate_field_origins(value),
                        )
                    } else {
                        (Vec::new(), HashMap::new())
                    };
                if !origin_demands.is_empty() {
                    // The annotation's explicit origins are demands on the
                    // initializer: the value must borrow what they name.
                    let mut actual_origins = aggregate_origins.clone();
                    if conversion_borrows_source && let Ok(place) = self.origin_place(value) {
                        actual_origins.push(mojito_types::origin::Origin::Place(place));
                    }
                    self.check_storage_origin_demands(
                        &format!("variable '{name}'"),
                        &origin_demands,
                        &actual_origins,
                    )?;
                }
                self.declare(name, declared)?;
                self.record_statement_binding(stmt, name);
                // Recorded unconditionally: a re-declaration without origin
                // arguments clears a stale demand.
                self.set_storage_origin_demands(name, origin_demands);
                self.set_aggregate_origins(name, aggregate_origins);
                self.set_aggregate_field_origins(name, aggregate_field_origins);
                Ok(())
            }

            StmtKind::Assign { name, value } => {
                self.register_named_bindings(value)?;
                // `_ = e` discards the value: evaluate it so any move/effect still
                // registers, but introduce no binding and require none.
                if name == "_" {
                    let found = self.infer(value)?;
                    self.record_discarded_metatype(value, &found);
                    // A discarded reference result is not read.
                    self.discarded_reference_results
                        .borrow_mut()
                        .insert(value.source_span());
                    self.check_consuming(value, &found, "discard assignment")?;
                    // The discard destroys the value implicitly: a linear
                    // one is abandoned there, as a statement expression's is.
                    self.record_unconsumed_temporary(value);
                    self.record_discarded_owned_address_value(value);
                    return Ok(());
                }
                self.check_capture_access(name, true)?;
                // Mojo treats a bare assignment in a function as a local
                // introduction unless that name is already local to this
                // function. Its initializer may still read an outer binding.
                let target = if let Some(&base) = self.function_bases.last() {
                    self.scopes[base..]
                        .iter()
                        .rev()
                        .find_map(|s| s.get(name))
                        .cloned()
                        .or_else(|| {
                            // A mutable captured variable is updated by reference;
                            // an immutable capture (notably `comptime`) is instead
                            // shadowed by a new function-local binding.
                            let mutable = self.mutable_scopes[..base]
                                .iter()
                                .rev()
                                .find_map(|s| s.get(name))
                                .copied()
                                .or_else(|| {
                                    self.installed_binding(name)
                                        .map(|(_, binding)| binding.mutable)
                                })
                                .unwrap_or(false);
                            if mutable {
                                self.scopes[..base]
                                    .iter()
                                    .rev()
                                    .find_map(|s| s.get(name))
                                    .or_else(|| {
                                        self.installed_binding(name).map(|(_, binding)| &binding.ty)
                                    })
                                    .cloned()
                            } else {
                                None
                            }
                        })
                } else {
                    self.lookup(name).cloned()
                };
                // A `ref` binding's assignment writes its referent; the
                // declaration decides it, never the binding's type.
                let reference = target
                    .as_ref()
                    .and_then(|_| self.lookup_ref_binding(name).cloned());
                let (target, reference) =
                    self.rebind_assignment_target(stmt, name, target, reference)?;
                self.record_assignment_rebind(stmt, value);
                let assigned = reference
                    .as_ref()
                    .map(|reference| reference.referent.clone())
                    .or_else(|| target.clone());
                // A re-assigned binding's type is the expected context, so a
                // collection display materializes against it (`values = [40]`
                // stays `List[Int]` for a List-typed variable).
                let found = match &assigned {
                    Some(expected) => self.infer_in_context(value, expected, true)?,
                    None => self.infer(value)?,
                };
                let conversion_borrows_source =
                    self.storage_conversion_borrows_source(&found, assigned.as_ref());
                if !conversion_borrows_source {
                    self.check_consuming(value, &found, &format!("assignment to '{name}'"))?;
                }
                match target {
                    // Re-assignment: the value must keep the variable's type.
                    Some(target) => {
                        if !self.is_binding_mutable(name) {
                            return Err(TypeError::ImmutableBinding(name.clone()));
                        }
                        // Judged before the old value's invalidation, so the
                        // diagnostic names the aliasing call, not a stale use.
                        let destination = match &reference {
                            Some(reference) => match &reference.origin {
                                mojito_types::origin::Origin::Place(place) => Some(place.clone()),
                                _ => None,
                            },
                            None => self.lookup_owner(name).map(|root| {
                                mojito_types::origin::OriginPlace {
                                    root,
                                    path: Vec::new(),
                                }
                            }),
                        };
                        if let Some(destination) = destination {
                            self.check_result_aliases_destination(&destination, value)?;
                        }
                        match &reference {
                            // Assignment to a reference binding writes through
                            // the handle; it does not rebind the handle.  Use
                            // the reference's checked origin so replacing a
                            // whole container also expires references into its
                            // owned interior regions.  The handle itself stays
                            // valid across that write.
                            Some(reference) => {
                                if let mojito_types::origin::Origin::Place(base) = &reference.origin
                                {
                                    self.record_origin_invalidation(
                                        value.source_span(),
                                        base.clone(),
                                        self.lookup_owner(name),
                                    );
                                }
                            }
                            None => {
                                if let Some(owner) = self.lookup_owner(name) {
                                    self.record_owner_invalidation(
                                        value.source_span(),
                                        owner,
                                        Vec::new(),
                                    );
                                }
                            }
                        }
                        let target_is_reference = reference.is_some();
                        if let Some(reference) = &reference {
                            self.check_overwritten_referent(name, &reference.referent)?;
                        }
                        let target = reference.map_or(target, |reference| reference.referent);
                        // Assigning a closure, or an aggregate storing one,
                        // could move it to an outer binding; a thin function
                        // value captures nothing. A parametric function binds
                        // none of its parameters, so it converts to no
                        // function type, and an overloaded callable is not a
                        // first-class value here whatever its environment, as
                        // at `return`.
                        if matches!(found.kind(), TyKind::GenericFunc(_)) {
                            return Err(TypeError::GeneratorConversion {
                                found: found.to_string(),
                                expected: target.to_string(),
                            });
                        }
                        if matches!(found.kind(), TyKind::Overload(_)) || holds_closure(&found) {
                            return Err(TypeError::ClosureEscape);
                        }
                        // Recorded before the origins are read, as at the
                        // declaration: a view conversion's source place is an
                        // origin of the assigned value.
                        if !self.record_implicit_conversion(value, &found, &target)? {
                            if let Some(mismatch) = self.struct_origin_mismatch(&found, &target) {
                                return Err(mismatch);
                            }
                            return Err(TypeError::TypeMismatch {
                                expected: target.to_string(),
                                found: found.to_string(),
                                context: format!("assignment to '{name}'"),
                            });
                        }
                        let (aggregate_origins, aggregate_field_origins) =
                            if !target_is_reference && self.type_may_carry_loans(&target) {
                                (
                                    self.aggregate_origins(value),
                                    self.aggregate_field_origins(value),
                                )
                            } else {
                                (Vec::new(), HashMap::new())
                            };
                        // The annotation's explicit origins remain demands on
                        // every later assignment, exactly as on the initializer.
                        let origin_demands = self.lookup_storage_origin_demands(name);
                        if !origin_demands.is_empty() {
                            let mut actual_origins = aggregate_origins.clone();
                            if conversion_borrows_source && let Ok(place) = self.origin_place(value)
                            {
                                actual_origins.push(mojito_types::origin::Origin::Place(place));
                            }
                            self.check_storage_origin_demands(
                                &format!("assignment to '{name}'"),
                                &origin_demands,
                                &actual_origins,
                            )?;
                        }
                        if let Some(owner) = self.lookup_owner(name) {
                            self.uninitialized.borrow_mut().remove(&owner);
                        }
                        self.record_statement_binding(stmt, name);
                        self.set_aggregate_origins(name, aggregate_origins);
                        self.set_aggregate_field_origins(name, aggregate_field_origins);
                        Ok(())
                    }
                    // Mojito requires `var` to introduce a new binding; a bare
                    // assignment to a name not in scope is an error.
                    None => Err(TypeError::AssignToUndeclared(name.clone())),
                }
            }

            StmtKind::AugAssign { place, op, value } => {
                if let Some(root) = place_root_name(place) {
                    self.check_capture_access(root, true)
                        .map_err(|error| match error {
                            TypeError::ImmutableBinding(name) => {
                                TypeError::ImmutableInPlaceDestination(name)
                            }
                            other => other,
                        })?;
                }
                let lvalue = self.subscript_lvalue(place)?;
                let nominal_subscript = lvalue.is_some();
                // `target OP= value` means `target = target OP value`: the place
                // must be writable, and the result of the operator must keep the
                // place's type. A nominal subscript is two selected calls, not a
                // raw writable projection: infer its getter first, then select
                // the setter against the computed operator result.
                let shared_argument_sources = if nominal_subscript {
                    super::indexing::subscript_argument_sources(place)
                } else {
                    Vec::new()
                };
                let shared_adjustments = self.snapshot_value_adjustments(&shared_argument_sources);
                let in_place_destination = |error| match error {
                    TypeError::ImmutableBinding(name) => {
                        TypeError::ImmutableInPlaceDestination(name)
                    }
                    other => other,
                };
                let target = if nominal_subscript {
                    self.infer(place)?
                } else {
                    self.check_place(place).map_err(in_place_destination)?
                };
                // A call the check spelled as another (`f(x)` of a closure
                // value is `f.__call__(x)`) is that call's place, which
                // lowering reads in its stead.
                let spelled = self.spelled_construction(place);
                let place = spelled.as_ref().unwrap_or(place);
                let getter = if nominal_subscript {
                    let contract = self
                        .fact(&place.source_span(), |facts| facts.selected_call.as_deref())
                        .ok_or_else(|| {
                            TypeError::InvariantViolation(
                                "augmented nominal subscript lost its getter contract".to_string(),
                            )
                        })?;
                    if let Some(reference) = &contract.reference_result
                        && !Self::require_writable_reference(reference.mutability)
                    {
                        return Err(in_place_destination(super::indexing::unwritable_reference(
                            reference.mutability,
                            "__getitem__",
                        )));
                    }
                    Some(contract)
                } else {
                    None
                };
                if !nominal_subscript {
                    self.record_place_write_invalidation(place.source_span(), place);
                }
                if let Some(reference) = self.place_reference_storage(place)
                    && reference.mutability != mojito_types::origin::Mutability::Mutable
                {
                    return Err(TypeError::ImmutableBinding(
                        "immutable reference field".to_string(),
                    ));
                }
                // A user-defined value, a `Pointer`, or a `SIMD` or `Bool`
                // declaring the operator's in-place dunder, dispatches
                // augmented assignment to it (`x += y` → `x.__iadd__(y)`),
                // which mutates `mut self`; Mojo does not fall back to the
                // binary operator, so `p += 1` over a `Pointer`, which
                // declares no `__iadd__`, is rejected. Any other target keeps
                // the operator path below.
                let inplace_operand = target
                    .kind()
                    .as_non_pointer_struct()
                    .is_some_and(|(name, _)| self.structs.contains_key(name))
                    || target.is_pointer()
                    || self.bound_inplace_operator(&target, *op)
                    || op.inplace_dunder().is_some_and(|dunder| {
                        self.declared_receiver_member(&target, dunder).is_some()
                    });
                if !nominal_subscript && inplace_operand {
                    // A reference-returning call's facts share the place's
                    // span, so its dunder is selected on a temporary receiver:
                    // an explicit call, or a subscript the check selected an
                    // accessor call for (`v[Int]`'s `__getitem_param__`).
                    let call_place = matches!(
                        place.kind,
                        ExprKind::Call { .. }
                            | ExprKind::MethodCall { .. }
                            | ExprKind::Invoke { .. }
                    ) || matches!(place.kind, ExprKind::Index { .. })
                        && self
                            .fact(&place.source_span(), |facts| facts.selected_call.as_deref())
                            .is_some();
                    let contract = if call_place {
                        self.select_subscript_inplace_operator(place, *op, value, &target)?
                    } else {
                        self.select_inplace_operator(
                            &place.source_span(),
                            place,
                            *op,
                            value,
                            &target,
                        )?
                    };
                    self.record_augmented_in_place(place.source_span(), contract);
                    return Ok(());
                }
                // A user-struct subscript element dispatches augmented assignment
                // to its in-place dunder, exactly like a variable or field target;
                // a native element keeps the binary operator + setter path. The
                // mutated element keeps its own type, so `result` is the element
                // type and the value-getter's `__setitem__` selection binds it.
                let (result, inplace_contract) = if nominal_subscript && inplace_operand {
                    let contract =
                        self.select_subscript_inplace_operator(place, *op, value, &target)?;
                    (target.clone(), Some(contract))
                } else {
                    let result = self.infer_infix(None, *op, place, value)?;
                    if !self.coerces_by_origins(&result, &target) {
                        return Err(TypeError::TypeMismatch {
                            expected: target.to_string(),
                            found: result.to_string(),
                            context: "augmented assignment".to_string(),
                        });
                    }
                    (result, None)
                };
                if nominal_subscript {
                    let site = place.source_span();
                    let getter = getter.expect("nominal getter was captured above");
                    if getter.reference_result.is_some() {
                        // A value-returning augmented subscript reaches the
                        // setter checker below, which also records descriptor
                        // shape. A mutable-reference getter has no setter, so a
                        // plain index must retain that metadata here for MIR.
                        if matches!(place.kind, ExprKind::Index { .. }) {
                            self.record_at(site.clone())
                                .subscript_descriptor
                                .get_or_insert_with(|| (vec![None], None));
                        }
                        // The store writes the element through the handle, so
                        // it stales every view lent below that element.
                        self.record_place_write_invalidation(site.clone(), place);
                        self.record_at(site.clone()).ty = Some(target.clone());
                        self.record_at(site).adjustment = Some(Box::new(
                            mojito_checked::checked::SemanticAdjustment::AugmentedSubscript(
                                Box::new(mojito_checked::checked::CheckedAugmentedSubscript {
                                    getter,
                                    setter: None,
                                    inplace: inplace_contract,
                                    operand_ty: target,
                                    result_ty: result,
                                }),
                            ),
                        ));
                        return Ok(());
                    }
                    let Some(SubscriptLValue::GetterSetter { value_name, .. }) = &lvalue else {
                        return Err(TypeError::ImmutableBinding(
                            "the value a subscript returns".to_string(),
                        ));
                    };
                    // The getter and setter share syntax, not parameter
                    // adaptation or call effects. Freeze the getter above, then
                    // return those source-keyed compatibility tables to their
                    // pre-getter state before selecting the setter.
                    self.restore_value_adjustments(&shared_adjustments);
                    self.remove_call_boundary_invalidations(&site, &getter.boundary);

                    let computed = self.synthetic_store_value(place, &result);
                    let mut setter = self.store_through_subscript(place, value_name, &computed)?;
                    self.release_synthetic_store_value(&site, &computed, &mut setter);
                    let before_write = self
                        .fact(&site, |facts| facts.interior_invalidations.as_ref())
                        .unwrap_or_default();
                    self.record_place_write_invalidation(site.clone(), place);
                    if let Some(after_write) = self
                        .emitter
                        .borrow()
                        .get(&site)
                        .and_then(|facts| facts.interior_invalidations.as_ref())
                    {
                        let existing = setter.boundary.invalidations.clone();
                        let additional = after_write
                            .iter()
                            .filter(|fact| !before_write.contains(fact))
                            .filter(|fact| !existing.contains(fact))
                            .cloned()
                            .collect::<Vec<_>>();
                        setter.boundary.invalidations.extend(additional);
                    }
                    self.restore_value_adjustments(&shared_adjustments);
                    self.remove_call_boundary_invalidations(&site, &setter.boundary);
                    self.record_at(site.clone()).selected_call = Some(Box::new(setter.clone()));
                    self.record_at(site.clone()).ty = Some(target.clone());
                    self.record_at(site).adjustment = Some(Box::new(
                        mojito_checked::checked::SemanticAdjustment::AugmentedSubscript(Box::new(
                            mojito_checked::checked::CheckedAugmentedSubscript {
                                getter,
                                setter: Some(setter),
                                inplace: inplace_contract,
                                operand_ty: target,
                                result_ty: result,
                            },
                        )),
                    ));
                }
                Ok(())
            }

            // Destructuring `a, b = t`, `(var a, (ref b, _)) = pair`,
            // `var [a, b] = values`: the value's pieces go to the target's
            // leaves (`destructure.rs`).
            StmtKind::Destructure { target, value } => {
                self.check_destructure(stmt, target, value, ret, in_loop)
            }

            // The context-manager protocol is a checked desugar (`with_stmt.rs`).
            StmtKind::With { items, body } => self.check_with(stmt, items, body, ret, in_loop),

            StmtKind::SetPlace { place, value } => {
                self.register_named_bindings(place)?;
                self.register_named_bindings(value)?;
                self.check_set_place(place, value).map(drop)
            }

            // `raises` is parsed but its effect is not analyzed (deferred).
            StmtKind::Def { .. } => self.check_def(stmt, false),

            StmtKind::Struct {
                name,
                type_params,
                conforms,
                callable_conformance,
                conformance_conditions,
                conformance_opt_outs,
                where_clauses,
                fields,
                associated,
                methods,
                fieldwise_init,
                decorators,
                enum_cases,
            } => {
                if self.lookup(name).is_some() {
                    return Err(TypeError::Redeclaration(name.clone()));
                }
                let declaration = StructDeclaration {
                    module: &stmt.module,
                    name,
                    type_params,
                    conforms,
                    callable_conformance,
                    conformance_conditions,
                    conformance_opt_outs,
                    where_clauses,
                    fields,
                    associated,
                    methods,
                    fieldwise_init: *fieldwise_init,
                    decorators,
                    enum_cases: enum_cases.as_deref(),
                };
                if self.predeclared_structs.remove(name) {
                    self.check_struct_completion(&declaration)
                } else {
                    self.check_struct(&declaration)
                }
            }

            StmtKind::Trait {
                name,
                refines,
                methods,
                comptime_members,
            } => {
                if self.predeclared_traits.remove(name) {
                    Ok(())
                } else {
                    self.check_trait(
                        name,
                        refines,
                        methods,
                        comptime_members,
                        stmt.module.as_deref(),
                    )
                }
            }

            StmtKind::Comptime {
                name,
                type_params,
                ty,
                where_clauses,
                value,
            } => {
                // A trait constant is compile-time data with no run-time
                // form: a module one was bound by the declaration pass, and
                // a local one binds here.
                let at_module = self.function_bases.is_empty() && self.scopes.len() == 1;
                if at_module && self.module_trait_constants.contains(name) {
                    return Ok(());
                }
                let annotation = ty;
                if !at_module
                    && type_params.is_empty()
                    && self.bind_trait_constant(
                        name,
                        annotation.as_ref(),
                        value,
                        self.param_depth().saturating_sub(1),
                    )?
                {
                    return Ok(());
                }
                if !self.reads_compile_time_alone(value) {
                    return Err(self.dynamic_value_error(value, "comptime initializer"));
                }
                // A lambda the value spells is declared before inference
                // meets it, as in any statement's value.
                if type_params.is_empty() {
                    self.register_named_bindings(value)?;
                }
                let _position = self.comptime_position();
                if let Some(shown) = annotation
                    .as_ref()
                    .and_then(|annotation| self.unconstructible_comptime_annotation(annotation))
                {
                    return Err(TypeError::ParametricConstruction(shown));
                }
                if type_params.is_empty()
                    && let Some(mismatch) = annotation.as_ref().and_then(|annotation| {
                        self.type_initializer_mismatch(annotation, value)
                            .or_else(|| self.value_initializer_mismatch(annotation, value))
                    })
                {
                    return Err(mismatch);
                }
                if type_params.is_empty()
                    && self.bind_template_comptime(stmt, name, annotation.as_ref(), value)?
                {
                    return Ok(());
                }
                // A generic alias and a module alias the pre-pass
                // registered as a type take the alias route, as does a
                // module alias whose annotation is a trait: its declared
                // metatype makes it a type. An alias of a value binder
                // (`comptime lane = dt`), of a local compile-time value
                // (`comptime k = $match<id>`, a `comptime match`
                // binding), of a module value constant (`comptime E = D`),
                // or of a value alias's application (`comptime n =
                // First[5, 6]`) is the ordinary path below.
                let value_alias = self.names_value_binder(value)
                    || (type_params.is_empty()
                        && (self.names_module_value_constant(value)
                            || self.names_function_value(value)
                            || self.applies_value_alias(value)
                            || matches!(&value.kind, ExprKind::Identifier(source)
                                if self.lookup_tparam(source).is_none()
                                    && self.parameter_value_ty(value).is_some())));
                if !value_alias
                    && (!type_params.is_empty()
                        || self.comptime_aliases.contains_key(name)
                        || (at_module
                            && annotation
                                .as_ref()
                                .is_some_and(|annotation| self.trait_value(annotation).is_some())))
                {
                    // Top-level aliases were registered by `check_program`'s
                    // pre-pass; re-walking the same statement is not a
                    // redeclaration. Any other context still reports its own
                    // rejection (module-scope-only, origin params, ...).
                    if self.function_bases.is_empty() && self.comptime_aliases.contains_key(name) {
                        return Ok(());
                    }
                    return self.check_generic_comptime_alias(
                        name,
                        type_params,
                        annotation.as_ref(),
                        where_clauses,
                        value,
                    );
                }
                // A constrained constant is a generator type whose clauses
                // each read proves, never the declaration.
                if at_module && !where_clauses.is_empty() {
                    self.constrained_module_constants
                        .insert(name.clone(), where_clauses.clone());
                }
                // A comptime `Int` is recorded (for value-parameter use) and bound as
                // `Int`. A richer comptime value (tuple/list/string) the `Int` folder
                // can't evaluate is still an ordinary binding — the elaborator has
                // already consumed it for any `comptime for`/`comptime if`.
                // A dtype binding keys later `Scalar[d]`/`SIMD[d, n]`
                // annotations. A symbolic dtype binds as itself, so a
                // `[dt: DType]`-keyed body may name its own lane through one.
                let bound_dtype = match &value.kind {
                    ExprKind::Member { object, field } => {
                        self.dtype_constant(object, field).transpose()?
                    }
                    ExprKind::Identifier(source) => self.dtype_named(source),
                    _ => None,
                };
                if let Some(dtype) = bound_dtype {
                    self.comptime_dtypes
                        .last_mut()
                        .ok_or_else(|| {
                            TypeError::InvariantViolation(
                                "checker scope stack is empty".to_string(),
                            )
                        })?
                        .insert(name.clone(), dtype);
                }
                let annotated = annotation
                    .as_ref()
                    .map(|annotation| {
                        self.resolve_storage_annotation(
                            annotation,
                            super::StorageStrictness::AllowBare,
                        )
                    })
                    .transpose()?;
                // `comptime M: Int = 4` is an `Int`, a bare literal binding
                // the `IntLiteral[4]` its value types.
                let int_annotated = annotated.as_ref().is_some_and(|ty| ty.is_int());
                let annotated = annotated
                    .filter(|expected| !(expected.is_int() || expected.kind().is_int_literal()));
                // A module constant was folded before any declaration; only a
                // body's own constant folds here.
                let folded = if at_module {
                    self.program_constants.own(name).cloned().ok_or(())
                } else {
                    // A fold through an `Int` constant is an `Int`, which
                    // the binding takes from its inferred type.
                    match self
                        .compile_dependent_ct_expr(value)
                        .ok()
                        .as_ref()
                        .and_then(ParamExpr::as_constant)
                    {
                        Some(CtValue::IntLiteral(literal)) => Ok(literal.clone()),
                        _ => Err(()),
                    }
                };
                if let Some(expected) = annotated {
                    // An annotation other than `Int` is the binding's type: the
                    // literal converts to it as a `var` initializer does. A
                    // vector's splat is the binding's value, never the
                    // literal.
                    if let Ok(v) = folded
                        && annotation
                            .as_ref()
                            .and_then(|annotation| self.vector_annotation(annotation))
                            .is_none()
                        && self.local_comptime_application(name).is_none()
                    {
                        self.comptimes.insert(name.clone(), v);
                    }
                    let found = self.infer_in_context(value, &expected, true)?;
                    if !self.record_implicit_conversion(value, &found, &expected)? {
                        return Err(TypeError::TypeMismatch {
                            expected: expected.to_string(),
                            found: found.to_string(),
                            context: format!("comptime '{name}'"),
                        });
                    }
                    self.declare_immutable(name, expected)?;
                } else if let Ok(v) = folded {
                    let ty = if int_annotated {
                        Ty::int()
                    } else {
                        Ty::int_literal_of(&v)
                    };
                    // A module `Int` constant's value is the `Int`
                    // `fold_module_constant` recorded, never the literal.
                    if !(at_module && matches!(self.module_values.get(name), Some(CtValue::Int(_))))
                    {
                        self.comptimes.insert(name.clone(), v);
                    }
                    self.declare_immutable(name, ty)?;
                } else {
                    let ty = self.infer(value)?;
                    // A compile-time result is a value of its own, loaded
                    // out of a reference result as any compile-time
                    // result is (`comptime q = QS[2]`). A module constant
                    // every read spells as its parameter expression is
                    // evaluated below the check, never read in a body.
                    let evaluated_below = self
                        .lifted_expressions
                        .borrow()
                        .contains_key(&value.source_span())
                        || (at_module && self.module_constant_value(name).is_some());
                    self.load_compile_time_result(value, &ty, evaluated_below);
                    // An `Int` annotation is the binding's type even where
                    // the declaration bound `Int`'s conversion of the
                    // literal rather than its fold (`comptime X: Int = 12`
                    // is `Int(12)`, whose reads dispatch to `Int`'s members).
                    let declared = if int_annotated {
                        Ty::int()
                    } else {
                        self.comptime_binding_ty(&ty, name)?
                    };
                    // A float literal stays a `FloatLiteral` that each read
                    // materializes; an unfolded integer literal is read as
                    // its `Int` storage type, so it crosses here.
                    if declared != ty && ty.kind().is_numeric_literal() {
                        self.record_literal_materializations(value, &ty, &declared)?;
                    }
                    self.declare_immutable(name, declared)?;
                }
                // A binding of an application holds it as its attribute,
                // which every read materializes.
                if let Some(application) = self.local_comptime_application(name) {
                    self.record_at(stmt.source_span()).comptime_value = Some(Box::new(application));
                }
                if !at_module
                    && !where_clauses.is_empty()
                    && let Some(owner) = self.lookup_owner(name)
                {
                    self.constrained_local_constants
                        .insert(owner, where_clauses.clone());
                }
                self.record_statement_binding(stmt, name);
                Ok(())
            }

            // A `comptime if` is checked with every arm open and the
            // declaration's parameters symbolic, under source validation and
            // in a template body the executable check keeps: the condition is
            // recorded for the MIR branch, and the elaborator selects. A
            // `comptime for` is checked once with its index symbolic the same
            // way: a kept `range` loop records its bounds for the MIR loop
            // header, and the elaborator unrolls.
            StmtKind::ComptimeIf { branches, orelse } => {
                self.check_conditional(branches, orelse.as_deref(), ret, in_loop, true)
            }
            StmtKind::ComptimeFor { var, iter, body } => {
                self.check_comptime_for(stmt, var, iter, body, ret)
            }
            StmtKind::ComptimeAssert { cond, message } => {
                self.check_comptime_assert(cond, message.as_ref()).map(drop)
            }
            // The linker lowers `assert` to a call of the standard
            // library's `debug_assert`, which an unlinked program lacks.
            StmtKind::Assert { .. } => Err(TypeError::Unsupported(
                "the `assert` statement needs the linked standard library's `debug_assert`"
                    .to_string(),
            )),
            // A kept compile-time block is straight-line code, so what it
            // initializes stays initialized after it.
            StmtKind::Scope(body) => self.check_scoped_block(body, ret, in_loop),

            StmtKind::If { branches, orelse } => {
                self.check_conditional(branches, orelse.as_deref(), ret, in_loop, false)
            }

            StmtKind::Match { subject, cases } => {
                self.check_match(stmt, subject, cases, ret, in_loop)
            }
            StmtKind::ComptimeMatch { subject, cases, .. } => {
                self.check_comptime_match(stmt, subject, cases, ret, in_loop)
            }

            StmtKind::While { cond, body, orelse } => {
                let before = self.uninitialized.borrow().clone();
                if let mojito_ast::ast::Condition::Case { pattern, value } = cond {
                    self.check_case_condition(pattern, value, body, ret, true)?;
                } else {
                    let cond = Self::boolean_condition(cond, "while")?;
                    self.register_named_bindings(cond)?;
                    self.expect_bool(cond, "while condition")?;
                    self.check_scoped_block(body, ret, true)?;
                }
                *self.uninitialized.borrow_mut() = before;
                if let Some(body) = orelse {
                    self.check_scoped_block(body, ret, in_loop)?;
                }
                Ok(())
            }

            // `raise` — its operand converts to the error type the
            // context propagates, as upstream's `emitRaise` converts the
            // value to its error slot's type; inside a handling `try`, a
            // `String` converts to `Error` through its `@implicit`
            // initializer. The raises *effect* (that this must be in a
            // `raises` function or a `try`) is deliberately not analyzed.
            StmtKind::Raise(expr) => {
                self.register_named_bindings(expr)?;
                let ty = self.infer(expr)?;
                let stringish = ty.is_string_literal()
                    || ty
                        .kind()
                        .as_non_pointer_struct()
                        .is_some_and(|(name, args)| {
                            args.is_empty() && mojito_symbol::symbol::is_stdlib_string_struct(name)
                        });
                let target = self
                    .propagated_error()
                    .cloned()
                    .or_else(|| stringish.then(Ty::error))
                    .filter(|target| *target != ty);
                let error = match target {
                    Some(target) if self.record_implicit_conversion(expr, &ty, &target)? => target,
                    _ => ty,
                };
                self.require_error("'raise'", error)?;
                Ok(())
            }

            // Imports are parsed but not resolved (no module system yet), so
            // they are a checker no-op — imported names are not made available.
            StmtKind::Import { .. } | StmtKind::FromImport { .. } => Ok(()),

            StmtKind::Try {
                body,
                except,
                orelse,
                finalbody,
            } => {
                if except.is_some() {
                    self.handled_raise_depth += 1;
                    self.handled_raise_types.borrow_mut().push(Vec::new());
                }
                let body_result = self.check_scoped_block(body, ret, in_loop);
                let handled_types = except.as_ref().map(|_| {
                    self.handled_raise_types
                        .borrow_mut()
                        .pop()
                        .unwrap_or_default()
                });
                if except.is_some() {
                    self.handled_raise_depth -= 1;
                }
                body_result?;
                if let Some((name, ex_body)) = except {
                    self.push_scope();
                    let error = handled_types
                        .as_ref()
                        .and_then(|types| types.first().cloned())
                        .unwrap_or_else(Ty::error);
                    if handled_types
                        .as_ref()
                        .is_some_and(|types| types.iter().any(|candidate| *candidate != error))
                    {
                        self.pop_scope();
                        return Err(TypeError::RaiseTypeMismatch {
                            expected: error.to_string(),
                            found: "multiple error types in one try block".to_string(),
                        });
                    }
                    let result = match name {
                        Some(n) => self.declare(n, error.clone()).and_then(|()| {
                            // The exception target is a real lexical binding. Its
                            // owner is attached to the containing `try` syntax
                            // because the AST stores the target as a name rather
                            // than as an expression node.
                            self.record_statement_binding(stmt, n);
                            self.record_at(stmt.source_span()).binding_ty = Some(error.clone());
                            self.check_block(ex_body, ret, in_loop)
                        }),
                        None => self.check_block(ex_body, ret, in_loop),
                    };
                    self.pop_scope();
                    result?;
                }
                if let Some(body) = orelse {
                    self.check_scoped_block(body, ret, in_loop)?;
                }
                if let Some(body) = finalbody {
                    self.check_scoped_block(body, ret, in_loop)?;
                }
                Ok(())
            }

            StmtKind::For {
                target,
                iter,
                body,
                orelse,
            } => {
                // A destructuring target binds the element to a hidden
                // immutable binder (upstream's `Bind` pattern) and starts the
                // body by destructuring it.
                let hidden = format!("$for{}", target.syntax_id.0);
                let (var, binding, unpack) = match target.loop_binding() {
                    Some((name, mode)) => (name, mode, false),
                    None => (
                        hidden.as_str(),
                        mojito_ast::ast::BindingMode::Immutable,
                        true,
                    ),
                };
                let binding = &binding;
                self.register_named_bindings(iter)?;
                // The loop variable's type comes from the iterable: `Int` for a
                // `range`, the element type for a `List`, or — for a user struct —
                // the element type of its `__iter__()` iterator (`__next__`'s return).
                let iter_ty = self.convert_literal_iterable(iter, self.infer(iter)?);
                let (source, source_mutable) = self.iteration_source(iter);
                let (protocol, raises) = self.loop_site_protocol(
                    iter,
                    &iter_ty,
                    Self::iteration_mode(iter),
                    *binding,
                    source.as_ref(),
                    source_mutable,
                )?;
                let source_mode = protocol.mode;
                if !raises.is_empty() {
                    self.raising_iterations
                        .borrow_mut()
                        .insert(iter.source_span());
                }
                for (operation, error) in raises {
                    self.require_error(operation, error)?;
                }
                let binding_plan = protocol.binding.as_deref().cloned().ok_or_else(|| {
                    TypeError::InvariantViolation("a loop protocol lost its binding plan".into())
                })?;
                if source_mode == mojito_checked::checked::IterationMode::Owned
                    && binding_plan.action
                        == mojito_checked::checked::IterationBindingAction::MoveValue
                    && !self.is_deinitable(&binding_plan.binding_ty)
                    && block_can_escape_owned_iteration(body, 0)
                {
                    // Name the element's declared obligation so the rejection
                    // says what each residual element still requires.
                    let obligation = self.residual_obligation_suffix(&binding_plan.binding_ty);
                    return Err(TypeError::Unsupported(format!(
                        "owned iteration over non-Deinitable '{}' cannot exit early; its residual elements would require explicit destruction{obligation}",
                        binding_plan.binding_ty
                    )));
                }
                // A linear-element body must also be free of unhandled raising
                // calls: the syntactic walk above sees only `raise` statements,
                // while a propagating call error abandons the residuals just
                // the same. Observed while the body checks (a `try`-handled
                // call is contained and does not mark).
                let linear_element = (source_mode == mojito_checked::checked::IterationMode::Owned
                    && binding_plan.action
                        == mojito_checked::checked::IterationBindingAction::MoveValue
                    && !self.is_deinitable(&binding_plan.binding_ty))
                .then(|| binding_plan.binding_ty.clone());
                let binding_ty = binding_plan.binding_ty.clone();
                self.record_at(iter.source_span()).iteration_protocol = Some(Box::new(protocol));
                self.push_scope();
                self.record_at(stmt.source_span()).binding_ty = Some(binding_ty.clone());
                self.record_binding_verdict(stmt.source_span(), &binding_ty);
                if linear_element.is_some() {
                    let baseline = self.handled_raise_depth;
                    self.raise_observation_frames
                        .borrow_mut()
                        .push((baseline, false));
                }
                let result = (|| {
                    self.declare_loop_binder(var, &binding_plan)?;
                    self.record_statement_binding(stmt, var);
                    if unpack {
                        self.check_loop_target(target, var, ret, false)?;
                    }
                    self.check_block(body, ret, true)
                })();
                self.pop_scope();
                let raised = linear_element.is_some()
                    && self
                        .raise_observation_frames
                        .borrow_mut()
                        .pop()
                        .is_some_and(|(_, flag)| flag);
                result?;
                if raised && let Some(element) = linear_element {
                    let obligation = self.residual_obligation_suffix(&element);
                    return Err(TypeError::Unsupported(format!(
                        "owned iteration over non-Deinitable '{element}' cannot contain an unhandled raising call; a propagating error would abandon its residual elements{obligation}",
                    )));
                }
                if let Some(body) = orelse {
                    self.check_scoped_block(body, ret, in_loop)?;
                }
                Ok(())
            }

            StmtKind::Break => {
                if in_loop {
                    Ok(())
                } else {
                    Err(TypeError::BreakOutsideLoop)
                }
            }

            StmtKind::Continue => {
                if in_loop {
                    Ok(())
                } else {
                    Err(TypeError::ContinueOutsideLoop)
                }
            }

            StmtKind::Return(expr) => {
                if let Some(expression) = expr {
                    self.register_named_bindings(expression)?;
                }
                let Some(expected) = ret else {
                    return Err(TypeError::ReturnOutsideFunction);
                };
                let receiver = match (expr, self.named_result_context.last()) {
                    (Some(_), Some(super::BodyResult::Receiver(receiver))) => {
                        Some(receiver.clone())
                    }
                    _ => None,
                };
                let expected = receiver.as_ref().unwrap_or(expected);
                let found = match expr {
                    // A struct origin tail is judged against the return
                    // annotation resolved over the body's own places
                    // (`-> View[origin_of(self.items)]` takes a view over
                    // `self.items`, not one over `self`) and then carries
                    // the signature's spelling of that origin.
                    // An initializer list constructs that annotation itself.
                    Some(e) => {
                        let contextual = matches!(
                            e.kind,
                            ExprKind::BraceLit(_) | ExprKind::InitializerList { .. }
                        )
                        .then(|| self.body_return_type())
                        .flatten();
                        self.reconcile_return_origins(
                            &self.infer_in_context(
                                e,
                                contextual.as_ref().unwrap_or(expected),
                                true,
                            )?,
                            expected,
                        )?
                    }
                    None if matches!(
                        self.named_result_context.last(),
                        Some(super::BodyResult::Named)
                    ) =>
                    {
                        expected.clone()
                    }
                    None => Ty::none(),
                };
                // Record the return-position conversion before the escape
                // check: a view-constructor implicit conversion installs the
                // source-borrow fact that makes `aggregate_origins` see the
                // frame-local loan behind the converted spelling.
                let compatible = match expr {
                    Some(expression) => {
                        self.record_implicit_conversion(expression, &found, expected)?
                    }
                    None => self.value_coerces(&found, expected),
                };
                if let Some(expression) = expr
                    && (self.type_may_carry_loans(expected) || self.type_may_carry_loans(&found))
                    && self
                        .aggregate_origins(expression)
                        .iter()
                        .any(|origin| self.aggregate_origin_escapes(origin))
                {
                    // A bare pointer return gets the pointer-specific
                    // diagnostic; an aggregate may mix reference and pointer
                    // loans and keeps the reference wording.
                    if found.is_pointer() {
                        return Err(TypeError::PointerEscapesOrigin);
                    }
                    return Err(TypeError::ReturnsReferenceToLocal);
                }
                if let (Some(e), Some(Some((signature, parameter_owners, self_owner)))) =
                    (expr, self.return_ref_contracts.last())
                {
                    if let (Some(found), Some(expected)) = (
                        self.place_address_space(e).known(),
                        signature.address_space.known(),
                    ) && found != expected
                    {
                        return Err(TypeError::ReturnAddressSpaceIncompatible { found, expected });
                    }
                    let actual = if let Some(origin) = self.returned_reference_parameter_origin(e) {
                        origin
                    } else {
                        let supplied = self.reference_actual(e)?.origin;
                        self.returned_pointer_subscript_origin(e, self_owner.as_ref())
                            .unwrap_or(supplied)
                    };
                    let parameter_origins: Vec<_> = parameter_owners
                        .iter()
                        .map(|owner| {
                            Some(mojito_types::origin::Origin::Place(
                                mojito_types::origin::OriginPlace {
                                    root: *owner,
                                    path: Vec::new(),
                                },
                            ))
                        })
                        .collect();
                    let allowed = substitute_sig_origin_with_self(
                        &signature.origin,
                        &parameter_origins,
                        self_owner.clone().map(mojito_types::origin::Origin::Place),
                    );
                    // Bundled collections intentionally abstract their private
                    // backing storage behind a public owned-interior region:
                    // List bridges its raw pointer slot to `element`, while Dict
                    // bridges its entries List to the replace-on-lookup `value`
                    // generation. Callers inherit the public region, never the
                    // implementation storage origin. `Tuple`, `MaybeUninit` and
                    // `Variant` read a compiler-private storage field where
                    // upstream casts a pointer carrying `self`'s origin. Keep
                    // this privilege at the return boundary, restricted to
                    // compiler-shipped source paths.
                    let bundled_private_storage_bridge =
                        (self.self_ty.as_ref().is_some_and(|ty| {
                            list_element(ty).is_some()
                                || dict_elements(ty).is_some()
                                || array_element(ty).is_some()
                                || mojito_types::types::optional_element(ty).is_some()
                                || mojito_types::types::owned_pointer_element(ty).is_some()
                        }) && is_bundled_collection_source(e.source.as_deref()))
                            || is_bundled_private_storage_source(e.source.as_deref());
                    if !bundled_private_storage_bridge {
                        // The returned place must be the declared origin
                        // itself: a field of a declared owner, or an element of
                        // a declared container, is a different origin.
                        if !origin_is_within(&actual, &allowed) {
                            return Err(TypeError::ReturnsReferenceToLocal);
                        }
                        if !origin_is_declared(&actual, &allowed) {
                            return Err(TypeError::ReturnOriginIncompatible);
                        }
                    }
                }
                // `expected` is the referent type for a reference-returning
                // declaration; the reference contract is retained separately.
                // Returning a place through that checked contract borrows it —
                // it does not copy/consume the referent.
                let returning_reference = self
                    .return_ref_contracts
                    .last()
                    .is_some_and(Option::is_some);
                if returning_reference && let Some(expression) = expr {
                    self.record_at(expression.source_span()).reference_value_use = Some(false);
                }
                if let Some(e) = expr
                    && !returning_reference
                    && !self.storage_conversion_borrows_source(&found, Some(expected))
                {
                    self.check_consuming(e, &found, "return value")?;
                }
                // Returning a callable *value*, or an aggregate storing a
                // closure, is an escape; returning a checked reference to
                // callable storage is not. The latter is how a nominal Tuple's
                // indexed accessor exposes a function element while the Tuple
                // owner remains live.
                // A parametric function binds none of its parameters, so it
                // converts to no return type but a generator type.
                if !returning_reference
                    && super::is_unbound_parametric_function(&found)
                    && !matches!(
                        expected.kind(),
                        TyKind::GenericFunc(_) | TyKind::Generator(_)
                    )
                {
                    return Err(TypeError::GeneratorConversion {
                        found: found.to_string(),
                        expected: expected.to_string(),
                    });
                }
                if !returning_reference
                    && (matches!(
                        found.kind(),
                        TyKind::Func(_) | TyKind::GenericFunc(_) | TyKind::Overload(_)
                    ) || holds_closure(&found))
                {
                    return Err(TypeError::ClosureEscape);
                }
                if !compatible {
                    return Err(self
                        .struct_origin_mismatch(&found, expected)
                        .unwrap_or_else(|| TypeError::TypeMismatch {
                            expected: expected.to_string(),
                            found: found.to_string(),
                            context: "return".to_string(),
                        }));
                }
                Ok(())
            }

            StmtKind::Pass => Ok(()),

            // Upstream's `kgen.param.assert` op is the form a `comptime
            // assert` denotes, and is checked as one.
            StmtKind::Expr(expr) if let Some((cond, message)) = expr.kgen_param_assert() => {
                self.check_comptime_assert(cond, Some(message)).map(drop)
            }
            StmtKind::Expr(expr) => {
                self.register_named_bindings(expr)?;
                let found = self.infer(expr)?;
                self.record_discarded_metatype(expr, &found);
                // An expression statement discards its value: a reference
                // result is not read, so it requires no copy.
                self.discarded_reference_results
                    .borrow_mut()
                    .insert(expr.source_span());
                self.record_unconsumed_temporary(expr);
                Ok(())
            }
        }
    }

    /// Check the store `place = value`, as statement or walrus, and return
    /// the type the store yields: the getter's element for a nominal
    /// subscript, else the place's.
    pub(super) fn check_set_place(&self, place: &Expr, value: &Expr) -> Result<Ty, TypeError> {
        if let Some(element) = self.check_uninit_lvalue_assignment(place, value)? {
            return Ok(element);
        }
        if let Some(root) = place_root_name(place) {
            self.check_capture_access(root, true)?;
        }
        // Nominal subscript assignment is a method call, not a raw
        // storage projection. Resolve it with the RHS present so
        // overloads, conversions, ownership conventions, origins,
        // aliases, captures, and raising behavior all use the same
        // machinery as explicit `.__setitem__(...)` syntax.
        if let Some(element) = self.check_nominal_subscript_assignment(place, value)? {
            if let ExprKind::Index { object, .. }
            | ExprKind::Slice { object, .. }
            | ExprKind::MultiIndex { object, .. } = &place.kind
                && let Ok(container) = self.origin_place(object)
            {
                self.check_result_carries_container_interior(&container, value)?;
            }
            self.record_place_write_invalidation(place.source_span(), place);
            return Ok(element);
        }
        // The place must be a writable location (a field/index chain
        // rooted at a mutable variable or `mut self`); the value must
        // keep the place's type. A width-1 SIMD target (a lane write, or
        // a scalar-alias field) additionally accepts a splatting literal.
        let target = self.check_place(place)?;
        if let ExprKind::Call { name, .. } | ExprKind::MethodCall { method: name, .. } = &place.kind
        {
            self.check_overwritten_referent(&format!("{name}(...)"), &target)?;
        }
        self.record_place_write_invalidation(place.source_span(), place);
        let reference = self.place_reference_storage(place);
        // The place's type is the assignment's expected context, so a
        // collection display materializes against it (`self.items =
        // [7, 8, 9]` stays `List[Int]` for a List-typed field).
        let found = self.infer_in_context(value, &target, true)?;
        if let Ok(destination) = self.origin_place(place) {
            self.check_result_aliases_destination(&destination, value)?;
        }
        // A store into storage that outlives this frame (a parameter
        // or `self` root) must not smuggle a frame-local loan outward
        // — the symmetric twin of the Return escape check. Nominal
        // subscript assignment (early-returned above) needs no twin:
        // a `List[ref T]` subscript reaches the referent only
        // (augmented writes), and handle replacement or ref-append is
        // not offered by any overload, so no collection store can
        // install a frame-local handle.
        self.check_outward_store(place, value, &found, reference.as_ref())?;
        if let Some(expected_reference) = &reference {
            if expected_reference.mutability != mojito_types::origin::Mutability::Mutable {
                return Err(TypeError::ImmutableBinding(
                    "immutable reference field".to_string(),
                ));
            }
            // A write-through replaces the referent's value: run the
            // referent's consuming/copy analysis, which out-self
            // initialization deliberately skips — a `^` transfer stays a
            // move, and a Copyable place read records its copy so the
            // lowering runs the lifecycle instead of sharing the source's
            // storage.
            if !self.storage_conversion_borrows_source(&found, Some(&target)) {
                self.check_consuming(value, &found, "assignment target")?;
            }
        }
        let ok = self.record_implicit_conversion(value, &found, &target)?;
        if !ok {
            if let Some(mismatch) = self.struct_origin_mismatch(&found, &target) {
                return Err(mismatch);
            }
            return Err(TypeError::TypeMismatch {
                expected: target.to_string(),
                found: found.to_string(),
                context: "assignment target".to_string(),
            });
        }
        // Existing out-self initialization permits a non-Copyable
        // generic parameter to be installed without spelling a second
        // source-level transfer. Preserve that constructor convention;
        // this marker is needed only for an actual Copyable place read.
        if reference.is_none()
            && self.is_copyable(&found)
            && !self.storage_conversion_borrows_source(&found, Some(&target))
        {
            self.check_consuming(value, &found, "assignment target")?;
        }
        Ok(target)
    }

    /// Check one function declaration: an ordinary (possibly nested) `def`
    /// statement, or (`lambda = true`) the hidden definition synthesized for a
    /// lambda expression. Lambda mode differs only where current Mojo differs:
    /// an omitted capture list imm-captures free variables by default, an
    /// explicit capture-all convention or a lambda-owned parameter list forces
    /// a capturing environment, and the fixed-`None` omitted return type is
    /// named in the body mismatch diagnostic.
    ///
    /// A function's own `Origin` binders resolve in its signature and body
    /// exactly as a method's do (`enclosing_origin_param`), indexed after any
    /// enclosing struct and method binders.
    pub(super) fn check_def(&mut self, stmt: &Stmt, lambda: bool) -> Result<(), TypeError> {
        self.in_def_context(stmt, |this| this.check_def_inner(stmt, lambda))
    }

    /// Run `check` with `stmt`'s own parameters as the enclosing ones, and
    /// a parameter named `self` as an ordinary binding, whose own convention
    /// decides whether it is writable.
    fn in_def_context<R>(&mut self, stmt: &Stmt, check: impl FnOnce(&mut Self) -> R) -> R {
        let StmtKind::Def {
            name,
            type_params,
            params,
            ..
        } = &stmt.kind
        else {
            return check(self);
        };
        let enclosing = self.enclosing_type_params.len();
        let enclosing_decls = self.enclosing_param_decls.len();
        // The list classifies with its own origin binders in scope, as its
        // signature lowered (`c: Span[T, o]` names its sibling `o`). A list
        // that fails to classify is rejected by the signature check.
        self.enclosing_type_params
            .extend(type_params.iter().cloned());
        let classified = self
            .classify_param_list_after(name, type_params, enclosing)
            .unwrap_or_default();
        self.enclosing_param_decls.extend(classified);
        let saved_self_mutable = self.self_mutable;
        if params.iter().any(|param| param.name == "self") {
            self.self_mutable = true;
        }
        let result = check(self);
        self.self_mutable = saved_self_mutable;
        self.enclosing_type_params.truncate(enclosing);
        self.enclosing_param_decls.truncate(enclosing_decls);
        result
    }

    /// Declare every module-level `def` of `stmts` before any body is
    /// checked, as the pin resolves file-scope declarations in any order: a
    /// body calls a function declared below it, and two call each other. A
    /// signature that does not resolve here is left to its statement, which
    /// reports it; so is every later overload of its name, keeping an
    /// overload set's candidates in source order.
    fn declare_module_functions(&mut self, stmts: &[Stmt]) {
        let mut deferred = HashSet::new();
        for stmt in stmts {
            let StmtKind::Def { name, .. } = &stmt.kind else {
                continue;
            };
            if deferred.contains(name) || self.predeclared_functions.contains(&stmt.source_span()) {
                continue;
            }
            let declared = self
                .in_def_context(stmt, |this| this.def_signature(stmt, false))
                .and_then(|signature| self.bind_declared_def(stmt, signature));
            if declared.is_err() {
                deferred.insert(name.clone());
            }
        }
    }

    /// Binds module `def` `stmt` ahead of its statement by its declared
    /// `signature`, which its statement does not bind again.
    fn bind_declared_def(&mut self, stmt: &Stmt, signature: DefSignature) -> Result<(), TypeError> {
        self.bind_def(stmt, false, &signature)?;
        self.publish_def_constraints(stmt, &signature.decls, signature.clauses);
        self.predeclared_functions.insert(stmt.source_span());
        Ok(())
    }

    /// Ends the module's demand order: no module `def` or method of a
    /// struct `stmts` declares is pending any more.
    fn settle_pending_declarations(&mut self, stmts: &[Stmt]) {
        self.pending_functions.clear();
        self.demanded_functions.borrow_mut().clear();
        self.comptime_aliases.settle_all();
        self.traits.settle_all();
        self.structs.settle_all();
        for statement in stmts {
            if let StmtKind::Struct { name, .. } = &statement.kind
                && let Some(info) = self.structs.get_mut(name)
            {
                info.methods.settle_all();
                info.settle_types();
            }
        }
    }

    /// Module alias `statement` registered by `register` as a declaration
    /// item ([`Self::with_demands`]), its own registration under way while
    /// the name is pending: every attempt starts without the entry an
    /// earlier one registered, and a result `settled` holds for leaves the
    /// name pending no more.
    fn register_alias_demanded<R>(
        &mut self,
        driver: &mut DemandDriver<'_>,
        statement: &Stmt,
        register: fn(&mut Self, &Stmt) -> Result<R, TypeError>,
        settled: fn(&R) -> bool,
    ) -> Result<R, TypeError> {
        let StmtKind::Comptime { name, .. } = &statement.kind else {
            return register(self, statement);
        };
        let fresh = !self.comptime_aliases.registered(name);
        let demand = Demand::Alias(name.clone());
        let begun = self.comptime_aliases.is_pending(name) && driver.begin(demand);
        let registered = self.with_demands(driver, None, |this| {
            if fresh {
                this.comptime_aliases.remove(name);
            }
            register(this, statement)
        });
        if begun {
            driver.end();
        }
        if registered.as_ref().is_ok_and(settled) {
            self.comptime_aliases.settle(name);
        }
        registered
    }

    /// Trait `statement` checked as a declaration item
    /// ([`Self::with_demands`]), its own registration under way: every
    /// attempt starts without the entry an earlier one registered.
    fn check_trait_demanded(
        &mut self,
        driver: &mut DemandDriver<'_>,
        statement: &Stmt,
    ) -> Result<(), TypeError> {
        let StmtKind::Trait {
            name,
            refines,
            methods,
            comptime_members,
        } = &statement.kind
        else {
            return Ok(());
        };
        if !driver.begin(Demand::Trait(name.clone())) {
            return Err(TypeError::RecursiveReference(name.clone()));
        }
        let fresh = !self.traits.registered(name);
        let module = statement.module.as_deref();
        let checked = self.with_demands(driver, None, |this| {
            if fresh {
                this.traits.remove(name);
            }
            this.check_trait(name, refines, methods, comptime_members, module)
        });
        driver.end();
        if checked.is_ok() {
            self.traits.settle(name);
            self.predeclared_traits.insert(name.clone());
        }
        checked
    }

    /// Marks every module `comptime` of `stmts` that is not a trait
    /// constant pending until its alias registers or its value is found no
    /// type ([`DemandDriver`]).
    fn mark_aliases_pending(&mut self, stmts: &[Stmt]) {
        let pending: Vec<String> = stmts
            .iter()
            .filter_map(|statement| match &statement.kind {
                StmtKind::Comptime { name, .. } if !self.module_trait_constants.contains(name) => {
                    Some(name.clone())
                }
                _ => None,
            })
            .collect();
        self.comptime_aliases.begin_pending(pending);
    }

    /// Fold each module constant of `stmts` once, ahead of every
    /// declaration whose symbol spells it, each a declaration item: a
    /// function it names is typed on demand.
    fn fold_module_constants(
        &mut self,
        stmts: &[Stmt],
        driver: &mut DemandDriver<'_>,
    ) -> Result<(), TypeError> {
        stmts.iter().try_for_each(|statement| {
            self.with_demands(driver, None, |this| {
                this.fold_module_constant(statement);
                Ok(())
            })
        })
    }

    /// Drops from `deferred` every trait that has registered since it
    /// was deferred, on demand.
    fn drop_registered_traits(&self, stmts: &[Stmt], deferred: &mut Vec<usize>) {
        deferred.retain(|&index| !self.trait_statement_registered(&stmts[index]));
    }

    /// Whether trait `statement` has registered.
    fn trait_statement_registered(&self, statement: &Stmt) -> bool {
        matches!(&statement.kind, StmtKind::Trait { name, .. } if self.traits.registered(name))
    }

    /// A struct shell registered: it is pending no more, and its methods and
    /// types are pending from here on ([`DemandDriver`]).
    fn shell_registered(&mut self, declaration: &StructDeclaration<'_>) {
        self.predeclared_structs
            .insert(declaration.name.to_string());
        self.structs.settle(declaration.name);
        self.mark_methods_pending(declaration);
        if let Some(info) = self.structs.get_mut(declaration.name) {
            info.begin_types_pending();
        }
    }

    /// [`Self::check_struct_shell`] as a declaration item
    /// ([`Self::with_demands`]), its own registration under way: every
    /// attempt starts without the entry, and the deferred defaults, an
    /// earlier one registered.
    fn check_struct_shell_demanded(
        &mut self,
        driver: &mut DemandDriver<'_>,
        declaration: &StructDeclaration<'_>,
    ) -> Result<(), TypeError> {
        let name = declaration.name;
        if !driver.begin(Demand::Shell(name.to_string())) {
            return Err(TypeError::RecursiveReference(name.to_string()));
        }
        let fresh = !self.structs.registered(name);
        let checked = self.with_demands(driver, None, |this| {
            if fresh {
                this.structs.remove(name);
                this.shells_awaiting_defaults.retain(|shell| shell != name);
            }
            this.check_struct_shell(declaration)
        });
        driver.end();
        if checked.is_ok() {
            self.shell_registered(declaration);
        }
        checked
    }

    /// [`Self::check_struct_types`] serving the demands its typing records
    /// ([`Self::with_demands`]): the header, then each member not yet
    /// registered on demand, each a declaration item of its own, then the
    /// fields, all in the struct's scope.
    fn check_struct_types_demanded(
        &mut self,
        driver: &mut DemandDriver<'_>,
        declaration: &StructDeclaration<'_>,
    ) -> Result<(), TypeError> {
        let name = declaration.name;
        if driver.typed(name) {
            return Ok(());
        }
        self.check_struct_header_demanded(driver, declaration)?;
        let (_, saved) = self.enter_struct_scope(declaration)?;
        let mut seen = HashSet::new();
        let checked = self
            .struct_members_of(declaration)
            .into_iter()
            .try_for_each(|(member, default)| {
                if !seen.insert(member.name.clone()) {
                    return Err(TypeError::Redeclaration(member.name));
                }
                self.check_struct_member_demanded(driver, declaration, &member, default)
            })
            .and_then(|()| self.check_struct_fields_demanded(driver, declaration));
        self.exit_struct_scope(saved);
        checked?;
        driver.types_registered(name);
        if let Some(info) = self.structs.get_mut(name) {
            info.settle_types();
        }
        Ok(())
    }

    /// [`Self::check_struct_header`] as a declaration item, once: every
    /// attempt starts from the shell's own parameters, to which it adds
    /// the struct's `where` clauses, and a failure restores them.
    fn check_struct_header_demanded(
        &mut self,
        driver: &mut DemandDriver<'_>,
        declaration: &StructDeclaration<'_>,
    ) -> Result<(), TypeError> {
        let name = declaration.name;
        if driver.headed(name) {
            return Ok(());
        }
        if !driver.begin(Demand::Header(name.to_string())) {
            return Err(TypeError::RecursiveReference(name.to_string()));
        }
        let params = self.structs.get(name).map(|info| info.params.clone());
        let reset = |this: &mut Self| {
            if let (Some(params), Some(info)) = (&params, this.structs.get_mut(name)) {
                info.params.clone_from(params);
            }
        };
        let checked = self.with_demands(driver, None, |this| {
            reset(this);
            this.check_struct_header(declaration)
        });
        driver.end();
        match checked {
            Ok(()) => driver.header_registered(name),
            Err(_) => reset(self),
        }
        checked
    }

    /// [`Self::check_struct_member_of`] as a declaration item, its own
    /// registration under way, in the struct's entered scope; a member a
    /// demand registered is done.
    fn check_struct_member_demanded(
        &mut self,
        driver: &mut DemandDriver<'_>,
        declaration: &StructDeclaration<'_>,
        member: &mojito_ast::ast::StructComptime,
        default: bool,
    ) -> Result<(), TypeError> {
        let name = declaration.name;
        if self
            .structs
            .get(name)
            .is_some_and(|info| info.member_registered(&member.name))
        {
            return Ok(());
        }
        let demand = Demand::Member {
            owner: name.to_string(),
            name: member.name.clone(),
        };
        if !driver.begin(demand.clone()) {
            return Err(demand.recursive_reference());
        }
        let checked = self.with_demands(driver, None, |this| {
            this.check_struct_member_of(declaration, member, default)
        });
        driver.end();
        checked
    }

    /// [`Self::check_struct_fields`] as a declaration item, its own
    /// registration under way, in the struct's entered scope.
    fn check_struct_fields_demanded(
        &mut self,
        driver: &mut DemandDriver<'_>,
        declaration: &StructDeclaration<'_>,
    ) -> Result<(), TypeError> {
        let name = declaration.name;
        if driver.fielded(name) {
            return Ok(());
        }
        let demand = Demand::Fields(name.to_string());
        if !driver.begin(demand.clone()) {
            return Err(demand.recursive_reference());
        }
        let generated = self.generated_declaration.get();
        let checked = self.with_demands(driver, None, |this| this.check_struct_fields(declaration));
        self.generated_declaration.set(generated);
        driver.end();
        if checked.is_ok() {
            driver.fields_registered(name);
        }
        checked
    }

    /// Registers `part` of module struct `owner`, a demanded member or its
    /// fields, after its header, in the struct's scope, through
    /// `register`. A struct whose shell has not registered, or that
    /// conforms to a trait of the module still registering, waits for its
    /// own phase, and so does a part whose registration fails, unless it
    /// is the pin's recursive reference.
    fn serve_struct_part(
        &mut self,
        driver: &mut DemandDriver<'_>,
        owner: &str,
        part: Demand,
        register: impl FnOnce(
            &mut Self,
            &mut DemandDriver<'_>,
            &StructDeclaration<'_>,
        ) -> Result<(), TypeError>,
    ) -> Result<(), TypeError> {
        let Some(declaration) = driver
            .struct_declaration(owner)
            .filter(|_| !driver.typed(owner) && self.predeclared_structs.contains(owner))
        else {
            driver.give_up(part);
            return Ok(());
        };
        let conforms_to_pending = trait_entry_names(declaration.conforms)
            .any(|name| self.traits.is_pending(name) && !self.traits.registered(name));
        if conforms_to_pending {
            driver.give_up(part);
            return Ok(());
        }
        let saved = self.leave_struct_scope();
        let generated = self.generated_declaration.replace(false);
        let checked = self
            .check_struct_header_demanded(driver, &declaration)
            .and_then(|()| {
                let (_, entered) = self.enter_struct_scope(&declaration)?;
                let registered = register(self, driver, &declaration);
                self.exit_struct_scope(entered);
                registered
            });
        self.generated_declaration.set(generated);
        self.exit_struct_scope(saved);
        match checked {
            Ok(()) => Ok(()),
            Err(error @ TypeError::RecursiveReference(_)) => Err(error),
            Err(_) => {
                driver.give_up(part);
                Ok(())
            }
        }
    }

    #[allow(
        clippy::cognitive_complexity,
        clippy::too_many_lines,
        reason = "TODO: split this pass"
    )]
    fn check_def_inner(&mut self, stmt: &Stmt, lambda: bool) -> Result<(), TypeError> {
        let StmtKind::Def {
            name,
            type_params,
            params,
            captures,
            ret: ret_anno,
            ret_reference,
            body,
            decorators,
            ..
        } = &stmt.kind
        else {
            return Err(TypeError::InvariantViolation(
                "check_def requires a function declaration".to_string(),
            ));
        };
        // A predeclared function's signature resolves again here, where the
        // module constants above the statement have recorded the
        // conversions their reads take; its binding stays the
        // predeclaration's, and the body's finalized type replaces it.
        let predeclared = !lambda
            && self.function_bases.is_empty()
            && self.predeclared_functions.remove(&stmt.source_span());
        let signature = self.def_signature(stmt, lambda)?;
        if !predeclared {
            self.bind_def(stmt, lambda, &signature)?;
        }
        if !lambda && !self.function_bases.is_empty() {
            self.record_nested_symbol(stmt);
            self.list_nested_application(stmt);
        }
        let DefSignature {
            symbol,
            decls,
            param_tys,
            ret_ty,
            function_assumptions,
            ref_return,
            declared_error,
            unavailable,
            fn_ty,
            ..
        } = signature;
        let DefShape {
            regular,
            caller_regular,
            named_result,
            ..
        } = def_shape(params);
        if let Some(error) =
            self.builtin_signature_rejection(decorators, params, &param_tys, &ret_ty)
        {
            return Err(error);
        }
        // Type parameters are in scope while checking the body (as bare
        // `T`), and value parameters as the typed references a dependent
        // parameter expression names (`Buf[n + 1]`).
        // The body reads every value binder the function declares, an
        // origin's `mut=` binder included, as upstream's body is emitted with
        // its whole declared list in scope.
        let declared = match fn_ty.kind() {
            TyKind::GenericFunc(generic) => generic.decls.clone(),
            _ => decls.clone(),
        };
        self.push_param_scope(&declared);
        let capture_policy = if self.function_bases.is_empty() {
            if captures.is_some() {
                self.pop_param_scope();
                return Err(TypeError::Unsupported(
                    "unified capture lists are valid only on nested functions".to_string(),
                ));
            }
            None
        } else {
            let mut entries = HashMap::new();
            let mut checked_captures = Vec::new();
            if let Some(captures) = captures {
                for capture in &captures.entries {
                    if let Err(error) = self.check_capture_access(&capture.name, false) {
                        self.pop_param_scope();
                        return Err(error);
                    }
                    let Some(scope) = self.binding_scope(&capture.name) else {
                        self.pop_param_scope();
                        return Err(TypeError::UndefinedVariable(capture.name.clone()));
                    };
                    if scope == 0 {
                        self.pop_param_scope();
                        return Err(TypeError::Unsupported(format!(
                            "module binding '{}' is not a closure capture",
                            capture.name
                        )));
                    }
                    if capture.kind == mojito_ast::ast::CaptureKind::Mut
                        && !self.is_binding_mutable(&capture.name)
                    {
                        self.pop_param_scope();
                        return Err(TypeError::ImmutableBinding(capture.name.clone()));
                    }
                    if let Err(error) = self.check_capture_capability(&capture.name, capture.kind) {
                        self.pop_param_scope();
                        return Err(error);
                    }
                    let binding = self.lookup_owner(&capture.name).ok_or_else(|| {
                        TypeError::InvariantViolation(format!(
                            "capture '{}' lost its checked binding",
                            capture.name
                        ))
                    })?;
                    let ty = self.lookup(&capture.name).cloned().ok_or_else(|| {
                        TypeError::InvariantViolation(format!(
                            "capture '{}' lost its checked storage type",
                            capture.name
                        ))
                    })?;
                    checked_captures.push(self.checked_capture(
                        &capture.name,
                        binding,
                        ty,
                        capture.kind,
                    ));
                    entries.insert(capture.name.clone(), capture.kind);
                }
            }
            self.record_at(stmt.source_span()).captures = Some(checked_captures);
            Some(CapturePolicy {
                base: self.scopes.len(),
                function_name: name.clone(),
                declaration: stmt.source_span(),
                entries,
                // A lambda with the capture list omitted entirely imm-captures
                // its free variables; an explicit `{}` keeps the no-default
                // policy and rejects them.
                default: captures.as_ref().and_then(|list| list.default).or_else(|| {
                    (lambda && captures.is_none()).then_some(mojito_ast::ast::CaptureKind::Imm)
                }),
                lambda,
            })
        };
        // The body assumes every clause of its generator, a `mut=`
        // binder's included, over the whole declared list.
        let mut known = self.declared_propositions(
            fn_ty
                .as_generic_func()
                .map_or(decls.as_slice(), |generic| generic.decls.as_slice()),
        );
        known.extend(function_assumptions);
        self.push_assumptions(known);
        // A parameter typed by a dependent pack projection (`values.Ts[index]`
        // in a `Tuple.consume_elements` handler) is opaque inside the user's
        // handler body, as upstream: the pack's `Movable` bound is all the
        // body may use of it. Generated (`$`) clones bind the concrete
        // element instead. An element of a pack in scope (`x: Ts[0]`), or of
        // a type's raw-list member (`x: TypeList[Trait=AnyType,
        // T._types]()[0]`), keeps its dependent type, whose capabilities are
        // the list's element trait, as does a generator's application (`x:
        // G[Int]`), whose capabilities are its generator type's result, and
        // a conditional type (`x: Int if n > 0 else Float64`), whose
        // capabilities are those both its arms have.
        let opaque_params: Vec<Option<Ty>> = params
            .iter()
            .zip(&param_tys)
            .map(|(param, ty)| {
                (!name.contains('$')
                    && param.kind == mojito_ast::ast::ParamKind::Regular
                    && matches!(ty.kind(), TyKind::Dependent(dependent)
                    if !dependent.pack_element().is_some_and(|(list, _)| {
                        self.pack_in_scope(list)
                            || matches!(
                                list.kind(),
                                mojito_types::param_expr::ParamKind::TypeMember { .. }
                            )
                    }) && !matches!(
                        dependent.expr().kind(),
                        mojito_types::param_expr::ParamKind::BindParams { .. }
                            | mojito_types::param_expr::ParamKind::Op {
                                op: ParamOp::Cond,
                                ..
                            }
                    )))
                .then(|| {
                    TyKind::Param {
                        binder: synthetic_binder(&dependent_projection_spelling(&param.ty)),
                        bounds: vec!["Movable".to_string()],
                        callable_bound: None,
                        trait_param: None,
                    }
                    .into()
                })
            })
            .collect();
        for (param, (ty, opaque)) in param_tys.iter().zip(&opaque_params).enumerate() {
            let site = mojito_checked::checked::AnnotationSite::FunctionParam {
                module: stmt.module.clone(),
                declaration: stmt.span,
                syntax: stmt.syntax_id,
                param,
            };
            // A positional variadic pack (`var *values: T`) is never linear:
            // upstream destroys its elements implicitly (a `**kwargs` pack
            // stays linear).
            let verdict = if params[param].kind == mojito_ast::ast::ParamKind::Variadic {
                None
            } else if let Some(opaque) = opaque {
                self.archetype_verdict(opaque)
            } else {
                self.destruction_verdict(ty)
            };
            self.record_declaration_verdict(site, verdict);
        }
        let module_level = self.function_bases.is_empty() && !lambda;
        let (nested_symbol, nested_binders) = if module_level {
            (
                Some(symbol.clone()),
                Some(self.self_decls.iter().chain(&decls).cloned().collect()),
            )
        } else {
            self.nested_body_scope(name, lambda, captures.is_some(), &decls)
                .map_or((None, None), |(symbol, binders)| (symbol, Some(binders)))
        };
        self.enter_nested_scope(nested_symbol, nested_binders, body);
        self.push_scope();
        self.function_bases.push(self.scopes.len() - 1);
        if let Some(policy) = capture_policy {
            self.capture_contexts.borrow_mut().push(policy);
        }
        self.raising_context.push(declared_error);
        let mut result = Ok(());
        // A module-level body is a carry site: its parameter bindings, its
        // frames, and its inference are what the previous pass recorded for
        // it, or what this pass records.
        let site = (module_level && self.carries_bodies()).then(|| stmt.source_span());
        let carried = site.as_ref().is_some_and(|key| self.carry_body(key, name));
        let site_start = if carried {
            None
        } else {
            site.as_ref().map(|key| self.enter_body_site(key))
        };
        if carried {
            // Nothing to bind or infer: the pops below balance the pushes above.
        } else {
            result = self.declare_value_parameters(&declared);
            if result.is_ok() {
                for (slot, ((param, ty), opaque)) in params
                    .iter()
                    .zip(&param_tys)
                    .zip(&opaque_params)
                    .enumerate()
                {
                    let bind_ty = match param.kind {
                        mojito_ast::ast::ParamKind::Variadic => {
                            mojito_types::types::variadic_collector_type(
                                ty.clone(),
                                param.convention,
                            )
                        }
                        mojito_ast::ast::ParamKind::KwVariadic => self.kwargs_collector_ty(
                            ty.clone(),
                            &format!("keyword collector '{}'", param.name),
                        )?,
                        mojito_ast::ast::ParamKind::Regular => {
                            opaque.clone().unwrap_or_else(|| ty.clone())
                        }
                    };
                    // Duplicate parameter names are a redeclaration.
                    result = self.declare_with_mutability(
                        &param.name,
                        bind_ty.clone(),
                        param.kind == mojito_ast::ast::ParamKind::KwVariadic
                            || matches!(
                                param.convention,
                                Some(mojito_ast::ast::ArgConvention::Out)
                            )
                            || ref_parameter_is_writable(param, &self.enclosing_param_decls, self),
                    );
                    if result.is_ok() {
                        self.record_owned_pack(&param.name, param.kind, param.convention);
                    }
                    if result.is_ok()
                        && matches!(param.convention, Some(mojito_ast::ast::ArgConvention::Ref))
                    {
                        let binder =
                            self.reference_parameter_struct_binder(param.origin.as_deref());
                        self.register_reference_parameter(
                            &param.name,
                            bind_ty.clone(),
                            ref_parameter_is_writable(param, &self.enclosing_param_decls, self),
                            binder,
                        );
                        self.register_reference_binder(
                            &param.name,
                            param.convention,
                            param.origin.as_deref(),
                            slot,
                        );
                    }
                    if result.is_ok()
                        && self.type_carries_loans(&bind_ty)
                        && let Some(owner) = self.lookup_owner(&param.name)
                    {
                        self.set_aggregate_origins(
                            &param.name,
                            vec![mojito_types::origin::Origin::Place(
                                mojito_types::origin::OriginPlace {
                                    root: owner,
                                    path: Vec::new(),
                                },
                            )],
                        );
                    }
                    if result.is_err() {
                        break;
                    }
                }
            }
            // A function body is a fresh loop context: `break`/`continue`
            // do not cross into a nested `def`.
            if result.is_ok() {
                let owners: Vec<_> = caller_regular
                    .iter()
                    .map(|param| {
                        self.lookup_owner(&param.name)
                            .expect("bound function parameter")
                    })
                    .collect();
                let base = *self
                    .function_bases
                    .last()
                    .expect("function scope is active");
                let mut allowed: std::collections::HashSet<_> = owners.iter().copied().collect();
                // Variadic collectors are parameters too (see the method
                // twin in declarations.rs).
                allowed.extend(
                    params
                        .iter()
                        .filter(|param| param.kind != mojito_ast::ast::ParamKind::Regular)
                        .filter_map(|param| self.lookup_owner(&param.name)),
                );
                // A nested def can reach the enclosing callable's outliving
                // storage (`self`, parameters) through captures; stores
                // into those owners face the same store-outward rule, with
                // this def's own frame deciding source locality.
                if let Some((_, enclosing)) = self.aggregate_escape_contexts.last() {
                    allowed.extend(enclosing.iter().copied());
                }
                self.aggregate_escape_contexts.push((base, allowed));
                // A nested `def`'s bindings, its `out` result among them, in
                // declaration order.
                if !module_level && !lambda {
                    let declared = regular
                        .iter()
                        .map(|param| {
                            self.lookup_owner(&param.name)
                                .expect("bound function parameter")
                        })
                        .collect();
                    self.nested_def_params
                        .borrow_mut()
                        .insert(stmt.source_span(), declared);
                }
                self.transfer_frames.borrow_mut().push(TransferFrame {
                    callable: name.clone(),
                    param_owners: owners.clone(),
                    param_borrowed: caller_regular
                        .iter()
                        .map(|param| {
                            matches!(
                                param.convention,
                                Some(
                                    mojito_ast::ast::ArgConvention::Mut
                                        | mojito_ast::ast::ArgConvention::Ref
                                )
                            )
                        })
                        .collect(),
                    self_owner: None,
                    value_callables: decls
                        .iter()
                        .filter_map(|decl| match decl {
                            ParamDecl::Value { name, .. } if decl.binds_callables() => {
                                Some(name.trim_start_matches('*').to_string())
                            }
                            _ => None,
                        })
                        .collect(),
                    effects: Vec::new(),
                    recorded: Vec::new(),
                    latent_escapes: false,
                    call_throughs: Vec::new(),
                });
                self.raise_observation_frames
                    .borrow_mut()
                    .push((self.handled_raise_depth, false));
                self.return_ref_contracts
                    .push(ref_return.map(|signature| (signature, owners, None)));
                self.return_annotations.push(Self::body_return_annotation(
                    ret_anno.as_ref(),
                    ret_reference.as_ref(),
                    name,
                ));
                self.named_result_context.push(if named_result.is_some() {
                    super::BodyResult::Named
                } else {
                    super::BodyResult::Returned
                });
                self.deferred_result_bodies
                    .push(matches!(ret_ty.kind(), TyKind::KgenDeferred));
                if module_level {
                    self.pack_element_views.borrow_mut().clear();
                }
                count_body_inference(!decls.is_empty(), || name.clone());
                // A nested `def` or a lambda lifts under its enclosing
                // declaration.
                let enclosing = if module_level {
                    self.lifting_owner.replace(symbol)
                } else {
                    self.lifting_owner.clone()
                };
                result = self.check_block(body, Some(&ret_ty), false);
                if result.is_ok()
                    && let Some(error) = self.builtin_call_rejection(decorators, body)
                {
                    result = Err(error);
                }
                self.lifting_owner = enclosing;
                self.named_result_context.pop();
                self.deferred_result_bodies.pop();
                self.return_annotations.pop();
                self.return_ref_contracts.pop();
                self.raise_observation_frames.borrow_mut().pop();
                if let Some(frame) = self.transfer_frames.borrow_mut().pop() {
                    if module_level {
                        self.top_level_callables
                            .borrow_mut()
                            .insert(frame.callable.clone());
                    }
                    if !frame.effects.is_empty() {
                        self.transfer_effects
                            .borrow_mut()
                            .insert(frame.callable.clone(), frame.effects);
                    }
                    if !frame.call_throughs.is_empty() {
                        self.call_through_effects
                            .borrow_mut()
                            .insert(frame.callable, frame.call_throughs);
                    }
                }
                self.aggregate_escape_contexts.pop();
            }
        }
        if let (Some(key), Some(start)) = (site, site_start) {
            self.leave_body_site(key, name, &start);
        }
        // A function with a non-`None` return type must return on every
        // path (falling off the end would yield `None`).
        let reach = |stmt: &Stmt| self.stmt_reach(stmt);
        if result.is_ok()
            && unavailable.is_none()
            && named_result.is_none()
            && ret_ty != TyKind::None
            && !definitely_returns(body, &reach)
        {
            result = Err(TypeError::MissingReturn(name.clone()));
        }
        if result.is_ok()
            && let Some(named_result) = named_result
            && !definitely_initializes_named_result(body, &named_result.name, &reach)
        {
            result = Err(TypeError::MissingReturn(name.clone()));
        }
        // A lambda is thin only when it captures nothing, writes no explicit
        // capture-all convention, and owns no parameter list; `{imm}` with
        // zero actual captures is still a closure, while an omitted list
        // (whose imm default lives only in the policy) and an explicit `{}`
        // both stay thin when nothing was captured.
        let lambda_forces_closure = lambda
            && (captures.as_ref().is_some_and(|list| list.default.is_some())
                || !type_params.is_empty());
        let captures_list = captures.is_some();
        if result.is_ok() {
            let captures = self
                .fact(&stmt.source_span(), |facts| facts.captures.as_ref())
                .unwrap_or_default();
            let concrete = mojito_types::origin::CaptureOriginSet::concrete(
                captures
                    .iter()
                    .flat_map(|capture| capture.origins.iter().cloned()),
            );
            // A capture-list closure or capturing lambda that captures is
            // its storage struct, as upstream's `emitClosure` returns the
            // storage.
            let storage_backed = (lambda || captures_list) && !captures.is_empty();
            let finalized = if storage_backed {
                let collector = def_shape(params).variadic_idx.map(|index| {
                    mojito_checked::checked::CheckedCollector {
                        name: params[index].name.clone(),
                        convention: params[index].convention,
                    }
                });
                let parameters_by_address = params
                    .iter()
                    .zip(&param_tys)
                    .filter(|(param, _)| {
                        !matches!(param.convention, Some(mojito_ast::ast::ArgConvention::Out))
                    })
                    .map(|(param, ty)| {
                        param.kind == mojito_ast::ast::ParamKind::Regular
                            && self.declared_by_address(param.convention, ty)
                    })
                    .collect();
                let storage = self.closure_storage(
                    &captures,
                    collector,
                    with_callable_environment(
                        fn_ty,
                        mojito_types::origin::CallableEnvironment::Capturing(concrete),
                    ),
                    parameters_by_address,
                );
                self.record_at(stmt.source_span()).closure_storage = Some(Box::new(storage));
                self.register_closure_storage(&stmt.source_span())
                    .ok_or_else(|| {
                        TypeError::InvariantViolation(format!(
                            "closure '{name}' records no storage"
                        ))
                    })?
            } else {
                with_callable_environment(
                    fn_ty,
                    if lambda_forces_closure || !captures.is_empty() {
                        mojito_types::origin::CallableEnvironment::Capturing(concrete)
                    } else {
                        mojito_types::origin::CallableEnvironment::Thin
                    },
                )
            };
            let function_scope = *self
                .function_bases
                .last()
                .expect("function scope remains active through finalization");
            if let Some(existing) = function_scope
                .checked_sub(1)
                .and_then(|scope| self.scopes.get_mut(scope))
                .and_then(|scope| scope.get_mut(name))
                && !matches!(existing.kind(), TyKind::Overload(_))
            {
                *existing = finalized.clone();
            }
            self.declaration_types.borrow_mut().insert(
                mojito_checked::checked::AnnotationSite::FunctionType {
                    module: stmt.module.clone(),
                    declaration: stmt.span,
                    syntax: stmt.syntax_id,
                },
                finalized,
            );
        }
        // Name the fixed-`None` rule when a lambda without `-> T` returns a
        // value, instead of the bare return mismatch.
        if lambda
            && ret_anno.is_none()
            && let Err(TypeError::TypeMismatch {
                expected,
                found,
                context,
            }) = &result
            && context == "return"
            && expected == "None"
        {
            result = Err(TypeError::TypeMismatch {
                expected: expected.clone(),
                found: found.clone(),
                context: "the lambda body (an omitted lambda return type is fixed to 'None', \
                          never inferred)"
                    .to_string(),
            });
        }
        self.pop_scope();
        self.function_bases.pop();
        self.leave_nested_scope();
        if !self.function_bases.is_empty() {
            self.capture_contexts.borrow_mut().pop();
        }
        self.raising_context.pop();
        self.pop_assumptions();
        self.pop_param_scope();
        result
    }

    /// The storage struct of a closure capturing `captures`, as upstream's
    /// `liftClosure` declares it: an owned field holding a `var` or moved
    /// capture's value, and a reference field to a reference capture's
    /// referent, which is a captured sibling closure's own storage, written
    /// through when the sibling's call writes it. Its copyability and
    /// passabilities meet its captures', a reference capture contributing
    /// its referent's. It conforms to `contract`, the closure trait, and its
    /// `__call__` witness forwards each parameter by `parameters_by_address`.
    fn closure_storage(
        &self,
        captures: &[mojito_checked::checked::CheckedCapture],
        collector: Option<mojito_checked::checked::CheckedCollector>,
        contract: Ty,
        parameters_by_address: Vec<bool>,
    ) -> mojito_checked::checked::CheckedClosureStorage {
        use mojito_ast::ast::CaptureKind;
        use mojito_checked::checked::{StoragePassability, StorageReference};
        use mojito_types::origin::{Mutability, Origin, OriginParamId, OriginPlace};
        let mut origin_arguments = Vec::new();
        let fields: Vec<_> = captures
            .iter()
            .map(|capture| {
                // A capture of a `ref` binding holds its referent.
                let ty = match capture.ty.kind() {
                    TyKind::Ref(reference) if self.owner_binds_reference(capture.binding) => {
                        reference.referent.clone()
                    }
                    _ => capture.ty.clone(),
                };
                let reference = match capture.kind {
                    CaptureKind::Copy | CaptureKind::Move => None,
                    CaptureKind::Imm | CaptureKind::Mut | CaptureKind::Ref => {
                        let writes = self
                            .sibling_storage(capture)
                            .map_or(capture.kind != CaptureKind::Imm, |sibling| sibling.writes);
                        let origin = OriginParamId(origin_arguments.len() as u32);
                        origin_arguments.push(Origin::Place(OriginPlace {
                            root: capture.binding,
                            path: Vec::new(),
                        }));
                        Some(StorageReference {
                            mutability: if writes {
                                Mutability::Mutable
                            } else {
                                Mutability::Immutable
                            },
                            origin,
                        })
                    }
                };
                mojito_checked::checked::CheckedStorageField {
                    name: capture.name.clone(),
                    by_address: capture.kind == CaptureKind::Copy && self.memory_only(&ty),
                    ty,
                    reference,
                }
            })
            .collect();
        mojito_checked::checked::CheckedClosureStorage {
            writes: fields.iter().any(|field| {
                field
                    .reference
                    .is_none_or(|reference| reference.mutability != Mutability::Immutable)
            }),
            copyable: captures
                .iter()
                .all(|capture| capture.kind != CaptureKind::Move || self.is_copyable(&capture.ty)),
            passability: if !fields.iter().all(|field| {
                self.register_passability(&field.ty) == super::traits::RegisterPassability::Proven
            }) {
                StoragePassability::MemoryOnly
            } else if fields
                .iter()
                .all(|field| self.is_trivial_register_passable(&field.ty))
            {
                StoragePassability::TriviallyRegisterPassable
            } else {
                StoragePassability::RegisterPassable
            },
            name: String::new(),
            fields,
            origin_arguments,
            contract,
            collector,
            uses: None,
            parameters_by_address,
        }
    }

    /// The storage of the sibling closure `capture` captures: the
    /// declaration its binding names, when its type is that closure's
    /// storage struct.
    fn sibling_storage(
        &self,
        capture: &mojito_checked::checked::CheckedCapture,
    ) -> Option<mojito_checked::checked::CheckedClosureStorage> {
        let (name, _) = capture.ty.kind().as_non_pointer_struct()?;
        let site = self.closure_sites.get(name.as_str())?;
        (self.fact(site, |facts| facts.statement_binding.as_ref()) == Some(capture.binding))
            .then(|| self.fact(site, |facts| facts.closure_storage.as_deref()))
            .flatten()
    }

    /// Resolve a function declaration's signature: its parameters, result,
    /// `where` clauses, raised error, and the callable type a call site
    /// binds. The binders' scope is pushed while the signature resolves and
    /// popped before this returns.
    fn def_signature(&mut self, stmt: &Stmt, lambda: bool) -> Result<DefSignature, TypeError> {
        let StmtKind::Def {
            name,
            params,
            ret: ret_anno,
            keyword_only,
            body,
            decorators,
            ..
        } = &stmt.kind
        else {
            return Err(TypeError::InvariantViolation(
                "check_def requires a function declaration".to_string(),
            ));
        };
        if lambda && self.function_bases.is_empty() {
            return Err(TypeError::Unsupported(
                "lambda expressions outside a function body".to_string(),
            ));
        }
        reject_default_lambdas(params)?;
        if RESERVED_FUNCTION_NAMES.contains(&name.as_str()) {
            return Err(TypeError::ReservedName(name.clone()));
        }
        super::declarations::check_operator_function(name)?;
        if self.structs.contains_key(name) {
            return Err(TypeError::Redeclaration(name.clone()));
        }
        // Current Mojo restricts the `deinit` convention to struct method
        // arguments; free functions, nested functions, and lambdas take
        // ownership with `var` instead.
        let unavailable = self
            .check_decorators(DecoratorSite::Function, decorators)?
            .unavailable
            .map(|unavailable| unavailable.message(name));
        // An unavailable function declares a signature only: its body is
        // the one `...` upstream requires.
        if unavailable.is_some()
            && body
                .iter()
                .any(|statement| !matches!(statement.kind, StmtKind::Pass))
        {
            return Err(TypeError::InvalidDecorator(
                "unexpected function body in @unavailable function declaration, use '...'"
                    .to_string(),
            ));
        }
        if let Some(param) = params
            .iter()
            .find(|p| p.convention == Some(mojito_ast::ast::ArgConvention::Deinit))
        {
            return Err(TypeError::Unsupported(format!(
                "the 'deinit' convention on parameter '{}' is only valid on struct \
                 method arguments; take ownership with 'var' instead",
                param.name
            )));
        }
        let shape = def_shape(params);
        if shape.out_results > 1 {
            return Err(TypeError::Unsupported(
                "multiple named 'out' results".to_string(),
            ));
        }
        if shape.named_result.is_some() && ret_anno.is_some() {
            return Err(TypeError::Unsupported(
                "a function cannot declare both a named result and '->' return type".to_string(),
            ));
        }
        let required = required_mask(
            &shape.caller_regular,
            effective_keyword_only_index(params, *keyword_only, shape.variadic_idx),
        )?;
        // Two overloads of one name are two declarations, so each owns its
        // binders under its own declaration-relative owner; the symbol a
        // call to it spells is spelled once from its typed signature.
        if !self.function_bases.is_empty()
            || !self
                .overload_sets
                .function_is_overloaded(name, params.len())
        {
            return self.def_signature_owned_by(stmt, &shape, name, unavailable, required);
        }
        let site = mojito_checked::checked::GenericSite::Function {
            module: stmt.module.clone(),
            declaration: stmt.span,
            syntax: stmt.syntax_id,
        };
        let owner = self.module_def_owner(name, stmt.source_span());
        let mut signature =
            self.def_signature_owned_by(stmt, &shape, &owner, unavailable, required)?;
        let recorded = self.declaration_symbols.borrow().get(&site).cloned();
        if let Some(symbol) = recorded {
            signature.symbol = symbol;
        } else {
            signature.symbol = callable_lowered_name(name, &signature.fn_ty).ok_or_else(|| {
                TypeError::InvariantViolation(format!("overload '{name}' has no callable type"))
            })?;
            self.declaration_symbols
                .borrow_mut()
                .insert(site, signature.symbol.clone());
        }
        Ok(signature)
    }

    /// The binder owner of module `def` `name` declared at `span`: its
    /// position among the module's `def`s of that name, in source order.
    fn module_def_owner(&mut self, name: &str, span: SourceSpan) -> String {
        let spans = self.module_defs.entry(name.to_string()).or_default();
        let ordinal = spans
            .iter()
            .position(|seen| *seen == span)
            .unwrap_or_else(|| {
                spans.push(span);
                spans.len() - 1
            });
        mojito_symbol::symbol::declaration_owner(name, ordinal)
    }

    /// [`Self::def_signature`] with the declaration's binders owned by
    /// `owner`.
    fn def_signature_owned_by(
        &mut self,
        stmt: &Stmt,
        shape: &DefShape<'_>,
        owner: &str,
        unavailable: Option<String>,
        required: Vec<bool>,
    ) -> Result<DefSignature, TypeError> {
        let StmtKind::Def { type_params, .. } = &stmt.kind else {
            return Err(TypeError::InvariantViolation(
                "check_def requires a function declaration".to_string(),
            ));
        };
        let decls = self.classify_param_list(owner, type_params)?;
        // Type parameters are in scope while resolving the signature (as
        // bare `T`), and value parameters as the typed references a
        // dependent parameter expression names (`Buf[n + 1]`), an origin
        // binder among them (`where o.mut`).
        self.push_param_scope(&decls);
        let signature =
            self.def_signature_in_scope(stmt, shape, (owner, decls), unavailable, required);
        self.pop_param_scope();
        signature
    }

    /// The part of [`Self::def_signature`] that resolves under the
    /// declaration's binders: `decls` is its whole declared list
    /// ([`Self::classify_param_list`]) under `owner`, with a binder for
    /// each `Some[Trait]` parameter appended ([`Self::param_tys`]), which
    /// its type and its [`GenericSite`](mojito_checked::checked::GenericSite)
    /// row hold, and the body reads the argument view of.
    fn def_signature_in_scope(
        &mut self,
        stmt: &Stmt,
        shape: &DefShape<'_>,
        (owner, mut decls): (&str, Vec<ParamDecl>),
        unavailable: Option<String>,
        required: Vec<bool>,
    ) -> Result<DefSignature, TypeError> {
        let StmtKind::Def {
            name,
            type_params: _,
            params,
            positional_only,
            keyword_only,
            ret: ret_anno,
            ret_reference,
            raises,
            raises_type,
            where_clauses,
            ..
        } = &stmt.kind
        else {
            return Err(TypeError::InvariantViolation(
                "check_def requires a function declaration".to_string(),
            ));
        };
        let DefShape {
            variadic_idx,
            kw_variadic_idx,
            regular,
            caller_regular,
            named_result,
            ..
        } = shape;
        super::origins::validate_origin_signature(&decls, params, None, self)?;
        let pos_only = regular_marker_index(params, *positional_only);
        let kw_only = effective_keyword_only_index(params, *keyword_only, *variadic_idx);
        // The clauses a compile-time application already emitted are the
        // signature's own, as upstream emits a signature once.
        let emitted = self.emitted_def_constraints(stmt, &ParamDecl::argument_view(&decls));
        let ret = ret_anno.as_ref();
        let (param_tys, ret_ty, compiled) = self.in_signature_scope(None, |this| {
            this.declare_signature_arguments(None, params);
            let generated = this.generated_declaration.replace(name.contains('$'));
            let param_tys = this.param_tys(params, owner, &mut decls);
            this.generated_declaration.set(generated);
            let param_tys = param_tys?;
            let ret_ty = match (&ret, named_result) {
                (Some(referent), _) if ret_reference.is_some() => this.emit_expr_type(referent)?,
                // A compiler-generated specialization (`$`-mangled) rebinds
                // already-checked annotations whose origin identity is
                // legitimately erased; signature concreteness applies to
                // user-spelled declarations only.
                (Some(t), _) if name.contains('$') => {
                    this.resolve_generated_return_annotation(t)?
                }
                (Some(t), _) => this.resolve_return_annotation(t)?,
                (None, Some(result)) => this.ty_from_anno(&result.ty)?,
                (None, None) => Ty::none(),
            };
            if !name.contains('$') {
                this.check_result_origins(
                    ret_anno.as_ref(),
                    ret_reference.as_ref(),
                    params,
                    &param_tys,
                    None,
                )?;
            }
            // Upstream's `Signatures.cpp` emits the `where` clauses after the
            // arguments, so a clause reads them (`where base.dtype ==
            // DType.float32`) as the result annotation does, and the origins'
            // `mut=` binders.
            let compiled = match emitted {
                Some(emitted) => emitted,
                None => where_clauses
                    .iter()
                    .map(|condition| this.compile_where_clause(condition))
                    .collect::<Result<Vec<_>, _>>()?,
            };
            Ok((param_tys, ret_ty, compiled))
        })?;
        let mut function_assumptions = Vec::new();
        let clauses = compiled.clone();
        for constraint in compiled {
            self.guaranteed_facts(&constraint, &mut function_assumptions);
            if let Some(constraints) = ParamDecl::generator_clause_constraints(&mut decls) {
                constraints.push(constraint);
            } else {
                self.validate_declaration_constraint(name, &constraint)?;
            }
        }
        self.generic_parameters.borrow_mut().insert(
            mojito_checked::checked::GenericSite::Function {
                module: stmt.module.clone(),
                declaration: stmt.span,
                syntax: stmt.syntax_id,
            },
            decls.clone(),
        );
        let ref_params = lower_ref_param_sigs(&decls, caller_regular, 0, self)?;
        let ref_return = ret_reference
            .as_ref()
            .map(|origin| {
                self.lower_ref_sig_resolved(
                    origin,
                    &decls,
                    regular,
                    0,
                    super::origins::pack_collector(params),
                )
            })
            .transpose()?;
        for (param, ty) in param_tys.iter().enumerate() {
            self.declaration_types.borrow_mut().insert(
                mojito_checked::checked::AnnotationSite::FunctionParam {
                    module: stmt.module.clone(),
                    declaration: stmt.span,
                    syntax: stmt.syntax_id,
                    param,
                },
                ty.clone(),
            );
        }
        self.declaration_types.borrow_mut().insert(
            mojito_checked::checked::AnnotationSite::FunctionReturn {
                module: stmt.module.clone(),
                declaration: stmt.span,
                syntax: stmt.syntax_id,
            },
            ret_ty.clone(),
        );
        let arguments = ParamDecl::argument_decls(&decls);
        let default_solves = self.check_parameter_defaults(params, &param_tys, &decls)?;
        for (param, solved) in default_solves.iter().enumerate() {
            if let Some(solved) = solved {
                self.declaration_types.borrow_mut().insert(
                    mojito_checked::checked::AnnotationSite::FunctionParamDefault {
                        module: stmt.module.clone(),
                        declaration: stmt.span,
                        syntax: stmt.syntax_id,
                        param,
                    },
                    solved.clone(),
                );
            }
        }
        let declared_error = self.declared_error(*raises, raises_type.as_ref())?;
        let effect_raises = declared_error
            .as_ref()
            .is_some_and(|ty| *ty != TyKind::Never);
        let initial_environment = if self.function_bases.is_empty() {
            mojito_types::origin::CallableEnvironment::Thin
        } else {
            mojito_types::origin::CallableEnvironment::Default
        };
        self.declaration_effects.borrow_mut().insert(
            mojito_checked::checked::AnnotationSite::FunctionReturn {
                module: stmt.module.clone(),
                declaration: stmt.span,
                syntax: stmt.syntax_id,
            },
            mojito_checked::checked::DeclarationEffect {
                raises: effect_raises,
                error: effect_raises.then(|| declared_error.clone()).flatten(),
                returns_reference: ref_return.is_some(),
                param_writes: mojito_checked::checked::DeclarationEffect::param_writes(
                    &caller_regular
                        .iter()
                        .map(|parameter| parameter.convention)
                        .collect::<Vec<_>>(),
                    &ref_params,
                ),
                availability: Vec::new(),
            },
        );
        // The body judges a returned reference against its own parameters,
        // each binder the contract names standing for the parameters bound
        // through it.
        let body_ref_return = bind_ref_binders(&ref_params, ref_return.as_ref(), &|_| true).1;
        let func = FuncTy {
            environment: initial_environment,
            params: params
                .iter()
                .zip(&param_tys)
                .filter(|(p, _)| {
                    p.kind == mojito_ast::ast::ParamKind::Regular
                        && !matches!(p.convention, Some(mojito_ast::ast::ArgConvention::Out))
                })
                .map(|(_, ty)| ty.clone())
                .collect(),
            names: caller_regular.iter().map(|p| p.name.clone()).collect(),
            ret: ret_ty.clone(),
            required,
            variadic: variadic_idx.map(|vi| param_tys[vi].clone()),
            kw_variadic: kw_variadic_idx.map(|index| param_tys[index].clone()),
            positional_only: pos_only,
            keyword_only: kw_only,
            raises: effect_raises,
            error: declared_error.clone(),
            conventions: caller_regular.iter().map(|p| p.convention).collect(),
            ref_params,
            ref_return: ref_return.map(Box::new),
            transfers: TransferSet::default(),
        };
        // Upstream's function with any declared parameter, origins
        // included, is a generator over its whole declared list. A
        // compile-time application binds the argument view alone, so a
        // clause of an origin's `mut=` binder is no application's.
        let clauses_apply =
            ParamDecl::mutability_binders(&decls).all(|binder| binder.constraints().is_empty());
        let view_return = self.view_return_origins(
            value_result(ret_anno.as_ref(), ret_reference.as_ref()),
            &decls,
            regular,
            0,
            None,
            None,
        );
        super::origins::check_member_view_return(&view_return, &ret_ty, false)?;
        let origin_signature = CallableOriginSignature {
            view_return,
            unavailable: unavailable.clone(),
            default_solves: params
                .iter()
                .zip(default_solves)
                .filter(|(p, _)| {
                    p.kind == mojito_ast::ast::ParamKind::Regular
                        && !matches!(p.convention, Some(mojito_ast::ast::ArgConvention::Out))
                })
                .map(|(_, solved)| solved)
                .collect(),
        };
        let fn_ty = Ty::new(if decls.is_empty() {
            TyKind::Func(Box::new(func))
        } else {
            TyKind::GenericFunc(Box::new(GenericFuncTy { decls, func }))
        });
        self.declaration_types.borrow_mut().insert(
            mojito_checked::checked::AnnotationSite::FunctionType {
                module: stmt.module.clone(),
                declaration: stmt.span,
                syntax: stmt.syntax_id,
            },
            fn_ty.clone(),
        );
        let clauses = clauses_apply.then_some(clauses);
        Ok(DefSignature {
            symbol: name.clone(),
            clauses,
            decls: arguments,
            param_tys,
            ret_ty,
            function_assumptions,
            ref_return: body_ref_return,
            declared_error,
            unavailable,
            fn_ty,
            origin_signature,
        })
    }

    /// Bind a function declaration's name in the enclosing scope, before
    /// its body is checked, so the body calls it (recursion).
    fn bind_def(
        &mut self,
        stmt: &Stmt,
        lambda: bool,
        signature: &DefSignature,
    ) -> Result<(), TypeError> {
        let StmtKind::Def { name, params, .. } = &stmt.kind else {
            return Err(TypeError::InvariantViolation(
                "check_def requires a function declaration".to_string(),
            ));
        };
        if !lambda && !self.function_bases.is_empty() {
            self.declare_nested_signature(name, &signature.fn_ty)?;
        }
        // A function's name is not a variable: assigning it is rejected.
        self.declare_immutable(name, signature.fn_ty.clone())?;
        if !lambda
            && !self.function_bases.is_empty()
            && let Some(owner) = self.lookup_owner(name)
        {
            self.nested_function_owners.insert(owner);
        }
        self.record_positional_collector(
            name,
            def_shape(params).variadic_idx.map(|index| {
                (
                    params[index].name.as_str(),
                    matches!(
                        params[index].convention,
                        Some(mojito_ast::ast::ArgConvention::Var)
                    ),
                )
            }),
        );
        self.record_statement_binding(stmt, name);
        self.register_callable_origins(name, signature.origin_signature.clone());
        Ok(())
    }

    /// A default value must fit its parameter's type. A default may name a
    /// compile-time value parameter (`value: Int = n`), so the value
    /// parameters are bound around the defaults as they are in the body.
    /// `decls` is the declaration's whole declared list. Per parameter, the
    /// result holds the parameter type its default solves the binders it
    /// names to ([`Self::solved_default_parameter`]), which a call leaving
    /// the argument out solves them from.
    pub(super) fn check_parameter_defaults(
        &mut self,
        params: &[FnParam],
        param_tys: &[Ty],
        decls: &[ParamDecl],
    ) -> Result<Vec<Option<Ty>>, TypeError> {
        let arguments = ParamDecl::argument_decls(decls);
        let bind_values = arguments
            .iter()
            .any(|decl| matches!(decl, ParamDecl::Value { .. }));
        if !bind_values {
            return self.check_parameter_default_values(params, param_tys, decls);
        }
        self.push_scope();
        let result = self
            .declare_value_parameters(&arguments)
            .and_then(|()| self.check_parameter_default_values(params, param_tys, decls));
        self.pop_scope();
        result
    }

    /// A default `default` of the parameter `name`, found to be of type
    /// `found`, against the parameter's declared type `expected`: it fits,
    /// as it is or through an `@implicit` conversion, or it solves the
    /// binders of `decls` the type names, as a call passing it as the
    /// argument would solve them, and fits the type so solved, which is
    /// returned. Upstream binds `O` in `s: StringSpan[O] =
    /// StaticString("d")` from the default when the call leaves `s` out.
    pub(super) fn check_default_fits(
        &self,
        (name, default): (&str, &Expr),
        (found, expected): (&Ty, &Ty),
        decls: &[ParamDecl],
        context: &dyn Fn() -> String,
    ) -> Result<Option<Ty>, TypeError> {
        // Fall back to an `@implicit` converting constructor, like the
        // binding and argument positions do (records the ctor target so
        // the omitted-arg default materializes it). A `None` default for
        // `Optional[T]` resolves here.
        if self.coerces_by_origins(found, expected)
            || self.record_constructor_conversion(default, found, expected)?
        {
            return Ok(None);
        }
        let mismatch = |found: &Ty| TypeError::TypeMismatch {
            expected: expected.to_string(),
            found: found.to_string(),
            context: context(),
        };
        let Some(solved) = self.solved_default_parameter((name, default), decls, expected, found)
        else {
            return Err(mismatch(found));
        };
        let found = self.infer_in_context(default, &solved, true)?;
        self.record_default_literal_materialization(default, &found, &solved)?;
        if self.coerces_by_origins(&found, &solved)
            || self.record_constructor_conversion(default, &found, &solved)?
        {
            Ok(Some(solved))
        } else {
            Err(mismatch(&found))
        }
    }

    fn check_parameter_default_values(
        &self,
        params: &[FnParam],
        param_tys: &[Ty],
        decls: &[ParamDecl],
    ) -> Result<Vec<Option<Ty>>, TypeError> {
        params
            .iter()
            .zip(param_tys)
            .map(|(p, pty)| {
                let Some(d) = &p.default else {
                    return Ok(None);
                };
                if let Some(name) = self.dynamic_default_reference(d) {
                    return Err(TypeError::DynamicDefault(name));
                }
                let dty = self.infer_in_context(d, pty, true)?;
                self.record_default_literal_materialization(d, &dty, pty)?;
                self.check_default_fits((&p.name, d), (&dty, pty), decls, &|| {
                    format!("default value of '{}'", p.name)
                })
            })
            .collect()
    }

    /// Register the storage struct of the closure declared at `site`, from
    /// the storage the check recorded there, and return its type: a struct
    /// nested in the declaration, as upstream's `emitClosure` declares it,
    /// whose enclosing binders are implicit until the lift applies it to
    /// them. It declares an origin parameter per by-reference capture, which
    /// the returned type applies to the captured place, as upstream's
    /// `outlineAndPromoteOrigins` promotes the captured origins, and its
    /// fields, which member access does not reach. A by-reference capture's
    /// field is a `!lit.ref` value over that origin parameter, as upstream's
    /// `emitClosure` declares the captured value's own type, so the storage
    /// declares no `ref` field. It conforms to its
    /// closure trait, which a call through it binds against and which it
    /// prints as; it is `Copyable` and
    /// `ImplicitlyCopyable` when its captures are, and as register-passable
    /// as they are. A carried body registers its closures again from the
    /// storage it copies.
    pub(super) fn register_closure_storage(&mut self, site: &SourceSpan) -> Option<Ty> {
        use mojito_checked::checked::StoragePassability;
        let storage = self.fact(site, |facts| facts.closure_storage.as_deref())?;
        let name = mojito_symbol::symbol::nested_closure_storage_name(site.syntax?);
        let contract = storage.contract.clone();
        let mut conforms = vec!["Movable".to_string()];
        if storage.copyable {
            conforms.extend(["Copyable".to_string(), "ImplicitlyCopyable".to_string()]);
        }
        match storage.passability {
            StoragePassability::MemoryOnly => {}
            StoragePassability::RegisterPassable => {
                conforms.push(LangItem::RegisterPassable.linked().to_string());
            }
            StoragePassability::TriviallyRegisterPassable => {
                conforms.extend(
                    [
                        LangItem::RegisterPassable,
                        LangItem::TrivialRegisterPassable,
                    ]
                    .map(|item| item.linked().to_string()),
                );
            }
        }
        mojito_types::closure_trait::declare_closure_trait(&name, &contract);
        let params = storage.origin_parameters(&name, 0);
        let fields: Vec<(String, Ty)> = storage
            .fields
            .iter()
            .map(|field| {
                let ty = field.reference.map_or_else(
                    || field.ty.clone(),
                    |reference| {
                        TyKind::Ref(mojito_types::origin::RefTy {
                            referent: field.ty.clone(),
                            origin: mojito_types::origin::Origin::Param(reference.origin),
                            mutability: reference.mutability,
                            address_space: mojito_types::types::AddressSpaceSlot::GENERIC,
                        })
                        .into()
                    },
                );
                (field.name.clone(), ty)
            })
            .collect();
        let arguments = storage
            .origin_arguments
            .iter()
            .cloned()
            .map(TyArg::Origin)
            .collect();
        let mut methods = MethodTable::default();
        if let Some(call) = closure_call_method(&contract, storage.collector.as_ref()) {
            methods
                .entry("__call__".to_string())
                .or_default()
                .push(call);
        }
        self.structs.insert(
            name.clone(),
            super::StructInfo {
                params,
                source_params: Vec::new(),
                module: site.source.clone().unwrap_or_default(),
                conforms,
                callable_target: super::callable_contract_target(&contract),
                callable_conformance: Some(contract),
                witness_tables: Vec::new(),
                conformance_conditions: HashMap::new(),
                fields: fields.into(),
                declared_field_names: Vec::new(),
                declared_field_types: Vec::new(),
                declared_member_names: Vec::new(),
                field_origin_arguments: HashMap::new(),
                associated: HashMap::new().into(),
                associated_value_types: HashMap::new().into(),
                associated_spellings: HashMap::new().into(),
                associated_constraints: HashMap::new().into(),
                parameterized_associated: HashMap::new().into(),
                methods,
                fieldwise_init: false,
                explicit_destroy_message: None,
                explicit_destructors: HashMap::new(),
                provided_defaults: Vec::new(),
                materializes_to: None,
            },
        );
        self.closure_sites.insert(name.clone(), site.clone());
        Some(TyKind::Struct(SymbolRef::new(name), arguments).into())
    }

    /// Register the type a function of type `signature` inflates to where
    /// it binds a `def(...)` bound, and return its name: upstream's
    /// `inflated$<signature>`, one declaration per signature whose one
    /// value parameter, [`mojito_symbol::symbol::INFLATED_CALLEE`], names
    /// the callee and is its `__call__` witness. It has no field, so it is
    /// zero-sized, trivially register-passable, and copyable, and it
    /// conforms to its signature as its `def(...)` conformance.
    pub(super) fn register_inflated_function(&self, signature: &Ty) -> String {
        let name = mojito_symbol::symbol::inflated_function_name(signature);
        mojito_types::closure_trait::declare_closure_trait(&name, signature);
        let callee = mojito_types::types::ParamDecl::Value {
            id: mojito_types::param_expr::ParamId::new(&name, 0),
            name: mojito_symbol::symbol::INFLATED_CALLEE.to_string(),
            ty: signature.clone(),
            default: None,
            callable_default: None,
            infer_only: false,
            variadic: false,
            constraints: Vec::new(),
        };
        self.structs.synthesize(&name, || super::StructInfo {
            params: vec![callee],
            source_params: Vec::new(),
            module: String::new(),
            conforms: mojito_symbol::symbol::INFLATED_FUNCTION_CONFORMANCES
                .iter()
                .map(|conformance| (*conformance).to_string())
                .collect(),
            callable_target: super::callable_contract_target(signature),
            callable_conformance: Some(signature.clone()),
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
            methods: MethodTable::default(),
            fieldwise_init: false,
            explicit_destroy_message: None,
            explicit_destructors: HashMap::new(),
            provided_defaults: Vec::new(),
            materializes_to: None,
        });
        name
    }

    /// The first runtime binding — an enclosing local or a parameter — a
    /// parameter default names, or the run-time
    /// `__is_run_in_comptime_interpreter` it reads, which current Mojo
    /// rejects: a default is evaluated at compile time.
    pub(super) fn dynamic_default_reference(&self, default: &Expr) -> Option<String> {
        if super::comptime_validation::reads_comptime_interpreter_query(default) {
            return Some("__is_run_in_comptime_interpreter".to_string());
        }
        names_read(default).into_iter().find(|name| {
            self.binding_scope(name).is_some_and(|scope| scope > 0)
                && self.lookup(name).is_some_and(|ty| {
                    !matches!(
                        ty.kind(),
                        TyKind::Func(_) | TyKind::GenericFunc(_) | TyKind::Overload(_)
                    )
                })
                && !self.is_compile_time_binding(name)
                && !self
                    .lookup_owner(name)
                    .is_some_and(|owner| self.value_parameter_owners.contains(&owner))
                && !self
                    .local_comptime_values
                    .iter()
                    .any(|values| values.contains_key(name.as_str()))
                && !self.installs(interface::Table::ComptimeValues, name)
        })
    }

    /// Each parameter's type, declared in the open signature scope
    /// ([`Self::in_signature_scope`]) as it resolves. A `Some[Trait]`
    /// parameter's binder becomes an infer-only binder of the declaration
    /// `owner` declaring `decls`, appended to them ([`declare_existential`]).
    pub(super) fn param_tys(
        &mut self,
        params: &[mojito_ast::ast::FnParam],
        owner: &str,
        decls: &mut Vec<ParamDecl>,
    ) -> Result<Vec<Ty>, TypeError> {
        params
            .iter()
            .map(|parameter| {
                let annotation = &parameter.ty;
                // The initialized-local rule for parameter annotations
                // (pin-attested): bare infers per call, a partial application
                // omitting an origin slot rejects, a placeholder is inferred
                // (a bare `Pointer[T, _]` is concrete here only). A named
                // `out` result is the result, and resolves as one.
                let resolved = if mojito_ast::ast::DeclaredParam::is_named_result(parameter) {
                    self.resolve_return_annotation(annotation)
                } else {
                    self.resolving_parameter_annotation.set(true);
                    let resolved = self.resolve_storage_annotation(
                        annotation,
                        super::StorageStrictness::AllowBare,
                    );
                    self.resolving_parameter_annotation.set(false);
                    resolved
                };
                let resolved = declare_existential(resolved?, owner, decls)?;
                // A runtime value of a parametric function type is the
                // closure a reference materializes, so its open parameters
                // are origins alone, each call inferring them.
                if matches!(
                    &annotation.kind,
                    ExprKind::FunctionType(callable) if !callable.type_params.is_empty()
                )
                    && super::is_unbound_parametric_function(&resolved)
                {
                    return Err(TypeError::Unsupported(
                        "a runtime parameter cannot use a parametric function type over a non-origin parameter; declare it as a compile-time callable parameter"
                            .to_string(),
                    ));
                }
                let declared = match parameter.kind {
                    mojito_ast::ast::ParamKind::Variadic => {
                        mojito_types::types::variadic_collector_type(
                            resolved.clone(),
                            parameter.convention,
                        )
                    }
                    mojito_ast::ast::ParamKind::KwVariadic => self.kwargs_collector_ty(
                        resolved.clone(),
                        &format!("keyword collector '{}'", parameter.name),
                    )?,
                    mojito_ast::ast::ParamKind::Regular => resolved.clone(),
                };
                self.declare_signature_parameter(&parameter.name, declared)?;
                Ok(resolved)
            })
            .collect()
    }

    /// Lower a generic `comptime Alias[params] = Type` declaration into the
    /// checked alias registry. The body cannot be evaluated eagerly (it
    /// references the alias's own parameters), so it is lowered once to a
    /// symbolic template and expanded per application during type resolution.
    /// The alias declares no value binding: it is a pure type declaration,
    /// like a struct or trait, with no runtime form.
    pub(super) fn check_generic_comptime_alias(
        &mut self,
        name: &str,
        type_params: &[mojito_ast::ast::TypeParam],
        ty: Option<&Expr>,
        where_clauses: &[Expr],
        value: &Expr,
    ) -> Result<(), TypeError> {
        if !self.function_bases.is_empty() {
            return Err(TypeError::Unsupported(
                "a generic comptime alias must be declared at module scope".to_string(),
            ));
        }
        if type_params.is_empty()
            && let Some(mismatch) =
                ty.and_then(|annotation| self.type_initializer_mismatch(annotation, value))
        {
            return Err(mismatch);
        }
        if type_params.is_empty()
            && let Some(mismatch) =
                ty.and_then(|annotation| self.value_initializer_mismatch(annotation, value))
        {
            return Err(mismatch);
        }
        // An unapplied parametric struct (`comptime Q = P`) names its
        // generator: the alias binds every parameter as `P[...]` does.
        let generator_struct = self.unapplied_parametric_struct(type_params, value);
        let every_unbound = generator_struct.as_deref().and_then(|struct_name| {
            mojito_ast::ast::named_subscript(
                struct_name,
                &[mojito_ast::ast::ParamArg::Value(Expr::new(
                    ExprKind::Identifier("...".to_string()),
                    value.span,
                ))],
                value.span,
            )
        });
        let generator =
            self.partially_bound_generator(type_params, every_unbound.as_ref().unwrap_or(value))?;
        let (type_params, value) = generator
            .as_ref()
            .map_or((type_params, value), |(params, body)| {
                (params.as_slice(), body)
            });
        if self.comptime_aliases.registered(name)
            || self.comptimes.contains_key(name)
            || self.structs.contains_key(name)
        {
            return Err(TypeError::Redeclaration(name.to_string()));
        }
        // The builtin `IsTrivially*` predicates are compiler spellings, not a
        // shadowable namespace: every evaluation surface recognizes them
        // before consulting the alias registry.
        if mojito_types::types::trivial_predicate_name(name).is_some() {
            return Err(TypeError::Redeclaration(name.to_string()));
        }
        // Resolve and classify the annotation, so a declared type is not
        // silently discarded (mirrors associated-member declarations): a
        // value type declares a value body, converted to it.
        let requirement = ty
            .map(|annotation| self.ct_member_req_from_anno(type_params, annotation))
            .transpose()?;
        let declared = match &requirement {
            Some(CtMemberReq::Value(declared)) => Some(declared.clone()),
            _ => None,
        };
        // The whole declared list, as upstream's generator declares it: an
        // application binds an origin binder in its slot.
        let mut decls = self.classify_param_list(name, type_params)?;
        let compiled = self.in_param_scope(&decls, |this| {
            where_clauses
                .iter()
                .map(|condition| this.compile_where_clause(condition))
                .collect::<Result<Vec<_>, _>>()
        })?;
        for constraint in compiled {
            let Some(constraints) = ParamDecl::clause_constraints(&mut decls) else {
                return Err(TypeError::Unsupported(
                    "a where clause requires compile-time parameters".to_string(),
                ));
            };
            constraints.push(constraint);
        }
        // A body evaluates to a type, a Bool proposition (a predicate alias),
        // or a compile-time value, lowered to its template over the alias's
        // binders, as is any body a value annotation declares.
        // A generic origin value's attribute holds its binder, which only
        // an application closes.
        let origin_value = !decls.is_empty() && self.origin_values.contains_key(name);
        // The body is evaluated to the alias's attribute, as upstream folds a
        // `comptime` declaration's body and emits no op for it: what the
        // evaluation types on syntax no node holds (a generator's spelled
        // application) is erased once the attribute is read off.
        let evaluation = self.open_evaluation();
        let body = (|| -> Result<AliasBody, TypeError> {
            if origin_value {
                return Ok(AliasBody::OriginValue);
            }
            // A `Bool` annotation admits a proposition as well as a value.
            if let Some(declared) = &declared {
                return match self.lower_parametric_value(&decls, value, Some(declared)) {
                    Ok(body) => Ok(AliasBody::Value(body)),
                    Err(error) => match self.compile_predicate_alias_body(&decls, value) {
                        Ok(constraint) if declared.kind().is_bool() => {
                            Ok(AliasBody::Predicate(Box::new(constraint)))
                        }
                        _ => Err(error),
                    },
                };
            }
            // Without one, the body is evaluated under its binders, and a
            // type result is the alias's type, as upstream keeps it.
            let type_error = match self.lower_parameterized_member(
                name,
                &decls,
                type_scope(&decls),
                type_params,
                value,
            ) {
                Ok(template) => return Ok(AliasBody::Type(template)),
                Err(MemberBodyError::NotAType) => None,
                Err(MemberBodyError::Failed(type_error)) => Some(type_error),
            };
            // A declared metatype converts a value body, which no value
            // converts to.
            if let Some(CtMemberReq::Type { bounds, .. }) = &requirement {
                return Err(type_error
                    .or_else(|| self.parameterized_value_mismatch(&decls, value, bounds))
                    .unwrap_or_else(|| MemberBodyError::NotAType.into_error()));
            }
            let predicate_error = match self.compile_predicate_alias_body(&decls, value) {
                Ok(constraint) => return Ok(AliasBody::Predicate(Box::new(constraint))),
                Err(predicate_error) => predicate_error,
            };
            let value_error = match self.lower_parametric_value(&decls, value, None) {
                Ok(body) => return Ok(AliasBody::Value(body)),
                Err(value_error) => value_error,
            };
            // A body that did not evaluate (`Ts.length` may build only as a
            // value) reports why; one that evaluated to a value reports why
            // it is no proposition, unless no proposition was in question.
            Err(match type_error {
                Some(type_error) => type_error,
                None if matches!(&predicate_error, TypeError::Unsupported(message)
                    if message.starts_with("a generic comptime alias must be defined by")) =>
                {
                    value_error
                }
                None => predicate_error,
            })
        })();
        self.close_evaluation(evaluation);
        // A struct no bracket list can leave open as a generator alias (its
        // open parameters are origins) is the struct's generator alone.
        let body = match body {
            Err(_) if generator.is_none() && generator_struct.is_some() => AliasBody::Generator,
            body => body?,
        };
        let predicate_value = matches!(body, AliasBody::Predicate(_))
            .then(|| {
                self.evaluating(|| {
                    self.lower_parametric_value(&decls, value, Some(&Ty::bool()))
                        .ok()
                })
            })
            .flatten();
        self.comptime_aliases.insert(
            name.to_string(),
            ComptimeAlias {
                decls,
                source_params: type_params.to_vec(),
                body,
                value: value.clone(),
                predicate_value,
                generator: generator_struct,
            },
        );
        Ok(())
    }

    /// The parametric struct `value` names unapplied, when it is the whole
    /// body of a parameter-free alias.
    fn unapplied_parametric_struct(
        &self,
        type_params: &[mojito_ast::ast::TypeParam],
        value: &Expr,
    ) -> Option<String> {
        let ExprKind::Identifier(name) = &value.kind else {
            return None;
        };
        (type_params.is_empty()
            && self
                .structs
                .get(name)
                .is_some_and(|info| !info.params.is_empty()))
        .then(|| name.clone())
    }
}

const RESERVED_FUNCTION_NAMES: &[&str] = &["class", "del", "match", "yield", "case"];

/// Rejects a lambda in any of `params`' defaults: a default is inferred
/// without scoped pre-registration, so a lambda there has no declaration
/// point.
pub(super) fn reject_default_lambdas(params: &[FnParam]) -> Result<(), TypeError> {
    let mut lambdas = Vec::new();
    for default in params.iter().filter_map(|param| param.default.as_ref()) {
        mojito_ast::ast::lambdas_in_expr(default, &mut lambdas);
    }
    if lambdas.is_empty() {
        Ok(())
    } else {
        Err(TypeError::Unsupported(
            "lambda expressions in parameter default values".to_string(),
        ))
    }
}

/// Whether a value of `ty` is, or stores, a closure: a callable whose
/// environment is not `thin` (a closure's own storage is a struct),
/// directly or as a struct argument, tuple or variant element. A generic
/// `def` that captures nothing is thin exactly as a plain one is, so
/// `(identity, offset)` stores no closure. A thin
/// callable's signature is not searched, since the value captures nothing
/// whatever contracts its parameters name.
///
/// This is the storage question alone. Whether a *named* generic or
/// overloaded callable may be assigned or returned at all is the caller's
/// rule, spelled at each site.
fn holds_closure(ty: &Ty) -> bool {
    match ty.kind() {
        TyKind::Func(_) | TyKind::GenericFunc(_) => ty.callable().is_some_and(|func| {
            !matches!(
                func.environment,
                mojito_types::origin::CallableEnvironment::Thin
            )
        }),
        TyKind::Overload(_) => true,
        struct_ty if let Some((_, arguments)) = struct_ty.as_non_pointer_struct() => arguments.iter().any(|argument| {
            matches!(argument, mojito_types::types::TyArg::Ty(element) if holds_closure(element))
        }),
        TyKind::Tuple(elements) | TyKind::RuntimePack(elements) | TyKind::Variant(elements) => {
            elements.iter().any(holds_closure)
        }
        _ => false,
    }
}

/// The source spelling of a dependent pack projection annotation
/// (`values.Ts[index]`), used as the opaque element's type name inside a
/// handler body.
fn dependent_projection_spelling(annotation: &Expr) -> String {
    let is_self = |expression: &Expr| matches!(&expression.kind, ExprKind::Identifier(name) if name == "Self");
    let element = || "element".to_string();
    if annotation.is_sentinel() || is_self(annotation) {
        return element();
    }
    match &annotation.kind {
        ExprKind::Identifier(name) => name.clone(),
        ExprKind::Spread(operand) => match &operand.kind {
            ExprKind::Identifier(name) => format!("*{name}"),
            _ => element(),
        },
        ExprKind::Member { object, field } if !is_self(object) && !object.is_sentinel() => {
            format!("{}.{field}", dependent_projection_spelling(object))
        }
        _ => {
            let Some((object, args)) = annotation.bracket_operands() else {
                return element();
            };
            match (&object.kind, args.as_slice()) {
                (ExprKind::Identifier(name), _) if !is_self(object) => name.clone(),
                _ if object.is_sentinel() => element(),
                (_, [mojito_ast::ast::ParamArg::Value(index)]) => {
                    let index = match &index.kind {
                        ExprKind::Identifier(name) => name.clone(),
                        ExprKind::Int(value) => value.to_string(),
                        _ => "_".to_string(),
                    };
                    format!("{}[{index}]", dependent_projection_spelling(object))
                }
                (ExprKind::Member { object: base, .. }, _)
                    if !is_self(base) && !base.is_sentinel() =>
                {
                    dependent_projection_spelling(object)
                }
                _ => element(),
            }
        }
    }
}

impl Checker {
    /// Erase one occurrence's record and its entries in the checker's own
    /// occurrence-keyed tables: the augmented store drops what it recorded
    /// at a synthesized receiver.
    fn remove_occurrence_facts(&self, span: &SourceSpan) {
        self.emitter.borrow_mut().remove(span);
        self.call_result_origins.borrow_mut().remove(span);
        self.view_result_interiors.borrow_mut().remove(span);
        self.call_parameters.borrow_mut().remove(span);
        self.statement_desugars.borrow_mut().remove(span);
        self.comprehension_iterables.borrow_mut().remove(span);
        self.nested_def_params.borrow_mut().remove(span);
        self.copyable_reference_result_reads
            .borrow_mut()
            .remove(span);
        self.discarded_reference_results.borrow_mut().remove(span);
        self.borrowed_reference_receivers.borrow_mut().remove(span);
        self.unconsumed_temporaries.borrow_mut().remove(span);
        self.linear_temporaries.borrow_mut().remove(span);
        self.raising_iterations.borrow_mut().remove(span);
        self.explicit_destroy_deletability
            .borrow_mut()
            .bindings
            .remove(span);
    }
}

/// Whether `error` is a declaration reading a struct member or constructing
/// a struct whose members or method signatures have not registered yet.
fn awaits_struct_declarations(error: &TypeError) -> bool {
    matches!(
        error,
        TypeError::NoSuchAssociatedType { .. } | TypeError::NoTypeAttribute { .. }
    ) || matches!(error, TypeError::BadCall { reason, .. }
            if reason == "no '__init__' overload takes no arguments")
}

/// Whether `stmts` declares the trait `name`.
fn trait_declared(stmts: &[Stmt], name: &str) -> bool {
    stmts
        .iter()
        .any(|statement| matches!(&statement.kind, StmtKind::Trait { name: declared, .. } if declared == name))
}

fn alias_declared(stmts: &[Stmt], name: &str) -> bool {
    stmts.iter().any(
        |statement| matches!(&statement.kind, StmtKind::Comptime { name: declared, .. } if declared == name),
    )
}

/// A declaration item's `result`, `None` when it failed in a way a later
/// phase may recover from; a recursive reference fails at once.
fn recoverable<R>(result: Result<R, TypeError>) -> Result<Option<R>, TypeError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error @ TypeError::RecursiveReference(_)) => Err(error),
        Err(_) => Ok(None),
    }
}

/// Whether `name` is a trait of `stmts` whose check waits in `deferred`.
fn trait_is_deferred(stmts: &[Stmt], deferred: &[usize], name: &str) -> bool {
    deferred.iter().any(|&index| {
        matches!(&stmts[index].kind, StmtKind::Trait { name: deferred_name, .. }
            if deferred_name == name)
    })
}

/// Whether `declaration` declares a conformance, unconditional or
/// conditional, to a trait whose check waits in `deferred`.
fn conforms_to_deferred(
    stmts: &[Stmt],
    deferred: &[usize],
    declaration: &StructDeclaration<'_>,
) -> bool {
    !deferred.is_empty()
        && declaration
            .conforms
            .iter()
            .chain(
                declaration
                    .conformance_conditions
                    .iter()
                    .map(|(entry, _)| entry),
            )
            .filter_map(Expr::identifier)
            .any(|name| trait_is_deferred(stmts, deferred, name))
}

/// A function declaration's resolved signature: what binding its name and
/// checking its body read.
struct DefSignature {
    /// The symbol the declaration lowers to: its name, or an overload's
    /// signature-qualified symbol.
    symbol: String,
    /// Its `where` clauses as emitted over `decls`, which a compile-time
    /// call of it reads; `None` when one reads an erased origin-mutability
    /// binder, which no call binds.
    clauses: Option<Vec<GenericConstraint>>,
    /// The argument view of its declared list
    /// ([`ParamDecl::argument_binders`]), which its body and its calls bind.
    decls: Vec<ParamDecl>,
    param_tys: Vec<Ty>,
    ret_ty: Ty,
    function_assumptions: Vec<ParamExpr>,
    /// The result's `ref` contract as its body judges a return, over the
    /// parameters each binder it names is bound through.
    ref_return: Option<mojito_types::origin::RefSig>,
    declared_error: Option<Ty>,
    unavailable: Option<String>,
    fn_ty: Ty,
    origin_signature: CallableOriginSignature,
}

/// The syntactic partition of a function's parameters.
struct DefShape<'a> {
    variadic_idx: Option<usize>,
    kw_variadic_idx: Option<usize>,
    /// The regular (non-variadic) parameters, over which arity is computed.
    regular: Vec<&'a FnParam>,
    /// The regular parameters a caller passes: all but an `out` result.
    caller_regular: Vec<&'a FnParam>,
    named_result: Option<&'a FnParam>,
    out_results: usize,
}

/// Free functions, including generic functions, share one binder for
/// regular, `*args`, and homogeneous `**kwargs` parameters. Any regular
/// parameters after a `*args` variadic are keyword-only.
fn def_shape(params: &[FnParam]) -> DefShape<'_> {
    let regular: Vec<&FnParam> = params
        .iter()
        .filter(|p| p.kind == mojito_ast::ast::ParamKind::Regular)
        .collect();
    let is_out = |p: &&FnParam| matches!(p.convention, Some(mojito_ast::ast::ArgConvention::Out));
    DefShape {
        variadic_idx: params
            .iter()
            .position(|p| p.kind == mojito_ast::ast::ParamKind::Variadic),
        kw_variadic_idx: params
            .iter()
            .position(|p| p.kind == mojito_ast::ast::ParamKind::KwVariadic),
        caller_regular: regular.iter().copied().filter(|p| !is_out(p)).collect(),
        named_result: regular.iter().copied().find(is_out),
        out_results: regular.iter().filter(|p| is_out(p)).count(),
        regular,
    }
}

/// The pass a module alias registers in
/// ([`Checker::register_module_alias_when_declared`]).
enum AliasRegistration {
    Registered,
    /// After the struct types.
    AwaitsTypes,
    /// After the method signatures.
    AwaitsSignatures,
}

/// What registering a module `comptime` decided
/// ([`Checker::register_module_alias`]).
enum AliasEvaluation {
    /// Registered as an alias, or a value the constant path owns.
    Settled,
    /// The body does not evaluate yet: a declaration it names has to
    /// register first.
    Pending,
}

/// The indices of `stmts`' `comptime` declarations, each after the ones
/// its body names (a name read or a type applied), else in source order.
fn alias_dependency_order(stmts: &[Stmt]) -> Vec<usize> {
    struct Names(Vec<String>);
    impl mojito_ast::visit::Visitor for Names {
        fn visit_expr(&mut self, expr: &Expr) {
            match &expr.kind {
                ExprKind::Identifier(name) => self.0.push(name.clone()),
                _ if let Some((name, _)) = expr.bracket_application() => {
                    self.0.push(name.to_string());
                }
                _ => {}
            }
        }
    }
    fn visit(
        index: usize,
        stmts: &[Stmt],
        declared: &HashMap<&str, usize>,
        placed: &mut Vec<bool>,
        order: &mut Vec<usize>,
    ) {
        if placed[index] {
            return;
        }
        placed[index] = true;
        if let StmtKind::Comptime { value, .. } = &stmts[index].kind {
            let mut names = Names(Vec::new());
            mojito_ast::visit::walk_expr(&mut names, value);
            for name in names.0 {
                if let Some(&dependency) = declared.get(name.as_str()) {
                    visit(dependency, stmts, declared, placed, order);
                }
            }
        }
        order.push(index);
    }
    let declared: HashMap<&str, usize> = stmts
        .iter()
        .enumerate()
        .filter_map(|(index, statement)| match &statement.kind {
            StmtKind::Comptime { name, .. } => Some((name.as_str(), index)),
            _ => None,
        })
        .collect();
    let mut placed = vec![false; stmts.len()];
    let mut order = Vec::new();
    for (index, statement) in stmts.iter().enumerate() {
        if matches!(statement.kind, StmtKind::Comptime { .. }) {
            visit(index, stmts, &declared, &mut placed, &mut order);
        }
    }
    order
}

/// The `__call__` a closure's storage struct declares, as upstream's
/// `emitClosure` declares the storage method its call node resolves: the
/// closure's own signature, `contract`, its type parameters the method's,
/// its positional collector `collector`, which the function type does not
/// spell, and its `**kwargs` collector last. `None` when `contract` is no
/// callable.
fn closure_call_method(
    contract: &Ty,
    collector: Option<&mojito_checked::checked::CheckedCollector>,
) -> Option<MethodSig> {
    let func = contract.kind().callable()?;
    // A `*args` collector closes the positional parameters: the regular
    // ones after it are keyword-only.
    let variadic_index = func
        .variadic
        .as_ref()
        .map(|_| func.keyword_only.unwrap_or(func.params.len()));
    Some(MethodSig {
        declared: contract
            .kind()
            .as_generic_func()
            .map(|generic| generic.decls.clone())
            .unwrap_or_default(),
        names: func.names.clone(),
        required: func.required.clone(),
        defaults: func
            .required
            .iter()
            .map(|required| (!required).then_some(SignatureDefault::Evaluated))
            .collect(),
        positional_only: func.positional_only,
        keyword_only: func.keyword_only,
        conventions: func.conventions.clone(),
        raises: func.raises,
        error: func.error.clone(),
        ref_params: func.ref_params.clone(),
        ref_return: func.ref_return.as_deref().cloned(),
        variadic: func.variadic.clone(),
        variadic_index,
        variadic_convention: collector.and_then(|collector| collector.convention),
        variadic_name: collector.map(|collector| collector.name.clone()),
        kw_variadic: func.kw_variadic.clone(),
        kw_variadic_index: func
            .kw_variadic
            .as_ref()
            .map(|_| func.params.len() + usize::from(func.variadic.is_some())),
        ..MethodSig::intrinsic(func.params.clone(), func.ret.clone())
    })
}

/// The structs of `stmts` whose method signatures register first, and
/// those whose signatures name one of the `constructing` aliases, which
/// register once the first round lets the aliases register. A struct
/// `skipped` names by index registers elsewhere.
fn signature_rounds<'a>(
    stmts: &'a [Stmt],
    constructing: &[usize],
    skipped: impl Fn(usize) -> bool,
) -> (Vec<StructDeclaration<'a>>, Vec<StructDeclaration<'a>>) {
    let constructing_names: HashSet<&str> = constructing
        .iter()
        .filter_map(|index| match &stmts[*index].kind {
            StmtKind::Comptime { name, .. } => Some(name.as_str()),
            _ => None,
        })
        .collect();
    stmts
        .iter()
        .enumerate()
        .filter(|(index, _)| !skipped(*index))
        .filter_map(|(_, statement)| struct_declaration(statement))
        .partition(|declaration| {
            !method_signature_names(declaration)
                .any(|name| constructing_names.contains(name.as_str()))
        })
}

/// Every name the method signatures of `declaration` read: its methods'
/// compile-time parameters, parameter annotations and defaults, receiver
/// and result annotations, raised types, and `where` clauses.
fn method_signature_names<'a>(
    declaration: &'a StructDeclaration<'_>,
) -> impl Iterator<Item = String> + 'a {
    declaration.methods.iter().flat_map(|method| {
        let type_params = method.type_params.iter().flat_map(|param| {
            param
                .bounds
                .iter()
                .chain(&param.value_type)
                .chain(&param.default)
                .chain(&param.callable_bound)
        });
        let params = method
            .params
            .iter()
            .flat_map(|param| std::iter::once(&param.ty).chain(&param.default));
        type_params
            .chain(params)
            .chain(&method.self_type)
            .chain(&method.raises_type)
            .chain(&method.ret)
            .chain(&method.where_clauses)
            .flat_map(names_read)
            .collect::<Vec<_>>()
    })
}
