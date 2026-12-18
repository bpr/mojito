//! The elaborator over `kgen.generator` ops: upstream's
//! `ElaborateGenerators` (`Elaborator.cpp`), building each instance a
//! program demands as a `kgen.func` of the dialects.
//!
//! It shares `mono`'s worklist, instance keys and names, and call binding
//! ([`crate::native::mono`]): [`elaborate`] demands each entry, pops each
//! pending instance, and materializes it by cloning its generator, never
//! through `mono`'s own `materialize`.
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
//! failure `mono` raises in the code it shares ends the run, as in `mono`.
//!
//! `mono` keeps `kgen.is_run_in_comptime_interpreter`, which upstream folds
//! to `false` once it has elaborated (`Elaborator.cpp:3040`); the
//! elaborator copies `mono`, whose output it is checked against.
//!
//! A callee's receiver type is read from its MIR template's entry slot
//! when its call holds none (`mono`'s `receiver_pattern`): each generator
//! is imported from that template, so the fact is the generator's
//! entry-block argument, read where it was made until R3276 (W4.1) moves
//! what the dialects need of MIR below both crates.
//!
//! An instance binding parameters is cloned like any other, then each
//! parameter use on the cloned ops is closed under its bindings by the code
//! `mono` closes it with (`mono`'s seam), as upstream's `processOp`
//! (`:1718`) concretizes each op it lists: every value type, a parameter
//! constant (`:649`), an assertion (`:265`), a call's compile-time facts
//! (`:913`), and every other attribute (`:327`). Nothing runs: a use only
//! running a compile-time application closes is refused by name.
//!
//! A `comptime if` is decided where the walk reaches it, as upstream's
//! `processComptimeIfOp` (`:1084`) and `mono`'s `select.rs` decide it: the
//! first condition that holds under the instance picks its arm, else the
//! `else` region, by `mono`'s own test, and only a condition running an
//! application decides is refused. The taken arm is walked, then spliced
//! where the op stood (`replace_with_region`): its `hlcf.comptime_yield`
//! gives the op's results their values, and any other terminator ends the
//! block, whose ops after the op go once their assertions are decided, as
//! `mono` drops the dead tail where upstream leaves a dead block for the
//! canonicalizer.
//!
//! A parameter constant `mono` builds at run time, a reflected name list
//! read at an `Array`, is that construction instead
//! ([`Specializer::construct_constant`]): the list-literal initializer's
//! call over the names, as `mono` builds it, over registers past the
//! instance's own, each call it makes bound and its instance demanded. Its
//! ops replace the constant once the walk ends
//! (`GeneratorModule::import_ops`).
//!
//! A struct type an instance holds concretizes to the struct instance the
//! module declares, as upstream's types name their instance: each accepted
//! instance seeds `mono`'s struct discovery with its value types, and the
//! module's `lit.struct_decl` ops are replaced by `mono`'s declarations of
//! the instances (`GeneratorModule::declare_structs`). The lifecycle members
//! a body demands without naming them (a drop's destructor, a copy's or
//! move's constructor) are demanded from the same summary `mono` takes of
//! its body.
//!
//! A lifecycle op becomes the direct call its witness concretizes to
//! (`mojito_dialect::transforms::lifecycle_calls`): a copy or move calls the
//! member `mono` names, forwarding where the member runs no code, and a drop
//! calls the destructor or is erased where none runs. A drop that only
//! tears its value down field by field is refused by name. Once every
//! instance is built, each call of an instance whose declaration passes its
//! result in a slot is rewritten to pass one, as upstream's
//! `LowerArgConventions` rewrites a call by its concrete callee
//! (`lower_arg_conventions::pass_result_slot`).
//!
//! The whole build, the generators' module and its `Context` included,
//! runs on the deep stack `mono` runs on ([`on_elaborator_stack`]), since
//! parametric instances recurse through types.

use std::collections::HashMap;
use std::fmt;

use mojito_common::token::SourceSpan;
use mojito_dialect::export::value_register;
use mojito_dialect::fold::FoldAdaptor;
use mojito_dialect::hlcf::ops::{
    ComptimeForOp, ComptimeIfOp, ComptimeYieldOp, INLINED_CF_SCOPE, LoopOp, label,
};
use mojito_dialect::import::{GeneratorModule, pointer_conversion};
use mojito_dialect::kgen::call::{CallOp, CallOpInterface, FuncSymbolAttr, RaiseEdgeInterface};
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
use mojito_dialect::mojito::aggregate::FieldGetOp;
use mojito_dialect::mojito::call::{CallAttr, export_param_args};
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
    OneRegionInterface, OneResultInterface, SingleBlockRegionInterface, SymbolOpInterface,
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
use mojito_dialect::pop::memory::GlobalConstantOp;
use mojito_dialect::pop::scalar::{ATTR_KEY_FASTMATH, set_fastmath};
use mojito_dialect::pop::simd::{ATTR_KEY_MASK, ShuffleOp, export_mask, import_mask};
use mojito_dialect::transforms::callees::Callees;
use mojito_dialect::transforms::lifecycle_calls::{
    copy_source, forward, lower_copy, lower_drop, lower_move, spill_copied_value,
};
use mojito_dialect::transforms::lower_arg_conventions::pass_result_slot;
use mojito_dialect::transforms::trivial_types::TrivialTypes;
use mojito_dialect::types::{ExportContext, export_ty_args, export_type, import_type};
use mojito_dialect::{PatternRewriter, named_register_bound, ops_after, replace_with_region};
use mojito_mir::mir::text::package::PackageBodies;
use mojito_mir::mir::{Const, MirDeclarations, MirFunction, MirProgram, Reg, SourcePoint};
use mojito_native_core::target::NativeTarget;
use mojito_types::param_expr::{ParamContext, ParamExpr, ParamKind};
use mojito_types::types::{LaneMask, Ty, TyKind};

