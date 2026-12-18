//! What the elaborator over `kgen.generator` ops (`native::elaborate`)
//! asks of the specializer beside its worklist: an instance begun and
//! settled outside [`Specializer::materialize`], each parameter use of a
//! cloned body closed under the instance, and a direct call bound and its
//! instance demanded from the facts a `kgen.call` holds.
//!
//! Each use is closed by the code `mono` closes it with, as upstream's
//! elaborator has one evaluator (`IREvaluator::concretizeParameterExpr`)
//! for every op it processes. Nothing is run: a closing that would run a
//! compile-time application holds it instead ([`Closed::Application`]).

use super::gather;
use super::specializer::{
    application_text, declared_operator_receiver, erase_dropped_argument_reads,
    parameter_argument_regs,
};
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_types::types::{FieldIndex, LaneMask, VariantIndex};

/// What binding a direct call came to ([`Specializer::bind_direct_call`]).
pub(in crate::native) enum DirectBinding {
    /// The call names the instance `instance`, demanded; `reduced` when it
    /// is of the generator without the callee's unused arguments, whose
    /// call drops the arguments that bound them.
    Bound { instance: String, reduced: bool },
    /// Binding met a compile-time application nothing has run yet, which
    /// only `mono` answers today: no instance is demanded.
    Application,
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
    /// Its call of `callee` binds as no call the elaborator makes
    /// ([`DirectBinding`]).
    Unbound {
        callee: String,
        binding: DirectBinding,
    },
}

/// A use closed under an instance, or the compile-time application only
/// running answers, which the closing held.
pub(in crate::native) enum Closed<T> {
    Value(T),
    /// The application, as text.
    Application(String),
}

/// What a direct call holds for its binding, closed under the instance
/// it is bound in ([`Specializer::close_call_facts`]).
pub(in crate::native) struct CallFacts {
    pub(in crate::native) receiver: Option<CallReceiver>,
    /// Its compile-time arguments.
    pub(in crate::native) param_args: Vec<mojito_mir::mir::MirParamArg>,
    /// The arguments the checker solved.
    pub(in crate::native) instantiated: Vec<TyArg>,
    /// Its spelled receiver.
    pub(in crate::native) spelled: Option<Ty>,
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

    /// Whether the generator `callee` removed an unused argument, whose
    /// operand `mono` drops from each direct call of it.
    pub(in crate::native) fn removes_arguments(&self, callee: &str) -> bool {
        self.functions
            .get(callee)
            .is_some_and(|function| !function.removed_args.is_empty())
    }

    /// The source declaration of `name`, the program's or its package's.
    pub(in crate::native) fn declaration(&self, name: &str) -> Option<&MirFunctionDeclaration> {
        self.declarations.get(name)
    }

    /// Record `declaration`, the instance `name`'s of `owner`, and declare
    /// each struct instance its signature and `types`, the types its body
    /// holds, reach ([`Self::discover_struct_types`]), as `mono` declares a
    /// materialized instance and discovers its structs.
    ///
    /// # Errors
    ///
    /// A struct instance whose layout fails, as `mono` fails it.
    pub(in crate::native) fn declare_instance(
        &mut self,
        owner: &str,
        name: &str,
        declaration: Option<MirFunctionDeclaration>,
        types: Vec<Ty>,
    ) -> Result<(), MonoError> {
        if let Some(declaration) = declaration {
            self.output_decl_positions
                .insert(name.to_string(), self.output_function_decls.len());
            self.output_function_decls.push(declaration);
        }
        let signature = self.instance_signature(name);
        let mut seeds: Vec<Ty> = (0..signature.slot_count())
            .filter_map(|slot| signature.param_ty_with(slot, |_| None))
            .chain(signature.declaration().map(|_| signature.ret_ty()))
            .chain(signature.error_ty().cloned())
            .collect();
        seeds.extend(types);
        self.discover_struct_types(owner, seeds)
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
    ) -> Result<Option<String>, MonoError> {
        self.lifecycle_instance(owner, ty, member)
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
    /// A binding that meets a compile-time application nothing has run
    /// yet demands nothing ([`DirectBinding::Application`]); every other
    /// failure is the error `mono` raises.
    pub(in crate::native) fn bind_direct_call(
        &mut self,
        owner: &str,
        callee: &str,
        facts: &CallFacts,
    ) -> Result<DirectBinding, MonoError> {
        let enclosing = self.enclosing.clone();
        let (inferred, held) = self.holding_applications(|this| {
            this.infer_call(
                owner,
                callee,
                facts.receiver.as_ref(),
                &facts.param_args,
                &facts.instantiated,
                Some(&enclosing),
                facts.spelled.as_ref(),
            )
        });
        if held.is_some() {
            return Ok(DirectBinding::Application);
        }
        let (target, bindings, arguments) = inferred?;
        let reduced = bindings.reduced;
        let instance = self.enqueue(&target, bindings, arguments)?;
        Ok(DirectBinding::Bound { instance, reduced })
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
        ty: &Ty,
        bindings: &Bindings,
    ) -> Result<Closed<Ty>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        let (closed, held) = self.holding_applications(|this| {
            close_ty(ty, &bindings, &|subject, trait_name| {
                this.subject_conforms(subject, trait_name, &bindings)
            })
        });
        held.map_or_else(
            || closed.map(Closed::Value),
            |held| Ok(Closed::Application(held)),
        )
    }

