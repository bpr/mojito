//! The elaborator over `kgen.generator` ops: upstream's
//! `ElaborateGenerators` (`Elaborator.cpp`), building each instance a
//! program demands as a `kgen.func` of the dialects.
//!
//! It drives the shared specializer's worklist, instance keys and names,
//! and call binding ([`crate::native::mono`]): [`elaborate`] demands each
//! entry, pops each pending instance, and builds it by cloning its
//! generator.
//!
//! - An instance is a detached `kgen.func` built from its generator's
//!   `functionType`, its declaration's conventions and effects, and its
//!   inline level, named for the instance (`Elaborator.cpp:1880`). Its
//!   body is the generator's region cloned into it (`:1953`, `cloneInto`).
//! - A direct call is rewritten to call the instance its binding names,
//!   with no compile-time argument left, as `concretizeCallee` does
//!   (`:845`), and the instance is demanded.
//! - The module's body is rebuilt (`:2985`): every op that is no function
//!   op stays, in module order; each generator's accepted instances follow,
//!   generators in module order and each one's instances by name; the
//!   generators and the bodiless declarations are dropped. The module keeps
//!   its link dependency, so a package struct still resolves.
//!
//! Every other construct is refused by name ([`Construct`]), each naming
//! the slice of `docs/pliron-backend-pivot-plan.md` that owns it. A
//! refusal is a value: the instance is dropped, and its direct calls are
//! still bound and their instances demanded, so a census sees past it. A
//! failure the shared specializer raises ends the run.
//!
//! The elaborator keeps `kgen.is_run_in_comptime_interpreter`, which
//! upstream folds to `false` once it has elaborated (`Elaborator.cpp:3040`).
//!
//! A callee's receiver type is read from its MIR template's entry slot
//! when its call holds none (the shared `receiver_pattern`): each generator
//! is imported from that template, so the fact is the generator's
//! entry-block argument, read where it was made until R3276 (W4.1) moves
//! what the dialects need of MIR below both crates.
//!
//! An instance binding parameters is cloned like any other, then each
//! parameter use on the cloned ops is closed under its bindings by the
//! shared specializer's closing code (`mono`'s seam), as upstream's
//! `processOp` (`:1718`) concretizes each op it lists: every value type, a
//! parameter constant (`:649`), an assertion (`:265`), a call's
//! compile-time facts (`:913`), and every other attribute (`:327`).
//!
//! A compile-time application a use applies runs on the shared specializer's
//! one evaluator (`demand_application`), as upstream's `IREvaluator` asks the
//! same elaborator for the concrete function it interprets
//! (`Elaborator::getConcreteFunction`, `:490`). The fragment the VM runs
//! holds instances the elaborator builds itself: a member it has not built
//! blocks the closing ([`Blocker`]), as upstream's evaluator answers null and
//! registers a blocker, and the elaborator builds that instance by its own
//! walk, its own scratch state suspended, then closes the use again, as
//! upstream revisits a node once its blocker completes. A member the
//! elaborator refused refuses the use ([`Construct::ApplicationRefused`])
//! once the rest of the fragment is built. The members are built in the order
//! the walk of the application's reference closure reaches them. Once every
//! member is built, the fragment is loaded from clones of the accepted
//! instances ([`fragments`]), as upstream's `compileIfNecessary` compiles a
//! concrete function for its interpreter (`:70`): each clone typed by its
//! callees' instances, run through the interpreter's passes at `-O0`
//! ([`ElaboratorOptions::optimize_interpreter`]), and loaded by the VM before
//! `lower-arg-conventions`.
//!
//! A `comptime if` is decided where the walk reaches it, as upstream's
//! `processComptimeIfOp` (`:1084`) decides it: the first condition that
//! holds under the instance picks its arm, else the `else` region, by the
//! shared specializer's test (`Specializer::decide_comptime_if`). The
//! taken arm is walked, then spliced where the op stood
//! (`replace_with_region`): its `hlcf.comptime_yield` gives the op's
//! results their values, and any other terminator ends the block, whose
//! ops after the op go once their assertions are decided, where upstream
//! leaves a dead block for the canonicalizer.
//!
//! A `comptime for` is unrolled where the walk reaches it, as upstream's
//! `processComptimeForOp` (`:1249`) unrolls it ([`unroll`]): its iterators
//! step on the shared specializer's trip
//! (`Specializer::comptime_for_iterators`), and each iteration's clone of
//! the body is walked under its iterator's binding.
//!
//! Once an instance's walk ends, its `kgen.rebind`s are judged and erased
//! as upstream's `processRebindOp` (`:235`) erases each
//! (`mojito_dialect::transforms::rebinds`): a mismatch fails the run in the
//! pin's words, and the types are judged equal as LLVM translation sees
//! them (R514), by the shared judgment
//! (`Specializer::rebind_types_agree`). It runs after the loops are
//! unrolled and before the instance's own constructions are minted.
//!
//! A call passes a pack whole, as upstream's call passes the
//! `VariadicPack`; a witness or method call keeps its spread when it
//! becomes its member's call. Once the walk ends, and before the rebinds
//! are discharged, the instance's packs are expanded by MIR's spread
//! decision ([`spreads`]): each `kgen.struct_concat` of closed structs,
//! each `kgen.struct_load_indirect` of a struct of pointers, and each pack
//! an LLVM intrinsic call spreads, which is checked once it takes its
//! elements.
//!
//! A parameter constant built at run time, a reflected name list read at
//! an `Array`, is that construction instead
//! ([`Specializer::construct_constant`]): the list-literal initializer's
//! call over the names, over registers past the instance's own, each call
//! it makes bound and its instance demanded. Its ops replace the constant
//! once the walk ends (`GeneratorModule::import_ops`).
//!
//! A struct type an instance holds concretizes to the struct instance the
//! module declares, as upstream's types name their instance: each accepted
//! instance seeds the shared struct discovery with its value types
//! (`Specializer::discover_instance_structs`), and the module's
//! `lit.struct_decl` ops are replaced by the shared specializer's
//! declarations of the instances (`GeneratorModule::declare_structs`). The
//! lifecycle members a body demands without naming them (a drop's
//! destructor, a copy's or move's constructor) are demanded from the values
//! its body tears down, copies, and moves
//! (`Specializer::demand_lifecycle_members`).
//!
//! A lifecycle op becomes the direct call its witness concretizes to
//! (`mojito_dialect::transforms::lifecycle_calls`): a copy or move calls the
//! member the shared specializer names, forwarding where the member runs no
//! code, and a drop calls the destructor or is erased where none runs. A
//! drop of a register whose type names no destructor yet runs code, which
//! no corpus program reaches, is refused by name.
//!
//! A destroy through `Deinitable`'s witness, upstream's destructor call
//! through a bound, is folded before the walk (`fold_destroy_witnesses`),
//! minting its index constant past the template's registers, so a loop's
//! clones copy it. Its witness type closes where the walk reaches it, and
//! it lowers with the instance's lifecycle sites, before the drops: by the
//! shared decision ([`Specializer::destroy_lowering`]) it becomes its
//! destructor's `kgen.call`, as upstream's `concretizeCallee`
//! (`KGENOps.cpp:769`) makes it the member's call, on the reference or on
//! the element read through it, or `none`. One left to destroy by its
//! parts, of `Variant` storage, is written by the shared code
//! ([`Specializer::destroy_storage_by_parts`], [`by_parts`]): once every
//! destroy is lowered and before the drops, its storage is read and each
//! payload whose destroy runs code is destroyed under a `variant.is` test,
//! through its destructor's call. Upstream makes those tests in library
//! code (`_DefaultVariantStorage.__deinit__`); the gap is R3206.
//!
//! A construction through an initializer's witness (`T()`, `Ts[i]()`,
//! `T(copy=x)`) is folded by the shared code
//! ([`Specializer::construct_initializer`], [`initializers`]): once before
//! the walk, over the whole body, for each one the instance's bindings
//! close, and once per `comptime for` clone, after its walk, for those its
//! iteration closes. It becomes a scalar's zero, the member's `kgen.call`,
//! or a value copy, reading an addressed source first. One left unfolded
//! fails the run (`Specializer::unconstructed`). Upstream concretizes it
//! where `processCallOp` reaches it (`concretizeCallee`,
//! `KGENOps.cpp:769`); the gap is R3324.
//!
//! A function value is named at its instance where the walk reaches it,
//! as upstream's `processParamConstantOp` (`:649`) concretizes each bound
//! symbol within a value (`concretizeSymbolsWithin`, `:598`), by the shared
//! specializer's per-site steps ([`function_values`]): a
//! `kgen.param_constant` naming a function, a `pop.global_constant`'s
//! symbols, and a `mojito.closure_make`'s callee. Each instance named is a
//! reference of the instance, which is refused once that one is. A direct
//! call of a body nested in the template binds under the instance, one
//! nested in a `comptime for`'s region under its clone's iteration, and a
//! generic nested body's generator as its template under that scope.
//! Upstream promotes a nested `def` to a function of the module instead
//! (R1431), whose value is its symbol's constant, not a closure (R1947).
//!
//! A call through a function value is bound where the walk reaches it
//! ([`indirect_calls`]): through a value a constant or closure of the
//! instance names, it is the `kgen.call` of the instance that value's body
//! binds to, as upstream's call through a compile-time callee is the
//! callee's `kgen.call` (`processCallOp`, `:913`); through any other it
//! stays indirect. Both are decided by the shared code
//! ([`Specializer::bind_known_callee`]). A `deinit` receiver it takes is
//! spilled among the method-call postludes, and each generic function's
//! value no op reads once they are minted is erased. Mojito makes the first
//! call indirect where upstream never does (R3327).
//!
//! An instance of a generator without its unused arguments, upstream's
//! `_REMOVED_ARG` clone, is built from that generator, imported beside the
//! others when the program and its package hold none
//! ([`Specializer::reduced_generator`]). Each call bound to one drops the
//! operands its callee removed, by the shared positions
//! (`drop_removed_call_arguments`, `drop_removed_arguments`), whether a
//! direct, method, witness, indirect, or construction call. A copy of
//! `Variant` storage naming no constructor is written as the copies of its
//! alternatives' payloads ([`by_parts`]).
//!
//! A built instance is checked on its body exported
//! ([`Specializer::check_instance`]): a reached atomic ordering its op
//! refuses fails the run, and so does a finding of the verifier's concrete
//! mode. A failure names the instance's template.
//!
//! Once every instance is built, each call of an instance whose declaration
//! passes its result in a slot is rewritten to pass one, as upstream's
//! `LowerArgConventions` rewrites a call by its concrete callee
//! (`lower_arg_conventions::pass_result_slot`). A run that refuses no
//! instance is exported whole and admitted by the verifier's concrete mode
//! ([`Specializer::verified_output`]).
//!
//! The whole build, the generators' module and its `Context` included,
//! runs on the elaborator's deep stack ([`on_elaborator_stack`]), since
//! parametric instances recurse through types.

use std::collections::HashMap;
use std::fmt;

use mojito_common::token::SourceSpan;
use mojito_dialect::export::{
    ExportedItem, export_body, export_items, mir_ordered_ops, value_register,
};
use mojito_dialect::fold::FoldAdaptor;
use mojito_dialect::hlcf::ops::{
    ComptimeForOp, ComptimeIfOp, ComptimeYieldOp, INLINED_CF_SCOPE, LoopOp, label,
};
use mojito_dialect::import::{GeneratorModule, pointer_conversion};
use mojito_dialect::kgen::aggregate::StructExtractOp;
use mojito_dialect::kgen::call::{
    CallIndirectOp, CallOp, CallOpInterface, CallParamOp, FuncSymbolAttr, RaiseEdgeInterface,
};
use mojito_dialect::kgen::comptime::ParamAssertOp;
use mojito_dialect::kgen::conformance::ATTR_KEY_VALUE;
use mojito_dialect::kgen::constant::{
    ATTR_KEY_INLINE_COUNT, ParamConstantOp, SourceLocOp, export_const, export_constant,
    import_constant,
};
use mojito_dialect::kgen::decl::import_declaration;
use mojito_dialect::kgen::memory::{ATTR_KEY_INDEX, GepIndex, StructGepOp, set_gep_index};
use mojito_dialect::kgen::ops::{
    ExternGeneratorOp, FuncOp, GeneratorOp, Signature, concrete_signature, function_type,
};
use mojito_dialect::kgen::param::{ParamAttr, export_param};
use mojito_dialect::kgen::pog::{OptionalNumber, OptionalType};
use mojito_dialect::kgen::types::DeferredType;
use mojito_dialect::kgen::types::NoneType;
use mojito_dialect::kgen::variant::VariantCreateOp;
use mojito_dialect::location::{fused_location, value_location};
use mojito_dialect::lowering_detail::PlacementFor;
use mojito_dialect::mojito::aggregate::{ClosureMakeOp, FieldGetOp};
use mojito_dialect::mojito::call::{CallAttr, CallMethodOp, export_param_args};
use mojito_dialect::mojito::foreign::{
    ATTR_KEY_MOJITO_FAILURE_ORDERING_FORM, ATTR_KEY_MOJITO_ORDERING_FORM,
    ATTR_KEY_MOJITO_SYNCSCOPE_FORM,
};
use mojito_dialect::mojito::lifecycle::{DropRegOp, ValueCopyOp, ValueMoveOp};
use mojito_dialect::mojito::memory::PointerConvertOp;
use mojito_dialect::mojito::scalar::ATTR_KEY_MOJITO_FASTMATH_FORM;
use mojito_dialect::mojito::variant::{constructor, set_constructor};
use mojito_dialect::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_DECLARATION, ATTR_KEY_MOJITO_FN_DECL, BodyAttr,
};
use mojito_dialect::pliron::basic_block::BasicBlock;
use mojito_dialect::pliron::builtin::attributes::TypeAttr;
use mojito_dialect::pliron::builtin::op_interfaces::{
    OneRegionInterface, OneResultInterface, SingleBlockRegionInterface,
};
use mojito_dialect::pliron::builtin::ops::ModuleOp;
use mojito_dialect::pliron::builtin::type_interfaces::FunctionTypeInterface;
use mojito_dialect::pliron::builtin::types::FunctionType;
use mojito_dialect::pliron::common_traits::Named;
use mojito_dialect::pliron::context::{Context, Ptr};
use mojito_dialect::pliron::identifier::Identifier;
use mojito_dialect::pliron::irbuild::cloning::{IrMapping, clone_region_into};
use mojito_dialect::pliron::irbuild::listener::DummyListener;
use mojito_dialect::pliron::irbuild::rewriter::IRRewriter;
use mojito_dialect::pliron::linked_list::ContainsLinkedList;
use mojito_dialect::pliron::location::Location;
use mojito_dialect::pliron::op::Op;
use mojito_dialect::pliron::operation::{Operation, verify_operation};
use mojito_dialect::pliron::printable::Printable;
use mojito_dialect::pliron::r#type::{TypeHandle, Typed};
use mojito_dialect::pliron::value::Value;
use mojito_dialect::pop::array::{ArrayGetOp, ArrayReplaceOp};
use mojito_dialect::pop::atomic::{
    ATTR_KEY_FAILURE_ORDERING, ATTR_KEY_ORDERING, ATTR_KEY_SUCCESS_ORDERING, ATTR_KEY_SYNCSCOPE,
    Ordering, import_syncscope, set_ordering, set_syncscope,
};
use mojito_dialect::pop::call::{ATTR_KEY_HAS_SIDE_EFFECTS, ATTR_KEY_INTRIN, CallLlvmIntrinsicOp};
use mojito_dialect::pop::memory::GlobalConstantOp;
use mojito_dialect::pop::scalar::{ATTR_KEY_FASTMATH, set_fastmath};
use mojito_dialect::pop::simd::{ATTR_KEY_MASK, ShuffleOp, export_mask, import_mask};
use mojito_dialect::transforms::callees::Callees;
use mojito_dialect::transforms::lifecycle_calls::{
    Destroy, LoweredDestroy, copy_source, fold_destroy_witness, forward, lower_copy, lower_destroy,
    lower_drop, lower_move, spill_copied_value,
};
use mojito_dialect::transforms::lower_arg_conventions::pass_result_slot;
use mojito_dialect::transforms::rebinds::{Undischarged, discharge_rebinds};
use mojito_dialect::transforms::trivial_types::TrivialTypes;
use mojito_dialect::types::{ExportContext, export_ty_args, export_type, import_type};
use mojito_dialect::{PatternRewriter, named_register_bound, ops_after, replace_with_region};
use mojito_mir::mir::text::package::PackageBodies;
use mojito_mir::mir::{
    Const, DestroyLowering, MirDeclarations, MirFunction, MirProgram, Reg, SourcePoint,
    is_destroy_requirement,
};
use mojito_native_core::target::NativeTarget;
use mojito_types::param_expr::{ParamContext, ParamExpr, ParamKind};
use mojito_types::types::{LaneMask, Ty, TyKind};