use crate::native::mono::{
    Bindings, CallFacts, CallReceiver, Closed, Construction, DirectBinding, DirectReceiver,
    MonoError, MonoErrorKind, Specializer, calls_operator_method, on_elaborator_stack,
};

/// The program `elaborate` made of a module of generators.
pub struct Elaborated {
    /// The module, its body rebuilt to hold the accepted instances.
    pub module: ModuleOp,
    /// The instance each requested entry names, as `mono` answers it.
    pub entries: HashMap<String, String>,
    /// Each accepted instance and its template, in demand order.
    pub instances: Vec<(String, String)>,
    /// Each construct an instance was refused for, in demand order.
    pub refusals: Vec<Refusal>,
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
    /// An `hlcf.comptime_for` and its exits.
    ComptimeFor,
    /// A `kgen.call` passing a compile-time argument in a run-time
    /// register.
    CallParamRegister,
    /// A `kgen.call_param`, a call through a trait's requirement.
    CallWitness,
    /// A `mojito.call_method`.
    CallMethod,
    /// A `kgen.rebind`.
    Rebind,
    /// A `mojito.operator_call`, or a `pop` or `index` op over a struct
    /// operand, which `mono` makes its operator method's call.
    OperatorOnStruct,
    /// A `kgen.call` whose binding meets a compile-time application.
    CallApplication,
    /// A `kgen.param_constant` or `kgen.param_assert` whose value only
    /// running a compile-time application answers.
    ConstantApplication,
    /// A type only running a compile-time application closes.
    TypeApplication,
    /// A `pop.simd_shuffle` whose mask only running a compile-time
    /// application closes.
    LaneMask,
    /// A `kgen.call` passing a pack whole.
    CallSpread,
    /// A `kgen.struct_concat`.
    PackConcat,
    /// A `kgen.call` of a function nested in another.
    CallNested,
    /// A `kgen.call_indirect`.
    CallIndirect,
    /// A `mojito.closure_make`.
    Closure,
    /// A constant naming a function.
    FunctionValue,
    /// A `kgen.call` of a generator without its unused arguments, whose
    /// call drops the arguments that bound them.
    CallRemovedArgument,
    /// A template whose body forwards a callee's removed arguments or
    /// parameters.
    CalleeRemovedForwards,
    /// A `mojito.drop_reg` of an owned value whose type names no
    /// destructor, which `mono` drops by its parts.
    DropByParts,
    /// A `mojito.variant_copy`, which `mono` copies by its alternatives.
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
}

impl Construct {
    /// Every construct, in owner order.
    pub const ALL: [Self; 28] = [
        Self::ParameterConstant,
        Self::SubstitutedType,
        Self::ParameterAttribute,
        Self::ComptimeFor,
        Self::CallParamRegister,
        Self::CallWitness,
        Self::CallMethod,
        Self::Rebind,
        Self::OperatorOnStruct,
        Self::CallApplication,
        Self::ConstantApplication,
        Self::TypeApplication,
        Self::LaneMask,
        Self::CallSpread,
        Self::PackConcat,
        Self::CallNested,
        Self::CallIndirect,
        Self::Closure,
        Self::FunctionValue,
        Self::CallRemovedArgument,
        Self::CalleeRemovedForwards,
        Self::DropByParts,
        Self::VariantCopy,
        Self::ValueParameterRead,
        Self::GeneratorImport,
        Self::NotAGeneratorOp,
        Self::Verifier,
        Self::CalleeRefused,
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
            Self::ComptimeFor => "comptime-for",
            Self::CallParamRegister => "call-param-register",
            Self::CallWitness => "call-witness",
            Self::CallMethod => "call-method",
            Self::Rebind => "rebind",
            Self::OperatorOnStruct => "operator-on-struct",
            Self::CallApplication => "call-application",
            Self::ConstantApplication => "constant-application",
            Self::TypeApplication => "type-application",
            Self::LaneMask => "lane-mask",
            Self::CallSpread => "call-spread",
            Self::PackConcat => "pack-concat",
            Self::CallNested => "call-nested",
            Self::CallIndirect => "call-indirect",
            Self::Closure => "closure",
            Self::FunctionValue => "function-value",
            Self::CallRemovedArgument => "call-removed-argument",
            Self::CalleeRemovedForwards => "callee-removed-forwards",
            Self::GeneratorImport => "generator-import",
            Self::NotAGeneratorOp => "not-a-generator-op",
            Self::Verifier => "verifier",
            Self::CalleeRefused => "callee-refused",
        }
    }

    /// The slice of `docs/pliron-backend-pivot-plan.md` that instantiates
    /// the construct; `callee` for a caller waiting on its callee's, and
    /// `none` for one no generator body holds or no instance should meet.
    pub const fn owner(self) -> &'static str {
        match self {
            Self::ComptimeFor => "W1.20b",
            Self::CallParamRegister
            | Self::CallWitness
            | Self::CallMethod
            | Self::Rebind
            | Self::OperatorOnStruct => "W1.21",
            Self::CallApplication
            | Self::ConstantApplication
            | Self::TypeApplication
            | Self::LaneMask => "W1.22",
            Self::CallSpread | Self::PackConcat => "W1.23",
            Self::CallNested | Self::CallIndirect | Self::Closure | Self::FunctionValue => "W1.24",
            Self::CallRemovedArgument | Self::CalleeRemovedForwards => "W1.25",
            Self::ParameterConstant
            | Self::SubstitutedType
            | Self::ParameterAttribute
            | Self::DropByParts
            | Self::VariantCopy
            | Self::ValueParameterRead
            | Self::GeneratorImport
            | Self::NotAGeneratorOp
            | Self::Verifier => "none",
            Self::CalleeRefused => "callee",
        }
    }
}

