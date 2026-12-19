//! The elaborator: MIR monomorphization for every backend.
//!
//! This pass consumes only verified, drop-elaborated MIR and returns an owned
//! entry-rooted concrete graph, which the VM and the native backend both
//! consume. It never mutates the canonical MIR artifact.

#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use equiv::*;
use mojito_mir::mir::{
    Destroyed, Relocated, addressed_slots, callable_targets, destroyed_structs, dunder_method_call,
    nested_instructions, relocated_structs, retire_slots,
};
use mojito_types::symbol_ref::SymbolRef;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use spread::*;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::rc::Rc;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use substitute::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use symbolic::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use unify::*;

use availability::Availability;
use catalog::{Catalog, StructCatalog};
pub(in crate::native) use indirect::{KnownCallee, kept_indirect_call};
pub(in crate::native) use infer::CallReceiver;
use infer::{DroppedOperands, ReceiverCall};
#[cfg(feature = "dialect")]
pub(in crate::native) use method_call::{MethodCallSite, copies_builtin_receiver};
use mojito_checked::checked::CheckedConst;
use mojito_mir::mir::text::package::PackageBodies;
use mojito_mir::mir::{
    ConcreteMir, Const, LoweredMir, MirBlock, MirClosureCapture, MirDeclarations, MirFunction,
    MirFunctionDeclaration, MirInstr, MirOp, MirPlace, MirProgram, MirStructDeclaration, OpBuilder,
    Reg, Signature,
};
use mojito_native_core::layout::StructFieldIndex;
use mojito_native_core::target::NativeTarget;
use mojito_symbol::symbol::InstanceArg;
use mojito_types::ct::CtValue;
use mojito_types::param_expr::{
    CURRENT_TARGET_FUNCTION, LIST_LENGTH_FUNCTION, LayoutQuery, PackQuery, ParamBindings,
    ParamContext, ParamExpr, ParamKind, ParamRef,
};
use mojito_types::types::{
    ConstraintOperand, GenericConstraint, ParamDecl, SimdDtype, SimdWidth, Ty, TyArg, erase_origins,
};
use mojito_vm::backend::{Backend, ConcreteProgram};
#[cfg(feature = "dialect")]
pub(in crate::native) use seam::{
    Blocker, ByParts, CallFacts, Closed, Construction, DirectBinding, FragmentRequest,
    InitializerSite, NamedValue, StorageCopy, StorageDestroy, calls_operator_method,
};

/// A concrete program and the concrete identity of every requested public
/// entry.
#[derive(Debug, Clone)]
pub struct SpecializedProgram {
    pub program: ConcreteMir,
    pub entries: HashMap<String, String>,
    pub counts: ElaborationCounts,
    /// Every imported package function the elaboration looked up, in
    /// package order: the package bodies an artifact of the program carries
    /// beside its own, since an elaboration of that artifact looks up no
    /// others.
    pub imported: Vec<String>,
    /// The standard output the elaboration's compile-time applications
    /// wrote, in the order they ran: what upstream's interpreter prints
    /// while it elaborates, which a program's run shows before its own
    /// output and its native executable never prints.
    pub compile_time_output: String,
    /// The standard error the elaboration's compile-time applications
    /// wrote, which a program's run and build write to stderr.
    pub compile_time_stderr: String,
}

impl SpecializedProgram {
    /// Run `rewrite` over the concrete program, rooted at `exports` and
    /// every requested entry's instance, re-admit its result as concrete,
    /// and recount it: the seam a post-elaboration pipeline runs at, as
    /// upstream nests its per-function pipeline after
    /// `ElaborateGenerators`. `rewrite` returns the index of each body it
    /// changed, and only those are verified again; it may also remove a
    /// function no root reaches, as the call-graph pass erases what its
    /// walk left dead ([`ConcreteMir::rewrite_program`]).
    pub fn rewritten(
        self,
        exports: &[String],
        rewrite: impl FnOnce(&mut MirProgram, &[String]) -> Vec<usize>,
    ) -> Result<Self, MonoError> {
        let roots = self.roots(exports);
        let Self {
            program,
            entries,
            mut counts,
            imported,
            compile_time_output,
            compile_time_stderr,
        } = self;
        let program = program
            .rewrite_program(|program| rewrite(program, &roots))
            .map_err(|findings| MonoError {
                kind: MonoErrorKind::Unsupported,
                function: None,
                construct: format!(
                    "concrete MIR that does not verify after the post-elaboration pipeline: {}",
                    findings.join("; ")
                ),
            })?;
        counts.recount(&program);
        Ok(Self {
            program,
            entries,
            counts,
            imported,
            compile_time_output,
            compile_time_stderr,
        })
    }

