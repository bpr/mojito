//! Static semantic checker: the authoritative handoff between elaborated AST
//! and compiler lowering.
//!
//! It resolves annotations, calls, traits, and conventions into
//! [`CheckedProgram`](mojito_checked::checked::CheckedProgram). It is a
//! *sound* approximation: if [`check`] succeeds, compiled execution will not
//! raise `UndefinedVariable`, `TypeError`, `NotCallable`, `ArityMismatch`, or
//! `ClosureEscape`. It is deliberately not *complete* — see the
//! forward-reference note below — so a few valid Mojo programs are rejected.
//!
//! ## Scoping
//! A stack of scopes (`Vec<HashMap<String, ScopeValue>>`) models lexical name lookup.
//! Names are bound *sequentially* in source order, and a nested `def` body is checked at its definition
//! site with the enclosing scopes still on the stack (so capture is lexical).
//! One consequence: a function body may not forward-reference a sibling `def`
//! declared later in the same block (mutual recursion). Choosing soundness over completeness here keeps
//! the checker simple; hoisting `def` signatures per block is future work.

#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use annotations::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use builtins::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use calls::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use comptime_validation::*;
use constraints::ConstraintEnvironment;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use declarations::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use generics::*;
use mojito_ast::lang_items::LangItem;
use mojito_checked::ast_type::{AstType, Seam, SignatureTypes, TableParams, TableType};
use mojito_checked::fact_store::{FactMap, FactSet};
use mojito_dialect::display::{OriginBinderName, PrinterContext, PrinterDeclarations};
use mojito_dialect::kgen::declared_params::{DeclaredParam, DeclaredParams, is_open};
use mojito_dialect::kgen::param::ParamKey;
use mojito_dialect::kgen::param::domain::known_dtype;
use mojito_dialect::kgen::param::value::PayloadValue;
use mojito_dialect::kgen::types::{
    GeneratorType, NeverType, ParamType, ParamTypeBody, SimdWidthSlot,
};
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::origin::{OriginKey, OriginPayload, cast_parts, coerces_to};
use mojito_dialect::lit::types::{OriginMutSlot, RefType, StructType};
use mojito_dialect::mangling::contract_target;
use mojito_dialect::mojito::ComptimeListType;
use mojito_dialect::type_facts::casts_to_scalar;
use mojito_dialect::types::PayloadTyArg;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::ScalarKind;
use mojito_types::types::{FuncGeneratorTy, FuncTy, GenericFuncTy, VariantIndex};
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use origins::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use overload_support::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use places::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use traits_support::*;

use mojito_common::timing;
use mojito_types::conformance::COMPILER_TRAITS;

use mojito_ast::ast::{
    ArgConvention, Dtype, Expr, ExprKind, FnParam, InfixOp, Method, PrefixOp, Stmt, StmtKind,
    StructComptime, SubscriptArg, TStringPart, TraitComptime,
};
use mojito_ast::call::{
    ArgSlot, CallVariadics, effective_keyword_only_index, match_call_slots, regular_marker_index,
};
use mojito_common::error::TypeError;
use mojito_common::token::{SourceSpan, SyntaxId};
use mojito_types::ct::CtValue;
use mojito_types::param_expr::{
    ConstraintVerdict, HoleKind, MetaTy, ParamContext, ParamError, ParamExpr, ParamId, ParamKind,
    ParamOp, ParamRef, UNBOUND_BINDER_PREFIX,
};
use mojito_types::types::{
    CallableDefault, ConstraintOperand, GenericConstraint, OriginMutability, ParamDecl, SimdDtype,
    SimdWidth, Ty, TyArg, array_element, array_type, contains_infer, dict_elements, list_element,
    simd_slots, tuple_elements, tuple_type as nominal_tuple_type,
};
use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::uniqued_any::Uniqued;

/// Type-check a whole program, in a Pliron context of its own. Convenience
/// wrapper over [`Checker`].
pub fn check(stmts: &[Stmt]) -> Result<(), TypeError> {
    check_program(&mojito_dialect::registered_context(), stmts).map(|_| ())
}

/// Type-check and retain the semantic facts consumed by lowering/backends.
///
/// `ctx` is the compilation's one Pliron context, its dialects registered,
/// which the emitter then builds the program's module in.
pub fn check_program(
    ctx: &Context,
    stmts: &[Stmt],
) -> Result<mojito_checked::checked::CheckedProgram, TypeError> {
    check_program_in(ctx, stmts, None, &mut CheckContext::default())
}

/// [`check_program`] in a compilation's [`CheckContext`].
///
/// The check reads the declarations of `installed`, the package modules the
/// program's link reached, which the program does not declare again. Its rows
/// hold nodes of `ctx`.
pub fn check_program_in(
    ctx: &Context,
    stmts: &[Stmt],
    installed: Option<&InstalledInterfaces<'_>>,
    context: &mut CheckContext,
) -> Result<mojito_checked::checked::CheckedProgram, TypeError> {
    let _closure_traits = mojito_types::closure_trait::ClosureTraits::install();
    let handoff = check_program_carrying(ctx, stmts, installed, context)?;
    let _arena = timing::span("arena");
    timing::count("arena_builds", 1);
    handoff.into_program(ctx)
}

/// The per-compilation state one check runs in.
///
/// It lives for one `Compiler::compile_linked`: the driver lends it to the
/// check and reads it back; every other entry point checks in a default one.
#[derive(Debug)]
pub struct CheckContext {
    /// Carry an unchanged body's raw facts from one checker pass to the
    /// next instead of inferring it again (`checker/body_carry.rs`).
    body_fact_reuse: bool,
    /// Whether the check exports each library module's declaration
    /// interface, as a package build's does.
    record_interfaces: bool,
    /// The interfaces the last check exported, encoded with their
    /// directory.
    interfaces: Option<Result<InterfaceExport, String>>,
}

impl CheckContext {
    pub const fn new() -> Self {
        Self {
            body_fact_reuse: true,
            record_interfaces: false,
            interfaces: None,
        }
    }

    /// Export each library module's declaration interface when the check
    /// ends ([`Self::take_interfaces`]).
    pub const fn record_interfaces(&mut self) {
        self.record_interfaces = true;
    }

    /// The library interface the last check exported, which the package
    /// build makes the declaration records of once it has lowered the
    /// library ([`InterfaceExport::records`]).
    ///
    /// # Errors
    ///
    /// What the check could not export, or that it exported nothing.
    pub fn take_interfaces(&mut self) -> Result<InterfaceExport, String> {
        self.interfaces
            .take()
            .unwrap_or_else(|| Err("the check exported no interface".to_string()))
    }

    /// Whether a body whose inputs are unchanged since the previous checker
    /// pass takes its facts from that pass.
    pub const fn body_fact_reuse(&self) -> bool {
        self.body_fact_reuse
    }

    pub const fn set_body_fact_reuse(&mut self, reuse: bool) {
        self.body_fact_reuse = reuse;
    }
}

impl Default for CheckContext {
    fn default() -> Self {
        Self::new()
    }
}

/// [`check_program_in`]'s passes, returning the final pass's checked
/// handoff.
///
/// Each transfer pass after the first starts from the previous pass's
/// committed effect maps and serves every body site whose effect reads are
/// still current from that pass instead of inferring it (`body_carry`).
fn check_program_carrying(
    ctx: &Context,
    stmts: &[Stmt],
    installed: Option<&InstalledInterfaces<'_>>,
    context: &mut CheckContext,
) -> Result<HandoffStores, TypeError> {
    // Two-phase transfer effects: a call site checked before its callee's
    // body only sees effects already committed, so the check reruns — seeded
    // with the prior round's committed map — whenever some call site
    // observed a stale (since-grown) callee entry. Effects grow
    // monotonically over a finite lattice, so the fixpoint is small; the cap
    // guards checker defects, not user programs.
    const TRANSFER_EFFECT_ROUNDS: usize = 4;

    fn first_stale<E: PartialEq + Clone>(
        committed: &HashMap<String, Vec<E>>,
        observations: &HashMap<String, Vec<E>>,
    ) -> Option<String> {
        observations
            .iter()
            .find(|(name, seen)| {
                let now = committed.get(*name).cloned().unwrap_or_default();
                now.len() != seen.len() || now.iter().any(|effect| !seen.contains(effect))
            })
            .map(|(name, _)| name.clone())
    }

    let mut expanded = stmts.to_vec();
    // Source locations survive elaboration clones and therefore cannot identify
    // semantic occurrences. Re-key the final checked tree after the last
    // checker-side cloning transform, before any fact table is populated.
    {
        let _rekey = timing::span("syntax_rekey");
        mojito_ast::ast::rekey_syntax(&mut expanded);
    }
    // The previous pass: none for the first, then each stale pass for the
    // next. Its committed maps seed the pass and its records serve the
    // unchanged bodies.
    let mut previous: Option<PassCarry> = None;
    let mut rounds = 0;
    let checker = loop {
        let _round = timing::round("transfer.round", rounds);
        let (transfer_seed, call_through_seed) = previous.as_ref().map_or_default(PassCarry::seeds);
        let mut checker = Checker::new_seeded(ctx, transfer_seed, call_through_seed);
        if let Some(installed) = installed {
            checker.attach_interfaces(installed)?;
        }
        if let Some(previous) = &previous {
            checker.next_owner.set(previous.next_owner());
            checker.fresh_owner_cursor.set(previous.next_owner());
        }
        checker.previous = previous.take();
        checker.context.replace(std::mem::take(context));
        let body_check = {
            let _check = timing::span("check_program");
            checker.check_program(&expanded)
        };
        *context = checker.context.take();
        body_check?;
        // The previous pass has served every site it could.
        checker.previous = None;
        {
            let _reads = timing::span("reference_reads");
            checker.check_reference_result_reads()?;
        }
        let stale = first_stale(
            &checker.transfer_effects.borrow(),
            &checker.effect_observations.borrow(),
        )
        .or_else(|| {
            first_stale(
                &checker.call_through_effects.borrow(),
                &checker.call_through_observations.borrow(),
            )
        });
        let Some(callable) = stale else {
            break checker;
        };
        rounds += 1;
        if rounds > TRANSFER_EFFECT_ROUNDS {
            return Err(TypeError::TransferEffectDivergence {
                rounds: TRANSFER_EFFECT_ROUNDS,
                callable,
            });
        }
        previous = Some(checker.into_carry());
    };
    // A package build exports its interfaces; an importer's check exports
    // nothing.
    if context.record_interfaces {
        let _export = timing::span("export_interfaces");
        context.interfaces = Some(checker.export_interfaces(&expanded));
    }
    // Context managers and sequence destructuring are desugared by the
    // checker; the explicit-destroy walk sees only the ordinary statements
    // it checked, as the seal splices them into the checked tables.
    desugar::splice_desugars(&mut expanded, &checker.statement_desugars.borrow());
    let explicit_destroy_types = {
        let _finish = timing::span("explicit_destroy");
        let explicit_destroy_types = explicit_destroy_types(&checker);
        run_explicit_destroy(&checker, &expanded, &explicit_destroy_types)?;
        explicit_destroy_types
    };
    {
        let _conventions = timing::span("result_conventions");
        checker.record_result_conventions();
    }
    let conformances = {
        let _conformances = timing::span("conformances");
        checker.conformance_facts()?
    };
    let _carry = timing::span("carry");
    Ok(checker.into_handoff(explicit_destroy_types, conformances))
}

mod argument_memo;
mod body_carry;
mod declaration_table;
mod demand;
mod emit;
mod member_object_memo;
pub(crate) use declaration_table::DeclarationTable;
pub(crate) use emit::Emitter;
mod interface;
mod method_table;
mod struct_types;
use method_table::MethodTable;
mod node_facts;
pub use interface::{DeclarationInterfaces, InstalledInterfaces, InterfaceExport};
mod overload_support;
mod probe;
use body_carry::{HandoffStores, PassCarry};
pub use overload_support::is_bundled_module_source;
mod trait_defaults;
mod traits_support;

/// The bundled `std/builtin/_enum.mojo`, whose source an `enum`'s
/// generated storage writes carry: they mark the result initialized and
/// write its storage, as the module implementing enums does upstream.
pub fn enum_support_source() -> Option<String> {
    mojito_module::module::bundled_root().map(|root| {
        root.join("stdlib/std/builtin/_enum.mojo")
            .to_string_lossy()
            .into_owned()
    })
}

/// The rejection of the parametric function type `ty` read as a runtime
/// value, as the pin rejects a bare reference that binds none of its
/// parameters: the note names the first unbound one.
pub(crate) fn parametric_runtime_closure(seam: &Seam, ty: AstType) -> TypeError {
    TypeError::ParametricRuntimeClosure {
        unbound: first_unbound_parameter(seam, ty),
    }
}

/// Whether `ty` is a parametric function that leaves a declared parameter
/// unbound, which converts to no non-parametric function type: upstream
/// infers no specialization from the slot a reference fills.
pub(crate) fn is_unbound_parametric_function(seam: &Seam, ty: AstType) -> bool {
    first_unbound_parameter(seam, ty).is_some()
}

/// Whether `ty` is a generic function that leaves a declared parameter
/// unbound, which is no run-time value. A generator read unapplied
/// (`Add[1, _]`) is one: upstream's trivial register value of
/// `!kgen.generator` type.
pub(crate) fn is_unbound_generic_function(seam: &Seam, ty: AstType) -> bool {
    ty.generic_func(seam.ctx()).is_some() && is_unbound_parametric_function(seam, ty)
}

