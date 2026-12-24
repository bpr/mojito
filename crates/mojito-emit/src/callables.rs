//! Calls of a function value, the counterpart of upstream's call emission
//! over a callee that is an expression rather than a declared function: a
//! callable local, parameter, or compile-time binder called by name
//! ([`Emitter::named_value_call`]), and an invoked expression
//! ([`Emitter::invocation`]), a callable field or any other value, as the
//! MIR lowering's `call_through_value`, `field_invocation`, and
//! `invoke_expr` build them.
//!
//! The callee is evaluated first, then the operands and the call's setup,
//! as a direct call's are ([`crate::calls`]). The call is a
//! `kgen.call_indirect` of the callee's value, or, when its type is a
//! parameter with a `def(...)` bound, which upstream reads as a trait whose
//! one requirement is `__call__(read self, ...)`, that requirement's
//! `mojito.call_method` on the callee's immutable `!lit.ref`
//! ([`Emitter::bound_callee`]). A generic callee's call carries the
//! contract its solved arguments instantiate
//! ([`mojito_ir::callable_contract`]).
//!
//! What a call names, leaves out, or gathers in `**kwargs` is placed by
//! its function type ([`Emitter::place_value_operands`]): by the function
//! whose defaults the type holds
//! ([`mojito_types::types::FuncTy::defaults`]), whatever function the value
//! is, else by the type's own parameters.

use pliron::context::Context;
use pliron::op::Op;
use pliron::value::Value;

use mojito_ast::call::ArgSlot;
use mojito_checked::checked::{
    CheckedConstruction, CheckedExpr, CheckedKwArg, CheckedNodeId, CheckedOp,
};
use mojito_checked::declaration::FunctionDeclaration;
use mojito_common::token::SourceSpan;
use mojito_dialect::kgen::func::import_generator;
use mojito_dialect::kgen::pog::OptionalType;
use mojito_dialect::kgen::types::NoneType;
use mojito_dialect::lit::var::{Access, RefLoadOp};
use mojito_dialect::mojito::call::{
    CallIndirectAttr, MethodCallAttr, OptionalBound, OptionalConvention, PayloadParamArg,
    PayloadResultAdapter, import_spread, optional_name,
};
use mojito_dialect::mojito::slot::{PayloadUseMode, VarUseAttr};
use mojito_dialect::types::{import_ty_args, import_type};
use mojito_hir::hir::{HirExpr, VarId};
use mojito_ir::call_contract::{callable_contract, called_bound_requirement, is_callable_bound};
use mojito_ir::call_defaults::{DefaultBindings, value_bindings};
use mojito_ir::call_shape::{CallShape, ShapedCallee};
use mojito_ir::callable_contract::call_instantiation;
use mojito_ir::closures::generic_callable_param_decls;
use mojito_ir::instantiation::peel_refs;
use mojito_ir::origin_loans::anchors_call_arguments;
use mojito_ir::{Const, MirPlace, Proj, UseMode, place_holds_reference};
use mojito_types::origin::Mutability;
use mojito_types::types::{ParamDecl, Ty, TyArg, TyKind};

use crate::calls::{
    CallSetup, CallTail, CallTarget, child, raise_conversion, unnamed_param_args, written,
};
use crate::defaults::FilledCall;
use crate::emitter::{EmitError, Emitter};
use crate::exprs::callable_value;
use crate::loans::CalledOn;
use crate::methods::Address;

/// The value a call calls: a function value, or the reference to a
/// `def(...)` bound's, the place it was read from, which the call borrows,
/// when it has one, and its type.
struct ValueCallee {
    value: Value,
    place: Option<MirPlace>,
    ty: Ty,
}

/// What a call of a value records beside its callee: the function the
/// check resolved it to, whether it returns a reference, and a generic
/// callee's binders, its instantiated contract, and the arguments bound to
/// them, and the position its `*args` collector is passed at.
#[derive(Default)]
struct ValueCall<'c> {
    resolved: Option<&'c str>,
    returns_reference: bool,
    decls: Vec<ParamDecl>,
    contract: Option<Ty>,
    arguments: Vec<TyArg>,
    param_args: Vec<PayloadParamArg>,
    spread: Option<usize>,
}

