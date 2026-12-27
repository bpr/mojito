//! What the elaborator over `kgen.generator` ops (`native::elaborate`)
//! asks of the specializer beside its worklist: an instance begun and
//! settled ([`Specializer::begin`], [`Specializer::settle`]), each
//! parameter use of a cloned body closed under the instance, and a direct
//! call bound and its instance demanded from the facts a `kgen.call` holds.
//!
//! Every use is closed by the one substitution and evaluator here, as
//! upstream's elaborator has one evaluator
//! (`IREvaluator::concretizeParameterExpr`) for every op it processes. A
//! compile-time application a closing meets runs on the specializer's
//! evaluator (`demand_application`), over a fragment whose instances the
//! elaborator builds: a member of the fragment it has not built blocks the
//! closing ([`Blocker`]), as upstream's `getConcreteFunction` answers null for a
//! callee not built yet and registers a blocker, and so does a fragment
//! whose members are all built but not yet loaded, which the elaborator
//! loads from clones of its own instances, as upstream's interpreter
//! compiles the concrete functions it runs. The elaborator answers the
//! blocker and closes the use again ([`Closed::Blocked`]).

use super::gather;
use super::method_call::ResolvedMethod;
use super::specializer::declared_operator_receiver;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_ast::lang_items::LangItem;
use mojito_checked::checked::ComptimeSequence;
use mojito_dialect::construction::{InitializerConstruction, initializer_construction};
use mojito_dialect::consumes::{ConsumeJudge, DestroyLowering, destroy_lowering};
use mojito_dialect::kgen::module::KgenModule;
use mojito_dialect::kgen::param::domain::declared_struct;
use mojito_dialect::kgen::param::list::known_types;
use mojito_dialect::kgen::param::{PayloadNode, PayloadPackQuery};
use mojito_dialect::kgen::types::VariantType;
use mojito_dialect::kgen::utils::is_elaborated_parametric;
use mojito_dialect::lifecycle_rules::{StructTable, close_over_fields, relocated_types};
use mojito_dialect::pliron::r#type::TypeHandle;
use mojito_dialect::storage_parts::{
    CopyParts, Destruction, DropParts, destruction, payload_constructors,
};
use mojito_dialect::transforms::list_displays::ListDisplay;
use mojito_dialect::types::{export_type, import_type};
use mojito_dialect::value::GetWitness;
use mojito_types::ct::FuncSymbolRef;
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    ARRAY_ELEMENT_PARAM, ARRAY_LENGTH_PARAM, ARRAY_LITERAL_SIZE_PARAM, TyKind,
};

/// The context whose types an instance's ops hold, and what exporting one
/// reads.
pub(in crate::native) type HeldTypes<'c> = (&'c Context, &'c ExportContext);

/// The struct instances whose lifecycle `member` an instance runs without
/// naming it, and whether it runs one of a type no walk of its types resolves.
pub(super) struct LifecycleDemand {
    pub(super) member: &'static str,
    pub(super) structs: Vec<Ty>,
    pub(super) symbolic: bool,
}

/// What a closing needs of the elaborator before it is closed again, as
/// upstream's evaluator registers a blocker when a callee it would
/// interpret is not built yet (`IREvaluatorContext.cpp:440`).
pub(in crate::native) enum Blocker {
    /// A pending instance a fragment reaches: build it.
    Instance(Box<PendingMember>),
    /// The fragment of an application whose members the elaborator has
    /// all built: load it from clones of its accepted instances
    /// ([`Specializer::record_fragment`]).
    Fragment(Box<FragmentRequest>),
    /// The instance `instance` the elaborator refused, which the fragment
    /// of the application of `application` reaches: the use is refused.
    Refused {
        application: String,
        instance: String,
    },
}

/// A pending instance the fragment of a compile-time application reaches
/// ([`Blocker::Instance`]).
pub(in crate::native) struct PendingMember {
    pub(in crate::native) key: InstanceKey,
    /// The bindings it was demanded under.
    pub(in crate::native) bindings: Bindings,
    /// The instance whose application's fragment reaches it.
    pub(in crate::native) application: String,
}

/// The fragment a compile-time application runs, every member built
/// ([`Blocker::Fragment`]).
pub(in crate::native) struct FragmentRequest {
    /// The key [`Specializer::record_fragment`] records it under.
    pub(in crate::native) key: String,
    /// The instance applied.
    pub(in crate::native) application: String,
    /// The template whose instance's use applies it.
    pub(in crate::native) template: String,
    /// Each member instance, in closure order.
    pub(in crate::native) members: Vec<String>,
    /// The struct, trait, and member function declarations the fragment
    /// lays its values out and binds its calls by.
    pub(in crate::native) declarations: Declarations,
}

/// What binding a direct call came to ([`Specializer::bind_direct_call`]).
pub(in crate::native) enum DirectBinding {
    /// The call names the instance `instance` of the template `target`,
    /// demanded; `reduced` when it is of the generator without the
    /// callee's unused arguments, whose call drops the arguments that bound
    /// them ([`Specializer::drop_removed_call_arguments`] of `target`).
    Bound {
        target: String,
        instance: String,
        reduced: bool,
    },
    /// Binding ran a compile-time application whose fragment blocked.
    Blocked(Blocker),
}

/// A function value named at the instances it names
/// ([`Specializer::name_constant`], [`Specializer::name_callee`]).
pub(in crate::native) struct NamedValue<T> {
    /// The value, renamed.
    pub(in crate::native) value: T,
    /// Each instance it names.
    pub(in crate::native) instances: Vec<String>,
    /// The body a call through a closure's or a function constant's value
    /// calls, before its instance is named.
    pub(in crate::native) callable: Option<String>,
}

/// A use closed under an instance, or the blocker a compile-time
/// application it ran met.
pub(in crate::native) enum Closed<T> {
    Value(T),
    Blocked(Blocker),
}

/// The scratch state of the instance whose closing blocked, saved while
/// the elaborator builds another ([`Specializer::suspend`]).
pub(in crate::native) struct Suspended(FunctionFrame);

/// What a direct call holds for its binding, closed under the instance
/// it is bound in ([`Specializer::close_call_facts`]).
#[derive(Clone)]
pub(in crate::native) struct CallFacts {
    pub(in crate::native) receiver: Option<CallReceiver>,
    /// Its compile-time arguments.
    pub(in crate::native) param_args: Vec<mojito_dialect::value::CallParamArg>,
    /// The arguments the checker solved.
    pub(in crate::native) instantiated: Vec<PayloadTyArg>,
    /// Its spelled receiver.
    pub(in crate::native) spelled: Option<TypeHandle>,
}

/// The display a constant is built as at run time
/// ([`Specializer::constant_display`]).
pub(in crate::native) struct ConstantDisplay<'a> {
    element: Ty,
    elements: Vec<Const>,
    initializer: &'a str,
    arguments: Vec<TyArg>,
    owned: bool,
}

impl ConstantDisplay<'_> {
    /// The display, as the dialects write it.
    pub(in crate::native) fn view(&self) -> ListDisplay<'_> {
        ListDisplay {
            element: &self.element,
            elements: &self.elements,
            initializer: self.initializer,
            arguments: &self.arguments,
            owned: self.owned,
        }
    }
}

/// Whether an operator over a `ty` operand, a reference's referent
/// included, is its operator method's call.
pub(in crate::native) fn calls_operator_method(ty: &Ty) -> bool {
    declared_operator_receiver(peel_refs(ty))
}

impl InstanceKey {
    /// The template the instance is of.
    pub(in crate::native) fn template(&self) -> &str {
        &self.template
    }
}

impl<'a> Specializer<'a> {
    /// Save the scratch state of the instance being built, whose closing
    /// blocked, while the elaborator builds another.
    pub(in crate::native) fn suspend(&mut self) -> Suspended {
        Suspended(self.take_frame())
    }