/// A static type checker over the parsed AST.
///
/// Top-level struct and trait declarations register order-independently
/// (shells, member types, method signatures) before the source-order walk
/// checks conformance and bodies; everything else checks in a single
/// source-order pass.
#[allow(
    clippy::struct_excessive_bools,
    reason = "TODO: group the flags into a state enum"
)]
pub struct Checker<'c> {
    /// The compilation's one Pliron context, its dialects registered, as
    /// upstream's `SharedState` holds the parse's `MLIRContext`. It is
    /// borrowed: the driver makes it, and the emitter builds in it after the
    /// check.
    ctx: &'c Context,
    /// The way between that context's types and the `Ty`s the rules not over
    /// them yet read.
    seam: Seam<'c>,
    /// Lexical scope chain, innermost last. Starts with the global scope.
    scopes: Vec<HashMap<String, scopes::ScopeValue>>,
    /// How many of `scopes` are signature scopes
    /// ([`Self::in_signature_scope`]), which no body owns.
    signature_scopes: usize,
    /// What each open signature's arguments give an origin rooted at them
    /// ([`Self::declare_signature_arguments`]), innermost signature last:
    /// a signature binds its arguments with no owner.
    signature_arguments: RefCell<Vec<scopes::SignatureArguments>>,
    /// Binding mutability, parallel to `scopes`. `var` locals are writable;
    /// ordinary function parameters are not.
    mutable_scopes: Vec<HashMap<String, bool>>,
    /// Stable identities for value bindings, parallel to `scopes`. Origin and
    /// loan facts use these identities so a shadowing declaration cannot be
    /// confused with the binding of the same source name in an outer scope.
    owner_scopes: Vec<HashMap<String, mojito_types::origin::OwnerId>>,
    /// Origins retained inside reference-bearing aggregate bindings, parallel
    /// to the lexical value scopes.  Unlike a struct's type, this preserves the
    /// use-site owner identity needed for escape checking.
    aggregate_origin_scopes: Vec<HashMap<String, Vec<mojito_types::origin::Origin>>>,
    /// Field-specific projection of `aggregate_origin_scopes`. Keeping direct
    /// reference fields separate prevents a write through one stored handle
    /// from invalidating interiors reached through an unrelated field.
    /// The explicit origin demands of an annotated local (`var v: Span[Int,
    /// origin_of(xs)]`), parallel to the lexical value scopes, so a later
    /// reassignment is judged against the same demand as the declaration.
    storage_origin_demand_scopes: Vec<HashMap<String, Vec<(String, mojito_types::origin::Origin)>>>,
    aggregate_field_origin_scopes:
        Vec<HashMap<String, HashMap<String, Vec<mojito_types::origin::Origin>>>>,
    /// Reference-parameter handle types. Parameter expression typing still
    /// reads through to the declared referent, while storage contexts can ask
    /// for the handle explicitly.
    reference_parameter_scopes: Vec<HashMap<String, mojito_types::origin::RefTy>>,
    /// The enclosing struct's origin binder a `ref[Self.o]` parameter's clause
    /// names, by the parameter's owner: `Pointer(to=param)` mints that binder
    /// (upstream's iterator-storage shape `self.src = Pointer(to=xs)` into a
    /// `Pointer[T, Self.o]` field) instead of the parameter slot's place.
    reference_parameter_binders: HashMap<
        mojito_types::origin::OwnerId,
        (mojito_types::origin::OriginParamId, OriginMutSlot),
    >,
    /// Origin-parameter declarations for callable values, parallel to the
    /// lexical value scopes. The outer vector stored per name has one entry per
    /// overload declaration. Each entry also retains the original compile-time
    /// parameter order so erased Origin arguments can participate in overload
    /// and generic candidate selection.
    callable_origin_scopes: Vec<HashMap<String, Vec<CallableOriginSignature>>>,
    /// Monotonic binding-identity source. A `Cell` because materialized
    /// borrow-source temporaries mint anonymous owners from shared-borrow
    /// inference contexts.
    next_owner: std::cell::Cell<u32>,
    /// The first identity above every range a previous pass recorded, where
    /// a body without a range of its own, or one that outgrew its range,
    /// allocates (`reserve_owners`).
    fresh_owner_cursor: std::cell::Cell<u32>,
    /// While a body is inferred again inside the range it had, the first
    /// identity past that range.
    owner_ceiling: std::cell::Cell<Option<u32>>,
    /// Whether the body being inferred outgrew its range, so its locals no
    /// longer form one.
    owner_range_split: std::cell::Cell<bool>,
    /// How many leading entries of `enclosing_type_params` are the enclosing
    /// STRUCT's own parameters (method-own parameters are appended after
    /// them while a method checks). Member origin clauses reject bare
    /// references into this prefix; later (method-own) binders stay bare.
    enclosing_struct_type_params: std::cell::Cell<usize>,
    /// True while resolving a signature (return) annotation: an origin
    /// argument that is syntactically origin-shaped but names places only the
    /// body can resolve (`origin_of(self.entries)`) is accepted and erased
    /// instead of failing place resolution.
    signature_origin_leniency: std::cell::Cell<bool>,
    /// Index of the local scope for each function currently being checked.
    function_bases: Vec<usize>,
    /// Function/method scope base and caller-owned inputs which may legally
    /// appear inside a returned reference-bearing aggregate.
    aggregate_escape_contexts: Vec<(usize, HashSet<mojito_types::origin::OwnerId>)>,
    /// Explicit capture policy for each nested function body being checked.
    capture_contexts: RefCell<Vec<CapturePolicy>>,
    /// Defined structs, by name (a separate namespace from value bindings).
    structs: declaration_table::DeclarationTable<'c, StructInfo>,
    /// The declaration site of each closure storage struct `structs`
    /// registers (`register_closure_storage`), by its nested name.
    closure_sites: HashMap<String, SourceSpan>,
    /// Top-level struct symbols in the checked program, collected before body
    /// checking. Concrete Tuple types can therefore select their generated
    /// implementation independent of declaration order.
    declared_structs: declaration_table::DeclarationSet<'c>,
    /// The program's overloaded top-level names, so an overloaded `def` owns
    /// its binders under its declaration-relative owner and is named by the
    /// signature-qualified symbol the emitter names it by: its own, and an
    /// imported package's, answered from the package's declarations. Shared
    /// with the checked program it carries to the emitter.
    overload_sets: std::sync::Arc<mojito_checked::package::ProgramOverloads>,
    /// The program's module integer constants, each folded once before any
    /// declaration's symbol spells it: its own, and an imported package's.
    /// Shared with the checked program it carries to the emitter.
    program_constants: std::sync::Arc<mojito_checked::package::ProgramConstants>,
    /// The wrapper of every trait default a top-level struct inherits, in
    /// program order.
    default_wrappers: Vec<trait_defaults::DefaultWrapper>,
    /// Every trait default the check checked as its trait's member, in
    /// program order.
    trait_members: Vec<trait_defaults::TraitMember>,
    /// Top-level structs whose shell, member types, and method signatures were
    /// registered by `check_program`'s order-independent pre-passes. The
    /// source-order walk removes each entry and runs only the completion phase
    /// (conformance verification and method bodies).
    predeclared_structs: HashSet<String>,
    /// Structs whose shell registered without a parameter default that
    /// applies a function (`_mlir_value: T = f()`), which selects only once
    /// every function's constraints compile; `check_program` then adds it
    /// ([`Self::complete_shell_defaults`]).
    shells_awaiting_defaults: Vec<String>,
    /// The parameter-free module `comptime` declarations of the checked
    /// program, collected before any registers: a shell default naming one
    /// still unregistered waits for it ([`Self::deferred_defaults`]).
    declared_aliases: HashSet<String>,
    /// The parameter-free module `comptime` declarations bound to a trait
    /// value (`comptime MyTr = Copyable & Movable`), constants of the trait
    /// metatype the alias and constant passes leave alone
    /// ([`Self::bind_module_trait_constants`]).
    module_trait_constants: HashSet<String>,
    /// The module constants the declaration pass bound ahead of their
    /// statements, which a body before the statement reads; the statement's
    /// own binding replaces the pre-bound one.
    predeclared_constants: HashSet<String>,
    /// The module functions the declaration pass bound ahead of every body,
    /// by statement, whose statement does not bind them again.
    predeclared_functions: HashSet<SourceSpan>,
    /// Each module `def` name's declarations in source order, by
    /// statement: an overloaded one's binder owner is its position here
    /// ([`mojito_symbol::symbol::declaration_owner`]).
    module_defs: HashMap<String, Vec<SourceSpan>>,
    /// The module `def` names whose signatures have not bound yet, which a
    /// declaration item reading one registers on demand
    /// ([`demand::DemandDriver`]).
    pending_functions: HashSet<String>,
    /// The pending module `def` names a lookup missed since the demands
    /// were last taken.
    demanded_functions: RefCell<std::collections::BTreeSet<String>>,
    /// The `where` clauses of each constrained non-generic module constant
    /// (`comptime C: Int where (...) = ...`), by name: upstream's generator
    /// type, whose clauses each read proves where it instantiates the
    /// constant ([`Self::instantiate_constrained_constant`]).
    constrained_module_constants: HashMap<String, Vec<mojito_ast::ast::Expr>>,
    /// The `where` clauses of each constrained local constant, by its
    /// binding's owner.
    constrained_local_constants: HashMap<mojito_types::origin::OwnerId, Vec<mojito_ast::ast::Expr>>,
    /// The object of the field read being inferred: a compile-time value
    /// read there is projected, never materialized whole.
    projected_object: RefCell<Option<SourceSpan>>,
    /// Top-level traits registered by `check_program`'s pre-pass; the walk
    /// removes each entry instead of re-registering.
    predeclared_traits: HashSet<String>,
    /// Defined traits, by name (their method requirements).
    traits: declaration_table::DeclarationTable<'c, TraitInfo>,
    /// The parameter scopes of the enclosing declarations, innermost last;
    /// interior so that resolving a type that spells its own parameter list
    /// (`def[d: DType](Scalar[d]) thin -> Scalar[d]`) opens that list in
    /// place, as every annotation is resolved through `&self`.
    param_scopes: RefCell<ParamScopes>,
    /// The dependent pack element each bounded view of one stands for, by the
    /// view's parameter name (see `opaque_element`).
    pack_element_views: RefCell<HashMap<String, TableType>>,
    /// The context the checker builds types and parameter expressions in.
    param_context: ParamContext,
    /// The enclosing struct's parameters while checking its fields and methods,
    /// so `Self.T` resolves to a type parameter and `Self.n` to a value parameter.
    /// Saved/restored around a (possibly nested) struct definition.
    self_decls: Vec<ParamDecl>,
    /// What each enclosing scope knows, innermost last, as upstream's
    /// per-declaration `knownAssumptions`: the conjuncts of a declaration's
    /// own `where` clauses, and of a `comptime if`, `comptime assert`, or
    /// case guard condition, each a canonical Bool proposition. A
    /// conformance fact is a `conforms_to`, `IsTrivially*`, or pack
    /// `conforms_to` atom. Facts are kept apart from `self_decls`: adding a
    /// temporary bound to the declaration changes the identity of
    /// the type parameter.
    assumptions: RefCell<Vec<Vec<ParamExpr>>>,
    /// Source-validation mode (`validate_comptime_templates`): compile-time
    /// control flow is checked with every arm visited and the declaration's
    /// parameters symbolic, and a module-level function or method body
    /// without such a construct is declared but not checked.
    /// Per-scope function-local `comptime NAME = <type>` aliases, each the
    /// type its parameter expression names. Consulted ahead of `tparams`.
    local_type_aliases: Vec<HashMap<String, TableType>>,
    /// The parameter expression each of `local_type_aliases` was bound to,
    /// as written: a call of the alias constructs its application.
    local_type_alias_values: Vec<HashMap<String, Expr>>,
    /// Per-scope function-local `comptime NAME = <compile-time value>`
    /// bindings the checker cannot type as a runtime value (a `TypeList`
    /// construction); a compile-time position inlines the defining
    /// expression in their place.
    local_comptime_values: Vec<HashMap<String, Expr>>,
    /// Per-scope function-local `comptime NAME = <parameter expression>`
    /// bindings over the binders of the template body being checked, each
    /// beside the parameter-scope depth it was bound at: a compile-time
    /// position reads the expression, as it reads a value parameter.
    local_comptime_parameters: Vec<HashMap<String, (usize, ParamExpr)>>,
    /// The declared type of each function-local `comptime` binding of a
    /// raw parameter list, scoped as `local_comptime_parameters` is:
    /// `MetaTy::ParamList` keeps no element trait, so this keeps
    /// `KGENParamList[AnyType]` and `KGENParamList[!kgen.type]` apart.
    local_comptime_list_types: Vec<HashMap<String, TableType>>,
    /// Per-scope function-local `comptime NAME = <display>` bindings over
    /// the binders of the template body being checked, whose display the
    /// elaborator evaluates per instance: a `comptime for` over the name
    /// iterates the binding.
    local_comptime_displays: Vec<HashMap<String, comptime_validation::BoundDisplay>>,
    /// The local `comptime` bindings the executable check has declared, each
    /// by its binding: a compile-time expression the elaborator evaluates
    /// per instance may read them.
    comptime_binding_owners: HashSet<mojito_types::origin::OwnerId>,
    /// The package interfaces the check resolves its misses from, and the
    /// first of the owners reserved for their module bindings, which bind
    /// below the module scope ([`Self::installed_binding`]).
    installed: Option<(InstalledInterfaces<'c>, u32)>,
    /// How many type or parameter arguments, or local `comptime` values,
    /// the check is evaluating: an `Int` or `Bool` expression there that
    /// compiles to no parameter expression is lifted as a function
    /// ([`Self::lifted_application`]).
    lifting_positions: std::rc::Rc<std::cell::Cell<usize>>,
    /// The calls whose instance or overload the check is inferring from
    /// their run-time typing ([`Self::run_time_type`],
    /// [`Self::run_time_overload`]), which applies none of them again
    /// meanwhile.
    instance_inferences: RefCell<HashSet<SourceSpan>>,
    /// The expressions typed while an overload set is ranked
    /// ([`Self::with_argument_memo`]).
    argument_memo: RefCell<argument_memo::ArgumentMemo>,
    /// The operands an operator has already built, which its dunder's
    /// application reads as its receiver and argument rather than building
    /// them again ([`Self::with_built_operands`]).
    built_operands: RefCell<Vec<(comptime_validation::BuiltOperandKey, ParamExpr)>>,
    /// The objects of the member reads being built, each built once
    /// ([`Self::with_member_object`]).
    member_object_memo: RefCell<member_object_memo::MemberObjectMemo>,
    /// Whether the compile-time value being built is only probed for an
    /// exact literal ([`Self::exact_literal_value`]), whose failure no one
    /// reads: a shape no arm builds fails without typing it again to say
    /// why.
    probing_literal: std::cell::Cell<bool>,
    /// The module functions and static methods a compile-time call applies
    /// by name, every overload under the name a call spells
    /// ([`comptime_validation::applicable_functions`]): known before any
    /// declaration is checked, since a field type or a signature may call
    /// one declared below it.
    applicable_functions:
        declaration_table::DeclarationTable<'c, Vec<comptime_validation::ApplicableFunction>>,
    /// The package's builtin callables' folded bodies, by symbol
    /// ([`comptime_validation::FoldedBuiltin`]), as upstream's package
    /// keeps a builtin's folded body.
    folded_builtins: declaration_table::DeclarationTable<'c, comptime_validation::FoldedBuiltin>,
    /// The entry of each package callable a compile-time call named, by
    /// symbol, built from its lowered declaration on first use
    /// ([`Self::imported_applicable`]); `None` for one no call applies.
    imported_applicables:
        elsa::FrozenMap<String, Box<Option<comptime_validation::ApplicableFunction>>>,
    /// The symbols of the package callables of each family a compile-time
    /// call spelled ([`Self::listed_overloads`]).
    imported_families: elsa::FrozenMap<String, Vec<String>>,
    /// The module `def`s every declaration of which is
    /// `@always_inline("builtin")` and declares no result, whose call
    /// statement a folded builtin body drops
    /// ([`Checker::fold_builtin_bodies`]), as the pin folds such a body to
    /// nothing.
    builtin_procedures: HashSet<String>,
    /// The calls in builtin bodies whose spelled callee has no builtin
    /// overload, which the body check rejects unless an argument passed by
    /// reference is rejected first ([`Checker::builtin_call_rejection`]).
    builtin_ordinary_calls: HashSet<SourceSpan>,
    /// Whether each name a call spells reaches a builtin callable whose
    /// folded body dropped a `comptime assert`
    /// ([`Checker::spells_asserting_builtin`]).
    asserting_builtin_spellings: RefCell<HashMap<String, bool>>,
    /// The parameter value each run-time call of an asserting builtin
    /// callable folds to, by the call's span, or `None` for one that stays
    /// a call ([`Checker::record_folded_builtin_call`]).
    folded_builtin_calls: RefCell<HashMap<SourceSpan, Option<ParamExpr>>>,
    /// The module's builtin callables whose bodies have not folded, which
    /// a call applying one demands while builtin bodies fold.
    builtin_folds: builtin_fold::BuiltinFolds,
    /// The declared result of each non-generic module `def` that declares
    /// one, the first declaration's under an overloaded name: what a module
    /// constant applying it denotes ([`Self::applied_constant_expr`]).
    module_def_results: declaration_table::DeclarationTable<'c, Expr>,
    /// The expressions lifted so far, each with the application it denotes.
    lifted_applications: RefCell<Vec<comptime_validation::LiftedApplication>>,
    /// The hidden slot each temporary materialized as, by its source span,
    /// kept across probes ([`Self::temporary_owner`]).
    temporary_owners: RefCell<HashMap<SourceSpan, mojito_types::origin::OwnerId>>,
    /// The lowered name of the declaration whose body is being checked,
    /// which owns every function the check lifts from it; `None` at module
    /// scope (`__toplevel__`).
    lifting_owner: Option<String>,
    /// The index of the next function the check lifts, per owning
    /// declaration.
    lifted_counts: RefCell<HashMap<String, usize>>,
    /// The symbol each overloaded module `def` and struct method lowers
    /// to, spelled once from its typed signature by the key a call to it
    /// spells.
    declaration_symbols: RefCell<HashMap<mojito_checked::checked::GenericSite, String>>,
    /// The element type `paramfor_next_value` gives over each iterator type
    /// a `comptime for` stepped. The key is the handle itself, so two
    /// spellings of one type are each typed once.
    comptime_iterator_elements: RefCell<HashMap<TypeHandle, AstType>>,
    /// The sequence of each local display binding, by its owning
    /// declaration and identity, so that a binding checked again denotes
    /// the function it was first given.
    lifted_displays: RefCell<HashMap<(String, mojito_types::origin::OwnerId), ParamExpr>>,
    /// The application each lifted expression of the executable check
    /// denotes, by the expression: the pass records them on the checked
    /// operations when it ends ([`Self::record_lifted_applications`]), after
    /// every inference of the expression has recorded its own.
    lifted_expressions: RefCell<FactMap<SourceSpan, ParamExpr>>,
    /// The positional collectors declared `var *args`: forwarding one as a
    /// whole needs the `^`, and a read one cannot be transferred.
    owned_packs: HashSet<mojito_types::origin::OwnerId>,
    /// The bindings of executable bodies' value parameters. Each occupies a
    /// runtime slot but denotes a compile-time value, so a nested function
    /// or lambda reads it through an implicit `imm` capture.
    value_parameter_owners: HashSet<mojito_types::origin::OwnerId>,
    /// The bindings of nested `def` statements: each names its function's
    /// generator over the enclosing parameters, which a compile-time
    /// expression may call when it captures nothing
    /// ([`Self::compile_time_callee`]).
    nested_function_owners: HashSet<mojito_types::origin::OwnerId>,
    /// The bodies being checked, innermost last, each with the symbol and
    /// binder scope a nested `def` it declares is applied under
    /// ([`comptime_validation::NestedScope`]).
    nested_scopes: Vec<comptime_validation::NestedScope>,
    /// The nested `def`s a compile-time call applies by name, as the pin
    /// applies a nested function's generator to the enclosing parameters,
    /// by the binding each declares ([`Self::list_nested_application`]).
    nested_applications:
        HashMap<mojito_types::origin::OwnerId, Vec<comptime_validation::ApplicableFunction>>,
    /// The symbol each capture-free nested `def` lowers to, applied to the
    /// binders in scope where it is declared, by the binding it declares
    /// ([`Self::record_nested_symbol`]).
    nested_symbols: HashMap<mojito_types::origin::OwnerId, mojito_types::ct::FuncSymbolRef>,
    /// The functions read as values so far whose defaults their types name
    /// ([`Self::shared_defaults`]).
    declared_defaults: RefCell<Vec<comptime_validation::DeclaredDefaults>>,
    /// The loop and comprehension binders that bind the yielded element by
    /// reference (a target not declared `var` over a `ref` `__next__`
    /// result, or one declared `ref`), as upstream, so each is no tracked
    /// root a `^` may move out of.
    reference_binders: HashSet<mojito_types::origin::OwnerId>,
    /// The loop and comprehension binders neither `var` nor `ref` that hold
    /// a yielded value: as upstream binds such a target like an `imm`
    /// argument in the `__next__` result's own memory, its name cannot be
    /// assigned, but that memory is a tracked root a `^` moves out of.
    owned_value_binders: HashSet<mojito_types::origin::OwnerId>,
    /// The owners whose declaration is a `ref` binding (a `ref` local, a
    /// `ref` or bare destructuring leaf, a loop or comprehension target
    /// that borrows its element): as upstream's `ref` declaration binds a
    /// `!lit.ref` value and makes every use of its name an lvalue of the
    /// referent, a read of such a name reads through. The declaration
    /// decides it, never the binding's `!lit.ref` type
    /// ([`Self::lookup_ref_binding`]).
    ref_bindings: HashSet<mojito_types::origin::OwnerId>,
    /// While an in-place operator over an element is selected
    /// (`xs[1] += xs[0]`), the temporary standing for the element and the
    /// storage the element is, which exclusivity judges the call against
    /// ([`Self::designated_places`]).
    inplace_element: RefCell<
        Option<(
            mojito_types::origin::OwnerId,
            Vec<mojito_types::origin::OriginPlace>,
        )>,
    >,
    /// The storage the assigned call being inferred constructs its result
    /// in, which its exclusivity is judged against.
    result_slot: RefCell<Option<origins::ResultSlot>>,
    /// Each function's positional collector's parameter name, by function
    /// name, for the argument exclusivity rule's diagnostics. A name whose
    /// overloads disagree is absent.
    collector_names: declaration_table::DeclarationTable<'c, String>,
    /// Per-scope compile-time bindings of a validated body: `comptime for`
    /// variables and the declaration's value parameters. The elaborator
    /// substitutes each as a literal, so a nested function or lambda reading
    /// one captures nothing.
    compile_time_bindings: Vec<HashSet<String>>,
    /// How many compile-time positions enclose the expression being typed: a
    /// `comptime` binding's value, a `comptime if` condition, a `comptime
    /// for` iterable, a `materialize[...]` operand
    /// ([`Self::comptime_position`]). A compile-time collection is read
    /// freely there and crosses nowhere else.
    comptime_positions: std::rc::Rc<std::cell::Cell<usize>>,
    enclosing_type_params: Vec<mojito_ast::ast::TypeParam>,
    /// `enclosing_type_params` classified, list by list, in the same
    /// [`OriginParamId`](mojito_types::origin::OriginParamId) domain: each
    /// origin binder numbered by its position in the concatenation. Origin
    /// signatures read their binders from it, never from the spelling.
    enclosing_param_decls: Vec<ParamDecl>,
    /// The binders classified so far of the parameter list being classified
    /// ([`Self::classify_params_in_scope`]), in the same domain, while a
    /// later binder's type resolves: `c: Span[T, o]` reads its sibling
    /// `o: Origin[mut=m]` and `m` before the list joins
    /// `enclosing_param_decls`.
    classifying_param_decls: std::cell::RefCell<Vec<ParamDecl>>,
    /// The `Ty` denoted by a bare `Self` while checking a struct's members (the
    /// struct type) or a trait's requirements (its abstract `Self`). `None` elsewhere.
    self_ty: Option<TableType>,
    /// Trait-associated comptime requirements in scope while checking a trait's
    /// own method requirement signatures, so `Self.Element` can resolve.
    trait_self_comptime: Vec<HashMap<String, CtMemberReq>>,
    /// Exact integer constants declared by `comptime NAME = value`.
    comptimes: declaration_table::DeclarationTable<'c, mojito_common::literal::IntLiteral>,
    /// Module constants declared by `comptime NAME = <literal>`, which a
    /// trait requirement's default folds to (`Float`, `Bool`, string).
    comptime_literals: declaration_table::DeclarationTable<'c, Expr>,
    /// Module constants whose initializer folds to a closed attribute
    /// (`comptime D = DType.int16`, `comptime T = (1, 2)`, `comptime K =
    /// Int32(4)`, a string, a vector of literal lanes): the value a body's
    /// read denotes (decision D3).
    module_values: declaration_table::DeclarationTable<'c, CtValue>,
    /// Module constants whose initializer applies a function (`comptime B =
    /// f(A)`, `comptime S = size_of[T]()`), as the symbolic application the
    /// pin keeps through the check (decision D3,
    /// `docs/notes/ctfe-request-path.md`).
    comptime_applied: declaration_table::DeclarationTable<'c, ParamExpr>,
    /// Dtypes declared by `comptime NAME = <dtype>`, for SIMD element-type
    /// arguments, one map per lexical scope: a binding is visible to the
    /// rest of its block. A binding of a `[dt: DType]` parameter keys a lane
    /// symbolically, so a template body may name its own dtype through one.
    comptime_dtypes: Vec<HashMap<String, SimdDtype>>,
    /// Generic top-level type aliases declared by `comptime NAME[params] = Type`,
    /// expanded per application during type resolution. See [`ComptimeAlias`].
    comptime_aliases: declaration_table::DeclarationTable<'c, ComptimeAlias>,
    /// The module `comptime` declarations whose value is an origin, as
    /// upstream's `std.origin` declares its named origins: what
    /// [`Checker::named_origin_value`] reads a use of one from.
    origin_values: declaration_table::DeclarationTable<'c, OriginValueDecl>,
    /// Whether `self` is writable in the method body being checked — set while
    /// checking a `mut self` method's body (so `self.x = e` is allowed there).
    self_mutable: bool,
    /// An `out self` lifecycle initializer is establishing field storage.  For
    /// a reference-valued field, assigning a reference here stores its handle;
    /// later assignments write through the established handle instead.
    self_initializing: bool,
    /// Whether the method body being checked borrows its receiver (`imm`,
    /// `mut`, or a bare `ref` `self`): upstream's argument then has one
    /// origin, `self_is_origin`, which `origin_of(self)` names in the
    /// signature and the body alike, so the body's whole-receiver address
    /// is minted at `Origin::SelfParam` ([`Checker::lent_receiver`]).
    self_lent: bool,
    /// Whether a parameter annotation is being resolved: the only position
    /// where a bare `Pointer[T, _]` placeholder is concrete (as the immutable
    /// alias; upstream infers the origin per call there and rejects the
    /// placeholder elsewhere as not concrete).
    resolving_parameter_annotation: std::cell::Cell<bool>,
    /// Set while a subscript's getter is resolved only to learn its element
    /// type (upstream's `filterOverloadSet` in `emitGetterSetterAccess`):
    /// nothing is emitted, so its `raises` is no effect of the body.
    resolving_accessor_only: std::cell::Cell<bool>,
    /// The declaration currently being checked comes from a bundled
    /// standard-library crossing module ([`is_bundled_stdlib_source`]). Only
    /// such declarations may name compiler-private storage types
    /// (`__VariantStorage`) in sourceless type-annotation positions.
    bundled_stdlib_declaration: bool,
    /// The declaration currently being checked is an `enum`, whose
    /// generated members name the compiler's case-indexed `__EnumStorage`.
    enum_declaration: bool,
    /// Every fact the check decided at an occurrence, set on the node the
    /// emitter allocated for it when the check entered its statement, or
    /// on a pending record until a node holds it: the checked handoff,
    /// written as it is decided.
    emitter: RefCell<Emitter>,
    /// The type binders bounded by a trait-valued sibling (`T: Tr`), each
    /// with that sibling: as upstream decides nothing of a `ParamType` over
    /// the trait metatype, a value of one is destroyed by the generic
    /// default, and a pack's `Ts.values` is a list of `Tr`.
    trait_bounded_binders: RefCell<HashMap<mojito_types::param_expr::ParamId, ParamRef>>,
    /// The types a generic `def` call solved for the callee's binders, held
    /// from the call's typing until its transfer replay takes them.
    call_bindings: RefCell<FactMap<SourceSpan, SolvedTypes>>,
    /// The contract a direct call's typing bound
    /// ([`Self::bound_call_contract`]), held from that typing until
    /// [`Self::infer_call`] names its target and records it.
    bound_direct_calls: RefCell<FactMap<SourceSpan, mojito_checked::checked::CheckedCallContract>>,
    /// Per-body accumulation frames for inferred loan-transfer effects.
    transfer_frames: RefCell<Vec<TransferFrame>>,
    /// Inferred per-callable transfer effects, keyed by callable name
    /// (`name` / `Struct.method`); consulted at later call sites.
    transfer_effects: RefCell<FactMap<String, Vec<mojito_dialect::declaration::TransferEffect>>>,
    /// First-seen callee effects per `apply_transfer_effects` lookup. The
    /// two-phase pass reruns the check when a callee's final committed
    /// effects differ from what its stalest call-site query observed.
    effect_observations: RefCell<HashMap<String, Vec<mojito_dialect::declaration::TransferEffect>>>,
    /// Inferred higher-order call-through residues per callable, keyed like
    /// `transfer_effects`; each call site resolves them against the concrete
    /// callable it supplies.
    call_through_effects:
        RefCell<FactMap<String, Vec<mojito_dialect::declaration::CallThroughEffect>>>,
    /// First-seen call-through observations, mirroring `effect_observations`.
    call_through_observations:
        RefCell<HashMap<String, Vec<mojito_dialect::declaration::CallThroughEffect>>>,
    /// Origins transferred into a binding by a callee's store (keyed by the
    /// binding's owner) — an interior-mutability overlay over the
    /// aggregate-origin scopes, merged on lookup.
    transferred_origins:
        RefCell<FactMap<mojito_types::origin::OwnerId, Vec<mojito_types::origin::Origin>>>,
    /// Innermost-last observation frames recording whether a raising
    /// operation that escapes the bracketed region was checked inside it.
    /// Owned iteration over linear elements pushes one around its body —
    /// such a call aborts the loop and abandons residual explicit-destroy
    /// obligations — and every callable body pushes a barrier frame so a
    /// nested `def`'s raising calls never mark an enclosing loop. The
    /// `usize` is the `handled_raise_depth` at region entry: a call under a
    /// deeper depth is contained by a `try` inside the region and does not
    /// escape it, while a handler outside the region still lets the error
    /// abort the region itself.
    raise_observation_frames: RefCell<Vec<(usize, bool)>>,
    /// Whether type resolution is inside a storage annotation (a struct field
    /// or local `var` type) — the positions where explicit origin slots must
    /// be bound. An initialized local may still leave a BARE generic to infer
    /// wholly from its initializer (upstream-attested via `StringSlice`);
    /// fields and uninitialized locals may not.
    strict_storage_annotation: std::cell::Cell<StorageStrictness>,
    /// The nesting depth of the annotation being resolved: `1` at the
    /// outermost application, more inside its type arguments, where a struct
    /// must bind its origin slots whatever the annotation position allows.
    annotation_depth: std::cell::Cell<u32>,
    /// How many parametric function types spelled inline are being lowered
    /// around the annotation being resolved: the owner of an inline
    /// spelling's own binders ([`Self::inline_callable_type`]).
    inline_callable_depth: std::cell::Cell<u32>,
    /// The own `def[...]` lists of the function types being lowered around
    /// the annotation being resolved, innermost last: an origin binder one
    /// declares scopes over its own signature, so `Pointer[Int, o]` in
    /// `def[o: ImmOrigin](Pointer[Int, o])` names it
    /// ([`Self::enclosing_origin_type_param`]).
    callable_type_params: RefCell<Vec<Vec<mojito_ast::ast::TypeParam>>>,
    /// Whether the annotation being resolved belongs to a compiler-generated
    /// (`$`-mangled) declaration, whose spellings rebind already-checked types
    /// and so keep their position's leniency at every nesting depth.
    generated_declaration: std::cell::Cell<bool>,
    /// While a storage annotation is resolved with
    /// `resolve_storage_annotation_with_origins`, the explicit origin
    /// arguments its outermost struct application supplied (`(slot name,
    /// origin)`), so the binding site can judge the initializer against them
    /// after they are erased from the type. `None` = not collecting.
    storage_origin_demands: RefCell<Option<Vec<(String, mojito_types::origin::Origin)>>>,
    /// Per view-returning call, the concrete origin each origin slot of the
    /// returned struct binds (`make(xs)` over `-> P[origin_of(xs)]` binds
    /// `P`'s slot to `xs`), from the callee's [`ViewReturnOrigin`] contract
    /// substituted with the call's places, with the callee's capability over
    /// the place when the contract fixes it. `aggregate_field_origins` and
    /// `aggregate_origins` read it, so a call result — and a local bound
    /// from one — resolves a pointer field's symbolic binder exactly as a
    /// direct construction does.
    call_result_origins: RefCell<FactMap<SourceSpan, Vec<CallResultOrigin>>>,
    /// Per unpacked value, what [`Self::tuple_unpack_plan`] built the plan
    /// from beside the value's type. Checker-only: a template keeps it as the
    /// recipe of its plan.
    /// Per comprehension, the iterable of the clause that declares each of
    /// its generator binders, in clause order. Checker-only: a template keeps
    /// it as the recipe of each binder's plan.
    comprehension_iterables: RefCell<FactMap<SourceSpan, Vec<SourceSpan>>>,
    /// Per nested `def` statement, the bindings of its runtime parameters,
    /// in declaration order. Checker-only: a template keeps them as locals
    /// its statement declares.
    nested_def_params: RefCell<FactMap<SourceSpan, Vec<mojito_types::origin::OwnerId>>>,
    /// Per view-returning method call, the owned-interior tags its declared
    /// return origin projects on the receiver (see
    /// [`MethodSig::view_return_interior`]). Checker-only: the emitted loans
    /// stay whole-place.
    view_result_interiors: RefCell<FactMap<SourceSpan, Vec<String>>>,
    declaration_types: RefCell<FactMap<mojito_checked::checked::AnnotationSite, AstType>>,
    generic_parameters:
        RefCell<FactMap<mojito_checked::checked::GenericSite, Vec<mojito_types::types::ParamDecl>>>,
    /// Checked raising contract and reference-return fact per callable
    /// declaration; lowering never re-reads source `raises`/return syntax.
    declaration_effects: RefCell<
        FactMap<
            mojito_checked::checked::AnnotationSite,
            mojito_checked::checked::DeclarationEffect,
        >,
    >,
    /// Each desugared statement's replacement (a `with` statement or a
    /// sequence destructuring assignment, keyed by the statement), spliced
    /// into the final tree after the last transfer round.
    statement_desugars: RefCell<FactMap<SourceSpan, desugar::StatementDesugar>>,
    /// Positive site-sensitive drop facts retained for the later explicit-
    /// destroy CFG pass. Conditional conformances are meaningful only in the
    /// constraint environment in which a binding was checked.
    explicit_destroy_deletability: RefCell<crate::explicit_destroy::CheckedDeletability>,
    /// Reference-result reads proven copyable in their site-sensitive generic
    /// constraint environment. Final validation runs after those method scopes
    /// have been popped, so it must retain rather than recompute this fact.
    copyable_reference_result_reads: RefCell<FactSet<SourceSpan>>,
    /// Conditional expressions and tuple displays emitted under a
    /// contextual type, as upstream's storage sites emit them
    /// ([`Self::infer_in_context`]): a conditional's arms convert to it
    /// when every arm does, and a tuple display's elements convert to its
    /// element types.
    storage_contexts: RefCell<FactMap<SourceSpan, AstType>>,
    /// Reference results a statement discards (`f.params(1)` as a
    /// statement, `_ = f.params(1)`): no value is read, so no copy is
    /// required (upstream only warns that the value is unused).
    discarded_reference_results: RefCell<FactSet<SourceSpan>>,
    /// The transfers the statement being checked discards (`_ = x^`, `x^`),
    /// which use their place and consume nothing.
    discarded_transfers: RefCell<Vec<SourceSpan>>,
    /// Reference-result expressions used as method-call receivers or bound
    /// to a `mut` or `ref` parameter. The call borrows the referent for the
    /// convention (consuming receivers are gated separately), so the result
    /// is never read out as a value.
    borrowed_reference_receivers: RefCell<FactSet<SourceSpan>>,
    /// The instance each construction the checker spelled for an
    /// initializer list or a `type_of` call constructs, by the spelled call,
    /// when no source spelling names it (`It[T]`, `Scalar[dt]`, a raw list's
    /// `TypeList`): the call binds the struct's parameters against it.
    spelled_instances: RefCell<HashMap<SourceSpan, AstType>>,
    /// The initializer's own parameter list of each explicit
    /// `T.__init__[ks](…)` the checker spelled as the construction `T(…)`,
    /// by the spelled call: the construction binds it to the selected
    /// `__init__`'s own parameters, never to the struct's, as upstream binds
    /// `T[ps].__init__[ks]`. A construction re-spelled from it (`Self(…)`
    /// as the struct's, an alias's) takes the entry over; the shared flag
    /// records that a construction bound it.
    spelled_initializer_args: RefCell<HashMap<SourceSpan, SpelledInitializerArgs>>,
    /// Compile-time reads whose consumer takes the materialized value whole:
    /// the object of a field chain the checker compiled to a parameter
    /// expression (`q` of `q.a`), or an owned consumer's operand (`MP.s`
    /// passed to a `var` parameter). Each materializes no temporary, however
    /// often its span is re-inferred.
    consumed_parameter_reads: RefCell<FactSet<SourceSpan>>,
    /// Expressions whose value nothing takes ownership of: a temporary bound
    /// to a read parameter, an argument of `print`, a discarded statement
    /// expression. A linear one is abandoned there.
    unconsumed_temporaries: RefCell<FactSet<SourceSpan>>,
    /// Call results typed by one of the enclosing body's own type parameters
    /// whose bounds do not prove `Deinitable`: the caller owns each and cannot
    /// destroy it (`explicit_destroy`'s abandoned-temporary rule).
    linear_temporaries: RefCell<FactMap<SourceSpan, crate::explicit_destroy::Linear>>,
    /// Calls that leave out an argument whose parameter does not own it and
    /// whose type the enclosing body cannot destroy: the default the call
    /// evaluates is a temporary it abandons, each with its verdict.
    abandoned_defaults: RefCell<FactMap<SourceSpan, crate::explicit_destroy::Linear>>,
    /// Iterables whose selected `__iter__` raises: the loop header is a
    /// raise point (`explicit_destroy`'s raise edges).
    raising_iterations: RefCell<FactSet<SourceSpan>>,
    return_ref_contracts: Vec<Option<ReturnRefContract>>,
    /// The enclosing body's value-return annotation expression, re-resolved
    /// over the
    /// body's own places to judge a returned struct's origin tail, flagged
    /// when it belongs to a compiler-generated (`$`-mangled) specialization;
    /// `None` for a reference return.
    return_annotations: Vec<Option<(Expr, bool)>>,
    /// How each enclosing body's `return` meets its result.
    named_result_context: Vec<BodyResult>,
    /// Whether each enclosing body returns upstream's `!kgen.deferred`, so
    /// runs only at compile time and reads untyped attributes as values.
    deferred_result_bodies: Vec<bool>,
    raising_context: Vec<Option<AstType>>,
    handled_raise_depth: usize,
    /// One frame per enclosing handling `try` body, innermost last: every
    /// raise site checked in it, in first-raise order, as upstream's lazy
    /// `RaiseContext` collects its raise sites until `finalizeErrorSlots`
    /// unifies them.
    handled_raise_sites: RefCell<Vec<Vec<RaiseSite>>>,
    /// The cleanup `try` statements of `with` desugars, which re-raise
    /// only what their bodies raise ([`Self::check_try`]).
    with_cleanup_tries: RefCell<HashSet<SyntaxId>>,
    uninitialized: RefCell<HashSet<mojito_types::origin::OwnerId>>,
    /// The compilation's check context. The driver lends it for one check
    /// and takes it back; every other entry point checks in a default one.
    context: RefCell<CheckContext>,
    /// The module and name of the struct whose method is being checked, for
    /// the method's display name.
    method_site: Option<(Option<String>, String)>,
    /// The identity of every module-level callable and method whose body
    /// this pass checked, whose effect summaries a package keeps.
    top_level_callables: RefCell<HashSet<String>>,
    /// The previous checker pass, whose facts a body site with unchanged
    /// inputs takes instead of being inferred (`body_carry`).
    previous: Option<PassCarry>,
    /// What each body site of this pass wrote, for the next pass.
    body_records: RefCell<HashMap<SourceSpan, body_carry::BodyRecord>>,
    /// The effect entries the open body site has read, exactly as read.
    site_reads: RefCell<Option<Vec<(String, body_carry::ObservedEffects)>>>,
}

impl<'c> Checker<'c> {
    /// A checker over `ctx`, whose dialects are registered.
    pub fn new(ctx: &'c Context) -> Self {
        Self::new_seeded(ctx, HashMap::new(), HashMap::new())
    }

    /// Whether the program's link declares the lang struct `item`, as every
    /// program linking the bundled library does; an unlinked program (a
    /// phase test's) declares none.
    pub(crate) fn declares_lang_struct(&self, item: LangItem) -> bool {
        self.structs.contains_key(item.linked())
    }

    /// What `Self` denotes in the declaration being checked.
    fn self_type(&self) -> Option<&Ty> {
        self.self_ty.as_ref().map(TableType::ty)
    }

