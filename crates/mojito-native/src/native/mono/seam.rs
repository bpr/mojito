//! What the elaborator over `kgen.generator` ops (`native::elaborate`)
//! asks of the specializer beside its worklist: an instance begun and
//! settled outside [`Specializer::materialize`], each parameter use of a
//! cloned body closed under the instance, and a direct call bound and its
//! instance demanded from the facts a `kgen.call` holds.
//!
//! Each use is closed by the code `mono` closes it with, as upstream's
//! elaborator has one evaluator (`IREvaluator::concretizeParameterExpr`)
//! for every op it processes. A compile-time application a closing meets
//! runs on `mono`'s evaluator (`demand_application`), over a fragment whose
//! instances the elaborator builds: in its run ([`Specializer::elaborating`])
//! a member of the fragment it has not built blocks the closing
//! ([`Blocker`]), as upstream's `getConcreteFunction` answers null for a
//! callee not built yet and registers a blocker, and so does a fragment
//! whose members are all built but not yet loaded, which the elaborator
//! loads from clones of its own instances, as upstream's interpreter
//! compiles the concrete functions it runs. The elaborator answers the
//! blocker and closes the use again ([`Closed::Blocked`]).

use super::gather;
use super::method_call::ResolvedMethod;
use super::specializer::{
    atomic_failure, declared_operator_receiver, erase_dropped_argument_reads,
    parameter_argument_regs, verified_output,
};
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_checked::checked::ComptimeSequence;
use mojito_mir::mir::MirWitness;
use mojito_types::types::{FieldIndex, LaneMask, VariantIndex};

/// Who builds the instances a compile-time application's fragment runs
/// ([`Specializer::elaborating`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::native) enum Builder {
    /// `mono`: each pending member of the fragment's closure is
    /// materialized on demand.
    #[default]
    Mono,
    /// The elaborator over the dialects: a member it has not built, or a
    /// fragment it has not loaded, blocks the demand ([`Blocker`]).
    Elaborator,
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
    pub(in crate::native) declarations: MirDeclarations,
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

/// What the construction of a constant came to
/// ([`Specializer::construct_constant`]).
pub(in crate::native) enum Construction {
    /// Its ops, the body of the lowered `fragment` defining the constant's
    /// register, and the instance each call it makes names, in call order:
    /// `None` for a callee with no body.
    Built {
        fragment: Box<MirFunction>,
        callees: Vec<Option<String>>,
    },
    /// Binding one of its calls ran a compile-time application whose
    /// fragment blocked.
    Blocked(Blocker),
}

/// A function value named at the instances it names
/// ([`Specializer::name_value`]).
pub(in crate::native) struct NamedValue {
    /// The value's instruction, renamed.
    pub(in crate::native) instruction: MirInstr,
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
    pub(in crate::native) param_args: Vec<mojito_mir::mir::MirParamArg>,
    /// The arguments the checker solved.
    pub(in crate::native) instantiated: Vec<TyArg>,
    /// Its spelled receiver.
    pub(in crate::native) spelled: Option<Ty>,
}

/// One initializer witness call with no receiver (`T()`, `T(copy=x)`), as
/// the elaborator holds it for its fold
/// ([`Specializer::construct_initializer`]).
pub(in crate::native) struct InitializerSite<'s> {
    pub(in crate::native) witness: &'s MirWitness,
    /// Its result's register and type, as the body holds them.
    pub(in crate::native) dest: (Reg, Ty),
    /// Each operand's register and type, as the body holds them.
    pub(in crate::native) args: &'s [(Reg, Ty)],
    /// The register the read of an addressed `copy=` source takes.
    pub(in crate::native) first_register: u32,
}

/// One destroy an instance leaves to destroy by its parts
/// ([`mojito_mir::mir::DestroyLowering::Stays`]), as the elaborator holds
/// it for [`Specializer::destroy_storage_by_parts`].
pub(in crate::native) struct StorageDestroy {
    /// The reference to the storage, its register and type as the body
    /// holds them.
    pub(in crate::native) pointer: (Reg, Ty),
    /// The type of the storage it addresses.
    pub(in crate::native) element: Ty,
}

/// The ops `mono` writes in place of a site it writes by its parts: a
/// [`StorageDestroy`]'s, each part's destroy lowered to its destructor's
/// call, or a [`StorageCopy`]'s, each payload's `variant.copy` naming its
/// copy constructor.
pub(in crate::native) struct ByParts {
    /// The ops, as a fragment whose register count is the instance's past
    /// them.
    pub(in crate::native) fragment: Box<MirFunction>,
    /// The member instance each call or `variant.copy` of the fragment
    /// names, in [`mojito_mir::mir::nested_instructions`]' order; each
    /// names that instance's template, which a body's import signs.
    pub(in crate::native) members: Vec<String>,
}

/// One copy of `Variant` storage naming no constructor whose copy runs
/// code, which `mono` writes as the copies of its alternatives' payloads
/// (`expand_by_type_copies`), as the elaborator holds it for
/// [`Specializer::copy_storage_by_parts`].
pub(in crate::native) struct StorageCopy {
    /// The register copied, and its type.
    pub(in crate::native) source: (Reg, Ty),
    /// The register the copy defines.
    pub(in crate::native) dest: Reg,
}

/// Whether an operator over a `ty` operand, a reference's referent
/// included, is its operator method's call, as `mono` rewrites it.
pub(in crate::native) fn calls_operator_method(ty: &Ty) -> bool {
    declared_operator_receiver(peel_refs(ty))
}

impl InstanceKey {
    /// The template the instance is of.
    pub(in crate::native) fn template(&self) -> &str {
        &self.template
    }
}