    /// Refuse what LLVM translation rejects in the folded program
    /// ([`mojito_mir::mir::verify::llvm_translation_findings`]), the first
    /// finding of the first function holding one: the pin's verifier
    /// rejects it once its pipeline has folded every instance, so neither
    /// backend runs a call the pin cannot compile.
    pub fn translated(self) -> Result<Self, MonoError> {
        let finding = self.program.functions.iter().find_map(|(name, function)| {
            mojito_mir::mir::verify::llvm_translation_findings(
                function,
                self.program.declarations.signature(name),
            )
            .into_iter()
            .next()
            .map(|finding| (name.clone(), finding))
        });
        match finding {
            None => Ok(self),
            Some((function, construct)) => Err(MonoError {
                kind: MonoErrorKind::Instantiation,
                function: Some(function),
                construct,
            }),
        }
    }

    /// Run `eliminate`, a symbol pass that removes functions and
    /// declarations, those its roots do not reach or those identical to a
    /// function that stays, over the concrete program, rooted at `exports`
    /// and every requested entry's instance, and recount it: the seam
    /// upstream's `EliminateDuplicateFunctions` and `EliminateDeadSymbols`
    /// run at straight out of the elaborator, and `EliminateDeadSymbols`
    /// again after its post-elaboration pipeline ([`ConcreteMir::pruned`]).
    pub fn pruned(
        self,
        exports: &[String],
        eliminate: impl FnOnce(&mut MirProgram, &[String]),
    ) -> Result<Self, MonoError> {
        let roots = self.roots(exports);
        let Self {
            program,
            entries,
            mut counts,
            imported,
            compile_time_output,
            compile_time_stderr,
        } = self;
        let program = program
            .pruned(|program| eliminate(program, &roots))
            .map_err(|findings| MonoError {
                kind: MonoErrorKind::Unsupported,
                function: None,
                construct: format!(
                    "concrete MIR that does not verify after symbol elimination: {}",
                    findings.join("; ")
                ),
            })?;
        counts.recount(&program);
        Ok(Self {
            program,
            entries,
            counts,
            imported,
            compile_time_output,
            compile_time_stderr,
        })
    }

    /// `exports` and every requested entry's instance: the roots a symbol
    /// pass over the program keeps.
    fn roots(&self, exports: &[String]) -> Vec<String> {
        exports
            .iter()
            .chain(self.entries.values())
            .cloned()
            .collect()
    }
}

/// What the elaboration multiplied: each generator it reached and the
/// instances it made of it, and the size of the concrete output. These are
/// the elaborator's pass statistics; the driver reports them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ElaborationCounts {
    /// One row per reached generator, sorted by template name.
    pub generators: Vec<GeneratorCount>,
    /// Instructions in the whole concrete program.
    pub concrete_instructions: usize,
    /// Blocks in the whole concrete program.
    pub concrete_blocks: usize,
}

impl ElaborationCounts {
    /// The generator instances the elaboration made, over every generator.
    pub fn generator_instances(&self) -> usize {
        self.generators.iter().map(|row| row.instances).sum()
    }

    /// The instructions of the reached generators' template bodies, each
    /// counted once.
    pub fn generator_instructions(&self) -> usize {
        self.generators
            .iter()
            .map(|row| row.template_instructions)
            .sum()
    }

    /// The instructions of every generator instance in the concrete output.
    pub fn generator_instance_instructions(&self) -> usize {
        self.generators
            .iter()
            .map(|row| row.instance_instructions)
            .sum()
    }

    /// The blocks of the reached generators' template bodies, each counted
    /// once.
    pub fn generator_blocks(&self) -> usize {
        self.generators.iter().map(|row| row.template_blocks).sum()
    }

    /// The blocks of every generator instance in the concrete output.
    pub fn generator_instance_blocks(&self) -> usize {
        self.generators.iter().map(|row| row.instance_blocks).sum()
    }