    /// The context a diagnostic prints a handle with, upstream's
    /// `ASTTypePrinterContext` over the parser's declarations.
    fn printer(&self) -> PrinterContext<'_> {
        PrinterContext::with_declarations(self.ctx, self)
    }

    /// `ty` as a diagnostic that leaves infer-only arguments out shows it
    /// (`Span[Int]`).
    fn elided_type(&self, ty: AstType) -> String {
        ty.display(self.printer().eliding_infer_only()).to_string()
    }

    /// [`Self::elided_type`] of a `Ty`. A type no handle stands for shows as
    /// its `Ty` does.
    fn printed_type(&self, ty: &Ty) -> String {
        self.seam
            .handle(ty)
            .map_or_else(|_| ty.to_string(), |ty| self.elided_type(ty))
    }

    /// `ty` as a diagnostic about its origins shows it, each by the names in
    /// scope (`P[origin_of(xs)]`).
    fn type_with_origins(&self, ty: AstType) -> String {
        ty.unqualified_name(self.printer().naming_origins())
    }

    /// [`Self::type_with_origins`] of a `Ty`. A type no handle stands for shows
    /// as its `Ty` does.
    fn printed_type_with_origins(&self, ty: &Ty) -> String {
        self.seam
            .handle(ty)
            .map_or_else(|_| ty.to_string(), |ty| self.type_with_origins(ty))
    }

    /// `origin` as a diagnostic shows it, by the names in scope.
    fn printed_origin_key(&self, origin: OriginKey) -> String {
        self.printer().naming_origins().source(origin).to_string()
    }

    /// `origin` as the dialects hold it ([`Seam::origin_key`]).
    fn origin_key(&self, origin: &mojito_types::origin::Origin) -> Result<OriginKey, TypeError> {
        held(self.seam.origin_key(origin))
    }

    /// [`Self::origin_key`] of each of `origins`.
    fn origin_keys<'o>(
        &self,
        origins: impl IntoIterator<Item = &'o mojito_types::origin::Origin>,
    ) -> Result<Vec<OriginKey>, TypeError> {
        (origins.into_iter())
            .map(|origin| self.origin_key(origin))
            .collect()
    }

    /// `origin` as the check's rules still over an `Origin` read it
    /// ([`Seam::origin`]).
    fn held_origin(&self, origin: OriginKey) -> Result<mojito_types::origin::Origin, TypeError> {
        held(self.seam.origin(origin))
    }

    /// The origin of the place `expr` ([`Self::place_origin`]) as the check's
    /// rules still over an `Origin` read it.
    fn held_place_origin(&self, expr: &Expr) -> Result<mojito_types::origin::Origin, TypeError> {
        self.held_origin(self.place_origin(expr)?)
    }

    /// The origin of the storage place `place`.
    fn place_key(&self, place: &mojito_types::origin::OriginPlace) -> Result<OriginKey, TypeError> {
        self.origin_key(&mojito_types::origin::Origin::Place(place.clone()))
    }

    /// The storage place `origin` is, as the check's rules still over an
    /// `OriginPlace` read it.
    fn held_place(
        &self,
        origin: OriginKey,
    ) -> Result<mojito_types::origin::OriginPlace, TypeError> {
        match self.held_origin(origin)? {
            mojito_types::origin::Origin::Place(place) => Ok(place),
            origin => Err(TypeError::InvariantViolation(format!(
                "the origin '{origin}' is no storage place"
            ))),
        }
    }

    /// How mutable `slot` says a reference is, as the check's rules still over
    /// a `Mutability` read it ([`Seam::mutability`]).
    fn held_mutability(
        &self,
        slot: &OriginMutSlot,
    ) -> Result<mojito_types::origin::Mutability, TypeError> {
        held(self.seam.mutability(slot))
    }

    /// The slot a reference as mutable as `mutability` holds
    /// ([`Seam::mutability_slot`]).
    fn mutability_slot(
        &self,
        mutability: &mojito_types::origin::Mutability,
    ) -> Result<OriginMutSlot, TypeError> {
        held(self.seam.mutability_slot(mutability))
    }

    /// The `mut=` binder that alone decides `slot`.
    fn mutability_binder(&self, slot: &OriginMutSlot) -> Option<ParamRef> {
        self.held_mutability(slot).ok()?.binder().cloned()
    }

    /// The origin of a slot nothing binds.
    fn unbound_origin(&self) -> OriginKey {
        Uniqued::new(self.ctx, OriginPayload::Unbound)
    }

    /// Whether `origin` is that of a slot nothing binds.
    fn is_unbound(&self, origin: OriginKey) -> bool {
        matches!(origin.get(self.ctx), OriginPayload::Unbound)
    }

    /// The mutability the origin binder `id` among `decls` declares
    /// ([`ParamDecl::origin_mutability`]).
    fn declared_mutability(
        &self,
        decls: &[ParamDecl],
        id: mojito_types::origin::OriginParamId,
    ) -> Option<OriginMutSlot> {
        self.mutability_slot(&ParamDecl::origin_mutability(decls, id)?)
            .ok()
    }

    /// The argument the origin binder `decl` takes for `origin`.
    fn origin_argument(&self, decl: &ParamDecl, origin: OriginKey) -> Result<TyArg, TypeError> {
        Ok(TyArg::origin_for(decl, self.held_origin(origin)?))
    }

    /// The reference `reference` is, as the check's rules still over a `RefTy`
    /// read it ([`Seam::reference_record`]).
    fn reference_record(
        &self,
        reference: &RefType,
    ) -> Result<mojito_types::origin::RefTy, TypeError> {
        held(self.seam.reference_record(reference))
    }

    /// The reference `reference` is the record of ([`Seam::held_ref`]).
    fn held_ref(&self, reference: &mojito_types::origin::RefTy) -> Result<RefType, TypeError> {
        held(self.seam.held_ref(reference))
    }

    /// `ty` as a rule of what a type conforms to is asked of it, by a caller
    /// still over a `Ty` ([`Seam::asked`]).
    fn asked(&self, ty: &Ty) -> AstType {
        self.seam.asked(ty)
    }

    /// `ty` as the check's rules still over a `Ty` read it ([`Seam::ty`]).
    fn held_type(&self, ty: impl Into<TypeHandle>) -> Result<Ty, TypeError> {
        held(self.seam.ty(AstType(ty.into())))
    }

    /// `ty`, a type a value or a declaration has, as the dialects hold it
    /// ([`Seam::handle`]).
    fn type_handle(&self, ty: &Ty) -> Result<AstType, TypeError> {
        held(self.seam.handle(ty))
    }

    /// [`Self::type_handle`] of each of `types`.
    fn type_handles<'t>(
        &self,
        types: impl IntoIterator<Item = &'t Ty>,
    ) -> Result<Vec<AstType>, TypeError> {
        types.into_iter().map(|ty| self.type_handle(ty)).collect()
    }

    /// [`Self::type_handle`] of a type there may be none of.
    fn optional_handle(&self, ty: Option<&Ty>) -> Result<Option<AstType>, TypeError> {
        ty.map(|ty| self.type_handle(ty)).transpose()
    }

    /// `arguments`, a declaration's compile-time ones, as the dialects hold
    /// them ([`Seam::argument`]).
    fn argument_handles(&self, arguments: &[TyArg]) -> Result<Vec<PayloadTyArg>, TypeError> {
        arguments
            .iter()
            .map(|argument| held(self.seam.argument(argument)))
            .collect()
    }

    /// The attribute a bracket argument bound to, as the dialects hold it.
    fn attribute_handle(&self, bound: Option<&TyArg>) -> Result<Option<PayloadTyArg>, TypeError> {
        bound
            .map(|bound| held(self.seam.argument(bound)))
            .transpose()
    }

    /// [`Self::argument_handles`] of a list there may be none of.
    fn optional_argument_handles(
        &self,
        arguments: Option<&[TyArg]>,
    ) -> Result<Option<Vec<PayloadTyArg>>, TypeError> {
        arguments
            .map(|arguments| self.argument_handles(arguments))
            .transpose()
    }

    /// `arguments` as the check's rules still over a `TyArg` read them
    /// ([`Seam::arguments`]).
    fn held_arguments(&self, arguments: &[PayloadTyArg]) -> Result<Vec<TyArg>, TypeError> {
        held(self.seam.arguments(arguments))
    }

    /// The type a call returning `reference`, whose referent it bound to
    /// `referent`, has ([`Seam::reference_to`]).
    fn reference_handle(
        &self,
        referent: AstType,
        reference: &mojito_types::origin::RefTy,
    ) -> Result<AstType, TypeError> {
        held(self.seam.reference_to(
            referent,
            (&reference.origin, &reference.mutability),
            &reference.address_space,
        ))
    }

    /// `ty` as the type argument of an application.
    fn type_argument(&self, ty: AstType) -> Result<TyArg, TypeError> {
        self.held_type(ty).map(TyArg::Ty)
    }

    /// The type `ty` as a compile-time value ([`ParamContext::type_shape`]).
    fn shape(&self, ty: AstType) -> Result<ParamExpr, TypeError> {
        (self.held_type(ty)).map(|ty| self.param_context.type_shape(ty))
    }

    /// The compile-time value `value` as an argument of an application.
    fn value_argument(&self, value: &ParamExpr) -> Result<PayloadTyArg, TypeError> {
        held(self.seam.key(value)).map(PayloadTyArg::Val)
    }

    /// The origins of `instance`, an instance of a struct, when there is one,
    /// and else `fallback`.
    fn instance_origins_or(
        &self,
        instance: Option<AstType>,
        fallback: &[OriginKey],
    ) -> Vec<OriginKey> {
        let applied = instance.and_then(|instance| instance.non_pointer_struct(self.ctx));
        applied.map_or_else(
            || fallback.to_vec(),
            |applied| {
                (applied.args.iter())
                    .filter_map(|argument| match argument {
                        PayloadTyArg::Origin { origin, .. } => Some(*origin),
                        _ => None,
                    })
                    .collect()
            },
        )
    }

    /// The type a raising callee that declares `error` raises: the library's
    /// `Error` when it names none.
    fn raised_type(&self, error: Option<AstType>) -> AstType {
        error.unwrap_or_else(|| AstType::error(self.ctx))
    }

    /// [`Self::held_type`] of each of `types`.
    fn held_types(&self, types: Vec<AstType>) -> Result<Vec<Ty>, TypeError> {
        types.into_iter().map(|ty| self.held_type(ty)).collect()
    }

    /// The reference `ty` is the type of, as the check's rules still over a
    /// `RefTy` read it ([`Seam::held_reference`]).
    fn held_reference(&self, ty: AstType) -> Option<mojito_types::origin::RefTy> {
        self.seam.held_reference(ty)
    }

    /// The type a read of a value of `ty` has: a reference is read through.
    fn read_through(&self, ty: AstType) -> AstType {
        ty.referent(self.ctx).unwrap_or(ty)
    }

    /// The type a collector of `element`s binds its argument `index` at: a
    /// pack the instantiation bound has one for each. `None` past those.
    fn collected_type(&self, element: AstType, index: usize) -> Option<AstType> {
        element
            .runtime_pack_elements(self.ctx)
            .map_or(Some(element), |elements| elements.get(index).copied())
    }

    /// The type of the compile-time value `value`. `None` for a type, a list,
    /// or a tuple, whose meta-type is no value's.
    fn value_type(&self, value: &ParamExpr) -> Option<AstType> {
        value.meta().as_value().map(|ty| self.asked(ty))
    }

    /// Whether `value` is a compile-time value of a `T`.
    fn is_value_of<T: pliron::r#type::Type>(&self, value: &ParamExpr) -> bool {
        self.value_type(value)
            .is_some_and(|ty| ty.isa::<T>(self.ctx))
    }

    /// Whether `error`, the type a signature raises, is the one that never is.
    fn is_never(&self, error: AstType) -> bool {
        error.isa::<NeverType>(self.ctx)
    }

    /// The struct `name` applied to `arguments`, as the check's rules still
    /// over a `Ty` read it ([`Seam::applied`]).
    fn instance_of(&self, name: &str, arguments: &[TyArg]) -> Result<Ty, TypeError> {
        self.held_type(held(self.seam.applied(name, arguments))?)
    }

    /// [`table_type`] in the check's context.
    fn table_type(&self, ty: Ty) -> Result<TableType, TypeError> {
        table_type(self.ctx, ty)
    }

    /// `ty` as a declaration table holds it ([`Seam::table`]).
    fn table_row(&self, ty: AstType) -> Result<TableType, TypeError> {
        held(self.seam.table(ty))
    }

    /// [`table_types`] in the check's context.
    fn table_types<C: FromIterator<TableType>>(
        &self,
        types: impl IntoIterator<Item = Ty>,
    ) -> Result<C, TypeError> {
        table_types(self.ctx, types)
    }

    /// [`table_params`] in the check's context.
    fn table_params(&self, decls: Vec<ParamDecl>) -> Result<TableParams, TypeError> {
        table_params(self.ctx, decls)
    }

    /// [`Self::table_type`] of a type there may be none of.
    fn table_option(&self, ty: Option<Ty>) -> Result<Option<TableType>, TypeError> {
        ty.map(|ty| self.table_type(ty)).transpose()
    }

    /// Whether a value of `ty` is memory-only, which upstream passes to and
    /// returns from a call by address. A compiler-known type upstream
    /// declares `TrivialRegisterPassable` (a scalar, a pointer, a literal)
    /// and a function value, which upstream holds as a raw MLIR value, are
    /// passed in registers; a closure's storage is a struct, passed as its
    /// captures allow.
    pub(crate) fn memory_only(&self, ty: AstType) -> bool {
        !ty.trivially_register_passable_leaf(self.ctx)
            && ty.callable(self.ctx).is_none()
            && self.register_passability(ty) != traits::RegisterPassability::Proven
    }

    /// Whether a parameter declared with `convention` and type `declared`
    /// receives its argument by address
    /// ([`mojito_checked::checked::CheckedArgumentConvention::by_address`]):
    /// a `mut` or `ref` one, and a `read` one of a type not proven
    /// register-passable as declared, as upstream's signature makes it a
    /// `!lit.ref` before any substitution.
    pub(crate) fn declared_by_address(
        &self,
        convention: Option<ArgConvention>,
        declared: AstType,
    ) -> bool {
        match convention {
            Some(ArgConvention::Mut | ArgConvention::Ref) => true,
            None | Some(ArgConvention::Imm) => self.memory_only(declared),
            Some(ArgConvention::Var | ArgConvention::Deinit | ArgConvention::Out) => false,
        }
    }

    /// [`Self::declared_by_address`] for each parameter of a signature
    /// whose declared `conventions` and parameter types are `declared`,
    /// else, where it records none, its `bound` ones.
    pub(crate) fn declared_by_address_slots(
        &self,
        conventions: &[Option<ArgConvention>],
        declared: &[AstType],
        bound: &[AstType],
    ) -> Vec<bool> {
        conventions
            .iter()
            .enumerate()
            .map(|(index, convention)| {
                declared
                    .get(index)
                    .or_else(|| bound.get(index))
                    .is_some_and(|ty| self.declared_by_address(*convention, *ty))
            })
            .collect()
    }

    fn new_seeded(
        ctx: &'c Context,
        transfer_seed: HashMap<String, Vec<mojito_dialect::declaration::TransferEffect>>,
        call_through_seed: HashMap<String, Vec<mojito_dialect::declaration::CallThroughEffect>>,
    ) -> Self {
        // The bundled seeds are never inferred from bodies, so a prior
        // round's committed map overlays them rather than replacing them.
        let mut transfer_effects = seeded_transfer_effects();
        for (callable, effects) in transfer_seed {
            let entry = transfer_effects.entry(callable).or_default();
            for effect in effects {
                if !entry.contains(&effect) {
                    entry.push(effect);
                }
            }
        }
        Self {
            ctx,
            seam: Seam::new(ctx),
            scopes: vec![HashMap::new()],
            signature_scopes: 0,
            signature_arguments: RefCell::new(Vec::new()),
            mutable_scopes: vec![HashMap::new()],
            owner_scopes: vec![HashMap::new()],
            aggregate_origin_scopes: vec![HashMap::new()],
            aggregate_field_origin_scopes: vec![HashMap::new()],
            storage_origin_demand_scopes: vec![HashMap::new()],
            call_result_origins: RefCell::new(FactMap::default()),
            reference_parameter_scopes: vec![HashMap::new()],
            reference_parameter_binders: HashMap::new(),
            callable_origin_scopes: vec![HashMap::new()],
            next_owner: std::cell::Cell::new(0),
            fresh_owner_cursor: std::cell::Cell::new(0),
            owner_ceiling: std::cell::Cell::new(None),
            owner_range_split: std::cell::Cell::new(false),
            signature_origin_leniency: std::cell::Cell::new(false),
            enclosing_struct_type_params: std::cell::Cell::new(0),
            function_bases: Vec::new(),
            aggregate_escape_contexts: Vec::new(),
            capture_contexts: RefCell::new(Vec::new()),
            structs: declaration_table::DeclarationTable::default(),
            closure_sites: HashMap::new(),
            declared_structs: declaration_table::DeclarationSet::default(),
            overload_sets: std::sync::Arc::default(),
            program_constants: std::sync::Arc::default(),
            default_wrappers: Vec::new(),
            trait_members: Vec::new(),
            predeclared_structs: HashSet::new(),
            shells_awaiting_defaults: Vec::new(),
            declared_aliases: HashSet::new(),
            module_trait_constants: HashSet::new(),
            predeclared_constants: HashSet::new(),
            predeclared_functions: HashSet::new(),
            module_defs: HashMap::new(),
            pending_functions: HashSet::new(),
            demanded_functions: RefCell::new(std::collections::BTreeSet::new()),
            constrained_module_constants: HashMap::new(),
            constrained_local_constants: HashMap::new(),
            projected_object: RefCell::new(None),
            predeclared_traits: HashSet::new(),
            traits: declaration_table::DeclarationTable::default(),
            param_scopes: RefCell::new(ParamScopes::default()),
            pack_element_views: RefCell::new(HashMap::new()),
            param_context: ParamContext::shared(),
            self_decls: Vec::new(),
            assumptions: RefCell::new(Vec::new()),
            local_type_aliases: vec![HashMap::new()],
            local_type_alias_values: vec![HashMap::new()],
            local_comptime_values: vec![HashMap::new()],
            local_comptime_parameters: vec![HashMap::new()],
            local_comptime_list_types: vec![HashMap::new()],
            local_comptime_displays: vec![HashMap::new()],
            comptime_binding_owners: HashSet::new(),
            installed: None,
            lifting_positions: std::rc::Rc::default(),
            instance_inferences: RefCell::new(HashSet::new()),
            argument_memo: RefCell::default(),
            built_operands: RefCell::default(),
            member_object_memo: RefCell::default(),
            probing_literal: std::cell::Cell::new(false),
            applicable_functions: declaration_table::DeclarationTable::default(),
            folded_builtins: declaration_table::DeclarationTable::default(),
            imported_applicables: elsa::FrozenMap::new(),
            imported_families: elsa::FrozenMap::new(),
            builtin_procedures: HashSet::new(),
            builtin_ordinary_calls: HashSet::new(),
            asserting_builtin_spellings: RefCell::new(HashMap::new()),
            folded_builtin_calls: RefCell::new(HashMap::new()),
            builtin_folds: builtin_fold::BuiltinFolds::default(),
            module_def_results: declaration_table::DeclarationTable::default(),
            lifted_applications: RefCell::new(Vec::new()),
            temporary_owners: RefCell::new(HashMap::new()),
            lifting_owner: None,
            lifted_counts: RefCell::new(HashMap::new()),
            declaration_symbols: RefCell::new(HashMap::new()),
            comptime_iterator_elements: RefCell::new(HashMap::new()),
            lifted_displays: RefCell::new(HashMap::new()),
            lifted_expressions: RefCell::new(FactMap::default()),
            owned_packs: HashSet::new(),
            value_parameter_owners: HashSet::new(),
            nested_function_owners: HashSet::new(),
            nested_scopes: Vec::new(),
            nested_applications: HashMap::new(),
            nested_symbols: HashMap::new(),
            declared_defaults: RefCell::new(Vec::new()),
            reference_binders: HashSet::new(),
            owned_value_binders: HashSet::new(),
            ref_bindings: HashSet::new(),
            inplace_element: RefCell::new(None),
            result_slot: RefCell::new(None),
            collector_names: declaration_table::DeclarationTable::default(),
            compile_time_bindings: vec![HashSet::new()],
            comptime_positions: std::rc::Rc::default(),
            enclosing_type_params: Vec::new(),
            enclosing_param_decls: Vec::new(),
            classifying_param_decls: std::cell::RefCell::default(),
            self_ty: None,
            trait_self_comptime: Vec::new(),
            comptimes: declaration_table::DeclarationTable::default(),
            comptime_literals: declaration_table::DeclarationTable::default(),
            module_values: declaration_table::DeclarationTable::default(),
            comptime_applied: declaration_table::DeclarationTable::default(),
            comptime_dtypes: vec![HashMap::new()],
            comptime_aliases: declaration_table::DeclarationTable::default(),
            origin_values: declaration_table::DeclarationTable::default(),
            self_mutable: false,
            self_initializing: false,
            self_lent: false,
            bundled_stdlib_declaration: false,
            enum_declaration: false,
            emitter: RefCell::new(Emitter::default()),
            trait_bounded_binders: RefCell::new(HashMap::new()),
            call_bindings: RefCell::new(FactMap::default()),
            bound_direct_calls: RefCell::new(FactMap::default()),
            transfer_frames: RefCell::new(Vec::new()),
            transfer_effects: RefCell::new(transfer_effects.into()),
            resolving_parameter_annotation: std::cell::Cell::new(false),
            resolving_accessor_only: std::cell::Cell::new(false),
            effect_observations: RefCell::new(HashMap::new()),
            call_through_effects: RefCell::new(call_through_seed.into()),
            call_through_observations: RefCell::new(HashMap::new()),
            transferred_origins: RefCell::new(FactMap::default()),
            raise_observation_frames: RefCell::new(Vec::new()),
            strict_storage_annotation: std::cell::Cell::new(StorageStrictness::Off),
            annotation_depth: std::cell::Cell::new(0),
            inline_callable_depth: std::cell::Cell::new(0),
            callable_type_params: RefCell::new(Vec::new()),
            generated_declaration: std::cell::Cell::new(false),
            storage_origin_demands: RefCell::new(None),
            comprehension_iterables: RefCell::new(FactMap::default()),
            nested_def_params: RefCell::new(FactMap::default()),
            view_result_interiors: RefCell::new(FactMap::default()),
            declaration_types: RefCell::new(FactMap::default()),
            generic_parameters: RefCell::new(FactMap::default()),
            declaration_effects: RefCell::new(FactMap::default()),
            statement_desugars: RefCell::new(FactMap::default()),
            explicit_destroy_deletability: RefCell::new(
                crate::explicit_destroy::CheckedDeletability::default(),
            ),
            copyable_reference_result_reads: RefCell::new(FactSet::default()),
            storage_contexts: RefCell::new(FactMap::default()),
            discarded_reference_results: RefCell::new(FactSet::default()),
            discarded_transfers: RefCell::new(Vec::new()),
            borrowed_reference_receivers: RefCell::new(FactSet::default()),
            spelled_instances: RefCell::new(HashMap::new()),
            spelled_initializer_args: RefCell::new(HashMap::new()),
            consumed_parameter_reads: RefCell::new(FactSet::default()),
            unconsumed_temporaries: RefCell::new(FactSet::default()),
            linear_temporaries: RefCell::new(FactMap::default()),
            abandoned_defaults: RefCell::new(FactMap::default()),
            raising_iterations: RefCell::new(FactSet::default()),
            return_ref_contracts: Vec::new(),
            return_annotations: Vec::new(),
            named_result_context: Vec::new(),
            deferred_result_bodies: Vec::new(),
            raising_context: Vec::new(),
            handled_raise_depth: 0,
            handled_raise_sites: RefCell::new(Vec::new()),
            with_cleanup_tries: RefCell::new(HashSet::new()),
            uninitialized: RefCell::new(HashSet::new()),
            context: RefCell::new(CheckContext::default()),
            top_level_callables: RefCell::new(HashSet::new()),
            method_site: None,
            previous: None,
            body_records: RefCell::new(HashMap::new()),
            site_reads: RefCell::new(None),
        }
    }

    fn raising_allowed(&self) -> bool {
        self.handled_raise_depth > 0
            || self
                .raising_context
                .last()
                .is_some_and(|error| error.is_some_and(|ty| !self.is_never(ty)))
    }

    fn require_error(&self, operation: impl Into<String>, error: AstType) -> Result<(), TypeError> {
        self.require_error_at(RaiseSiteKind::Fixed, operation, error)
    }

    /// Record that the call at `span` raises `error`, and require its
    /// context to take it: a context propagating another error type takes
    /// it through that type's `@implicit` constructor, which the call's
    /// error region runs before the raise, as upstream's `emitRaise`
    /// converts the raised value to the error slot's type.
    fn require_call_error(
        &self,
        span: SourceSpan,
        operation: impl Into<String>,
        error: AstType,
    ) -> Result<(), TypeError> {
        self.record_call_effect(span.clone(), error);
        self.require_error_at(RaiseSiteKind::Call(span), operation, error)
    }

    /// Require the context of the `raise` of `value` to take `error`, the
    /// type the value raises: inside a handling `try` the site joins the
    /// body's unification ([`Self::unify_try_errors`]), which converts the
    /// value where its type is not the unified one.
    fn require_raise_value(
        &self,
        value: &Expr,
        source: AstType,
        error: AstType,
    ) -> Result<(), TypeError> {
        self.require_error_at(
            RaiseSiteKind::Value {
                expr: value.clone(),
                source,
            },
            "'raise'",
            error,
        )
    }

    /// The error type a `raise` here propagates out of the function: the
    /// declared one, outside every `try` body that handles it.
    fn propagated_error(&self) -> Option<AstType> {
        (self.handled_raise_depth == 0)
            .then(|| self.raising_context.last().copied())
            .flatten()
            .flatten()
    }

    /// Open a handling `try` body's raise-site frame.
    fn open_try_raise_sites(&mut self) {
        self.handled_raise_depth += 1;
        self.handled_raise_sites.borrow_mut().push(Vec::new());
    }

    /// Close the innermost handling `try` body's frame, returning its raise
    /// sites in first-raise order.
    fn take_try_raise_sites(&mut self) -> Vec<RaiseSite> {
        let sites = self
            .handled_raise_sites
            .borrow_mut()
            .pop()
            .unwrap_or_default();
        self.handled_raise_depth -= 1;
        sites
    }

    /// The error type a handling `try` binds, unified over the raise sites
    /// of its body as upstream's `RaiseContext::finalizeErrorSlots` does:
    /// `Error` when nothing raises, else the pairwise common type of the
    /// distinct raised types in first-raise order (`getCommonType`, which
    /// fails on an ambiguous merge too), else `Error` when every raised
    /// type converts to it implicitly. Each site raising another type
    /// converts to the unified one at its raise.
    fn unify_try_errors(&self, sites: &[RaiseSite]) -> Result<AstType, TypeError> {
        let mut distinct: Vec<AstType> = Vec::new();
        for site in sites {
            if !distinct
                .iter()
                .any(|known| known.is_equal_canon(self.ctx, site.ty))
            {
                distinct.push(site.ty);
            }
        }
        let error = AstType::error(self.ctx);
        let Some((first, rest)) = distinct.split_first() else {
            return Ok(error);
        };
        let mut merged = Some(*first);
        for next in rest {
            let Some(ty) = merged else { break };
            merged = match self.common_type(ty, *next, None)? {
                operators::CommonType::Common(common) => Some(common),
                operators::CommonType::Ambiguous | operators::CommonType::Incompatible => None,
            };
        }
        let unified = if let Some(ty) = merged {
            ty
        } else {
            for ty in &distinct {
                if !self.converts_implicitly(*ty, error)? {
                    return Err(TypeError::TryErrorUnification {
                        types: distinct
                            .iter()
                            .map(|ty| ty.display(self.printer()).to_string())
                            .collect(),
                    });
                }
            }
            error
        };
        for site in sites {
            self.convert_raise_site(site, unified)?;
        }
        Ok(unified)
    }

    /// Convert the error `site` raises to `to`, its handler's type, at the
    /// raise, as upstream's raise site converts into the handler's error
    /// slot: a `raise` statement's operand as an implicit conversion, a
    /// call's or a re-raising `try`'s error through the recorded
    /// `raise_conversion`; a site without a conversion seam must raise
    /// `to` already.
    fn convert_raise_site(&self, site: &RaiseSite, to: AstType) -> Result<(), TypeError> {
        let mismatch = || TypeError::RaiseTypeMismatch {
            expected: to.display(self.printer()).to_string(),
            found: site.ty.display(self.printer()).to_string(),
        };
        match &site.at {
            RaiseSiteKind::Value { expr, source } => {
                if !source.is_equal_canon(self.ctx, to)
                    && !self.record_implicit_conversion(expr, *source, to)?
                {
                    return Err(mismatch());
                }
            }
            _ if site.ty.is_equal_canon(self.ctx, to) => {}
            RaiseSiteKind::Call(span) | RaiseSiteKind::Reraise(span) => {
                let conversion = self.raise_conversion(site.ty, to)?.ok_or_else(mismatch)?;
                self.record_at(span.clone()).raise_conversion = Some(Box::new(conversion));
            }
            RaiseSiteKind::Fixed => return Err(mismatch()),
        }
        Ok(())
    }

    fn require_error_at(
        &self,
        site: RaiseSiteKind,
        operation: impl Into<String>,
        error: AstType,
    ) -> Result<(), TypeError> {
        if self.resolving_accessor_only.get() {
            return Ok(());
        }
        // A raising operation escapes the innermost observed region (a
        // linear owned-iteration body) unless a `try` INSIDE that region
        // contains it — a handler outside the region still aborts the region.
        if let Some((baseline, flag)) = self.raise_observation_frames.borrow_mut().last_mut()
            && self.handled_raise_depth <= *baseline
        {
            *flag = true;
        }
        if self.handled_raise_depth > 0 {
            if let Some(sites) = self.handled_raise_sites.borrow_mut().last_mut() {
                let site = RaiseSite {
                    ty: error,
                    at: site,
                };
                // A call checked again (an overload's re-run) is one site,
                // at the type its last check raised.
                match sites.iter_mut().find(|known| known.at.same_call(&site.at)) {
                    Some(known) => *known = site,
                    None => sites.push(site),
                }
            }
            return Ok(());
        }
        if let Some(Some(expected)) = self.raising_context.last().copied() {
            if expected.is_equal_canon(self.ctx, error) {
                return Ok(());
            }
            if let RaiseSiteKind::Call(span) | RaiseSiteKind::Reraise(span) = site
                && let Some(conversion) = self.raise_conversion(error, expected)?
            {
                self.record_at(span).raise_conversion = Some(Box::new(conversion));
                return Ok(());
            }
            return Err(TypeError::RaiseTypeMismatch {
                expected: expected.display(self.printer()).to_string(),
                found: error.display(self.printer()).to_string(),
            });
        }
        if self.raising_allowed() {
            Ok(())
        } else {
            Err(TypeError::UnhandledRaise(operation.into()))
        }
    }

    /// The conversion of a raised `from` to the error `to` its context
    /// propagates: `to`'s `@implicit` constructor from it, when that
    /// neither raises nor borrows its source.
    fn raise_conversion(
        &self,
        from: AstType,
        to: AstType,
    ) -> Result<Option<mojito_checked::checked::ConversionMaterialization>, TypeError> {
        let Some(selected) = self
            .implicit_conversion_constructor(from, to)?
            .filter(|selected| {
                selected.error.is_none()
                    && selected.source_borrow.is_none()
                    && selected.materialization.is_none()
            })
        else {
            return Ok(None);
        };
        Ok(Some(mojito_checked::checked::ConversionMaterialization {
            instantiated_args: self
                .argument_handles(&self.conversion_instantiation(&selected, None)?)?,
            constructor: selected.target,
            ty: to,
            reads: !selected.consumes_source,
            by_address: !selected.consumes_source
                && (selected.declared_by_address.is_none() || self.memory_only(from)),
        }))
    }

    fn record_call_effect(&self, span: SourceSpan, error: AstType) {
        self.record_at(span).effects = Some(mojito_checked::checked::EffectFacts {
            raises: Some(error),
            may_suspend: false,
            diverges: false,
            invalidations: Vec::new(),
        });
    }

    /// The origins a call through a value of `ty` may access: a callable
    /// struct's (a closure's storage) are its fields' at its arguments, a
    /// callable type's its concrete environment's.
    fn concrete_callable_captures(&self, ty: AstType) -> Vec<mojito_types::origin::CaptureOrigin> {
        if self.is_callable_struct(ty) || ty.callable(self.ctx).is_some() {
            return self.capture_origins_in_type(ty);
        }
        Vec::new()
    }

    /// Whether `ty` is a struct conforming to a callable contract: a
    /// closure's storage.
    fn is_callable_struct(&self, ty: AstType) -> bool {
        ty.non_pointer_struct(self.ctx)
            .and_then(|applied| self.structs.get(applied.symbol.as_str()))
            .is_some_and(|info| info.callable_conformance.is_some())
    }

    /// Retain every concrete environment access that may happen while a call is
    /// active. Callable arguments are included because Mojito supports only
    /// non-escaping downward funargs: their environments may be invoked by the
    /// callee before it returns.
    fn call_capture_effects(
        &self,
        types: impl IntoIterator<Item = AstType>,
    ) -> Vec<mojito_types::origin::CaptureOrigin> {
        use mojito_types::origin::CaptureOriginSet;
        let captures = types
            .into_iter()
            .flat_map(|ty| self.concrete_callable_captures(ty))
            .collect::<Vec<_>>();
        CaptureOriginSet::concrete(captures).0
    }

    fn record_call_capture_effects(
        &self,
        span: SourceSpan,
        types: impl IntoIterator<Item = AstType>,
    ) -> Vec<mojito_types::origin::CaptureOrigin> {
        let captures = self.call_capture_effects(types);
        if captures.is_empty() {
            return captures;
        }
        self.record_capture_accesses(span, &captures);
        captures
    }

    /// Record a call's environment accesses at `span`.
    fn record_capture_accesses(
        &self,
        span: SourceSpan,
        captures: &[mojito_types::origin::CaptureOrigin],
    ) {
        self.record_at(span).call_capture_accesses = Some(captures.to_vec());
    }

    fn record_call_environment_effects(
        &self,
        span: SourceSpan,
        callable: AstType,
        param_args: &[mojito_ast::ast::ParamArg],
        attributes: &[Option<PayloadTyArg>],
        args: &[Expr],
        kwargs: &[mojito_ast::ast::KwArg],
    ) -> Result<(), TypeError> {
        // Call checking may have supplied essential context to an argument
        // before capture-effect collection runs (notably an empty collection
        // display, an exact literal, or an overloaded callable value). Reuse
        // that checked type instead of independently re-inferring the syntax
        // without its selected parameter contract.
        let checked_argument_type = |expression: &Expr| {
            let checked = { self.fact(&expression.source_span(), |facts| facts.ty.as_ref()) };
            match checked {
                Some(ty) => Ok(ty),
                None => self.infer(expression),
            }
        };
        let mut types = Vec::with_capacity(1 + param_args.len() + args.len() + kwargs.len());
        types.push(callable);
        for expression in runtime_param_arg_expressions(param_args, attributes) {
            // A bracket argument is a compile-time position.
            let _position = self.comptime_position();
            types.push(checked_argument_type(expression)?);
        }
        for argument in args {
            types.push(checked_argument_type(argument)?);
        }
        for argument in kwargs {
            types.push(checked_argument_type(&argument.value)?);
        }
        self.record_call_capture_effects(span, types);
        Ok(())
    }

    /// Type every bracket argument a call still evaluates at run time
    /// (`Counter[1 + Self.n](i)` in a generic body), so its lowering reads
    /// checked facts. One the call already typed keeps its contextual type.
    /// `attributes` are what the call's binder bound each argument to
    /// ([`mojito_checked::checked::NodeFacts::parameter_attributes`]).
    fn type_runtime_param_args(
        &self,
        param_args: &[mojito_ast::ast::ParamArg],
        attributes: &[Option<PayloadTyArg>],
    ) -> Result<(), TypeError> {
        // A bracket argument is a compile-time position.
        let _position = self.comptime_position();
        for expression in runtime_param_arg_expressions(param_args, attributes) {
            if !self.has_fact(&expression.source_span(), |facts| facts.ty.is_some()) {
                self.infer(expression)?;
            }
        }
        Ok(())
    }

    /// The bracket attributes the call at `span` recorded
    /// ([`mojito_checked::checked::NodeFacts::parameter_attributes`]),
    /// empty when every argument is a run-time value.
    fn recorded_bracket_attributes(&self, span: &SourceSpan) -> Vec<Option<PayloadTyArg>> {
        self.fact(span, |facts| facts.parameter_attributes.as_ref())
            .map_or_default(|binding| binding.source_order())
    }

    fn declared_error(
        &self,
        raises: bool,
        raises_type: Option<&Expr>,
    ) -> Result<Option<Ty>, TypeError> {
        if !raises {
            return Ok(None);
        }
        Ok(Some(match raises_type {
            Some(error) => self.held_type(self.ty_from_anno(error)?)?,
            None => Ty::error(),
        }))
    }

    /// Contextually instantiate a generic function value when a monomorphic
    /// callable type supplies all of its type information. Runtime execution is
    /// still type-erased; this produces the checked callable view used by the
    /// binding or argument site.
    /// The signature of the function the type `to` inflates
    /// ([`Self::register_inflated_function`]); `None` for any other type.
    fn inflated_signature(&self, to: AstType) -> Option<AstType> {
        let applied = to.non_pointer_struct(self.ctx)?;
        if !mojito_symbol::symbol::is_inflated_function_name(&applied.symbol) {
            return None;
        }
        let info = self.structs.get(applied.symbol.as_str())?;
        info.callable_conformance.as_ref().map(TableType::handle)
    }

    /// Whether `from`, a function's type, is the signature the type `to`
    /// inflates: the reference binds `to` as its inflated value.
    fn inflates_to(&self, from: AstType, to: AstType) -> bool {
        let Some(signature) = self.inflated_signature(to) else {
            return false;
        };
        from.callable(self.ctx).is_some()
            && (self.converts_by_origins(from, signature)
                || from.same_generic_callable(self.ctx, signature))
    }

    /// Whether `from` coerces to `to` ([`AstType::coerces`]), or does once
    /// each origin's `mut=` argument whose origin both sides bind is left to
    /// those origins ([`Self::defer_bound_mutability`]): the checker
    /// relates bound origins by their own rule, an `ImmOrigin` cast of
    /// storage binding as the storage, so the value that follows each
    /// origin must not decide apart from it. A `mut=` value the target
    /// spells over an unbound origin (`Span[mut=False, T, _]`) still
    /// decides, as upstream's converts only through an implicit
    /// constructor.
    fn converts_by_origins(&self, from: AstType, to: AstType) -> bool {
        from.coerces(self.ctx, to) || {
            let (from, to) = self.defer_bound_mutability(from, to);
            from.coerces(self.ctx, to)
        }
    }

    /// Whether `ty` converts to `Int` with no constructor.
    fn converts_to_int(&self, ty: AstType) -> bool {
        self.converts_by_origins(ty, AstType::int(self.ctx))
    }

    /// `from` and `to` with each origin's `mut=` argument unsolved where
    /// both instances, of one struct at one position, bind its origin. Two
    /// known values that differ stay, and so does an immutable target over
    /// a source whose `mut=` value reads a binder (a member's `Self.mut`):
    /// a mutable instance, or one an instance may make mutable, reaches an
    /// immutable one only through a converting constructor, as upstream's
    /// `Span` view does.
    fn defer_bound_mutability(&self, from: AstType, to: AstType) -> (AstType, AstType) {
        let ctx = self.ctx;
        if let Some(to) = member_with_open_mutability(ctx, from, to) {
            return (from, to);
        }
        let (Some(held), Some(expected)) =
            (from.non_pointer_struct(ctx), to.non_pointer_struct(ctx))
        else {
            return (from, to);
        };
        if held.symbol != expected.symbol || held.args.len() != expected.args.len() {
            return (from, to);
        }
        let generator =
            (self.structs.get(held.symbol.as_str())).map(|info| info.params.generator(ctx));
        let declared = generator
            .as_ref()
            .map(|generator| DeclaredParams::new(ctx, generator));
        let decided = |arguments: &[PayloadTyArg]| {
            declared
                .as_ref()
                .map_or_default(|declared| origin_decided_mutabilities(ctx, declared, arguments))
        };
        let (from_decided, to_decided) = (decided(&held.args), decided(&expected.args));
        // A raw `!lit.origin<m>` binder the struct declares itself
        // (`_mlir_origin: _LitOriginTypeOfMut[mut]`, `Origin`'s own)
        // casts to its immutable form as an attribute, so its `mut=` still
        // follows it; a struct holding an `Origin` value converts by its
        // constructor, whatever raw binder its origin parameter implies
        // (`$_mlir_origin_o`).
        let converts_to_immutable = declared.as_ref().is_none_or(|declared| {
            !(declared.params().iter())
                .any(|param| param.is_raw_origin() && declared.raw_origin_source(param).is_none())
        });
        let mut from_out = Vec::with_capacity(held.args.len());
        let mut to_out = Vec::with_capacity(expected.args.len());
        for (index, (a, b)) in held.args.iter().zip(&expected.args).enumerate() {
            let (a, b) = match (a, b) {
                (PayloadTyArg::Ty(a), PayloadTyArg::Ty(b)) => {
                    let (a, b) = self.defer_bound_mutability(AstType(*a), AstType(*b));
                    (PayloadTyArg::Ty(a.0), PayloadTyArg::Ty(b.0))
                }
                (PayloadTyArg::Val(value), PayloadTyArg::Val(expected))
                    if let Some(from_open) = from_decided.get(index).and_then(Option::as_ref)
                        && let Some(to_open) = to_decided.get(index).and_then(Option::as_ref)
                        && !is_open(ctx, a)
                        && !is_open(ctx, b) =>
                {
                    let known = |key: &ParamKey| match key.get(ctx).node.as_constant() {
                        Some(PayloadValue::Bool(value)) => Some(*value),
                        _ => None,
                    };
                    let differ = matches!((known(value), known(expected)),
                        (Some(value), Some(expected)) if value != expected);
                    let narrows = converts_to_immutable
                        && known(expected) == Some(false)
                        && value.get(ctx).node.as_constant().is_none();
                    if differ || narrows {
                        (a.clone(), b.clone())
                    } else {
                        (from_open.clone(), to_open.clone())
                    }
                }
                _ => (a.clone(), b.clone()),
            };
            from_out.push(a);
            to_out.push(b);
        }
        (
            AstType(application(ctx, &held.symbol, from_out)),
            AstType(application(ctx, &held.symbol, to_out)),
        )
    }

    /// Whether a value of type `from` coerces to `to` with no constructor:
    /// as it is, or, as upstream's `canZeroCostConvertImpl` refines both
    /// sides under the scope's assumptions, as the arms they select of a
    /// conditional type ([`Self::refined_conversion`]).
    fn value_coerces(&self, from: AstType, to: AstType) -> bool {
        self.unrefined_value_coerces(from, to)
            || self
                .refined_conversion(from, to)
                .is_some_and(|(from, to)| self.unrefined_value_coerces(from, to))
    }

    /// The arms the scope's assumptions select of `from` and `to`, each the
    /// type itself where it selects nothing, when either side refines.
    fn refined_conversion(&self, from: AstType, to: AstType) -> Option<(AstType, AstType)> {
        match [from, to].map(|ty| self.select_conditional_arm(ty)) {
            [None, None] => None,
            [from_arm, to_arm] => Some((from_arm.unwrap_or(from), to_arm.unwrap_or(to))),
        }
    }

    /// Record the conversion of `expression` from `from` to `to` through
    /// the arms the scope's assumptions select of them, as upstream's
    /// `canZeroCostConvertImpl` converts the refined pair and
    /// `emitZeroCostConvert` emits the `kgen.rebind`: arms that coerce
    /// are one rebind from `from` (a literal materialized first), and an
    /// unrefined `from` converts to the selected arm of `to` by `convert`,
    /// then is rebound to `to`. `None` when neither side refines or the
    /// pair already coerces unrefined, or a refined `from` would need a
    /// conversion after its rebind.
    fn record_refined_conversion(
        &self,
        expression: &Expr,
        from: AstType,
        to: AstType,
        convert: impl FnOnce(&Expr, AstType, AstType) -> Result<bool, TypeError>,
    ) -> Result<Option<bool>, TypeError> {
        let Some((from_arm, to_arm)) = self.refined_conversion(from, to) else {
            return Ok(None);
        };
        if self.unrefined_value_coerces(from, to) {
            return Ok(None);
        }
        let refined_from = from_arm.0 != from.0;
        if self.unrefined_value_coerces(from_arm, to_arm) {
            if refined_from {
                self.record_rebind(expression, from, to);
            } else {
                self.record_literal_materializations(expression, from, to_arm)?;
                self.record_conversion_rebind(expression, to_arm, to);
            }
            return Ok(Some(true));
        }
        if refined_from {
            return Ok(None);
        }
        let converted = convert(expression, from, to_arm)?;
        if converted {
            self.record_conversion_rebind(expression, to_arm, to);
        }
        Ok(Some(converted))
    }

    fn unrefined_value_coerces(&self, from: AstType, to: AstType) -> bool {
        let ctx = self.ctx;
        if self.converts_by_origins(from, to) || self.inflates_to(from, to) {
            return true;
        }
        let (Ok(from_ty), Ok(to_ty)) = (self.held_type(from), self.held_type(to)) else {
            return false;
        };
        if self.converts_by_origins(
            self.asked(&self.fold_origin_mut_casts(&from_ty)),
            self.asked(&self.fold_origin_mut_casts(&to_ty)),
        ) {
            return true;
        }
        if let Some(bounds) = to.type_binder_bounds(ctx)
            && bounds.iter().all(|bound| self.conforms_to(from, bound))
            && to.callable_bound(ctx).is_none_or(|contract| {
                self.declared_callable_contract(from)
                    .is_some_and(|declared| declared.callable_bound_accepts(ctx, contract))
            })
        {
            return true;
        }
        if from.generic_func(ctx).is_some() && to.generic_func(ctx).is_some() {
            return from.callable_bound_accepts(ctx, to);
        }
        let (Some(FuncGeneratorTy { decls, func }), Some(expected)) =
            (from_ty.as_generic_func(), to_ty.as_func())
        else {
            return false;
        };
        let (Ok(patterns), Ok(actuals)) = (
            self.type_handles(func.value_types().chain([func.result_ty()])),
            self.type_handles(expected.value_types().chain([expected.result_ty()])),
        ) else {
            return false;
        };
        let Ok(BoundParameters { subst, .. }) =
            self.resolve_use_params("<generic callable>", decls, &[], &patterns, &actuals)
        else {
            return false;
        };
        let instantiated = Ty::func(FuncTy {
            names: (0..func.params.len())
                .map(|index| format!("arg{index}"))
                .collect(),
            defaults: None,
            ..func.map_types(|ty| subst.rebound(&self.seam, ty))
        });
        self.converts_by_origins(self.asked(&instantiated), to)
    }

    /// Whether `ty` is the synthesized storage struct of a closure, a closure
    /// value's own type.
    fn is_closure_storage(&self, ty: AstType) -> bool {
        ty.non_pointer_struct(self.ctx)
            .is_some_and(|applied| mojito_symbol::symbol::is_closure_storage_name(&applied.symbol))
    }

    /// The closure trait of a closure's own value `ty`, its storage struct,
    /// with the closure's full signature; `None` for any other type.
    fn closure_contract(&self, ty: AstType) -> Option<AstType> {
        self.is_closure_storage(ty)
            .then(|| self.declared_callable_contract(ty))
            .flatten()
    }

    /// Checker-selected nominal target when the concrete callable type is
    /// known, otherwise the signature-qualified abstract dispatch target for a
    /// `def(...)` value. Runtime retargeting uses the latter only when the value
    /// is a callable struct.
    fn indirect_callable_target(&self, callable: AstType) -> Option<String> {
        if let Some(applied) = callable.non_pointer_struct(self.ctx) {
            return self
                .structs
                .get(applied.symbol.as_str())
                .and_then(|info| info.callable_target.clone());
        }
        contract_target(self.ctx, callable.0)
    }

    /// The `def(...)` contract a type conforms to, as upstream reads a
    /// `def(...)` bound as a trait: only a type that declares it does, a
    /// struct through nominal `struct S(def(...))` conformance (a closure's
    /// storage and an inflated function type among them) and a type
    /// parameter through its bound. Defining a shape-compatible `__call__`
    /// is not enough, and a function value's own type conforms to none.
    fn declared_callable_contract(&self, actual: AstType) -> Option<AstType> {
        if let Some(bound) = actual.callable_bound(self.ctx) {
            return Some(bound);
        }
        let applied = actual.non_pointer_struct(self.ctx)?;
        let info = self.structs.get(applied.symbol.as_str())?;
        let contract = info.callable_conformance.as_ref()?;
        let arguments = self.seam.arguments(&applied.args).ok()?;
        SolvedTypes::of_instance(&self.seam, info.params.decls(), &arguments)
            .map(|subst| subst.rebound_type(self.ctx, contract.handle()))
            .ok()
    }

    fn validate_callable_parameter_bounds(
        &self,
        generic_name: &str,
        decls: &[ParamDecl],
        arguments: &[TyArg],
    ) -> Result<(), TypeError> {
        let subst = SolvedTypes::of_instance(&self.seam, decls, arguments)?;
        for (decl, argument) in ParamDecl::aligned_pairs(decls, arguments) {
            let ParamDecl::Type {
                name,
                callable_bound: Some(bound),
                ..
            } = decl
            else {
                continue;
            };
            let TyArg::Ty(actual) = argument else {
                return Err(TypeError::Unsupported(format!(
                    "variadic callable type parameter '{}' in '{generic_name}'",
                    name.trim_start_matches('*')
                )));
            };
            let contract = subst.rebound_type(self.ctx, self.type_handle(bound)?);
            // A contract naming the call's value arguments (`def[w:
            // SIMDLength](SIMD[d, w])` after `d: DType`) reads them; its own
            // binders stay its own.
            let mut bindings = mojito_types::param_expr::ParamBindings::new();
            bindings.bind_value_arguments(decls, arguments);
            let contract = resolve_values(&self.seam, contract, &bindings).unwrap_or(contract);
            // A member read the substitution closed (`InnerIteratorType.
            // Element` at `_ListIter[Int, o]`) is the type it reads.
            let contract = self.resolve_assoc_ty(contract);
            let Some(actual_contract) = self.declared_callable_contract(self.asked(actual)) else {
                return Err(TypeError::TraitNotSatisfied {
                    param: name.clone(),
                    ty: actual.to_string(),
                    trait_name: self.spelled_type(contract),
                    reason: Some(
                        "requires one monomorphic callable type or nominal callable conformance"
                            .to_string(),
                    ),
                });
            };
            if !actual_contract.callable_bound_accepts(self.ctx, contract) {
                let actual_contract = self.held_type(actual_contract)?;
                // An inflated function type is spelled as the signature it
                // inflates, as the pin names the function passed.
                let shown = if mojito_symbol::symbol::inflated_callee(actual).is_some() {
                    &actual_contract
                } else {
                    actual
                };
                return Err(TypeError::TraitNotSatisfied {
                    param: name.clone(),
                    ty: shown.to_string(),
                    trait_name: self.spelled_type(contract),
                    reason: Some(format!(
                        "declared callable contract '{actual_contract}' is incompatible"
                    )),
                });
            }
        }
        Ok(())
    }

    /// Check each type binder bounded by a trait-valued sibling (`T: Tr`,
    /// `*Ts: Tr`) against the trait that sibling received, as upstream
    /// substitutes the symbolic bound at the use: the declared bound the
    /// argument already satisfied is all a generic body assumes, and the
    /// bound trait may refine it.
    fn validate_trait_parameter_bounds(
        &self,
        generic_name: &str,
        decls: &[ParamDecl],
        arguments: &[TyArg],
    ) -> Result<(), TypeError> {
        for (decl, argument) in ParamDecl::aligned_pairs(decls, arguments) {
            let ParamDecl::Type {
                trait_param: Some(binder),
                ..
            } = decl
            else {
                continue;
            };
            let Some(bound) = decls
                .iter()
                .position(|sibling| sibling.id() == &binder.id)
                .and_then(|index| arguments.get(index))
            else {
                continue;
            };
            let traits = match (bound.as_value(), bound.as_residual()) {
                (Some(CtValue::Trait(traits)), _) => traits.clone(),
                (_, Some(expr)) => match self
                    .value_type(expr)
                    .and_then(|ty| ty.metatype_traits(self.ctx))
                {
                    Some(traits) => traits,
                    None => continue,
                },
                _ => continue,
            };
            let types: Vec<Ty> = match argument {
                TyArg::Ty(ty) => vec![ty.clone()],
                _ => argument
                    .value_list_elements()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(TyArg::as_type_value)
                    .cloned()
                    .collect(),
            };
            if let Some(ty) = types.into_iter().find(|ty| {
                !traits
                    .iter()
                    .all(|required| self.conforms_to(self.asked(ty), required))
            }) {
                return Err(TypeError::ParamValueType {
                    callee: Some(generic_name.to_string()),
                    param: decl.spelling().to_string(),
                    expected: traits.join(" & "),
                    found: format!("AnyStruct[{ty}]"),
                });
            }
        }
        Ok(())
    }

    /// The selected `@implicit` constructor for a conversion, when one
    /// applies. The second component is `Some(loan mutability)` when that
    /// constructor borrows its argument through a `ref [origin]` parameter (a
    /// view construction): the caller records the source borrow so the
    /// conversion result's origin refines to the source expression's place
    /// (temporary-origin inference).
    fn implicit_conversion_target(
        &self,
        source: (AstType, Option<&Expr>),
        to: AstType,
    ) -> Result<Option<(String, Option<bool>)>, TypeError> {
        Ok(self
            .probe(|| self.source_conversion_constructor(source, to))?
            .map(|selected| (selected.target, selected.source_borrow)))
    }

    /// Whether storing a `found` value where `expected` is declared goes
    /// through an implicit converting constructor that borrows its source
    /// (a view construction such as `var s: Span[Int, _] = xs`). The value
    /// consumed at that storage boundary is the conversion temporary, so the
    /// source place is not implicitly copied.
    pub(super) fn storage_conversion_borrows_source(
        &self,
        found: AstType,
        expected: Option<AstType>,
    ) -> bool {
        let Some(expected) = expected else {
            return false;
        };
        if self.value_coerces(found, expected) {
            return false;
        }
        matches!(
            self.implicit_conversion_constructor(found, expected),
            Ok(Some(SelectedConversion {
                consumes_source: false,
                ..
            }))
        )
    }

    /// The selected implicit converting constructor from `from` to `to`:
    /// one of `to`'s that takes the value itself, else, for a value whose
    /// struct declares `@__nonmaterializable(T)`, one that takes the `T`
    /// it materializes to first, as upstream materializes such a value
    /// before converting it.
    fn implicit_conversion_constructor(
        &self,
        from: AstType,
        to: AstType,
    ) -> Result<Option<SelectedConversion>, TypeError> {
        self.source_conversion_constructor((from, None), to)
    }

    /// [`Self::implicit_conversion_constructor`] as the initializer's call
    /// on `source`, the converted expression when the site has one: a
    /// `ref[o]` parameter naming the initializer's own origin binder binds
    /// it to `source`'s place
    /// ([`Self::conversion_constructor_parameter`]).
    fn source_conversion_constructor(
        &self,
        (from, source): (AstType, Option<&Expr>),
        to: AstType,
    ) -> Result<Option<SelectedConversion>, TypeError> {
        if let Some(selected) = self.direct_conversion_constructor((from, source), to)? {
            return Ok(Some(selected));
        }
        self.materializing_conversion_constructor(from, to)
    }

    /// The conversion from `from` to `to` through the target `from`'s
    /// `@__nonmaterializable(T)` names: `T`'s `@implicit` constructor from
    /// the value, then `to`'s from the `T`. A raising or borrowing
    /// materialization, and a view constructor of `to` over the
    /// materialized temporary, select nothing here.
    fn materializing_conversion_constructor(
        &self,
        from: AstType,
        to: AstType,
    ) -> Result<Option<SelectedConversion>, TypeError> {
        let Some(target) = self.materialization_target(from).filter(|target| {
            !target.is_equal_canon(self.ctx, to) && self.materializes_by_construction(from)
        }) else {
            return Ok(None);
        };
        let Some(materialize) = self
            .direct_conversion_constructor((from, None), target)?
            .filter(|selected| selected.error.is_none() && selected.source_borrow.is_none())
        else {
            return Ok(None);
        };
        let Some(selected) = self
            .direct_conversion_constructor((target, None), to)?
            .filter(|selected| selected.source_borrow.is_none())
        else {
            return Ok(None);
        };
        let instantiated_args = self.conversion_instantiation(&materialize, None)?;
        Ok(Some(SelectedConversion {
            materialization: Some(mojito_checked::checked::ConversionMaterialization {
                constructor: materialize.target,
                by_address: !selected.consumes_source
                    && selected
                        .declared_by_address
                        .unwrap_or_else(|| self.memory_only(target)),
                ty: target,
                instantiated_args: self.argument_handles(&instantiated_args)?,
                reads: !selected.consumes_source,
            }),
            ..selected
        }))
    }

    /// The compile-time arguments the conversion `selected` passes its
    /// converting constructor: the binder prefix of the instance the
    /// constructor builds, then the constructor's own arguments, over its
    /// whole declared list, as any construction passes them
    /// ([`Self::construction_arguments`]). A view constructor's `ref
    /// [Self.origin]` source (`source`) binds that struct origin to its
    /// place, as an explicit `StringSpan(s)` does.
    fn conversion_instantiation(
        &self,
        selected: &SelectedConversion,
        source: Option<&Expr>,
    ) -> Result<Vec<TyArg>, TypeError> {
        let constructed = selected.constructed;
        let Some(applied) = (constructed.dyn_cast::<StructType>(self.ctx))
            .filter(|_| !constructed.is_pointer(self.ctx))
        else {
            return Ok(Vec::new());
        };
        let Some(info) = self.structs.get(applied.symbol.as_str()).filter(|_| {
            mojito_symbol::symbol::lifecycle_constructor(&selected.target)
                .is_some_and(|(_, method)| method == "__init__")
        }) else {
            return Ok(Vec::new());
        };
        let constructed = match (selected.borrowed_origin, source) {
            (Some(id), Some(source)) => match self.reference_argument(source) {
                Some((origin, lent)) => self.instance_with_origin(
                    info.params.decls(),
                    constructed,
                    (id, origin),
                    |decl| self.origin_mutability_slot(decl, origin, lent.as_ref()),
                )?,
                None => constructed,
            },
            _ => constructed,
        };
        let constructed = self.held_type(constructed)?;
        let Some((name, arguments)) = mojito_types::types::nominal_parts(&constructed) else {
            return Ok(Vec::new());
        };
        let decls = info.decls();
        let arguments = info.view_arguments(&arguments);
        let arguments = comptime_validation::positional_pack_arguments(&decls, &arguments);
        let solved: Vec<TyArg> = arguments[..decls.len().min(arguments.len())]
            .iter()
            .cloned()
            .chain(selected.own_arguments.iter().cloned())
            .collect();
        let mut instantiated = self.construction_arguments(
            name,
            &constructed,
            (&selected.own_decls, &selected.own_origins),
            &solved,
        )?;
        for (decl, argument) in info
            .params
            .decls()
            .iter()
            .chain(&selected.own_decls)
            .zip(&mut instantiated)
        {
            if argument.is_unsolved()
                && let Some((_, value)) = selected
                    .own_mutabilities
                    .iter()
                    .find(|(id, _)| id == decl.id())
            {
                *argument = TyArg::expr(value.clone());
            }
        }
        Ok(instantiated)
    }

    /// `instance`, an instance of the struct declaring `params`, with the
    /// origin binder `id` bound to `origin` where the instance leaves it
    /// unbound, and the `mut=` binder governing it the value `mutability`
    /// gives that binder where the instance leaves it undecided.
    fn instance_with_origin(
        &self,
        params: &[ParamDecl],
        instance: AstType,
        (id, origin): (mojito_types::origin::OriginParamId, OriginKey),
        mutability: impl Fn(&ParamDecl) -> ParamExpr,
    ) -> Result<AstType, TypeError> {
        let ty = self.held_type(instance)?;
        let Some((name, arguments)) = mojito_types::types::nominal_parts(&ty) else {
            return Ok(instance);
        };
        if arguments.len() != params.len() {
            return Ok(instance);
        }
        let governing = match struct_origin_decl(params, id) {
            Some(ParamDecl::Origin {
                mutability: mojito_types::types::OriginMutability::Binder(binder),
                ..
            }) => Some(&binder.id),
            _ => None,
        };
        let mut arguments = params
            .iter()
            .zip(arguments.iter())
            .map(|(decl, argument)| match (decl, argument) {
                (
                    ParamDecl::Origin { origin: slot, .. },
                    TyArg::Origin(mojito_types::origin::Origin::Unbound, ..),
                ) if *slot == id => self.origin_argument(decl, origin),
                (_, argument) if argument.is_unsolved() && governing == Some(decl.id()) => {
                    Ok(TyArg::expr(mutability(decl)))
                }
                _ => Ok(argument.clone()),
            })
            .collect::<Result<Vec<_>, TypeError>>()?;
        // A raw `_mlir_origin` binder holds the origin its sibling now does.
        ParamDecl::place_raw_origins(params, &mut arguments);
        held(self.seam.applied(name, &arguments))
    }

    /// The instance the converting constructor `sig` of `name` builds
    /// when it converts to `to` with its own origin binders bound to
    /// `origins`: its refined `out self` (`out self: StaticString`,
    /// `out self: StringSpan[ImmOrigin(other_origin)]`) under that
    /// solution, each slot the refinement leaves to the struct's own
    /// binder `to`'s, as upstream's call of the constructor applies the
    /// type its result names.
    fn conversion_constructed(
        &self,
        name: &str,
        sig: &MethodSig,
        origins: &crate::checker::origins::ConstructorOriginBindings,
        to: AstType,
    ) -> Result<AstType, TypeError> {
        let (Some(refined), Some(instance)) = (&sig.refined_self, self.held_self_instance(name))
        else {
            return Ok(to);
        };
        let target = self.held_type(to)?;
        let (Some((_, refinement)), Some((_, binders)), Some((_, target))) = (
            mojito_types::types::nominal_parts(refined.ty()),
            mojito_types::types::nominal_parts(&instance),
            mojito_types::types::nominal_parts(&target),
        ) else {
            return Ok(to);
        };
        if refinement.len() != target.len() || binders.len() != target.len() {
            return Ok(to);
        }
        let mut arguments: Vec<TyArg> = refinement
            .iter()
            .zip(binders.iter())
            .zip(target.iter())
            .map(|((defined, binder), argument)| {
                Ok(match defined {
                    _ if defined == binder => argument.clone(),
                    TyArg::Origin(origin, ..) => {
                        defined.with_origin(self.held_origin(self.solved_origin(origin, origins)?)?)
                    }
                    TyArg::Val(_) if defined.as_bool().is_some() => defined.clone(),
                    _ => argument.clone(),
                })
            })
            .collect::<Result<_, TypeError>>()?;
        // A `mut=` slot the target leaves open takes the mutability the
        // source lends the initializer's own `ref` binder.
        if let Some((_, id)) = declarations::own_reference_binder(sig)
            && let Some(lent) = origins.bound_mutability(id, self)
            && let Some(origin) = origins.tail(self.ctx, id)
        {
            let params = self
                .structs
                .get(name)
                .map_or_default(|info| info.params.decls());
            for (decl, argument) in params.iter().zip(&mut arguments) {
                if argument.is_unsolved() && decl.is_origin_mutability_binder(params) {
                    *argument = TyArg::expr(self.origin_mutability_slot(decl, origin, Some(&lent)));
                }
            }
        }
        held(self.seam.applied(name, &arguments))
    }

    /// `origin` with each origin binder `origins` binds bound to what a
    /// constructed value's tail names there.
    fn solved_origin(
        &self,
        origin: &mojito_types::origin::Origin,
        origins: &crate::checker::origins::ConstructorOriginBindings,
    ) -> Result<OriginKey, TypeError> {
        let origin = self.origin_key(origin)?;
        Ok(origins::substitute_origin_params(self.ctx, origin, &|id| {
            origins.tail(self.ctx, id)
        }))
    }

    /// Whether `sig`'s refined `out self`, with the own origin binders
    /// `origins` solved, constructs `to`: each origin slot the refinement
    /// spells over one of those binders must name `to`'s origin there.
    fn solved_refinement_is(
        &self,
        name: &str,
        sig: &MethodSig,
        origins: &crate::checker::origins::ConstructorOriginBindings,
        to: &Ty,
    ) -> Result<bool, TypeError> {
        let (Some(refined), Some(instance)) = (&sig.refined_self, self.held_self_instance(name))
        else {
            return Ok(true);
        };
        let arguments = |ty| {
            mojito_types::types::nominal_parts(ty).map(|(_, arguments)| arguments.into_owned())
        };
        let (Some(refinement), Some(binders), Some(target)) =
            (arguments(refined.ty()), arguments(&instance), arguments(to))
        else {
            return Ok(false);
        };
        let decls = self
            .structs
            .get(name)
            .map_or_default(|info| info.params.decls());
        // The `mut=` value `to` holds beside its origin at `index`: an
        // origin at an immutable slot is that origin's `ImmOrigin` cast.
        let slot_mutability = |index: usize| match decls.get(index) {
            Some(ParamDecl::Origin {
                mutability: mojito_types::types::OriginMutability::Binder(binder),
                ..
            }) => decls
                .iter()
                .position(|decl| decl.id() == &binder.id)
                .and_then(|slot| target.get(slot)?.as_bool()),
            _ => None,
        };
        let slots = refinement.iter().zip(&binders).zip(&target).enumerate();
        for (index, ((defined, binder), argument)) in slots {
            let (TyArg::Origin(origin, ..), TyArg::Origin(target, ..)) = (defined, argument) else {
                continue;
            };
            if defined == binder {
                continue;
            }
            let solved = self.solved_origin(origin, origins)?;
            let target = self.origin_key(target)?;
            let named = coerces_to(self.ctx, solved, target)
                || origins::is_immutable_cast_of(self.ctx, target, solved)
                || slot_mutability(index).is_some_and(|mutable| {
                    matches!(
                        cast_parts(self.ctx, solved),
                        Some((base, OriginMutSlot::Known(cast)))
                            if cast == mutable && coerces_to(self.ctx, base, target)
                    )
                });
            if !named {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The `@implicit` constructor of `to` that takes a `from` value itself,
    /// called on `source` when the site has it.
    fn direct_conversion_constructor(
        &self,
        (from, source): (AstType, Option<&Expr>),
        to: AstType,
    ) -> Result<Option<SelectedConversion>, TypeError> {
        // `SIMD`'s declared `@implicit` initializers take every dtype; an
        // instance their body rejects fails its own assert.
        let target = self.held_type(to)?;
        let Some((name, args)) = mojito_types::types::nominal_parts(&target)
            .filter(|_| !to.is_pointer(self.ctx) && !to.is_string_literal(self.ctx))
        else {
            return Ok(None);
        };
        let name = name.to_string();
        let name = &name;
        let args = args.as_ref();
        let Some(info) = self.structs.get(name) else {
            return Ok(None);
        };
        // The declared binders form the argument prefix; an origin tail may
        // follow it.
        if args.len() < info.decls().len() {
            return Ok(None);
        }
        let subst = SolvedTypes::of_instance(&self.seam, info.params.decls(), args)?;
        // The value binders (`SIMD`'s `dtype` and `length`) bind too, so a
        // parameter spelled over them (`Scalar[Self.dtype]`) is the target's.
        let bindings = mojito_types::types::struct_argument_bindings(
            &self.param_context,
            info.params.decls(),
            args,
        );
        let Some(constructors) = info.methods.get("__init__") else {
            return Ok(None);
        };
        // A constructor's own parameters (`__init__[T: Movable](out self,
        // var value: T)`) are solved from the source, as a construction
        // solves them from its argument.
        // A parametric function converts to no parameter of a parametric
        // function type: upstream selects the constructor and rejects the
        // argument as a runtime closure.
        let parametric_parameter = std::cell::Cell::new(false);
        let matches = constructors
            .iter()
            .filter(|sig| {
                sig.implicit
                    && converts_one_argument(sig)
                    && sig.refined_self.as_ref().is_none_or(|refined| {
                        self.held_self_instance(name).is_some_and(|instance| {
                            self.refinement_admits(
                                refined.ty(),
                                &instance,
                                sig.declared.decls(),
                                &origins::declared_origin_binders(sig.declared.decls())
                                    .collect::<Vec<_>>(),
                                &target,
                            )
                        })
                    })
            })
            .filter_map(|sig| {
                let (parameter, own_arguments, own_origins) = self
                    .conversion_constructor_parameter(
                        name,
                        sig,
                        (&subst, &bindings),
                        (from, source),
                    )?;
                // The constructor's own origin binders are solved from the
                // source (`other: V[T, src]`), and a refined `out self`
                // naming them (`V[T, ImmOrigin(src)]`) must then be `to`.
                let origins = match own_origins {
                    Some(origins) => origins,
                    None => self
                        .bind_callee_origins(
                            name,
                            &sig.names,
                            &[self.held_type(parameter).ok()?],
                            &[(0, &self.held_type(from).ok()?)],
                            origins::CalleeBinders::Declared(
                                origins::declared_origin_binders(sig.declared.decls()).collect(),
                            ),
                        )
                        .ok()?,
                };
                let parameter = origins.bind(&self.seam, parameter);
                // Selected from the type alone, the source lends no place an
                // own binder's refinement could be judged at.
                let judged = source.is_some() || declarations::own_reference_binder(sig).is_none();
                if judged
                    && !self
                        .solved_refinement_is(name, sig, &origins, &target)
                        .ok()?
                {
                    return None;
                }
                let own_mutabilities = self.own_origin_mutabilities(sig.declared.decls(), &origins);
                let own_origins = origins::declared_origin_binders(sig.declared.decls())
                    .filter_map(|id| Some((id, origins.tail(self.ctx, id)?)))
                    .collect::<HashMap<_, _>>();
                let constructed = self.conversion_constructed(name, sig, &origins, to).ok()?;
                // The capability a source place lends a `ref[o]` parameter
                // over an own binder, which the borrow takes.
                let lent_mutable = source
                    .and_then(|_| declarations::own_reference_binder(sig))
                    .and_then(|(_, id)| origins.bound_mutability(id, self)?.known());
                // An own binder at a `mut=` the target fixes at `True` takes
                // no place that lends less than a mutable reference.
                let own_mutable =
                    declarations::own_reference_binder_is_mutable(sig, info.params.decls(), args);
                if own_mutable && lent_mutable == Some(false) {
                    return None;
                }
                let own = (
                    own_arguments,
                    own_mutabilities,
                    own_origins,
                    constructed,
                    lent_mutable,
                );
                if [from, parameter]
                    .iter()
                    .all(|ty| ty.generic_func(self.ctx).is_some())
                {
                    parametric_parameter.set(true);
                }
                (self.converts_by_origins(from, parameter)
                    && literal_admits_parameter(self.ctx, from, parameter)
                    && literal_conversion_reaches(self.ctx, from, to))
                .then_some((sig, parameter, own))
            })
            .collect::<Vec<_>>();
        if matches.is_empty() && parametric_parameter.get() {
            return Err(parametric_runtime_closure(&self.seam, from));
        }
        // A candidate binding the source to a regular parameter beats one
        // collecting it, as a call prefers a non-variadic overload.
        let mut matches = matches;
        if matches.iter().any(|(sig, ..)| sig.variadic.is_none()) {
            matches.retain(|(sig, ..)| sig.variadic.is_none());
        }
        // Several converting constructors may accept the source; one whose
        // parameter is exactly the source type wins (the pin's
        // `IntLiteral[_]` solves to the literal's own `IntLiteral[v]`), and
        // failing that one whose parameter is the
        // literal's default type, as in current Mojo
        // (a literal selects an `IntLiteral` constructor over an `Int` one).
        // Within each tier a constructor without parameters of its own beats
        // a generic one, as an equal-cost overload with fewer parameters
        // does.
        let exactly = |source: Option<AstType>| {
            matches
                .iter()
                .filter(|(_, parameter, _)| {
                    source.is_none_or(|source| parameter.is_equal_canon(self.ctx, source))
                })
                .cloned()
                .collect::<Vec<_>>()
        };
        let tiers = [Some(from), Some(from.default_literal(self.ctx)), None].map(exactly);
        let matches = tiers
            .iter()
            .flat_map(|tier| {
                let concrete = tier
                    .iter()
                    .filter(|(_, _, (own_arguments, ..))| own_arguments.is_empty())
                    .cloned()
                    .collect::<Vec<_>>();
                [concrete, tier.clone()]
            })
            .find(|tier| tier.len() == 1)
            .unwrap_or(matches);
        match matches.as_slice() {
            [] => Ok(None),
            [
                (
                    sig,
                    parameter,
                    (own_arguments, own_mutabilities, own_origins, constructed, lent_mutable),
                ),
            ] => {
                let target = selected_method_symbol(
                    name,
                    "__init__",
                    sig,
                    self.held_self_instance(name).as_ref(),
                );
                let source_borrow = sig.ref_clause(0).map(|reference| {
                    lent_mutable.unwrap_or(
                        reference.mutability == mojito_types::origin::Mutability::Mutable,
                    )
                });
                let consumes_source = matches!(
                    sig.conventions.first().copied().flatten(),
                    Some(
                        mojito_ast::ast::ArgConvention::Var
                            | mojito_ast::ast::ArgConvention::Deinit
                    )
                );
                let error = sig
                    .raises
                    .then(|| self.raised_type(sig.error.as_ref().map(TableType::handle)));
                let declared_by_address = sig.param_handles(self.ctx).first().map(|declared| {
                    self.declared_by_address(sig.conventions.first().copied().flatten(), *declared)
                });
                Ok(Some(SelectedConversion {
                    target,
                    source_borrow,
                    consumes_source,
                    error,
                    parameter: *parameter,
                    declared_by_address,
                    own_arguments: own_arguments.clone(),
                    own_decls: sig.declared.decls().to_vec(),
                    own_mutabilities: own_mutabilities.clone(),
                    own_origins: own_origins.clone(),
                    constructed: *constructed,
                    borrowed_origin: source_borrow
                        .and_then(|_| sig.owner_origin_binder(0))
                        .map(|(id, _)| id)
                        .filter(|id| struct_origin_decl(info.params.decls(), *id).is_some()),
                    materialization: None,
                }))
            }
            _ => Err(TypeError::BadCall {
                func: name.clone(),
                reason: format!(
                    "ambiguous implicit conversion from '{from}' to '{to}'",
                    from = from.display(self.printer()),
                    to = to.display(self.printer())
                ),
            }),
        }
    }

    /// Record only a constructor-based implicit conversion (the `@implicit`
    /// single-parameter constructor), never a plain value coercion. The
    /// construction/storage checks use this so a failure of the stricter
    /// storage rule cannot be masked by a permissive value coercion (for
    /// example a capturing closure erasing into a plain `def` field).
    fn record_constructor_conversion(
        &self,
        expression: &Expr,
        from: AstType,
        to: AstType,
    ) -> Result<bool, TypeError> {
        if let Some(converted) =
            self.record_refined_conversion(expression, from, to, |expression, from, to| {
                self.record_constructor_conversion(expression, from, to)
            })?
        {
            return Ok(converted);
        }
        let Some(selected) = self.source_conversion_constructor((from, Some(expression)), to)?
        else {
            return Ok(false);
        };
        self.record_selected_conversion(expression, from, selected, to)?;
        Ok(true)
    }

    /// Install one selected converting constructor plus, for a `ref`-parameter
    /// (view) constructor, the source-borrow fact that refines the conversion
    /// temporary's origin to the source expression's place. A temporary
    /// source has no place to lend: it materializes as an anonymous owned
    /// binding — the hidden slot an explicit `View(temp)` construction gets —
    /// so the view borrows real frame storage and the temporary lives as long
    /// as its borrower. A raising constructor makes the conversion site a
    /// raising call.
    fn record_selected_conversion(
        &self,
        expression: &Expr,
        from: AstType,
        selected: SelectedConversion,
        to: AstType,
    ) -> Result<(), TypeError> {
        // A constructor restates its struct's parameters, so the conversion
        // passes the constructed instance's binder prefix, then the
        // constructor's own arguments, as any construction does.
        let instantiation = self.conversion_instantiation(&selected, Some(expression))?;
        let SelectedConversion {
            target,
            source_borrow,
            consumes_source,
            error,
            parameter,
            declared_by_address,
            materialization,
            ..
        } = selected;
        let span = expression.source_span();
        let mut conversion = mojito_checked::checked::ImplicitConstruct {
            constructor: SymbolRef::new(target.as_str()),
            ty: to,
            instantiated_args: self.argument_handles(&instantiation)?,
            raises: error,
            source_literal: None,
            materialization: None,
            source: mojito_checked::checked::ConversionSource::Owned,
            indirect_result: false,
        };
        // Upstream converts a literal source to the constructor's parameter
        // (`#pop.int_literal_convert`) before the `@implicit` call.
        if from.is_numeric_literal(self.ctx) && parameter.is_sized_vector(self.ctx) {
            if let Some(value) = self.exact_literal_value(expression)
                && !self.literal_value_fits_target(&value, parameter)
            {
                return Err(TypeError::TypeMismatch {
                    expected: parameter.display(self.printer()).to_string(),
                    found: from.display(self.printer()).to_string(),
                    context: format!("numeric literal materialization of '{value}'"),
                });
            }
            conversion.source_literal = Some(parameter);
        }
        // A materialized source is the conversion's own temporary.
        if materialization.is_some() {
            conversion.materialization = materialization;
        } else if !consumes_source
            && source_borrow.is_none()
            && declared_by_address.unwrap_or_else(|| self.memory_only(from))
        {
            conversion.source = mojito_checked::checked::ConversionSource::Read;
        }
        if let Some(error) = error {
            self.require_error(
                format!("implicit conversion through raising '{target}'"),
                error,
            )?;
        }
        if let Some(mutable) = source_borrow {
            conversion.source = mojito_checked::checked::ConversionSource::Borrow { mutable };
            if self.origin_place(expression).is_err()
                && self.infer_reference_value(expression).is_none()
            {
                self.materialize_borrow_place(expression, mutable)?;
            }
        }
        let mut record = self.record_at(span);
        record.index_normalization = None;
        record.implicit_conversion = Some(Box::new(conversion));
        Ok(())
    }

    fn record_implicit_conversion(
        &self,
        expression: &Expr,
        from: AstType,
        to: AstType,
    ) -> Result<bool, TypeError> {
        // A spelled sugar (`type_of(x)()`) is its construction in place:
        // the conversion is the construction's, beside the adjustment
        // naming it.
        if let Some(construction) = self.spelled_construction(expression) {
            return self.record_implicit_conversion(&construction, from, to);
        }
        // A function's reference at the type it inflated to where it bound
        // a `def(...)` bound ([`Self::inflate_function_argument`]).
        if self.inflates_to(from, to)
            && let Some(signature) = self.inflated_signature(to)
        {
            let (ty, signature) = (self.held_type(to)?, self.held_type(signature)?);
            // The inflation is the reference's one operation record.
            let mut record = self.record_at(expression.source_span());
            record.clear_operation_record();
            record.implicit_operation =
                Some(Box::new(mojito_checked::checked::ImplicitOp::Inflate {
                    ty: self.type_handle(&ty)?,
                    signature: self.type_handle(&signature)?,
                }));
            return Ok(true);
        }
        if let Some(vector) = to.simd(self.ctx)
            && vector.width == SimdWidthSlot::Known(1)
            && from.splats_to(self.ctx, &vector.dtype)
        {
            self.record_literal_materializations(expression, from, to)?;
            return Ok(true);
        }
        if let Some(converted) =
            self.record_refined_conversion(expression, from, to, |expression, from, to| {
                self.record_implicit_conversion(expression, from, to)
            })?
        {
            return Ok(converted);
        }
        if self.unrefined_value_coerces(from, to) {
            self.record_literal_materializations(expression, from, to)?;
            return Ok(true);
        }
        let Some(selected) = self.source_conversion_constructor((from, Some(expression)), to)?
        else {
            // The type alone converts: its own binder's place is what the
            // target's origin refuses.
            if self.implicit_conversion_constructor(from, to)?.is_some() {
                return Err(TypeError::BadCall {
                    func: "__init__".to_string(),
                    reason: "lacking evidence to prove correctness".to_string(),
                });
            }
            return Ok(false);
        };
        self.record_selected_conversion(expression, from, selected, to)?;
        Ok(true)
    }

    /// Retain every exact-literal boundary selected by contextual typing.  The
    /// recursion matters for aggregates: `(1, 2.0)` materialized as
    /// `Tuple[Int, Float64]` has two scalar boundaries, not one tuple cast.
    fn record_literal_materializations(
        &self,
        expression: &Expr,
        from: AstType,
        to: AstType,
    ) -> Result<(), TypeError> {
        if let Some(construction) = self.spelled_construction(expression) {
            return self.record_literal_materializations(&construction, from, to);
        }
        // Upstream's implicit `Bool` to `SIMD[DType.bool, n]` constructor,
        // which asserts one lane: the conversion is that constructor's call.
        if from.is_bool(self.ctx)
            && let Some((_, width)) = self.held_type(to)?.as_simd()
        {
            self.record_instance_assertion(
                &expression.source_span(),
                &width,
                mojito_types::types::BOOL_MASK_CONVERSION_MESSAGE,
            )?;
            return match self.implicit_conversion_constructor(from, to)? {
                Some(selected) => self.record_selected_conversion(expression, from, selected, to),
                None => Ok(()),
            };
        }
        if from.is_numeric_literal(self.ctx) && to.is_sized_vector(self.ctx) {
            if let Some(value) = self.exact_literal_value(expression)
                && !self.literal_value_fits_target(&value, to)
            {
                return Err(TypeError::TypeMismatch {
                    expected: to.display(self.printer()).to_string(),
                    found: from.display(self.printer()).to_string(),
                    context: format!("numeric literal materialization of '{value}'"),
                });
            }
            // A literal parameter value read (`A.K` of `comptime K = 7`)
            // stays the literal, converted where it is used.
            let mut record = self.record_at(expression.source_span());
            if let Some((_, literal_target)) = record.param_constant_mut() {
                *literal_target = Some(to);
                return Ok(());
            }
            // Upstream's `@implicit SIMD.__init__(FloatLiteral)` is no
            // builtin body: the conversion is its call, whose instance
            // asserts a float dtype. A value-less literal (`1 / 2`) is
            // still the `Float64` it materializes as (R1849), and a scalar-typed
            // expression that folds to a literal is no conversion.
            let literal_typed = record
                .ty
                .as_ref()
                .is_some_and(|ty| ty.is_float_literal(self.ctx));
            drop(record);
            if literal_typed
                && from.is_float_literal(self.ctx)
                && self
                    .structs
                    .get(LangItem::Simd.linked())
                    .is_some_and(|info| info.methods.contains_key("__init__"))
                && let Some(selected) = self.implicit_conversion_constructor(from, to)?
            {
                return self.record_selected_conversion(expression, from, selected, to);
            }
            // The materialization is the literal's one operation record. A
            // slot a borrow already holds the literal in is lent as a
            // literal's is ([`Self::materialize_borrow_owner`]); one held
            // for the operation it replaces goes with it.
            let mut record = self.record_at(expression.source_span());
            if record.has_operation_record() {
                record.clear_operation_record();
                record.materialized_temporary = None;
            }
            record.implicit_operation =
                Some(Box::new(mojito_checked::checked::ImplicitOp::Materialize {
                    target: to,
                }));
            if let Some(temporary) = &mut record.materialized_temporary {
                temporary.mutable = true;
            }
            return Ok(());
        }

        let list = |ty: AstType| {
            ty.dyn_cast::<ComptimeListType>(self.ctx)
                .map(|list| AstType(list.0))
        };
        if let (Some(actual), Some(expected)) = (list(from), list(to)) {
            let values = match &expression.kind {
                ExprKind::ListLit(values) => Some(values.as_slice()),
                ExprKind::Call { name, args, .. } if name == LangItem::List.linked() => {
                    Some(args.as_slice())
                }
                _ => None,
            };
            for value in values.into_iter().flatten() {
                self.record_literal_materializations(value, actual, expected)?;
            }
        }
        Ok(())
    }

    /// The literal `expression` folds to: a query of a run-time operand,
    /// which leaves no fact behind (a lifted application among them), as
    /// upstream evaluates nothing at compile time it was not asked to.
    fn exact_literal_value(&self, expression: &Expr) -> Option<CtValue> {
        let probing = self.probing_literal.replace(true);
        let value = self.probe(|| self.fold_ct_expr(expression));
        self.probing_literal.set(probing);
        value
            .ok()?
            .as_constant()
            .filter(|value| matches!(value, CtValue::IntLiteral(_) | CtValue::FloatLiteral(_)))
            .cloned()
    }

    /// Whether the numeric literal `value` converts to `target`. An integer
    /// one does at any lane (a `bool` one to whether it is nonzero), as
    /// upstream's unconstrained `SIMD.__init__(IntLiteral)` does. A literal's
    /// fit into a symbolic lane is the instantiation's to check.
    fn literal_value_fits_target(&self, value: &CtValue, target: AstType) -> bool {
        target.is_sized_vector(self.ctx)
            && target.simd(self.ctx).is_some_and(|vector| match value {
                CtValue::IntLiteral(_) => true,
                CtValue::FloatLiteral(_) => {
                    known_dtype(self.ctx, &vector).is_none_or(Dtype::is_float)
                }
                _ => false,
            })
    }

    /// Record each result's convention, as upstream's signature decides
    /// whether a callee returns through a synthesized `ByRefResult`
    /// argument: a result whose declared type (the selected callee's, an
    /// initializer's struct at its own parameters, else the node's own) is
    /// memory-only is returned through memory
    /// ([`mojito_dialect::declaration::ResultConvention::Slot`]),
    /// as is any raising callee's non-`None` result, since a throwing
    /// signature's ABI result is its error flag; so is an implicit
    /// conversion's when its type is memory-only or its constructor raises.
    /// A conversion's `read` source stays passed by address only when it is
    /// memory-only
    /// ([`mojito_checked::checked::ConversionSource::Read`]).
    /// A read argument, a borrowed place or a temporary,
    /// whose type is not memory-only is passed by value
    /// ([`mojito_checked::checked::ImplicitOp::Read`]),
    /// and so is a `deinit` receiver whose type is not memory-only
    /// ([`mojito_checked::checked::ImplicitOp::Consume`]).
    /// Sugar the checker spells as a construction (`Self()`) passes as
    /// that construction, which the seal wraps in the sugar's passing.
    fn record_result_conventions(&self) {
        // An initializer's declared result is its `out self`, the struct at
        // its own parameters, so a conditional `RegisterPassable`
        // conformance is not proven there.
        let constructed = |target: &str| {
            target
                .split_once(".__init__")
                .filter(|(_, rest)| rest.is_empty() || rest.starts_with('$'))
                .and_then(|(name, _)| self.self_instance_ty(name))
        };
        let judged: Vec<(SourceSpan, bool, bool, bool, bool)> = {
            let records = self.emitter.borrow();
            records
                .iter()
                .filter_map(|(span, facts)| {
                    let conversion = facts.implicit_conversion.as_deref().map(|conversion| {
                        constructed(conversion.constructor.as_str()).unwrap_or(conversion.ty)
                    });
                    // A converted temporary is passed as the conversion's
                    // result.
                    let passed = match (facts.read_temporary_argument, conversion) {
                        (true, Some(converted)) => Some(converted),
                        _ => facts.ty,
                    };
                    let by_value = (facts.borrowed_read_call_place
                        || facts.read_temporary_argument
                        || facts.read_place_receiver
                        || facts.truthiness_condition)
                        && !facts.pack_borrowed_temporary
                        && passed.is_some_and(|ty| !self.memory_only(ty));
                    let result = facts
                        .declared_result
                        .or_else(|| facts.overload_target.as_deref().and_then(constructed))
                        .or(facts.ty);
                    let raises = facts
                        .effects
                        .as_ref()
                        .is_some_and(|effects| effects.raises.is_some());
                    let indirect = result.is_some_and(|ty| {
                        self.memory_only(ty)
                            || (raises && !ty.is_none_type(self.ctx) && !self.is_never(ty))
                    });
                    let converted = conversion.is_some_and(|ty| {
                        self.memory_only(ty)
                            || facts
                                .implicit_conversion
                                .as_ref()
                                .is_some_and(|conversion| conversion.raises.is_some())
                    });
                    let consumed_by_value =
                        facts.consumed_receiver && facts.ty.is_some_and(|ty| !self.memory_only(ty));
                    (indirect || converted || by_value || consumed_by_value).then(|| {
                        (
                            span.clone(),
                            indirect,
                            converted,
                            by_value,
                            consumed_by_value,
                        )
                    })
                })
                .collect()
        };
        let mut records = self.emitter.borrow_mut();
        for (span, indirect, converted, by_value, consumed_by_value) in judged {
            if let Some(facts) = records.get_mut(&span) {
                facts.indirect_result = indirect;
                if let Some(conversion) = facts.implicit_conversion.as_deref_mut() {
                    conversion.indirect_result = converted;
                }
                facts.register_passable_read = by_value;
                facts.register_passable_consume = consumed_by_value;
            }
        }
    }

    /// An ordinary value use of a reference-returning expression owns an
    /// independent value: the emitter lowers it to a `lit.ref_load` followed
    /// by a copy. Reference-bearing contexts record a `reference_value_use`
    /// fact and retain the handle instead. Validate the remaining reads after
    /// the whole tree has been checked so a later enclosing context can mark a
    /// nested result as a retained handle before this distinction is enforced.
    fn check_reference_result_reads(&self) -> Result<(), TypeError> {
        let read_referents: Vec<Ty> = {
            let records = self.emitter.borrow();
            let copyable_reads = self.copyable_reference_result_reads.borrow();
            let discarded = self.discarded_reference_results.borrow();
            let borrowed_receivers = self.borrowed_reference_receivers.borrow();
            records
                .iter()
                .filter_map(|(span, facts)| match &facts.reference_result {
                    Some(reference)
                        if facts.reference_value_use.is_none()
                            && !facts.borrowed_read_call_place
                            && !facts.compile_time_load
                            && !copyable_reads.contains(span)
                            && !discarded.contains(span)
                            && !borrowed_receivers.contains(span) =>
                    {
                        Some(reference.referent.clone())
                    }
                    _ => None,
                })
                .collect()
        };
        for referent in read_referents {
            if self.is_implicitly_copyable(self.asked(&referent)) {
                continue;
            }
            let context = "ordinary value read through a reference result".to_string();
            if !self.is_copyable(self.asked(&referent)) {
                return Err(TypeError::NonCopyable {
                    ty: self.printed_type(&referent),
                    context,
                });
            }
            return Err(TypeError::ImplicitCopy {
                ty: referent.to_string(),
                context,
                transferable: false,
                copyable: true,
            });
        }
        Ok(())
    }

    /// The type a positional collector of `element`s binds in its callee's
    /// body ([`mojito_types::types::variadic_collector_type`]), over the
    /// declared lists of `VariadicList` and `VariadicPack`.
    fn variadic_collector_ty(&self, element: Ty, convention: Option<ArgConvention>) -> Ty {
        let params = |item: LangItem| {
            self.structs
                .get(item.linked())
                .map_or(&[][..], |info| info.params.decls())
        };
        mojito_types::types::variadic_collector_type(
            mojito_types::types::CollectorDecls {
                list: params(LangItem::VariadicList),
                pack: params(LangItem::VariadicPack),
            },
            element,
            convention,
        )
    }

    /// Compiler-generated keyword collectors use the bundled self-hosted
    /// `StringDict`. Its current `List`/`DictEntry` implementation is copy-based,
    /// so accept only element types that it can store without duplicating a
    /// linear value. Reference-bearing values also wait for collector origin
    /// metadata instead of silently losing their loans at the call boundary.
    fn kwargs_collector_ty(&self, element: Ty, context: &str) -> Result<Ty, TypeError> {
        if !self.is_copyable(self.asked(&element)) {
            return Err(TypeError::TraitNotSatisfied {
                param: "V".to_string(),
                ty: element.to_string(),
                trait_name: "Copyable".to_string(),
                reason: Some(format!(
                    "{context} is materialized as StringDict[V], whose current storage is copy-based"
                )),
            });
        }
        if self.type_contains_reference(self.asked(&element)) {
            return Err(TypeError::Unsupported(format!(
                "{context} cannot contain references until keyword collectors carry origin metadata"
            )));
        }
        self.instance_of(LangItem::StringDict.linked(), &[TyArg::Ty(element)])
    }

    /// Require `expr` to be usable as a condition (`if`/`while`/ternary/
    /// comprehension filter/case guard), recording the constant it always is,
    /// else its truthiness test where [`Self::condition_truthiness`] asks for
    /// one ([`Self::record_truthiness`]).
    fn expect_bool(&self, expr: &Expr, context: &str) -> Result<(), TypeError> {
        let ty = self.infer(expr)?;
        let tested = self.condition_truthiness(ty, context)?;
        if self.record_constant_condition(expr) {
            return Ok(());
        }
        if tested {
            self.record_truthiness(expr, ty)?;
        }
        Ok(())
    }

    /// Record condition `expr` as the `Bool` constant it always is
    /// ([`Self::constant_condition`]). Whether it is one.
    fn record_constant_condition(&self, expr: &Expr) -> bool {
        let Some(value) = self.constant_condition(expr) else {
            return false;
        };
        let span = expr.source_span();
        self.record_param_read(span.clone(), self.param_context.boolean(value), None);
        self.record_at(span).ty = Some(AstType::bool(self.ctx));
        true
    }

    /// Record truthiness test `operand`, of type `ty` other than `Bool`, as
    /// upstream's IR generation emits it: the method call
    /// `operand.__bool__()`, checked as any method call is, so it requires
    /// a raising context where `__bool__` raises. Its contract is carried
    /// on the operand ([`CheckedTruthinessCall`]), since the call has no
    /// node of its own. A numeric scalar's or literal's test records no
    /// call: it is that `@always_inline("builtin")` method's folded
    /// `scalar.cast`. A receiver `__bool__` reads is read where it lies: a
    /// named struct, parameter, or pack-element value, or an element an
    /// accessor returns by reference, is borrowed in place and a temporary
    /// is read in its call-result slot, so nothing is copied.
    fn record_truthiness(&self, operand: &Expr, ty: AstType) -> Result<(), TypeError> {
        self.record_at(operand.source_span()).truthiness_condition = true;
        if casts_to_scalar(self.ctx, ty.0) {
            return Ok(());
        }
        let receiver_ty = self.capable_type(ty);
        let call_span = SourceSpan::syntax(
            operand.source.clone(),
            operand.span,
            SyntaxId::derived(operand.syntax_id, TRUTHINESS_CALL_ORDINAL),
        );
        let result =
            self.infer_operator_method_call(&call_span, operand, receiver_ty, "__bool__", &[]);
        let facts = self.emitter.borrow_mut().remove(&call_span);
        let Some(result) = result? else {
            return Err(TypeError::MatchPattern(format!(
                "'{ty}' does not implement the '__bool__' method",
                ty = ty.display(self.printer())
            )));
        };
        self.require_dunder_ret(result, AstType::bool(self.ctx), "__bool__")?;
        let facts = facts.unwrap_or_default();
        let call = facts.selected_call.ok_or_else(|| {
            TypeError::Unsupported(format!(
                "a truthiness test of '{ty}' whose '__bool__' selected no method",
                ty = ty.display(self.printer())
            ))
        })?;
        if matches!(
            call.receiver_convention,
            None | Some(mojito_ast::ast::ArgConvention::Imm)
        ) {
            let element = matches!(operand.kind, ExprKind::Index { .. })
                && self.infer_reference_value(operand).is_some();
            if element {
                self.record_at(operand.source_span())
                    .borrowed_read_call_place = true;
            }
            self.borrow_nominal_place_argument(operand, ty);
            self.borrow_parameter_place_argument(operand, ty);
            self.record_read_temporary_argument(operand);
        }
        self.record_at(operand.source_span()).truthiness_call =
            Some(Box::new(mojito_checked::checked::CheckedTruthinessCall {
                call,
                instantiated_args: facts.method_instantiation.unwrap_or_default(),
                raise_conversion: facts.raise_conversion,
            }));
        Ok(())
    }

    /// Whether a condition of type `ty` is tested through `x.__bool__()`: `false`
    /// for a `Bool`, `true` for a numeric scalar (`if n:` over an `Int`, a
    /// `Float64`, or a width-1 lane such as `if a == b` over `UInt64`s), a
    /// `Boolable` type parameter or pack element, or a struct whose
    /// `__bool__` supplies its truth value (`if collection:`), and an error
    /// for anything else, an MLIR type (`i1`) among them.
    fn condition_truthiness(&self, ty: AstType, context: &str) -> Result<bool, TypeError> {
        let bounded = self.capable_type(ty);
        if ty.is_bool(self.ctx) {
            Ok(false)
        } else if ty.is_numeric(self.ctx)
            || ty.is_scalar_simd(self.ctx)
            || self.param_has_bound(bounded, LangItem::Boolable.linked())
        {
            Ok(true)
        } else if let Some(result) = self.struct_dunder(ty, "__bool__", &[]) {
            self.require_dunder_ret(result?, AstType::bool(self.ctx), "__bool__")?;
            Ok(true)
        } else if ty.reflects_no_conformance(self.ctx) {
            // An MLIR type (`i1`, `index`) declares no `__bool__`, and the
            // pin's condition names the missing method.
            Err(TypeError::MatchPattern(format!(
                "'{ty}' does not implement the '__bool__' method",
                ty = ty.display(self.printer())
            )))
        } else {
            Err(TypeError::TypeMismatch {
                expected: ScalarKind::Bool.name().to_string(),
                found: ty.display(self.printer()).to_string(),
                context: context.to_string(),
            })
        }
    }
}

impl PrinterDeclarations for Checker<'_> {
    fn closure_trait(&self, _: &Context, symbol: &str) -> Option<TypeHandle> {
        use mojito_symbol::symbol::{is_closure_storage_name, is_inflated_function_name};
        if !is_closure_storage_name(symbol) && !is_inflated_function_name(symbol) {
            return None;
        }
        let info = self.structs.get(symbol)?;
        Some(info.callable_conformance.as_ref()?.handle().0)
    }

    fn infer_only_parameters(&self, symbol: &str) -> Option<Vec<bool>> {
        use mojito_ast::call::CompileTimeParam;
        let params = self.structs.get(symbol)?.params.decls();
        (!params.iter().any(CompileTimeParam::variadic))
            .then(|| params.iter().map(CompileTimeParam::infer_only).collect())
    }

    fn place_name(&self, owner: u32) -> Option<String> {
        self.owner_name(mojito_types::origin::OwnerId(owner))
            .map(str::to_string)
    }

    /// A `ref` argument's implicit binder shows as the argument's origin
    /// (`origin_of(self)`), and the enclosing struct's own binder as its name.
    fn origin_binder(&self, binder: u32) -> Option<OriginBinderName> {
        let argument = self
            .enclosing_param_decls
            .iter()
            .find_map(|decl| match decl {
                ParamDecl::Origin { origin, name, .. } if origin.0 == binder => {
                    mojito_ast::ast::ref_binder_owner(name)
                }
                _ => None,
            });
        if let Some(argument) = argument {
            return Some(OriginBinderName::Argument(argument.to_string()));
        }
        let (owner, _) = self.self_type()?.kind().as_non_pointer_struct()?;
        let info = self.structs.get(owner)?;
        let decl = info.origin_decl(mojito_types::origin::OriginParamId(binder))?;
        Some(OriginBinderName::Declared(decl.name().to_string()))
    }
}

/// The ordinal of a truthiness test's `__bool__` call among the
/// occurrences derived from its operand, past every ordinal a desugar
/// derives, so the call's facts never meet the operand's own.
const TRUTHINESS_CALL_ORDINAL: u32 = u32::MAX - 64;

/// The binders in scope, one level per enclosing declaration, innermost
/// last. The three stacks move together: opening a level truncates the value
/// and pack stacks to the type stack's depth, so a level past it is dead.
#[derive(Default)]
struct ParamScopes {
    /// A declaration's checked type parameters. A bare `T` annotation
    /// resolves to the complete type parameter, including any anonymous
    /// callable-trait contract. (A `def`'s *value* parameters are ordinary
    /// `Int` locals, not here.)
    types: Vec<HashMap<String, TableType>>,
    /// Value parameters by bare name: the typed references a dependent
    /// parameter expression resolves its names to.
    values: Vec<HashMap<String, ParamExpr>>,
    /// Variadic packs by bare name, type packs (`*Ts`) and value packs
    /// (`*values: T`) alike: the parameter-list references a pack element
    /// indexes. A value pack is here and a raw parameter list (`values:
    /// KGENParamList[T]`), whose references share its meta-type, is not.
    packs: Vec<HashMap<String, ParamExpr>>,
}

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "TODO: group the flags into a state enum"
)]
struct MethodSig {
    /// Its whole declared parameter list, in declared order, as upstream
    /// declares it: each `Origin`/`OriginSet` parameter a
    /// [`ParamDecl::Origin`] and the `Bool` binding one's `mut=` an
    /// infer-only value binder ([`Checker::classify_param_list`]).
    declared: TableParams,
    availability: Vec<GenericConstraint>,
    has_self: bool,
    /// The type of each regular argument, as upstream's signature types it:
    /// a `ref` one's is the `!lit.ref<T, o>` over the origin its clause
    /// names, and a `mut` one's, and a memory-only one's of any other
    /// convention but `out`, is a `!lit.ref<T, *[0,k]>` over its implicit
    /// origin. The collectors' types are stored separately.
    /// [`Self::values`] reads each `T`.
    arguments: Vec<TableType>,
    names: Vec<String>,
    required: Vec<bool>,
    /// Per regular parameter, its declared default attribute. A conforming
    /// method may declare its own: a call through the bound leaving one out
    /// runs the requirement's, which the requirement's declaration carries
    /// to the call (`TraitRequirement::defaults`).
    defaults: Vec<Option<SignatureDefault>>,
    /// Per regular parameter, the type its default solves the method's own
    /// binders that parameter's type names to, when it solves any
    /// ([`Checker::solved_default_parameter`]): a call leaving the argument
    /// out solves them from it. The method's check records it.
    default_solves: Vec<Option<TableType>>,
    variadic: Option<TableType>,
    variadic_index: Option<usize>,
    /// The positional collector's convention (`var *args`), which a pack
    /// forwarded into it must match.
    variadic_convention: Option<ArgConvention>,
    /// The positional collector's parameter name.
    variadic_name: Option<String>,
    kw_variadic: Option<TableType>,
    positional_only: Option<usize>,
    keyword_only: Option<usize>,
    conventions: Vec<Option<ArgConvention>>,
    /// The result's type: a `ref` result's is its `!lit.ref<T, o>`.
    /// [`Self::result_ty`] reads `T`.
    result: TableType,
    /// Upstream's `refresult` effect: whether a `ref` clause makes `result` a
    /// `!lit.ref`.
    returns_reference: bool,
    /// How many implicit origins the signature declares, upstream's
    /// `numImplicitOriginDecls`: `*[0,k]` names the `k`-th.
    implicit_origins: u32,
    raises: bool,
    error: Option<TableType>,
    /// Receiver convention. `None` means plain read-only `self`; explicit
    /// conventions (`mut`, `var`, `ref`, ...) are preserved so trait
    /// requirements can compare them exactly. Today only `mut self` changes call
    /// checking behavior.
    self_convention: Option<mojito_ast::ast::ArgConvention>,
    /// An initializer's refined result type (`out self: W[2]` on `struct
    /// W[n: Int]`): an instance of the enclosing struct whose argument at
    /// each position is that position's own binder (the parameter stays
    /// free) or a type over the initializer's own binders, which defines
    /// it. `None` for an unannotated receiver and for `Self`.
    refined_self: Option<TableType>,
    /// Argument 0's declared type under `@__allow_legacy_custom_self_type`
    /// (`self: Pointer[U, _]`), an application of the enclosing struct over
    /// the method's own binders. A call deduces those binders from the
    /// receiver as from any argument, and the receiver must match it
    /// exactly. `None` when the receiver is `Self`.
    custom_self: Option<TableType>,
    /// The receiver's `!lit.ref` type over `Self`, as upstream types argument
    /// 0, when the method takes it by address. `None` for one it takes by
    /// value, and for an initializer's `out self`.
    receiver_ref: Option<mojito_types::origin::RefTy>,
    /// The owned-interior tags a struct-typed view return projects on the
    /// receiver's origin (`-> StringSpan[origin_of(self)._get_owned_interior["bytes"]]`
    /// is `["bytes"]`), innermost first. Empty for every other return.
    view_return_interior: Vec<String>,
    /// The origin slots a struct-typed view return binds to the callee's
    /// places (`-> P[origin_of(self.xs)]`); see [`ViewReturnOrigin`].
    view_return: Vec<ViewReturnOrigin>,
    implicit: bool,
    /// A synthesized trait default ([`mojito_ast::ast::MethodProvenance::SynthesizedDefault`]):
    /// the elaborator mints no per-instance clone of it.
    synthesized_default: bool,
    /// The storage and origins the signature declares the method reaches.
    accesses: mojito_types::origin::AccessContract,
    /// The signature qualifier of the overload this method is
    /// (`$ov$T$Copyable$Int`), when it is one of several same-named
    /// overloads: what a call selecting that overload records. `None` for
    /// every other method.
    overload: Option<String>,
    /// Whether this is a trait default's wrapper registered beside an own
    /// member of its parameter shape that does not satisfy the default
    /// ([`mojito_symbol::symbol::SignatureKey::with_generated`]).
    generated: bool,
}