use crate::native::mono::{
    Bindings, Blocker, CallFacts, CallReceiver, Closed, Construction, DirectBinding,
    DirectReceiver, ElaborationCounts, InstanceKey, MonoError, MonoErrorKind, Specializer,
    calls_operator_method, on_elaborator_stack,
};

mod by_parts;
mod fragments;
mod function_values;
mod indirect_calls;
mod initializers;
mod method_calls;
mod spreads;
mod unroll;

/// Where a span is placed, as [`elaborate`] is given it: a function the
/// elaboration's own thread may call.
pub type Placing<'a> = dyn Fn(&SourceSpan) -> Option<SourcePoint> + Sync + 'a;

/// What an elaboration is asked to do beside its program, upstream's
/// `ElaboratorOptions`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ElaboratorOptions<'a> {
    /// The target values are laid out for.
    pub target: Option<&'a NativeTarget>,
    /// Whether each compile-time application's fragment runs the
    /// interpreter's passes before it loads, as upstream's
    /// `optimizeInterpreter` (`Pipeline.cpp:139`), set at `-O0` alone.
    pub optimize_interpreter: bool,
}

/// The program `elaborate` made of a module of generators.
pub struct Elaborated {
    /// The module, its body rebuilt to hold the accepted instances.
    pub module: ModuleOp,
    /// The instance each requested entry names.
    pub entries: HashMap<String, String>,
    /// Each accepted instance and its template, in demand order.
    pub instances: Vec<(String, String)>,
    /// Each construct an instance was refused for, in demand order.
    pub refusals: Vec<Refusal>,
    /// The standard output the compile-time applications wrote, in the
    /// order they ran.
    pub compile_time_output: String,
    /// The standard error the compile-time applications wrote.
    pub compile_time_stderr: String,
    /// Every imported package function the elaboration looked up, in
    /// package order: the package bodies an artifact of the program carries
    /// beside its own, since an elaboration of that artifact looks up no
    /// others.
    pub imported: Vec<String>,
    /// What the elaboration multiplied, counted over the rebuilt module
    /// when no instance was refused.
    pub counts: ElaborationCounts,
}

impl Elaborated {
    /// The program, when no instance was refused: what the lowering
    /// through the dialects reads.
    ///
    /// # Errors
    ///
    /// The first refusal, as an unsupported construct naming the
    /// instance's template: one refused for a construct of its own before
    /// one refused for its callee's.
    pub fn whole(self) -> Result<Self, MonoError> {
        let first = self
            .refusals
            .iter()
            .find(|refusal| refusal.construct.owner() != "callee")
            .or_else(|| self.refusals.first());
        match first {
            None => Ok(self),
            Some(refusal) => Err(MonoError {
                kind: MonoErrorKind::Unsupported,
                function: Some(refusal.template.clone()),
                construct: format!(
                    "{} in the instance `{}`, which the elaborator over the dialects \
                     refuses ({})",
                    refusal.detail, refusal.instance, refusal.construct
                ),
            }),
        }
    }
}

/// One construct an instance was refused for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub instance: String,
    pub template: String,
    pub construct: Construct,
    /// What the construct is: its op, and what about it is refused.
    pub detail: String,
}

/// A construct the elaborator does not instantiate yet, each owned by a
/// slice of `docs/pliron-backend-pivot-plan.md` ([`Construct::owner`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Construct {
    /// A `kgen.param_constant` whose value the instance leaves open, or
    /// closes to one the dialects do not hold at its type.
    ParameterConstant,
    /// A type whose substitution under the instance fails, or closes to
    /// one the dialects do not import.
    SubstitutedType,
    /// An attribute holding a parameter no processor closes.
    ParameterAttribute,
    /// A `kgen.call` passing a compile-time argument in a run-time
    /// register.
    CallParamRegister,
    /// A `kgen.rebind` of a shape no program reaches: of a constant other
    /// ops read, or retyping a value a `pop.load` reads.
    Rebind,
    /// A method call, a witness call, or an operator on a struct whose
    /// shape no program reaches: a builtin receiver answering a comparison
    /// or a requirement itself, a prefix dunder, an operator over numeric
    /// literals, a receiver of no nominal type, a method with no body, or
    /// a result adapter's postlude that opens or enters an arm.
    MethodCallShape,
    /// A `kgen.call_indirect` through a function value reached
    /// through a copy, a variable, or a generic allocation, or kept
    /// indirect binding a parameter that is no origin, which no program
    /// reaches.
    CallIndirect,
    /// A `mojito.drop_reg` of an owned value whose type names no destructor
    /// and whose death runs code, which would be destroyed by its parts
    /// and no corpus program reaches.
    DropByParts,
    /// A `mojito.variant_copy`, a copy by the value's alternatives.
    VariantCopy,
    /// A `mojito.field_get` reading a value parameter of its receiver's
    /// struct.
    ValueParameterRead,
    /// A template the module cannot import.
    GeneratorImport,
    /// An op no generator body holds.
    NotAGeneratorOp,
    /// An instance the verifier refuses.
    Verifier,
    /// An instance calling one that was refused, whose type its call
    /// takes.
    CalleeRefused,
    /// A use only running a compile-time application closes, whose
    /// fragment reaches an instance that was refused.
    ApplicationRefused,
}

impl Construct {
    /// Every construct, in owner order.
    pub const ALL: [Self; 15] = [
        Self::ParameterConstant,
        Self::SubstitutedType,
        Self::ParameterAttribute,
        Self::CallParamRegister,
        Self::Rebind,
        Self::MethodCallShape,
        Self::CallIndirect,
        Self::DropByParts,
        Self::VariantCopy,
        Self::ValueParameterRead,
        Self::GeneratorImport,
        Self::NotAGeneratorOp,
        Self::Verifier,
        Self::CalleeRefused,
        Self::ApplicationRefused,
    ];

    /// The construct's name, as a census counts it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::ParameterConstant => "parameter-constant",
            Self::SubstitutedType => "substituted-type",
            Self::ParameterAttribute => "parameter-attribute",
            Self::DropByParts => "drop-by-parts",
            Self::VariantCopy => "variant-copy",
            Self::ValueParameterRead => "value-parameter-read",
            Self::CallParamRegister => "call-param-register",
            Self::Rebind => "rebind",
            Self::MethodCallShape => "method-call-shape",
            Self::CallIndirect => "call-indirect",
            Self::GeneratorImport => "generator-import",
            Self::NotAGeneratorOp => "not-a-generator-op",
            Self::Verifier => "verifier",
            Self::CalleeRefused => "callee-refused",
            Self::ApplicationRefused => "application-refused",
        }
    }

    /// The slice of `docs/pliron-backend-pivot-plan.md` that instantiates
    /// the construct; `callee` for a caller waiting on its callee's, and
    /// `none` for one no generator body holds or no instance should meet.
    pub const fn owner(self) -> &'static str {
        match self {
            Self::CallIndirect
            | Self::ParameterConstant
            | Self::DropByParts
            | Self::CallParamRegister
            | Self::Rebind
            | Self::MethodCallShape
            | Self::SubstitutedType
            | Self::ParameterAttribute
            | Self::VariantCopy
            | Self::ValueParameterRead
            | Self::GeneratorImport
            | Self::NotAGeneratorOp
            | Self::Verifier => "none",
            Self::CalleeRefused | Self::ApplicationRefused => "callee",
        }
    }
}

impl fmt::Display for Construct {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Elaborate the program `generators` holds from `entries`, over
/// `program`, the MIR it was imported from, against `package`, as
/// `options` ask.
///
/// `locate` places the spans and call sites of the generators it
/// imports. With `place`, a reader's placement of a span, each generator
/// is placed for that reader, the lowering or the VM, as it is imported
/// ([`GeneratorModule::placed`]), so each instance clones ops already in
/// the form the reader reads, as upstream's elaborator clones them.
///
/// # Errors
///
/// Every failure the shared specializer raises: an entry with no body or
/// an unbound parameter, a member its bindings disprove, an instance past
/// the budget, a colliding symbol, a call that does not bind, an instance
/// whose checks fail, and an output the verifier refuses.
pub fn elaborate(
    ctx: &mut Context,
    locate: &Placing<'_>,
    place: Option<(&Placing<'_>, PlacementFor)>,
    program: &MirProgram,
    package: Option<&PackageBodies>,
    entries: &[String],
    options: ElaboratorOptions<'_>,
) -> Result<Elaborated, MonoError> {
    on_elaborator_stack(|| {
        let import = mojito_common::timing::span("import");
        let generators = match place {
            Some((place, reader)) => GeneratorModule::placed(ctx, program, locate, place, reader),
            None => GeneratorModule::new(ctx, program, locate),
        };
        drop(import);
        let elaborated = generators
            .map_err(|error| MonoError {
                kind: MonoErrorKind::Unsupported,
                function: None,
                construct: format!("the program does not import: {}", error.disp(ctx)),
            })
            .and_then(|mut generators| {
                elaborate_generators(ctx, &mut generators, program, package, entries, options)
            });
        undecodable_declarations(program).map_or(elaborated, Err)
    })
}

/// The constructs every op of the generator `op` holds, by the rule
/// [`elaborate`] refuses them by.
///
/// No call is bound and no type substituted: this is what a census counts
/// of a body the elaborator never reaches. A call is counted by what it
/// holds alone: a compile-time argument in a register.
pub fn generator_constructs(ctx: &Context, op: Ptr<Operation>) -> Vec<(Construct, String)> {
    let params = ExportContext::from(ParamContext::new());
    let mut found = Vec::new();
    for inner in nested_ops(ctx, op) {
        match classify(ctx, &params, inner) {
            Site::Refused(construct, detail) => found.push((construct, detail)),
            Site::Call(call) => {
                if call
                    .gap(ctx)
                    .is_some_and(|gap| gap.param_args.iter().any(|argument| argument.value))
                {
                    let callee = call.callee(ctx).map_or_default(|callee| callee.symbol);
                    found.push((
                        Construct::CallParamRegister,
                        format!("`kgen.call` of `{callee}`"),
                    ));
                }
            }
            Site::MethodCall(op) => {
                if passes_parameter_registers(ctx, op) {
                    found.push((
                        Construct::CallParamRegister,
                        format!("`{}`", Operation::get_opid(op, ctx)),
                    ));
                }
            }
            Site::Generic
            | Site::CallIndirect(_)
            | Site::Constant(_)
            | Site::Shuffle(_)
            | Site::ComptimeIf(_)
            | Site::ComptimeFor(_)
            | Site::Assert(_)
            | Site::FieldGet(_)
            | Site::PointerConvert
            | Site::Lifecycle(_)
            | Site::Destroy(_)
            | Site::Initializer(_)
            | Site::GlobalConstant(_)
            | Site::Closure(_) => {}
        }
    }
    found
}

/// The concrete program `module` holds once it is rebuilt: each
/// instance's body and declaration, and the struct and trait
/// declarations, importing no package.
///
/// A program no instance of which is refused is the whole elaboration,
/// which the verifier's concrete mode admits.
///
/// # Errors
///
/// An op export does not give back.
pub fn concrete_program(
    ctx: &Context,
    params: &ExportContext,
    module: ModuleOp,
) -> Result<MirProgram, MonoError> {
    let mut program = MirProgram {
        functions: Vec::new(),
        declarations: MirDeclarations::default(),
        invariant_errors: Vec::new(),
    };
    export_items(ctx, params, module, |item| match item {
        ExportedItem::Body {
            name,
            function,
            declaration,
        } => {
            program.declarations.functions.extend(declaration);
            program.functions.push((name, *function));
        }
        ExportedItem::Declaration(declaration) => {
            program.declarations.functions.push(declaration);
        }
        ExportedItem::Struct(declaration) => program.declarations.structs.push(declaration),
        ExportedItem::Trait(declaration) => program.declarations.traits.push(declaration),
    })
    .map_err(|error| MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: format!(
            "the elaborated program does not export: {}",
            error.disp(ctx)
        ),
    })?;
    Ok(program)
}

/// [`elaborate`] over the module `generators` builds, on the elaborator's
/// stack.
fn elaborate_generators(
    ctx: &mut Context,
    generators: &mut GeneratorModule<'_>,
    program: &MirProgram,
    package: Option<&PackageBodies>,
    entries: &[String],
    options: ElaboratorOptions<'_>,
) -> Result<Elaborated, MonoError> {
    let mut specializer = Specializer::new(program, options.target).importing(package);
    let mut entry_map = HashMap::new();
    for entry in entries {
        entry_map.insert(entry.clone(), specializer.demand_entry(entry)?);
    }
    let params = ExportContext::from(ParamContext::new());
    let mut shared = Shared {
        generators,
        package,
        accepted: Vec::new(),
        positions: HashMap::new(),
        refusals: Vec::new(),
        optimize_interpreter: options.optimize_interpreter,
    };
    while let Some((key, bindings)) = specializer.next_pending() {
        build(ctx, &mut specializer, &mut shared, &params, &key, &bindings)?;
    }
    let Shared {
        generators,
        accepted,
        mut refusals,
        ..
    } = shared;
    generators
        .declare_structs(ctx, specializer.output_structs())
        .map_err(|error| MonoError {
            kind: MonoErrorKind::Unsupported,
            function: None,
            construct: format!("a struct instance does not import: {}", error.disp(ctx)),
        })?;
    let module = generators.module();
    let instances = rebuild_module(ctx, module, accepted, &mut refusals);
    let counts = if refusals.is_empty() {
        let output = Specializer::verified_output(concrete_program(ctx, &params, module)?)?;
        specializer.counts(&output)
    } else {
        ElaborationCounts::default()
    };
    let (compile_time_output, compile_time_stderr) = specializer.compile_time_output();
    Ok(Elaborated {
        module,
        entries: entry_map,
        instances,
        refusals,
        compile_time_output,
        compile_time_stderr,
        imported: specializer.imported(),
        counts,
    })
}

/// Build the instance `key`, demanded under `bindings`, by cloning its
/// generator ([`Instantiation::instantiate`]), and settle it: accepted, or
/// refused with its refusals recorded. The main loop builds each pending
/// instance so, and a blocker builds a fragment's member so
/// ([`Instantiation::answer`]).
fn build(
    ctx: &mut Context,
    specializer: &mut Specializer<'_>,
    shared: &mut Shared<'_, '_>,
    params: &ExportContext,
    key: &InstanceKey,
    bindings: &Bindings,
) -> Result<(), MonoError> {
    let bindings = specializer.begin(key, bindings);
    let name = specializer.instance_name(key).to_string();
    let template = key.template().to_string();
    let mut instance = Instantiation {
        ctx,
        specializer: &mut *specializer,
        shared: &mut *shared,
        params,
        name,
        template,
        refusals: Vec::new(),
        calls: Vec::new(),
        types: HashMap::new(),
        lifecycle: Vec::new(),
        references: Vec::new(),
        next_register: None,
        constructions: Vec::new(),
        pending: Vec::new(),
        initializers: Vec::new(),
        postludes: Vec::new(),
        callables: HashMap::new(),
    };
    let made = instance.instantiate(&bindings);
    let Instantiation {
        name,
        template,
        refusals: found,
        calls,
        references,
        ..
    } = instance;
    // A failure is the instance's, naming its template.
    let made = made.map_err(|mut error| {
        error.function.get_or_insert_with(|| template.clone());
        error
    })?;
    specializer.settle(key, made.is_some());
    match made {
        Some(op) => {
            shared.positions.insert(name.clone(), shared.accepted.len());
            shared.accepted.push(Accepted {
                name,
                template,
                op,
                calls,
                references,
            });
        }
        None => shared.refusals.extend(found),
    }
    Ok(())
}

/// What the op walk makes of one op, by upstream's `processOp` dispatch
/// (`Elaborator.cpp:1718`).
enum Site {
    /// An op whose types and attributes close under the instance
    /// (`processGenericOp`).
    Generic,
    /// A `kgen.call` the elaborator binds (`processCallOp`).
    Call(CallOp),
    /// A `kgen.call_indirect`, the direct call of the body its callee value
    /// names, or kept.
    CallIndirect(CallIndirectOp),
    /// A `kgen.call_param` with a receiver, a `mojito.call_method`, or an
    /// operator on a struct, which the elaborator binds as the method call
    /// it is (`processCallOp`).
    MethodCall(Ptr<Operation>),
    /// A `kgen.param_constant` holding a parameter expression or naming a
    /// function (`processParamConstantOp`).
    Constant(ParamConstantOp),
    /// A `pop.global_constant` whose closed value names a function, each
    /// symbol named at its instance (`concretizeSymbolsWithin`).
    GlobalConstant(GlobalConstantOp),
    /// A `mojito.closure_make`, whose callee is named at its instance.
    Closure(ClosureMakeOp),
    /// A `kgen.param_assert` (`processParamAssertOp`).
    Assert(ParamAssertOp),
    /// An `hlcf.comptime_if` (`processComptimeIfOp`).
    ComptimeIf(ComptimeIfOp),
    /// An `hlcf.comptime_for` (`processComptimeForOp`).
    ComptimeFor(ComptimeForOp),
    /// A `pop.simd_shuffle`, whose mask closes to its lanes.
    Shuffle(ShuffleOp),
    /// A `mojito.pointer_convert`, which is `lit.ref_to_pointer` once its
    /// types close to a reference and its own pointer.
    PointerConvert,
    /// A `mojito.field_get`, which reads a field unless it names a value
    /// parameter of its receiver's struct.
    FieldGet(FieldGetOp),
    /// A `mojito.value_copy`, `mojito.value_move`, or `mojito.drop_reg`,
    /// which the instance's member of its type runs.
    Lifecycle(Ptr<Operation>),
    /// A `kgen.call_param` of `Deinitable.__deinit__`'s witness, a destroy
    /// the instance's destructor of its element runs.
    Destroy(CallParamOp),
    /// A `kgen.call_param` of an initializer's witness, which takes no
    /// receiver (`T()`, `T(copy=x)`): one the instance's bindings left open,
    /// folded once its `comptime for` clone binds it.
    Initializer(CallParamOp),
    Refused(Construct, String),
}

/// An initializer witness call a clone's walk met, with the bindings it
/// closes under and the count of lifecycle sites met before it, where the
/// value copy its fold builds takes its place in body order.
struct PendingInitializer {
    call: CallParamOp,
    bindings: Bindings,
    at: usize,
}

/// Whether the walk of a block goes on past a decided `comptime if`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Continues,
    /// Its taken arm left the block.
    Ends,
}