    /// Restore the scratch state [`Self::suspend`] saved.
    pub(in crate::native) fn resume(&mut self, suspended: Suspended) {
        self.restore_frame(suspended.0);
    }

    /// Enter the demand of the instance `application`, whose fragment the
    /// elaborator builds the members of: a demand on it from within is a
    /// cycle in the parameter domain.
    pub(in crate::native) fn enter_demand(&mut self, application: &str) {
        self.demand_stack.push(application.to_string());
    }

    /// Leave the demand [`Self::enter_demand`] entered.
    pub(in crate::native) fn leave_demand(&mut self) {
        self.demand_stack.pop();
    }

    /// Record `fragment`, loaded for the application [`Blocker::Fragment`]
    /// asked it for under `key`, which the application's demand runs once
    /// closed again.
    pub(in crate::native) fn record_fragment(&mut self, key: String, fragment: ConcreteProgram) {
        self.fragments.insert(key.clone(), Rc::new(fragment));
        self.recorded_fragment = Some(key);
    }

    /// The fragment of `module`'s `kgen.func` ops in `ctx`, declared by
    /// `declarations`, as the engine loads it for the application of
    /// `name`, which a use of an instance of `template` applies.
    ///
    /// # Errors
    ///
    /// A fragment the engine cannot load.
    pub(in crate::native) fn load_fragment(
        &self,
        ctx: &mojito_dialect::pliron::context::Context,
        module: mojito_dialect::pliron::builtin::ops::ModuleOp,
        (template, name): (&str, &str),
        declarations: &Declarations,
    ) -> Result<ConcreteProgram, MonoError> {
        self.vm
            .load_fragment(ctx, module, declarations)
            .map_err(|error| {
                self.error(
                    Some(template),
                    format!("compile-time application `{name}` does not load: {error}"),
                )
            })
    }

    /// The standard output and standard error the compile-time
    /// applications wrote, in the order they ran.
    pub(in crate::native) fn compile_time_output(&self) -> (String, String) {
        (self.vm.output(), self.vm.stderr())
    }

    /// Every imported package function the elaboration looked up, in
    /// package order.
    pub(in crate::native) fn imported(&self) -> Vec<String> {
        self.functions.imported()
    }

    /// What the elaboration multiplied, counted from the instructions and
    /// the blocks of each function of its `output` and of each template's
    /// body, `sizes`.
    pub(in crate::native) fn counts(
        &self,
        sizes: &HashMap<String, (usize, usize)>,
        output: &HashMap<String, (usize, usize)>,
    ) -> ElaborationCounts {
        super::specializer::elaboration_counts(&self.instances, sizes, output)
    }

    /// Begin the instance `key`: it is active, the calls bound in it bind
    /// under `bindings`, and the instances they demand are its references.
    /// Answers the bindings its body substitutes under.
    pub(in crate::native) fn begin(&mut self, key: &InstanceKey, bindings: &Bindings) -> Bindings {
        let index = self.instance_index[key];
        self.states[index] = InstanceState::Active;
        self.reference_frames.push(Vec::new());
        let body = self.body_bindings(key, bindings);
        self.enclosing.clone_from(&body);
        self.callable_targets.clear();
        body
    }

    /// Settle the instance `key` begun by [`Self::begin`]: completed when
    /// `completed`, failed otherwise.
    pub(in crate::native) fn settle(&mut self, key: &InstanceKey, completed: bool) {
        let index = self.instance_index[key];
        self.references[index] = self.reference_frames.pop().unwrap_or_default();
        self.states[index] = if completed {
            InstanceState::Completed
        } else {
            InstanceState::Failed
        };
    }

    /// Whether `name` has a body the elaboration can instantiate: the
    /// program's own or its package's.
    pub(in crate::native) fn has_body(&self, name: &str) -> bool {
        self.functions.contains_key(name)
    }

    /// Whether reading `field` of a `receiver` into a `dest` reads a value
    /// parameter of the receiver's struct, which the instance's constant
    /// answers.
    pub(in crate::native) fn reads_value_parameter(
        &self,
        receiver: &Ty,
        field: &str,
        dest: Option<&Ty>,
    ) -> bool {
        self.value_param_constant(receiver, field, dest).is_some()
    }

    /// The source declaration of `name`, the program's or its package's.
    pub(in crate::native) fn declaration(&self, name: &str) -> Option<&FunctionDeclaration> {
        self.declarations.get(name)
    }

    /// Record `declaration`, the declaration of the instance `name`.
    pub(in crate::native) fn declare_instance(
        &mut self,
        name: &str,
        declaration: Option<FunctionDeclaration>,
    ) {
        if let Some(declaration) = declaration {
            self.output_decl_positions
                .insert(name.to_string(), self.output_function_decls.len());
            self.output_function_decls.push(declaration);
        }
    }

    /// Declare each struct instance the signature of the instance `name` of
    /// `owner` and `types`, the types its body holds, reach
    /// ([`Self::discover_struct_stack`]). A discovery a blocker stopped
    /// resumes where it stopped when it is closed again. The types are
    /// the instance's for the lifecycle members a fragment holding it
    /// runs.
    ///
    /// # Errors
    ///
    /// A struct instance whose layout fails.
    pub(in crate::native) fn discover_instance_structs(
        &mut self,
        ctx: &Context,
        owner: &str,
        name: &str,
        types: &[Ty],
    ) -> Result<Closed<()>, MonoError> {
        self.closing(ctx, |this| {
            let signature = this.instance_signature(name);
            let listed: Vec<Ty> = (0..signature.slot_count())
                .filter_map(|slot| signature.param_ty_with(slot, |_| None))
                .chain(signature.declaration().map(|_| signature.ret_ty()))
                .chain(signature.error_ty().cloned())
                .chain(types.iter().cloned())
                .collect();
            let work = this
                .discoveries
                .remove(name)
                .unwrap_or_else(|| listed.iter().map(|ty| (ty.clone(), true)).collect());
            this.instance_types.insert(name.to_string(), listed);
            this.discover_struct_stack(ctx, owner, work)
                .map_err(|(error, left)| {
                    // The type the blocker stopped is discovered again.
                    if this.blocked.is_some() {
                        if let Some((ty, _)) = left.last() {
                            this.discovered_types.remove(ty);
                        }
                        this.discoveries.insert(name.to_string(), left);
                    }
                    error
                })
        })
    }

    /// Enqueue the members an instance of `owner` runs without naming
    /// them ([`Self::enqueue_lifecycle_demands`]), of the types it tears down,
    /// copies, and moves, `runs`: the destructor of each struct the first
    /// reach, the copy constructor of each the second reach, and the move
    /// constructor of each the third reach, each closed over the fields of a
    /// struct recording none. `types` are the types the
    /// instance holds.
    ///
    /// # Errors
    ///
    /// A member's binding failure.
    pub(in crate::native) fn demand_lifecycle_members(
        &mut self,
        held: HeldTypes<'_>,
        owner: &str,
        runs: [&Vec<TypeHandle>; 3],
        types: &[Ty],
    ) -> Result<Closed<()>, MonoError> {
        self.closing(held.0, |this| {
            let demands = this.lifecycle_demands(held, runs.map(Clone::clone));
            this.enqueue_lifecycle_demands(held.0, owner, demands, types.to_vec())
        })
    }

    /// The struct instances whose members the types `[torn_down, copied,
    /// moved]` demand.
    fn lifecycle_demands(
        &self,
        (ctx, params): HeldTypes<'_>,
        [torn_down, copied, moved]: [Vec<TypeHandle>; 3],
    ) -> [LifecycleDemand; 3] {
        let destroyed = close_over_fields(ctx, torn_down, self);
        let (copied, copied_symbolic) = relocated_types(ctx, copied, "__copyinit__", self);
        let (moved, moved_symbolic) = relocated_types(ctx, moved, "__moveinit__", self);
        let relocates = copied_symbolic || moved_symbolic;
        [
            ("__deinit__", destroyed.structs, destroyed.symbolic),
            ("__copyinit__", copied, relocates),
            ("__moveinit__", moved, relocates),
        ]
        .map(|(member, structs, symbolic)| LifecycleDemand {
            member,
            structs: structs
                .into_iter()
                .filter_map(|ty| export_type(ctx, params, ty).ok())
                .collect(),
            symbolic,
        })
    }