impl fmt::Display for Construct {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Elaborate the program `generators` holds from `entries`, as
/// `mono::specialize_importing` elaborates `program`, the MIR it was
/// imported from, against `package`, laying out for `target`.
///
/// # Errors
///
/// Every failure `mono` raises in the code the two share: an entry with
/// no body or an unbound parameter, a member its bindings disprove, an
/// instance past the budget, a colliding symbol, a call that does not
/// bind.
pub fn elaborate(
    ctx: &mut Context,
    locate: &(dyn Fn(&SourceSpan) -> Option<SourcePoint> + Sync),
    program: &MirProgram,
    package: Option<&PackageBodies>,
    entries: &[String],
    target: Option<&NativeTarget>,
) -> Result<Elaborated, MonoError> {
    on_elaborator_stack(|| {
        let mut generators =
            GeneratorModule::new(ctx, program, locate).map_err(|error| MonoError {
                kind: MonoErrorKind::Unsupported,
                function: None,
                construct: format!("the program does not import: {}", error.disp(ctx)),
            })?;
        elaborate_generators(ctx, &mut generators, program, package, entries, target)
    })
}

/// The constructs every op of the generator `op` holds, by the rule
/// [`elaborate`] refuses them by.
///
/// No call is bound and no type substituted: this is what a census counts
/// of a body the elaborator never reaches. A call is counted by what it
/// holds alone: a pack passed whole, or a compile-time argument in a
/// register.
pub fn generator_constructs(ctx: &Context, op: Ptr<Operation>) -> Vec<(Construct, String)> {
    let params = ExportContext::from(ParamContext::new());
    let mut found = Vec::new();
    for inner in nested_ops(ctx, op) {
        match classify(ctx, &params, inner) {
            Site::Refused(construct, detail) => found.push((construct, detail)),
            Site::Call(call) => {
                let gap = call.gap(ctx);
                let detail = || {
                    format!(
                        "`kgen.call` of `{}`",
                        call.callee(ctx).map_or_default(|callee| callee.symbol)
                    )
                };
                if gap
                    .as_ref()
                    .is_some_and(|gap| gap.spread != OptionalNumber::Absent)
                {
                    found.push((Construct::CallSpread, detail()));
                }
                if gap.is_some_and(|gap| gap.param_args.iter().any(|argument| argument.value)) {
                    found.push((Construct::CallParamRegister, detail()));
                }
            }
            Site::Constant(constant) => {
                if let Some(Ok(Const::Param(expr))) = constant
                    .constant(ctx)
                    .map(|value| export_constant(ctx, &params, &value))
                    && matches!(expr.kind(), ParamKind::Apply { .. })
                {
                    found.push((
                        Construct::ConstantApplication,
                        format!("`kgen.param_constant` of `{expr}`"),
                    ));
                }
            }
            Site::Shuffle(shuffle) => {
                let templated = shuffle.mask(ctx).is_none_or(|mask| {
                    !matches!(export_mask(ctx, &params, &mask), Ok(LaneMask::Known(_)))
                });
                if templated {
                    found.push((Construct::LaneMask, "`pop.simd_shuffle`".to_string()));
                }
            }
            Site::ComptimeIf(comptime_if) => {
                let applied = comptime_if
                    .conds(ctx)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|cond| export_const(ctx, &params, cond).ok())
                    .find_map(|cond| match cond {
                        Const::Param(expr) if applies(&expr) => Some(expr),
                        _ => None,
                    });
                if let Some(expr) = applied {
                    found.push((
                        Construct::ConstantApplication,
                        format!("`hlcf.comptime_if` of `{expr}`"),
                    ));
                }
            }
            Site::Generic
            | Site::Assert(_)
            | Site::FieldGet(_)
            | Site::PointerConvert
            | Site::Lifecycle(_) => {}
        }
    }
    found
}

/// [`elaborate`] over the module `generators` builds, on the elaborator's
/// stack.
fn elaborate_generators(
    ctx: &mut Context,
    generators: &mut GeneratorModule<'_>,
    program: &MirProgram,
    package: Option<&PackageBodies>,
    entries: &[String],
    target: Option<&NativeTarget>,
) -> Result<Elaborated, MonoError> {
    let mut specializer = Specializer::new(program, target).importing(package);
    let mut entry_map = HashMap::new();
    for entry in entries {
        entry_map.insert(entry.clone(), specializer.demand_entry(entry)?);
    }
    let params = ExportContext::from(ParamContext::new());
    let mut accepted = Vec::new();
    let mut refusals = Vec::new();
    while let Some((key, bindings)) = specializer.next_pending() {
        let bindings = specializer.begin(&key, &bindings);
        let name = specializer.instance_name(&key).to_string();
        let template = key.template().to_string();
        let mut instance = Instantiation {
            ctx: &mut *ctx,
            specializer: &mut specializer,
            params: &params,
            name,
            template,
            refusals: Vec::new(),
            calls: Vec::new(),
            types: HashMap::new(),
            lifecycle: Vec::new(),
            members: Vec::new(),
            next_register: None,
            constructions: Vec::new(),
        };
        let made = instance.instantiate(generators, package, &bindings);
        let Instantiation {
            name,
            template,
            refusals: found,
            calls,
            members,
            ..
        } = instance;
        let made = made?;
        specializer.settle(&key, made.is_some());
        match made {
            Some(op) => accepted.push(Accepted {
                name,
                template,
                op,
                calls,
                members,
            }),
            None => refusals.extend(found),
        }
    }
    generators
        .declare_structs(ctx, specializer.output_structs())
        .map_err(|error| MonoError {
            kind: MonoErrorKind::Unsupported,
            function: None,
            construct: format!("a struct instance does not import: {}", error.disp(ctx)),
        })?;
    let module = generators.module();
    let instances = rebuild_module(ctx, module, accepted, &mut refusals);
    Ok(Elaborated {
        module,
        entries: entry_map,
        instances,
        refusals,
    })
}