impl MethodSig {
    /// Its `ref` types as a call that binds none of its origin parameters
    /// before its operands reads them.
    fn references(&self, seam: &Seam<'_>) -> Result<origins::CallReferences, TypeError> {
        held(origins::CallReferences::of_method(
            seam,
            self,
            &|_| true,
            &|_| Ok(None),
        ))
    }

    /// [`Self::references`] of a receiver whose struct declares `decls` and
    /// is applied to `arguments`, each of the struct's value parameters
    /// their origins read bound to its argument.
    fn references_at(
        &self,
        seam: &Seam<'_>,
        decls: &[ParamDecl],
        arguments: &[TyArg],
    ) -> Result<origins::CallReferences, TypeError> {
        let mut operands = mojito_types::param_expr::ParamBindings::new();
        operands.bind_value_arguments(decls, arguments);
        Ok(self.references(seam)?.with_operands(seam, &operands))
    }

    /// The type of the regular argument at `index` when it is a `ref` one.
    fn ref_clause(&self, index: usize) -> Option<&mojito_types::origin::RefTy> {
        self.ref_argument(index)
            .filter(|_| self.conventions[index] == Some(ArgConvention::Ref))
    }

    /// [`Self::ref_clause`], beside the argument's name.
    fn named_clause(&self, index: usize) -> Option<(&str, &mojito_types::origin::RefTy)> {
        Some((self.names.get(index)?.as_str(), self.ref_clause(index)?))
    }