    /// The struct instances declared so far, in declaration order.
    pub(in crate::native) fn output_structs(&self) -> &[StructDeclaration] {
        &self.output_structs
    }

    /// The `member` (`__copyinit__`, `__moveinit__`, or `__deinit__`)
    /// instance of the struct instance `ty` a site in an instance of
    /// `owner` runs, demanded; `None` when `ty` names none.
    ///
    /// # Errors
    ///
    /// The member's binding failure.
    pub(in crate::native) fn lifecycle_member(
        &mut self,
        ctx: &Context,
        owner: &str,
        ty: &Ty,
        member: &'static str,
    ) -> Result<Closed<Option<String>>, MonoError> {
        self.closing(ctx, |this| this.lifecycle_instance(ctx, owner, ty, member))
    }

    /// Whether copying a value of `ty` runs no code in an instance, so a
    /// copy naming no constructor forwards its value.
    pub(in crate::native) fn copy_runs_no_code(&self, ty: &Ty) -> bool {
        self.instance_copy_runs_no_code(ty)
    }

    /// Whether the death of a value of `ty` runs no code, by the source
    /// declarations.
    pub(in crate::native) fn drop_runs_no_code(&self, ty: &Ty) -> bool {
        self.source.drop_runs_no_code(ty)
    }

    /// Whether a value of `ty` passes in a register, by the source
    /// declarations.
    pub(in crate::native) fn register_passable(&self, ty: &Ty) -> bool {
        self.source.register_passable(ty)
    }

    /// What a destroy of an `element` naming `destructor`, or none, lowers
    /// to in an instance ([`mojito_dialect::consumes::destroy_lowering`]),
    /// every destructor one names available in the instance.
    ///
    /// # Errors
    ///
    /// An element that does not export.
    pub(in crate::native) fn destroy_lowering(
        &self,
        (ctx, params): HeldTypes<'_>,
        element: TypeHandle,
        destructor: Option<&str>,
    ) -> mojito_dialect::pliron::result::Result<DestroyLowering> {
        let judge = ConsumeJudge {
            register_passable: &|ty| {
                Ok(self
                    .source
                    .register_passable(&export_type(ctx, params, ty)?))
            },
            // A struct element names its `__deinit__` by now when it has
            // one.
            runs_no_code: &|ty| {
                Ok(declared_struct(ctx, ty).is_some()
                    || self
                        .source
                        .drop_runs_no_code(&export_type(ctx, params, ty)?))
            },
            instance: true,
        };
        destroy_lowering(&judge, element, destructor)
    }

    /// Whether a register of `ty` owns a value whose death a drop ends, by the
    /// source declarations: [`mojito_dialect::call_contract::owned_register`]
    /// of a `Ty`.
    pub(in crate::native) fn owned_register(&self, ty: &Ty) -> bool {
        let untracked = matches!(
            ty.kind(),
            TyKind::Ref(_)
                | TyKind::ParamList(_)
                | TyKind::AnyTrait(_)
                | TyKind::AnyStruct(_)
                | TyKind::Trait(_)
                | TyKind::TypeType
        ) || ty.is_runtime_function();
        !untracked && !self.source.drop_runs_no_code(ty)
    }

    /// The declaration of the template the instance `instance` is of.
    pub(in crate::native) fn member_declaration(
        &self,
        instance: &str,
    ) -> Option<&FunctionDeclaration> {
        self.template_declaration(instance)
    }

    /// The base bindings an instance's own declaration substitutes under,
    /// with the specializer's layout and application answers.
    pub(in crate::native) fn instance_bindings(&self, bindings: &Bindings) -> Bindings {
        Bindings {
            layout: self.layout_oracle(),
            applications: Some(Rc::clone(&self.applications)),
            ..bindings.clone()
        }
    }

    /// Bind the direct call of `callee` in the instance of `owner` begun
    /// ([`Self::begin`]) from what the call holds, and demand the instance
    /// it names: its receiver, its compile-time arguments, the arguments
    /// the checker solved, and the receiver a static call spells.
    ///
    /// A binding whose compile-time application blocks demands nothing
    /// ([`DirectBinding::Blocked`]); every other failure is an error.
    pub(in crate::native) fn bind_direct_call(
        &mut self,
        ctx: &Context,
        owner: &str,
        callee: &str,
        facts: &CallFacts,
    ) -> Result<DirectBinding, MonoError> {
        // A generic nested body's generator, under the instance or the
        // unrolled region copy it is declared in, binds as its template
        // under that scope's bindings.
        let (callee, scope) = match self.nested_generators.get(callee) {
            Some((template, bindings)) => (template.clone(), bindings.clone()),
            None => (callee.to_string(), self.enclosing.clone()),
        };
        let closed = self.closing(ctx, |this| {
            let (target, bindings, arguments) = this.answering(ctx, owner, |this| {
                this.infer_call(
                    ctx,
                    owner,
                    &callee,
                    facts.receiver.as_ref(),
                    &facts.param_args,
                    &facts.instantiated,
                    Some(&scope),
                    facts.spelled,
                )
            })?;
            let reduced = bindings.reduced;
            let instance = this.enqueue(ctx, &target, bindings, arguments)?;
            Ok(DirectBinding::Bound {
                target,
                instance,
                reduced,
            })
        })?;
        Ok(match closed {
            Closed::Value(binding) => binding,
            Closed::Blocked(blocker) => DirectBinding::Blocked(blocker),
        })
    }

    /// Bind the direct call of `callee`, a body nested in `owner`'s
    /// `comptime for` region, in the clone `iteration` binds
    /// ([`Self::region_reference`]): the
    /// instance of a body of no parameters of its own, `reduced` when the
    /// call stops passing its unused arguments, or a generic body's
    /// generator under the copy, bound from `facts`
    /// ([`Self::bind_direct_call`]). `None` when `callee` is no such body
    /// or `iteration` leaves its region's binders open.
    pub(in crate::native) fn bind_region_call(
        &mut self,
        ctx: &Context,
        owner: &str,
        callee: &str,
        facts: &CallFacts,
        iteration: &Bindings,
    ) -> Result<Option<DirectBinding>, MonoError> {
        let named = self.closing(ctx, |this| {
            let mut target = SymbolRef::new(callee);
            let reduced = this.region_reference(ctx, owner, &mut target, true, iteration)?;
            Ok(reduced.map(|reduced| (target.to_string(), reduced)))
        })?;
        match named {
            Closed::Blocked(blocker) => Ok(Some(DirectBinding::Blocked(blocker))),
            Closed::Value(None) => Ok(None),
            Closed::Value(Some((generator, _)))
                if self.nested_generators.contains_key(&generator) =>
            {
                self.bind_direct_call(ctx, owner, &generator, facts)
                    .map(Some)
            }
            Closed::Value(Some((instance, reduced))) => Ok(Some(DirectBinding::Bound {
                target: callee.to_string(),
                instance,
                reduced,
            })),
        }
    }