/// What the op walk makes of one op, by upstream's `processOp` dispatch
/// (`Elaborator.cpp:1718`).
enum Site {
    /// An op whose types and attributes close under the instance
    /// (`processGenericOp`).
    Generic,
    /// A `kgen.call` the elaborator binds (`processCallOp`).
    Call(CallOp),
    /// A `kgen.param_constant` holding a parameter expression
    /// (`processParamConstantOp`).
    Constant(ParamConstantOp),
    /// A `kgen.param_assert` (`processParamAssertOp`).
    Assert(ParamAssertOp),
    /// An `hlcf.comptime_if` (`processComptimeIfOp`).
    ComptimeIf(ComptimeIfOp),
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
    Refused(Construct, String),
}

/// Whether the walk of a block goes on past a decided `comptime if`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Continues,
    /// Its taken arm left the block.
    Ends,
}

/// One instance being made.
struct Instantiation<'e, 'a> {
    ctx: &'e mut Context,
    specializer: &'e mut Specializer<'a>,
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
    /// which it references as a call does its callee.
    members: Vec<String>,
    /// The register the next construction counts from, once one is built
    /// or a `comptime if` spliced ([`Self::prime_registers`]).
    next_register: Option<u32>,
    /// Each construction the walk met, built once it ends.
    constructions: Vec<Built>,
}

/// The construction `mono` builds in place of a constant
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
    /// The lifecycle members its variant ops name.
    members: Vec<String>,
}

impl Accepted {
    /// Every instance it references: each call's callee and each member a
    /// variant op names.
    fn references(&self) -> impl Iterator<Item = &String> {
        self.calls
            .iter()
            .map(|(_, callee)| callee)
            .chain(&self.members)
    }
}

