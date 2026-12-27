//! The specializer the elaborator over the dialects
//! ([`crate::native::elaborate`]) drives.
//!
//! It holds the worklist of instances, their keys and names, the bindings
//! that close a template's types and parameter expressions, the
//! compile-time applications it runs on the VM, struct discovery, and the
//! decisions an instance's sites take. It reads the header of each generator
//! the elaborator clones ([`mojito_dialect::header`]) and the checked
//! declarations, never a body: what needs one is the elaborator's.

use bridge::{
    closed_expr, ct_bindings, eval_ct, eval_reached_ct, exported_constant, exported_type,
    is_symbolic, substitute_arg, substitute_declaration, substitute_field, substitute_func_ref,
    substitute_ty,
};
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use closing::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use equiv::*;
use evaluator::{
    PropositionAnswer, Reach, StructInstance, closed_argument, declared_struct_instance,
};
use mojito_types::symbol_ref::SymbolRef;
use naming::{instance_name, table_name};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use symbolic::*;
#[allow(clippy::wildcard_imports, reason = "pages of this split module")]
use unify::*;

use availability::Availability;
use catalog::{Catalog, StructCatalog};
pub(in crate::native) use indirect::{KnownCallee, kept_indirect_call};
pub(in crate::native) use infer::CallReceiver;
use infer::ReceiverCall;
pub(in crate::native) use method_call::{MethodCallSite, copies_builtin_receiver};
use mojito_checked::checked::CheckedConst;
use mojito_checked::declaration::{FunctionDeclaration, StructDeclaration};
use mojito_checked::declarations::{Declarations, Signature};
use mojito_dialect::display::source;
use mojito_dialect::import::GeneratorModule;
use mojito_dialect::kgen::param::value::{
    PayloadValue, elaborated_argument, elaborated_constant, import_value,
};
use mojito_dialect::kgen::param::{ParamAttr, ParamKey, export_param, import_param};
use mojito_dialect::mojito::RuntimePackType;
use mojito_dialect::package::PackageBodies;
use mojito_dialect::pliron::context::Context;
use mojito_dialect::pliron::printable::Printable;
use mojito_dialect::pliron::r#type::TypeHandle;
use mojito_dialect::type_facts;
use mojito_dialect::types::{
    ExportContext, PayloadTyArg, dyn_cast, export_ty_args, export_type, import_ty_args, import_type,
};
use mojito_dialect::value::Const;
use mojito_native_core::layout::StructFieldIndex;
use mojito_native_core::target::NativeTarget;
use mojito_symbol::symbol::InstanceArg;
use mojito_types::ct::CtValue;
use mojito_types::param_expr::{
    CURRENT_TARGET_FUNCTION, LIST_LENGTH_FUNCTION, LayoutQuery, PackQuery, ParamBindings,
    ParamContext, ParamExpr, ParamKind, ParamRef,
};
use mojito_types::types::{
    ConstraintOperand, GenericConstraint, ParamDecl, Ty, TyArg, erase_origins, peel_refs,
};
use mojito_vm::backend::{Backend, ConcreteProgram};
pub(in crate::native) use seam::{
    Blocker, CallFacts, Closed, ConstantDisplay, DirectBinding, FragmentRequest, HeldTypes,
    NamedValue, calls_operator_method,
};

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
    /// instances' and the whole program's, from those of each function of
    /// `output`, a rewrite of the elaboration's. An instance the rewrite removed leaves its
    /// generator's row, and a generator left with none leaves the counts.
    /// Template sizes stay as the elaborator read them.
    pub fn recount(&mut self, output: &HashMap<String, (usize, usize)>) {
        for row in &mut self.generators {
            row.instance_names
                .retain(|name| output.contains_key(name.as_str()));
            row.instances = row.instance_names.len();
        }
        self.generators.retain(|row| row.instances > 0);
        for row in &mut self.generators {
            let sizes = || {
                row.instance_names
                    .iter()
                    .filter_map(|name| output.get(name))
            };
            row.instance_instructions = sizes().map(|size| size.0).sum();
            row.instance_blocks = sizes().map(|size| size.1).sum();
        }
        self.concrete_instructions = output.values().map(|size| size.0).sum();
        self.concrete_blocks = output.values().map(|size| size.1).sum();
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
    /// A package body the elaboration reaches failed verification when its
    /// importer finished it.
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

impl From<mojito_dialect::construction::TypeConstructionError> for MonoError {
    fn from(error: mojito_dialect::construction::TypeConstructionError) -> Self {
        Self {
            kind: MonoErrorKind::Unsupported,
            function: None,
            construct: error.to_string(),
        }
    }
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
    /// its template's unused arguments (`GeneratorHeader::removed_args`)
    /// removed: upstream's `_REMOVED_ARG` clone. Every other use of such a
    /// template instantiates the full generator, keyed by every parameter.
    reduced: bool,
}

#[derive(Clone, Default)]
pub(in crate::native) struct Bindings {
    /// Each type binder's solution, keyed by the binder's identity: two
    /// binders sharing a spelling are two entries.
    types: HashMap<ParamRef, TypeHandle>,
    /// Each value binder's attribute, keyed by identity as `types` is: a
    /// constant (an elaborated one, [`elaborated_constant`]) or a closed
    /// application keyed unevaluated.
    values: HashMap<ParamRef, ParamKey>,
    /// When building a generic struct's method: the owner's template name
    /// and its concrete instance type, the receiver's `Self` at the call's
    /// bindings, which keys the instance on its owner.
    self_instance: Option<(String, TypeHandle)>,
    /// What each solution was exported as, for an instance's key and for a
    /// demanded application, which hold a [`Ty`] and a [`ParamExpr`].
    exports: Rc<ExportContext>,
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
    fn erase_origins(&mut self, ctx: &Context) {
        self.types
            .values_mut()
            .chain(self.self_instance.iter_mut().map(|(_, ty)| ty))
            .for_each(|ty| *ty = type_facts::erase_origins(ctx, *ty));
        self.values.values_mut().for_each(|binding| {
            if let Some(erased) = ParamAttr(*binding).value(ctx).and_then(|_| {
                elaborated_argument(ctx, type_facts::erase_param_origins(ctx, *binding))
            }) {
                *binding = erased;
            }
        });
    }

    /// The solution of the type binder `binder`.
    fn ty(&self, ctx: &Context, binder: &ParamRef) -> Option<Ty> {
        self.exported(ctx, *self.types.get(binder)?)
    }

    /// The attribute of the value binder `binder`.
    fn value(&self, ctx: &Context, binder: &ParamRef) -> Option<ParamExpr> {
        self.exported_value(ctx, *self.values.get(binder)?)
    }

    /// The argument `argument` as an instance's key holds it.
    fn instance_argument(
        &self,
        ctx: &Context,
        argument: &PayloadTyArg,
    ) -> Result<InstanceArg, MonoError> {
        match argument {
            PayloadTyArg::Ty(ty) => self.exported(ctx, *ty).map(InstanceArg::Ty),
            PayloadTyArg::Val(value) => self.exported_value(ctx, *value).map(InstanceArg::Value),
            PayloadTyArg::Origin { .. } => None,
        }
        .ok_or_else(|| MonoError {
            kind: MonoErrorKind::Unsupported,
            function: None,
            construct: format!("an instance keyed by `{}`", source(ctx, argument)),
        })
    }

    fn exported(&self, ctx: &Context, ty: TypeHandle) -> Option<Ty> {
        export_type(ctx, &self.exports, ty).ok()
    }

    fn exported_value(&self, ctx: &Context, value: ParamKey) -> Option<ParamExpr> {
        export_param(ctx, &self.exports, &ParamAttr(value)).ok()
    }

    /// Bind the value binder `binder` to the elaborated value `value`
    /// ([`value_binding`]). An elaborated-symbolic value binds nothing, so
    /// a read of the binder fails as unresolved.
    fn bind_constant(&mut self, ctx: &Context, binder: ParamRef, value: &CtValue) {
        if let Some(binding) = value_binding(ctx, value) {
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
    /// The program's declarations, its package's behind them.
    source: &'a Declarations,
    /// The target every layout query is answered for.
    target: Option<&'a NativeTarget>,
    functions: headers::Headers<'a>,
    declarations: Catalog<'a, FunctionDeclaration>,
    structs: Catalog<'a, StructDeclaration>,
    struct_catalog: Rc<StructCatalog>,
    queue: VecDeque<(InstanceKey, Bindings)>,
    instances: Vec<(InstanceKey, String)>,
    /// Each demanded key's position in `instances`.
    instance_index: HashMap<InstanceKey, usize>,
    /// Each instance's position in `instances`, by its name.
    instance_names: HashMap<String, usize>,
    /// The instances each instance's build demanded, by its position in
    /// `instances`: the edges a compile-time demand follows to the fragment
    /// it runs.
    references: Vec<Vec<String>>,
    /// The references of each build under way, innermost last.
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
    recorded_fragment: Option<String>,
    /// The types each instance the elaborator built holds, its signature's
    /// first, by its name: where a fragment finds the lifecycle members
    /// its values run.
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
    /// The struct types [`Specializer::discover_struct_stack`] has walked: a
    /// type met again in a later body has nothing left to discover.
    discovered_types: HashSet<Ty>,
    output_function_decls: Vec<FunctionDeclaration>,
    /// Each output function declaration's position in
    /// `output_function_decls`, by name, until the finished program sorts
    /// them.
    output_decl_positions: HashMap<String, usize>,
    output_structs: Vec<StructDeclaration>,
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
    conformance_answers: RefCell<HashMap<(TypeHandle, String), Option<bool>>>,
    /// What each type and parameter of the program was exported as
    /// ([`Bindings::exports`]).
    exports: Rc<ExportContext>,
    callable_targets: HashMap<u32, (SymbolRef, bool)>,
    /// The bindings of the instance being specialized: an erased body
    /// forwarding its own binder as a callee's type argument
    /// (`hash[Self.H](key)`), or building a value argument from its own
    /// value binders (`successor[n, 1 + n]()`), resolves them here.
    enclosing: Bindings,
    /// Each generic nested body referenced as a value under an enclosing
    /// instance or an unrolled region copy, under its generator's name: the
    /// template and the enclosing bindings, which a call binding the body's
    /// own parameters extends.
    nested_generators: HashMap<String, (String, Bindings)>,
    /// The first blocker met while the elaborator over the dialects builds
    /// a fragment's instances (the seam's `closing`): kept here, so a
    /// caller that swallows the error it raised cannot turn it into a
    /// value.
    blocked: Option<seam::Blocker>,
    /// The struct discovery a blocker stopped, by the name of the instance
    /// the elaborator was declaring: the work its retry resumes
    /// ([`Specializer::discover_struct_stack`]).
    discoveries: HashMap<String, DiscoveryWork>,
    /// The units of fuel the unrolls have spent, which a `comptime for`'s
    /// trip a blocker stopped gives back before it is stepped again
    /// ([`Specializer::comptime_for_iterators`]).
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
/// application the elaborator must evaluate now) builds the instance at
/// once, and a demand on an `Active` instance is upstream's "function
/// instantiation in parameter domain that recursively requires itself".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InstanceState {
    Pending,
    Active,
    Completed,
    Failed,
}

/// The per-instance scratch state an instance's build overwrites, saved
/// around a nested build a compile-time demand performs
/// ([`Specializer::suspend`]).
#[derive(Default)]
struct FunctionFrame {
    callable_targets: HashMap<u32, (SymbolRef, bool)>,
    enclosing: Bindings,
}

/// The elaborator thread's stack: enough for the type walks at the nesting
/// depth the instance budget admits. Untouched pages are never committed.
const ELABORATOR_STACK_BYTES: usize = 256 << 20;

/// The attribute a value binder takes of the elaborated value `value`: its
/// constant, a function symbol over a closed application unevaluated
/// included ([`elaborated_constant`]). `None` for a value still symbolic
/// after elaboration.
fn value_binding(ctx: &Context, value: &CtValue) -> Option<ParamKey> {
    elaborated_constant(ctx, import_value(ctx, value).ok()?)
}

/// The attribute a value binder takes of the value argument `argument`
/// ([`elaborated_argument`]). `None` for a type or origin argument.
fn argument_binding(ctx: &Context, argument: &PayloadTyArg) -> Option<ParamKey> {
    match argument {
        PayloadTyArg::Val(key) => elaborated_argument(ctx, *key),
        PayloadTyArg::Ty(_) | PayloadTyArg::Origin { .. } => None,
    }
}

/// The type `ty` as the dialects hold it.
fn imported(ctx: &Context, ty: &Ty) -> Result<TypeHandle, MonoError> {
    import_type(ctx, ty).map_err(|error| unimported(ctx, ty, &error))
}

/// The parameter `expr` as the dialects hold it.
fn imported_param(ctx: &Context, expr: &ParamExpr) -> Result<ParamKey, MonoError> {
    import_param(ctx, expr)
        .map(|attr| attr.0)
        .map_err(|error| unimported(ctx, expr, &error))
}

/// The arguments `arguments` as the dialects hold them.
fn imported_args(ctx: &Context, arguments: &[TyArg]) -> Result<Vec<PayloadTyArg>, MonoError> {
    import_ty_args(ctx, arguments).map_err(|error| MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: error.disp(ctx).to_string(),
    })
}

/// The failure of `named`, which the dialects do not hold.
fn unimported(
    ctx: &Context,
    named: impl std::fmt::Display,
    error: &mojito_dialect::pliron::result::Error,
) -> MonoError {
    MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: format!("`{named}`: {}", error.disp(ctx)),
    }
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
    imported: Option<mojito_checked::declarations::ImportedDeclarations>,
    answered: RefCell<HashMap<(String, Vec<ParamKey>), PayloadValue>>,
    pending: RefCell<Vec<(String, Vec<ParamKey>)>>,
}

impl Applications {
    /// The value of `function` applied to `args`, recording the application
    /// as pending when it is a lowered function's at constant arguments
    /// that nothing has run yet.
    fn answer(&self, ctx: &Context, function: &str, args: &[ParamKey]) -> Option<PayloadValue> {
        let open = |arg: &ParamKey| arg.get(ctx).node.as_constant().is_none();
        if !self.lowers(function) || args.iter().any(open) {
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
    fn answer(
        &self,
        ctx: &Context,
        query: LayoutQuery,
        ty: &Ty,
        target: &CtValue,
    ) -> Result<i64, MonoError> {
        layout_query_answer(
            ctx,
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
    ctx: &Context,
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
        ctx,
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
    ctx: &'a Context,
    catalog: &'a Rc<StructCatalog>,
    structs: &'a RefCell<StructFieldIndex>,
    /// The first instance whose fields do not substitute.
    error: Option<MonoError>,
}

impl InstanceLayouts<'_> {
    /// The fields of `instance`, each substituted and rewritten.
    fn instance_fields(&mut self, instance: &StructInstance<'_>) -> Result<Vec<Ty>, MonoError> {
        instance
            .fields(self.ctx)?
            .into_iter()
            .map(|(_, field)| {
                let field = exported_type(self.ctx, field, &instance.bindings)?;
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
        let instance =
            imported(self.ctx, ty).and_then(|ty| declared_struct_instance(self.ctx, ty, &bindings));
        let instance = match instance {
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
mod bridge;
mod catalog;
mod closing;
mod equiv;
mod evaluator;
mod gather;
mod headers;
mod indirect;
mod infer;
mod instances;
mod method_call;
mod naming;
mod rebind;
mod seam;
mod select;
mod specializer;
mod symbolic;
mod unify;
mod unroll;

#[cfg(test)]
mod tests;