    /// Bind the direct call of the nested body `callee` a `def(...)`
    /// bound's `__call__` on its inflated function type makes in `owner`:
    /// its leading solved arguments,
    /// over the view of its declared list its generator scope binds, apply
    /// its generator to the instance it is declared in
    /// ([`Self::apply_nested_generator`]), and the call binds that
    /// generator from the rest ([`Self::bind_direct_call`]).
    ///
    /// # Errors
    ///
    /// A callee binding fewer arguments than its enclosing binders, or a
    /// binding that fails.
    pub(in crate::native) fn bind_nested_bound_call(
        &mut self,
        ctx: &Context,
        owner: &str,
        callee: &str,
        facts: &CallFacts,
    ) -> Result<DirectBinding, MonoError> {
        let applied = self.closing(ctx, |this| {
            let mut instantiated = export_ty_args(ctx, &this.exports, &facts.instantiated)
                .map_err(|error| MonoError {
                    kind: MonoErrorKind::Unsupported,
                    function: None,
                    construct: error.disp(ctx).to_string(),
                })?;
            if let Some(declaration) = this.declarations.get(callee) {
                instantiated =
                    ParamDecl::argument_view_arguments(&declaration.param_decls, &instantiated);
            }
            let mut generator = SymbolRef::new(callee);
            this.apply_nested_generator(ctx, owner, &mut generator, &mut instantiated)?;
            Ok((generator.to_string(), imported_args(ctx, &instantiated)?))
        })?;
        match applied {
            Closed::Blocked(blocker) => Ok(DirectBinding::Blocked(blocker)),
            Closed::Value((generator, instantiated)) => self.bind_direct_call(
                ctx,
                owner,
                &generator,
                &CallFacts {
                    instantiated,
                    ..facts.clone()
                },
            ),
        }
    }

    /// Name the instances the closed constant `k` of `owner`, of type `ty`,
    /// names in the clone `iteration` binds: a body nested in a `comptime
    /// for` region under the copy's iteration
    /// ([`Self::region_reference`]), then a body nested in `owner` under
    /// its instance ([`Self::name_nested_constant`]), then a generic
    /// function's value at its bracket's arguments
    /// ([`Self::name_function_value`]), then a concrete body
    /// ([`Self::name_reached_body`]) or a closed value's symbols
    /// ([`Self::name_value_symbols`]).
    ///
    /// # Errors
    ///
    /// A binding that fails.
    pub(in crate::native) fn name_constant(
        &mut self,
        ctx: &Context,
        owner: &str,
        k: &Const,
        ty: Option<&Ty>,
        iteration: &Bindings,
    ) -> Result<Closed<NamedValue<Const>>, MonoError> {
        self.closing(ctx, |this| {
            let mut named = k.clone();
            if let Const::Function(target) = &mut named {
                this.region_reference(ctx, owner, target, false, iteration)?;
            }
            this.name_nested_constant(ctx, owner, ty, &mut named)?;
            this.name_function_value(ctx, owner, &mut named)?;
            let mut callable = None;
            let mut symbols = Vec::new();
            match &mut named {
                Const::Function(function) => {
                    callable = Some(function.to_string());
                    this.name_reached_body(ctx, function)?;
                    symbols.push(function.to_string());
                }
                Const::Value(value) => {
                    this.name_value_symbols(ctx, owner, value)?;
                    symbols.extend(
                        value
                            .func_symbols()
                            .into_iter()
                            .map(|target| target.symbol.to_string()),
                    );
                }
                _ => {}
            }
            Ok(this.named_value(named, symbols, callable))
        })
    }

    /// Name the instance the callee `callee` of a closure made in `owner`
    /// names in the clone `iteration` binds, in the order of
    /// [`Self::name_constant`]: a nested body a bracket binds at its
    /// arguments ([`Self::name_nested_callee`]), which the callee then
    /// holds none of.
    ///
    /// # Errors
    ///
    /// A binding that fails.
    pub(in crate::native) fn name_callee(
        &mut self,
        ctx: &Context,
        owner: &str,
        callee: &FuncSymbolRef,
        iteration: &Bindings,
    ) -> Result<Closed<NamedValue<FuncSymbolRef>>, MonoError> {
        self.closing(ctx, |this| {
            let mut named = callee.clone();
            this.region_reference(ctx, owner, &mut named.symbol, false, iteration)?;
            this.name_nested_callee(ctx, owner, &mut named)?;
            let callable = named.symbol.to_string();
            this.name_reached_body(ctx, &mut named.symbol)?;
            let symbols = vec![named.symbol.to_string()];
            Ok(this.named_value(named, symbols, Some(callable)))
        })
    }

    /// Bind the call in an instance of `owner` through a value naming the
    /// known body `callable`, whose function type declares `contract`, from
    /// its closed `facts` ([`Self::close_indirect_facts`]) and demand the
    /// instance it names ([`Self::bind_known_callee`]); `receiver` types
    /// the receiver operand the callee binds.
    ///
    /// # Errors
    ///
    /// A binding that fails.
    pub(in crate::native) fn bind_indirect_call(
        &mut self,
        ctx: &Context,
        owner: &str,
        callable: &str,
        contract: &[ParamDecl],
        facts: &CallFacts,
        receiver: &dyn Fn(DirectReceiver) -> Result<Option<CallReceiver>, MonoError>,
    ) -> Result<Closed<KnownCallee>, MonoError> {
        self.closing(ctx, |this| {
            this.bind_known_callee(
                ctx,
                owner,
                callable,
                contract,
                (&facts.param_args, &facts.instantiated),
                receiver,
            )
        })
    }

    /// What each type and parameter of the program was exported as.
    pub(in crate::native) fn exports(&self) -> Rc<ExportContext> {
        Rc::clone(&self.exports)
    }

    /// Whether `name` is an instance's name.
    pub(in crate::native) fn names_instance(&self, name: &str) -> bool {
        self.instance_names.contains_key(name)
    }

    /// Bind the method call `site` in the instance of `owner` from its
    /// closed `facts` and demand the instance it names
    /// ([`Self::resolve_method_call`]); `None` inside for a call that stays
    /// a method call, on a receiver of no nominal type or of a method with
    /// no body.
    ///
    /// # Errors
    ///
    /// A receiver whose struct records no witness for the requirement, or
    /// a binding that fails.
    pub(in crate::native) fn bind_method_call(
        &mut self,
        ctx: &Context,
        owner: &str,
        site: MethodCallSite<'_>,
        facts: &CallFacts,
    ) -> Result<Closed<Option<ResolvedMethod>>, MonoError> {
        let Some(receiver) = facts.receiver.clone() else {
            return Ok(Closed::Value(None));
        };
        self.closing(ctx, |this| {
            let mut param_args = facts.param_args.clone();
            this.resolve_method_call(
                ctx,
                owner,
                &receiver,
                site,
                &mut param_args,
                &facts.instantiated,
            )
        })
    }