    /// The type of the receiver when it is a `ref` one.
    fn receiver_clause(&self) -> Option<&mojito_types::origin::RefTy> {
        (self.receiver_ref.as_ref()).filter(|_| self.self_convention == Some(ArgConvention::Ref))
    }

    /// The `!lit.ref` type of the regular argument at `index` when the method
    /// takes it by address ([`Ty::argument_reference`]).
    fn ref_argument(&self, index: usize) -> Option<&mojito_types::origin::RefTy> {
        let convention = self.conventions.get(index).copied().flatten();
        self.arguments
            .get(index)?
            .ty()
            .argument_reference(convention)
    }

    /// The `!lit.ref` type of a `ref` result.
    fn ref_result(&self) -> Option<&mojito_types::origin::RefTy> {
        match self.result.ty().kind() {
            mojito_types::types::TyKind::Ref(reference) if self.returns_reference => {
                Some(reference)
            }
            _ => None,
        }
    }

    /// The enclosing struct's origin binder the `ref` argument at `index` is
    /// typed over (`ref [Self.origin] list`), and its mutability: a
    /// constructor call checks an explicitly applied origin against the
    /// argument filling that slot.
    fn owner_origin_binder(
        &self,
        index: usize,
    ) -> Option<(
        mojito_types::origin::OriginParamId,
        &mojito_types::origin::Mutability,
    )> {
        let reference = self.ref_argument(index)?;
        let mojito_types::origin::Origin::Param(id) = reference.origin else {
            return None;
        };
        (!origins::declared_origin_binders(self.declared.decls()).any(|own| own == id))
            .then_some((id, &reference.mutability))
    }