    /// Recount the concrete instructions and blocks, every generator's
    /// instances' and the whole program's, over `program`, a rewrite of the
    /// elaboration's output. An instance the rewrite removed leaves its
    /// generator's row, and a generator left with none leaves the counts.
    /// Template sizes stay as the elaborator read them.
    pub fn recount(&mut self, program: &MirProgram) {
        let output: HashMap<&str, &MirFunction> = program
            .functions
            .iter()
            .map(|(name, function)| (name.as_str(), function))
            .collect();
        for row in &mut self.generators {
            row.instance_names
                .retain(|name| output.contains_key(name.as_str()));
            row.instances = row.instance_names.len();
        }
        self.generators.retain(|row| row.instances > 0);
        for row in &mut self.generators {
            let instances = || {
                row.instance_names
                    .iter()
                    .filter_map(|name| output.get(name.as_str()))
            };
            row.instance_instructions = instances().map(|f| f.instruction_count()).sum();
            row.instance_blocks = instances().map(|f| f.block_count()).sum();
        }
        let functions = || program.functions.iter().map(|(_, function)| function);
        self.concrete_instructions = functions().map(MirFunction::instruction_count).sum();
        self.concrete_blocks = functions().map(MirFunction::block_count).sum();
    }
}

/// One generator: a template the elaboration instantiated under a name of
/// its own (`twice` as `twice$mono$TInt`). A body instantiated under its
/// template's name is a plain function, emitted once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeneratorCount {
    pub template: String,
    pub instances: usize,
    /// Instructions of the template body, as the elaborator read it.
    pub template_instructions: usize,
    /// Instructions of its instances in the concrete output, summed.
    pub instance_instructions: usize,
    /// Blocks of the template body, as the elaborator read it.
    pub template_blocks: usize,
    /// Blocks of its instances in the concrete output, summed.
    pub instance_blocks: usize,
    /// Its instances' names in the concrete output.
    pub instance_names: Vec<String>,
}

/// A source-template-oriented specialization failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonoError {
    pub kind: MonoErrorKind,
    pub function: Option<String>,
    /// The construct the elaborator cannot instantiate, or the reason the
    /// instance fails.
    pub construct: String,
}

/// Whose failure a [`MonoError`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonoErrorKind {
    /// A construct the elaborator does not instantiate yet.
    Unsupported,
    /// An instance the program demands fails, as the pin's function
    /// instantiation does (`rebind input type 'String' does not match
    /// result type 'Int'`).
    Instantiation,
    /// A package body the elaboration materializes failed verification
    /// when its importer finished it.
    Verify,
    /// A package declaration the elaboration reached does not decode.
    Decode,
}

impl std::fmt::Display for MonoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let construct = &self.construct;
        // A clone without unused arguments is its source function, as the
        // pin's diagnostics name it.
        let function = self
            .function
            .as_deref()
            .map(mojito_symbol::symbol::removed_argument_generator);
        match (function, self.kind) {
            (Some(function), MonoErrorKind::Unsupported) => {
                write!(f, "in `{function}`: unsupported {construct}")
            }
            (None, MonoErrorKind::Unsupported) => write!(f, "unsupported {construct}"),
            (Some(function), MonoErrorKind::Instantiation) => write!(
                f,
                "function instantiation of `{function}` failed: {construct}"
            ),
            (None, MonoErrorKind::Instantiation) => {
                write!(f, "function instantiation failed: {construct}")
            }
            (Some(function), MonoErrorKind::Verify) => {
                write!(
                    f,
                    "package body `{function}` fails verification: {construct}"
                )
            }
            (None, MonoErrorKind::Verify) => {
                write!(f, "a package body fails verification: {construct}")
            }
            (Some(function), MonoErrorKind::Decode) => {
                write!(f, "in `{function}`: {construct}")
            }
            (None, MonoErrorKind::Decode) => write!(f, "{construct}"),
        }
    }
}

impl std::error::Error for MonoError {}

impl From<mojito_mir::mir::TypeConstructionError> for MonoError {
    fn from(error: mojito_mir::mir::TypeConstructionError) -> Self {
        Self {
            kind: MonoErrorKind::Unsupported,
            function: None,
            construct: error.to_string(),
        }
    }
}

/// Specialize the graph reachable from `entries` without modifying `program`.
///
/// `target` is the native target the elaboration answers layout queries
/// for; a program that asks none elaborates without one.
pub fn specialize(
    program: &MirProgram,
    entries: &[String],
    target: Option<&NativeTarget>,
) -> Result<SpecializedProgram, MonoError> {
    specialize_importing(program, None, entries, target)
}

/// [`specialize`] for a program that imports a compiled package: a callee
/// the program does not define is the package's, whose body is decoded the
/// first time the elaboration reaches it.
pub fn specialize_importing(
    program: &MirProgram,
    package: Option<&PackageBodies>,
    entries: &[String],
    target: Option<&NativeTarget>,
) -> Result<SpecializedProgram, MonoError> {
    on_elaborator_stack(|| {
        Specializer::new(program, target)
            .importing(package)
            .run(entries)
    })
}

