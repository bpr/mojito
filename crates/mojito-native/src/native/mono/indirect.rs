//! The binding of a call through a function value the elaborator over the
//! dialects asks of the shared specializer: a call through a value naming a
//! known body is that body's direct call, its instance demanded, as upstream
//! emits a call through a compile-time callee as the callee's `kgen.call`
//! (`UncheckedCallEmission.cpp:2038`) and its elaborator concretizes the
//! callee (`processCallOp`, `Elaborator.cpp:913`); any other stays indirect,
//! as upstream's `CallIndirectOp` through a dynamic value (`:2077`).
//!
//! Mojito spells both calls as `kgen.call_indirect` and devirtualizes the
//! first where upstream never makes it indirect (R3327).

use mojito_ast::ast::ArgConvention;
use mojito_dialect::mangling::contract_target;
use mojito_dialect::mojito::slot::referent;
use mojito_dialect::pliron::r#type::TypeHandle;

#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;

/// What a call through a value naming a known body binds to
/// ([`Specializer::bind_known_callee`]).
pub(in crate::native) enum KnownCallee {
    /// The instance `instance` of `template` the call binds, demanded;
    /// `reduced` when it is of the generator without the callee's unused
    /// arguments, whose call drops the arguments that bound them.
    Bound {
        template: String,
        instance: String,
        reduced: bool,
    },
    /// The value already names its instance: the call is its direct call
    /// as it stands.
    Named(String),
}

/// What a call that stays indirect keeps ([`kept_indirect_call`]).
pub(in crate::native) struct KeptIndirect {
    /// Its contract declares origins alone, which erase: the call binds
    /// nothing the instance keeps.
    pub(in crate::native) clears_contract: bool,
    /// The callable contract's target its `__trait_dispatch.` symbol
    /// becomes, spelling the callee's concrete parameter types.
    pub(in crate::native) resolved: Option<String>,
}

/// What a call through a run-time value of type `callee`, declaring
/// `contract` and resolved to `resolved`, keeps in an instance: a contract
/// of origins alone is cleared, and a callable contract's dispatch symbol
/// names the instance's concrete parameter types.
pub(in crate::native) fn kept_indirect_call(
    ctx: &Context,
    contract: &[ParamDecl],
    resolved: Option<&str>,
    callee: TypeHandle,
) -> KeptIndirect {
    KeptIndirect {
        clears_contract: contract.iter().all(ParamDecl::is_origin),
        resolved: resolved
            .filter(|target| target.starts_with("__trait_dispatch."))
            .and_then(|_| contract_target(ctx, callee)),
    }
}

impl Specializer<'_> {
    /// Bind the call in an instance of `owner` through a value naming
    /// `callable`, a known body, as its direct call: a generic nested
    /// body's generator binds as its template under the instance or
    /// unrolled region copy it is declared in, a body nested in `owner`
    /// under the instance, and any other under no scope. A template binds
    /// from the call's compile-time arguments `param_args`, renamed from the
    /// value's `contract` to the template's binders as `#kgen.bind_params`
    /// binds them, and the contract's solved `contract_values`; its
    /// receiver, the call's operand 0 for a method's value, or its result
    /// for an initializer read as a value, is typed by `receiver`. A value
    /// already naming an instance is its call as it stands.
    ///
    /// # Errors
    ///
    /// A receiver `receiver` cannot type, or a binding that fails.
    pub(in crate::native) fn bind_known_callee(
        &mut self,
        ctx: &Context,
        owner: &str,
        callable: &str,
        contract: &[ParamDecl],
        (param_args, contract_values): (&[mojito_dialect::value::CallParamArg], &[PayloadTyArg]),
        receiver: &dyn Fn(DirectReceiver) -> Result<Option<CallReceiver>, MonoError>,
    ) -> Result<KnownCallee, MonoError> {
        let (target, region) = match self.nested_generators.get(callable) {
            Some((template, bindings)) => (template.clone(), Some(bindings.clone())),
            None => (callable.to_string(), None),
        };
        // A body with no generator is declared under no binders, or in this
        // body: a callable parameter reaches a body nested elsewhere, which
        // inherits nothing from this instance.
        let scope = region.or_else(|| {
            self.nested_within(&target, owner)
                .then(|| self.enclosing.clone())
        });
        // A closure over folded value parameters already names its lifted
        // body's instance.
        if !self.functions.contains_key(target.as_str()) {
            return Ok(KnownCallee::Named(target));
        }
        let mut param_args = param_args.to_vec();
        if let Some(declaration) = self.declarations.get(target.as_str()) {
            mojito_dialect::value::witness_arguments(
                contract,
                &declaration.param_decls,
                &mut param_args,
            );
        }
        let receiver = self
            .value_receiver(&target)
            .map(receiver)
            .transpose()?
            .flatten();
        let (template, bindings, arguments) = self.infer_call(
            ctx,
            owner,
            &target,
            receiver.as_ref(),
            &param_args,
            contract_values,
            scope.as_ref(),
            None,
        )?;
        let reduced = bindings.reduced;
        let instance = self.enqueue(ctx, &template, bindings, arguments)?;
        Ok(KnownCallee::Bound {
            template,
            instance,
            reduced,
        })
    }

    /// Whether the direct call of `target`, a template or one of its
    /// instances, made of a call through its value takes its owned `deinit`
    /// receiver, of type `ty`, as the storage upstream's call consumes (its
    /// `DeinitMem` operand): a memory-only value, which the call passes
    /// spilled to fresh storage, not a register-passable one or a
    /// reference.
    ///
    /// # Errors
    ///
    /// As [`Self::register_passable`].
    pub(in crate::native) fn spills_deinit_receiver(
        &self,
        ctx: &Context,
        target: &str,
        ty: TypeHandle,
    ) -> Result<bool, MonoError> {
        let declaration = self.template_declaration(target);
        let consumes = declaration.is_some_and(|declaration| {
            mojito_dialect::call_bindings::passes_receiver(declaration)
                && declaration.receiver_convention == Some(ArgConvention::Deinit)
        });
        Ok(consumes && referent(ctx, ty).is_none() && !self.register_passable(ctx, ty)?)
    }

    /// Which operand of a call through `target`'s value binds its owner as
    /// a receiver: an instance method's value takes its receiver as its
    /// first argument, and an initializer read as a value returns the
    /// struct its `out self` initializes. A `def` nested in an initializer
    /// is spelled under it but declares no receiver.
    fn value_receiver(&self, target: &str) -> Option<DirectReceiver> {
        let declaration = self.declarations.get(target)?;
        if mojito_dialect::call_bindings::passes_receiver(declaration) {
            Some(DirectReceiver::FirstArgument)
        } else {
            mojito_dialect::slots::returns_out_self(target, declaration)
                .then_some(DirectReceiver::Out)
        }
    }
}