    /// The parameter constant `value` of `template`, read at the type `ty`,
    /// closed under the instance `bindings` stand for, as `mono` answers
    /// it: `None` inside when the instance leaves it open.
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
        let bindings = self.instance_bindings(bindings);
        let (constant, held) = self.holding_applications(|this| {
            this.answer_conformance_subjects(template, value, &bindings)?;
            this.judge_param_rebinds(template, value, &bindings)?;
            let value = this.applied(template, value, &bindings)?;
            this.param_constant(&value, &bindings, ty)
        });
        held.map_or_else(
            || constant.map(Closed::Value),
            |held| Ok(Closed::Application(held)),
        )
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
        declaration: MirFunctionDeclaration,
        bindings: &Bindings,
        name: &str,
    ) -> Result<Closed<MirFunctionDeclaration>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        let (closed, held) = self.holding_applications(|this| {
            this.function_instance_declaration(template, declaration, &bindings, name)
        });
        held.map_or_else(
            || closed.map(Closed::Value),
            |held| Ok(Closed::Application(held)),
        )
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
        mut constant: Const,
        bindings: &Bindings,
    ) -> Result<Closed<Const>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        let (closed, held) = self
            .holding_applications(|this| this.close_property(template, &mut constant, &bindings));
        held.map_or_else(
            || closed.map(|()| Closed::Value(constant)),
            |held| Ok(Closed::Application(held)),
        )
    }

    /// The field or alternative index `index` of an op in the instance
    /// `bindings` stand for, as `mono` closes a `kgen.struct_gep`'s or a
    /// `pop.variant_bitcast`'s: `None` inside when the instance leaves it
    /// open.
    pub(in crate::native) fn close_index(
        &mut self,
        index: &ParamExpr,
        bindings: &Bindings,
    ) -> Closed<Option<usize>> {
        let bindings = self.instance_bindings(bindings);
        let mut closed = FieldIndex::Expr(index.clone());
        let ((), held) = self.holding_applications(|_| close_field_index(&mut closed, &bindings));
        match (held, closed) {
            (Some(held), _) => Closed::Application(held),
            (None, FieldIndex::Known(index)) => Closed::Value(Some(index)),
            (None, FieldIndex::Expr(_)) => Closed::Value(None),
        }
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
        index: &ParamExpr,
        bindings: &Bindings,
    ) -> Result<Closed<Option<usize>>, MonoError> {
        let bindings = self.instance_bindings(bindings);
        let mut closed = VariantIndex::Expr(index.clone());
        let (result, held) =
            self.holding_applications(|_| close_variant_index(&mut closed, &bindings));
        if let Some(held) = held {
            return Ok(Closed::Application(held));
        }
        result?;
        Ok(Closed::Value(match closed {
            VariantIndex::Known(index) => Some(index),
            VariantIndex::Expr(_) => None,
        }))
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
        let mut closed = LaneMask::Attribute(mask.clone());
        let ((), held) = self.holding_applications(|_| close_lane_mask(&mut closed, &bindings));
        if let Some(held) = held {
            return Ok(Closed::Application(held));
        }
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
        let lowered = self
            .functions
            .get(template)
            .is_some_and(MirFunction::is_lowered_only);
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
        let (holds, held) = self.holding_applications(|this| {
            if this.decide_comptime_test(template, cond, &bindings)? {
                return Ok::<_, MonoError>(None);
            }
            let message = match message {
                Some(Const::Param(expression)) => {
                    this.assertion_message(template, expression, &bindings)?
                }
                Some(Const::Str(message)) => message.clone(),
                _ => String::new(),
            };
            Ok(Some(message))
        });
        if let Some(held) = held {
            return Ok(Closed::Application(held));
        }
        match holds? {
            None => Ok(Closed::Value(())),
            Some(message) => Err(MonoError {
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
        let (taken, held) = self.holding_applications(|this| {
            for (arm, cond) in conds.iter().enumerate() {
                if this.decide_comptime_test(template, cond, &bindings)? {
                    return Ok::<_, MonoError>(Some(arm));
                }
            }
            Ok(None)
        });
        match held {
            Some(held) => Ok(Closed::Application(held)),
            None => taken.map(Closed::Value),
        }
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
        let (closed, held) = self.holding_applications(|this| {
            let conforms = |subject: &ParamExpr, trait_name: &str| {
                this.subject_conforms(subject, trait_name, &bindings)
            };
            let receiver = facts
                .receiver
                .map(|receiver| {
                    close_ty(&receiver.ty, &bindings, &conforms)
                        .map(|ty| CallReceiver { ty, ..receiver })
                })
                .transpose()?;
            let spelled = facts
                .spelled
                .map(|ty| close_ty(&ty, &bindings, &conforms))
                .transpose()?;
            let instantiated = facts
                .instantiated
                .iter()
                .map(|argument| {
                    substitute_arg(&answer_arg_conformances(argument, &conforms)?, &bindings)
                })
                .collect::<Result<Vec<_>, _>>()?;
            let mut param_args = facts.param_args;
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
                receiver,
                param_args,
                instantiated,
                spelled,
            })
        });
        held.map_or_else(
            || closed.map(Closed::Value),
            |held| Ok(Closed::Application(held)),
        )
    }

    /// `close` with compile-time applications held: each one `close` would
    /// run fails it instead, and so does a substitution meeting one
    /// nothing has run. Answers what `close` made, and the first
    /// application it met.
    fn holding_applications<T>(
        &mut self,
        close: impl FnOnce(&mut Self) -> T,
    ) -> (T, Option<String>) {
        let outer_pending = std::mem::take(&mut *self.applications.pending.borrow_mut());
        let outer_holding = std::mem::replace(&mut self.holding, Hold::Holds);
        let closed = close(self);
        let mut held = match std::mem::replace(&mut self.holding, outer_holding) {
            Hold::Held(held) => Some(held),
            Hold::Runs | Hold::Holds => None,
        };
        let pending =
            std::mem::replace(&mut *self.applications.pending.borrow_mut(), outer_pending);
        if held.is_none()
            && let Some((function, args)) = pending.first()
        {
            held = Some(application_text(function, args));
        }
        (closed, held)
    }
}