/// Run `elaborate` once on the elaborator's own thread.
///
/// Its stack is deep enough to reach the instance budget: expanding
/// polymorphic recursion nests each instance's types one level deeper than
/// the last, and the type walks recurse on that nesting. The run reads the
/// caller's compile-time defines, and the timing spans it records join the
/// caller's report, nested under the span the caller waits in; on a host
/// that spawns no thread it runs on the caller's, and a panic in it resumes
/// in the caller.
pub fn on_elaborator_stack<R: Send>(mut elaborate: impl FnMut() -> R + Send) -> R {
    let defines = mojito_types::param_expr::fold::compile_time_defines();
    let mut run =
        || mojito_types::param_expr::fold::with_compile_time_defines(&defines, &mut elaborate);
    let spawned = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("elaborator".to_string())
            .stack_size(ELABORATOR_STACK_BYTES)
            .spawn_scoped(scope, || {
                (run(), mojito_common::timing::take_thread_events())
            })
            .ok()
            .map(|elaborator| {
                let (result, events) = elaborator
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
                mojito_common::timing::append_thread_events(events);
                result
            })
    });
    spawned.unwrap_or_else(run)
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub(in crate::native) struct InstanceKey {
    template: String,
    arguments: Vec<InstanceArg>,
    /// The concrete owner instance of a generic struct's method (for example
    /// `List$mono$TInt` for `List.grow`). Methods carry their owner's identity
    /// here rather than in `arguments`, which hold only the method's own
    /// generic parameters.
    owner: Option<String>,
    /// Whether the instance is of the generator a direct call names, with
    /// its template's unused arguments ([`MirFunction::removed_args`])
    /// removed: upstream's `_REMOVED_ARG` clone. Every other use of such a
    /// template instantiates the full generator, keyed by every parameter.
    reduced: bool,
}

#[derive(Clone, Default)]
pub(in crate::native) struct Bindings {
    /// Each type binder's solution, keyed by the binder's identity: two
    /// binders sharing a spelling are two entries.
    types: HashMap<ParamRef, Ty>,
    /// Each value binder's attribute, keyed by identity as `types` is: a
    /// constant (an elaborated one, [`ParamContext::elaborated_constant`])
    /// or a closed application keyed unevaluated.
    values: HashMap<ParamRef, ParamExpr>,
    /// When materializing a generic struct's method: the owner's template name
    /// and its concrete instance type, the receiver's `Self` at the call's
    /// bindings, which keys the instance on its owner.
    self_instance: Option<(String, Ty)>,
    /// Each source struct's parameters, unparameterized associated types,
    /// and fields. Substitution renames a concrete application of a generic
    /// template to its instance symbol, and solves `C.Element` from them
    /// once `C` is bound to an instance, and a reflection query reads the
    /// fields.
    structs: Rc<StructCatalog>,
    /// What answers a layout application (`size_of[T]()`) or the current
    /// target a type of the instance carries: the target, and the struct
    /// declarations known when the layout is asked. `None` where neither is
    /// answered.
    layout: Option<Rc<LayoutOracle>>,
    /// What answers the application of a lowered function a type or a
    /// parameter argument of the instance carries (`SIMD[dt, L[0]]` over a
    /// local display binding). `None` where no application is answered.
    applications: Option<Rc<Applications>>,
    /// The parameters the instance's identity does not hold: those its
    /// generator removed, which stay bound for the forwarded arguments that
    /// still evaluate them, and those an erased struct instance's
    /// `_REMOVED_ARG` arguments leave unbound. A struct argument that
    /// mentions one is erased ([`CtValue::RemovedArg`]), as upstream's
    /// generator spells it, so one instance takes every struct agreeing on
    /// the kept arguments.
    removed: Vec<ParamRef>,
    /// Whether a direct call demands the instance, which takes the reduced
    /// generator when its template removed an argument
    /// ([`InstanceKey::reduced`]).
    reduced: bool,
}

impl Bindings {
    /// Erase every origin the bound types carry, as upstream binds a type
    /// parameter to a type whose origins read `origin={ }`. The instance key
    /// names these erased types, so a binding keeps none of the origins of
    /// whichever caller first demanded the instance: those name the caller's
    /// own binders and places, which mean nothing in the callee. The
    /// instance's own origin binders are not bindings and stay symbolic, as
    /// upstream keeps an instance's origin parameters unspecialized. A bound
    /// `Pointer` keeps the closed mutability its origin carries, its `mut`
    /// parameter, so `T = Pointer[mut=True, …]` and `T = Pointer[mut=False,
    /// …]` key two instances.
    fn erase_origins(&mut self) {
        self.types
            .values_mut()
            .chain(self.self_instance.iter_mut().map(|(_, ty)| ty))
            .for_each(|ty| *ty = erase_origins(ty));
        self.values.values_mut().for_each(|binding| {
            if let Some(erased) = binding
                .as_constant()
                .and_then(|_| expr_binding(&binding.erase_origins()))
            {
                *binding = erased;
            }
        });
    }