impl Specializer<'_> {
    /// The specializer the elaborator over the dialects runs: the instances
    /// a compile-time application's fragment runs are the elaborator's
    /// ([`Builder::Elaborator`]), never materialized by `mono`.
    #[must_use]
    pub(in crate::native) const fn elaborating(mut self) -> Self {
        self.builder = Builder::Elaborator;
        self
    }

    /// Save the scratch state of the instance being built, whose closing
    /// blocked, while the elaborator builds another, as `mono` saves it
    /// around a demand's materializations.
    pub(in crate::native) fn suspend(&mut self) -> Suspended {
        Suspended(self.take_frame())
    }

    /// Restore the scratch state [`Self::suspend`] saved.
    pub(in crate::native) fn resume(&mut self, suspended: Suspended) {
        self.restore_frame(suspended.0);
    }

    /// Enter the demand of the instance `application`, whose fragment the
    /// elaborator builds the members of, as `mono` enters it around its
    /// closure's materialization: a demand on it from within is a cycle in
    /// the parameter domain.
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
        declarations: &MirDeclarations,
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

    /// Begin the instance `key` outside [`Self::materialize`]: it is
    /// active, the calls bound in it bind under `bindings`, and the
    /// instances they demand are its references. Answers the bindings its
    /// body substitutes under, as `materialize` substitutes it.
    pub(in crate::native) fn begin(&mut self, key: &InstanceKey, bindings: &Bindings) -> Bindings {
        let index = self.instance_index[key];
        self.states[index] = InstanceState::Active;
        self.reference_frames.push(Vec::new());
        let body = self.body_bindings(key, bindings);
        self.enclosing.clone_from(&body);
        self.constant_values.clear();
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
    /// answers, as `mono`'s `field.get` rewrite folds it.
    pub(in crate::native) fn reads_value_parameter(
        &self,
        receiver: &Ty,
        field: &str,
        dest: Option<&Ty>,
    ) -> bool {
        self.value_param_constant(receiver, field, dest).is_some()
    }

    /// The generator the instance of `template` that `bindings` carry is
    /// of when it is the one without its unused arguments, upstream's
    /// `_REMOVED_ARG` clone, which the program and its package do not hold:
    /// its body and declaration without those arguments, as `mono`
    /// instantiates them ([`mojito_mir::mir::without_removed_arguments`]).
    /// `None` for an instance of the full generator.
    pub(in crate::native) fn reduced_generator(
        &self,
        template: &str,
        bindings: &Bindings,
    ) -> Option<(MirFunction, MirFunctionDeclaration)> {
        if !self.reduces(template, bindings) {
            return None;
        }
        let function = self.functions.get(template)?;
        let declaration = self.declarations.get(template)?;
        Some(mojito_mir::mir::without_removed_arguments(
            function,
            declaration,
            &function.removed_args,
        ))
    }

    /// The source declaration of `name`, the program's or its package's.
    pub(in crate::native) fn declaration(&self, name: &str) -> Option<&MirFunctionDeclaration> {
        self.declarations.get(name)
    }

    /// Record `declaration`, the declaration of the instance `name`, as
    /// `mono` declares a materialized instance.
    pub(in crate::native) fn declare_instance(
        &mut self,
        name: &str,
        declaration: Option<MirFunctionDeclaration>,
    ) {
        if let Some(declaration) = declaration {
            self.output_decl_positions
                .insert(name.to_string(), self.output_function_decls.len());
            self.output_function_decls.push(declaration);
        }
    }

    /// Check `function`, the instance `name` of `template` exported, as
    /// `mono` checks an instance it materialized: a reached atomic op whose
    /// ordering it refuses fails the instance ([`atomic_failure`]), and so
    /// does a finding of the verifier's concrete mode
    /// ([`ensure_concrete_function`]).
    ///
    /// # Errors
    ///
    /// The failure `mono` raises for the instance.
    pub(in crate::native) fn check_instance(
        &self,
        template: &str,
        name: &str,
        function: &MirFunction,
    ) -> Result<(), MonoError> {
        if let Some(reason) = mojito_mir::mir::nested_instructions(&function.body)
            .into_iter()
            .find_map(atomic_failure)
        {
            return Err(MonoError {
                kind: MonoErrorKind::Instantiation,
                ..self.error(Some(template), reason)
            });
        }
        ensure_concrete_function(template, name, (function, self.instance_signature(name)))
    }

    /// Admit `program`, the elaborated program exported, as `mono` admits
    /// its output: the verifier's concrete mode finds nothing in it.
    ///
    /// # Errors
    ///
    /// The verifier's findings, as `mono` reports them.
    pub(in crate::native) fn verified_output(
        program: MirProgram,
    ) -> Result<ConcreteMir, MonoError> {
        verified_output(program)
    }

    /// Declare each struct instance the signature of the instance `name` of
    /// `owner` and `types`, the types its body holds, reach
    /// ([`Self::discover_struct_types`]), as `mono` discovers a
    /// materialized instance's structs. A discovery a blocker stopped
    /// resumes where it stopped when it is closed again. The types are
    /// the instance's for the lifecycle members a fragment holding it
    /// runs, as `mono` reads a materialized body's.
    ///
    /// # Errors
    ///
    /// A struct instance whose layout fails, as `mono` fails it.
    pub(in crate::native) fn discover_instance_structs(
        &mut self,
        owner: &str,
        name: &str,
        types: &[Ty],
    ) -> Result<Closed<()>, MonoError> {
        self.closing(|this| {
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
            this.discover_struct_stack(owner, work)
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
    /// them, as `mono` demands an instance's before it names its sites
    /// ([`Self::enqueue_lifecycle_demands`]): the destructor of each struct
    /// `torn_down` reaches, the copy constructor of each `copied` reaches,
    /// and the move constructor of each `moved` reaches, each closed over
    /// the fields of a struct recording none. `types` are the types the
    /// instance holds.
    ///
    /// # Errors
    ///
    /// A member's binding failure, as `mono` raises it.
    pub(in crate::native) fn demand_lifecycle_members(
        &mut self,
        owner: &str,
        torn_down: &[Ty],
        (copied, moved): (&[Ty], &[Ty]),
        types: &[Ty],
    ) -> Result<Closed<()>, MonoError> {
        self.closing(|this| {
            this.enqueue_lifecycle_members_of(
                owner,
                torn_down.to_vec(),
                (copied.to_vec(), moved.to_vec()),
                types.to_vec(),
            )
        })
    }

    /// [`Self::demand_lifecycle_members`], run once.
    fn enqueue_lifecycle_members_of(
        &mut self,
        owner: &str,
        torn_down: Vec<Ty>,
        (copied, moved): (Vec<Ty>, Vec<Ty>),
        types: Vec<Ty>,
    ) -> Result<(), MonoError> {
        let structs = |name: &str| {
            self.output_struct_positions
                .get(name)
                .map(|&position| &self.output_structs[position])
        };
        let fields = |name: &str| structs(name).map(|declaration| declaration.fields.as_slice());
        let destroyed = mojito_mir::mir::close_over_fields(
            torn_down.into_iter().map(|ty| (ty, true)).collect(),
            &fields,
        );
        let (copied, copied_symbolic) =
            mojito_mir::mir::relocated_types(copied, "__copyinit__", &structs);
        let (moved, moved_symbolic) =
            mojito_mir::mir::relocated_types(moved, "__moveinit__", &structs);
        let relocated = mojito_mir::mir::Relocated {
            copied,
            moved,
            symbolic: copied_symbolic || moved_symbolic,
            named: Vec::new(),
        };
        self.enqueue_lifecycle_demands(owner, destroyed, relocated, types)
    }

    /// The struct instances declared so far, in declaration order, as
    /// `mono`'s output declares them.
    pub(in crate::native) fn output_structs(&self) -> &[MirStructDeclaration] {
        &self.output_structs
    }

    /// The `member` (`__copyinit__`, `__moveinit__`, or `__deinit__`)
    /// instance of the struct instance `ty` a site in an instance of
    /// `owner` runs, demanded, as `mono` names a lifecycle site's call;
    /// `None` when `ty` names none.
    ///
    /// # Errors
    ///
    /// The member's binding failure, as `mono` raises it.
    pub(in crate::native) fn lifecycle_member(
        &mut self,
        owner: &str,
        ty: &Ty,
        member: &'static str,
    ) -> Result<Closed<Option<String>>, MonoError> {
        self.closing(|this| this.lifecycle_instance(owner, ty, member))
    }

    /// Whether copying a value of `ty` runs no code in an instance, as
    /// `mono` forwards a copy naming no constructor.
    pub(in crate::native) fn copy_runs_no_code(&self, ty: &Ty) -> bool {
        self.instance_copy_runs_no_code(ty)
    }

    /// Whether the death of a value of `ty` runs no code, by the source
    /// declarations.
    pub(in crate::native) fn drop_runs_no_code(&self, ty: &Ty) -> bool {
        self.source.declarations.drop_runs_no_code(ty)
    }

    /// Whether a value of `ty` passes in a register, by the source
    /// declarations.
    pub(in crate::native) fn register_passable(&self, ty: &Ty) -> bool {
        self.source.declarations.register_passable(ty)
    }

    /// What a destroy of an `element` naming `destructor`, or none, lowers
    /// to in an instance, by the judge `mono` lowers an instance's
    /// consuming loads with ([`mojito_mir::mir::destroy_lowering`]).
    pub(in crate::native) fn destroy_lowering(
        &self,
        element: &Ty,
        destructor: Option<&str>,
    ) -> mojito_mir::mir::DestroyLowering {
        self.with_instance_consume_judge(|judge| {
            mojito_mir::mir::destroy_lowering(judge, element, destructor)
        })
    }

    /// Whether a register of `ty` owns a value whose death a drop ends
    /// ([`mojito_mir::mir::owned_register`]), by the source declarations.
    pub(in crate::native) fn owned_register(&self, ty: &Ty) -> bool {
        mojito_mir::mir::owned_register(ty, &self.source.declarations)
    }

    /// The declaration of the template the instance `instance` is of.
    pub(in crate::native) fn member_declaration(
        &self,
        instance: &str,
    ) -> Option<&MirFunctionDeclaration> {
        self.template_declaration(instance)
    }

    /// The base bindings an instance's own declaration substitutes under,
    /// with the layout and application answers `materialize` gives it.
    pub(in crate::native) fn instance_bindings(&self, bindings: &Bindings) -> Bindings {
        Bindings {
            layout: self.layout_oracle(),
            applications: Some(Rc::clone(&self.applications)),
            ..bindings.clone()
        }
    }

    /// Bind the direct call of `callee` in the instance of `owner` begun
    /// ([`Self::begin`]) from what the call holds, and demand the instance
    /// it names, as `mono`'s `call` rewrite does: its receiver, its
    /// compile-time arguments, the arguments the checker solved, and the
    /// receiver a static call spells.
    ///
    /// A binding whose compile-time application blocks demands nothing
    /// ([`DirectBinding::Blocked`]); every other failure is the error
    /// `mono` raises.
    pub(in crate::native) fn bind_direct_call(
        &mut self,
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
        let closed = self.closing(|this| {
            let (target, bindings, arguments) = this.answering(owner, |this| {
                this.infer_call(
                    owner,
                    &callee,
                    facts.receiver.as_ref(),
                    &facts.param_args,
                    &facts.instantiated,
                    Some(&scope),
                    facts.spelled.as_ref(),
                )
            })?;
            let reduced = bindings.reduced;
            let instance = this.enqueue(&target, bindings, arguments)?;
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
    /// `comptime for` region, in the clone `iteration` binds, as `mono`
    /// names each region copy's call ([`Self::region_reference`]): the
    /// instance of a body of no parameters of its own, `reduced` when the
    /// call stops passing its unused arguments, or a generic body's
    /// generator under the copy, bound from `facts`
    /// ([`Self::bind_direct_call`]). `None` when `callee` is no such body
    /// or `iteration` leaves its region's binders open.
    pub(in crate::native) fn bind_region_call(
        &mut self,
        owner: &str,
        callee: &str,
        facts: &CallFacts,
        iteration: &Bindings,
    ) -> Result<Option<DirectBinding>, MonoError> {
        let named = self.closing(|this| {
            let mut target = SymbolRef::new(callee);
            let reduced = this.region_reference(owner, &mut target, true, iteration)?;
            Ok(reduced.map(|reduced| (target.to_string(), reduced)))
        })?;
        match named {
            Closed::Blocked(blocker) => Ok(Some(DirectBinding::Blocked(blocker))),
            Closed::Value(None) => Ok(None),
            Closed::Value(Some((generator, _)))
                if self.nested_generators.contains_key(&generator) =>
            {
                self.bind_direct_call(owner, &generator, facts).map(Some)
            }
            Closed::Value(Some((instance, reduced))) => Ok(Some(DirectBinding::Bound {
                target: callee.to_string(),
                instance,
                reduced,
            })),
        }
    }

    /// Bind the direct call of the nested body `callee` a `def(...)`
    /// bound's `__call__` on its inflated function type makes in `owner`,
    /// as `mono`'s `call` rewrite binds it: its leading solved arguments,
    /// over the view of its declared list its generator scope binds, apply
    /// its generator to the instance it is declared in
    /// ([`Self::apply_nested_generator`]), and the call binds that
    /// generator from the rest ([`Self::bind_direct_call`]).
    ///
    /// # Errors
    ///
    /// A callee binding fewer arguments than its enclosing binders, or a
    /// binding that fails, as `mono` raises them.
    pub(in crate::native) fn bind_nested_bound_call(
        &mut self,
        owner: &str,
        callee: &str,
        facts: &CallFacts,
    ) -> Result<DirectBinding, MonoError> {
        let applied = self.closing(|this| {
            let mut instantiated = facts.instantiated.clone();
            if let Some(declaration) = this.declarations.get(callee) {
                instantiated =
                    ParamDecl::argument_view_arguments(&declaration.param_decls, &instantiated);
            }
            let mut generator = SymbolRef::new(callee);
            this.apply_nested_generator(owner, &mut generator, &mut instantiated)?;
            Ok((generator.to_string(), instantiated))
        })?;
        match applied {
            Closed::Blocked(blocker) => Ok(DirectBinding::Blocked(blocker)),
            Closed::Value((generator, instantiated)) => self.bind_direct_call(
                owner,
                &generator,
                &CallFacts {
                    instantiated,
                    ..facts.clone()
                },
            ),
        }
    }

    /// Name the instances the function value `instruction` of `owner` names
    /// in the clone `iteration` binds, as `mono` names it: a body nested in
    /// a `comptime for` region under the copy's iteration
    /// ([`Self::region_reference`]), then a body nested in `owner` under
    /// its instance ([`Self::name_nested_value`]), then a generic
    /// function's value at its bracket's arguments
    /// ([`Self::name_function_value`]), then a concrete body or a closed
    /// constant's symbols ([`Self::name_reached_value`]). `reg_types` types
    /// its result. Answers the instruction renamed, each instance it now
    /// names, and the body a call through a closure's or a function
    /// constant's value calls: its symbol before the instance is named,
    /// which `mono`'s `callable_targets` reads before its walk names it.
    ///
    /// # Errors
    ///
    /// A binding that fails, as `mono` raises it.
    pub(in crate::native) fn name_value(
        &mut self,
        owner: &str,
        instruction: &MirInstr,
        reg_types: &HashMap<u32, Ty>,
        iteration: &Bindings,
    ) -> Result<Closed<NamedValue>, MonoError> {
        self.closing(|this| {
            let mut named = instruction.clone();
            if let MirInstr::MakeClosure {
                function: target, ..
            }
            | MirInstr::Const {
                k: Const::Function(target),
                ..
            } = &mut named
            {
                this.region_reference(owner, target, false, iteration)?;
            }
            this.name_nested_value(owner, reg_types, &mut named)?;
            this.name_function_value(owner, &mut named)?;
            let callable = match &named {
                MirInstr::MakeClosure { function, .. }
                | MirInstr::Const {
                    k: Const::Function(function),
                    ..
                } => Some(function.to_string()),
                _ => None,
            };
            this.name_reached_value(owner, &mut named)?;
            let mut symbols = Vec::new();
            match &mut named {
                MirInstr::MakeClosure { function, .. }
                | MirInstr::Const {
                    k: Const::Function(function),
                    ..
                } => symbols.push(function.to_string()),
                MirInstr::Const {
                    k: Const::Value(value),
                    ..
                }
                | MirInstr::GlobalConstant {
                    value: Const::Value(value),
                    ..
                } => value.visit_func_symbols_mut(&mut |target| {
                    symbols.push(target.symbol.to_string());
                    Ok::<_, MonoError>(())
                })?,
                _ => {}
            }
            symbols.retain(|symbol| this.instance_names.contains_key(symbol));
            Ok(NamedValue {
                instruction: named,
                instances: symbols,
                callable,
            })
        })
    }

    /// Bind the call in an instance of `owner` through a value naming the
    /// known body `callable`, whose function type declares `contract`, from
    /// its closed `facts` ([`Self::close_indirect_facts`]) and demand the
    /// instance it names, as `mono`'s `CallIndirect` rewrite does
    /// ([`Self::bind_known_callee`]); `receiver` types the receiver operand
    /// the callee binds.
    ///
    /// # Errors
    ///
    /// A binding that fails, as `mono` raises it.
    pub(in crate::native) fn bind_indirect_call(
        &mut self,
        owner: &str,
        callable: &str,
        contract: &[ParamDecl],
        facts: &CallFacts,
        receiver: &dyn Fn(DirectReceiver) -> Result<Option<CallReceiver>, MonoError>,
    ) -> Result<Closed<KnownCallee>, MonoError> {
        self.closing(|this| {
            this.bind_known_callee(
                owner,
                callable,
                contract,
                (&facts.param_args, &facts.instantiated),
                receiver,
            )
        })
    }

    /// Whether `name` is an instance's name.
    pub(in crate::native) fn names_instance(&self, name: &str) -> bool {
        self.instance_names.contains_key(name)
    }

    /// Bind the method call `site` in the instance of `owner` from its
    /// closed `facts` and demand the instance it names, as `mono`'s method
    /// call rewrite does ([`Self::resolve_method_call`]); `None` inside for
    /// a call `mono` leaves a method call, on a receiver of no nominal
    /// type or of a method with no body.
    ///
    /// # Errors
    ///
    /// A receiver whose struct records no witness for the requirement, or
    /// a binding that fails, as `mono` raises them.
    pub(in crate::native) fn bind_method_call(
        &mut self,
        owner: &str,
        site: MethodCallSite<'_>,
        facts: &CallFacts,
    ) -> Result<Closed<Option<ResolvedMethod>>, MonoError> {
        let Some(receiver) = facts.receiver.clone() else {
            return Ok(Closed::Value(None));
        };
        self.closing(|this| {
            let mut param_args = facts.param_args.clone();
            this.resolve_method_call(owner, &receiver, site, &mut param_args, &facts.instantiated)
        })
    }

    /// `ty` closed under the instance `bindings` stand for, as `mono`
    /// substitutes every type a body holds: each conformance it asks
    /// answered, then substituted.
    ///
    /// # Errors
    ///
    /// The substitution's failure.
    pub(in crate::native) fn close_type(
        &mut self,
        template: &str,
        ty: &Ty,
        bindings: &Bindings,
    ) -> Result<Closed<Ty>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        self.substituting(template, &bindings, |this| {
            close_ty(ty, &bindings, &|subject, trait_name| {
                this.subject_conforms(subject, trait_name, &bindings)
            })
        })
    }

    /// The parameter constant `value` of `template`, read at the type `ty`,
    /// closed under the instance `bindings` stand for, as `mono` answers
    /// it: `None` inside when the instance leaves it open. `ty` is closed
    /// first, as `mono` substitutes the register's type.
    ///
    /// # Errors
    ///
    /// The instance's failure: a rebind whose types disagree, a query
    /// with no answer.
    pub(in crate::native) fn close_constant(
        &mut self,
        template: &str,
        value: &ParamExpr,
        bindings: &Bindings,
        ty: Option<&Ty>,
    ) -> Result<Closed<Option<Const>>, MonoError> {
        // The type is the register's, which `mono`'s body substitution
        // closes, answering what it applies; the value is closed past it.
        let ty = match ty
            .map(|ty| self.close_type(template, ty, bindings))
            .transpose()?
        {
            Some(Closed::Blocked(blocker)) => return Ok(Closed::Blocked(blocker)),
            Some(Closed::Value(ty)) => Some(ty),
            None => None,
        };
        let bindings = self.instance_bindings(bindings);
        self.closing(|this| {
            this.answer_conformance_subjects(template, value, &bindings)?;
            this.judge_param_rebinds(template, value, &bindings)?;
            let value = this.applied(template, value, &bindings)?;
            this.param_constant(&value, &bindings, ty.as_ref())
        })
    }

    /// The declaration of the instance `name` of `template` from the
    /// template's `declaration` under `bindings`, as `mono` declares it.
    ///
    /// # Errors
    ///
    /// The substitution's failure.
    pub(in crate::native) fn close_declaration(
        &mut self,
        template: &str,
        declaration: &MirFunctionDeclaration,
        bindings: &Bindings,
        name: &str,
    ) -> Result<Closed<MirFunctionDeclaration>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        self.closing(|this| {
            this.function_instance_declaration(template, declaration.clone(), &bindings, name)
        })
    }

    /// The property `constant` of an op in `template`, closed under the
    /// instance `bindings` stand for, as `mono` closes an op's index,
    /// fast-math flags, ordering, scope, or intrinsic name.
    ///
    /// # Errors
    ///
    /// The instance's failure: a value it cannot compute.
    pub(in crate::native) fn close_attribute(
        &mut self,
        template: &str,
        constant: &Const,
        bindings: &Bindings,
    ) -> Result<Closed<Const>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        self.closing(|this| {
            let mut closed = constant.clone();
            this.close_property(template, &mut closed, &bindings)?;
            Ok(closed)
        })
    }

    /// The field or alternative index `index` of an op in the instance
    /// `bindings` stand for, as `mono` closes a `kgen.struct_gep`'s or a
    /// `pop.variant_bitcast`'s: `None` inside when the instance leaves it
    /// open.
    ///
    /// # Errors
    ///
    /// A compile-time application the index runs that fails.
    pub(in crate::native) fn close_index(
        &mut self,
        template: &str,
        index: &ParamExpr,
        bindings: &Bindings,
    ) -> Result<Closed<Option<usize>>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        self.substituting(template, &bindings, |_| {
            let mut closed = FieldIndex::Expr(index.clone());
            close_field_index(&mut closed, &bindings);
            Ok(match closed {
                FieldIndex::Known(index) => Some(index),
                FieldIndex::Expr(_) => None,
            })
        })
    }

    /// The alternative index `index` of a variant op in the instance
    /// `bindings` stand for, as `mono` closes a `variant.make`'s, a
    /// `variant.is`'s, or a `pop.variant_bitcast`'s: a
    /// `_get_type_index[T, *Ts]()` is `T`'s position in the bound pack.
    /// `None` inside when the instance leaves it open.
    ///
    /// # Errors
    ///
    /// A `T` the pack lacks, `constraint failed`, as `mono` fails it.
    pub(in crate::native) fn close_variant_index(
        &mut self,
        template: &str,
        index: &ParamExpr,
        bindings: &Bindings,
    ) -> Result<Closed<Option<usize>>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        self.substituting(template, &bindings, |_| {
            let mut closed = VariantIndex::Expr(index.clone());
            close_variant_index(&mut closed, &bindings)?;
            Ok(match closed {
                VariantIndex::Known(index) => Some(index),
                VariantIndex::Expr(_) => None,
            })
        })
    }

    /// Check the two-operand shuffle of `template`'s instance yielding a
    /// `dest`, of `value`'s width, gathering `lanes`, as `mono` checks it
    /// once the instance's types are concrete.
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
    /// at `index`, as `mono` checks it once the instance's types are
    /// concrete.
    pub(in crate::native) fn check_array_index(
        &self,
        template: &str,
        op: &str,
        array: Option<&Ty>,
        index: &mojito_mir::mir::Const,
    ) -> Result<(), MonoError> {
        gather::verify_array_index(op, array, index)
            .map_err(|message| self.instantiation_failure(template, message))
    }

    /// The lanes of a `pop.simd_shuffle`'s `mask` in `template`, closed
    /// under the instance `bindings` stand for, as `mono` closes a lane
    /// mask: `None` inside when the instance leaves it open.
    ///
    /// # Errors
    ///
    /// A mask that closes to no list of indices.
    pub(in crate::native) fn close_mask(
        &mut self,
        template: &str,
        mask: &ParamExpr,
        bindings: &Bindings,
    ) -> Result<Closed<Option<Vec<usize>>>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        let closed = self.substituting(template, &bindings, |_| {
            let mut closed = LaneMask::Attribute(mask.clone());
            close_lane_mask(&mut closed, &bindings);
            Ok(closed)
        })?;
        let closed = match closed {
            Closed::Value(closed) => closed,
            Closed::Blocked(blocker) => return Ok(Closed::Blocked(blocker)),
        };
        let lanes = match &closed {
            LaneMask::Known(lanes) => Some(lanes.clone()),
            LaneMask::Attribute(value) => value
                .as_constant()
                .map(gather::mask_lanes)
                .transpose()
                .map_err(|message| MonoError {
                kind: MonoErrorKind::Instantiation,
                ..self.error(Some(template), message)
            })?,
        };
        Ok(Closed::Value(lanes))
    }

    /// The run-time construction `mono` builds in place of the closed
    /// constant `k` of `template`'s instance, read into `dest` at the type
    /// `ty`: a reflected name list read at an `Array` is the list-literal
    /// initializer over its names ([`array_display_construction`]).
    /// `None` for a constant read as a constant.
    ///
    /// The construction's registers count from `first_register`, as `mono`
    /// mints them past the instance's own. Each call it makes is bound
    /// under `bindings` and its instance demanded, as `mono`'s call
    /// rewrite binds it ([`Self::bind_direct_call`]), with the constants
    /// the construction reads into its compile-time arguments; it keeps
    /// its template's callee, which the elaborator renames once its ops
    /// are imported, and the constants only those arguments read are
    /// erased ([`erase_dropped_argument_reads`]).
    ///
    /// # Errors
    ///
    /// A construction `mono` fails, or a call that does not bind.
    pub(in crate::native) fn construct_constant(
        &mut self,
        template: &str,
        (k, ty): (&Const, &Ty),
        bindings: &Bindings,
        (dest, first_register): (Reg, u32),
    ) -> Result<Option<Construction>, MonoError> {
        let Some(value) = constructed_parameter_constant(k, ty) else {
            return Ok(None);
        };
        let bindings = self.instance_bindings(bindings);
        let mut fragment = MirFunction {
            n_regs: first_register,
            reg_types: HashMap::from([(dest.0, ty.clone())]),
            ..MirFunction::default()
        };
        // A template with no slot is both forms, and the elaborator imports
        // only lowered ops, so its construction is lowered too.
        let lowered = self
            .functions
            .get(template)
            .is_some_and(MirFunction::is_lowered);
        let instrs = array_display_construction(
            dest,
            &value,
            ty,
            &mut FrameSlots {
                n_regs: &mut fragment.n_regs,
                reg_types: &mut fragment.reg_types,
                n_vars: &mut fragment.n_vars,
                var_names: &mut fragment.var_names,
                var_tys: &mut fragment.var_tys,
                lowered,
            },
            (self.construction_decls(), &bindings),
        )?;
        fragment.body.instrs = instrs
            .into_iter()
            .map(|instr| MirOp { instr, loc: None })
            .collect();
        let arguments = parameter_argument_regs(&mut fragment.body);
        let constants = std::mem::replace(
            &mut self.constant_values,
            function_constant_values(&fragment),
        );
        let bound = self.bind_construction_calls(template, fragment, &arguments);
        self.constant_values = constants;
        bound.map(Some)
    }

    /// The construction `mono` folds the initializer witness call `site`
    /// of `template`'s instance into once `bindings` close its type
    /// ([`mojito_mir::mir::construct_initializer`]), as a fragment whose
    /// body defines the call's result: a scalar's zero, the member call
    /// its conformance records, or a value copy, reading an addressed
    /// source first. `None` inside while the call stays open.
    ///
    /// The register types are the body's, as `mono` folds before it
    /// substitutes them, and a read takes `site.first_register`.
    ///
    /// # Errors
    ///
    /// A closed type that cannot be default-constructed.
    pub(in crate::native) fn construct_initializer(
        &mut self,
        template: &str,
        site: &InitializerSite<'_>,
        bindings: &Bindings,
    ) -> Result<Closed<Option<Box<MirFunction>>>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        let (dest, dest_ty) = &site.dest;
        let args: Vec<Reg> = site.args.iter().map(|(reg, _)| *reg).collect();
        self.substituting(template, &bindings, |this| {
            let mut fragment = MirFunction {
                n_regs: site.first_register,
                reg_types: site
                    .args
                    .iter()
                    .map(|(reg, ty)| (reg.0, ty.clone()))
                    .chain([(dest.0, dest_ty.clone())])
                    .collect(),
                ..MirFunction::default()
            };
            let built = mojito_mir::mir::construct_initializer(
                *dest,
                site.witness,
                &args,
                &bindings,
                &this.source.declarations,
                &mut mojito_mir::mir::RegisterTable {
                    n_regs: &mut fragment.n_regs,
                    reg_types: &mut fragment.reg_types,
                    lowered: true,
                },
            )?;
            Ok(built.map(|instrs| {
                fragment.body.instrs = instrs
                    .into_iter()
                    .map(|instr| MirOp { instr, loc: None })
                    .collect();
                Box::new(fragment)
            }))
        })
    }

    /// The ops `mono` writes in place of each destroy of `sites`, in the
    /// MIR order of an instance of `owner`, that it destroys by its parts
    /// ([`mojito_mir::mir::destroy_storage_by_parts`]), each part's
    /// destructor demanded; `None` for a site one of whose parts names
    /// nothing, which `mono` leaves in place.
    ///
    /// The registers count from `first_register` in `mono`'s order: every
    /// site's expansion, then every part's destroy lowered
    /// (`lower_instance_consumes`).
    ///
    /// # Errors
    ///
    /// A destructor's binding failure, as `mono` raises it.
    pub(in crate::native) fn destroy_storage_by_parts(
        &mut self,
        owner: &str,
        sites: &[StorageDestroy],
        first_register: u32,
    ) -> Result<Closed<Vec<Option<ByParts>>>, MonoError> {
        let fragments = match self
            .closing(|this| this.expand_storage_destroys(owner, sites, first_register))?
        {
            Closed::Value(fragments) => fragments,
            Closed::Blocked(blocker) => return Ok(Closed::Blocked(blocker)),
        };
        Ok(Closed::Value(
            fragments
                .into_iter()
                .map(|fragment| fragment.map(|fragment| self.by_parts(fragment)))
                .collect(),
        ))
    }

    /// The ops `mono` writes in place of each copy of `sites`, in the MIR
    /// order of an instance of `owner`
    /// ([`mojito_mir::mir::copy_storage_by_parts`]), each alternative's
    /// copy constructor demanded and named by its `variant.copy`; `None`
    /// for a site one of whose alternatives names nothing, which `mono`
    /// leaves in place. Each fragment defines the site's `dest`, and its
    /// registers count from `first_register` in `mono`'s order.
    ///
    /// # Errors
    ///
    /// A copy constructor's binding failure, as `mono` raises it.
    pub(in crate::native) fn copy_storage_by_parts(
        &mut self,
        owner: &str,
        sites: &[StorageCopy],
        first_register: u32,
    ) -> Result<Closed<Vec<Option<ByParts>>>, MonoError> {
        let fragments =
            match self.closing(|this| this.expand_storage_copies(owner, sites, first_register))? {
                Closed::Value(fragments) => fragments,
                Closed::Blocked(blocker) => return Ok(Closed::Blocked(blocker)),
            };
        Ok(Closed::Value(
            fragments
                .into_iter()
                .map(|fragment| fragment.map(|fragment| self.by_parts(fragment)))
                .collect(),
        ))
    }

    /// The failure of an initializer witness call of `witness` that
    /// `template`'s instance left unfolded, as `mono` fails it.
    pub(in crate::native) fn unconstructed(template: &str, witness: &MirWitness) -> MonoError {
        MonoError {
            function: Some(template.to_string()),
            ..unconstructed_error(witness)
        }
    }

    /// Check the call of the closed LLVM intrinsic `intrinsic` in
    /// `template`'s instance, with its result and operand types when they
    /// export, as `mono` checks one.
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
    /// `cond`, under the instance `bindings` stand for, as `mono` decides
    /// it: `Value(())` when it holds.
    ///
    /// # Errors
    ///
    /// A failed assertion, `constraint failed: MESSAGE`, as `mono` reports
    /// it, with `message` closed; a condition the instance does not decide.
    pub(in crate::native) fn decide_assertion(
        &mut self,
        template: &str,
        cond: &Const,
        message: Option<&Const>,
        bindings: &Bindings,
    ) -> Result<Closed<()>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        let holds = self.closing(|this| {
            if this.decide_comptime_test(template, cond, &bindings)? {
                return Ok(None);
            }
            let message = match message {
                Some(Const::Param(expression)) => {
                    this.assertion_message(template, expression, &bindings)?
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
    /// `conds` that the instance `bindings` stand for takes, as `mono`
    /// decides it ([`Specializer::decide_comptime_op`]): the first whose
    /// condition holds, `None` for the `else`. A condition past the one
    /// that holds is never decided.
    ///
    /// # Errors
    ///
    /// A condition the instance does not decide.
    pub(in crate::native) fn decide_comptime_if(
        &mut self,
        template: &str,
        conds: &[Const],
        bindings: &Bindings,
    ) -> Result<Closed<Option<usize>>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        self.closing(|this| {
            for (arm, cond) in conds.iter().enumerate() {
                if this.decide_comptime_test(template, cond, &bindings)? {
                    return Ok(Some(arm));
                }
            }
            Ok(None)
        })
    }

    /// The iterators the `comptime for` of `template` binding `binder` over
    /// `source` steps to under the instance `bindings` stand for, as
    /// `mono`'s unroll steps them ([`Specializer::trip_elements`]): each
    /// iterator its `has_next` test accepts, then the exhausted one.
    ///
    /// A trip a blocker stops gives back the unroll fuel it spent, so the
    /// trip stepped again once the blocker is answered spends what `mono`'s
    /// one trip spends; the applications it ran stay answered.
    ///
    /// # Errors
    ///
    /// A header the instance does not decide, a `has_next` that is no
    /// `Bool`, or an unroll past the compile-time fuel.
    pub(in crate::native) fn comptime_for_iterators(
        &mut self,
        template: &str,
        binder: &ParamRef,
        source: &ComptimeSequence,
        bindings: &Bindings,
    ) -> Result<Closed<Vec<CtValue>>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        let spent = self.unroll_spent;
        let iterators =
            self.closing(|this| this.trip_elements(template, binder, source, &bindings))?;
        if matches!(iterators, Closed::Blocked(_)) {
            self.fuel += self.unroll_spent - spent;
            self.unroll_spent = spent;
        }
        Ok(iterators)
    }

    /// `bindings` with the `comptime for` binder `binder` bound to one
    /// iteration's `iterator`, as `mono` binds each clone of the body.
    pub(in crate::native) fn iteration_bindings(
        bindings: &Bindings,
        binder: &ParamRef,
        iterator: CtValue,
    ) -> Bindings {
        let mut iteration = bindings.clone();
        iteration.bind_constant(binder.clone(), iterator);
        iteration
    }

    /// Run the element application `element` of the `comptime for` of
    /// `template` under one iteration's bindings, as `mono` answers it
    /// before a clone that takes the suite reads it
    /// ([`Specializer::answer_element`]).
    ///
    /// # Errors
    ///
    /// The application's failure.
    pub(in crate::native) fn answer_comptime_for_element(
        &mut self,
        template: &str,
        element: &ParamExpr,
        iteration: &Bindings,
    ) -> Result<Closed<()>, MonoError> {
        let iteration = self.instance_bindings(iteration);
        self.closing(|this| this.answer_element(template, element, &iteration))
    }

    /// Whether `mono` builds the closed constant `k`, read at the type
    /// `ty`, at run time ([`Self::construct_constant`]).
    pub(in crate::native) fn constructs_constant(k: &Const, ty: &Ty) -> bool {
        constructed_parameter_constant(k, ty).is_some()
    }

    /// The facts of a direct call of `callee` in `template` closed under
    /// the instance `bindings` stand for, as `mono` closes a call before
    /// binding it: each argument binding a parameter `callee` removed that
    /// has no value erased, each type substituted, each solved argument and
    /// each compile-time argument closed, its conformance queries answered.
    ///
    /// # Errors
    ///
    /// The substitution's failure.
    pub(in crate::native) fn close_call_facts(
        &mut self,
        template: &str,
        callee: &str,
        mut facts: CallFacts,
        bindings: &Bindings,
    ) -> Result<Closed<CallFacts>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        if let Some(declaration) = self.declarations.get(callee) {
            self.erase_valueless_call_arguments(
                callee,
                &declaration.param_decls,
                &mut facts.instantiated,
                facts.spelled.as_mut(),
                &bindings,
            );
        }
        self.close_erased_facts(template, &facts, &bindings)
    }

    /// The facts of a call through a function value in `template` closed
    /// under the instance `bindings` stand for, as `mono` closes them
    /// before binding: as [`Self::close_call_facts`] closes a direct call's,
    /// but erasing no argument, since `mono` erases none of an indirect
    /// call's.
    ///
    /// # Errors
    ///
    /// The substitution's failure.
    pub(in crate::native) fn close_indirect_facts(
        &mut self,
        template: &str,
        facts: &CallFacts,
        bindings: &Bindings,
    ) -> Result<Closed<CallFacts>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        self.close_erased_facts(template, facts, &bindings)
    }

    /// The facts of the method call `site` in `template` closed under the
    /// instance `bindings` stand for, as [`Self::close_call_facts`] closes a
    /// direct call's, except that the arguments erased are those binding a
    /// parameter the symbol the call resolved removed, by the parameters
    /// the call declares, as `mono` erases a method call's.
    ///
    /// # Errors
    ///
    /// The substitution's failure.
    pub(in crate::native) fn close_method_facts(
        &mut self,
        template: &str,
        site: MethodCallSite<'_>,
        mut facts: CallFacts,
        bindings: &Bindings,
    ) -> Result<Closed<CallFacts>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        if let Some(target) = site.resolved {
            self.erase_valueless_call_arguments(
                target,
                site.param_decls,
                &mut facts.instantiated,
                None,
                &bindings,
            );
        }
        self.close_erased_facts(template, &facts, &bindings)
    }

    /// The blocker the member at `index` of the fragment of the application
    /// of `application` raises in the elaborator's run: a pending instance
    /// it has not built, and one it refused. `None` in `mono`'s own run, and
    /// for a member the fragment can hold.
    pub(super) fn closure_blocker(&self, application: &str, index: usize) -> Option<Blocker> {
        if self.builder != Builder::Elaborator {
            return None;
        }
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

    /// `close`, as a substitution of `mono`'s body pass runs it: until no
    /// compile-time application it met is left unanswered, each demanded
    /// under `template`'s instance `bindings` and `close` run again
    /// ([`Self::answer_pending`]), as `materialize` substitutes a body
    /// again; or until the elaborator must answer a blocker first
    /// ([`Self::closing`]).
    ///
    /// # Errors
    ///
    /// `close`'s failure, or a demanded application's.
    fn substituting<T>(
        &mut self,
        template: &str,
        bindings: &Bindings,
        close: impl FnMut(&mut Self) -> Result<T, MonoError>,
    ) -> Result<Closed<T>, MonoError> {
        self.closing_answering(Some((template, bindings)), close)
    }

    /// `close`, as `mono`'s code past its body's substitution runs it: an
    /// application a substitution in it meets with no value is left, as
    /// `mono` leaves it, unless the code answers it itself (`answering`).
    /// A blocker its demands met ([`Closed::Blocked`]) drops what `close`
    /// made, a wrong value a caller made of the blocked demand's failure
    /// among it, for the elaborator to answer first.
    ///
    /// # Errors
    ///
    /// `close`'s failure.
    fn closing<T>(
        &mut self,
        close: impl FnMut(&mut Self) -> Result<T, MonoError>,
    ) -> Result<Closed<T>, MonoError> {
        self.closing_answering(None, close)
    }

    /// [`Self::substituting`] when `answer` names the template and the
    /// bindings to demand what is left under, [`Self::closing`] otherwise.
    fn closing_answering<T>(
        &mut self,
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
            let answered = self.answer_pending(template, bindings);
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

/// `ty` with each conformance it asks answered by `conforms`, then
/// substituted by `bindings`, as `mono`'s substitution closes a type.
fn close_ty(ty: &Ty, bindings: &Bindings, conforms: &ConformsAnswer<'_>) -> Result<Ty, MonoError> {
    substitute_ty(&answer_type_conformances(ty, conforms)?, bindings)
}

impl Specializer<'_> {
    /// The facts of a call whose valueless removed arguments are erased,
    /// closed under the instance `bindings` stand for
    /// ([`Self::close_call_facts`]): each type substituted, each solved
    /// argument and each compile-time argument closed, its conformance
    /// queries answered.
    fn close_erased_facts(
        &mut self,
        template: &str,
        facts: &CallFacts,
        bindings: &Bindings,
    ) -> Result<Closed<CallFacts>, MonoError> {
        let bindings = bindings.clone();
        let substituted = self.substituting(template, &bindings, |this| {
            let conforms = |subject: &ParamExpr, trait_name: &str| {
                this.subject_conforms(subject, trait_name, &bindings)
            };
            let receiver = facts
                .receiver
                .clone()
                .map(|receiver| {
                    close_ty(&receiver.ty, &bindings, &conforms)
                        .map(|ty| CallReceiver { ty, ..receiver })
                })
                .transpose()?;
            let spelled = facts
                .spelled
                .as_ref()
                .map(|ty| close_ty(ty, &bindings, &conforms))
                .transpose()?;
            let instantiated = facts
                .instantiated
                .iter()
                .map(|argument| {
                    substitute_arg(&answer_arg_conformances(argument, &conforms)?, &bindings)
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok((receiver, spelled, instantiated))
        })?;
        let (receiver, spelled, instantiated) = match substituted {
            Closed::Value(substituted) => substituted,
            Closed::Blocked(blocker) => return Ok(Closed::Blocked(blocker)),
        };
        // A call's compile-time arguments are closed past the body's
        // substitution, as `answer_param_constants` closes them.
        self.closing(|this| {
            let mut param_args = facts.param_args.clone();
            for argument in &mut param_args {
                if let Some(expr) = &argument.expr {
                    let expr = ParamContext::detached()
                        .answer_conformances(expr, &mut |subject, trait_name| {
                            this.subject_conforms(subject, trait_name, &bindings)
                        })
                        .unwrap_or_else(|_| expr.clone());
                    argument.expr = Some(match symbolic::closed_argument(&expr, &bindings) {
                        Ok(closed) if symbolic::is_closed_residual(&closed) => closed,
                        _ => this.applied(template, &expr, &bindings)?,
                    });
                }
            }
            Ok(CallFacts {
                receiver: receiver.clone(),
                param_args,
                instantiated: instantiated.clone(),
                spelled: spelled.clone(),
            })
        })
    }

    /// Bind each call the construction `fragment` makes in `template`'s
    /// instance, as `mono`'s call rewrite binds a direct call, each call
    /// keeping its template callee and losing its compile-time arguments,
    /// then erase the constants only the registers `arguments` read: the
    /// construction built, or the first call that binds as no call the
    /// elaborator makes.
    /// `fragment`, a destroy by its parts, with each call naming its
    /// destructor instance's template, as a body's import signs it, and
    /// the instances in walk order.
    fn by_parts(&self, mut fragment: Box<MirFunction>) -> ByParts {
        fn retarget(block: &mut MirBlock, this: &Specializer<'_>, members: &mut Vec<String>) {
            for op in &mut block.instrs {
                let member = match &mut op.instr {
                    MirInstr::Call { func, .. } => Some(&mut func.0),
                    MirInstr::VariantCopy {
                        constructor: Some(constructor),
                        ..
                    } => Some(constructor),
                    _ => None,
                };
                if let Some(member) = member {
                    let template = this.instance_template(member.as_str()).to_string();
                    members.push(std::mem::replace(member, SymbolRef::new(template)).to_string());
                }
                for region in mojito_mir::mir::instruction_regions_mut(&mut op.instr) {
                    retarget(region, this, members);
                }
            }
        }
        let mut members = Vec::new();
        retarget(&mut fragment.body, self, &mut members);
        ByParts { fragment, members }
    }

    fn bind_construction_calls(
        &mut self,
        template: &str,
        mut fragment: MirFunction,
        arguments: &HashSet<u32>,
    ) -> Result<Construction, MonoError> {
        let mut body = std::mem::take(&mut fragment.body);
        let mut callees = Vec::new();
        let mut blocked = None;
        for op in &mut body.instrs {
            let MirInstr::Call {
                dest,
                func,
                args,
                param_arg_regs,
                receiver: spelled,
                instantiated_args,
                result,
                spread,
                ..
            } = &mut op.instr
            else {
                continue;
            };
            if !self.functions.contains_key(func.0.as_str()) {
                callees.push(None);
                continue;
            }
            let out = result.unwrap_or(*dest);
            let receiver =
                match self.direct_receiver(&func.0, fragment.reg_types.contains_key(&out.0)) {
                    Some(DirectReceiver::Out) => Some(out),
                    Some(DirectReceiver::FirstArgument) => args.first().copied(),
                    None => None,
                };
            let facts = CallFacts {
                receiver: CallReceiver::of(&fragment, receiver, out, template)?,
                param_args: std::mem::take(param_arg_regs),
                instantiated: std::mem::take(instantiated_args),
                spelled: spelled.take(),
            };
            match self.bind_direct_call(template, &func.0, &facts)? {
                DirectBinding::Bound {
                    target,
                    instance,
                    reduced,
                } => {
                    if reduced {
                        self.drop_removed_call_arguments(
                            &target,
                            mojito_mir::mir::CallOperands { args, spread },
                        );
                    }
                    callees.push(Some(instance));
                }
                DirectBinding::Blocked(blocker) => {
                    blocked = Some(blocker);
                    break;
                }
            }
        }
        fragment.body = body;
        if let Some(blocker) = blocked {
            return Ok(Construction::Blocked(blocker));
        }
        erase_dropped_argument_reads(&mut fragment, arguments);
        Ok(Construction::Built {
            fragment: Box::new(fragment),
            callees,
        })
    }
}