impl Instantiation<'_, '_> {
    /// The instance of its template, demanded under `bindings`, as a
    /// detached `kgen.func`; `None` when it is refused, its refusals
    /// recorded.
    fn instantiate(
        &mut self,
        generators: &mut GeneratorModule<'_>,
        package: Option<&PackageBodies>,
        bindings: &Bindings,
    ) -> Result<Option<Ptr<Operation>>, MonoError> {
        let generator = match package {
            Some(bodies) => generators.materialize(self.ctx, bodies, &self.template),
            None => Ok(generators.function(&self.template)),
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
        if let Some(body) = &body
            && (!body.callee_removed_args.is_empty() || !body.callee_removed_params.is_empty())
        {
            self.refuse(
                Construct::CalleeRemovedForwards,
                "`mojito.body` lists a callee's removed arguments".to_string(),
            );
        }
        let declaration = match self.specializer.declaration(&self.template).cloned() {
            Some(declaration) => match self.specializer.close_declaration(
                &self.template,
                declaration,
                bindings,
                &self.name,
            )? {
                Closed::Value(declaration) => Some(declaration),
                Closed::Application(application) => {
                    self.refuse(
                        Construct::TypeApplication,
                        format!("the declaration applies `{application}`"),
                    );
                    return Ok(None);
                }
            },
            None => None,
        };
        let error_slot = body
            .as_ref()
            .map_or(OptionalNumber::Absent, |body| body.error_slot.clone());
        let instance = match self.instance_op(generator, declaration.as_ref(), error_slot, bindings)
        {
            Ok(instance) => instance,
            Err((construct, detail)) => {
                self.refuse(construct, detail);
                return Ok(None);
            }
        };
        self.walk(instance, bindings)?;
        if self.refusals.is_empty() {
            self.build_constructions(generators);
        }
        if self.refusals.is_empty() {
            self.declare(instance, declaration)?;
            self.lower_lifecycle(instance)?;
        }
        if self.refusals.is_empty() {
            Ok(Some(instance))
        } else {
            Operation::erase(instance, self.ctx);
            Ok(None)
        }
    }

    /// Record the instance's closed `declaration`, declare each struct
    /// instance the types of `instance`'s values and its signature reach,
    /// and demand the lifecycle members its sites run without naming them,
    /// as `mono` discovers an instance's structs before it names its
    /// sites: a drop tears its value down, a copy or move relocates its
    /// result, and a `kgen.variant_create` naming no constructor copies
    /// its payload in.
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
        let types: Vec<Ty> = handles
            .into_iter()
            .filter(|handle| seen.insert(*handle))
            .filter_map(|handle| export_type(self.ctx, self.params, handle).ok())
            .collect();
        self.specializer.declare_instance(
            &self.template,
            &self.name,
            declaration,
            types.clone(),
        )?;
        let (mut torn_down, mut copied, mut moved) = (Vec::new(), Vec::new(), Vec::new());
        for &site in &self.lifecycle {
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
        self.specializer
            .demand_lifecycle_members(&self.template, torn_down, (copied, moved), types)
    }

    /// Lower each lifecycle op the walk met to the call of the member its
    /// type names in the instance, as `mono` names and lowers an instance's
    /// sites: every drop first (`lower_drops`), then every copy and move
    /// (`lower_copies_and_moves`), then each copy constructor's call taking
    /// a memory-only value in a register spilled (`address_copied_values`),
    /// then each site whose member runs no code forwarded. A drop the
    /// instance ends by its parts, and a site naming a member it cannot
    /// call, are refused.
    fn lower_lifecycle(&mut self, instance: Ptr<Operation>) -> Result<(), MonoError> {
        let declarations = MirDeclarations::default();
        let types = TrivialTypes::new(declarations);
        let callees = Callees::default();
        let constants = |_: &Context, _: Value| None;
        let adaptor = FoldAdaptor::new(&types, &callees, &constants);
        let mut rewriter = PatternRewriter::new(self.ctx, instance, adaptor);
        let sites = std::mem::take(&mut self.lifecycle);
        let mut named = Vec::with_capacity(sites.len());
        for site in sites {
            let Some((ty, member)) = self.lifecycle_site(site) else {
                continue;
            };
            let instance = self
                .specializer
                .lifecycle_member(&self.template, &ty, member)?;
            named.push((site, ty, instance));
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
            self.members.extend(member);
        }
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

    /// The type of the value the lifecycle op `site` copies, moves, or
    /// drops, and the member that runs on it, as `mono` names a site: a
    /// copy's or move's result type, a drop's operand type, and the payload
    /// a `kgen.variant_create` moves in.
    fn lifecycle_site(&mut self, site: Ptr<Operation>) -> Option<(Ty, &'static str)> {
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

    /// Lower the `mojito.drop_reg` `drop` of a value of `ty`: the call of
    /// its `destructor`, or nothing where its death runs no code; a death
    /// `mono` ends by the value's parts is refused.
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
    /// a register of a memory-only type that is no reference, as `mono`'s
    /// `address_copied_values` does.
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

    /// Walk the ops of `block`: close each block argument's and each
    /// result's type under `bindings`, then process the op by its kind:
    /// close a parameter constant, decide an assertion, bind a direct call,
    /// decide a `comptime if` and splice its taken arm
    /// ([`Self::process_comptime_if`]), and refuse each other construct.
    /// The walk ends where a taken arm leaves the block. A refused op's
    /// regions are not walked, since `mono` elaborates them only once it
    /// has decided the op (each iteration of a `comptime for`), nor is what
    /// follows a refused compile-time op one of whose regions may leave the
    /// block.
    fn walk_block(&mut self, block: Ptr<BasicBlock>, bindings: &Bindings) -> Result<(), MonoError> {
        let arguments: Vec<Value> = block.deref(self.ctx).arguments().collect();
        for argument in arguments {
            self.close_value_type(argument, bindings);
        }
        let ops: Vec<_> = block.deref(self.ctx).iter(self.ctx).collect();
        for inner in ops {
            let results: Vec<Value> = inner.deref(self.ctx).results().collect();
            for result in results {
                self.close_value_type(result, bindings);
            }
            match classify(self.ctx, self.params, inner) {
                Site::Generic => {
                    self.process_attributes(inner, bindings)?;
                    if Operation::is_op::<VariantCreateOp>(inner, self.ctx) {
                        self.lifecycle.push(inner);
                    }
                    self.walk(inner, bindings)?;
                }
                Site::Call(call) => self.bind_call(call, bindings)?,
                Site::Constant(constant) => {
                    if self.process_constant(constant, bindings)? {
                        self.process_attributes(inner, bindings)?;
                    }
                }
                Site::Assert(assert) => self.process_assert(assert, bindings)?,
                Site::ComptimeIf(op) => {
                    if self.process_comptime_if(op, bindings)? == Flow::Ends {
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
                // What follows an unrolled `comptime for` that may leave
                // is undecided too: an iteration that leaves ends the
                // block, which `mono` then never elaborates.
                Site::Refused(construct @ Construct::ComptimeFor, detail) => {
                    self.refuse(construct, detail);
                    if may_leave(self.ctx, inner) {
                        break;
                    }
                }
                Site::Refused(construct, detail) => self.refuse(construct, detail),
            }
        }
        Ok(())
    }

    /// Decide the `comptime if` `op` under `bindings` and splice its taken
    /// arm where it stood, as upstream's `processComptimeIfOp`
    /// (`Elaborator.cpp:1084`) and `mono`'s `select.rs` do: the first
    /// condition that holds picks its arm, else the `else` region; the
    /// arm's ops are walked, then moved before `op`. An arm ending in
    /// `hlcf.comptime_yield` gives the op's results its values; one ending
    /// in any other terminator ends the block, whose ops after `op` go,
    /// their assertions decided first ([`dead_tail_asserts`]), as `mono`
    /// still judges them. A condition only running an application decides
    /// is refused, its arms unwalked. Whether the block goes on past `op`.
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
        let arm = match self
            .specializer
            .decide_comptime_if(&self.template, &conds, bindings)?
        {
            Closed::Value(arm) => arm.unwrap_or(conds.len()),
            Closed::Application(application) => {
                self.refuse(
                    Construct::ConstantApplication,
                    format!("`hlcf.comptime_if` applies `{application}`"),
                );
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
    /// before a splice drops a region, as `mono` mints them past the
    /// registers of its template, untaken arms included.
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
    fn close_value_type(&mut self, value: Value, bindings: &Bindings) {
        let handle = value.get_type(self.ctx);
        match self.close_handle(handle, bindings) {
            Ok(closed) if closed != handle => value.set_type(self.ctx, closed),
            Ok(_) => {}
            Err((construct, detail)) => self.refuse(construct, detail),
        }
    }

    /// The type `handle` closes to under `bindings`, as `mono` substitutes
    /// every type a body holds, or its refusal: an application only
    /// running answers, or a generic struct's application, which the
    /// instance names as the struct's instance.
    fn close_handle(
        &mut self,
        handle: TypeHandle,
        bindings: &Bindings,
    ) -> Result<TypeHandle, (Construct, String)> {
        if let Some(closed) = self.types.get(&handle) {
            return closed.clone();
        }
        let closed = match export_type(self.ctx, self.params, handle) {
            Err(error) => Err((Construct::NotAGeneratorOp, error.disp(self.ctx).to_string())),
            Ok(ty) => match self.specializer.close_type(&ty, bindings) {
                Err(error) => Err((Construct::SubstitutedType, format!("`{ty}`: {error}"))),
                Ok(Closed::Application(application)) => Err((
                    Construct::TypeApplication,
                    format!("`{ty}` applies `{application}`"),
                )),
                Ok(Closed::Value(closed)) if closed == ty => Ok(handle),
                Ok(Closed::Value(closed)) => import_type(self.ctx, &closed).map_err(|error| {
                    (
                        Construct::SubstitutedType,
                        format!("`{ty}` is `{closed}`: {}", error.disp(self.ctx)),
                    )
                }),
            },
        };
        self.types.insert(handle, closed.clone());
        closed
    }

    /// Close the `kgen.param_constant` `constant`'s value under `bindings`
    /// and retype its result by it, as upstream's `processParamConstantOp`
    /// does (`Elaborator.cpp:649`): `mono`'s answer for it, or a refusal of
    /// a value only running an application answers, or one the instance
    /// leaves open. A value `mono` builds at run time is its construction
    /// instead ([`Self::construct_constant`]). Whether it closed to a
    /// constant.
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
            // A closed value keeps the type its template spelled it at,
            // which the instance closes with the result's, as upstream's
            // `processParamConstantOp` retypes the attribute.
            Some((ty, Ok(k))) if ty != result_type => {
                return Ok(self.retype_constant(constant, &k, result_type));
            }
            _ => return Ok(true),
        };
        let ty = export_type(ctx, self.params, result_type).ok();
        let answer =
            self.specializer
                .close_constant(&self.template, &value, bindings, ty.as_ref())?;
        let k = match answer {
            Closed::Application(application) => {
                self.refuse(
                    Construct::ConstantApplication,
                    format!("`kgen.param_constant` of `{value}` applies `{application}`"),
                );
                return Ok(false);
            }
            Closed::Value(None) => {
                self.refuse(
                    Construct::ParameterConstant,
                    format!("`kgen.param_constant` of `{value}` stays open"),
                );
                return Ok(false);
            }
            Closed::Value(Some(k)) => k,
        };
        if let Some(ty) = &ty
            && self.construct_constant(constant, (&k, ty), bindings)?
        {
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

    /// Whether the closed `k` of `constant`, read at the type `ty`, is
    /// built at run time, as `mono` builds a reflected name list read at an
    /// `Array` ([`Specializer::construct_constant`]): its construction,
    /// over registers past the instance's own, waits for the walk to end
    /// ([`Self::build_constructions`]). A construction whose call binds as
    /// no direct call the elaborator makes is refused, as that call is.
    fn construct_constant(
        &mut self,
        constant: ParamConstantOp,
        (k, ty): (&Const, &Ty),
        bindings: &Bindings,
    ) -> Result<bool, MonoError> {
        let ctx = &*self.ctx;
        let result = constant.get_result(ctx);
        let Ok(dest) = value_register(ctx, result) else {
            return Ok(false);
        };
        self.prime_registers(constant.get_operation());
        let first_register = self.next_register.unwrap_or(0);
        let construction = self.specializer.construct_constant(
            &self.template,
            (k, ty),
            bindings,
            (Reg(dest), first_register),
        )?;
        match construction {
            None => Ok(false),
            Some(Construction::Built { fragment, callees }) => {
                self.next_register = Some(fragment.n_regs);
                self.constructions.push(Built {
                    constant,
                    dest,
                    fragment,
                    callees,
                });
                Ok(true)
            }
            Some(Construction::Unbound { callee, binding }) => {
                let construct = match binding {
                    DirectBinding::Application => Construct::CallApplication,
                    DirectBinding::Bound { .. } => Construct::CallRemovedArgument,
                };
                self.refuse(
                    construct,
                    format!("`kgen.call` of `{callee}` constructing `{ty}`"),
                );
                Ok(true)
            }
        }
    }

    /// Build each construction the walk met in place of its constant, as
    /// `mono` builds it: its ops imported before the constant, each at the
    /// constant's location and the constant's register's span on the value
    /// defining it, each call naming the instance it binds, and every use
    /// of the constant that value's.
    fn build_constructions(&mut self, generators: &mut GeneratorModule<'_>) {
        for built in std::mem::take(&mut self.constructions) {
            let op = built.constant.get_operation();
            let imported =
                match generators.import_ops(self.ctx, &self.template, &built.fragment, op) {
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
            let location = op.deref(ctx).loc().clone();
            let span = value_location(ctx, result);
            for &new in &imported.ops {
                let spans = new
                    .deref(ctx)
                    .results()
                    .map(|defined| {
                        if defined == value {
                            span.clone()
                        } else {
                            Location::Unknown
                        }
                    })
                    .collect();
                new.deref_mut(ctx).set_loc(fused_location(&location, spans));
            }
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
    /// its lanes, as `mono` closes a lane mask, or refuse one only running
    /// an application answers. Whether it closed.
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
        let lanes = match self
            .specializer
            .close_mask(&self.template, &expr, bindings)?
        {
            Closed::Value(Some(lanes)) => lanes,
            Closed::Value(None) => {
                self.refuse(
                    Construct::ParameterAttribute,
                    format!("`pop.simd_shuffle`'s `mask` holds `{expr}`"),
                );
                return Ok(false);
            }
            Closed::Application(application) => {
                self.refuse(
                    Construct::LaneMask,
                    format!("`pop.simd_shuffle`'s `mask` applies `{application}`"),
                );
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
        match self.specializer.decide_assertion(
            &self.template,
            &cond,
            message.as_ref(),
            bindings,
        )? {
            Closed::Value(()) => Operation::erase(assert.get_operation(), self.ctx),
            Closed::Application(application) => self.refuse(
                Construct::ConstantApplication,
                format!("`kgen.param_assert` applies `{application}`"),
            ),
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
    ) -> Result<Ptr<Operation>, (Construct, String)> {
        let Some(generator_values) = function_type(self.ctx, generator) else {
            return Err((
                Construct::GeneratorImport,
                format!("`{}` has no `functionType`", self.template),
            ));
        };
        let (inputs, results) = generator_values
            .deref(self.ctx)
            .downcast_ref::<FunctionType>()
            .map_or_else(Default::default, |values| {
                (values.arg_types(), values.res_types())
            });
        let inputs = inputs
            .into_iter()
            .map(|input| self.close_handle(input, bindings))
            .collect::<Result<Vec<_>, _>>()?;
        let results = results
            .into_iter()
            .map(|result| self.close_handle(result, bindings))
            .collect::<Result<Vec<_>, _>>()?;
        self.instance_func(generator, declaration, error_slot, inputs, results)
            .map_err(|detail| (Construct::GeneratorImport, detail))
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
        let symbol = generator_op.get_symbol_name(ctx);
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

    /// Bind the direct call `call` and name the instance it demands, as
    /// `mono`'s `call` rewrite does, or refuse it by what it holds.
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
        if gap.spread != OptionalNumber::Absent {
            self.refuse(
                Construct::CallSpread,
                format!("`kgen.call` of `{}`", callee.symbol),
            );
            return Ok(());
        }
        if gap.param_args.iter().any(|argument| argument.value) {
            self.refuse(
                Construct::CallParamRegister,
                format!("`kgen.call` of `{}`", callee.symbol),
            );
            return Ok(());
        }
        if self.specializer.is_nested(&callee.symbol) {
            self.refuse(
                Construct::CallNested,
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
        // A binding reads the call's facts as the instance closes them,
        // which `mono` does before it binds.
        let facts = match self.specializer.close_call_facts(
            &self.template,
            &callee.symbol,
            facts,
            bindings,
        )? {
            Closed::Value(facts) => facts,
            Closed::Application(application) => {
                self.refuse(
                    Construct::CallApplication,
                    format!("`kgen.call` of `{}` applies `{application}`", callee.symbol),
                );
                return Ok(());
            }
        };
        // `mono` drops the operands a callee's removed arguments took from
        // every direct call of it, and what computed them.
        if self.specializer.removes_arguments(&callee.symbol) {
            self.refuse(
                Construct::CallRemovedArgument,
                format!("`kgen.call` of `{}`", callee.symbol),
            );
        }
        let binding = self
            .specializer
            .bind_direct_call(&self.template, &callee.symbol, &facts)?;
        match binding {
            DirectBinding::Application => self.refuse(
                Construct::CallApplication,
                format!("`kgen.call` of `{}`", callee.symbol),
            ),
            DirectBinding::Bound { reduced: true, .. } => self.refuse(
                Construct::CallRemovedArgument,
                format!("`kgen.call` of `{}`", callee.symbol),
            ),
            DirectBinding::Bound { instance, .. } => {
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

    /// Export what `mono`'s binding reads of a call.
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
    /// applies a function is closed as `mono` closes the op's property
    /// ([`Specializer::close_attribute`]) and set back by the op's own
    /// rule. One only running an application answers, one left open, one
    /// no rule sets back, and a type the instance's substitution under
    /// `bindings` rewrites are refused.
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
        let property = self.process_property(op, bindings)?;
        let field_indexed = Operation::is_op::<StructGepOp>(op, self.ctx);
        let variant_indexed = VARIANT_INDEXED.contains(&name.as_str());
        for (key, expr) in open {
            if property.as_ref() == Some(&key) {
                continue;
            }
            if (field_indexed || variant_indexed) && key == ATTR_KEY_INDEX {
                let closed = if field_indexed {
                    self.specializer.close_index(&expr, bindings)
                } else {
                    self.specializer.close_variant_index(&expr, bindings)?
                };
                match closed {
                    Closed::Value(Some(index)) => {
                        set_gep_index(self.ctx, op, GepIndex::Known(index as u64));
                    }
                    Closed::Value(None) => self.refuse(
                        Construct::ParameterAttribute,
                        format!("`{name}`'s `{key}` holds `{expr}`"),
                    ),
                    Closed::Application(application) => self.refuse(
                        Construct::ConstantApplication,
                        format!("`{name}`'s `{key}` applies `{application}`"),
                    ),
                }
                continue;
            }
            let closed =
                self.specializer
                    .close_attribute(&self.template, Const::Param(expr), bindings)?;
            let refusal = match closed {
                Closed::Application(application) => Some((
                    Construct::ConstantApplication,
                    format!("`{name}`'s `{key}` applies `{application}`"),
                )),
                Closed::Value(Const::Param(open)) => Some((
                    Construct::ParameterAttribute,
                    format!("`{name}`'s `{key}` holds `{open}`"),
                )),
                Closed::Value(k) => {
                    set_closed_attribute(self.ctx, op, &key, &k)
                        .err()
                        .map(|detail| {
                            (
                                Construct::ParameterAttribute,
                                format!("`{name}`'s `{key}` closes to `{k:?}`: {detail}"),
                            )
                        })
                }
            };
            if let Some((construct, detail)) = refusal {
                self.refuse(construct, detail);
            }
        }
        for (key, ty) in types {
            if self.close_handle(ty, bindings) != Ok(ty) {
                self.refuse(
                    Construct::ParameterAttribute,
                    format!("`{name}`'s `{key}` holds `{}`", ty.disp(self.ctx)),
                );
            }
        }
        Ok(())
    }

    /// Close the property constant of `op` an instance answers as a value,
    /// as `mono`'s `close_property` closes a `pop.array_get`'s or a
    /// `pop.array_replace`'s index and a `kgen.source_loc`'s inline count:
    /// a parameter expression, closed or not, is set back as the value it
    /// evaluates to. Answers the property's key, which no other rule
    /// closes, when `op` has one.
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
        let closed =
            self.specializer
                .close_attribute(&self.template, Const::Param(expr), bindings)?;
        let k = match closed {
            Closed::Application(application) => {
                self.refuse(
                    Construct::ConstantApplication,
                    format!("`{name}`'s `{key}` applies `{application}`"),
                );
                return Ok(Some(key));
            }
            Closed::Value(Const::Param(open)) if !open.is_closed() => {
                self.refuse(
                    Construct::ParameterAttribute,
                    format!("`{name}`'s `{key}` holds `{open}`"),
                );
                return Ok(Some(key));
            }
            Closed::Value(k) => k,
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
    /// receiver's struct, which `mono` folds to the instance's constant.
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
    let declared: HashMap<String, TypeHandle> = accepted
        .iter()
        .filter_map(|instance| {
            Operation::get_op::<FuncOp>(instance.op, ctx)
                .and_then(|func| func.declared(ctx))
                .map(|declared| (instance.name.clone(), declared))
        })
        .collect();
    let types = TrivialTypes::new(MirDeclarations::default());
    let callees = Callees::default();
    let constants = |_: &Context, _: Value| None;
    for instance in &accepted {
        let adaptor = FoldAdaptor::new(&types, &callees, &constants);
        let mut rewriter = PatternRewriter::new(ctx, instance.op, adaptor);
        let ops = nested_ops(ctx, instance.op);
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
                    instance: instance.name.clone(),
                    template: instance.template.clone(),
                    construct: Construct::NotAGeneratorOp,
                    detail: error.disp(ctx).to_string(),
                });
            }
        }
    }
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
            .partition(|instance| instance.references().all(|callee| names.contains(callee)));
        if dropped.is_empty() {
            return kept;
        }
        for instance in dropped {
            let callee = instance
                .references()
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

/// Give each op the regions of `op` hold that has no location of its own
/// its nearest located enclosing op's, `own` for those `op`'s regions
/// hold, as an op built at a location locates the ops it nests
/// (`MirOp::located`) and as every MLIR op has one.
fn locate_unlocated(ctx: &Context, op: Ptr<Operation>, own: Option<&Location>) {
    let regions: Vec<_> = op.deref(ctx).regions().collect();
    for region in regions {
        let blocks: Vec<_> = region.deref(ctx).iter(ctx).collect();
        for block in blocks {
            let ops: Vec<_> = block.deref(ctx).iter(ctx).collect();
            for inner in ops {
                let location = inner.deref(ctx).loc().clone();
                let inner_own = match &location {
                    Location::Fused {
                        metadata: None,
                        locations,
                    } => locations.first().cloned(),
                    _ => None,
                };
                let inner_own = match (inner_own, own) {
                    (Some(Location::Unknown) | None, Some(own)) => {
                        let spans = match location {
                            Location::Fused {
                                metadata: None,
                                locations,
                            } => locations.into_iter().skip(1).collect(),
                            _ => Vec::new(),
                        };
                        let located = Location::Fused {
                            metadata: None,
                            locations: std::iter::once(own.clone()).chain(spans).collect(),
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

/// The assertions of the ops after `op` in its block, which a taken arm
/// that leaves drops and the instance still judges, as `mono`'s
/// `tail_asserts` (`select.rs`) collects them: those of the tail and of
/// its runtime regions, never those under a `comptime if` or
/// `comptime for` it holds, which are never elaborated, nor those of a
/// callee `inline-parametric` spliced into it ([`ParamAssertOp::spliced`],
/// or under its `inlined_cf_scope` loop), nor one standing for a `pop`
/// operation's verifier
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
        | "lit.try"
        | "lit.try_yield"
        | "lit.try_raise"
        | "lit.error_return"
        | "mojito.not"
        | "kgen.struct_create"
        | "kgen.struct_extract"
        | "kgen.struct_load_indirect"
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
        | "pop.call_llvm_intrinsic"
        | "pop.global_constant" => Site::Generic,
        "kgen.call" => Operation::get_op::<CallOp>(op, ctx)
            .map_or_else(|| refused(Construct::NotAGeneratorOp), Site::Call),
        "mojito.field_get" => Operation::get_op::<FieldGetOp>(op, ctx)
            .map_or_else(|| refused(Construct::NotAGeneratorOp), Site::FieldGet),
        "kgen.param_constant" => classify_constant(ctx, params, op, &name),
        "mojito.pointer_convert" => Site::PointerConvert,
        "pop.simd_shuffle" => Operation::get_op::<ShuffleOp>(op, ctx)
            .map_or_else(|| refused(Construct::NotAGeneratorOp), Site::Shuffle),
        "hlcf.comptime_if" => Operation::get_op::<ComptimeIfOp>(op, ctx)
            .map_or_else(|| refused(Construct::NotAGeneratorOp), Site::ComptimeIf),
        "hlcf.comptime_for" | "hlcf.comptime_for_break" | "hlcf.comptime_for_continue" => {
            refused(Construct::ComptimeFor)
        }
        "kgen.param_assert" => Operation::get_op::<ParamAssertOp>(op, ctx)
            .map_or_else(|| refused(Construct::NotAGeneratorOp), Site::Assert),
        "kgen.rebind" => refused(Construct::Rebind),
        "kgen.call_indirect" => refused(Construct::CallIndirect),
        "kgen.call_param" => refused(Construct::CallWitness),
        "mojito.call_method" => refused(Construct::CallMethod),
        "mojito.operator_call" => refused(Construct::OperatorOnStruct),
        "kgen.struct_concat" => refused(Construct::PackConcat),
        "mojito.closure_make" => refused(Construct::Closure),
        "mojito.value_copy" | "mojito.value_move" | "mojito.drop_reg" => Site::Lifecycle(op),
        "mojito.variant_copy" => refused(Construct::VariantCopy),
        _ if name.starts_with("pop.") || name.starts_with("index.") => {
            if operates_on_struct(ctx, params, op) {
                refused(Construct::OperatorOnStruct)
            } else {
                Site::Generic
            }
        }
        _ => refused(Construct::NotAGeneratorOp),
    }
}

/// What the elaborator makes of the `kgen.param_constant` `op`, named
/// `name`: its value is closed, a parameter expression's and a closed
/// value's type alike, and one naming a function is refused.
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
        Some(Ok(Const::Function(symbol))) => {
            Site::Refused(Construct::FunctionValue, format!("`{name}` of `{symbol}`"))
        }
        Some(Ok(Const::FunctionInstance { .. })) => {
            Site::Refused(Construct::FunctionValue, format!("`{name}`"))
        }
        Some(Ok(_)) => Site::Constant(constant_op),
        Some(Err(error)) => Site::Refused(Construct::NotAGeneratorOp, error.disp(ctx).to_string()),
        None => Site::Refused(
            Construct::NotAGeneratorOp,
            format!("`{name}` without a value"),
        ),
    }
}

/// The ops selecting a variant's alternative by an `index` `mono` closes
/// as a variant index ([`Specializer::close_variant_index`]).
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
/// scope, fast-math flags, or a global constant's value. Answers why when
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
/// no pointer, whose operator `mono` makes its method's call.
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