    /// `ty` closed under the instance `bindings` stand for, each proposition
    /// it asks answered.
    ///
    /// # Errors
    ///
    /// The substitution's failure.
    pub(in crate::native) fn close_type(
        &mut self,
        ctx: &Context,
        template: &str,
        ty: TypeHandle,
        bindings: &Bindings,
    ) -> Result<Closed<TypeHandle>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        self.substituting(ctx, template, &bindings, |this| {
            close_type_answering(ctx, ty, &bindings, &|proposition| {
                this.decides(ctx, proposition, &bindings)
            })
        })
    }

    /// The parameter constant `value` of `template`, read at the type `ty`,
    /// closed under the instance `bindings` stand for: `None` inside when
    /// the instance leaves it open. `ty` is closed first
    /// ([`Self::close_type`]).
    ///
    /// # Errors
    ///
    /// The instance's failure: a rebind whose types disagree, a query
    /// with no answer.
    pub(in crate::native) fn close_constant(
        &mut self,
        held: HeldTypes<'_>,
        template: &str,
        (value, ty): (&ParamExpr, TypeHandle),
        bindings: &Bindings,
    ) -> Result<Closed<Option<Const>>, MonoError> {
        // The type is the register's, closed answering what it applies;
        // the value is closed past it.
        let ty = match self.close_type(held.0, template, ty, bindings)? {
            Closed::Blocked(blocker) => return Ok(Closed::Blocked(blocker)),
            Closed::Value(ty) => export_type(held.0, held.1, ty).ok(),
        };
        let bindings = self.instance_bindings(bindings);
        self.closing(held.0, |this| {
            this.answer_conformance_subjects(held.0, template, value, &bindings)?;
            this.judge_param_rebinds(held, template, value, &bindings)?;
            let value = this.applied(held.0, template, value, &bindings)?;
            this.param_constant(held.0, &value, &bindings, ty.as_ref())
        })
    }

    /// The declaration of the instance `name` of `template` from the
    /// template's `declaration` under `bindings`.
    ///
    /// # Errors
    ///
    /// The substitution's failure.
    pub(in crate::native) fn close_declaration(
        &mut self,
        ctx: &Context,
        template: &str,
        declaration: &FunctionDeclaration,
        bindings: &Bindings,
        name: &str,
    ) -> Result<Closed<FunctionDeclaration>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        self.closing(ctx, |this| {
            this.function_instance_declaration(ctx, template, declaration.clone(), &bindings, name)
        })
    }

    /// The property `constant` of an op in `template`, closed under the
    /// instance `bindings` stand for: an op's index, fast-math flags,
    /// ordering, scope, or intrinsic name.
    ///
    /// # Errors
    ///
    /// The instance's failure: a value it cannot compute.
    pub(in crate::native) fn close_attribute(
        &mut self,
        ctx: &Context,
        template: &str,
        constant: &Const,
        bindings: &Bindings,
    ) -> Result<Closed<Const>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        self.closing(ctx, |this| {
            let mut closed = constant.clone();
            this.close_property(ctx, template, &mut closed, &bindings)?;
            Ok(closed)
        })
    }

    /// The field or alternative index `index` of an op in the instance
    /// `bindings` stand for, a `kgen.struct_gep`'s or a
    /// `pop.variant_bitcast`'s: `None` inside when the instance leaves it
    /// open.
    ///
    /// # Errors
    ///
    /// A compile-time application the index runs that fails.
    pub(in crate::native) fn close_index(
        &mut self,
        ctx: &Context,
        template: &str,
        index: ParamKey,
        bindings: &Bindings,
    ) -> Result<Closed<Option<usize>>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        self.substituting(ctx, template, &bindings, |_| {
            Ok(evaluator::position(ctx, index, &bindings))
        })
    }

    /// The alternative index `index` of a variant op in the instance
    /// `bindings` stand for, a `kgen.variant_create`'s, a `kgen.variant_is`'s,
    /// or a `pop.variant_bitcast`'s: a `_get_type_index[T, *Ts]()` is `T`'s
    /// position in the bound pack. `None` inside when the instance leaves it
    /// open.
    ///
    /// # Errors
    ///
    /// A `T` the pack lacks, `constraint failed`.
    pub(in crate::native) fn close_variant_index(
        &mut self,
        ctx: &Context,
        template: &str,
        index: ParamKey,
        bindings: &Bindings,
    ) -> Result<Closed<Option<usize>>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        self.substituting(ctx, template, &bindings, |_| {
            variant_position(ctx, index, &bindings)
        })
    }

    /// Check the two-operand shuffle of `template`'s instance yielding a
    /// `dest`, of `value`'s width, gathering `lanes`, once the instance's
    /// types are concrete.
    pub(in crate::native) fn check_shuffle(
        &self,
        template: &str,
        dest: Option<&Ty>,
        value: Option<&Ty>,
        lanes: &[usize],
    ) -> Result<(), MonoError> {
        gather::verify_shuffle_lanes(dest, value, lanes)
            .map_err(|message| self.instantiation_failure(template, message))
    }

    /// Check the `pop.array.{op}` of `template`'s instance reading `array`
    /// at `index`, once the instance's types are concrete.
    pub(in crate::native) fn check_array_index(
        &self,
        template: &str,
        op: &str,
        array: Option<&Ty>,
        index: &mojito_dialect::value::Const,
    ) -> Result<(), MonoError> {
        gather::verify_array_index(op, array, index)
            .map_err(|message| self.instantiation_failure(template, message))
    }

    /// The lanes of a `pop.simd_shuffle`'s `mask` in `template`, closed
    /// under the instance `bindings` stand for: `None` inside when the instance leaves it open.
    ///
    /// # Errors
    ///
    /// A mask that closes to no list of indices.
    pub(in crate::native) fn close_mask(
        &mut self,
        ctx: &Context,
        template: &str,
        mask: ParamKey,
        bindings: &Bindings,
    ) -> Result<Closed<Option<Vec<usize>>>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        let closed = self.substituting(ctx, template, &bindings, |_| {
            Ok(evaluator::evaluate(ctx, mask, &bindings).ok())
        })?;
        let mask = match closed {
            Closed::Value(Some(mask)) => exported_constant(ctx, &mask, &bindings)?,
            Closed::Value(None) => return Ok(Closed::Value(None)),
            Closed::Blocked(blocker) => return Ok(Closed::Blocked(blocker)),
        };
        gather::mask_lanes(&mask)
            .map(|lanes| Closed::Value(Some(lanes)))
            .map_err(|message| MonoError {
                kind: MonoErrorKind::Instantiation,
                ..self.error(Some(template), message)
            })
    }

    /// The display the closed constant `k`, read at the type `ty`, is built
    /// as at run time; `None` for a constant read as a constant.
    ///
    /// A tuple of names read at an `Array`, as `reflect[T].field_names()`
    /// answers, is the display of the names: a call of the array's
    /// list-literal initializer, as the checker selects it for a collection
    /// display. A display constant is the frozen `Array` its lifted
    /// application built, read as any other constant.
    ///
    /// # Errors
    ///
    /// Names an array of another length is read at, or that its element type
    /// does not hold.
    pub(in crate::native) fn constant_display(
        &self,
        k: &Const,
        ty: &Ty,
    ) -> Result<Option<ConstantDisplay<'a>>, MonoError> {
        let (Const::Value(value @ CtValue::Tuple(names)), Some((element, length))) =
            (k, array_instance_parts(ty))
        else {
            return Ok(None);
        };
        if !names.iter().all(|name| matches!(name, CtValue::Str(_))) {
            return Ok(None);
        }
        let array = LangItem::Array.linked();
        let constructors = format!("{array}.__init__");
        let display = self
            .declarations
            .prefixed(&constructors)
            .filter(|symbol| {
                mojito_symbol::symbol::lifecycle_constructor(symbol) == Some((array, "__init__"))
            })
            .filter_map(|symbol| Some((symbol, self.declarations.get(symbol)?)))
            .find(|(_, declaration)| {
                mojito_symbol::symbol::is_list_literal_constructor(
                    &declaration.param_names,
                    declaration.variadic.is_some(),
                )
            })
            .filter(|_| usize::try_from(length).ok() == Some(names.len()))
            .and_then(|(initializer, declaration)| {
                let count = || TyArg::value(CtValue::Int(length));
                Some(ConstantDisplay {
                    element: element.clone(),
                    elements: names
                        .iter()
                        .map(|name| Const::of_parameter_value(name, Some(element)))
                        .collect::<Option<_>>()?,
                    initializer,
                    arguments: ParamDecl::apply_named(
                        &declaration.param_decls,
                        &[
                            (ARRAY_ELEMENT_PARAM, TyArg::Ty(element.clone())),
                            (ARRAY_LENGTH_PARAM, count()),
                            (ARRAY_LITERAL_SIZE_PARAM, count()),
                        ],
                    ),
                    owned: declaration.variadic_convention
                        == Some(mojito_ast::ast::ArgConvention::Var),
                })
            });
        display.map(Some).ok_or_else(|| MonoError {
            kind: MonoErrorKind::Unsupported,
            function: None,
            construct: format!("constructing the parameter value `{value}` at `{ty}`"),
        })
    }

    /// What the call of the initializer `witness` in `template`'s instance,
    /// passing `operands` operands, constructs once `bindings` close its
    /// type ([`mojito_dialect::construction::initializer_construction`]), by
    /// the structs `symbols` name: a scalar's zero, a call of the member its
    /// conformance records, or a value copy. `None` inside while the call
    /// stays open.
    ///
    /// # Errors
    ///
    /// A closed type that cannot be default-constructed, or that does not
    /// import.
    pub(in crate::native) fn initializer_construction(
        &mut self,
        template: &str,
        (ctx, symbols): (&Context, &KgenModule),
        (witness, operands): (&GetWitness, usize),
        bindings: &Bindings,
    ) -> Result<Closed<Option<InitializerConstruction>>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        self.substituting(ctx, template, &bindings, |_| {
            let Ok(ty) = close_type(ctx, imported(ctx, &witness.ty)?, &bindings) else {
                return Ok(None);
            };
            Ok(initializer_construction(
                ctx,
                ty,
                &witness.requirement,
                operands,
                symbols,
            )?)
        })
    }

    /// What destroying storage of the type `element` in an instance of
    /// `owner` runs ([`mojito_dialect::storage_parts::destruction`]), each part's
    /// destructor demanded; `None` when one of its parts names nothing.
    ///
    /// # Errors
    ///
    /// A destructor's binding failure.
    pub(in crate::native) fn storage_destruction(
        &mut self,
        held: HeldTypes<'_>,
        owner: &str,
        element: TypeHandle,
    ) -> Result<Closed<Option<Destruction>>, MonoError> {
        self.closing(held.0, |this| {
            let mut parts = InstanceParts::new(this, held, owner);
            let destruction = destruction(held.0, element, &mut parts);
            parts.finish(destruction)
        })
    }

    /// The copy constructor each alternative of the `Variant` storage `ty`
    /// runs in an instance of `owner`
    /// ([`mojito_dialect::storage_parts::payload_constructors`]), demanded;
    /// `None` when one of them names nothing, whose copy stays.
    ///
    /// # Errors
    ///
    /// A copy constructor's binding failure.
    pub(in crate::native) fn payload_constructors(
        &mut self,
        held: HeldTypes<'_>,
        owner: &str,
        ty: TypeHandle,
    ) -> Result<Closed<Option<Vec<Option<SymbolRef>>>>, MonoError> {
        self.closing(held.0, |this| {
            let mut parts = InstanceParts::new(this, held, owner);
            let constructors = payload_constructors(held.0, ty, &mut parts);
            parts.finish(constructors)
        })
    }

    /// The failure of an initializer witness call of `witness` that
    /// `template`'s instance left unfolded.
    pub(in crate::native) fn unconstructed(template: &str, witness: &GetWitness) -> MonoError {
        MonoError {
            function: Some(template.to_string()),
            ..unconstructed_error(witness)
        }
    }

    /// Check the call of the closed LLVM intrinsic `intrinsic` in
    /// `template`'s instance, with its result and operand types when they
    /// export.
    ///
    /// # Errors
    ///
    /// An intrinsic outside the subset, or a signature it does not accept.
    pub(in crate::native) fn decide_llvm_intrinsic(
        &self,
        template: &str,
        intrinsic: &Const,
        types: Option<(Ty, Vec<Ty>)>,
    ) -> Result<(), MonoError> {
        self.check_llvm_intrinsic(template, intrinsic, types)
    }

    /// Decide the `comptime assert` of `template` whose condition is
    /// `cond`, under the instance `bindings` stand for: `Value(())` when it
    /// holds.
    ///
    /// # Errors
    ///
    /// A failed assertion, `constraint failed: MESSAGE`, with `message`
    /// closed; a condition the instance does not decide.
    pub(in crate::native) fn decide_assertion(
        &mut self,
        ctx: &Context,
        template: &str,
        cond: &Const,
        message: Option<&Const>,
        bindings: &Bindings,
    ) -> Result<Closed<()>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        let holds = self.closing(ctx, |this| {
            if this.decide_comptime_test(ctx, template, cond, &bindings)? {
                return Ok(None);
            }
            let message = match message {
                Some(Const::Param(expression)) => {
                    this.assertion_message(ctx, template, expression, &bindings)?
                }
                Some(Const::Str(message)) => message.clone(),
                _ => String::new(),
            };
            Ok(Some(message))
        })?;
        match holds {
            Closed::Blocked(blocker) => Ok(Closed::Blocked(blocker)),
            Closed::Value(None) => Ok(Closed::Value(())),
            Closed::Value(Some(message)) => Err(MonoError {
                kind: MonoErrorKind::Instantiation,
                ..self.error(Some(template), format!("constraint failed: {message}"))
            }),
        }
    }

    /// The arm of the `comptime if` of `template` whose conditions are
    /// `conds` that the instance `bindings` stand for takes, each condition
    /// tested by [`Specializer::decide_comptime_test`]: the first whose
    /// condition holds, `None` for the `else`. A condition past the one
    /// that holds is never decided.
    ///
    /// # Errors
    ///
    /// A condition the instance does not decide.
    pub(in crate::native) fn decide_comptime_if(
        &mut self,
        ctx: &Context,
        template: &str,
        conds: &[Const],
        bindings: &Bindings,
    ) -> Result<Closed<Option<usize>>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        self.closing(ctx, |this| {
            for (arm, cond) in conds.iter().enumerate() {
                if this.decide_comptime_test(ctx, template, cond, &bindings)? {
                    return Ok(Some(arm));
                }
            }
            Ok(None)
        })
    }

    /// The iterators the `comptime for` of `template` binding `binder` over
    /// `source` steps to under the instance `bindings` stand for
    /// ([`Specializer::trip_elements`]): each iterator its `has_next` test
    /// accepts, then the exhausted one.
    ///
    /// A trip a blocker stops gives back the unroll fuel it spent, so the
    /// trip stepped again once the blocker is answered spends what one
    /// unblocked trip spends; the applications it ran stay answered.
    ///
    /// # Errors
    ///
    /// A header the instance does not decide, a `has_next` that is no
    /// `Bool`, or an unroll past the compile-time fuel.
    pub(in crate::native) fn comptime_for_iterators(
        &mut self,
        ctx: &Context,
        template: &str,
        binder: &ParamRef,
        source: &ComptimeSequence,
        bindings: &Bindings,
    ) -> Result<Closed<Vec<CtValue>>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        let spent = self.unroll_spent;
        let iterators = self.closing(ctx, |this| {
            this.trip_elements(ctx, template, binder, source, &bindings)
        })?;
        if matches!(iterators, Closed::Blocked(_)) {
            self.fuel += self.unroll_spent - spent;
            self.unroll_spent = spent;
        }
        Ok(iterators)
    }

    /// `bindings` with the `comptime for` binder `binder` bound to one
    /// iteration's `iterator`, the bindings of that iteration's clone of
    /// the body.
    pub(in crate::native) fn iteration_bindings(
        ctx: &Context,
        bindings: &Bindings,
        binder: &ParamRef,
        iterator: &CtValue,
    ) -> Bindings {
        let mut iteration = bindings.clone();
        iteration.bind_constant(ctx, binder.clone(), iterator);
        iteration
    }

    /// Run the element application `element` of the `comptime for` of
    /// `template` under one iteration's bindings, before a clone that
    /// takes the suite reads it
    /// ([`Specializer::answer_element`]).
    ///
    /// # Errors
    ///
    /// The application's failure.
    pub(in crate::native) fn answer_comptime_for_element(
        &mut self,
        ctx: &Context,
        template: &str,
        element: &ParamExpr,
        iteration: &Bindings,
    ) -> Result<Closed<()>, MonoError> {
        let iteration = self.instance_bindings(iteration);
        self.closing(ctx, |this| {
            this.answer_element(ctx, template, element, &iteration)
        })
    }

    /// The facts of a direct call of `callee` in `template` closed under
    /// the instance `bindings` stand for, before the call binds: each
    /// argument binding a parameter `callee` removed that
    /// has no value erased, each type substituted, each solved argument and
    /// each compile-time argument closed, its conformance queries answered.
    ///
    /// # Errors
    ///
    /// The substitution's failure.
    pub(in crate::native) fn close_call_facts(
        &mut self,
        ctx: &Context,
        template: &str,
        callee: &str,
        facts: &CallFacts,
        bindings: &Bindings,
    ) -> Result<Closed<CallFacts>, MonoError> {
        let erasing = self
            .declarations
            .get(callee)
            .map(|declaration| (callee, declaration.param_decls.as_slice()));
        self.close_facts(ctx, template, facts, erasing, bindings)
    }

    /// The facts of a call through a function value in `template` closed
    /// under the instance `bindings` stand for, before the call binds: as
    /// [`Self::close_call_facts`] closes a direct call's, but erasing no
    /// argument, since an indirect call's arguments are never erased.
    ///
    /// # Errors
    ///
    /// The substitution's failure.
    pub(in crate::native) fn close_indirect_facts(
        &mut self,
        ctx: &Context,
        template: &str,
        facts: &CallFacts,
        bindings: &Bindings,
    ) -> Result<Closed<CallFacts>, MonoError> {
        self.close_facts(ctx, template, facts, None, bindings)
    }

    /// The facts of the method call `site` in `template` closed under the
    /// instance `bindings` stand for, as [`Self::close_call_facts`] closes a
    /// direct call's, except that the arguments erased are those binding a
    /// parameter the symbol the call resolved removed, by the parameters
    /// the call declares.
    ///
    /// # Errors
    ///
    /// The substitution's failure.
    pub(in crate::native) fn close_method_facts(
        &mut self,
        ctx: &Context,
        template: &str,
        site: MethodCallSite<'_>,
        facts: &CallFacts,
        bindings: &Bindings,
    ) -> Result<Closed<CallFacts>, MonoError> {
        let erasing = site.resolved.map(|target| (target, site.param_decls));
        self.close_facts(ctx, template, facts, erasing, bindings)
    }

    /// The blocker the member at `index` of the fragment of the application
    /// of `application` raises in the elaborator's run: a pending instance
    /// it has not built, and one it refused. `None` for a member the
    /// fragment can hold.
    pub(super) fn closure_blocker(&self, application: &str, index: usize) -> Option<Blocker> {
        let instance = &self.instances[index].1;
        Some(match self.states[index] {
            InstanceState::Pending => {
                let key = self.instances[index].0.clone();
                let bindings = self
                    .queue
                    .iter()
                    .find(|(queued, _)| *queued == key)
                    .map(|(_, bindings)| bindings.clone())
                    .expect("a pending instance is queued");
                Blocker::Instance(Box::new(PendingMember {
                    key,
                    bindings,
                    application: application.to_string(),
                }))
            }
            InstanceState::Failed => Blocker::Refused {
                application: application.to_string(),
                instance: instance.clone(),
            },
            InstanceState::Active | InstanceState::Completed => return None,
        })
    }

    /// The failure that carries `blocker`, which the application of
    /// `application` raised, recorded ([`Self::blocked`]) for the
    /// elaborator to answer.
    pub(super) fn block_on(&mut self, application: &str, blocker: Blocker) -> MonoError {
        let instance = match &blocker {
            Blocker::Instance(member) => self.instance_name(&member.key).to_string(),
            Blocker::Fragment(request) => request.application.clone(),
            Blocker::Refused { instance, .. } => instance.clone(),
        };
        self.blocked.get_or_insert(blocker);
        self.error(
            None,
            format!(
                "the compile-time application `{application}` waits on the elaborator for \
                 `{instance}`"
            ),
        )
    }

    /// `close`, run until no compile-time application it met is left
    /// unanswered, each demanded under `template`'s instance `bindings` and
    /// `close` run again ([`Self::answer_pending`]); or until the elaborator
    /// must answer a blocker first ([`Self::closing`]).
    ///
    /// # Errors
    ///
    /// `close`'s failure, or a demanded application's.
    fn substituting<T>(
        &mut self,
        ctx: &Context,
        template: &str,
        bindings: &Bindings,
        close: impl FnMut(&mut Self) -> Result<T, MonoError>,
    ) -> Result<Closed<T>, MonoError> {
        self.closing_answering(ctx, Some((template, bindings)), close)
    }

    /// `value`, a function value naming `symbols`, with the instances among
    /// them.
    fn named_value<T>(
        &self,
        value: T,
        mut symbols: Vec<String>,
        callable: Option<String>,
    ) -> NamedValue<T> {
        symbols.retain(|symbol| self.instance_names.contains_key(symbol));
        NamedValue {
            value,
            instances: symbols,
            callable,
        }
    }

    /// `close`, run once: an application a substitution in it meets with
    /// no value is left unanswered, unless the code answers it itself
    /// (`answering`).
    /// A blocker its demands met ([`Closed::Blocked`]) drops what `close`
    /// made, a wrong value a caller made of the blocked demand's failure
    /// among it, for the elaborator to answer first.
    ///
    /// # Errors
    ///
    /// `close`'s failure.
    fn closing<T>(
        &mut self,
        ctx: &Context,
        close: impl FnMut(&mut Self) -> Result<T, MonoError>,
    ) -> Result<Closed<T>, MonoError> {
        self.closing_answering(ctx, None, close)
    }

    /// [`Self::substituting`] when `answer` names the template and the
    /// bindings to demand what is left under, [`Self::closing`] otherwise.
    fn closing_answering<T>(
        &mut self,
        ctx: &Context,
        answer: Option<(&str, &Bindings)>,
        mut close: impl FnMut(&mut Self) -> Result<T, MonoError>,
    ) -> Result<Closed<T>, MonoError> {
        let outer_pending = std::mem::take(&mut *self.applications.pending.borrow_mut());
        self.blocked = None;
        let closed = loop {
            self.applications.pending.borrow_mut().clear();
            let closed = close(self);
            if let Some(blocker) = self.blocked.take() {
                break Ok(Closed::Blocked(blocker));
            }
            let Some((template, bindings)) = answer else {
                break closed.map(Closed::Value);
            };
            let answered = self.answer_pending(ctx, template, bindings);
            if let Some(blocker) = self.blocked.take() {
                break Ok(Closed::Blocked(blocker));
            }
            match answered {
                Ok(true) => {}
                Ok(false) => break closed.map(Closed::Value),
                Err(error) => break Err(error),
            }
        };
        *self.applications.pending.borrow_mut() = outer_pending;
        closed
    }
}

