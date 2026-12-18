//! What the elaborator over `kgen.generator` ops (`native::elaborate`)
//! asks of the specializer beside its worklist: an instance begun and
//! settled outside [`Specializer::materialize`], whether it binds a
//! parameter, and a direct call bound and its instance demanded from the
//! facts a `kgen.call` holds.

use super::specializer::declared_operator_receiver;
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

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
    /// instances they demand are its references.
    pub(in crate::native) fn begin(&mut self, key: &InstanceKey, bindings: &Bindings) {
        let index = self.instance_index[key];
        self.states[index] = InstanceState::Active;
        self.reference_frames.push(Vec::new());
        self.enclosing.clone_from(bindings);
        self.constant_values.clear();
        self.callable_targets.clear();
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

    /// Whether the instance `key`, demanded under `bindings`, binds a
    /// parameter or removes one: one whose name spells arguments, an owner,
    /// or the generator without its unused arguments, or whose bindings
    /// bind a binder or a receiver.
    pub(in crate::native) fn binds_parameters(
        &self,
        key: &InstanceKey,
        bindings: &Bindings,
    ) -> bool {
        !key.arguments.is_empty()
            || key.owner.is_some()
            || key.reduced
            || !bindings.types.is_empty()
            || !bindings.values.is_empty()
            || bindings.self_instance.is_some()
            || !self.removed_params(&key.template, key.reduced).is_empty()
            || self.instance_name(key) != key.template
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

    /// `ty` as the instance `bindings` stand for substitutes it, as `mono`
    /// substitutes every type a body holds.
    pub(in crate::native) fn substituted_type(
        &self,
        ty: &Ty,
        bindings: &Bindings,
    ) -> Result<Ty, MonoError> {
        substitute_ty(ty, &self.instance_bindings(bindings))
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
        receiver: Option<&CallReceiver>,
        param_args: &[mojito_mir::mir::MirParamArg],
        instantiated: &[TyArg],
        static_receiver: Option<&Ty>,
    ) -> Result<DirectBinding, MonoError> {
        let outer = std::mem::take(&mut *self.applications.pending.borrow_mut());
        let inferred = self.infer_call(
            owner,
            callee,
            receiver,
            param_args,
            instantiated,
            Some(&self.enclosing),
            static_receiver,
        );
        let pending = {
            let mut pending = self.applications.pending.borrow_mut();
            let met = !pending.is_empty();
            *pending = outer;
            met
        };
        if pending {
            return Ok(DirectBinding::Application);
        }
        let (target, bindings, arguments) = inferred?;
        let reduced = bindings.reduced;
        let instance = self.enqueue(&target, bindings, arguments)?;
        Ok(DirectBinding::Bound { instance, reduced })
    }
}
