//! The elaborator's method calls: a `kgen.call_param` with a receiver, a
//! `mojito.call_method`, and an operator on a struct, each bound to the
//! member its receiver's type records and made that member's `kgen.call`
//! where the walk reaches it, as upstream's `processOp` hands each
//! `kgen.call_param` to `processCallOp` (`Elaborator.cpp:1734`, `:913`),
//! whose `concretizeCallee` makes it the `kgen.call` of the witness's member
//! (`KGENOps.cpp:769`).
//!
//! `mojito.call_method` and `mojito.operator_call` are gaps upstream emits
//! as `kgen.call_param` (R3140); they take the same path. What does not
//! show in upstream's output follows `mono`, whose text each instance is
//! checked against: its `witness_calls_as_method_calls`, its
//! `copy_builtin_receivers`, and the arms of its `rewrite_blocks`, whose
//! questions both copies ask of `mono`'s shared method call code
//! ([`Specializer::resolve_method_call`]). A result adapter keeping the
//! member's reference is read and copied after the call, and a `deinit`
//! receiver a call through a method's value takes is spilled before it
//! ([`Instantiation::mint_postludes`]), their registers minted once the
//! instance's constructions are, as `mono` mints both in `rewrite_blocks`.

use mojito_dialect::export::{binary_operator, mir_ordered_ops, prefix_operator};
use mojito_dialect::fold::FoldAdaptor;
use mojito_dialect::kgen::call::{CallOp, CallParamOp, RaiseEdgeInterface};
use mojito_dialect::kgen::func::export_generator;
use mojito_dialect::kgen::pog::OptionalNumber;
use mojito_dialect::kgen::types::GeneratorType;
use mojito_dialect::mojito::call::{
    CallMethodOp, PayloadParamArg, PayloadResultAdapter, export_param_args, name_of,
};
use mojito_dialect::mojito::scalar::OperatorCallOp;
use mojito_dialect::pliron::context::{Context, Ptr};
use mojito_dialect::pliron::op::Op;
use mojito_dialect::pliron::operation::Operation;
use mojito_dialect::pliron::printable::Printable;
use mojito_dialect::pliron::r#type::{TypeHandle, Typed};
use mojito_dialect::pliron::value::Value;
use mojito_dialect::transforms::callees::Callees;
use mojito_dialect::transforms::lifecycle_calls::spill_deinit_receiver;
use mojito_dialect::transforms::method_calls::{
    Placement, builtin_copy, concretize_callee, postlude_placement, read_reference_result,
};
use mojito_dialect::transforms::trivial_types::TrivialTypes;
use mojito_dialect::types::{PayloadTyArg, export_ty_args, export_type};
use mojito_dialect::{PatternRewriter, named_register_bound};
use mojito_mir::mir::MirDeclarations;
use mojito_types::types::{ParamDecl, Ty};

use super::{Construct, Instantiation, member_symbol};
use crate::native::mono::{
    Bindings, CallFacts, CallReceiver, Closed, DirectBinding, DirectReceiver, MethodCallSite,
    MonoError, copies_builtin_receiver,
};

/// What a call the walk bound needs minted once the instance's
/// constructions are ([`Instantiation::mint_postludes`]).
pub(super) enum Postlude {
    /// The read and copy of the reference the call's member returns, an
    /// element of the type it holds, which its result adapter keeps.
    ResultAdapter(CallOp, Ty),
    /// The spill of the call's `deinit` receiver, of the type it holds, to
    /// storage the call consumes.
    DeinitReceiver(CallOp, Ty),
}

impl Postlude {
    /// The call it follows or precedes.
    pub(super) const fn call(&self) -> CallOp {
        match self {
            Self::ResultAdapter(call, _) | Self::DeinitReceiver(call, _) => *call,
        }
    }
}