impl Specializer<'_> {
    /// The facts of a call closed under the instance `bindings` stand for
    /// ([`Self::close_call_facts`]): each valueless argument binding a
    /// parameter the function `erasing` names, of the parameters it lists,
    /// removed erased, each type substituted, each solved argument and each
    /// compile-time argument closed, its conformance queries answered.
    fn close_facts(
        &mut self,
        ctx: &Context,
        template: &str,
        facts: &CallFacts,
        erasing: Option<(&str, &[ParamDecl])>,
        bindings: &Bindings,
    ) -> Result<Closed<CallFacts>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        let mut instantiated = facts.instantiated.clone();
        let mut spelled = facts.spelled;
        if let Some((target, decls)) = erasing {
            self.erase_valueless_call_arguments(
                ctx,
                target,
                decls,
                &mut instantiated,
                spelled.as_mut(),
                &bindings,
            );
        }
        let substituted = self.substituting(ctx, template, &bindings, |this| {
            let holds = |proposition| this.decides(ctx, proposition, &bindings);
            let close = |ty| close_type_answering(ctx, ty, &bindings, &holds);
            let receiver = facts
                .receiver
                .as_ref()
                .map(|receiver| {
                    close(receiver.ty).map(|ty| CallReceiver {
                        ty,
                        result_slot: receiver.result_slot,
                    })
                })
                .transpose()?;
            let spelled = spelled.map(close).transpose()?;
            let instantiated = instantiated
                .iter()
                .map(|argument| close_argument_answering(ctx, argument, &bindings, &holds))
                .collect::<Result<Vec<_>, _>>()?;
            Ok((receiver, spelled, instantiated))
        })?;
        let (receiver, spelled, instantiated) = match substituted {
            Closed::Value(substituted) => substituted,
            Closed::Blocked(blocker) => return Ok(Closed::Blocked(blocker)),
        };
        // A call's compile-time arguments are closed past the body's
        // substitution, as `answer_param_constants` closes them.
        self.closing(ctx, |this| {
            let mut param_args = facts.param_args.clone();
            for argument in &mut param_args {
                if let Some(expr) = &argument.expr {
                    let expr = ParamContext::detached()
                        .answer_conformances(expr, &mut |subject, trait_name| {
                            this.subject_conforms(ctx, subject, trait_name, &bindings)
                        })
                        .unwrap_or_else(|_| expr.clone());
                    argument.expr = Some(match closed_expr(ctx, &expr, &bindings) {
                        Ok(closed)
                            if closed.as_constant().is_none() && closed.is_closed_application() =>
                        {
                            closed
                        }
                        _ => this.applied(ctx, template, &expr, &bindings)?,
                    });
                }
            }
            Ok(CallFacts {
                receiver: receiver.clone(),
                param_args,
                instantiated: instantiated.clone(),
                spelled,
            })
        })
    }
}

