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
//! The elaboration runs on its caller's thread, as a Pliron `Context`
//! stays on the thread that made it. Plain bodies do not recurse through
//! types; R3242 (W1.18), which meets polymorphic recursion, owns moving the
//! whole build onto the deep stack `mono` runs on.

use std::collections::HashMap;
use std::fmt;

use mojito_dialect::import::GeneratorModule;
use mojito_dialect::kgen::call::{CallOp, CallOpInterface, FuncSymbolAttr, RaiseEdgeInterface};
use mojito_dialect::kgen::constant::{ParamConstantOp, export_constant};
use mojito_dialect::kgen::decl::import_declaration;
use mojito_dialect::kgen::ops::{
    ExternGeneratorOp, FuncOp, GeneratorOp, Signature, concrete_signature, function_type,
};
use mojito_dialect::kgen::pog::{OptionalNumber, OptionalType};
use mojito_dialect::mojito::aggregate::FieldGetOp;
use mojito_dialect::mojito::call::{CallAttr, export_param_args};
use mojito_dialect::mojito::{
    ATTR_KEY_MOJITO_BODY, ATTR_KEY_MOJITO_DECLARATION, ATTR_KEY_MOJITO_FN_DECL, BodyAttr,
};
use mojito_dialect::pliron::basic_block::BasicBlock;
use mojito_dialect::pliron::builtin::attributes::TypeAttr;
use mojito_dialect::pliron::builtin::op_interfaces::{
    OneRegionInterface, SingleBlockRegionInterface, SymbolOpInterface,
};
use mojito_dialect::pliron::builtin::ops::ModuleOp;
use mojito_dialect::pliron::builtin::type_interfaces::FunctionTypeInterface;
use mojito_dialect::pliron::builtin::types::FunctionType;
use mojito_dialect::pliron::context::{Context, Ptr};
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
use mojito_dialect::pop::simd::{ShuffleOp, export_mask};
use mojito_dialect::types::{ExportContext, export_ty_args, export_type, import_type};
use mojito_mir::mir::text::package::PackageBodies;
use mojito_mir::mir::{Const, MirProgram};
use mojito_native_core::target::NativeTarget;
use mojito_types::param_expr::{ParamContext, ParamKind};
use mojito_types::types::{LaneMask, Ty, TyArg};

use crate::native::mono::{
    Bindings, CallReceiver, DirectBinding, DirectReceiver, InstanceKey, MonoError, Specializer,
    calls_operator_method,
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
    /// An instance that binds a type or value parameter, or names an owner
    /// or the generator without its unused arguments.
    ParametricInstance,
    /// A `kgen.call` passing a compile-time argument in a run-time
    /// register.
    CallParamRegister,
    /// A `kgen.param_constant` holding a parameter expression other than
    /// an application, which `mono` evaluates under the instance.
    ParameterConstant,
    /// A `mojito.field_get` reading a value parameter of its receiver's
    /// struct.
    ValueParameterRead,
    /// A `pop.simd_shuffle` whose mask is a template's expression.
    LaneMask,
    /// A `mojito.value_copy`, `mojito.value_move`, or `mojito.drop_reg`.
    Lifecycle,
    /// A `mojito.variant_copy`.
    VariantCopy,
    /// An `hlcf.comptime_if` or `hlcf.comptime_for` and their terminators.
    ComptimeControl,
    /// A `kgen.param_assert`.
    ComptimeAssert,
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
    /// A `kgen.param_constant` holding a compile-time application.
    ConstantApplication,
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
    /// A template the module cannot import.
    GeneratorImport,
    /// An op no generator body holds.
    NotAGeneratorOp,
    /// An instance the verifier refuses.
    Verifier,
    /// An instance calling one that was refused, whose type its call
    /// takes.
    CalleeRefused,
    /// A type the instance's substitution rewrites other than by naming a
    /// struct instance.
    SubstitutedType,
    /// A type naming a generic struct's application, which the instance
    /// names as the struct's instance.
    StructInstanceType,
}