/// What every instance one run builds shares: the generators and the
/// package their bodies come from, and what the run made so far.
struct Shared<'s, 'g> {
    generators: &'s mut GeneratorModule<'g>,
    package: Option<&'s PackageBodies>,
    /// Each accepted instance, in the order it was built.
    accepted: Vec<Accepted>,
    /// Each accepted instance's position in `accepted`, by its name.
    positions: HashMap<String, usize>,
    /// Each construct an instance was refused for, in the order it was
    /// built.
    refusals: Vec<Refusal>,
    /// Whether a fragment's clones run the interpreter's passes
    /// ([`ElaboratorOptions::optimize_interpreter`]).
    optimize_interpreter: bool,
}

/// One instance being made.
struct Instantiation<'e, 'a, 's, 'g> {
    ctx: &'e mut Context,
    specializer: &'e mut Specializer<'a>,
    shared: &'e mut Shared<'s, 'g>,
    params: &'e ExportContext,
    name: String,
    template: String,
    refusals: Vec<Refusal>,
    /// Each call the instance makes of an instance, which takes its
    /// callee's type once the module is rebuilt.
    calls: Vec<(CallOp, String)>,
    /// What each type the instance's body holds closes to under its
    /// bindings, or its refusal.
    types: HashMap<TypeHandle, Result<TypeHandle, (Construct, String)>>,
    /// Each lifecycle op and `kgen.variant_create` the walk met, in body
    /// order.
    lifecycle: Vec<Ptr<Operation>>,
    /// Each lifecycle member a `kgen.variant_create` of the instance names,
    /// and each instance a function value, a global constant, or a closure
    /// of it names, which it references as a call does its callee.
    references: Vec<String>,
    /// The register the next construction counts from, once one is built
    /// or a `comptime if` spliced ([`Self::prime_registers`]).
    next_register: Option<u32>,
    /// Each construction met, built once the walk ends.
    constructions: Vec<Built>,
    /// Each construction the walk of the body or clone it is in has met,
    /// minted once that walk ends ([`Self::mint_constructions`]).
    pending: Vec<Pending>,
    /// Each initializer witness call the walk of the clone it is in has
    /// met, folded once that walk ends ([`Self::fold_clone_initializers`]).
    initializers: Vec<PendingInitializer>,
    /// Each postlude a call the walk bound needs, minted once the
    /// constructions are ([`Self::mint_postludes`]): a result adapter's read
    /// of the reference its member returns, and a `deinit` receiver's spill.
    postludes: Vec<method_calls::Postlude>,
    /// The body each function value the walk named stands for, which a call
    /// through it calls ([`Self::process_call_indirect`]).
    callables: HashMap<Value, String>,
}

/// A constant built at run time, met by the walk, whose construction
/// waits for the walk of its body or clone to end: a body's after the
/// loops it unrolls and a clone's after the loops nested in it.
struct Pending {
    constant: ParamConstantOp,
    /// The constant's closed value and the type it is read at.
    value: (Const, Ty),
    bindings: Bindings,
}

/// The construction built in place of a constant
/// ([`Specializer::construct_constant`]).
struct Built {
    constant: ParamConstantOp,
    /// The register the constant's result is named after.
    dest: u32,
    fragment: Box<MirFunction>,
    /// The instance each call of the fragment names.
    callees: Vec<Option<String>>,
}

/// An instance the elaborator made.
struct Accepted {
    name: String,
    template: String,
    op: Ptr<Operation>,
    calls: Vec<(CallOp, String)>,
    /// The lifecycle members its variant ops name, and the instances its
    /// function values, global constants, and closures name.
    references: Vec<String>,
}

impl Accepted {
    /// Every instance it references: each call's callee, each member a
    /// variant op names, and each instance a function value names.
    fn referenced(&self) -> impl Iterator<Item = &String> {
        self.calls
            .iter()
            .map(|(_, callee)| callee)
            .chain(&self.references)
    }
}