/// The alternative a variant op's index `index` names at the instance: `T`'s
/// position in the pack `Ts` for a `_get_type_index[T, *Ts]()`, and otherwise
/// the integer the index is, an `enum` storage's case (`id` in
/// `_unsafe_get_union_payload[id]`). `None` where the bindings leave it open.
///
/// A `T` the pack lacks fails the instance, as upstream's
/// `Variant._check[T]()` does.
fn variant_position(
    ctx: &Context,
    index: ParamKey,
    bindings: &Bindings,
) -> Result<Option<usize>, MonoError> {
    let PayloadNode::PackQuery {
        pack,
        query: PayloadPackQuery::IndexOf(element),
    } = &index.get(ctx).node
    else {
        return Ok(evaluator::position(ctx, index, bindings));
    };
    // The pack is its binder, bound to the instance's runtime pack, or the
    // list of types a substitution above bound it to.
    let alternatives = match &pack.get(ctx).node {
        PayloadNode::DeclRef(binder) => binder
            .reference()
            .ok()
            .and_then(|binder| pack_elements(ctx, *bindings.types.get(&binder)?)),
        PayloadNode::Constant(_) => known_types(ctx, *pack, None),
        _ => None,
    };
    let (
        Some(alternatives),
        PayloadNode::TypeShape(ty) | PayloadNode::Constant(PayloadValue::Type(ty)),
    ) = (alternatives, &element.get(ctx).node)
    else {
        return Ok(None);
    };
    let wanted = close_type(ctx, *ty, bindings)?;
    let alternatives = alternatives
        .into_iter()
        .map(|alternative| close_type(ctx, alternative, bindings))
        .collect::<Result<Vec<_>, _>>()?;
    let open = |ty: &TypeHandle| is_elaborated_parametric(ctx, *ty);
    if open(&wanted) || alternatives.iter().any(open) {
        return Ok(None);
    }
    alternatives
        .iter()
        .position(|alternative| ty_equal_modulo_origins(ctx, *alternative, wanted))
        .map(Some)
        .ok_or_else(|| MonoError {
            kind: MonoErrorKind::Instantiation,
            function: None,
            construct: format!(
                "constraint failed: Type does not exist in Variant. ('{}' is not one of {})",
                source(ctx, wanted),
                source(
                    ctx,
                    TypeHandle::from(VariantType::get(ctx, alternatives.clone()))
                )
            ),
        })
}

