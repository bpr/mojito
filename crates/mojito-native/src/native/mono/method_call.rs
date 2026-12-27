//! The method call binding the elaborator over the dialects asks of the
//! shared specializer: a method call, a witness call once it is its
//! requirement's, or an operator once it is its dunder's, bound to the member
//! it calls and that member's instance demanded, as upstream's elaborator
//! folds a `kgen.call_param` of `#kgen.get_witness` into the `kgen.call` of
//! the member the receiver's conformance records (`processCallOp`,
//! `CallParamOp::concretizeCallee`).

use super::specializer::{comparison_of_dunder, declared_operator_receiver};
#[allow(clippy::wildcard_imports, reason = "page of one split module")]
use super::*;
use mojito_dialect::lit::types::StructType;
use mojito_dialect::mojito::slot::peeled;

/// What a method call holds beyond a direct call's facts: a
/// witness call's once it is its requirement's method call, and an
/// operator's once it is its dunder's ([`Specializer::resolve_method_call`]).
#[derive(Clone, Copy)]
pub(in crate::native) struct MethodCallSite<'c> {
    /// The method's name.
    pub(in crate::native) method: &'c str,
    /// The symbol the checker selected: a declared method, or the
    /// dispatch symbol of the requirement a witness or bound names.
    pub(in crate::native) resolved: Option<&'c str>,
    /// How many run-time arguments follow the receiver.
    pub(in crate::native) arguments: usize,
    /// The compile-time parameters it was selected under, the
    /// requirement's for a witness call.
    pub(in crate::native) param_decls: &'c [ParamDecl],
}

/// The method a method call binds to, its instance demanded
/// ([`Specializer::resolve_method_call`]).
pub(in crate::native) struct ResolvedMethod {
    /// The method's template.
    pub(in crate::native) target: String,
    /// The instance the call names.
    pub(in crate::native) instance: String,
    /// Whether the instance is of the generator without the method's
    /// unused arguments, whose call drops the operands that bound them.
    pub(in crate::native) reduced: bool,
    /// Whether the method returns a reference, which a result adapter
    /// reads and copies.
    pub(in crate::native) returns_reference: bool,
}

/// How a dispatched `copy()` of `method` resolved to `resolved`, raising when
/// `raises`, passing `arguments` past a receiver of type `receiver`, is the
/// receiver's copy: `Some(true)` for the read of a receiver passed by address,
/// `Some(false)` for the value's copy, `None` for a call it keeps.
pub(in crate::native) fn copies_builtin_receiver(
    method: &str,
    resolved: Option<&str>,
    raises: bool,
    arguments: usize,
    receiver: &Ty,
) -> Option<bool> {
    let dispatched = resolved.is_none_or(|target| target.starts_with("__trait_dispatch."));
    (method == "copy" && !raises && arguments == 0 && dispatched)
        .then(|| builtin_copy_receiver(receiver))
        .flatten()
}