impl Instantiation<'_, '_, '_, '_> {
    /// The instance of its template, demanded under `bindings`, as a
    /// detached `kgen.func`; `None` when it is refused, its refusals
    /// recorded.
    fn instantiate(&mut self, bindings: &Bindings) -> Result<Option<Ptr<Operation>>, MonoError> {
        let reduced = self.specializer.reduced_generator(&self.template, bindings);
        let generator = match (&reduced, self.shared.package) {
            (Some((function, declaration)), _) => self
                .shared
                .generators
                .import_generator(
                    self.ctx,
                    &mojito_symbol::symbol::removed_argument_symbol(&self.template),
                    function,
                    declaration,
                )
                .map(Some),
            (None, Some(bodies)) => {
                package_body_failure(bodies, &self.template).map_or(Ok(()), Err)?;
                self.shared
                    .generators
                    .materialize(self.ctx, bodies, &self.template)
            }
            (None, None) => Ok(self.shared.generators.function(&self.template)),
        };
        let generator = match generator {
            Ok(Some(op)) if Operation::get_op::<GeneratorOp>(op, self.ctx).is_some() => op,
            Ok(_) => {
                self.refuse(
                    Construct::GeneratorImport,
                    format!("`{}` has no generator", self.template),
                );
                return Ok(None);
            }
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(Construct::GeneratorImport, detail);
                return Ok(None);
            }
        };
        let body = generator
            .deref(self.ctx)
            .attributes
            .get::<BodyAttr>(&ATTR_KEY_MOJITO_BODY)
            .cloned();
        let declaration = reduced
            .map(|(_, declaration)| declaration)
            .or_else(|| self.specializer.declaration(&self.template).cloned());
        let declaration = match declaration {
            Some(declaration) => {
                let (template, name) = (self.template.clone(), self.name.clone());
                let closed = self.answered(|specializer| {
                    specializer.close_declaration(&template, &declaration, bindings, &name)
                })?;
                match closed {
                    Ok(declaration) => Some(declaration),
                    Err((construct, detail)) => {
                        self.refuse(construct, format!("the declaration: {detail}"));
                        return Ok(None);
                    }
                }
            }
            None => None,
        };
        let error_slot = body
            .as_ref()
            .map_or(OptionalNumber::Absent, |body| body.error_slot.clone());
        let instance =
            match self.instance_op(generator, declaration.as_ref(), error_slot, bindings)? {
                Ok(instance) => instance,
                Err((construct, detail)) => {
                    self.refuse(construct, detail);
                    return Ok(None);
                }
            };
        self.fold_destroy_witnesses(instance);
        self.fold_initializers(instance, bindings)?;
        self.walk(instance, bindings)?;
        self.initializers.clear();
        if self.refusals.is_empty() {
            self.reject_unconstructed(instance)?;
            self.expand_pack_spreads(instance)?;
        }
        if self.refusals.is_empty() {
            self.discharge_rebinds(instance)?;
            self.check_lane_gathers(instance)?;
        }
        let pending = std::mem::take(&mut self.pending);
        self.mint_constructions(pending)?;
        if self.refusals.is_empty() {
            self.build_constructions();
        }
        if self.refusals.is_empty() {
            self.mint_postludes(instance);
        }
        if self.refusals.is_empty() {
            self.erase_unread_generic_callees(instance);
            self.declare(instance, declaration)?;
            self.lower_lifecycle(instance)?;
        }
        if self.refusals.is_empty() {
            self.check(instance)?;
        }
        if self.refusals.is_empty() {
            Ok(Some(instance))
        } else {
            Operation::erase(instance, self.ctx);
            Ok(None)
        }
    }

    /// Check the built `instance` by the shared check
    /// ([`Specializer::check_instance`]), on its body exported; one that does
    /// not export is refused.
    fn check(&mut self, instance: Ptr<Operation>) -> Result<(), MonoError> {
        match export_body(self.ctx, self.params, instance) {
            Ok((_, function, _)) => {
                self.specializer
                    .check_instance(&self.template, &self.name, &function)
            }
            Err(error) => {
                let detail = format!("the instance does not export: {}", error.disp(self.ctx));
                self.refuse(Construct::NotAGeneratorOp, detail);
                Ok(())
            }
        }
    }

    /// Record the instance's closed `declaration`, declare each struct instance
    /// the types of `instance`'s values and its signature reach, and demand the
    /// lifecycle members its sites run without naming them, its structs
    /// discovered before its sites are named: a drop tears its value down, a
    /// destroy its element, a copy or move relocates its result, and a
    /// `kgen.variant_create` naming no constructor copies its payload in.
    fn declare(
        &mut self,
        instance: Ptr<Operation>,
        declaration: Option<mojito_mir::mir::MirFunctionDeclaration>,
    ) -> Result<(), MonoError> {
        let mut handles = Vec::new();
        for op in std::iter::once(instance).chain(nested_ops(self.ctx, instance)) {
            let operation = op.deref(self.ctx);
            handles.extend(operation.results().map(|result| result.get_type(self.ctx)));
            for region in operation.regions() {
                for block in region.deref(self.ctx).iter(self.ctx) {
                    handles.extend(
                        block
                            .deref(self.ctx)
                            .arguments()
                            .map(|argument| argument.get_type(self.ctx)),
                    );
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        // A destroy's element seeds discovery, as the element its storage
        // intrinsic names does (`push_instruction_types`).
        let destroyed: Vec<Ty> = self
            .lifecycle
            .iter()
            .filter_map(|&site| self.destroyed_element(site))
            .collect();
        let types: Vec<Ty> = handles
            .into_iter()
            .filter(|handle| seen.insert(*handle))
            .filter_map(|handle| export_type(self.ctx, self.params, handle).ok())
            .chain(destroyed)
            .collect();
        self.specializer.declare_instance(&self.name, declaration);
        let (template, name) = (self.template.clone(), self.name.clone());
        let discovered = self.answered(|specializer| {
            specializer.discover_instance_structs(&template, &name, &types)
        })?;
        if let Err((construct, detail)) = discovered {
            self.refuse(construct, format!("a struct its types reach: {detail}"));
            return Ok(());
        }
        let (mut torn_down, mut copied, mut moved) = (Vec::new(), Vec::new(), Vec::new());
        for &site in &self.lifecycle {
            if let Some(element) = self.destroyed_element(site) {
                torn_down.push(element);
                continue;
            }
            let operation = site.deref(self.ctx);
            let (value, into) = if Operation::is_op::<DropRegOp>(site, self.ctx) {
                (operation.get_operand(0), &mut torn_down)
            } else if Operation::is_op::<ValueMoveOp>(site, self.ctx) {
                (operation.get_result(0), &mut moved)
            } else if Operation::is_op::<ValueCopyOp>(site, self.ctx) {
                (operation.get_result(0), &mut copied)
            } else if constructor(self.ctx, site).is_none() {
                (operation.get_operand(0), &mut copied)
            } else {
                continue;
            };
            into.extend(export_type(self.ctx, self.params, value.get_type(self.ctx)).ok());
        }
        let demanded = self.answered(|specializer| {
            specializer.demand_lifecycle_members(&template, &torn_down, (&copied, &moved), &types)
        })?;
        if let Err((construct, detail)) = demanded {
            self.refuse(construct, format!("a lifecycle member it runs: {detail}"));
        }
        Ok(())
    }

    /// Lower each lifecycle op the walk met to the call of the member its type
    /// names in the instance, in turn: every destroy first, in MIR's order
    /// (`lower_instance_consumes`), then each one destroyed by its parts
    /// (`expand_by_type_drops`, [`Self::destroy_by_parts`]), then every drop
    /// (`lower_drops`), then every copy and move (`lower_copies_and_moves`),
    /// then each copy constructor's call taking a memory-only value in a
    /// register spilled (`address_copied_values`), then each site whose member
    /// runs no code forwarded. A drop of a register the instance ends by its
    /// parts, and a site naming a member it cannot call, are refused.
    fn lower_lifecycle(&mut self, instance: Ptr<Operation>) -> Result<(), MonoError> {
        let declarations = MirDeclarations::default();
        let types = TrivialTypes::new(declarations);
        let callees = Callees::default();
        let constants = |_: &Context, _: Value| None;
        let adaptor = FoldAdaptor::new(&types, &callees, &constants);
        let first = named_register_bound(self.ctx, instance).max(self.next_register);
        let mut rewriter = PatternRewriter::numbered_from(adaptor, first);
        let sites = std::mem::take(&mut self.lifecycle);
        let mut named = Vec::with_capacity(sites.len());
        let template = self.template.clone();
        for site in sites {
            let Some((ty, member)) = self.lifecycle_site(site) else {
                continue;
            };
            let instance =
                self.answered(|specializer| specializer.lifecycle_member(&template, &ty, member))?;
            match instance {
                Ok(instance) => named.push((site, ty, instance)),
                Err((construct, detail)) => {
                    self.refuse(construct, format!("`{member}` of `{ty}`: {detail}"));
                }
            }
        }
        let (creates, named): (Vec<_>, Vec<_>) = named
            .into_iter()
            .partition(|(site, ..)| Operation::is_op::<VariantCreateOp>(*site, self.ctx));
        for (site, _, member) in creates {
            set_constructor(
                self.ctx,
                site,
                member
                    .as_deref()
                    .map(|member| member_symbol(self.ctx, member)),
            );
            self.references.extend(member);
        }
        let (mut destroys, named): (Vec<_>, Vec<_>) = named
            .into_iter()
            .partition(|(site, ..)| Operation::is_op::<CallParamOp>(*site, self.ctx));
        if !destroys.is_empty() {
            let order: HashMap<Ptr<Operation>, usize> = mir_ordered_ops(self.ctx, instance)
                .into_iter()
                .enumerate()
                .map(|(position, op)| (op, position))
                .collect();
            destroys.sort_by_key(|(site, ..)| order.get(site).copied());
        }
        let mut by_parts = Vec::new();
        for (site, ty, member) in destroys {
            if let Some(call) = Operation::get_op::<CallParamOp>(site, self.ctx) {
                self.lower_destroy_site(&mut rewriter, call, (ty, member), &mut by_parts);
            }
        }
        self.destroy_by_parts(&mut rewriter, by_parts)?;
        // A copy of `Variant` storage naming no constructor whose copy runs
        // code copies its payload by the constructor each alternative
        // names, in MIR's order, as `expand_by_type_copies` does.
        let (mut copies, named): (Vec<_>, Vec<_>) =
            named.into_iter().partition(|(site, ty, member)| {
                member.is_none()
                    && matches!(ty.kind(), TyKind::Variant(_))
                    && Operation::is_op::<ValueCopyOp>(*site, self.ctx)
                    && !self.specializer.copy_runs_no_code(ty)
            });
        if !copies.is_empty() {
            let order: HashMap<Ptr<Operation>, usize> = mir_ordered_ops(self.ctx, instance)
                .into_iter()
                .enumerate()
                .map(|(position, op)| (op, position))
                .collect();
            copies.sort_by_key(|(site, ..)| order.get(site).copied());
        }
        let copies = copies
            .into_iter()
            .filter_map(|(site, ty, _)| {
                Some((Operation::get_op::<ValueCopyOp>(site, self.ctx)?, ty))
            })
            .collect();
        self.copy_by_parts(&mut rewriter, copies)?;
        let (drops, uses): (Vec<_>, Vec<_>) = named
            .into_iter()
            .partition(|(site, ..)| Operation::is_op::<DropRegOp>(*site, self.ctx));
        for (site, ty, member) in drops {
            if let Some(drop) = Operation::get_op::<DropRegOp>(site, self.ctx) {
                self.lower_drop_site(&mut rewriter, drop, &ty, member.as_deref());
            }
        }
        let mut forwarded = Vec::new();
        for (site, ty, member) in uses {
            let Some(member) = member else {
                let forwards = Operation::is_op::<ValueMoveOp>(site, self.ctx)
                    || self.specializer.copy_runs_no_code(&ty) && same_operand_type(self.ctx, site);
                if forwards {
                    forwarded.push(site);
                }
                continue;
            };
            let callable =
                self.specializer
                    .member_declaration(&member)
                    .is_some_and(|declaration| {
                        mojito_mir::mir::constructs_from_one_value(&member, declaration)
                    });
            if !callable {
                self.refuse(
                    Construct::NotAGeneratorOp,
                    format!(
                        "`{}` names `{member}`, which takes no one value",
                        Operation::get_opid(site, self.ctx)
                    ),
                );
                continue;
            }
            let callee = member_symbol(self.ctx, &member);
            let call = if let Some(moved) = Operation::get_op::<ValueMoveOp>(site, self.ctx) {
                Ok(lower_move(self.ctx, &rewriter, moved, callee))
            } else if let Some(copied) = Operation::get_op::<ValueCopyOp>(site, self.ctx) {
                let source = copy_source(self.ctx, &rewriter, copied);
                lower_copy(self.ctx, &mut rewriter, copied, callee, source)
            } else {
                continue;
            };
            match call {
                Ok(call) => self.calls.push((call, member)),
                Err(error) => {
                    let detail = error.disp(self.ctx).to_string();
                    self.refuse(Construct::NotAGeneratorOp, detail);
                }
            }
        }
        self.address_copied_values(&mut rewriter, instance);
        for site in forwarded {
            forward(self.ctx, site);
        }
        Ok(())
    }

    /// The type of the value the lifecycle op `site` copies, moves, drops, or
    /// destroys, and the member that runs on it: a copy's or move's result
    /// type, a drop's operand type, a destroy's witness type, and the payload a
    /// `kgen.variant_create` moves in.
    fn lifecycle_site(&mut self, site: Ptr<Operation>) -> Option<(Ty, &'static str)> {
        if let Some(call) = Operation::get_op::<CallParamOp>(site, self.ctx) {
            let element = call.callee(self.ctx).map(|witness| witness.type_value);
            return match element.map(|element| export_type(self.ctx, self.params, element)) {
                Some(Ok(ty)) => Some((ty, "__deinit__")),
                Some(Err(error)) => {
                    let detail = error.disp(self.ctx).to_string();
                    self.refuse(Construct::NotAGeneratorOp, detail);
                    None
                }
                None => {
                    self.refuse(
                        Construct::NotAGeneratorOp,
                        "a destroy witness call without its witness".to_string(),
                    );
                    None
                }
            };
        }
        let operation = site.deref(self.ctx);
        let (value, member) = if Operation::is_op::<DropRegOp>(site, self.ctx) {
            (operation.get_operand(0), "__deinit__")
        } else if Operation::is_op::<VariantCreateOp>(site, self.ctx) {
            (operation.get_operand(0), "__moveinit__")
        } else if Operation::is_op::<ValueMoveOp>(site, self.ctx) {
            (operation.get_result(0), "__moveinit__")
        } else {
            (operation.get_result(0), "__copyinit__")
        };
        drop(operation);
        match export_type(self.ctx, self.params, value.get_type(self.ctx)) {
            Ok(ty) => Some((ty, member)),
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(Construct::NotAGeneratorOp, detail);
                None
            }
        }
    }

    /// Lower the destroy `call` of an element of `ty` naming `destructor`, or
    /// none, by the shared decision ([`Specializer::destroy_lowering`]): the
    /// destructor's call, `none`, or the element read and dropped, its drop
    /// lowered as any other naming no destructor. One destroyed by its parts
    /// joins `by_parts`, destroyed once every destroy is lowered
    /// ([`Self::destroy_by_parts`]).
    fn lower_destroy_site(
        &mut self,
        rewriter: &mut PatternRewriter<'_>,
        call: CallParamOp,
        (ty, destructor): (Ty, Option<String>),
        by_parts: &mut Vec<(CallParamOp, Ty)>,
    ) {
        let ty = &ty;
        let lowering = self.specializer.destroy_lowering(ty, destructor.as_deref());
        let destroy = match (lowering, &destructor) {
            (
                DestroyLowering::CallReading | DestroyLowering::CallThroughReference,
                Some(destructor),
            ) => Destroy::Call {
                destructor: member_symbol(self.ctx, destructor),
                reading: lowering == DestroyLowering::CallReading,
            },
            (DestroyLowering::Nothing, _) => Destroy::Nothing,
            (DestroyLowering::ReadAndDrop, _) => Destroy::ReadAndDrop,
            (DestroyLowering::Stays, None) => {
                by_parts.push((call, ty.clone()));
                return;
            }
            (lowering, _) => {
                self.refuse(
                    Construct::NotAGeneratorOp,
                    format!("an instance's destroy of `{ty}` lowered as {lowering:?}"),
                );
                return;
            }
        };
        match lower_destroy(self.ctx, rewriter, call, destroy) {
            Ok(LoweredDestroy::Call(call)) => self.calls.extend(destructor.map(|d| (call, d))),
            Ok(LoweredDestroy::Drop(drop)) => self.lower_drop_site(rewriter, drop, ty, None),
            Ok(LoweredDestroy::Nothing) => {}
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(Construct::NotAGeneratorOp, detail);
            }
        }
    }

    /// Lower the `mojito.drop_reg` `drop` of a value of `ty`: the call of
    /// its `destructor`, or nothing where its death runs no code; a death
    /// that ends by the value's parts, which no corpus program reaches, is
    /// refused.
    fn lower_drop_site(
        &mut self,
        rewriter: &mut PatternRewriter<'_>,
        drop: DropRegOp,
        ty: &Ty,
        destructor: Option<&str>,
    ) {
        let Some(destructor) = destructor else {
            if self.specializer.drop_runs_no_code(ty) || !self.specializer.owned_register(ty) {
                Operation::erase(drop.get_operation(), self.ctx);
            } else {
                self.refuse(
                    Construct::DropByParts,
                    format!("`mojito.drop_reg` of `{ty}` names no destructor"),
                );
            }
            return;
        };
        let callee = member_symbol(self.ctx, destructor);
        match lower_drop(self.ctx, rewriter, drop, callee) {
            Ok(call) => self.calls.push((call, destructor.to_string())),
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(Construct::NotAGeneratorOp, detail);
            }
        }
    }

    /// Spill the value each copy constructor's call of `instance` takes in
    /// a register of a memory-only type that is no reference.
    fn address_copied_values(
        &mut self,
        rewriter: &mut PatternRewriter<'_>,
        instance: Ptr<Operation>,
    ) {
        let calls: Vec<CallOp> = nested_ops(self.ctx, instance)
            .into_iter()
            .filter_map(|op| Operation::get_op::<CallOp>(op, self.ctx))
            .collect();
        for call in calls {
            let copies = call.callee(self.ctx).is_some_and(|callee| {
                self.specializer
                    .member_declaration(&callee.symbol)
                    .is_some_and(|declaration| {
                        mojito_symbol::symbol::split_method_symbol(&declaration.lowered_name)
                            .is_some_and(|(_, member)| member.starts_with("__copyinit__"))
                            && mojito_mir::mir::returns_out_self(
                                &declaration.lowered_name,
                                declaration,
                            )
                    })
            });
            let [operand] = call.arguments(self.ctx)[..] else {
                continue;
            };
            if !copies {
                continue;
            }
            let Ok(ty) = export_type(self.ctx, self.params, operand.get_type(self.ctx)) else {
                continue;
            };
            if matches!(ty.kind(), TyKind::Ref(_)) || self.specializer.register_passable(&ty) {
                continue;
            }
            if let Err(error) = spill_copied_value(self.ctx, rewriter, call, &ty) {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(Construct::NotAGeneratorOp, detail);
            }
        }
    }

    /// Mint the index constant of each destroy through `Deinitable`'s
    /// witness `instance` holds, in MIR's order, before the walk: the
    /// constants take the registers right past the template's, and every
    /// register the walk counts follows them.
    fn fold_destroy_witnesses(&mut self, instance: Ptr<Operation>) {
        let calls: Vec<CallParamOp> = mir_ordered_ops(self.ctx, instance)
            .into_iter()
            .filter_map(|op| destroy_witness(self.ctx, op))
            .collect();
        if calls.is_empty() {
            return;
        }
        let types = TrivialTypes::new(MirDeclarations::default());
        let callees = Callees::default();
        let constants = |_: &Context, _: Value| None;
        let adaptor = FoldAdaptor::new(&types, &callees, &constants);
        let first = named_register_bound(self.ctx, instance);
        let mut rewriter = PatternRewriter::numbered_from(adaptor, first);
        for call in calls {
            if let Err(error) = fold_destroy_witness(self.ctx, &mut rewriter, call) {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(Construct::NotAGeneratorOp, detail);
            }
        }
    }

    /// Close the witness type of the destroy `call` under `bindings`, as
    /// upstream's `processOp` closes a `kgen.call_param`'s callee, and keep
    /// the destroy as a lifecycle site, lowered once the instance names its
    /// destructor.
    fn process_destroy(&mut self, call: CallParamOp, bindings: &Bindings) -> Result<(), MonoError> {
        let Some(witness) = call.callee(self.ctx) else {
            self.refuse(
                Construct::NotAGeneratorOp,
                "a destroy witness call without its witness".to_string(),
            );
            return Ok(());
        };
        match self.close_handle(witness.type_value, bindings)? {
            Ok(closed) => {
                if closed != witness.type_value {
                    call.set_callee_type(self.ctx, closed);
                }
                self.lifecycle.push(call.get_operation());
            }
            Err((construct, detail)) => self.refuse(construct, detail),
        }
        Ok(())
    }

    /// The element the destroy `site` destroys, as its witness names it;
    /// `None` for any other site.
    fn destroyed_element(&self, site: Ptr<Operation>) -> Option<Ty> {
        let witness = Operation::get_op::<CallParamOp>(site, self.ctx)?.callee(self.ctx)?;
        export_type(self.ctx, self.params, witness.type_value).ok()
    }

    /// Judge and erase every `kgen.rebind` of `instance` once its walk has
    /// closed every type, as upstream's `processRebindOp`
    /// (`Elaborator.cpp:235`) does, after the loops are unrolled and before
    /// the instance's own constructions are minted: the values the rewrite
    /// mints take the registers past the instance's. A mismatch fails the
    /// run in the pin's words ([`Specializer::rebind_mismatch`]); a shape no
    /// program reaches is refused.
    fn discharge_rebinds(&mut self, instance: Ptr<Operation>) -> Result<(), MonoError> {
        self.prime_registers(instance);
        let declarations = MirDeclarations::default();
        let types = TrivialTypes::new(declarations);
        let callees = Callees::default();
        let constants = |_: &Context, _: Value| None;
        let adaptor = FoldAdaptor::new(&types, &callees, &constants);
        let mut rewriter = PatternRewriter::numbered_from(adaptor, self.next_register);
        let specializer = &*self.specializer;
        let judge = |input: &Ty, result: &Ty| specializer.rebind_types_agree(input, result);
        match discharge_rebinds(self.ctx, &mut rewriter, instance, self.params, &judge) {
            Ok(()) => {
                self.next_register = rewriter.next_register();
                Ok(())
            }
            Err(Undischarged::Mismatch(input, result)) => {
                Err(self
                    .specializer
                    .rebind_mismatch(&self.template, &input, &result))
            }
            Err(Undischarged::Refused(detail)) => {
                self.refuse(Construct::Rebind, detail);
                Ok(())
            }
        }
    }

    /// Check each lane gather of `instance` once its types are concrete, in
    /// MIR's order, as the pin's verifier checks them: a two-operand
    /// `pop.simd_shuffle` with a known mask, and a `pop.array_get` or
    /// `pop.array_replace` with a known index. A broken bound fails the run
    /// ([`Specializer::check_shuffle`], [`Specializer::check_array_index`]).
    fn check_lane_gathers(&self, instance: Ptr<Operation>) -> Result<(), MonoError> {
        let ctx = &*self.ctx;
        let ty = |value: Value| export_type(ctx, self.params, value.get_type(ctx)).ok();
        for op in mir_ordered_ops(ctx, instance) {
            let operation = op.deref(ctx);
            if let Some(shuffle) = Operation::get_op::<ShuffleOp>(op, ctx) {
                let Some(Ok(LaneMask::Known(lanes))) = shuffle
                    .mask(ctx)
                    .map(|mask| export_mask(ctx, self.params, &mask))
                else {
                    continue;
                };
                let dest = ty(operation.get_result(0));
                let value = ty(operation.get_operand(0));
                self.specializer.check_shuffle(
                    &self.template,
                    dest.as_ref(),
                    value.as_ref(),
                    &lanes,
                )?;
                continue;
            }
            let (name, index, array) = if let Some(get) = Operation::get_op::<ArrayGetOp>(op, ctx) {
                ("get", get.index(ctx), operation.get_operand(0))
            } else if let Some(replace) = Operation::get_op::<ArrayReplaceOp>(op, ctx) {
                ("replace", replace.index(ctx), operation.get_operand(1))
            } else {
                continue;
            };
            let Some(Ok(index)) = index.map(|index| export_constant(ctx, self.params, &index))
            else {
                continue;
            };
            self.specializer
                .check_array_index(&self.template, name, ty(array).as_ref(), &index)?;
        }
        Ok(())
    }

    /// Walk the ops the regions of `op` hold, each before its own regions,
    /// as upstream's `specializeGenerator` processes each op it lists
    /// (`Elaborator.cpp:1914`), one block at a time ([`Self::walk_block`]).
    fn walk(&mut self, op: Ptr<Operation>, bindings: &Bindings) -> Result<(), MonoError> {
        let regions: Vec<_> = op.deref(self.ctx).regions().collect();
        for region in regions {
            let blocks: Vec<_> = region.deref(self.ctx).iter(self.ctx).collect();
            for block in blocks {
                self.walk_block(block, bindings)?;
            }
        }
        Ok(())
    }

    /// Walk the ops of `block`: close each block argument's and each result's
    /// type under `bindings`, then process the op by its kind: close a
    /// parameter constant, decide an assertion, bind a direct call, decide a
    /// `comptime if` and splice its taken arm ([`Self::process_comptime_if`]),
    /// and refuse each other construct. The walk ends where a taken arm leaves
    /// the block. A refused op's regions are not walked, since they are
    /// elaborated only once the op is decided (each iteration of a
    /// `comptime for`), nor is what follows a refused compile-time op one of
    /// whose regions may leave the block.
    fn walk_block(&mut self, block: Ptr<BasicBlock>, bindings: &Bindings) -> Result<(), MonoError> {
        let arguments: Vec<Value> = block.deref(self.ctx).arguments().collect();
        for argument in arguments {
            self.close_value_type(argument, bindings)?;
        }
        let ops: Vec<_> = block.deref(self.ctx).iter(self.ctx).collect();
        for inner in ops {
            let results: Vec<Value> = inner.deref(self.ctx).results().collect();
            for result in results {
                self.close_value_type(result, bindings)?;
            }
            match classify(self.ctx, self.params, inner) {
                Site::Generic => self.process_generic(inner, bindings)?,
                Site::Call(call) => self.bind_call(call, bindings)?,
                Site::CallIndirect(call) => self.process_call_indirect(call, bindings)?,
                Site::MethodCall(op) => {
                    if !self.process_method_call(op, bindings)? {
                        self.process_generic(op, bindings)?;
                    }
                }
                Site::Constant(constant) => {
                    if self.process_constant(constant, bindings)? {
                        self.process_attributes(inner, bindings)?;
                    }
                }
                Site::GlobalConstant(global) => {
                    self.process_global_constant(global, bindings)?;
                }
                Site::Closure(closure) => self.process_closure(closure, bindings)?,
                Site::Assert(assert) => self.process_assert(assert, bindings)?,
                Site::ComptimeIf(op) => {
                    if self.process_comptime_if(op, bindings)? == Flow::Ends {
                        break;
                    }
                }
                Site::ComptimeFor(op) => {
                    if self.process_comptime_for(op, bindings)? == Flow::Ends {
                        break;
                    }
                }
                Site::Shuffle(shuffle) => {
                    if self.process_shuffle(shuffle, bindings)? {
                        self.process_attributes(inner, bindings)?;
                    }
                }
                Site::PointerConvert => {
                    self.process_attributes(inner, bindings)?;
                    repick_pointer_conversion(self.ctx, inner);
                }
                Site::FieldGet(field) => {
                    self.check_field_get(field);
                    self.process_attributes(inner, bindings)?;
                }
                Site::Lifecycle(site) => self.lifecycle.push(site),
                Site::Destroy(call) => self.process_destroy(call, bindings)?,
                Site::Initializer(call) => self.initializers.push(PendingInitializer {
                    call,
                    bindings: bindings.clone(),
                    at: self.lifecycle.len(),
                }),
                Site::Refused(construct, detail) => self.refuse(construct, detail),
            }
        }
        Ok(())
    }

    /// Close the types and attributes of `op` and walk its regions, as
    /// upstream's `processGenericOp` does; a `kgen.variant_create` is a
    /// lifecycle site.
    fn process_generic(
        &mut self,
        op: Ptr<Operation>,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        self.process_attributes(op, bindings)?;
        if Operation::is_op::<VariantCreateOp>(op, self.ctx) {
            self.lifecycle.push(op);
        }
        self.walk(op, bindings)
    }

    /// Decide the `comptime if` `op` under `bindings` and splice its taken arm
    /// where it stood, as upstream's `processComptimeIfOp`
    /// (`Elaborator.cpp:1084`) does: the first condition that holds picks its
    /// arm, else the `else` region; the arm's ops are walked, then moved before
    /// `op`. An arm ending in `hlcf.comptime_yield` gives the op's results its
    /// values; one ending in any other terminator ends the block, whose ops
    /// after `op` go, their assertions decided first ([`dead_tail_asserts`]),
    /// since the instance still judges them. A condition only running an
    /// application decides is refused when its fragment reaches a refused
    /// instance, its arms unwalked. Whether the block goes on past `op`.
    fn process_comptime_if(
        &mut self,
        op: ComptimeIfOp,
        bindings: &Bindings,
    ) -> Result<Flow, MonoError> {
        let operation = op.get_operation();
        let conds = op.conds(self.ctx).and_then(|conds| {
            conds
                .iter()
                .map(|cond| export_const(self.ctx, self.params, cond).ok())
                .collect::<Option<Vec<_>>>()
        });
        let undecided = |this: &Self| {
            if may_leave(this.ctx, operation) {
                Flow::Ends
            } else {
                Flow::Continues
            }
        };
        let Some(conds) = conds else {
            self.refuse(
                Construct::NotAGeneratorOp,
                "an `hlcf.comptime_if` whose conditions do not export".to_string(),
            );
            return Ok(undecided(self));
        };
        let template = self.template.clone();
        let arm = match self
            .answered(|specializer| specializer.decide_comptime_if(&template, &conds, bindings))?
        {
            Ok(arm) => arm.unwrap_or(conds.len()),
            Err((construct, detail)) => {
                self.refuse(construct, format!("`hlcf.comptime_if`: {detail}"));
                return Ok(undecided(self));
            }
        };
        let live = operation
            .deref(self.ctx)
            .regions()
            .nth(arm)
            .and_then(|region| region.deref(self.ctx).get_head());
        let Some(live) = live else {
            self.refuse(
                Construct::NotAGeneratorOp,
                format!("an `hlcf.comptime_if` without its arm {arm}"),
            );
            return Ok(undecided(self));
        };
        self.walk_block(live, bindings)?;
        let Some(term) = live.deref(self.ctx).get_tail() else {
            self.refuse(
                Construct::NotAGeneratorOp,
                format!("an `hlcf.comptime_if` whose arm {arm} has no terminator"),
            );
            return Ok(Flow::Ends);
        };
        let yields = Operation::is_op::<ComptimeYieldOp>(term, self.ctx);
        if !yields {
            for assert in dead_tail_asserts(self.ctx, self.params, operation) {
                self.process_assert(assert, bindings)?;
            }
        }
        self.prime_registers(operation);
        replace_with_region(self.ctx, operation, live);
        Ok(if yields { Flow::Continues } else { Flow::Ends })
    }

    /// Count the registers a construction mints from the instance's body
    /// before a splice drops a region, so they follow the registers of its
    /// template, untaken arms included.
    fn prime_registers(&mut self, op: Ptr<Operation>) {
        if self.next_register.is_some() {
            return;
        }
        let mut function = op;
        while let Some(parent) = function.deref(self.ctx).get_parent_op(self.ctx) {
            function = parent;
        }
        self.next_register = named_register_bound(self.ctx, function);
    }

    /// Close the type of `value` under `bindings`, as upstream's
    /// `processGenericOp` concretizes every result and block-argument
    /// type, or refuse it.
    fn close_value_type(&mut self, value: Value, bindings: &Bindings) -> Result<(), MonoError> {
        let handle = value.get_type(self.ctx);
        match self.close_handle(handle, bindings)? {
            Ok(closed) if closed != handle => value.set_type(self.ctx, closed),
            Ok(_) => {}
            Err((construct, detail)) => self.refuse(construct, detail),
        }
        Ok(())
    }

    /// The type `handle` closes to under `bindings`
    /// ([`Specializer::close_type`]), a compile-time application it applies run
    /// ([`Self::answered`]), or its refusal: a substitution that fails, an
    /// application whose fragment reaches a refused instance, or a closed type
    /// the dialects do not import.
    fn close_handle(
        &mut self,
        handle: TypeHandle,
        bindings: &Bindings,
    ) -> Result<Result<TypeHandle, (Construct, String)>, MonoError> {
        if let Some(closed) = self.types.get(&handle) {
            return Ok(closed.clone());
        }
        let closed = match export_type(self.ctx, self.params, handle) {
            Err(error) => Err((Construct::NotAGeneratorOp, error.disp(self.ctx).to_string())),
            Ok(ty) => {
                let template = self.template.clone();
                // A substitution's failure is the type's refusal; only a
                // fragment member's build failing ends the run.
                let closed = self.answered(|specializer| {
                    Ok(match specializer.close_type(&template, &ty, bindings) {
                        Ok(Closed::Value(closed)) => Closed::Value(Ok(closed)),
                        Ok(Closed::Blocked(blocker)) => Closed::Blocked(blocker),
                        Err(error) => Closed::Value(Err(error)),
                    })
                })?;
                match closed {
                    Ok(Err(error)) => Err((Construct::SubstitutedType, format!("`{ty}`: {error}"))),
                    Err((construct, detail)) => Err((construct, format!("`{ty}`: {detail}"))),
                    Ok(Ok(closed)) if closed == ty => Ok(handle),
                    Ok(Ok(closed)) => import_type(self.ctx, &closed).map_err(|error| {
                        (
                            Construct::SubstitutedType,
                            format!("`{ty}` is `{closed}`: {}", error.disp(self.ctx)),
                        )
                    }),
                }
            }
        };
        self.types.insert(handle, closed.clone());
        Ok(closed)
    }

    /// Close the `kgen.param_constant` `constant`'s value under `bindings`
    /// and retype its result by it, as upstream's `processParamConstantOp`
    /// does (`Elaborator.cpp:649`): the shared answer for it
    /// ([`Specializer::close_constant`]), a compile-time application it
    /// applies run ([`Self::answered`]), or the refusal of one whose
    /// fragment reaches a refused instance, or of one the instance leaves
    /// open. A value built at run time is its construction instead
    /// ([`Self::construct_constant`]). Whether it closed to a constant.
    fn process_constant(
        &mut self,
        constant: ParamConstantOp,
        bindings: &Bindings,
    ) -> Result<bool, MonoError> {
        let ctx = &*self.ctx;
        let result = constant.get_result(ctx);
        let result_type = result.get_type(ctx);
        let value = match constant.constant(ctx).map(|value| {
            (
                value.value.ty(ctx),
                export_constant(ctx, self.params, &value),
            )
        }) {
            Some((_, Ok(Const::Param(value)))) => value,
            Some((_, Ok(k))) if names_function(&k) => {
                return self.set_function_value(constant, k, bindings);
            }
            // A closed value keeps the type its template spelled it at,
            // which the instance closes with the result's, as upstream's
            // `processParamConstantOp` retypes the attribute.
            Some((ty, Ok(k))) if ty != result_type => {
                return Ok(self.retype_constant(constant, &k, result_type));
            }
            _ => return Ok(true),
        };
        let ty = export_type(ctx, self.params, result_type).ok();
        let template = self.template.clone();
        let answer = self.answered(|specializer| {
            specializer.close_constant(&template, &value, bindings, ty.as_ref())
        })?;
        let k = match answer {
            Err((construct, detail)) => {
                self.refuse(
                    construct,
                    format!("`kgen.param_constant` of `{value}`: {detail}"),
                );
                return Ok(false);
            }
            Ok(None) => {
                self.refuse(
                    Construct::ParameterConstant,
                    format!("`kgen.param_constant` of `{value}` stays open"),
                );
                return Ok(false);
            }
            Ok(Some(k)) if names_function(&k) => {
                return self.set_function_value(constant, k, bindings);
            }
            Ok(Some(k)) => k,
        };
        if let Some(ty) = &ty
            && Specializer::constructs_constant(&k, ty)
            && value_register(self.ctx, result).is_ok()
        {
            self.prime_registers(constant.get_operation());
            self.pending.push(Pending {
                constant,
                value: (k, ty.clone()),
                bindings: bindings.clone(),
            });
            return Ok(false);
        }
        match import_constant(self.ctx, &k, result_type) {
            Ok(closed) => {
                let retyped = closed.value.ty(self.ctx);
                constant.set_constant(self.ctx, closed);
                result.set_type(self.ctx, retyped);
                Ok(true)
            }
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(
                    Construct::ParameterConstant,
                    format!("`kgen.param_constant` of `{value}` closes to `{k:?}`: {detail}"),
                );
                Ok(false)
            }
        }
    }

    /// Mint each of the constructions `pending` in turn, each a reflected
    /// name list read at an `Array`
    /// ([`Specializer::construct_constant`]), once the walk of the body or
    /// clone that holds it ends: over registers past the instance's count,
    /// each call it makes bound and its instance demanded. Its ops replace
    /// the constant once the instance's walk ends
    /// ([`Self::build_constructions`]).
    fn mint_constructions(&mut self, pending: Vec<Pending>) -> Result<(), MonoError> {
        for Pending {
            constant,
            value: (k, ty),
            bindings,
        } in pending
        {
            self.construct_constant(constant, (&k, &ty), &bindings)?;
        }
        Ok(())
    }

    /// Mint the construction of the closed `k` of `constant`, read at the
    /// type `ty`. A construction whose call binds as no direct call the
    /// elaborator makes is refused, as that call is.
    fn construct_constant(
        &mut self,
        constant: ParamConstantOp,
        (k, ty): (&Const, &Ty),
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let ctx = &*self.ctx;
        let result = constant.get_result(ctx);
        let Ok(dest) = value_register(ctx, result) else {
            return Ok(());
        };
        self.prime_registers(constant.get_operation());
        let first_register = self.next_register.unwrap_or(0);
        let template = self.template.clone();
        let construction = self.answered(|specializer| {
            Ok(
                match specializer.construct_constant(
                    &template,
                    (k, ty),
                    bindings,
                    (Reg(dest), first_register),
                )? {
                    Some(Construction::Blocked(blocker)) => Closed::Blocked(blocker),
                    construction => Closed::Value(construction),
                },
            )
        })?;
        match construction {
            Err((construct, detail)) => {
                self.refuse(construct, format!("constructing `{ty}`: {detail}"));
            }
            Ok(None) => {}
            Ok(Some(Construction::Built { fragment, callees })) => {
                self.next_register = Some(fragment.n_regs);
                self.constructions.push(Built {
                    constant,
                    dest,
                    fragment,
                    callees,
                });
            }
            Ok(Some(Construction::Blocked(_))) => {}
        }
        Ok(())
    }

    /// Build each construction the walk met in place of its constant: its ops
    /// imported before the constant, each at the constant's location and the
    /// constant's register's span on the value defining it, each call naming
    /// the instance it binds, and every use of the constant that value's.
    fn build_constructions(&mut self) {
        for built in std::mem::take(&mut self.constructions) {
            let op = built.constant.get_operation();
            let imported = match self.shared.generators.import_ops(
                self.ctx,
                &self.template,
                &built.fragment,
                op,
                &HashMap::new(),
            ) {
                Ok(imported) => imported,
                Err(error) => {
                    let detail = error.disp(self.ctx).to_string();
                    self.refuse(Construct::NotAGeneratorOp, detail);
                    continue;
                }
            };
            let ctx = &mut *self.ctx;
            let result = built.constant.get_result(ctx);
            let Some(&value) = imported.values.get(&built.dest) else {
                self.refuse(
                    Construct::NotAGeneratorOp,
                    format!("a construction defines no `%r{}`", built.dest),
                );
                continue;
            };
            locate_imported(ctx, &imported.ops, op, Some((result, value)));
            let calls = imported
                .ops
                .iter()
                .filter_map(|&new| Operation::get_op::<CallOp>(new, ctx));
            for (call, instance) in calls.zip(built.callees) {
                let (Some(instance), Some(callee), Some(gap)) =
                    (instance, call.callee(ctx), call.gap(ctx))
                else {
                    continue;
                };
                call.set_callee(
                    ctx,
                    FuncSymbolAttr {
                        symbol: instance.clone(),
                        arguments: Vec::new(),
                        signature: callee.signature,
                    },
                    CallAttr {
                        receiver: OptionalType::Absent,
                        spread: gap.spread,
                        param_args: Vec::new(),
                    },
                );
                self.calls.push((call, instance));
            }
            result.replace_all_uses_with(ctx, &value);
            Operation::erase(op, ctx);
        }
    }

    /// Set the closed `k` back on `constant` at the closed `result_type`,
    /// or refuse a value the dialects do not hold at it. Whether it
    /// closed.
    fn retype_constant(
        &mut self,
        constant: ParamConstantOp,
        k: &Const,
        result_type: TypeHandle,
    ) -> bool {
        match import_constant(self.ctx, k, result_type) {
            Ok(closed) => {
                constant.set_constant(self.ctx, closed);
                true
            }
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(
                    Construct::ParameterConstant,
                    format!("`kgen.param_constant` of `{k:?}`: {detail}"),
                );
                false
            }
        }
    }

    /// Close the `pop.simd_shuffle` `shuffle`'s mask under `bindings` to
    /// its lanes ([`Specializer::close_mask`]), a compile-time application
    /// it applies run, or refuse it. Whether it closed.
    fn process_shuffle(
        &mut self,
        shuffle: ShuffleOp,
        bindings: &Bindings,
    ) -> Result<bool, MonoError> {
        let ctx = &*self.ctx;
        let mask = shuffle
            .mask(ctx)
            .map(|mask| export_mask(ctx, self.params, &mask));
        let expr = match mask {
            Some(Ok(LaneMask::Known(_))) => return Ok(true),
            Some(Ok(LaneMask::Attribute(expr))) => expr,
            Some(Err(error)) => {
                let detail = error.disp(ctx).to_string();
                self.refuse(Construct::NotAGeneratorOp, detail);
                return Ok(false);
            }
            None => {
                self.refuse(
                    Construct::NotAGeneratorOp,
                    "a `pop.simd_shuffle` without its mask".to_string(),
                );
                return Ok(false);
            }
        };
        let template = self.template.clone();
        let lanes = match self
            .answered(|specializer| specializer.close_mask(&template, &expr, bindings))?
        {
            Ok(Some(lanes)) => lanes,
            Ok(None) => {
                self.refuse(
                    Construct::ParameterAttribute,
                    format!("`pop.simd_shuffle`'s `mask` holds `{expr}`"),
                );
                return Ok(false);
            }
            Err((construct, detail)) => {
                self.refuse(construct, format!("`pop.simd_shuffle`'s `mask`: {detail}"));
                return Ok(false);
            }
        };
        match import_mask(self.ctx, &LaneMask::Known(lanes)) {
            Ok(mask) => {
                shuffle
                    .get_operation()
                    .deref_mut(self.ctx)
                    .attributes
                    .set(ATTR_KEY_MASK.clone(), mask);
                Ok(true)
            }
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(Construct::ParameterAttribute, detail);
                Ok(false)
            }
        }
    }

    /// Decide the `kgen.param_assert` `assert` under `bindings` and erase
    /// it when it holds, as upstream's `processParamAssertOp` does
    /// (`Elaborator.cpp:265`); one that fails fails the instance.
    fn process_assert(
        &mut self,
        assert: ParamAssertOp,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let ctx = &*self.ctx;
        let cond = assert
            .cond(ctx)
            .map(|cond| export_const(ctx, self.params, &cond));
        let message = assert
            .message(ctx)
            .map(|message| export_constant(ctx, self.params, &message))
            .transpose();
        let (Some(Ok(cond)), Ok(message)) = (cond, message) else {
            self.refuse(
                Construct::NotAGeneratorOp,
                "a `kgen.param_assert` whose condition or message does not export".to_string(),
            );
            return Ok(());
        };
        let template = self.template.clone();
        match self.answered(|specializer| {
            specializer.decide_assertion(&template, &cond, message.as_ref(), bindings)
        })? {
            Ok(()) => Operation::erase(assert.get_operation(), self.ctx),
            Err((construct, detail)) => {
                self.refuse(construct, format!("`kgen.param_assert`: {detail}"));
            }
        }
        Ok(())
    }

    /// The detached `kgen.func` of the instance, whose body is
    /// `generator`'s cloned, declared by `declaration` when its template
    /// has one, with the error slot `error_slot`, each type of its
    /// generator's `functionType` closed under `bindings`; the refusal of
    /// one that does not close.
    fn instance_op(
        &mut self,
        generator: Ptr<Operation>,
        declaration: Option<&mojito_mir::mir::MirFunctionDeclaration>,
        error_slot: OptionalNumber,
        bindings: &Bindings,
    ) -> Result<Result<Ptr<Operation>, (Construct, String)>, MonoError> {
        let Some(generator_values) = function_type(self.ctx, generator) else {
            return Ok(Err((
                Construct::GeneratorImport,
                format!("`{}` has no `functionType`", self.template),
            )));
        };
        let (inputs, results) = generator_values
            .deref(self.ctx)
            .downcast_ref::<FunctionType>()
            .map_or_else(Default::default, |values| {
                (values.arg_types(), values.res_types())
            });
        let mut close = |handles: Vec<TypeHandle>| {
            let mut closed = Vec::with_capacity(handles.len());
            for handle in handles {
                match self.close_handle(handle, bindings)? {
                    Ok(handle) => closed.push(handle),
                    Err(refusal) => return Ok(Err(refusal)),
                }
            }
            Ok::<_, MonoError>(Ok(closed))
        };
        let inputs = match close(inputs)? {
            Ok(inputs) => inputs,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let results = match close(results)? {
            Ok(results) => results,
            Err(refusal) => return Ok(Err(refusal)),
        };
        Ok(self
            .instance_func(generator, declaration, error_slot, inputs, results)
            .map_err(|detail| (Construct::GeneratorImport, detail)))
    }

    /// The detached `kgen.func` of [`Self::instance_op`], over the closed
    /// `inputs` and `results` of its generator's `functionType`.
    fn instance_func(
        &mut self,
        generator: Ptr<Operation>,
        declaration: Option<&mojito_mir::mir::MirFunctionDeclaration>,
        error_slot: OptionalNumber,
        inputs: Vec<TypeHandle>,
        results: Vec<TypeHandle>,
    ) -> Result<Ptr<Operation>, String> {
        let ctx = &mut *self.ctx;
        let detail = |error: mojito_dialect::pliron::result::Error, ctx: &Context| {
            error.disp(ctx).to_string()
        };
        let generator_op = Operation::get_op::<GeneratorOp>(generator, ctx)
            .ok_or_else(|| format!("`{}` is no generator", self.template))?;
        let symbol = self.shared.generators.instance_symbol(&self.name);
        let values = match declaration {
            Some(declaration) => {
                let result = import_type(
                    ctx,
                    &mojito_mir::mir::Signature::of(Some(declaration)).ret_ty(),
                )
                .map_err(|error| detail(error, ctx))?;
                FunctionType::get(ctx, inputs, vec![result]).into()
            }
            None => FunctionType::get(ctx, inputs, results).into(),
        };
        let (signature, declared, extra) = match declaration {
            Some(declaration) => {
                let (signature, extra) =
                    import_declaration(ctx, declaration).map_err(|error| detail(error, ctx))?;
                let declared = signature.func_type_generator;
                (signature, Some(declared), Some(extra))
            }
            None => (
                Signature::of(ctx, generator).map_err(|error| detail(error, ctx))?,
                None,
                None,
            ),
        };
        let concrete = Signature {
            symbol: self.name.clone(),
            func_type_generator: concrete_signature(
                ctx,
                &self.name,
                declared,
                values,
                error_slot != OptionalNumber::Absent,
            )
            .map_err(|error| detail(error, ctx))?,
            ..signature
        };
        let func = FuncOp::new(ctx, symbol, &concrete).map_err(|error| detail(error, ctx))?;
        let op = func.get_operation();
        {
            let attributes = &mut op.deref_mut(ctx).attributes;
            if let Some(declared) = declared {
                attributes.set(ATTR_KEY_MOJITO_DECLARATION.clone(), TypeAttr::new(declared));
            }
            if let Some(extra) = extra {
                attributes.set(ATTR_KEY_MOJITO_FN_DECL.clone(), extra);
            }
            attributes.set(
                ATTR_KEY_MOJITO_BODY.clone(),
                BodyAttr {
                    error_slot,
                    removed_params: Vec::new(),
                    callee_removed_params: Vec::new(),
                    removed_args: Vec::new(),
                    callee_removed_args: Vec::new(),
                },
            );
        }
        BasicBlock::erase(func.body(ctx), ctx);
        clone_region_into(
            generator_op.get_region(ctx),
            func.get_region(ctx),
            ctx,
            &mut IRRewriter::<DummyListener>::default(),
            &mut IrMapping::new(),
        );
        locate_unlocated(ctx, op, None);
        Ok(op)
    }

    /// Bind the direct call `call` and name the instance it demands
    /// ([`Specializer::bind_direct_call`]), or refuse it by what it holds.
    fn bind_call(&mut self, call: CallOp, bindings: &Bindings) -> Result<(), MonoError> {
        let ctx = &*self.ctx;
        let (Some(callee), Some(gap)) = (call.callee(ctx), call.gap(ctx)) else {
            self.refuse(
                Construct::NotAGeneratorOp,
                "a `kgen.call` without its callee".to_string(),
            );
            return Ok(());
        };
        if !self.specializer.has_body(&callee.symbol) {
            return Ok(());
        }
        if gap.param_args.iter().any(|argument| argument.value) {
            self.refuse(
                Construct::CallParamRegister,
                format!("`kgen.call` of `{}`", callee.symbol),
            );
            return Ok(());
        }
        let operands = call.call_operands(ctx);
        let out = operands
            .as_ref()
            .and_then(|operands| operands.result_slot)
            .or_else(|| call.value_result(ctx));
        let receiver = match self
            .specializer
            .direct_receiver(&callee.symbol, out.is_some())
        {
            Some(DirectReceiver::Out) => out.map(|value| (value, true)),
            Some(DirectReceiver::FirstArgument) => operands
                .as_ref()
                .and_then(|operands| operands.arguments.first().copied())
                .map(|value| (value, Some(value) == out)),
            None => None,
        };
        let facts = match self.call_facts(receiver, &callee, &gap) {
            Ok(facts) => facts,
            Err(detail) => {
                self.refuse(Construct::NotAGeneratorOp, detail);
                return Ok(());
            }
        };
        // A binding reads the call's facts as the instance closes them.
        let template = self.template.clone();
        let facts = match self.answered(|specializer| {
            specializer.close_call_facts(&template, &callee.symbol, facts.clone(), bindings)
        })? {
            Ok(facts) => facts,
            Err((construct, detail)) => {
                self.refuse(
                    construct,
                    format!("`kgen.call` of `{}`: {detail}", callee.symbol),
                );
                return Ok(());
            }
        };
        // A body nested in a `comptime for`'s region is named under the
        // clone's iteration; any other callee, a body nested in this one
        // among them, binds under the instance.
        let binding = self.answered(|specializer| {
            let binding =
                match specializer.bind_region_call(&template, &callee.symbol, &facts, bindings)? {
                    Some(binding) => binding,
                    None => specializer.bind_direct_call(&template, &callee.symbol, &facts)?,
                };
            Ok(match binding {
                DirectBinding::Blocked(blocker) => Closed::Blocked(blocker),
                bound @ DirectBinding::Bound { .. } => Closed::Value(bound),
            })
        })?;
        match binding {
            Err((construct, detail)) => self.refuse(
                construct,
                format!("`kgen.call` of `{}`: {detail}", callee.symbol),
            ),
            Ok(DirectBinding::Blocked(_)) => {}
            Ok(DirectBinding::Bound {
                target,
                instance,
                reduced,
            }) => {
                if reduced {
                    self.drop_removed_call_operands(call, &target);
                }
                let gap = call.gap(self.ctx).unwrap_or(gap);
                call.set_callee(
                    self.ctx,
                    FuncSymbolAttr {
                        symbol: instance.clone(),
                        arguments: Vec::new(),
                        signature: callee.signature,
                    },
                    CallAttr {
                        receiver: OptionalType::Absent,
                        spread: gap.spread,
                        param_args: Vec::new(),
                    },
                );
                self.calls.push((call, instance));
            }
        }
        Ok(())
    }

    /// Make `call`, of the generator without the unused arguments of its
    /// template `target`, pass no operand for them, at the shared positions
    /// ([`Specializer::drop_removed_call_arguments`]), as upstream's
    /// `RemoveUnusedParams` rewrote it. What computed them stays.
    fn drop_removed_call_operands(&self, call: CallOp, target: &str) {
        let ctx = &*self.ctx;
        let Some(callee) = call.callee(ctx) else {
            return;
        };
        let mut positions: Vec<usize> = (0..call.arguments(ctx).len()).collect();
        let mut dropped = self.specializer.drop_removed_call_arguments(
            target,
            mojito_mir::mir::CallOperands {
                args: &mut positions,
                spread: &mut None,
            },
        );
        dropped.sort_unstable();
        call.drop_arguments(ctx, &dropped, callee.signature);
    }

    /// Export what the shared call binding reads of a call.
    fn call_facts(
        &self,
        receiver: Option<(Value, bool)>,
        callee: &FuncSymbolAttr,
        gap: &CallAttr,
    ) -> Result<CallFacts, String> {
        let ctx = &*self.ctx;
        let shown = |error: mojito_dialect::pliron::result::Error| error.disp(ctx).to_string();
        let receiver = receiver
            .map(|(value, result_slot)| {
                export_type(ctx, self.params, value.get_type(ctx))
                    .map(|ty| CallReceiver { ty, result_slot })
            })
            .transpose()
            .map_err(shown)?;
        let param_args =
            export_param_args(ctx, self.params, &gap.param_args, &[]).map_err(shown)?;
        let instantiated = export_ty_args(ctx, self.params, &callee.arguments).map_err(shown)?;
        let spelled = match gap.receiver {
            OptionalType::Some(ty) => Some(export_type(ctx, self.params, ty).map_err(shown)?),
            OptionalType::Absent => None,
        };
        Ok(CallFacts {
            receiver,
            param_args,
            instantiated,
            spelled,
        })
    }

    /// Close each attribute of `op` that still holds a parameter or a
    /// compile-time application once its processor has run, as upstream's
    /// `processGenericOp` concretizes every attribute an op holds
    /// (`Elaborator.cpp:327`): a `kgen.param_expr` that is not closed or
    /// applies a function is closed by the shared code
    /// ([`Specializer::close_attribute`]) and set back by the op's own
    /// rule, each compile-time application it applies run. One whose
    /// fragment reaches a refused instance, one left open, one no rule sets
    /// back, and a type the instance's substitution under `bindings`
    /// rewrites are refused.
    fn process_attributes(
        &mut self,
        op: Ptr<Operation>,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let mut open = Vec::new();
        let mut types = Vec::new();
        let mut unexported = Vec::new();
        for (key, attribute) in &op.deref(self.ctx).attributes.0 {
            if let Some(attribute) = attribute.downcast_ref::<ParamAttr>() {
                match export_param(self.ctx, self.params, attribute) {
                    Ok(expr) if expr.is_closed() && !applies(&expr) => {}
                    Ok(expr) => open.push((key.clone(), expr)),
                    Err(error) => {
                        unexported.push(format!("`{key}`: {}", error.disp(self.ctx)));
                    }
                }
            } else if let Some(attribute) = attribute.downcast_ref::<TypeAttr>() {
                types.push((key.clone(), attribute.get_type(self.ctx)));
            }
        }
        for detail in unexported {
            self.refuse(Construct::NotAGeneratorOp, detail);
        }
        let name = Operation::get_opid(op, self.ctx).to_string();
        let template = self.template.clone();
        let property = self.process_property(op, bindings)?;
        let field_indexed = Operation::is_op::<StructGepOp>(op, self.ctx);
        let variant_indexed = VARIANT_INDEXED.contains(&name.as_str());
        for (key, expr) in open {
            if property.as_ref() == Some(&key) {
                continue;
            }
            if (field_indexed || variant_indexed) && key == ATTR_KEY_INDEX {
                let closed = self.answered(|specializer| {
                    if field_indexed {
                        specializer.close_index(&template, &expr, bindings)
                    } else {
                        specializer.close_variant_index(&template, &expr, bindings)
                    }
                })?;
                match closed {
                    Ok(Some(index)) => {
                        set_gep_index(self.ctx, op, GepIndex::Known(index as u64));
                    }
                    Ok(None) => self.refuse(
                        Construct::ParameterAttribute,
                        format!("`{name}`'s `{key}` holds `{expr}`"),
                    ),
                    Err((construct, detail)) => {
                        self.refuse(construct, format!("`{name}`'s `{key}`: {detail}"));
                    }
                }
                continue;
            }
            let expr = Const::Param(expr);
            let closed = self
                .answered(|specializer| specializer.close_attribute(&template, &expr, bindings))?;
            let refusal = match closed {
                Err((construct, detail)) => {
                    Some((construct, format!("`{name}`'s `{key}`: {detail}")))
                }
                Ok(Const::Param(open)) => Some((
                    Construct::ParameterAttribute,
                    format!("`{name}`'s `{key}` holds `{open}`"),
                )),
                Ok(k) if names_function(&k) => match self.name_global_value(k, bindings)? {
                    Some(k) => set_closed_attribute(self.ctx, op, &key, &k)
                        .err()
                        .map(|detail| {
                            (
                                Construct::ParameterAttribute,
                                format!("`{name}`'s `{key}` names `{k:?}`: {detail}"),
                            )
                        }),
                    None => None,
                },
                Ok(k) => set_closed_attribute(self.ctx, op, &key, &k)
                    .err()
                    .map(|detail| {
                        (
                            Construct::ParameterAttribute,
                            format!("`{name}`'s `{key}` closes to `{k:?}`: {detail}"),
                        )
                    }),
            };
            if let Some((construct, detail)) = refusal {
                self.refuse(construct, detail);
            }
        }
        for (key, ty) in types {
            if self.close_handle(ty, bindings)? != Ok(ty) {
                self.refuse(
                    Construct::ParameterAttribute,
                    format!("`{name}`'s `{key}` holds `{}`", ty.disp(self.ctx)),
                );
            }
        }
        if let Some(call) = Operation::get_op::<CallLlvmIntrinsicOp>(op, self.ctx) {
            self.check_intrinsic(call)?;
        }
        Ok(())
    }

    /// Check the LLVM intrinsic `call` names once its name is closed
    /// ([`Specializer::decide_llvm_intrinsic`]); one that spreads a pack is
    /// checked once it takes the pack's elements
    /// ([`Self::expand_pack_spreads`]).
    fn check_intrinsic(&self, call: CallLlvmIntrinsicOp) -> Result<(), MonoError> {
        if call.spread(self.ctx).is_some() {
            return Ok(());
        }
        let Some(intrinsic) = call
            .intrinsic(self.ctx)
            .and_then(|name| export_constant(self.ctx, self.params, &name).ok())
            .filter(|name| !matches!(name, Const::Param(_)))
        else {
            return Ok(());
        };
        let operation = call.get_operation().deref(self.ctx);
        let ty = |handle| export_type(self.ctx, self.params, handle).ok();
        let result = match operation.results().next() {
            Some(result) => ty(result.get_type(self.ctx)),
            None => Some(Ty::none()),
        };
        let operands = operation
            .operands()
            .map(|operand| ty(operand.get_type(self.ctx)))
            .collect::<Option<Vec<_>>>();
        let types = result.zip(operands);
        self.specializer
            .decide_llvm_intrinsic(&self.template, &intrinsic, types)
    }

    /// Close the property constant of `op` an instance answers as a value,
    /// a `pop.array_get`'s, a `pop.array_replace`'s, or a
    /// `kgen.struct_extract`'s index and a `kgen.source_loc`'s inline count
    /// ([`Specializer::close_attribute`]): a parameter expression, closed
    /// or not, is set back as the value it evaluates to. Answers the
    /// property's key, which no other rule closes, when `op` has one.
    fn process_property(
        &mut self,
        op: Ptr<Operation>,
        bindings: &Bindings,
    ) -> Result<Option<Identifier>, MonoError> {
        let ctx = &*self.ctx;
        let (key, constant) = if let Some(get) = Operation::get_op::<ArrayGetOp>(op, ctx) {
            (ATTR_KEY_INDEX.clone(), get.index(ctx))
        } else if let Some(replace) = Operation::get_op::<ArrayReplaceOp>(op, ctx) {
            (ATTR_KEY_INDEX.clone(), replace.index(ctx))
        } else if let Some(source) = Operation::get_op::<SourceLocOp>(op, ctx) {
            (ATTR_KEY_INLINE_COUNT.clone(), source.inline_count(ctx))
        } else if let Some(extract) = Operation::get_op::<StructExtractOp>(op, ctx) {
            (ATTR_KEY_INDEX.clone(), extract.index(ctx))
        } else {
            return Ok(None);
        };
        let Some(constant) = constant else {
            return Ok(Some(key));
        };
        let ty = constant.value.ty(ctx);
        let Ok(Const::Param(expr)) = export_constant(ctx, self.params, &constant) else {
            return Ok(Some(key));
        };
        let name = Operation::get_opid(op, ctx).to_string();
        let template = self.template.clone();
        let expr = Const::Param(expr);
        let closed =
            self.answered(|specializer| specializer.close_attribute(&template, &expr, bindings))?;
        let k = match closed {
            Err((construct, detail)) => {
                self.refuse(construct, format!("`{name}`'s `{key}`: {detail}"));
                return Ok(Some(key));
            }
            Ok(Const::Param(open)) if !open.is_closed() => {
                self.refuse(
                    Construct::ParameterAttribute,
                    format!("`{name}`'s `{key}` holds `{open}`"),
                );
                return Ok(Some(key));
            }
            Ok(k) => k,
        };
        match import_constant(self.ctx, &k, ty) {
            Ok(constant) => {
                let ctx = &*self.ctx;
                if let Some(get) = Operation::get_op::<ArrayGetOp>(op, ctx) {
                    get.set_index(ctx, constant);
                } else if let Some(replace) = Operation::get_op::<ArrayReplaceOp>(op, ctx) {
                    replace.set_index(ctx, constant);
                } else if let Some(source) = Operation::get_op::<SourceLocOp>(op, ctx) {
                    source.set_inline_count(ctx, constant);
                } else if let Some(extract) = Operation::get_op::<StructExtractOp>(op, ctx) {
                    extract.set_index(ctx, constant);
                }
            }
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(
                    Construct::ParameterAttribute,
                    format!("`{name}`'s `{key}` closes to `{k:?}`: {detail}"),
                );
            }
        }
        Ok(Some(key))
    }

    /// Refuse a `mojito.field_get` that reads a value parameter of its
    /// receiver's struct.
    fn check_field_get(&mut self, field_get: FieldGetOp) {
        let ctx = &*self.ctx;
        let op = field_get.get_operation().deref(ctx);
        let (Some(base), Some(field)) = (op.operands().next(), field_get.field(ctx)) else {
            return;
        };
        let dest = op.results().next().map(|result| result.get_type(ctx));
        let types = (
            export_type(ctx, self.params, base.get_type(ctx)),
            dest.map(|dest| export_type(ctx, self.params, dest))
                .transpose(),
        );
        drop(op);
        if let (Ok(receiver), Ok(dest)) = types
            && self
                .specializer
                .reads_value_parameter(&receiver, &field, dest.as_ref())
        {
            self.refuse(
                Construct::ValueParameterRead,
                format!("`mojito.field_get` of `{field}` on `{receiver}`"),
            );
        }
    }

    /// What `close` closes a use to, each blocker it meets answered first
    /// ([`Self::answer`]) and the use closed again, as upstream's
    /// elaborator revisits a node once its blocker completes; the refusal
    /// of a use whose fragment reaches an instance that was refused.
    fn answered<T>(
        &mut self,
        mut close: impl FnMut(&mut Specializer<'_>) -> Result<Closed<T>, MonoError>,
    ) -> Result<Result<T, (Construct, String)>, MonoError> {
        loop {
            match close(self.specializer)? {
                Closed::Value(value) => return Ok(Ok(value)),
                Closed::Blocked(blocker) => {
                    if let Some(refusal) = self.answer(blocker)? {
                        return Ok(Err(refusal));
                    }
                }
            }
        }
    }

    /// Answer `blocker`: build the pending member of a fragment with this
    /// instance's scratch state suspended, under the demand of the
    /// application whose fragment it is, or load a fragment whose members
    /// are all built ([`Self::answer_fragment`]); the refusal of a use
    /// reaching a refused one.
    fn answer(&mut self, blocker: Blocker) -> Result<Option<(Construct, String)>, MonoError> {
        match blocker {
            Blocker::Instance(member) => {
                let suspended = self.specializer.suspend();
                self.specializer.enter_demand(&member.application);
                let built = build(
                    self.ctx,
                    self.specializer,
                    self.shared,
                    self.params,
                    &member.key,
                    &member.bindings,
                );
                self.specializer.leave_demand();
                self.specializer.resume(suspended);
                built.map(|()| None)
            }
            Blocker::Fragment(request) => self.answer_fragment(*request),
            Blocker::Refused {
                application,
                instance,
            } => Ok(Some((
                Construct::ApplicationRefused,
                format!(
                    "the application of `{application}` reaches `{instance}`, which is refused"
                ),
            ))),
        }
    }

    fn refuse(&mut self, construct: Construct, detail: String) {
        self.refusals.push(Refusal {
            instance: self.name.clone(),
            template: self.template.clone(),
            construct,
            detail,
        });
    }
}