impl Construct {
    /// Every construct, in owner order.
    pub const ALL: [Self; 29] = [
        Self::ParametricInstance,
        Self::CallParamRegister,
        Self::ParameterConstant,
        Self::ValueParameterRead,
        Self::LaneMask,
        Self::Lifecycle,
        Self::VariantCopy,
        Self::ComptimeControl,
        Self::ComptimeAssert,
        Self::CallWitness,
        Self::CallMethod,
        Self::Rebind,
        Self::OperatorOnStruct,
        Self::CallApplication,
        Self::ConstantApplication,
        Self::CallSpread,
        Self::PackConcat,
        Self::CallNested,
        Self::CallIndirect,
        Self::Closure,
        Self::FunctionValue,
        Self::CallRemovedArgument,
        Self::CalleeRemovedForwards,
        Self::GeneratorImport,
        Self::NotAGeneratorOp,
        Self::Verifier,
        Self::CalleeRefused,
        Self::SubstitutedType,
        Self::StructInstanceType,
    ];

    /// The construct's name, as a census counts it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::ParametricInstance => "parametric-instance",
            Self::CallParamRegister => "call-param-register",
            Self::ParameterConstant => "parameter-constant",
            Self::ValueParameterRead => "value-parameter-read",
            Self::LaneMask => "lane-mask",
            Self::Lifecycle => "lifecycle",
            Self::VariantCopy => "variant-copy",
            Self::ComptimeControl => "comptime-control",
            Self::ComptimeAssert => "comptime-assert",
            Self::CallWitness => "call-witness",
            Self::CallMethod => "call-method",
            Self::Rebind => "rebind",
            Self::OperatorOnStruct => "operator-on-struct",
            Self::CallApplication => "call-application",
            Self::ConstantApplication => "constant-application",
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
            Self::SubstitutedType => "substituted-type",
            Self::StructInstanceType => "struct-instance-type",
        }
    }

    /// The slice of `docs/pliron-backend-pivot-plan.md` that instantiates
    /// the construct; `callee` for a caller waiting on its callee's, and
    /// `none` for one no generator body holds.
    pub const fn owner(self) -> &'static str {
        match self {
            Self::ParametricInstance
            | Self::CallParamRegister
            | Self::ParameterConstant
            | Self::ValueParameterRead
            | Self::LaneMask
            | Self::SubstitutedType => "W1.18",
            Self::Lifecycle | Self::VariantCopy | Self::StructInstanceType => "W1.19",
            Self::ComptimeControl | Self::ComptimeAssert => "W1.20",
            Self::CallWitness | Self::CallMethod | Self::Rebind | Self::OperatorOnStruct => "W1.21",
            Self::CallApplication | Self::ConstantApplication => "W1.22",
            Self::CallSpread | Self::PackConcat => "W1.23",
            Self::CallNested | Self::CallIndirect | Self::Closure | Self::FunctionValue => "W1.24",
            Self::CallRemovedArgument | Self::CalleeRemovedForwards => "W1.25",
            Self::GeneratorImport | Self::NotAGeneratorOp | Self::Verifier => "none",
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
    mut generators: GeneratorModule<'_>,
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
    let mut types = HashMap::new();
    while let Some((key, bindings)) = specializer.next_pending() {
        specializer.begin(&key, &bindings);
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
            types: &mut types,
        };
        let made = instance.instantiate(&mut generators, package, &key, &bindings)?;
        let Instantiation {
            name,
            template,
            refusals: found,
            calls,
            ..
        } = instance;
        specializer.settle(&key, made.is_some());
        match made {
            Some(op) => accepted.push(Accepted {
                name,
                template,
                op,
                calls,
            }),
            None => refusals.extend(found),
        }
    }
    let module = generators.module();
    let instances = rebuild_module(ctx, module, accepted, &mut refusals);
    Ok(Elaborated {
        module,
        entries: entry_map,
        instances,
        refusals,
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
            Site::Kept | Site::FieldGet(_) => {}
        }
    }
    found
}

/// What the op walk makes of one op.
enum Site {
    /// The op stays as the generator holds it.
    Kept,
    /// A `kgen.call` the elaborator binds.
    Call(CallOp),
    /// A `mojito.field_get`, which reads a field unless it names a value
    /// parameter of its receiver's struct.
    FieldGet(FieldGetOp),
    Refused(Construct, String),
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
    /// What each type a plain instance holds substitutes to: `None` when
    /// it stays itself, else its refusal.
    types: &'e mut HashMap<TypeHandle, Option<(Construct, String)>>,
}

/// An instance the elaborator made.
struct Accepted {
    name: String,
    template: String,
    op: Ptr<Operation>,
    calls: Vec<(CallOp, String)>,
}