impl Emitter<'_> {
    /// Whether the call by name `node`, spelled `name`, calls a value: a
    /// local or a parameter of this frame, or a callable binder of a
    /// declaration enclosing it.
    pub fn names_value(&self, node: &CheckedExpr, name: &str) -> bool {
        self.names_local(node, name) || self.binders.callable(name).is_some()
    }

    /// The call `node`, which `expression` evaluates, of the value `name`
    /// names ([`Self::names_value`]), as the lowering's
    /// `call_through_value` builds it, typed `result` when given, else as
    /// the node: a slot's value borrowed where it lies, as upstream passes
    /// a callee by reference, or a callable binder's parameter constant,
    /// which has no place. A `ref` binding the check gave an alias is
    /// refused.
    pub fn named_value_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        name: &str,
        result: Option<Ty>,
    ) -> Result<Value, EmitError> {
        self.refuse_call_shapes(node, result.as_ref())?;
        let location = node.location();
        if !self.names_local(node, name) {
            let Some((constant, ty)) = self.binders.callable(name) else {
                return self.refuse("callee.name");
            };
            let constant = Const::Param(constant);
            let value = self.constant_at(ctx, &location, (Some(ty.clone()), None), &constant)?;
            let callee = ValueCallee {
                value,
                place: None,
                ty,
            };
            return self.value_call(ctx, (expression, node), callee, result);
        }
        let slot = self.local_slot(node)?;
        if self.aliases.contains_key(&slot) {
            return self.refuse("callee.alias");
        }
        let Some(ty) = self.slot_tys.get(&slot).cloned() else {
            return self.refuse("callee.untyped");
        };
        let place = MirPlace::root(slot, Some(ty.clone()));
        let value = if is_callable_bound(&ty) {
            self.bound_callee(ctx, &place, (&location, node))?
        } else if self.runtime_aliases.contains(&slot) {
            let referent = match ty.kind() {
                TyKind::Ref(reference) => reference.referent.clone(),
                _ => ty.clone(),
            };
            let value = self.referent(ctx, slot, (&ty, &referent), &location)?;
            self.value_tys.insert(value, referent);
            value
        } else {
            self.borrowed_slot(ctx, slot, &ty, &location)?
        };
        let callee = ValueCallee {
            value,
            place: Some(place),
            ty,
        };
        self.value_call(ctx, (expression, node), callee, result)
    }

    /// The invocation `node`, which `expression` evaluates, of its callee
    /// expression, as the lowering's `invoke_expr` builds it, typed
    /// `result` when given, else as the node: a construction through an
    /// initializer's witness (`T()`) is that witness's call
    /// ([`Self::initializer_witness_call`]); a field of a value is called
    /// from its own place; a capturing lambda, its storage built where it
    /// stands, is called as a declared closure is ([`Self::nested_call`]);
    /// and any other callee is its value, another lambda's held in a slot,
    /// from which it is called.
    pub fn invocation(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        result: Option<Ty>,
    ) -> Result<Value, EmitError> {
        let CheckedOp::Invoke {
            callee, param_args, ..
        } = &node.op
        else {
            return self.refuse("expr.Invoke");
        };
        if node
            .op
            .callee()
            .and_then(|callee| callee.construction.as_deref())
            .is_some_and(|construction| matches!(construction, CheckedConstruction::Initializer(_)))
        {
            return self.initializer_witness_call(ctx, expression, node);
        }
        self.refuse_call_shapes(node, result.as_ref())?;
        let Some(callee) = child(expression, *callee) else {
            return self.refuse("call.operand");
        };
        let core = self.handled(callee);
        let Some(callee_node) = self.tables.expression(core.node) else {
            return self.refuse("expr.unchecked");
        };
        if let CheckedOp::Lambda { def } = callee_node.op
            && let Some(slot) = self.lambda_slot(ctx, callee_node, def)?
            && let Some(info) = self.named_closure(callee_node).cloned()
        {
            self.owner_slots.insert(info.binding, slot);
            return self.nested_call(ctx, (expression, node), &info, result);
        }
        let location = node.location();
        // A struct's callable parameter (`Self.f`) is a compile-time value,
        // not a field.
        if let CheckedOp::Member { field, .. } = &callee_node.op
            && callable_value(callee_node).is_none()
            && param_args.is_empty()
            && let Some(object) = core.children.first()
            && self.type_receiver(object).is_none()
        {
            let Some(ty) = callee_node.ty.clone() else {
                return self.refuse("callee.untyped");
            };
            let mut place = self.place(object)?;
            place.project(Proj::Field(field.clone()), ty.clone());
            let callee = self.placed_callee(ctx, place, ty, (&location, node))?;
            return self.value_call(ctx, (expression, node), callee, result);
        }
        let value = self.value(ctx, callee)?;
        let Some(ty) = callee_node
            .ty
            .clone()
            .or_else(|| self.value_tys.get(&value).cloned())
        else {
            return self.refuse("callee.untyped");
        };
        let callee = if matches!(callee_node.op, CheckedOp::Lambda { .. }) {
            let slot = self.hold(ctx, value, &ty)?;
            let place = MirPlace::root(slot, Some(ty.clone()));
            self.placed_callee(ctx, place, ty, (&location, node))?
        } else {
            ValueCallee {
                value,
                place: None,
                ty,
            }
        };
        self.value_call(ctx, (expression, node), callee, result)
    }

    /// The payload, a `payload`, that variant construction `node` builds by
    /// calling `factory`, its `init_with=` argument, as the lowering's
    /// `variant_init_with` calls it: a factory through a `def(...)` bound
    /// where it lies, a local's value by a shared borrow of its slot, and
    /// any other expression's value.
    pub fn placed_payload(
        &mut self,
        ctx: &mut Context,
        node: &CheckedExpr,
        factory: &HirExpr,
        payload: &Ty,
    ) -> Result<Value, EmitError> {
        let core = self.handled(factory);
        let Some(factory_node) = self.tables.expression(core.node) else {
            return self.refuse("expr.unchecked");
        };
        let Some(ty) = factory_node.ty.clone() else {
            return self.refuse("callee.untyped");
        };
        let at = factory_node.location();
        let bound = is_callable_bound(&ty)
            .then(|| self.place(factory).ok())
            .flatten();
        let callee = match (bound, &factory_node.op) {
            (Some(place), _) => self.bound_callee(ctx, &place, (&at, factory_node))?,
            (None, CheckedOp::Identifier(name, _)) if self.names_local(factory_node, name) => {
                let slot = self.local_slot(factory_node)?;
                if self.runtime_aliases.contains(&slot) || self.aliases.contains_key(&slot) {
                    self.value(ctx, factory)?
                } else {
                    self.borrowed_slot(ctx, slot, &ty, &at)?
                }
            }
            _ => self.value(ctx, factory)?,
        };
        let dest = self.fresh(&node.location(), None);
        let target = self.call_target(ctx, &ty, ValueCall::default())?;
        self.call_op(
            ctx,
            target,
            vec![callee],
            (dest, payload.clone()),
            (None, None),
        )
    }

    /// The callee of type `ty` at `place`, read for call `node` at
    /// `location`: its value, or a `def(...)` bound's reference
    /// ([`Self::bound_callee`]).
    fn placed_callee(
        &mut self,
        ctx: &mut Context,
        place: MirPlace,
        ty: Ty,
        (location, node): (&SourceSpan, &CheckedExpr),
    ) -> Result<ValueCallee, EmitError> {
        let value = if is_callable_bound(&ty) {
            self.bound_callee(ctx, &place, (location, node))?
        } else {
            let value = self.load_place(ctx, &place, &ty, (location, place.root))?;
            self.value_tys.insert(value, ty.clone());
            value
        };
        Ok(ValueCallee {
            value,
            place: Some(place),
            ty,
        })
    }

    /// The receiver a `def(...)` bound's `__call__` takes of the callee at
    /// `place`, call `node`'s at `location`, as the lowering's
    /// `address_bound_callee` makes it of the callee's read: the place's
    /// immutable reference, or the one a reference parameter, a `ref`
    /// binding, or a capture's slot holds.
    fn bound_callee(
        &mut self,
        ctx: &mut Context,
        place: &MirPlace,
        (location, node): (&SourceSpan, &CheckedExpr),
    ) -> Result<Value, EmitError> {
        if place.is_whole_root()
            && place.through.is_none()
            && self.runtime_aliases.contains(&place.root)
            && place_holds_reference(place, self.ref_bindings.contains(&place.root))
        {
            return self.stored_handle_operand(ctx, (place, Mutability::Immutable), location);
        }
        self.place_receiver(ctx, place, (location, node), Some(Address::IMMUTABLE))
    }

    /// The value of slot `slot`, typed `ty`, read at `location` by a
    /// shared borrow: a call neither copies nor consumes its callee.
    pub fn borrowed_slot(
        &mut self,
        ctx: &mut Context,
        slot: VarId,
        ty: &Ty,
        location: &SourceSpan,
    ) -> Result<Value, EmitError> {
        let read = self.fresh(location, Some(slot));
        let access = Access::Use(VarUseAttr {
            mode: PayloadUseMode::import(UseMode::BorrowShared),
            constructor: optional_name(None),
        });
        let handle = import_type(ctx, ty).map_err(|error| self.failed(&error))?;
        let op = RefLoadOp::new(ctx, self.slot(slot)?, Some(access), handle).get_operation();
        self.define(ctx, op, &[read]);
        let value = op.deref(ctx).get_result(0);
        self.value_tys.insert(value, ty.clone());
        Ok(value)
    }

    /// The call `node`, which `expression` evaluates, of `callee`, already
    /// built, as the lowering's `emit_indirect_invocation` builds it: its
    /// operands, the interior invalidations it makes, its call op
    /// ([`Self::value_target`]), the loans it transfers, the callee's place
    /// its receiver's, and, when it raises, its error region.
    fn value_call(
        &mut self,
        ctx: &mut Context,
        (expression, node): (&HirExpr, &CheckedExpr),
        callee: ValueCallee,
        result: Option<Ty>,
    ) -> Result<Value, EmitError> {
        let Some((args, keywords)) = node.op.call_arguments() else {
            return self.refuse("expr.Call");
        };
        let written = written(args, keywords);
        let instantiated = call_instantiation(node.op.callee(), Some(&callee.ty));
        let contract = instantiated
            .as_ref()
            .map_or_else(|| peel_refs(&callee.ty), |(contract, _)| contract);
        let declared = peel_refs(&callee.ty)
            .callable()
            .and_then(|func| func.defaults.as_deref())
            .and_then(|source| Some((source, self.declarations.function(&source.symbol)?)));
        let shape = match declared {
            Some((_, declaration)) => Some(CallShape::from(declaration)),
            None => callable_contract(contract).map(CallShape::from),
        };
        let bindings = DefaultBindings {
            bound: declared.map_or_default(|(source, declaration)| {
                value_bindings(source, declaration, self.name, self.declarations)
            }),
            self_type: None,
        };
        let filled = self.place_value_operands(
            (shape.as_ref(), declared.map(|(_, declaration)| declaration)),
            &bindings,
            (args.len(), keywords),
        )?;
        let mut setup = CallSetup::default();
        let anchors = std::mem::replace(&mut self.anchors_allowed, anchors_call_arguments(node));
        let operands = self.call_operands_into(ctx, (expression, node), (args, None), &mut setup);
        self.anchors_allowed = anchors;
        let mut operands = operands?;
        operands.extend(self.keyword_operands(
            ctx,
            (expression, node),
            (keywords, false),
            &mut setup,
        )?);
        self.close_setup(ctx, node, setup);
        let location = node.location();
        let dest = self.fresh(&location, None);
        self.call_invalidations(ctx, expression, node, &written)?;
        let edge = self.raise_edge(
            ctx,
            (node.effects.raises.as_ref(), raise_conversion(node)),
            &location,
        )?;
        let Some(ty) = result.or_else(|| node.ty.clone()) else {
            return self.refuse("expr.untyped");
        };
        let placed: Vec<Option<CheckedNodeId>> = filled.operands(
            &written.iter().copied().map(Some).collect::<Vec<_>>(),
            &vec![None; filled.built()],
        );
        let called_on = callee.place.map(|place| CalledOn::Root(place.root));
        let roots = self.transfer_roots(expression, node, called_on, &placed)?;
        self.called.insert(node.id);
        self.call_sites.insert(location.clone().without_syntax());
        let target = self.value_target(ctx, node, &callee.ty, filled.collector_position())?;
        let mut built = self.filled_defaults(ctx, &filled.defaults, &location)?;
        let collector = match shape.as_ref().filter(|_| filled.collects()) {
            Some(shape) => self.written_collectors(
                ctx,
                (&written, &operands),
                (keywords, &mut built),
                (&filled, shape, &bindings),
                (&location, 0),
            )?,
            None => None,
        };
        let operands = std::iter::once(callee.value)
            .chain(filled.operands(&operands, &built))
            .collect();
        let captures = self.call_captures(ctx, expression, node, &written)?;
        self.collecting_call_op(
            ctx,
            (target, operands, collector),
            (dest, ty),
            CallTail {
                edge: edge.as_ref(),
                transfers: Some((node, &roots)),
                captures,
            },
        )
    }

    /// The order a call through a value of `shape`, its function type's when
    /// it is one, passes its `positional` operands and its `keywords`' in,
    /// with the collectors of its `*args` and `**kwargs`, as the lowering's
    /// fill places them: against `declared`, the function whose defaults the type
    /// holds, each argument the call leaves out filled under `bindings`,
    /// an instance method's receiver passed first; else against the type
    /// itself, which leaves none out.
    fn place_value_operands(
        &self,
        (shape, declared): (Option<&CallShape<'_>>, Option<&FunctionDeclaration>),
        bindings: &DefaultBindings,
        (positional, keywords): (usize, &[CheckedKwArg]),
    ) -> Result<FilledCall, EmitError> {
        let as_written: Vec<usize> = (0..positional).collect();
        let Some(shape) = shape else {
            return if keywords.is_empty() {
                Ok(FilledCall::as_written(as_written))
            } else {
                self.refuse("call_value.keywords")
            };
        };
        if let Some(declaration) = declared {
            let leading = usize::from(declaration.has_receiver);
            let Some(positional) = positional.checked_sub(leading) else {
                return self.refuse("call_value.receiver");
            };
            let filled = self.place_filled_call(
                ShapedCallee::Declared(declaration),
                || bindings.clone(),
                (positional, keywords),
            )?;
            return Ok(if declaration.has_receiver {
                filled.after_receiver()
            } else {
                filled
            });
        }
        let names: Vec<&str> = keywords
            .iter()
            .map(|keyword| keyword.name.as_str())
            .collect();
        let Ok(matched) = shape.match_slots(0, positional, &names) else {
            return self.refuse("call_value.keywords");
        };
        if matched
            .slots
            .iter()
            .any(|slot| matches!(slot, ArgSlot::Default))
        {
            return self.refuse("call_value.omitted");
        }
        let named = names.into_iter().zip(positional..).collect();
        self.place_collectors(shape, (as_written, named), positional + keywords.len())
    }

    /// What call `node` of a value of type `callee_ty` calls, as the
    /// lowering's `bound_call_from_indirect` decides it: the `__call__`
    /// requirement of a `def(...)` bound the check resolved to it, else the
    /// function value itself, its `*args` collector passed as operand
    /// `spread`.
    fn value_target(
        &self,
        ctx: &Context,
        node: &CheckedExpr,
        callee_ty: &Ty,
        spread: Option<usize>,
    ) -> Result<CallTarget, EmitError> {
        let (CheckedOp::Call { param_args, .. } | CheckedOp::Invoke { param_args, .. }) = &node.op
        else {
            return self.refuse("expr.Call");
        };
        let (contract, arguments) = call_instantiation(node.op.callee(), Some(callee_ty)).unzip();
        let call = ValueCall {
            resolved: node.op.callable_target(),
            returns_reference: node
                .op
                .selected_call()
                .is_some_and(|contract| contract.reference_result.is_some()),
            decls: generic_callable_param_decls(callee_ty),
            contract,
            arguments: arguments.unwrap_or_default(),
            param_args: unnamed_param_args(param_args),
            spread,
        };
        self.call_target(ctx, callee_ty, call)
    }

    /// What `call`, of a value of type `callee_ty`, calls.
    fn call_target(
        &self,
        ctx: &Context,
        callee_ty: &Ty,
        call: ValueCall<'_>,
    ) -> Result<CallTarget, EmitError> {
        let failed = |error| self.failed(&error);
        let instantiated_args = import_ty_args(ctx, &call.arguments).map_err(failed)?;
        let param_decls =
            import_generator(ctx, &call.decls, NoneType::get(ctx).into()).map_err(failed)?;
        let spread = import_spread(call.spread).map_err(failed)?;
        if let Some(requirement) = called_bound_requirement(callee_ty, call.resolved) {
            return Ok(CallTarget::Bound(MethodCallAttr {
                method: "__call__".to_string(),
                resolved: optional_name(Some(&requirement)),
                refresult: call.returns_reference,
                result_adapter: PayloadResultAdapter::Absent,
                recv_writes: false,
                receiver_convention: OptionalConvention::Absent,
                param_decls,
                instantiated_args,
                spread,
                refined_bound: OptionalBound::Absent,
                param_args: call.param_args,
            }));
        }
        let instantiated_contract = match call.contract {
            Some(contract) => OptionalType::Some(import_type(ctx, &contract).map_err(failed)?),
            None => OptionalType::Absent,
        };
        Ok(CallTarget::Value(CallIndirectAttr {
            resolved: optional_name(call.resolved),
            param_decls,
            instantiated_args,
            instantiated_contract,
            spread,
            param_args: call.param_args,
        }))
    }
}