/// Rebuild `module`'s body as upstream's elaborator does: every op that
/// is no function op stays, in module order, then each generator's
/// `accepted` instances, generators in module order and each one's
/// instances by name; the generators and the bodiless declarations are
/// dropped.
///
/// Each call of an instance takes the instance's declared type, as
/// upstream's concretized callee is typed by its instance: an instance
/// calling one that was refused is refused too ([`Construct::CalleeRefused`]),
/// and so on up its callers. An instance the verifier refuses joins
/// `refusals` and is dropped too. Answers each kept instance and its
/// template.
fn rebuild_module(
    ctx: &mut Context,
    module: ModuleOp,
    accepted: Vec<Accepted>,
    refusals: &mut Vec<Refusal>,
) -> Vec<(String, String)> {
    let mut accepted = refuse_callers_of_refused(ctx, accepted, refusals);
    let instances: Vec<(String, String, Ptr<Operation>)> = accepted
        .iter()
        .map(|instance| {
            (
                instance.name.clone(),
                instance.template.clone(),
                instance.op,
            )
        })
        .collect();
    refusals.extend(type_by_instances(ctx, &instances));
    let block = module.get_body(ctx, 0);
    let mut positions = HashMap::new();
    let functions: Vec<Ptr<Operation>> = block
        .deref(ctx)
        .iter(ctx)
        .filter(|op| {
            Operation::is_op::<GeneratorOp>(*op, ctx)
                || Operation::is_op::<ExternGeneratorOp>(*op, ctx)
        })
        .collect();
    for (position, op) in functions.iter().enumerate() {
        if let Ok(signature) = Signature::of(ctx, *op) {
            positions.insert(signature.symbol, position);
        }
    }
    for op in functions {
        Operation::erase(op, ctx);
    }
    accepted.sort_by(|left, right| {
        let at = |template: &String| positions.get(template).copied().unwrap_or(usize::MAX);
        at(&left.template)
            .cmp(&at(&right.template))
            .then_with(|| left.name.cmp(&right.name))
    });
    let mut instances = Vec::new();
    for Accepted {
        name, template, op, ..
    } in accepted
    {
        op.insert_at_back(block, ctx);
        match verify_operation(op, ctx) {
            Ok(()) => instances.push((name, template)),
            Err(error) => {
                refusals.push(Refusal {
                    instance: name,
                    template,
                    construct: Construct::Verifier,
                    detail: error.err.to_string(),
                });
                Operation::erase(op, ctx);
            }
        }
    }
    instances
}