    /// Bind the value binder `binder` to the elaborated value `value`
    /// ([`value_binding`]). An elaborated-symbolic value binds nothing, so
    /// a read of the binder fails as unresolved.
    fn bind_constant(&mut self, binder: ParamRef, value: CtValue) {
        if let Some(binding) = value_binding(value) {
            self.values.insert(binder, binding);
        }
    }
}

/// The operand of a direct call that binds its callee's owner as a
/// receiver ([`Specializer::direct_receiver`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::native) enum DirectReceiver {
    /// The call's result slot, or its destination when it passes none: a
    /// constructor's `out self`.
    Out,
    /// The call's first argument: a method's receiver.
    FirstArgument,
}

pub(in crate::native) struct Specializer<'a> {
    source: &'a MirProgram,
    /// The target every layout query is answered for.
    target: Option<&'a NativeTarget>,
    functions: bodies::Bodies<'a>,
    declarations: Catalog<'a, MirFunctionDeclaration>,
    structs: Catalog<'a, MirStructDeclaration>,
    struct_catalog: Rc<StructCatalog>,
    queue: VecDeque<(InstanceKey, Bindings)>,
    instances: Vec<(InstanceKey, String)>,
    /// Each demanded key's position in `instances`.
    instance_index: HashMap<InstanceKey, usize>,
    /// Each instance's position in `instances`, by its name.
    instance_names: HashMap<String, usize>,
    /// The instances each instance's materialization demanded, by its
    /// position in `instances`: the edges a compile-time demand follows to
    /// the fragment it runs.
    references: Vec<Vec<String>>,
    /// The references of each materialization under way, innermost last.
    reference_frames: Vec<Vec<String>>,
    /// The positions in `instances` of each struct instance's lifecycle
    /// members, by the struct's name: what a value of the struct runs
    /// without a call naming it.
    lifecycle_instances: HashMap<String, Vec<usize>>,
    /// The state of each instance, by its position in `instances`.
    states: Vec<InstanceState>,
    /// The instances a compile-time evaluation is waiting on, outermost
    /// first: a demand on one of them is a cycle in the parameter domain.
    demand_stack: Vec<String>,
    /// Every compile-time application evaluated so far, by instance name
    /// and then by the values of its runtime arguments: the same
    /// application under the same bindings runs once.
    evaluations: HashMap<String, HashMap<Vec<CtValue>, CtValue>>,
    /// The prepared fragment each demanded instance runs in, by its name.
    fragments: HashMap<String, Rc<ConcreteProgram>>,
    /// The key of the fragment the elaborator loaded last, which the
    /// demand that asked for it runs whatever structs it declares.
    #[cfg(feature = "dialect")]
    recorded_fragment: Option<String>,
    /// The types each instance the elaborator built holds, its signature's
    /// first, by its name: where a fragment finds the lifecycle members
    /// its values run, as `mono` reads them off a materialized body.
    instance_types: HashMap<String, Vec<Ty>>,
    /// The applications the instances' types and parameter arguments carry
    /// ([`Bindings::applications`]).
    applications: Rc<Applications>,
    /// The compile-time execution steps left to this compilation.
    fuel: usize,
    /// The executor of compile-time applications, as upstream's elaborator
    /// owns its interpreter: the engine the compilation's backend selects
    /// ([`Backend::compile_time`]).
    vm: Backend,
    /// The struct types [`Specializer::discover_structs`] has walked: a type
    /// met again in a later body has nothing left to discover.
    discovered_types: HashSet<Ty>,
    output_functions: Vec<(String, MirFunction)>,
    /// Each output function's position in `output_functions`, by name.
    output_positions: HashMap<String, usize>,
    output_function_decls: Vec<MirFunctionDeclaration>,
    /// Each output function declaration's position in
    /// `output_function_decls`, by name, until the finished program sorts
    /// them.
    output_decl_positions: HashMap<String, usize>,
    output_structs: Vec<MirStructDeclaration>,
    /// Each output struct's position in `output_structs`, by name.
    output_struct_positions: HashMap<String, usize>,
    /// The member instances demanded of a struct not yet declared, by its
    /// name, each with its key: [`Specializer::declare_output_struct`] puts
    /// them into its member table.
    pending_struct_members: HashMap<String, Vec<(String, String)>>,
    /// The member table key each template answered [`Specializer::table_key`]
    /// with, by the template.
    table_keys: HashMap<String, Option<String>>,
    /// The field types a layout query reads: each output struct as it is
    /// declared, and each non-generic source struct a query reaches, when
    /// one first does. Every [`LayoutOracle`] shares it, so building one
    /// copies nothing.
    layout_structs: Rc<RefCell<StructFieldIndex>>,
    /// Each concrete type's conformance to a trait, as decided with no
    /// conformance under way: the answer depends on nothing else, so a
    /// nested type's conformance reads its level below's.
    conformance_answers: RefCell<HashMap<(Ty, String), Option<bool>>>,
    constant_values: HashMap<u32, CtValue>,
    callable_targets: HashMap<u32, (SymbolRef, bool)>,
    /// The environment of each lifted body closed over in the function being
    /// specialized (see [`equiv::function_closure_captures`]).
    closure_captures: HashMap<String, Vec<MirClosureCapture>>,
    /// The bindings of the instance being specialized: an erased body
    /// forwarding its own binder as a callee's type argument
    /// (`hash[Self.H](key)`), or building a value argument from its own
    /// value binders (`successor[n, 1 + n]()`), resolves them here.
    enclosing: Bindings,
    /// The parameter constants an unrolled iteration of the function being
    /// specialized could not compute, by destination register: each fails
    /// the instantiation once the instance is found to reach it.
    unreached_failures: HashMap<u32, MonoError>,
    /// Whether the body being specialized is lowered MIR
    /// ([`MirFunction::is_lowered_only`]): what the elaborator adds to it
    /// is lowered ops, a value it spills lying in a `pop.stack_allocation`
    /// of its own and a reference read a `pop.load`.
    lowered_body: bool,
    /// Each generic nested body referenced as a value under an enclosing
    /// instance or an unrolled region copy, under its generator's name: the
    /// template and the enclosing bindings, which a call binding the body's
    /// own parameters extends.
    nested_generators: HashMap<String, (String, Bindings)>,
    /// Who builds the instances a compile-time application's fragment
    /// runs ([`seam::Builder`]).
    #[cfg(feature = "dialect")]
    builder: seam::Builder,
    /// The first blocker met while the elaborator over the dialects builds
    /// a fragment's instances (the seam's `closing`): kept here, so a
    /// caller that swallows the error it raised cannot turn it into a
    /// value.
    #[cfg(feature = "dialect")]
    blocked: Option<seam::Blocker>,
    /// The struct discovery a blocker stopped, by the name of the instance
    /// the elaborator was declaring: the work its retry resumes
    /// ([`Specializer::discover_struct_stack`]).
    #[cfg(feature = "dialect")]
    discoveries: HashMap<String, DiscoveryWork>,
    /// The units of fuel the unrolls have spent, which a `comptime for`'s
    /// trip a blocker stopped gives back before it is stepped again
    /// ([`Specializer::comptime_for_iterators`]).
    #[cfg(feature = "dialect")]
    unroll_spent: usize,
}