    /// The parameters a call binds by position, in declared order
    /// ([`ParamDecl::argument_binders`]): a call infers the origins from
    /// places instead.
    fn decls(&self) -> std::borrow::Cow<'_, [ParamDecl]> {
        ParamDecl::argument_view(self.declared.decls())
    }

    /// The type of the value the regular argument at `index` passes: the
    /// referent of one taken by address.
    fn value_ty(&self, index: usize) -> &Ty {
        self.ref_argument(index).map_or_else(
            || self.arguments[index].ty(),
            |reference| &reference.referent,
        )
    }

    /// [`Self::value_ty`], as the dialects hold it.
    fn value_handle(&self, ctx: &Context, index: usize) -> AstType {
        let declared = self.arguments[index].handle();
        self.ref_argument(index)
            .and_then(|_| declared.referent(ctx))
            .unwrap_or(declared)
    }

    /// [`Self::value_ty`] of every regular argument, in order.
    fn value_types(&self) -> impl ExactSizeIterator<Item = &Ty> {
        (0..self.arguments.len()).map(|index| self.value_ty(index))
    }

    /// [`Self::value_types`], owned.
    fn param_tys(&self) -> Vec<Ty> {
        self.value_types().cloned().collect()
    }

    /// [`Self::value_types`], as the dialects hold them.
    fn param_handles(&self, ctx: &Context) -> Vec<AstType> {
        (0..self.arguments.len())
            .map(|index| self.value_handle(ctx, index))
            .collect()
    }

    /// The type of the value the method returns: a `ref` result's referent.
    fn result_ty(&self) -> &Ty {
        self.ref_result()
            .map_or_else(|| self.result.ty(), |reference| &reference.referent)
    }

    /// [`Self::result_ty`], as the dialects hold it.
    fn result_handle(&self, ctx: &Context) -> AstType {
        self.ref_result()
            .and_then(|_| self.result.handle().referent(ctx))
            .unwrap_or_else(|| self.result.handle())
    }

    /// The types the signature spells, by the value each types.
    fn signature_types(&self, ctx: &Context) -> SignatureTypes {
        let handle = |ty: &Option<TableType>| ty.as_ref().map(TableType::handle);
        SignatureTypes {
            arguments: self.param_handles(ctx),
            collector: handle(&self.variadic),
            keywords: handle(&self.kw_variadic),
            error: handle(&self.error),
            result: Some(self.result_handle(ctx)),
        }
    }

    /// The signature with each value type it spells
    /// ([`Self::signature_types`]) what `rewrite` makes of it, an argument
    /// taken by address keeping its origin.
    ///
    /// # Errors
    ///
    /// A type `rewrite` makes that a table cannot hold ([`table_type`]).
    fn with_types(
        mut self,
        ctx: &Context,
        mut rewrite: impl FnMut(&Ty) -> Ty,
    ) -> Result<Self, TypeError> {
        for index in 0..self.arguments.len() {
            let value = rewrite(self.value_ty(index));
            self.set_argument_value(ctx, index, value)?;
        }
        let result = rewrite(self.result_ty());
        self.set_result_value(ctx, result)?;
        for ty in (self.variadic.iter_mut())
            .chain(&mut self.kw_variadic)
            .chain(&mut self.error)
        {
            *ty = table_type(ctx, rewrite(ty.ty()))?;
        }
        Ok(self)
    }

    /// Type the value the regular argument at `index` passes as `value`.
    fn set_argument_value(
        &mut self,
        ctx: &Context,
        index: usize,
        value: Ty,
    ) -> Result<(), TypeError> {
        let declared = self
            .ref_argument(index)
            .map(|reference| over(reference, &value));
        self.arguments[index] = table_type(ctx, declared.unwrap_or(value))?;
        Ok(())
    }

    /// Type the value the method returns as `value`.
    fn set_result_value(&mut self, ctx: &Context, value: Ty) -> Result<(), TypeError> {
        let declared = self.ref_result().map(|reference| over(reference, &value));
        self.result = table_type(ctx, declared.unwrap_or(value))?;
        Ok(())
    }

    /// The signature with each `!lit.ref` type it holds, its receiver's among
    /// them, what `rewrite` makes of it.
    ///
    /// # Errors
    ///
    /// A type `rewrite` makes that a table cannot hold ([`table_type`]).
    fn with_references(
        mut self,
        ctx: &Context,
        rewrite: impl Fn(&mojito_types::origin::RefTy) -> mojito_types::origin::RefTy,
    ) -> Result<Self, TypeError> {
        self.receiver_ref = self.receiver_ref.as_ref().map(&rewrite);
        for index in 0..self.arguments.len() {
            if let Some(reference) = self.ref_argument(index).map(&rewrite) {
                self.arguments[index] = table_type(ctx, Ty::lit_ref(reference))?;
            }
        }
        if let Some(reference) = self.ref_result().map(&rewrite) {
            self.result = table_type(ctx, Ty::lit_ref(reference))?;
        }
        Ok(self)
    }

    /// The type of argument 0 of a method of `owner`, as upstream's signature
    /// types it. `None` for a static method's.
    fn receiver_ty(&self, owner: &Ty) -> Option<Ty> {
        self.has_self.then(|| {
            (self.receiver_ref.as_ref())
                .map_or_else(|| owner.clone(), |reference| over(reference, owner))
        })
    }

    /// The `!lit.ref` type of each argument, the receiver's first when the
    /// method takes one, `None` for one typed by its value.
    fn addresses(&self) -> impl Iterator<Item = Option<mojito_types::origin::RefTy>> + '_ {
        (self.has_self.then(|| self.receiver_ref.clone()))
            .into_iter()
            .chain((0..self.arguments.len()).map(|index| self.ref_argument(index).cloned()))
    }

    /// The signature with every type it holds a value's.
    ///
    /// # Errors
    ///
    /// A type a table cannot hold ([`table_type`]).
    fn by_value(mut self, ctx: &Context) -> Result<Self, TypeError> {
        let result = self.result_ty().clone();
        self.arguments = table_types(ctx, self.param_tys())?;
        self.result = table_type(ctx, result)?;
        self.receiver_ref = None;
        self.returns_reference = false;
        self.implicit_origins = 0;
        Ok(self)
    }

    /// The signature, each of its types a value's, with the arguments it takes
    /// by address and its `ref` result typed as `references` types them.
    ///
    /// # Errors
    ///
    /// A type a table cannot hold ([`table_type`]).
    fn typed_over(
        mut self,
        ctx: &Context,
        references: origins::ReferenceTypes,
    ) -> Result<Self, TypeError> {
        let mut addresses = references.arguments.into_iter();
        self.receiver_ref = self.has_self.then(|| addresses.next()).flatten().flatten();
        for (argument, address) in self.arguments.iter_mut().zip(addresses) {
            if let Some(address) = address {
                *argument = table_type(ctx, Ty::lit_ref(address))?;
            }
        }
        self.returns_reference = references.result.is_some();
        if let Some(result) = references.result {
            self.result = table_type(ctx, Ty::lit_ref(result))?;
        }
        self.implicit_origins = references.implicit_origins;
        Ok(self)
    }

    /// The signature of a method taking `params` by position and returning
    /// `ret`, with no declaration of its own.
    ///
    /// # Errors
    ///
    /// A type a table cannot hold ([`table_type`]).
    fn intrinsic(ctx: &Context, params: Vec<Ty>, ret: Ty) -> Result<Self, TypeError> {
        let arguments: Vec<TableType> = table_types(ctx, params)?;
        let result = table_type(ctx, ret)?;
        let len = arguments.len();
        Ok(Self {
            declared: table_params(ctx, Vec::new())?,
            availability: Vec::new(),
            has_self: true,
            arguments,
            names: (0..len).map(|i| format!("arg{i}")).collect(),
            required: vec![true; len],
            defaults: vec![None; len],
            default_solves: vec![None; len],
            variadic: None,
            variadic_index: None,
            variadic_convention: None,
            variadic_name: None,
            kw_variadic: None,
            positional_only: None,
            keyword_only: None,
            conventions: vec![None; len],
            result,
            returns_reference: false,
            implicit_origins: 0,
            raises: false,
            error: None,
            self_convention: None,
            refined_self: None,
            custom_self: None,
            receiver_ref: None,
            view_return_interior: Vec::new(),
            view_return: Vec::new(),
            implicit: false,
            synthesized_default: false,
            accesses: mojito_types::origin::AccessContract::default(),
            overload: None,
            generated: false,
        })
    }
}

/// The `!lit.ref` type `reference` is, to `referent`.
fn over(reference: &mojito_types::origin::RefTy, referent: &Ty) -> Ty {
    Ty::lit_ref(mojito_types::origin::RefTy {
        referent: referent.clone(),
        ..reference.clone()
    })
}

/// A regular parameter's declared default, as a checked signature holds it:
/// the attribute its lowered declaration holds, for an own method, a trait
/// requirement, and an imported method alike.
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
enum SignatureDefault {
    /// A literal, as its lowered declaration's constant before any
    /// conversion to the parameter type.
    Constant(mojito_dialect::declaration::CheckedConst),
    /// Any other default, which the lowered declaration runs as code.
    Evaluated,
}

impl SignatureDefault {
    /// The attribute of a lowered declaration's default: its literal, a
    /// conversion of a literal being the parameter type's.
    fn of_declared(declared: &mojito_dialect::declaration::CheckedConst) -> Self {
        match declared {
            mojito_dialect::declaration::CheckedConst::Evaluate { .. } => Self::Evaluated,
            declared => Self::Constant(declared.unconverted().clone()),
        }
    }
}

/// The checked signature of a struct, kept in the checker's registry.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct StructInfo {
    /// Compile-time parameters in declared order, origin binders and their
    /// mutability binders among them; empty for a non-generic struct.
    params: TableParams,
    /// The declared parameter spelling, read only where new AST is cloned
    /// from it: a partially bound alias's generator
    /// ([`Checker::partially_bound_generator`]). Every semantic question,
    /// origin arguments and a package's auto-parameterization included,
    /// reads `params`.
    source_params: Vec<mojito_ast::ast::TypeParam>,
    /// The dotted path of the declaring module, which qualifies the
    /// struct's name in `reflect[T].name()`.
    module: String,
    /// Traits this struct declares conformance to (verified at definition).
    conforms: Vec<String>,
    callable_conformance: Option<TableType>,
    /// Exact lowered `__call__` method selected by the declared callable
    /// conformance. This is distinct from the callable contract: overloaded
    /// methods with the same arity require the signature-qualified target to
    /// survive into the indirect call's op.
    callable_target: Option<String>,
    /// The witness table of each declared conformance, verified at
    /// definition; see [`mojito_dialect::declaration::StructDeclaration::witness_tables`].
    witness_tables: Vec<mojito_dialect::declaration::WitnessTable>,
    /// The condition of each conditional conformance, compiled once with
    /// the header's binders open.
    #[serde(serialize_with = "interface::sorted")]
    conformance_conditions: HashMap<String, HeaderCondition>,
    /// Declared fields, in order (drives the fieldwise constructor).
    fields: struct_types::FieldList,
    /// The declared field names, available from shell registration on (the
    /// typed `fields` arrive later), so a `Self.<field>` in a compile-time
    /// position can be told from an unknown parameter.
    declared_field_names: Vec<String>,
    /// The declared fields' source annotations, in order, which a
    /// compile-time read of the fields resolves on demand before the typed
    /// `fields` arrive (a `#lit.struct` attribute in a module alias).
    #[serde(skip)]
    declared_field_types: Vec<Expr>,
    /// The declared compile-time members' and cases' names, available from
    /// shell registration on (the typed members arrive later), so the
    /// attribute fallback never answers a member the struct declares.
    #[serde(skip)]
    declared_member_names: Vec<String>,
    /// For each field whose SOURCE annotation applied origin-binder
    /// arguments (`var iter: EntryIter[Self.o2]`), the (callee origin-param
    /// index, enclosing origin-param index) pairs the application bound —
    /// both in their declaration lists' full-index (`OriginParamId`) domain.
    /// Origin arguments are erased from checked identity, so this is the
    /// surviving record delegated-call origin clauses resolve binder
    /// correspondences through.
    #[serde(serialize_with = "interface::sorted")]
    field_origin_arguments: HashMap<String, Vec<(u32, u32)>>,
    /// Associated compile-time facts declared by `comptime NAME = ...` in the
    /// struct body. These live on the type, not on runtime instances.
    associated: struct_types::MemberMap<ParamExpr>,
    /// The declared type of each `associated` value whose annotation names
    /// one (`comptime _types: KGENParamListType[AnyType] = ...`), or the
    /// raw-list type of an unannotated list body (`comptime _cases =
    /// Self.Ts.values`), at the struct's own binders: a read of the member
    /// has this type.
    associated_value_types: struct_types::MemberMap<TableType>,
    /// The body expression of each `associated` type alias whose body
    /// names a type (`comptime _Mask = SIMD[.bool, Self.length]`), which a
    /// construction through the alias (`Self._Mask(mlir_value=v)`) calls.
    associated_spellings: struct_types::MemberMap<Expr>,
    /// Availability constraints for monomorphic associated members, one entry
    /// per trailing `where` clause. They are evaluated against the enclosing
    /// struct arguments at projection time.
    associated_constraints: struct_types::MemberMap<Vec<GenericConstraint>>,
    /// Parameterized associated types declared by `comptime NAME[params] = body`.
    /// Unlike `associated`, the body cannot be evaluated eagerly (it references
    /// the member's own parameters); it is lowered once to a symbolic template
    /// and substituted per application. See [`ParameterizedMember`].
    parameterized_associated: struct_types::MemberMap<ParameterizedMember>,
    methods: MethodTable,
    fieldwise_init: bool,
    explicit_destroy_message: Option<String>,
    #[serde(serialize_with = "interface::sorted")]
    explicit_destructors: HashMap<String, bool>,
    /// The inherited trait defaults one of its own members provides, each
    /// method name and declared arity: stubs its registration dropped,
    /// which its overload sets still count.
    provided_defaults: Vec<(String, usize)>,
    /// The type its `@__nonmaterializable(T)` names: a value of the struct
    /// becomes one of these where it materializes as a run-time value.
    materializes_to: Option<TableType>,
}