/// Type each call `instances` make, and each variant constructor they
/// name, by the instance it names, as upstream's concretized callee is
/// typed by its instance: a call of an instance among `instances` takes
/// the callee's declared type, passing its result slot as the callee
/// takes it. Each instance is its name, its template, and its op. The
/// refusal of each call whose result slot does not pass.
fn type_by_instances(
    ctx: &mut Context,
    instances: &[(String, String, Ptr<Operation>)],
) -> Vec<Refusal> {
    let declared: HashMap<String, TypeHandle> = instances
        .iter()
        .filter_map(|(name, _, op)| {
            Operation::get_op::<FuncOp>(*op, ctx)
                .and_then(|func| func.declared(ctx))
                .map(|declared| (name.clone(), declared))
        })
        .collect();
    let types = TrivialTypes::new(MirDeclarations::default());
    let callees = Callees::default();
    let constants = |_: &Context, _: Value| None;
    let mut refusals = Vec::new();
    for (name, template, op) in instances {
        let adaptor = FoldAdaptor::new(&types, &callees, &constants);
        let mut rewriter = PatternRewriter::new(ctx, *op, adaptor);
        let ops = nested_ops(ctx, *op);
        for op in &ops {
            let constructor = constructor(ctx, *op).and_then(|mut member| {
                member.signature = *declared.get(&member.symbol)?;
                Some(member)
            });
            if constructor.is_some() {
                set_constructor(ctx, *op, constructor);
            }
        }
        let calls: Vec<CallOp> = ops
            .into_iter()
            .filter_map(|op| Operation::get_op::<CallOp>(op, ctx))
            .collect();
        for call in calls {
            let signature = call
                .callee(ctx)
                .and_then(|callee| declared.get(&callee.symbol).copied());
            if let Some(signature) = signature
                && let Err(error) = pass_result_slot(ctx, &mut rewriter, call, signature)
            {
                refusals.push(Refusal {
                    instance: name.clone(),
                    template: template.clone(),
                    construct: Construct::NotAGeneratorOp,
                    detail: error.disp(ctx).to_string(),
                });
            }
        }
    }
    refusals
}