/// The work a struct discovery has left: each type beside whether a value
/// of it is held, the last first ([`Specializer::discover_struct_stack`]).
type DiscoveryWork = Vec<(Ty, bool)>;

/// The most instances one elaboration demands. It is the elaborator's only
/// bound — there is no instantiation-depth limit, as upstream — and it stops
/// expanding polymorphic recursion (`f[W[T]]` calling `f[W[W[T]]]`), which
/// would otherwise never terminate.
const INSTANCE_BUDGET: usize = 4096;

/// Where an instance stands on the worklist.
///
/// A reference edge (a call in a body) enqueues and never waits, so
/// recursion through references is valid; a demand edge (a compile-time
/// application the elaborator must evaluate now) materializes the instance
/// at once, and a demand on an `Active` instance is upstream's "function
/// instantiation in parameter domain that recursively requires itself".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InstanceState {
    Pending,
    Active,
    Completed,
    Failed,
}

/// The per-function scratch state `materialize` overwrites, saved around a
/// nested materialization a compile-time demand performs.
#[derive(Default)]
struct FunctionFrame {
    constant_values: HashMap<u32, CtValue>,
    callable_targets: HashMap<u32, (SymbolRef, bool)>,
    closure_captures: HashMap<String, Vec<MirClosureCapture>>,
    enclosing: Bindings,
}

/// The elaborator thread's stack: enough for the type walks at the nesting
/// depth the instance budget admits. Untouched pages are never committed.
const ELABORATOR_STACK_BYTES: usize = 256 << 20;