/// What `mono`'s binding reads of a call, exported from its attributes and
/// types.
struct CallFacts {
    receiver: Option<CallReceiver>,
    /// Its compile-time arguments.
    param_args: Vec<mojito_mir::mir::MirParamArg>,
    /// The arguments the checker solved.
    instantiated: Vec<TyArg>,
    /// Its spelled receiver.
    spelled: Option<Ty>,
}

impl Instantiation<'_, '_> {
    /// The instance `key` of its template, demanded under `bindings`, as a
    /// detached `kgen.func`; `None` when it is refused, its refusals
    /// recorded.
    fn instantiate(
        &mut self,
        generators: &mut GeneratorModule<'_>,
        package: Option<&PackageBodies>,
        key: &InstanceKey,
        bindings: &Bindings,
    ) -> Result<Option<Ptr<Operation>>, MonoError> {
        if self.specializer.binds_parameters(key, bindings) {
            self.refuse(
                Construct::ParametricInstance,
                format!("`{}` instantiates `{}`", self.name, self.template),
            );
            return Ok(None);
        }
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
            Some(declaration) => {
                let bindings = self.specializer.instance_bindings(bindings);
                Some(self.specializer.function_instance_declaration(
                    &self.template,
                    declaration,
                    &bindings,
                    &self.name,
                )?)
            }
            None => None,
        };
        let error_slot = body
            .as_ref()
            .map_or(OptionalNumber::Absent, |body| body.error_slot.clone());
        let instance = match self.instance_op(generator, declaration.as_ref(), error_slot) {
            Ok(instance) => instance,
            Err(detail) => {
                self.refuse(Construct::GeneratorImport, detail);
                return Ok(None);
            }
        };
        self.walk(instance, bindings)?;
        if self.refusals.is_empty() {
            Ok(Some(instance))
        } else {
            Operation::erase(instance, self.ctx);
            Ok(None)
        }
    }

    /// Walk the ops the regions of `op` hold, each before its own regions:
    /// bind each direct call, refuse each other construct, and refuse each
    /// type the instance's substitution under `bindings` rewrites. A
    /// refused op's regions are not walked: `mono` elaborates them only
    /// once it has decided the op (the taken arm of a `comptime if`, each
    /// iteration of a `comptime for`).
    fn walk(&mut self, op: Ptr<Operation>, bindings: &Bindings) -> Result<(), MonoError> {
        let regions: Vec<_> = op.deref(self.ctx).regions().collect();
        for region in regions {
            let blocks: Vec<_> = region.deref(self.ctx).iter(self.ctx).collect();
            for block in blocks {
                let arguments: Vec<TypeHandle> = block
                    .deref(self.ctx)
                    .arguments()
                    .map(|argument| argument.get_type(self.ctx))
                    .collect();
                for ty in arguments {
                    self.check_type(ty, bindings);
                }
                let ops: Vec<_> = block.deref(self.ctx).iter(self.ctx).collect();
                for inner in ops {
                    let results: Vec<TypeHandle> = inner.deref(self.ctx).result_types().collect();
                    for ty in results {
                        self.check_type(ty, bindings);
                    }
                    match classify(self.ctx, self.params, inner) {
                        Site::Kept => self.walk(inner, bindings)?,
                        Site::Call(call) => self.bind_call(call, bindings)?,
                        Site::FieldGet(field) => self.check_field_get(field),
                        Site::Refused(construct, detail) => self.refuse(construct, detail),
                    }
                }
            }
        }
        Ok(())
    }

    /// Refuse the type `handle` when the instance's substitution under
    /// `bindings` rewrites it, as `mono` substitutes every type a body
    /// holds: a generic struct's application named as its instance, or
    /// any other type that does not stay itself.
    fn check_type(&mut self, handle: TypeHandle, bindings: &Bindings) {
        if let Some(rewritten) = self.types.get(&handle) {
            if let Some((construct, detail)) = rewritten.clone() {
                self.refuse(construct, detail);
            }
            return;
        }
        let rewritten = match export_type(self.ctx, self.params, handle) {
            Err(error) => Some((Construct::NotAGeneratorOp, error.disp(self.ctx).to_string())),
            Ok(ty) => match self.specializer.substituted_type(&ty, bindings) {
                Ok(substituted) if substituted == ty => None,
                Ok(substituted) => {
                    let construct =
                        if names_struct_instance(&substituted) && !names_struct_instance(&ty) {
                            Construct::StructInstanceType
                        } else {
                            Construct::SubstitutedType
                        };
                    Some((construct, format!("`{ty}` is `{substituted}`")))
                }
                Err(error) => Some((Construct::SubstitutedType, format!("`{ty}`: {error}"))),
            },
        };
        self.types.insert(handle, rewritten.clone());
        if let Some((construct, detail)) = rewritten {
            self.refuse(construct, detail);
        }
    }

    /// The detached `kgen.func` of the instance, whose body is
    /// `generator`'s cloned, declared by `declaration` when its template
    /// has one, with the error slot `error_slot`.
    fn instance_op(
        &mut self,
        generator: Ptr<Operation>,
        declaration: Option<&mojito_mir::mir::MirFunctionDeclaration>,
        error_slot: OptionalNumber,
    ) -> Result<Ptr<Operation>, String> {
        let ctx = &mut *self.ctx;
        let detail = |error: mojito_dialect::pliron::result::Error, ctx: &Context| {
            error.disp(ctx).to_string()
        };
        let generator_op = Operation::get_op::<GeneratorOp>(generator, ctx)
            .ok_or_else(|| format!("`{}` is no generator", self.template))?;
        let symbol = generator_op.get_symbol_name(ctx);
        let generator_values = function_type(ctx, generator)
            .ok_or_else(|| format!("`{}` has no `functionType`", self.template))?;
        let values = match declaration {
            Some(declaration) => {
                let inputs = generator_values
                    .deref(ctx)
                    .downcast_ref::<FunctionType>()
                    .map_or_default(FunctionType::arg_types);
                let result = import_type(
                    ctx,
                    &mojito_mir::mir::Signature::of(Some(declaration)).ret_ty(),
                )
                .map_err(|error| detail(error, ctx))?;
                FunctionType::get(ctx, inputs, vec![result]).into()
            }
            None => generator_values,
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
        let exported = self.call_facts(receiver, &callee, &gap);
        let CallFacts {
            receiver,
            param_args,
            instantiated,
            spelled,
        } = match exported {
            Ok(facts) => facts,
            Err(detail) => {
                self.refuse(Construct::NotAGeneratorOp, detail);
                return Ok(());
            }
        };
        // A binding reads its types as the instance's substitution leaves
        // them, which `mono` makes before it binds.
        let substituted = receiver
            .iter()
            .map(|receiver| &receiver.ty)
            .chain(spelled.iter())
            .chain(instantiated.iter().filter_map(|argument| match argument {
                TyArg::Ty(ty) => Some(ty),
                _ => None,
            }))
            .find_map(|ty| {
                self.specializer.substituted_type(ty, bindings).map_or_else(
                    |_| Some((ty.clone(), None)),
                    |substituted| (substituted != *ty).then(|| (ty.clone(), Some(substituted))),
                )
            });
        if let Some((ty, substituted)) = substituted {
            let construct = match &substituted {
                Some(substituted)
                    if names_struct_instance(substituted) && !names_struct_instance(&ty) =>
                {
                    Construct::StructInstanceType
                }
                _ => Construct::SubstitutedType,
            };
            self.refuse(
                construct,
                format!("`kgen.call` of `{}` binds `{ty}`", callee.symbol),
            );
            return Ok(());
        }
        // `mono` drops the operands a callee's removed arguments took from
        // every direct call of it, and what computed them.
        if self.specializer.removes_arguments(&callee.symbol) {
            self.refuse(
                Construct::CallRemovedArgument,
                format!("`kgen.call` of `{}`", callee.symbol),
            );
        }
        let binding = self.specializer.bind_direct_call(
            &self.template,
            &callee.symbol,
            receiver.as_ref(),
            &param_args,
            &instantiated,
            spelled.as_ref(),
        )?;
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
    for instance in &accepted {
        for (call, callee) in &instance.calls {
            if let (Some(signature), Some(mut attr), Some(gap)) =
                (declared.get(callee), call.callee(ctx), call.gap(ctx))
            {
                attr.signature = *signature;
                call.set_callee(ctx, attr, gap);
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
        let (kept, dropped): (Vec<_>, Vec<_>) = accepted.into_iter().partition(|instance| {
            instance
                .calls
                .iter()
                .all(|(_, callee)| names.contains(callee))
        });
        if dropped.is_empty() {
            return kept;
        }
        for instance in dropped {
            let callee = instance
                .calls
                .iter()
                .map(|(_, callee)| callee)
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
        | "mojito.pointer_convert"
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
        | "pop.call_llvm_intrinsic" => Site::Kept,
        "kgen.call" => Operation::get_op::<CallOp>(op, ctx)
            .map_or_else(|| refused(Construct::NotAGeneratorOp), Site::Call),
        "mojito.field_get" => Operation::get_op::<FieldGetOp>(op, ctx)
            .map_or_else(|| refused(Construct::NotAGeneratorOp), Site::FieldGet),
        "kgen.param_constant" => classify_constant(ctx, params, op, &name),
        "pop.global_constant" => refused(Construct::ParameterConstant),
        "pop.simd_shuffle" => {
            let templated = Operation::get_op::<ShuffleOp>(op, ctx)
                .and_then(|shuffle| shuffle.mask(ctx))
                .is_none_or(|mask| {
                    !matches!(export_mask(ctx, params, &mask), Ok(LaneMask::Known(_)))
                });
            if templated {
                refused(Construct::LaneMask)
            } else {
                Site::Kept
            }
        }
        "hlcf.comptime_if"
        | "hlcf.comptime_yield"
        | "hlcf.comptime_for"
        | "hlcf.comptime_for_break"
        | "hlcf.comptime_for_continue" => refused(Construct::ComptimeControl),
        "kgen.param_assert" => refused(Construct::ComptimeAssert),
        "kgen.rebind" => refused(Construct::Rebind),
        "kgen.call_indirect" => refused(Construct::CallIndirect),
        "kgen.call_param" => refused(Construct::CallWitness),
        "mojito.call_method" => refused(Construct::CallMethod),
        "mojito.operator_call" => refused(Construct::OperatorOnStruct),
        "kgen.struct_concat" => refused(Construct::PackConcat),
        "mojito.closure_make" => refused(Construct::Closure),
        "mojito.value_copy" | "mojito.value_move" | "mojito.drop_reg" => {
            refused(Construct::Lifecycle)
        }
        "mojito.variant_copy" => refused(Construct::VariantCopy),
        _ if name.starts_with("pop.") || name.starts_with("index.") => {
            if operates_on_struct(ctx, params, op) {
                refused(Construct::OperatorOnStruct)
            } else {
                Site::Kept
            }
        }
        _ => refused(Construct::NotAGeneratorOp),
    }
}

/// What the elaborator makes of the `kgen.param_constant` `op`, named
/// `name`: a closed constant stays; one naming a function, a parameter
/// expression, or an application is refused.
fn classify_constant(
    ctx: &Context,
    params: &ExportContext,
    op: Ptr<Operation>,
    name: &str,
) -> Site {
    let constant = Operation::get_op::<ParamConstantOp>(op, ctx)
        .and_then(|constant| constant.constant(ctx))
        .map(|constant| export_constant(ctx, params, &constant));
    match constant {
        Some(Ok(Const::Function(symbol))) => {
            Site::Refused(Construct::FunctionValue, format!("`{name}` of `{symbol}`"))
        }
        Some(Ok(Const::FunctionInstance { .. })) => {
            Site::Refused(Construct::FunctionValue, format!("`{name}`"))
        }
        Some(Ok(Const::Param(expr))) if matches!(expr.kind(), ParamKind::Apply { .. }) => {
            Site::Refused(
                Construct::ConstantApplication,
                format!("`{name}` of `{expr}`"),
            )
        }
        Some(Ok(Const::Param(expr))) => Site::Refused(
            Construct::ParameterConstant,
            format!("`{name}` of `{expr}`"),
        ),
        Some(Ok(_)) => Site::Kept,
        Some(Err(error)) => Site::Refused(Construct::NotAGeneratorOp, error.disp(ctx).to_string()),
        None => Site::Refused(
            Construct::NotAGeneratorOp,
            format!("`{name}` without a value"),
        ),
    }
}

/// Whether `ty` names a generic struct's instance, whose symbol spells
/// its arguments (`List$mono$TInt`).
fn names_struct_instance(ty: &Ty) -> bool {
    ty.to_string().contains("$mono")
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