/// The element type and length of an `Array` instance, a mono-named one
/// included.
fn array_instance_parts(ty: &Ty) -> Option<(&Ty, i64)> {
    let (name, arguments) = ty.kind().as_non_simd_struct()?;
    if nominal_template(name) != LangItem::Array.linked() {
        return None;
    }
    match arguments.as_slice() {
        [TyArg::Ty(element), length] if let Some(CtValue::Int(length)) = length.as_value() => {
            Some((element, *length))
        }
        _ => None,
    }
}

/// The failure of an initializer witness call of `witness` an instance
/// left unfolded ([`Specializer::unconstructed`]).
fn unconstructed_error(witness: &GetWitness) -> MonoError {
    let verb = if witness.requirement.as_str()
        == mojito_checked::declaration::TraitDeclaration::copy_initializer().dispatch
    {
        "copying through"
    } else {
        "constructing"
    };
    MonoError {
        kind: MonoErrorKind::Unsupported,
        function: None,
        construct: format!(
            "{verb} `{}` through the `{}` initializer without a concrete binding",
            witness.ty, witness.trait_name
        ),
    }
}

impl StructTable for Specializer<'_> {
    fn declared_fields(&self, ctx: &Context, name: &str) -> Option<Vec<TypeHandle>> {
        let fields = self.output_struct(name)?.fields.iter();
        fields
            .map(|(_, field)| import_type(ctx, field).ok())
            .collect()
    }

    fn records_member(&self, _: &Context, name: &str, member: &str) -> bool {
        self.output_struct(name)
            .is_some_and(|declaration| declaration.member(member).is_some())
    }
}

/// What the parts of a storage run in an instance of `owner`, as the
/// specializer answers it: each member instance demanded, and the first
/// error a demand raised kept.
struct InstanceParts<'s, 'a> {
    specializer: &'s mut Specializer<'a>,
    held: HeldTypes<'s>,
    owner: &'s str,
    error: Option<MonoError>,
}

impl<'s, 'a> InstanceParts<'s, 'a> {
    const fn new(
        specializer: &'s mut Specializer<'a>,
        held: HeldTypes<'s>,
        owner: &'s str,
    ) -> Self {
        Self {
            specializer,
            held,
            owner,
            error: None,
        }
    }

    /// `answer`, or the first error a demand raised.
    fn finish<T>(self, answer: T) -> Result<T, MonoError> {
        self.error.map_or(Ok(answer), Err)
    }

    /// The specializer's own type `ty` is.
    fn exported(&self, ty: TypeHandle) -> Option<Ty> {
        export_type(self.held.0, self.held.1, ty).ok()
    }

    /// The one `member` instance of `ty`, demanded.
    fn member(&mut self, ty: TypeHandle, member: &str) -> Option<SymbolRef> {
        let ty = self.exported(ty)?;
        self.specializer
            .lifecycle_instance(self.held.0, self.owner, &ty, member)
            .unwrap_or_else(|error| {
                self.error.get_or_insert(error);
                None
            })
            .map(SymbolRef::new)
    }
}

impl DropParts for InstanceParts<'_, '_> {
    fn trivially_deinitable(&mut self, ty: TypeHandle) -> bool {
        declared_struct(self.held.0, ty)
            .and_then(|applied| self.specializer.output_struct(&applied.symbol))
            .is_some_and(|declaration| {
                declaration.conformances.iter().any(|row| {
                    row.trait_name == "IsTriviallyDeinitable"
                        && row.conditions == [GenericConstraint::Bool(true)]
                })
            })
    }

    fn destructor(&mut self, ty: TypeHandle) -> Option<SymbolRef> {
        self.member(ty, "__deinit__")
    }

    fn fields(&mut self, ty: TypeHandle) -> Option<Vec<TypeHandle>> {
        let ctx = self.held.0;
        self.specializer
            .declared_fields(ctx, &declared_struct(ctx, ty)?.symbol)
    }

    fn passes_in_register(&mut self, ty: TypeHandle) -> bool {
        self.exported(ty)
            .is_some_and(|ty| self.specializer.register_passable(&ty))
    }
}

impl CopyParts for InstanceParts<'_, '_> {
    fn copy_runs_no_code(&mut self, ty: TypeHandle) -> bool {
        self.exported(ty)
            .is_some_and(|ty| self.specializer.source.copy_runs_no_code(&ty))
    }

    fn copy_constructor(&mut self, ty: TypeHandle) -> Option<SymbolRef> {
        self.member(ty, "__copyinit__")
    }
}