/// The attribute a value binder takes of the elaborated value `value`: its
/// constant, a function symbol over a closed application unevaluated
/// included ([`ParamContext::elaborated_constant`]). `None` for a value
/// still symbolic after elaboration.
fn value_binding(value: CtValue) -> Option<ParamExpr> {
    ParamContext::detached().elaborated_constant(value).ok()
}

/// The attribute a value binder takes of the value argument `argument`
/// ([`expr_binding`]). `None` for a type or origin argument.
fn argument_binding(argument: &TyArg) -> Option<ParamExpr> {
    argument.as_expr().and_then(expr_binding)
}

/// The attribute a value binder takes of the parameter expression `expr`
/// an argument holds: a residual itself, a closed value or placeholder its
/// [`typed_value_binding`] at the argument's declared type.
fn expr_binding(expr: &ParamExpr) -> Option<ParamExpr> {
    match expr.as_constant() {
        None => Some(expr.clone()),
        Some(value) => typed_value_binding(value.clone(), expr.meta()),
    }
}

/// The [`value_binding`] of `value` at the declared type `meta` when that
/// type is closed, as upstream binds a parameter to the typed attribute
/// itself (`Writable : type_of(AnyType)`).
fn typed_value_binding(
    value: CtValue,
    meta: &mojito_types::param_expr::MetaTy,
) -> Option<ParamExpr> {
    if meta.is_symbolic() || matches!(value, CtValue::Type(_)) {
        return value_binding(value);
    }
    ParamContext::detached()
        .elaborated_constant_typed(value, meta.clone())
        .ok()
}

/// Whether `binding` is a removed argument's placeholder
/// ([`CtValue::RemovedArg`]).
fn is_removed_binding(binding: &ParamExpr) -> bool {
    binding.as_constant() == Some(&CtValue::RemovedArg)
}

/// The compile-time applications of lowered functions the elaboration's
/// substitutions have met at constant arguments, each keyed by its function
/// and arguments: the values demanded so far, and the applications a
/// substitution met with no value yet, which the specializer demands before
/// it substitutes again ([`Specializer::answer_pending`]).
#[derive(Default)]
struct Applications {
    /// The program's own lowered functions.
    declared: HashSet<String>,
    /// The package whose functions are lowered too.
    imported: Option<mojito_mir::mir::link::ImportedDeclarations>,
    answered: RefCell<HashMap<(String, Vec<ParamExpr>), CtValue>>,
    pending: RefCell<Vec<(String, Vec<ParamExpr>)>>,
}

impl Applications {
    /// The value of `function` applied to `args`, recording the application
    /// as pending when it is a lowered function's at constant arguments
    /// that nothing has run yet.
    fn answer(&self, function: &str, args: &[ParamExpr]) -> Option<CtValue> {
        if !self.lowers(function) || args.iter().any(|arg| arg.as_constant().is_none()) {
            return None;
        }
        let key = (function.to_string(), args.to_vec());
        let answer = self.answered.borrow().get(&key).cloned();
        if answer.is_none() {
            let mut pending = self.pending.borrow_mut();
            if !pending.contains(&key) {
                pending.push(key);
            }
        }
        answer
    }

    /// Whether `function` is one the elaboration lowers and runs.
    fn lowers(&self, function: &str) -> bool {
        self.declared.contains(function)
            || self
                .imported
                .as_ref()
                .is_some_and(|imported| imported.package().contains_function(function))
    }
}

/// The layout answers available to one instance's substitution.
struct LayoutOracle {
    target: NativeTarget,
    structs: Rc<RefCell<StructFieldIndex>>,
    /// The source structs a layout reaches, joined to `structs` when one
    /// is first asked.
    catalog: Rc<StructCatalog>,
}

impl LayoutOracle {
    /// `query`'s answer for the concrete `ty` under `target`, or the layout
    /// error naming why not.
    fn answer(&self, query: LayoutQuery, ty: &Ty, target: &CtValue) -> Result<i64, MonoError> {
        layout_query_answer(
            &self.target,
            &self.catalog,
            &self.structs,
            query,
            ty,
            target,
        )
    }
}