impl StructInfo {
    /// Whether the struct declares a member `name`: a field, a parameter,
    /// a compile-time member, or a method, registered or not. Only an
    /// undeclared name reaches upstream's attribute fallback
    /// (`__getattr_param__`).
    fn declares_member(&self, name: &str) -> bool {
        self.declared_member_names
            .iter()
            .any(|member| member == name)
            || self.registered_member(name)
    }

    /// Whether the struct's member `name` has registered: a field, a
    /// parameter, a compile-time member, or a method. A declaration reading
    /// a member that has not waits for the struct's members.
    fn registered_member(&self, name: &str) -> bool {
        self.declared_field_names.iter().any(|field| field == name)
            || self
                .fields
                .registered()
                .iter()
                .any(|(field, _)| field == name)
            || self.params.decls().iter().any(|decl| decl.name() == name)
            || self.associated.registered(name)
            || self.associated_value_types.registered(name)
            || self.parameterized_associated.registered(name)
            || self.methods.contains_key(name)
    }

    /// The parameters an instance binds by position, in declared order
    /// ([`ParamDecl::argument_binders`]): an instance carries its origins
    /// as a tail after them instead.
    fn decls(&self) -> std::borrow::Cow<'_, [ParamDecl]> {
        ParamDecl::argument_view(self.params.decls())
    }

    /// The arguments `arguments`, an instance of the struct, give its
    /// argument binders ([`Self::decls`]), position by position
    /// ([`ParamDecl::instance_argument_view`]).
    fn view_arguments<'a>(&self, arguments: &'a [TyArg]) -> std::borrow::Cow<'a, [TyArg]> {
        ParamDecl::instance_argument_view(self.params.decls(), arguments)
    }

    /// [`Self::decls`], borrowed binder by binder.
    fn argument_binders(&self) -> impl Iterator<Item = &ParamDecl> {
        ParamDecl::argument_binders(self.params.decls())
    }

    /// Whether the typed `fields` have arrived: a struct's members resolve
    /// before its fields, so a reflection query read while they do has no
    /// field table to answer from yet.
    fn fields_resolved(&self) -> bool {
        self.fields.registered().len() == self.declared_field_names.len()
    }

    /// The struct's origin binders — every `Origin`/`OriginSet` binder its
    /// checked list declares, infer-only ones included, with its
    /// `OriginParamId`, in declared order, as upstream binds every declared
    /// origin. A struct instance's arguments carry one
    /// `TyArg::Origin` per binder, at its declared position.
    fn origin_decls(
        &self,
    ) -> impl Iterator<Item = (mojito_types::origin::OriginParamId, &ParamDecl)> {
        struct_origin_decls(self.params.decls())
    }

    /// The origin binder the struct declares as `id`.
    fn origin_decl(&self, id: mojito_types::origin::OriginParamId) -> Option<&ParamDecl> {
        struct_origin_decl(self.params.decls(), id)
    }

    /// The binders an application's bracket spells, in declared order: each
    /// but the infer-only ones, a pack's implicit list binder among them.
    fn explicit_params(&self) -> impl Iterator<Item = &ParamDecl> {
        self.params
            .decls()
            .iter()
            .filter(|decl| !mojito_ast::call::CompileTimeParam::infer_only(*decl))
    }

    /// The arguments of the struct's own `Self` type: every declared
    /// parameter as itself, in place, as upstream spells `Self` over the
    /// struct's own parameters, an origin's `mut=` binder among them.
    fn self_arguments(&self) -> Vec<TyArg> {
        ParamDecl::self_arguments(self.params.decls())
    }

    /// The binder-to-origin map an instance's arguments bind, each origin
    /// binder the struct declares to its origin argument, for substituting
    /// the struct's own origin binders (`Self.o`) in member signatures.
    ///
    /// # Errors
    ///
    /// What [`Seam`] refuses.
    fn instance_origin_bindings(
        &self,
        seam: &Seam<'_>,
        arguments: &[TyArg],
    ) -> Result<HashMap<mojito_types::origin::OriginParamId, OriginKey>, String> {
        ParamDecl::instance_origins(self.params.decls(), arguments)
            .map(|(id, origin)| Ok((id, seam.origin_key(origin)?)))
            .collect()
    }

    /// [`Self::instance_origin_bindings`] with each origin binder's `mut`
    /// the instance's argument for the `mut=` binder governing it, as
    /// upstream's instance carries it and substitutes every parameter at
    /// once: a closed `Bool` (`Span[True, Int, origin_of(xs)]` binds
    /// `origin`'s `mut` to `True`) or a caller's binder read. The caller
    /// decides the rest ([`origins::OriginBindings::infer_mutabilities`]).
    ///
    /// # Errors
    ///
    /// What [`Seam`] refuses.
    fn instance_substitution(
        &self,
        seam: &Seam<'_>,
        arguments: &[TyArg],
    ) -> Result<origins::OriginBindings, String> {
        use mojito_types::types::OriginMutability;
        let values: Vec<_> = ParamDecl::aligned_pairs(self.params.decls(), arguments)
            .filter(|(decl, _)| matches!(decl, ParamDecl::Value { .. }))
            .filter_map(|(decl, argument)| {
                argument
                    .as_expr()
                    .filter(|value| {
                        value.as_bool().is_some()
                            || value.as_decl_ref().is_some_and(|binder| {
                                !self.params.decls().iter().any(|own| *own.id() == binder.id)
                            })
                    })
                    .map(|value| (decl.binder().id, value.clone()))
            })
            .collect();
        let mut bindings =
            origins::OriginBindings::of_origins(self.instance_origin_bindings(seam, arguments)?);
        for decl in self.params.decls() {
            if let ParamDecl::Origin {
                origin,
                mutability: OriginMutability::Binder(binder),
                ..
            } = decl
                && let Some((_, value)) = values.iter().find(|(id, _)| *id == binder.id)
            {
                bindings.mutabilities.insert(*origin, seam.key(value)?);
            }
        }
        Ok(bindings)
    }
}

/// `ty` as a declaration table holds it, a node of `ctx`.
///
/// # Errors
///
/// A type the dialects have none for.
fn table_type(ctx: &Context, ty: Ty) -> Result<TableType, TypeError> {
    TableType::new(ctx, ty).map_err(TypeError::InvariantViolation)
}

/// [`table_type`] of each of `types`.
fn table_types<C: FromIterator<TableType>>(
    ctx: &Context,
    types: impl IntoIterator<Item = Ty>,
) -> Result<C, TypeError> {
    types.into_iter().map(|ty| table_type(ctx, ty)).collect()
}

/// `decls` as a declaration table holds them, a node of `ctx`.
///
/// # Errors
///
/// A list no generator declares, one holding a type [`table_type`] refuses
/// among them.
fn table_params(ctx: &Context, decls: Vec<ParamDecl>) -> Result<TableParams, TypeError> {
    TableParams::new(ctx, decls).map_err(TypeError::InvariantViolation)
}

/// The value expressions among `param_args` that binding left as runtime
/// values: those with no attribute among `attributes`, the call's
/// parameter attributes in source order. A bare type argument
/// (`hash[MyHasher](x)`) is a value expression syntactically; binding
/// resolved it as a type, the call's attribute, so it is not one of them.
fn runtime_param_arg_expressions<'a>(
    param_args: &'a [mojito_ast::ast::ParamArg],
    attributes: &[Option<PayloadTyArg>],
) -> Vec<&'a Expr> {
    param_args
        .iter()
        .enumerate()
        .filter(|(position, _)| attributes.get(*position).is_none_or(Option::is_none))
        .map(|(_, argument)| match argument {
            mojito_ast::ast::ParamArg::Named { value, .. } => &**value,
            positional @ mojito_ast::ast::ParamArg::Value(_) => positional,
        })
        .filter(|argument| mojito_ast::call::unbound_marker(argument).is_none())
        .filter_map(|argument| match argument {
            mojito_ast::ast::ParamArg::Value(expression) => Some(expression),
            mojito_ast::ast::ParamArg::Named { .. } => None,
        })
        .collect()
}

/// The explicit-destruction obligations a checked program's own structs
/// carry: one entry per struct whose self-type is not `Deinitable`.
fn explicit_destroy_types(
    checker: &Checker,
) -> HashMap<String, mojito_dialect::declaration::ExplicitDestroyInfo> {
    checker
        .structs
        .own()
        .iter()
        .filter_map(|(name, info)| {
            let self_ty = checker.seam.applied(name, &info.self_arguments());
            self_ty.is_ok_and(|ty| !checker.is_deinitable(ty)).then(|| {
                (
                    name.clone(),
                    mojito_dialect::declaration::ExplicitDestroyInfo {
                        message: info.explicit_destroy_message.clone().unwrap_or_else(|| {
                            mojito_dialect::declaration::ExplicitDestroyInfo::default_message(name)
                        }),
                        declared: info.explicit_destroy_message.is_some(),
                        destructors: info.explicit_destructors.clone(),
                        fields: info
                            .fields
                            .iter()
                            .filter_map(|(field, ty)| {
                                let applied = ty.handle().non_pointer_struct(checker.ctx)?;
                                (!checker.is_deinitable(ty.handle()))
                                    .then(|| (field.clone(), applied.symbol.clone()))
                            })
                            .collect(),
                    },
                )
            })
        })
        .collect()
}

/// Run the explicit-destruction analysis over `program` with the facts
/// `checker` recorded for it.
fn run_explicit_destroy(
    checker: &Checker,
    program: &[Stmt],
    struct_types: &HashMap<String, mojito_dialect::declaration::ExplicitDestroyInfo>,
) -> Result<(), TypeError> {
    let emitter = checker.emitter.borrow();
    let deletability = checker.explicit_destroy_deletability.borrow();
    // An installed struct's entry is the package build's.
    let types = checker.explicit_destroy_table(struct_types.clone());
    // A non-`Deinitable` temporary in a position that takes no ownership of
    // it is one the caller owns and cannot implicitly destroy; any other is
    // owned in flight until the operation that consumes it.
    let unconsumed = checker.unconsumed_temporaries.borrow();
    let (linear_temporaries, owned_temporaries): (HashMap<_, _>, HashMap<_, _>) = checker
        .linear_temporaries
        .borrow()
        .iter()
        .map(|(span, linear)| (span.clone(), linear.clone()))
        .partition(|(span, _)| unconsumed.contains(span));
    crate::explicit_destroy::check(
        program,
        &emitter,
        &deletability,
        &types,
        crate::explicit_destroy::SpanFacts {
            diverging: emitter
                .iter()
                .filter(|(_, facts)| facts.ty.as_ref().is_some_and(|ty| checker.is_never(*ty)))
                .map(|(span, _)| span.clone())
                .collect(),
            lent: emitter
                .iter()
                .filter(|(_, facts)| facts.borrowed_read_call_place)
                .map(|(span, _)| span.clone())
                .collect(),
            linear_temporaries,
            owned_temporaries,
            abandoned_defaults: checker
                .abandoned_defaults
                .borrow()
                .iter()
                .map(|(span, linear)| (span.clone(), linear.clone()))
                .collect(),
            generators: checker
                .comprehension_iterables
                .borrow()
                .values()
                .flatten()
                .filter_map(|span| {
                    deletability
                        .bindings
                        .get(span)
                        .map(|linear| (span.clone(), linear.clone()))
                })
                .collect(),
            raise_points: emitter
                .iter()
                .filter(|(_, facts)| {
                    facts.effects.as_ref().is_some_and(|e| e.raises.is_some())
                        || facts
                            .implicit_conversion
                            .as_ref()
                            .is_some_and(|conversion| conversion.raises.is_some())
                })
                .map(|(span, _)| span.clone())
                .chain(checker.raising_iterations.borrow().iter().cloned())
                .collect(),
        },
    )
}

/// Whether an `@implicit` constructor's `parameter` takes a `from` value in
/// one conversion. A numeric literal reaches only a parameter of its own
/// literal kind or the type it materializes to (`Int`, `Float64`): upstream
/// converts the literal to that default type before the call, and a further
/// conversion (`IntLiteral` to `Float64` or `UInt8`) would be a second one.
fn literal_admits_parameter(ctx: &Context, from: AstType, parameter: AstType) -> bool {
    !from.is_numeric_literal(ctx)
        || (from.is_int_literal(ctx) && parameter.is_int_literal(ctx))
        || (from.is_float_literal(ctx) && parameter.is_float_literal(ctx))
        || parameter.is_equal_canon(ctx, from.default_literal(ctx))
}

/// Whether converting a literal `from` can construct `to`: an
/// `IntLiteral[n]` reaches only the `FloatLiteral` its
/// `#pop<int_to_float_literal>` result names, as upstream's result
/// initializer `FloatLiteral.__init__(IntLiteral[_])` constructs that one
/// type (`IntLiteral[1]` converts to no `FloatLiteral[2.5]`).
fn literal_conversion_reaches(ctx: &Context, from: AstType, to: AstType) -> bool {
    match (from.int_literal_value(ctx), to.float_literal_value(ctx)) {
        (Some(int), Some(float)) => mojito_common::literal::FloatLiteral::from_int(&int) == float,
        _ => true,
    }
}

/// Whether `sig` takes exactly one positional argument, as a converting
/// constructor does: one required regular parameter and no collector, or
/// no required regular parameter and a borrowed `*args` collector, whose
/// one element the converted value is (`Error`'s `@implicit
/// __init__[*Ts: Writable](out self, *args: *Ts)` converts a `Writable`).
fn converts_one_argument(sig: &MethodSig) -> bool {
    if sig.kw_variadic.is_some() {
        return false;
    }
    match &sig.variadic {
        None => {
            sig.required.first() == Some(&true)
                && sig.required[1..].iter().all(|required| !required)
        }
        Some(_) => {
            sig.arguments.is_empty()
                && !matches!(
                    sig.variadic_convention,
                    Some(
                        mojito_ast::ast::ArgConvention::Var
                            | mojito_ast::ast::ArgConvention::Deinit
                    )
                )
        }
    }
}

/// The origin binders of `params`, a struct's checked list, with their
/// `OriginParamId`s ([`StructInfo::origin_decls`]).
fn struct_origin_decls(
    params: &[ParamDecl],
) -> impl Iterator<Item = (mojito_types::origin::OriginParamId, &ParamDecl)> {
    params.iter().filter_map(|decl| match decl {
        ParamDecl::Origin { origin, .. } => Some((*origin, decl)),
        _ => None,
    })
}

/// Whether `decl` is an `OriginSet` binder, the origins a capturing
/// callable's environment holds, rather than one origin.
const fn is_origin_set(decl: &ParamDecl) -> bool {
    matches!(
        decl,
        ParamDecl::Origin {
            mutability: mojito_types::types::OriginMutability::Set,
            ..
        }
    )
}

/// The origin binder `params`, a struct's checked list, declares as `id`.
fn struct_origin_decl(
    params: &[ParamDecl],
    id: mojito_types::origin::OriginParamId,
) -> Option<&ParamDecl> {
    struct_origin_decls(params).find_map(|(origin, decl)| (origin == id).then_some(decl))
}

/// The argument `instance`, an instance of the struct declaring `params`,
/// holds in the `mut=` binder governing its origin binder `id`, when one
/// does.
fn governing_mutability_argument(
    params: &[ParamDecl],
    instance: &Ty,
    id: mojito_types::origin::OriginParamId,
) -> Option<TyArg> {
    let Some(ParamDecl::Origin {
        mutability: mojito_types::types::OriginMutability::Binder(binder),
        ..
    }) = struct_origin_decl(params, id)
    else {
        return None;
    };
    let (_, arguments) = mojito_types::types::nominal_parts(instance)?;
    (arguments.len() == params.len())
        .then(|| params.iter().position(|decl| *decl.id() == binder.id))
        .flatten()
        .and_then(|index| arguments.get(index).cloned())
}

/// `to` with each `mut=` argument its unbound origin governs `from`'s.
///
/// Both read one associated type of one base, and `to` binds no origin
/// (`C.IteratorType[_]`, a signature's `origin_of(x.f)` each call binds): it
/// holds the `mut=` argument that origin governs unsolved, which takes any value
/// as the origin does. `None` for any other two types.
fn member_with_open_mutability(ctx: &Context, from: AstType, to: AstType) -> Option<AstType> {
    let (held, expected) = (
        from.dyn_cast::<ParamType>(ctx)?,
        to.dyn_cast::<ParamType>(ctx)?,
    );
    let (
        ParamTypeBody::Assoc { base, name, args },
        ParamTypeBody::Assoc {
            base: to_base,
            name: to_name,
            args: to_args,
        },
    ) = (&held.0, &expected.0)
    else {
        return None;
    };
    let one_member = AstType(*base).is_equal_canon(ctx, AstType(*to_base))
        && name == to_name
        && args.len() == to_args.len();
    if !one_member || !(to_args.iter()).any(|argument| is_unbound_origin(ctx, argument)) {
        return None;
    }
    let args = (to_args.iter().zip(args))
        .map(|(target, source)| match source {
            PayloadTyArg::Val(_) if is_open(ctx, target) => source.clone(),
            _ => target.clone(),
        })
        .collect();
    let member = ParamTypeBody::Assoc {
        base: *to_base,
        name: to_name.clone(),
        args,
    };
    Some(AstType(ParamType::get(ctx, member).into()))
}

/// For each of `arguments`, an instance of a struct declaring `declared`, the
/// unsolved argument its slot holds when it is the `mut=` of an origin the
/// instance binds, which that origin decides.
///
/// A comparison that relates origins by their own rule (an `ImmOrigin` cast of
/// storage within another) reads the instance so.
fn origin_decided_mutabilities(
    ctx: &Context,
    declared: &DeclaredParams<'_>,
    arguments: &[PayloadTyArg],
) -> Vec<Option<PayloadTyArg>> {
    if arguments.len() != declared.params().len() {
        return Vec::new();
    }
    let decided = |param: &DeclaredParam<'_>| {
        param.is_mutability
            && declared
                .governed_origin_position(ctx, param)
                .is_some_and(|origin| !is_unbound_origin(ctx, &arguments[origin]))
    };
    (declared.params().iter())
        .map(|param| decided(param).then(|| param.unsolved(ctx)))
        .collect()
}

/// Whether `argument` leaves its origin to each use.
fn is_unbound_origin(ctx: &Context, argument: &PayloadTyArg) -> bool {
    matches!(argument, PayloadTyArg::Origin { origin, .. }
        if matches!(origin.get(ctx), OriginPayload::Unbound))
}

/// How a body's `return` meets its result.
#[derive(Clone)]
enum BodyResult {
    /// `return value` returns the value.
    Returned,
    /// The result is a named `out` parameter a bare `return` returns.
    Named,
    /// The result is the `out self` receiver of type `.0`: `return value`
    /// initializes it, as upstream stores a returned value into the
    /// result slot.
    Receiver(Ty),
}

/// A generic top-level alias (`comptime Alias[params] = Type` or a Bool
/// proposition). The parameters are classified `ParamDecl`s — trailing `where`
/// clauses attach to the last one — so each type-bodied application validates
/// arity, bounds, defaults, and declaration constraints through the same
/// `resolve_use_params` contract as a struct application. A type body is
/// lowered once to a symbolic template (a type parameter / a residual) and
/// substituted per application; a Bool body is lowered once to a symbolic
/// [`GenericConstraint`] and inlined into the consuming proposition per
/// application. Aliases lower sequentially at declaration, so a body may
/// reference only already-declared names: self-reference fails as an unknown
/// type, and an alias expanding an earlier alias bakes the expansion into its
/// template. Origin parameters are rejected at declaration, so no origin
/// bindings exist.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct ComptimeAlias {
    params: TableParams,
    body: AliasBody,
    /// The declaration's parameter expression as written: the value a read
    /// through a zero-parameter type alias is spelled over
    /// ([`Checker::infer_type_alias_read`]).
    value: Expr,
    /// Each defaulted parameter's default as written, by name: the
    /// argument a construction through the alias spells for a defaulted
    /// parameter its bracket leaves unbound
    /// ([`Checker::unbound_alias_application`]).
    source_defaults: Vec<(String, Expr)>,
    /// A predicate alias's body as the `Bool` value over its own binders:
    /// the body of the generator the alias read unapplied is
    /// ([`Checker::alias_generator`]). `None` for any other alias.
    predicate_value: Option<ParamExpr>,
    /// The struct whose generator the alias names unapplied (`comptime
    /// StringSlice = StringSpan`): an application of the alias is that
    /// struct's application, as at the pin, where the alias's value is the
    /// struct's generator. `None` for any other alias.
    generator: Option<String>,
}

/// A module `comptime` whose value is an origin: an `Origin` built from a
/// raw `!lit.origin` attribute (`comptime ImmStaticOrigin =
/// Origin[_mlir_origin=__mlir_attr[…]]()`), or another origin value's use
/// (`comptime MutAnyOrigin = AnyOrigin[mut=True]`), over the declaration's
/// own binders (`AnyOrigin[*, mut: Bool]`).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct OriginValueDecl {
    binders: Vec<String>,
    value: Expr,
}

/// The `@implicit` converting constructor selected for one conversion.
struct SelectedConversion {
    /// The constructor's lowered symbol.
    target: String,
    /// `Some(loan mutability)` when the constructor borrows its argument
    /// through a `ref [origin]` parameter (a view construction).
    source_borrow: Option<bool>,
    /// Whether the constructor consumes its source (a `var`/`deinit`
    /// parameter).
    consumes_source: bool,
    /// The error type the constructor raises, if it raises.
    error: Option<AstType>,
    /// The constructor's parameter, at the converted-to type's arguments.
    parameter: AstType,
    /// Whether the constructor reads its source by address, judged on its
    /// declared parameter ([`Checker::declared_by_address`]) as upstream's
    /// `lit.call` takes a `!lit.ref` wherever the signature does; `None`
    /// for a collector, whose element is judged by the source's own type.
    declared_by_address: Option<bool>,
    /// The constructor's own compile-time arguments, solved from the
    /// source, in declaration order.
    own_arguments: Vec<TyArg>,
    /// The constructor's own declared list.
    own_decls: Vec<ParamDecl>,
    /// The value each of the constructor's own origin `mut=` binders takes
    /// from the origin the source binds it to.
    own_mutabilities: Vec<(ParamId, ParamExpr)>,
    /// The origin each of the constructor's own origin binders takes from
    /// the source (`other: StringSpan[other_origin]`).
    own_origins: HashMap<mojito_types::origin::OriginParamId, OriginKey>,
    /// The instance the constructor builds
    /// ([`Checker::conversion_constructed`]).
    constructed: AstType,
    /// The struct origin binder the source's `ref [Self.origin]` clause
    /// binds to the source's place, for a view constructor.
    borrowed_origin: Option<mojito_types::origin::OriginParamId>,
    /// The materialization of a `@__nonmaterializable` source the
    /// constructor converts the target of.
    materialization: Option<mojito_checked::checked::ConversionMaterialization>,
}

/// The lowered body of a [`ComptimeAlias`]: a symbolic type template, a
/// symbolic Bool proposition (a predicate alias, usable exactly where
/// `conforms_to`/`IsTrivially*` propositions are — never in type positions),
/// or a compile-time value over the alias's binders, which every application
/// binds by substitution and the elaborator folds per instance.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
enum AliasBody {
    Type(TableType),
    Predicate(Box<GenericConstraint>),
    Value(ParamExpr),
    /// A parametric struct's generator with no type the alias's own
    /// parameters can template (`comptime S = Span`, whose open parameters
    /// include an origin): every read is the struct's
    /// ([`ComptimeAlias::generator`]).
    Generator,
    /// A generic origin value (`AnyOrigin[*, mut: Bool]`), whose raw
    /// attribute holds its binder: each application is read from the
    /// declaration ([`Checker::named_origin_value`]).
    OriginValue,
}

/// The body of a [`ParameterizedMember`]: upstream's generator over the
/// member's own parameters, a type or a typed value.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
enum MemberTemplate {
    /// A type body over the member's classified binders (`comptime
    /// Buf[n: Int] = Fixed[n]`), which an application binds by identity.
    /// `decls` are the binders an application binds by position
    /// ([`ParamDecl::argument_view`]); `declared` is the whole list, an
    /// origin binder numbered as the template names it
    /// (`Origin::Param(param_base + k)`), over which the member read
    /// unapplied is a generator.
    Type {
        decls: TableParams,
        declared: TableParams,
        template: TableType,
    },
    /// A value body (`comptime get[idx: Int]: Int = Self.values[idx]`) over
    /// the member's classified binders, which an application binds like a
    /// module alias's.
    Value { decls: TableParams, body: ParamExpr },
}

/// A parameterized `comptime` member a struct defines: a type
/// (`comptime Buf[n: Int] = Fixed[n]`) or a value (`comptime plus[k: Int] =
/// Self.n + k`). The body is lowered once with the member's own parameters
/// in scope, so the resulting `template` carries them symbolically
/// (a type parameter, a residual, `Origin::Param`); concrete resolution
/// substitutes an application's arguments into it. The raw
/// `TypeParam`s are retained (rather than classified `ParamDecl`s) so the
/// argument-to-parameter binding can distinguish type, value, and origin kinds.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct ParameterizedMember {
    /// The declaration that owns the member's own binders
    /// (`annotations::member_binder`): `Struct.member`.
    binder_owner: String,
    params: Vec<mojito_ast::ast::TypeParam>,
    template: MemberTemplate,
    /// Constraints (one per trailing `where` clause) evaluated against both
    /// enclosing struct arguments and the member application's explicit
    /// arguments.
    availability: Vec<GenericConstraint>,
    /// The index the member's parameters started at in `enclosing_type_params`
    /// while the template was lowered. An origin parameter at member position `k`
    /// therefore appears in the template as `Origin::Param(param_base + k)`, which
    /// concrete substitution uses to bind the application's origin argument.
    param_base: usize,
}

impl ParameterizedMember {
    /// The member read unapplied as the generator its declaration is,
    /// upstream's `#kgen.gen` over its whole declared list: a value
    /// member's body, or a type member's template as a type-valued body.
    fn generator_view(&self) -> (&[ParamDecl], ParamExpr) {
        match &self.template {
            MemberTemplate::Value { decls, body } => (decls.decls(), body.clone()),
            MemberTemplate::Type {
                declared, template, ..
            } => (
                declared.decls(),
                ParamContext::shared().type_shape(template.ty().clone()),
            ),
        }
    }

    /// The member as the checked declaration fact names it: every
    /// parameter it declares, its infer-only `mut=` binders included,
    /// keyed exactly as `resolve_parameterized_member` binds an
    /// application's whole list, as upstream's application carries it.
    /// `None` for a value member, which is [`Self::checked_value_fact`].
    /// `is_origin` tells whether a parameter of a list is an origin binder
    /// ([`Checker::origin_binder_at`]).
    fn checked_fact(
        &self,
        name: &str,
        is_origin: impl Fn(&[mojito_ast::ast::TypeParam], usize) -> bool,
    ) -> Option<mojito_dialect::declaration::ParameterizedAssociatedType> {
        use mojito_dialect::declaration::AssociatedParameter;

        let MemberTemplate::Type {
            declared, template, ..
        } = &self.template
        else {
            return None;
        };
        let is_value = |param: &mojito_ast::ast::TypeParam| {
            type_resolution::is_value_parameter(param)
                || declared.decls().iter().any(|decl| {
                    matches!(decl, ParamDecl::Value { name, variadic: false, .. } if *name == param.name)
                })
        };
        let params = self
            .params
            .iter()
            .enumerate()
            .map(|(index, param)| {
                if is_origin(&self.params, index) {
                    AssociatedParameter::Origin(mojito_types::origin::OriginParamId(
                        (self.param_base + index) as u32,
                    ))
                } else if is_value(param) {
                    AssociatedParameter::Value(member_binder(
                        &self.binder_owner,
                        index,
                        &param.name,
                    ))
                } else {
                    AssociatedParameter::Type(member_binder(&self.binder_owner, index, &param.name))
                }
            })
            .collect();
        Some(mojito_dialect::declaration::ParameterizedAssociatedType {
            name: name.to_string(),
            params,
            template: template.ty().clone(),
        })
    }

    /// The member's generator ([`Self::generator_view`]) as the checked
    /// declaration fact names it, which the elaborator answers a read
    /// through a bound or a still-symbolic generator from (`T.get[0]`,
    /// `g[1]` over `comptime g = S[*Ts].B`); the check answers a read
    /// through a closed struct itself.
    fn checked_value_fact(
        &self,
        name: &str,
    ) -> mojito_dialect::declaration::ParameterizedAssociatedValue {
        let (decls, body) = self.generator_view();
        mojito_dialect::declaration::ParameterizedAssociatedValue {
            name: name.to_string(),
            params: decls.to_vec(),
            body,
        }
    }
}