/// `accepted` without each instance calling one that is not in it, each
/// refused in `refusals` as calling a refused instance, until every call
/// left names an accepted instance.
fn refuse_callers_of_refused(
    ctx: &mut Context,
    mut accepted: Vec<Accepted>,
    refusals: &mut Vec<Refusal>,
) -> Vec<Accepted> {
    loop {
        let names: std::collections::HashSet<String> = accepted
            .iter()
            .map(|instance| instance.name.clone())
            .collect();
        let (kept, dropped): (Vec<_>, Vec<_>) = accepted
            .into_iter()
            .partition(|instance| instance.referenced().all(|callee| names.contains(callee)));
        if dropped.is_empty() {
            return kept;
        }
        for instance in dropped {
            let callee = instance
                .referenced()
                .find(|callee| !names.contains(*callee))
                .cloned()
                .unwrap_or_default();
            refusals.push(Refusal {
                instance: instance.name,
                template: instance.template,
                construct: Construct::CalleeRefused,
                detail: format!("calls `{callee}`, which is refused"),
            });
            Operation::erase(instance.op, ctx);
        }
        accepted = kept;
    }
}

/// Locate each op of `imported`, the construction standing for `op`, at `op`'s
/// location: the value standing for `op`'s result, when `kept` pairs them,
/// keeps that result's span, and every other value has none. An op the regions
/// of an imported op hold takes its enclosing op's location.
fn locate_imported(
    ctx: &Context,
    imported: &[Ptr<Operation>],
    op: Ptr<Operation>,
    kept: Option<(Value, Value)>,
) {
    let location = op.deref(ctx).loc().clone();
    let kept = kept.map(|(result, value)| (value_location(ctx, result), value));
    for &new in imported {
        let spans = new
            .deref(ctx)
            .results()
            .map(|defined| match &kept {
                Some((span, value)) if defined == *value => span.clone(),
                _ => Location::Unknown,
            })
            .collect();
        let located = fused_location(&location, spans);
        let own = match &located {
            Location::Fused { locations, .. } => locations.first().cloned(),
            _ => None,
        };
        new.deref_mut(ctx).set_loc(located);
        locate_unlocated(ctx, new, own.as_ref());
    }
}

/// Give each op the regions of `op` hold that has no location of its own
/// its nearest located enclosing op's, `own` for those `op`'s regions
/// hold, as an op built at a location locates the ops it nests
/// (`MirOp::located`) and as every MLIR op has one. A named allocation's
/// `NameLoc` keeps wrapping its location.
fn locate_unlocated(ctx: &Context, op: Ptr<Operation>, own: Option<&Location>) {
    let regions: Vec<_> = op.deref(ctx).regions().collect();
    for region in regions {
        let blocks: Vec<_> = region.deref(ctx).iter(ctx).collect();
        for block in blocks {
            let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
            for inner in ops {
                let (location, name) = match inner.deref(ctx).loc().clone() {
                    Location::Named { name, child_loc } => (*child_loc, Some(name)),
                    location => (location, None),
                };
                let (inner_own, spans) = match location {
                    Location::Fused {
                        metadata: None,
                        mut locations,
                    } if !locations.is_empty() => {
                        let first = locations.remove(0);
                        (Some(first), locations)
                    }
                    _ => (None, Vec::new()),
                };
                let inner_own = match (inner_own, own) {
                    (Some(Location::Unknown) | None, Some(own)) => {
                        let located = Location::Fused {
                            metadata: None,
                            locations: std::iter::once(own.clone()).chain(spans).collect(),
                        };
                        let located = match name {
                            Some(name) => Location::Named {
                                name,
                                child_loc: Box::new(located),
                            },
                            None => located,
                        };
                        inner.deref_mut(ctx).set_loc(located);
                        Some(own.clone())
                    }
                    (Some(Location::Unknown) | None, None) => None,
                    (Some(inner_own), _) => Some(inner_own),
                };
                locate_unlocated(ctx, inner, inner_own.as_ref());
            }
        }
    }
}

/// Whether an op the regions of `op` hold may leave the block `op` sits
/// in: a return, a raise, a loop's break or continue, or an unreachable.
fn may_leave(ctx: &Context, op: Ptr<Operation>) -> bool {
    nested_ops(ctx, op).into_iter().any(|inner| {
        matches!(
            Operation::get_opid(inner, ctx).to_string().as_str(),
            "hlcf.return"
                | "hlcf.break"
                | "hlcf.continue"
                | "hlcf.unreachable"
                | "hlcf.comptime_for_break"
                | "hlcf.comptime_for_continue"
                | "lit.try_raise"
                | "lit.error_return"
        )
    })
}

/// The assertions of the ops after `op` in its block, which a taken arm that
/// leaves drops and the instance still judges: those of the tail and of its
/// runtime regions, never those under a `comptime if` or `comptime for` it
/// holds, which are never elaborated, nor those of a callee `inline-parametric`
/// spliced into it ([`ParamAssertOp::spliced`], or under its `inlined_cf_scope`
/// loop), nor one standing for a `pop` operation's verifier
/// ([`mojito_types::types::is_operand_verification_message`]).
fn dead_tail_asserts(
    ctx: &Context,
    params: &ExportContext,
    op: Ptr<Operation>,
) -> Vec<ParamAssertOp> {
    let mut asserts = Vec::new();
    push_tail_asserts(ctx, params, ops_after(ctx, op), &mut asserts);
    asserts
}

/// Push the assertions of [`dead_tail_asserts`] that `ops` and their
/// regions hold onto `asserts`.
fn push_tail_asserts(
    ctx: &Context,
    params: &ExportContext,
    ops: Vec<Ptr<Operation>>,
    asserts: &mut Vec<ParamAssertOp>,
) {
    for op in ops {
        if let Some(assert) = Operation::get_op::<ParamAssertOp>(op, ctx) {
            let verifies = assert
                .message(ctx)
                .map(|message| export_constant(ctx, params, &message))
                .is_some_and(|message| {
                    matches!(message, Ok(Const::Str(message))
                        if mojito_types::types::is_operand_verification_message(&message))
                });
            if !assert.spliced(ctx) && !verifies {
                asserts.push(assert);
            }
            continue;
        }
        let unelaborated = Operation::is_op::<ComptimeIfOp>(op, ctx)
            || Operation::is_op::<ComptimeForOp>(op, ctx)
            || Operation::is_op::<LoopOp>(op, ctx)
                && label(ctx, op).as_deref() == Some(INLINED_CF_SCOPE);
        if unelaborated {
            continue;
        }
        let regions: Vec<_> = op.deref(ctx).regions().collect();
        for region in regions {
            let blocks: Vec<_> = region.deref(ctx).iter(ctx).collect();
            for block in blocks {
                let inner = block.deref(ctx).iter(ctx).collect();
                push_tail_asserts(ctx, params, inner, asserts);
            }
        }
    }
}