impl Instantiation<'_, '_, '_, '_> {
    /// Bind the method call, witness call, or operator `op` under
    /// `bindings` and make it the `kgen.call` of the member's instance, or
    /// the read or copy a builtin receiver's `copy()` is, as `mono`'s
    /// method call rewrite does; refuse a shape no program reaches. Whether
    /// `op` was one: an operator `mono` leaves a builtin operator is not,
    /// and is processed as any other op.
    pub(super) fn process_method_call(
        &mut self,
        op: Ptr<Operation>,
        bindings: &Bindings,
    ) -> Result<bool, MonoError> {
        let name = Operation::get_opid(op, self.ctx).to_string();
        let read = match self.read_method_call(op) {
            Ok(Some(call)) => call,
            Ok(None) => return Ok(false),
            Err((construct, detail)) => {
                self.refuse(construct, detail);
                return Ok(true);
            }
        };
        let detail = |call: &MethodCall| format!("`{name}` of `{}`", call.method);
        let receiver_ty = match export_type(self.ctx, self.params, read.receiver.get_type(self.ctx))
        {
            Ok(ty) => ty,
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(Construct::NotAGeneratorOp, detail);
                return Ok(true);
            }
        };
        let raises = read.error_slot.is_some();
        let inflated = read.method == "__call__"
            && read
                .resolved
                .as_deref()
                .is_some_and(mojito_symbol::symbol::is_callable_contract_dispatch)
            && mojito_symbol::symbol::inflated_callee(&receiver_ty).is_some();
        if inflated {
            self.bind_inflated_call(op, read, receiver_ty, bindings)?;
            return Ok(true);
        }
        if let Some(by_reference) = copies_builtin_receiver(
            &read.method,
            read.resolved.as_deref(),
            raises,
            read.arguments.len(),
            &receiver_ty,
        ) {
            let made = builtin_copy(self.ctx, op, read.receiver, by_reference);
            if !by_reference {
                self.lifecycle.push(made);
            }
            return Ok(true);
        }
        let shape = if self.specializer.compares_as_builtin(
            &read.method,
            read.resolved.as_deref(),
            read.arguments.len(),
            &receiver_ty,
        ) {
            Some("a builtin receiver's comparison")
        } else if self
            .specializer
            .answers_requirement_itself(read.resolved.as_deref(), &receiver_ty)
        {
            Some("a builtin receiver answering its requirement itself")
        } else {
            None
        };
        if let Some(shape) = shape {
            self.refuse(
                Construct::MethodCallShape,
                format!("{}: {shape}", detail(&read)),
            );
            return Ok(true);
        }
        if read.param_args.iter().any(|argument| argument.value) {
            self.refuse(Construct::CallParamRegister, detail(&read));
            return Ok(true);
        }
        let facts = match self.method_call_facts(&read, receiver_ty) {
            Ok(facts) => facts,
            Err(error) => {
                self.refuse(Construct::NotAGeneratorOp, error);
                return Ok(true);
            }
        };
        self.bind_method_call(op, read, &facts, bindings)?;
        Ok(true)
    }

    /// Mint each postlude the walk left to `postludes`, in the order
    /// `mono`'s `rewrite_blocks` visits the final body, over registers past
    /// the instance's and its constructions': read and copy the reference a
    /// call returns ([`read_reference_result`]), each copy a lifecycle
    /// site, and spill a call's `deinit` receiver ([`spill_deinit_receiver`]).
    /// A result adapter's postlude `mono` puts into an arm is refused.
    pub(super) fn mint_postludes(&mut self, instance: Ptr<Operation>) {
        if self.postludes.is_empty() {
            return;
        }
        let mut pending = std::mem::take(&mut self.postludes);
        let order: std::collections::HashMap<Ptr<Operation>, usize> =
            mir_ordered_ops(self.ctx, instance)
                .into_iter()
                .enumerate()
                .map(|(position, op)| (op, position))
                .collect();
        pending.sort_by_key(|postlude| order.get(&postlude.call().get_operation()).copied());
        let types = TrivialTypes::new(MirDeclarations::default());
        let callees = Callees::default();
        let constants = |_: &Context, _: Value| None;
        let adaptor = FoldAdaptor::new(&types, &callees, &constants);
        let first = named_register_bound(self.ctx, instance).max(self.next_register);
        let mut rewriter = PatternRewriter::numbered_from(adaptor, first);
        for postlude in pending {
            let (call, referent) = match postlude {
                Postlude::ResultAdapter(call, referent) => (call, referent),
                Postlude::DeinitReceiver(call, ty) => {
                    if let Err(error) = spill_deinit_receiver(self.ctx, &mut rewriter, call, &ty) {
                        let detail = error.disp(self.ctx).to_string();
                        self.refuse(Construct::NotAGeneratorOp, detail);
                    }
                    continue;
                }
            };
            let after = match postlude_placement(self.ctx, call) {
                Placement::After(after) => after,
                placement => {
                    self.refuse(
                        Construct::MethodCallShape,
                        format!("a result adapter's postlude placed {placement:?}"),
                    );
                    continue;
                }
            };
            match read_reference_result(self.ctx, &mut rewriter, call, &referent, after) {
                Ok((made, copy)) => {
                    for (bound, _) in &mut self.calls {
                        if *bound == call {
                            *bound = made;
                        }
                    }
                    self.lifecycle.push(copy.get_operation());
                }
                Err(error) => {
                    let detail = error.disp(self.ctx).to_string();
                    self.refuse(Construct::NotAGeneratorOp, detail);
                }
            }
        }
        self.next_register = rewriter.next_register();
    }

    /// The method call `op` holds; `None` for an operator `mono` leaves a
    /// builtin operator, and the refusal of one whose shape no program
    /// reaches.
    fn read_method_call(
        &self,
        op: Ptr<Operation>,
    ) -> Result<Option<MethodCall>, (Construct, String)> {
        let ctx = &*self.ctx;
        let malformed = || {
            (
                Construct::NotAGeneratorOp,
                format!(
                    "a `{}` without its operands or gap",
                    Operation::get_opid(op, ctx)
                ),
            )
        };
        if let Some(call) = Operation::get_op::<CallParamOp>(op, ctx) {
            let (Some(witness), Some(gap), Some(operands)) =
                (call.callee(ctx), call.gap(ctx), call.call_operands(ctx))
            else {
                return Err(malformed());
            };
            let receiver = operands.leading.ok_or_else(malformed)?;
            let method = mojito_mir::mir::requirement_method(&witness.witness_name).to_string();
            return Ok(Some(MethodCall {
                receiver,
                arguments: operands.arguments,
                error_slot: operands.error_slot,
                method,
                resolved: Some(witness.witness_name),
                param_decls: Some(gap.param_decls),
                instantiated: gap.instantiated_args,
                param_args: gap.param_args,
                spread: gap.spread,
                adapter: !matches!(gap.result_adapter, PayloadResultAdapter::Absent),
            }));
        }
        if let Some(call) = Operation::get_op::<CallMethodOp>(op, ctx) {
            let (Some(gap), Some(operands)) = (call.gap(ctx), call.call_operands(ctx)) else {
                return Err(malformed());
            };
            let receiver = operands.leading.ok_or_else(malformed)?;
            return Ok(Some(MethodCall {
                receiver,
                arguments: operands.arguments,
                error_slot: operands.error_slot,
                method: gap.method,
                resolved: name_of(&gap.resolved),
                param_decls: Some(gap.param_decls),
                instantiated: gap.instantiated_args,
                param_args: gap.param_args,
                spread: gap.spread,
                adapter: !matches!(gap.result_adapter, PayloadResultAdapter::Absent),
            }));
        }
        self.read_operator(op)
    }

    /// The method call the operator `op` on a struct is, as `mono`'s
    /// `UnOp` and `BinOp` arms rewrite it: a binary operator whose left
    /// operand declares its operator method, or answers the requirement a
    /// bound names by its witness dunder, is that method's call on it,
    /// passing the right operand. `None` for an operator `mono` leaves
    /// builtin; a prefix dunder's call, an operator over numeric literals,
    /// and a resolved operator `mono` makes builtin are refused.
    fn read_operator(&self, op: Ptr<Operation>) -> Result<Option<MethodCall>, (Construct, String)> {
        let ctx = &*self.ctx;
        let name = Operation::get_opid(op, ctx).to_string();
        let operands: Vec<Value> = op.deref(ctx).operands().collect();
        let types: Vec<Option<Ty>> = operands
            .iter()
            .map(|operand| export_type(ctx, self.params, operand.get_type(ctx)).ok())
            .collect();
        let shape = |what: &str| (Construct::MethodCallShape, format!("`{name}`: {what}"));
        if !types.is_empty()
            && types
                .iter()
                .all(|ty| ty.as_ref().is_some_and(Ty::is_numeric_literal))
        {
            return Err(shape("an operator over numeric literals"));
        }
        let Some(infix) = binary_operator(ctx, op) else {
            let prefix = prefix_operator(ctx, op).filter(|prefix| {
                matches!(
                    prefix,
                    mojito_ast::ast::PrefixOp::Neg
                        | mojito_ast::ast::PrefixOp::Invert
                        | mojito_ast::ast::PrefixOp::Pos
                )
            });
            if let (Some(prefix), Some(Some(operand))) = (prefix, types.first())
                && self
                    .specializer
                    .prefix_calls_dunder(operand, prefix.dunder())
            {
                return Err(shape("a prefix operator calling its dunder"));
            }
            return Ok(None);
        };
        let ([lhs, rhs], Some(Some(lhs_ty))) = (operands.as_slice(), types.first()) else {
            return Ok(None);
        };
        let operator_call = Operation::get_op::<OperatorCallOp>(op, ctx);
        let mut resolved = operator_call
            .and_then(|call| call.gap(ctx))
            .map(|gap| gap.resolved);
        if resolved
            .as_deref()
            .filter(|symbol| mojito_symbol::symbol::is_trait_dispatch_symbol(symbol))
            .is_some_and(|dispatch| !self.specializer.keeps_operator_dispatch(lhs_ty, dispatch))
        {
            resolved = None;
        }
        let method = mojito_mir::mir::operator_method(infix).filter(|_| {
            self.specializer
                .operator_calls_method(lhs_ty, resolved.as_deref())
        });
        match method {
            Some(method) => Ok(Some(MethodCall {
                receiver: *lhs,
                arguments: vec![*rhs],
                error_slot: None,
                method: method.to_string(),
                resolved,
                param_decls: None,
                instantiated: Vec::new(),
                param_args: Vec::new(),
                spread: OptionalNumber::Absent,
                adapter: false,
            })),
            None if operator_call.is_some() => Err(shape("a resolved operator made builtin")),
            None => Ok(None),
        }
    }

    /// Export what `mono`'s binding reads of the method call `call` on a
    /// receiver of type `receiver`.
    fn method_call_facts(&self, call: &MethodCall, receiver: Ty) -> Result<CallFacts, String> {
        let ctx = &*self.ctx;
        let shown = |error: mojito_dialect::pliron::result::Error| error.disp(ctx).to_string();
        Ok(CallFacts {
            receiver: Some(CallReceiver {
                ty: receiver,
                result_slot: false,
            }),
            param_args: export_param_args(ctx, self.params, &call.param_args, &[])
                .map_err(shown)?,
            instantiated: export_ty_args(ctx, self.params, &call.instantiated).map_err(shown)?,
            spelled: None,
        })
    }

    /// The compile-time parameters the method call `call` declares.
    fn method_param_decls(&self, call: &MethodCall) -> Result<Vec<ParamDecl>, String> {
        let Some(handle) = call.param_decls else {
            return Ok(Vec::new());
        };
        let ctx = &*self.ctx;
        let generator = handle
            .deref(ctx)
            .downcast_ref::<GeneratorType>()
            .cloned()
            .ok_or_else(|| "a method call's `param_decls` is a `!kgen.generator`".to_string())?;
        export_generator(ctx, self.params, &generator).map_err(|error| error.disp(ctx).to_string())
    }

    /// Bind the method call `call`, which `op` holds, from its `facts`
    /// closed under `bindings`, and make `op` the `kgen.call` of the
    /// instance it names, as `mono`'s `MethodCall` arm and
    /// `method_call_as_call` do; a kept result adapter's postlude waits for
    /// the constructions ([`Self::mint_postludes`]).
    fn bind_method_call(
        &mut self,
        op: Ptr<Operation>,
        call: MethodCall,
        facts: &CallFacts,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let name = Operation::get_opid(op, self.ctx).to_string();
        let detail = format!("`{name}` of `{}`", call.method);
        let param_decls = match self.method_param_decls(&call) {
            Ok(param_decls) => param_decls,
            Err(error) => {
                self.refuse(Construct::NotAGeneratorOp, error);
                return Ok(());
            }
        };
        let site = MethodCallSite {
            method: &call.method,
            resolved: call.resolved.as_deref(),
            arguments: call.arguments.len(),
            param_decls: &param_decls,
        };
        let template = self.template.clone();
        // A binding reads the call's facts as the instance closes them,
        // which `mono` does before it binds.
        let facts = match self.answered(|specializer| {
            specializer.close_method_facts(&template, site, facts.clone(), bindings)
        })? {
            Ok(facts) => facts,
            Err((construct, refused)) => {
                self.refuse(construct, format!("{detail}: {refused}"));
                return Ok(());
            }
        };
        let bound =
            self.answered(|specializer| specializer.bind_method_call(&template, site, &facts))?;
        let bound = match bound {
            Err((construct, refused)) => {
                self.refuse(construct, format!("{detail}: {refused}"));
                return Ok(());
            }
            Ok(None) => {
                self.refuse(
                    Construct::MethodCallShape,
                    format!("{detail}: a receiver of no nominal type, or a method with no body"),
                );
                return Ok(());
            }
            Ok(Some(bound)) => bound,
        };
        let referent = (call.adapter && bound.returns_reference)
            .then(|| {
                let ctx = &*self.ctx;
                let result = op
                    .deref(ctx)
                    .get_result(op.deref(ctx).get_num_results() - 1);
                export_type(ctx, self.params, result.get_type(ctx))
            })
            .transpose();
        let referent = match referent {
            Ok(referent) => referent,
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(Construct::NotAGeneratorOp, detail);
                return Ok(());
            }
        };
        // The call of the generator without the method's unused arguments
        // passes none for them, its receiver included where it removed
        // that, as `mono`'s `method_call_as_call` drops them.
        let mut spread = match call.spread {
            OptionalNumber::Some(position) => Some(position as usize),
            OptionalNumber::Absent => None,
        };
        let mut kept = call.arguments;
        if bound.reduced {
            self.specializer.drop_removed_arguments(
                &bound.target,
                mojito_mir::mir::CallOperands {
                    args: &mut kept,
                    spread: &mut spread,
                },
            );
        }
        let receiver = !(bound.reduced && self.specializer.removes_receiver(&bound.target));
        let arguments = receiver
            .then_some(call.receiver)
            .into_iter()
            .chain(kept)
            .chain(call.error_slot)
            .collect();
        // The receiver leads the member's arguments, as `mono`'s
        // `method_call_as_call` passes it, so a spread names one past it.
        let spread = spread.map_or(OptionalNumber::Absent, |position| {
            OptionalNumber::Some((position + usize::from(receiver)) as u32)
        });
        let callee = member_symbol(self.ctx, &bound.instance);
        let made = concretize_callee(self.ctx, op, callee, arguments, spread);
        self.calls.push((made, bound.instance));
        if let Some(referent) = referent {
            self.postludes.push(Postlude::ResultAdapter(made, referent));
        }
        Ok(())
    }
    /// Bind the `def(...)` bound's `__call__` `call`, which `op` holds, on
    /// a receiver of the inflated function type `receiver`, as the direct
    /// call of the function the type names, and make `op` the `kgen.call`
    /// of its instance, as `mono`'s `direct_from_inflated_bound_call` and
    /// `call` rewrite do: upstream's `#__CALL__#` is the inflated type's
    /// `__call__` witness, whose receiver, holding no field, is dropped,
    /// the callee's own compile-time arguments leading the call's, and the
    /// call's renamed from the bound's parameters to the callee's.
    fn bind_inflated_call(
        &mut self,
        op: Ptr<Operation>,
        call: MethodCall,
        receiver: Ty,
        bindings: &Bindings,
    ) -> Result<(), MonoError> {
        let name = Operation::get_opid(op, self.ctx).to_string();
        let detail = format!("`{name}` of `__call__`");
        if call.param_args.iter().any(|argument| argument.value) {
            self.refuse(Construct::CallParamRegister, detail);
            return Ok(());
        }
        let (param_decls, facts) = match self
            .method_param_decls(&call)
            .and_then(|param_decls| Ok((param_decls, self.method_call_facts(&call, receiver)?)))
        {
            Ok(read) => read,
            Err(error) => {
                self.refuse(Construct::NotAGeneratorOp, error);
                return Ok(());
            }
        };
        let site = MethodCallSite {
            method: &call.method,
            resolved: call.resolved.as_deref(),
            arguments: call.arguments.len(),
            param_decls: &param_decls,
        };
        let template = self.template.clone();
        let facts = match self.answered(|specializer| {
            specializer.close_method_facts(&template, site, facts.clone(), bindings)
        })? {
            Ok(facts) => facts,
            Err((construct, refused)) => {
                self.refuse(construct, format!("{detail}: {refused}"));
                return Ok(());
            }
        };
        let Some(callee) = facts
            .receiver
            .as_ref()
            .and_then(|receiver| mojito_symbol::symbol::inflated_callee(&receiver.ty))
            .cloned()
        else {
            self.refuse(
                Construct::MethodCallShape,
                format!("{detail}: a receiver no longer inflated"),
            );
            return Ok(());
        };
        let symbol = callee.symbol.to_string();
        let detail = format!("`{name}` of `{symbol}`");
        if !self.specializer.has_body(&symbol) {
            self.refuse(
                Construct::MethodCallShape,
                format!("{detail}: a callee with no body"),
            );
            return Ok(());
        }
        let mut param_args = facts.param_args;
        if let Some(declaration) = self.specializer.declaration(&symbol) {
            mojito_mir::mir::witness_arguments(
                &param_decls,
                &declaration.param_decls,
                &mut param_args,
            );
        }
        let out = {
            let ctx = &*self.ctx;
            let operation = op.deref(ctx);
            operation.get_result(operation.get_num_results() - 1)
        };
        let receiver = match self.specializer.direct_receiver(&symbol, true) {
            Some(DirectReceiver::Out) => Some((out, true)),
            Some(DirectReceiver::FirstArgument) => {
                call.arguments.first().map(|&value| (value, false))
            }
            None => None,
        };
        let receiver = match receiver
            .map(|(value, result_slot)| {
                export_type(self.ctx, self.params, value.get_type(self.ctx))
                    .map(|ty| CallReceiver { ty, result_slot })
            })
            .transpose()
        {
            Ok(receiver) => receiver,
            Err(error) => {
                let detail = error.disp(self.ctx).to_string();
                self.refuse(Construct::NotAGeneratorOp, detail);
                return Ok(());
            }
        };
        let facts = CallFacts {
            receiver,
            param_args,
            instantiated: callee
                .arguments
                .into_iter()
                .chain(facts.instantiated)
                .collect(),
            spelled: None,
        };
        // A nested callee's leading arguments apply its generator to the
        // instance it is declared in, which the call then binds.
        let nested = self.specializer.is_nested(&symbol);
        let binding = self.answered(|specializer| {
            let binding = if nested {
                specializer.bind_nested_bound_call(&template, &symbol, &facts)?
            } else {
                specializer.bind_direct_call(&template, &symbol, &facts)?
            };
            Ok(match binding {
                DirectBinding::Blocked(blocker) => Closed::Blocked(blocker),
                bound @ DirectBinding::Bound { .. } => Closed::Value(bound),
            })
        })?;
        match binding {
            Err((construct, refused)) => self.refuse(construct, format!("{detail}: {refused}")),
            Ok(DirectBinding::Blocked(_)) => {}
            Ok(DirectBinding::Bound {
                target,
                instance,
                reduced,
            }) => {
                // The direct call of the generator without the callee's
                // unused arguments passes none for them, as `mono` drops
                // them from the call the bound's `__call__` becomes.
                let mut spread = match call.spread {
                    OptionalNumber::Some(position) => Some(position as usize),
                    OptionalNumber::Absent => None,
                };
                let mut arguments = call.arguments;
                if reduced {
                    self.specializer.drop_removed_call_arguments(
                        &target,
                        mojito_mir::mir::CallOperands {
                            args: &mut arguments,
                            spread: &mut spread,
                        },
                    );
                }
                let arguments = arguments.into_iter().chain(call.error_slot).collect();
                let spread = spread.map_or(OptionalNumber::Absent, |position| {
                    OptionalNumber::Some(position as u32)
                });
                let callee = member_symbol(self.ctx, &instance);
                let made = concretize_callee(self.ctx, op, callee, arguments, spread);
                self.calls.push((made, instance));
            }
        }
        Ok(())
    }
}

/// What a method call holds, read off its op: a witness call once it is
/// its requirement's method call (`witness_calls_as_method_calls`), an
/// operator once it is its dunder's (`dunder_method_call`).
struct MethodCall {
    receiver: Value,
    /// Its run-time arguments past the receiver.
    arguments: Vec<Value>,
    /// The address its error is written to, when it raises.
    error_slot: Option<Value>,
    method: String,
    resolved: Option<String>,
    /// The requirement's or the call's compile-time parameters, a
    /// `!kgen.generator`.
    param_decls: Option<TypeHandle>,
    instantiated: Vec<PayloadTyArg>,
    param_args: Vec<PayloadParamArg>,
    spread: OptionalNumber,
    /// Whether a result adapter copies the element out of the reference
    /// its member returns.
    adapter: bool,
}