/// The checked signature of a trait: required methods plus associated
/// compile-time facts. A method requirement's signature may mention
/// the trait's abstract `Self` (the conforming type).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct TraitInfo {
    refines: Vec<String>,
    /// The symbol path of the module declaring the trait
    /// (`std.builtin.comparable`), which orders a composition's traits as
    /// upstream's `sortAndDeduplicateTraitSymbols` does. An installed
    /// trait's is the package directory's.
    #[serde(skip)]
    module: Vec<String>,
    #[serde(serialize_with = "interface::sorted")]
    methods: HashMap<String, Vec<MethodSig>>,
    #[serde(serialize_with = "interface::sorted")]
    comptime_members: HashMap<String, CtMemberReq>,
    /// Per-member declaration constraints, one entry per trailing `where`
    /// clause on the requirement.
    #[serde(serialize_with = "interface::sorted")]
    comptime_constraints: HashMap<String, Vec<GenericConstraint>>,
    /// The trait's own defaulted `comptime` requirements, in declaration
    /// order, each as the member a conformer that omits it declares.
    comptime_defaults: Vec<StructComptime>,
    /// The trait's own defaults, in declaration order; a refinement's are
    /// its parent's. Each names its requirement row in [`Self::methods`].
    defaults: Vec<trait_defaults::DefaultShape>,
    /// The trait's own requirements, in declaration order, each beside its
    /// spelled arity and its signature's index among [`Self::methods`]'
    /// overloads of its name, which merge its parents'. Its lowered
    /// declaration carries them, so a residue does not.
    #[serde(skip)]
    requirements: Vec<(String, usize, usize)>,
}

/// A concrete method candidate after receiver-type substitution and argument
/// scoring. Named fields keep overload resolution readable as it evolves.
/// One body's transfer-effect accumulation frame: the callable's key and
/// its ordered parameter owners, so accepted outliving stores abstract to
/// signature-relative effects.
struct TransferFrame {
    callable: String,
    param_owners: Vec<mojito_types::origin::OwnerId>,
    /// Whether each parameter's convention borrows caller storage
    /// (`mut`/`ref`) rather than owning a moved value.
    param_borrowed: Vec<bool>,
    self_owner: Option<mojito_types::origin::OwnerId>,
    /// Compile-time callable value parameters (decl names) in scope in this
    /// body — call-through recording keys on them.
    value_callables: Vec<String>,
    effects: Vec<mojito_dialect::declaration::TransferEffect>,
    /// Every effect recorded on this frame, in order, with the stored type
    /// of each latent one: an outward store of a symbolic value that may
    /// carry a loan once instantiated. A latent effect is not published; it
    /// is kept for an instance derived from this body, whose own check would
    /// record it at a loan-carrying argument.
    recorded: Vec<(mojito_dialect::declaration::TransferEffect, Option<Ty>)>,
    /// A latent store whose origin would escape: an instance at a
    /// loan-carrying argument rejects the store, so the body's facts are not
    /// captured for one to be derived from.
    latent_escapes: bool,
    call_throughs: Vec<mojito_dialect::declaration::CallThroughEffect>,
}

impl TransferFrame {
    /// Record `effect`, published unless `latent` names the stored type
    /// that makes it latent. An effect already recorded keeps its place in
    /// the order, and a latent one recorded again for real is published.
    fn record(&mut self, effect: mojito_dialect::declaration::TransferEffect, latent: Option<Ty>) {
        let published = latent.is_none();
        if let Some((_, kept_latent)) = self.recorded.iter_mut().find(|(kept, _)| *kept == effect) {
            if published && kept_latent.take().is_some() {
                self.effects.push(effect);
            }
            return;
        }
        if published {
            self.effects.push(effect.clone());
        }
        self.recorded.push((effect, latent));
    }
}

struct MethodCallResolution {
    conversion_score: usize,
    /// How many arguments with a lane the signature binds to a bare type
    /// parameter; see `select_method_overload`.
    simd_erasures: usize,
    slots: Vec<ArgSlot>,
    positional_overflow: Vec<usize>,
    keyword_overflow: Vec<usize>,
    variadic_element: Option<AstType>,
    /// The positional collector's declared convention.
    variadic_convention: Option<ArgConvention>,
    /// The positional collector's parameter name.
    variadic_name: Option<String>,
    keyword_element: Option<AstType>,
    conventions: Vec<Option<ArgConvention>>,
    self_convention: Option<ArgConvention>,
    return_type: AstType,
    result_adapter: Option<mojito_dialect::value::CheckedResultAdapter>,
    raises: bool,
    error: Option<AstType>,
    mutates_receiver: bool,
    consumes_receiver: bool,
    lowered_name: Option<String>,
    /// The signature's `ref` types, with the origins the call bound put in
    /// them.
    references: origins::CallReferences,
    param_types: Vec<AstType>,
    /// See [`MethodSig::declared`].
    param_decls: TableParams,
    /// The method's own resolved compile-time arguments, in declaration
    /// order, when the selected signature declares any.
    instantiation: Option<Vec<PayloadTyArg>>,
    /// [`Self::instantiation`] over the whole declared list, origins in
    /// place ([`Checker::declared_call_arguments`]).
    declared_instantiation: Option<Vec<PayloadTyArg>>,
    /// The selected signature's runtime parameter names, in declaration order.
    parameter_names: Vec<String>,
    /// See [`MethodSig::view_return_interior`].
    view_return_interior: Vec<String>,
    /// See [`MethodSig::view_return`].
    view_return: Vec<ViewReturnOrigin>,
    /// The selected struct member's declared result type, with the struct's
    /// and the method's parameters abstract; `None` when the result has no
    /// separate declaration. Loans the result carries only through a type
    /// argument (`List[RefBox[o]].pop()`) are not a view of the receiver.
    declared_return: Option<AstType>,
    /// The selected signature's declared parameter types, with type
    /// parameters abstract: the origins a parameter *names*, whose slots fix
    /// their own mutability for the argument exclusivity rule.
    declared_params: Vec<AstType>,
    /// See [`MethodSig::accesses`]; the callee's origin binders are bound
    /// as the call binds them.
    accesses: mojito_types::origin::AccessContract,
    /// What each of the call's bracket arguments bound to.
    bracket_attributes: DeclaredAttributes,
    /// See [`mojito_checked::checked::CheckedCallContract::refined_bound`].
    refined_bound: Option<Vec<String>>,
}

impl MethodCallResolution {
    /// The positions the positional collector gathers and whether it owns
    /// them.
    fn gathered_arguments(&self) -> Gathered<'_> {
        Gathered::of_convention(self.variadic_convention, &self.positional_overflow)
    }

    /// The arguments `args` and `kwargs` a call of `method` that resolved so
    /// passes.
    fn arguments<'c>(
        &'c self,
        method: &'c str,
        args: &'c [Expr],
        kwargs: &'c [mojito_ast::ast::KwArg],
    ) -> origins::CallArguments<'c> {
        origins::CallArguments {
            slots: &self.slots,
            conventions: &self.conventions,
            names: &self.parameter_names,
            callee: method,
            overflow: &self.positional_overflow,
            args,
            kwargs,
        }
    }

    /// [`Self::declared_instantiation`], else [`Self::instantiation`].
    fn whole_instantiation(&self) -> Option<&[PayloadTyArg]> {
        self.declared_instantiation
            .as_deref()
            .or(self.instantiation.as_deref())
    }
}

/// One origin slot of a view return (`-> P[origin_of(xs)]`,
/// `-> C.IteratorType[origin_of(items)]`): the slot and the contract its
/// argument lowers to, whose mutability is the callee's own capability over
/// that place (`mut xs` writes, a read parameter or receiver does not). A
/// call site substitutes its actual places to learn what the result's
/// pointer fields designate.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct ViewReturnOrigin {
    slot: ViewReturnSlot,
    sig: mojito_types::origin::RefSig,
}

/// Where a [`ViewReturnOrigin`]'s origin lands in the result.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum ViewReturnSlot {
    /// A struct's origin binder: the returned struct's own
    /// (`-> P[origin_of(xs)]`, an empty path), or one nested in its type
    /// arguments (`-> List[P[origin_of(xs)]]`), as upstream substitutes the
    /// callee's argument origins throughout its result type.
    Struct(ResultOriginSlot),
    /// The returned associated application's explicit argument at this
    /// position (`-> C.IteratorType[origin_of(items)]`), bound before the
    /// member resolves, as upstream substitutes the callee's own origin
    /// binder into the member's parameter list.
    Member(usize),
}

/// The initializer's own list an explicit `T.__init__[ks](…)` spells, with
/// the flag a construction sets once it binds the list.
type SpelledInitializerArgs = (
    Vec<mojito_ast::ast::ParamArg>,
    std::rc::Rc<std::cell::Cell<bool>>,
);

/// A struct origin binder's place in a result type: the type-parameter
/// positions (indices into each enclosing struct's declared parameters) that
/// lead from the result to the struct declaring `slot`, empty for the
/// result's own binder.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct ResultOriginSlot {
    path: Vec<usize>,
    slot: mojito_types::origin::OriginParamId,
}

/// One resolved origin slot of a view-returning call's result: the slot, the
/// concrete origin it binds at this call, and the callee's capability over
/// that place when its contract fixes one (`None` stays the caller's place
/// judgment).
type CallResultOrigin = (ResultOriginSlot, OriginKey, Option<OriginMutSlot>);

/// How strictly a storage annotation must bind explicit origin slots.
///
/// `Full`: bare origin-slotted generics and partial applications both reject
/// (struct fields, uninitialized locals). `AllowBare`: a bare generic may
/// infer wholly from the binding's initializer, but a partial application
/// still cannot omit an origin slot (initialized locals — both halves
/// probe-attested against the pinned upstream). `Off`: ordinary resolution.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StorageStrictness {
    Off,
    AllowBare,
    Full,
}

/// One overload candidate's rank is a single lexicographic word, most
/// significant term first, as the pinned Mojo orders them:
///
/// ```text
/// bits 34+   conversions            CONVERSION_UNIT units
/// bits 28-33 literal materializations  LITERAL_DEFAULT_RANK
/// bit  27    variadic use           VARIADIC_RANK
/// bit  26    empty collector        EMPTY_COLLECTOR_RANK   (variadic only)
/// bits 21-25 copies into `var`      COPY_RANK              (every candidate)
/// bits 18-20 `ref` parameters       REF_RANK               (fixed arity only)
/// bits 10-17 signature length       SIGNATURE_LENGTH_RANK
/// bits 0-9   ArgumentBinding's low word and the generic bit
/// ```
const LITERAL_DEFAULT_RANK: usize = 1 << 28;

/// The units of a candidate's conversion cost, ranked from
/// `LITERAL_DEFAULT_RANK` up: an argument converting to its parameter costs
/// one whole `CONVERSION_UNIT`, and a literal materialized at its default
/// type (an `IntLiteral` bound to an `Int`) costs one unit, so it decides
/// only between candidates that convert alike, as an exact `IntLiteral`
/// parameter beside an `Int` one. Six bits: a candidate materializing more
/// literals than that ties with one converting once more.
const CONVERSION_UNIT: usize = 1 << 6;

const VARIADIC_RANK: usize = 1 << 27;

const EMPTY_COLLECTOR_RANK: usize = 1 << 26;

/// Five bits: a candidate copying more than `COPIES_MAX` arguments ties with
/// one copying that many, which loses an ordering rather than inverting it.
const COPY_RANK: usize = 1 << 21;

/// Three bits: each argument a fixed-arity candidate's `ref` parameter binds,
/// below a copy and above the signature length, as the pin ranks `f[T](x: T)`
/// over `f(ref x: Int)`.
const REF_RANK: usize = 1 << 18;

/// Eight bits, above the low word `ArgumentBinding::rank` and the generic bit
/// own.
const SIGNATURE_LENGTH_RANK: usize = 1 << 10;

/// Source-level arguments attached to a method invocation. Keeping the runtime
/// and compile-time argument lists together prevents the two method-resolution
/// paths from slowly acquiring different call-shape parameters.
#[derive(Clone, Copy)]
struct MethodCallArguments<'a> {
    param_args: &'a [mojito_ast::ast::ParamArg],
    args: &'a [Expr],
    kwargs: &'a [mojito_ast::ast::KwArg],
    parameterized_syntax: bool,
    /// The caller separately records a more precise projected write, so a
    /// `mut self` call must not also invalidate every receiver interior.
    preserves_receiver_interiors: bool,
}

impl<'a> MethodCallArguments<'a> {
    const fn ordinary(args: &'a [Expr], kwargs: &'a [mojito_ast::ast::KwArg]) -> Self {
        Self {
            param_args: &[],
            args,
            kwargs,
            parameterized_syntax: false,
            preserves_receiver_interiors: false,
        }
    }

    const fn interior_preserving(args: &'a [Expr], kwargs: &'a [mojito_ast::ast::KwArg]) -> Self {
        Self {
            preserves_receiver_interiors: true,
            ..Self::ordinary(args, kwargs)
        }
    }

    const fn parameterized(
        param_args: &'a [mojito_ast::ast::ParamArg],
        args: &'a [Expr],
        kwargs: &'a [mojito_ast::ast::KwArg],
    ) -> Self {
        Self {
            param_args,
            args,
            kwargs,
            parameterized_syntax: true,
            preserves_receiver_interiors: false,
        }
    }
}

/// What a body's `return`s are judged by when it returns a `ref`
/// ([`origins::CallReferences::body_result`]).
struct ReturnRefContract {
    /// The signature's `ref` result, its origin in the body's own places.
    result: RefType,
    /// The body's regular arguments, in order.
    parameters: Vec<mojito_types::origin::OwnerId>,
    receiver: Option<mojito_types::origin::OwnerId>,
}

impl ReturnRefContract {
    /// The one of a body returning `references`' result, its arguments bound
    /// at `parameters` and `receiver`. `None` for a body returning a value.
    fn of(
        ctx: &Context,
        references: &origins::CallReferences,
        parameters: Vec<mojito_types::origin::OwnerId>,
        receiver: Option<mojito_types::origin::OwnerId>,
    ) -> Option<Self> {
        Some(Self {
            result: references.body_result(ctx, &parameters, receiver)?,
            parameters,
            receiver,
        })
    }
}

#[derive(Clone)]
struct CapturePolicy {
    /// Scope index at which the nested function's own locals begin.
    base: usize,
    function_name: String,
    declaration: SourceSpan,
    entries: HashMap<String, mojito_ast::ast::CaptureKind>,
    default: Option<mojito_ast::ast::CaptureKind>,
    /// Whether this policy belongs to a lambda expression's hidden definition
    /// (selects the lambda wording for capture-convention diagnostics).
    lambda: bool,
}

impl CapturePolicy {
    /// How this policy captures `name`: its list entry, else the list's
    /// default.
    fn capture_kind(&self, name: &str) -> Option<mojito_ast::ast::CaptureKind> {
        self.entries.get(name).copied().or(self.default)
    }
}

/// Origin-specialization metadata for one declaration in an overload set.
/// Entries are registered in the same order as the overload set's candidates.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct CallableOriginSignature {
    /// See [`MethodSig::view_return`]; the free-function twin.
    view_return: Vec<ViewReturnOrigin>,
    /// The rejection of a use of an `@unavailable` declaration.
    unavailable: Option<String>,
    /// Per regular parameter, the type its default solves the binders that
    /// parameter's type names to, when it solves any
    /// ([`Checker::solved_default_parameter`]): a call leaving the argument
    /// out solves them from it, as from an argument of that type.
    default_solves: Vec<Option<TableType>>,
    /// See [`MethodSig::accesses`].
    accesses: mojito_types::origin::AccessContract,
}

impl CallableOriginSignature {
    /// [`Self::accesses`] with the origin binders a call's bracket and its
    /// arguments bound, in one step.
    fn bound_accesses(
        &self,
        seam: &Seam<'_>,
        bracket: &HashMap<mojito_types::origin::OriginParamId, OriginKey>,
        solved: Option<&origins::ConstructorOriginBindings>,
    ) -> Result<mojito_types::origin::AccessContract, TypeError> {
        origins::bind_access_contract(seam, &self.accesses, &|id| {
            (bracket.get(&id))
                .or_else(|| solved?.bound.origins.get(&id))
                .copied()
        })
    }
}

/// A struct header's conditional-conformance condition (`Copyable where
/// conforms_to(T, Copyable)`), compiled with the header's binders in scope.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
enum HeaderCondition {
    Compiled(GenericConstraint),
    /// A condition naming a trait or alias the module has not registered
    /// when the shell is, compiled once the module's traits and aliases
    /// are. A checked declaration holds none.
    Pending(Expr),
}

impl HeaderCondition {
    /// The compiled condition; a pending one has no verdict yet.
    fn compiled(&self) -> Result<&GenericConstraint, TypeError> {
        match self {
            Self::Compiled(constraint) => Ok(constraint),
            Self::Pending(_) => Err(TypeError::Unsupported(
                "a conformance condition read before the traits and aliases it names are \
                 declared"
                    .to_string(),
            )),
        }
    }
}

/// The source-level pieces of a struct declaration passed through checking.
struct StructDeclaration<'a> {
    module: &'a Option<String>,
    name: &'a str,
    type_params: &'a [mojito_ast::ast::TypeParam],
    conforms: &'a [Expr],
    callable_conformance: &'a Option<Expr>,
    conformance_conditions: &'a [(Expr, Expr)],
    conformance_opt_outs: &'a [mojito_common::token::Span],
    where_clauses: &'a [Expr],
    fields: &'a [mojito_ast::ast::Param],
    associated: &'a [StructComptime],
    methods: &'a [Method],
    fieldwise_init: bool,
    decorators: &'a [mojito_ast::ast::Decorator],
    /// The cases of an `enum`; `None` for a `struct`.
    enum_cases: Option<&'a [mojito_ast::ast::EnumCase]>,
}

/// A method's own parameters instantiated at one call.
struct MethodInstantiation {
    /// The parameter types, every own binder bound and solved.
    params: Vec<AstType>,
    variadic: Option<AstType>,
    kw_variadic: Option<AstType>,
    subst: SolvedTypes,
    /// The method's own type and value arguments.
    arguments: Vec<TyArg>,
    /// The method's whole declared list's arguments, origins in place
    /// ([`Checker::declared_call_arguments`]).
    declared: Vec<TyArg>,
    /// The value bindings the call substitutes into the method's types
    /// ([`Checker::call_values`]).
    values: origins::CallValues,
    /// What each of the call's bracket arguments bound to.
    attributes: DeclaredAttributes,
    /// The method's own origin binders, bound from the arguments' types.
    origin_bindings: Option<origins::ConstructorOriginBindings>,
    /// The method's own origin binders its bracket bound, by binder.
    bracket_origins: HashMap<mojito_types::origin::OriginParamId, OriginKey>,
    /// The method's own bare-`ref` binders, its receiver's `self_is_origin`
    /// among them ([`origins::implicit_ref_origins`]).
    implicit_origins: Vec<mojito_types::origin::OriginParamId>,
}

impl MethodInstantiation {
    /// The declared result with the method's bound origin binders
    /// substituted, those its bracket bound first, and an associated
    /// application's `origin_of(self)` over a bare `ref self` read as
    /// `origin_of` of the receiver's origin
    /// ([`origins::mark_implicit_origin_of`]).
    fn bound_result(&self, checker: &Checker, ty: AstType) -> AstType {
        let seam = &checker.seam;
        let mutability = |_, origin| checker.bound_origin_mutability(origin);
        let ty = origins::mark_implicit_origin_of(checker.ctx, ty, &self.implicit_origins);
        let ty = generics::bind_struct_origins(seam, ty, &self.bracket_origins, &mutability);
        match &self.origin_bindings {
            Some(bindings) => bindings.substitute_result(seam, ty, &mutability),
            None => ty,
        }
    }

    /// The `ref` types of `sig` with the origins its bracket bound
    /// (`t.first[origin_of(s)]()`), then those the call solved, put in them,
    /// and each value parameter their origins read bound to what the call
    /// bound it to, one of the struct's as its instance `receiver` does: the
    /// struct's declared list and the instance's arguments.
    ///
    /// # Errors
    ///
    /// What [`Seam`] refuses.
    fn references(
        &self,
        checker: &Checker,
        sig: &MethodSig,
        receiver: Option<(&[ParamDecl], &[TyArg])>,
    ) -> Result<origins::CallReferences, TypeError> {
        let mut operands = mojito_types::param_expr::ParamBindings::new();
        if let Some((decls, arguments)) = receiver {
            operands.bind_value_arguments(decls, arguments);
        }
        operands.bind_value_arguments(sig.declared.decls(), &self.declared);
        let bracket = |id| {
            let bound = self.bracket_origins.get(&id);
            Ok(bound.map(|origin| origins::OriginOperand {
                origin: *origin,
                mutability: None,
            }))
        };
        let open = |id| !self.bracket_origins.contains_key(&id);
        let seam = &checker.seam;
        let references =
            origins::CallReferences::of_method(seam, sig, &open, &bracket).and_then(|references| {
                match &self.origin_bindings {
                    Some(bindings) => {
                        references.binding(checker.ctx, &|id| Ok(bindings.operand(id, checker)))
                    }
                    None => Ok(references),
                }
            });
        Ok(held(references)?.with_operands(seam, &operands))
    }

    /// `contract`, the accesses the method declares, with the binders of
    /// `enclosing`, its struct at a receiver, and the method's own bound in
    /// one step: what the call bound an own binder to is the caller's,
    /// whose binder ids may coincide with the struct's.
    ///
    /// # Errors
    ///
    /// What [`Seam`] refuses.
    fn bound_accesses(
        &self,
        seam: &Seam<'_>,
        contract: &mojito_types::origin::AccessContract,
        enclosing: &origins::OriginBindings,
    ) -> Result<mojito_types::origin::AccessContract, TypeError> {
        origins::bind_access_contract(seam, contract, &|id| {
            let own = self.origin_bindings.as_ref();
            self.bracket_origins
                .get(&id)
                .or_else(|| own.and_then(|own| own.bound.origins.get(&id)))
                .or_else(|| enclosing.origins.get(&id))
                .copied()
        })
    }
}

struct MethodCallScore {
    rank: usize,
    simd_erasures: usize,
    slots: Vec<ArgSlot>,
    positional_overflow: Vec<usize>,
    keyword_overflow: Vec<usize>,
}

/// Interior-generation state immediately before applying one selected method
/// contract. Candidate scoring has already inferred the argument expressions at
/// this point, so subtracting this snapshot isolates callee effects from effects
/// which belong to evaluation of the source expression itself.
struct CallBoundarySnapshot {
    invalidations: HashMap<SourceSpan, Vec<mojito_checked::checked::InteriorInvalidation>>,
}

#[derive(Clone)]
struct ValueAdjustmentSnapshot {
    source: SourceSpan,
    overload_target: Option<String>,
    implicit_conversion: Option<Box<mojito_checked::checked::ImplicitConstruct>>,
    index_normalization: Option<String>,
    construction: Option<Box<mojito_checked::checked::CheckedConstruction>>,
    spelled: Option<mojito_checked::checked::CheckedNodeId>,
    decided: Option<Box<mojito_checked::checked::DecidedOp>>,
    reference_result: Option<mojito_types::origin::RefTy>,
}

/// One raise in a handling `try` body: the type it raises and where, as
/// upstream's `RaiseSite` names the raise terminator whose error slot
/// converts to the unified one.
struct RaiseSite {
    ty: AstType,
    at: RaiseSiteKind,
}

/// Where a [`RaiseSite`] raises, which decides how its error converts to
/// the `try`'s unified type.
enum RaiseSiteKind {
    /// A raising call, whose error region runs the recorded
    /// `raise_conversion`.
    Call(SourceSpan),
    /// The handler a `try` without `except` re-raises its body's unified
    /// error through, which runs the `raise_conversion` recorded at the
    /// statement.
    Reraise(SourceSpan),
    /// A `raise` statement's operand of type `source`, converted as an
    /// implicit conversion of the operand.
    Value { expr: Expr, source: AstType },
    /// A raising iteration or implicit conversion, which has no
    /// conversion seam: its type must be the unified one.
    Fixed,
}

impl RaiseSiteKind {
    /// Whether both sites are the call, or the re-raising `try`, at one
    /// span.
    fn same_call(&self, other: &Self) -> bool {
        matches!((self, other), (Self::Call(a), Self::Call(b)) | (Self::Reraise(a), Self::Reraise(b)) if a == b)
    }
}

/// The first declared binder of the generator `ty` a bare reference leaves
/// unbound, read off its whole declared list ([`ParamDecl::first_unbound`]).
fn first_unbound_parameter(seam: &Seam, ty: AstType) -> Option<(String, String)> {
    if !ty.isa::<GeneratorType>(seam.ctx()) {
        return None;
    }
    seam.ty(ty)
        .ok()?
        .generator_params()
        .and_then(mojito_types::types::ParamDecl::first_unbound)
}

mod places;

mod builtin_fold;

mod comptime_validation;

mod comptime_requests;
pub use comptime_requests::{
    Callee, CalleeOracle, applies_callable, computes_value, lifts_comptime_value,
};

mod reflection;

mod rebind;

mod generics;

mod declarations;

mod annotations;

mod calls;

mod builtins;

mod operators;

mod iteration;

mod type_resolution;
use type_resolution::{
    BoundMutability, BoundOrigin, BoundParameters, BracketOrigins, BracketUse, DeclaredAttributes,
    DependentValues, ExplicitTypes, T_PARAMS, bracket_attribute,
};

mod constraints;

mod scopes;

mod origins;

pub use mojito_symbol::symbol::callable_contract_target;
pub use mojito_types::types::callable_contract_ty;

mod traits;

mod decorators;

mod inference;

mod initializer_list;

mod template_string;

mod comptime_iteration;

mod indexing;

mod method_calls;

/// Count one body inference under `body_inference.template` for a generic
/// body and `body_inference.plain` otherwise, naming the body in the notes.
fn count_body_inference(generic: bool, name: impl FnOnce() -> String) {
    let counter = if generic {
        "body_inference.template"
    } else {
        "body_inference.plain"
    };
    timing::count(counter, 1);
    timing::note(counter, name);
}

mod call_inference;
mod ffi_calls;

mod clusters;
mod coverage;
mod destructure;
mod desugar;
mod patterns;
pub use patterns::irrefutable as irrefutable_pattern;
mod statements;
mod try_stmt;
mod with_stmt;

#[cfg(test)]
mod expr_builders;

#[cfg(test)]
mod dependent_callable_signature_tests {
    use super::*;

    fn indexed_callable(binder: &str, offset: i64) -> Ty {
        let context = ParamContext::shared();
        // Each contract owns its binder: alpha-equivalence must come from the
        // signature slots, not from two declarations sharing an identity.
        let reference = value_binder_expr(
            ParamId::new(&format!("$contract:{binder}"), 0),
            binder,
            MetaTy::value(Ty::int()),
        );
        let index = context
            .infix(
                InfixOp::Add,
                &reference,
                &context
                    .constant(CtValue::Int(offset))
                    .expect("an Int is a constant"),
            )
            .expect("Int + Int builds");
        Ty::func_generator(GenericFuncTy {
            decls: vec![ParamDecl::Value {
                id: ParamId::new(&format!("$contract:{binder}"), 0),
                name: binder.to_string(),
                ty: Ty::int(),
                default: None,
                callable_default: None,
                infer_only: false,
                keyword_only: false,
                variadic: false,
                constraints: Vec::new(),
            }],
            func: FuncTy {
                environment: mojito_types::origin::CallableEnvironment::Thin,
                params: vec![mojito_types::types::DependentType::resolve(
                    context
                        .select(vec![Ty::int(), Ty::bool()], &index)
                        .expect("an Int index selects"),
                )],
                names: vec!["element".to_string()],
                ret: Ty::none(),
                required: vec![true],
                variadic: None,
                variadic_convention: None,
                kw_variadic: None,
                positional_only: None,
                keyword_only: None,
                raises: false,
                error: None,
                conventions: vec![Some(ArgConvention::Var)],
                returns_reference: false,
                implicit_origins: 0,
                defaults: None,
            },
        })
    }

    fn same(a: &Ty, b: &Ty) -> bool {
        let ctx = mojito_dialect::registered_context();
        let [a, b] = [a, b].map(|ty| table_type(&ctx, ty.clone()).expect("the type imports"));
        same_callable_signature(&ctx, &a, &b)
    }

    fn callable_with_parameter_role(role: mojito_ast::ast::ParamKind) -> Ty {
        let mut callable = indexed_callable("index", 0);
        if role == mojito_ast::ast::ParamKind::Regular {
            return callable;
        }
        callable.update_callable(|func| {
            let FuncTy {
                params,
                names,
                required,
                variadic,
                kw_variadic,
                conventions,
                ..
            } = func;
            let parameter = params.pop().expect("one regular parameter");
            names.clear();
            required.clear();
            conventions.clear();
            if role == mojito_ast::ast::ParamKind::Variadic {
                *variadic = Some(parameter);
            } else {
                *kw_variadic = Some(parameter);
            }
        });
        callable
    }

    #[test]
    fn dependent_callable_binders_are_alpha_equivalent() {
        assert!(same(
            &indexed_callable("index", 0),
            &indexed_callable("i", 0),
        ));
        assert!(!same(
            &indexed_callable("index", 0),
            &indexed_callable("i", 1),
        ));
    }

    #[test]
    fn generic_parameter_roles_are_not_redeclaration_equivalent() {
        let regular = callable_with_parameter_role(mojito_ast::ast::ParamKind::Regular);
        let variadic = callable_with_parameter_role(mojito_ast::ast::ParamKind::Variadic);
        let kw_variadic = callable_with_parameter_role(mojito_ast::ast::ParamKind::KwVariadic);
        assert!(!same(&regular, &variadic));
        assert!(!same(&regular, &kw_variadic));
        assert!(!same(&variadic, &kw_variadic));
    }
}