/// Every op `op` holds, below it, each before the ops its regions hold.
fn nested_ops(ctx: &Context, op: Ptr<Operation>) -> Vec<Ptr<Operation>> {
    let mut found = Vec::new();
    push_region_ops(ctx, op, &mut found);
    found
}

/// Push every op the regions of `op` hold onto `found`, in order, each
/// before the ops its own regions hold.
fn push_region_ops(ctx: &Context, op: Ptr<Operation>, found: &mut Vec<Ptr<Operation>>) {
    let regions: Vec<_> = op.deref(ctx).regions().collect();
    for region in regions {
        let blocks: Vec<_> = region.deref(ctx).iter(ctx).collect();
        for block in blocks {
            let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
            for inner in ops {
                found.push(inner);
                push_region_ops(ctx, inner, found);
            }
        }
    }
}

/// What the elaborator makes of `op`, by its name and what it holds.
fn classify(ctx: &Context, params: &ExportContext, op: Ptr<Operation>) -> Site {
    let name = Operation::get_opid(op, ctx).to_string();
    let refused = |construct: Construct| Site::Refused(construct, format!("`{name}`"));
    match name.as_str() {
        "hlcf.if"
        | "hlcf.if_elifcond_yield"
        | "hlcf.yield"
        | "hlcf.loop"
        | "hlcf.break"
        | "hlcf.continue"
        | "hlcf.match"
        | "hlcf.match_next"
        | "hlcf.match_complete"
        | "hlcf.unreachable"
        | "hlcf.return"
        | "hlcf.comptime_yield"
        | "hlcf.comptime_for_break"
        | "hlcf.comptime_for_continue"
        | "lit.try"
        | "lit.try_yield"
        | "lit.try_raise"
        | "lit.error_return"
        | "mojito.not"
        | "kgen.struct_create"
        | "kgen.struct_extract"
        | "mojito.variant_tag"
        | "kgen.variant_create"
        | "kgen.variant_is"
        | "kgen.variant_get"
        | "mojito.variant_take"
        | "pop.variant_bitcast"
        | "pop.variant_discr_gep"
        | "pop.stack_allocation"
        | "pop.stack_alloc_lifetime_start"
        | "pop.stack_alloc_lifetime_end"
        | "pop.load"
        | "pop.store"
        | "kgen.struct_gep"
        | "pop.array_gep"
        | "pop.pointer_bitcast"
        | "lit.ref_to_pointer"
        | "mojito.store_to_mem"
        | "mojito.literal_materialize"
        | "kgen.is_run_in_comptime_interpreter"
        | "kgen.source_loc"
        | "pop.simd_splat"
        | "pop.cast"
        | "pop.bitcast"
        | "pop.simd_select"
        | "pop.simd_extractelement"
        | "pop.simd_insertelement"
        | "pop.simd_reduce_and"
        | "pop.simd_reduce_or"
        | "pop.array_create"
        | "pop.array_repeat"
        | "pop.array_get"
        | "pop.array_replace"
        | "pop.atomic_rmw"
        | "pop.atomic_cmpxchg"
        | "pop.fence"
        | "pop.external_call"
        | "pop.select"
        | "kgen.rebind" => Site::Generic,
        "kgen.call" => Operation::get_op::<CallOp>(op, ctx)
            .map_or_else(|| refused(Construct::NotAGeneratorOp), Site::Call),
        "mojito.field_get" => Operation::get_op::<FieldGetOp>(op, ctx)
            .map_or_else(|| refused(Construct::NotAGeneratorOp), Site::FieldGet),
        "kgen.param_constant" => classify_constant(ctx, params, op, &name),
        "pop.global_constant" => classify_global_constant(ctx, params, op),
        "mojito.pointer_convert" => Site::PointerConvert,
        "pop.simd_shuffle" => Operation::get_op::<ShuffleOp>(op, ctx)
            .map_or_else(|| refused(Construct::NotAGeneratorOp), Site::Shuffle),
        "hlcf.comptime_if" => Operation::get_op::<ComptimeIfOp>(op, ctx)
            .map_or_else(|| refused(Construct::NotAGeneratorOp), Site::ComptimeIf),
        "hlcf.comptime_for" => Operation::get_op::<ComptimeForOp>(op, ctx)
            .map_or_else(|| refused(Construct::NotAGeneratorOp), Site::ComptimeFor),
        "kgen.param_assert" => Operation::get_op::<ParamAssertOp>(op, ctx)
            .map_or_else(|| refused(Construct::NotAGeneratorOp), Site::Assert),
        "pop.call_llvm_intrinsic" => {
            if Operation::is_op::<CallLlvmIntrinsicOp>(op, ctx) {
                Site::Generic
            } else {
                refused(Construct::NotAGeneratorOp)
            }
        }
        "kgen.struct_load_indirect" | "kgen.struct_concat" => Site::Generic,
        "kgen.call_indirect" => Operation::get_op::<CallIndirectOp>(op, ctx)
            .map_or_else(|| refused(Construct::NotAGeneratorOp), Site::CallIndirect),
        "kgen.call_param" => classify_witness_call(ctx, op),
        "mojito.call_method" | "mojito.operator_call" => Site::MethodCall(op),
        "mojito.closure_make" => Operation::get_op::<ClosureMakeOp>(op, ctx)
            .map_or_else(|| refused(Construct::NotAGeneratorOp), Site::Closure),
        "mojito.value_copy" | "mojito.value_move" | "mojito.drop_reg" => Site::Lifecycle(op),
        "mojito.variant_copy" => refused(Construct::VariantCopy),
        _ if name.starts_with("pop.") || name.starts_with("index.") => {
            if operates_on_struct(ctx, params, op) {
                Site::MethodCall(op)
            } else {
                Site::Generic
            }
        }
        _ => refused(Construct::NotAGeneratorOp),
    }
}

/// What the elaborator makes of the `kgen.call_param` `op`: the method call
/// of its requirement on its receiver, the destroy `Deinitable`'s witness
/// runs, or an initializer's witness, which takes no receiver.
fn classify_witness_call(ctx: &Context, op: Ptr<Operation>) -> Site {
    let Some(call) = Operation::get_op::<CallParamOp>(op, ctx) else {
        return Site::Refused(Construct::NotAGeneratorOp, "`kgen.call_param`".to_string());
    };
    let (Some(witness), Some(gap)) = (call.callee(ctx), call.gap(ctx)) else {
        return Site::Refused(
            Construct::NotAGeneratorOp,
            "a `kgen.call_param` without its witness".to_string(),
        );
    };
    if is_destroy_requirement(&witness.witness_name) {
        Site::Destroy(call)
    } else if !gap.receiver {
        Site::Initializer(call)
    } else {
        Site::MethodCall(op)
    }
}

/// The `kgen.call_param` of `Deinitable.__deinit__`'s witness `op` is;
/// `None` for any other op.
fn destroy_witness(ctx: &Context, op: Ptr<Operation>) -> Option<CallParamOp> {
    Operation::get_op::<CallParamOp>(op, ctx).filter(|call| {
        call.callee(ctx)
            .is_some_and(|witness| is_destroy_requirement(&witness.witness_name))
    })
}

/// Whether the witness or method call `op` passes a compile-time argument
/// in a run-time register; never an operator.
fn passes_parameter_registers(ctx: &Context, op: Ptr<Operation>) -> bool {
    let param_args = if let Some(call) = Operation::get_op::<CallParamOp>(op, ctx) {
        call.gap(ctx).map(|gap| gap.param_args)
    } else {
        Operation::get_op::<CallMethodOp>(op, ctx)
            .and_then(|call| call.gap(ctx))
            .map(|gap| gap.param_args)
    };
    param_args.is_some_and(|param_args| param_args.iter().any(|argument| argument.value))
}

/// What the elaborator makes of the `kgen.param_constant` `op`, named
/// `name`: its value is closed, a parameter expression's and a closed
/// value's type alike, and a function it names is named at its instance.
fn classify_constant(
    ctx: &Context,
    params: &ExportContext,
    op: Ptr<Operation>,
    name: &str,
) -> Site {
    let Some(constant_op) = Operation::get_op::<ParamConstantOp>(op, ctx) else {
        return Site::Refused(Construct::NotAGeneratorOp, format!("`{name}`"));
    };
    let constant = constant_op
        .constant(ctx)
        .map(|constant| export_constant(ctx, params, &constant));
    match constant {
        Some(Ok(_)) => Site::Constant(constant_op),
        Some(Err(error)) => Site::Refused(Construct::NotAGeneratorOp, error.disp(ctx).to_string()),
        None => Site::Refused(
            Construct::NotAGeneratorOp,
            format!("`{name}` without a value"),
        ),
    }
}

/// What the elaborator makes of the `pop.global_constant` `op`: its value
/// closes as any op's attributes do, and a closed one naming a function
/// names each symbol's instance.
fn classify_global_constant(ctx: &Context, params: &ExportContext, op: Ptr<Operation>) -> Site {
    let global = Operation::get_op::<GlobalConstantOp>(op, ctx);
    let names_function = global
        .and_then(|global| global.constant(ctx))
        .and_then(|constant| export_constant(ctx, params, &constant).ok())
        .is_some_and(|k| names_function(&k));
    match global {
        Some(global) if names_function => Site::GlobalConstant(global),
        _ => Site::Generic,
    }
}

/// Whether the value `k` names a function, a symbol respelled as the
/// instance it names.
fn names_function(k: &Const) -> bool {
    match k {
        Const::Value(value) => !value.func_symbols().is_empty(),
        Const::Function(_) | Const::FunctionInstance { .. } => true,
        _ => false,
    }
}

/// The ops selecting a variant's alternative by an `index` closed as a
/// variant index ([`Specializer::close_variant_index`]).
const VARIANT_INDEXED: [&str; 6] = [
    "kgen.variant_create",
    "kgen.variant_is",
    "kgen.variant_get",
    "mojito.variant_take",
    "mojito.variant_copy",
    "pop.variant_bitcast",
];

/// Set the closed `k` on `op` as its attribute under `key`, by the rule
/// the op's importer spells it with: an atomic ordering, a synchronization
/// scope, fast-math flags, an LLVM intrinsic's name or side-effect flag, or
/// a global constant's value. Answers why when
/// no rule sets it back.
fn set_closed_attribute(
    ctx: &Context,
    op: Ptr<Operation>,
    key: &Identifier,
    k: &Const,
) -> Result<(), String> {
    let shown = |error: mojito_dialect::pliron::result::Error| error.disp(ctx).to_string();
    let ordering_form = if *key == ATTR_KEY_FAILURE_ORDERING {
        Some(&ATTR_KEY_MOJITO_FAILURE_ORDERING_FORM)
    } else if *key == ATTR_KEY_ORDERING || *key == ATTR_KEY_SUCCESS_ORDERING {
        Some(&ATTR_KEY_MOJITO_ORDERING_FORM)
    } else {
        None
    };
    if let Some(form) = ordering_form {
        let ordering = Ordering::import(ctx, k).map_err(shown)?;
        clear_attribute(ctx, op, form);
        set_ordering(ctx, op, key, form, ordering);
    } else if *key == ATTR_KEY_SYNCSCOPE {
        let scope = import_syncscope(ctx, k).map_err(shown)?;
        clear_attribute(ctx, op, &ATTR_KEY_MOJITO_SYNCSCOPE_FORM);
        set_syncscope(ctx, op, scope);
    } else if *key == ATTR_KEY_FASTMATH {
        let flags = import_constant(ctx, k, DeferredType::get(ctx).into()).map_err(shown)?;
        clear_attribute(ctx, op, &ATTR_KEY_MOJITO_FASTMATH_FORM);
        set_fastmath(ctx, op, flags);
    } else if let Some(call) = Operation::get_op::<CallLlvmIntrinsicOp>(op, ctx)
        && (*key == ATTR_KEY_INTRIN || *key == ATTR_KEY_HAS_SIDE_EFFECTS)
    {
        if *key == ATTR_KEY_INTRIN {
            call.set_intrinsic(ctx, k).map_err(shown)?;
        } else {
            call.set_side_effect(ctx, k).map_err(shown)?;
        }
    } else if let Some(global) = Operation::get_op::<GlobalConstantOp>(op, ctx)
        && *key == ATTR_KEY_VALUE
    {
        let ty = global.get_result(ctx).get_type(ctx);
        global.set_constant(
            ctx,
            GlobalConstantOp::import_value(ctx, k, ty).map_err(shown)?,
        );
    } else {
        return Err("no rule sets it back on its op".to_string());
    }
    Ok(())
}

/// Replace the `mojito.pointer_convert` `op` with the op the importer's
/// rule picks for its closed types ([`pointer_conversion`]), keeping its
/// result's name and its location: `lit.ref_to_pointer` from a reference
/// to its own pointer.
fn repick_pointer_conversion(ctx: &mut Context, op: Ptr<Operation>) {
    let (operand, result) = {
        let operation = op.deref(ctx);
        match (operation.operands().next(), operation.results().next()) {
            (Some(operand), Some(result)) => (operand, result),
            _ => return,
        }
    };
    let picked = pointer_conversion(ctx, operand, result.get_type(ctx));
    if Operation::get_op::<PointerConvertOp>(picked, ctx).is_some() {
        Operation::erase(picked, ctx);
        return;
    }
    let location = op.deref(ctx).loc().clone();
    picked.deref_mut(ctx).set_loc(location);
    picked.insert_before(ctx, op);
    let replacement = picked.deref(ctx).get_result(0);
    replacement.set_name(ctx, result.given_name(ctx));
    result.replace_all_uses_with(ctx, &replacement);
    Operation::erase(op, ctx);
}

/// Remove the attribute `op` holds under `key`, if any.
fn clear_attribute(ctx: &Context, op: Ptr<Operation>, key: &Identifier) {
    op.deref_mut(ctx).attributes.0.remove(key);
}

/// Whether `expr` applies a function anywhere below.
fn applies(expr: &ParamExpr) -> bool {
    let mut applies = false;
    expr.visit(&mut |node| applies |= matches!(node.kind(), ParamKind::Apply { .. }));
    applies
}

/// The callee attribute of a call of the lifecycle member `instance`, which
/// takes its instance's type once the module is rebuilt.
fn member_symbol(ctx: &Context, instance: &str) -> FuncSymbolAttr {
    FuncSymbolAttr {
        symbol: instance.to_string(),
        arguments: Vec::new(),
        signature: NoneType::get(ctx).into(),
    }
}

/// Whether the copy or move `site`'s operand has its result's type, as MIR
/// forwards only such a copy.
fn same_operand_type(ctx: &Context, site: Ptr<Operation>) -> bool {
    let operation = site.deref(ctx);
    operation.get_operand(0).get_type(ctx) == operation.get_result(0).get_type(ctx)
}

/// Whether an operand of the `pop` or `index` op `op` is a struct that is
/// no pointer, whose operator becomes its method's call.
fn operates_on_struct(ctx: &Context, params: &ExportContext, op: Ptr<Operation>) -> bool {
    let types: Vec<TypeHandle> = op
        .deref(ctx)
        .operands()
        .map(|operand| operand.get_type(ctx))
        .collect();
    types
        .into_iter()
        .any(|ty| export_type(ctx, params, ty).is_ok_and(|ty| calls_operator_method(&ty)))
}

/// The failure of a package declaration the elaboration of `program`
/// reached that does not decode: a miss to every lookup that reached it, so
/// it outranks whatever that miss made the elaboration conclude, an
/// import's failure and an instance's refusal included.
fn undecodable_declarations(program: &MirProgram) -> Option<MonoError> {
    let failures = program
        .declarations
        .imported
        .as_ref()
        .map_or_default(mojito_mir::mir::link::ImportedDeclarations::failures);
    (!failures.is_empty()).then(|| MonoError {
        kind: MonoErrorKind::Decode,
        function: None,
        construct: failures.join("; "),
    })
}

/// The failure of the package body `template` when the elaboration
/// reaches it: a package declaration its lowering reached that does not
/// decode, which outranks the symptoms its miss caused, then its finish's
/// and the verifier's findings.
fn package_body_failure(bodies: &PackageBodies, template: &str) -> Option<MonoError> {
    let failure = |kind, findings: &[String]| {
        (!findings.is_empty()).then(|| MonoError {
            kind,
            function: Some(template.to_string()),
            construct: findings.join("; "),
        })
    };
    failure(MonoErrorKind::Decode, bodies.reached(template))
        .or_else(|| failure(MonoErrorKind::Verify, bodies.findings(template)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_construct_has_a_distinct_name() {
        let mut names: Vec<_> = Construct::ALL
            .iter()
            .map(|construct| construct.name())
            .collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), Construct::ALL.len());
    }
}