/// `ty` with each conformance it asks answered by `conforms`, then
/// substituted by `bindings`, as `mono`'s substitution closes a type.
fn close_ty(ty: &Ty, bindings: &Bindings, conforms: &ConformsAnswer<'_>) -> Result<Ty, MonoError> {
    substitute_ty(&answer_type_conformances(ty, conforms)?, bindings)
}

impl Specializer<'_> {
    /// Bind each call the construction `fragment` makes in `template`'s
    /// instance, as `mono`'s call rewrite binds a direct call, each call
    /// keeping its template callee and losing its compile-time arguments,
    /// then erase the constants only the registers `arguments` read: the
    /// construction built, or the first call that binds as no call the
    /// elaborator makes.
    fn bind_construction_calls(
        &mut self,
        template: &str,
        mut fragment: MirFunction,
        arguments: &HashSet<u32>,
    ) -> Result<Construction, MonoError> {
        let mut body = std::mem::take(&mut fragment.body);
        let mut callees = Vec::new();
        let mut unbound = None;
        for op in &mut body.instrs {
            let MirInstr::Call {
                dest,
                func,
                args,
                param_arg_regs,
                receiver: spelled,
                instantiated_args,
                result,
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
                    instance,
                    reduced: false,
                } => callees.push(Some(instance)),
                binding => {
                    unbound = Some((func.0.to_string(), binding));
                    break;
                }
            }
        }
        fragment.body = body;
        if let Some((callee, binding)) = unbound {
            return Ok(Construction::Unbound { callee, binding });
        }
        erase_dropped_argument_reads(&mut fragment, arguments);
        Ok(Construction::Built {
            fragment: Box::new(fragment),
            callees,
        })
    }
}