/// `query`'s answer for the concrete `ty` laid out for `native` over the
/// structs `catalog` fills into `structs`, under the `!kgen.target`
/// `target`. A generic struct instance lays out from its declaration's
/// fields at its arguments ([`InstanceLayouts`]), as upstream's
/// `get_sizeof` lays one out, whether or not the elaboration has met it.
/// A layout under any target other than `native`'s is not supported yet:
/// the elaborator lays out for its own.
fn layout_query_answer(
    native: &NativeTarget,
    catalog: &Rc<StructCatalog>,
    structs: &RefCell<StructFieldIndex>,
    query: LayoutQuery,
    ty: &Ty,
    target: &CtValue,
) -> Result<i64, MonoError> {
    let construct = |detail: String| MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: format!("{} of `{ty}`: {detail}", query.function()),
    };
    if !matches!(target, CtValue::KgenTarget(target) if **target == native.kgen_target()) {
        return Err(construct(
            "a layout query under a target other than the compilation's is not supported yet"
                .to_string(),
        ));
    }
    let mut instances = InstanceLayouts {
        catalog,
        structs,
        error: None,
    };
    let ty = &mojito_types::types::rewrite_ty(ty, &mut instances)
        .map_err(|error| construct(error.to_string()))?;
    if let Some(error) = instances.error {
        return Err(error);
    }
    catalog.fill_layout(structs, ty);
    let structs = structs.borrow();
    let layout = mojito_native_core::layout::LayoutCx {
        target: native,
        structs: &structs,
    };
    layout
        .layout_of(ty)
        .map(|layout| match query {
            LayoutQuery::Size => layout.size as i64,
            LayoutQuery::Align => layout.align as i64,
        })
        .map_err(|error| construct(error.to_string()))
}

/// The rewrite recording in `structs` the fields of each declared struct
/// a type reaches, as upstream's `get_sizeof` lays a struct out from its
/// declaration: a generic instance's are the declaration's field types at
/// its arguments, recorded under the instance's spelling, which names it
/// in the rewritten type, and a non-generic struct's under its name. Each
/// field is rewritten the same way. A struct the index already names (an
/// instance the elaboration declared) stays as it is.
struct InstanceLayouts<'a> {
    catalog: &'a Rc<StructCatalog>,
    structs: &'a RefCell<StructFieldIndex>,
    /// The first instance whose fields do not substitute.
    error: Option<MonoError>,
}

impl InstanceLayouts<'_> {
    /// The fields of `instance`, each substituted and rewritten.
    fn instance_fields(&mut self, instance: &StructInstance<'_>) -> Result<Vec<Ty>, MonoError> {
        instance
            .declaration
            .fields
            .iter()
            .map(|(_, field)| {
                let field = substitute_ty(field, &instance.bindings)?;
                mojito_types::types::rewrite_ty(&field, self).map_err(|error| MonoError {
                    kind: MonoErrorKind::Unsupported,
                    function: None,
                    construct: error.to_string(),
                })
            })
            .collect()
    }
}

impl mojito_types::types::TyRewrite for InstanceLayouts<'_> {
    fn whole(&mut self, ty: &Ty) -> Option<Ty> {
        if self.error.is_some() || ty.is_simd() || ty.kind().pointer_layout().is_some() {
            return None;
        }
        let (name, _) = ty.kind().as_non_simd_struct()?;
        if self.structs.borrow().get(name).is_some() {
            return None;
        }
        let bindings = Bindings {
            structs: Rc::clone(self.catalog),
            ..Bindings::default()
        };
        let instance = match declared_struct_instance(ty, &bindings) {
            Ok(instance) => instance?,
            Err(error) => {
                self.error = Some(error);
                return None;
            }
        };
        let generic = instance.declaration.argument_binders().next().is_some();
        let key = if generic {
            ty.to_string()
        } else {
            name.to_string()
        };
        let named = generic.then(|| {
            Ty::from(mojito_types::types::TyKind::Struct(
                SymbolRef::new(key.clone()),
                Vec::new(),
            ))
        });
        if self.structs.borrow().get(&key).is_some() {
            return named;
        }
        // A field reaching the struct again through a pointer finds its
        // name recorded.
        self.structs.borrow_mut().insert(key.clone(), Vec::new());
        match self.instance_fields(&instance) {
            Ok(fields) => {
                self.structs.borrow_mut().insert(key, fields);
                named
            }
            Err(error) => {
                self.structs.borrow_mut().remove(&key);
                self.error = Some(error);
                None
            }
        }
    }

    fn expr(
        &mut self,
        expr: &ParamExpr,
    ) -> Result<ParamExpr, mojito_types::param_expr::ParamError> {
        Ok(expr.clone())
    }
}

mod availability;
mod bodies;
mod catalog;
mod equiv;
mod failure;
mod gather;
mod indirect;
mod infer;
mod instances;
mod method_call;
mod rebind;
#[cfg(feature = "dialect")]
mod seam;
mod select;
mod specializer;
mod spread;
mod substitute;
mod symbolic;
mod unify;
mod unroll;

#[cfg(test)]
mod tests;