impl Specializer<'_> {
    /// Resolve the method call `site` on `receiver` in the instance of
    /// `owner` and demand the instance it names, as upstream's elaborator
    /// folds a `kgen.call_param` of `#kgen.get_witness` into the
    /// `kgen.call` of the member the receiver's conformance records
    /// (`processCallOp`): a requirement the call names through a trait
    /// binds the struct's witness, or, for a `def(...)` bound's `__call__`
    /// whose signature the struct's table never spells, its callable
    /// witness; any other call binds the method its name and argument
    /// count select on the receiver's struct. A witness binds the
    /// requirement's compile-time arguments, `param_args`, by position in
    /// its own list. `None` for a receiver of no nominal type, and for a
    /// method with no body, which stays a method call.
    ///
    /// # Errors
    ///
    /// A receiver whose struct records no witness for the requirement, or
    /// a binding that fails.
    pub(in crate::native) fn resolve_method_call(
        &mut self,
        ctx: &Context,
        owner: &str,
        receiver: &CallReceiver,
        site: MethodCallSite<'_>,
        param_args: &mut [mojito_dialect::value::CallParamArg],
        instantiated: &[PayloadTyArg],
    ) -> Result<Option<ResolvedMethod>, MonoError> {
        // A borrowed receiver dispatches on its referent.
        let Some(applied) = dyn_cast::<StructType>(ctx, peeled(ctx, receiver.ty)) else {
            return Ok(None);
        };
        let receiver_name = applied.symbol.as_str();
        let dispatch = site
            .resolved
            .filter(|symbol| mojito_symbol::symbol::is_trait_dispatch_symbol(symbol));
        // Source methods are declared under the template name; an
        // instance-named receiver (`List$mono$TInt`) still resolves against
        // `List.*` and gets its instance identity from `infer_call`'s
        // receiver binding.
        let target = match dispatch {
            Some(dispatch) => self
                .witness(owner, receiver_name, dispatch)
                .or_else(|missing| {
                    if mojito_symbol::symbol::is_callable_contract_dispatch(dispatch) {
                        self.callable_witness(owner, receiver_name)
                    } else {
                        Err(missing)
                    }
                })?,
            None => mojito_symbol::symbol::resolve_method_symbol(
                &self.functions,
                nominal_template(receiver_name),
                site.method,
                site.resolved,
                site.arguments,
            ),
        };
        if !self.functions.contains_key(target.as_str()) {
            return Ok(None);
        }
        let declaration = self.declarations.get(target.as_str());
        if dispatch.is_some()
            && let Some(declaration) = declaration
        {
            mojito_dialect::value::witness_arguments(
                site.param_decls,
                &declaration.param_decls,
                param_args,
            );
        }
        let returns_reference =
            declaration.is_some_and(|declaration| declaration.returns_reference);
        let (target, bindings, arguments) = self.infer_call(
            ctx,
            owner,
            &target,
            Some(receiver),
            param_args,
            instantiated,
            None,
            None,
        )?;
        let reduced = bindings.reduced;
        let instance = self.enqueue(ctx, &target, bindings, arguments)?;
        Ok(Some(ResolvedMethod {
            target,
            instance,
            reduced,
            returns_reference,
        }))
    }

    /// Whether the comparison requirement `method`, called through the dispatch
    /// symbol `resolved` on a `receiver` passing `arguments` past it, is the
    /// builtin's own comparison: a receiver that is no struct instance, `SIMD`,
    /// or witness of the requirement.
    pub(in crate::native) fn compares_as_builtin(
        &self,
        method: &str,
        resolved: Option<&str>,
        arguments: usize,
        receiver: &Ty,
    ) -> bool {
        let receiver = peel_refs(receiver);
        resolved
            .filter(|symbol| mojito_symbol::symbol::is_trait_dispatch_symbol(symbol))
            .is_some_and(|dispatch| {
                arguments == 1
                    && comparison_of_dunder(method).is_some()
                    && !(receiver.kind().is_non_simd_struct()
                        || receiver.is_simd()
                        || self.declares_witness(receiver, dispatch))
            })
    }

    /// Whether a builtin `receiver` answers the requirement the dispatch
    /// symbol `resolved` names itself, no witness declaring it.
    pub(in crate::native) fn answers_requirement_itself(
        &self,
        resolved: Option<&str>,
        receiver: &Ty,
    ) -> bool {
        let receiver = peel_refs(receiver);
        resolved
            .filter(|symbol| mojito_symbol::symbol::is_trait_dispatch_symbol(symbol))
            .is_some_and(|dispatch| {
                !(receiver.kind().is_non_simd_struct() || self.declares_witness(receiver, dispatch))
            })
    }

    /// Whether an operator through a bound naming the requirement
    /// `dispatch` keeps it on a `lhs` left operand, which answers it by its
    /// witness dunder; any other builtin answers it itself.
    pub(in crate::native) fn keeps_operator_dispatch(&self, lhs: &Ty, dispatch: &str) -> bool {
        self.witness_operator_receiver(peel_refs(lhs), dispatch)
    }

    /// Whether a binary operator on a `lhs` left operand, resolved to
    /// `resolved`, calls its operator method.
    pub(in crate::native) fn operator_calls_method(
        &self,
        lhs: &Ty,
        resolved: Option<&str>,
    ) -> bool {
        let lhs = peel_refs(lhs);
        resolved.map_or_else(
            || declared_operator_receiver(lhs),
            |dispatch| self.witness_operator_receiver(lhs, dispatch),
        )
    }

    /// Whether a prefix operator on `operand` calls its declared `dunder`.
    pub(in crate::native) fn prefix_calls_dunder(&self, operand: &Ty, dunder: &str) -> bool {
        self.declares_prefix_dunder(peel_refs(operand), dunder)
    }
}

/// How a dispatched `copy()` reaches a receiver operand of type `ty` whose
/// copy is a value read: `Some(false)` for the value itself, `Some(true)`
/// for a receiver passed by address, as upstream's `read self` operand
/// `!lit.ref<Self>` ([`mojito_checked::declarations::addressed_receiver`]);
/// `None` for any other receiver.
fn builtin_copy_receiver(ty: &Ty) -> Option<bool> {
    let addressed = mojito_checked::declarations::addressed_receiver(ty);
    let value = addressed.map_or(ty, |reference| &reference.referent);
    mojito_types::types::builtin_copy_is_value_read(value.kind()).then_some(addressed.is_some())
}
